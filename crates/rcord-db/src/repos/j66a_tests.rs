use super::j61a_tests::{opened, scratch, up_to};
use super::oauth::{self, Agreed, Agreement, CodeExchange, Exchanged, Issued, Renewal, Saved};
use super::{safety, sessions, users};
use crate::Db;
use rcord_proto::ids::{ApplicationId, SessionId, Snowflake, UserId};
use rcord_proto::oauth::{
    OauthScopes, OAUTH_ACCESS_TTL_SECS, OAUTH_CODE_TTL_SECS, OAUTH_GRANTS_MAX,
    OAUTH_LOGINS_PER_GRANT, OAUTH_REFRESH_TTL_SECS,
};
use sqlx::SqlitePool;

const ALICE: UserId = UserId::from_u64(1);
const SESSION: SessionId = SessionId::from_u64(500);
const APP: ApplicationId = ApplicationId::from_u64(30);
const OTHER_APP: ApplicationId = ApplicationId::from_u64(31);
const NOW: i64 = 1_800_000_000;
const BACK: &str = "https://site.example/cb";

const ROWS: &str = "
    INSERT INTO users (id, username, username_canonical, password_hash, email, email_verified_at)
        VALUES (1, 'alice', 'alice', 'h', 'alice@example.org', 1), (2, 'dev', 'dev', 'h', NULL, NULL);
    INSERT INTO users (id, username, username_canonical, password_hash, is_bot)
        VALUES (3, 'robot', 'robot', '!', 1), (4, 'autre', 'autre', '!', 1);
    INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at)
        VALUES (30, 2, 'Site', '', 3, 'a', 0, 1), (31, 2, 'Autre', '', 4, 'b', 0, 1);
    INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at) VALUES (500, 1, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, 1, 4000000000);
    UPDATE applications SET oauth_redirect_uris_json = '[\"https://site.example/cb\"]';";

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn count(pool: &SqlitePool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .expect(table)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    run(&db.pool, ROWS).await;
    db
}

fn all() -> OauthScopes {
    OauthScopes::PERSONAL
}

async fn agreed(pool: &SqlitePool, app: ApplicationId, code: &str, now: i64) -> Agreed {
    let agreement = Agreement {
        user_id: ALICE,
        session_id: SESSION,
        application_id: app,
        scopes: all(),
        redirect_uri: BACK,
        code_challenge: Some("defi"),
        code_hash: code,
        now,
    };
    oauth::agree(pool, &agreement).await.expect("agreement")
}

async fn traded(pool: &SqlitePool, app: ApplicationId, code: &str, now: i64) -> Exchanged {
    let [family, access, refresh] = ["f", "a", "r"].map(|kind| format!("{kind}-{code}"));
    let exchange = CodeExchange {
        application_id: app,
        code_hash: code,
        redirect_uri: BACK,
        code_challenge: Some("defi"),
        issued: Issued {
            family_hash: &family,
            access_hash: &access,
            refresh_hash: &refresh,
        },
        now,
    };
    oauth::exchange(pool, &exchange).await.expect("exchange")
}

async fn renewed(
    pool: &SqlitePool,
    code: &str,
    presented: &str,
    next: &str,
    now: i64,
) -> Exchanged {
    let [family, access] = [format!("f-{code}"), format!("a-{next}")];
    let renewal = Renewal {
        application_id: APP,
        family_hash: &family,
        presented_hash: presented,
        scopes: None,
        access_hash: &access,
        refresh_hash: next,
        now,
    };
    oauth::renew(pool, &renewal).await.expect("renewal")
}

async fn given(pool: &SqlitePool) {
    assert_eq!(agreed(pool, APP, "un", NOW).await, Agreed::Given(all()));
    assert!(matches!(
        traded(pool, APP, "un", NOW).await,
        Exchanged::Issued { user_id: ALICE, .. }
    ));
    assert_eq!(agreed(pool, APP, "deux", NOW).await, Agreed::Given(all()));
}

async fn scopes_read(pool: &SqlitePool, access: &str) -> Option<String> {
    oauth::access(pool, access, NOW + 1)
        .await
        .expect("access")
        .map(|access| access.scopes.text())
}

