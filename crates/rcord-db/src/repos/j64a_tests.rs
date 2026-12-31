use super::admission::{self, Entry, NewApplication, Submission, Verdict};
use super::j61a_tests::{opened, scratch, up_to};
use super::vanities::{self, Claim};
use super::{guides, guilds, invites, moderation, users};
use crate::Db;
use rcord_proto::admission::{
    ApplicationAnswer, ApplicationSource, ApplicationStatus, UpdateAdmissionRequest,
    APPLICATION_COOLDOWN_SECS, APPLICATION_KEEP_DAYS, APPLICATION_WAIT_DAYS,
};
use rcord_proto::guide::{GuideTask, GuideTaskKind};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::rest::Guild;
use sqlx::SqlitePool;

const DAY: i64 = 86_400;
const GUILD: GuildId = GuildId::from_u64(10);
const OWNER: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ROBOT: UserId = UserId::from_u64(4);

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for (id, name) in [
        (OWNER, "alice"),
        (BOB, "bob"),
        (CAROL, "carol"),
        (ROBOT, "robot"),
    ] {
        users::insert(&db.pool, id, name, "hash")
            .await
            .expect("user");
    }
    sqlx::raw_sql(
        "UPDATE users SET is_bot = 1 WHERE id = 4;
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
         INSERT INTO invites (code, guild_id, inviter_id) VALUES ('ouverte', 10, 1);
         INSERT INTO invites (code, guild_id, inviter_id, max_uses) VALUES ('Unique', 10, 1, 1);",
    )
    .execute(&db.pool)
    .await
    .expect("guild");
    db
}

async fn reviewed(pool: &SqlitePool, applications: bool) {
    admission::save(
        pool,
        GUILD,
        &UpdateAdmissionRequest {
            applications,
            questions: Vec::new(),
        },
        now(),
    )
    .await
    .expect("admission");
}

async fn apply(pool: &SqlitePool, id: u64, user: UserId, code: Option<&str>) -> Submission {
    apply_at(pool, id, user, code, now()).await
}

async fn apply_at(
    pool: &SqlitePool,
    id: u64,
    user: UserId,
    code: Option<&str>,
    at: i64,
) -> Submission {
    admission::submit(
        pool,
        &NewApplication {
            id: Snowflake::from_u64(id),
            guild_id: GUILD,
            user_id: user,
            source: ApplicationSource::Invite,
            code,
            answers: &[ApplicationAnswer {
                question: "Pourquoi ?".into(),
                text: "REPONSE".into(),
                choices: Vec::new(),
            }],
            now: at,
        },
    )
    .await
    .expect("submission")
}

async fn status(pool: &SqlitePool, id: u64) -> String {
    sqlx::query_scalar("SELECT status FROM guild_applications WHERE id = ?")
        .bind(id as i64)
        .fetch_one(pool)
        .await
        .expect("status")
}

async fn disable(pool: &SqlitePool, disabled: bool) {
    sqlx::query("UPDATE users SET is_disabled = ? WHERE id = 3")
        .bind(disabled)
        .execute(pool)
        .await
        .expect("account");
}

async fn number(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

#[tokio::test]
async fn migration_0077_changes_nothing_for_what_already_exists() {
    let directory = scratch("migration-0077");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(76).run(&pool).await.expect("0076");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO invites (code, guild_id, inviter_id) VALUES ('AbC-ancien', 10, 1);",
    )
    .execute(&pool)
    .await
    .expect("rows at 0076");
    up_to(77).run(&pool).await.expect("0077");
    assert!(
        !admission::settings(&pool, GUILD)
            .await
            .expect("settings")
            .applications
    );
    let door = invites::resolve(&pool, "AbC-ancien")
        .await
        .expect("lookup")
        .expect("the old code");
    assert!(door.usable && !door.is_vanity());
    up_to(80).run(&pool).await.expect("0080");
    let redeemed = invites::redeem(&pool, "AbC-ancien", BOB)
        .await
        .expect("redeem")
        .expect("open");
    assert_eq!(redeemed.entry, Entry::Joined);
    assert!(guides::get(&pool, GUILD).await.expect("guide").is_none());
    pool.close().await;
    drop(std::fs::remove_dir_all(&directory));
}

