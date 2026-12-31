use super::attachments::StoredAttachment;
use super::instance::{AccountDeletion, DeletedAccount};
use super::messages::NewMessage;
use super::moderation::NewReport;
use super::{attachments, guilds, instance, invites, messages, moderation, roles, sessions, users};
use crate::Db;
use rcord_proto::admin::{AdminUserPatch, InstanceSettings, RegistrationMode};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use rcord_proto::moderation::{AuditActionType, AuditLogEntry, AuditLogQuery, ReportStatus};
use rcord_proto::rest::{Channel, ChannelType, Guild, Message, Role};
use rcord_proto::Permissions;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const OWNER: UserId = UserId::from_u64(1);
const MEMBER: UserId = UserId::from_u64(2);
const STRANGER: UserId = UserId::from_u64(3);
const GUILD: GuildId = GuildId::from_u64(100);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const LOBBY: ChannelId = ChannelId::from_u64(111);
const MODERATORS: RoleId = RoleId::from_u64(120);
const FAR_FUTURE: i64 = 32_472_144_000;
const LONG_AGO: i64 = 946_684_800;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

async fn migrated() -> SqlitePool {
    Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool
}

fn channel(id: ChannelId, kind: ChannelType, position: i32) -> Channel {
    Channel {
        id,
        guild_id: GUILD,
        name: format!("salon-{id}"),
        kind,
        parent_id: None,
        position,
        topic: String::new(),
        slowmode_secs: 0,
        user_limit: 0,
        voice_status: String::new(),
        is_temp_voice_generator: false,
        temp_voice_owner_id: None,
        is_announcement: false,
        default_spoiler: false,
        permission_overwrites: Vec::new(),
        summaries_disabled: false,
        voice_encrypted: false,
        nsfw: false,
        public_web: false,
    }
}

async fn seeded() -> SqlitePool {
    let pool = migrated().await;
    for (id, name) in [(OWNER, "alice"), (MEMBER, "bob"), (STRANGER, "carol")] {
        users::insert(&pool, id, name, "hash").await.expect("user");
    }
    let guild = Guild {
        id: GUILD,
        name: "HQ".into(),
        owner_id: OWNER,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
        summaries_adult_rooms: false,
    };
    let defaults = [
        channel(GENERAL, ChannelType::Text, 0),
        channel(LOBBY, ChannelType::Voice, 1),
    ];
    guilds::create(&pool, &guild, &defaults)
        .await
        .expect("guild");
    guilds::add_member(&pool, GUILD, MEMBER)
        .await
        .expect("member");
    pool
}

async fn open_session(pool: &SqlitePool, id: u64, token: &str, user_id: UserId, expires_at: i64) {
    sessions::insert(
        pool,
        &sessions::NewSession {
            id: Snowflake::from_u64(id),
            token,
            user_id,
            user_agent: None,
            ip_addr: None,
            created_at: LONG_AGO,
            expires_at,
            access_expires_at: None,
        },
    )
    .await
    .expect("session");
}

fn upload(id: u64, uploader: UserId, size_bytes: i64) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(uploader),
        filename: format!("fichier-{id}.bin"),
        stored_name: id.to_string(),
        content_type: Some("application/octet-stream".into()),
        size_bytes,
        width: None,
        height: None,
        thumb_path: None,
        duration_ms: None,
        waveform: None,
        spoiler: false,
        sensitive: false,
        encrypted: false,
        animated: false,
        description: None,
    }
}

async fn post(pool: &SqlitePool, id: u64, author: UserId, files: &[u64]) -> Message {
    let message = Message::plain(MessageId::from_u64(id), GENERAL, author, format!("m{id}"));
    let attachment_ids: Vec<AttachmentId> =
        files.iter().copied().map(AttachmentId::from_u64).collect();
    assert!(messages::create(
        pool,
        &NewMessage {
            message: &message,
            attachment_ids: &attachment_ids,
            notified: &[],
        },
    )
    .await
    .expect("message"));
    message
}

async fn used_storage(pool: &SqlitePool, user_id: UserId) -> i64 {
    instance::account(pool, user_id)
        .await
        .expect("account lookup")
        .expect("known account")
        .storage_used_bytes
}

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j5-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

