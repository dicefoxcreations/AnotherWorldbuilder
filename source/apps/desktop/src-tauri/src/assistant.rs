//! The assistants' door: an AI tool — or any program — on this device works
//! in the worlds through the app. Closed until the options open it; then
//! every program that knocks is asked about in the window, and works only
//! once the user lets it in — for this session, to read or also to write.
//! Like remote maintenance: allowed each time, visible while it lasts,
//! ended with a click.
//!
//! How a tool comes in: it starts `AnotherWorldbuilder --mcp` (`mcp`), which
//! speaks MCP with it over standard input and output and knocks here — on a
//! port of the loopback address, with a secret written for this start into
//! a file beside the configuration that only this device's user reads
//! (`DOOR_FILE`). A web page reads no such file, nor does it speak this
//! protocol: one line of JSON per message, no HTTP.
//!
//! What a tool does, it does as the user — through the same commands as the
//! window, for a world here as for one on a server (`world_do`), with the
//! same rules where the world is held. What it writes is saved as one
//! version per document and connection, its session named after the tool,
//! so it can be looked at and undone in the versions.
//!
//! Not a wall against a program that already runs as the user: that one
//! reads the files without asking. The door keeps the official way in
//! visible and asked for.

use super::*;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::Emitter;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Manager;

const SETTINGS_FILE: &str = "assistant.json";
/// Where the door is and its secret, for this start — read by `mcp`.
pub(crate) const DOOR_FILE: &str = "assistant-door.json";
/// How long the window waits for an answer before it turns the knock away.
const ASK_FOR: Duration = Duration::from_secs(180);
/// The first line must come at once; a long one is no hello.
const HELLO_WITHIN: Duration = Duration::from_secs(20);
/// Each message — an image travels in one, as base64.
const LONGEST_LINE: u64 = 64 * 1024 * 1024;

/// What the configuration keeps.
#[derive(Serialize, Deserialize, Default)]
struct Settings {
    #[serde(default)]
    enabled: bool,
}

/// Where `mcp` finds the door.
#[derive(Serialize, Deserialize)]
pub(crate) struct DoorFile {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

/// What a connection was let in for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grant {
    Read,
    Write,
}

/// A knock, as the window asks about it.
#[derive(Clone, Serialize)]
pub struct Knocking {
    pub id: u64,
    /// What the tool says it is — said, not proven.
    pub client: String,
    pub pid: u32,
}

/// A connection let in, as the window shows it.
#[derive(Clone, Serialize)]
pub struct Session {
    pub id: u64,
    /// What the tool says it is — said, not proven.
    pub client: String,
    pub pid: u32,
    pub grant: Grant,
    /// Since when, in milliseconds.
    pub since: u64,
    pub calls: u64,
    pub writes: u64,
}

struct State {
    listening: Option<Arc<AtomicBool>>,
    port: Option<u16>,
    token: Option<String>,
    problem: Option<String>,
    /// Knocks waiting for the window's answer — with who knocks.
    asking: BTreeMap<u64, (mpsc::Sender<Option<Grant>>, Knocking)>,
    sessions: Vec<Session>,
    /// Each session's line, to cut it.
    lines: BTreeMap<u64, TcpStream>,
}

static STATE: Mutex<State> = Mutex::new(State {
    listening: None,
    port: None,
    token: None,
    problem: None,
    asking: BTreeMap::new(),
    sessions: Vec::new(),
    lines: BTreeMap::new(),
});
static NEXT: AtomicU64 = AtomicU64::new(1);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn config() -> Answer<PathBuf> {
    inspector::config_dir().ok_or_else(|| AppError("There is no folder for the configuration.".into()))
}

