import type { SessionDetail, SessionEvent, TokenPoint } from "./types";

/** In-scope timeline kinds (scripts intentionally excluded). */
export type TimelineKind = "tokens" | "context" | "skill" | "user_prompt" | "subagent";

export type TimelineItem = {
  id: string;
  kind: TimelineKind;
  timestampMs: number;
  timestamp: string;
  summary: string;
};

export const TIMELINE_KINDS: TimelineKind[] = [
  "tokens",
  "context",
  "skill",
  "user_prompt",
  "subagent",
];

export const TIMELINE_KIND_LABEL: Record<TimelineKind, string> = {
  tokens: "Tokens",
  context: "Context",
  skill: "Skill",
  user_prompt: "Prompt",
  subagent: "Subagent",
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
};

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

/** Items whose timestamp is at or before the playhead. */
export function visibleThrough(items: TimelineItem[], playheadMs: number): TimelineItem[] {
  return items.filter((i) => i.timestampMs <= playheadMs);
}

/** Count of items with timestampMs <= playhead, assuming items are sorted. */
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
