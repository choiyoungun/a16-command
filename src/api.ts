import { invoke } from "@tauri-apps/api/core";

export type PerfMode = "quiet" | "normal" | "gaming" | "maximum";
export type RgbMode = "static" | "breathing" | "wave" | "off";

export interface AppConfig {
  language: "ko" | "en";
  lastMode: PerfMode;
  restoreModeOnStartup: boolean;
  autoSwitchOnPowerSource: boolean;
  acMode: PerfMode;
  batteryMode: PerfMode;
}

export interface WmiStatus {
  connected: boolean;
  instance: string | null;
  mock: boolean;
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
  pending: { title: string; kind: string }[];
  pendingError: string | null;
  links: { id: string; label: string; url: string }[];
  mock: boolean;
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

export const api = {
  bootstrap: () => invoke<BootstrapPayload>("bootstrap"),
  telemetry: () => invoke<TelemetrySnapshot>("get_telemetry"),
  setMode: (mode: PerfMode) => invoke<PerfMode>("set_mode", { mode }),
  diagnostics: () => invoke<DiagnosticsSnapshot>("get_diagnostics"),
  hidStatus: () => invoke<HidStatus>("get_hid_status"),
  setRgb: (request: RgbRequest) => invoke<HidStatus>("set_rgb", { request }),
  setLanguage: (language: "ko" | "en") => invoke<AppConfig>("set_language", { language }),
  setRestoreOnStartup: (enabled: boolean) =>
    invoke<AppConfig>("set_restore_on_startup", { enabled }),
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
  openSystemTarget: (kind: string) => invoke("open_system_target", { kind }),
  checkUpdates: () => invoke<UpdateCheck>("check_updates"),
  applyUpdate: (downloadUrl: string) => invoke("apply_update", { downloadUrl }),
};
