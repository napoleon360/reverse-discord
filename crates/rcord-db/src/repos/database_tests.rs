use super::admission::Entry;
use super::attachments::{AttachmentScope, StoredAttachment};
use super::dms::NewDmMessage;
use super::lot5_tests::undone;
use super::messages::NewMessage;
use super::reactions::{AddOutcome, Board, PinOutcome};
use super::{
    attachments, channels, dms, friends, guilds, invites, mentions, messages, reactions,
    read_states, roles, users, voice,
};
use crate::Db;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use rcord_proto::rest::{
    Channel, ChannelType, Guild, HistoryWindow, Message, Role, User, EVERYONE_ROLE_NAME,
};
use rcord_proto::social::{ChannelOverwrite, DmMessage, OverwriteTarget};
use rcord_proto::Permissions;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::str::FromStr;

const OWNER: UserId = UserId::from_u64(1);
const MEMBER: UserId = UserId::from_u64(2);
const STRANGER: UserId = UserId::from_u64(3);
const GUILD: GuildId = GuildId::from_u64(100);
const OTHER_GUILD: GuildId = GuildId::from_u64(200);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const LOBBY: ChannelId = ChannelId::from_u64(111);
const MODERATORS: RoleId = RoleId::from_u64(120);

const LEGACY_MIGRATIONS: [&str; 7] = [
    include_str!("../../migrations/0001_users.sql"),
    include_str!("../../migrations/0002_sessions.sql"),
    include_str!("../../migrations/0003_guilds_members_roles.sql"),
    include_str!("../../migrations/0004_channels.sql"),
    include_str!("../../migrations/0005_messages.sql"),
    include_str!("../../migrations/0006_attachments_invites.sql"),
    include_str!("../../migrations/0007_discord_features.sql"),
];
const EVERYONE_MIGRATION: &str = include_str!("../../migrations/0008_everyone_role.sql");
const LATER_COLUMNS: &str = "ALTER TABLE roles ADD COLUMN mentionable INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE messages ADD COLUMN thread_id INTEGER;
     ALTER TABLE users ADD COLUMN username_canonical TEXT;
     ALTER TABLE users ADD COLUMN is_bot INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE users ADD COLUMN is_system INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE dm_messages ADD COLUMN group_event TEXT;
     ALTER TABLE dm_recipients ADD COLUMN request_status TEXT;
     CREATE TABLE user_ignores (user_id INTEGER, target_user_id INTEGER);
     ALTER TABLE channels ADD COLUMN nsfw INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE roles ADD COLUMN color_secondary INTEGER;
     ALTER TABLE roles ADD COLUMN style TEXT NOT NULL DEFAULT 'solid';
     CREATE TABLE account_safety (user_id INTEGER, protected INTEGER, age_confirmed_at INTEGER);
     CREATE TABLE message_app_data (message_id INTEGER, personal_user_id INTEGER);
     CREATE TABLE dm_message_app_data (message_id INTEGER, personal_user_id INTEGER);";
const MESSAGING_MIGRATION: &str = include_str!("../../migrations/0009_j2_messaging.sql");

type LegacyAttachmentRow = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<String>,
    i64,
    Option<String>,
);
const DIRECT: ChannelId = ChannelId::from_u64(300);
const THUMBS_UP: &str = "👍";

async fn migrated() -> SqlitePool {
    Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool
}

async fn register(pool: &SqlitePool, id: UserId, username: &str) {
    users::insert(pool, id, username, "hash")
        .await
        .expect("user");
}

fn guild(id: GuildId, owner_id: UserId) -> Guild {
    Guild {
        id,
        name: format!("guilde-{id}"),
        owner_id,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
    }
}

async fn legacy_channel(pool: &SqlitePool, channel: &Channel) {
    sqlx::query(
        "INSERT INTO channels (id, guild_id, name, kind, parent_id, position)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(channel.id.as_u64() as i64)
    .bind(channel.guild_id.as_u64() as i64)
    .bind(&channel.name)
    .bind(channel.kind.as_str())
    .bind(channel.parent_id.map(|id| id.as_u64() as i64))
    .bind(channel.position)
    .execute(pool)
    .await
    .expect("channel of a schema older than 0021");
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
        summaries_disabled: false,
        permission_overwrites: Vec::new(),
        voice_encrypted: false,
        nsfw: false,
        public_web: false,
        adult_summaries: false,
    }
}

fn message(id: u64, channel_id: ChannelId, content: &str) -> Message {
    Message::plain(MessageId::from_u64(id), channel_id, OWNER, content)
}

fn upload(id: u64, uploader: UserId, thumb: Option<&str>) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(uploader),
        filename: format!("fichier-{id}.png"),
        stored_name: id.to_string(),
        content_type: Some("image/png".into()),
        size_bytes: 42,
        width: Some(640),
        height: Some(480),
        thumb_path: thumb.map(str::to_string),
        duration_ms: None,
        waveform: None,
        spoiler: false,
        sensitive: false,
        encrypted: false,
        animated: false,
        description: None,
    }
}

async fn send(pool: &SqlitePool, draft: &Message, files: &[u64], notified: &[UserId]) -> bool {
    let attachment_ids: Vec<AttachmentId> =
        files.iter().copied().map(AttachmentId::from_u64).collect();
    messages::create(
        pool,
        &NewMessage {
            message: draft,
            attachment_ids: &attachment_ids,
            notified,
        },
    )
    .await
    .expect("message creation")
}

async fn send_direct(pool: &SqlitePool, draft: &DmMessage, files: &[u64]) -> bool {
    let attachment_ids: Vec<AttachmentId> =
        files.iter().copied().map(AttachmentId::from_u64).collect();
    dms::create_message(
        pool,
        &NewDmMessage {
            message: draft,
            attachment_ids: &attachment_ids,
        },
    )
    .await
    .expect("direct message creation")
}

fn direct(id: u64, author: UserId, content: &str) -> DmMessage {
    DmMessage::plain(MessageId::from_u64(id), DIRECT, author, content)
}

async fn user(pool: &SqlitePool, id: UserId) -> User {
    users::find_by_id(pool, id)
        .await
        .expect("user lookup")
        .expect("known user")
}

