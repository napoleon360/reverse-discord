use super::keymap::{self, KeyProblem};
use super::limits;
use crate::desktop::platform::{HotkeyBackend, KeyRefusal};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

const TOGGLE_INVALID: &str = "Ce raccourci ne peut pas servir dans tout Windows avec la disposition de clavier active : choisissez une autre combinaison dans Paramètres → Raccourcis clavier.";

pub struct Hotkeys;

fn refusal(problem: KeyProblem) -> KeyRefusal {
    KeyRefusal {
        held: problem.message(),
        toggle: TOGGLE_INVALID,
        custom: if problem == KeyProblem::NeedsModifier {
            problem.message()
        } else {
            TOGGLE_INVALID
        },
    }
}

impl HotkeyBackend for Hotkeys {
    fn key(&self, name: &str) -> Result<Shortcut, KeyRefusal> {
        keymap::resolve(name).map_err(refusal)
    }

    fn combo(&self, spec: &str) -> Result<Shortcut, KeyRefusal> {
        keymap::resolve_global_combo(spec).map_err(refusal)
    }

    fn register(&self, app: &AppHandle, shortcut: Shortcut) -> bool {
        limits::may_hold(shortcut.mods) && app.global_shortcut().register(shortcut).is_ok()
    }

    fn unregister(&self, app: &AppHandle, shortcut: Shortcut) {
        let _ = app.global_shortcut().unregister(shortcut);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_key_keeps_the_sentences_shown_before() {
        let bare = refusal(KeyProblem::NeedsModifier);
        assert_eq!(bare.held, KeyProblem::NeedsModifier.message());
        assert_eq!(bare.toggle, TOGGLE_INVALID);
        assert_eq!(bare.custom, KeyProblem::NeedsModifier.message());
        for problem in [
            KeyProblem::Unknown,
            KeyProblem::Unsupported,
            KeyProblem::Layout,
        ] {
            let refused = refusal(problem);
            assert_eq!(refused.held, problem.message());
            assert_eq!(refused.toggle, TOGGLE_INVALID);
            assert_eq!(refused.custom, TOGGLE_INVALID);
        }
    }
}
