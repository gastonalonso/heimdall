import type { SessionDetail, SessionEvent, TokenPoint } from "./types";

/** Legacy unified timeline kinds (scripts intentionally excluded). */
export type TimelineKind =
  | "tokens"
  | "context"
  | "skill"
  | "user_prompt"
  | "subagent"
  | "tool"
  | "compaction"
  | "system_prompt"
  | "assistant_message";

export type TimelineItem = {
  id: string;
  kind: TimelineKind;
  timestampMs: number;
  timestamp: string;
  summary: string;
};

export type GanttKind =
  | "user_prompt"
  | "assistant_message"
  | "skill"
  | "subagent"
  | "tool"
  | "compaction"
  | "system_prompt";

export const GANTT_KINDS = [
  "user_prompt",
  "assistant_message",
  "skill",
  "subagent",
  "tool",
  "compaction",
  "system_prompt",
] as const satisfies readonly GanttKind[];

export type GanttBar = {
  id: string;
  kind: GanttKind;
  startMs: number;
  endMs: number;
  timestamp: string;
  summary: string;
  /** Tool started but no result yet at the playhead (bar extends to playhead). */
  inFlight?: boolean;
  isError?: boolean;
};

export type UsagePoint = {
  timestampMs: number;
  offsetSec: number;
  timeLabel: string;
  contextTokens: number;
  cumulativeOutput: number;
  cumulativeInput: number;
};

export type PlayheadActivity = {
  headline: string;
  subline: string | null;
  inFlightTools: { summary: string; toolUseId: string | null }[];
  recent: { kind: string; summary: string; timestampMs: number }[];
};

export const TIMELINE_KINDS: TimelineKind[] = [
  "tokens",
  "context",
  "skill",
  "user_prompt",
  "subagent",
  "tool",
  "assistant_message",
  "compaction",
  "system_prompt",
];

export const TIMELINE_KIND_LABEL: Record<TimelineKind, string> = {
  tokens: "Tokens",
  context: "Context",
  skill: "Skill",
  user_prompt: "Prompt",
  subagent: "Subagent",
  tool: "Tool",
  assistant_message: "Assistant",
  compaction: "Compaction",
  system_prompt: "System",
};

export const GANTT_KIND_LABEL: Record<GanttKind, string> = {
  user_prompt: TIMELINE_KIND_LABEL.user_prompt,
  assistant_message: TIMELINE_KIND_LABEL.assistant_message,
  skill: TIMELINE_KIND_LABEL.skill,
  subagent: TIMELINE_KIND_LABEL.subagent,
  tool: TIMELINE_KIND_LABEL.tool,
  compaction: TIMELINE_KIND_LABEL.compaction,
  system_prompt: TIMELINE_KIND_LABEL.system_prompt,
};

/** Playback multipliers; default is faster than real time for long sessions. */
export const PLAYBACK_SPEEDS = [10, 30, 60, 120, 300, 600] as const;
export type PlaybackSpeed = (typeof PLAYBACK_SPEEDS)[number];
export const DEFAULT_PLAYBACK_SPEED: PlaybackSpeed = 60;

const EVENT_KIND: Partial<Record<string, TimelineKind>> = {
  tokens: "tokens",
  skill: "skill",
  user_prompt: "user_prompt",
  subagent: "subagent",
  tool: "tool",
  assistant_message: "assistant_message",
  compaction: "compaction",
  system_prompt: "system_prompt",
};

const POINT_GANTT_KIND: Partial<Record<string, GanttKind>> = {
  user_prompt: "user_prompt",
  assistant_message: "assistant_message",
  skill: "skill",
  subagent: "subagent",
  compaction: "compaction",
  system_prompt: "system_prompt",
};

const ACTIVITY_EVENT_TYPES = new Set([
  "user_prompt",
  "assistant_message",
  "skill",
  "subagent",
  "tool",
  "compaction",
  "system_prompt",
]);

export function parseTimestampMs(ts?: string | null): number | null {
  if (!ts) return null;
  const ms = Date.parse(ts);
  return Number.isNaN(ms) ? null : ms;
}

function eventToItem(e: SessionEvent): TimelineItem | null {
  const kind = EVENT_KIND[e.eventType];
  if (!kind) return null;
  const timestampMs = parseTimestampMs(e.timestamp);
  if (timestampMs === null || !e.timestamp) return null;
  return {
    id: `event-${e.id}`,
    kind,
    timestampMs,
    timestamp: e.timestamp,
    summary: e.summary,
  };
}

