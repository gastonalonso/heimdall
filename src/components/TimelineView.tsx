import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import {
  DEFAULT_PLAYBACK_SPEED,
  PLAYBACK_SPEEDS,
  TIMELINE_KIND_LABEL,
  buildTimeline,
  clampPlayhead,
  formatClock,
  formatDuration,
  timelineBounds,
  visibleCount,
  type PlaybackSpeed,
  type TimelineItem,
  type TimelineKind,
} from "../timeline";
import type { SessionDetail } from "../types";

export function TimelineView({
  detail,
  onBack,
}: {
  detail: SessionDetail;
  onBack: () => void;
}) {
  const items = useMemo(() => buildTimeline(detail), [detail]);
  const bounds = useMemo(() => timelineBounds(items), [items]);
  const startMs = bounds?.startMs ?? 0;
  const endMs = bounds?.endMs ?? 0;
  const spanMs = Math.max(0, endMs - startMs);

  const [playheadMs, setPlayheadMs] = useState(startMs);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<PlaybackSpeed>(DEFAULT_PLAYBACK_SPEED);
  const lastTick = useRef<number | null>(null);

  // Reset playhead when switching sessions / rebuilding timeline.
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

  const shown = visibleCount(items, playheadMs);
  const revealed = items.slice(0, shown);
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
          Pure visualization of recorded events — prompts, skills, subagents, tokens, and context.
          Does not drive Claude or change live-session restore.
        </p>
      </header>

      {items.length === 0 || !bounds ? (
        <div className="panel">
          <p className="muted pad">No in-scope timeline events with timestamps for this session.</p>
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
                  {shown} / {items.length} · {formatDuration(playheadMs - startMs)} of{" "}
                  {formatDuration(spanMs)}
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
            <ul className="timeline-legend" aria-label="Event types">
              {(Object.keys(TIMELINE_KIND_LABEL) as TimelineKind[]).map((k) => (
                <li key={k}>
                  <span className={`timeline-dot ${k}`} />
                  {TIMELINE_KIND_LABEL[k]}
                </li>
              ))}
            </ul>
          </section>

          <section className="panel timeline-rail-wrap">
            <header className="panel-head">
              <h3>Session lane</h3>
              <span>{formatDuration(spanMs)}</span>
            </header>
            <div className="timeline-rail" role="img" aria-label="Event markers along the session">
              {items.map((item) => {
                const left = spanMs === 0 ? 0 : ((item.timestampMs - startMs) / spanMs) * 100;
                const active = item.timestampMs <= playheadMs;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`timeline-mark ${item.kind}${active ? " on" : ""}`}
                    style={{ left: `${left}%` }}
                    title={`${TIMELINE_KIND_LABEL[item.kind]}: ${item.summary}`}
                    onClick={() => {
                      setPlaying(false);
                      setPlayheadMs(item.timestampMs);
                    }}
                  />
                );
              })}
              <div
                className="timeline-playhead"
                style={{ left: `${progress * 100}%` }}
                aria-hidden
              />
            </div>
          </section>

          <section className="panel">
            <header className="panel-head">
              <h3>Revealed events</h3>
              <span>{revealed.length}</span>
            </header>
            {revealed.length === 0 ? (
              <p className="muted pad">Press play or scrub forward to reveal events.</p>
            ) : (
              <ol className="timeline-events">
                {revealed
                  .slice()
                  .reverse()
                  .map((item) => (
                    <TimelineEventRow key={item.id} item={item} />
                  ))}
              </ol>
            )}
          </section>
        </>
      )}
    </div>
  );
}

function TimelineEventRow({ item }: { item: TimelineItem }) {
  return (
    <li className={`timeline-event ${item.kind}`}>
      <span className={`timeline-dot ${item.kind}`} aria-hidden />
      <div>
        <div className="timeline-event-meta">
          <span className="timeline-event-kind">{TIMELINE_KIND_LABEL[item.kind]}</span>
          <time>{formatClock(item.timestampMs)}</time>
        </div>
        <p>{item.summary}</p>
      </div>
    </li>
  );
}
