use super::j61a_tests::{contents, opened, scratch, texts, up_to, url_of};
use super::reminders::{self, InsertOutcome};
use super::{dms, instance, retention};
use crate::erasure::{
    connect_and_erase, erase_until, write_ahead_log, Erased, Erasure, Step, SECRET_REMINDER_NOTES,
};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::reminder::{Reminder, ReminderId};
use sqlx::{Connection, SqliteConnection, SqlitePool};
use std::path::{Path, PathBuf};

const PEOPLE_AND_PLACES: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'hash-a');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'hash-b');
     INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at) VALUES (5, 1, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, 1, 1900000000);
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 1, 'un message gardé');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (91, 20, 2, 'un autre message gardé');
     INSERT INTO dm_channels (id, is_group) VALUES (30, 0);
     INSERT INTO dm_channels (id, is_group, name, owner_id) VALUES (31, 1, 'Groupe', 1);
     INSERT INTO dm_channels (id, is_group, saved_notes, owner_id) VALUES (32, 0, 1, 1);
     INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES (33, 0, 1);
     INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES (34, 0, 1);
     INSERT INTO voice_departures (user_id, left_at) VALUES (2, 1900000000);
     INSERT INTO channel_summaries (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at, stale)
         VALUES (70, 10, 20, 'sujet frais', 'résumé frais', 91, 91, 1, 1, 'modele', 1, 0);
     INSERT INTO channel_summaries (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at, stale)
         VALUES (71, 10, 20, 'sujet périmé', 'résumé périmé', 80, 90, 2, 2, 'modele', 1, 1);";

const REFERENCE_INDEXES: &str = include_str!("../../migrations/0075_s5_reference_indexes.sql");
const ORDINARY: [(&str, Option<i64>, Option<i64>); 4] = [
    ("salon", Some(20), None),
    ("prive", None, Some(30)),
    ("groupe", None, Some(31)),
    ("notes", None, Some(32)),
];
const SECRET: [(&str, Option<i64>, Option<i64>); 2] =
    [("secrete", None, Some(33)), ("secrete-bis", None, Some(34))];

struct Old {
    directory: PathBuf,
    origin: PathBuf,
    pool: SqlitePool,
    secret: Vec<String>,
    ordinary: Vec<String>,
    gone: Vec<String>,
}

impl Old {
    async fn at_0072(name: &str) -> Self {
        let directory = scratch(name);
        let origin = directory.join("origine.db");
        let pool = opened(&origin).await;
        sqlx::query("PRAGMA journal_mode = WAL")
            .execute(&pool)
            .await
            .expect("journal");
        up_to(72).run(&pool).await.expect("schema 0072");
        sqlx::raw_sql(PEOPLE_AND_PLACES)
            .execute(&pool)
            .await
            .expect("rows at 0072");
        let mut old = Self {
            directory,
            origin,
            pool,
            secret: Vec::new(),
            ordinary: Vec::new(),
            gone: Vec::new(),
        };
        let mut id = 1_000;
        for (place, channel_id, dm_id) in ORDINARY.into_iter().chain(SECRET) {
            for (fired, noted) in [(0, true), (0, false), (1, true), (1, false)] {
                id += 1;
                let marker = format!("MARQUE-{place}-{id}-FIN");
                let note = noted.then(|| old.remind(&marker));
                old.insert(id, channel_id, dm_id, note, fired).await;
                if noted && place.starts_with("secrete") {
                    old.secret.push(marker);
                } else if noted {
                    old.ordinary.push(marker);
                }
            }
        }
        for _ in 0..200 {
            id += 1;
            let marker = format!("MARQUE-supprimee-{id}-FIN");
            let note = old.remind(&marker);
            old.insert(id, None, Some(33), Some(note), 0).await;
            old.gone.push(marker);
        }
        sqlx::query("DELETE FROM message_reminders WHERE id > 1024")
            .execute(&old.pool)
            .await
            .expect("reminders deleted before the update");
        old
    }

    fn remind(&self, marker: &str) -> String {
        format!("{marker} {}", "penser à répondre ".repeat(10))
    }

