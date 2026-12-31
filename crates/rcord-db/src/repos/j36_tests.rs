use super::full_profile::{
    self, ActivityAudience, ActivitySpan, DetailsChanges, DetailsView, ProfileBasics,
};
use super::{begin_immediate, friends, sessions};
use crate::Db;
use rcord_proto::full_profile::{
    ProfileBadge, ProfileTheme, LONG_TIME_MEMBER_SECS, RECENT_ACTIVITIES_MAX,
};
use rcord_proto::ids::{GuildId, SessionId, UserId};
use rcord_proto::presence::ActivityKind;
use rcord_proto::social::RelationshipKind;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const ARENA: GuildId = GuildId::from_u64(100);
const NOW: i64 = 1_900_000_000;

const SEED: &str = "INSERT INTO users (id, username, password_hash, created_at)
         VALUES (1, 'alice', 'hash-a', '2024-01-01 10:00:00');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 1, '2025-03-04 05:06:07');
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

fn span(name: &str, ended_at: i64, in_guilds: bool) -> ActivitySpan {
    ActivitySpan {
        kind: ActivityKind::Playing,
        name: name.into(),
        details: None,
        started_at: ended_at - 600,
        ended_at,
        in_guilds,
    }
}

fn everything(guild: Option<GuildId>) -> DetailsView {
    DetailsView {
        activities: ActivityAudience::Everything,
        guild,
        now: NOW,
        own: false,
        moderator: false,
        supporter: false,
    }
}

#[tokio::test]
async fn migration_0036_adds_profile_columns_and_tables() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 89);
    let basics = full_profile::basics(pool, ALICE)
        .await
        .expect("basics")
        .expect("alice");
    assert_eq!(basics.pronouns, None);
    assert_eq!(basics.theme, None);
    assert_eq!(basics.created_at, 1_704_103_200);
    assert!(full_profile::showcase_games(pool, ALICE)
        .await
        .expect("games")
        .is_empty());
    let refused = sqlx::query(
        "INSERT INTO user_connections
             (id, user_id, provider, external_id, name, profile_url, created_at, refreshed_at)
         VALUES (1, 1, 'github', '1', 'alice', 'http://github.com/alice', 1, 1)",
    )
    .execute(pool)
    .await;
    assert!(refused.is_err(), "the table itself refuses plain http");
    assert_eq!(
        full_profile::joined_at(pool, ARENA, ALICE)
            .await
            .expect("joined"),
        Some(1_741_064_767)
    );
    assert_eq!(
        full_profile::joined_at(pool, GuildId::from_u64(999), ALICE)
            .await
            .expect("other guild"),
        None
    );
}