#[tokio::test]
async fn no_way_in_goes_around_the_review_and_the_exempted_ones_are_named() {
    let db = seeded().await;
    let pool = &db.pool;
    reviewed(pool, true).await;
    assert_eq!(
        guilds::add_member(pool, GUILD, BOB)
            .await
            .expect("discover"),
        Entry::ApplicationRequired
    );
    let refused = invites::redeem(pool, "Unique", BOB)
        .await
        .expect("invite")
        .expect("a usable code");
    assert_eq!(refused.entry, Entry::ApplicationRequired);
    assert_eq!(
        number(pool, "SELECT uses FROM invites WHERE code = 'Unique'").await,
        0,
        "a refused entry spends nothing"
    );
    for statement in [
        "INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2)",
        "INSERT OR IGNORE INTO guild_members (guild_id, user_id) VALUES (10, 2)",
        "INSERT OR REPLACE INTO guild_members (guild_id, user_id) VALUES (10, 2)",
    ] {
        let error = sqlx::query(statement)
            .execute(pool)
            .await
            .expect_err(statement);
        assert!(
            error.to_string().contains("application_required"),
            "{error}"
        );
    }
    assert!(!guilds::is_member(pool, GUILD, BOB).await.expect("member"));
    assert_eq!(
        guilds::add_member(pool, GUILD, ROBOT).await.expect("robot"),
        Entry::Joined
    );
    assert_eq!(
        guilds::add_member(pool, GUILD, OWNER).await.expect("owner"),
        Entry::Already
    );
    guilds::create(
        pool,
        &Guild {
            id: GuildId::from_u64(11),
            name: "Neuf".into(),
            owner_id: BOB,
            icon_url: None,
            banner_url: None,
            summaries_enabled: false,
            summaries_adult_rooms: false,
        },
        &[],
    )
    .await
    .expect("a new server lets its owner in");
    reviewed(pool, false).await;
    assert_eq!(
        guilds::add_member(pool, GUILD, BOB)
            .await
            .expect("open again"),
        Entry::Joined
    );
}

#[tokio::test]
async fn an_approval_lets_in_once_and_only_one_reviewer_gives_it() {
    let db = seeded().await;
    let pool = &db.pool;
    reviewed(pool, true).await;
    assert_eq!(
        apply(pool, 100, BOB, Some("Unique")).await,
        Submission::Sent
    );
    assert_eq!(
        number(pool, "SELECT uses FROM invites WHERE code = 'Unique'").await,
        1,
        "sending an application spends the use"
    );
    assert_eq!(
        apply(pool, 101, BOB, Some("ouverte")).await,
        Submission::Waiting
    );
    assert_eq!(
        apply(pool, 102, CAROL, Some("Unique")).await,
        Submission::DoorClosed
    );
    assert!(!guilds::is_member(pool, GUILD, BOB).await.expect("waiting"));
    sqlx::query("DELETE FROM invites WHERE code = 'Unique'")
        .execute(pool)
        .await
        .expect("a revoked invite");
    let id = Snowflake::from_u64(100);
    let (first, second) = tokio::join!(
        admission::approve(pool, GUILD, id, OWNER, now()),
        admission::approve(pool, GUILD, id, ROBOT, now())
    );
    let mut verdicts = [first.expect("first"), second.expect("second")];
    verdicts.sort_by_key(|verdict| *verdict == Verdict::Settled);
    assert_eq!(verdicts, [Verdict::Approved(BOB), Verdict::Settled]);
    assert!(guilds::is_member(pool, GUILD, BOB).await.expect("member"));
    assert_eq!(
        apply(pool, 103, BOB, Some("ouverte")).await,
        Submission::Member
    );

    guilds::remove_member(pool, GUILD, BOB).await.expect("left");
    assert_eq!(
        guilds::add_member(pool, GUILD, BOB).await.expect("back"),
        Entry::ApplicationRequired,
        "an approval is not a pass for later"
    );
    assert_eq!(
        apply(pool, 104, BOB, Some("ouverte")).await,
        Submission::Sent
    );
    let withdrawn = Snowflake::from_u64(104);
    let (approved, taken_back) = tokio::join!(
        admission::approve(pool, GUILD, withdrawn, OWNER, now()),
        admission::withdraw(pool, BOB, withdrawn, now())
    );
    let member = guilds::is_member(pool, GUILD, BOB).await.expect("member");
    let approved = approved.expect("approval") == Verdict::Approved(BOB);
    assert_eq!(approved, member);
    assert_ne!(approved, taken_back.expect("withdrawal").is_some());
}