    async fn insert(
        &self,
        id: i64,
        channel_id: Option<i64>,
        dm_id: Option<i64>,
        note: Option<String>,
        fired: i64,
    ) {
        sqlx::query(
            "INSERT INTO message_reminders
                 (id, user_id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at)
             VALUES (?, 1, ?, ?, ?, 90, ?, ?, ?, 7)",
        )
        .bind(id)
        .bind(channel_id.map(|_| 10))
        .bind(channel_id)
        .bind(dm_id)
        .bind(note)
        .bind(1_900_000_000 + id)
        .bind(fired)
        .execute(&self.pool)
        .await
        .expect("a reminder");
    }

    fn copied(&self, name: &str) -> PathBuf {
        let folder = self.directory.join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        let copy = folder.join("rcord.db");
        std::fs::copy(&self.origin, &copy).expect("the database");
        let log = write_ahead_log(&self.origin);
        std::fs::copy(log, write_ahead_log(&copy)).expect("its write-ahead log");
        copy
    }
}

fn found(database: &Path, markers: &[String]) -> usize {
    let mut shared = write_ahead_log(database).into_os_string();
    let ending = shared.len() - "-wal".len();
    shared = shared.to_string_lossy()[..ending].into();
    shared.push("-shm");
    let files = [
        database.to_path_buf(),
        write_ahead_log(database),
        PathBuf::from(shared),
    ];
    let bytes: Vec<Vec<u8>> = files
        .iter()
        .map(|file| match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => panic!("{}: {error}", file.display()),
        })
        .collect();
    let holds = |marker: &&String| {
        bytes.iter().any(|bytes| {
            bytes
                .windows(marker.len())
                .any(|part| part == marker.as_bytes())
        })
    };
    markers.iter().filter(holds).count()
}

async fn erased(database: &Path) -> (Db, Erased) {
    match connect_and_erase(&url_of(database)).await {
        Ok((db, Erasure::Finished(erased))) => (db, erased),
        Ok((_, other)) => panic!("not erased: {other:?}"),
        Err(error) => panic!("no database: {error:#}"),
    }
}

async fn closed(db: Db) {
    db.pool.close().await;
    db.rights.close().await;
}

fn is_ours(row: &str) -> bool {
    const CHANGED: [&str; 65] = [
        "table guild_events ",
        "table reports ",
        "table voice_departures",
        "table voice_places",
        "table erasures",
        "voice_departures: ",
        "erasures: ",
        "trigger channel_summaries_",
        "table channels ",
        "table attachments ",
        "table account_safety ",
        "table family_",
        "index idx_family_",
        "table guild_admission ",
        "table guild_applications ",
        "table guild_vanities ",
        "table guild_guides ",
        "table guild_guide_progress ",
        "table guild_guide_hidden ",
        "index idx_guild_applications_",
        "index idx_guild_vanities_",
        "index idx_guild_guides_",
        "trigger trg_guild_admission_on_join ",
        "trigger trg_guild_applications_on_",
        "trigger trg_guild_vanities_on_delete ",
        "trigger trg_invites_never_meet_a_vanity ",
        "table roles ",
        "table guild_summary_settings ",
        "table messages ",
        "table guild_boosts ",
        "table guild_boost_rests ",
        "table public_web_",
        "table guild_public_names ",
        "index idx_guild_boost",
        "index idx_messages_public_web ",
        "index idx_public_web_",
        "trigger trg_guild_boosts_",
        "trigger trg_public_web_",
        "view public_web_",
        "table guild_insights ",
        "table guild_daily_stats ",
        "table guild_channel_daily_stats ",
        "table guild_hourly_activity ",
        "table guild_invite_",
        "index idx_guild_channel_daily_stats_channel ",
        "index idx_guild_invite_waits_user ",
        "trigger trg_insights_on_",
        "trigger trg_guild_applications_forget_code ",
        "table automod_rules ",
        "table automod_alerts ",
        "index idx_automod_rules_guild ",
        "index idx_automod_alerts_false_positive ",
        "table applications ",
        "table oauth_",
        "index idx_oauth_",
        "trigger trg_oauth_",
        "table application_commands ",
        "table message_app_data ",
        "table dm_message_app_data ",
        "table user_application_installs ",
        "index idx_user_application_installs_",
        "index idx_message_app_data_personal ",
        "index idx_dm_message_app_data_personal ",
        "trigger trg_user_apps_",
        "trigger messages_never_enter_an_erased_room ",
    ];
    let index = row
        .strip_prefix("index ")
        .and_then(|rest| rest.split(' ').next());
    CHANGED.iter().any(|start| row.starts_with(start))
        || row.contains("sqlite_autoindex_voice_")
        || row.contains("sqlite_autoindex_family_")
        || row.contains("sqlite_autoindex_guild_vanities_")
        || row.contains("sqlite_autoindex_guild_guide_")
        || row.contains("sqlite_autoindex_guild_boosts_")
        || row.contains("sqlite_autoindex_guild_public_names_")
        || row.contains("sqlite_autoindex_guild_daily_stats_")
        || row.contains("sqlite_autoindex_guild_channel_daily_stats_")
        || row.contains("sqlite_autoindex_guild_hourly_activity_")
        || row.contains("sqlite_autoindex_guild_invite_")
        || row.contains("sqlite_autoindex_oauth_")
        || row.contains("idx_guild_public_names_user")
        || index.is_some_and(|name| REFERENCE_INDEXES.contains(&format!("INDEX {name} ON")))
}

