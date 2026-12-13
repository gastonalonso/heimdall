import type { CSSProperties } from "react";
import {
  GANTT_KINDS,
  GANTT_KIND_LABEL,
  TIMELINE_KIND_LABEL,
  formatDuration,
  ganttBarVisible,
  type GanttBar,
  type GanttKind,
} from "../timeline";

const MIN_POINT_PCT = 0.35;

export function TimelineGantt({
  bars,
  startMs,
  spanMs,
  playheadMs,
  progress,
  onSelectTime,
}: {
  bars: GanttBar[];
  startMs: number;
  spanMs: number;
  playheadMs: number;
  progress: number;
  onSelectTime: (timestampMs: number) => void;
}) {
  const byLane = (kind: GanttKind) => bars.filter((b) => b.kind === kind);

  return (
    <div className="timeline-gantt">
      <header className="panel-head timeline-gantt-head">
        <h3>Session events</h3>
        <span>{formatDuration(spanMs)}</span>
      </header>
      <div className="timeline-gantt-body">
        <div className="timeline-gantt-labels" aria-hidden>
          {GANTT_KINDS.map((kind) => (
            <div key={kind} className="timeline-gantt-label">
              <span className={`timeline-dot ${kind}`} />
              {GANTT_KIND_LABEL[kind]}
              <span className="timeline-gantt-count">{byLane(kind).length}</span>
            </div>
          ))}
        </div>
        <div className="timeline-gantt-tracks">
          <div
            className="timeline-gantt-playhead"
            style={{ left: `${Math.min(100, Math.max(0, progress * 100))}%` }}
            aria-hidden
          />
          {GANTT_KINDS.map((kind) => (
            <GanttTrack
              key={kind}
              kind={kind}
              label={GANTT_KIND_LABEL[kind]}
              bars={byLane(kind)}
              startMs={startMs}
              spanMs={spanMs}
              playheadMs={playheadMs}
              onSelectTime={onSelectTime}
            />
          ))}
        </div>
      </div>
    </div>
  );
}

function GanttTrack({
  kind,
  label,
  bars,
  startMs,
  spanMs,
  playheadMs,
  onSelectTime,
}: {
  kind: GanttKind;
  label: string;
  bars: GanttBar[];
  startMs: number;
  spanMs: number;
  playheadMs: number;
  onSelectTime: (timestampMs: number) => void;
}) {
  return (
    <div className="timeline-gantt-track" role="img" aria-label={`${label} along the session`}>
      {bars.map((bar) => {
        const active = ganttBarVisible(bar, playheadMs);
        const isSpan = bar.kind === "tool" && bar.endMs > bar.startMs;
        const geom = barGeometry(bar, startMs, spanMs);
        return (
          <button
            key={bar.id}
            type="button"
            className={`timeline-gantt-bar ${kind}${active ? " on" : ""}${
              isSpan ? " span" : " point"
            }${bar.inFlight ? " in-flight" : ""}${bar.isError ? " error" : ""}`}
            style={geom}
            title={`${TIMELINE_KIND_LABEL[bar.kind]}: ${bar.summary}${
              bar.inFlight ? " (in flight)" : ""
            }${bar.isError ? " (error)" : ""}`}
            onClick={() => onSelectTime(bar.startMs)}
          />
        );
      })}
    </div>
  );
}

function barGeometry(bar: GanttBar, startMs: number, spanMs: number): CSSProperties {
  const leftPct = spanMs === 0 ? 0 : ((bar.startMs - startMs) / spanMs) * 100;
  const isSpan = bar.kind === "tool" && bar.endMs > bar.startMs;
  if (!isSpan) {
    return {
      left: `${leftPct}%`,
      width: `${MIN_POINT_PCT}%`,
      minWidth: "4px",
    };
  }
  const endPct = spanMs === 0 ? leftPct : ((bar.endMs - startMs) / spanMs) * 100;
  const widthPct = Math.max(MIN_POINT_PCT, endPct - leftPct);
  return {
    left: `${leftPct}%`,
    width: `${widthPct}%`,
    minWidth: "6px",
  };
}