fn load() -> Settings {
    inspector::config_dir()
        .and_then(|d| std::fs::read(d.join(SETTINGS_FILE)).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(s: &Settings) -> Answer<()> {
    let dir = config()?;
    std::fs::create_dir_all(&dir)?;
    aw_store::durable::write(&dir.join(SETTINGS_FILE), &serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

/// Written so that only this user reads it.
fn write_private(path: &Path, bytes: &[u8]) -> Answer<()> {
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)?;
    Ok(())
}

/// Equal without telling, by its time, how much of it was.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn tell_sessions(app: &tauri::AppHandle) {
    let sessions = state().sessions.clone();
    let _ = app.emit("assistant-sessions", sessions);
}

// --- The door ------------------------------------------------------------------

/// Opens the door if the configuration says so — at start.
pub fn start(app: &tauri::AppHandle) {
    if load().enabled {
        open(app);
    }
}

fn open(app: &tauri::AppHandle) {
    let mut s = state();
    if s.listening.is_some() {
        return;
    }
    let opened = (|| -> Answer<(TcpListener, u16, String)> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let token = hex::encode(aw_crypto::random_bytes::<32>().map_err(|e| AppError(e.to_string()))?);
        let door = DoorFile { port, token: token.clone(), pid: std::process::id() };
        let dir = config()?;
        std::fs::create_dir_all(&dir)?;
        write_private(&dir.join(DOOR_FILE), &serde_json::to_vec_pretty(&door)?)?;
        Ok((listener, port, token))
    })();
    let (listener, port, token) = match opened {
        Ok(o) => o,
        Err(e) => {
            s.problem = Some(format!("Could not open: {}", e.0));
            return;
        }
    };
    let on = Arc::new(AtomicBool::new(true));
    s.listening = Some(on.clone());
    s.port = Some(port);
    s.token = Some(token);
    s.problem = None;
    drop(s);
    let app = app.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if !on.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let app = app.clone();
            std::thread::spawn(move || serve(&app, stream));
        }
    });
}

fn close(app: &tauri::AppHandle) {
    let mut s = state();
    if let Some(on) = s.listening.take() {
        on.store(false, Ordering::SeqCst);
        // The loop waits for a caller: one last knock lets it see it is closed.
        if let Some(port) = s.port {
            let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300));
        }
    }
    s.port = None;
    s.token = None;
    for (_, (answer, _)) in std::mem::take(&mut s.asking) {
        let _ = answer.send(None);
    }
    for (_, line) in std::mem::take(&mut s.lines) {
        let _ = line.shutdown(Shutdown::Both);
    }
    s.sessions.clear();
    drop(s);
    if let Ok(dir) = config() {
        let _ = std::fs::remove_file(dir.join(DOOR_FILE));
    }
    tell_sessions(app);
}

/// Who knocks, in the first line.
#[derive(Deserialize)]
struct Hello {
    token: String,
    #[serde(default)]
    client: String,
    #[serde(default)]
    pid: u32,
}

#[derive(Deserialize)]
struct Knock {
    hello: Hello,
}

/// One thing asked for.
#[derive(Deserialize)]
struct Call {
    id: serde_json::Value,
    tool: String,
    #[serde(default)]
    args: serde_json::Value,
}

fn send(stream: &mut TcpStream, value: serde_json::Value) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(&value)?;
    line.push(b'\n');
    stream.write_all(&line)
}

/// One message, at most `LONGEST_LINE` long — the limit counts per line, not per connection.
fn read_line(reader: &mut BufReader<TcpStream>, line: &mut String) -> std::io::Result<usize> {
    let n = reader.by_ref().take(LONGEST_LINE).read_line(line)?;
    if n as u64 == LONGEST_LINE && !line.ends_with('\n') {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "message too long"));
    }
    Ok(n)
}

/// The tools that change a world — only for a connection let in to write.
pub(crate) const WRITING: [&str; 5] = ["save_document", "create_document", "upload_image", "set_document_image", "delete_image"];

