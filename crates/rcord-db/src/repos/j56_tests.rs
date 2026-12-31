use super::decorations::{self, NewDecoration};
use super::entrance::{self, Entrance, Scope};
use super::full_profile::{self, DetailsChanges, DetailsView};
use super::{profiles, tags, users};
use crate::Db;
use rcord_proto::full_profile::{ProfileBadge, ProfileTheme};
use rcord_proto::identity::{
    BadgeLayout, DisplayNameStyle, EntranceSoundChoice, GuildTag, NameFont,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0056: &str =
    "INSERT INTO users (id, username, password_hash, avatar_decoration, profile_effect, nameplate, theme_primary, theme_accent, created_at)
         VALUES (1, 'alice', 'hash-a', 'kitsune', 'fireflies', 'koi', 16777215, 16776960, '2020-01-01 00:00:00');
     INSERT INTO users (id, username, password_hash, avatar_decoration) VALUES (2, 'bob', 'hash-b', 'neon');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (30, 'Soirée', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (31, 'Discret', 2);
     INSERT INTO guild_members (guild_id, user_id, avatar_decoration, theme_primary, theme_accent) VALUES (30, 1, 'arcade', 1, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 3);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (30, 30, '@everyone', 12315, 0);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (31, 30, 'Muets', 1, 1);
     INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (700, 30, 'Gong', 1, 'gong.ogg', 900);
     INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (701, 31, 'Secret', 2, 'secret.ogg', 900);";

const SOIREE: GuildId = GuildId::from_u64(30);
const DISCRET: GuildId = GuildId::from_u64(31);
const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j56-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn remove_scratch(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn migrated_from_0056(directory: &Path) -> Db {
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let old_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let before = Migrator {
        migrations: Cow::Owned(
            BEFORE
                .iter()
                .filter(|migration| migration.version <= 56)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0056");
    sqlx::raw_sql(ROWS_AT_0056)
        .execute(&old_pool)
        .await
        .expect("rows at 0056");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0057 on a 0056 database")
}

async fn refused(pool: &SqlitePool, sql: &str) -> bool {
    sqlx::query(sql).execute(pool).await.is_err()
}

async fn permissions_of(pool: &SqlitePool, role: i64) -> i64 {
    let (bits,) = sqlx::query_as::<_, (i64,)>("SELECT permissions FROM roles WHERE id = ?")
        .bind(role)
        .fetch_one(pool)
        .await
        .expect("role");
    bits
}

#[tokio::test]
async fn migration_0057_keeps_every_existing_cosmetic_and_grants_the_soundboard() {
    let directory = scratch("migration");
    let db = migrated_from_0056(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 88);
    let alice = users::cosmetics_of(pool, ALICE).await.expect("alice");
    assert_eq!(alice.avatar_decoration.as_deref(), Some("kitsune"));
    assert_eq!(alice.profile_effect.as_deref(), Some("fireflies"));
    assert_eq!(alice.nameplate.as_deref(), Some("koi"));
    assert_eq!(
        alice.theme,
        Some(ProfileTheme {
            primary: 0xFFFFFF,
            accent: 0xFFFF00
        })
    );
    assert!(alice.tag.is_none() && alice.profile_frame.is_none());
    assert_eq!(
        users::cosmetics_of(pool, BOB)
            .await
            .expect("bob")
            .avatar_decoration
            .as_deref(),
        Some("neon")
    );
    let local = profiles::get(pool, SOIREE, ALICE)
        .await
        .expect("profile")
        .expect("member");
    assert_eq!(local.avatar_decoration.as_deref(), Some("arcade"));
    assert_eq!(
        local.theme,
        Some(ProfileTheme {
            primary: 1,
            accent: 2
        })
    );
    assert_eq!(
        permissions_of(pool, 30).await,
        12315 | (1 << 23) | (1 << 24)
    );
    assert_eq!(permissions_of(pool, 31).await, 1);
    for statement in [
        "UPDATE guilds SET tag_text = 'A' WHERE id = 30",
        "UPDATE guilds SET tag_text = 'ABCDE' WHERE id = 30",
        "UPDATE guilds SET tag_text = 'A B' WHERE id = 30",
        "UPDATE guilds SET tag_text = 'É1' WHERE id = 30",
        "UPDATE guilds SET tag_color = 16777216 WHERE id = 30",
        "UPDATE users SET name_font = 'comic' WHERE id = 1",
        "UPDATE user_ui_preferences SET app_icon = 'rainbow' WHERE user_id = 2",
        "UPDATE user_ui_preferences SET typing_indicator = 'spinner' WHERE user_id = 1",
        "UPDATE users SET active_tag_guild_id = 999 WHERE id = 1",
    ] {
        assert!(refused(pool, statement).await, "{statement}");
    }
    assert!(!refused(
        pool,
        "UPDATE user_ui_preferences SET app_icon = 'ember', typing_indicator = 'wave' WHERE user_id = 1"
    )
    .await);
    assert!(!refused(pool, "UPDATE guilds SET tag_text = 'Ab12' WHERE id = 31").await);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn tags_are_worn_hidden_after_departure_and_cleared_for_every_wearer() {
    let directory = scratch("tags");
    let db = migrated_from_0056(&directory).await;
    let pool = &db.pool;
    let tag = GuildTag {
        text: "SOIR".into(),
        badge: "moon".into(),
        color: 0x5865F2,
    };
    assert!(tags::set(pool, SOIREE, &tag).await.expect("set"));
    assert_eq!(
        tags::get(pool, SOIREE).await.expect("get"),
        Some(tag.clone())
    );
    assert!(tags::can_wear(pool, BOB, SOIREE).await.expect("bob"));
    assert!(!tags::can_wear(pool, CAROL, SOIREE).await.expect("carol"));
    assert!(!tags::can_wear(pool, CAROL, DISCRET)
        .await
        .expect("untagged"));
    assert!(tags::set_worn(pool, ALICE, Some(SOIREE))
        .await
        .expect("alice"));
    assert!(tags::set_worn(pool, BOB, Some(SOIREE)).await.expect("bob"));
    let worn = users::cosmetics_of(pool, BOB)
        .await
        .expect("bob")
        .tag
        .expect("tag");
    assert_eq!((worn.guild_id, worn.text.as_str()), (SOIREE, "SOIR"));
    let wearable = tags::wearable(pool, BOB).await.expect("wearable");
    assert_eq!(wearable.len(), 1);
    assert_eq!(wearable[0].guild_name, "Soirée");
    let batch = users::cosmetics_for(pool, &[ALICE, BOB, CAROL])
        .await
        .expect("batch");
    assert!(batch[&ALICE].tag.is_some() && batch[&BOB].tag.is_some());
    assert!(batch[&CAROL].tag.is_none());
    sqlx::query("DELETE FROM guild_members WHERE guild_id = 30 AND user_id = 2")
        .execute(pool)
        .await
        .expect("leave");
    assert!(users::cosmetics_of(pool, BOB)
        .await
        .expect("left")
        .tag
        .is_none());
    assert!(tags::drop_worn(pool, SOIREE, BOB).await.expect("drop"));
    assert!(!tags::drop_worn(pool, SOIREE, BOB).await.expect("again"));
    assert!(!tags::drop_worn(pool, SOIREE, ALICE)
        .await
        .expect("still member"));
    let standing = tags::standing(pool, SOIREE, CAROL)
        .await
        .expect("standing")
        .expect("tagged");
    assert!(!standing.discoverable && !standing.member && !standing.banned);
    assert_eq!(
        tags::clear(pool, SOIREE).await.expect("clear"),
        Some(vec![ALICE])
    );
    assert_eq!(tags::clear(pool, SOIREE).await.expect("twice"), None);
    assert!(users::cosmetics_of(pool, ALICE)
        .await
        .expect("alice")
        .tag
        .is_none());
    assert!(tags::set(pool, SOIREE, &tag).await.expect("again"));
    assert!(tags::set_worn(pool, ALICE, Some(SOIREE))
        .await
        .expect("worn"));
    assert_eq!(
        tags::wearers(pool, SOIREE).await.expect("wearers"),
        vec![ALICE]
    );
    sqlx::query("DELETE FROM guilds WHERE id = 30")
        .execute(pool)
        .await
        .expect("dissolve");
    let (left,) =
        sqlx::query_as::<_, (Option<i64>,)>("SELECT active_tag_guild_id FROM users WHERE id = 1")
            .fetch_one(pool)
            .await
            .expect("alice");
    assert_eq!(left, None);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn admin_decorations_are_released_by_the_profiles_that_wore_them() {
    let directory = scratch("decorations");
    let db = migrated_from_0056(&directory).await;
    let pool = &db.pool;
    let stored = decorations::insert(
        pool,
        NewDecoration {
            id: Snowflake::from_u64(900),
            name: "Lune",
            stored_name: "deco_900.gif",
            still_name: "deco_900_still.png",
            animated: true,
            width: 128,
            height: 128,
            uploader_id: ALICE,
        },
    )
    .await
    .expect("insert");
    assert_eq!(
        stored.presented().still_url,
        "/api/v1/decorations/900/still"
    );
    assert!(full_profile::update(
        pool,
        BOB,
        DetailsChanges {
            custom_decoration: Some(Some(Snowflake::from_u64(900))),
            avatar_decoration: Some(None),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("wear"));
    let bob = users::cosmetics_of(pool, BOB).await.expect("bob");
    assert!(bob.avatar_decoration.is_none());
    assert_eq!(
        bob.custom_decoration.expect("custom").url,
        "/api/v1/decorations/900/image"
    );
    assert!(decorations::kept_files(pool)
        .await
        .expect("kept")
        .contains("deco_900_still.png"));
    let (removed, wearers) = decorations::delete(pool, Snowflake::from_u64(900))
        .await
        .expect("delete")
        .expect("found");
    assert_eq!(removed.stored_name, "deco_900.gif");
    assert_eq!(wearers, vec![BOB]);
    assert!(users::cosmetics_of(pool, BOB)
        .await
        .expect("bare")
        .custom_decoration
        .is_none());
    assert!(decorations::delete(pool, Snowflake::from_u64(900))
        .await
        .expect("gone")
        .is_none());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn styles_frames_and_badge_layouts_round_trip_and_are_erased() {
    let directory = scratch("styles");
    let db = migrated_from_0056(&directory).await;
    let pool = &db.pool;
    let layout = BadgeLayout {
        order: vec!["seniority".into(), "founder".into()],
        hidden: vec!["pioneer".into()],
    };
    let style = DisplayNameStyle {
        font: NameFont::Serif,
        color: Some(0xFFFFFF),
        gradient: Some(0xFFFF00),
    };
    assert!(full_profile::update(
        pool,
        ALICE,
        DetailsChanges {
            profile_frame: Some(Some("gilded")),
            name_style: Some(Some(style)),
            badge_layout: Some(&layout),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("update"));
    let cosmetics = users::cosmetics_of(pool, ALICE).await.expect("alice");
    assert_eq!(cosmetics.profile_frame.as_deref(), Some("gilded"));
    assert_eq!(cosmetics.display_name_style, Some(style));
    assert_eq!(cosmetics.avatar_decoration.as_deref(), Some("kitsune"));
    let view = |own| DetailsView {
        activities: full_profile::ActivityAudience::Nothing,
        guild: None,
        now: 1_900_000_000,
        own,
        moderator: false,
        supporter: false,
    };
    let own = full_profile::details(pool, ALICE, view(true))
        .await
        .expect("own")
        .expect("found");
    assert_eq!(own.badge_layout, Some(layout.clone()));
    assert!(own.badges.contains(&ProfileBadge::Founder));
    let seen = full_profile::details(pool, ALICE, view(false))
        .await
        .expect("seen")
        .expect("found");
    assert!(seen.badge_layout.is_none());
    assert_eq!(
        seen.ranked_badges[0].kind,
        rcord_proto::full_profile::RankedBadgeKind::Seniority
    );
    assert_eq!(seen.profile_frame.as_deref(), Some("gilded"));
    assert!(full_profile::update(
        pool,
        ALICE,
        DetailsChanges {
            name_style: Some(None),
            profile_frame: Some(None),
            badge_layout: Some(&BadgeLayout::default()),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("reset"));
    let reset = users::cosmetics_of(pool, ALICE).await.expect("reset");
    assert!(reset.display_name_style.is_none() && reset.profile_frame.is_none());
    let (json,) =
        sqlx::query_as::<_, (Option<String>,)>("SELECT badge_layout_json FROM users WHERE id = 1")
            .fetch_one(pool)
            .await
            .expect("layout");
    assert_eq!(json, None);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn entrance_sounds_resolve_the_server_first_and_only_play_their_own_guild_sounds() {
    let directory = scratch("entrance");
    let db = migrated_from_0056(&directory).await;
    let pool = &db.pool;
    assert_eq!(
        entrance::sound_guild_for_member(pool, Snowflake::from_u64(700), ALICE)
            .await
            .expect("own"),
        Some(SOIREE)
    );
    assert_eq!(
        entrance::sound_guild_for_member(pool, Snowflake::from_u64(701), ALICE)
            .await
            .expect("foreign"),
        None
    );
    let chime = EntranceSoundChoice {
        builtin: Some("chime".into()),
        sound_id: None,
    };
    let gong = EntranceSoundChoice {
        builtin: None,
        sound_id: Some(Snowflake::from_u64(700)),
    };
    assert!(entrance::set(pool, ALICE, Scope::Global, Some(&gong))
        .await
        .expect("global"));
    assert!(matches!(
        entrance::effective(pool, SOIREE, ALICE).await.expect("soiree"),
        Some(Entrance::Sound(sound)) if sound.name == "Gong"
    ));
    assert_eq!(
        entrance::effective(pool, DISCRET, ALICE)
            .await
            .expect("elsewhere"),
        None
    );
    assert!(
        entrance::set(pool, ALICE, Scope::Guild(SOIREE), Some(&chime))
            .await
            .expect("local")
    );
    assert_eq!(
        entrance::effective(pool, SOIREE, ALICE)
            .await
            .expect("override"),
        Some(Entrance::Builtin("chime"))
    );
    let described = entrance::describe(pool, ALICE, Scope::Global)
        .await
        .expect("describe")
        .expect("global");
    assert_eq!(
        (described.name.as_str(), described.guild_id),
        ("Gong", Some(SOIREE))
    );
    sqlx::query("DELETE FROM guild_sounds WHERE id = 700")
        .execute(pool)
        .await
        .expect("delete sound");
    assert!(entrance::describe(pool, ALICE, Scope::Global)
        .await
        .expect("gone")
        .is_none());
    assert!(
        !entrance::set(pool, CAROL, Scope::Guild(SOIREE), Some(&chime))
            .await
            .expect("not a member")
    );
    let mut tx = super::begin_immediate(pool).await.expect("tx");
    full_profile::erase(&mut tx, ALICE).await.expect("erase");
    tx.commit().await.expect("commit");
    assert!(entrance::describe(pool, ALICE, Scope::Global)
        .await
        .expect("erased")
        .is_none());
    let erased = users::cosmetics_of(pool, ALICE).await.expect("erased");
    assert!(erased.avatar_decoration.is_none() && erased.tag.is_none());
    db.pool.close().await;
    remove_scratch(&directory).await;
}
