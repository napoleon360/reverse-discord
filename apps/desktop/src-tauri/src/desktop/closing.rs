use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

use super::app_icon::AppIconChoice;

const PREFS_FILE: &str = "desktop.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DesktopPrefs {
    pub close_to_tray: bool,
    pub app_icon: AppIconChoice,
}

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            app_icon: AppIconChoice::Classic,
        }
    }
}

impl DesktopPrefs {
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

pub struct Closing {
    close_to_tray: AtomicBool,
    app_icon: Mutex<AppIconChoice>,
    path: Option<PathBuf>,
}

impl Closing {
    pub fn load(app: &AppHandle) -> Self {
        let path = app
            .path()
            .app_config_dir()
            .ok()
            .map(|dir| dir.join(PREFS_FILE));
        let prefs = path.as_deref().map(DesktopPrefs::load).unwrap_or_default();
        Self {
            close_to_tray: AtomicBool::new(prefs.close_to_tray),
            app_icon: Mutex::new(prefs.app_icon),
            path,
        }
    }

    pub fn to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::Relaxed)
    }

    pub fn app_icon(&self) -> AppIconChoice {
        *super::lock(&self.app_icon)
    }

    fn prefs(&self) -> DesktopPrefs {
        DesktopPrefs {
            close_to_tray: self.to_tray(),
            app_icon: self.app_icon(),
        }
    }

    pub fn store(&self, next: DesktopPrefs) -> Result<DesktopPrefs, String> {
        if let Some(path) = self.path.as_deref() {
            next.save(path)
                .map_err(|_| "Le réglage n'a pas pu être enregistré.".to_owned())?;
        }
        self.close_to_tray
            .store(next.close_to_tray, Ordering::Relaxed);
        *super::lock(&self.app_icon) = next.app_icon;
        Ok(next)
    }
}

#[tauri::command]
pub fn desktop_prefs(closing: State<'_, Closing>) -> DesktopPrefs {
    closing.prefs()
}

#[tauri::command]
pub fn set_close_to_tray(
    closing: State<'_, Closing>,
    enabled: bool,
) -> Result<DesktopPrefs, String> {
    closing.store(DesktopPrefs {
        close_to_tray: enabled,
        ..closing.prefs()
    })
}

#[tauri::command]
pub fn set_app_icon(
    app: AppHandle,
    closing: State<'_, Closing>,
    icon: AppIconChoice,
) -> Result<DesktopPrefs, String> {
    let saved = closing.store(DesktopPrefs {
        app_icon: icon,
        ..closing.prefs()
    })?;
    super::app_icon::show(&app, icon);
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_to_the_tray_is_the_default_and_survives_a_round_trip() {
        assert!(DesktopPrefs::default().close_to_tray);
        assert!(DesktopPrefs::from_json("not json").close_to_tray);
        assert!(DesktopPrefs::from_json("{}").close_to_tray);
        assert!(!DesktopPrefs::from_json(r#"{"closeToTray":false}"#).close_to_tray);
        assert_eq!(DesktopPrefs::default().app_icon, AppIconChoice::Classic);
        assert_eq!(
            DesktopPrefs::from_json(r#"{"appIcon":"ember"}"#).app_icon,
            AppIconChoice::Ember
        );
        assert_eq!(
            DesktopPrefs::from_json(r#"{"appIcon":"../../evil"}"#),
            DesktopPrefs::default()
        );
        let dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .expect("test directory");
        let path = dir.join("rcord-desktop-prefs-test").join(PREFS_FILE);
        let wanted = DesktopPrefs {
            close_to_tray: false,
            app_icon: AppIconChoice::Petal,
        };
        wanted.save(&path).expect("saved");
        assert_eq!(DesktopPrefs::load(&path), wanted);
        std::fs::remove_dir_all(path.parent().expect("parent")).expect("cleaned");
        assert!(DesktopPrefs::load(&path).close_to_tray);
    }
}