fn serve(app: &tauri::AppHandle, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(HELLO_WITHIN));
    let Ok(reading) = stream.try_clone() else { return };
    let mut reader = BufReader::new(reading);
    let mut first = String::new();
    if read_line(&mut reader, &mut first).is_err() {
        return;
    }
    let Ok(Knock { hello }) = serde_json::from_str::<Knock>(first.trim()) else { return };
    let expected = state().token.clone();
    if !expected.is_some_and(|t| same_secret(&t, &hello.token)) {
        let _ = send(&mut stream, serde_json::json!({ "refused": "The secret does not fit — the app was restarted, or this is not its door." }));
        return;
    }
    let client: String = hello.client.chars().filter(|c| !c.is_control()).take(80).collect();
    let client = if client.trim().is_empty() { "An unnamed program".to_string() } else { client };

    // Asked in the window.
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    let knocking = Knocking { id, client: client.clone(), pid: hello.pid };
    state().asking.insert(id, (tx, knocking.clone()));
    let _ = app.emit("assistant-ask", knocking);
    // A desktop window comes forward; a phone's app has no such thing.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Critical));
    }
    let grant = rx.recv_timeout(ASK_FOR).ok().flatten();
    state().asking.remove(&id);
    let _ = app.emit("assistant-asked", id);
    let Some(grant) = grant else {
        let _ = send(&mut stream, serde_json::json!({ "refused": "Not allowed in the app." }));
        return;
    };
    let _ = stream.set_read_timeout(None);
    let session = Session { id, client: client.clone(), pid: hello.pid, grant, since: now_ms(), calls: 0, writes: 0 };
    {
        let mut s = state();
        s.sessions.push(session);
        if let Ok(line) = stream.try_clone() {
            s.lines.insert(id, line);
        }
    }
    tell_sessions(app);
    if send(&mut stream, serde_json::json!({ "granted": grant })).is_ok() {
        let tag: String = client.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let name = format!("assistant-{}-{id}", tag.trim_matches('-'));
        let mut line = String::new();
        // What this connection uploaded — the only images it may delete again.
        let mut uploaded: Vec<String> = Vec::new();
        loop {
            line.clear();
            match read_line(&mut reader, &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if line.trim().is_empty() {
                continue;
            }
            // Cut meanwhile: nothing more is done.
            if !state().lines.contains_key(&id) {
                break;
            }
            let reply = match serde_json::from_str::<Call>(line.trim()) {
                Err(e) => serde_json::json!({ "id": null, "error": format!("Not understood: {e}") }),
                Ok(call) => {
                    let writes = WRITING.contains(&call.tool.as_str());
                    let done = match profile::store(app) {
                        Ok(store) => tauri::async_runtime::block_on(run_tool(&store, grant, &name, &mut uploaded, &call.tool, call.args)),
                        Err(e) => Err(e),
                    };
                    {
                        let mut s = state();
                        if let Some(session) = s.sessions.iter_mut().find(|x| x.id == id) {
                            session.calls += 1;
                            session.writes += u64::from(writes && done.is_ok());
                        }
                    }
                    tell_sessions(app);
                    match done {
                        Ok(value) => serde_json::json!({ "id": call.id, "ok": value }),
                        Err(e) => serde_json::json!({ "id": call.id, "error": e.0 }),
                    }
                }
            };
            if send(&mut stream, reply).is_err() {
                break;
            }
        }
    }
    {
        let mut s = state();
        s.sessions.retain(|x| x.id != id);
        s.lines.remove(&id);
    }
    tell_sessions(app);
}

// --- What a tool may do ------------------------------------------------------------

/// A command in a world, as the window does it: where the world is held.
async fn world_do(store: &Store, world: &str, command: &str, args: serde_json::Value) -> Answer<serde_json::Value> {
    let mut args = args;
    if let Some(map) = args.as_object_mut() {
        map.insert("world".into(), world.into());
    }
    if mailbox::is_mailbox(store, world) || network::remote_of(store, world).is_some() {
        network::call(store, world, command, args).await
    } else {
        Ok(serde_json::from_str(&remote::call(store, world, command, &args)?)?)
    }
}

fn text_arg(args: &serde_json::Value, key: &str) -> Answer<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError(format!("“{key}” is missing.")))
}

/// The world asked for: its id, or its name.
fn world_arg(store: &Store, args: &serde_json::Value) -> Answer<String> {
    let asked = text_arg(args, "world")?;
    let worlds = worlds_list_in(store)?;
    worlds
        .iter()
        .find(|w| w.id == asked)
        .or_else(|| worlds.iter().find(|w| w.name.eq_ignore_ascii_case(asked.trim())))
        .map(|w| w.id.clone())
        .ok_or_else(|| AppError(format!("There is no world “{asked}” here.")))
}

async fn templates(store: &Store, world: &str) -> Answer<Vec<Template>> {
    Ok(serde_json::from_value(world_do(store, world, "templates_load", serde_json::json!({})).await?)?)
}

/// A type asked for by its id or its name.
fn type_in<'a>(all: &'a [Template], asked: &str) -> Answer<&'a Template> {
    types::find(all, asked)
        .or_else(|| all.iter().find(|t| t.name.eq_ignore_ascii_case(asked.trim())))
        .ok_or_else(|| AppError(format!("There is no type “{asked}”.")))
}

