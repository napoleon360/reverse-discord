use super::marketplace::{
    self as repo, CatalogFilter, Decision, NewMod, NewVersion, Publication, Quotas,
};
use crate::Db;
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::marketplace::{CatalogSort, ModClass, ModStatus, RevocationCursor};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const NOW: i64 = 1_900_000_000;
const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const SHA_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0068: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO marketplace_mods (id, slug, manifest_id, author_id, name, summary, description, class,
         latest_version_id, latest_version, status, verified, created_at, updated_at)
     VALUES (10, 'rcord.theme', 'rcord.theme', 1, 'Brume', 'Un thème', '', 'theme', 11, '1.0.0', 'approved', 1, 5, 5);
     INSERT INTO marketplace_mod_versions (id, mod_id, version, manifest, permissions, sha256, size,
         storage_path, release_notes, status, created_at)
     VALUES (11, 10, '1.0.0', '{}', '[]', 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 10,
         '10-11_rcordmod', '', 'approved', 5);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-j59hsc-{name}-{}-{stamp}",
        std::process::id()
    ));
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

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
         INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');",
    )
    .execute(&db.pool)
    .await
    .expect("rows");
    db
}

fn quotas() -> Quotas {
    Quotas {
        mods_per_user: 20,
        publish_per_day: 50,
        day_start: NOW - 86_400,
    }
}

fn version<'a>(
    id: u64,
    number: &'a str,
    sha256: &'a str,
    storage_path: &'a str,
    approved: bool,
) -> NewVersion<'a> {
    NewVersion {
        id: Snowflake::from_u64(id),
        version: number,
        name: "Brume",
        description: "",
        summary: "",
        sounds: "[]",
        manifest: "{}",
        permissions: &[],
        sha256,
        size: 10,
        storage_path,
        release_notes: "",
        approved,
        created_at: NOW,
    }
}

async fn published(
    pool: &SqlitePool,
    mod_id: u64,
    manifest_id: &str,
    storage_path: &str,
    approved: bool,
) {
    let created = NewMod {
        id: Snowflake::from_u64(mod_id),
        manifest_id,
        author_id: ALICE,
        name: "Brume",
        summary: "Un thème",
        description: "",
        class: ModClass::Theme,
    };
    let sha = if approved { SHA_A } else { SHA_B };
    assert_eq!(
        repo::publish(
            pool,
            &created,
            &version(mod_id + 1, "1.0.0", sha, storage_path, approved),
            quotas()
        )
        .await
        .expect("publish"),
        Publication::Created
    );
}

fn everything() -> CatalogFilter {
    CatalogFilter {
        search: None,
        class: None,
        verified_only: false,
        sort: CatalogSort::Recent,
        allow_plugins: true,
        offset: 0,
        limit: 48,
    }
}

