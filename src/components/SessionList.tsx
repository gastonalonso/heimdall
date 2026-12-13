import type { SessionSummary } from "../types";

function fmtTokens(n: number) {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

function when(s?: string | null) {
  if (!s) return "—";
  const d = new Date(s);
  if (Number.isNaN(d.getTime())) return s;
  return d.toLocaleString();
}

export function SessionList({
  sessions,
  selectedId,
  onSelect,
  onPlayTimeline,
}: {
  sessions: SessionSummary[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onPlayTimeline: (id: string) => void;
}) {
  const live = sessions.filter((s) => s.isLive);
  const hist = sessions.filter((s) => !s.isLive);

  const renderGroup = (label: string, items: SessionSummary[]) => (
    <section className="session-group">
      <header className="session-group-head">
        <h2>{label}</h2>
        <span>{items.length}</span>
      </header>
      {items.length === 0 ? (
        <p className="muted pad">None yet.</p>
      ) : (
        <ul className="session-list">
          {items.map((s) => (
            <li key={s.id} className="session-list-item">
              <button
                type="button"
                className={`session-row${selectedId === s.id ? " active" : ""}`}
                onClick={() => onSelect(s.id)}
              >
                <div className="session-row-top">
                  <span className={`pulse${s.isLive ? " on" : ""}`} aria-hidden />
                  <strong>{s.title || s.id.slice(0, 8)}</strong>
                </div>
                <div className="session-row-meta">
                  <span>{s.cwd || s.projectSlug}</span>
                  <span>{when(s.endedAt || s.startedAt)}</span>
                </div>
                <div className="session-row-stats">
                  <span>{s.userPromptCount} prompts</span>
                  <span>{fmtTokens(s.totalOutputTokens)} out</span>
                  <span>{s.subagentCount} agents</span>
                </div>
              </button>
              <button
                type="button"
                className="session-play"
                aria-label={`Replay timeline for ${s.title || s.id.slice(0, 8)}`}
                title="Replay timeline"
                onClick={(e) => {
                  e.stopPropagation();
                  onPlayTimeline(s.id);
                }}
              >
                <PlayIcon />
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );

  return (
    <div className="session-pane">
      {renderGroup("Live", live)}
      {renderGroup("History", hist)}
    </div>
  );
}

function PlayIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden>
      <path d="M8 5.14v13.72a1 1 0 0 0 1.5.86l11-6.86a1 1 0 0 0 0-1.72l-11-6.86a1 1 0 0 0-1.5.86Z" />
    </svg>
  );
}
