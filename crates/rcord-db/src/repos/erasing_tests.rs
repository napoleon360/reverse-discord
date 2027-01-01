use super::j61a_tests::{opened, scratch, up_to};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const GUARDS: &[&str] = &[
    "{ERASED_ROOMS}",
    "{standing}",
    "guild_id <> 0",
    "guild_id != 0",
    "guild_members",
];

const ACCEPTED: &[(&str, &[&str])] = &[
    (
        "the caller holds a room, and a room being erased is found by nobody",
        &[
            "channels::delete",
            "channels::update",
            "forums::POST_FILTER",
            "forums::post_count",
            "forums::posts x3",
            "guides::has_messages",
            "messages::newer",
            "messages::older",
            "messages::removed_in",
            "reactions::list_pinned",
            "read_states::ack_channel",
            "read_states::ack_channels x2",
            "read_states::mentions_after",
            "retention::expire_messages_listed",
            "summaries::NOT_AN_ALERT",
            "summaries::SOURCE_SELECT",
            "threads::list",
        ],
    ),
    (
        "the caller holds a message or a thread it has already read, and those of a room being erased are not read",
        &[
            "attachments::COLUMNS",
            "attachments::copy_onto_pending",
            "attachments::follow_message_spoiler x2",
            "attachments::grouped",
            "attachments::holds_all",
            "attachments::revise_within",
            "attachments::unveil_named",
            "automod::alerts_for",
            "automod::is_alert",
            "bookmarks::existing",
            "chat::mentions_user",
            "follows::published_among",
            "forums::POST_EXTRAS",
            "forums::create_post",
            "forums::post",
            "forums::started_by",
            "forums::update_post",
            "ignores::recount",
            "mentions::attach",
            "message_apps::among",
            "message_apps::get",
            "message_apps::is_laid_out",
            "polls::chosen",
            "polls::counts",
            "polls::load",
            "polls::voters",
            "read_states::forget_mentions",
            "threads::THREAD_FIELDS",
            "threads::attach",
            "threads::create x3",
        ],
    ),
    (
        "the rooms come from those a person sees, or from a server that still exists",
        &[
            "chat::gif_attachments",
            "guides::fact",
            "guilds::delete x2",
            "messages::purge_author",
            "read_states::channels",
            "search::INDEXED_MESSAGES",
            "search::LISTED_MESSAGES",
            "search::has_clause x4",
            "summaries::candidates",
        ],
    ),
    (
        "a row tied to the room is needed, and it leaves as soon as the room is set aside",
        &[
            "forums::archive_idle",
            "instance::delete_account",
            "public_web::extras",
            "public_web::files",
            "public_web::picture",
            "public_web::switch",
        ],
    ),
    (
        "the place is made unreadable by the answer itself",
        &[
            "attachments::scope",
        ],
    ),
    (
        "a journal line stays hidden from a protected account when the room it names was adult",
        &["moderation::ADULT_ENTRY"],
    ),
    (
        "files that belong to no message yet, or to a private conversation",
        &[
            "attachments::count_pending",
            "attachments::insert_pending_within",
            "attachments::labels",
            "attachments::reserved_for",
            "dms::leave_group",
            "scheduled::update",
        ],
    ),
    (
        "the files are still on the disk until the room is erased",
        &[
            "instance::attachment_bytes",
            "instance::counts",
            "instance::referenced_files",
            "message_apps::media_texts",
            "upload_sessions::open",
        ],
    ),
    (
        "a total that names no message and comes down as the room is erased",
        &[
            "automod::false_positives",
            "bookmarks::insert",
            "chat::ranked_reactions",
        ],
    ),
    (
        "it only erases, or helps to say who wrote a message",
        &[
            "ephemeral::vanish_channel_messages",
            "erasing::erase_some x3",
            "erasing::is_heavy",
            "message_apps::said_by",
            "messages::soft_delete_many",
            "retention::expire_attachments",
        ],
    ),
];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            found.push(path);
        }
    }
}

