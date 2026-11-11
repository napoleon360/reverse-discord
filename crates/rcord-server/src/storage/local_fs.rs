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

pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub async fn remove_all(dir: &Path, names: &[String]) -> usize {
    let mut removed = 0;
    for name in names.iter().filter(|name| is_plain_name(name)) {
        match remove(&dir.join(name)).await {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(%error, "stored attachment could not be removed"),
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_generated_names_are_eligible_for_removal() {
        assert!(is_plain_name("114677123456789012"));
        assert!(is_plain_name("abc-DEF_123"));
        assert!(!is_plain_name(""));
        assert!(!is_plain_name("../secret"));
        assert!(!is_plain_name("a/b"));
        assert!(!is_plain_name("a\\b"));
        assert!(!is_plain_name("name.txt"));
    }

    #[tokio::test]
    async fn remove_all_deletes_listed_files_and_ignores_missing_or_unsafe_names() {
        let dir = std::env::temp_dir().join(format!("rcord-local-fs-{}", std::process::id()));
        ensure(&dir).await.expect("temporary directory");
        write_bytes(&dir.join("101"), b"first")
            .await
            .expect("first file");
        write_bytes(&dir.join("102"), b"second")
            .await
            .expect("second file");
        write_bytes(&dir.join("kept"), b"kept")
            .await
            .expect("kept file");

        let names = vec![
            "101".to_string(),
            "102".to_string(),
            "missing".to_string(),
            "../kept".to_string(),
        ];
        assert_eq!(remove_all(&dir, &names).await, 2);
        assert!(read_bytes(&dir.join("101")).await.is_err());
        assert!(read_bytes(&dir.join("102")).await.is_err());
        assert_eq!(read_bytes(&dir.join("kept")).await.expect("kept"), b"kept");
        assert_eq!(remove_all(&dir, &names).await, 0);

        remove(&dir.join("kept")).await.expect("cleanup file");
        fs::remove_dir(&dir).await.expect("cleanup directory");
    }
}