function contextFromSample(p: TokenPoint, index: number): TimelineItem | null {
  const timestampMs = parseTimestampMs(p.timestamp);
  if (timestampMs === null || !p.timestamp) return null;
  return {
    id: `context-${p.messageId || index}`,
    kind: "context",
    timestampMs,
    timestamp: p.timestamp,
    summary: `context=${p.contextTokens.toLocaleString()}`,
  };
}

export function parseToolDetail(detailJson: string): {
  resultTimestamp: string | null;
  isError: boolean;
  toolUseId: string | null;
  name: string | null;
} {
  try {
    const d = JSON.parse(detailJson) as {
      result_timestamp?: string;
      is_error?: boolean;
      tool_use_id?: string;
      name?: string;
    };
    return {
      resultTimestamp: d.result_timestamp ?? null,
      isError: d.is_error === true,
      toolUseId: d.tool_use_id ?? null,
      name: d.name ?? null,
    };
  } catch {
    return { resultTimestamp: null, isError: false, toolUseId: null, name: null };
  }
}

/** Gantt bars for prompts, assistant text, skills, subagents, tools (spans), and markers. */
export function buildGanttBars(detail: SessionDetail, playheadMs: number): GanttBar[] {
  const bars: GanttBar[] = [];

  for (const e of detail.events) {
    const kind = POINT_GANTT_KIND[e.eventType];
    if (!kind) continue;
    const startMs = parseTimestampMs(e.timestamp);
    if (startMs === null || !e.timestamp) continue;
    bars.push({
      id: `event-${e.id}`,
      kind,
      startMs,
      endMs: startMs,
      timestamp: e.timestamp,
      summary: e.summary,
    });
  }

  for (const e of detail.tools) {
    const startMs = parseTimestampMs(e.timestamp);
    if (startMs === null || !e.timestamp) continue;
    const meta = parseToolDetail(e.detailJson);
    const resultMs = parseTimestampMs(meta.resultTimestamp);
    let endMs = resultMs ?? startMs;
    let inFlight = false;
    if (resultMs === null && playheadMs > startMs) {
      endMs = playheadMs;
      inFlight = true;
    }
    bars.push({
      id: `tool-${e.id}`,
      kind: "tool",
      startMs,
      endMs: Math.max(startMs, endMs),
      timestamp: e.timestamp,
      summary: e.summary,
      inFlight,
      isError: meta.isError,
    });
  }

  bars.sort((a, b) => {
    if (a.startMs !== b.startMs) return a.startMs - b.startMs;
    return a.id.localeCompare(b.id);
  });

  return bars;
}

/** @deprecated use buildGanttBars */
export function buildGanttItems(detail: SessionDetail): TimelineItem[] {
  return buildGanttBars(detail, Number.MAX_SAFE_INTEGER)
    .filter((b) => b.kind !== "tool")
    .map((b) => ({
      id: b.id,
      kind: b.kind as TimelineKind,
      timestampMs: b.startMs,
      timestamp: b.timestamp,
      summary: b.summary,
    }));
}

export function sessionTimeBounds(detail: SessionDetail): {
  startMs: number;
  endMs: number;
} | null {
  const times: number[] = [];
  for (const p of detail.tokenSeries) {
    const ms = parseTimestampMs(p.timestamp);
    if (ms !== null) times.push(ms);
  }
  for (const e of detail.events) {
    if (!POINT_GANTT_KIND[e.eventType]) continue;
    const ms = parseTimestampMs(e.timestamp);
    if (ms !== null) times.push(ms);
  }
  for (const e of detail.tools) {
    const startMs = parseTimestampMs(e.timestamp);
    if (startMs !== null) times.push(startMs);
    const resultMs = parseTimestampMs(parseToolDetail(e.detailJson).resultTimestamp);
    if (resultMs !== null) times.push(resultMs);
  }
  if (times.length === 0) return null;
  return { startMs: Math.min(...times), endMs: Math.max(...times) };
}

export function buildUsageSeries(detail: SessionDetail, startMs: number): UsagePoint[] {
  const points: UsagePoint[] = [];
  let cumulativeInput = 0;
  const sorted = [...detail.tokenSeries].sort((a, b) => {
    const am = parseTimestampMs(a.timestamp) ?? 0;
    const bm = parseTimestampMs(b.timestamp) ?? 0;
    return am - bm;
  });
  for (const p of sorted) {
    const timestampMs = parseTimestampMs(p.timestamp);
    if (timestampMs === null) continue;
    cumulativeInput += p.inputTokens;
    points.push({
      timestampMs,
      offsetSec: (timestampMs - startMs) / 1000,
      timeLabel: formatAxisTime(timestampMs),
      contextTokens: p.contextTokens,
      cumulativeOutput: p.cumulativeOutput,
      cumulativeInput,
    });
  }
  return points;
}

