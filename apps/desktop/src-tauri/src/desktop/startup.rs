use super::platform;
use crate::identity;
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

const TRIAL_REFUSAL: &str = "le démarrage automatique est coupé dans la version d'essai";

pub fn repair(app: &AppHandle) {
    if !identity::TRIAL {
        platform::shell().repair_autostart(&app.package_info().name);
    }
}

#[tauri::command]
pub fn autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    if identity::TRIAL {
        return Err(TRIAL_REFUSAL.to_string());
    }
    let launcher = app.autolaunch();
    launcher.disable().map_err(|error| error.to_string())?;
    if enabled {
        platform::shell().enable_autostart(&app.package_info().name)?;
    }
    launcher.is_enabled().map_err(|error| error.to_string())
}
