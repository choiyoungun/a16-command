import { useCallback, useEffect, useMemo, useState } from "react";
import { getCurrentWindow, type Window } from "@tauri-apps/api/window";
import {
  api,
  emptyGpu,
  type AppConfig,
  type DiagnosticsSnapshot,
  type DriverCenterSnapshot,
  type HardwareSnapshot,
  type HidStatus,
  type PerfMode,
  type PowerSnapshot,
  type RgbMode,
  type TelemetrySnapshot,
  type UpdateCheck,
  type WmiStatus,
} from "./api";
import { FanIcon } from "./components/FanIcon";
import { Gauge } from "./components/Gauge";
import { KeyboardPreview } from "./components/KeyboardPreview";
import { Sparkline, type Sample } from "./components/Sparkline";
import { t, type Lang } from "./i18n";

function currentWindow(): Window | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

type Tab = "perf" | "rgb" | "power" | "hw" | "drivers" | "diag";

const PRESETS = ["#38bdf8", "#ffffff", "#ef4444", "#22c55e", "#3b82f6", "#a855f7", "#f59e0b", "#f97316"];
const MODES: PerfMode[] = ["quiet", "normal", "gaming", "maximum"];

function hexToRgb(hex: string) {
  const raw = hex.replace("#", "");
  return {
    red: Number.parseInt(raw.slice(0, 2), 16),
    green: Number.parseInt(raw.slice(2, 4), 16),
    blue: Number.parseInt(raw.slice(4, 6), 16),
  };
}

function fmt(value: number | null | undefined, digits = 0) {
  if (value === null || value === undefined || Number.isNaN(value)) return "—";
  return value.toFixed(digits);
}

const mockHardware = (): HardwareSnapshot => ({
  formFactor: "laptop",
  gigabyteLaptop: true,
  desktopMode: false,
  hasBattery: true,
  boardManufacturer: "GIGABYTE",
  boardProduct: "GIGABYTE GAMING A16 CVH",
  boardVersion: "x.x",
  biosVersion: "FB06",
  biosDate: "2026-01-15",
  cpuName: "Intel Core i7-13620H",
  cpuCores: 10,
  cpuThreads: 16,
  ramGb: 16,
  ramSpeedMhz: 5200,
  mock: true,
});

