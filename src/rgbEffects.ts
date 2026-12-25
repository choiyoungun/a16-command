// Mirrors src-tauri/src/rgb_effects.rs so the preview moves like the keyboard.
import type { RgbMode } from "./api";

export type Rgb = [number, number, number];

const AURORA: Rgb[] = [[0, 255, 140], [0, 200, 255], [90, 70, 255], [190, 60, 255], [0, 150, 255]];
const SUNSET: Rgb[] = [[255, 70, 30], [255, 140, 20], [255, 60, 110], [170, 50, 220], [255, 50, 80]];
const OCEAN: Rgb[] = [[0, 60, 255], [0, 150, 255], [0, 235, 220], [0, 120, 255]];
const FOREST: Rgb[] = [[20, 200, 60], [130, 230, 30], [0, 190, 120], [60, 220, 50]];
const CANDLE: Rgb = [255, 130, 35];
const RAINBOW: Rgb[] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]];
const TAU = Math.PI * 2;

export function hexToRgb(hex: string): Rgb {
  const raw = hex.replace("#", "");
  return [0, 2, 4].map((at) => Number.parseInt(raw.slice(at, at + 2), 16)) as Rgb;
}

export function rgbToHex(rgb: readonly number[]) {
  return "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");
}

const fract = (value: number) => value - Math.floor(value);
const smoothstep = (x: number) => x * x * (3 - 2 * x);
const mix = (a: Rgb, b: Rgb, k: number) => a.map((v, i) => v + (b[i] - v) * k) as Rgb;
const beat = (phase: number, center: number, width: number) => Math.exp(-(((phase - center) / width) ** 2));

function palette(colors: Rgb[], cycles: number): Rgb {
  const position = fract(cycles) * colors.length;
  const index = Math.floor(position) % colors.length;
  return mix(colors[index], colors[(index + 1) % colors.length], fract(position));
}

const PERIODS: Partial<Record<RgbMode, [number, number]>> = {
  cycle: [5, 45],
  breathing: [2, 10],
  heartbeat: [1.2, 3],
  duo: [3, 20],
  candle: [1.5, 6],
};

/** Seconds for one lap: speed 1 is the fastest, 10 the slowest. */
export function periodSecs(mode: RgbMode, speed: number) {
  const [fast, slow] = PERIODS[mode] ?? [8, 60];
  return fast * (slow / fast) ** ((Math.min(10, Math.max(1, speed)) - 1) / 9);
}

/** Color and perceived level (0..1) after `cycles` laps of the effect. */
export function sample(mode: RgbMode, first: Rgb, second: Rgb, cycles: number): [Rgb, number] {
  const phase = fract(cycles);
  const wave = 0.5 - 0.5 * Math.cos(phase * TAU);
  switch (mode) {
    case "off":
      return [[0, 0, 0], 0];
    case "static":
      return [first, 1];
    case "breathing":
      return [first, 0.15 + 0.85 * wave];
    case "heartbeat":
      return [first, 0.3 + 0.7 * Math.min(1, beat(phase, 0.22, 0.1) + 0.6 * beat(phase, 0.52, 0.12))];
    case "duo":
      return [mix(first, second, smoothstep(wave)), 1];
    case "aurora":
      return [palette(AURORA, cycles), 1];
    case "sunset":
      return [palette(SUNSET, cycles), 1];
    case "ocean":
      return [palette(OCEAN, cycles), 0.86 + 0.14 * Math.cos(cycles * 3 * TAU)];
    case "forest":
      return [palette(FOREST, cycles), 1];
    case "candle": {
      const t = cycles * TAU;
      return [
        CANDLE,
        0.82 + 0.09 * Math.sin(t * 1.3) + 0.06 * Math.sin(t * 2.9 + 1.3) + 0.03 * Math.sin(t * 5.1 + 0.7),
      ];
    }
    default:
      return [palette(RAINBOW, cycles), 1];
  }
}

const gradient = (colors: readonly (readonly number[])[]) =>
  `linear-gradient(90deg, ${colors.map((c) => `rgb(${c.join(" ")})`).join(", ")})`;

/** Small picture of an effect for its button. */
export function swatch(mode: RgbMode, first: Rgb, second: Rgb) {
  const dim = (k: number) => first.map((v) => Math.round(v * k));
  switch (mode) {
    case "off":
      return "#0c1118";
    case "static":
      return gradient([first, first]);
    case "breathing":
      return gradient([dim(0.15), first, dim(0.15)]);
    case "heartbeat":
      return gradient([dim(0.2), first, dim(0.3), dim(0.7), dim(0.2)]);
    case "duo":
      return gradient([first, second]);
    case "aurora":
      return gradient(AURORA);
    case "sunset":
      return gradient(SUNSET);
    case "ocean":
      return gradient(OCEAN);
    case "forest":
      return gradient(FOREST);
    case "candle":
      return gradient([[120, 45, 5], CANDLE, [190, 80, 15]]);
    default:
      return gradient(RAINBOW);
  }
}
