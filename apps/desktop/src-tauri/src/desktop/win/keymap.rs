use std::str::FromStr;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, VkKeyScanExW, MAPVK_VSC_TO_VK,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyProblem {
    Unknown,
    Unsupported,
    Layout,
    NeedsModifier,
}

impl KeyProblem {
    pub fn message(self) -> &'static str {
        match self {
            Self::Unknown => "La touche d'appuyer-pour-parler n'est pas reconnue : choisissez-en une autre dans les réglages de la voix.",
            Self::Unsupported => "Cette touche ne peut pas servir de raccourci dans tout Windows (Ctrl, Maj, Alt ou Windows seuls, Menu, touche « < ») : l'appuyer-pour-parler ne marche que fenêtre au premier plan. Choisissez par exemple F13 à F24, Pause ou une touche du pavé numérique.",
            Self::Layout => "Avec la disposition de clavier active, cette touche ne peut pas servir de raccourci dans tout Windows : l'appuyer-pour-parler ne marche que fenêtre au premier plan.",
            Self::NeedsModifier => "Un raccourci global exige Ctrl, Alt ou Windows, sauf sur les touches F1 à F24 et le pavé numérique : une touche seule capterait la saisie des autres applications.",
        }
    }
}

pub fn scancode(code: Code) -> Option<u32> {
    Some(match code {
        Code::Digit1 => 0x02,
        Code::Digit2 => 0x03,
        Code::Digit3 => 0x04,
        Code::Digit4 => 0x05,
        Code::Digit5 => 0x06,
        Code::Digit6 => 0x07,
        Code::Digit7 => 0x08,
        Code::Digit8 => 0x09,
        Code::Digit9 => 0x0A,
        Code::Digit0 => 0x0B,
        Code::Minus => 0x0C,
        Code::Equal => 0x0D,
        Code::KeyQ => 0x10,
        Code::KeyW => 0x11,
        Code::KeyE => 0x12,
        Code::KeyR => 0x13,
        Code::KeyT => 0x14,
        Code::KeyY => 0x15,
        Code::KeyU => 0x16,
        Code::KeyI => 0x17,
        Code::KeyO => 0x18,
        Code::KeyP => 0x19,
        Code::BracketLeft => 0x1A,
        Code::BracketRight => 0x1B,
        Code::KeyA => 0x1E,
        Code::KeyS => 0x1F,
        Code::KeyD => 0x20,
        Code::KeyF => 0x21,
        Code::KeyG => 0x22,
        Code::KeyH => 0x23,
        Code::KeyJ => 0x24,
        Code::KeyK => 0x25,
        Code::KeyL => 0x26,
        Code::Semicolon => 0x27,
        Code::Quote => 0x28,
        Code::Backquote => 0x29,
        Code::Backslash => 0x2B,
        Code::KeyZ => 0x2C,
        Code::KeyX => 0x2D,
        Code::KeyC => 0x2E,
        Code::KeyV => 0x2F,
        Code::KeyB => 0x30,
        Code::KeyN => 0x31,
        Code::KeyM => 0x32,
        Code::Comma => 0x33,
        Code::Period => 0x34,
        Code::Slash => 0x35,
        Code::IntlBackslash => 0x56,
        _ => return None,
    })
}

pub fn code_of_virtual_key(key: u16) -> Option<Code> {
    const LETTERS: [Code; 26] = [
        Code::KeyA,
        Code::KeyB,
        Code::KeyC,
        Code::KeyD,
        Code::KeyE,
        Code::KeyF,
        Code::KeyG,
        Code::KeyH,
        Code::KeyI,
        Code::KeyJ,
        Code::KeyK,
        Code::KeyL,
        Code::KeyM,
        Code::KeyN,
        Code::KeyO,
        Code::KeyP,
        Code::KeyQ,
        Code::KeyR,
        Code::KeyS,
        Code::KeyT,
        Code::KeyU,
        Code::KeyV,
        Code::KeyW,
        Code::KeyX,
        Code::KeyY,
        Code::KeyZ,
    ];
    const DIGITS: [Code; 10] = [
        Code::Digit0,
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ];
    match key {
        0x41..=0x5A => Some(LETTERS[usize::from(key - 0x41)]),
        0x30..=0x39 => Some(DIGITS[usize::from(key - 0x30)]),
        0xBA => Some(Code::Semicolon),
        0xBB => Some(Code::Equal),
        0xBC => Some(Code::Comma),
        0xBD => Some(Code::Minus),
        0xBE => Some(Code::Period),
        0xBF => Some(Code::Slash),
        0xC0 => Some(Code::Backquote),
        0xDB => Some(Code::BracketLeft),
        0xDC => Some(Code::Backslash),
        0xDD => Some(Code::BracketRight),
        0xDE => Some(Code::Quote),
        _ => None,
    }
}