#[tokio::test]
async fn the_migration_reaches_an_old_file_and_every_cut_takes_the_accesses_in_its_own_write() {
    let folder = scratch("j66a-coupures");
    let file = folder.join("rcord.db");
    let pool = opened(&file).await;
    up_to(85).run(&pool).await.expect("0085");
    pool.close().await;
    let db = Db::connect(&format!("sqlite:{}", file.display()))
        .await
        .expect("migrated");
    assert_eq!(crate::pool::latest_migration(), 88);
    run(&db.pool, ROWS).await;
    for (event, undo) in [
        (
            "UPDATE users SET password_hash = 'autre' WHERE id = 1",
            "SELECT 1",
        ),
        (
            "UPDATE users SET is_disabled = 1 WHERE id = 1",
            "UPDATE users SET is_disabled = 0 WHERE id = 1",
        ),
        (
            "UPDATE users SET deleted_at = 5 WHERE id = 1",
            "UPDATE users SET deleted_at = NULL WHERE id = 1",
        ),
        (
            "UPDATE users SET is_disabled = 1 WHERE id = 2",
            "UPDATE users SET is_disabled = 0 WHERE id = 2",
        ),
        (
            "UPDATE users SET deleted_at = 5 WHERE id = 2",
            "UPDATE users SET deleted_at = NULL WHERE id = 2",
        ),
        (
            "UPDATE users SET is_disabled = 1 WHERE id = 3",
            "UPDATE users SET is_disabled = 0 WHERE id = 3",
        ),
        ("DELETE FROM oauth_grants", "SELECT 1"),
        ("DELETE FROM applications WHERE id = 30", "SELECT 1"),
    ] {
        given(&db.pool).await;
        run(
            &db.pool,
            "UPDATE users SET password_hash = password_hash, bio = 'x' WHERE id IN (1, 2)",
        )
        .await;
        assert!(scopes_read(&db.pool, "a-un").await.is_some(), "{event}");
        run(&db.pool, event).await;
        for table in ["oauth_grants", "oauth_codes", "oauth_logins"] {
            assert_eq!(count(&db.pool, table).await, 0, "{event}: {table}");
        }
        assert_eq!(scopes_read(&db.pool, "a-un").await, None, "{event}");
        assert_eq!(
            traded(&db.pool, APP, "deux", NOW).await,
            Exchanged::Refused,
            "{event}"
        );
        assert_eq!(
            renewed(&db.pool, "un", "r-un", "suite", NOW).await,
            Exchanged::Refused,
            "{event}"
        );
        run(&db.pool, undo).await;
    }
    db.pool.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test]
async fn an_answer_sent_from_a_closed_session_or_to_a_closed_client_gives_nothing() {
    let db = seeded().await;
    let kept = users::replace_password(&db.pool, ALICE, "nouveau", None)
        .await
        .expect("password");
    assert_eq!(kept, Some(1));
    assert_eq!(agreed(&db.pool, APP, "un", NOW).await, Agreed::SignedOut);
    run(&db.pool, "UPDATE sessions SET revoked = 0").await;
    run(&db.pool, "UPDATE users SET is_disabled = 1 WHERE id = 2").await;
    assert_eq!(
        agreed(&db.pool, APP, "un", NOW).await,
        Agreed::UnknownClient
    );
    assert_eq!(count(&db.pool, "oauth_grants").await, 0);
}

#[tokio::test]
async fn a_password_change_still_under_way_never_undoes_a_reset() {
    let db = seeded().await;
    sqlx::query("UPDATE sessions SET token_hash = ?")
        .bind(sessions::token_hash("jeton"))
        .execute(&db.pool)
        .await
        .expect("session");
    for (hash, kept, ended) in [
        ("choisi", Some("jeton"), Some(0)),
        ("inconnu", Some("autre"), None),
        ("refait", None, Some(1)),
        ("en retard", Some("jeton"), None),
    ] {
        let replaced = users::replace_password(&db.pool, ALICE, hash, kept)
            .await
            .expect("password");
        assert_eq!(replaced, ended, "{hash}");
    }
    let held = users::password_hash(&db.pool, ALICE).await.expect("hash");
    assert_eq!(held.as_deref(), Some("refait"));
}

#[tokio::test]
async fn an_account_that_becomes_protected_loses_the_accesses_that_held_these_rights() {
    let db = seeded().await;
    given(&db.pool).await;
    assert_eq!(
        scopes_read(&db.pool, "a-un").await.as_deref(),
        Some("identify email guilds guilds.members.read")
    );
    safety::set_protected(&db.pool, ALICE, true)
        .await
        .expect("protected");
    assert_eq!(scopes_read(&db.pool, "a-un").await, None);
    assert_eq!(
        traded(&db.pool, APP, "deux", NOW).await,
        Exchanged::Refused,
        "the pending code falls with the agreement"
    );
    let Agreed::Given(scopes) = agreed(&db.pool, APP, "trois", NOW).await else {
        panic!("a protected account signs in");
    };
    assert_eq!(scopes.text(), "identify");
    for (protected, moment) in [(false, "open again"), (true, "protected again")] {
        safety::set_protected(&db.pool, ALICE, protected)
            .await
            .expect(moment);
        assert_eq!(
            count(&db.pool, "oauth_grants").await,
            1,
            "{moment}: an access without these rights stays"
        );
    }
    let Exchanged::Issued { scopes, .. } = traded(&db.pool, APP, "trois", NOW).await else {
        panic!("the code still signs in");
    };
    assert_eq!(scopes.text(), "identify");
}

