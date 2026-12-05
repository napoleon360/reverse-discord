use crate::error::AppResult;
use crate::state::AppState;
use rcord_db::repos::{notices as repo, system as system_repo};
use rcord_proto::ids::UserId;
use rcord_proto::notices::{entries_between, Changelog, ChangelogEntry};
use std::sync::OnceLock;
use tracing::warn;

const CHANGELOG_JSON: &str = include_str!("../CHANGELOG_APP.json");

pub fn changelog_entries() -> &'static [ChangelogEntry] {
    static PARSED: OnceLock<Vec<ChangelogEntry>> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(CHANGELOG_JSON).unwrap_or_default())
}

pub fn changelog_for(current: &str, after: Option<&str>) -> Changelog {
    Changelog {
        current_version: current.to_string(),
        entries: entries_between(changelog_entries(), after, current)
            .into_iter()
            .cloned()
            .collect(),
    }
}

pub fn highlights_of(version: &str) -> Vec<String> {
    changelog_entries()
        .iter()
        .find(|entry| entry.version == version)
        .map(|entry| entry.highlights.clone())
        .unwrap_or_default()
}

pub async fn check_changelog(state: &AppState, user_id: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    if system_repo::reachable(pool, user_id).await?.is_none() {
        return Ok(false);
    }
    let version = state.server_version.to_string();
    match repo::advance_server_version(pool, user_id, &version).await? {
        repo::VersionSeen::Upgraded { previous } => {
            crate::system::deliver_now(
                state,
                user_id,
                crate::system::Notice::Changelog {
                    highlights: highlights_of(&version),
                    version,
                    previous,
                },
            )
            .await
        }
        _ => Ok(false),
    }
}

pub fn spawn_changelog_check(state: &AppState, user_id: UserId) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = check_changelog(&state, user_id).await {
            warn!(%error, %user_id, "changelog card not delivered");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::notices::parse_version;

    #[test]
    fn the_embedded_changelog_parses_and_lists_the_running_version() {
        let entries = changelog_entries();
        assert!(!entries.is_empty());
        assert!(entries
            .iter()
            .all(|entry| parse_version(&entry.version).is_some()
                && !entry.highlights.is_empty()
                && entry.date.len() == 10));
        let current = env!("CARGO_PKG_VERSION");
        assert!(entries.iter().any(|entry| entry.version == current));
        assert!(!highlights_of(current).is_empty());
        assert!(!changelog_for(current, None).entries.is_empty());
        assert!(changelog_for(current, Some(current)).entries.is_empty());
    }
}
