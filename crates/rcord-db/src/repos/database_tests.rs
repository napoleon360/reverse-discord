use super::{attachments, channels, guilds, invites, messages, roles, users};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use rcord_proto::rest::{Channel, ChannelType, Guild, Message, Role, EVERYONE_ROLE_NAME};
use rcord_proto::social::{ChannelOverwrite, OverwriteTarget};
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
    }
}

fn channel(id: ChannelId, kind: ChannelType, position: i32) -> Channel {
    Channel {
        id,
        guild_id: GUILD,
        name: format!("salon-{id}"),
        kind,
        parent_id: None,
        position,
    }
}

fn message(id: u64, channel_id: ChannelId, content: &str) -> Message {
    Message {
        id: MessageId::from_u64(id),
        channel_id,
        author_id: OWNER,
        content: content.to_string(),
        edited: false,
        reply_to: None,
        pinned: false,
        reactions: Vec::new(),
    }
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
            guilds::add_member(&pool, id, user_id)
                .await
                .expect("legacy member");
        }
    }
    channels::insert(&pool, &channel(GENERAL, ChannelType::Text, 0))
        .await
        .expect("legacy channel");
    let moderators = Role {
        id: MODERATORS,
        guild_id: GUILD,
        name: "Modération".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 3,
        color: 0,
        hoist: false,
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

    for guild_id in [GUILD, OTHER_GUILD] {
        let everyone = roles::get(&pool, guild_id, Role::everyone_id(guild_id))
            .await
            .expect("role lookup")
            .expect("backfilled everyone role");
        assert_eq!(everyone, Role::everyone(guild_id));
        assert_eq!(everyone.name, EVERYONE_ROLE_NAME);
        assert!(everyone.is_everyone());
    }
    let listed = roles::list(&pool, GUILD).await.expect("roles");
    assert_eq!(listed, [moderators, Role::everyone(GUILD)]);

    let base = guilds::member_permissions(&pool, GUILD, MEMBER)
        .await
        .expect("member permissions");
    assert_eq!(base, Permissions::everyone_default());
    let in_channel = roles::channel_permissions(&pool, GUILD, GENERAL, MEMBER)
        .await
        .expect("channel permissions")
        .expect("member access");
    assert_eq!(
        in_channel,
        Permissions::everyone_default() - Permissions::SEND_MESSAGES
    );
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
    assert_eq!(transferred.owner_id, MEMBER);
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
        hoist: false,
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
    attachments::insert(
        &pool,
        Snowflake::from_u64(600),
        MessageId::from_u64(500),
        "plan.pdf",
        "600",
        Some("application/pdf"),
        42,
    )
    .await
    .expect("attachment");
    assert_eq!(count(&pool, "messages_fts").await, 2);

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
    assert_eq!(stored, ["600"]);
    assert_eq!(count(&pool, "messages").await, 0);
    assert_eq!(count(&pool, "messages_fts").await, 0);
    assert_eq!(count(&pool, "attachments").await, 0);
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
    messages::insert(&pool, &message(500, GENERAL, "à supprimer"))
        .await
        .expect("message");
    attachments::insert(
        &pool,
        Snowflake::from_u64(600),
        MessageId::from_u64(500),
        "a.txt",
        "600",
        None,
        1,
    )
    .await
    .expect("attachment");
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

    let first = invites::redeem(&pool, "limitee", STRANGER)
        .await
        .expect("redeem")
        .expect("usable invite");
    assert!(first.joined);
    assert_eq!(first.invite.guild_id, GUILD);
    assert!(invites::redeem(&pool, "limitee", OWNER)
        .await
        .expect("exhausted invite")
        .is_none());
    let again = invites::redeem(&pool, "ouverte", STRANGER)
        .await
        .expect("redeem")
        .expect("usable invite");
    assert!(!again.joined);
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
