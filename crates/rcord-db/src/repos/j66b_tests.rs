use super::j61a_tests::{opened, scratch, up_to};
use super::user_apps::{self, Installation};
use super::{
    applications, dms, export, ignores, inbox, message_apps, messages, read_states, roles,
};
use crate::Db;
use rcord_proto::application::{CommandSpec, CommandType, IntegrationType, InteractionContext};
use rcord_proto::ids::{
    ApplicationId, ChannelId, CommandId, GuildId, MessageId, SessionId, UserId,
};
use rcord_proto::interaction::{AppMessage, MessageInteraction};
use rcord_proto::oauth::ShownApplication;
use rcord_proto::personal_apps::PERSONAL_APPS_MAX;
use rcord_proto::social::DmMessage;
use rcord_proto::Permissions;
use sqlx::SqlitePool;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const ROBOT: UserId = UserId::from_u64(3);
const APP: ApplicationId = ApplicationId::from_u64(30);
const OTHER_APP: ApplicationId = ApplicationId::from_u64(31);
const GUILD: GuildId = GuildId::from_u64(100);
const ROOM: ChannelId = ChannelId::from_u64(200);
const NOW: i64 = 1_800_000_000;
const APPS: i64 = Permissions::USE_EXTERNAL_APPS.bits() as i64;

const PEOPLE: &str = "
    INSERT INTO users (id, username, username_canonical, password_hash)
        VALUES (1, 'alice', 'alice', 'h'), (2, 'bob', 'bob', 'h'), (9, 'dev', 'dev', 'h');
    INSERT INTO users (id, username, username_canonical, password_hash, is_bot)
        VALUES (3, 'robot', 'robot', '!', 1), (4, 'autre', 'autre', '!', 1);
    INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at)
        VALUES (30, 9, 'Carnet', 'Des notes', 3, 'a', 0, 1), (31, 9, 'Autre', '', 4, 'b', 0, 1);";

const LAYOUT: &str = "
    INSERT INTO guilds (id, owner_id, name) VALUES (100, 1, 'Ouvert'), (101, 1, 'Lecture');
    INSERT INTO roles (id, guild_id, name, permissions, position) VALUES
        (100, 100, '@everyone', 8401939, 0), (101, 101, '@everyone', 1, 0),
        (110, 100, 'Carnet', 3, 1), (111, 100, 'Robots', 3, 2), (112, 100, 'Humains', 3, 3);
    INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1), (100, 2), (100, 3), (100, 4);
    INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (100, 4, 111), (100, 1, 112);
    INSERT INTO application_installs (guild_id, application_id, role_id, installed_at) VALUES (100, 30, 110, 1);
    INSERT INTO channels (id, guild_id, name, kind, position, parent_id) VALUES
        (300, 100, 'fermee', 'category', 0, NULL),
        (200, 100, 'libre', 'text', 0, NULL),
        (201, 100, 'sans-robot-membre', 'text', 1, NULL),
        (202, 100, 'sans-role-installe', 'text', 2, NULL),
        (203, 100, 'sans-role-tenu', 'text', 3, NULL),
        (204, 100, 'sans-humains', 'text', 4, NULL),
        (205, 100, 'personne', 'text', 5, NULL),
        (206, 100, 'dans-la-categorie', 'text', 6, 300),
        (207, 100, 'deja-reglee', 'text', 7, NULL),
        (208, 100, 'robot-sans-reactions', 'text', 8, NULL),
        (209, 100, 'vocal-ferme', 'voice', 9, NULL),
        (210, 100, 'sans-reactions', 'text', 10, NULL),
        (211, 100, 'dans-l-equipe', 'text', 11, 301),
        (301, 100, 'equipe', 'category', 1, NULL);
    INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES
        (201, 3, 'member', 0, 1),
        (202, 110, 'role', 0, 2),
        (203, 111, 'role', 0, 1),
        (204, 112, 'role', 0, 3),
        (205, 100, 'role', 0, 2),
        (300, 110, 'role', 0, 1),
        (207, 4, 'member', 0, 2), (207, 100, 'role', 32768, 8192),
        (208, 3, 'member', 0, 8192),
        (209, 100, 'role', 0, 1),
        (210, 100, 'role', 0, 8192), (210, 1, 'member', 0, 1),
        (301, 100, 'role', 32768, 3), (301, 112, 'role', 3, 0);";

