import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type AssistantKnock, type AssistantSession } from "../api/client";
import { Icon } from "../shared/ui/Icons";

/**
 * The assistants' door, in the window: a program that knocks is asked
 * about — reading only, also writing, or not at all — and while one is let
 * in, a bar says so, with a button to cut it off. Like remote maintenance.
 */
export function AssistantGate({ onError }: { onError: (e: unknown) => void }) {
  const [knocks, setKnocks] = useState<AssistantKnock[]>([]);
  const [sessions, setSessions] = useState<AssistantSession[]>([]);

  useEffect(() => {
    // Knocks that came before the window listened.
    api.assistantWaiting().then(setKnocks).catch(() => {});
    api.assistantSettings().then((v) => setSessions(v.sessions)).catch(() => {});
    const asked = listen<AssistantKnock>("assistant-ask", (e) => setKnocks((k) => [...k.filter((x) => x.id !== e.payload.id), e.payload]));
    const done = listen<number>("assistant-asked", (e) => setKnocks((k) => k.filter((x) => x.id !== e.payload)));
    const now = listen<AssistantSession[]>("assistant-sessions", (e) => setSessions(e.payload));
    return () => {
      for (const stop of [asked, done, now]) void stop.then((un) => un());
    };
  }, []);

  const answer = (id: number, grant: "read" | "write" | null) => {
    setKnocks((k) => k.filter((x) => x.id !== id));
    api.assistantAnswer(id, grant).catch(onError);
  };

  const knock = knocks[0];
  return (
    <>
      {sessions.length > 0 && (
        <div className="assistant-bar" role="status">
          <Icon name="lock" size={16} />
          <span>
            {sessions.map((s) => (
              <span key={s.id} className="assistant-who">
                <strong>{s.client}</strong> {s.grant === "write" ? "reads and writes" : "reads"} your worlds
                {s.writes > 0 ? ` · ${s.writes} saved` : ""}
                <button className="compact" onClick={() => api.assistantDisconnect(s.id).catch(onError)}>
                  Disconnect
                </button>
              </span>
            ))}
          </span>
        </div>
      )}
      {knock && (
        <div className="dialog-backdrop">
          <div className="dialog" role="alertdialog" aria-modal="true" aria-labelledby="assistant-ask-title">
            <h3 id="assistant-ask-title">A program asks for access</h3>
            <p>
              <strong>{knock.client}</strong> wants to work in your worlds through this app, as you.
            </p>
            <p className="small muted">
              The name is what the program says of itself (process {knock.pid}). Allow it only if you just started it. It stays allowed until you
              disconnect it or close the app; what it writes is kept as a version you can undo.
            </p>
            <div className="line">
              <button className="primary" onClick={() => answer(knock.id, "read")}>
                Allow reading
              </button>
              <button onClick={() => answer(knock.id, "write")}>Allow reading and writing</button>
              <button onClick={() => answer(knock.id, null)}>Refuse</button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