/** Target vertices across the full session span (real samples are always included). */
const USAGE_CHART_STEPS = 120;

/**
 * Linear interpolation of usage onto a regular time grid, plus every real sample
 * and the playhead. Converts sparse step-like token samples into a continuous
 * line that still passes through measured points.
 */
export function densifyUsageSeries(
  series: UsagePoint[],
  startMs: number,
  spanMs: number,
  playheadMs: number,
): UsagePoint[] {
  if (series.length === 0) return [];
  const endMs = startMs + Math.max(0, spanMs);
  const until = clampPlayhead(playheadMs, startMs, endMs === startMs ? playheadMs : endMs);
  const step = Math.max(250, Math.floor(Math.max(spanMs, 1) / USAGE_CHART_STEPS));

  const times = new Set<number>();
  times.add(startMs);
  times.add(until);
  for (const p of series) {
    if (p.timestampMs >= startMs && p.timestampMs <= until) times.add(p.timestampMs);
  }
  if (spanMs > 0) {
    for (let t = startMs + step; t < until; t += step) times.add(t);
  }

  return [...times]
    .sort((a, b) => a - b)
    .map((t) => interpolateUsageAt(series, startMs, t));
}

export function interpolateUsageAt(
  series: UsagePoint[],
  startMs: number,
  timestampMs: number,
): UsagePoint {
  const origin: UsagePoint = {
    timestampMs: startMs,
    offsetSec: 0,
    timeLabel: formatAxisTime(startMs),
    contextTokens: 0,
    cumulativeOutput: 0,
    cumulativeInput: 0,
  };
  if (series.length === 0) {
    return { ...origin, timestampMs, offsetSec: (timestampMs - startMs) / 1000, timeLabel: formatAxisTime(timestampMs) };
  }

  let prev = origin;
  if (timestampMs <= series[0].timestampMs) {
    const next = series[0];
    return lerpUsage(prev, next, timestampMs, startMs);
  }

  for (let i = 0; i < series.length; i++) {
    const cur = series[i];
    if (timestampMs === cur.timestampMs) return remapUsage(cur, startMs, timestampMs);
    if (timestampMs < cur.timestampMs) {
      return lerpUsage(prev, cur, timestampMs, startMs);
    }
    prev = cur;
  }
  return remapUsage(prev, startMs, timestampMs);
}

function remapUsage(p: UsagePoint, startMs: number, timestampMs: number): UsagePoint {
  return {
    ...p,
    timestampMs,
    offsetSec: (timestampMs - startMs) / 1000,
    timeLabel: formatAxisTime(timestampMs),
  };
}

function lerpUsage(a: UsagePoint, b: UsagePoint, timestampMs: number, startMs: number): UsagePoint {
  const span = b.timestampMs - a.timestampMs;
  const t = span === 0 ? 1 : (timestampMs - a.timestampMs) / span;
  const u = Math.min(1, Math.max(0, t));
  return {
    timestampMs,
    offsetSec: (timestampMs - startMs) / 1000,
    timeLabel: formatAxisTime(timestampMs),
    contextTokens: a.contextTokens + (b.contextTokens - a.contextTokens) * u,
    cumulativeOutput: a.cumulativeOutput + (b.cumulativeOutput - a.cumulativeOutput) * u,
    cumulativeInput: a.cumulativeInput + (b.cumulativeInput - a.cumulativeInput) * u,
  };
}