const CLOSED: &str = "SELECT channel_id FROM channel_overwrites
    WHERE target_id = 100 AND target_kind = 'role' AND deny_bits & 16777216 <> 0 ORDER BY channel_id";
const OVERWRITES: &str = "SELECT channel_id, target_id, target_kind, allow_bits, deny_bits
    FROM channel_overwrites ORDER BY channel_id, target_id";

async fn remove_scratch(folder: &std::path::Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("{} is still held", folder.display());
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn number(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    run(&db.pool, PEOPLE).await;
    run(&db.pool, "UPDATE applications SET integration_types = 3").await;
    db
}

fn shown(name: &str) -> ShownApplication {
    ShownApplication {
        name: name.into(),
        icon_url: None,
        verified: false,
    }
}

async fn installed(pool: &SqlitePool, user: UserId) -> Installation {
    user_apps::install(pool, user, APP, &shown("Carnet"), NOW)
        .await
        .expect("install")
}

async fn installs(pool: &SqlitePool) -> i64 {
    number(pool, "SELECT COUNT(*) FROM user_application_installs").await
}

fn spec(
    name: &str,
    contexts: &[InteractionContext],
    kinds: Option<&[IntegrationType]>,
) -> CommandSpec {
    CommandSpec {
        contexts: contexts.to_vec(),
        integration_types: kinds.map(<[IntegrationType]>::to_vec),
        ..CommandSpec::chat_input(name, "Une commande", Vec::new())
    }
}

#[tokio::test]
async fn the_migration_keeps_every_channel_a_team_closed_to_robots_closed_to_personal_applications()
{
    let folder = scratch("j66b-droit");
    let file = folder.join("rcord.db");
    let pool = opened(&file).await;
    up_to(86).run(&pool).await.expect("0086");
    run(&pool, PEOPLE).await;
    run(&pool, LAYOUT).await;
    run(
        &pool,
        "INSERT INTO application_commands (id, application_id, guild_id, name, description, contexts)
         VALUES (1, 30, NULL, 'note', 'Une note', 1), (2, 30, NULL, 'aide', 'Aide', 3)",
    )
    .await;
    pool.close().await;
    let db = Db::connect(&format!("sqlite:{}", file.display()))
        .await
        .expect("migrated");
    assert_eq!(crate::pool::latest_migration(), 89);
    let pool = &db.pool;
    let everyone = |guild: i64| {
        format!("SELECT permissions & {APPS} FROM roles WHERE id = {guild} AND guild_id = {guild}")
    };
    assert_eq!(number(pool, &everyone(100)).await, APPS);
    assert_eq!(number(pool, &everyone(101)).await, 0);
    assert_eq!(
        number(
            pool,
            &format!(
                "SELECT COUNT(*) FROM roles WHERE id <> guild_id AND permissions & {APPS} <> 0"
            )
        )
        .await,
        0
    );
    let closed: Vec<i64> = sqlx::query_scalar(CLOSED)
        .fetch_all(pool)
        .await
        .expect("closed channels");
    assert_eq!(closed, [201, 202, 203, 205, 207, 209, 300, 301]);
    let kept: (i64, i64) = sqlx::query_as(
        "SELECT allow_bits, deny_bits FROM channel_overwrites WHERE channel_id = 207 AND target_id = 100",
    )
    .fetch_one(pool)
    .await
    .expect("kept overwrite");
    assert_eq!(kept, (32_768, 8_192 | APPS));
    for (channel, open) in [
        (200, true),
        (201, false),
        (204, true),
        (205, false),
        (206, false),
        (208, true),
        (209, false),
        (210, true),
        (211, false),
    ] {
        let granted = roles::channel_permissions(pool, GUILD, ChannelId::from_u64(channel), BOB)
            .await
            .expect("permissions")
            .expect("member");
        assert_eq!(
            granted.contains(Permissions::USE_EXTERNAL_APPS),
            open,
            "{channel}"
        );
    }
    let commands = applications::commands(pool, APP, None)
        .await
        .expect("commands");
    assert_eq!(
        commands[0].contexts,
        [InteractionContext::Guild, InteractionContext::BotDm]
    );
    assert_eq!(commands[1].contexts, [InteractionContext::Guild]);
    assert!(commands
        .iter()
        .all(|command| command.integration_types.is_none()));
    db.pool.close().await;
    remove_scratch(&folder).await;
}

#[tokio::test]
async fn a_database_that_already_met_the_permission_closes_the_rooms_it_had_left_open() {
    let folder = scratch("j66b-salons-fermes");
    let file = folder.join("rcord.db");
    let pool = opened(&file).await;
    up_to(86).run(&pool).await.expect("0086");
    run(&pool, PEOPLE).await;
    run(&pool, LAYOUT).await;
    up_to(87).run(&pool).await.expect("0087");
    let closed: Vec<i64> = sqlx::query_scalar(CLOSED)
        .fetch_all(&pool)
        .await
        .expect("closed channels");
    assert_eq!(closed, [201, 202, 203, 207, 300]);
    run(
        &pool,
        "UPDATE channel_overwrites SET allow_bits = allow_bits | 16777216 WHERE channel_id = 209",
    )
    .await;
    let mut expected: Vec<(i64, i64, String, i64, i64)> = sqlx::query_as(OVERWRITES)
        .fetch_all(&pool)
        .await
        .expect("overwrites");
    pool.close().await;
    let db = Db::connect(&format!("sqlite:{}", file.display()))
        .await
        .expect("migrated");
    for row in &mut expected {
        if row.1 == 100 && [205, 301].contains(&row.0) {
            row.4 |= APPS;
        }
    }
    let after: Vec<(i64, i64, String, i64, i64)> = sqlx::query_as(OVERWRITES)
        .fetch_all(&db.pool)
        .await
        .expect("overwrites");
    assert_eq!(after, expected);
    for (channel, open) in [(205, false), (209, false), (210, true), (211, false)] {
        let granted =
            roles::channel_permissions(&db.pool, GUILD, ChannelId::from_u64(channel), BOB)
                .await
                .expect("permissions")
                .expect("member");
        assert_eq!(
            granted.contains(Permissions::USE_EXTERNAL_APPS),
            open,
            "{channel}"
        );
    }
    db.pool.close().await;
    remove_scratch(&folder).await;
}

#[tokio::test]
async fn an_install_is_what_was_shown_and_falls_with_whatever_carried_it() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(installed(pool, ALICE).await, Installation::Installed);
    assert_eq!(installed(pool, ALICE).await, Installation::AlreadyThere);
    for (name, outcome) in [("Carnet bleu", Installation::ReadAgain)] {
        let answer = user_apps::install(pool, BOB, APP, &shown(name), NOW)
            .await
            .expect("install");
        assert_eq!(answer, outcome);
    }
    let unknown = user_apps::install(pool, BOB, ApplicationId::from_u64(99), &shown("x"), NOW)
        .await
        .expect("install");
    assert_eq!(unknown, Installation::Unknown);
    let listed = user_apps::list(pool, ALICE).await.expect("list");
    assert_eq!((listed.len(), listed[0].installed_at), (1, NOW));
    let exported = export::head(pool, ALICE, SessionId::from_u64(1), NOW)
        .await
        .expect("export")
        .expect("export");
    assert_eq!(exported.personal_applications[0].name, "Carnet");
    assert_eq!(exported.personal_applications[0].installed_at, NOW);

    for (cut, undo) in [
        (
            "UPDATE applications SET integration_types = 1 WHERE id = 30",
            "UPDATE applications SET integration_types = 3",
        ),
        (
            "UPDATE users SET is_disabled = 1 WHERE id = 9",
            "UPDATE users SET is_disabled = 0",
        ),
        (
            "UPDATE users SET deleted_at = 1 WHERE id = 9",
            "UPDATE users SET deleted_at = NULL",
        ),
        (
            "UPDATE users SET is_disabled = 1 WHERE id = 3",
            "UPDATE users SET is_disabled = 0",
        ),
        (
            "UPDATE users SET deleted_at = 1 WHERE id = 1",
            "UPDATE users SET deleted_at = NULL",
        ),
        (
            "INSERT INTO account_safety (user_id, protected) VALUES (1, 1)",
            "UPDATE account_safety SET protected = 0",
        ),
        (
            "UPDATE account_safety SET protected = 1 WHERE user_id = 1",
            "SELECT 1",
        ),
    ] {
        run(pool, cut).await;
        assert_eq!(installs(pool).await, 0, "{cut}");
        run(pool, undo).await;
        assert_eq!(installs(pool).await, 0, "{undo}");
        assert_eq!(
            installed(pool, ALICE).await,
            Installation::Installed,
            "{undo}"
        );
    }
    run(
        pool,
        "UPDATE account_safety SET protected = 1 WHERE user_id = 1",
    )
    .await;
    assert_eq!(installs(pool).await, 1);
    run(pool, "UPDATE users SET is_disabled = 1 WHERE id = 1").await;
    assert_eq!(installs(pool).await, 1);
    assert!(!user_apps::is_installed(pool, ALICE, APP)
        .await
        .expect("installed"));
    run(pool, "UPDATE users SET is_disabled = 0 WHERE id = 1").await;
    assert!(user_apps::is_installed(pool, ALICE, APP)
        .await
        .expect("installed"));
    applications::delete(pool, APP, NOW).await.expect("delete");
    assert_eq!(installs(pool).await, 0);
    let refused = user_apps::install(pool, ALICE, OTHER_APP, &shown("Autre"), NOW)
        .await
        .expect("install");
    assert_eq!(refused, Installation::Installed);
    run(pool, "UPDATE applications SET integration_types = 1").await;
    let refused = user_apps::install(pool, ALICE, OTHER_APP, &shown("Autre"), NOW)
        .await
        .expect("install");
    assert_eq!(refused, Installation::NotOffered);
}

