use super::sessions::{self, NewSession, RefreshOutcome, Rotation};
use super::{discovery, lockouts, security_log};
use crate::Db;
use rcord_proto::discovery::{DiscoverCategory, GuildDiscovery};
use rcord_proto::hardening::{SecurityLogOutcome, LOGIN_LOCK_THRESHOLD};
use rcord_proto::ids::{GuildId, SessionId, UserId};
use sqlx::SqlitePool;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const ARENA: GuildId = GuildId::from_u64(100);
const QUIET: GuildId = GuildId::from_u64(101);
const FAR: i64 = 4_000_000_000;

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (101, 'Calme', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 1);";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

async fn open(pool: &SqlitePool, id: u64, token: &str, refresh: &str, created_at: i64) {
    sessions::insert(
        pool,
        &NewSession {
            id: SessionId::from_u64(id),
            token,
            user_id: ALICE,
            user_agent: None,
            ip_addr: None,
            created_at,
            expires_at: FAR,
            access_expires_at: Some(FAR),
        },
    )
    .await
    .expect("session");
    sessions::insert_refresh(
        pool,
        refresh,
        SessionId::from_u64(id),
        ALICE,
        created_at,
        FAR,
    )
    .await
    .expect("refresh token");
}

#[tokio::test]
async fn migration_0033_defaults_keep_guilds_private_and_sessions_without_sudo() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 70);
    let settings = discovery::settings(pool, ARENA)
        .await
        .expect("settings")
        .expect("guild");
    assert_eq!(settings, GuildDiscovery::default());
    open(pool, 10, "access-a", "refresh-a", 1_000).await;
    let session = sessions::authenticate(pool, "access-a")
        .await
        .expect("query")
        .expect("session");
    assert_eq!(session.sudo_until, None);
    assert!(
        sqlx::query("UPDATE guilds SET discover_category = 'casino' WHERE id = 100")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE guilds SET discover_topic = 'casino' WHERE id = 100")
            .execute(pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn rotation_replaces_both_tokens_and_a_replay_revokes_the_family() {
    let db = seeded().await;
    let pool = &db.pool;
    open(pool, 10, "access-a", "refresh-a", 1_000).await;
    let rotation = Rotation {
        presented: "refresh-a",
        access_token: "access-b",
        refresh_token: "refresh-b",
        now: 2_000,
        access_expires_at: FAR,
        refresh_expires_at: FAR,
    };
    assert_eq!(
        sessions::rotate(pool, &rotation).await.expect("rotate"),
        RefreshOutcome::Rotated {
            session_id: SessionId::from_u64(10),
            user_id: ALICE
        }
    );
    assert_eq!(
        sessions::user_id_for_token(pool, "access-a")
            .await
            .expect("old"),
        None
    );
    assert_eq!(
        sessions::user_id_for_token(pool, "access-b")
            .await
            .expect("new"),
        Some(ALICE)
    );
    let replay = Rotation {
        presented: "refresh-a",
        access_token: "access-c",
        refresh_token: "refresh-c",
        ..rotation
    };
    assert_eq!(
        sessions::rotate(pool, &replay).await.expect("replay"),
        RefreshOutcome::Replayed {
            session_id: SessionId::from_u64(10),
            user_id: ALICE,
            revoked: true
        }
    );
    assert_eq!(
        sessions::user_id_for_token(pool, "access-b")
            .await
            .expect("family"),
        None
    );
    let after = Rotation {
        presented: "refresh-b",
        access_token: "access-d",
        refresh_token: "refresh-d",
        ..rotation
    };
    assert!(matches!(
        sessions::rotate(pool, &after).await.expect("consumed"),
        RefreshOutcome::Replayed { revoked: false, .. }
    ));
    let unknown = Rotation {
        presented: "jamais-vu",
        ..rotation
    };
    assert_eq!(
        sessions::rotate(pool, &unknown).await.expect("unknown"),
        RefreshOutcome::Refused
    );
}

#[tokio::test]
async fn access_tokens_expire_alone_and_the_oldest_sessions_go_beyond_the_cap() {
    let db = seeded().await;
    let pool = &db.pool;
    sessions::insert(
        pool,
        &NewSession {
            id: SessionId::from_u64(1),
            token: "expired-access",
            user_id: ALICE,
            user_agent: None,
            ip_addr: None,
            created_at: 1,
            expires_at: FAR,
            access_expires_at: Some(2),
        },
    )
    .await
    .expect("session");
    assert_eq!(
        sessions::user_id_for_token(pool, "expired-access")
            .await
            .expect("expired"),
        None
    );
    assert_eq!(
        sessions::active(pool, ALICE).await.expect("active").len(),
        1
    );
    for index in 0..4u64 {
        open(
            pool,
            20 + index,
            &format!("access-{index}"),
            &format!("refresh-{index}"),
            100 + index as i64,
        )
        .await;
    }
    assert_eq!(
        sessions::enforce_cap(pool, ALICE, 3, 1_000)
            .await
            .expect("cap")
            .len(),
        2
    );
    let kept: Vec<u64> = sessions::active(pool, ALICE)
        .await
        .expect("active")
        .into_iter()
        .map(|session| session.id.as_u64())
        .collect();
    assert_eq!(kept.len(), 3);
    assert!(!kept.contains(&1) && !kept.contains(&20));
    sessions::grant_sudo(pool, SessionId::from_u64(23), 5_000)
        .await
        .expect("sudo");
    assert_eq!(
        sessions::sudo_until(pool, SessionId::from_u64(23))
            .await
            .expect("sudo"),
        Some(5_000)
    );
    assert_eq!(
        sessions::revoke_others_than(pool, ALICE, SessionId::from_u64(23))
            .await
            .expect("others"),
        2
    );
}

#[tokio::test]
async fn lockouts_grow_only_from_the_fifth_failure_and_are_cleared_on_success() {
    let db = seeded().await;
    let pool = &db.pool;
    let mut last = lockouts::Lockout::default();
    for attempt in 1..=LOGIN_LOCK_THRESHOLD {
        last = lockouts::fail(pool, "login:alice", 1_000, 86_400)
            .await
            .expect("failure");
        assert_eq!(last.failures, attempt);
    }
    assert_eq!(last.retry_after(1_000), Some(30));
    assert_eq!(last.retry_after(1_031), None);
    let sixth = lockouts::fail(pool, "login:alice", 1_031, 86_400)
        .await
        .expect("sixth");
    assert_eq!(sixth.retry_after(1_031), Some(60));
    assert_eq!(
        lockouts::status(pool, "login:alice", 200_000, 86_400)
            .await
            .expect("forgotten"),
        lockouts::Lockout::default()
    );
    lockouts::clear(pool, "login:alice").await.expect("clear");
    assert_eq!(
        lockouts::status(pool, "login:alice", 1_032, 86_400)
            .await
            .expect("cleared")
            .failures,
        0
    );
}

#[tokio::test]
async fn the_security_log_is_bounded_and_newest_first() {
    let db = seeded().await;
    let pool = &db.pool;
    for index in 0..6i64 {
        security_log::record(
            pool,
            &security_log::NewEntry {
                created_at: 1_000 + index,
                user_id: (index % 2 == 0).then_some(BOB),
                ip_addr: Some("203.0.113.9"),
                user_agent: Some("agent\u{7}"),
                method: "GET",
                route: "/api/v1/admin/overview",
                status: if index % 2 == 0 { 403 } else { 200 },
                outcome: if index % 2 == 0 {
                    SecurityLogOutcome::Denied
                } else {
                    SecurityLogOutcome::Allowed
                },
                detail: None,
            },
        )
        .await
        .expect("entry");
    }
    let listed = security_log::recent(pool, 10).await.expect("recent");
    assert_eq!(listed.len(), 6);
    assert_eq!(listed[0].created_at, 1_005);
    assert_eq!(listed[1].outcome, SecurityLogOutcome::Denied);
    assert_eq!(listed[1].user_agent.as_deref(), Some("agent"));
    assert_eq!(security_log::trim(pool, 4).await.expect("trim"), 2);
    assert_eq!(security_log::purge(pool, 1_004).await.expect("purge"), 2);
    assert_eq!(security_log::recent(pool, 10).await.expect("left").len(), 2);
}

#[tokio::test]
async fn discovery_lists_opted_in_guilds_matching_category_and_search_only() {
    let db = seeded().await;
    let pool = &db.pool;
    discovery::save(
        pool,
        ARENA,
        &GuildDiscovery {
            is_discoverable: true,
            category: Some(DiscoverCategory::Gaming),
            description: "Tournois 100% fun".into(),
            verified: false,
        },
    )
    .await
    .expect("listed");
    assert!(discovery::is_listed(pool, ARENA).await.expect("arena"));
    assert!(!discovery::is_listed(pool, QUIET).await.expect("quiet"));
    let all = discovery::listed(pool, BOB, None, None, 48)
        .await
        .expect("all");
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].member_count, 1);
    assert!(!all[0].joined);
    assert!(
        discovery::listed(pool, ALICE, None, None, 48)
            .await
            .expect("owner")[0]
            .joined
    );
    assert!(
        discovery::listed(pool, BOB, Some(DiscoverCategory::Music), None, 48)
            .await
            .expect("music")
            .is_empty()
    );
    assert_eq!(
        discovery::listed(pool, BOB, None, Some("100%"), 48)
            .await
            .expect("escaped")
            .len(),
        1
    );
    assert!(discovery::listed(pool, BOB, None, Some("_"), 48)
        .await
        .expect("underscore")
        .is_empty());
    sqlx::query("INSERT INTO guild_bans (guild_id, user_id) VALUES (100, 2)")
        .execute(pool)
        .await
        .expect("ban");
    assert!(discovery::listed(pool, BOB, None, None, 48)
        .await
        .expect("banned")
        .is_empty());
}
