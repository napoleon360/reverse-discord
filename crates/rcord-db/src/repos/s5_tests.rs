use super::applications::{self, Creation, NewApplication};
use super::instance::{self, InviteRegistration};
use super::j61a_tests::{opened, scratch, up_to};
use super::users::{self, Bearer, NewAccount, UsernameChange};
use crate::Db;
use rcord_proto::application::Intents;
use rcord_proto::ids::{ApplicationId, UserId};
use sqlx::SqlitePool;
use std::path::Path;
use std::time::Duration;

const NOW: i64 = 1_800_000_000;
const CYRILLIC_ALICE: &str = "\u{0430}lice";
const REFERENCES: [(&str, &str); 10] = [
    ("messages", "reply_to"),
    ("dm_messages", "reply_to_id"),
    ("channels", "parent_id"),
    ("reports", "channel_id"),
    ("guild_events", "channel_id"),
    ("message_reminders", "channel_id"),
    ("webhooks", "channel_id"),
    ("temp_voice_channels", "generator_id"),
    ("channel_follows", "target_channel_id"),
    ("voice_places", "channel_id"),
];

fn fresh(id: UserId, username: &str) -> NewAccount<'_> {
    NewAccount {
        id,
        username,
        password_hash: "hash",
        protected: false,
    }
}

async fn plan(pool: &SqlitePool, table: &str, column: &str) -> String {
    sqlx::query_as::<_, (i64, i64, i64, String)>(&format!(
        "EXPLAIN QUERY PLAN SELECT rowid FROM {table} WHERE {column} = ?"
    ))
    .bind(7_i64)
    .fetch_all(pool)
    .await
    .expect("query plan")
    .into_iter()
    .map(|(_, _, _, detail)| detail)
    .collect::<Vec<_>>()
    .join(" ")
}

#[tokio::test]
async fn migration_0075_only_adds_indexes_even_where_names_already_look_alike() {
    let directory = scratch("migration-0075");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(74).run(&pool).await.expect("0074");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'аlice', 'аlice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 1, 'question');
         INSERT INTO messages (id, channel_id, author_id, content, reply_to) VALUES (91, 20, 2, 'réponse', 90);",
    )
    .execute(&pool)
    .await
    .expect("rows at 0074");
    for (table, column) in REFERENCES {
        let before = plan(&pool, table, column).await;
        assert!(before.starts_with("SCAN"), "{table}.{column}: {before}");
    }
    up_to(75).run(&pool).await.expect("0075");
    for (table, column) in REFERENCES {
        let after = plan(&pool, table, column).await;
        assert!(after.contains("USING"), "{table}.{column}: {after}");
        assert!(after.starts_with("SEARCH"), "{table}.{column}: {after}");
    }
    let names = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT id, username, username_canonical FROM users WHERE is_bot = 0 ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .expect("names");
    assert_eq!(
        names,
        [
            (1, "alice".to_string(), "alice".to_string()),
            (2, CYRILLIC_ALICE.to_string(), CYRILLIC_ALICE.to_string()),
        ],
        "nobody is renamed"
    );
    sqlx::query("DELETE FROM messages WHERE id = 90")
        .execute(&pool)
        .await
        .expect("the question goes");
    let orphan =
        sqlx::query_scalar::<_, Option<i64>>("SELECT reply_to FROM messages WHERE id = 91")
            .fetch_one(&pool)
            .await
            .expect("the answer stays");
    assert_eq!(orphan, None);
    pool.close().await;
    swept(&directory).await;
}

async fn swept(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the scratch directory is still in use");
}

async fn database() -> Db {
    Db::connect("sqlite::memory:").await.expect("database")
}

async fn seed(pool: &SqlitePool, id: u64, name: &str) {
    users::insert(pool, UserId::from_u64(id), name, "hash")
        .await
        .expect("existing account");
}

fn draft<'a>(id: u64, owner: u64, name: &'a str, account: &'a str) -> NewApplication<'a> {
    NewApplication {
        id: ApplicationId::from_u64(id),
        owner_id: UserId::from_u64(owner),
        name,
        description: "",
        bot_user_id: UserId::from_u64(id + 1),
        bot_username: account,
        token_hash: account,
        intents: Intents::default(),
        created_at: NOW,
    }
}

async fn robot(pool: &SqlitePool, id: u64, owner: u64, name: &str) {
    let account = format!("robot~{id}");
    let created = applications::create(pool, &draft(id, owner, name, &account), 10)
        .await
        .expect("robot");
    assert!(created);
}

async fn build(pool: &SqlitePool, id: u64, owner: u64, name: &str, limit: i64) -> Creation {
    let account = format!("robot~{id}");
    applications::create_unlike_others(pool, &draft(id, owner, name, &account), limit)
        .await
        .expect("robot")
}