async fn count(pool: &SqlitePool, table: &str) -> i64 {
    let (rows,) = sqlx::query_as::<_, (i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .expect("row count");
    rows
}

async fn seeded() -> SqlitePool {
    let pool = migrated().await;
    register(&pool, OWNER, "alice").await;
    register(&pool, MEMBER, "bob").await;
    register(&pool, STRANGER, "carol").await;
    let defaults = [
        channel(GENERAL, ChannelType::Text, 0),
        channel(LOBBY, ChannelType::Voice, 1),
    ];
    guilds::create(&pool, &guild(GUILD, OWNER), &defaults)
        .await
        .expect("guild");
    guilds::add_member(&pool, GUILD, MEMBER)
        .await
        .expect("member");
    pool
}

#[tokio::test]
async fn migration_0008_backfills_the_everyone_role_of_existing_guilds() {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("connection options")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("in-memory database");
    for script in LEGACY_MIGRATIONS {
        sqlx::raw_sql(script)
            .execute(&pool)
            .await
            .expect("legacy migration");
    }
    sqlx::raw_sql(LATER_COLUMNS)
        .execute(&pool)
        .await
        .expect("columns read by the current queries");
    register(&pool, OWNER, "alice").await;
    register(&pool, MEMBER, "bob").await;
    for (id, name) in [(GUILD, "HQ"), (OTHER_GUILD, "Annexe")] {
        sqlx::query("INSERT INTO guilds (id, name, owner_id) VALUES (?, ?, ?)")
            .bind(id.as_u64() as i64)
            .bind(name)
            .bind(OWNER.as_u64() as i64)
            .execute(&pool)
            .await
            .expect("legacy guild");
        for user_id in [OWNER, MEMBER] {
            sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
                .bind(id.as_u64() as i64)
                .bind(user_id.as_u64() as i64)
                .execute(&pool)
                .await
                .expect("legacy member");
        }
    }
    legacy_channel(&pool, &channel(GENERAL, ChannelType::Text, 0)).await;
    let moderators = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Modération".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 3,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &moderators)
        .await
        .expect("legacy role");
    let legacy_overwrite = ChannelOverwrite {
        channel_id: GENERAL,
        target_id: Snowflake::from_u64(GUILD.as_u64()),
        target_kind: OverwriteTarget::Role,
        allow: Permissions::empty(),
        deny: Permissions::SEND_MESSAGES,
    };
    roles::upsert_overwrite(&pool, &legacy_overwrite)
        .await
        .expect("legacy overwrite");
    assert_eq!(count(&pool, "roles").await, 1);

    for _ in 0..2 {
        sqlx::raw_sql(EVERYONE_MIGRATION)
            .execute(&pool)
            .await
            .expect("everyone migration");
        assert_eq!(count(&pool, "roles").await, 3);
    }

    let legacy_default = Permissions::everyone_default()
        - Permissions::USE_SOUNDBOARD
        - Permissions::USE_EXTERNAL_APPS;
    let legacy_everyone = |guild_id| Role {
        permissions: legacy_default,
        ..Role::everyone(guild_id)
    };
    for guild_id in [GUILD, OTHER_GUILD] {
        let everyone = roles::get(&pool, guild_id, Role::everyone_id(guild_id))
            .await
            .expect("role lookup")
            .expect("backfilled everyone role");
        assert_eq!(everyone, legacy_everyone(guild_id));
        assert_eq!(everyone.name, EVERYONE_ROLE_NAME);
        assert!(everyone.is_everyone());
    }
    let listed = roles::list(&pool, GUILD).await.expect("roles");
    assert_eq!(listed, [moderators, legacy_everyone(GUILD)]);

    let base = guilds::member_permissions(&pool, GUILD, MEMBER)
        .await
        .expect("member permissions");
    assert_eq!(base, legacy_default);
    let in_channel = roles::channel_permissions(&pool, GUILD, GENERAL, MEMBER)
        .await
        .expect("channel permissions")
        .expect("member access");
    assert_eq!(in_channel, legacy_default - Permissions::SEND_MESSAGES);
    assert_eq!(
        guilds::member_permissions(&pool, GUILD, OWNER)
            .await
            .expect("owner permissions"),
        Permissions::ADMINISTRATOR
    );
}

#[tokio::test]
async fn new_guilds_get_their_everyone_role_and_default_channels_atomically() {
    let pool = seeded().await;
    let listed = roles::list(&pool, GUILD).await.expect("roles");
    assert_eq!(listed, [Role::everyone(GUILD)]);
    let created = channels::list_guild(&pool, GUILD).await.expect("channels");
    assert_eq!(
        created.iter().map(|ch| ch.id).collect::<Vec<_>>(),
        [GENERAL, LOBBY]
    );
    assert_eq!(
        guilds::member_permissions(&pool, GUILD, MEMBER)
            .await
            .expect("member permissions"),
        Permissions::everyone_default()
    );

    let duplicate = guilds::create(
        &pool,
        &guild(OTHER_GUILD, OWNER),
        &[channel(GENERAL, ChannelType::Text, 0)],
    )
    .await;
    assert!(duplicate.is_err());
    undone(&pool).await;
    assert!(guilds::get(&pool, OTHER_GUILD)
        .await
        .expect("guild lookup")
        .is_none());
    assert!(roles::list(&pool, OTHER_GUILD)
        .await
        .expect("roles")
        .is_empty());

    assert!(!roles::delete(&pool, GUILD, Role::everyone_id(GUILD))
        .await
        .expect("everyone deletion"));
    assert!(
        !roles::assign(&pool, GUILD, MEMBER, Role::everyone_id(GUILD))
            .await
            .expect("everyone assignment")
    );
    assert_eq!(roles::list(&pool, GUILD).await.expect("roles").len(), 1);

    let read_only = Role {
        permissions: Permissions::VIEW_CHANNEL,
        ..Role::everyone(GUILD)
    };
    assert!(roles::update(&pool, &read_only).await.expect("update"));
    assert_eq!(
        guilds::member_permissions(&pool, GUILD, MEMBER)
            .await
            .expect("member permissions"),
        Permissions::VIEW_CHANNEL
    );
    assert_eq!(
        roles::channel_permissions(&pool, GUILD, GENERAL, MEMBER)
            .await
            .expect("channel permissions"),
        Some(Permissions::VIEW_CHANNEL)
    );
}

#[tokio::test]
async fn guild_updates_ownership_transfers_and_departures_touch_the_right_rows() {
    let pool = seeded().await;
    let renamed = guilds::update(&pool, GUILD, Some("Atelier"), None)
        .await
        .expect("rename")
        .expect("known guild");
    assert_eq!(renamed.name, "Atelier");
    assert_eq!(renamed.icon_url, None);
    let iconed = guilds::update(
        &pool,
        GUILD,
        None,
        Some(Some("https://cdn.example.org/a.png")),
    )
    .await
    .expect("icon")
    .expect("known guild");
    assert_eq!(iconed.name, "Atelier");
    assert_eq!(
        iconed.icon_url.as_deref(),
        Some("https://cdn.example.org/a.png")
    );
    assert_eq!(
        guilds::list_for_user(&pool, MEMBER).await.expect("guilds"),
        std::slice::from_ref(&iconed)
    );
    let cleared = guilds::update(&pool, GUILD, None, Some(None))
        .await
        .expect("icon removal")
        .expect("known guild");
    assert_eq!(cleared.icon_url, None);
    assert!(guilds::update(&pool, OTHER_GUILD, Some("Fantôme"), None)
        .await
        .expect("unknown guild")
        .is_none());

    assert!(guilds::transfer_ownership(&pool, GUILD, MEMBER, OWNER)
        .await
        .expect("transfer by a non-owner")
        .is_none());
    assert!(guilds::transfer_ownership(&pool, GUILD, OWNER, STRANGER)
        .await
        .expect("transfer to a non-member")
        .is_none());
    assert!(!guilds::remove_member(&pool, GUILD, OWNER)
        .await
        .expect("owner departure"));
    let transferred = guilds::transfer_ownership(&pool, GUILD, OWNER, MEMBER)
        .await
        .expect("transfer")
        .expect("new owner");
    assert_eq!(transferred.guild.owner_id, MEMBER);
    assert!(!transferred.released);
    assert_eq!(
        guilds::member_permissions(&pool, GUILD, MEMBER)
            .await
            .expect("new owner permissions"),
        Permissions::ADMINISTRATOR
    );
    assert_eq!(
        guilds::member_permissions(&pool, GUILD, OWNER)
            .await
            .expect("former owner permissions"),
        Permissions::everyone_default()
    );

    let helpers = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Aides".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 1,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &helpers).await.expect("role");
    assert!(roles::assign(&pool, GUILD, OWNER, MODERATORS)
        .await
        .expect("assignment"));
    for (target_id, target_kind) in [
        (OWNER, OverwriteTarget::Member),
        (MEMBER, OverwriteTarget::Member),
        (MODERATORS, OverwriteTarget::Role),
    ] {
        roles::upsert_overwrite(
            &pool,
            &ChannelOverwrite {
                channel_id: GENERAL,
                target_id,
                target_kind,
                allow: Permissions::empty(),
                deny: Permissions::ADD_REACTIONS,
            },
        )
        .await
        .expect("overwrite");
    }

    assert!(!guilds::remove_member(&pool, GUILD, STRANGER)
        .await
        .expect("stranger departure"));
    assert!(guilds::remove_member(&pool, GUILD, OWNER)
        .await
        .expect("departure"));
    assert!(!guilds::is_member(&pool, GUILD, OWNER)
        .await
        .expect("membership"));
    assert!(roles::member_roles(&pool, GUILD)
        .await
        .expect("assignments")
        .is_empty());
    let remaining: Vec<Snowflake> = roles::overwrites(&pool, GENERAL)
        .await
        .expect("overwrites")
        .into_iter()
        .map(|overwrite| overwrite.target_id)
        .collect();
    assert_eq!(remaining, [MODERATORS, MEMBER]);
    assert!(!guilds::remove_member(&pool, GUILD, MEMBER)
        .await
        .expect("new owner departure"));
}

#[tokio::test]
async fn channels_are_repositioned_and_deleted_with_their_messages_and_index() {
    let pool = seeded().await;
    assert_eq!(
        channels::next_position(&pool, GUILD)
            .await
            .expect("position"),
        2
    );
    assert_eq!(
        channels::next_position(&pool, OTHER_GUILD)
            .await
            .expect("position"),
        0
    );
    let category = Channel {
        name: "Projets".into(),
        ..channel(ChannelId::from_u64(112), ChannelType::Category, 2)
    };
    channels::insert(&pool, &category).await.expect("category");

    let renamed = Channel {
        name: "annonces".into(),
        parent_id: Some(category.id),
        position: 5,
        ..channel(GENERAL, ChannelType::Text, 0)
    };
    assert!(channels::update(&pool, &renamed).await.expect("update"));
    assert_eq!(
        channels::get(&pool, GENERAL).await.expect("channel"),
        Some(renamed.clone())
    );
    let foreign = Channel {
        guild_id: OTHER_GUILD,
        ..renamed.clone()
    };
    assert!(!channels::update(&pool, &foreign)
        .await
        .expect("foreign update"));

    let layout = [
        Channel {
            position: 0,
            ..category.clone()
        },
        Channel {
            position: 0,
            parent_id: Some(category.id),
            ..channel(LOBBY, ChannelType::Voice, 1)
        },
        Channel {
            position: 1,
            ..renamed.clone()
        },
    ];
    channels::apply_layout(&pool, &layout)
        .await
        .expect("layout");
    let ordered = channels::list_guild(&pool, GUILD).await.expect("channels");
    assert_eq!(
        ordered
            .iter()
            .map(|ch| (ch.id, ch.position, ch.parent_id))
            .collect::<Vec<_>>(),
        [
            (LOBBY, 0, Some(category.id)),
            (category.id, 0, None),
            (GENERAL, 1, Some(category.id)),
        ]
    );

    for (id, content) in [(500, "une licorne passe"), (501, "rien à signaler")] {
        messages::insert(&pool, &message(id, GENERAL, content))
            .await
            .expect("message");
    }
    for (id, thumb) in [(600, Some("600_tj")), (601, None)] {
        attachments::insert_pending(&pool, &upload(id, OWNER, thumb))
            .await
            .expect("attachment");
    }
    assert!(
        send(
            &pool,
            &message(502, GENERAL, "avec fichiers"),
            &[600, 601],
            &[]
        )
        .await
    );
    assert_eq!(count(&pool, "messages_fts").await, 3);

    assert!(channels::delete(&pool, category.id)
        .await
        .expect("category deletion")
        .expect("known category")
        .is_empty());
    let detached = channels::list_guild(&pool, GUILD).await.expect("channels");
    assert!(detached.iter().all(|ch| ch.parent_id.is_none()));
    assert_eq!(detached.len(), 2);

    let stored = channels::delete(&pool, GENERAL)
        .await
        .expect("channel deletion")
        .expect("known channel");
    assert_eq!(stored, ["600", "600_tj", "601"]);
    assert_eq!(count(&pool, "messages").await, 0);
    assert_eq!(count(&pool, "messages_fts").await, 0);
    assert_eq!(count(&pool, "attachments").await, 0);
    assert_eq!(count(&pool, "channel_read_states").await, 0);
    assert!(channels::delete(&pool, GENERAL)
        .await
        .expect("repeated deletion")
        .is_none());
}

#[tokio::test]
async fn deleting_a_guild_removes_everything_it_owns() {
    let pool = seeded().await;
    guilds::create(&pool, &guild(OTHER_GUILD, MEMBER), &[])
        .await
        .expect("second guild");
    attachments::insert_pending(&pool, &upload(600, OWNER, None))
        .await
        .expect("attachment");
    assert!(
        send(
            &pool,
            &message(500, GENERAL, "à supprimer"),
            &[600],
            &[MEMBER]
        )
        .await
    );
    invites::insert_with_limits(&pool, "code-ouvert", GUILD, OWNER, None, None)
        .await
        .expect("invite");
    roles::upsert_overwrite(
        &pool,
        &ChannelOverwrite {
            channel_id: GENERAL,
            target_id: Role::everyone_id(GUILD),
            target_kind: OverwriteTarget::Role,
            allow: Permissions::empty(),
            deny: Permissions::SEND_MESSAGES,
        },
    )
    .await
    .expect("overwrite");

    let stored = guilds::delete(&pool, GUILD)
        .await
        .expect("guild deletion")
        .expect("known guild");
    assert_eq!(stored, ["600"]);
    assert!(guilds::delete(&pool, GUILD)
        .await
        .expect("repeated deletion")
        .is_none());
    for table in [
        "messages",
        "messages_fts",
        "attachments",
        "channels",
        "channel_overwrites",
        "invites",
        "member_roles",
        "channel_read_states",
        "message_mentions",
    ] {
        assert_eq!(count(&pool, table).await, 0, "{table}");
    }
    assert_eq!(count(&pool, "guilds").await, 1);
    assert_eq!(count(&pool, "guild_members").await, 1);
    assert_eq!(
        roles::list(&pool, OTHER_GUILD).await.expect("roles"),
        [Role::everyone(OTHER_GUILD)]
    );
    assert!(guilds::list_for_user(&pool, OWNER)
        .await
        .expect("guilds")
        .is_empty());
    assert_eq!(count(&pool, "users").await, 3);
}

#[tokio::test]
async fn invites_are_listed_while_usable_and_can_be_revoked() {
    let pool = seeded().await;
    invites::insert_with_limits(&pool, "limitee", GUILD, OWNER, Some(1), Some(3_600))
        .await
        .expect("limited invite");
    invites::insert_with_limits(&pool, "ouverte", GUILD, MEMBER, None, None)
        .await
        .expect("open invite");
    invites::insert_with_limits(&pool, "expiree", GUILD, OWNER, None, Some(3_600))
        .await
        .expect("expiring invite");
    sqlx::query("UPDATE invites SET expires_at = datetime('now', '-1 seconds') WHERE code = ?")
        .bind("expiree")
        .execute(&pool)
        .await
        .expect("expiry");

    let codes = |listed: Vec<rcord_proto::rest::InviteInfo>| {
        let mut codes: Vec<String> = listed.into_iter().map(|invite| invite.code).collect();
        codes.sort();
        codes
    };
    let all = invites::list_active(&pool, GUILD, None)
        .await
        .expect("all invites");
    let limited = all
        .iter()
        .find(|invite| invite.code == "limitee")
        .expect("limited invite")
        .clone();
    assert_eq!(limited.inviter_id, OWNER);
    assert_eq!(limited.max_uses, Some(1));
    assert_eq!(limited.uses, 0);
    assert_eq!(
        limited.expires_at.map(|expiry| expiry - limited.created_at),
        Some(3_600)
    );
    assert_eq!(codes(all), ["limitee", "ouverte"]);
    assert_eq!(
        codes(
            invites::list_active(&pool, GUILD, Some(MEMBER))
                .await
                .expect("own invites")
        ),
        ["ouverte"]
    );
    assert!(invites::list_active(&pool, OTHER_GUILD, None)
        .await
        .expect("other guild")
        .is_empty());

    let usable = invites::resolve(&pool, "limitee")
        .await
        .expect("usable lookup")
        .expect("usable invite");
    assert!(usable.usable && !usable.is_vanity());
    assert_eq!(usable.invite, Some(limited));
    assert!(invites::resolve(&pool, "expiree")
        .await
        .expect("unusable lookup")
        .is_some_and(|door| !door.usable));
    assert!(invites::resolve(&pool, "inconnue")
        .await
        .expect("unknown lookup")
        .is_none());
    assert!(!guilds::member_ids(&pool, GUILD)
        .await
        .expect("members")
        .contains(&STRANGER));

    let first = invites::redeem(&pool, "limitee", STRANGER)
        .await
        .expect("redeem")
        .expect("usable invite");
    assert_eq!(first.entry, Entry::Joined);
    assert_eq!(first.guild_id, GUILD);
    assert!(invites::resolve(&pool, "limitee")
        .await
        .expect("exhausted lookup")
        .is_some_and(|door| !door.usable));
    assert!(guilds::member_ids(&pool, GUILD)
        .await
        .expect("members")
        .contains(&STRANGER));
    assert!(guilds::member_ids(&pool, OTHER_GUILD)
        .await
        .expect("other members")
        .iter()
        .all(|member| *member != STRANGER));
    assert!(invites::redeem(&pool, "limitee", OWNER)
        .await
        .expect("exhausted invite")
        .is_none());
    let again = invites::redeem(&pool, "ouverte", STRANGER)
        .await
        .expect("redeem")
        .expect("usable invite");
    assert_eq!(again.entry, Entry::Already);
    assert!(invites::redeem(&pool, "expiree", STRANGER)
        .await
        .expect("expired invite")
        .is_none());
    assert_eq!(
        codes(
            invites::list_active(&pool, GUILD, None)
                .await
                .expect("usable invites")
        ),
        ["ouverte"]
    );

    assert!(invites::find(&pool, GUILD, "expiree")
        .await
        .expect("lookup")
        .is_some());
    assert!(invites::find(&pool, OTHER_GUILD, "ouverte")
        .await
        .expect("foreign lookup")
        .is_none());
    assert!(!invites::delete(&pool, OTHER_GUILD, "ouverte")
        .await
        .expect("foreign revocation"));
    assert!(invites::delete(&pool, GUILD, "ouverte")
        .await
        .expect("revocation"));
    assert!(!invites::delete(&pool, GUILD, "ouverte")
        .await
        .expect("repeated revocation"));
    assert!(invites::redeem(&pool, "ouverte", OWNER)
        .await
        .expect("revoked invite")
        .is_none());
}

fn ids_of(listed: &[Message]) -> Vec<u64> {
    listed.iter().map(|message| message.id.as_u64()).collect()
}

async fn channel_state(pool: &SqlitePool, user_id: UserId) -> rcord_proto::social::ReadState {
    read_states::channel(pool, user_id, GENERAL)
        .await
        .expect("read state lookup")
        .expect("text channel state")
}

async fn direct_state(pool: &SqlitePool, user_id: UserId) -> rcord_proto::social::ReadState {
    read_states::dm(pool, user_id, DIRECT)
        .await
        .expect("read state lookup")
        .expect("recipient state")
}

#[tokio::test]
async fn migration_0009_keeps_attachments_and_marks_existing_history_as_read() {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("connection options")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("in-memory database");
    for script in LEGACY_MIGRATIONS {
        sqlx::raw_sql(script)
            .execute(&pool)
            .await
            .expect("legacy migration");
    }
    sqlx::raw_sql(LATER_COLUMNS)
        .execute(&pool)
        .await
        .expect("columns read by the current queries");
    sqlx::raw_sql(EVERYONE_MIGRATION)
        .execute(&pool)
        .await
        .expect("everyone migration");
    register(&pool, OWNER, "alice").await;
    register(&pool, MEMBER, "bob").await;
    guilds::create(&pool, &guild(GUILD, OWNER), &[])
        .await
        .expect("legacy guild");
    for legacy in [
        channel(GENERAL, ChannelType::Text, 0),
        channel(LOBBY, ChannelType::Voice, 1),
    ] {
        legacy_channel(&pool, &legacy).await;
    }
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(GUILD.as_u64() as i64)
        .bind(MEMBER.as_u64() as i64)
        .execute(&pool)
        .await
        .expect("legacy member");
    sqlx::raw_sql(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (500, 110, 1, 'ancien message');
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (501, 110, 2, 'ancienne réponse');
         INSERT INTO attachments (id, message_id, filename, stored_name, content_type, size_bytes)
         VALUES (600, 500, 'plan.html', '600', 'text/html', 42);
         INSERT INTO dm_channels (id, is_group) VALUES (300, 0);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (700, 300, 1, 'coucou');",
    )
    .execute(&pool)
    .await
    .expect("legacy rows");

    sqlx::raw_sql(MESSAGING_MIGRATION)
        .execute(&pool)
        .await
        .expect("messaging migration");

    let kept = sqlx::query_as::<_, LegacyAttachmentRow>(
        "SELECT message_id, dm_message_id, uploader_id, filename, stored_name, content_type,
                size_bytes, thumb_path
         FROM attachments WHERE id = 600",
    )
    .fetch_one(&pool)
    .await
    .expect("migrated attachment");
    assert_eq!(
        kept,
        (
            Some(500),
            None,
            Some(OWNER.as_u64() as i64),
            "plan.html".to_string(),
            "600".to_string(),
            None,
            42,
            None,
        )
    );
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(600))
            .await
            .expect("scope"),
        Some(AttachmentScope::Channel {
            guild_id: GUILD,
            channel_id: GENERAL,
        })
    );
    assert_eq!(count(&pool, "messages_fts").await, 2);

    assert_eq!(
        count(
            &pool,
            "messages WHERE id = 500 AND deleted = 0 AND mention_everyone = 0"
        )
        .await,
        1
    );
    for user_id in [OWNER, MEMBER] {
        let mut states = read_states::channels(&pool, user_id, &[GENERAL, LOBBY])
            .await
            .expect("channel states");
        assert_eq!(
            states.len(),
            2,
            "voice channels keep the read state of their chat"
        );
        let voice = states.remove(1);
        assert_eq!(voice.channel_id, LOBBY);
        assert_eq!(voice.last_message_id, None);
        assert_eq!(states[0].channel_id, GENERAL);
        assert_eq!(states[0].guild_id, Some(GUILD));
        assert_eq!(states[0].last_message_id, Some(MessageId::from_u64(501)));
        assert_eq!(
            states[0].last_read_message_id,
            Some(MessageId::from_u64(501))
        );
        assert_eq!(states[0].mention_count, 0);
        assert!(!states[0].is_unread());

        let direct = read_states::dms(&pool, user_id).await.expect("dm states");
        assert_eq!(direct.len(), 1);
        assert_eq!(direct[0].channel_id, DIRECT);
        assert_eq!(direct[0].guild_id, None);
        assert_eq!(direct[0].last_message_id, Some(MessageId::from_u64(700)));
        assert_eq!(direct[0].unread_count, 0);
        assert!(!direct[0].is_unread());
    }
    assert_eq!(
        count(
            &pool,
            "dm_messages WHERE id = 700 AND deleted = 0 AND reply_to_id IS NULL
                 AND pinned = 0 AND mention_everyone = 0"
        )
        .await,
        1
    );

    sqlx::query(
        "INSERT INTO attachments
             (id, uploader_id, filename, stored_name, content_type, size_bytes, width, height, thumb_path)
         VALUES (601, ?, 'fichier-601.png', '601', 'image/png', 42, 640, 480, '601_tj')",
    )
    .bind(MEMBER.as_u64() as i64)
    .execute(&pool)
    .await
    .expect("pending upload after the migration");
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(601))
            .await
            .expect("scope"),
        Some(AttachmentScope::Pending(Some(MEMBER)))
    );
}

