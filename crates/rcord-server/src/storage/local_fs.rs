use std::path::Path;
use tokio::fs;

pub async fn ensure(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir).await
}

pub async fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(path, bytes).await
}

pub async fn read_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    fs::read(path).await
}

pub async fn remove(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path).await
}
