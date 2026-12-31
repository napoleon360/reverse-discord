pub const MAIN: &[&str] = &[
    "notify",
    "pending_invite",
    "autostart_enabled",
    "set_autostart",
    "plan_shortcuts",
    "plan_custom_shortcuts",
    "streaming_app_running",
    "list_running_apps",
    "set_activity_watcher_config",
    "activity_report",
    "desktop_prefs",
    "set_close_to_tray",
    "set_app_icon",
    "tray_state",
    "list_capture_sources",
    "start_native_capture",
    "configure_native_capture",
    "native_capture_stats",
    "stop_native_capture",
    "overlay_settings",
    "set_overlay_enabled",
    "set_overlay_locked",
    "update_overlay_state",
    "set_overlay_prefs",
    "reset_overlay_layout",
    "overlay_notify",
    "close_stream_pip",
    "return_from_pip",
    "drag_stream_pip",
    "webauthn_register",
    "webauthn_authenticate",
    "set_attenuation",
    "release_attenuation",
    "audio_form_factors",
    "vault_state",
    "vault_read",
    "vault_adopt",
    "vault_store",
    "vault_erase",
];
pub const OVERLAY: &[&str] = &[
    "overlay_snapshot",
    "overlay_fit",
    "overlay_hit_zones",
    "overlay_action",
];
pub const ALL: &[&str] = &joined();

const fn joined() -> [&'static str; MAIN.len() + OVERLAY.len()] {
    let mut all = [""; MAIN.len() + OVERLAY.len()];
    let mut index = 0;
    while index < all.len() {
        all[index] = if index < MAIN.len() {
            MAIN[index]
        } else {
            OVERLAY[index - MAIN.len()]
        };
        index += 1;
    }
    all
}