#[tokio::test]
async fn a_person_keeps_fifty_applications_and_two_devices_never_pass_the_limit() {
    let db = seeded().await;
    let pool = &db.pool;
    for index in 0..PERSONAL_APPS_MAX {
        let (user, app) = (1_000 + index, 2_000 + index);
        run(
            pool,
            &format!(
                "INSERT INTO users (id, username, username_canonical, password_hash, is_bot) VALUES ({user}, 'r{user}', 'r{user}', '!', 1);
                 INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at, integration_types)
                     VALUES ({app}, 9, 'App', '', {user}, 't{app}', 0, 1, 2);"
            ),
        )
        .await;
    }
    let shown = shown("App");
    for index in 0..PERSONAL_APPS_MAX - 1 {
        let id = ApplicationId::from_u64(2_000 + index as u64);
        assert_eq!(
            user_apps::install(pool, ALICE, id, &shown, NOW)
                .await
                .expect("install"),
            Installation::Installed
        );
    }
    let last = ApplicationId::from_u64(2_000 + PERSONAL_APPS_MAX as u64 - 1);
    let (left, right) = tokio::join!(installed(pool, ALICE), async {
        user_apps::install(pool, ALICE, last, &shown, NOW)
            .await
            .expect("install")
    });
    let full = [left, right]
        .iter()
        .filter(|outcome| **outcome == Installation::Full)
        .count();
    assert_eq!((full, installs(pool).await), (1, PERSONAL_APPS_MAX));
    assert!(
        user_apps::remove(pool, ALICE, ApplicationId::from_u64(2_000))
            .await
            .expect("remove")
    );
    assert!(
        !user_apps::remove(pool, ALICE, ApplicationId::from_u64(2_000))
            .await
            .expect("remove")
    );
}

