# Shared Cross-App Modules (`src-tauri/src/modules/`)

A16 shares network stabilization with SCAR COMMAND. `net_stabilize.rs` inspects Fast Startup, AC/DC power settings, device power management and adapter properties. Applying selected changes uses one hidden PowerShell process with elevation when needed. Restoring Fast Startup only changes HiberbootEnabled.

`../catalog.rs` reuses the elevation helper and Realtek LAN settings. A16 keeps its hidapi mouse implementation in `../razer_mouse.rs` and Windows power options in `../power.rs`.

Tauri DTOs use camelCase. PowerShell payloads retain snake_case for network inspection and PascalCase for PnP device data. Use `crate::encoding::decode_windows_output` for Windows console output.
