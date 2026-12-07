import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type AssistantSession, type AssistantView, type DeveloperView } from "../../api/client";
import { BrowserSection } from "./BrowserArea";

/** A program's command line, quoted where it holds a space. */
const quoted = (path: string) => (/\s/.test(path) ? `"${path}"` : path);

/**
 * Programs on this device that reach into the app: AI tools through the
 * assistants' door, each asked about in the window; the browser extension;
 * the inspector for test tools, shut unless allowed here.
 */
export function AccessArea({ onError }: { onError: (e: unknown) => void }) {
  return (
    <div className="type-page access-page">
      <h2>External access</h2>
      <AssistantSection onError={onError} />
      <BrowserSection onError={onError} />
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
    <section>
      <h3>AI tools</h3>
      <label className="switch-row">
        <input type="checkbox" checked={view.enabled} disabled={busy} onChange={(e) => enable(e.target.checked)} />
        <span>
          <strong>Allow AI tools to ask</strong>
          <small className="small">
            {!view.enabled ? "off" : view.open ? "on · each one asks first, for one session" : (view.problem ?? "on — but it could not start")}
          </small>
        </span>
      </label>
      {view.enabled && (
        <>
          <div className="line readable-copy">
            <span className="small muted">Claude Code</span>
            <code title={claude}>{claude}</code>
            <button onClick={() => void navigator.clipboard.writeText(claude)}>Copy</button>
          </div>
          <div className="line readable-copy">
            <span className="small muted">Other MCP clients</span>
            <code title={json}>{`"command": "${view.command}", "args": ["--mcp"]`}</code>
            <button onClick={() => void navigator.clipboard.writeText(json)}>Copy</button>
          </div>
        </>
      )}
      {view.sessions.map((s) => (
        <div key={s.id} className="line readable-copy">
          <span className="grow">
            <strong>{s.client}</strong>{" "}
            <small className="small muted">
              {s.grant === "write" ? "reads and writes" : "reads"} · {s.calls} calls{s.writes > 0 ? ` · ${s.writes} saved` : ""}
            </small>
          </span>
          <button onClick={() => api.assistantDisconnect(s.id).then(setView).catch(onError)}>Disconnect</button>
        </div>
      ))}
    </section>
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
    ? `open on ${view.open} — close the app to shut it`
    : view.refused
      ? "asked for at this start — kept shut"
      : view.always
        ? "always on in a development build"
        : view.allowed
          ? "on from the next start · runs anything, without asking"
          : "off";
  return (
    <section>
      <h3>Test tools</h3>
      <label className="switch-row">
        <input type="checkbox" checked={view.allowed || view.always} disabled={busy || view.always} onChange={(e) => allow(e.target.checked)} />
        <span>
          <strong>Allow the inspector</strong>
          <small className="small" role={view.open ? "alert" : undefined}>
            {state}
          </small>
        </span>
      </label>
    </section>
  );
}
