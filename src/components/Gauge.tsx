interface GaugeProps {
  label: string;
  value: number | null;
  max: number;
  unit: string;
  kind?: "temp" | "fan" | "power";
}

function tone(kind: GaugeProps["kind"], ratio: number): string {
  if (kind === "temp") {
    if (ratio < 0.55) return "#2dd4bf";
    if (ratio < 0.78) return "#f5b942";
    return "#fb7185";
  }
  if (kind === "power") {
    if (ratio < 0.6) return "#38bdf8";
    if (ratio < 0.85) return "#f59e0b";
    return "#f43f5e";
  }
  return "var(--accent)";
}

export function Gauge({ label, value, max, unit, kind = "temp" }: GaugeProps) {
  const ratio = value == null ? 0 : Math.max(0, Math.min(1, value / max));
  const radius = 42;
  const circ = 2 * Math.PI * radius;
  const dash = circ * 0.75;
  const filled = dash * ratio;
  const color = tone(kind, ratio);
  return (
    <article className="gauge">
      <svg viewBox="0 0 120 120" aria-hidden="true">
        <circle cx="60" cy="60" r={radius} className="gauge-track" strokeDasharray={`${dash} ${circ}`} />
        <circle
          cx="60"
          cy="60"
          r={radius}
          className="gauge-fill"
          stroke={color}
          strokeDasharray={`${filled} ${circ}`}
        />
      </svg>
      <div className="gauge-readout">
        <strong>
          {value == null ? "—" : Math.round(value)}
          <small>{unit}</small>
        </strong>
        <span>{label}</span>
      </div>
    </article>
  );
}
