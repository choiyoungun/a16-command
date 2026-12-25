import { invoke } from "@tauri-apps/api/core";

export interface ElevationStatus {
  supported: boolean;
  elevated: boolean;
  noUacLauncher: boolean;
}


export type PerfMode = "quiet" | "normal" | "gaming" | "maximum";
export type RgbMode =
  | "static"
  | "breathing"
  | "heartbeat"
  | "duo"
  | "cycle"
  | "aurora"
  | "sunset"
  | "ocean"
  | "forest"
  | "candle"
  | "wave"
  | "off";

export interface AppConfig {
  autostart: boolean;
  startMinimized: boolean;
  language: "ko" | "en";
  lastMode: PerfMode;
  restoreModeOnStartup: boolean;
  autoSwitchOnPowerSource: boolean;
  acMode: PerfMode;
  batteryMode: PerfMode;
  rgb?: RgbRequest | null;
  chargeLimit?: number | null;
  autoGameMode?: boolean;
  gamePaths?: string[];
}

export interface GameStatus {
  name: string;
  returnTo: PerfMode | null;
}

export interface OpenProgram {
  name: string;
  title: string;
  path: string;
}

export interface ChargeLimitStatus {
  available: boolean;
  active: number | null;
  saved: number | null;
  error: string | null;
}

export interface WmiStatus {
  connected: boolean;
  instance: string | null;
  mock: boolean;
  definitionMissing: boolean;
  message: string;
}

export interface HidStatus {
  connected: boolean;
  vendorId: number;
  productId: number | null;
  usagePage: number;
  mock: boolean;
  message: string;
}

export interface GpuTelemetry {
  name: string | null;
  driverVersion: string | null;
  temperatureC: number | null;
  utilizationPct: number | null;
  memoryUsedMb: number | null;
  memoryTotalMb: number | null;
  clockCoreMhz: number | null;
  clockMemMhz: number | null;
  fanSpeedPct: number | null;
  powerDrawW: number | null;
  powerMinLimitW: number | null;
  powerDefaultLimitW: number | null;
  enforcedPowerLimitW: number | null;
  maxPowerLimitW: number | null;
  powerLimitAdjustable: boolean;
  available: boolean;
  error: string | null;
}

export interface TelemetrySnapshot {
  mode?: PerfMode;
  restoring?: PerfMode | null;
  restoreError?: string | null;
  game?: GameStatus | null;
  cpuTempC: number | null;
  gpuTempC: number | null;
  cpuFanRpm: number | null;
  gpuFanRpm: number | null;
  gpu: GpuTelemetry;
  wmiOk: boolean;
  errors: string[];
}

export interface HardwareSnapshot {
  formFactor: string;
  gigabyteLaptop: boolean;
  desktopMode: boolean;
  hasBattery: boolean;
  boardManufacturer: string | null;
  boardProduct: string | null;
  boardVersion: string | null;
  biosVersion: string | null;
  biosDate: string | null;
  cpuName: string | null;
  cpuCores: number | null;
  cpuThreads: number | null;
  ramGb: number | null;
  ramSpeedMhz: number | null;
  mock: boolean;
}

export interface DiagnosticsSnapshot {
  wmi: WmiStatus;
  getters: { method: string; value: number | null; error: string | null }[];
  competing: { gccRunning: boolean; gprocRunning: boolean; processes: string[] };
}

export interface PowerSnapshot {
  battery: {
    percent: number | null;
    acOnline: boolean;
    charging: boolean;
    remainingSeconds: number | null;
    hasBattery: boolean;
    mock: boolean;
  };
  plans: { guid: string; name: string; active: boolean }[];
  processor: { maxAc: number; maxDc: number; boostAc: number; boostDc: number };
  displayTimeout: { acSeconds: number; dcSeconds: number };
  sleepTimeout: { acSeconds: number; dcSeconds: number };
  mock: boolean;
  error: string | null;
}

export interface DriverCenterSnapshot {
  hardware: HardwareSnapshot;
  gpuDriver: string | null;
  drivers: {
    name: string;
    version: string | null;
    date: string | null;
    class: string;
    manufacturer: string | null;
    category: string;
  }[];
  links: { id: string; label: string; url: string }[];
  mock: boolean;
}