#[tokio::test]
async fn messages_carry_mentions_attachments_and_read_states() {
    let pool = seeded().await;
    let moderators = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Modération".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 3,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &moderators).await.expect("role");
    attachments::insert_pending(&pool, &upload(600, OWNER, Some("600_tj")))
        .await
        .expect("own upload");
    attachments::insert_pending(&pool, &upload(601, MEMBER, None))
        .await
        .expect("foreign upload");
    let bob = user(&pool, MEMBER).await;
    let first = Message {
        mentions: vec![bob.clone()],
        mention_roles: vec![MODERATORS],
        ..message(500, GENERAL, "salut <@2> <@&120>")
    };

    assert!(!send(&pool, &first, &[601], &[MEMBER]).await);
    assert!(messages::get(&pool, first.id)
        .await
        .expect("lookup")
        .is_none());
    assert_eq!(count(&pool, "channel_read_states").await, 0);
    assert_eq!(count(&pool, "message_mentions").await, 0);

    assert!(send(&pool, &first, &[600], &[MEMBER]).await);
    assert!(!send(&pool, &message(501, GENERAL, "encore"), &[600], &[]).await);

    let mut listed = messages::history(&pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(ids_of(&listed), [500]);
    mentions::attach(&pool, &mut listed)
        .await
        .expect("mentions");
    assert_eq!(listed[0].mentions, std::slice::from_ref(&bob));
    assert_eq!(listed[0].mention_roles, [MODERATORS]);
    let files = attachments::for_messages(&pool, &[first.id])
        .await
        .expect("attachments");
    let linked = &files[&first.id];
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].id, AttachmentId::from_u64(600));
    assert_eq!(linked[0].message_id, Some(first.id));
    assert_eq!(linked[0].thumb_path.as_deref(), Some("600_tj"));
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(600))
            .await
            .expect("scope"),
        Some(AttachmentScope::Channel {
            guild_id: GUILD,
            channel_id: GENERAL,
        })
    );
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(601))
            .await
            .expect("scope"),
        Some(AttachmentScope::Pending(Some(MEMBER)))
    );

    let states = read_states::channels(&pool, MEMBER, &[GENERAL, LOBBY])
        .await
        .expect("states");
    assert_eq!(states.len(), 2);
    assert_eq!(states[1].channel_id, LOBBY);
    assert_eq!(states[1].last_message_id, None);
    assert_eq!(states[0].last_message_id, Some(first.id));
    assert_eq!(states[0].last_read_message_id, None);
    assert_eq!(states[0].mention_count, 1);
    assert!(states[0].is_unread());
    let author = channel_state(&pool, OWNER).await;
    assert_eq!(author.last_read_message_id, Some(first.id));
    assert_eq!(author.mention_count, 0);
    assert!(!author.is_unread());

    let second = Message {
        mentions: vec![bob.clone()],
        ..message(502, GENERAL, "re <@2>")
    };
    assert!(send(&pool, &second, &[], &[MEMBER]).await);
    assert_eq!(channel_state(&pool, MEMBER).await.mention_count, 2);

    read_states::ack_channel(&pool, MEMBER, GENERAL, Some(first.id))
        .await
        .expect("partial ack");
    let partial = channel_state(&pool, MEMBER).await;
    assert_eq!(partial.last_read_message_id, Some(first.id));
    assert_eq!(partial.mention_count, 1);
    assert!(partial.is_unread());
    read_states::ack_channel(&pool, MEMBER, GENERAL, None)
        .await
        .expect("full ack");
    assert!(!channel_state(&pool, MEMBER).await.is_unread());
    read_states::ack_channel(&pool, MEMBER, GENERAL, Some(MessageId::from_u64(9_999)))
        .await
        .expect("ack beyond the newest message");
    assert_eq!(
        channel_state(&pool, MEMBER).await.last_read_message_id,
        Some(second.id)
    );

    let edited = Message {
        content: "plus personne".into(),
        mentions: Vec::new(),
        mention_roles: Vec::new(),
        mention_everyone: true,
        ..first.clone()
    };
    assert!(messages::edit(&pool, &edited).await.expect("edit"));
    let mut reloaded = vec![messages::get(&pool, first.id)
        .await
        .expect("lookup")
        .expect("edited message")];
    mentions::attach(&pool, &mut reloaded)
        .await
        .expect("mentions");
    assert!(reloaded[0].edited);
    assert!(reloaded[0].mention_everyone);
    assert_eq!(reloaded[0].content, "plus personne");
    assert!(reloaded[0].mentions.is_empty());
    assert!(reloaded[0].mention_roles.is_empty());

    let third = Message {
        mentions: vec![bob],
        ..message(503, GENERAL, "dernier <@2>")
    };
    assert!(send(&pool, &third, &[], &[MEMBER]).await);
    assert_eq!(channel_state(&pool, MEMBER).await.mention_count, 1);
    assert!(messages::soft_delete(&pool, &third)
        .await
        .expect("deletion")
        .is_empty());
    let cleared = channel_state(&pool, MEMBER).await;
    assert_eq!(cleared.mention_count, 0);
    assert_eq!(cleared.last_message_id, Some(second.id));
    assert!(!cleared.is_unread());

    assert_eq!(
        messages::soft_delete(&pool, &first)
            .await
            .expect("deletion"),
        ["600", "600_tj"]
    );
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(600))
            .await
            .expect("scope"),
        None
    );
    let remaining = messages::history(&pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(ids_of(&remaining), [502]);
}

