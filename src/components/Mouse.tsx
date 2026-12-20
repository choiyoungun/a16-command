import { useState } from "react";
import { api, type Lighting, type MouseStatus } from "../api";
import { t, type Lang } from "../i18n";
import { useLive } from "./useLive";

export function Mouse({ lang, mouse, presets }: { lang: Lang; mouse: MouseStatus; presets: string[] }) {
  const c = t(lang);
  const [savedDpi, setSavedDpi] = useState(mouse.dpi);
  const [dpi, setDpi] = useState(mouse.dpi ?? 800);
  const [hz, setHz] = useState(mouse.pollingRate);
  const [error, setError] = useState(false);
  async function change(action: Promise<void>) {
    try {
      await action;
      setError(false);
    } catch {
      setError(true);
    }
  }
  return (
    <>
      <div className="toolbar hero">
        <h1>{mouse.name}</h1>
        {mouse.battery != null && (
          <span>
            {c.battery} · {mouse.battery}% {mouse.charging && c.charging}
          </span>
        )}
      </div>
      <section className="panel">
        <label className="field">
          DPI{" "}
          <input
            type="number"
            min={100}
            max={20000}
            value={dpi}
            onChange={(e) => setDpi(+e.target.value)}
            onBlur={(e) => {
              if (e.target.checkValidity() && dpi !== savedDpi) void change(api.dpi(dpi).then(() => setSavedDpi(dpi)));
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
            }}
          />
        </label>
        <div className="mode-pills">
          {c.polling}
          {[125, 500, 1000].map((v) => (
            <button
              key={v}
              className={hz === v ? "pill active" : "pill"}
              onClick={() => void change(api.polling(v).then(() => setHz(v)))}
            >
              {v} Hz
            </button>
          ))}
        </div>
        {error && c.error}
      </section>
      <div className="cards zones">
        {(["logo", "scroll"] as const).map(
          (zone) => mouse[zone] && <Zone initial={mouse[zone]} key={zone} zone={zone} lang={lang} presets={presets} />,
        )}
      </div>
    </>
  );
}
function Zone({
  initial,
  zone,
  lang,
  presets,
}: {
  initial: Lighting;
  zone: "logo" | "scroll";
  lang: Lang;
  presets: string[];
}) {
  const c = t(lang);
  const { send, status } = useLive();
  const [light, set] = useState({
    effect: initial.effect ?? "static",
    color: initial.color ?? "#22ff99",
    brightness: initial.brightness,
  });
  function update(patch: Partial<typeof light>, picker = false) {
    const next = { ...light, ...patch };
    set(next);
    send(() => api.lighting(zone, next.effect, next.color, next.brightness), picker);
  }
  return (
    <section className="panel">
      <h2>
        {c[zone]} <small>{status === "pending" ? "…" : status && c[status]}</small>
      </h2>
      <div className="mode-pills">
        {(["static", "breathing", "spectrum", "off"] as const).map((effect) => (
          <button
            key={effect}
            className={effect === light.effect ? "pill active" : "pill"}
            onClick={() => update({ effect })}
          >
            {c[effect]}
          </button>
        ))}
      </div>
      <label className="field">
        {c.color}
        <input type="color" value={light.color} onChange={(e) => update({ color: e.target.value }, true)} />
      </label>
      <div className="presets">
        {presets.map((color) => (
          <button
            key={color}
            aria-label={color}
            className="swatch"
            style={{ background: color }}
            onClick={() => update({ color })}
          />
        ))}
      </div>
      <label className="field">
        {c.brightness} · {light.brightness}%
        <input type="range" value={light.brightness} onChange={(e) => update({ brightness: +e.target.value })} />
      </label>
    </section>
  );
}