#[tokio::test]
async fn a_ban_a_closed_account_and_a_change_of_mode_settle_what_waits() {
    let db = seeded().await;
    let pool = &db.pool;
    reviewed(pool, true).await;
    assert_eq!(apply(pool, 100, BOB, None).await, Submission::Sent);
    moderation::ban(pool, GUILD, BOB, OWNER, Some("spam"))
        .await
        .expect("ban");
    assert_eq!(status(pool, 100).await, "rejected");
    assert_eq!(
        admission::approve(pool, GUILD, Snowflake::from_u64(100), OWNER, now())
            .await
            .expect("approve"),
        Verdict::Settled
    );
    moderation::unban(pool, GUILD, BOB).await.expect("unban");
    assert!(matches!(
        apply(pool, 101, BOB, None).await,
        Submission::Cooldown(_)
    ));
    assert_eq!(
        apply_at(pool, 101, BOB, None, now() + APPLICATION_COOLDOWN_SECS + 1).await,
        Submission::Sent
    );

    assert_eq!(
        apply(pool, 110, CAROL, Some("ouverte")).await,
        Submission::Sent
    );
    disable(pool, true).await;
    let id = Snowflake::from_u64(110);
    assert_eq!(
        admission::approve(pool, GUILD, id, OWNER, now())
            .await
            .expect("approve"),
        Verdict::Unavailable
    );
    assert_eq!(status(pool, 110).await, "pending");
    disable(pool, false).await;
    reviewed(pool, false).await;
    let joined = invites::redeem(pool, "ouverte", CAROL)
        .await
        .expect("redeem")
        .expect("open");
    assert_eq!(joined.entry, Entry::Joined);
    assert_eq!(status(pool, 110).await, "withdrawn");
    assert_eq!(
        number(
            pool,
            "SELECT COUNT(*) FROM guild_applications WHERE id = 110 AND answers_json = '[]'"
        )
        .await,
        1
    );
    let foreign = admission::approve(pool, GuildId::from_u64(99), id, OWNER, now())
        .await
        .expect("another server");
    assert_eq!(foreign, Verdict::Unknown);
}

#[tokio::test]
async fn answers_live_only_as_long_as_announced() {
    let db = seeded().await;
    let pool = &db.pool;
    reviewed(pool, true).await;
    let sent = now();
    assert_eq!(apply_at(pool, 100, BOB, None, sent).await, Submission::Sent);
    assert_eq!(
        apply_at(pool, 101, CAROL, None, sent).await,
        Submission::Sent
    );
    let late = sent + APPLICATION_WAIT_DAYS * DAY;
    let own = admission::own(pool, BOB, None, late).await.expect("own");
    assert_eq!(own[0].status, ApplicationStatus::Expired);
    assert!(own[0].answers.is_empty());
    assert_eq!(
        admission::pending_count(pool, GUILD, late)
            .await
            .expect("count"),
        0
    );
    assert_eq!(
        admission::approve(pool, GUILD, Snowflake::from_u64(100), OWNER, late)
            .await
            .expect("too late"),
        Verdict::Settled
    );
    assert_eq!(
        admission::reject(pool, GUILD, Snowflake::from_u64(101), OWNER, "non", sent)
            .await
            .expect("reject"),
        Verdict::Rejected(CAROL)
    );
    admission::purge(pool, sent + DAY).await.expect("sweep");
    assert_eq!(
        number(
            pool,
            "SELECT COUNT(*) FROM guild_applications WHERE answers_json LIKE '%REPONSE%'"
        )
        .await,
        2
    );
    admission::purge(pool, sent + APPLICATION_KEEP_DAYS * DAY)
        .await
        .expect("sweep");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_applications").await,
        1
    );
    assert_eq!(status(pool, 100).await, "expired");
    admission::purge(pool, late + APPLICATION_KEEP_DAYS * DAY)
        .await
        .expect("sweep");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_applications").await,
        0
    );
}