#[tokio::test]
async fn partial_acknowledgements_recount_the_mentions_that_remain() {
    let pool = seeded().await;
    let moderators = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Modération".into(),
        permissions: Permissions::empty(),
        position: 1,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &moderators).await.expect("role");
    assert!(roles::assign(&pool, GUILD, MEMBER, MODERATORS)
        .await
        .expect("assignment"));
    let bob = user(&pool, MEMBER).await;
    let plain = message(500, GENERAL, "bonjour");
    let by_role = Message {
        mention_roles: vec![MODERATORS],
        ..message(501, GENERAL, "<@&120>")
    };
    let by_everyone = Message {
        mention_everyone: true,
        ..message(502, GENERAL, "@everyone")
    };
    let by_name = Message {
        mentions: vec![bob.clone()],
        ..message(503, GENERAL, "<@2>")
    };
    let removed = Message {
        mentions: vec![bob],
        ..message(504, GENERAL, "<@2> oups")
    };
    assert!(send(&pool, &plain, &[], &[]).await);
    for mentioning in [&by_role, &by_everyone, &by_name, &removed] {
        assert!(send(&pool, mentioning, &[], &[MEMBER]).await);
    }
    assert_eq!(channel_state(&pool, MEMBER).await.mention_count, 4);
    messages::soft_delete(&pool, &removed)
        .await
        .expect("deletion");
    assert_eq!(channel_state(&pool, MEMBER).await.mention_count, 3);

    for (read_up_to, remaining) in [(500, 3), (501, 2), (502, 1), (503, 0), (500, 3)] {
        read_states::ack_channel(
            &pool,
            MEMBER,
            GENERAL,
            Some(MessageId::from_u64(read_up_to)),
        )
        .await
        .expect("partial ack");
        let state = channel_state(&pool, MEMBER).await;
        assert_eq!(state.mention_count, remaining, "{read_up_to}");
        assert_eq!(
            state.last_read_message_id,
            Some(MessageId::from_u64(read_up_to))
        );
    }
    read_states::ack_channel(&pool, MEMBER, GENERAL, None)
        .await
        .expect("full ack");
    let read = channel_state(&pool, MEMBER).await;
    assert_eq!(read.mention_count, 0);
    assert!(!read.is_unread());
    read_states::ack_channel(&pool, OWNER, GENERAL, Some(plain.id))
        .await
        .expect("author ack");
    assert_eq!(channel_state(&pool, OWNER).await.mention_count, 0);
    read_states::ack_channel(&pool, STRANGER, GENERAL, Some(plain.id))
        .await
        .expect("ack without any role");
    assert_eq!(channel_state(&pool, STRANGER).await.mention_count, 1);
}

