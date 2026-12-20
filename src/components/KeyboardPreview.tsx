import type { RgbMode } from "../api";

export function KeyboardPreview({
  mode,
  color,
  brightness,
}: {
  mode: RgbMode;
  color: string;
  brightness: number;
}) {
  const glow = mode === "off" ? 0 : brightness / 100;
  return (
    <div className={`kb-deck mode-${mode}`} style={{ ["--kb" as string]: color, ["--glow" as string]: String(glow) }}>
      <div className="kb-underglow" />
      <div className="kb-keys">
        {Array.from({ length: 60 }, (_, i) => (
          <span key={i} style={{ animationDelay: `${(i % 12) * 0.08}s` }} />
        ))}
      </div>
    </div>
  );
}