export interface PendingUpdatesSnapshot {
  items: { title: string; kind: string }[];
  error: string | null;
}

export interface UpdateCheck {
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  notes: string | null;
  downloadUrl: string | null;
  status: string;
  message: string;
}

export interface BootstrapPayload {
  config: AppConfig;
  mode: PerfMode;
  restoring: PerfMode | null;
  wmi: WmiStatus;
  hid: HidStatus;
  hardware: HardwareSnapshot;
  version: string;
  platform: string;
}

export interface RgbRequest {
  mode: RgbMode;
  red: number;
  green: number;
  blue: number;
  brightness: number;
  speed: number;
  second?: [number, number, number];
}

export const emptyGpu = (): GpuTelemetry => ({
  name: "NVIDIA GeForce RTX 5060 Laptop GPU",
  driverVersion: "572.16",
  temperatureC: 58,
  utilizationPct: 22,
  memoryUsedMb: 1024,
  memoryTotalMb: 8192,
  clockCoreMhz: 1800,
  clockMemMhz: 8000,
  fanSpeedPct: 41,
  powerDrawW: 48.1,
  powerMinLimitW: 50,
  powerDefaultLimitW: 50,
  enforcedPowerLimitW: 75,
  maxPowerLimitW: 85,
  powerLimitAdjustable: false,
  available: true,
  error: null,
});

