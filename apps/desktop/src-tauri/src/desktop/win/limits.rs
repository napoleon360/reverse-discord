use crate::identity::TRIAL;
use global_hotkey::hotkey::Modifiers;

pub const TRIAL_SOUND: &str = "rcord-essai-son.exe";

pub fn may_hold(modifiers: Modifiers) -> bool {
    !TRIAL || modifiers.contains(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT)
}

pub fn may_attenuate(executable: Option<&str>) -> bool {
    !TRIAL || executable == Some(TRIAL_SOUND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_trial_build_is_held_back() {
        assert_eq!(may_hold(Modifiers::CONTROL | Modifiers::SHIFT), !TRIAL);
        assert_eq!(may_hold(Modifiers::empty()), !TRIAL);
        assert!(may_hold(
            Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT
        ));
        assert_eq!(may_attenuate(Some("spotify.exe")), !TRIAL);
        assert_eq!(may_attenuate(None), !TRIAL);
        assert!(may_attenuate(Some(TRIAL_SOUND)));
    }
}
