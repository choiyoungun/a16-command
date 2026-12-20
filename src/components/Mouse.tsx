import { useEffect, useRef, useState } from "react";
import { api, type Lighting, type MouseStatus } from "../api";
import { t, type Lang } from "../i18n";
import { useLive } from "./useLive";

export function Mouse({ lang, mouse: initial, presets }: { lang: Lang; mouse: MouseStatus; presets: string[] }) {
  const c = t(lang);
  const [mouse, setMouse] = useState(initial);
  const writes = useRef(0);
  const generation = useRef(0);
  const editing = useRef(false);
  async function track(action: Promise<void>) {
    writes.current++;
    generation.current++;
    try { await action; } finally { writes.current--; }
  }
  useEffect(() => {
    let disposed = false;
    let reading = false;
    const timer = window.setInterval(async () => {
      if (document.visibilityState !== "visible" || reading || writes.current) return;
      const token = generation.current;
      reading = true;
      try {
        const next = await api.mouse();
        if (disposed || !next.available || token !== generation.current || document.hidden) return;
        setMouse(old => ({
          ...next, battery: next.battery ?? old.battery, charging: next.charging ?? old.charging,
          logo: next.logo ?? old.logo, scroll: next.scroll ?? old.scroll,
        }));
        if (!editing.current && next.dpi != null) {
          setSavedDpi(next.dpi);
          setDpi(next.dpi);
        }
        if (next.pollingRate != null) setHz(next.pollingRate);
      } catch {
        // Keep the last successful read while the receiver wakes up.
      } finally { reading = false; }
    }, 5000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, []);
  const [savedDpi, setSavedDpi] = useState(mouse.dpi);
  const [dpi, setDpi] = useState(mouse.dpi ?? 800);
  const [hz, setHz] = useState(mouse.pollingRate);
  const [error, setError] = useState(false);
  async function change(action: Promise<void>) {
    try {
      await track(action);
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
            onFocus={() => { editing.current = true; }}
            onBlur={(e) => {
              editing.current = false;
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
          (zone) => mouse[zone] && <Zone track={track} initial={mouse[zone]} key={zone} zone={zone} lang={lang} presets={presets} />,
        )}
      </div>
    </>
  );
}
function Zone({
  track,
  initial,
  zone,
  lang,
  presets,
}: {
  track: (action: Promise<void>) => Promise<void>;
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
  useEffect(() => {
    if (status === "pending") return;
    set(old => ({
      effect: initial.effect ?? old.effect,
      color: initial.color ?? old.color,
      brightness: initial.brightness,
    }));
  }, [initial]);
  function update(patch: Partial<typeof light>, picker = false) {
    const next = { ...light, ...patch };
    set(next);
    send(() => track(api.lighting(zone, next.effect, next.color, next.brightness)), picker);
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
