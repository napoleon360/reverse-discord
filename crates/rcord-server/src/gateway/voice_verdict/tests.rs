use super::*;
use crate::error::AppResult;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::voice_rights::load;
use rcord_db::repos::{
    applications, channels, dms, friends, moderation, roles, sessions, stage, voice,
};
use rcord_db::Db;
use sqlx::SqlitePool;
use std::collections::BTreeMap;

const BASES: u64 = 12;
const DAMAGED_BASES: u64 = 6;

const DAMAGES: [(&str, &str); 50] = [
    ("sessions", "user_id = 'x' WHERE id IN (1000, 1003)"),
    ("sessions", "revoked = 'x' WHERE id IN (1000, 1003)"),
    ("sessions", "expires_at = 'x' WHERE id IN (1000, 1003)"),
    ("users", "is_disabled = 'x' WHERE id IN (101, 110)"),
    ("users", "deleted_at = 'x' WHERE id IN (101, 110)"),
    ("users", "is_bot = 'x' WHERE id BETWEEN 100 AND 111"),
    ("users", "is_system = 'x' WHERE id < 107"),
    ("applications", "bot_user_id = 'x' WHERE id = 0"),
    ("applications", "owner_id = 'x' WHERE id = 0"),
    ("channels", "guild_id = 'x' WHERE id = 402"),
    ("channels", "kind = 'x' WHERE id = 402"),
    ("channels", "parent_id = 'x' WHERE id = 402"),
    ("channels", "user_limit = 'x' WHERE id = 402"),
    ("channels", "is_temp_voice_generator = 'x' WHERE id = 402"),
    ("guilds", "owner_id = 'x' WHERE id = 200"),
    ("roles", "permissions = 'x' WHERE id = 200"),
    ("roles", "guild_id = 'x' WHERE id = 200"),
    ("roles", "permissions = 'x' WHERE id = 300"),
    ("roles", "guild_id = 'x' WHERE id = 300"),
    ("member_roles", "guild_id = 'x' WHERE role_id = 300"),
    ("member_roles", "user_id = 'x' WHERE role_id = 300 AND user_id = (SELECT MIN(user_id) FROM member_roles WHERE role_id = 300)"),
    ("member_roles", "role_id = 'x' WHERE role_id = 300"),
    ("channel_overwrites", "channel_id = 'x' WHERE rowid = (SELECT MIN(rowid) FROM channel_overwrites WHERE channel_id BETWEEN 402 AND 406)"),
    ("channel_overwrites", "target_id = 'x' WHERE rowid = (SELECT MIN(rowid) FROM channel_overwrites WHERE channel_id BETWEEN 402 AND 406)"),
    ("channel_overwrites", "target_kind = 'x' WHERE channel_id BETWEEN 402 AND 406"),
    ("channel_overwrites", "allow_bits = 'x' WHERE channel_id BETWEEN 402 AND 406"),
    ("channel_overwrites", "deny_bits = 'x' WHERE channel_id BETWEEN 402 AND 406"),
    ("guild_members", "guild_id = 'x' WHERE guild_id = 200 AND user_id < 106"),
    ("guild_members", "user_id = 'x' WHERE guild_id = 200 AND user_id = (SELECT MIN(user_id) FROM guild_members WHERE guild_id = 200)"),
    ("guild_members", "joined_at = 'x' WHERE user_id < 112"),
    ("guild_member_sanctions", "guild_id = 'x' WHERE guild_id = 200"),
    ("guild_member_sanctions", "user_id = 'x' WHERE rowid IN (SELECT MIN(rowid) FROM guild_member_sanctions GROUP BY guild_id)"),
    ("guild_member_sanctions", "communication_disabled_until = 'x'"),
    ("guild_member_sanctions", "server_mute = 'x'"),
    ("guild_member_sanctions", "server_deaf = 'x'"),
    ("guild_screening_pending", "guild_id = 'x' || guild_id"),
    ("guild_screening_pending", "user_id = 'x' WHERE rowid IN (SELECT MIN(rowid) FROM guild_screening_pending GROUP BY guild_id)"),
    ("guild_raid_states", "since = 'x'"),
    ("guild_raid_states", "until = 'x'"),
    ("guild_raid_states", "hold_newcomers = 'x'"),
    ("stage_speakers", "channel_id = 'x' || channel_id WHERE user_id < 106"),
    ("stage_speakers", "user_id = 'x' WHERE user_id = (SELECT MIN(user_id) FROM stage_speakers)"),
    ("dm_channels", "is_group = 'x' WHERE id < 503"),
    ("dm_channels", "saved_notes = 'x' WHERE id < 503"),
    ("dm_channels", "is_encrypted = 'x' WHERE id < 503"),
    ("dm_recipients", "dm_id = 'x' WHERE dm_id = 500"),
    ("dm_recipients", "user_id = 'x' WHERE dm_id < 504 AND user_id = (SELECT MIN(user_id) FROM dm_recipients r WHERE r.dm_id = dm_recipients.dm_id)"),
    ("relationships", "user_id = 'x' || user_id WHERE user_id < 107"),
    ("relationships", "target_id = 'x' WHERE rowid IN (SELECT MIN(rowid) FROM relationships GROUP BY user_id)"),
    ("relationships", "kind = 'x'"),
];