#[tokio::test]
async fn waiting_applications_are_capped_and_leave_with_their_server() {
    let db = seeded().await;
    let pool = &db.pool;
    reviewed(pool, true).await;
    sqlx::raw_sql(
        "INSERT INTO guilds (id, name, owner_id)
         WITH RECURSIVE n (i) AS (SELECT 100 UNION ALL SELECT i + 1 FROM n WHERE i < 119)
         SELECT i, 'Autre', 1 FROM n;
         INSERT INTO guild_applications (id, guild_id, user_id, source, created_at, expires_at)
         SELECT id, id, 2, 'invite', 0, 9999999999 FROM guilds WHERE id >= 100;",
    )
    .execute(pool)
    .await
    .expect("twenty applications of one person");
    assert_eq!(apply(pool, 200, BOB, None).await, Submission::TooMany);
    for id in 1_000..1_200 {
        users::insert(pool, UserId::from_u64(id), &format!("user{id}"), "hash")
            .await
            .expect("user");
        assert_eq!(
            apply(pool, id, UserId::from_u64(id), None).await,
            Submission::Sent
        );
    }
    assert_eq!(apply(pool, 201, CAROL, None).await, Submission::Full);
    guilds::delete(pool, GUILD).await.expect("server deleted");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_applications").await,
        20
    );
}

#[tokio::test]
async fn an_address_never_meets_a_code_and_stays_held_after_its_server() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO guilds (id, name, owner_id) VALUES (12, 'Autre', 2);
         INSERT INTO guild_members (guild_id, user_id) VALUES (12, 2);",
    )
    .execute(pool)
    .await
    .expect("second server");
    let other = GuildId::from_u64(12);
    let at = now();
    let claim =
        |guild: GuildId, slug: &'static str, at: i64| vanities::claim(pool, guild, slug, at);
    assert_eq!(
        claim(other, "unique", at).await.expect("a code"),
        Claim::Taken
    );
    assert_eq!(
        claim(GUILD, "les-amis", at).await.expect("claim"),
        Claim::Claimed { previous: None }
    );
    assert_eq!(
        claim(GUILD, "les-amis", at).await.expect("again"),
        Claim::Kept
    );
    assert_eq!(
        claim(other, "les-amis", at).await.expect("taken"),
        Claim::Taken
    );
    let door = invites::resolve(pool, "Les-AMIS")
        .await
        .expect("lookup")
        .expect("slug");
    assert!(door.is_vanity() && door.usable);
    assert_eq!((door.code.as_str(), door.guild_id), ("les-amis", GUILD));
    let met =
        sqlx::query("INSERT INTO invites (code, guild_id, inviter_id) VALUES ('LES-amis', 12, 2)")
            .execute(pool)
            .await
            .expect_err("a code never meets an address");
    assert!(met.to_string().contains("code_is_a_vanity"));

    assert_eq!(
        claim(GUILD, "atelier", at).await.expect("change"),
        Claim::Claimed {
            previous: Some("les-amis".into())
        }
    );
    assert!(invites::resolve(pool, "les-amis")
        .await
        .expect("closed")
        .is_none());
    assert_eq!(
        claim(other, "les-amis", at).await.expect("held"),
        Claim::Taken
    );
    let shown = vanities::of_guild(pool, GUILD, at).await.expect("vanity");
    assert_eq!(shown.slug.as_deref(), Some("atelier"));
    assert_eq!(shown.held[0].slug, "les-amis");
    assert_eq!(
        claim(GUILD, "les-amis", at).await.expect("taken back"),
        Claim::Claimed {
            previous: Some("atelier".into())
        }
    );
    let joined = invites::redeem(pool, "LES-AMIS", BOB)
        .await
        .expect("redeem")
        .expect("open");
    assert_eq!(joined.entry, Entry::Joined);
    assert_eq!(
        vanities::close(pool, GUILD, at)
            .await
            .expect("close")
            .as_deref(),
        Some("les-amis")
    );
    assert!(invites::redeem(pool, "les-amis", CAROL)
        .await
        .expect("closed")
        .is_none());
    assert_eq!(
        claim(GUILD, "les-amis", at).await.expect("open again"),
        Claim::Claimed { previous: None }
    );
    guilds::delete(pool, GUILD)
        .await
        .expect("deletion")
        .expect("a server");
    assert!(invites::resolve(pool, "les-amis")
        .await
        .expect("gone")
        .is_none());
    assert_eq!(
        claim(other, "les-amis", at).await.expect("held"),
        Claim::Taken
    );
    let later = now() + 31 * DAY;
    assert_eq!(
        claim(other, "les-amis", later).await.expect("free"),
        Claim::Claimed { previous: None }
    );
}

