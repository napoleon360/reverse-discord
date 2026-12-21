mod activity;
mod app_icon;
mod attenuation;
mod capture;
mod closing;
mod keymap;
mod links;
mod overlay;
mod passkeys;
mod pip;
#[cfg(test)]
mod release_tests;
mod sandbox;
mod shortcuts;
mod streaming;
mod tray;
mod window;

use crate::deeplink;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

pub const MAIN_WINDOW: &str = "main";
pub const AUTOSTART_FLAG: &str = "--autostart";
const TAP: &str = "tap";
const TAG: &str = "tag";

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct PendingInvite(Mutex<Option<String>>);

#[tauri::command]
fn pending_invite(pending: State<'_, PendingInvite>) -> Option<String> {
    lock(&pending.0).take()
}

fn deliver_invite(app: &AppHandle, code: String) {
    *lock(&app.state::<PendingInvite>().0) = Some(code);
    let _ = app.emit(deeplink::INVITE_EVENT, ());
}

#[tauri::command]
fn notify(app: AppHandle, title: String, body: String, tag: String) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .extra(TAG, tag)
        .show()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let launcher = app.autolaunch();
    let changed = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    changed.map_err(|error| error.to_string())?;
    launcher.is_enabled().map_err(|error| error.to_string())
}

fn listen_to_notifications(app: &AppHandle) -> Result<(), tauri_plugin_notification::Error> {
    let handle = app.clone();
    app.notification().on_action(move |performed| {
        if performed.action_id() != TAP {
            return;
        }
        let tag = performed
            .notification()
            .and_then(|notification| notification.extra().get(TAG))
            .and_then(|value| value.as_str())
            .map(str::to_owned);
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            window::reveal(&target);
            if let Some(tag) = tag {
                let _ = target.emit("rcord:notification", tag);
            }
        });
    })
}

pub fn run() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let context = tauri::generate_context!();
    let started_hidden = std::env::args().any(|argument| argument == AUTOSTART_FLAG);
    let launch_invite = deeplink::invite_from_arguments(std::env::args().skip(1));
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            window::reveal(app);
            if let Some(code) = deeplink::invite_from_arguments(arguments.iter().skip(1)) {
                deliver_invite(app, code);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args([AUTOSTART_FLAG])
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(shortcuts::dispatch)
                .build(),
        )
        .register_uri_scheme_protocol(rcord_proto::plugins::SANDBOX_SCHEME, |_, request| {
            sandbox::respond(&request)
        })
        .manage(shortcuts::Shortcuts::default())
        .manage(capture::NativeCapture::default())
        .manage(activity::ActivityWatcher::default())
        .manage(PendingInvite(Mutex::new(launch_invite)))
        .invoke_handler(tauri::generate_handler![
            notify,
            pending_invite,
            autostart_enabled,
            set_autostart,
            shortcuts::plan_shortcuts,
            shortcuts::plan_custom_shortcuts,
            streaming::streaming_app_running,
            activity::list_running_apps,
            activity::set_activity_watcher_config,
            activity::activity_report,
            closing::desktop_prefs,
            closing::set_close_to_tray,
            closing::set_app_icon,
            tray::tray_state,
            capture::list_capture_sources,
            capture::start_native_capture,
            capture::configure_native_capture,
            capture::native_capture_stats,
            capture::stop_native_capture,
            overlay::overlay_settings,
            overlay::overlay_snapshot,
            overlay::set_overlay_enabled,
            overlay::set_overlay_locked,
            overlay::update_overlay_state,
            overlay::set_overlay_prefs,
            overlay::reset_overlay_layout,
            overlay::overlay_notify,
            overlay::overlay_fit,
            overlay::overlay_hit_zones,
            overlay::overlay_action,
            pip::close_stream_pip,
            pip::return_from_pip,
            pip::drag_stream_pip,
            passkeys::webauthn_register,
            passkeys::webauthn_authenticate,
            attenuation::set_attenuation,
            attenuation::release_attenuation,
            attenuation::audio_form_factors
        ])
        .setup(move |app| {
            app.manage(overlay::Overlay::load(app.handle()));
            app.manage(closing::Closing::load(app.handle()));
            app.manage(attenuation::Attenuation::start(app.handle()));
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == MAIN_WINDOW)
                .cloned()
                .ok_or("the main window is missing from tauri.conf.json")?;
            let opener = app.handle().clone();
            let mut builder = WebviewWindowBuilder::from_config(app.handle(), &config)?;
            if let Some(agent) = window::engine_version().and_then(|engine| {
                crate::agent::desktop_user_agent(&engine, env!("CARGO_PKG_VERSION"))
            }) {
                builder = builder.user_agent(&agent);
            }
            builder
                .on_navigation(links::navigation)
                .on_new_window(move |url, features| {
                    if pip::requested(&url) {
                        return pip::open(&opener, url, features);
                    }
                    links::open_external(&url);
                    NewWindowResponse::Deny
                })
                .build()?;
            overlay::start(app.handle());
            tray::install(app.handle())?;
            let chosen = app.state::<closing::Closing>().app_icon();
            if chosen != app_icon::AppIconChoice::Classic {
                app_icon::show(app.handle(), chosen);
            }
            listen_to_notifications(app.handle())?;
            if started_hidden {
                window::conceal(app.handle());
            } else {
                window::reveal(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == MAIN_WINDOW => {
                api.prevent_close();
                capture::stop_on_close(window.app_handle());
                if window.app_handle().state::<closing::Closing>().to_tray() {
                    window::conceal(window.app_handle());
                } else {
                    window.app_handle().exit(0);
                }
            }
            WindowEvent::Focused(focused) if window.label() == MAIN_WINDOW => {
                shortcuts::focus_changed(window.app_handle(), *focused);
            }
            WindowEvent::Moved(position) if window.label() == overlay::OVERLAY_WINDOW => {
                overlay::moved(window.app_handle(), *position);
            }

            _ => {}
        })
        .build(context);
    match built {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(attenuation) = app.try_state::<attenuation::Attenuation>() {
                    attenuation.shutdown();
                }
            }
        }),
        Err(error) => {
            eprintln!("rcord: {error}");
            std::process::exit(1);
        }
    }
}
