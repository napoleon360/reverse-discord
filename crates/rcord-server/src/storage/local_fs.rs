use std::path::Path;
use std::time::Duration;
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

pub async fn share(dir: &Path, source: &str, target: &str) -> std::io::Result<()> {
    if !is_plain_name(source) || !is_plain_name(target) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let source = dir.join(source);
    let turn = crate::auth::generate_token();
    let staged = dir.join(format!("{target}_{turn}_upload"));
    if fs::hard_link(&source, &staged).await.is_err() {
        fs::copy(&source, &staged).await?;
    }
    let placed = fs::rename(&staged, dir.join(target)).await;
    if placed.is_err() {
        let _ = remove(&staged).await;
    }
    placed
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

pub async fn purge_suffixed(dir: &Path, suffix: &str, older_than: Duration) -> usize {
    let Ok(mut entries) = fs::read_dir(dir).await else {
        return 0;
    };
    let mut removed = 0;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.ends_with(suffix) || !is_plain_name(name) {
            continue;
        }
        let stale = entry
            .metadata()
            .await
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= older_than);
        if stale && remove(&entry.path()).await.is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn interrupted_uploads_are_purged_once_they_are_old_enough() {
        let dir = std::env::temp_dir().join(format!("rcord-local-purge-{}", std::process::id()));
        ensure(&dir).await.expect("temporary directory");
        write_bytes(&dir.join("101_upload"), b"partial")
            .await
            .expect("interrupted upload");
        write_bytes(&dir.join("102"), b"stored")
            .await
            .expect("stored file");
        assert_eq!(
            purge_suffixed(&dir, "_upload", Duration::from_secs(3_600)).await,
            0
        );
        assert_eq!(purge_suffixed(&dir, "_upload", Duration::ZERO).await, 1);
        assert!(read_bytes(&dir.join("101_upload")).await.is_err());
        assert_eq!(
            read_bytes(&dir.join("102")).await.expect("stored"),
            b"stored"
        );
        assert_eq!(
            purge_suffixed(&dir.join("missing"), "_upload", Duration::ZERO).await,
            0
        );
        remove(&dir.join("102")).await.expect("cleanup file");
        fs::remove_dir(&dir).await.expect("cleanup directory");
    }

    #[tokio::test]
    async fn a_shared_file_takes_the_place_of_another_and_outlives_its_source() {
        let dir = std::env::temp_dir().join(format!("rcord-local-share-{}", std::process::id()));
        ensure(&dir).await.expect("temporary directory");
        for (name, bytes) in [("201", b"source"), ("202", b"client"), ("203", b"others")] {
            write_bytes(&dir.join(name), bytes).await.expect("a file");
        }
        let left = dir.join("202_upload");
        fs::hard_link(dir.join("203"), &left)
            .await
            .expect("another copy stopped halfway");
        share(&dir, "201", "202").await.expect("shared");
        remove(&left).await.expect("cleanup link");
        let others = read_bytes(&dir.join("203")).await.expect("another file");
        assert_eq!(others, b"others", "no other file is written over");
        remove(&dir.join("203")).await.expect("cleanup file");
        remove(&dir.join("201")).await.expect("the source goes");
        let kept = read_bytes(&dir.join("202")).await.expect("the copy stays");
        assert_eq!(kept, b"source");
        assert!(share(&dir, "201", "202").await.is_err());
        assert!(share(&dir, "202", "../202").await.is_err());
        remove(&dir.join("202")).await.expect("cleanup file");
        fs::remove_dir(&dir).await.expect("nothing else stays");
    }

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
