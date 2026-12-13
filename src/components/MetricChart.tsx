import {
  Area,
  AreaChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import type { TokenPoint } from "../types";

function label(ts?: string | null) {
  if (!ts) return "";
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts.slice(11, 19);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

export function TokenChart({ series }: { series: TokenPoint[] }) {
  const data = series.map((p, i) => ({
    i,
    t: label(p.timestamp),
    output: p.outputTokens,
    cumulative: p.cumulativeOutput,
    input: p.inputTokens,
  }));

  if (data.length === 0) {
    return <p className="empty-chart">No token samples yet.</p>;
  }

  return (
    <ResponsiveContainer width="100%" height={220}>
      <LineChart data={data} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
        <CartesianGrid stroke="rgba(232,240,242,0.08)" vertical={false} />
        <XAxis dataKey="t" tick={{ fill: "#8fa3a8", fontSize: 11 }} axisLine={false} tickLine={false} />
        <YAxis tick={{ fill: "#8fa3a8", fontSize: 11 }} axisLine={false} tickLine={false} width={48} />
        <Tooltip
          contentStyle={{
            background: "#132226",
            border: "1px solid rgba(126, 210, 186, 0.25)",
            borderRadius: 8,
          }}
        />
        <Legend />
        <Line type="monotone" dataKey="output" name="Output / reply" stroke="#7ed2ba" strokeWidth={2} dot={false} />
        <Line type="monotone" dataKey="cumulative" name="Cumulative output" stroke="#e6b35a" strokeWidth={2} dot={false} />
      </LineChart>
    </ResponsiveContainer>
  );
}

export function ContextChart({ series }: { series: TokenPoint[] }) {
  const data = series.map((p, i) => ({
    i,
    t: label(p.timestamp),
    context: p.contextTokens,
    cacheRead: p.cacheReadTokens,
    cacheCreate: p.cacheCreationTokens,
  }));

  if (data.length === 0) {
    return <p className="empty-chart">No context samples yet.</p>;
  }

  return (
    <ResponsiveContainer width="100%" height={220}>
      <AreaChart data={data} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
        <defs>
          <linearGradient id="ctxFill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#7ed2ba" stopOpacity={0.45} />
            <stop offset="100%" stopColor="#7ed2ba" stopOpacity={0.02} />
          </linearGradient>
        </defs>
        <CartesianGrid stroke="rgba(232,240,242,0.08)" vertical={false} />
        <XAxis dataKey="t" tick={{ fill: "#8fa3a8", fontSize: 11 }} axisLine={false} tickLine={false} />
        <YAxis tick={{ fill: "#8fa3a8", fontSize: 11 }} axisLine={false} tickLine={false} width={56} />
        <Tooltip
          contentStyle={{
            background: "#132226",
            border: "1px solid rgba(126, 210, 186, 0.25)",
            borderRadius: 8,
          }}
        />
        <Legend />
        <Area type="monotone" dataKey="context" name="Context window estimate" stroke="#7ed2ba" fill="url(#ctxFill)" strokeWidth={2} />
        <Line type="monotone" dataKey="cacheRead" name="Cache read" stroke="#6aa6ff" strokeWidth={1.5} dot={false} />
      </AreaChart>
    </ResponsiveContainer>
  );
}
