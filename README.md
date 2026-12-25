# A16 Command

**A16 Command** (`a16-command`) is a lightweight open-source Windows control center for the **GIGABYTE GAMING A16 CVH** (i7-13620H, RTX 5060 Laptop 8GB, BIOS FB06). It replaces the bulky GIGABYTE Control Center for the hardware paths that this BIOS already exposes.

**A16 Command**는 GIGABYTE GAMING A16 CVH용 가벼운 오픈소스 Windows 제어 센터입니다. BIOS FB06이 이미 등록한 ACPI WMI와 키보드 HID만 사용합니다.

## Features / 기능

- Korean default UI with instant KR / EN toggle
- Four verified performance modes: Quiet, Normal, Gaming, Maximum
- Live CPU/GPU temperatures, fan RPM, and NVIDIA power telemetry
- Keyboard RGB in any color: Static, Breathing, Heartbeat, Two colors, Rainbow, Aurora, Sunset, Ocean, Forest, Candle, built-in Wave, Off
- Battery charge limit (60 / 80 / 100%) through the BIOS `SetChargePolicy` / `SetChargeStop` methods
- Read-only diagnostics for extra BIOS FB06 WMI getters
- Frameless dark window, system tray, single instance, close-to-tray
- Re-applies the last mode after startup and after sleep/hibernate resume
- Restores **Gaming** on clean exit so fans are never left in Maximum or Quiet, and re-applies your last mode on the next launch
- v0.2.0: gauges, sparkline, power options, desktop/NVIDIA support, driver center, GitHub Releases auto-update

## Safety / 안전

- Only official BIOS-validated `root\WMI` `GB_WMIACPI_Get` / `GB_WMIACPI_Set` methods
- Never writes EC registers directly
- Never calls `SetFanAdjustStatus` (0x70)
- Never loads or touches `gdrv3.sys`
- Never calls `SetNvPowerConfig` (0x51)
- Administrator rights are required because this laptop’s WMI methods need them

공식 BIOS WMI 메서드만 사용합니다. EC 레지스터 직접 쓰기, `SetFanAdjustStatus`, `gdrv3.sys`, `SetNvPowerConfig`는 사용하지 않습니다.

## Hardware paths / 하드웨어 경로

| Path | Detail |
| --- | --- |
| ACPI WMI | `root\WMI`, instance `ACPI\PNP0C14\DCK_0` |
| GPU telemetry | `nvidia-smi` with `CREATE_NO_WINDOW` |
| Keyboard RGB | USB HID `0414:8104` (fallback `8105`): LampArray usage page `0x59` for app-drawn effects, usage page `0xFF01` 9-byte feature report for Wave and Off |

## Build / 빌드

Requirements: Node 22+, Rust stable, Windows 11 for a real hardware build. Linux can still run `cargo check`, `cargo test`, and `npm run build` with mock hardware backends.

```bash
npm install
npm run build
cd src-tauri && cargo test && cargo check
```

Windows release executable:

```bash
npm run tauri build -- --no-bundle
```

The portable binary is `src-tauri/target/release/a16-command.exe`.

GitHub Actions workflow `.github/workflows/build.yml` builds on `windows-latest` and uploads artifact `a16-command-windows`.

## License

MIT
