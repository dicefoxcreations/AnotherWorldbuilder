import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type AssistantSession, type AssistantView, type DeveloperView } from "../../api/client";

/** A program's command line, quoted where it holds a space. */
const quoted = (path: string) => (/\s/.test(path) ? `"${path}"` : path);

/**
 * Programs on this device that reach into the app.
 *
 * AI tools and other programs come in through the assistants' door — each
 * one asked about in the window, for this session. The inspector of the web
 * view, for test and performance tools, asks nobody once it is open: it
 * stays shut until it is allowed here, and opens only at the next start.
 */
export function AccessArea({ onError }: { onError: (e: unknown) => void }) {
  return (
    <div className="type-page">
      <h2>External access</h2>
      <AssistantSection onError={onError} />
      <InspectorSection onError={onError} />
    </div>
  );
}

function AssistantSection({ onError }: { onError: (e: unknown) => void }) {
  const [view, setView] = useState<AssistantView | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.assistantSettings().then(setView).catch(onError);
    const stop = listen<AssistantSession[]>("assistant-sessions", (e) => setView((v) => (v ? { ...v, sessions: e.payload } : v)));
    return () => void stop.then((un) => un());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const enable = async (enabled: boolean) => {
    setBusy(true);
    try {
      setView(await api.assistantEnable(enabled));
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  };

  if (!view) return null;
  const claude = `claude mcp add anotherworldbuilder -- ${quoted(view.command)} --mcp`;
  const json = JSON.stringify({ mcpServers: { anotherworldbuilder: { command: view.command, args: ["--mcp"] } } }, null, 2);
  return (
    <>
      <h3>AI and programs</h3>
      <label className="switch-row">
        <input type="checkbox" checked={view.enabled} disabled={busy} onChange={(e) => enable(e.target.checked)} />
        <span>
          <strong>Let programs ask for access</strong>
          <small className="small">{!view.enabled ? "off" : view.open ? "on · this device only · each one asks first" : (view.problem ?? "on — but it could not start")}</small>
        </span>
      </label>
      <p className="small muted">
        An AI tool on this device (Claude Code, Claude Desktop, any MCP client) can then read your worlds and — if you allow it — write in them, as
        you. Each time one connects, the app asks you: reading only, also writing, or not at all. It stays allowed until you disconnect it or close the
        app. What it writes is kept as a version you can review and undo.
      </p>
      {view.enabled && (
        <>
          <p className="small">Connect Claude Code:</p>
          <div className="line">
            <code className="folder-path">{claude}</code>
            <button onClick={() => void navigator.clipboard.writeText(claude)}>Copy</button>
          </div>
          <p className="small">Other MCP clients:</p>
          <div className="line">
            <pre className="folder-path small">{json}</pre>
            <button onClick={() => void navigator.clipboard.writeText(json)}>Copy</button>
          </div>
        </>
      )}
      {view.sessions.length > 0 && (
        <>
          <h3>Connected now</h3>
          {view.sessions.map((s) => (
            <div key={s.id} className="line">
              <span>
                <strong>{s.client}</strong>{" "}
                <small className="small muted">
                  {s.grant === "write" ? "reads and writes" : "reads only"} · since {new Date(s.since).toLocaleTimeString()} · {s.calls} calls
                  {s.writes > 0 ? ` · ${s.writes} saved` : ""}
                </small>
              </span>
              <button onClick={() => api.assistantDisconnect(s.id).then(setView).catch(onError)}>Disconnect</button>
            </div>
          ))}
        </>
      )}
    </>
  );
}

function InspectorSection({ onError }: { onError: (e: unknown) => void }) {
  const [view, setView] = useState<DeveloperView | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.developerSettings().then(setView).catch(onError);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const allow = async (allowed: boolean) => {
    setBusy(true);
    try {
      setView(await api.developerInspector(allowed));
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  };

  if (!view) return null;
  const state = view.open
    ? `open now on ${view.open}`
    : view.refused
      ? "asked for at this start — kept shut"
      : view.always
        ? "always allowed in this development build"
        : view.allowed
          ? "allowed from the next start"
          : "off";
  return (
    <>
      <h3>Test and performance tools</h3>
      <label className="switch-row">
        <input type="checkbox" checked={view.allowed || view.always} disabled={busy || view.always} onChange={(e) => allow(e.target.checked)} />
        <span>
          <strong>Allow the inspector</strong>
          <small className="small">{state}</small>
        </span>
      </label>
      <p className="small muted">
        Started with <code>WEBKIT_INSPECTOR_HTTP_SERVER</code> (or WebView2's remote debugging), the app opens a port through which a program runs
        anything inside it, as you — without asking. Only for measuring and testing; switch it off again afterwards. A change counts from the next
        start.
      </p>
      {view.open && (
        <p className="small" role="alert">
          <strong>The inspector is open.</strong> Close the app to shut it.
        </p>
      )}
    </>
  );
}
