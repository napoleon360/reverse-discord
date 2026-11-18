use super::keymap::{self, KeyProblem};
use super::{lock, MAIN_WINDOW};
use serde::{Deserialize, Serialize};
use std::sync::mpsc;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

const PUSH_TO_TALK: &str = "push-to-talk";
const TOGGLE_MUTE: &str = "toggle-mute";
const PUSH_TO_TALK_TAKEN: &str = "La touche d'appuyer-pour-parler est déjà réservée par une autre application : elle ne marche que fenêtre au premier plan.";
const TOGGLE_MUTE_TAKEN: &str = "Ctrl+Maj+M est déjà réservé par une autre application : le raccourci pour couper le micro ne marche pas hors de rcord.";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    push_to_talk: Option<String>,
    toggle_mute: bool,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    push_to_talk: Option<String>,
    toggle_mute: Option<String>,
}

#[derive(Clone, Serialize)]
struct Signal {
    name: &'static str,
    pressed: bool,
}

#[derive(Default)]
struct Registry {
    plan: Plan,
    focused: bool,
    push_to_talk: Option<Shortcut>,
    toggle_mute: Option<Shortcut>,
    push_to_talk_held: bool,
    push_to_talk_problem: Option<String>,
    toggle_mute_problem: Option<String>,
}

impl Registry {
    fn report(&self) -> Report {
        Report {
            push_to_talk: self.push_to_talk_problem.clone(),
            toggle_mute: self.toggle_mute_problem.clone(),
        }
    }
}

#[derive(Default)]
pub struct Shortcuts {
    registry: Mutex<Registry>,
}

pub fn toggle_mute_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyM)
}

fn swap(
    app: &AppHandle,
    current: &mut Option<Shortcut>,
    wanted: Option<Shortcut>,
) -> Result<(), ()> {
    if *current == wanted {
        return Ok(());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = current.take() {
        let _ = manager.unregister(previous);
    }
    if let Some(shortcut) = wanted {
        manager.register(shortcut).map_err(|_| ())?;
        *current = Some(shortcut);
    }
    Ok(())
}

fn reconcile(app: &AppHandle, registry: &mut Registry, probe: bool) {
    let wanted_mute = registry.plan.toggle_mute.then(toggle_mute_shortcut);
    let mute_changed = registry.toggle_mute != wanted_mute;
    let mut mute = registry.toggle_mute;
    if swap(app, &mut mute, wanted_mute).is_err() {
        registry.toggle_mute_problem = Some(TOGGLE_MUTE_TAKEN.to_owned());
    } else if mute_changed {
        registry.toggle_mute_problem = None;
    }
    registry.toggle_mute = mute;

    let resolved: Option<Result<Shortcut, KeyProblem>> =
        registry.plan.push_to_talk.as_deref().map(keymap::resolve);
    let wanted = match resolved {
        Some(Ok(shortcut)) if !registry.focused => Some(shortcut),
        _ => None,
    };
    let mut problem = match resolved {
        Some(Err(problem)) => Some(problem.message().to_owned()),
        Some(Ok(_)) if registry.focused && !probe => registry.push_to_talk_problem.clone(),
        _ => None,
    };
    if registry.push_to_talk != wanted && registry.push_to_talk_held {
        registry.push_to_talk_held = false;
        let _ = app.emit(
            "rcord:shortcut",
            Signal {
                name: PUSH_TO_TALK,
                pressed: false,
            },
        );
    }
    let mut current = registry.push_to_talk;
    if swap(app, &mut current, wanted).is_err() {
        problem = Some(PUSH_TO_TALK_TAKEN.to_owned());
    }
    registry.push_to_talk = current;
    if probe && registry.focused {
        if let Some(Ok(shortcut)) = resolved {
            let manager = app.global_shortcut();
            if manager.register(shortcut).is_ok() {
                let _ = manager.unregister(shortcut);
            } else {
                problem = Some(PUSH_TO_TALK_TAKEN.to_owned());
            }
        }
    }
    registry.push_to_talk_problem = problem;
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    task: impl FnOnce(&AppHandle) -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = sender.send(task(&handle));
    })
    .ok()?;
    receiver.recv().ok()
}

#[tauri::command]
pub fn plan_shortcuts(app: AppHandle, plan: Plan) -> Report {
    on_main(&app, move |app| {
        let focused = app
            .get_webview_window(MAIN_WINDOW)
            .and_then(|window| window.is_focused().ok())
            .unwrap_or(false);
        let shortcuts = app.state::<Shortcuts>();
        let mut registry = lock(&shortcuts.registry);
        registry.plan = plan;
        registry.focused = focused;
        reconcile(app, &mut registry, true);
        registry.report()
    })
    .unwrap_or_default()
}

pub fn focus_changed(app: &AppHandle, focused: bool) {
    let shortcuts = app.state::<Shortcuts>();
    let mut registry = lock(&shortcuts.registry);
    if registry.focused == focused {
        return;
    }
    registry.focused = focused;
    let before = registry.report();
    reconcile(app, &mut registry, false);
    let after = registry.report();
    drop(registry);
    if after != before {
        let _ = app.emit("rcord:shortcut-report", after);
    }
}

pub fn dispatch(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    let pressed = event.state == ShortcutState::Pressed;
    let name = {
        let shortcuts = app.state::<Shortcuts>();
        let mut registry = lock(&shortcuts.registry);
        if Some(*shortcut) == registry.push_to_talk {
            registry.push_to_talk_held = pressed;
            PUSH_TO_TALK
        } else if Some(*shortcut) == registry.toggle_mute {
            TOGGLE_MUTE
        } else {
            return;
        }
    };
    let _ = app.emit("rcord:shortcut", Signal { name, pressed });
}