#[tokio::test]
async fn an_address_opens_nothing_to_a_banned_person_and_an_old_code_keeps_priority() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO guild_vanities (slug, guild_id, created_at) VALUES ('ancienne', 10, 1);
         INSERT INTO guilds (id, name, owner_id) VALUES (12, 'Autre', 2);
         INSERT INTO guild_members (guild_id, user_id) VALUES (12, 2);
         DROP TRIGGER trg_invites_never_meet_a_vanity;
         INSERT INTO invites (code, guild_id, inviter_id, expires_at) VALUES ('ancienne', 12, 2, '2001-01-01');",
    )
    .execute(pool)
    .await
    .expect("a code and an address that meet");
    let door = invites::resolve(pool, "ancienne")
        .await
        .expect("lookup")
        .expect("the code");
    assert_eq!((door.guild_id.as_u64(), door.usable), (12, false));
    assert!(invites::redeem(pool, "ancienne", CAROL)
        .await
        .expect("expired")
        .is_none());
    assert!(invites::resolve(pool, "ANCIENNE")
        .await
        .expect("lookup")
        .is_some_and(|door| door.is_vanity()));
    moderation::ban(pool, GUILD, CAROL, OWNER, None)
        .await
        .expect("ban");
    assert!(invites::redeem(pool, "Ancienne", CAROL)
        .await
        .expect("banned")
        .is_none());
    assert_eq!(number(pool, "SELECT uses FROM guild_vanities").await, 0);
}

#[tokio::test]
async fn guide_tasks_follow_what_was_really_done() {
    let db = seeded().await;
    let pool = &db.pool;
    guilds::add_member(pool, GUILD, BOB).await.expect("member");
    let task = |kind: GuideTaskKind| GuideTask {
        id: "tache".into(),
        title: "Tâche".into(),
        kind,
        channel_id: kind.needs_channel().then_some(ChannelId::from_u64(20)),
        ..GuideTask::default()
    };
    let done = |kind: GuideTaskKind| {
        let task = task(kind);
        async move { guides::fact(pool, GUILD, BOB, &task).await.expect("fact") }
    };
    for kind in [
        GuideTaskKind::ReadChannel,
        GuideTaskKind::PostMessage,
        GuideTaskKind::ChooseRole,
        GuideTaskKind::CompleteProfile,
    ] {
        assert!(!done(kind).await, "{kind:?}");
    }
    assert!(done(GuideTaskKind::AcceptRules).await);
    sqlx::raw_sql(
        "INSERT INTO guild_screening_pending (guild_id, user_id, joined_at) VALUES (10, 2, 1);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 2, 'bonjour');
         INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id) VALUES (2, 20, 90);
         INSERT INTO roles (id, guild_id, name, position, permissions) VALUES (10, 10, '@everyone', 0, 0), (30, 10, 'Membre', 1, 0);
         INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 30);
         UPDATE guild_members SET nickname = 'Bobby' WHERE user_id = 2;",
    )
    .execute(pool)
    .await
    .expect("deeds");
    assert!(!done(GuideTaskKind::AcceptRules).await);
    for kind in [
        GuideTaskKind::ReadChannel,
        GuideTaskKind::PostMessage,
        GuideTaskKind::ChooseRole,
        GuideTaskKind::CompleteProfile,
    ] {
        assert!(done(kind).await, "{kind:?}");
    }
    let ids = ["tache".to_string()];
    assert!(guides::record(pool, GUILD, BOB, &ids, 5)
        .await
        .expect("record"));
    assert!(!guides::record(pool, GUILD, BOB, &ids, 9)
        .await
        .expect("twice"));
    assert!(!guides::record(pool, GUILD, CAROL, &ids, 9)
        .await
        .expect("a stranger"));
    assert_eq!(
        number(pool, "SELECT done_at FROM guild_guide_progress").await,
        5
    );
    guilds::remove_member(pool, GUILD, BOB).await.expect("left");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_guide_progress").await,
        0
    );
}

