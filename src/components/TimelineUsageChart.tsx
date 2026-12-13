import { useEffect, useRef, useState } from "react";
import {
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { densifyUsageSeries, stepSmoothedPlayhead, type UsagePoint } from "../timeline";

/** Wall-clock ease; playback stays tight, scrub is slightly longer but snaps on big jumps. */
const TAU_PLAY_MS = 55;
const TAU_SCRUB_MS = 95;

export function TimelineUsageChart({
  series,
  playheadMs,
  startMs,
  spanMs,
  playing = false,
}: {
  series: UsagePoint[];
  playheadMs: number;
  startMs: number;
  spanMs: number;
  playing?: boolean;
}) {
  const [displayMs, setDisplayMs] = useState(playheadMs);
  const displayRef = useRef(playheadMs);
  const targetRef = useRef(playheadMs);
  const playingRef = useRef(playing);
  targetRef.current = playheadMs;
  playingRef.current = playing;

  useEffect(() => {
    displayRef.current = startMs;
    setDisplayMs(startMs);
  }, [startMs]);

  useEffect(() => {
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(50, Math.max(0, now - last));
      last = now;
      const tau = playingRef.current ? TAU_PLAY_MS : TAU_SCRUB_MS;
      const next = stepSmoothedPlayhead(
        displayRef.current,
        targetRef.current,
        dt,
        tau,
        spanMs,
      );
      if (next !== displayRef.current) {
        displayRef.current = next;
        setDisplayMs(next);
      }
      raf = window.requestAnimationFrame(tick);
    };
    raf = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(raf);
  }, [spanMs]);

  const visible = densifyUsageSeries(series, startMs, spanMs, displayMs);
  const endSec = spanMs / 1000;
  const playheadSec = (displayMs - startMs) / 1000;

  if (series.length === 0) {
    return <p className="empty-chart pad">No token samples with timestamps for this session.</p>;
  }

  return (
    <div className="timeline-chart-wrap">
      <ResponsiveContainer width="100%" height={240}>
        <LineChart data={visible} margin={{ top: 8, right: 48, left: 4, bottom: 0 }}>
          <CartesianGrid stroke="rgba(232,240,242,0.08)" vertical={false} />
          <XAxis
            dataKey="offsetSec"
            type="number"
            domain={[0, endSec || "auto"]}
            tickFormatter={(sec) => `${Math.round(sec)}s`}
            tick={{ fill: "#8fa3a8", fontSize: 11 }}
            axisLine={false}
            tickLine={false}
          />
          <YAxis
            yAxisId="ctx"
            tick={{ fill: "#8fa3a8", fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            width={52}
          />
          <YAxis
            yAxisId="tok"
            orientation="right"
            tick={{ fill: "#8fa3a8", fontSize: 11 }}
            axisLine={false}
            tickLine={false}
            width={52}
          />
          <Tooltip
            labelFormatter={(_, payload) => {
              const row = payload?.[0]?.payload as UsagePoint | undefined;
              return row?.timeLabel ?? "";
            }}
            contentStyle={{
              background: "#132226",
              border: "1px solid rgba(126, 210, 186, 0.25)",
              borderRadius: 8,
            }}
          />
          <Legend />
          <Line
            yAxisId="ctx"
            type="linear"
            dataKey="contextTokens"
            name="Context"
            stroke="#6aa6ff"
            strokeWidth={2}
            dot={false}
            isAnimationActive={false}
          />
          <Line
            yAxisId="tok"
            type="linear"
            dataKey="cumulativeInput"
            name="Cumulative input"
            stroke="#e6b35a"
            strokeWidth={1.75}
            dot={false}
            isAnimationActive={false}
          />
          <Line
            yAxisId="tok"
            type="linear"
            dataKey="cumulativeOutput"
            name="Cumulative output"
            stroke="#7ed2ba"
            strokeWidth={2}
            dot={false}
            isAnimationActive={false}
          />
          {endSec > 0 ? (
            <ReferenceLine
              x={playheadSec}
              stroke="rgba(232, 240, 242, 0.85)"
              strokeWidth={2}
              ifOverflow="extendDomain"
            />
          ) : null}
        </LineChart>
      </ResponsiveContainer>
    </div>
  );
}