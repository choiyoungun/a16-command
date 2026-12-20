import { useId } from "react";
export function Gauge({
  label,
  value,
  max,
  unit,
  kind,
}: {
  label: string;
  value: number | null;
  max: number;
  unit: string;
  kind?: "fan" | "power";
}) {
  const id = useId();
  const fraction = Math.min(1, Math.max(0, (value ?? 0) / (max || 1)));
  const tone = kind === "fan" ? "#50ebcb" : kind === "power" ? "#c084fc" : "#55dfff";
  return (
    <article className="gauge">
      <svg viewBox="0 0 160 140" role="img" aria-label={label}>
        <defs>
          <linearGradient id={id}>
            <stop stopColor={tone} />
            <stop offset="1" stopColor="var(--accent)" />
          </linearGradient>
        </defs>
        <g transform="translate(80 78)" fill="none">
          {Array.from({ length: 41 }, (_, i) => (
            <path
              key={i}
              transform={`rotate(${i * 6.75 - 135})`}
              d={i % 5 ? "M0 -69v4" : "M0 -71v8"}
              stroke={i <= fraction * 40 ? tone : "#394a60"}
              strokeWidth={i % 5 ? 1 : 2}
            />
          ))}
          <g transform="rotate(135)" strokeWidth="6">
            <circle r="56" pathLength="100" stroke="#223146" strokeDasharray="75 100" />
            <circle
              r="56"
              pathLength="100"
              stroke={`url(#${id})`}
              strokeDasharray={`${75 * fraction} 100`}
              style={{ filter: "drop-shadow(0 0 4px " + tone + "88)" }}
            />
            <circle r="46" stroke={tone} opacity=".55" strokeWidth="2" strokeDasharray="1 4" />
          </g>
        </g>
        <g textAnchor="middle" fill="white">
          <text x="80" y="83" fontSize="27" fontWeight="700">
            {value?.toFixed(0) ?? "—"}
          </text>
          <text x="80" y="100" fill="#a4b7d0" fontSize="10">
            {unit}
          </text>
        </g>
      </svg>
      {label}
    </article>
  );
}
