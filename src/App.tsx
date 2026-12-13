import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { api } from "./api";
import { SessionDetailView } from "./components/SessionDetail";
import { SessionList } from "./components/SessionList";
import { SettingsView } from "./components/SettingsView";
import { TimelineView } from "./components/TimelineView";
import {
  filterSessionsByDirectory,
  loadUncheckedDirectories,
  saveUncheckedDirectories,
  setDirectoryChecked,
} from "./directoryFilter";
import type { PathsInfo, SessionDetail, SessionSummary } from "./types";
import "./App.css";

type MainView = "session" | "settings" | "timeline";

export default function App() {
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<SessionDetail | null>(null);
  const [paths, setPaths] = useState<PathsInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [view, setView] = useState<MainView>("session");
  const [uncheckedDirs, setUncheckedDirs] = useState<Set<string>>(() => loadUncheckedDirectories());

  const visibleSessions = filterSessionsByDirectory(sessions, uncheckedDirs);

  const refresh = useCallback(async () => {
    try {
      const list = await api.listSessions();
      setSessions(list);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    setSelectedId((prev) => {
      if (prev && visibleSessions.some((s) => s.id === prev)) return prev;
      return visibleSessions[0]?.id ?? null;
    });
  }, [visibleSessions]);

  function onToggleDirectory(directory: string, checked: boolean) {
    setUncheckedDirs((prev) => {
      const next = setDirectoryChecked(directory, checked, prev);
      saveUncheckedDirectories(next);
      return next;
    });
  }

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

  function openSession(id: string) {
    setSelectedId(id);
    setView("session");
  }

  function openTimeline(id: string) {
    setSelectedId(id);
    setView("timeline");
  }

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark" aria-hidden />
          <div className="brand-copy">
            <p className="brand-name">Heimdall</p>
            <p className="brand-tag">Claude Code session watch</p>
          </div>
          <button
            type="button"
            className={`icon-btn${view === "settings" ? " active" : ""}`}
            aria-label="Settings"
            aria-pressed={view === "settings"}
            title="Settings"
            onClick={() => setView((v) => (v === "settings" ? "session" : "settings"))}
          >
            <GearIcon />
          </button>
        </div>
        <div className="sidebar-actions">
          <button type="button" onClick={() => void onRescan()} disabled={busy}>
            {busy ? "Scanning…" : "Rescan transcripts"}
          </button>
        </div>
        <SessionList
          sessions={visibleSessions}
          selectedId={view === "session" || view === "timeline" ? selectedId : null}
          onSelect={openSession}
          onPlayTimeline={openTimeline}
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
        {view === "settings" ? (
          <SettingsView
            sessions={sessions}
            unchecked={uncheckedDirs}
            onToggle={onToggleDirectory}
            onBack={() => setView("session")}
          />
        ) : view === "timeline" && detail ? (
          <TimelineView detail={detail} onBack={() => setView("session")} />
        ) : !detail ? (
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

function GearIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden>
      <path
        d="M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z"
        stroke="currentColor"
        strokeWidth="1.6"
      />
      <path
        d="M19.4 13a7.7 7.7 0 0 0 .05-2l2.05-1.55-2-3.46-2.4.95a7.9 7.9 0 0 0-1.73-1L15 3.5h-6l-.37 2.44a7.9 7.9 0 0 0-1.73 1l-2.4-.95-2 3.46L4.55 11a7.7 7.7 0 0 0 0 2l-2.05 1.55 2 3.46 2.4-.95a7.9 7.9 0 0 0 1.73 1L9 20.5h6l.37-2.44a7.9 7.9 0 0 0 1.73-1l2.4.95 2-3.46L19.4 13Z"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinejoin="round"
      />
    </svg>
  );
}
