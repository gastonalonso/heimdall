/**
 * Run: node --experimental-strip-types --test src/timeline.test.ts
 */
import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  buildTimeline,
  clampPlayhead,
  parseTimestampMs,
  timelineBounds,
  visibleCount,
  visibleThrough,
} from "./timeline.ts";
import type { SessionDetail, SessionEvent, SessionSummary, TokenPoint } from "./types.ts";

function summary(partial: Partial<SessionSummary> = {}): SessionSummary {
  return {
    id: "s1",
    projectSlug: "-test",
    title: "Test",
    isLive: false,
    userPromptCount: 0,
    skillCount: 0,
    subagentCount: 0,
    compactionCount: 0,
    totalInputTokens: 0,
    totalOutputTokens: 0,
    totalCacheReadTokens: 0,
    totalCacheCreationTokens: 0,
    sourcePath: "/tmp/s1.jsonl",
    ...partial,
  };
}

function event(
  partial: Pick<SessionEvent, "id" | "eventType" | "summary"> & Partial<SessionEvent>,
): SessionEvent {
  return {
    sessionId: "s1",
    detailJson: "{}",
    timestamp: null,
    ...partial,
  };
}

function token(
  partial: Pick<TokenPoint, "messageId" | "contextTokens"> & Partial<TokenPoint>,
): TokenPoint {
  return {
    inputTokens: 0,
    outputTokens: 0,
    cacheReadTokens: 0,
    cacheCreationTokens: 0,
    cumulativeOutput: 0,
    timestamp: null,
    ...partial,
  };
}

function detail(partial: Partial<SessionDetail> = {}): SessionDetail {
  return {
    session: summary(),
    events: [],
    tokenSeries: [],
    modelCosts: [],
    systemPrompts: [],
    userPrompts: [],
    skills: [],
    subagents: [],
    compactions: [],
    tools: [],
    ...partial,
  };
}

describe("timeline", () => {
  it("parses ISO timestamps", () => {
    assert.equal(parseTimestampMs("2026-01-01T00:00:00.000Z"), Date.parse("2026-01-01T00:00:00.000Z"));
    assert.equal(parseTimestampMs(null), null);
    assert.equal(parseTimestampMs("not-a-date"), null);
  });

  it("builds sorted in-scope items and skips scripts/system/compaction", () => {
    const items = buildTimeline(
      detail({
        events: [
          event({
            id: 1,
            eventType: "user_prompt",
            summary: "hello",
            timestamp: "2026-01-01T00:00:02.000Z",
          }),
          event({
            id: 2,
            eventType: "skill",
            summary: "planner",
            timestamp: "2026-01-01T00:00:03.000Z",
          }),
          event({
            id: 3,
            eventType: "subagent",
            summary: "Explore",
            timestamp: "2026-01-01T00:00:04.000Z",
          }),
          event({
            id: 4,
            eventType: "tokens",
            summary: "in=10 out=5 ctx=20",
            timestamp: "2026-01-01T00:00:05.000Z",
          }),
          event({
            id: 5,
            eventType: "system_prompt",
            summary: "sys",
            timestamp: "2026-01-01T00:00:01.000Z",
          }),
          event({
            id: 6,
            eventType: "compaction",
            summary: "compact",
            timestamp: "2026-01-01T00:00:06.000Z",
          }),
          event({
            id: 7,
            eventType: "script",
            summary: "bash",
            timestamp: "2026-01-01T00:00:07.000Z",
          }),
        ],
        tokenSeries: [
          token({
            messageId: "m1",
            contextTokens: 20,
            timestamp: "2026-01-01T00:00:05.000Z",
          }),
        ],
      }),
    );

    assert.deepEqual(
      items.map((i) => i.kind),
      ["user_prompt", "skill", "subagent", "context", "tokens"],
    );
    assert.equal(items.filter((i) => i.kind === "context").length, 1);
    assert.equal(items.filter((i) => i.kind === "tokens").length, 1);
    assert.ok(!items.some((i) => (i.kind as string) === "system_prompt"));
    assert.ok(!items.some((i) => (i.kind as string) === "compaction"));
    assert.ok(!items.some((i) => (i.kind as string) === "script"));
  });

  it("skips events without parseable timestamps", () => {
    const items = buildTimeline(
      detail({
        events: [
          event({ id: 1, eventType: "user_prompt", summary: "x", timestamp: null }),
          event({ id: 2, eventType: "skill", summary: "y", timestamp: "bad" }),
        ],
      }),
    );
    assert.equal(items.length, 0);
  });

  it("computes bounds and scrub visibility", () => {
    const items = buildTimeline(
      detail({
        events: [
          event({
            id: 1,
            eventType: "user_prompt",
            summary: "a",
            timestamp: "2026-01-01T00:00:00.000Z",
          }),
          event({
            id: 2,
            eventType: "skill",
            summary: "b",
            timestamp: "2026-01-01T00:01:00.000Z",
          }),
          event({
            id: 3,
            eventType: "subagent",
            summary: "c",
            timestamp: "2026-01-01T00:02:00.000Z",
          }),
        ],
      }),
    );
    const bounds = timelineBounds(items);
    assert.ok(bounds);
    assert.equal(bounds.startMs, Date.parse("2026-01-01T00:00:00.000Z"));
    assert.equal(bounds.endMs, Date.parse("2026-01-01T00:02:00.000Z"));

    const mid = Date.parse("2026-01-01T00:01:00.000Z");
    assert.equal(visibleCount(items, mid), 2);
    assert.deepEqual(
      visibleThrough(items, mid).map((i) => i.summary),
      ["a", "b"],
    );
    assert.equal(clampPlayhead(mid - 10_000_000, bounds.startMs, bounds.endMs), bounds.startMs);
    assert.equal(clampPlayhead(mid + 10_000_000, bounds.startMs, bounds.endMs), bounds.endMs);
  });
});