pub fn positionless(code: Code) -> bool {
    matches!(
        code,
        Code::Backspace
            | Code::Tab
            | Code::Space
            | Code::Enter
            | Code::CapsLock
            | Code::Escape
            | Code::PageUp
            | Code::PageDown
            | Code::End
            | Code::Home
            | Code::ArrowLeft
            | Code::ArrowUp
            | Code::ArrowRight
            | Code::ArrowDown
            | Code::PrintScreen
            | Code::Insert
            | Code::Delete
            | Code::F1
            | Code::F2
            | Code::F3
            | Code::F4
            | Code::F5
            | Code::F6
            | Code::F7
            | Code::F8
            | Code::F9
            | Code::F10
            | Code::F11
            | Code::F12
            | Code::F13
            | Code::F14
            | Code::F15
            | Code::F16
            | Code::F17
            | Code::F18
            | Code::F19
            | Code::F20
            | Code::F21
            | Code::F22
            | Code::F23
            | Code::F24
            | Code::NumLock
            | Code::Numpad0
            | Code::Numpad1
            | Code::Numpad2
            | Code::Numpad3
            | Code::Numpad4
            | Code::Numpad5
            | Code::Numpad6
            | Code::Numpad7
            | Code::Numpad8
            | Code::Numpad9
            | Code::NumpadAdd
            | Code::NumpadDecimal
            | Code::NumpadDivide
            | Code::NumpadMultiply
            | Code::NumpadSubtract
            | Code::ScrollLock
            | Code::Pause
    )
}

pub fn resolve_with(name: &str, translate: impl Fn(u32) -> u16) -> Result<Shortcut, KeyProblem> {
    let code = Code::from_str(name).map_err(|_| KeyProblem::Unknown)?;
    let code = match scancode(code) {
        Some(scan) => code_of_virtual_key(translate(scan)).ok_or(KeyProblem::Layout)?,
        None if positionless(code) => code,
        None => return Err(KeyProblem::Unsupported),
    };
    Ok(Shortcut::new(None, code))
}

pub fn resolve_combo_with(
    spec: &str,
    translate: impl Fn(u32) -> u16,
    character: impl Fn(char) -> u16,
) -> Result<Shortcut, KeyProblem> {
    let mut parts: Vec<&str> = spec.split('+').collect();
    let key = parts
        .pop()
        .filter(|key| !key.is_empty())
        .ok_or(KeyProblem::Unknown)?;
    let mut modifiers = Modifiers::empty();
    for part in parts {
        modifiers |= match part {
            "Ctrl" => Modifiers::CONTROL,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            "Meta" => Modifiers::SUPER,
            _ => return Err(KeyProblem::Unknown),
        };
    }
    let mut letters = key.chars();
    let code = match (letters.next(), letters.next()) {
        (Some(single), None) if single.is_ascii_alphanumeric() => {
            code_of_virtual_key(character(single.to_ascii_lowercase())).ok_or(KeyProblem::Layout)?
        }
        _ => resolve_with(key, translate)?.key,
    };
    Ok(Shortcut::new(
        (!modifiers.is_empty()).then_some(modifiers),
        code,
    ))
}

fn layout_character_key(single: char) -> u16 {
    let Ok(unit) = u16::try_from(u32::from(single)) else {
        return 0;
    };
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let scanned = VkKeyScanExW(unit, GetKeyboardLayout(thread));
        u16::try_from(scanned)
            .map(|value| value & 0xFF)
            .unwrap_or(0)
    }
}

pub fn resolve_combo(spec: &str) -> Result<Shortcut, KeyProblem> {
    resolve_combo_with(spec, layout_virtual_key, layout_character_key)
}