#[tokio::test]
async fn migration_0069_adds_the_withdrawal_mark_and_keeps_published_mods() {
    let directory = scratch("migration-0069");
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
                .filter(|migration| migration.version <= 68)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0068");
    sqlx::raw_sql(ROWS_AT_0068)
        .execute(&old_pool)
        .await
        .expect("rows at 0068");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0069 on a 0068 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 69);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        69
    );
    let kept = repo::get(pool, Snowflake::from_u64(10))
        .await
        .expect("read")
        .expect("kept mod");
    assert!(!kept.summary.withdrawn);
    assert!(kept.summary.verified);
    assert_eq!(kept.summary.status, ModStatus::Approved);
    assert_eq!(
        repo::catalog(pool, &everything()).await.expect("catalog").1,
        1
    );
    assert!(
        sqlx::query("UPDATE marketplace_mods SET withdrawn_at = -1 WHERE id = 10")
            .execute(pool)
            .await
            .is_err()
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_author_withdrawal_keeps_a_once_public_mod_revocable_and_erases_a_never_public_one() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 100, "rcord.public", "100-101_rcordmod", true).await;
    published(pool, 200, "rcord.pending", "200-201_rcordmod", false).await;
    let public = Snowflake::from_u64(100);
    let pending = Snowflake::from_u64(200);
    repo::rate(pool, public, BOB, 4, "Joli", NOW)
        .await
        .expect("rating");
    assert_eq!(
        repo::delete_by_author(pool, public, BOB, NOW)
            .await
            .expect("foreign"),
        None
    );
    let paths = repo::delete_by_author(pool, public, ALICE, NOW + 1)
        .await
        .expect("withdraw")
        .expect("owned");
    assert_eq!(paths, ["100-101_rcordmod"]);
    let tombstone = repo::get(pool, public)
        .await
        .expect("read")
        .expect("a once public mod stays");
    assert!(tombstone.summary.withdrawn);
    assert!(!tombstone.summary.featured);
    assert_eq!(tombstone.summary.rating_count, 0);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM marketplace_mod_ratings").await,
        0,
        "a review left on a withdrawn mod is erased, its author could no longer remove it"
    );
    assert_eq!(
        repo::catalog(pool, &everything()).await.expect("catalog").1,
        0
    );
    assert!(repo::mine(pool, ALICE)
        .await
        .expect("mine")
        .iter()
        .all(|record| record.summary.id != public));
    assert!(repo::published(pool)
        .await
        .expect("administration")
        .iter()
        .any(|record| record.summary.id == public && record.summary.withdrawn));
    assert_eq!(
        repo::servable_storage_paths(pool).await.expect("servable"),
        ["200-201_rcordmod"]
    );
    assert_eq!(
        repo::delete_by_author(pool, public, ALICE, NOW + 2)
            .await
            .expect("twice"),
        None
    );
    assert_eq!(
        repo::add_version(
            pool,
            public,
            ALICE,
            ModClass::Theme,
            &version(103, "2.0.0", SHA_C, "100-103_rcordmod", true),
            quotas()
        )
        .await
        .expect("new version"),
        Publication::Withdrawn
    );
    assert_eq!(
        repo::delete_by_author(pool, pending, ALICE, NOW + 3)
            .await
            .expect("erase")
            .expect("owned"),
        ["200-201_rcordmod"]
    );
    assert!(repo::get(pool, pending).await.expect("read").is_none());
    let revocation = repo::revoke(pool, public, BOB, "Hameçonnage", NOW + 4)
        .await
        .expect("revoke")
        .expect("the tombstone is still revocable");
    assert!(revocation.public && revocation.fresh);
    assert_eq!(revocation.sha256, [SHA_A]);
    assert_eq!(
        repo::revocations_of(pool, BOB, &[public, pending])
            .await
            .expect("targeted")
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        [public]
    );
}

#[tokio::test]
async fn a_withdrawn_public_mod_keeps_its_slot_in_the_author_quota_and_a_never_public_one_frees_it()
{
    let db = seeded().await;
    let pool = &db.pool;
    let tight = Quotas {
        mods_per_user: 2,
        ..quotas()
    };
    published(pool, 100, "rcord.public", "100-101_rcordmod", true).await;
    published(pool, 200, "rcord.pending", "200-201_rcordmod", false).await;
    let next = |mod_id: u64, manifest_id: &'static str| NewMod {
        id: Snowflake::from_u64(mod_id),
        manifest_id,
        author_id: ALICE,
        name: "Brume",
        summary: "Un thème",
        description: "",
        class: ModClass::Theme,
    };
    assert_eq!(
        repo::publish(
            pool,
            &next(300, "rcord.third"),
            &version(301, "1.0.0", SHA_C, "300-301_rcordmod", true),
            tight
        )
        .await
        .expect("over quota"),
        Publication::ModQuota
    );
    repo::delete_by_author(pool, Snowflake::from_u64(200), ALICE, NOW + 1)
        .await
        .expect("erase")
        .expect("owned");
    assert_eq!(
        repo::publish(
            pool,
            &next(300, "rcord.third"),
            &version(301, "1.0.0", SHA_C, "300-301_rcordmod", true),
            tight
        )
        .await
        .expect("slot freed"),
        Publication::Created
    );
    repo::delete_by_author(pool, Snowflake::from_u64(100), ALICE, NOW + 2)
        .await
        .expect("withdraw")
        .expect("owned");
    assert_eq!(
        repo::publish(
            pool,
            &next(400, "rcord.fourth"),
            &version(401, "1.0.0", SHA_B, "400-401_rcordmod", true),
            tight
        )
        .await
        .expect("tombstone counted"),
        Publication::ModQuota
    );
}

