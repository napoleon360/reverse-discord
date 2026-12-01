use super::keymap::{self, KeyProblem};
use super::{lock, overlay, MAIN_WINDOW};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

const PUSH_TO_TALK: &str = "push-to-talk";
const TOGGLE_MUTE: &str = "toggle-mute";
const TOGGLE_DEAFEN: &str = "toggle-deafen";
const CUSTOM_EVENT: &str = "rcord:custom-shortcut";
const CUSTOM_LIMIT: usize = 50;
const PUSH_TO_TALK_TAKEN: &str = "La touche d'appuyer-pour-parler est déjà réservée par une autre application : elle ne marche que fenêtre au premier plan.";
const TOGGLE_TAKEN: &str = "Ce raccourci global est déjà réservé par une autre application : il ne marche pas hors de rcord. Choisissez-en un autre dans Paramètres → Raccourcis clavier.";
const TOGGLE_INVALID: &str = "Ce raccourci ne peut pas servir dans tout Windows avec la disposition de clavier active : choisissez une autre combinaison dans Paramètres → Raccourcis clavier.";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    push_to_talk: Option<String>,
    toggle_mute: Option<String>,
    toggle_deafen: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    push_to_talk: Option<String>,
    toggle_mute: Option<String>,
    toggle_deafen: Option<String>,
}

#[derive(Clone, Serialize)]
struct Signal {
    name: &'static str,
    pressed: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CustomEntry {
    id: String,
    combo: String,
}

#[derive(Clone, Serialize)]
struct CustomSignal {
    id: String,
    pressed: bool,
}

#[derive(Default)]
struct Registry {
    plan: Plan,
    focused: bool,
    push_to_talk: Option<Shortcut>,
    toggle_mute: Toggle,
    toggle_deafen: Toggle,
    overlay_lock: Toggle,
    push_to_talk_held: bool,
    push_to_talk_problem: Option<String>,
    custom: Vec<(String, Shortcut)>,
}

#[derive(Default)]
struct Toggle {
    shortcut: Option<Shortcut>,
    problem: Option<String>,
}

impl Registry {
    fn report(&self) -> Report {
        Report {
            push_to_talk: self.push_to_talk_problem.clone(),
            toggle_mute: self.toggle_mute.problem.clone(),
            toggle_deafen: self.toggle_deafen.problem.clone(),
        }
    }
}

#[derive(Default)]
pub struct Shortcuts {
    registry: Mutex<Registry>,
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

fn settle_toggle(app: &AppHandle, toggle: &mut Toggle, spec: Option<&str>) {
    let (wanted, invalid) = match spec.map(keymap::resolve_global_combo) {
        Some(Ok(shortcut)) => (Some(shortcut), false),
        Some(Err(_)) => (None, true),
        None => (None, false),
    };
    let changed = toggle.shortcut != wanted;
    let mut current = toggle.shortcut;
    if swap(app, &mut current, wanted).is_err() {
        toggle.problem = Some(TOGGLE_TAKEN.to_owned());
    } else if invalid {
        toggle.problem = Some(TOGGLE_INVALID.to_owned());
    } else if changed || wanted.is_none() {
        toggle.problem = None;
    }
    toggle.shortcut = current;
}

fn reconcile(app: &AppHandle, registry: &mut Registry, probe: bool) {
    let mute = registry.plan.toggle_mute.clone();
    settle_toggle(app, &mut registry.toggle_mute, mute.as_deref());
    let deafen = registry.plan.toggle_deafen.clone();
    settle_toggle(app, &mut registry.toggle_deafen, deafen.as_deref());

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

fn settle_custom(
    app: &AppHandle,
    registry: &mut Registry,
    entries: Vec<CustomEntry>,
) -> HashMap<String, String> {
    let manager = app.global_shortcut();
    for (_, shortcut) in registry.custom.drain(..) {
        let _ = manager.unregister(shortcut);
    }
    let mut problems = HashMap::new();
    for entry in entries.into_iter().take(CUSTOM_LIMIT) {
        let shortcut = match keymap::resolve_global_combo(&entry.combo) {
            Ok(shortcut) => shortcut,
            Err(KeyProblem::NeedsModifier) => {
                problems.insert(entry.id, KeyProblem::NeedsModifier.message().to_owned());
                continue;
            }
            Err(_) => {
                problems.insert(entry.id, TOGGLE_INVALID.to_owned());
                continue;
            }
        };
        let doubled = registry.custom.iter().any(|(_, taken)| *taken == shortcut);
        if doubled || manager.register(shortcut).is_err() {
            problems.insert(entry.id, TOGGLE_TAKEN.to_owned());
        } else {
            registry.custom.push((entry.id, shortcut));
        }
    }
    problems
}

pub fn overlay_lock_now(app: &AppHandle, spec: Option<&str>) -> Option<String> {
    let shortcuts = app.state::<Shortcuts>();
    let mut registry = lock(&shortcuts.registry);
    settle_toggle(app, &mut registry.overlay_lock, spec);
    registry.overlay_lock.problem.clone()
}

pub fn plan_overlay_lock(app: &AppHandle, spec: Option<String>) -> Option<String> {
    on_main(app, move |app| overlay_lock_now(app, spec.as_deref())).flatten()
}

#[tauri::command]
pub fn plan_custom_shortcuts(app: AppHandle, binds: Vec<CustomEntry>) -> HashMap<String, String> {
    on_main(&app, move |app| {
        let shortcuts = app.state::<Shortcuts>();
        let mut registry = lock(&shortcuts.registry);
        settle_custom(app, &mut registry, binds)
    })
    .unwrap_or_default()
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
    let overlay_lock = {
        let shortcuts = app.state::<Shortcuts>();
        let registry = lock(&shortcuts.registry);
        Some(*shortcut) == registry.overlay_lock.shortcut
    };
    if overlay_lock {
        if pressed {
            overlay::toggle_lock(app);
        }
        return;
    }
    let (name, custom) = {
        let shortcuts = app.state::<Shortcuts>();
        let mut registry = lock(&shortcuts.registry);
        if Some(*shortcut) == registry.push_to_talk {
            registry.push_to_talk_held = pressed;
            (Some(PUSH_TO_TALK), None)
        } else if Some(*shortcut) == registry.toggle_mute.shortcut {
            (Some(TOGGLE_MUTE), None)
        } else if Some(*shortcut) == registry.toggle_deafen.shortcut {
            (Some(TOGGLE_DEAFEN), None)
        } else {
            let id = registry
                .custom
                .iter()
                .find(|(_, taken)| taken == shortcut)
                .map(|(id, _)| id.clone());
            (None, id)
        }
    };
    if let Some(name) = name {
        let _ = app.emit("rcord:shortcut", Signal { name, pressed });
    } else if let Some(id) = custom {
        let _ = app.emit(CUSTOM_EVENT, CustomSignal { id, pressed });
    }
}