fn literals(source: &str) -> Vec<(usize, String)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &source[at..];
        if let Some(raw) = rest.strip_prefix("r#\"") {
            let end = raw.find("\"#").expect("raw literal");
            found.push((at, raw[..end].to_owned()));
            at += end + 5;
        } else if rest.starts_with("'\"'") {
            at += 3;
        } else if rest.starts_with("'\\\"'") || rest.starts_with("'\\\\'") {
            at += 4;
        } else if bytes[at] == b'"' {
            let mut end = at + 1;
            while bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            found.push((at, source[at + 1..end].to_owned()));
            at = end + 1;
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

fn owner(before: &str) -> String {
    let named = |mark: &str| {
        before.rfind(mark).map(|at| {
            let name: String = before[at + mark.len()..]
                .chars()
                .take_while(|letter| letter.is_alphanumeric() || *letter == '_')
                .collect();
            (at, name)
        })
    };
    [named("fn "), named("const ")]
        .into_iter()
        .flatten()
        .max()
        .map_or_else(String::new, |(_, name)| name)
}

fn reads(sql: &str, tables: &BTreeSet<String>) -> bool {
    let words: Vec<&str> = sql
        .split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .filter(|word| !word.is_empty())
        .collect();
    words.windows(2).enumerate().any(|(at, pair)| {
        matches!(pair[0], "FROM" | "JOIN")
            && tables.contains(pair[1])
            && (at == 0 || words[at - 1] != "DELETE")
    })
}

async fn tables_of_a_room() -> BTreeSet<String> {
    let directory = scratch("room-tables");
    let pool = opened(&directory.join("base.db")).await;
    up_to(i64::MAX).run(&pool).await.expect("schema");
    let ties: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT t.name, k.\"table\", k.on_delete FROM sqlite_master t, pragma_foreign_key_list(t.name) k
         WHERE t.type = 'table'",
    )
    .fetch_all(&pool)
    .await
    .expect("ties");
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
    let cleared: BTreeSet<&str> = ties
        .iter()
        .filter(|(_, parent, _)| parent == "channels")
        .map(|(table, _, _)| table.as_str())
        .collect();
    let mut known: BTreeSet<String> = ["messages", "threads", "messages_fts"]
        .map(str::to_owned)
        .into();
    loop {
        let more: Vec<String> = ties
            .iter()
            .filter(|(table, parent, rule)| {
                rule == "CASCADE"
                    && known.contains(parent)
                    && !known.contains(table)
                    && !cleared.contains(table.as_str())
            })
            .map(|(table, _, _)| table.clone())
            .collect();
        if more.is_empty() {
            return known;
        }
        known.extend(more);
    }
}

#[tokio::test]
async fn a_new_read_of_messages_says_what_it_does_with_a_room_being_erased() {
    let tables = tables_of_a_room().await;
    assert!(["attachments", "bookmarks", "poll_votes", "forum_posts"]
        .iter()
        .all(|table| tables.contains(*table)));
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for part in ["rcord-db", "rcord-server", "rcord-cli"] {
        sources(&crates.join(part).join("src"), &mut files);
    }
    let mut bare: BTreeMap<String, usize> = BTreeMap::new();
    for path in files {
        let stem = path
            .file_stem()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        if stem.ends_with("tests") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("source");
        let source = source
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .unwrap_or_default();
        for (at, text) in literals(source) {
            if reads(&text, &tables) && !GUARDS.iter().any(|guard| text.contains(guard)) {
                *bare
                    .entry(format!("{stem}::{}", owner(&source[..at])))
                    .or_default() += 1;
            }
        }
    }
    let bare: BTreeSet<String> = bare
        .into_iter()
        .map(|(place, reads)| match reads {
            1 => place,
            reads => format!("{place} x{reads}"),
        })
        .collect();
    let accepted: BTreeSet<String> = ACCEPTED
        .iter()
        .flat_map(|(_, places)| places.iter().map(|place| (*place).to_owned()))
        .collect();
    let unknown: Vec<&String> = bare.difference(&accepted).collect();
    assert!(
        unknown.is_empty(),
        "these reads also see a room being erased: {unknown:#?}"
    );
    let gone: Vec<&String> = accepted.difference(&bare).collect();
    assert!(
        gone.is_empty(),
        "these places no longer need a reason: {gone:#?}"
    );
}
