use std::path::Path;
use tokio::fs;

pub async fn ensure(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir).await
}

#[allow(dead_code)]
pub async fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(path, bytes).await
}