#[tokio::test]
async fn an_erased_author_leaves_public_mods_revocable_without_the_reviews_left_on_them() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 100, "rcord.public", "100-101_rcordmod", true).await;
    published(pool, 200, "rcord.pending", "200-201_rcordmod", false).await;
    let public = Snowflake::from_u64(100);
    repo::rate(pool, public, BOB, 2, "Bof", NOW)
        .await
        .expect("rating");
    let mut connection = pool.acquire().await.expect("connection");
    let mut paths = repo::erase(&mut connection, ALICE, NOW + 1)
        .await
        .expect("erase");
    drop(connection);
    paths.sort();
    assert_eq!(paths, ["100-101_rcordmod", "200-201_rcordmod"]);
    let tombstone = repo::get(pool, public)
        .await
        .expect("read")
        .expect("a once public mod stays");
    assert!(tombstone.summary.withdrawn);
    assert_eq!(tombstone.summary.rating_count, 0);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM marketplace_mod_ratings").await,
        0
    );
    assert!(repo::get(pool, Snowflake::from_u64(200))
        .await
        .expect("read")
        .is_none());
    let revocation = repo::revoke(pool, public, BOB, "Hameçonnage", NOW + 2)
        .await
        .expect("revoke")
        .expect("still revocable");
    assert!(revocation.public && revocation.fresh);
}

#[tokio::test]
async fn an_unreviewed_version_that_becomes_the_latest_drops_the_verified_badge() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 300, "rcord.relu", "300-301_rcordmod", true).await;
    sqlx::query("UPDATE marketplace_mods SET verified = 1 WHERE id = 300")
        .execute(pool)
        .await
        .expect("reviewed once");
    let mod_id = Snowflake::from_u64(300);
    assert_eq!(
        repo::add_version(
            pool,
            mod_id,
            ALICE,
            ModClass::Theme,
            &version(302, "1.1.0", SHA_C, "300-302_rcordmod", true),
            quotas()
        )
        .await
        .expect("auto-approved version"),
        Publication::Created
    );
    let record = repo::get(pool, mod_id).await.expect("read").expect("mod");
    assert_eq!(record.summary.version.as_deref(), Some("1.1.0"));
    assert!(!record.summary.verified);
}

#[tokio::test]
async fn an_older_version_approved_after_an_unreviewed_latest_leaves_the_badge_off() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 500, "rcord.melange", "500-501_rcordmod", false).await;
    let mod_id = Snowflake::from_u64(500);
    assert_eq!(
        repo::add_version(
            pool,
            mod_id,
            ALICE,
            ModClass::Theme,
            &version(502, "1.1.0", SHA_C, "500-502_rcordmod", true),
            quotas()
        )
        .await
        .expect("auto-approved version"),
        Publication::Created
    );
    assert_eq!(
        repo::approve(pool, Snowflake::from_u64(501), BOB, "", NOW + 1)
            .await
            .expect("approve the older one"),
        Decision::Done(mod_id)
    );
    let record = repo::get(pool, mod_id).await.expect("read").expect("mod");
    assert_eq!(record.summary.version.as_deref(), Some("1.1.0"));
    assert_eq!(record.summary.status, ModStatus::Approved);
    assert!(
        !record.summary.verified,
        "the badge says the latest version was reviewed, an older approval does not review it"
    );
}