#[tokio::test]
async fn personal_commands_are_global_offered_to_people_and_say_where_they_run() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO guilds (id, owner_id, name) VALUES (100, 1, 'G')",
    )
    .await;
    installed(pool, ALICE).await;
    let both = [
        InteractionContext::Guild,
        InteractionContext::PrivateChannel,
    ];
    let mut menu = spec("Traduire", &[InteractionContext::PrivateChannel], None);
    menu.kind = CommandType::Message;
    menu.description = String::new();
    let global = [
        spec("note", &both, None),
        spec(
            "serveur",
            &[InteractionContext::Guild],
            Some(&[IntegrationType::GuildInstall]),
        ),
        spec("perso", &both, Some(&[IntegrationType::UserInstall])),
        menu,
    ];
    let numbered: Vec<(CommandId, CommandSpec)> = global
        .into_iter()
        .zip(500..)
        .map(|(spec, id)| (CommandId::from_u64(id), spec))
        .collect();
    applications::replace_commands(pool, APP, None, &numbered, 50)
        .await
        .expect("commands");
    let scoped = [(
        CommandId::from_u64(600),
        spec("local", &[InteractionContext::Guild], None),
    )];
    applications::replace_commands(pool, APP, Some(GUILD), &scoped, 50)
        .await
        .expect("commands");
    let listed = user_apps::commands(pool, ALICE).await.expect("personal");
    let names: Vec<&str> = listed
        .iter()
        .map(|entry| entry.available.command.name.as_str())
        .collect();
    assert_eq!(names, ["Traduire", "note", "perso"]);
    assert_eq!(listed[1].available.command.contexts, both);
    assert_eq!(
        listed[0].available.command.contexts,
        [InteractionContext::PrivateChannel]
    );
    assert!(listed
        .iter()
        .all(|entry| entry.available.personal && entry.bot_user_id == ROBOT));
    assert!(user_apps::commands(pool, BOB)
        .await
        .expect("personal")
        .is_empty());
    run(
        pool,
        "INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3)",
    )
    .await;
    let seated = applications::guild_commands(pool, GUILD)
        .await
        .expect("guild commands");
    let names: Vec<&str> = seated
        .iter()
        .map(|entry| entry.command.name.as_str())
        .collect();
    assert_eq!(names, ["Traduire", "local", "note", "serveur"]);
    assert_eq!(
        user_apps::list(pool, ALICE).await.expect("list")[0].command_count,
        3
    );
}

