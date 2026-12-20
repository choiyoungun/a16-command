import { useState } from "react";
const tones = { cpu: "#42e7d3", gpu: "#ff9448", power: "#a996ff" };
type Key = keyof typeof tones;
export type Sample = Record<Key, number | null> & { time: number };
export function Sparkline({
  samples,
  labels,
  current,
  peak,
}: {
  samples: Sample[];
  labels: Record<Key, string>;
  current: string;
  peak: string;
}) {
  const [cursor, set] = useState<number | null>(null);
  const [focus, highlight] = useState<Key | null>(null);
  const end = samples.at(-1)?.time ?? 0;
  const x = (s: Sample) => 600 - (end - s.time) / 100;
  const selected =
    cursor === null
      ? samples.at(-1)
      : samples.reduce<Sample | undefined>(
          (a, b) => (!a || Math.abs(x(b) - cursor) < Math.abs(x(a) - cursor) ? b : a),
          undefined,
        );
  const series = (Object.keys(tones) as Key[])
    .map((k) => {
      const data = samples.filter((s) => s[k] != null);
      return { k, data, high: Math.max(...data.map((s) => s[k] ?? 0)) };
    })
    .filter((s) => s.data.length);
  const max = Math.max(100, ...series.map((s) => s.high)) * 1.1;
  return (
    <div className="spark panel">
      <div className="legend">
        {series.map(({ k, high }) => (
          <span
            key={k}
            style={{ color: tones[k] }}
            onMouseEnter={() => highlight(k)}
            onMouseLeave={() => highlight(null)}
          >
            {labels[k]} · {cursor === null ? current : "−" + Math.round((end - (selected?.time ?? end)) / 1000) + "s"}{" "}
            {selected?.[k]?.toFixed(0) ?? "—"} / {peak} {high.toFixed(0)} {k === "power" ? "W" : "°C"}
          </span>
        ))}
      </div>
      <svg
        viewBox="0 0 600 110"
        preserveAspectRatio="none"
        onMouseLeave={() => set(null)}
        onMouseMove={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          set(((e.clientX - r.left) * 600) / r.width);
        }}
      >
        {[10, 35, 60, 85, 109].map((y) => (
          <path key={y} d={`M0 ${y}h600`} stroke="#28374a" />
        ))}
        {series.map(({ k, data }) => {
          const points = data.map((s) => [x(s), 110 - (110 * (s[k] ?? 0)) / max]);
          const line = "M" + points.join(" L");
          return (
            <g key={k} opacity={focus && focus !== k ? 0.2 : 1}>
              <defs>
                <linearGradient id={k} x2="0" y2="1">
                  <stop stopColor={tones[k]} stopOpacity=".36" />
                  <stop offset="1" stopColor={tones[k]} stopOpacity="0" />
                </linearGradient>
              </defs>
              <path d={line + " V110 H" + points[0][0] + " Z"} fill={`url(#${k})`} />
              <path d={line} fill="none" stroke={tones[k]} strokeWidth="2" vectorEffect="non-scaling-stroke" />
              {selected && selected[k] != null && (
                <circle cx={x(selected)} cy={110 - (110 * selected[k]) / max} r="2.5" fill={tones[k]} />
              )}
            </g>
          );
        })}
        {cursor !== null && selected && <path d={`M${x(selected)} 0v110`} stroke="white" strokeDasharray="2 3" />}
      </svg>
    </div>
  );
}
