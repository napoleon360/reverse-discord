use super::follows::{self, Bounds, InsertOutcome, StoredFollow};
use super::{channel_prefs, channels, chat, guilds, messages, roles, screening, temp_voice};
use crate::Db;
use rcord_proto::channel_tools::{temp_owner_grants, FollowId};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, RoleId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::screening::UpdateScreeningRequest;
use rcord_proto::Permissions;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ROBOT: UserId = UserId::from_u64(4);
const ARENA: GuildId = GuildId::from_u64(100);
const ANNEX: GuildId = GuildId::from_u64(101);
const GENERAL: ChannelId = ChannelId::from_u64(200);
const LOBBY: ChannelId = ChannelId::from_u64(201);
const NEWS: ChannelId = ChannelId::from_u64(202);
const SECRET: ChannelId = ChannelId::from_u64(203);
const RELAY: ChannelId = ChannelId::from_u64(210);
const MEMBERS: RoleId = RoleId::from_u64(400);

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (4, 'robot', 'hash-r', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (101, 'Annexe', 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 2);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (100, 100, '@everyone', 27, 0);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (400, 100, 'Membres', 2048, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (201, 100, 'Créer un vocal', 'voice', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (202, 100, 'annonces', 'text', 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (203, 100, 'secret', 'text', 3);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (210, 101, 'relais', 'text', 0);
     INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (203, 100, 'role', 0, 1);
     INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (201, 100, 'role', 0, 16);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 202, 1, 'nouveauté');";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

#[tokio::test]
async fn migration_0038_adds_bounded_channel_columns_and_tables() {
    let db = seeded().await;
    assert_eq!(crate::pool::latest_migration(), 60);
    let lobby = channels::get(&db.pool, LOBBY)
        .await
        .expect("lobby")
        .expect("found");
    assert_eq!(lobby.voice_status, "");
    assert!(!lobby.is_temp_voice_generator && !lobby.is_announcement);
    assert!(lobby.temp_voice_owner_id.is_none());
    let long = sqlx::query("UPDATE channels SET voice_status = ? WHERE id = 201")
        .bind("a".repeat(81))
        .execute(&db.pool)
        .await;
    assert!(long.is_err(), "the schema bounds the voice status");
    let rules = sqlx::query(
        "INSERT INTO guild_screening (guild_id, enabled, rules_json, updated_at) VALUES (100, 1, '{}', 1)",
    )
    .execute(&db.pool)
    .await;
    assert!(rules.is_err(), "rules must be a JSON array");
}

#[tokio::test]
async fn channel_flags_and_voice_status_round_trip() {
    let db = seeded().await;
    let pool = &db.pool;
    let generator = Channel {
        is_temp_voice_generator: true,
        ..channels::get(pool, LOBBY)
            .await
            .expect("get")
            .expect("lobby")
    };
    assert!(channels::update(pool, &generator).await.expect("update"));
    let news = Channel {
        is_announcement: true,
        ..channels::get(pool, NEWS).await.expect("get").expect("news")
    };
    assert!(channels::update(pool, &news).await.expect("update"));
    assert!(channels::set_voice_status(pool, LOBBY, "En ranked")
        .await
        .expect("status"));
    assert!(!channels::set_voice_status(pool, LOBBY, "En ranked")
        .await
        .expect("unchanged"));
    assert!(!channels::set_voice_status(pool, GENERAL, "texte")
        .await
        .expect("text channel"));
    let stored = channels::get(pool, LOBBY)
        .await
        .expect("get")
        .expect("lobby");
    assert!(stored.is_temp_voice_generator);
    assert_eq!(stored.voice_status, "En ranked");
    assert!(
        channels::get(pool, NEWS)
            .await
            .expect("get")
            .expect("news")
            .is_announcement
    );
}

#[tokio::test]
async fn temporary_channels_copy_the_generator_rules_and_grant_their_owner() {
    let db = seeded().await;
    let pool = &db.pool;
    let spawned = Channel::new(
        ChannelId::from_u64(700),
        ARENA,
        "Vocal de bob",
        ChannelType::Voice,
        None,
        1,
    );
    temp_voice::create(pool, &spawned, LOBBY, BOB, temp_owner_grants(), 1_000)
        .await
        .expect("create");
    let stored = channels::get(pool, spawned.id)
        .await
        .expect("get")
        .expect("spawned");
    assert_eq!(stored.temp_voice_owner_id, Some(BOB));
    assert!(stored.is_temporary());
    let record = temp_voice::owned_by(pool, ARENA, BOB)
        .await
        .expect("owned")
        .expect("record");
    assert_eq!(record.channel_id, spawned.id);
    assert_eq!(record.generator_id, Some(LOBBY));
    let copied = roles::overwrites(pool, spawned.id)
        .await
        .expect("overwrites");
    assert_eq!(copied.len(), 2, "{copied:?}");
    let bob_rights = roles::channel_permissions(pool, ARENA, spawned.id, BOB)
        .await
        .expect("bob")
        .expect("member");
    assert!(bob_rights.contains(Permissions::SPEAK | Permissions::MOVE_MEMBERS));
    let alice_rights = roles::channel_permissions(pool, ARENA, spawned.id, ALICE)
        .await
        .expect("alice")
        .expect("member");
    assert!(
        alice_rights.contains(Permissions::SPEAK),
        "the owner keeps everything"
    );
    assert_eq!(
        temp_voice::created_before(pool, 999)
            .await
            .expect("none")
            .len(),
        0
    );
    assert_eq!(
        temp_voice::created_before(pool, 1_000)
            .await
            .expect("one")
            .len(),
        1
    );
    channels::delete(pool, spawned.id).await.expect("delete");
    assert!(temp_voice::owned_by(pool, ARENA, BOB)
        .await
        .expect("gone")
        .is_none());
}

#[tokio::test]
async fn screening_marks_only_humans_who_join_after_it_is_enabled() {
    let db = seeded().await;
    let pool = &db.pool;
    let enabled = UpdateScreeningRequest {
        enabled: true,
        description: "Bienvenue".into(),
        rules: vec!["Soyez courtois".into()],
    };
    screening::save(pool, ARENA, &enabled, 10)
        .await
        .expect("save");
    sqlx::raw_sql(
        "INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3);
         INSERT INTO guild_members (guild_id, user_id) VALUES (100, 4);",
    )
    .execute(pool)
    .await
    .expect("joins");
    assert!(screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("carol"));
    assert!(!screening::is_pending(pool, ARENA, ROBOT)
        .await
        .expect("robot"));
    assert!(!screening::is_pending(pool, ARENA, BOB).await.expect("bob"));
    assert!(!screening::is_pending(pool, ARENA, ALICE)
        .await
        .expect("owner"));
    assert_eq!(
        screening::pending_guilds(pool, CAROL).await.expect("list"),
        vec![ARENA]
    );
    let stored = screening::get(pool, ARENA).await.expect("get");
    assert!(stored.enabled);
    assert_eq!(stored.rules, vec!["Soyez courtois".to_string()]);
    assert!(screening::accept(pool, ARENA, CAROL).await.expect("accept"));
    assert!(!screening::accept(pool, ARENA, CAROL).await.expect("twice"));
    sqlx::query("DELETE FROM guild_members WHERE guild_id = 100 AND user_id = 3")
        .execute(pool)
        .await
        .expect("leave");
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3)")
        .execute(pool)
        .await
        .expect("rejoin");
    assert!(screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("again"));
    let disabled = UpdateScreeningRequest {
        enabled: false,
        ..enabled
    };
    let saved = screening::save(pool, ARENA, &disabled, 20)
        .await
        .expect("off");
    assert_eq!(saved.released, vec![CAROL]);
    assert!(!screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("released"));
}

#[tokio::test]
async fn ownership_releases_a_pending_successor_and_an_owner_is_never_pending() {
    let db = seeded().await;
    let pool = &db.pool;
    let enabled = UpdateScreeningRequest {
        enabled: true,
        description: String::new(),
        rules: vec!["Soyez courtois".into()],
    };
    screening::save(pool, ARENA, &enabled, 10)
        .await
        .expect("save");
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3)")
        .execute(pool)
        .await
        .expect("join");
    assert!(screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("pending"));
    assert!(guilds::transfer_ownership(pool, ARENA, BOB, CAROL)
        .await
        .expect("refused transfer")
        .is_none());
    assert!(screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("still pending"));

    let transferred = guilds::transfer_ownership(pool, ARENA, ALICE, CAROL)
        .await
        .expect("transfer")
        .expect("new owner");
    assert_eq!(transferred.guild.owner_id, CAROL);
    assert!(transferred.released);
    let (left,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM guild_screening_pending WHERE guild_id = 100")
            .fetch_one(pool)
            .await
            .expect("pending rows");
    assert_eq!(left, 0);
    assert!(!screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("owner"));

    let back = guilds::transfer_ownership(pool, ARENA, CAROL, ALICE)
        .await
        .expect("transfer back")
        .expect("owner again");
    assert!(!back.released);
    assert!(!screening::is_pending(pool, ARENA, CAROL)
        .await
        .expect("former owner"));

    sqlx::query(
        "INSERT INTO guild_screening_pending (guild_id, user_id, joined_at) VALUES (100, 1, 0)",
    )
    .execute(pool)
    .await
    .expect("stray owner row");
    assert!(!screening::is_pending(pool, ARENA, ALICE)
        .await
        .expect("owner guard"));
    assert!(screening::pending_guilds(pool, ALICE)
        .await
        .expect("owner list")
        .is_empty());
}

#[tokio::test]
async fn hidden_muted_guilds_are_kept_per_member() {
    let db = seeded().await;
    let pool = &db.pool;
    channel_prefs::set_hide_muted(pool, BOB, ARENA, true, 1)
        .await
        .expect("hide");
    channel_prefs::set_hide_muted(pool, BOB, ANNEX, true, 1)
        .await
        .expect("hide annex");
    channel_prefs::set_hide_muted(pool, BOB, ANNEX, false, 2)
        .await
        .expect("show annex");
    assert_eq!(
        channel_prefs::hidden_guilds(pool, BOB).await.expect("bob"),
        vec![ARENA]
    );
    channel_prefs::set_hide_muted(pool, CAROL, ARENA, true, 1)
        .await
        .expect("carol");
    assert!(
        channel_prefs::hidden_guilds(pool, CAROL)
            .await
            .expect("carol")
            .is_empty(),
        "a former member keeps no preference"
    );
}

#[tokio::test]
async fn role_previews_follow_layered_overwrites_without_member_shortcuts() {
    let db = seeded().await;
    let pool = &db.pool;
    let everyone = roles::role_preview(pool, ARENA, RoleId::from_u64(100))
        .await
        .expect("everyone")
        .expect("found");
    assert_eq!(everyone.base, Permissions::from_bits_truncate(27));
    let of = |preview: &roles::RolePreview, channel: ChannelId| {
        preview
            .channels
            .iter()
            .find(|(id, _)| *id == channel)
            .map(|(_, granted)| *granted)
            .expect("channel")
    };
    assert!(of(&everyone, GENERAL).contains(Permissions::SEND_MESSAGES));
    assert!(of(&everyone, SECRET).is_empty());
    assert!(!of(&everyone, LOBBY).contains(Permissions::SPEAK));
    let members = roles::role_preview(pool, ARENA, MEMBERS)
        .await
        .expect("members")
        .expect("found");
    assert_eq!(members.base, Permissions::all());
    assert_eq!(of(&members, SECRET), Permissions::all());
    assert!(roles::role_preview(pool, ARENA, RoleId::from_u64(999))
        .await
        .expect("unknown")
        .is_none());
}

#[tokio::test]
async fn follows_are_unique_bounded_and_publications_claimed_once() {
    let db = seeded().await;
    let pool = &db.pool;
    let follow = StoredFollow {
        id: FollowId::from_u64(800),
        source_channel_id: NEWS,
        target_channel_id: RELAY,
        target_guild_id: ANNEX,
        created_by: Some(BOB),
        created_at: 5,
    };
    let bounds = Bounds {
        per_source: 50,
        per_guild: 1,
    };
    assert_eq!(
        follows::insert(pool, &follow, bounds).await.expect("first"),
        InsertOutcome::Created
    );
    assert_eq!(
        follows::insert(pool, &follow, bounds).await.expect("again"),
        InsertOutcome::Exists
    );
    let other = StoredFollow {
        id: FollowId::from_u64(801),
        source_channel_id: GENERAL,
        ..follow
    };
    assert_eq!(
        follows::insert(pool, &other, bounds).await.expect("full"),
        InsertOutcome::Full
    );
    let listed = follows::listed_for_guild(pool, ANNEX)
        .await
        .expect("listed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].source_guild_name, "Arène");
    assert_eq!(listed[0].source_channel_name, "annonces");
    assert_eq!(listed[0].target_channel_name, "relais");
    assert!(follows::followed_targets(pool, NEWS)
        .await
        .expect("targets")
        .contains(&RELAY));
    let message = MessageId::from_u64(300);
    assert!(follows::claim_publication(pool, message, ALICE, 9)
        .await
        .expect("claim"));
    assert!(!follows::claim_publication(pool, message, ALICE, 10)
        .await
        .expect("twice"));
    follows::record_delivered(pool, message, 1)
        .await
        .expect("delivered");
    let mut loaded = vec![messages::get(pool, message)
        .await
        .expect("get")
        .expect("message")];
    chat::attach(pool, &mut loaded).await.expect("attach");
    assert!(loaded[0].crossposted);
    assert_eq!(
        follows::for_source(pool, NEWS)
            .await
            .expect("for source")
            .len(),
        1
    );
    assert_eq!(
        follows::delete_for_source(pool, NEWS).await.expect("drop"),
        1
    );
    assert!(follows::get(pool, follow.id).await.expect("gone").is_none());
}