#[tokio::test]
async fn profile_details_are_updated_and_read_back() {
    let db = seeded().await;
    let pool = &db.pool;
    let games = vec!["Hades".to_string(), "Celeste".to_string()];
    assert!(full_profile::update(
        pool,
        ALICE,
        DetailsChanges {
            pronouns: Some(Some("elle")),
            theme: Some(Some(ProfileTheme {
                primary: 0x5865F2,
                accent: 0xEB459E,
            })),
            avatar_decoration: Some(Some("neon")),
            showcase_games: Some(&games),
            hide_activity_badges: None,
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("update"));
    let details = full_profile::details(pool, ALICE, everything(Some(ARENA)))
        .await
        .expect("details")
        .expect("alice");
    assert_eq!(details.pronouns.as_deref(), Some("elle"));
    assert_eq!(
        details.theme,
        Some(ProfileTheme {
            primary: 0x5865F2,
            accent: 0xEB459E
        })
    );
    assert_eq!(details.avatar_decoration.as_deref(), Some("neon"));
    assert_eq!(details.showcase_games, games);
    assert_eq!(details.guild_joined_at, Some(1_741_064_767));
    assert!(details.badges.contains(&ProfileBadge::LongTimeMember));
    assert!(full_profile::update(
        pool,
        ALICE,
        DetailsChanges {
            theme: Some(None),
            showcase_games: Some(&[]),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("partial update"));
    let after = full_profile::details(pool, ALICE, everything(None))
        .await
        .expect("details")
        .expect("alice");
    assert_eq!(after.theme, None);
    assert!(after.showcase_games.is_empty());
    assert_eq!(
        after.pronouns.as_deref(),
        Some("elle"),
        "untouched field kept"
    );
    assert_eq!(after.guild_joined_at, None);
    assert!(
        !full_profile::update(pool, UserId::from_u64(77), DetailsChanges::default())
            .await
            .expect("unknown user")
    );
}

#[tokio::test]
async fn badges_follow_the_account_kind_age_and_applications() {
    let basics = ProfileBasics {
        pronouns: None,
        theme: None,
        avatar_decoration: None,
        profile_effect: None,
        nameplate: None,
        created_at: NOW - LONG_TIME_MEMBER_SECS + 10,
        bot: false,
        system: false,
        official: false,
        instance_admin: false,
        founder: false,
        pioneer: false,
        hide_activity: false,
        badge_layout: rcord_proto::identity::BadgeLayout::default(),
    };
    assert!(full_profile::badges(&basics, false, false, false, NOW).is_empty());
    assert_eq!(
        full_profile::badges(&basics, true, false, false, NOW + 10),
        vec![ProfileBadge::ActiveDeveloper, ProfileBadge::LongTimeMember]
    );
    let bot = ProfileBasics {
        bot: true,
        created_at: 1,
        ..basics.clone()
    };
    assert_eq!(
        full_profile::badges(&bot, false, true, true, NOW),
        vec![ProfileBadge::Bot]
    );
    let official = ProfileBasics {
        official: true,
        ..bot.clone()
    };
    assert_eq!(
        full_profile::badges(&official, false, false, false, NOW),
        vec![ProfileBadge::Official, ProfileBadge::Bot]
    );
    let system = ProfileBasics {
        system: true,
        created_at: 1,
        ..basics
    };
    assert_eq!(
        full_profile::badges(&system, false, true, true, NOW),
        vec![ProfileBadge::System]
    );
    let db = seeded().await;
    let pool = &db.pool;
    assert!(!full_profile::develops(pool, BOB).await.expect("no app"));
    sqlx::raw_sql(
        "INSERT INTO users (id, username, password_hash, is_bot) VALUES (3, 'robot', '!', 1);
         INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
             VALUES (50, 2, 'Robot', 3, 'hash-robot', 1);",
    )
    .execute(pool)
    .await
    .expect("application");
    assert!(full_profile::develops(pool, BOB).await.expect("one app"));
}

#[tokio::test]
async fn activity_history_keeps_the_last_ten_and_filters_guild_viewers() {
    let db = seeded().await;
    let pool = &db.pool;
    let spans: Vec<ActivitySpan> = (0..12)
        .map(|index| span(&format!("Jeu {index}"), NOW + index, index % 2 == 0))
        .collect();
    assert_eq!(
        full_profile::record_activities(pool, ALICE, &spans)
            .await
            .expect("record"),
        12
    );
    let custom = ActivitySpan {
        kind: ActivityKind::Custom,
        ..span("ignoré", NOW + 50, true)
    };
    assert_eq!(
        full_profile::record_activities(pool, ALICE, &[custom])
            .await
            .expect("custom"),
        0
    );
    let all = full_profile::recent_activities(pool, ALICE, ActivityAudience::Everything)
        .await
        .expect("all");
    assert_eq!(all.len(), RECENT_ACTIVITIES_MAX);
    assert_eq!(all[0].name, "Jeu 11");
    assert_eq!(all[9].name, "Jeu 2");
    assert_eq!(all[0].ended_at - all[0].started_at, 600);
    let shared = full_profile::recent_activities(pool, ALICE, ActivityAudience::SharedInGuilds)
        .await
        .expect("shared");
    assert!(shared.iter().all(|entry| entry
        .name
        .trim_start_matches("Jeu ")
        .parse::<i64>()
        .expect("index")
        % 2
        == 0));
    assert_eq!(shared.len(), 5);
    assert!(
        full_profile::recent_activities(pool, ALICE, ActivityAudience::Nothing)
            .await
            .expect("nothing")
            .is_empty()
    );
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM user_activity_history WHERE user_id = 1")
            .fetch_one(pool)
            .await
            .expect("count");
    assert_eq!(count, RECENT_ACTIVITIES_MAX as i64);
}

#[tokio::test]
async fn a_reconnection_extends_the_same_activity_instead_of_repeating_it() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = ActivitySpan {
        started_at: NOW,
        ended_at: NOW + 100,
        ..span("Hades", NOW + 100, true)
    };
    let resumed = ActivitySpan {
        name: "hades".into(),
        started_at: NOW,
        ended_at: NOW + 400,
        ..span("hades", NOW + 400, true)
    };
    let later = ActivitySpan {
        started_at: NOW + 1_000,
        ended_at: NOW + 1_200,
        ..span("Hades", NOW + 1_200, true)
    };
    for entry in [first, resumed] {
        full_profile::record_activities(pool, ALICE, &[entry])
            .await
            .expect("record");
    }
    let merged = full_profile::recent_activities(pool, ALICE, ActivityAudience::Everything)
        .await
        .expect("merged");
    assert_eq!(
        merged.len(),
        1,
        "a resumed session does not repeat the game"
    );
    assert_eq!((merged[0].started_at, merged[0].ended_at), (NOW, NOW + 400));
    full_profile::record_activities(pool, ALICE, &[later])
        .await
        .expect("later");
    let apart = full_profile::recent_activities(pool, ALICE, ActivityAudience::Everything)
        .await
        .expect("apart");
    assert_eq!(
        apart.len(),
        2,
        "a later session of the same game is its own entry"
    );
    assert_eq!(apart[0].started_at, NOW + 1_000);
}

#[tokio::test]
async fn friend_nicknames_belong_to_the_friendship_and_vanish_with_it() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(!friends::set_nickname(pool, ALICE, BOB, Some("Bibou"))
        .await
        .expect("not friends"));
    friends::request(pool, ALICE, BOB).await.expect("request");
    friends::accept(pool, BOB, ALICE).await.expect("accept");
    assert_eq!(
        friends::kind(pool, ALICE, BOB).await.expect("kind"),
        Some(RelationshipKind::Friend)
    );
    assert!(friends::set_nickname(pool, ALICE, BOB, Some("Bibou"))
        .await
        .expect("nickname"));
    assert_eq!(
        friends::nickname(pool, ALICE, BOB).await.expect("mine"),
        Some("Bibou".into())
    );
    assert_eq!(
        friends::nickname(pool, BOB, ALICE).await.expect("theirs"),
        None,
        "a nickname is private to its owner"
    );
    assert_eq!(
        friends::nicknames(pool, ALICE).await.expect("list"),
        vec![(BOB, "Bibou".to_string())]
    );
    friends::block(pool, ALICE, BOB).await.expect("block");
    let (left,) = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT friend_nickname FROM relationships WHERE user_id = 1 AND target_id = 2",
    )
    .fetch_one(pool)
    .await
    .expect("row");
    assert_eq!(left, None, "blocking forgets the nickname");
}

#[tokio::test]
async fn refresh_tokens_report_their_owner_and_profiles_are_erased() {
    let db = seeded().await;
    let pool = &db.pool;
    sessions::insert(
        pool,
        &sessions::NewSession {
            id: SessionId::from_u64(300),
            token: "access-a",
            user_id: ALICE,
            user_agent: None,
            ip_addr: None,
            created_at: NOW,
            expires_at: NOW + 3_600,
            access_expires_at: Some(NOW + 60),
        },
    )
    .await
    .expect("session");
    sessions::insert_refresh(
        pool,
        "refresh-a",
        SessionId::from_u64(300),
        ALICE,
        NOW,
        NOW + 3_600,
    )
    .await
    .expect("refresh");
    assert_eq!(
        sessions::refresh_owner(pool, "refresh-a")
            .await
            .expect("owner"),
        Some(ALICE)
    );
    assert_eq!(
        sessions::refresh_owner(pool, "unknown")
            .await
            .expect("unknown"),
        None
    );
    let games = vec!["Hades".to_string()];
    full_profile::update(
        pool,
        ALICE,
        DetailsChanges {
            pronouns: Some(Some("elle")),
            showcase_games: Some(&games),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("update");
    full_profile::record_activities(pool, ALICE, &[span("Hades", NOW, true)])
        .await
        .expect("history");
    let mut tx = begin_immediate(pool).await.expect("transaction");
    full_profile::erase(&mut tx, ALICE).await.expect("erase");
    tx.commit().await.expect("commit");
    let erased = full_profile::details(pool, ALICE, everything(None))
        .await
        .expect("details")
        .expect("alice");
    assert_eq!(erased.pronouns, None);
    assert!(erased.showcase_games.is_empty());
    assert!(erased.recent_activities.is_empty());
}