#[tokio::test]
async fn a_withdrawn_mod_leaves_the_review_queue_and_its_pending_version_cannot_be_decided() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 600, "rcord.attente", "600-601_rcordmod", true).await;
    let mod_id = Snowflake::from_u64(600);
    let waiting = Snowflake::from_u64(602);
    assert_eq!(
        repo::add_version(
            pool,
            mod_id,
            ALICE,
            ModClass::Theme,
            &version(602, "2.0.0", SHA_C, "600-602_rcordmod", false),
            quotas()
        )
        .await
        .expect("version in review"),
        Publication::Created
    );
    let queued = |entries: Vec<(repo::ModRecord, repo::VersionRecord)>| {
        entries
            .into_iter()
            .map(|(_, version)| version.version.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(queued(repo::pending(pool).await.expect("queue")), [waiting]);
    repo::delete_by_author(pool, mod_id, ALICE, NOW + 1)
        .await
        .expect("withdraw")
        .expect("owned");
    assert!(queued(repo::pending(pool).await.expect("queue")).is_empty());
    assert_eq!(
        repo::approve(pool, waiting, BOB, "", NOW + 2)
            .await
            .expect("approve"),
        Decision::Missing
    );
    assert_eq!(
        repo::reject(pool, waiting, BOB, "Trop tard", NOW + 3)
            .await
            .expect("reject"),
        Decision::Missing
    );
    let record = repo::get(pool, mod_id).await.expect("read").expect("kept");
    assert!(record.summary.withdrawn);
    assert_eq!(record.summary.version.as_deref(), Some("1.0.0"));
    assert!(!record.summary.verified);
}

async fn walked(pool: &SqlitePool, viewer: UserId, limit: u32) -> Vec<RevocationCursor> {
    let mut seen: Vec<RevocationCursor> = Vec::new();
    loop {
        let page = repo::revocations_after(pool, viewer, seen.last().copied(), limit)
            .await
            .expect("page");
        assert!(page.len() <= limit as usize, "{} rows", page.len());
        if page.is_empty() {
            return seen;
        }
        seen.extend(page.iter().map(|item| RevocationCursor {
            at: item.revoked_at,
            id: item.id,
        }));
    }
}

#[tokio::test]
async fn the_revocation_walk_gives_each_entry_once_whatever_the_dates_left_by_older_servers() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO marketplace_mods (id, slug, manifest_id, author_id, name, summary, description,
             class, latest_version_id, latest_version, status, revoked_reason, revoked_at, created_at, updated_at)
         VALUES
             (90, 'a.un', 'a.un', 1, 'Un', '', '', 'theme', 901, '1.0.0', 'revoked', 'x', 100, 5, 100),
             (30, 'a.deux', 'a.deux', 1, 'Deux', '', '', 'theme', 301, '1.0.0', 'revoked', 'x', 100, 5, 100),
             (60, 'a.trois', 'a.trois', 1, 'Trois', '', '', 'plugin', 601, '1.0.0', 'revoked', 'x', 100, 5, 100),
             (10, 'a.sansdate', 'a.sansdate', 1, 'Sans date', '', '', 'theme', 101, '1.0.0', 'revoked', NULL, NULL, 5, 250),
             (20, 'a.prive', 'a.prive', 1, 'Jamais public', '', '', 'theme', NULL, NULL, 'revoked', 'x', 170, 5, 170),
             (40, 'a.vivant', 'a.vivant', 1, 'Vivant', '', '', 'theme', 401, '1.0.0', 'approved', NULL, NULL, 5, 180);
         INSERT INTO marketplace_mod_versions (id, mod_id, version, manifest, permissions, sha256, size,
             storage_path, release_notes, status, created_at)
         VALUES
             (301, 30, '1.0.0', '{}', '[]', 'cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc', 10, '30-301_rcordmod', '', 'revoked', 5),
             (302, 30, '1.1.0', '{}', '[]', 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 10, '30-302_rcordmod', '', 'revoked', 6);",
    )
    .execute(pool)
    .await
    .expect("revocations of an older server");
    for limit in [1, 2, 3, 100] {
        let ids: Vec<u64> = walked(pool, BOB, limit)
            .await
            .iter()
            .map(|cursor| cursor.id.as_u64())
            .collect();
        assert_eq!(ids, [30, 60, 90, 10], "pages of {limit}");
        let own: Vec<u64> = walked(pool, ALICE, limit)
            .await
            .iter()
            .map(|cursor| cursor.id.as_u64())
            .collect();
        assert_eq!(own, [30, 60, 90, 20, 10], "author, pages of {limit}");
    }
    let first = repo::revocations_after(pool, BOB, None, 1)
        .await
        .expect("first page");
    let mut hashes = first[0].sha256.clone();
    hashes.sort();
    assert_eq!(hashes, [SHA_B, SHA_C], "every version of the mod");
    let held = |at: i64, id: u64| {
        repo::holds_revocation(
            pool,
            BOB,
            RevocationCursor {
                at,
                id: Snowflake::from_u64(id),
            },
        )
    };
    assert!(held(100, 60).await.expect("held"));
    assert!(held(250, 10).await.expect("held without its own date"));
    for (at, id) in [(101, 60), (100, 61), (180, 40), (170, 20)] {
        assert!(!held(at, id).await.expect("not held"), "{at}-{id}");
    }
}

