//! Tauri commands will call `rcord-client-core` (REST, gateway, later native audio).

pub fn ping() {
    tracing::debug!("desktop commands ready");
}
