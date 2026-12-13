import type { ModelCost, SessionDetail as Detail, SessionEvent } from "../types";
import { ContextChart, TokenChart } from "./MetricChart";

const usd = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

function formatUsd(value: number | null | undefined): string {
  if (value == null || Number.isNaN(value)) return "—";
  return usd.format(value);
}

function formatTokens(value: number): string {
  return value.toLocaleString();
}

function CostTable({ models }: { models: ModelCost[] }) {
  const showTtl = models.some(
    (m) => m.cacheCreation5mTokens > 0 || m.cacheCreation1hTokens > 0,
  );
  const showThinking = models.some((m) => m.thinkingTokens > 0);
  return (
    <section className="panel cost-panel">
      <header className="panel-head">
        <h3>Cost by model</h3>
        <span>{models.length}</span>
      </header>
      {models.length === 0 ? (
        <p className="muted pad">No cost-state recorded for this session.</p>
      ) : (
        <div className="cost-table-wrap">
          <table className="cost-table">
            <thead>
              <tr>
                <th>Model</th>
                <th>Cost</th>
                <th>Input</th>
                <th>Output</th>
                {showThinking ? <th>Thinking</th> : null}
                <th>Cache read</th>
                <th>Cache write</th>
                {showTtl ? <th>Cache 5m</th> : null}
                {showTtl ? <th>Cache 1h</th> : null}
              </tr>
            </thead>
            <tbody>
              {models.map((m) => (
                <tr key={m.model}>
                  <td className="cost-model">{m.model}</td>
                  <td>{formatUsd(m.costUsd)}</td>
                  <td>{formatTokens(m.inputTokens)}</td>
                  <td>{formatTokens(m.outputTokens)}</td>
                  {showThinking ? <td>{formatTokens(m.thinkingTokens)}</td> : null}
                  <td>{formatTokens(m.cacheReadTokens)}</td>
                  <td>{formatTokens(m.cacheCreationTokens)}</td>
                  {showTtl ? <td>{formatTokens(m.cacheCreation5mTokens)}</td> : null}
                  {showTtl ? <td>{formatTokens(m.cacheCreation1hTokens)}</td> : null}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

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
            <dt>Cost</dt>
            <dd>{formatUsd(s.totalCostUsd)}</dd>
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

      {s.hasUnknownModelCost ? (
        <p className="muted pad cost-unknown">
          Claude marked this snapshot as having unknown model cost.
        </p>
      ) : null}

      <CostTable models={detail.modelCosts ?? []} />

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