#[tokio::test]
async fn an_update_erases_the_notes_of_secret_reminders_from_a_copy_and_changes_no_other_row() {
    let old = Old::at_0072("effacement").await;
    let before = contents(&old.pool).await;
    let copy = old.copied("copie");
    assert_eq!(found(&copy, &old.secret), old.secret.len(), "the witness");
    assert_eq!(found(&copy, &old.ordinary), old.ordinary.len());
    assert!(found(&copy, &old.gone) > 150, "deleted, and still readable");

    let (db, outcome) = erased(&copy).await;
    assert_eq!(outcome.notes, old.secret.len() as u64);
    let expected: Vec<String> = before
        .iter()
        .filter(|row| !is_ours(row))
        .map(|row| {
            let mut row = row.clone();
            for marker in &old.secret {
                let quoted = format!("'{}'", old.remind(marker));
                row = row.replace(&quoted, "NULL");
            }
            let row = row.replace("'sujet périmé'|'résumé périmé'", "'-'|'-'");
            if row.starts_with("roles: ") {
                format!("{row}|NULL|'solid'")
            } else if row.starts_with("channels: ") {
                format!("{row}|0|0")
            } else if ["attachments: ", "messages: "]
                .iter()
                .any(|table| row.starts_with(table))
            {
                format!("{row}|0")
            } else {
                row
            }
        })
        .collect();
    let after: Vec<String> = contents(&db.pool)
        .await
        .into_iter()
        .filter(|row| !is_ours(row))
        .collect();
    let mut expected = expected;
    expected.sort();
    let mut sorted = after.clone();
    sorted.sort();
    assert_eq!(sorted, expected);
    let differences = before
        .iter()
        .filter(|row| row.starts_with("message_reminders: ") && !after.contains(row))
        .count();
    assert_eq!(differences, old.secret.len());
    assert_eq!(
        texts(&db.pool, "SELECT name FROM erasures").await,
        [SECRET_REMINDER_NOTES]
    );
    assert!(
        texts(&db.pool, "SELECT CAST(user_id AS TEXT) FROM voice_places")
            .await
            .is_empty()
    );
    assert_eq!(found(&copy, &old.secret), 0);
    assert_eq!(found(&copy, &old.gone), 0);
    assert_eq!(found(&copy, &old.ordinary), old.ordinary.len());
    closed(db).await;
    assert_eq!(found(&copy, &old.secret) + found(&copy, &old.gone), 0);

    let backup = std::fs::read_dir(copy.with_file_name("backups"))
        .expect("the backups")
        .map(|entry| entry.expect("a file").path())
        .collect::<Vec<_>>();
    let [backup] = backup.as_slice() else {
        panic!("one backup before the update: {backup:?}");
    };
    assert_eq!(found(backup, &old.secret), old.secret.len());
    assert_eq!(found(backup, &old.gone), 0);

    let (db, again) = connect_and_erase(&url_of(&copy)).await.expect("a start");
    assert!(matches!(again, Erasure::Settled), "{again:?}");
    closed(db).await;
    let restored = old.directory.join("restauree.db");
    std::fs::copy(backup, &restored).expect("an old backup put back");
    let (db, outcome) = erased(&restored).await;
    assert_eq!(outcome.notes, old.secret.len() as u64);
    assert_eq!(found(&restored, &old.secret), 0);
    closed(db).await;
    assert_eq!(contents(&old.pool).await, before, "the origin is untouched");
    old.pool.close().await;
    let _ = std::fs::remove_dir_all(&old.directory);
}

