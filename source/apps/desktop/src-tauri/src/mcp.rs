//! `AnotherWorldbuilder --mcp`: the app as an MCP server for AI tools — no
//! window of its own. An AI tool starts it and speaks MCP with it over
//! standard input and output (JSON-RPC, one message per line); it passes
//! what is asked on to the running app through the assistants' door
//! (`assistant`), where the user decides whether it may.
//!
//! It knocks only when a tool is first called — not when the AI tool
//! starts — so the question comes when something is wanted. Cut off in the
//! app, the next call knocks again.

use crate::assistant::{DoorFile, DOOR_FILE};
use crate::inspector;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Longer than the app waits for an answer in the window.
const WAIT_FOR_ANSWER: Duration = Duration::from_secs(200);

struct Line {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next: u64,
}

impl Line {
    fn knock(client: &str) -> Result<Line, String> {
        let dir = inspector::config_dir().ok_or("There is no folder for the app's configuration.")?;
        let door: DoorFile = std::fs::read(dir.join(DOOR_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or("AnotherWorldbuilder does not let programs in: start the app and switch on Settings → External access → “AI and programs”.")?;
        let writer = TcpStream::connect(("127.0.0.1", door.port))
            .map_err(|_| "AnotherWorldbuilder is not running. Start it, then try again.".to_string())?;
        writer.set_read_timeout(Some(WAIT_FOR_ANSWER)).map_err(|e| e.to_string())?;
        let reader = BufReader::new(writer.try_clone().map_err(|e| e.to_string())?);
        let mut line = Line { reader, writer, next: 1 };
        line.send(&json!({ "hello": { "token": door.token, "client": client, "pid": std::process::id() } }))?;
        let answer = line.receive().map_err(|_| "No answer from the app in time — nobody allowed it there.".to_string())?;
        if answer.get("granted").is_some() {
            line.writer.set_read_timeout(None).map_err(|e| e.to_string())?;
            Ok(line)
        } else {
            Err(answer["refused"].as_str().unwrap_or("The app turned it away.").to_string())
        }
    }

    fn send(&mut self, value: &Value) -> Result<(), String> {
        let mut bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        self.writer.write_all(&bytes).map_err(|e| e.to_string())
    }

    fn receive(&mut self) -> Result<Value, String> {
        let mut text = String::new();
        match self.reader.read_line(&mut text) {
            Ok(0) => Err("The connection was ended in the app.".into()),
            Ok(_) => serde_json::from_str(&text).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        self.send(&json!({ "id": id, "tool": tool, "args": args }))?;
        let reply = self.receive()?;
        match reply.get("error") {
            Some(e) => Err(e.as_str().unwrap_or("Failed.").to_string()),
            None => Ok(reply.get("ok").cloned().unwrap_or(Value::Null)),
        }
    }
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

const CODE_HELP: &str = "A document is read and written as code: a header between `---` lines with its properties \
(`Name: value`, links as `@@Type:Name@@`), then `<article …>` with `<name=…>` and `<body>`, each part a \
`<block title=…>` holding Markdown. Link other documents in the text with `@@Type:Name@@`, or \
`@@Type:Name|shown text@@`. Lists and graphs in blocks (`<list …>`, `<graph …>`) are generated — leave them as they are.";

fn tools() -> Value {
    let world = json!({ "type": "string", "description": "The world's id or name, as list_worlds gives it." });
    json!([
        { "name": "list_worlds", "description": "The worlds on this device the user is a member of, with the user's role in each.",
          "inputSchema": schema(json!({}), &[]), "annotations": { "readOnlyHint": true } },
        { "name": "list_types", "description": "The document types of a world (NPC, Location, Session log …).",
          "inputSchema": schema(json!({ "world": world }), &["world"]), "annotations": { "readOnlyHint": true } },
        { "name": "describe_type", "description": "A type's properties and blocks, as a new document of it starts.",
          "inputSchema": schema(json!({ "world": world, "type": { "type": "string", "description": "The type's id or name." } }), &["world", "type"]),
          "annotations": { "readOnlyHint": true } },
        { "name": "find_documents", "description": "Finds documents by name and/or type: id, type and name of each. Use the names for links.",
          "inputSchema": schema(json!({
              "world": world,
              "query": { "type": "string", "description": "Part of the name; empty for all." },
              "type": { "type": "string", "description": "Only this type (id or name)." },
              "limit": { "type": "integer", "description": "At most this many (default 50, up to 500)." }
          }), &["world"]), "annotations": { "readOnlyHint": true } },
        { "name": "read_document", "description": format!("A document as code. {CODE_HELP}"),
          "inputSchema": schema(json!({ "world": world, "id": { "type": "string", "description": "The document's id (art:…)." } }), &["world", "id"]),
          "annotations": { "readOnlyHint": true } },
        { "name": "save_document", "description": format!("Saves a document from its whole code — read it first, change what is needed, send all of it back. \
Needs writing allowed in the app. Saved as a version the user can review and undo. {CODE_HELP}"),
          "inputSchema": schema(json!({ "world": world, "id": { "type": "string" }, "code": { "type": "string", "description": "The whole document as code." } }), &["world", "id", "code"]),
          "annotations": { "readOnlyHint": false, "destructiveHint": false } },
        { "name": "list_image_folders", "description": "The folders of a world's image gallery (id, name, parent). Only the game master sees them.",
          "inputSchema": schema(json!({ "world": world }), &["world"]), "annotations": { "readOnlyHint": true } },
        { "name": "list_images", "description": "The images of a world's gallery: id, name, folder, size, when uploaded, and the documents that use each. Only the game master sees them all.",
          "inputSchema": schema(json!({
              "world": world,
              "folder": { "type": "string", "description": "Only this gallery folder (name or id)." },
              "query": { "type": "string", "description": "Part of the name." },
              "limit": { "type": "integer", "description": "At most this many (default 100)." }
          }), &["world"]), "annotations": { "readOnlyHint": true } },
        { "name": "delete_image", "description": "Deletes an image uploaded in this same connection — to undo an upload. Other images, and one a document uses, stay. Needs writing allowed in the app.",
          "inputSchema": schema(json!({ "world": world, "image": { "type": "string", "description": "The image's id (img:…), as upload_image gave it." } }), &["world", "image"]),
          "annotations": { "readOnlyHint": false, "destructiveHint": true } },
        { "name": "upload_image", "description": "Uploads an image file from this device into the world's gallery; returns its id (img:…). Needs writing allowed in the app.",
          "inputSchema": schema(json!({
              "world": world,
              "path": { "type": "string", "description": "The image file on this device (PNG, JPEG, WebP, GIF)." },
              "name": { "type": "string", "description": "Its name in the gallery; default: the file's name." },
              "folder": { "type": "string", "description": "A gallery folder's name or id; default: the top." }
          }), &["world", "path"]), "annotations": { "readOnlyHint": false, "destructiveHint": false } },
        { "name": "set_document_image", "description": "Sets a document's image property (its type's \"Image\" field unless another is named) to an uploaded image. Needs writing allowed in the app.",
          "inputSchema": schema(json!({
              "world": world,
              "id": { "type": "string", "description": "The document's id (art:…)." },
              "image": { "type": "string", "description": "The image's id (img:…), as upload_image gives it." },
              "field": { "type": "string", "description": "Which image property, by name; default: the first." }
          }), &["world", "id", "image"]), "annotations": { "readOnlyHint": false, "destructiveHint": false } },
        { "name": "create_document", "description": "Creates a document of a type, as the type starts it; returns its id and code — fill it in with save_document. Needs writing allowed in the app.",
          "inputSchema": schema(json!({ "world": world, "type": { "type": "string", "description": "The type's id or name." }, "name": { "type": "string" } }), &["world", "type", "name"]),
          "annotations": { "readOnlyHint": false, "destructiveHint": false } }
    ])
}

/// The largest image sent: well within one message (`assistant::LONGEST_LINE`) as base64.
const LARGEST_IMAGE: u64 = 40 * 1024 * 1024;

/// `upload_image` as the app takes it: the file's content instead of its path.
fn image_args(mut args: Value) -> Result<Value, String> {
    use base64::Engine;
    let path = std::path::PathBuf::from(args["path"].as_str().ok_or("“path” is missing.")?);
    let size = std::fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if size > LARGEST_IMAGE {
        return Err(format!("This image is larger than {} MB.", LARGEST_IMAGE / 1024 / 1024));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let map = args.as_object_mut().ok_or("The arguments are no object.")?;
    if map.get("name").and_then(Value::as_str).is_none_or(|n| n.trim().is_empty()) {
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
        map.insert("name".into(), stem.into());
    }
    map.remove("path");
    map.insert("data".into(), base64::engine::general_purpose::STANDARD.encode(bytes).into());
    Ok(args)
}

fn result_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

/// Runs the server until the AI tool closes its input. The exit code.
pub fn run() -> i32 {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut client = String::from("An AI tool");
    let mut line: Option<Line> = None;
    for text in stdin.lock().lines() {
        let Ok(text) = text else { break };
        if text.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&text) else {
            let _ = writeln!(stdout, "{}", json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }));
            let _ = stdout.flush();
            continue;
        };
        let Some(id) = message.get("id").cloned() else { continue }; // a notification
        let method = message["method"].as_str().unwrap_or_default();
        let params = &message["params"];
        let answer = match method {
            "initialize" => {
                let info = &params["clientInfo"];
                if let Some(name) = info["name"].as_str() {
                    client = match info["version"].as_str() {
                        Some(v) => format!("{name} {v}"),
                        None => name.to_string(),
                    };
                }
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let version = VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "anotherworldbuilder", "title": "AnotherWorldbuilder", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "Works in the user's AnotherWorldbuilder worlds through the running app. The first call asks the user in the app; they allow reading only, or also writing, for this session."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => {
                let tool = params["name"].as_str().unwrap_or_default().to_string();
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                // A file is read here, on this side: the app is given its content, never a path.
                let args = if tool == "upload_image" { image_args(args) } else { Ok(args) };
                let done = (|| {
                    let args = args?;
                    if line.is_none() {
                        line = Some(Line::knock(&client)?);
                    }
                    let result = line.as_mut().map(|l| l.call(&tool, &args)).unwrap_or(Err("No connection.".into()));
                    // A line that broke is knocked anew next time.
                    if let Err(e) = &result {
                        if e.contains("ended") || e.contains("Broken pipe") || e.contains("reset") {
                            line = None;
                        }
                    }
                    result
                })();
                Ok(match done {
                    Ok(value) => json!({ "content": [{ "type": "text", "text": result_text(&value) }], "isError": false }),
                    Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
                })
            }
            _ => Err(json!({ "code": -32601, "message": format!("Unknown method {method}") })),
        };
        let reply = match answer {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
        };
        if writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
    0
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
