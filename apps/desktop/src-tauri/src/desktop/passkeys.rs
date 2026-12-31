use super::platform;
use crate::passkey_bridge::{assertion_request, creation, CeremonyRequest};
use serde_json::Value;
use tauri::WebviewWindow;

#[tauri::command]
pub async fn webauthn_register(
    window: WebviewWindow,
    request: CeremonyRequest,
) -> Result<Value, String> {
    let ceremony = creation(&request).map_err(String::from)?;
    let parent = platform::passkeys().parent(&window)?;
    tauri::async_runtime::spawn_blocking(move || platform::passkeys().register(parent, ceremony))
        .await
        .map_err(|_| "NotAllowedError".to_string())?
}

#[tauri::command]
pub async fn webauthn_authenticate(
    window: WebviewWindow,
    request: CeremonyRequest,
) -> Result<Value, String> {
    let ceremony = assertion_request(&request).map_err(String::from)?;
    let parent = platform::passkeys().parent(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        platform::passkeys().authenticate(parent, ceremony)
    })
    .await
    .map_err(|_| "NotAllowedError".to_string())?
}