#[tokio::test]
async fn an_update_over_many_versions_erases_the_same_notes_and_every_reminder_still_rings() {
    let directory = scratch("depuis-0058");
    let database = directory.join("rcord.db");
    let old = opened(&database).await;
    up_to(58).run(&old).await.expect("schema 0058");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'hash-a'), (2, 'bob', 'bob', 'hash-b');
         INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES (30, 0, 0), (33, 0, 1);
         INSERT INTO message_reminders (id, user_id, dm_id, message_id, note, remind_at, fired, created_at) VALUES
             (1, 2, 33, 90, 'MARQUE-secrete-1-FIN', 100, 0, 7),
             (2, 2, 30, 91, 'MARQUE-prive-2-FIN', 100, 0, 7),
             (3, 2, 33, 92, 'MARQUE-secrete-3-FIN', 1900000000, 0, 7),
             (4, 1, 30, 91, 'MARQUE-prive-4-FIN', 1900000000, 0, 7);",
    )
    .execute(&old)
    .await
    .expect("rows at 0058");
    old.close().await;
    let secret = [1, 3].map(|id| format!("MARQUE-secrete-{id}-FIN"));
    assert_eq!(found(&database, &secret), secret.len(), "the witness");

    let (db, outcome) = erased(&database).await;
    assert_eq!(outcome.notes, secret.len() as u64);
    assert_eq!(found(&database, &secret), 0);
    let bob = UserId::from_u64(2);
    let ordinary = Some("MARQUE-prive-2-FIN".to_string());
    let rung = reminders::fire_due(&db.pool, 200, 10).await.expect("due");
    let rung: Vec<_> = rung
        .into_iter()
        .map(|(user, reminder)| (user, reminder.id.as_u64(), reminder.note))
        .collect();
    assert_eq!(rung, [(bob, 1, None), (bob, 2, ordinary.clone())]);
    let told = reminders::exported(&db.pool, bob).await.expect("an export");
    let told: Vec<_> = told.into_iter().map(|reminder| reminder.note).collect();
    assert_eq!(told, [None, ordinary, None]);
    instance::delete_account(&db.pool, bob, "deleted:2", "Parti", 9)
        .await
        .expect("deletion");
    assert_eq!(
        texts(&db.pool, "SELECT note FROM message_reminders").await,
        ["MARQUE-prive-4-FIN"]
    );
    closed(db).await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn an_erasure_cut_short_starts_again_and_is_never_said_to_be_over() {
    let old = Old::at_0072("reprise").await;
    for last in [Step::Clear, Step::Rewrite, Step::Empty] {
        let copy = old.copied(&format!("{last:?}"));
        let db = Db::connect(&url_of(&copy)).await.expect("the update alone");
        assert!(found(&copy, &old.secret) > 0, "a migration erases no note");
        closed(db).await;
        let url = url_of(&copy);
        let mut cut = SqliteConnection::connect(&url).await.expect("a connection");
        let notes = erase_until(&mut cut, &copy, last).await.expect("a step");
        assert_eq!(notes, old.secret.len() as u64);
        let noted: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM erasures")
            .fetch_one(&mut cut)
            .await
            .expect("the notebook");
        assert_eq!(noted, 0, "{last:?}");
        drop(cut);
        let (db, _) = erased(&copy).await;
        closed(db).await;
        assert_eq!(found(&copy, &old.secret) + found(&copy, &old.gone), 0);
        assert_eq!(found(&copy, &old.ordinary), old.ordinary.len());
    }
    old.pool.close().await;
    let _ = std::fs::remove_dir_all(&old.directory);
}