#[tokio::test]
async fn history_windows_page_before_after_and_around_a_message() {
    let pool = seeded().await;
    for id in 501..=510 {
        messages::insert(&pool, &message(id, GENERAL, &format!("message {id}")))
            .await
            .expect("message");
    }
    messages::soft_delete(&pool, &message(505, GENERAL, "message 505"))
        .await
        .expect("deletion");
    let page = |window: HistoryWindow, limit: i64| {
        let pool = pool.clone();
        async move {
            let listed = messages::history(&pool, GENERAL, window, limit)
                .await
                .expect("history");
            ids_of(&listed)
        }
    };
    let at = MessageId::from_u64;

    assert_eq!(page(HistoryWindow::Latest, 3).await, [508, 509, 510]);
    assert_eq!(
        page(HistoryWindow::Before(at(508)), 3).await,
        [504, 506, 507]
    );
    assert_eq!(page(HistoryWindow::After(at(507)), 2).await, [508, 509]);
    assert!(page(HistoryWindow::After(at(510)), 5).await.is_empty());
    assert_eq!(
        page(HistoryWindow::Around(at(506)), 5).await,
        [503, 504, 506, 507, 508]
    );
    assert_eq!(
        page(HistoryWindow::Around(at(501)), 4).await,
        [501, 502, 503]
    );
    assert_eq!(
        page(HistoryWindow::Around(at(510)), 5).await,
        [508, 509, 510]
    );
    assert_eq!(
        page(HistoryWindow::Around(at(505)), 3).await,
        [504, 506, 507]
    );
    assert!(messages::history(&pool, LOBBY, HistoryWindow::Latest, 50)
        .await
        .expect("history")
        .is_empty());
}