#[tokio::test]
async fn migration_0011_replays_on_a_populated_0010_database() {
    let directory = scratch("migration");
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let legacy_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let legacy = Migrator {
        migrations: Cow::Owned(
            LEGACY
                .iter()
                .filter(|migration| migration.version <= 10)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0010");
    for (id, name) in [(OWNER, "alice"), (MEMBER, "bob")] {
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, 'hash')")
            .bind(id.as_u64() as i64)
            .bind(name)
            .execute(&legacy_pool)
            .await
            .expect("legacy user");
    }
    sqlx::query("INSERT INTO guilds (id, name, owner_id) VALUES (?, 'HQ', ?)")
        .bind(GUILD.as_u64() as i64)
        .bind(OWNER.as_u64() as i64)
        .execute(&legacy_pool)
        .await
        .expect("legacy guild");
    for user_id in [OWNER, MEMBER] {
        sqlx::query("INSERT INTO guild_members (guild_id, user_id, server_mute) VALUES (?, ?, 1)")
            .bind(GUILD.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .execute(&legacy_pool)
            .await
            .expect("legacy member");
    }
    sqlx::query("INSERT INTO channels (id, guild_id, name, kind) VALUES (?, ?, 'general', 'text')")
        .bind(GENERAL.as_u64() as i64)
        .bind(GUILD.as_u64() as i64)
        .execute(&legacy_pool)
        .await
        .expect("legacy channel");
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (500, ?, ?, 'avant')",
    )
    .bind(GENERAL.as_u64() as i64)
    .bind(MEMBER.as_u64() as i64)
    .execute(&legacy_pool)
    .await
    .expect("legacy message");
    for (id, message, size) in [(600, Some(500), 1_500), (601, None, 250)] {
        sqlx::query(
            "INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
             VALUES (?, ?, ?, 'f', ?, ?)",
        )
        .bind(id)
        .bind(message)
        .bind(MEMBER.as_u64() as i64)
        .bind(id.to_string())
        .bind(size)
        .execute(&legacy_pool)
        .await
        .expect("legacy attachment");
    }
    sqlx::query(
        "INSERT INTO sessions (token, user_id, expires_at) VALUES ('jeton-ancien', ?, '2999-01-01 00:00:00')",
    )
    .bind(MEMBER.as_u64() as i64)
    .execute(&legacy_pool)
    .await
    .expect("legacy session");
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0011 on a 0010 database");
    let pool = &db.pool;
    let (version,) = sqlx::query_as::<_, (i64,)>("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await
        .expect("applied version");
    assert_eq!(version, 89);
    assert_eq!(crate::pool::latest_migration(), 89);
    assert_eq!(used_storage(pool, MEMBER).await, 1_750);
    assert_eq!(used_storage(pool, OWNER).await, 0);
    let flags = instance::account(pool, MEMBER)
        .await
        .expect("flags")
        .expect("member flags");
    assert!(!flags.is_instance_admin && !flags.is_disabled && !flags.deleted);
    assert_eq!(flags.storage_quota_bytes, None);
    assert_eq!(
        moderation::timeout_of(pool, GUILD, MEMBER)
            .await
            .expect("timeout"),
        Some(None)
    );
    let (muted,) = sqlx::query_as::<_, (i64,)>(
        "SELECT server_mute FROM guild_member_sanctions WHERE guild_id = ? AND user_id = ?",
    )
    .bind(GUILD.as_u64() as i64)
    .bind(MEMBER.as_u64() as i64)
    .fetch_one(pool)
    .await
    .expect("voice moderation kept");
    assert_eq!(muted, 1);
    assert_eq!(
        sessions::user_id_for_token(pool, "jeton-ancien")
            .await
            .expect("session"),
        None
    );
    let (remaining_sessions,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM sessions")
        .fetch_one(pool)
        .await
        .expect("sessions after 0012");
    assert_eq!(remaining_sessions, 0);
    assert_eq!(
        instance::settings(pool).await.expect("settings"),
        InstanceSettings::default()
    );
    assert!(messages::get(pool, MessageId::from_u64(500))
        .await
        .expect("message")
        .is_some());

    let backups: Vec<PathBuf> = std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
        .expect("backup directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(backups.len(), 1);
    let name = backups[0]
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    assert!(name.is_some_and(|n| n.starts_with("pre-migration-0010-to-0089-")));
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&backups[0])).expect("backup options"))
        .await
        .expect("backup database");
    let (saved_version,) = sqlx::query_as::<_, (i64,)>("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(&saved)
        .await
        .expect("backup version");
    assert_eq!(saved_version, 10);
    let (saved_messages,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM messages")
        .fetch_one(&saved)
        .await
        .expect("backup messages");
    assert_eq!(saved_messages, 1);
    saved.close().await;
    db.pool.close().await;

    let reopened = Db::connect(&url_of(&database))
        .await
        .expect("reopened database");
    reopened.pool.close().await;
    let backups = std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
        .expect("backup directory")
        .count();
    assert_eq!(backups, 1);
    for _ in 0..50 {
        if std::fs::remove_dir_all(&directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn storage_usage_follows_uploads_and_deletions() {
    let pool = seeded().await;
    attachments::insert_pending(&pool, &upload(700, MEMBER, 4_000))
        .await
        .expect("pending upload");
    attachments::insert_pending(&pool, &upload(701, MEMBER, 600))
        .await
        .expect("second upload");
    assert_eq!(used_storage(&pool, MEMBER).await, 4_600);
    let removed = attachments::delete_pending(&pool, AttachmentId::from_u64(701), MEMBER)
        .await
        .expect("cancel");
    assert!(removed.is_some());
    assert_eq!(used_storage(&pool, MEMBER).await, 4_000);
    let message = post(&pool, 800, MEMBER, &[700]).await;
    assert_eq!(used_storage(&pool, MEMBER).await, 4_000);
    messages::soft_delete(&pool, &message)
        .await
        .expect("delete");
    assert_eq!(used_storage(&pool, MEMBER).await, 0);
    attachments::insert_pending(&pool, &upload(702, MEMBER, 900))
        .await
        .expect("third upload");
    post(&pool, 801, MEMBER, &[702]).await;
    assert_eq!(used_storage(&pool, MEMBER).await, 900);
    guilds::delete(&pool, GUILD).await.expect("guild deletion");
    assert_eq!(used_storage(&pool, MEMBER).await, 0);
}

#[tokio::test]
async fn bans_block_invites_and_list_their_moderator() {
    let pool = seeded().await;
    invites::insert(&pool, "ouverte", GUILD, OWNER)
        .await
        .expect("invite");
    let ban = moderation::ban(&pool, GUILD, STRANGER, OWNER, Some("spam"))
        .await
        .expect("ban")
        .expect("banned user");
    assert_eq!(ban.user.username, "carol");
    assert_eq!(ban.moderator_id, Some(OWNER));
    assert!(moderation::is_banned(&pool, GUILD, STRANGER)
        .await
        .expect("ban lookup"));
    assert!(invites::redeem(&pool, "ouverte", STRANGER)
        .await
        .expect("redeem")
        .is_none());
    let again = moderation::ban(&pool, GUILD, STRANGER, MEMBER, None)
        .await
        .expect("second ban")
        .expect("still banned");
    assert_eq!(again.moderator_id, Some(MEMBER));
    assert_eq!(again.reason, None);
    let listed = moderation::bans(&pool, GUILD).await.expect("ban list");
    assert_eq!(listed.len(), 1);
    assert!(moderation::unban(&pool, GUILD, STRANGER)
        .await
        .expect("unban"));
    assert!(!moderation::unban(&pool, GUILD, STRANGER)
        .await
        .expect("second unban"));
    let redeemed = invites::redeem(&pool, "ouverte", STRANGER)
        .await
        .expect("redeem after unban")
        .expect("joined");
    assert_eq!(redeemed.entry, super::admission::Entry::Joined);
}

#[tokio::test]
async fn timeouts_are_stored_per_member_and_listed_while_active() {
    let pool = seeded().await;
    assert!(moderation::set_timeout(&pool, GUILD, MEMBER, Some(2_000))
        .await
        .expect("timeout"));
    assert!(
        !moderation::set_timeout(&pool, GUILD, STRANGER, Some(2_000))
            .await
            .expect("stranger")
    );
    assert_eq!(
        moderation::timeout_of(&pool, GUILD, MEMBER)
            .await
            .expect("lookup"),
        Some(Some(2_000))
    );
    assert_eq!(
        moderation::timeout_of(&pool, GUILD, STRANGER)
            .await
            .expect("lookup"),
        None
    );
    let active = moderation::active_timeouts(&pool, GUILD, 1_000)
        .await
        .expect("active");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].user_id, MEMBER);
    assert!(moderation::active_timeouts(&pool, GUILD, 2_000)
        .await
        .expect("expired")
        .is_empty());
    assert!(moderation::set_timeout(&pool, GUILD, MEMBER, None)
        .await
        .expect("lift"));
    assert_eq!(
        moderation::timeout_of(&pool, GUILD, MEMBER)
            .await
            .expect("lookup"),
        Some(None)
    );
}

#[tokio::test]
async fn audit_entries_are_filtered_and_paged_newest_first() {
    let pool = seeded().await;
    let entry = |id: u64, actor: UserId, action: AuditActionType| AuditLogEntry {
        id: Snowflake::from_u64(id),
        guild_id: GUILD,
        actor_id: Some(actor),
        target_id: Some(STRANGER),
        action_type: action,
        changes: Some(serde_json::json!({ "n": id })),
        reason: Some(format!("motif {id}")),
        created_at: 0,
    };
    for (id, actor, action) in [
        (901, OWNER, AuditActionType::MemberKick),
        (902, MEMBER, AuditActionType::MessageDelete),
        (903, OWNER, AuditActionType::MemberBanAdd),
        (904, OWNER, AuditActionType::MemberKick),
    ] {
        let stored = moderation::record(&pool, &entry(id, actor, action))
            .await
            .expect("audit entry");
        assert!(stored.created_at > 0);
    }
    let all = moderation::audit_log(&pool, GUILD, &AuditLogQuery::default(), false)
        .await
        .expect("audit log");
    let ids: Vec<u64> = all.iter().map(|entry| entry.id.as_u64()).collect();
    assert_eq!(ids, [904, 903, 902, 901]);
    assert_eq!(all[0].changes, Some(serde_json::json!({ "n": 904 })));
    let kicks = moderation::audit_log(
        &pool,
        GUILD,
        &AuditLogQuery {
            action_type: Some(AuditActionType::MemberKick),
            ..AuditLogQuery::default()
        },
        false,
    )
    .await
    .expect("kicks");
    assert_eq!(kicks.len(), 2);
    let by_member = moderation::audit_log(
        &pool,
        GUILD,
        &AuditLogQuery {
            actor_id: Some(MEMBER),
            ..AuditLogQuery::default()
        },
        false,
    )
    .await
    .expect("member actions");
    assert_eq!(by_member.len(), 1);
    let aimed = |target: UserId| AuditLogQuery {
        target_id: Some(target),
        ..AuditLogQuery::default()
    };
    let at_stranger = moderation::audit_log(&pool, GUILD, &aimed(STRANGER), false)
        .await
        .expect("entries about the stranger");
    assert_eq!(at_stranger.len(), 4);
    let at_owner = moderation::audit_log(&pool, GUILD, &aimed(OWNER), false)
        .await
        .expect("entries about the owner");
    assert!(at_owner.is_empty());
    let page = moderation::audit_log(
        &pool,
        GUILD,
        &AuditLogQuery {
            before: Some(Snowflake::from_u64(903)),
            limit: Some(1),
            ..AuditLogQuery::default()
        },
        false,
    )
    .await
    .expect("page");
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, Snowflake::from_u64(902));
    let named = moderation::users_named(&pool, &[OWNER, STRANGER])
        .await
        .expect("users");
    assert_eq!(named.len(), 2);
}

#[tokio::test]
async fn reports_move_between_open_resolved_and_dismissed() {
    let pool = seeded().await;
    let report = moderation::file_report(
        &pool,
        &NewReport {
            id: Snowflake::from_u64(950),
            guild_id: GUILD,
            reporter_id: MEMBER,
            target_user_id: Some(OWNER),
            target_message_id: Some(MessageId::from_u64(42)),
            channel_id: Some(GENERAL),
            message_content: Some("contenu"),
            message_spoiler: false,
            reason: "insulte",
        },
    )
    .await
    .expect("report");
    assert_eq!(report.status, ReportStatus::Open);
    assert_eq!(report.resolved_by, None);
    let open = moderation::reports(&pool, Some(GUILD), Some(ReportStatus::Open))
        .await
        .expect("open reports");
    assert_eq!(open.len(), 1);
    assert_eq!(moderation::open_reports(&pool).await.expect("count"), 1);
    let resolved =
        moderation::set_report_status(&pool, GUILD, report.id, ReportStatus::Resolved, OWNER)
            .await
            .expect("resolve")
            .expect("known report");
    assert_eq!(resolved.resolved_by, Some(OWNER));
    assert!(resolved.resolved_at.is_some());
    assert!(
        moderation::reports(&pool, Some(GUILD), Some(ReportStatus::Open))
            .await
            .expect("open reports")
            .is_empty()
    );
    let reopened =
        moderation::set_report_status(&pool, GUILD, report.id, ReportStatus::Open, OWNER)
            .await
            .expect("reopen")
            .expect("known report");
    assert_eq!(reopened.resolved_by, None);
    assert!(moderation::set_report_status(
        &pool,
        GuildId::from_u64(999),
        report.id,
        ReportStatus::Dismissed,
        OWNER
    )
    .await
    .expect("other guild")
    .is_none());
    assert_eq!(
        moderation::reports(&pool, None, None)
            .await
            .expect("all reports")
            .len(),
        1
    );
    guilds::delete(&pool, GUILD).await.expect("guild deletion");
    assert!(moderation::reports(&pool, None, None)
        .await
        .expect("reports after deletion")
        .is_empty());
}

#[tokio::test]
async fn members_with_a_permission_include_the_owner_and_role_holders() {
    let pool = seeded().await;
    guilds::add_member(&pool, GUILD, STRANGER)
        .await
        .expect("stranger joins");
    let holders = guilds::members_with(&pool, GUILD, Permissions::VIEW_AUDIT_LOG)
        .await
        .expect("holders");
    assert_eq!(holders, [OWNER]);
    let auditors = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Audit".into(),
        permissions: Permissions::VIEW_AUDIT_LOG,
        position: 1,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &auditors).await.expect("role");
    roles::assign(&pool, GUILD, MEMBER, MODERATORS)
        .await
        .expect("assign");
    let holders = guilds::members_with(&pool, GUILD, Permissions::VIEW_AUDIT_LOG)
        .await
        .expect("holders");
    assert_eq!(holders, [OWNER, MEMBER]);
    let everyone = guilds::members_with(&pool, GUILD, Permissions::VIEW_CHANNEL)
        .await
        .expect("everyone");
    assert_eq!(everyone, [OWNER, MEMBER, STRANGER]);
}

#[tokio::test]
async fn bulk_deletion_and_author_purge_remove_only_their_messages() {
    let pool = seeded().await;
    for id in 1_000..1_004 {
        post(&pool, id, MEMBER, &[]).await;
    }
    post(&pool, 1_004, OWNER, &[]).await;
    let purged = messages::soft_delete_many(
        &pool,
        GENERAL,
        &[
            MessageId::from_u64(1_000),
            MessageId::from_u64(1_001),
            MessageId::from_u64(77),
        ],
    )
    .await
    .expect("bulk delete");
    assert_eq!(purged.count(), 2);
    assert_eq!(purged.channels[0].0, GENERAL);
    let none = messages::purge_author(&pool, GUILD, MEMBER, 0)
        .await
        .expect("empty window");
    assert_eq!(none.count(), 0);
    let purged = messages::purge_author(&pool, GUILD, MEMBER, 3_600)
        .await
        .expect("purge");
    let ids: Vec<u64> = purged.channels[0].1.iter().map(|id| id.as_u64()).collect();
    assert_eq!(ids, [1_002, 1_003]);
    assert!(messages::get(&pool, MessageId::from_u64(1_004))
        .await
        .expect("owner message")
        .is_some());
}

#[tokio::test]
async fn author_purge_keeps_messages_older_than_the_window() {
    let pool = seeded().await;
    for id in 2_000..2_003 {
        post(&pool, id, MEMBER, &[]).await;
    }
    sqlx::query("UPDATE messages SET created_at = datetime('now', '-2 hours') WHERE id = ?")
        .bind(2_000_i64)
        .execute(&pool)
        .await
        .expect("backdate");
    sqlx::query("UPDATE messages SET created_at = datetime('now', '-30 minutes') WHERE id = ?")
        .bind(2_001_i64)
        .execute(&pool)
        .await
        .expect("half an hour ago");
    let purged = messages::purge_author(&pool, GUILD, MEMBER, 3_600)
        .await
        .expect("purge");
    let ids: Vec<u64> = purged.channels[0].1.iter().map(|id| id.as_u64()).collect();
    assert_eq!(ids, [2_001, 2_002]);
    assert!(messages::get(&pool, MessageId::from_u64(2_000))
        .await
        .expect("old message")
        .is_some());
    let wider = messages::purge_author(&pool, GUILD, MEMBER, 86_400)
        .await
        .expect("wider purge");
    let ids: Vec<u64> = wider.channels[0].1.iter().map(|id| id.as_u64()).collect();
    assert_eq!(ids, [2_000]);
}

#[tokio::test]
async fn sessions_can_be_revoked_except_one_and_purged() {
    let pool = seeded().await;
    for (id, token) in [(1, "a"), (2, "b"), (3, "c")] {
        open_session(&pool, id, token, MEMBER, FAR_FUTURE).await;
    }
    open_session(&pool, 4, "vieux", MEMBER, LONG_AGO).await;
    assert_eq!(
        sessions::revoke_others(&pool, MEMBER, "a")
            .await
            .expect("revoke others"),
        2
    );
    assert_eq!(
        sessions::user_id_for_token(&pool, "a").await.expect("kept"),
        Some(MEMBER)
    );
    assert_eq!(
        sessions::user_id_for_token(&pool, "b")
            .await
            .expect("revoked"),
        None
    );
    assert_eq!(sessions::purge_expired(&pool).await.expect("purge"), 3);
    instance::update_admin_user(
        &pool,
        MEMBER,
        &AdminUserPatch {
            is_disabled: Some(true),
            ..AdminUserPatch::default()
        },
    )
    .await
    .expect("disable")
    .expect("known user");
    assert_eq!(
        sessions::user_id_for_token(&pool, "a")
            .await
            .expect("disabled"),
        None
    );
    assert_eq!(sessions::revoke_all(&pool, MEMBER).await.expect("all"), 1);
}

#[tokio::test]
async fn settings_invites_and_admin_flags_round_trip() {
    let pool = seeded().await;
    let settings = InstanceSettings {
        registration_mode: RegistrationMode::InviteOnly,
        default_storage_quota_bytes: Some(1_000_000),
        max_file_bytes: 2_048,
        max_guilds_per_user: Some(2),
        pending_upload_retention_hours: 6,
        message_retention_days: Some(365),
        attachment_retention_days: None,
        audit_log_retention_days: Some(90),
        instance_storage_quota_bytes: Some(50_000_000),
        link_previews_enabled: false,
    };
    instance::save_settings(&pool, &settings)
        .await
        .expect("save");
    assert_eq!(instance::settings(&pool).await.expect("load"), settings);
    let cleared = InstanceSettings {
        default_storage_quota_bytes: None,
        max_guilds_per_user: None,
        instance_storage_quota_bytes: None,
        ..settings
    };
    instance::save_settings(&pool, &cleared)
        .await
        .expect("clear");
    assert_eq!(instance::settings(&pool).await.expect("reload"), cleared);

    instance::create_invite(&pool, "code-1", Some(OWNER), Some(1), None)
        .await
        .expect("instance invite");
    assert_eq!(
        instance::register_with_invite(
            &pool,
            "code-1",
            &users::NewAccount {
                id: UserId::from_u64(10),
                username: "dave",
                password_hash: "hash",
                protected: false
            },
            1_000
        )
        .await
        .expect("first registration"),
        instance::InviteRegistration::Registered
    );
    assert_eq!(
        instance::register_with_invite(
            &pool,
            "code-1",
            &users::NewAccount {
                id: UserId::from_u64(11),
                username: "erin",
                password_hash: "hash",
                protected: false
            },
            1_000
        )
        .await
        .expect("exhausted invite"),
        instance::InviteRegistration::Refused
    );
    instance::create_invite(&pool, "code-2", Some(OWNER), None, Some(500))
        .await
        .expect("expiring invite");
    assert_eq!(
        instance::register_with_invite(
            &pool,
            "code-2",
            &users::NewAccount {
                id: UserId::from_u64(12),
                username: "frank",
                password_hash: "hash",
                protected: false
            },
            1_000
        )
        .await
        .expect("expired invite"),
        instance::InviteRegistration::Refused
    );
    assert!(users::find_by_id(&pool, UserId::from_u64(11))
        .await
        .expect("lookup")
        .is_none());
    let listed = instance::invites(&pool).await.expect("invites");
    assert_eq!(listed.len(), 2);
    assert!(instance::revoke_invite(&pool, "code-2")
        .await
        .expect("revoke"));

    assert_eq!(
        instance::set_admin_by_username(&pool, "BOB", true)
            .await
            .expect("promote"),
        Some(MEMBER)
    );
    assert_eq!(
        instance::set_admin_by_username(&pool, "personne", true)
            .await
            .expect("unknown"),
        None
    );
    let listed = instance::admin_users(&pool, Some("bo"), 50, 0)
        .await
        .expect("search");
    assert_eq!(listed.len(), 1);
    assert!(listed[0].is_instance_admin);
    let percent = instance::admin_users(&pool, Some("%"), 50, 0)
        .await
        .expect("escaped search");
    assert!(percent.is_empty());
    let quota = instance::update_admin_user(
        &pool,
        MEMBER,
        &AdminUserPatch {
            storage_quota_bytes: Some(Some(5_000)),
            ..AdminUserPatch::default()
        },
    )
    .await
    .expect("quota")
    .expect("known user");
    assert_eq!(quota.storage_quota_bytes, Some(5_000));
    let counts = instance::counts(&pool).await.expect("counts");
    assert_eq!(counts.users, 4);
    assert_eq!(counts.admins, 1);
    assert_eq!(counts.guilds, 1);
    assert_eq!(counts.channels, 2);
    assert!(counts.database_bytes > 0);
    let guilds = instance::admin_guilds(&pool).await.expect("guilds");
    assert_eq!(guilds.len(), 1);
    assert_eq!(guilds[0].members, 2);
    assert_eq!(
        guilds[0]
            .owner
            .as_ref()
            .map(|owner| owner.username.as_str()),
        Some("alice")
    );
}

#[tokio::test]
async fn deleting_an_account_keeps_messages_under_a_tombstone() {
    let pool = seeded().await;
    assert_eq!(
        instance::delete_account(&pool, OWNER, "deleted:1", "Utilisateur supprimé", 5)
            .await
            .expect("owner deletion"),
        AccountDeletion::OwnsGuilds
    );
    post(&pool, 1_100, MEMBER, &[]).await;
    attachments::insert_pending(&pool, &upload(1_200, MEMBER, 10))
        .await
        .expect("pending upload");
    open_session(&pool, 1, "jeton", MEMBER, FAR_FUTURE).await;
    let deleted = instance::delete_account(&pool, MEMBER, "deleted:2", "Utilisateur supprimé", 5)
        .await
        .expect("member deletion");
    let AccountDeletion::Deleted(deleted) = deleted else {
        panic!("deletion expected");
    };
    let DeletedAccount {
        guild_ids, stored, ..
    } = *deleted;
    assert_eq!(guild_ids, [GUILD]);
    assert_eq!(stored, ["1200"]);
    assert!(!guilds::is_member(&pool, GUILD, MEMBER)
        .await
        .expect("membership"));
    assert_eq!(
        sessions::user_id_for_token(&pool, "jeton")
            .await
            .expect("session"),
        None
    );
    let tombstone = users::find_by_id(&pool, MEMBER)
        .await
        .expect("lookup")
        .expect("tombstone kept");
    assert_eq!(tombstone.username, "deleted:2");
    assert_eq!(
        tombstone.display_name.as_deref(),
        Some("Utilisateur supprimé")
    );
    assert!(users::find_by_username(&pool, "bob")
        .await
        .expect("old name")
        .is_none());
    let kept = messages::get(&pool, MessageId::from_u64(1_100))
        .await
        .expect("message")
        .expect("kept message");
    assert_eq!(kept.author_id, MEMBER);
    let flags = instance::account(&pool, MEMBER)
        .await
        .expect("flags")
        .expect("known");
    assert!(flags.deleted && flags.is_disabled);
    assert_eq!(
        instance::delete_account(&pool, MEMBER, "deleted:2", "Utilisateur supprimé", 6)
            .await
            .expect("second deletion"),
        AccountDeletion::Unknown
    );
    users::insert(&pool, UserId::from_u64(20), "bob", "hash")
        .await
        .expect("name released");
}
