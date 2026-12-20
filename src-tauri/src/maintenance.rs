use crate::{catalog, modules::net_stabilize as net};
use tauri::async_runtime::spawn_blocking;

#[tauri::command]
pub async fn get_net_stabilize_status() -> Result<net::NetStabilizeStatus, String> {
    spawn_blocking(net::get_net_stabilize_status).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_net_stabilize(req: net::NetStabilizeRequest) -> Result<net::NetStabilizeApplyResult, String> {
    spawn_blocking(move || net::apply_net_stabilize(req)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_catalog_drivers() -> Result<catalog::CatalogScanReport, String> {
    if !cfg!(windows) { return Err("Windows only".into()); }
    spawn_blocking(catalog::scan_catalog_drivers).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_catalog_driver(update_id: String, is_realtek_lan: bool) -> Result<catalog::CatalogInstallResult, String> {
    spawn_blocking(move || catalog::install_catalog_driver(&update_id, is_realtek_lan))
        .await.map_err(|e| e.to_string())?
}
