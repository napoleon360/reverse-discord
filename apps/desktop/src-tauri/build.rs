#[cfg(feature = "desktop-gui")]
#[path = "src/acl.rs"]
mod acl;

#[cfg(feature = "desktop-gui")]
fn main() {
    println!("cargo:rerun-if-changed=src/acl.rs");
    let commands = tauri_build::AppManifest::new().commands(acl::ALL);
    if let Err(error) =
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
    {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}

#[cfg(not(feature = "desktop-gui"))]
fn main() {}
