import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow, type Window } from "@tauri-apps/api/window";
import {
  api,
  emptyGpu,
  type AppConfig,
  type DiagnosticsSnapshot,
  type DriverCenterSnapshot,
  type HardwareSnapshot,
  type HidStatus,
  type PendingUpdatesSnapshot,
  type PerfMode,
  type PowerSnapshot,
  type RgbMode,
  type TelemetrySnapshot,
  type UpdateCheck,
  type WmiStatus,
} from "./api";
import { ChargeLimit } from "./components/ChargeLimit";
import { GameMode } from "./components/GameMode";
import { Mouse } from "./components/Mouse";
import { Catalog, Stabilization } from "./components/Maintenance";
import { useLive } from "./components/useLive";
import type { Capabilities, DisplayInfo, ElevationStatus, MouseStatus } from "./api";
const preview = !("__TAURI_INTERNALS__" in window);
import { Gauge } from "./components/Gauge";
import { KeyboardPreview } from "./components/KeyboardPreview";
import { Sparkline, type Sample } from "./components/Sparkline";
import { driverLabel, t, type Lang } from "./i18n";

function currentWindow(): Window | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

type Tab = "perf" | "rgb" | "power" | "hw" | "mouse" | "diag";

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
  const [diagLoading, setDiagLoading] = useState(false);
  const [diagError, setDiagError] = useState<string | null>(null);
  const diagSeq = useRef(0);
  const [power, setPower] = useState<PowerSnapshot | null>(null);
  const [drivers, setDrivers] = useState<DriverCenterSnapshot | null>(null);
  const [pending, setPending] = useState<PendingUpdatesSnapshot | null>(null);
  const [pendingLoading, setPendingLoading] = useState(false);
  const pendingBusy = useRef(false);
  const [update, setUpdate] = useState<UpdateCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [elevation, setElevation] = useState<ElevationStatus | null>(null);
  const [elevBusy, setElevBusy] = useState(false);
  const [elevError, setElevError] = useState<string | null>(null);
  const [maximized, setMaximized] = useState(false);
  const [rgbMode, setRgbMode] = useState<RgbMode>("static");
  const [color, setColor] = useState("#38bdf8");
  const [brightness, setBrightness] = useState(80);
  const [speed, setSpeed] = useState(5);
  const [gpuLimit, setGpuLimit] = useState(85);
  const copy = t(lang);
  const [caps, setCaps] = useState<Capabilities | null>(
    preview
      ? {
          deviceKind: "laptop",
          acpiControl: true,
          gigabyteWmi: true,
          rgbKeyboard: true,
          displayRefresh: true,
          powerOptions: true,
          razerMouse: false,
          desktopGpuPower: false,
          driverCenter: true,
        }
      : null,
  );
  const [screen, setScreen] = useState<DisplayInfo | null>(
    preview ? { width: 1920, height: 1200, currentHz: 165, supportedHz: [60, 165] } : null,
  );
  const [mouse, setMouse] = useState<MouseStatus | null>(null);
  const [startup, setStartup] = useState(false);
  const [failed, setFailed] = useState(false);
  const [modeError, setModeError] = useState<string | null>(null);
  const [pendingMode, setPendingMode] = useState<PerfMode | null>(null);
  const [restoring, setRestoring] = useState<PerfMode | null>(null);
  const live = useLive();
  useEffect(() => {
    if (preview) return;
    void api
      .caps()
      .then((c) => {
        setCaps(c);
        if (c.displayRefresh) void api.display().then(setScreen);
      })
      .catch(() => setFailed(true));
    void api.startup().then(setStartup);
    const scan = () => {
      if (!document.hidden)
        void api
          .mouse()
          .then((m) => {
            setMouse(m);
            setCaps((old) => (old ? { ...old, razerMouse: m.available } : old));
            if (!m.available) setTab((old) => (old === "mouse" ? "perf" : old));
          })
          .catch(() => setFailed(true));
    };
    scan();
    const timer = setInterval(scan, 10000);
    return () => clearInterval(timer);
  }, []);
  const selector = caps?.displayRefresh && screen && (
    <select
      aria-label={copy.rate}
      title={copy.rate}
      value={screen.currentHz}
      onChange={(e) => {
        const hz = Number(e.target.value);
        if (preview) setScreen({ ...screen, currentHz: hz });
        else
          void api
            .changeRate(hz)
            .then(api.display)
            .then(setScreen)
            .catch(() => setFailed(true));
      }}
    >
      {screen.supportedHz.map((h) => (
        <option key={h} value={h}>
          {h} Hz
        </option>
      ))}
    </select>
  );

  const refreshTelemetry = useCallback(async () => {
    try {
      const snap = await api.telemetry();
      if (snap.mode) setMode(snap.mode);
      setRestoring(snap.restoring ?? null);
      setTelemetry(snap);
      setHistory((prev) => [
        ...prev.filter((v) => Date.now() - v.time < 60000),
        { time: Date.now(), cpu: snap.cpuTempC, gpu: snap.gpuTempC, power: snap.gpu.powerDrawW },
      ]);
    } catch {
      if (!preview) {
        setTelemetry(null);
        return;
      }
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
      setHistory((prev) => [
        ...prev.filter((v) => Date.now() - v.time < 60000),
        { time: Date.now(), cpu: 62, gpu: 58, power: 48.1 },
      ]);
    }
  }, []);

  const checkUpdates = useCallback(async () => {
    try {
      setUpdate(await api.checkUpdates());
    } catch {
      setUpdate({
        currentVersion: "0.5.0",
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
        setRestoring(boot.restoring);
        setRestore(boot.config.restoreModeOnStartup);
        setConfig(boot.config);
        if (boot.config.rgb) {
          setRgbMode(boot.config.rgb.mode);
          setBrightness(boot.config.rgb.brightness);
          setSpeed(boot.config.rgb.speed);
          const { red, green, blue } = boot.config.rgb;
          setColor(
            "#" + [red, green, blue].map((v) => v.toString(16).padStart(2, "0")).join(""),
          );
        }
        setWmi(boot.wmi);
        setHid(boot.hid);
        setHardware(boot.hardware);
        await refreshTelemetry();
      } catch {
        if (cancelled) return;
        if (!preview) {
          setFailed(true);
          return;
        }
        setWmi({ connected: true, instance: "MOCK\\A16", mock: true, definitionMissing: false, message: "browser preview" });
        setHid({
          connected: true,
          vendorId: 0x0414,
          productId: 0x8104,
          usagePage: 0xff01,
          mock: true,
          message: "browser preview HID 0414:8104",
        });
        preview && setHardware(mockHardware());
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
      if (!preview) {
        setFailed(true);
        return;
      }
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

  // The Windows Update search is slow, so it loads apart from the driver list
  // and never runs twice at the same time.
  const loadPending = async () => {
    if (pendingBusy.current) return;
    pendingBusy.current = true;
    setPendingLoading(true);
    try {
      setPending(await api.pendingUpdates());
    } catch (err) {
      setPending({ items: [], error: preview ? null : String(err) });
    } finally {
      pendingBusy.current = false;
      setPendingLoading(false);
    }
  };

  const loadDiag = async () => {
    const token = ++diagSeq.current;
    setDiagLoading(true);
    setDiagError(null);
    try {
      const snap = await api.diagnostics();
      if (token === diagSeq.current) setDiag(snap);
    } catch (err) {
      if (!preview) {
        // Keep the window usable: show the error inside the Diagnostics tab
        // instead of failing the whole app.
        if (token === diagSeq.current) setDiagError(String(err));
        return;
      }
      setDiag({
        wmi: { connected: true, instance: "MOCK\\A16", mock: true, definitionMissing: false, message: "browser preview" },
        getters: ["GetChargePolicy", "GetAutoFanStatus"].map((method, index) => ({
          method,
          value: index,
          error: null,
        })),
        competing: { gccRunning: false, gprocRunning: false, processes: [] },
      });
    } finally {
      if (token === diagSeq.current) setDiagLoading(false);
    }
  };

  useEffect(() => {
    if (tab === "diag") void loadDiag();
    if (tab === "rgb")
      void api
        .hidStatus()
        .then(setHid)
        .catch(() => undefined);
    if (tab === "power" && caps?.powerOptions) void loadPower();
    if (tab === "hw") {
      void api
        .hardware()
        .then(setHardware)
        .catch(() => preview && setHardware(mockHardware()));
      void refreshTelemetry();
    }
    if (tab === "hw" && caps?.driverCenter) {
      void loadPending();
      void api
        .drivers()
        .then(setDrivers)
        .catch(
          () =>
            preview &&
            setDrivers({
              hardware: mockHardware(),
              gpuDriver: "572.16",
              drivers: [],
              links: [
                { id: "nvidia", label: "NVIDIA GeForce Drivers", url: "https://www.nvidia.com/Download/index.aspx" },
              ],
              mock: true,
            }),
        );
    }
  }, [tab, refreshTelemetry, caps?.powerOptions, caps?.driverCenter]);

  const gigabyteBoard = hardware?.boardManufacturer?.toUpperCase().includes("GIGABYTE") ?? false;

  const applyMode = async (next: PerfMode) => {
    setBusy(true);
    setModeError(null);
    setPendingMode(next);
    setRestoring(null);
    try {
      setMode(preview ? next : await api.setMode(next));
    } catch (err) {
      setModeError(`${copy.modeFailed} ${String(err)}`);
    } finally {
      setPendingMode(null);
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

  function lighting(
    patch: Partial<{ mode: RgbMode; color: string; brightness: number; speed: number }>,
    picker = false,
  ) {
    const next = { mode: rgbMode, color, brightness, speed, ...patch };
    setRgbMode(next.mode);
    setColor(next.color);
    setBrightness(next.brightness);
    setSpeed(next.speed);
    if (!preview)
      live.send(
        () =>
          api
            .setRgb({ mode: next.mode, ...hexToRgb(next.color), brightness: next.brightness, speed: next.speed })
            .then(setHid),
        picker,
      );
  }
  const desktop = caps?.deviceKind === "desktop";
  const gccActive = Boolean(diag?.competing.gccRunning || diag?.competing.gprocRunning);
  const gpuMax = telemetry?.gpu.maxPowerLimitW ?? 85;
  const win = () => currentWindow();
  useEffect(() => {
    if (preview) {
      setElevation({ supported: true, elevated: false, noUacLauncher: false });
      return;
    }
    void api
      .elevation()
      .then(setElevation)
      .catch(() => undefined);
  }, []);

  const runElevation = async (action: () => Promise<ElevationStatus | void>) => {
    setElevBusy(true);
    setElevError(null);
    try {
      const next = await action();
      if (next) setElevation(next);
    } catch (err) {
      setElevError(String(err));
    } finally {
      setElevBusy(false);
    }
  };

  const modeLabel = useMemo(
    () => ({ quiet: copy.quiet, normal: copy.normal, gaming: copy.gaming, maximum: copy.maximum }),
    [copy],
  );

  // Mode being applied right now, by a click or by the startup restore.
  const applying = pendingMode ?? restoring;
  const shownMode = applying ?? mode;

  return (
    <div className={`app-shell theme-${shownMode}`}>
      <header className="titlebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <div className="brand-mark" />
          <div data-tauri-drag-region>
            <strong>{copy.appName}</strong>
            <div>
              <span>v0.5.0 · {copy.subtitle}</span>
            </div>
          </div>
          {caps?.gigabyteWmi && (
            <span className="mode-badge">
              {modeLabel[shownMode]}
              {applying && ` · ${copy.applying}`}
            </span>
          )}
          {caps && <span className="badge">{desktop ? copy.desktopBadge : copy.laptopBadge}</span>}
          {preview && copy.preview}
          {failed && <button onClick={() => setFailed(false)}>{copy.error}</button>}
        </div>
        <div className="title-actions">
          {selector}
          <button className="lang-btn" onClick={() => void checkUpdates()}>
            {update?.updateAvailable ? "◆" : update?.status === "error" ? "!" : update ? "●" : "○"} {copy.checkUpdate}
          </button>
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
              ["mouse", copy.mouse],
              ["power", copy.tabPower],
              ["hw", copy.tabHw],
              ["diag", copy.tabDiag],
            ] as const
          )
            .filter(([id]) =>
              id === "rgb"
                ? caps?.rgbKeyboard
                : id === "mouse"
                  ? caps?.razerMouse && mouse?.available
                  : id === "diag"
                    ? caps?.acpiControl
                    : true,
            )
            .map(([id, label]) => (
              <button key={id} className={tab === id ? "active" : ""} onClick={() => setTab(id)}>
                {label}
              </button>
            ))}
        </nav>

        <main key={tab} className="content">
          {tab === "mouse" && mouse?.available && <Mouse lang={lang} mouse={mouse} presets={PRESETS} />}
          {tab === "perf" && (
            <>
              <div className="toolbar hero">
                <div>
                  <h1 className="section-title">{copy.live}</h1>
                  <p className="section-hint">
                    {hardware?.boardProduct} · {telemetry?.gpu.name ?? copy.unavailable}
                  </p>
                </div>
                {caps?.acpiControl && (
                  <div className="badges">
                    <span className={`badge ${wmi?.connected ? "ok" : "warn"}`}>
                      {copy.wmi}: {wmi?.connected ? (wmi.mock ? copy.mock : copy.connected) : copy.disconnected}
                    </span>
                  </div>
                )}
              </div>
              {caps?.deviceKind === "laptop" && elevation && !elevation.elevated && (
                <section className="elevation-banner">
                  <div>
                    <strong>{copy.elevTitle}</strong>
                    <p>{copy.elevHint}</p>
                  </div>
                  <div className="elevation-actions">
                    <button
                      className="pill active"
                      disabled={elevBusy || preview}
                      onClick={() => void runElevation(() => api.relaunchAsAdmin())}
                    >
                      {copy.elevRelaunch}
                    </button>
                    {!elevation.noUacLauncher ? (
                      <button
                        className="pill"
                        disabled={elevBusy || preview}
                        onClick={() => void runElevation(() => api.installNoUacLauncher())}
                      >
                        {copy.elevPin}
                      </button>
                    ) : (
                      <span className="badge ok">{copy.elevPinned}</span>
                    )}
                  </div>
                  {elevError && <span className="elevation-error">{elevError}</span>}
                </section>
              )}
              {caps?.deviceKind === "laptop" && gigabyteBoard && wmi?.definitionMissing && (
                <section className="elevation-banner">
                  <div>
                    <strong>{copy.wmiMissingTitle}</strong>
                    <p>{copy.wmiMissing}</p>
                  </div>
                </section>
              )}
              <div className="gauge-grid">
                {(preview || telemetry?.cpuTempC != null) && (
                  <Gauge label={copy.cpuTemp} value={telemetry?.cpuTempC ?? null} max={100} unit={copy.unitC} />
                )}
                {(preview || telemetry?.gpuTempC != null) && (
                  <Gauge label={copy.gpuTemp} value={telemetry?.gpuTempC ?? null} max={100} unit={copy.unitC} />
                )}
                {(preview || telemetry?.cpuFanRpm != null) && (
                  <Gauge
                    label={copy.cpuFan}
                    value={telemetry?.cpuFanRpm ?? null}
                    max={6000}
                    unit={copy.unitRpm}
                    kind="fan"
                  />
                )}
                {(preview || telemetry?.gpuFanRpm != null) && (
                  <Gauge
                    label={copy.gpuFan}
                    value={telemetry?.gpuFanRpm ?? null}
                    max={6000}
                    unit={copy.unitRpm}
                    kind="fan"
                  />
                )}
                {!preview && telemetry?.gpuFanRpm == null && telemetry?.gpu.fanSpeedPct != null && (
                  <Gauge label={copy.gpuFan} value={telemetry.gpu.fanSpeedPct} max={100} unit="%" kind="fan" />
                )}
                {(preview || telemetry?.gpu.powerDrawW != null) && (
                  <Gauge
                    label={copy.gpuPower}
                    value={telemetry?.gpu.powerDrawW ?? null}
                    max={gpuMax}
                    unit={`${copy.unitW} / ${fmt(telemetry?.gpu.enforcedPowerLimitW)} / ${fmt(gpuMax)}`}
                    kind="power"
                  />
                )}
              </div>
              <h2 className="section-title">{copy.history}</h2>
              <Sparkline
                current={copy.current}
                peak={copy.peak}
                samples={history}
                labels={{ cpu: copy.cpuTemp, gpu: copy.gpuTemp, power: copy.gpuPower }}
              />
              {caps?.gigabyteWmi && (
                <>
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
                      <button
                        key={id}
                        className={`mode ${shownMode === id ? "active" : ""}`}
                        disabled={busy}
                        onClick={() => void applyMode(id)}
                      >
                        <h3>
                          <svg
                            viewBox="0 0 24 24"
                            width="24"
                            height="24"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="2"
                          >
                            <path
                              d={
                                {
                                  quiet: "M20 3Q1 3 5 18Q19 23 20 3ZM2 22L15 9",
                                  normal: "M2 12L7 12L10 4L14 20L17 12H22",
                                  gaming: "M14 2L4 14H11L9 22L20 9H13Z",
                                  maximum: "M3 18L12 10L21 18M3 11L12 3L21 11",
                                }[id]
                              }
                            />
                          </svg>
                          {modeLabel[id]}
                        </h3>
                        <p>
                          {applying === id
                            ? copy.applying
                            : id === "quiet"
                            ? copy.quietDesc
                            : id === "normal"
                              ? copy.normalDesc
                              : id === "gaming"
                                ? copy.gamingDesc
                                : copy.maximumDesc}
                        </p>
                      </button>
                    ))}
                  </div>
                  {modeError && <p className="elevation-error">{modeError}</p>}
                  {!modeError && !applying && telemetry?.restoreError && (
                    <p className="elevation-error">
                      {copy.restoreFailed} {telemetry.restoreError}
                    </p>
                  )}
                  <GameMode
                    lang={lang}
                    config={config}
                    game={telemetry?.game ?? null}
                    modeLabel={modeLabel}
                    onConfig={setConfig}
                  />
                  <p className="footer-note">{copy.safety}</p>
                </>
              )}{" "}
            </>
          )}

          {tab === "rgb" && (
            <>
              <h1 className="section-title">{copy.rgbTitle}</h1>
              <p className="section-hint">{copy.rgbHint}</p>
              <div className="rgb-layout">
                <section className="panel">
                  <div className="mode-pills">
                    {(["static", "breathing", "wave", "cycle", "off"] as const).map((id) => (
                      <button
                        key={id}
                        className={`pill ${rgbMode === id ? "active" : ""}`}
                        onClick={() => lighting({ mode: id })}
                      >
                        {copy[id]}
                      </button>
                    ))}
                  </div>
                  {rgbMode === "cycle" && <small className="sync cycle-hint">{copy.cycleHint}</small>}
                  <div className={`field ${rgbMode === "cycle" || rgbMode === "off" ? "disabled" : ""}`}>
                    <label>
                      <span>{copy.color}</span>
                      <span>{color}</span>
                    </label>
                    <input
                        type="color"
                        value={color}
                        disabled={rgbMode === "cycle" || rgbMode === "off"}
                        onChange={(e) => lighting({ color: e.target.value }, true)}
                      />
                  </div>
                  <div className={`presets ${rgbMode === "cycle" || rgbMode === "off" ? "disabled" : ""}`}>
                    {PRESETS.map((preset) => (
                      <button
                        key={preset}
                        className="swatch"
                        style={{ background: preset }}
                        onClick={() => lighting({ color: preset })}
                      />
                    ))}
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
                      onChange={(e) => lighting({ brightness: +e.target.value })}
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
                      onChange={(e) => lighting({ speed: +e.target.value })}
                    />
                  </div>
                  <small className="sync">{live.status === "pending" ? "…" : live.status && copy[live.status]}</small>
                </section>
                <section className="panel">
                  <KeyboardPreview speed={speed} mode={rgbMode} color={color} brightness={brightness} />
                </section>
              </div>
            </>
          )}

          {tab === "power" && <Stabilization lang={lang} />}
          {tab === "power" && (
            <section className="panel toolbar">
              <label className="toggle">
                <input
                  type="checkbox"
                  checked={startup}
                  onChange={(e) => {
                    const value = e.target.checked;
                    if (preview) setStartup(value);
                    else
                      void api
                        .setStartup(value)
                        .then((c) => {
                          setConfig(c);
                          setStartup(c.autostart);
                        })
                        .catch(() => setFailed(true));
                  }}
                />
                {copy.startup}
              </label>
              {selector && (
                <label>
                  {copy.rate} · {screen?.width} × {screen?.height} {selector}
                </label>
              )}
            </section>
          )}

          {tab === "power" && elevation?.supported && (
            <section className="panel toolbar">
              <div>
                <strong>{copy.noUacTitle}</strong>
                <p className="section-hint">{copy.noUacHint}</p>
                <span className={`badge ${elevation.elevated ? "ok" : "warn"}`}>
                  {elevation.elevated ? copy.elevatedNow : copy.notElevated}
                </span>{" "}
                <span className={`badge ${elevation.noUacLauncher ? "ok" : ""}`}>
                  {elevation.noUacLauncher ? copy.noUacOn : copy.noUacOff}
                </span>
                {elevError && <p className="elevation-error">{elevError}</p>}
              </div>
              <div className="elevation-actions">
                {!elevation.elevated && (
                  <button
                    className="pill"
                    disabled={elevBusy || preview}
                    onClick={() => void runElevation(() => api.relaunchAsAdmin())}
                  >
                    {copy.elevRelaunch}
                  </button>
                )}
                {elevation.noUacLauncher ? (
                  <button
                    className="pill"
                    disabled={elevBusy || preview}
                    onClick={() => void runElevation(() => api.removeNoUacLauncher())}
                  >
                    {copy.noUacRemove}
                  </button>
                ) : (
                  <button
                    className="pill active"
                    disabled={elevBusy || preview}
                    onClick={() => void runElevation(() => api.installNoUacLauncher())}
                  >
                    {copy.noUacTitle}
                  </button>
                )}
              </div>
            </section>
          )}
          {tab === "power" && caps?.powerOptions && power && (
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
              {power.battery.hasBattery && gigabyteBoard && (
                <ChargeLimit
                  lang={lang}
                  elevated={elevation?.elevated ?? false}
                  definitionMissing={wmi?.definitionMissing ?? false}
                />
              )}
              <h2 className="section-title">{copy.plans}</h2>
              <div className="mode-pills">
                {power.plans.map((plan) => (
                  <button
                    key={plan.guid}
                    className={`pill ${plan.active ? "active" : ""}`}
                    onClick={() =>
                      void api
                        .setPowerPlan(plan.guid)
                        .then(setPower)
                        .catch(() => undefined)
                    }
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
                    onChange={(e) =>
                      setPower({ ...power, processor: { ...power.processor, maxAc: Number(e.target.value) } })
                    }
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
                    onChange={(e) =>
                      setPower({ ...power, processor: { ...power.processor, maxDc: Number(e.target.value) } })
                    }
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
                {caps?.gigabyteWmi && (
                  <>
                    <label className="toggle">
                      <input
                        type="checkbox"
                        checked={config?.autoSwitchOnPowerSource ?? false}
                        onChange={(e) => {
                          const enabled = e.target.checked;
                          const acMode = config?.acMode ?? "gaming";
                          const batteryMode = config?.batteryMode ?? "quiet";
                          void api
                            .setPowerAutoswitch(enabled, acMode, batteryMode)
                            .then(setConfig)
                            .catch(() => undefined);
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
                              .setPowerAutoswitch(
                                config?.autoSwitchOnPowerSource ?? false,
                                id,
                                config?.batteryMode ?? "quiet",
                              )
                              .then(setConfig)
                              .catch(() => undefined)
                          }
                        >
                          {copy.acMode}: {modeLabel[id]}
                        </button>
                      ))}
                    </div>
                  </>
                )}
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
              <button className="pill" onClick={() => void checkUpdates()}>
                {copy.checkUpdate} · v{update?.currentVersion ?? "0.5.0"}
              </button>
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
              {telemetry?.gpu.name && (
                <section className="panel">
                  <h2>{copy.gpuPanel}</h2>
                  <p>
                    {telemetry?.gpu.name} · {copy.driver} {telemetry?.gpu.driverVersion ?? "—"} · {copy.util}{" "}
                    {fmt(telemetry?.gpu.utilizationPct)}% · {copy.vram} {fmt(telemetry?.gpu.memoryUsedMb)}/
                    {fmt(telemetry?.gpu.memoryTotalMb)} MB · {copy.clocks} {fmt(telemetry?.gpu.clockCoreMhz)}/
                    {fmt(telemetry?.gpu.clockMemMhz)} MHz
                  </p>
                  {caps?.desktopGpuPower && telemetry?.gpu.powerLimitAdjustable ? (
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
                      <button
                        className="pill active"
                        onClick={() => void api.setGpuPowerLimit(gpuLimit).catch(() => undefined)}
                      >
                        {copy.applyPower}
                      </button>
                      <button className="pill" onClick={() => void api.resetGpuPowerLimit().catch(() => undefined)}>
                        {copy.resetDefault}
                      </button>
                    </>
                  ) : (
                    !desktop && <p className="section-hint">{copy.laptopLock}</p>
                  )}
                </section>
              )}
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

          {tab === "hw" && caps?.driverCenter && (
            <>
              <div className="toolbar">
                <div>
                  <h1 className="section-title">{copy.driversTitle}</h1>
                  <p className="section-hint">{copy.driversHint}</p>
                </div>
                <button
                  className="pill"
                  onClick={() => {
                    void loadPending();
                    void api
                      .drivers()
                      .then(setDrivers)
                      .catch(() => undefined);
                  }}
                >
                  {copy.refresh}
                </button>
              </div>
              <Catalog lang={lang} />
              <section className="panel">
                <p>
                  {copy.bios}: {drivers?.hardware.biosVersion ?? hardware?.biosVersion ?? "—"} · {copy.driver}:{" "}
                  {drivers?.gpuDriver ?? telemetry?.gpu.driverVersion ?? "—"}
                </p>
                <div className="driver-grid">
                  {(drivers?.drivers ?? []).map((row) => (
                    <article key={`${row.category}-${row.name}`} className="metric">
                      <label>{driverLabel(lang, row.category, row.category)}</label>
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
                {pendingLoading || !pending ? (
                  <p className="section-hint">{copy.pendingLoading}</p>
                ) : pending.error !== null ? (
                  <p className="section-hint">{copy.pendingFailed}</p>
                ) : pending.items.length === 0 ? (
                  <p className="section-hint">{copy.noPending}</p>
                ) : (
                  <ul>
                    {pending.items.map((item, index) => (
                      <li key={`${index}-${item.title}`}>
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
                      {driverLabel(lang, link.id, link.label)}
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
                <button className="pill" disabled={diagLoading} onClick={() => void loadDiag()}>
                  {diagLoading ? copy.diagLoading : copy.refresh}
                </button>
              </div>
              {diagLoading && !diag && <div className="badge">{copy.diagLoading}</div>}
              {diagError && <div className="badge warn">{copy.diagFailed}: {diagError}</div>}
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