export default function App() {
  const [lang, setLang] = useState<Lang>("ko");
  const [tab, setTab] = useState<Tab>("perf");
  const [mode, setMode] = useState<PerfMode>("gaming");
  const [restore, setRestore] = useState(true);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);
  const [history, setHistory] = useState<Sample[]>([]);
  const [wmi, setWmi] = useState<WmiStatus | null>(null);
  const [, setHid] = useState<HidStatus | null>(null);
  const [hardware, setHardware] = useState<HardwareSnapshot | null>(null);
  const [diag, setDiag] = useState<DiagnosticsSnapshot | null>(null);
  const [power, setPower] = useState<PowerSnapshot | null>(null);
  const [drivers, setDrivers] = useState<DriverCenterSnapshot | null>(null);
  const [update, setUpdate] = useState<UpdateCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [rgbMode, setRgbMode] = useState<RgbMode>("static");
  const [color, setColor] = useState("#38bdf8");
  const [brightness, setBrightness] = useState(80);
  const [speed, setSpeed] = useState(5);
  const [gpuLimit, setGpuLimit] = useState(85);
  const copy = t(lang);

  const refreshTelemetry = useCallback(async () => {
    try {
      const snap = await api.telemetry();
      setTelemetry(snap);
      setHistory((prev) => [...prev.slice(-29), { cpu: snap.cpuTempC, gpu: snap.gpuTempC, power: snap.gpu.powerDrawW }]);
    } catch {
      const snap: TelemetrySnapshot = {
        cpuTempC: 62,
        gpuTempC: 58,
        cpuFanRpm: 2800,
        gpuFanRpm: 2650,
        gpu: emptyGpu(),
        wmiOk: true,
        errors: [],
      };
      setTelemetry(snap);
      setHistory((prev) => [...prev.slice(-29), { cpu: 62, gpu: 58, power: 48.1 }]);
    }
  }, []);

  const checkUpdates = useCallback(async () => {
    try {
      setUpdate(await api.checkUpdates());
    } catch {
      setUpdate({
        currentVersion: "0.2.0",
        latestVersion: null,
        updateAvailable: false,
        notes: null,
        downloadUrl: null,
        status: "noRelease",
        message: "preview",
      });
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
        setConfig(boot.config);
        setWmi(boot.wmi);
        setHid(boot.hid);
        setHardware(boot.hardware);
        await refreshTelemetry();
      } catch {
        if (cancelled) return;
        setWmi({ connected: true, instance: "MOCK\\A16", mock: true, message: "browser preview" });
        setHid({
          connected: true,
          vendorId: 0x0414,
          productId: 0x8104,
          usagePage: 0xff01,
          mock: true,
          message: "browser preview HID 0414:8104",
        });
        setHardware(mockHardware());
        await refreshTelemetry();
      }
      void checkUpdates();
    })();
    return () => {
      cancelled = true;
    };
  }, [refreshTelemetry, checkUpdates]);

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
    const unlisten = win.onResized(async () => setMaximized(await win.isMaximized()));
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  const loadPower = async () => {
    try {
      setPower(await api.power());
    } catch {
      setPower({
        battery: { percent: 76, acOnline: true, charging: true, remainingSeconds: 5400, hasBattery: true, mock: true },
        plans: [
          { guid: "381b4222-f694-41f0-9685-ff5bb260df2e", name: "Balanced", active: true },
          { guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", name: "High performance", active: false },
        ],
        processor: { maxAc: 100, maxDc: 80, boostAc: 2, boostDc: 0 },
        displayTimeout: { acSeconds: 600, dcSeconds: 180 },
        sleepTimeout: { acSeconds: 1800, dcSeconds: 600 },
        mock: true,
        error: null,
      });
    }
  };

  const loadDiag = async () => {
    try {
      setDiag(await api.diagnostics());
    } catch {
      setDiag({
        wmi: { connected: true, instance: "MOCK\\A16", mock: true, message: "browser preview" },
        getters: ["GetChargePolicy", "GetAutoFanStatus"].map((method, index) => ({ method, value: index, error: null })),
        competing: { gccRunning: false, gprocRunning: false, processes: [] },
      });
    }
  };

  useEffect(() => {
    if (tab === "diag") void loadDiag();
    if (tab === "rgb") void api.hidStatus().then(setHid).catch(() => undefined);
    if (tab === "power") void loadPower();
    if (tab === "hw") {
      void api.hardware().then(setHardware).catch(() => setHardware(mockHardware()));
      void refreshTelemetry();
    }
    if (tab === "drivers") {
      void api.drivers().then(setDrivers).catch(() =>
        setDrivers({
          hardware: mockHardware(),
          gpuDriver: "572.16",
          drivers: [],
          pending: [],
          pendingError: null,
          links: [{ id: "nvidia", label: "NVIDIA GeForce Drivers", url: "https://www.nvidia.com/Download/index.aspx" }],
          mock: true,
        }),
      );
    }
  }, [tab, refreshTelemetry]);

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
    setBusy(true);
    try {
      setHid(await api.setRgb({ mode: rgbMode, ...hexToRgb(color), brightness, speed }));
    } finally {
      setBusy(false);
    }
  };

  const desktop = Boolean(hardware?.desktopMode);
  const gccActive = Boolean(diag?.competing.gccRunning || diag?.competing.gprocRunning);
  const gpuMax = telemetry?.gpu.maxPowerLimitW ?? 85;
  const win = () => currentWindow();
  const modeLabel = useMemo(
    () => ({ quiet: copy.quiet, normal: copy.normal, gaming: copy.gaming, maximum: copy.maximum }),
    [copy],
  );

  return (
    <div className={`app-shell theme-${mode}`}>
      <header className="titlebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <div className="brand-mark" />
          <div data-tauri-drag-region>
            <strong>{copy.appName}</strong>
            <div>
              <span>{copy.subtitle}</span>
            </div>
          </div>
          <span className="mode-badge">{modeLabel[mode]}</span>
          <span className="badge">{desktop ? copy.desktopBadge : copy.laptopBadge}</span>
        </div>
        <div className="title-actions">
          <button className="lang-btn" onClick={() => void checkUpdates()}>
            {copy.checkUpdate}
          </button>
          <button className="lang-btn" onClick={() => void toggleLang()}>
            {copy.langToggle}
          </button>
          <button className="win-btn" title={copy.minimize} onClick={() => void win()?.minimize()}>
            –
          </button>
          <button className="win-btn" title={maximized ? copy.restore : copy.maximize} onClick={() => void win()?.toggleMaximize()}>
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

      {update?.updateAvailable && (
        <div className="update-banner">
          <div>
            <strong>
              {copy.updateAvailable}: {update.latestVersion}
            </strong>
            <p>{update.notes}</p>
          </div>
          <button
            className="pill active"
            onClick={() => update.downloadUrl && void api.applyUpdate(update.downloadUrl)}
          >
            {copy.updateNow}
          </button>
        </div>
      )}
      {update && !update.updateAvailable && update.status !== "error" && (
        <div className="update-quiet">
          {update.status === "noRelease" ? copy.noRelease : `${copy.upToDate} (v${update.currentVersion})`}
        </div>
      )}

      <div className="workspace">
        <nav className="nav">
          {(
            [
              ["perf", copy.tabPerf],
              ["rgb", copy.tabRgb],
              ["power", copy.tabPower],
              ["hw", copy.tabHw],
              ["drivers", copy.tabDrivers],
              ["diag", copy.tabDiag],
            ] as const
          ).map(([id, label]) => (
            <button key={id} className={tab === id ? "active" : ""} onClick={() => setTab(id)}>
              {label}
            </button>
          ))}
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
                </div>
              </div>
              <div className="gauge-grid">
                <Gauge label={copy.cpuTemp} value={telemetry?.cpuTempC ?? null} max={100} unit={copy.unitC} />
                <Gauge label={copy.gpuTemp} value={telemetry?.gpuTempC ?? null} max={100} unit={copy.unitC} />
                <Gauge label={copy.cpuFan} value={telemetry?.cpuFanRpm ?? null} max={6000} unit={copy.unitRpm} kind="fan" />
                <Gauge label={copy.gpuFan} value={telemetry?.gpuFanRpm ?? null} max={6000} unit={copy.unitRpm} kind="fan" />
                <Gauge
                  label={copy.gpuPower}
                  value={telemetry?.gpu.powerDrawW ?? null}
                  max={gpuMax}
                  unit={`${copy.unitW} / ${fmt(telemetry?.gpu.enforcedPowerLimitW)} / ${fmt(gpuMax)}`}
                  kind="power"
                />
              </div>
              <div className="fan-row">
                <FanIcon rpm={telemetry?.cpuFanRpm ?? null} label={copy.cpuFan} />
                <FanIcon rpm={telemetry?.gpuFanRpm ?? null} label={copy.gpuFan} />
              </div>
              <h2 className="section-title">{copy.history}</h2>
              <Sparkline samples={history} labels={{ cpu: copy.cpuTemp, gpu: copy.gpuTemp, power: copy.gpuPower }} />
              <div className="toolbar">
                <div>
                  <h2 className="section-title">{copy.modes}</h2>
                  <p className="section-hint">{desktop ? copy.desktopModes : copy.modesHint}</p>
                </div>
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={restore}
                    onChange={(e) => {
                      setRestore(e.target.checked);
                      void api.setRestoreOnStartup(e.target.checked);
                    }}
                  />
                  {copy.restoreStartup}
                </label>
              </div>
              <div className="mode-grid">
                {MODES.map((id) => (
                  <button key={id} className={`mode ${mode === id ? "active" : ""}`} disabled={busy} onClick={() => void applyMode(id)}>
                    <h3>{modeLabel[id]}</h3>
                    <p>{id === "quiet" ? copy.quietDesc : id === "normal" ? copy.normalDesc : id === "gaming" ? copy.gamingDesc : copy.maximumDesc}</p>
                  </button>
                ))}
              </div>
              <p className="footer-note">{copy.safety}</p>
            </>
          )}

          {tab === "rgb" && (
            <>
              <h1 className="section-title">{copy.rgbTitle}</h1>
              <p className="section-hint">{copy.rgbHint}</p>
              <div className="rgb-layout">
                <section className="panel">
                  <div className="mode-pills">
                    {(["static", "breathing", "wave", "off"] as const).map((id) => (
                      <button key={id} className={`pill ${rgbMode === id ? "active" : ""}`} onClick={() => setRgbMode(id)}>
                        {copy[id]}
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
                  <div className="presets">
                    {PRESETS.map((preset) => (
                      <button key={preset} className="swatch" style={{ background: preset }} onClick={() => setColor(preset)} />
                    ))}
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.brightness}</span>
                      <span>{brightness}%</span>
                    </label>
                    <input type="range" min={0} max={100} value={brightness} onChange={(e) => setBrightness(Number(e.target.value))} />
                  </div>
                  <div className="field">
                    <label>
                      <span>{copy.speed}</span>
                      <span>{speed}</span>
                    </label>
                    <input type="range" min={1} max={10} value={speed} onChange={(e) => setSpeed(Number(e.target.value))} />
                  </div>
                  <button className="pill active" disabled={busy} onClick={() => void applyRgb()}>
                    {copy.applyRgb}
                  </button>
                </section>
                <section className="panel">
                  <KeyboardPreview mode={rgbMode} color={color} brightness={brightness} />
                </section>
              </div>
            </>
          )}

          {tab === "power" && power && (
            <>
              <h1 className="section-title">{copy.powerTitle}</h1>
              <p className="section-hint">{copy.powerHint}</p>
              <section className="panel power-card">
                <div className="charge-bar">
                  <div style={{ width: `${power.battery.percent ?? 0}%` }} />
                </div>
                <p>
                  {power.battery.hasBattery
                    ? `${power.battery.acOnline ? copy.acLaptop : copy.battery} · ${power.battery.percent ?? "—"}%`
                    : copy.acDesktop}
                  {power.battery.charging ? ` · ${copy.charging}` : ""}
                  {power.battery.remainingSeconds
                    ? ` · ${copy.remaining} ${Math.round(power.battery.remainingSeconds / 60)}m`
                    : ""}
                </p>
              </section>
              <h2 className="section-title">{copy.plans}</h2>
              <div className="mode-pills">
                {power.plans.map((plan) => (
                  <button
                    key={plan.guid}
                    className={`pill ${plan.active ? "active" : ""}`}
                    onClick={() => void api.setPowerPlan(plan.guid).then(setPower).catch(() => undefined)}
                  >
                    {plan.name}
                  </button>
                ))}
              </div>
              <section className="panel">
                <h3>{copy.cpuBoost}</h3>
                <div className="field">
                  <label>
                    {copy.maxState} {copy.ac}
                    <span>{power.processor.maxAc}%</span>
                  </label>
                  <input
                    type="range"
                    min={50}
                    max={100}
                    value={power.processor.maxAc}
                    onChange={(e) => setPower({ ...power, processor: { ...power.processor, maxAc: Number(e.target.value) } })}
                  />
                </div>
                <div className="field">
                  <label>
                    {copy.maxState} {copy.dc}
                    <span>{power.processor.maxDc}%</span>
                  </label>
                  <input
                    type="range"
                    min={50}
                    max={100}
                    value={power.processor.maxDc}
                    onChange={(e) => setPower({ ...power, processor: { ...power.processor, maxDc: Number(e.target.value) } })}
                  />
                </div>
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={power.processor.boostAc > 0}
                    onChange={(e) =>
                      setPower({ ...power, processor: { ...power.processor, boostAc: e.target.checked ? 2 : 0 } })
                    }
                  />
                  {copy.boost} {copy.ac}
                </label>
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={power.processor.boostDc > 0}
                    onChange={(e) =>
                      setPower({ ...power, processor: { ...power.processor, boostDc: e.target.checked ? 2 : 0 } })
                    }
                  />
                  {copy.boost} {copy.dc}
                </label>
                <button
                  className="pill active"
                  onClick={() =>
                    void api
                      .setProcessorPower(
                        power.processor.maxAc,
                        power.processor.maxDc,
                        power.processor.boostAc,
                        power.processor.boostDc,
                      )
                      .then(setPower)
                      .catch(() => undefined)
                  }
                >
                  {copy.applyPower}
                </button>
              </section>
              <section className="panel">
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={config?.autoSwitchOnPowerSource ?? false}
                    onChange={(e) => {
                      const enabled = e.target.checked;
                      const acMode = config?.acMode ?? "gaming";
                      const batteryMode = config?.batteryMode ?? "quiet";
                      void api.setPowerAutoswitch(enabled, acMode, batteryMode).then(setConfig).catch(() => undefined);
                    }}
                  />
                  {copy.autoSwitch}
                </label>
                <div className="mode-pills">
                  {MODES.map((id) => (
                    <button
                      key={`ac-${id}`}
                      className={`pill ${config?.acMode === id ? "active" : ""}`}
                      onClick={() =>
                        void api
                          .setPowerAutoswitch(config?.autoSwitchOnPowerSource ?? false, id, config?.batteryMode ?? "quiet")
                          .then(setConfig)
                          .catch(() => undefined)
                      }
                    >
                      {copy.acMode}: {modeLabel[id]}
                    </button>
                  ))}
                </div>
                <div className="field">
                  <label>
                    {copy.displayOff} {copy.ac}
                    <span>{Math.round(power.displayTimeout.acSeconds / 60)}m</span>
                  </label>
                  <input
                    type="range"
                    min={1}
                    max={60}
                    value={Math.max(1, Math.round(power.displayTimeout.acSeconds / 60))}
                    onChange={(e) =>
                      setPower({
                        ...power,
                        displayTimeout: { ...power.displayTimeout, acSeconds: Number(e.target.value) * 60 },
                      })
                    }
                  />
                </div>
                <div className="field">
                  <label>
                    {copy.sleepAfter} {copy.ac}
                    <span>{Math.round(power.sleepTimeout.acSeconds / 60)}m</span>
                  </label>
                  <input
                    type="range"
                    min={1}
                    max={120}
                    value={Math.max(1, Math.round(power.sleepTimeout.acSeconds / 60))}
                    onChange={(e) =>
                      setPower({
                        ...power,
                        sleepTimeout: { ...power.sleepTimeout, acSeconds: Number(e.target.value) * 60 },
                      })
                    }
                  />
                </div>
                <button
                  className="pill"
                  onClick={() =>
                    void api
                      .setPowerTimeouts(
                        power.displayTimeout.acSeconds,
                        power.displayTimeout.dcSeconds,
                        power.sleepTimeout.acSeconds,
                        power.sleepTimeout.dcSeconds,
                      )
                      .then(setPower)
                      .catch(() => undefined)
                  }
                >
                  {copy.applyPower}
                </button>
              </section>
            </>
          )}

          {tab === "hw" && hardware && (
            <>
              <h1 className="section-title">{copy.hwTitle}</h1>
              <div className="cards">
                <article className="metric">
                  <label>{copy.board}</label>
                  <strong>{hardware.boardProduct ?? copy.unavailable}</strong>
                </article>
                <article className="metric">
                  <label>{copy.bios}</label>
                  <strong>
                    {hardware.biosVersion ?? copy.unavailable} {hardware.biosDate ?? ""}
                  </strong>
                </article>
                <article className="metric">
                  <label>{copy.cpu}</label>
                  <strong>{hardware.cpuName ?? copy.unavailable}</strong>
                </article>
                <article className="metric">
                  <label>{copy.ram}</label>
                  <strong>
                    {fmt(hardware.ramGb, 1)} GB {hardware.ramSpeedMhz ?? ""}
                  </strong>
                </article>
              </div>
              <section className="panel">
                <h2>{copy.gpuPanel}</h2>
                <p>
                  {telemetry?.gpu.name} · {copy.driver} {telemetry?.gpu.driverVersion ?? "—"} · {copy.util}{" "}
                  {fmt(telemetry?.gpu.utilizationPct)}% · {copy.vram} {fmt(telemetry?.gpu.memoryUsedMb)}/
                  {fmt(telemetry?.gpu.memoryTotalMb)} MB · {copy.clocks} {fmt(telemetry?.gpu.clockCoreMhz)}/
                  {fmt(telemetry?.gpu.clockMemMhz)} MHz
                </p>
                {telemetry?.gpu.powerLimitAdjustable ? (
                  <>
                    <div className="field">
                      <label>
                        {copy.powerSlider}
                        <span>{gpuLimit}W</span>
                      </label>
                      <input
                        type="range"
                        min={Math.round(telemetry.gpu.powerMinLimitW ?? 100)}
                        max={Math.round(telemetry.gpu.maxPowerLimitW ?? 400)}
                        value={gpuLimit}
                        onChange={(e) => setGpuLimit(Number(e.target.value))}
                      />
                    </div>
                    <button className="pill active" onClick={() => void api.setGpuPowerLimit(gpuLimit).catch(() => undefined)}>
                      {copy.applyPower}
                    </button>
                    <button className="pill" onClick={() => void api.resetGpuPowerLimit().catch(() => undefined)}>
                      {copy.resetDefault}
                    </button>
                  </>
                ) : (
                  <p className="section-hint">{copy.laptopLock}</p>
                )}
              </section>
              <div className="mode-pills">
                <button className="pill" onClick={() => void api.openSystemTarget("device")}>
                  {copy.openDevmgr}
                </button>
                <button className="pill" onClick={() => void api.openSystemTarget("power")}>
                  {copy.openPower}
                </button>
                <button className="pill" onClick={() => void api.openSystemTarget("display")}>
                  {copy.openDisplay}
                </button>
              </div>
            </>
          )}

          {tab === "drivers" && (
            <>
              <div className="toolbar">
                <div>
                  <h1 className="section-title">{copy.driversTitle}</h1>
                  <p className="section-hint">{copy.driversHint}</p>
                </div>
                <button className="pill" onClick={() => void api.drivers().then(setDrivers).catch(() => undefined)}>
                  {copy.refresh}
                </button>
              </div>
              <section className="panel">
                <p>
                  {copy.bios}: {drivers?.hardware.biosVersion ?? hardware?.biosVersion ?? "—"} · {copy.driver}:{" "}
                  {drivers?.gpuDriver ?? "—"}
                </p>
                <div className="driver-grid">
                  {(drivers?.drivers ?? []).map((row) => (
                    <article key={`${row.category}-${row.name}`} className="metric">
                      <label>{row.category}</label>
                      <strong>{row.name}</strong>
                      <p className="section-hint">
                        {row.version ?? "—"} · {row.date ?? ""}
                      </p>
                    </article>
                  ))}
                </div>
              </section>
              <section className="panel">
                <h3>{copy.pending}</h3>
                {(drivers?.pending.length ?? 0) === 0 ? (
                  <p className="section-hint">{copy.noPending}</p>
                ) : (
                  <ul>
                    {drivers?.pending.map((item) => (
                      <li key={item.title}>
                        {item.kind}: {item.title}
                      </li>
                    ))}
                  </ul>
                )}
                <div className="mode-pills">
                  <button className="pill" onClick={() => void api.openSystemTarget("update")}>
                    {copy.openWu}
                  </button>
                  <button className="pill" onClick={() => void api.openSystemTarget("optional")}>
                    {copy.openOptional}
                  </button>
                </div>
              </section>
              <section className="panel">
                <h3>{copy.vendorLinks}</h3>
                <div className="mode-pills">
                  {(drivers?.links ?? []).map((link) => (
                    <button key={link.id} className="pill" onClick={() => void api.openSystemTarget(link.url)}>
                      {link.label}
                    </button>
                  ))}
                </div>
              </section>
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
              <section className="panel">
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