#[tokio::test]
async fn a_protection_written_by_another_path_still_takes_both_rights_away() {
    for write in [
        "INSERT INTO account_safety (user_id, protected) VALUES (1, 1)",
        "UPDATE account_safety SET protected = 1 WHERE user_id = 1",
    ] {
        let db = seeded().await;
        if write.starts_with("UPDATE") {
            run(
                &db.pool,
                "INSERT INTO account_safety (user_id, protected) VALUES (1, 0)",
            )
            .await;
        }
        given(&db.pool).await;
        run(&db.pool, write).await;
        assert_eq!(
            scopes_read(&db.pool, "a-un").await.as_deref(),
            Some("identify"),
            "{write}"
        );
        let Exchanged::Issued { scopes, .. } = traded(&db.pool, APP, "deux", NOW).await else {
            panic!("the pending code still signs in: {write}");
        };
        assert_eq!(scopes.text(), "identify", "{write}");
        run(&db.pool, "UPDATE account_safety SET protected = 0").await;
        assert_eq!(
            scopes_read(&db.pool, "a-un").await.as_deref(),
            Some("identify"),
            "the rights never come back alone: {write}"
        );
    }
}

#[tokio::test]
async fn the_last_answer_replaces_the_rights_and_an_address_that_is_no_longer_proven_is_silent() {
    let db = seeded().await;
    given(&db.pool).await;
    run(
        &db.pool,
        "UPDATE users SET email_verified_at = NULL WHERE id = 1",
    )
    .await;
    assert_eq!(
        scopes_read(&db.pool, "a-un").await.as_deref(),
        Some("identify guilds guilds.members.read")
    );
    let refusing = Agreement {
        user_id: ALICE,
        session_id: SESSION,
        application_id: APP,
        scopes: OauthScopes::parse("identify").expect("scope"),
        redirect_uri: BACK,
        code_challenge: None,
        code_hash: "trois",
        now: NOW,
    };
    oauth::agree(&db.pool, &refusing).await.expect("agreement");
    assert_eq!(
        scopes_read(&db.pool, "a-un").await.as_deref(),
        Some("identify")
    );
}

#[tokio::test]
async fn a_code_or_a_refresh_token_used_twice_ends_the_whole_login() {
    let db = seeded().await;
    given(&db.pool).await;
    assert_eq!(
        traded(&db.pool, OTHER_APP, "deux", NOW).await,
        Exchanged::Refused
    );
    assert_eq!(
        count(&db.pool, "oauth_codes").await,
        1,
        "kept for its client"
    );
    assert_eq!(
        traded(&db.pool, APP, "un", NOW).await,
        Exchanged::Replayed(ALICE)
    );
    assert_eq!(scopes_read(&db.pool, "a-un").await, None);
    assert!(matches!(
        traded(&db.pool, APP, "deux", NOW + OAUTH_CODE_TTL_SECS - 1).await,
        Exchanged::Issued { .. }
    ));
    assert!(matches!(
        renewed(&db.pool, "deux", "r-deux", "r2", NOW + 5).await,
        Exchanged::Issued { .. }
    ));
    assert_eq!(
        scopes_read(&db.pool, "a-deux").await,
        None,
        "strict rotation"
    );
    assert!(scopes_read(&db.pool, "a-r2").await.is_some());
    assert_eq!(
        renewed(&db.pool, "deux", "r-deux", "r3", NOW + 6).await,
        Exchanged::Replayed(ALICE)
    );
    assert_eq!(scopes_read(&db.pool, "a-r2").await, None);
    assert_eq!(
        count(&db.pool, "oauth_grants").await,
        0,
        "nothing left to use"
    );
}

#[tokio::test]
async fn expired_rows_leave_and_one_site_never_pushes_another_out() {
    let db = seeded().await;
    given(&db.pool).await;
    assert_eq!(
        traded(&db.pool, APP, "deux", NOW + OAUTH_CODE_TTL_SECS).await,
        Exchanged::Refused
    );
    assert!(oauth::access(&db.pool, "a-un", NOW + OAUTH_ACCESS_TTL_SECS)
        .await
        .expect("access")
        .is_none());
    agreed(&db.pool, OTHER_APP, "autre", NOW).await;
    traded(&db.pool, OTHER_APP, "autre", NOW).await;
    for turn in 0..=OAUTH_LOGINS_PER_GRANT {
        let code = format!("tour-{turn}");
        agreed(&db.pool, APP, &code, NOW + turn).await;
        traded(&db.pool, APP, &code, NOW + turn).await;
    }
    assert_eq!(
        count(&db.pool, "oauth_logins").await,
        OAUTH_LOGINS_PER_GRANT + 1
    );
    assert_eq!(
        scopes_read(&db.pool, "a-un").await,
        None,
        "the oldest of the same site"
    );
    assert!(scopes_read(&db.pool, "a-autre").await.is_some());
    assert!(scopes_read(&db.pool, "a-tour-1").await.is_some());
    assert_eq!(
        oauth::authorized(&db.pool, ALICE, NOW)
            .await
            .expect("list")
            .len(),
        2
    );
    let later = NOW + OAUTH_REFRESH_TTL_SECS + OAUTH_LOGINS_PER_GRANT;
    assert!(oauth::authorized(&db.pool, ALICE, later)
        .await
        .expect("list")
        .is_empty());
    assert_eq!(oauth::purge(&db.pool, later).await.expect("purge"), 2);
    for table in ["oauth_grants", "oauth_codes", "oauth_logins"] {
        assert_eq!(count(&db.pool, table).await, 0, "{table}");
    }
}