#[tokio::test]
async fn direct_messages_have_replies_reactions_pins_files_and_unread_counts() {
    let pool = seeded().await;
    friends::request(&pool, OWNER, MEMBER)
        .await
        .expect("friend request");
    assert!(friends::accept(&pool, MEMBER, OWNER)
        .await
        .expect("friendship"));
    assert_eq!(
        dms::open_direct(&pool, DIRECT, OWNER, MEMBER)
            .await
            .expect("dm"),
        DIRECT
    );
    assert_eq!(
        dms::recipient_ids(&pool, DIRECT).await.expect("recipients"),
        [OWNER, MEMBER]
    );
    let fresh = direct_state(&pool, MEMBER).await;
    assert_eq!(fresh.last_message_id, None);
    assert_eq!(fresh.unread_count, 0);
    assert!(read_states::dm(&pool, STRANGER, DIRECT)
        .await
        .expect("stranger state")
        .is_none());

    attachments::insert_pending(&pool, &upload(600, OWNER, None))
        .await
        .expect("upload");
    let alice = user(&pool, OWNER).await;
    let bob = user(&pool, MEMBER).await;
    let first = direct(700, OWNER, "bonjour");
    assert!(send_direct(&pool, &first, &[600]).await);
    assert_eq!(direct_state(&pool, MEMBER).await.unread_count, 1);
    let reply = DmMessage {
        reply_to: Some(first.id),
        mentions: vec![alice.clone()],
        ..direct(701, MEMBER, "salut <@1>")
    };
    assert!(send_direct(&pool, &reply, &[]).await);
    assert!(!send_direct(&pool, &direct(702, MEMBER, "vol"), &[600]).await);

    let mut listed = dms::history(&pool, DIRECT, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    mentions::attach_dm(&pool, &mut listed)
        .await
        .expect("mentions");
    assert_eq!(
        listed
            .iter()
            .map(|message| message.id.as_u64())
            .collect::<Vec<_>>(),
        [700, 701]
    );
    assert_eq!(listed[1].reply_to, Some(first.id));
    assert_eq!(listed[1].mentions, std::slice::from_ref(&alice));
    assert!(listed[0].mentions.is_empty());
    let around = dms::history(&pool, DIRECT, HistoryWindow::Around(reply.id), 3)
        .await
        .expect("around");
    assert_eq!(around.len(), 2);
    let after = dms::history(&pool, DIRECT, HistoryWindow::After(first.id), 3)
        .await
        .expect("after");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, reply.id);
    let files = attachments::for_dm_messages(&pool, &[first.id, reply.id])
        .await
        .expect("attachments");
    assert_eq!(files[&first.id].len(), 1);
    assert_eq!(files[&first.id][0].dm_message_id, Some(first.id));
    assert!(!files.contains_key(&reply.id));
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(600))
            .await
            .expect("scope"),
        Some(AttachmentScope::Dm(DIRECT))
    );

    let sender = direct_state(&pool, MEMBER).await;
    assert_eq!(sender.unread_count, 0);
    assert_eq!(sender.last_read_message_id, Some(reply.id));
    assert!(!sender.is_unread());
    let receiver = direct_state(&pool, OWNER).await;
    assert_eq!(receiver.unread_count, 1);
    assert_eq!(receiver.last_read_message_id, Some(first.id));
    assert!(receiver.is_unread());

    let third = direct(703, MEMBER, "tu es là ?");
    assert!(send_direct(&pool, &third, &[]).await);
    assert_eq!(direct_state(&pool, OWNER).await.unread_count, 2);
    read_states::ack_dm(&pool, OWNER, DIRECT, Some(reply.id))
        .await
        .expect("partial ack");
    let partial = direct_state(&pool, OWNER).await;
    assert_eq!(partial.unread_count, 1);
    assert_eq!(partial.last_read_message_id, Some(reply.id));
    assert!(dms::soft_delete_message(&pool, &third)
        .await
        .expect("deletion")
        .is_empty());
    assert_eq!(direct_state(&pool, OWNER).await.unread_count, 0);
    read_states::ack_dm(&pool, OWNER, DIRECT, None)
        .await
        .expect("full ack");
    let read = direct_state(&pool, OWNER).await;
    assert_eq!(read.last_message_id, Some(reply.id));
    assert_eq!(read.unread_count, 0);
    assert!(!read.is_unread());

    assert_eq!(
        reactions::add(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, None)
            .await
            .expect("reaction"),
        AddOutcome::Added
    );
    assert_eq!(
        reactions::add(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, None)
            .await
            .expect("repeated reaction"),
        AddOutcome::AlreadyPresent
    );
    assert_eq!(
        reactions::add(&pool, Board::Dm, first.id, OWNER, THUMBS_UP, None)
            .await
            .expect("second reaction"),
        AddOutcome::Added
    );
    let summary = reactions::summaries(&pool, Board::Dm, &[first.id], MEMBER)
        .await
        .expect("summaries");
    assert_eq!(summary[&first.id].len(), 1);
    assert_eq!(summary[&first.id][0].count, 2);
    assert!(summary[&first.id][0].me);
    assert!(
        reactions::summaries(&pool, Board::Channel, &[first.id], MEMBER)
            .await
            .expect("channel summaries")
            .is_empty()
    );
    let (total, reactors) =
        reactions::users(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, false, 10)
            .await
            .expect("reactors");
    assert_eq!(total, 2);
    assert_eq!(reactors, [bob.clone(), alice.clone()]);
    let (total, limited) =
        reactions::users(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, false, 1)
            .await
            .expect("limited reactors");
    assert_eq!(total, 2);
    assert_eq!(limited, [bob]);
    assert!(
        reactions::remove(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, false)
            .await
            .expect("removal")
    );
    assert!(
        !reactions::remove(&pool, Board::Dm, first.id, MEMBER, THUMBS_UP, false)
            .await
            .expect("repeated removal")
    );
    let mut viewed = vec![first.clone()];
    reactions::attach_dm(&pool, &mut viewed, MEMBER)
        .await
        .expect("attach");
    assert_eq!(viewed[0].reactions.len(), 1);
    assert_eq!(viewed[0].reactions[0].count, 1);
    assert!(!viewed[0].reactions[0].me);

    assert_eq!(
        reactions::set_pinned(&pool, Board::Dm, DIRECT, first.id, true)
            .await
            .expect("pin"),
        PinOutcome::Changed
    );
    assert_eq!(
        reactions::set_pinned(&pool, Board::Dm, DIRECT, first.id, true)
            .await
            .expect("repeated pin"),
        PinOutcome::Unchanged
    );
    assert_eq!(
        reactions::set_pinned(&pool, Board::Dm, GENERAL, first.id, true)
            .await
            .expect("pin through another parent"),
        PinOutcome::Missing
    );
    assert_eq!(
        reactions::set_pinned(&pool, Board::Channel, GENERAL, first.id, true)
            .await
            .expect("pin on the wrong board"),
        PinOutcome::Missing
    );
    let pinned = dms::list_pinned(&pool, DIRECT).await.expect("pins");
    assert_eq!(pinned.len(), 1);
    assert!(pinned[0].pinned);

    let edited = DmMessage {
        content: "bonjour à tous".into(),
        mention_everyone: true,
        ..first.clone()
    };
    dms::edit_message(&pool, &edited).await.expect("edit");
    let reloaded = dms::get_message(&pool, first.id)
        .await
        .expect("lookup")
        .expect("edited message");
    assert!(reloaded.edited);
    assert!(reloaded.pinned);
    assert!(reloaded.mention_everyone);
    assert_eq!(reloaded.content, "bonjour à tous");

    assert_eq!(
        dms::soft_delete_message(&pool, &first)
            .await
            .expect("deletion"),
        ["600"]
    );
    assert!(dms::list_pinned(&pool, DIRECT)
        .await
        .expect("pins")
        .is_empty());
    assert!(dms::get_message(&pool, first.id)
        .await
        .expect("lookup")
        .is_none());
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(600))
            .await
            .expect("scope"),
        None
    );
}