#[tokio::test]
async fn a_robot_is_created_or_renamed_only_under_a_name_that_is_free_at_that_moment() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1, "alice").await;
    seed(pool, 2, "Marin").await;
    robot(pool, 500, 1, "Veilleur").await;
    assert_eq!(
        build(pool, 600, 2, "VeiIIeur", 10).await,
        Creation::NameTaken
    );
    assert_eq!(
        build(pool, 600, 1, "Gardien", 1).await,
        Creation::LimitReached
    );
    assert!(applications::get(pool, ApplicationId::from_u64(600))
        .await
        .expect("lookup")
        .is_none());
    assert_eq!(build(pool, 600, 2, "Gardien", 10).await, Creation::Created);
    let rename = |name: &'static str| async move {
        let id = ApplicationId::from_u64(600);
        let renamed =
            applications::rename_unlike_others(pool, id, UserId::from_u64(2), name, Some("Note"))
                .await
                .expect("rename");
        let kept = applications::get(pool, id).await.expect("lookup");
        (
            renamed,
            kept.map(|robot| (robot.name, robot.description))
                .expect("robot"),
        )
    };
    assert_eq!(
        rename("VeiIIeur").await,
        (false, ("Gardien".to_owned(), String::new()))
    );
    assert_eq!(
        rename("Vigie").await,
        (true, ("Vigie".to_owned(), "Note".to_owned()))
    );
}

#[tokio::test]
async fn a_new_name_never_looks_like_a_person_or_a_robot() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1, "alice").await;
    seed(pool, 2, "Marin").await;
    robot(pool, 500, 1, "Veilleur").await;
    for twin in [
        CYRILLIC_ALICE,
        "aIice",
        "a1ice",
        "M\u{0430}rin",
        "mann",
        "VeiIleur",
    ] {
        let free = users::register(pool, &fresh(UserId::from_u64(90), twin))
            .await
            .expect("registration");
        assert_eq!(free, twin == "mann", "{twin}");
    }
    for (id, name) in [
        (91, "\u{0418}\u{0432}\u{0430}\u{043D}"),
        (92, "\u{00C9}lo\u{00EF}se"),
        (93, "\u{3055}\u{304F}\u{3089}"),
        (94, "\u{0645}\u{062D}\u{0645}\u{062F}"),
        (95, "\u{0391}\u{03BB}\u{03AD}\u{03BE}\u{03B7}\u{03C2}"),
        (96, "alicia"),
    ] {
        assert!(
            users::register(pool, &fresh(UserId::from_u64(id), name))
                .await
                .expect("registration"),
            "{name}"
        );
    }
    let alice = Bearer::Robot {
        owner: UserId::from_u64(1),
    };
    let marin = Bearer::Robot {
        owner: UserId::from_u64(2),
    };
    for (name, bearer, twin) in [
        ("aIice", marin, true),
        ("aIice", alice, false),
        ("veilleur", marin, false),
        ("VeiIIeur", marin, true),
        ("Gardien", marin, false),
    ] {
        assert_eq!(
            users::name_twin(pool, name, bearer).await.expect("robot"),
            twin,
            "{name}"
        );
    }
}

#[tokio::test]
async fn accounts_that_already_look_alike_keep_their_name_and_may_change_its_case() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1, "alice").await;
    seed(pool, 2, "aIice").await;
    seed(pool, 3, "bob").await;
    robot(pool, 500, 3, "A1ice").await;
    let change = |id: u64, name: &'static str| async move {
        users::change_username(pool, UserId::from_u64(id), name, NOW, 0)
            .await
            .expect("rename")
    };
    let changed = UsernameChange::Changed { changed_at: NOW };
    assert_eq!(change(2, "AIICE").await, changed, "only the case moves");
    assert_eq!(change(2, "aIice").await, changed);
    assert_eq!(change(3, "a1ice").await, UsernameChange::Twin);
    assert_eq!(change(3, "ALICE").await, UsernameChange::Taken);
    assert_eq!(change(3, "b0b").await, changed, "a twin of oneself is free");
    let pairs: Vec<(String, String, bool)> = users::twin_names(pool)
        .await
        .expect("pairs")
        .into_iter()
        .map(|(first, second)| (first.name, second.name, second.robot))
        .collect();
    assert_eq!(
        pairs,
        [
            ("alice".to_string(), "aIice".to_string(), false),
            ("alice".to_string(), "A1ice".to_string(), true),
            ("aIice".to_string(), "A1ice".to_string(), true),
        ]
    );
}

#[tokio::test]
async fn two_twins_registered_at_the_same_time_leave_a_single_account() {
    let directory = scratch("s5-race");
    let path = directory.join("course.db");
    let url = format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    );
    let db = Db::connect(&url).await.expect("database");
    instance::create_invite(&db.pool, "code", None, None, None)
        .await
        .expect("invite");
    for round in 0..8_u64 {
        let latin = format!("oscar{round}x");
        let mixed = format!("\u{043E}scar{round}x");
        let (one, two, three) = (
            UserId::from_u64(1_000 + round * 10),
            UserId::from_u64(1_001 + round * 10),
            UserId::from_u64(1_002 + round * 10),
        );
        let (one, two, three) = (fresh(one, &latin), fresh(two, &mixed), fresh(three, &mixed));
        let (first, second, third) = tokio::join!(
            users::register(&db.pool, &one),
            users::register(&db.pool, &two),
            instance::register_with_invite(&db.pool, "code", &three, NOW),
        );
        let won = [
            first.expect("first"),
            second.expect("second"),
            third.expect("third") == InviteRegistration::Registered,
        ];
        assert_eq!(won.iter().filter(|kept| **kept).count(), 1, "{won:?}");
    }
    db.pool.close().await;
    db.rights.close().await;
    swept(&directory).await;
}