fn launched_by(person: UserId) -> AppMessage {
    AppMessage {
        application_id: Some(APP),
        interaction: Some(MessageInteraction {
            id: rcord_proto::ids::InteractionId::from_u64(5),
            name: "note".into(),
            user_id: person,
            deferred: false,
            context_menu: false,
            personal: true,
            control: None,
        }),
        ..AppMessage::default()
    }
}

async fn published(pool: &SqlitePool, id: u64, launcher: Option<UserId>) -> MessageId {
    run(
        pool,
        &format!("INSERT INTO messages (id, channel_id, author_id, content) VALUES ({id}, 200, 3, 'réponse {id}')"),
    )
    .await;
    let message = MessageId::from_u64(id);
    if let Some(person) = launcher {
        message_apps::insert(pool, message, &launched_by(person))
            .await
            .expect("app data");
    }
    message
}

const PLACE: &str = "
    INSERT INTO guilds (id, owner_id, name) VALUES (100, 1, 'G');
    INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (100, 100, '@everyone', 8401939, 0);
    INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'salon', 'text', 0);
    INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1), (100, 2), (100, 3);
    INSERT INTO dm_channels (id, is_group, owner_id) VALUES (700, 1, 1);
    INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 1), (700, 2), (700, 9);";

#[tokio::test]
async fn a_ban_takes_away_what_the_applications_wrote_for_the_person() {
    let db = seeded().await;
    let pool = &db.pool;
    run(pool, PLACE).await;
    published(pool, 900, Some(BOB)).await;
    published(pool, 901, Some(ALICE)).await;
    published(pool, 902, None).await;
    run(
        pool,
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (903, 200, 2, 'de sa main');
         INSERT INTO messages (id, channel_id, author_id, content, created_at)
             VALUES (904, 200, 3, 'ancien', datetime('now', '-2 days'));",
    )
    .await;
    message_apps::insert(pool, MessageId::from_u64(904), &launched_by(BOB))
        .await
        .expect("app data");
    let purged = messages::purge_author(pool, GUILD, BOB, 3_600)
        .await
        .expect("purge");
    let gone: Vec<u64> = purged
        .channels
        .iter()
        .flat_map(|(_, ids)| ids.iter().map(|id| id.as_u64()))
        .collect();
    assert_eq!(gone, [900, 903]);
    let left: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM messages WHERE deleted = 0 ORDER BY id")
            .fetch_all(pool)
            .await
            .expect("messages");
    assert_eq!(left, [901, 902, 904]);
}

#[tokio::test]
async fn the_mentions_of_an_ignored_launcher_leave_the_inbox_and_the_counters() {
    let db = seeded().await;
    let pool = &db.pool;
    run(pool, PLACE).await;
    published(pool, 900, Some(ALICE)).await;
    published(pool, 901, None).await;
    run(
        pool,
        "INSERT INTO message_mentions (message_id, user_id) VALUES (900, 2), (901, 2);
         INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
             VALUES (2, 200, 0, 2);
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (950, 700, 3, 'réponse');
         INSERT INTO dm_message_mentions (message_id, user_id) VALUES (950, 2);",
    )
    .await;
    super::dm_apps::save(pool, MessageId::from_u64(950), &launched_by(ALICE))
        .await
        .expect("app data");
    let listed = || async {
        let rooms: Vec<u64> = inbox::channel_mentions(pool, BOB, None, 10)
            .await
            .expect("mentions")
            .iter()
            .map(|hit| hit.message.id.as_u64())
            .collect();
        let direct = inbox::dm_mentions(pool, BOB, None, 10)
            .await
            .expect("mentions")
            .len();
        let counted = number(
            pool,
            "SELECT mention_count FROM channel_read_states WHERE user_id = 2 AND channel_id = 200",
        )
        .await;
        (rooms, direct, counted)
    };
    assert_eq!(listed().await, (vec![901, 900], 1, 2));
    ignores::add(pool, BOB, ALICE, NOW).await.expect("ignored");
    assert_eq!(listed().await, (vec![901], 0, 1));
    assert!(ignores::remove(pool, BOB, ALICE).await.expect("heard"));
    assert_eq!(listed().await, (vec![901, 900], 1, 2));
}

