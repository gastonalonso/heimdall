import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import {
  DEFAULT_PLAYBACK_SPEED,
  GANTT_KIND_LABEL,
  GANTT_KINDS,
  PLAYBACK_SPEEDS,
  buildGanttBars,
  buildPlayheadActivity,
  buildUsageSeries,
  clampPlayhead,
  formatClock,
  formatDuration,
  sessionTimeBounds,
  visibleGanttCount,
  type PlaybackSpeed,
} from "../timeline";
import type { SessionDetail } from "../types";
import { TimelineActivityRow } from "./TimelineActivityRow";
import { TimelineGantt } from "./TimelineGantt";
import { TimelineUsageChart } from "./TimelineUsageChart";

export function TimelineView({
  detail,
  onBack,
}: {
  detail: SessionDetail;
  onBack: () => void;
}) {
  const bounds = useMemo(() => sessionTimeBounds(detail), [detail]);
  const startMs = bounds?.startMs ?? 0;
  const endMs = bounds?.endMs ?? 0;
  const spanMs = Math.max(0, endMs - startMs);
  const usageSeries = useMemo(
    () => (bounds ? buildUsageSeries(detail, startMs) : []),
    [detail, bounds, startMs],
  );

  const [playheadMs, setPlayheadMs] = useState(startMs);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<PlaybackSpeed>(DEFAULT_PLAYBACK_SPEED);
  const lastTick = useRef<number | null>(null);

  useEffect(() => {
    setPlayheadMs(startMs);
    setPlaying(false);
    lastTick.current = null;
  }, [detail.session.id, startMs]);

  const onFrame = useEffectEvent((now: number) => {
    if (!playing || !bounds) return;
    const prev = lastTick.current ?? now;
    lastTick.current = now;
    const delta = Math.max(0, now - prev) * speed;
    setPlayheadMs((cur) => {
      const next = clampPlayhead(cur + delta, startMs, endMs);
      if (next >= endMs) {
        setPlaying(false);
        lastTick.current = null;
      }
      return next;
    });
  });

  useEffect(() => {
    if (!playing) {
      lastTick.current = null;
      return;
    }
    let raf = 0;
    const loop = (now: number) => {
      onFrame(now);
      raf = window.requestAnimationFrame(loop);
    };
    raf = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(raf);
  }, [playing, speed, onFrame]);

  const ganttBars = useMemo(
    () => (bounds ? buildGanttBars(detail, playheadMs) : []),
    [detail, bounds, playheadMs],
  );
  const activity = useMemo(
    () => buildPlayheadActivity(detail, playheadMs),
    [detail, playheadMs],
  );
  const shownGantt = visibleGanttCount(ganttBars, playheadMs);
  const progress = spanMs === 0 ? 1 : (playheadMs - startMs) / spanMs;

  function togglePlay() {
    if (!bounds) return;
    if (playheadMs >= endMs) {
      setPlayheadMs(startMs);
    }
    setPlaying((p) => !p);
  }

  function onScrub(value: number) {
    setPlaying(false);
    lastTick.current = null;
    setPlayheadMs(clampPlayhead(startMs + value, startMs, endMs));
  }

  function onSelectTime(timestampMs: number) {
    setPlaying(false);
    lastTick.current = null;
    setPlayheadMs(clampPlayhead(timestampMs, startMs, endMs));
  }

  const s = detail.session;

  return (
    <div className="timeline">
      <header className="timeline-hero">
        <button type="button" className="settings-back" onClick={onBack}>
          ← Session detail
        </button>
        <p className="eyebrow">Timeline replay</p>
        <h1>{s.title || s.id.slice(0, 8)}</h1>
        <p className="timeline-lead">
          Dense replay of token usage, assistant text, tools (with in-flight spans), skills, and
          subagents. Playback is visualization only — it does not drive Claude or change live-session
          restore. Rescan sessions to pick up new assistant-message ingest.
        </p>
      </header>

      {!bounds ? (
        <div className="panel">
          <p className="muted pad">No timestamped token samples or timeline events for this session.</p>
        </div>
      ) : (
        <>
          <section className="timeline-transport panel" aria-label="Playback controls">
            <div className="timeline-transport-row">
              <button type="button" className="timeline-play" onClick={togglePlay}>
                {playing ? "Pause" : playheadMs >= endMs ? "Replay" : "Play"}
              </button>
              <label className="timeline-speed">
                <span>Speed</span>
                <select
                  value={speed}
                  onChange={(e) => setSpeed(Number(e.target.value) as PlaybackSpeed)}
                >
                  {PLAYBACK_SPEEDS.map((sp) => (
                    <option key={sp} value={sp}>
                      {sp}×
                    </option>
                  ))}
                </select>
              </label>
              <p className="timeline-clock">
                <time dateTime={new Date(playheadMs).toISOString()}>{formatClock(playheadMs)}</time>
                <span>
                  {shownGantt} / {ganttBars.length} markers · {formatDuration(playheadMs - startMs)}{" "}
                  of {formatDuration(spanMs)}
                </span>
              </p>
            </div>
            <label className="timeline-scrub">
              <span className="sr-only">Scrub timeline</span>
              <input
                type="range"
                min={0}
                max={spanMs}
                step={Math.max(1, Math.floor(spanMs / 1000) || 1)}
                value={Math.min(spanMs, Math.max(0, playheadMs - startMs))}
                onChange={(e) => onScrub(Number(e.target.value))}
              />
            </label>
            <ul className="timeline-legend" aria-label="Gantt lanes">
              {GANTT_KINDS.map((k) => (
                <li key={k}>
                  <span className={`timeline-dot ${k}`} />
                  {GANTT_KIND_LABEL[k]}
                </li>
              ))}
            </ul>
          </section>

          <TimelineActivityRow activity={activity} />

          <section className="panel timeline-chart-panel">
            <header className="panel-head">
              <h3>Token & context usage</h3>
            </header>
            <div className="chart-body">
              <TimelineUsageChart
                series={usageSeries}
                playheadMs={playheadMs}
                startMs={startMs}
                spanMs={spanMs}
                playing={playing}
              />
            </div>
          </section>

          <section className="panel timeline-gantt-wrap">
            <TimelineGantt
              bars={ganttBars}
              startMs={startMs}
              spanMs={spanMs}
              playheadMs={playheadMs}
              progress={progress}
              onSelectTime={onSelectTime}
            />
          </section>
        </>
      )}
    </div>
  );
}