/// As the window makes them: lower case, umlauts written out, a dash between words.
pub(crate) fn slugify(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_alphanumeric() => out.push(c),
            _ => {
                if !out.ends_with('-') {
                    out.push('-');
                }
            }
        }
    }
    out.trim_matches('-').to_string()
}

/// Every document of a world the user sees, briefly: id, type, name.
async fn index(store: &Store, world: &str) -> Answer<Vec<(String, String, String)>> {
    let mut all = Vec::new();
    let mut after = serde_json::Value::Null;
    for _ in 0..500 {
        let part = world_do(store, world, "view_index", serde_json::json!({ "previewAs": null, "after": after })).await?;
        for a in part["articles"].as_array().into_iter().flatten() {
            let get = |k: &str| a[k].as_str().unwrap_or_default().to_string();
            all.push((get("id"), get("article_type"), get("name")));
        }
        match part["next"].as_str() {
            Some(next) if !next.is_empty() => after = next.into(),
            _ => break,
        }
    }
    Ok(all)
}

/// Opens a document as code, with what saving it needs.
async fn open_code(store: &Store, world: &str, id: &str) -> Answer<serde_json::Value> {
    world_do(store, world, "document_open", serde_json::json!({ "article": id })).await
}

/// Does one tool. `uploaded`: the images this connection put in — the only ones it may delete.
pub(crate) async fn run_tool(
    store: &Store,
    grant: Grant,
    session: &str,
    uploaded: &mut Vec<String>,
    tool: &str,
    args: serde_json::Value,
) -> Answer<serde_json::Value> {
    if WRITING.contains(&tool) && grant != Grant::Write {
        return Err(AppError("This connection was let in to read only. Ask for writing in the app: disconnect it and allow it again.".into()));
    }
    match tool {
        "list_worlds" => Ok(serde_json::json!(worlds_list_in(store)?
            .into_iter()
            .map(|w| serde_json::json!({ "id": w.id, "name": w.name, "role": w.role, "documents": w.article_count }))
            .collect::<Vec<_>>())),
        "list_types" => {
            let world = world_arg(store, &args)?;
            let all = templates(store, &world).await?;
            Ok(serde_json::json!(all
                .iter()
                .filter(|t| !t.group)
                .map(|t| serde_json::json!({ "id": t.id, "name": t.name, "supertype": t.supertype }))
                .collect::<Vec<_>>()))
        }
        "describe_type" => {
            let world = world_arg(store, &args)?;
            let all = templates(store, &world).await?;
            let t = types::effective(&all, type_in(&all, &text_arg(&args, "type")?)?);
            Ok(serde_json::json!({
                "id": t.id,
                "name": t.name,
                "properties": t.properties.iter().map(|p| p.label.clone()).collect::<Vec<_>>(),
                "blocks": t.blocks.iter().map(|b| b.title.clone()).filter(|b| !b.is_empty()).collect::<Vec<_>>(),
            }))
        }
        "find_documents" => {
            let world = world_arg(store, &args)?;
            let needle = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50).clamp(1, 500) as usize;
            let type_id = match args.get("type").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                Some(asked) => Some(type_in(&templates(store, &world).await?, asked)?.id.clone()),
                None => None,
            };
            let found: Vec<_> = index(store, &world)
                .await?
                .into_iter()
                .filter(|(_, t, _)| type_id.as_ref().is_none_or(|want| t == want))
                .filter(|(_, _, name)| needle.is_empty() || name.to_lowercase().contains(&needle))
                .take(limit)
                .map(|(id, t, name)| serde_json::json!({ "id": id, "type": t, "name": name }))
                .collect();
            Ok(serde_json::json!(found))
        }
        "read_document" => {
            let world = world_arg(store, &args)?;
            let opened = open_code(store, &world, &text_arg(&args, "id")?).await?;
            Ok(opened["code"].clone())
        }
        "save_document" => {
            let world = world_arg(store, &args)?;
            let id = text_arg(&args, "id")?;
            let code = text_arg(&args, "code")?;
            let opened = open_code(store, &world, &id).await?;
            let saved = world_do(
                store,
                &world,
                "document_save",
                serde_json::json!({ "article": id, "text": code, "base": opened["base"], "session": session }),
            )
            .await?;
            Ok(saved["code"].clone())
        }
        "create_document" => {
            let world = world_arg(store, &args)?;
            let name = text_arg(&args, "name")?;
            let all = templates(store, &world).await?;
            let t = types::effective(&all, type_in(&all, &text_arg(&args, "type")?)?);
            let visibility = t.auth.as_ref().map(|a| a.view.clone()).unwrap_or_else(|| "all".into());
            let layers: Vec<_> = t
                .blocks
                .iter()
                .flat_map(|b| {
                    b.parts.iter().map(move |p| {
                        serde_json::json!({ "title": b.title, "text": p.text, "policy": p.view, "fields": {}, "section": p.key, "edit": p.edit })
                    })
                })
                .collect();
            let id = world_do(
                store,
                &world,
                "article_create",
                serde_json::json!({ "articleType": t.id, "slug": slugify(&name), "name": name, "visibility": visibility, "layers": layers }),
            )
            .await?;
            let id = id.as_str().unwrap_or_default().to_string();
            let opened = open_code(store, &world, &id).await?;
            Ok(serde_json::json!({ "id": id, "code": opened["code"] }))
        }
        "upload_image" => {
            let world = world_arg(store, &args)?;
            let name = text_arg(&args, "name")?;
            let data = text_arg(&args, "data")?;
            // A folder of the gallery, by its name or id; none: at the top.
            let folder = match args.get("folder").and_then(|v| v.as_str()).map(str::trim).filter(|f| !f.is_empty()) {
                None => String::new(),
                Some(asked) => {
                    let folders: Vec<serde_json::Value> =
                        serde_json::from_value(world_do(store, &world, "gallery_folders", serde_json::json!({})).await?).unwrap_or_default();
                    folders
                        .iter()
                        .find(|f| f["id"] == asked || f["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(asked)))
                        .and_then(|f| f["id"].as_str())
                        .map(str::to_string)
                        .ok_or_else(|| AppError(format!("There is no gallery folder “{asked}”.")))?
                }
            };
            let id = world_do(store, &world, "image_put", serde_json::json!({ "name": name, "folder": folder, "data": data })).await?;
            if let Some(id) = id.as_str() {
                uploaded.push(id.to_string());
            }
            Ok(serde_json::json!({ "image": id }))
        }
        "set_document_image" => {
            let world = world_arg(store, &args)?;
            let id = text_arg(&args, "id")?;
            let image = text_arg(&args, "image")?;
            // The document's image field: the one named, else its type's first.
            let seen = world_do(store, &world, "view_texts", serde_json::json!({ "previewAs": null, "ids": [id] })).await?;
            let type_id = seen["articles"][0]["article_type"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| AppError(format!("There is no document “{id}”.")))?;
            let all = templates(store, &world).await?;
            let t = types::effective(&all, type_in(&all, &type_id)?);
            let asked = args.get("field").and_then(|v| v.as_str()).map(str::trim).filter(|f| !f.is_empty());
            let field = t
                .properties
                .iter()
                .filter(|p| matches!(p.kind, aw_model::FieldKind::Image { .. }))
                .find(|p| asked.is_none_or(|a| p.label.eq_ignore_ascii_case(a) || p.key == a))
                .ok_or_else(|| AppError("This document's type has no such image field.".into()))?;
            world_do(store, &world, "image_field_set", serde_json::json!({ "article": id, "field": field.key, "image": image })).await?;
            Ok(serde_json::json!({ "field": field.label, "image": image }))
        }
        "list_images" => {
            let world = world_arg(store, &args)?;
            let folders: Vec<serde_json::Value> =
                serde_json::from_value(world_do(store, &world, "gallery_folders", serde_json::json!({})).await?).unwrap_or_default();
            let folder_name = |id: &str| folders.iter().find(|f| f["id"] == id).and_then(|f| f["name"].as_str()).unwrap_or("").to_string();
            let in_folder = match args.get("folder").and_then(|v| v.as_str()).map(str::trim).filter(|f| !f.is_empty()) {
                None => None,
                Some(asked) => Some(
                    folders
                        .iter()
                        .find(|f| f["id"] == asked || f["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(asked)))
                        .and_then(|f| f["id"].as_str())
                        .map(str::to_string)
                        .ok_or_else(|| AppError(format!("There is no gallery folder “{asked}”.")))?,
                ),
            };
            let needle = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100).clamp(1, 1000) as usize;
            let images: Vec<serde_json::Value> = serde_json::from_value(world_do(store, &world, "gallery", serde_json::json!({})).await?)?;
            let found: Vec<_> = images
                .iter()
                .filter(|i| in_folder.as_ref().is_none_or(|f| i["folder"].as_str() == Some(f.as_str())))
                .filter(|i| needle.is_empty() || i["name"].as_str().unwrap_or("").to_lowercase().contains(&needle))
                .take(limit)
                .map(|i| {
                    let used = i.get("used_in").or_else(|| i.get("usedIn")).and_then(|u| u.as_array()).cloned().unwrap_or_default();
                    serde_json::json!({
                        "id": i["id"],
                        "name": i["name"],
                        "folder": folder_name(i["folder"].as_str().unwrap_or("")),
                        "width": i["width"],
                        "height": i["height"],
                        "bytes": i["size"],
                        "uploaded": i["uploaded"],
                        "used_in": used.iter().map(|u| u["name"].clone()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(serde_json::json!(found))
        }
        "delete_image" => {
            let world = world_arg(store, &args)?;
            let image = text_arg(&args, "image")?;
            if !uploaded.contains(&image) {
                return Err(AppError("Only an image uploaded in this connection can be deleted here; others only in the app's gallery.".into()));
            }
            let images: Vec<serde_json::Value> = serde_json::from_value(world_do(store, &world, "gallery", serde_json::json!({})).await?)?;
            if let Some(held) = images.iter().find(|i| i["id"] == image.as_str()) {
                let used = held.get("used_in").or_else(|| held.get("usedIn")).and_then(|u| u.as_array()).cloned().unwrap_or_default();
                if !used.is_empty() {
                    let names: Vec<_> = used.iter().filter_map(|u| u["name"].as_str()).collect();
                    return Err(AppError(format!("This image is used in {} — it stays.", names.join(", "))));
                }
            }
            world_do(store, &world, "image_delete", serde_json::json!({ "images": [image] })).await?;
            uploaded.retain(|i| *i != image);
            Ok(serde_json::json!({ "deleted": image }))
        }
        "list_image_folders" => {
            let world = world_arg(store, &args)?;
            world_do(store, &world, "gallery_folders", serde_json::json!({})).await
        }
        _ => Err(AppError(format!("There is no tool “{tool}”."))),
    }
}

// --- Commands ---------------------------------------------------------------

/// The door as the options show it.
#[derive(Serialize)]
pub struct View {
    pub enabled: bool,
    pub open: bool,
    pub problem: Option<String>,
    pub sessions: Vec<Session>,
    /// What to start, for an AI tool's configuration.
    pub command: String,
}

/// The program as it is started — an AppImage as itself, not what it unpacks.
fn program() -> String {
    std::env::var("APPIMAGE")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string()))
        .unwrap_or_else(|| "AnotherWorldbuilder".into())
}

fn view() -> View {
    let s = state();
    View {
        enabled: load().enabled,
        open: s.listening.is_some(),
        problem: s.problem.clone(),
        sessions: s.sessions.clone(),
        command: program(),
    }
}

#[tauri::command(async)]
pub fn assistant_settings() -> Answer<View> {
    Ok(view())
}

#[tauri::command(async)]
pub fn assistant_enable(app: tauri::AppHandle, enabled: bool) -> Answer<View> {
    save(&Settings { enabled })?;
    if enabled {
        open(&app);
    } else {
        close(&app);
    }
    Ok(view())
}

/// The window's answer to a knock: `grant` none turns it away.
#[tauri::command(async)]
pub fn assistant_answer(id: u64, grant: Option<Grant>) -> Answer<()> {
    if let Some((answer, _)) = state().asking.remove(&id) {
        let _ = answer.send(grant);
    }
    Ok(())
}

/// Ends a connection.
#[tauri::command(async)]
pub fn assistant_disconnect(app: tauri::AppHandle, id: u64) -> Answer<View> {
    {
        let mut s = state();
        if let Some(line) = s.lines.remove(&id) {
            let _ = line.shutdown(Shutdown::Both);
        }
        s.sessions.retain(|x| x.id != id);
    }
    tell_sessions(&app);
    Ok(view())
}

/// The knocks waiting for an answer — for a window that opened after them.
#[tauri::command(async)]
pub fn assistant_waiting() -> Answer<Vec<Knocking>> {
    Ok(state().asking.values().map(|(_, k)| k.clone()).collect())
}

#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;
