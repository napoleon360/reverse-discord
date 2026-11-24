use super::window;
use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, Wry};

pub const PIP_WINDOW: &str = "stream-pip";
pub const PIP_ADDRESS: &str = "about:blank#rcord-stream-pip";
const PIP_TITLE: &str = "rcord, flux en incrustation";
const MIN_WIDTH: f64 = 240.0;
const MIN_HEIGHT: f64 = 135.0;

pub fn requested(url: &Url) -> bool {
    url.as_str() == PIP_ADDRESS
}

fn stays_blank(url: &Url) -> bool {
    url.scheme() == "about"
}

pub fn open(app: &AppHandle, url: Url, features: NewWindowFeatures) -> NewWindowResponse<Wry> {
    if let Some(stale) = app.get_webview_window(PIP_WINDOW) {
        let _ = stale.destroy();
    }
    let built = WebviewWindowBuilder::new(app, PIP_WINDOW, WebviewUrl::External(url))
        .window_features(features)
        .title(PIP_TITLE)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .decorations(false)
        .always_on_top(true)
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .shadow(true)
        .on_navigation(stays_blank)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build();
    match built {
        Ok(created) => NewWindowResponse::Create { window: created },
        Err(error) => {
            tracing::warn!("picture-in-picture window refused: {error}");
            NewWindowResponse::Deny
        }
    }
}

fn close(app: &AppHandle) -> bool {
    match app.get_webview_window(PIP_WINDOW) {
        Some(found) => found.destroy().is_ok(),
        None => false,
    }
}

#[tauri::command]
pub fn close_stream_pip(app: AppHandle) -> bool {
    close(&app)
}

#[tauri::command]
pub fn return_from_pip(app: AppHandle) -> bool {
    let closed = close(&app);
    window::reveal(&app);
    closed
}

#[tauri::command]
pub fn drag_stream_pip(app: AppHandle) -> Result<(), String> {
    app.get_webview_window(PIP_WINDOW)
        .ok_or_else(|| "no picture-in-picture window".to_string())?
        .start_dragging()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_pip_address_opens_the_pip_window() {
        assert!(requested(&Url::parse(PIP_ADDRESS).expect("pip address")));
        for other in [
            "about:blank",
            "about:blank#other",
            "https://tauri.localhost/#rcord-stream-pip",
            "https://example.com/",
        ] {
            assert!(!requested(&Url::parse(other).expect("url")), "{other}");
        }
        assert!(stays_blank(&Url::parse(PIP_ADDRESS).expect("pip address")));
        assert!(!stays_blank(
            &Url::parse("https://example.com/").expect("url")
        ));
    }
}