pub fn global_ready(shortcut: &Shortcut) -> bool {
    if shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return true;
    }
    let name = format!("{:?}", shortcut.key);
    let function = name
        .strip_prefix('F')
        .and_then(|digits| digits.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number));
    function || name.starts_with("Numpad")
}

fn global_checked(shortcut: Shortcut) -> Result<Shortcut, KeyProblem> {
    if global_ready(&shortcut) {
        Ok(shortcut)
    } else {
        Err(KeyProblem::NeedsModifier)
    }
}

pub fn resolve_global_combo(spec: &str) -> Result<Shortcut, KeyProblem> {
    resolve_combo(spec).and_then(global_checked)
}

fn layout_virtual_key(scan: u32) -> u16 {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let layout = GetKeyboardLayout(thread);
        u16::try_from(MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, Some(layout))).unwrap_or(0)
    }
}

pub fn resolve(name: &str) -> Result<Shortcut, KeyProblem> {
    resolve_with(name, layout_virtual_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qwerty(scan: u32) -> u16 {
        match scan {
            0x10 => 0x51,
            0x1E => 0x41,
            0x29 => 0xC0,
            0x35 => 0xBF,
            0x56 => 0xE2,
            0x02 => 0x31,
            _ => 0,
        }
    }

    fn azerty(scan: u32) -> u16 {
        match scan {
            0x10 => 0x41,
            0x1E => 0x51,
            0x11 => 0x5A,
            0x2C => 0x57,
            0x27 => 0x4D,
            0x32 => 0xBC,
            0x29 => 0xDE,
            0x35 => 0xDF,
            0x56 => 0xE2,
            0x02 => 0x31,
            _ => 0,
        }
    }

    fn key(code: Code) -> Result<Shortcut, KeyProblem> {
        Ok(Shortcut::new(None, code))
    }

    #[test]
    fn global_combos_refuse_bare_keys_outside_function_and_keypad_keys() {
        let letters = |single: char| u16::from(single.to_ascii_uppercase() as u8);
        let us = |scan: u32| match scan {
            0x32 => 0x4D,
            0x25 => 0x4B,
            _ => qwerty(scan),
        };
        for refused in ["E", "Shift+E", "Shift+KeyM", "Space", "Pause"] {
            assert_eq!(
                resolve_combo_with(refused, us, letters).and_then(global_checked),
                Err(KeyProblem::NeedsModifier),
                "{refused}"
            );
        }
        for accepted in [
            "Ctrl+E",
            "Alt+KeyM",
            "Meta+KeyK",
            "F13",
            "F24",
            "Shift+F8",
            "Numpad5",
            "NumpadAdd",
        ] {
            assert!(
                resolve_combo_with(accepted, us, letters)
                    .and_then(global_checked)
                    .is_ok(),
                "{accepted}"
            );
        }
        assert!(resolve_combo_with("E", qwerty, letters).is_ok());
    }

    #[test]
    fn combos_carry_their_modifiers_and_follow_the_layout() {
        let us = |scan: u32| if scan == 0x32 { 0x4D } else { qwerty(scan) };
        let letters = |single: char| u16::from(single.to_ascii_uppercase() as u8);
        let french = |single: char| match single {
            'a' => 0x41,
            'm' => 0x4D,
            '1' => 0x31,
            _ => 0,
        };
        let shifted = Some(Modifiers::CONTROL | Modifiers::SHIFT);
        assert_eq!(
            resolve_combo_with("Ctrl+Shift+M", us, letters),
            Ok(Shortcut::new(shifted, Code::KeyM))
        );
        assert_eq!(
            resolve_combo_with("Ctrl+Shift+M", azerty, french),
            Ok(Shortcut::new(shifted, Code::KeyM))
        );
        assert_eq!(
            resolve_combo_with("Ctrl+Shift+KeyM", us, letters),
            Ok(Shortcut::new(shifted, Code::KeyM))
        );
        assert_eq!(
            resolve_combo_with("Ctrl+Shift+Semicolon", azerty, french),
            Ok(Shortcut::new(shifted, Code::KeyM))
        );
        assert_eq!(
            resolve_combo_with("Ctrl+1", azerty, french),
            Ok(Shortcut::new(Some(Modifiers::CONTROL), Code::Digit1))
        );
        assert_eq!(
            resolve_combo_with("Alt+F9", qwerty, letters),
            Ok(Shortcut::new(Some(Modifiers::ALT), Code::F9))
        );
        assert_eq!(resolve_combo_with("F13", qwerty, letters), key(Code::F13));
        assert_eq!(
            resolve_combo_with("Ctrl+Q", azerty, french),
            Err(KeyProblem::Layout)
        );
        assert_eq!(
            resolve_combo_with("Hyper+KeyM", qwerty, letters),
            Err(KeyProblem::Unknown)
        );
        assert_eq!(
            resolve_combo_with("Ctrl+", qwerty, letters),
            Err(KeyProblem::Unknown)
        );
        assert_eq!(
            resolve_combo_with("Ctrl+Bogus", qwerty, letters),
            Err(KeyProblem::Unknown)
        );
        assert_eq!(
            resolve_combo_with("Ctrl+ContextMenu", qwerty, letters),
            Err(KeyProblem::Unsupported)
        );
    }

    #[test]
    fn positional_keys_follow_the_active_layout() {
        assert_eq!(resolve_with("KeyQ", qwerty), key(Code::KeyQ));
        assert_eq!(resolve_with("Backquote", qwerty), key(Code::Backquote));
        assert_eq!(resolve_with("KeyQ", azerty), key(Code::KeyA));
        assert_eq!(resolve_with("KeyA", azerty), key(Code::KeyQ));
        assert_eq!(resolve_with("Semicolon", azerty), key(Code::KeyM));
        assert_eq!(resolve_with("KeyM", azerty), key(Code::Comma));
        assert_eq!(resolve_with("Backquote", azerty), key(Code::Quote));
        assert_eq!(resolve_with("Digit1", azerty), key(Code::Digit1));
    }

    #[test]
    fn keys_without_a_global_equivalent_are_refused() {
        assert_eq!(resolve_with("Slash", azerty), Err(KeyProblem::Layout));
        assert_eq!(
            resolve_with("IntlBackslash", qwerty),
            Err(KeyProblem::Layout)
        );
        assert_eq!(
            resolve_with("ControlLeft", qwerty),
            Err(KeyProblem::Unsupported)
        );
        assert_eq!(
            resolve_with("ContextMenu", qwerty),
            Err(KeyProblem::Unsupported)
        );
        assert_eq!(
            resolve_with("NumpadEqual", qwerty),
            Err(KeyProblem::Unsupported)
        );
        assert_eq!(
            resolve_with("NumpadEnter", qwerty),
            Err(KeyProblem::Unsupported)
        );
        assert_eq!(resolve_with("Bogus", qwerty), Err(KeyProblem::Unknown));
    }

    #[test]
    fn layout_free_keys_are_kept_as_they_are() {
        for name in ["F13", "F24", "Pause", "ScrollLock", "Numpad5", "Insert"] {
            let code = Code::from_str(name).expect("known code");
            assert_eq!(resolve_with(name, azerty), key(code), "{name}");
        }
    }

    #[test]
    fn every_virtual_key_maps_back_to_a_positional_code() {
        for scan_code in [
            Code::KeyA,
            Code::KeyZ,
            Code::Digit0,
            Code::Digit9,
            Code::Semicolon,
            Code::Equal,
            Code::Comma,
            Code::Minus,
            Code::Period,
            Code::Slash,
            Code::Backquote,
            Code::BracketLeft,
            Code::Backslash,
            Code::BracketRight,
            Code::Quote,
        ] {
            assert!(scancode(scan_code).is_some(), "{scan_code:?}");
        }
        assert_eq!(code_of_virtual_key(0x41), Some(Code::KeyA));
        assert_eq!(code_of_virtual_key(0x5A), Some(Code::KeyZ));
        assert_eq!(code_of_virtual_key(0x30), Some(Code::Digit0));
        assert_eq!(code_of_virtual_key(0xDE), Some(Code::Quote));
        assert_eq!(code_of_virtual_key(0xDF), None);
        assert_eq!(code_of_virtual_key(0), None);
    }
}
