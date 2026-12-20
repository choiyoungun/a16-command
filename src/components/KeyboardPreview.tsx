import type { RgbMode } from "../api";

export function KeyboardPreview({
  mode,
  speed,
  color,
  brightness,
}: {
  speed: number;
  mode: RgbMode;
  color: string;
  brightness: number;
}) {
  const glow = mode === "off" ? 0 : brightness / 100;
  return (
    <div className={`kb-deck mode-${mode}`} style={{ ["--kb" as string]: color, ["--glow" as string]: String(glow) }}>
      <div className="kb-underglow" />
      <div className="kb-keys">
        {Array.from({ length: 55 }, (_, i) => (
          <span
            key={i}
            style={{
              animationDuration: 4 - speed * 0.32 + "s",
              animationDelay: mode === "wave" ? (-(12 - (i % 12)) * (4 - speed * 0.32)) / 12 + "s" : "0s",
            }}
          />
        ))}
      </div>
    </div>
  );
}
