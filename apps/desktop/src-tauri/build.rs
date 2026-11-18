fn main() {
    #[cfg(all(windows, feature = "desktop-gui"))]
    tauri_build::build();
}
