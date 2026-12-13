import type { SessionDetail as Detail, SessionEvent } from "../types";
import { ContextChart, TokenChart } from "./MetricChart";

function toolStatus(detailJson: string): string | null {
  try {
    const detail = JSON.parse(detailJson) as {
      is_error?: boolean;
      result_timestamp?: string;
    };
    if (detail.is_error === true) return "error";
    if (detail.result_timestamp) return "done";
    return null;
  } catch {
    return null;
  }
}

function EventList({
  title,
  items,
  showToolStatus = false,
}: {
  title: string;
  items: SessionEvent[];
  showToolStatus?: boolean;
}) {
  return (
    <section className="panel">
      <header className="panel-head">
        <h3>{title}</h3>
        <span>{items.length}</span>
      </header>
      {items.length === 0 ? (
        <p className="muted pad">None recorded.</p>
      ) : (
        <ul className="event-list">
          {items.map((e) => {
            const status = showToolStatus ? toolStatus(e.detailJson) : null;
            return (
              <li key={e.id}>
                <time>{e.timestamp ? new Date(e.timestamp).toLocaleString() : "—"}</time>
                <p>
                  {e.summary || "Tool"}
                  {status ? <span className="tool-status"> · {status}</span> : null}
                </p>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

export function SessionDetailView({ detail }: { detail: Detail }) {
  const s = detail.session;
  return (
    <div className="detail">
      <header className="detail-hero">
        <div>
          <p className="eyebrow">{s.isLive ? "Live session" : "Historical session"}</p>
          <h2>{s.title}</h2>
          <p className="detail-sub">
            {s.cwd || s.projectSlug}
            {s.model ? ` · ${s.model}` : ""}
            {s.gitBranch ? ` · ${s.gitBranch}` : ""}
          </p>
        </div>
        <dl className="stat-grid">
          <div>
            <dt>User prompts</dt>
            <dd>{s.userPromptCount}</dd>
          </div>
          <div>
            <dt>Skills</dt>
            <dd>{s.skillCount}</dd>
          </div>
          <div>
            <dt>Subagents</dt>
            <dd>{s.subagentCount}</dd>
          </div>
          <div>
            <dt>Compactions</dt>
            <dd>{s.compactionCount}</dd>
          </div>
          <div>
            <dt>Output tokens</dt>
            <dd>{s.totalOutputTokens.toLocaleString()}</dd>
          </div>
          <div>
            <dt>Input tokens</dt>
            <dd>{s.totalInputTokens.toLocaleString()}</dd>
          </div>
        </dl>
      </header>

      <div className="charts">
        <section className="panel">
          <header className="panel-head">
            <h3>Token usage over time</h3>
          </header>
          <div className="chart-body">
            <TokenChart series={detail.tokenSeries} />
          </div>
        </section>
        <section className="panel">
          <header className="panel-head">
            <h3>Context usage over time</h3>
          </header>
          <div className="chart-body">
            <ContextChart series={detail.tokenSeries} />
          </div>
          {detail.compactions.length > 0 && (
            <p className="compaction-note">
              {detail.compactions.length} compaction
              {detail.compactions.length === 1 ? "" : "s"} recorded
              {detail.compactions[0]?.timestamp
                ? ` · first at ${new Date(detail.compactions[0].timestamp).toLocaleString()}`
                : ""}
            </p>
          )}
        </section>
      </div>

      <div className="detail-grid">
        <EventList title="System prompts" items={detail.systemPrompts} />
        <EventList title="User prompts" items={detail.userPrompts} />
        <EventList title="Skills invoked" items={detail.skills} />
        <EventList title="Subagents spawned" items={detail.subagents} />
        <EventList title="Tools invoked" items={detail.tools} showToolStatus />
      </div>
    </div>
  );
}