#[tokio::test]
async fn an_erasure_the_database_refuses_leaves_the_server_working_and_is_done_later() {
    let old = Old::at_0072("refus").await;
    let copy = old.copied("copie");
    closed(Db::connect(&url_of(&copy)).await.expect("the update alone")).await;
    let mut reader = SqliteConnection::connect(&url_of(&copy))
        .await
        .expect("a reader");
    let mut reading = reader.begin().await.expect("a long reading");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM message_reminders")
        .fetch_one(&mut *reading)
        .await
        .expect("rows");
    assert_eq!(rows, 24);
    let (db, outcome) = connect_and_erase(&url_of(&copy)).await.expect("a start");
    assert!(matches!(outcome, Erasure::Unfinished(_)), "{outcome:?}");
    assert!(texts(&db.pool, "SELECT name FROM erasures")
        .await
        .is_empty());
    sqlx::query("UPDATE users SET bio = 'écrit malgré tout' WHERE id = 2")
        .execute(&db.pool)
        .await
        .expect("the server works");
    closed(db).await;
    reading.rollback().await.expect("the end of the reading");
    reader.close().await.expect("closed");
    let (db, _) = erased(&copy).await;
    assert_eq!(found(&copy, &old.secret) + found(&copy, &old.gone), 0);
    sqlx::query("UPDATE message_reminders SET note = 'revenue' WHERE id = 1017")
        .execute(&db.pool)
        .await
        .expect("a note put back by hand");
    closed(db).await;
    let (db, outcome) = erased(&copy).await;
    assert_eq!(outcome.notes, 1);
    closed(db).await;
    old.pool.close().await;
    let _ = std::fs::remove_dir_all(&old.directory);
}

#[tokio::test]
async fn a_reminder_on_a_secret_message_is_kept_without_a_note_only() {
    let old = Old::at_0072("refus-de-note").await;
    let url = url_of(&old.copied("copie"));
    let (db, _) = connect_and_erase(&url).await.expect("a start");
    let draft = |id: u64, dm_id: Option<u64>, note: Option<&str>| Reminder {
        id: ReminderId::from_u64(id),
        guild_id: dm_id.is_none().then(|| GuildId::from_u64(10)),
        channel_id: dm_id.is_none().then(|| ChannelId::from_u64(20)),
        dm_id: dm_id.map(ChannelId::from_u64),
        message_id: MessageId::from_u64(90),
        note: note.map(str::to_owned),
        remind_at: 1_900_000_000,
        fired: false,
        created_at: 1,
        preview: None,
    };
    for (id, dm_id, note, kept) in [
        (5_001, Some(33), Some("lisible"), false),
        (5_002, Some(33), None, true),
        (5_003, Some(30), Some("lisible"), true),
        (5_004, Some(32), Some("lisible"), true),
        (5_005, None, Some("lisible"), true),
    ] {
        let answer = reminders::insert(&db.pool, UserId::from_u64(1), &draft(id, dm_id, note))
            .await
            .expect("an answer");
        assert_eq!(matches!(answer, InsertOutcome::Created(_)), kept, "{id}");
        assert_eq!(answer == InsertOutcome::NoteOnASecret, !kept, "{id}");
    }
    closed(db).await;
    old.pool.close().await;
    let _ = std::fs::remove_dir_all(&old.directory);
}

