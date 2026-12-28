use super::outages::{only_for_tests, sources};
use std::collections::BTreeSet;
use std::path::Path;

const DECIDING: [(&str, &[&str]); 18] = [
    (
        "applications",
        &["bot_token_hash", "bot_user_id", "owner_id"],
    ),
    (
        "channel_overwrites",
        &["allow_bits", "deny_bits", "target_id"],
    ),
    (
        "channels",
        &["guild_id", "kind", "parent_id", "is_temp_voice_generator"],
    ),
    ("dm_channels", &["is_group", "saved_notes", "is_encrypted"]),
    ("dm_recipients", &["dm_id", "user_id"]),
    ("forum_channels", &["channel_id"]),
    (
        "guild_member_sanctions",
        &["communication_disabled_until", "server_mute", "server_deaf"],
    ),
    ("guild_members", &["guild_id", "user_id", "joined_at"]),
    ("guild_raid_states", &["since", "until", "hold_newcomers"]),
    ("guild_screening_pending", &["guild_id", "user_id"]),
    ("guilds", &["owner_id"]),
    ("member_roles", &["role_id", "user_id"]),
    ("relationships", &["kind"]),
    ("roles", &["permissions", "guild_id"]),
    ("sessions", &["revoked", "expires_at", "user_id"]),
    ("stage_channels", &["channel_id"]),
    ("stage_speakers", &["channel_id", "user_id"]),
    (
        "users",
        &["is_disabled", "deleted_at", "is_bot", "is_system"],
    ),
];

const UNMARKED: [(&str, &str, &str); 34] = [
    (
        "admission::approve",
        "admission.rs",
        "an arrival only gives",
    ),
    (
        "applications::create_unlike_others",
        "applications.rs",
        "a new robot sits nowhere yet",
    ),
    (
        "applications::create",
        "official_bot.rs",
        "a new robot sits nowhere yet",
    ),
    (
        "applications::replace_token",
        "official_bot.rs",
        "the token of the official robot is only changed while the server starts",
    ),
    (
        "automod::lift_lockdown",
        "raid.rs",
        "it only gives back what the lockdown took",
    ),
    (
        "channels::insert",
        "channels.rs",
        "nobody is in a new channel yet",
    ),
    (
        "dms::create_group",
        "dms.rs",
        "nobody is in a new conversation yet",
    ),
    (
        "dms::ensure_saved_channel",
        "saved_notes.rs",
        "nobody is in a new conversation yet",
    ),
    (
        "dms::open_direct",
        "dms.rs",
        "nobody is in a new conversation yet",
    ),
    (
        "dms::open_secret",
        "e2ee.rs",
        "nobody is in a new conversation yet",
    ),
    (
        "friends::accept",
        "friends.rs",
        "a friendship opens and closes no voice",
    ),
    (
        "friends::remove",
        "friends.rs",
        "a friendship opens and closes no voice, and unblocking only gives",
    ),
    (
        "guilds::add_member",
        "applications.rs",
        "an arrival only gives",
    ),
    (
        "guilds::add_member",
        "discovery.rs",
        "an arrival only gives",
    ),
    (
        "guilds::create",
        "guilds.rs",
        "nobody is in a new server yet",
    ),
    (
        "instance::register_with_invite",
        "auth.rs",
        "a new account sits nowhere yet",
    ),
    ("invites::redeem", "invites.rs", "an arrival only gives"),
    (
        "qr_logins::revoke_expired",
        "maintenance.rs",
        "the session was never handed to a device",
    ),
    (
        "qr_logins::revoke_undelivered",
        "qr_login.rs",
        "the session was never handed to a device",
    ),
    (
        "roles::assign",
        "applications.rs",
        "the role of a robot is given with its arrival",
    ),
    ("roles::insert", "roles.rs", "nobody wears a new role yet"),
    (
        "screening::save",
        "screening.rs",
        "it only lets in who was waiting",
    ),
    (
        "sessions::insert",
        "auth.rs",
        "a new session holds no seat yet",
    ),
    (
        "sessions::purge_expired",
        "maintenance.rs",
        "the date had already ended the session, the next sweep sees it",
    ),
    (
        "sessions::rotate",
        "auth.rs",
        "a renewal keeps the session, and a replayed one is cut at once by its route",
    ),
    (
        "system::deliver",
        "system.rs",
        "the conversation with the system has no voice",
    ),
    (
        "system::deliver_with_card",
        "health.rs",
        "the conversation with the system has no voice",
    ),
    (
        "system::deliver_with_card",
        "system.rs",
        "the conversation with the system has no voice",
    ),
    (
        "system::ensure_account",
        "health.rs",
        "the account of the system never enters a voice",
    ),
    (
        "system::ensure_account",
        "system.rs",
        "the account of the system never enters a voice",
    ),
    (
        "temp_voice::create",
        "voice_channels.rs",
        "nobody is in a new channel yet",
    ),
    (
        "templates::create",
        "templates.rs",
        "nobody is in a new server yet",
    ),
    (
        "users::register",
        "auth.rs",
        "a new account sits nowhere yet",
    ),
    (
        "webhooks::delete",
        "webhooks.rs",
        "the account of a webhook never enters a voice",
    ),
];

