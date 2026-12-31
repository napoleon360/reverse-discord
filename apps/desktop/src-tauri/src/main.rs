#![cfg_attr(
    all(windows, feature = "desktop-gui", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(test)]
mod acl;
#[cfg(test)]
mod acl_tests;
#[cfg(any(test, feature = "desktop-gui"))]
mod agent;
#[cfg(any(test, feature = "desktop-gui"))]
mod attenuation;
#[cfg(any(test, all(windows, feature = "desktop-gui")))]
mod audio_codes;
#[cfg(any(test, feature = "desktop-gui"))]
mod audio_issue;
#[cfg(not(feature = "desktop-gui"))]
mod commands;
#[cfg(test)]
mod csp_tests;
#[cfg(any(test, feature = "desktop-gui"))]
mod deeplink;
#[cfg(feature = "desktop-gui")]
mod desktop;
#[cfg(feature = "desktop-gui")]
mod identity;
#[cfg(any(test, feature = "desktop-gui"))]
mod passkey_bridge;
#[cfg(any(test, feature = "desktop-gui"))]
mod vault;

#[cfg(feature = "desktop-gui")]
fn main() {
    desktop::run();
}

#[cfg(not(feature = "desktop-gui"))]
const DEFAULT_URL: &str = "http://127.0.0.1:8080";

#[cfg(not(feature = "desktop-gui"))]
#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let Some(name) = args.next() else {
        println!("rcord-desktop: command-line bridge to the rcord REST API");
        println!("the desktop application is built with --features desktop-gui");
        println!("usage: rcord-desktop <command> [json-args]");
        println!("commands: {}", commands::COMMAND_NAMES.join(", "));
        return;
    };
    let raw_args = args.next().unwrap_or_else(|| "{}".to_string());
    let base_url = std::env::var("RCORD_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let state = match commands::DesktopState::new(&base_url, std::env::var("RCORD_TOKEN").ok()) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    let outcome = match commands::parse(&name, &raw_args) {
        Ok(command) => commands::invoke(&state, command).await,
        Err(error) => Err(error),
    };
    match outcome {
        Ok(value) => println!("{value}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