#[tokio::test]
async fn mention_targets_are_limited_to_members_who_can_view_the_channel() {
    let pool = seeded().await;
    let dave = UserId::from_u64(4);
    register(&pool, dave, "dave").await;
    guilds::add_member(&pool, GUILD, dave)
        .await
        .expect("member");
    let moderators = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Modération".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 3,
        color: 0,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: false,
        mentionable: true,
    };
    roles::insert(&pool, &moderators).await.expect("role");
    assert!(roles::assign(&pool, GUILD, dave, MODERATORS)
        .await
        .expect("assignment"));

    let names: Vec<String> = ["BOB", "carol", "dave", "personne"]
        .iter()
        .map(|name| name.to_string())
        .collect();
    let named: Vec<String> = mentions::members_named(&pool, GUILD, &names)
        .await
        .expect("named members")
        .into_iter()
        .map(|member| member.username)
        .collect();
    assert_eq!(named, ["bob", "dave"]);
    assert!(mentions::members_named(&pool, GUILD, &[])
        .await
        .expect("no names")
        .is_empty());
    let among: Vec<UserId> = mentions::members_among(&pool, GUILD, &[OWNER, STRANGER, dave])
        .await
        .expect("members among")
        .into_iter()
        .map(|member| member.id)
        .collect();
    assert_eq!(among, [OWNER, dave]);
    assert_eq!(
        mentions::role_holders(&pool, GUILD, &[MODERATORS])
            .await
            .expect("holders"),
        [dave]
    );
    assert!(mentions::role_holders(&pool, GUILD, &[])
        .await
        .expect("no roles")
        .is_empty());
    assert_eq!(
        mentions::member_ids(&pool, GUILD).await.expect("members"),
        [OWNER, MEMBER, dave]
    );

    let everybody = [OWNER, MEMBER, STRANGER, dave];
    let viewers = |channel_id: ChannelId| {
        let pool = pool.clone();
        async move {
            roles::channel_viewers(&pool, GUILD, channel_id, &everybody)
                .await
                .expect("viewers")
        }
    };
    assert_eq!(viewers(GENERAL).await, [OWNER, MEMBER, dave]);
    let overwrite = |target_id: Snowflake, target_kind, allow, deny| ChannelOverwrite {
        channel_id: GENERAL,
        target_id,
        target_kind,
        allow,
        deny,
    };
    roles::upsert_overwrite(
        &pool,
        &overwrite(
            Role::everyone_id(GUILD),
            OverwriteTarget::Role,
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        ),
    )
    .await
    .expect("hide the channel");
    assert_eq!(viewers(GENERAL).await, [OWNER]);
    assert_eq!(viewers(LOBBY).await, [OWNER, MEMBER, dave]);
    roles::upsert_overwrite(
        &pool,
        &overwrite(
            MODERATORS,
            OverwriteTarget::Role,
            Permissions::VIEW_CHANNEL,
            Permissions::empty(),
        ),
    )
    .await
    .expect("open to moderators");
    assert_eq!(viewers(GENERAL).await, [OWNER, dave]);
    roles::upsert_overwrite(
        &pool,
        &overwrite(
            MEMBER,
            OverwriteTarget::Member,
            Permissions::VIEW_CHANNEL,
            Permissions::empty(),
        ),
    )
    .await
    .expect("open to one member");
    assert_eq!(viewers(GENERAL).await, [OWNER, MEMBER, dave]);
    assert!(
        roles::channel_viewers(&pool, OTHER_GUILD, GENERAL, &everybody)
            .await
            .expect("unknown guild")
            .is_empty()
    );
    assert!(roles::channel_viewers(&pool, GUILD, GENERAL, &[])
        .await
        .expect("no candidates")
        .is_empty());
}