#[tokio::test]
async fn the_export_of_a_person_holds_what_their_applications_wrote() {
    let db = seeded().await;
    let pool = &db.pool;
    run(pool, PLACE).await;
    published(pool, 900, Some(BOB)).await;
    published(pool, 901, Some(ALICE)).await;
    run(
        pool,
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (899, 200, 2, 'avant'), (902, 200, 2, 'après');
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (950, 700, 3, 'réponse'), (951, 700, 2, 'merci');",
    )
    .await;
    super::dm_apps::save(pool, MessageId::from_u64(950), &launched_by(BOB))
        .await
        .expect("app data");
    let mut after = export::FIRST_PAGE;
    let mut found = Vec::new();
    loop {
        let page = export::messages_page(pool, BOB, after, 2)
            .await
            .expect("page");
        let Some(last) = page.last() else { break };
        after = export::message_cursor(last);
        found.extend(page);
    }
    let told: Vec<(u64, bool)> = found
        .iter()
        .map(|message| (message.id.as_u64(), message.app.is_some()))
        .collect();
    assert_eq!(told, [(899, false), (900, true), (902, false)]);
    let direct = export::dm_messages_page(pool, BOB, export::FIRST_PAGE, 10)
        .await
        .expect("page");
    let told: Vec<(u64, bool)> = direct
        .iter()
        .map(|message| (message.id.as_u64(), message.app.is_some()))
        .collect();
    assert_eq!(told, [(950, true), (951, false)]);
    let others = export::dm_messages_page(pool, ALICE, export::FIRST_PAGE, 10)
        .await
        .expect("page");
    assert!(others.is_empty());
}

#[tokio::test]
async fn who_ignores_the_launcher_never_counts_the_answer_of_the_robot() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO guilds (id, owner_id, name) VALUES (100, 1, 'G');
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'salon', 'text', 0);
         INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1), (100, 2);
         INSERT INTO dm_channels (id, is_group, owner_id) VALUES (700, 1, 1);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 1), (700, 2), (700, 9);",
    )
    .await;
    ignores::add(pool, BOB, ALICE, NOW).await.expect("ignored");
    let app = AppMessage {
        application_id: Some(APP),
        interaction: Some(MessageInteraction {
            id: rcord_proto::ids::InteractionId::from_u64(5),
            name: "note".into(),
            user_id: ALICE,
            deferred: false,
            context_menu: false,
            personal: true,
            control: None,
        }),
        ..AppMessage::default()
    };
    let message = MessageId::from_u64(900);
    run(
        pool,
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 200, 3, 'réponse')",
    )
    .await;
    message_apps::insert(pool, message, &app)
        .await
        .expect("app data");
    let seen = |user| async move {
        read_states::channel(pool, user, ROOM)
            .await
            .expect("state")
            .expect("state")
            .last_message_id
    };
    assert_eq!(seen(ALICE).await, Some(message));
    assert_eq!(seen(BOB).await, None);
    let direct: DmMessage = serde_json::from_value(serde_json::json!({
        "id": "901", "dm_id": "700", "author_id": "3", "content": "réponse", "timestamp": NOW,
    }))
    .expect("message");
    let draft = dms::NewDmMessage {
        message: &direct,
        attachment_ids: &[],
    };
    assert!(dms::create_rich_message(pool, &draft, Some(&app))
        .await
        .expect("direct message"));
    let unread: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT user_id, unread_count FROM dm_read_states WHERE dm_id = 700 AND unread_count > 0 ORDER BY user_id",
    )
    .fetch_all(pool)
    .await
    .expect("unread");
    assert_eq!(unread, [(1, 1), (9, 1)]);
}
