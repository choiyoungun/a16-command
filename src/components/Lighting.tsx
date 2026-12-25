import type { RgbMode } from "../api";
import { t, type Lang } from "../i18n";
import { hexToRgb, swatch } from "../rgbEffects";
import { KeyboardPreview } from "./KeyboardPreview";

export interface LightingState {
  mode: RgbMode;
  color: string;
  second: string;
  brightness: number;
  /** 1 (fastest) to 10 (slowest), as the keyboard expects it. */
  speed: number;
}

const MY_COLOR: RgbMode[] = ["static", "breathing", "heartbeat", "duo"];
const THEMES: RgbMode[] = ["cycle", "aurora", "sunset", "ocean", "forest", "candle"];
const BUILT_IN: RgbMode[] = ["wave", "off"];
const COLORS = [
  "#ff0000", "#ff5a00", "#ffb000", "#ffe600", "#7dff00", "#00ff55",
  "#00ffc8", "#00b4ff", "#0046ff", "#7a00ff", "#ff00c8", "#ffffff",
];

export function Lighting({
  lang,
  state,
  status,
  onChange,
}: {
  lang: Lang;
  state: LightingState;
  status: string;
  onChange: (patch: Partial<LightingState>, picker?: boolean) => void;
}) {
  const copy = t(lang);
  const { mode, color, second, brightness, speed } = state;
  const usesColor = MY_COLOR.includes(mode);
  const first = hexToRgb(color);
  const other = hexToRgb(second);

  const effects = (title: string, modes: RgbMode[]) => (
    <div className="fx-group">
      <h3>{title}</h3>
      <div className="fx-grid">
        {modes.map((id) => (
          <button
            key={id}
            className={`fx-card ${mode === id ? "active" : ""}`}
            aria-pressed={mode === id}
            onClick={() => onChange({ mode: id })}
          >
            <i style={{ background: swatch(id, first, other) }} />
            {copy[id]}
          </button>
        ))}
      </div>
    </div>
  );

  const picker = (label: string, value: string, key: "color" | "second") => (
    <div className="field">
      <label>
        <span>{label}</span>
        <span>{value.toUpperCase()}</span>
      </label>
      <div className="presets">
        <input
          type="color"
          aria-label={label}
          value={value}
          onChange={(e) => onChange({ [key]: e.target.value }, true)}
        />
        {COLORS.map((preset) => (
          <button
            key={preset}
            className={`swatch ${value.toLowerCase() === preset ? "active" : ""}`}
            aria-label={preset}
            style={{ background: preset }}
            onClick={() => onChange({ [key]: preset })}
          />
        ))}
      </div>
    </div>
  );

  return (
    <>
      <h1 className="section-title">{copy.rgbTitle}</h1>
      <p className="section-hint">{copy.rgbHint}</p>
      <div className="rgb-layout">
        <section className="panel">
          {effects(copy.fxMine, MY_COLOR)}
          {effects(copy.fxThemes, THEMES)}
          {effects(copy.fxBuiltIn, BUILT_IN)}
          {mode === "wave" && <p className="section-hint">{copy.waveHint}</p>}
        </section>
        <section className="panel">
          <KeyboardPreview mode={mode} speed={speed} color={color} second={second} brightness={brightness} />
          {usesColor && picker(mode === "duo" ? copy.colorFirst : copy.color, color, "color")}
          {mode === "duo" && picker(copy.colorSecond, second, "second")}
          {mode !== "off" && (
            <div className="field">
              <label>
                <span>{copy.brightness}</span>
                <span>{brightness}%</span>
              </label>
              <input
                type="range"
                aria-label={copy.brightness}
                min={5}
                max={100}
                step={5}
                value={brightness}
                onChange={(e) => onChange({ brightness: +e.target.value })}
              />
            </div>
          )}
          {mode !== "off" && mode !== "static" && (
            <div className="field">
              <label>
                <span>{copy.speed}</span>
                <span>
                  {copy.slow} ↔ {copy.fast}
                </span>
              </label>
              <input
                type="range"
                aria-label={copy.speed}
                min={1}
                max={10}
                value={11 - speed}
                onChange={(e) => onChange({ speed: 11 - +e.target.value })}
              />
            </div>
          )}
          <small className="sync">{status}</small>
        </section>
      </div>
    </>
  );
}
