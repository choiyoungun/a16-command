import { useEffect, useRef } from "react";
import type { RgbMode } from "../api";
import { hexToRgb, periodSecs, sample } from "../rgbEffects";

// Key widths per row, in key units.
const ROWS = [
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2],
  [1.5, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1.5],
  [1.8, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.2],
  [2.3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.7],
  [1.3, 1.2, 1.2, 6, 1.2, 1.1, 1, 1, 1],
];

export function KeyboardPreview({
  mode,
  speed,
  color,
  second,
  brightness,
}: {
  mode: RgbMode;
  speed: number;
  color: string;
  second: string;
  brightness: number;
}) {
  const deck = useRef<HTMLDivElement>(null);
  const cycles = useRef(0);

  // The keyboard is a single light zone, so the whole deck shares one color.
  useEffect(() => {
    let frame = 0;
    let last = performance.now();
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const first = hexToRgb(color);
    const other = hexToRgb(second);
    const draw = (now: number) => {
      if (!still) cycles.current += Math.min(0.1, Math.max(0, now - last) / 1000) / periodSecs(mode, speed);
      last = now;
      const [rgb, level] = sample(mode, first, other, cycles.current);
      deck.current?.style.setProperty("--kb", `rgb(${rgb.map(Math.round).join(" ")})`);
      deck.current?.style.setProperty("--glow", String((level * brightness) / 100));
      if (!still && mode !== "static" && mode !== "off") frame = requestAnimationFrame(draw);
    };
    draw(last);
    return () => cancelAnimationFrame(frame);
  }, [mode, speed, color, second, brightness]);

  return (
    <div ref={deck} className="kb-deck" aria-hidden="true">
      <div className="kb-underglow" />
      {ROWS.map((row, y) => (
        <div key={y} className="kb-row">
          {row.map((width, x) => (
            <span key={x} style={{ flexGrow: width }} />
          ))}
        </div>
      ))}
    </div>
  );
}