export interface Capabilities {
  deviceKind: "desktop" | "laptop";
  acpiControl: boolean;
  gigabyteWmi: boolean;
  rgbKeyboard: boolean;
  displayRefresh: boolean;
  powerOptions: boolean;
  razerMouse: boolean;
  desktopGpuPower: boolean;
  driverCenter: boolean;
}
export interface DisplayInfo {
  currentHz: number;
  supportedHz: number[];
  width: number;
  height: number;
}
export interface Lighting {
  effect: string | null;
  color: string | null;
  brightness: number;
}
export interface MouseStatus {
  logo: Lighting | null;
  scroll: Lighting | null;
  available: boolean;
  name: string;
  battery: number | null;
  charging: boolean | null;
  dpi: number | null;
  pollingRate: number | null;
}
export interface NetStatus {
  available: boolean;
  isElevated: boolean;
  fastStartupDisabled: boolean | null;
  powercfgItems: { id: "pcie_aspm" | "wifi_power" | "usb_suspend"; optimized: boolean; acValue: number | null; dcValue: number | null }[];
  wmiTotalTargets: number;
  wmiDisabledCount: number;
  wmiRequiresAdmin: boolean;
  adapterProps: { adapterName: string; keyword: string; displayName: string; optimized: boolean }[];
  allOptimized: boolean;
}
export interface CatalogItem {
  deviceName: string;
  hardwareId: string;
  installedVersion: string;
  installedDate: string;
  catalogUpdateId: string | null;
  catalogVersion: string | null;
  catalogDate: string | null;
  status: "update_available" | "up_to_date" | "not_found";
  isRealtekLan: boolean;
}
export const api = {
  netStatus: () => invoke<NetStatus>("get_net_stabilize_status"),
  stabilize: (restoreFastStartup: boolean) =>
    invoke<{ ok: boolean; message: string; status: NetStatus }>("apply_net_stabilize", {
      req: { fastStartup: true, restoreFastStartup, powercfg: !restoreFastStartup,
        wmiPowerMgmt: !restoreFastStartup, adapterAdvanced: !restoreFastStartup },
    }),
  scanCatalog: () => invoke<{ items: CatalogItem[] }>("scan_catalog_drivers"),
  installCatalog: (updateId: string, isRealtekLan: boolean) =>
    invoke<{ signatureVerified: boolean; signerSubject: string; message: string }>(
      "install_catalog_driver", { updateId, isRealtekLan }),
  caps: () => invoke<Capabilities>("get_capabilities"),
  display: () => invoke<DisplayInfo>("get_display_refresh_rates"),
  changeRate: (hz: number) => invoke<number>("set_display_refresh_rate", { hz }),
  startup: () => invoke<boolean>("get_autostart"),
  setStartup: (enabled: boolean) => invoke<AppConfig>("set_autostart", { enabled }),
  mouse: () => invoke<MouseStatus>("get_razer_mouse_status"),
  dpi: (dpi: number) => invoke<void>("set_razer_mouse_dpi", { dpi }),
  polling: (hz: number) => invoke<void>("set_razer_mouse_polling_rate", { hz }),
  lighting: (zone: string, effect: string, color: string, brightness: number) =>
    invoke<void>("set_razer_mouse_rgb", {
      zone,
      effect,
      rgb: [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16)),
      brightness: Math.round(brightness * 2.55),
    }),
  bootstrap: () => invoke<BootstrapPayload>("bootstrap"),
  telemetry: () => invoke<TelemetrySnapshot>("get_telemetry"),
  setMode: (mode: PerfMode) => invoke<PerfMode>("set_mode", { mode }),
  diagnostics: () => invoke<DiagnosticsSnapshot>("get_diagnostics"),
  hidStatus: () => invoke<HidStatus>("get_hid_status"),
  setRgb: (request: RgbRequest) => invoke<HidStatus>("set_rgb", { request }),
  setLanguage: (language: "ko" | "en") => invoke<AppConfig>("set_language", { language }),
  setRestoreOnStartup: (enabled: boolean) => invoke<AppConfig>("set_restore_on_startup", { enabled }),
  setPowerAutoswitch: (enabled: boolean, acMode: PerfMode, batteryMode: PerfMode) =>
    invoke<AppConfig>("set_power_autoswitch", { enabled, acMode, batteryMode }),
  setWindowVisible: (visible: boolean) => invoke("set_window_visible", { visible }),
  pollIntervalMs: () => invoke<number>("poll_interval_ms"),
  power: () => invoke<PowerSnapshot>("get_power"),
  setPowerPlan: (guid: string) => invoke<PowerSnapshot>("set_power_plan", { guid }),
  setProcessorPower: (maxAc: number, maxDc: number, boostAc: number, boostDc: number) =>
    invoke<PowerSnapshot>("set_processor_power", { maxAc, maxDc, boostAc, boostDc }),
  setPowerTimeouts: (displayAc: number, displayDc: number, sleepAc: number, sleepDc: number) =>
    invoke<PowerSnapshot>("set_power_timeouts", { displayAc, displayDc, sleepAc, sleepDc }),
  hardware: () => invoke<HardwareSnapshot>("get_hardware"),
  setGpuPowerLimit: (watts: number) => invoke<GpuTelemetry>("set_gpu_power_limit", { watts }),
  resetGpuPowerLimit: () => invoke<GpuTelemetry>("reset_gpu_power_limit"),
  drivers: () => invoke<DriverCenterSnapshot>("get_drivers"),
  pendingUpdates: () => invoke<PendingUpdatesSnapshot>("get_pending_updates"),
  openSystemTarget: (kind: string) => invoke("open_system_target", { kind }),
  checkUpdates: () => invoke<UpdateCheck>("check_updates"),
  applyUpdate: (downloadUrl: string) => invoke("apply_update", { downloadUrl }),
  elevation: () => invoke<ElevationStatus>("get_elevation_status"),
  chargeLimit: () => invoke<ChargeLimitStatus>("get_charge_limit"),
  setChargeLimit: (percent: number) => invoke<ChargeLimitStatus>("set_charge_limit", { percent }),
  openPrograms: () => invoke<OpenProgram[]>("list_open_programs"),
  setGameMode: (enabled: boolean, paths: string[]) =>
    invoke<AppConfig>("set_game_mode", { enabled, paths }),
  relaunchAsAdmin: () => invoke<void>("relaunch_as_admin"),
  installNoUacLauncher: () => invoke<ElevationStatus>("install_no_uac_launcher"),
  removeNoUacLauncher: () => invoke<ElevationStatus>("remove_no_uac_launcher"),
};