#[tokio::test]
async fn the_number_of_sites_is_bounded_and_a_known_site_still_signs_in() {
    let db = seeded().await;
    given(&db.pool).await;
    for index in 0..OAUTH_GRANTS_MAX - 1 {
        let (bot, app) = (1_000 + index, 2_000 + index);
        run(
            &db.pool,
            &format!(
                "INSERT INTO users (id, username, username_canonical, password_hash, is_bot)
                     VALUES ({bot}, 'r{bot}', 'r{bot}', '!', 1);
                 INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at)
                     VALUES ({app}, 2, 'n{app}', '', {bot}, 't{app}', 0, 1);
                 INSERT INTO oauth_grants (user_id, application_id, scopes, created_at, updated_at)
                     VALUES (1, {app}, 1, 1, 1);"
            ),
        )
        .await;
    }
    assert_eq!(
        agreed(&db.pool, OTHER_APP, "plein", NOW).await,
        Agreed::Full
    );
    assert_eq!(
        agreed(&db.pool, APP, "connu", NOW).await,
        Agreed::Given(all())
    );
    assert_eq!(count(&db.pool, "oauth_grants").await, OAUTH_GRANTS_MAX);
}

#[tokio::test]
async fn two_tabs_never_overwrite_each_other_and_a_public_client_keeps_no_secret() {
    let db = seeded().await;
    let uris = vec![BACK.to_string()];
    let save = |public, version| oauth::save_settings(&db.pool, APP, &uris, public, version);
    let secret = |hash, version| oauth::replace_secret(&db.pool, APP, hash, version);
    assert_eq!(secret("s1", 0).await.expect("secret"), Saved::Done);
    assert_eq!(secret("s2", 0).await.expect("secret"), Saved::ReadAgain);
    assert_eq!(save(false, 0).await.expect("save"), Saved::ReadAgain);
    assert_eq!(save(true, 1).await.expect("save"), Saved::Done);
    let client = oauth::client(&db.pool, APP)
        .await
        .expect("client")
        .expect("client");
    assert_eq!(
        (client.secret_hash, client.public_client, client.version),
        (None, true, 2)
    );
    assert_eq!(secret("s3", 2).await.expect("secret"), Saved::PublicClient);
    let missing = ApplicationId::from_u64(99);
    assert_eq!(
        oauth::save_settings(&db.pool, missing, &uris, true, 0)
            .await
            .expect("save"),
        Saved::Unknown
    );
}

#[tokio::test]
async fn a_restored_file_forgets_every_access_even_from_an_older_server() {
    let folder = scratch("j66a-restauration");
    let file = folder.join("rcord.db");
    let pool = opened(&file).await;
    up_to(85).run(&pool).await.expect("0085");
    pool.close().await;
    assert_eq!(oauth::forget_all_in(&file).await.expect("older file"), 0);
    let db = Db::connect(&format!("sqlite:{}", file.display()))
        .await
        .expect("database");
    run(&db.pool, ROWS).await;
    given(&db.pool).await;
    let exported = oauth::exported(&db.pool, ALICE).await.expect("export");
    assert_eq!(exported.len(), 1);
    assert_eq!(
        (exported[0].name.as_str(), exported[0].created_at),
        ("Site", NOW)
    );
    db.pool.close().await;
    assert_eq!(oauth::forget_all_in(&file).await.expect("forgotten"), 1);
    let db = Db::connect(&format!("sqlite:{}", file.display()))
        .await
        .expect("database");
    for table in ["oauth_grants", "oauth_codes", "oauth_logins"] {
        assert_eq!(count(&db.pool, table).await, 0, "{table}");
    }
    assert!(oauth::client(&db.pool, Snowflake::from_u64(30))
        .await
        .expect("client")
        .is_some());
    db.pool.close().await;
    let _ = std::fs::remove_dir_all(&folder);
}