fn now() -> i64 {
    i64::try_from(unix_now_secs()).expect("a date")
}

fn user(id: u64) -> UserId {
    UserId::from_u64(id)
}

async fn one_by_one(
    pool: &SqlitePool,
    user_id: UserId,
    place: Place,
    now: i64,
) -> AppResult<Result<SeatRights, Refusal>> {
    if let Some(session) = place.session {
        if !sessions::alive(pool, session, user_id).await? {
            return Ok(Err(Refusal::Session));
        }
    }
    let channel_id = place.channel_id;
    let Some(guild_id) = place.guild_id else {
        return call_one_by_one(pool, user_id, channel_id).await;
    };
    let Some(channel) = channels::get(pool, channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
    else {
        return Ok(Err(Refusal::Unknown));
    };
    let Some(granted) = roles::channel_permissions(pool, guild_id, channel_id, user_id).await?
    else {
        return Ok(Err(Refusal::Unknown));
    };
    let refusal = if place.bot {
        Refusal::Bot
    } else {
        Refusal::Forbidden
    };
    if !granted.contains(Permissions::VIEW_CHANNEL) {
        return Ok(Err(refusal));
    }
    if !granted.contains(Permissions::ADMINISTRATOR) {
        let found = moderation::participation(pool, guild_id, user_id).await?;
        if let Some(restriction) = restriction_of(found, now) {
            return Ok(Err(Refusal::Restricted(restriction)));
        }
    }
    let mut required = Permissions::CONNECT;
    if place.bot {
        required |= Permissions::SPEAK;
    }
    if !granted.contains(required) {
        return Ok(Err(refusal));
    }
    if place.bot && (channel.kind != ChannelType::Voice || channel.is_temp_voice_generator) {
        return Ok(Err(Refusal::Bot));
    }
    if !channel.kind.is_voice() {
        return Ok(Err(Refusal::NotVoice));
    }
    let Some(sanction) = voice::moderation(pool, guild_id, user_id).await? else {
        return Ok(Err(Refusal::Unknown));
    };
    let on_stage = channel.kind == ChannelType::Stage;
    let speaks = on_stage
        && (moderates_stage(granted) || stage::is_speaker(pool, channel_id, user_id).await?);
    let limited = channel.user_limit > 0 && !granted.grants(Permissions::MOVE_MEMBERS);
    Ok(Ok(SeatRights {
        moderation: sanction,
        speak_denied: !place.bot && speech_denied(channel.kind, granted),
        stream: granted.contains(Permissions::STREAM),
        priority: granted.grants(Permissions::PRIORITY_SPEAKER),
        stage: on_stage.then_some(if speaks {
            StageRole::Speaker
        } else {
            StageRole::Listener
        }),
        limit: limited.then_some(channel.user_limit as usize),
        generator: channel.kind == ChannelType::Voice && channel.is_temp_voice_generator,
        encrypted: channel.kind == ChannelType::Voice && channel.voice_encrypted,
        call: None,
    }))
}

async fn call_one_by_one(
    pool: &SqlitePool,
    user_id: UserId,
    dm_id: ChannelId,
) -> AppResult<Result<SeatRights, Refusal>> {
    if !dms::is_recipient(pool, dm_id, user_id).await? {
        return Ok(Err(Refusal::Unknown));
    }
    let Some(dm) = dms::get(pool, dm_id).await? else {
        return Ok(Err(Refusal::Unknown));
    };
    if dm.is_system_dm {
        return Ok(Err(Refusal::SystemDm));
    }
    if dm.saved_notes {
        return Ok(Err(Refusal::SavedNotes));
    }
    if dm.is_encrypted {
        return Ok(Err(Refusal::Encrypted));
    }
    let recipients: Vec<UserId> = dm.recipients.iter().map(|member| member.id).collect();
    let mut ring = Vec::new();
    for other in recipients.iter().copied().filter(|other| *other != user_id) {
        if !friends::blocked_between(pool, user_id, other).await? {
            ring.push(other);
        } else if !dm.is_group {
            return Ok(Err(Refusal::Forbidden));
        }
    }
    Ok(Ok(SeatRights {
        stream: true,
        encrypted: dm.call_encrypted,
        call: Some(CallSeat {
            recipients,
            group: dm.is_group,
            ring,
        }),
        ..SeatRights::default()
    }))
}

fn described(found: &AppResult<Result<SeatRights, Refusal>>) -> String {
    match found {
        Ok(Ok(rights)) => granted(rights),
        Ok(Err(refusal)) => format!("refused {refusal:?}"),
        Err(_) => "unreadable".into(),
    }
}

fn granted(rights: &SeatRights) -> String {
    let mut rights = rights.clone();
    if let Some(call) = &mut rights.call {
        call.recipients.sort_unstable();
        call.ring.sort_unstable();
    }
    format!("granted {rights:?}")
}

fn verdict_of(facts: &Facts, want: &Want, now: i64) -> String {
    match decide(facts, want, now) {
        Verdict::Granted(rights) => granted(&rights),
        Verdict::Refused(refusal) => format!("refused {refusal:?}"),
        Verdict::Unreadable => "unreadable".into(),
    }
}

async fn run(pool: &SqlitePool, sql: String) {
    if let Err(error) = sqlx::query(&sql).execute(pool).await {
        panic!("{sql}: {error}");
    }
}

fn bits(dice: &mut StdRng) -> i64 {
    let chances = [
        (Permissions::VIEW_CHANNEL, 0.7),
        (Permissions::CONNECT, 0.6),
        (Permissions::SPEAK, 0.5),
        (Permissions::STREAM, 0.4),
        (Permissions::MOVE_MEMBERS, 0.15),
        (Permissions::MUTE_MEMBERS, 0.1),
        (Permissions::MANAGE_CHANNELS, 0.1),
        (Permissions::PRIORITY_SPEAKER, 0.2),
        (Permissions::ADMINISTRATOR, 0.03),
    ];
    let drawn = chances
        .into_iter()
        .filter(|(_, chance)| dice.gen_bool(*chance))
        .fold(Permissions::empty(), |drawn, (right, _)| drawn | right);
    drawn.bits() as i64
}

async fn accounts(pool: &SqlitePool, dice: &mut StdRng) {
    for number in 0..14 {
        let bot = i32::from(number == 10 || number == 11);
        let system = i32::from(number == 12);
        let disabled = i32::from(dice.gen_bool(0.05));
        let deleted = if dice.gen_bool(0.05) { "1" } else { "NULL" };
        run(
            pool,
            format!(
                "INSERT INTO users (id, username, username_canonical, password_hash, is_bot, is_system, is_disabled, deleted_at)
                 VALUES ({}, 'u{number}', 'u{number}', 'x', {bot}, {system}, {disabled}, {deleted})",
                100 + number
            ),
        )
        .await;
        for device in 0..2 {
            let ends = now() + if dice.gen_bool(0.1) { -10 } else { 1_000 };
            run(
                pool,
                format!(
                    "INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at, revoked)
                     VALUES ({}, printf('%064d', {}), {}, 0, 0, {ends}, {})",
                    1_000 + number * 2 + device,
                    number * 2 + device,
                    100 + number,
                    i32::from(dice.gen_bool(0.1))
                ),
            )
            .await;
        }
    }
    for (number, bot) in [(0, 110), (1, 111)] {
        run(
            pool,
            format!(
                "INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
                 VALUES ({number}, {}, 'a', {bot}, printf('%064d', 900 + {number}), 0)",
                100 + dice.gen_range(0..10)
            ),
        )
        .await;
    }
}

async fn rooms(pool: &SqlitePool, dice: &mut StdRng, number: i64) {
    let guild = 200 + number;
    let first = 400 + number * 10;
    for category in 0..2 {
        run(
            pool,
            format!(
                "INSERT INTO channels (id, guild_id, name, kind, position)
                 VALUES ({}, {guild}, 'k', 'category', 0)",
                first + category
            ),
        )
        .await;
    }
    for channel in 2..8 {
        let kind = if channel < 7 { "voice" } else { "text" };
        let parent = match dice.gen_range(0..3) {
            2 => "NULL".to_owned(),
            category => (first + category).to_string(),
        };
        let id = first + channel;
        let limit = if dice.gen_bool(0.3) {
            dice.gen_range(1..9)
        } else {
            0
        };
        let generator = i32::from(kind == "voice" && dice.gen_bool(0.15));
        run(
            pool,
            format!(
                "INSERT INTO channels (id, guild_id, name, kind, position, parent_id, user_limit, is_temp_voice_generator)
                 VALUES ({id}, {guild}, 'c', '{kind}', {channel}, {parent}, {limit}, {generator})"
            ),
        )
        .await;
        if kind == "voice" && dice.gen_bool(0.3) {
            run(
                pool,
                format!("INSERT INTO stage_channels (channel_id) VALUES ({id})"),
            )
            .await;
            for member in 0..12 {
                if dice.gen_bool(0.3) {
                    run(
                        pool,
                        format!(
                            "INSERT INTO stage_speakers (channel_id, user_id, promoted_at)
                             VALUES ({id}, {}, 0)",
                            100 + member
                        ),
                    )
                    .await;
                }
            }
        } else if dice.gen_bool(0.05) {
            run(
                pool,
                format!("INSERT INTO forum_channels (channel_id) VALUES ({id})"),
            )
            .await;
        }
    }
}

async fn members(pool: &SqlitePool, dice: &mut StdRng, number: i64) {
    let guild = 200 + number;
    for member in 0..13 {
        if dice.gen_bool(0.2) {
            continue;
        }
        let id = 100 + member;
        let joined = now() - if dice.gen_bool(0.5) { 1_000 } else { 10 };
        run(
            pool,
            format!(
                "INSERT INTO guild_members (guild_id, user_id, joined_at)
                 VALUES ({guild}, {id}, datetime({joined}, 'unixepoch'))"
            ),
        )
        .await;
        for role in 0..5 {
            if dice.gen_bool(0.3) {
                run(
                    pool,
                    format!(
                        "INSERT INTO member_roles (guild_id, user_id, role_id)
                         VALUES ({guild}, {id}, {})",
                        300 + number * 10 + role
                    ),
                )
                .await;
            }
        }
        if dice.gen_bool(0.2) {
            let until = [
                "NULL".to_owned(),
                (now() + 500).to_string(),
                (now() - 5).to_string(),
            ][dice.gen_range(0..3)]
            .clone();
            run(
                pool,
                format!(
                    "INSERT INTO guild_member_sanctions (guild_id, user_id, communication_disabled_until, server_mute, server_deaf)
                     VALUES ({guild}, {id}, {until}, {}, {})",
                    dice.gen_range(0..2),
                    dice.gen_range(0..2)
                ),
            )
            .await;
        }
        if dice.gen_bool(0.08) {
            run(
                pool,
                format!(
                    "INSERT INTO guild_screening_pending (guild_id, user_id, joined_at)
                     VALUES ({guild}, {id}, 0)"
                ),
            )
            .await;
        }
    }
}

async fn overwrites(pool: &SqlitePool, dice: &mut StdRng, number: i64) {
    for channel in 0..8 {
        for _ in 0..dice.gen_range(0..6) {
            let (target, kind) = match dice.gen_range(0..4) {
                0 => (200 + number, "role"),
                1 | 2 => (
                    300 + dice.gen_range(0..3) * 10 + dice.gen_range(0..5),
                    "role",
                ),
                _ => (100 + dice.gen_range(0..13), "member"),
            };
            let (allow, deny) = (bits(dice), bits(dice));
            run(
                pool,
                format!(
                    "INSERT OR IGNORE INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
                     VALUES ({}, {target}, '{kind}', {}, {})",
                    400 + number * 10 + channel,
                    allow & !deny,
                    deny & !allow
                ),
            )
            .await;
        }
    }
}

async fn guild(pool: &SqlitePool, dice: &mut StdRng, number: i64) {
    let guild = 200 + number;
    run(
        pool,
        format!(
            "INSERT INTO guilds (id, name, owner_id) VALUES ({guild}, 'g', {})",
            100 + dice.gen_range(0..10)
        ),
    )
    .await;
    run(
        pool,
        format!(
            "INSERT INTO roles (id, guild_id, name, permissions, position)
             VALUES ({guild}, {guild}, 'e', {}, 0)",
            bits(dice)
        ),
    )
    .await;
    for role in 0..5 {
        run(
            pool,
            format!(
                "INSERT INTO roles (id, guild_id, name, permissions, position)
                 VALUES ({}, {guild}, 'r', {}, {})",
                300 + number * 10 + role,
                bits(dice) & bits(dice),
                role + 1
            ),
        )
        .await;
    }
    rooms(pool, dice, number).await;
    if dice.gen_bool(0.3) {
        let until = now() + if dice.gen_bool(0.3) { -5 } else { 500 };
        run(
            pool,
            format!(
                "INSERT INTO guild_raid_states (guild_id, started_at, since, until, hold_newcomers)
                 VALUES ({guild}, {0}, {0}, {until}, {1})",
                now() - 50,
                i32::from(dice.gen_bool(0.8))
            ),
        )
        .await;
    }
    members(pool, dice, number).await;
    overwrites(pool, dice, number).await;
}

async fn conversations(pool: &SqlitePool, dice: &mut StdRng) {
    for number in 0..8 {
        let kind = dice.gen_range(0..10);
        run(
            pool,
            format!(
                "INSERT INTO dm_channels (id, is_group, saved_notes, is_encrypted) VALUES ({}, {}, {}, {})",
                500 + number,
                i32::from(kind < 4),
                i32::from(kind == 8),
                i32::from(kind == 9)
            ),
        )
        .await;
        let people = if kind < 4 { dice.gen_range(1..8) } else { 2 };
        for _ in 0..people {
            run(
                pool,
                format!(
                    "INSERT OR IGNORE INTO dm_recipients (dm_id, user_id) VALUES ({}, {})",
                    500 + number,
                    100 + dice.gen_range(0..14)
                ),
            )
            .await;
        }
    }
    for _ in 0..12 {
        let kind = if dice.gen_bool(0.6) {
            "blocked"
        } else {
            "friend"
        };
        let (left, right) = (dice.gen_range(0..14), dice.gen_range(0..14));
        if left != right {
            run(
                pool,
                format!(
                    "INSERT OR IGNORE INTO relationships (user_id, target_id, kind)
                     VALUES ({}, {}, '{kind}')",
                    100 + left,
                    100 + right
                ),
            )
            .await;
        }
    }
}

async fn populated(db: &Db, seed: u64) -> StdRng {
    let mut dice = StdRng::seed_from_u64(seed);
    for table in [
        "sessions",
        "stage_speakers",
        "channel_overwrites",
        "member_roles",
        "guild_member_sanctions",
        "guild_screening_pending",
        "guild_raid_states",
        "guild_members",
        "dm_recipients",
        "channels",
        "roles",
        "guilds",
        "applications",
        "dm_channels",
        "relationships",
        "users",
    ] {
        run(&db.pool, format!("DELETE FROM {table}")).await;
    }
    accounts(&db.pool, &mut dice).await;
    for number in 0..3 {
        guild(&db.pool, &mut dice, number).await;
    }
    conversations(&db.pool, &mut dice).await;
    dice
}

fn token(number: u64) -> String {
    format!("{number:064}")
}

fn everything(dice: &mut StdRng) -> Vec<Want> {
    let mut wants = Vec::new();
    for id in 100..114u64 {
        let session = |dice: &mut StdRng| {
            dice.gen_bool(0.8)
                .then(|| SessionId::from_u64(1_000 + (id - 100) * 2 + dice.gen_range(0..2)))
        };
        for number in 0..3u64 {
            for channel in 0..8u64 {
                let guild = if dice.gen_bool(0.05) {
                    200 + dice.gen_range(0..3)
                } else {
                    200 + number
                };
                let place = Place {
                    guild_id: Some(GuildId::from_u64(guild)),
                    channel_id: ChannelId::from_u64(400 + number * 10 + channel),
                    session: session(dice),
                    bot: id == 110 || id == 111,
                };
                wants.push(Want::Seat(user(id), place));
                wants.push(Want::Sight(Sight {
                    user_id: user(id),
                    guild_id: GuildId::from_u64(guild),
                    channel_id: place.channel_id,
                    connects: dice.gen_bool(0.5),
                }));
            }
        }
        for dm_id in 500..509u64 {
            let place = Place {
                guild_id: None,
                channel_id: ChannelId::from_u64(dm_id),
                session: session(dice),
                bot: false,
            };
            wants.push(Want::Seat(user(id), place));
        }
        for device in 0..3 {
            let session = SessionId::from_u64(1_000 + (id - 100) * 2 + device);
            wants.push(Want::Session(user(id), session));
        }
    }
    for (number, id) in [(900, 110), (901, 111), (901, 110), (902, 111)] {
        wants.push(Want::Bot(user(id), token(number)));
    }
    wants
}

async fn asked_one_by_one(pool: &SqlitePool, want: &Want, now: i64) -> String {
    let standing = |alive: AppResult<bool>| match alive {
        Ok(true) => granted(&SeatRights::default()),
        Ok(false) => format!("refused {:?}", Refusal::Session),
        Err(_) => "unreadable".into(),
    };
    match want {
        Want::Seat(user_id, place) => described(&one_by_one(pool, *user_id, *place, now).await),
        Want::Sight(sight) => {
            let found =
                roles::channel_permissions(pool, sight.guild_id, sight.channel_id, sight.user_id)
                    .await;
            let known = channels::get(pool, sight.channel_id)
                .await
                .map(|channel| channel.filter(|channel| channel.guild_id == sight.guild_id));
            let mut required = Permissions::VIEW_CHANNEL;
            if sight.connects {
                required |= Permissions::CONNECT;
            }
            match (found, known) {
                (Ok(Some(rights)), Ok(Some(_))) if rights.contains(required) => {
                    granted(&SeatRights::default())
                }
                (Ok(Some(_)), Ok(Some(_))) => format!("refused {:?}", Refusal::Forbidden),
                (Ok(_), Ok(_)) => format!("refused {:?}", Refusal::Unknown),
                _ => "unreadable".into(),
            }
        }
        Want::Session(user_id, session) => standing(
            sessions::alive(pool, *session, *user_id)
                .await
                .map_err(Into::into),
        ),
        Want::Bot(user_id, token_hash) => standing(
            applications::authenticate(pool, token_hash)
                .await
                .map(|bot| bot.is_some_and(|bot| bot.bot_user_id == *user_id))
                .map_err(Into::into),
        ),
    }
}

async fn read_together(db: &Db, wants: &[Want]) -> Facts {
    let mut wanted = Wanted::default();
    for want in wants {
        want.add_to(&mut wanted);
    }
    let loaded = load(&db.rights, &wanted, None).await.expect("a reading");
    assert!(loaded.broken.is_none(), "{:?}", loaded.broken);
    loaded.facts
}

#[tokio::test]
async fn the_common_reading_says_what_every_other_reading_of_the_server_says() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut compared = 0;
    for seed in 0..BASES {
        let mut dice = populated(&db, seed).await;
        let wants = everything(&mut dice);
        let facts = read_together(&db, &wants).await;
        let now = now();
        for want in &wants {
            let together = verdict_of(&facts, want, now);
            let alone = asked_one_by_one(&db.pool, want, now).await;
            assert_eq!(together, alone, "seed {seed}, {want:?}");
            let kind = alone.split(['{', '(']).next().unwrap_or_default();
            *kinds.entry(kind.trim().to_owned()).or_default() += 1;
            compared += 1;
        }
    }
    assert!(compared > 9_000, "{compared}");
    for kind in [
        "granted SeatRights",
        "refused Session",
        "refused Unknown",
        "refused Forbidden",
        "refused Bot",
        "refused Restricted",
        "refused NotVoice",
        "refused SystemDm",
        "refused SavedNotes",
        "refused Encrypted",
    ] {
        assert!(kinds.get(kind).is_some_and(|seen| *seen > 0), "{kinds:?}");
    }
}