#[tokio::test]
async fn a_revocation_always_lands_after_the_earlier_ones_even_when_the_clock_goes_back() {
    let db = seeded().await;
    let pool = &db.pool;
    for (mod_id, manifest_id) in [
        (900_u64, "rcord.a"),
        (700, "rcord.b"),
        (800, "rcord.c"),
        (600, "rcord.d"),
    ] {
        published(
            pool,
            mod_id,
            manifest_id,
            &format!("{mod_id}-{}_rcordmod", mod_id + 1),
            true,
        )
        .await;
    }
    for (mod_id, clock) in [(900, NOW), (700, NOW), (800, NOW - 3_600), (600, NOW + 50)] {
        repo::revoke(pool, Snowflake::from_u64(mod_id), BOB, "Motif", clock)
            .await
            .expect("revoke")
            .expect("revocable");
    }
    let walk = walked(pool, BOB, 2).await;
    let ids: Vec<u64> = walk.iter().map(|cursor| cursor.id.as_u64()).collect();
    assert_eq!(ids, [900, 700, 800, 600]);
    assert!(walk.windows(2).all(|pair| pair[0].at < pair[1].at));
    assert_eq!(
        walk[3].at,
        NOW + 50,
        "the real date is kept when it is later"
    );
    let again = repo::revoke(pool, Snowflake::from_u64(900), BOB, "Autre", NOW + 99)
        .await
        .expect("revoke")
        .expect("known");
    assert!(!again.fresh);
    assert_eq!(again.revoked_at, NOW);
    assert_eq!(walked(pool, BOB, 2).await, walk);
}

#[tokio::test]
async fn a_revoked_mod_is_never_withdrawn_even_when_the_revocation_lands_first() {
    let db = seeded().await;
    let pool = &db.pool;
    published(pool, 700, "rcord.cache", "700-701_rcordmod", false).await;
    published(pool, 800, "rcord.vitrine", "800-801_rcordmod", true).await;
    for raw in [700, 800] {
        let mod_id = Snowflake::from_u64(raw);
        repo::revoke(pool, mod_id, BOB, "Hameçonnage", NOW + 1)
            .await
            .expect("revoke")
            .expect("revocable");
        assert_eq!(
            repo::delete_by_author(pool, mod_id, ALICE, NOW + 2)
                .await
                .expect("withdraw"),
            None
        );
        let record = repo::get(pool, mod_id)
            .await
            .expect("read")
            .expect("a revoked mod stays listed");
        assert_eq!(record.summary.status, ModStatus::Revoked);
        assert!(!record.summary.withdrawn);
    }
    assert_eq!(
        repo::revocations_of(
            pool,
            ALICE,
            &[Snowflake::from_u64(700), Snowflake::from_u64(800)]
        )
        .await
        .expect("revocations")
        .len(),
        2
    );
}
