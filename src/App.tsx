import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { api } from "./api";
import { SessionDetailView } from "./components/SessionDetail";
import { SessionList } from "./components/SessionList";
import type { PathsInfo, SessionDetail, SessionSummary } from "./types";
import "./App.css";

export default function App() {
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<SessionDetail | null>(null);
  const [paths, setPaths] = useState<PathsInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const list = await api.listSessions();
      setSessions(list);
      setError(null);
      setSelectedId((prev) => {
        if (prev && list.some((s) => s.id === prev)) return prev;
        return list[0]?.id ?? null;
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void api.getPaths().then(setPaths).catch(() => undefined);
    void refresh();
    let unlisten: (() => void) | undefined;
    void listen("heimdall://sessions-updated", () => {
      void refresh();
    }).then((fn) => {
      unlisten = fn;
    });
    const id = window.setInterval(() => void refresh(), 15_000);
    return () => {
      window.clearInterval(id);
      unlisten?.();
    };
  }, [refresh]);

  useEffect(() => {
    if (!selectedId) {
      setDetail(null);
      return;
    }
    let cancelled = false;
    void api
      .getSessionDetail(selectedId)
      .then((d) => {
        if (!cancelled) setDetail(d);
      })
      .catch((e) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [selectedId, sessions]);

  async function onRescan() {
    setBusy(true);
    try {
      await api.rescan();
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark" aria-hidden />
          <div>
            <p className="brand-name">Heimdall</p>
            <p className="brand-tag">Claude Code session watch</p>
          </div>
        </div>
        <div className="sidebar-actions">
          <button type="button" onClick={() => void onRescan()} disabled={busy}>
            {busy ? "Scanning…" : "Rescan transcripts"}
          </button>
        </div>
        <SessionList
          sessions={sessions}
          selectedId={selectedId}
          onSelect={setSelectedId}
        />
        {paths && (
          <footer className="paths">
            <p>
              <span>JSONL</span> {paths.claudeProjectsDir}
            </p>
            <p>
              <span>Store</span> {paths.databasePath}
            </p>
          </footer>
        )}
      </aside>
      <main className="main">
        {error && <div className="banner error">{error}</div>}
        {!detail ? (
          <div className="empty-main">
            <h1>Waiting for sessions</h1>
            <p>
              Heimdall watches <code>~/.claude/projects/*/*.jsonl</code> and imports into a local
              SQLite store. Start Claude Code, or drop a fixture under that tree and hit Rescan.
            </p>
          </div>
        ) : (
          <SessionDetailView detail={detail} />
        )}
      </main>
    </div>
  );
}
