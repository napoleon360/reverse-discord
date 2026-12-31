use super::{platform, MAIN_WINDOW};
use crate::identity::VAULT_PREFIX;
use crate::vault::{Kept, Vault, VaultIssue};
use serde::Serialize;
use std::sync::Arc;
use tauri::http::HeaderMap;
use tauri::ipc::Request;
use tauri::{State, WebviewWindow};

const PAGE_ORIGINS: [&str; 3] = [
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
];

pub struct SessionVault(Arc<Vault>);

impl SessionVault {
    pub fn open() -> SessionVault {
        SessionVault(Arc::new(Vault::new(platform::vault(), VAULT_PREFIX)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct VaultState {
    ready: bool,
}

fn admitted(label: &str, headers: &HeaderMap) -> bool {
    let mut origins = headers.get_all("origin").iter();
    let origin = origins.next().and_then(|value| value.to_str().ok());
    label == MAIN_WINDOW
        && origins.next().is_none()
        && origin.is_some_and(|origin| PAGE_ORIGINS.contains(&origin))
}

async fn within<T: Send + 'static>(
    allowed: bool,
    vault: Arc<Vault>,
    work: impl FnOnce(&Vault) -> Result<T, VaultIssue> + Send + 'static,
) -> Result<T, VaultIssue> {
    if !allowed {
        return Err(VaultIssue::Refused);
    }
    tauri::async_runtime::spawn_blocking(move || work(&vault))
        .await
        .map_err(|_| VaultIssue::Unavailable)?
}

#[tauri::command]
pub async fn vault_state(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
) -> Result<VaultState, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    within(allowed, Arc::clone(&vault.0), |vault| {
        Ok(VaultState {
            ready: vault.ready(),
        })
    })
    .await
}

#[tauri::command]
pub async fn vault_read(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
) -> Result<Option<Kept>, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    within(allowed, Arc::clone(&vault.0), move |vault| {
        vault.read(&server, &account)
    })
    .await
}

#[tauri::command]
pub async fn vault_adopt(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
    token: String,
) -> Result<Kept, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    within(allowed, Arc::clone(&vault.0), move |vault| {
        vault.adopt(&server, &account, &token)
    })
    .await
}

#[tauri::command]
pub async fn vault_store(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
    token: String,
    after: u64,
) -> Result<Kept, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    within(allowed, Arc::clone(&vault.0), move |vault| {
        vault.store(&server, &account, &token, after)
    })
    .await
}

#[tauri::command]
pub async fn vault_erase(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
) -> Result<(), VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    within(allowed, Arc::clone(&vault.0), move |vault| {
        vault.erase(&server, &account)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::HeaderValue;

    fn from(origins: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for origin in origins {
            headers.append("origin", HeaderValue::from_static(origin));
        }
        headers
    }

    #[test]
    fn the_vault_answers_only_to_the_page_of_the_main_window() {
        for origin in PAGE_ORIGINS {
            assert!(admitted("main", &from(&[origin])));
            assert!(!admitted("voice-overlay", &from(&[origin])));
            assert!(!admitted("stream-pip", &from(&[origin])));
        }
        for refused in [
            "null",
            "http://rcord-sandbox.localhost",
            "http://tauri.localhost.example.org",
            "http://tauri.localhost:8080",
            "https://example.org",
            "",
        ] {
            assert!(!admitted("main", &from(&[refused])), "{refused}");
        }
        assert!(!admitted("main", &from(&[])));
        assert!(!admitted(
            "main",
            &from(&["http://tauri.localhost", "https://example.org"])
        ));
    }
}