export function buildPlayheadActivity(detail: SessionDetail, playheadMs: number): PlayheadActivity {
  const recent: PlayheadActivity["recent"] = [];
  for (const e of detail.events) {
    if (!ACTIVITY_EVENT_TYPES.has(e.eventType)) continue;
    const timestampMs = parseTimestampMs(e.timestamp);
    if (timestampMs === null || timestampMs > playheadMs) continue;
    recent.push({
      kind: e.eventType,
      summary: e.summary,
      timestampMs,
    });
  }
  recent.sort((a, b) => b.timestampMs - a.timestampMs);

  const inFlightTools: PlayheadActivity["inFlightTools"] = [];
  for (const e of detail.tools) {
    const startMs = parseTimestampMs(e.timestamp);
    if (startMs === null || startMs > playheadMs) continue;
    const meta = parseToolDetail(e.detailJson);
    const endMs = parseTimestampMs(meta.resultTimestamp);
    if (endMs !== null && endMs <= playheadMs) continue;
    inFlightTools.push({
      summary: e.summary,
      toolUseId: meta.toolUseId,
    });
  }

  let headline = "Waiting for session activity";
  let subline: string | null = null;

  if (inFlightTools.length > 0) {
    headline =
      inFlightTools.length === 1
        ? `Tool running: ${inFlightTools[0].summary}`
        : `${inFlightTools.length} tools in flight`;
    subline = inFlightTools.length === 1 ? "Result not recorded yet at this time" : inFlightTools[0].summary;
  } else if (recent.length > 0) {
    const top = recent[0];
    headline = `${formatActivityKind(top.kind)}: ${top.summary}`;
    const assistant = recent.find((r) => r.kind === "assistant_message");
    if (assistant && assistant.timestampMs === top.timestampMs) {
      subline = assistant.summary;
    } else if (top.kind === "assistant_message") {
      subline = top.summary;
    } else {
      const latestAssistant = recent.find((r) => r.kind === "assistant_message");
      subline = latestAssistant ? `Assistant: ${truncatePreview(latestAssistant.summary, 120)}` : null;
    }
  }

  return {
    headline: truncatePreview(headline, 200),
    subline: subline ? truncatePreview(subline, 240) : null,
    inFlightTools,
    recent: recent.slice(0, 6),
  };
}

function formatActivityKind(eventType: string): string {
  return TIMELINE_KIND_LABEL[eventType as TimelineKind] ?? eventType;
}

function truncatePreview(s: string, max: number): string {
  if (s.length <= max) return s;
  return `${s.slice(0, max - 1)}…`;
}

function formatAxisTime(ms: number): string {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

export function ganttBarVisible(bar: GanttBar, playheadMs: number): boolean {
  return bar.startMs <= playheadMs;
}

export function visibleGanttCount(bars: GanttBar[], playheadMs: number): number {
  return bars.filter((b) => ganttBarVisible(b, playheadMs)).length;
}

/**
 * Build a unified, timestamp-sorted timeline from persisted session detail.
 * Context points come from token_samples.context_tokens; other kinds from events.
 */
export function buildTimeline(detail: SessionDetail): TimelineItem[] {
  const items: TimelineItem[] = [];

  for (const e of detail.events) {
    const item = eventToItem(e);
    if (item) items.push(item);
  }

  detail.tokenSeries.forEach((p, i) => {
    const item = contextFromSample(p, i);
    if (item) items.push(item);
  });

  items.sort((a, b) => {
    if (a.timestampMs !== b.timestampMs) return a.timestampMs - b.timestampMs;
    return a.id.localeCompare(b.id);
  });

  return items;
}

export function timelineBounds(items: TimelineItem[]): {
  startMs: number;
  endMs: number;
} | null {
  if (items.length === 0) return null;
  return {
    startMs: items[0].timestampMs,
    endMs: items[items.length - 1].timestampMs,
  };
}

export function visibleThrough(items: TimelineItem[], playheadMs: number): TimelineItem[] {
  return items.filter((i) => i.timestampMs <= playheadMs);
}

export function visibleCount(items: TimelineItem[], playheadMs: number): number {
  let lo = 0;
  let hi = items.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (items[mid].timestampMs <= playheadMs) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

export function clampPlayhead(playheadMs: number, startMs: number, endMs: number): number {
  if (endMs < startMs) return startMs;
  return Math.min(endMs, Math.max(startMs, playheadMs));
}

/**
 * Exponential ease of a displayed playhead toward a target (wall-clock dt / tau).
 * Large jumps (scrub across much of the span) use a shorter tau so the chart
 * does not feel laggy.
 */
export function stepSmoothedPlayhead(
  currentMs: number,
  targetMs: number,
  dtMs: number,
  tauMs: number,
  spanMs = 0,
): number {
  const err = targetMs - currentMs;
  if (!Number.isFinite(err) || Math.abs(err) < 1) return targetMs;
  let tau = Math.max(16, tauMs);
  if (spanMs > 0 && Math.abs(err) > spanMs * 0.2) {
    tau = Math.max(16, tau / 3);
  }
  const k = 1 - Math.exp(-Math.max(0, dtMs) / tau);
  return currentMs + err * k;
}

export function formatClock(ms: number): string {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleString();
}

export function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) return `${h}h ${m}m ${s}s`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}