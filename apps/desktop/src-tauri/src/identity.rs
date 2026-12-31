use tauri::utils::config::Config;
use tauri::{Context, Runtime};

pub const TRIAL: bool = cfg!(feature = "desktop-trial");
pub const VAULT_PREFIX: &str = if TRIAL {
    "rcord-essai session "
} else {
    "rcord session "
};
const TRIAL_IDENTIFIER: &str = "app.rcord.essai";
const TRIAL_NAME: &str = "rcord-essai";

fn rename(config: &mut Config) {
    if !TRIAL {
        return;
    }
    config.identifier = TRIAL_IDENTIFIER.into();
    for window in &mut config.app.windows {
        window.title = format!("{TRIAL_NAME}, {}", window.label);
    }
}

pub fn apply<R: Runtime>(context: &mut Context<R>) {
    rename(context.config_mut());
    if TRIAL {
        context.package_info_mut().name = TRIAL_NAME.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_trial_build_leaves_the_names_of_the_real_application() {
        let delivered: Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("configuration");
        let mut built = delivered.clone();
        rename(&mut built);
        assert_eq!(delivered.identifier, "app.rcord.desktop");
        assert_eq!(built.identifier == delivered.identifier, !TRIAL);
        assert_eq!(
            built.app.windows[0].title == delivered.app.windows[0].title,
            !TRIAL
        );
        assert_eq!(VAULT_PREFIX == "rcord session ", !TRIAL);
        assert_ne!(TRIAL_IDENTIFIER, delivered.identifier);
        assert!(!"rcord-essai session ".starts_with("rcord session "));
    }
}
