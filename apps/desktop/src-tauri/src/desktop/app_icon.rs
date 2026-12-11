use serde::{Deserialize, Serialize};
use tauri::image::Image;
use tauri::{AppHandle, Manager};

use super::{tray, MAIN_WINDOW};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppIconChoice {
    #[default]
    Classic,
    Aurora,
    Ember,
    Forest,
    Night,
    Petal,
}

impl AppIconChoice {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Classic => include_bytes!("../../icons/app/classic.png"),
            Self::Aurora => include_bytes!("../../icons/app/aurora.png"),
            Self::Ember => include_bytes!("../../icons/app/ember.png"),
            Self::Forest => include_bytes!("../../icons/app/forest.png"),
            Self::Night => include_bytes!("../../icons/app/night.png"),
            Self::Petal => include_bytes!("../../icons/app/petal.png"),
        }
    }

    pub fn rgba(self) -> Option<(Vec<u8>, u32, u32)> {
        let decoded = image::load_from_memory_with_format(self.bytes(), image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        let (width, height) = decoded.dimensions();
        Some((decoded.into_raw(), width, height))
    }
}

pub fn show(app: &AppHandle, choice: AppIconChoice) {
    let Some((rgba, width, height)) = choice.rgba() else {
        return;
    };
    let icon = Image::new_owned(rgba, width, height);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.set_icon(icon.clone());
    }
    tray::set_icon(app, icon);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_icon_decodes_to_a_square_picture() {
        for choice in [
            AppIconChoice::Classic,
            AppIconChoice::Aurora,
            AppIconChoice::Ember,
            AppIconChoice::Forest,
            AppIconChoice::Night,
            AppIconChoice::Petal,
        ] {
            let (rgba, width, height) = choice.rgba().expect("decoded icon");
            assert_eq!(width, height);
            assert_eq!(rgba.len(), (width * height * 4) as usize);
        }
    }
}