#[tokio::test]
async fn an_export_carries_every_application_and_not_one_page() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO guilds (id, name, owner_id)
         WITH RECURSIVE n (i) AS (SELECT 100 UNION ALL SELECT i + 1 FROM n WHERE i < 169)
         SELECT i, 'Autre', 1 FROM n;
         INSERT INTO guild_applications
             (id, guild_id, user_id, source, status, created_at, expires_at, decided_at)
         SELECT id, id, 2, 'invite', 'rejected', 0, 9999999999, 1 FROM guilds WHERE id >= 100;",
    )
    .execute(pool)
    .await
    .expect("seventy answers received");
    let shown = admission::own(pool, BOB, None, 2).await.expect("a page");
    assert_eq!(shown.len(), 50);
    let exported = admission::exported(pool, BOB, 2).await.expect("export");
    assert_eq!(exported.len(), 70);
}

#[tokio::test]
async fn a_server_keeps_few_former_addresses_and_always_takes_its_own_back() {
    let db = seeded().await;
    let pool = &db.pool;
    let at = now();
    for (turn, slug) in ["un-un", "deux", "trois", "quatre", "cinq", "six-six"]
        .into_iter()
        .enumerate()
    {
        let claimed = vanities::claim(pool, GUILD, slug, at + turn as i64)
            .await
            .expect("claim");
        assert!(matches!(claimed, Claim::Claimed { .. }), "{slug}");
    }
    let refused = vanities::claim(pool, GUILD, "sept", at + 10)
        .await
        .expect("one too many");
    assert_eq!(refused, Claim::Hoarding(at + 1 + 30 * DAY));
    let shown = vanities::of_guild(pool, GUILD, at + 10)
        .await
        .expect("addresses");
    assert_eq!(shown.slug.as_deref(), Some("six-six"));
    assert_eq!(shown.held.len(), 5);
    assert_eq!(
        vanities::claim(pool, GUILD, "deux", at + 10)
            .await
            .expect("taken back"),
        Claim::Claimed {
            previous: Some("six-six".into())
        }
    );
    assert!(vanities::close(pool, GUILD, at + 11)
        .await
        .expect("a cut is never refused")
        .is_some());
    assert!(matches!(
        vanities::claim(pool, GUILD, "sept", at + 12)
            .await
            .expect("cut then claimed"),
        Claim::Hoarding(_)
    ));
    let free = at + 12 + 30 * DAY;
    assert_eq!(
        vanities::claim(pool, GUILD, "sept", free)
            .await
            .expect("a slot is free"),
        Claim::Claimed { previous: None }
    );
}

#[tokio::test]
async fn a_replaced_step_never_inherits_what_was_done_for_the_former_one() {
    let db = seeded().await;
    let pool = &db.pool;
    guilds::add_member(pool, GUILD, BOB).await.expect("member");
    let task = |id: &str, title: &str, kind: GuideTaskKind, channel: Option<u64>| GuideTask {
        id: id.into(),
        title: title.into(),
        kind,
        channel_id: channel.map(ChannelId::from_u64),
        ..GuideTask::default()
    };
    let saved = |tasks: Vec<GuideTask>| guides::StoredGuide {
        enabled: true,
        tasks,
        ..guides::StoredGuide::default()
    };
    let first = saved(vec![
        task("t1", "Lire", GuideTaskKind::ReadChannel, Some(20)),
        task("t2", "Dire", GuideTaskKind::PostMessage, Some(20)),
        task("t3", "Profil", GuideTaskKind::CompleteProfile, None),
    ]);
    assert!(guides::save(pool, GUILD, &first, None)
        .await
        .expect("guide"));
    let ids = ["t1", "t2", "t3"].map(String::from);
    assert!(guides::record(pool, GUILD, BOB, &ids, 5)
        .await
        .expect("record"));
    let second = saved(vec![
        task("t1", "Lire le salon", GuideTaskKind::ReadChannel, Some(20)),
        task("t2", "Dire", GuideTaskKind::PostMessage, Some(21)),
        task("t3", "Rôle", GuideTaskKind::ChooseRole, None),
    ]);
    assert!(guides::save(pool, GUILD, &second, Some(0))
        .await
        .expect("guide"));
    let left = guides::done(pool, GUILD, BOB).await.expect("progress");
    assert_eq!(left.into_iter().collect::<Vec<_>>(), ["t1"]);
    for stale in [None, Some(1)] {
        assert!(!guides::save(pool, GUILD, &first, stale)
            .await
            .expect("a guide that moved is left alone"));
    }
    let kept = guides::get(pool, GUILD).await.expect("guide");
    assert_eq!(kept, Some(second));
}