async fn damage(db: &Db, (table, change): (&str, &str)) {
    let mut connection = db.pool.acquire().await.expect("a connection");
    for sql in [
        "PRAGMA ignore_check_constraints = ON",
        "PRAGMA foreign_keys = OFF",
        &format!("UPDATE {table} SET {change}"),
        "PRAGMA ignore_check_constraints = OFF",
        "PRAGMA foreign_keys = ON",
    ] {
        if let Err(error) = sqlx::query(sql).execute(&mut *connection).await {
            panic!("{sql}: {error}");
        }
    }
}

#[tokio::test]
async fn a_damaged_value_makes_unreadable_what_it_touches_and_changes_nothing_else() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for damaged in DAMAGES {
        let (mut unreadable, mut untouched) = (0, 0);
        for seed in 0..DAMAGED_BASES {
            let mut dice = populated(&db, 500 + seed).await;
            let wants = everything(&mut dice);
            let sound = read_together(&db, &wants).await;
            damage(&db, damaged).await;
            let facts = read_together(&db, &wants).await;
            let now = now();
            for want in &wants {
                let (before, after) =
                    (verdict_of(&sound, want, now), verdict_of(&facts, want, now));
                if after == "unreadable" {
                    unreadable += 1;
                } else {
                    assert_eq!(before, after, "{damaged:?}, seed {seed}, {want:?}");
                    untouched += 1;
                }
            }
        }
        assert!(unreadable > 0, "{damaged:?} was never seen");
        assert!(
            untouched > unreadable / 4,
            "{damaged:?}: {unreadable} against {untouched}"
        );
    }
}