#[tokio::test]
async fn pending_uploads_are_counted_cancelled_and_swept() {
    let pool = seeded().await;
    attachments::insert_pending(&pool, &upload(600, OWNER, Some("600_tp")))
        .await
        .expect("first upload");
    attachments::insert_pending(&pool, &upload(601, OWNER, None))
        .await
        .expect("second upload");
    attachments::insert_pending(&pool, &upload(602, MEMBER, None))
        .await
        .expect("third upload");
    assert_eq!(
        attachments::count_pending(&pool, OWNER)
            .await
            .expect("count"),
        2
    );
    assert_eq!(
        attachments::count_pending(&pool, MEMBER)
            .await
            .expect("count"),
        1
    );
    assert_eq!(
        attachments::count_pending(&pool, STRANGER)
            .await
            .expect("count"),
        0
    );
    assert_eq!(
        attachments::get(&pool, AttachmentId::from_u64(600))
            .await
            .expect("lookup"),
        Some(upload(600, OWNER, Some("600_tp")))
    );

    assert!(
        attachments::delete_pending(&pool, AttachmentId::from_u64(602), OWNER)
            .await
            .expect("foreign cancellation")
            .is_none()
    );
    assert_eq!(
        attachments::delete_pending(&pool, AttachmentId::from_u64(602), MEMBER)
            .await
            .expect("cancellation"),
        Some(vec!["602".to_string()])
    );
    assert!(
        attachments::delete_pending(&pool, AttachmentId::from_u64(602), MEMBER)
            .await
            .expect("repeated cancellation")
            .is_none()
    );

    assert!(send(&pool, &message(500, GENERAL, "avec fichier"), &[601], &[]).await);
    assert_eq!(
        attachments::count_pending(&pool, OWNER)
            .await
            .expect("count"),
        1
    );
    assert!(
        attachments::delete_pending(&pool, AttachmentId::from_u64(601), OWNER)
            .await
            .expect("cancellation of a linked upload")
            .is_none()
    );

    assert!(attachments::take_orphans(&pool, 3_600)
        .await
        .expect("recent uploads")
        .is_empty());
    assert_eq!(
        attachments::take_orphans(&pool, 0)
            .await
            .expect("stale uploads"),
        ["600", "600_tp"]
    );
    assert_eq!(count(&pool, "attachments").await, 1);
    assert_eq!(
        attachments::scope(&pool, AttachmentId::from_u64(601))
            .await
            .expect("scope"),
        Some(AttachmentScope::Channel {
            guild_id: GUILD,
            channel_id: GENERAL,
        })
    );
}

#[tokio::test]
async fn server_mute_and_deafen_flags_persist_per_member() {
    let pool = seeded().await;
    assert_eq!(
        voice::moderation(&pool, GUILD, MEMBER)
            .await
            .expect("moderation"),
        Some(voice::Moderation::default())
    );
    assert_eq!(
        voice::moderation(&pool, GUILD, STRANGER)
            .await
            .expect("moderation"),
        None
    );
    let muted = voice::set_moderation(&pool, GUILD, MEMBER, Some(true), None)
        .await
        .expect("mute");
    assert_eq!(
        muted,
        Some(voice::Moderation {
            server_mute: true,
            server_deaf: false,
        })
    );
    let deafened = voice::set_moderation(&pool, GUILD, MEMBER, None, Some(true))
        .await
        .expect("deafen");
    assert_eq!(
        deafened,
        Some(voice::Moderation {
            server_mute: true,
            server_deaf: true,
        })
    );
    let unchanged = voice::set_moderation(&pool, GUILD, MEMBER, None, None)
        .await
        .expect("no change");
    assert_eq!(unchanged, deafened);
    assert_eq!(
        voice::set_moderation(&pool, GUILD, STRANGER, Some(true), Some(true))
            .await
            .expect("stranger"),
        None
    );
    assert_eq!(
        voice::moderation(&pool, GUILD, OWNER).await.expect("owner"),
        Some(voice::Moderation::default())
    );
    guilds::remove_member(&pool, GUILD, MEMBER)
        .await
        .expect("leave");
    guilds::add_member(&pool, GUILD, MEMBER)
        .await
        .expect("rejoin");
    assert_eq!(
        voice::moderation(&pool, GUILD, MEMBER)
            .await
            .expect("moderation after rejoining"),
        Some(voice::Moderation {
            server_mute: true,
            server_deaf: true,
        }),
        "a server mute outlives leaving and rejoining"
    );
}