type Function = (String, String);

struct Body {
    function: Function,
    text: String,
}

fn repositories() -> Vec<Body> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rcord-db/src/repos");
    let mut bodies = Vec::new();
    for entry in std::fs::read_dir(directory).expect("the repositories") {
        let path = entry.expect("a repository").path();
        let module = path.file_stem().unwrap_or_default().to_string_lossy();
        if path.extension().is_none_or(|kind| kind != "rs") || module.ends_with("_tests") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a repository");
        let served = text.split("#[cfg(test)]").next().unwrap_or_default();
        let words: Vec<&str> = served.split_whitespace().collect();
        for written in words.join(" ").split("fn ").skip(1) {
            let name = written.split(['(', '<']).next().unwrap_or_default();
            bodies.push(Body {
                function: (module.to_string(), name.to_owned()),
                text: written.to_owned(),
            });
        }
    }
    bodies
}

fn decides(text: &str) -> bool {
    DECIDING.iter().any(|(table, columns)| {
        let named = |start: String| {
            text.match_indices(&start)
                .map(|(at, _)| &text[at + start.len()..])
                .filter(|rest| {
                    !rest.starts_with(|letter: char| letter.is_alphanumeric() || letter == '_')
                })
                .collect::<Vec<_>>()
        };
        let rows = [
            "INSERT INTO",
            "INSERT OR IGNORE INTO",
            "INSERT OR REPLACE INTO",
            "DELETE FROM",
        ]
        .into_iter()
        .any(|verb| !named(format!("{verb} {table}")).is_empty());
        rows || named(format!("UPDATE {table}")).into_iter().any(|change| {
            let change = change.split(['"', ';']).next().unwrap_or_default();
            let change = change.split(" WHERE ").next().unwrap_or_default();
            columns
                .iter()
                .any(|column| change.contains(&format!(" {column} =")))
        })
    })
}

fn calls(text: &str, name: &str, module: Option<&str>) -> bool {
    let called = module.map_or_else(|| format!("{name}("), |module| format!("{module}::{name}("));
    text.match_indices(&called).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        before.is_none_or(|letter| !letter.is_alphanumeric() && !"_:.".contains(letter))
            || (module.is_some() && text[..at].ends_with("::"))
    })
}

fn writers() -> BTreeSet<Function> {
    let bodies = repositories();
    let mut writers: BTreeSet<Function> = bodies
        .iter()
        .filter(|body| decides(&body.text))
        .map(|body| body.function.clone())
        .collect();
    loop {
        let through: Vec<Function> = bodies
            .iter()
            .filter(|body| !writers.contains(&body.function))
            .filter(|body| {
                writers.iter().any(|(module, name)| {
                    calls(&body.text, name, Some(module))
                        || (*module == body.function.0 && calls(&body.text, name, None))
                })
            })
            .map(|body| body.function.clone())
            .collect();
        if through.is_empty() {
            return writers;
        }
        writers.extend(through);
    }
}

fn names_of(module: &str, code: &str) -> Vec<String> {
    let mut names = vec![module.to_owned()];
    for renamed in [format!("{module}::{{selfas"), format!("{module}as")] {
        names.extend(code.match_indices(&renamed).map(|(at, _)| {
            let rest = code[at + renamed.len()..].chars();
            rest.take_while(|letter| letter.is_alphanumeric() || *letter == '_')
                .collect()
        }));
    }
    names
}

#[test]
fn every_writing_that_can_take_a_voice_right_away_marks_who_it_concerns() {
    let mut code = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut code,
    );
    let tests = only_for_tests(&code);
    code.retain(|(name, _)| !tests.contains(name));
    let writers = writers();
    let mut marked = 0;
    let mut unmarked: BTreeSet<(String, String)> = BTreeSet::new();
    for (file, code) in &code {
        let code = code.split("#[cfg(test)]").next().unwrap_or_default();
        for (module, name) in &writers {
            for known in names_of(module, code) {
                let called = format!("{known}::{name}(");
                for (at, _) in code.match_indices(&called) {
                    let before = code[..at].trim_end_matches("rcord_db::repos::");
                    if before.ends_with(|letter: char| letter.is_alphanumeric() || letter == '_') {
                        continue;
                    }
                    if before.ends_with(".write(") {
                        marked += 1;
                    } else {
                        unmarked.insert((format!("{module}::{name}"), file.clone()));
                    }
                }
            }
        }
    }
    assert!(marked >= 35, "{marked}");
    let spared: BTreeSet<(String, String)> = UNMARKED
        .into_iter()
        .map(|(writing, file, _)| (writing.to_owned(), file.to_owned()))
        .collect();
    let unexplained: Vec<_> = unmarked.difference(&spared).collect();
    assert!(
        unexplained.is_empty(),
        "write these through a Change, or say why nobody is read again: {unexplained:#?}"
    );
    let forgotten: Vec<_> = spared.difference(&unmarked).collect();
    assert!(
        forgotten.is_empty(),
        "no longer written there: {forgotten:#?}"
    );
}
