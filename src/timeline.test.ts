/**
 * Run: node --experimental-strip-types --test src/timeline.test.ts
 */
import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  buildGanttBars,
  buildGanttItems,
  buildPlayheadActivity,
  buildTimeline,
  buildUsageSeries,
  clampPlayhead,
  densifyUsageSeries,
  interpolateUsageAt,
  stepSmoothedPlayhead,
  parseTimestampMs,
  sessionTimeBounds,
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
    assistantMessages: [],
    ...partial,
  };
}

describe("timeline", () => {
  it("parses ISO timestamps", () => {
    assert.equal(parseTimestampMs("2026-01-01T00:00:00.000Z"), Date.parse("2026-01-01T00:00:00.000Z"));
    assert.equal(parseTimestampMs(null), null);
    assert.equal(parseTimestampMs("not-a-date"), null);
  });

  it("builds sorted timeline items and skips scripts", () => {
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
      [
        "system_prompt",
        "user_prompt",
        "skill",
        "subagent",
        "context",
        "tokens",
        "compaction",
      ],
    );
    assert.equal(items.filter((i) => i.kind === "context").length, 1);
    assert.equal(items.filter((i) => i.kind === "tokens").length, 1);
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

  it("builds gantt lanes without token/context rows", () => {
    const gantt = buildGanttItems(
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
            eventType: "tokens",
            summary: "tok",
            timestamp: "2026-01-01T00:00:01.000Z",
          }),
          event({
            id: 3,
            eventType: "skill",
            summary: "skill",
            timestamp: "2026-01-01T00:00:02.000Z",
          }),
        ],
        tokenSeries: [
          token({
            messageId: "m1",
            contextTokens: 10,
            cumulativeOutput: 5,
            timestamp: "2026-01-01T00:00:03.000Z",
          }),
        ],
      }),
    );
    assert.deepEqual(
      gantt.map((g) => g.kind),
      ["user_prompt", "skill"],
    );
  });

  it("session bounds span tokens and gantt events", () => {
    const d = detail({
      events: [
        event({
          id: 1,
          eventType: "user_prompt",
          summary: "a",
          timestamp: "2026-01-01T00:01:00.000Z",
        }),
      ],
      tokenSeries: [
        token({
          messageId: "m1",
          contextTokens: 10,
          cumulativeOutput: 5,
          timestamp: "2026-01-01T00:00:00.000Z",
        }),
        token({
          messageId: "m2",
          contextTokens: 20,
          cumulativeOutput: 15,
          timestamp: "2026-01-01T00:02:00.000Z",
        }),
      ],
    });
    const bounds = sessionTimeBounds(d);
    assert.ok(bounds);
    assert.equal(bounds!.startMs, Date.parse("2026-01-01T00:00:00.000Z"));
    assert.equal(bounds!.endMs, Date.parse("2026-01-01T00:02:00.000Z"));
    const usage = buildUsageSeries(d, bounds!.startMs);
    assert.equal(usage.length, 2);
    assert.equal(usage[1].contextTokens, 20);
    assert.equal(usage[1].offsetSec, 120);
    assert.equal(usage[1].cumulativeInput, 0);

    const mid = Date.parse("2026-01-01T00:01:00.000Z");
    const lerp = interpolateUsageAt(usage, bounds!.startMs, mid);
    assert.equal(lerp.contextTokens, 15);
    assert.equal(lerp.cumulativeOutput, 10);

    const dense = densifyUsageSeries(usage, bounds!.startMs, bounds!.endMs - bounds!.startMs, mid);
    assert.ok(dense.length > 2);
    assert.equal(dense[0].timestampMs, bounds!.startMs);
    assert.equal(dense[dense.length - 1].timestampMs, mid);
    const atSample = dense.find((p) => p.timestampMs === usage[0].timestampMs);
    assert.ok(atSample);
    assert.equal(atSample!.contextTokens, 10);
  });

  it("eases a displayed playhead toward the target", () => {
    const mid = stepSmoothedPlayhead(0, 1000, 50, 80);
    assert.ok(mid > 0 && mid < 1000);
    assert.equal(stepSmoothedPlayhead(999.5, 1000, 16, 80), 1000);
    const jump = stepSmoothedPlayhead(0, 10_000, 16, 95, 10_000);
    const slow = stepSmoothedPlayhead(0, 10_000, 16, 95, 1_000_000);
    assert.ok(jump > slow);
  });

  it("tool gantt bars span start to result and show in-flight at playhead", () => {
    const d = detail({
      events: [],
      tools: [
        event({
          id: 10,
          eventType: "tool",
          summary: "Bash: npm test",
          timestamp: "2026-01-01T00:00:01.000Z",
          detailJson: JSON.stringify({
            name: "Bash",
            tool_use_id: "tu1",
            result_timestamp: "2026-01-01T00:00:03.000Z",
          }),
        }),
        event({
          id: 11,
          eventType: "tool",
          summary: "Read: /tmp/x",
          timestamp: "2026-01-01T00:00:04.000Z",
          detailJson: JSON.stringify({ name: "Read", tool_use_id: "tu2" }),
        }),
      ],
    });
    const mid = Date.parse("2026-01-01T00:00:02.000Z");
    const bars = buildGanttBars(d, mid);
    const bash = bars.find((b) => b.summary.startsWith("Bash"));
    assert.ok(bash);
    assert.equal(bash!.endMs, Date.parse("2026-01-01T00:00:03.000Z"));

    const activity = buildPlayheadActivity(d, mid);
    assert.equal(activity.inFlightTools.length, 1);
    assert.match(activity.headline, /Tool running/);

    const late = Date.parse("2026-01-01T00:00:04.500Z");
    const lateBars = buildGanttBars(d, late);
    const read = lateBars.find((b) => b.summary.startsWith("Read"));
    assert.ok(read);
    assert.equal(read!.inFlight, true);
    assert.equal(read!.endMs, late);

    const bounds = sessionTimeBounds(d);
    assert.equal(bounds!.endMs, Date.parse("2026-01-01T00:00:04.000Z"));
  });
});