#[tokio::test]
async fn the_text_of_a_summary_goes_with_the_first_message_it_covered() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let rows = PEOPLE_AND_PLACES.replace(
        "INSERT INTO voice_departures (user_id, left_at) VALUES (2, 1900000000);",
        "",
    );
    sqlx::raw_sql(&rows).execute(&db.pool).await.expect("rows");
    let summaries =
        "SELECT CAST(id AS TEXT) || topic || summary || stale FROM channel_summaries ORDER BY id";
    let told = async || texts(&db.pool, summaries).await;
    assert_eq!(told().await, ["70sujet fraisrésumé frais0", "71--1"]);
    let renew = async || {
        sqlx::query("UPDATE channel_summaries SET topic = 'neuf', summary = 'neuf', stale = 0")
            .execute(&db.pool)
            .await
            .expect("a new text");
        assert_eq!(told().await, ["70neufneuf0", "71neufneuf0"]);
    };
    for (change, expected) in [
        (
            "UPDATE messages SET deleted = 1, content = '' WHERE id = 91",
            ["70--1", "71neufneuf0"],
        ),
        (
            "UPDATE messages SET content = 'corrigé' WHERE id = 90",
            ["70neufneuf0", "71--1"],
        ),
        (
            "DELETE FROM messages WHERE id IN (90, 91)",
            ["70--1", "71--1"],
        ),
    ] {
        renew().await;
        sqlx::query(change).execute(&db.pool).await.expect(change);
        assert_eq!(told().await, expected, "{change}");
    }
    sqlx::raw_sql(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 2, 'encore')",
    )
    .execute(&db.pool)
    .await
    .expect("a message");
    renew().await;
    instance::delete_account(&db.pool, UserId::from_u64(2), "deleted:2", "Parti", 9)
        .await
        .expect("deletion");
    assert_eq!(told().await, ["70neufneuf0", "71--1"]);
}

#[tokio::test]
async fn the_conversations_of_two_people_are_all_found_however_many_others_there_are() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for id in 1..=250 {
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, 'u' || ?, 'x')")
            .bind(id)
            .bind(id)
            .execute(&db.pool)
            .await
            .expect("an account");
    }
    let (me, other) = (UserId::from_u64(1), UserId::from_u64(2));
    for (id, kind, people) in [
        (900, "0, 0", vec![1, 2]),
        (901, "0, 1", vec![1, 2]),
        (902, "1, 0", vec![1, 2, 3]),
    ]
    .into_iter()
    .chain((3..=250).map(|id| (1_000 + id, "0, 0", vec![1, id])))
    {
        let sql =
            format!("INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES ({id}, {kind})");
        sqlx::raw_sql(&sql)
            .execute(&db.pool)
            .await
            .expect("a conversation");
        for person in people {
            let sql = format!("INSERT INTO dm_recipients (dm_id, user_id) VALUES ({id}, {person})");
            sqlx::raw_sql(&sql)
                .execute(&db.pool)
                .await
                .expect("a person");
        }
    }
    let both = [900, 901].map(ChannelId::from_u64);
    assert_eq!(
        dms::direct_ids(&db.pool, me, other).await.expect("ids"),
        both
    );
    assert_eq!(
        dms::direct_ids(&db.pool, other, me).await.expect("ids"),
        both
    );
    assert!(
        dms::list_for_user(&db.pool, me)
            .await
            .expect("a list")
            .len()
            <= 200
    );
}

#[tokio::test]
async fn a_message_purge_before_a_late_erasure_leaves_no_note_behind() {
    let old = Old::at_0072("purge-avant").await;
    let copy = old.copied("copie");
    let db = Db::connect(&url_of(&copy)).await.expect("a start");
    assert!(texts(&db.pool, "SELECT name FROM erasures")
        .await
        .is_empty());
    sqlx::raw_sql("UPDATE messages SET created_at = datetime('now', '-400 days') WHERE id = 90")
        .execute(&db.pool)
        .await
        .expect("an old message");
    let expired = retention::expire_messages_listed(&db.pool, 365)
        .await
        .expect("a purge");
    assert_eq!(expired.removed, 1);
    let left = texts(&db.pool, "SELECT CAST(id AS TEXT) FROM message_reminders").await;
    assert!(left.is_empty(), "{left:?}");
    closed(db).await;
    assert!(
        found(&copy, &old.secret) > 0,
        "the rows are gone, the file still holds their notes"
    );

    let (db, outcome) = erased(&copy).await;
    assert_eq!(outcome.notes, 0);
    assert_eq!(
        texts(&db.pool, "SELECT name FROM erasures").await,
        [SECRET_REMINDER_NOTES]
    );
    closed(db).await;
    assert_eq!(found(&copy, &old.secret) + found(&copy, &old.gone), 0);
    old.pool.close().await;
    let _ = std::fs::remove_dir_all(&old.directory);
}
