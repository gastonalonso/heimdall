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
}: {
  sessions: SessionSummary[];
  selectedId: string | null;
  onSelect: (id: string) => void;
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
            <li key={s.id}>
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
