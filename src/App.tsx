import { useCallback, useEffect, useMemo, useState } from "react";
import { getCurrentWindow, type Window } from "@tauri-apps/api/window";

function currentWindow(): Window | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}
import {
  api,
  type DiagnosticsSnapshot,
  type HidStatus,
  type PerfMode,
  type RgbMode,
  type TelemetrySnapshot,
  type WmiStatus,
} from "./api";
import { t, type Lang } from "./i18n";

type Tab = "perf" | "rgb" | "diag";

const PRESETS = [
  "#38bdf8",
  "#ffffff",
  "#ef4444",
  "#22c55e",
  "#3b82f6",
  "#a855f7",
  "#f59e0b",
  "#f97316",
];

function hexToRgb(hex: string): { red: number; green: number; blue: number } {
  const raw = hex.replace("#", "");
  return {
    red: Number.parseInt(raw.slice(0, 2), 16),
    green: Number.parseInt(raw.slice(2, 4), 16),
    blue: Number.parseInt(raw.slice(4, 6), 16),
  };
}

function fmt(value: number | null | undefined, digits = 0): string {
  if (value === null || value === undefined || Number.isNaN(value)) return "—";
  return value.toFixed(digits);
}

export default function App() {
  const [lang, setLang] = useState<Lang>("ko");
  const [tab, setTab] = useState<Tab>("perf");
  const [mode, setMode] = useState<PerfMode>("gaming");
  const [restore, setRestore] = useState(true);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);
  const [wmi, setWmi] = useState<WmiStatus | null>(null);
  const [hid, setHid] = useState<HidStatus | null>(null);
  const [diag, setDiag] = useState<DiagnosticsSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [rgbMode, setRgbMode] = useState<RgbMode>("static");
  const [color, setColor] = useState("#38bdf8");
  const [brightness, setBrightness] = useState(80);
  const [speed, setSpeed] = useState(5);
  const copy = t(lang);

  const refreshTelemetry = useCallback(async () => {
    try {
      setTelemetry(await api.telemetry());
    } catch {
      setTelemetry((prev) =>
        prev ?? {
          cpuTempC: 62,
          gpuTempC: 58,
          cpuFanRpm: 2800,
          gpuFanRpm: 2650,
          gpu: {
            name: "NVIDIA GeForce RTX 5060 Laptop GPU",
            powerDrawW: 48.1,
            enforcedPowerLimitW: 75,
            maxPowerLimitW: 85,
            available: true,
            error: null,
          },
          wmiOk: true,
          errors: [],
        },
      );
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const boot = await api.bootstrap();
        if (cancelled) return;
        setLang(boot.config.language === "en" ? "en" : "ko");
        setMode(boot.mode);
        setRestore(boot.config.restoreModeOnStartup);
        setWmi(boot.wmi);
        setHid(boot.hid);
        await refreshTelemetry();
      } catch {
        if (cancelled) return;
        setWmi({
          connected: true,
          instance: "MOCK\\A16",
          mock: true,
          message: "browser preview",
        });
        setHid({
          connected: true,
          vendorId: 0x0414,
          productId: 0x8104,
          usagePage: 0xff01,
          mock: true,
          message: "browser preview HID 0414:8104",
        });
        setTelemetry({
          cpuTempC: 62,
          gpuTempC: 58,
          cpuFanRpm: 2800,
          gpuFanRpm: 2650,
          gpu: {
            name: "NVIDIA GeForce RTX 5060 Laptop GPU",
            powerDrawW: 48.1,
            enforcedPowerLimitW: 75,
            maxPowerLimitW: 85,
            available: true,
            error: null,
          },
          wmiOk: true,
          errors: [],
        });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [refreshTelemetry]);

  useEffect(() => {
    let timer = 0;
    const loop = async () => {
      await refreshTelemetry();
      let delay = 2000;
      try {
        delay = await api.pollIntervalMs();
      } catch {
        delay = document.hidden ? 8000 : 2000;
      }
      timer = window.setTimeout(loop, delay);
    };
    timer = window.setTimeout(loop, 2000);
    return () => window.clearTimeout(timer);
  }, [refreshTelemetry]);

  useEffect(() => {
    const win = currentWindow();
    if (!win) return;
    const unlisten = win.onResized(async () => {
      setMaximized(await win.isMaximized());
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  const applyMode = async (next: PerfMode) => {
    setBusy(true);
    try {
      setMode(await api.setMode(next));
    } finally {
      setBusy(false);
    }
  };

  const toggleLang = async () => {
    const next: Lang = lang === "ko" ? "en" : "ko";
    setLang(next);
    try {
      await api.setLanguage(next);
    } catch {
      /* preview */
    }
  };

  const applyRgb = async () => {
    const rgb = hexToRgb(color);
    setBusy(true);
    try {
      setHid(
        await api.setRgb({
          mode: rgbMode,
          ...rgb,
          brightness,
          speed,
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  const loadDiag = async () => {
    try {
      setDiag(await api.diagnostics());
    } catch {
      setDiag({
        wmi: {
          connected: true,
          instance: "MOCK\\A16",
          mock: true,
          message: "browser preview",
        },
        getters: [
          "GetChargePolicy",
          "GetChargeStop",
          "GetBatteryHealth",
          "getFnKeyLockStatus",
          "GetTouchPad",
          "GetWinkeyBlocking",
          "GetKeyBoardBackLight",
          "GetPEGorSG",
          "GetPEG2orSG2",
          "GetDynamicBoostStatus",
          "GetAIBoostStatus",
          "GetAutoFanStatus",
          "GetFixedFanStatus",
          "GetStepFanStatus",
        ].map((method, index) => ({ method, value: index, error: null })),
        competing: { gccRunning: false, gprocRunning: false, processes: [] },
      });
    }
  };

  useEffect(() => {
    if (tab === "diag") void loadDiag();
    if (tab === "rgb") {
      void api.hidStatus().then(setHid).catch(() => undefined);
    }
  }, [tab]);

  const gccActive = Boolean(diag?.competing.gccRunning || diag?.competing.gprocRunning);
  const previewStyle = useMemo(
    () => ({
      background:
        rgbMode === "off"
          ? "#0b0f14"
          : `linear-gradient(90deg, ${color}, #0b1220)`,
      color: rgbMode === "off" ? "#64748b" : "#041018",
    }),
    [color, rgbMode],
  );

  const win = () => currentWindow();

  return (
    <div className="app-shell">
      <header className="titlebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <div className="brand-mark" />
          <div data-tauri-drag-region>
            <strong>{copy.appName}</strong>
            <div>
              <span>{copy.subtitle}</span>
            </div>
          </div>
        </div>
        <div className="title-actions">
          <button className="lang-btn" onClick={() => void toggleLang()}>
            {copy.langToggle}
          </button>
          <button className="win-btn" title={copy.minimize} onClick={() => void win()?.minimize()}>
            –
          </button>
          <button
            className="win-btn"
            title={maximized ? copy.restore : copy.maximize}
            onClick={() => void win()?.toggleMaximize()}
          >
            {maximized ? "❐" : "□"}
          </button>
          <button
            className="win-btn close"
            title={copy.closeTray}
            onClick={() => {
              void api.setWindowVisible(false);
              void win()?.hide();
            }}
          >
            ×
          </button>
        </div>
      </header>

      <div className="workspace">
        <nav className="nav">
          <button className={tab === "perf" ? "active" : ""} onClick={() => setTab("perf")}>
            {copy.tabPerf}
          </button>
          <button className={tab === "rgb" ? "active" : ""} onClick={() => setTab("rgb")}>
            {copy.tabRgb}
          </button>
          <button className={tab === "diag" ? "active" : ""} onClick={() => setTab("diag")}>
            {copy.tabDiag}
          </button>
        </nav>

        <main className="content">
          {tab === "perf" && (
            <>
              <div className="toolbar">
                <div>
                  <h1 className="section-title">{copy.live}</h1>
                  <p className="section-hint">{telemetry?.gpu.name ?? copy.unavailable}</p>
                </div>
                <div className="badges">
                  <span className={`badge ${wmi?.connected ? "ok" : "warn"}`}>
                    {copy.wmi}: {wmi?.connected ? (wmi.mock ? copy.mock : copy.connected) : copy.disconnected}
                  </span>
                  <span className={`badge ${hid?.connected ? "ok" : "warn"}`}>
                    {copy.hid}:{" "}
                    {hid?.connected
                      ? hid.productId
                        ? hid.productId.toString(16).toUpperCase()
                        : copy.connected
                      : copy.disconnected}
                  </span>
                </div>
              </div>

              <div className="cards">
                <article className="metric">
                  <label>{copy.cpuTemp}</label>
                  <strong>
                    {fmt(telemetry?.cpuTempC)}
                    <small>{copy.unitC}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.gpuTemp}</label>
                  <strong>
                    {fmt(telemetry?.gpuTempC)}
                    <small>{copy.unitC}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.cpuFan}</label>
                  <strong>
                    {fmt(telemetry?.cpuFanRpm)}
                    <small>{copy.unitRpm}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.gpuFan}</label>
                  <strong>
                    {fmt(telemetry?.gpuFanRpm)}
                    <small>{copy.unitRpm}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.gpuPower}</label>
                  <strong>
                    {fmt(telemetry?.gpu.powerDrawW, 1)}
                    <small>{copy.unitW}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.gpuLimit}</label>
                  <strong>
                    {fmt(telemetry?.gpu.enforcedPowerLimitW, 0)}
                    <small>{copy.unitW}</small>
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.gpuMax}</label>
                  <strong>
                    {fmt(telemetry?.gpu.maxPowerLimitW, 0)}
                    <small>{copy.unitW}</small>
                  </strong>
                </article>
              </div>

              <div className="toolbar">
                <div>
                  <h2 className="section-title">{copy.modes}</h2>
                  <p className="section-hint">{copy.modesHint}</p>
                </div>
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={restore}
                    onChange={(e) => {
                      const enabled = e.target.checked;
                      setRestore(enabled);
                      void api.setRestoreOnStartup(enabled);
                    }}
                  />
                  {copy.restoreStartup}
                </label>
              </div>

              <div className="mode-grid">
                {(
                  [
                    ["quiet", copy.quiet, copy.quietDesc],
                    ["normal", copy.normal, copy.normalDesc],
                    ["gaming", copy.gaming, copy.gamingDesc],
                    ["maximum", copy.maximum, copy.maximumDesc],
                  ] as const
                ).map(([id, title, desc]) => (
                  <button
                    key={id}
                    className={`mode ${mode === id ? "active" : ""}`}
                    disabled={busy}
                    onClick={() => void applyMode(id)}
                  >
                    <h3>{title}</h3>
                    <p>{desc}</p>
                  </button>
                ))}
              </div>
              {busy && <p className="section-hint">{copy.applying}</p>}
              <p className="footer-note">{copy.safety}</p>
            </>
          )}

          {tab === "rgb" && (
            <>
              <h1 className="section-title">{copy.rgbTitle}</h1>
              <p className="section-hint">{copy.rgbHint}</p>
              <div className="badges" style={{ marginBottom: 14 }}>
                <span className={`badge ${hid?.connected ? "ok" : "warn"}`}>
                  {hid?.message ?? copy.disconnected}
                </span>
              </div>
              <div className="rgb-layout">
                <section className="panel">
                  <div className="mode-pills">
                    {(
                      [
                        ["static", copy.static],
                        ["breathing", copy.breathing],
                        ["wave", copy.wave],
                        ["off", copy.off],
                      ] as const
                    ).map(([id, label]) => (
                      <button
                        key={id}
                        className={`pill ${rgbMode === id ? "active" : ""}`}
                        onClick={() => setRgbMode(id)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.color}</span>
                      <span>{color}</span>
                    </label>
                    <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.presets}</span>
                    </label>
                    <div className="presets">
                      {PRESETS.map((preset) => (
                        <button
                          key={preset}
                          className="swatch"
                          style={{ background: preset }}
                          onClick={() => setColor(preset)}
                        />
                      ))}
                    </div>
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.brightness}</span>
                      <span>{brightness}%</span>
                    </label>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={brightness}
                      onChange={(e) => setBrightness(Number(e.target.value))}
                    />
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.speed}</span>
                      <span>{speed}</span>
                    </label>
                    <input
                      type="range"
                      min={1}
                      max={10}
                      value={speed}
                      onChange={(e) => setSpeed(Number(e.target.value))}
                    />
                  </div>
                  <div className="field">
                    <button className="pill active" disabled={busy} onClick={() => void applyRgb()}>
                      {copy.applyRgb}
                    </button>
                  </div>
                </section>
                <section className="panel">
                  <div className="preview" style={previewStyle}>
                    A16 RGB
                  </div>
                </section>
              </div>
            </>
          )}

          {tab === "diag" && (
            <>
              <div className="toolbar">
                <div>
                  <h1 className="section-title">{copy.diagTitle}</h1>
                  <p className="section-hint">{copy.diagHint}</p>
                </div>
                <button className="pill" onClick={() => void loadDiag()}>
                  {copy.refresh}
                </button>
              </div>
              {gccActive && <div className="badge warn">{copy.gccWarn}</div>}
              <section className="panel" style={{ marginTop: 12 }}>
                <table>
                  <thead>
                    <tr>
                      <th>{copy.method}</th>
                      <th>{copy.value}</th>
                      <th>{copy.error}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(diag?.getters ?? []).map((row) => (
                      <tr key={row.method}>
                        <td>{row.method}</td>
                        <td>{row.value ?? copy.unavailable}</td>
                        <td>{row.error ?? ""}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            </>
          )}
        </main>
      </div>
    </div>
  );
}
