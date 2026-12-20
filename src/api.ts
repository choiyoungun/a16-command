import { invoke } from "@tauri-apps/api/core";

export type PerfMode = "quiet" | "normal" | "gaming" | "maximum";
export type RgbMode = "static" | "breathing" | "wave" | "off";

export interface AppConfig {
  language: "ko" | "en";
  lastMode: PerfMode;
  restoreModeOnStartup: boolean;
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
  powerDrawW: number | null;
  enforcedPowerLimitW: number | null;
  maxPowerLimitW: number | null;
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

export interface GetterReading {
  method: string;
  value: number | null;
  error: string | null;
}

export interface DiagnosticsSnapshot {
  wmi: WmiStatus;
  getters: GetterReading[];
  competing: {
    gccRunning: boolean;
    gprocRunning: boolean;
    processes: string[];
  };
}

export interface BootstrapPayload {
  config: AppConfig;
  mode: PerfMode;
  wmi: WmiStatus;
  hid: HidStatus;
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
  setWindowVisible: (visible: boolean) => invoke("set_window_visible", { visible }),
  pollIntervalMs: () => invoke<number>("poll_interval_ms"),
};
