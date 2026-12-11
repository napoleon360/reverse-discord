use super::sounds::{self, StoredSound};
use rcord_proto::identity::{EntranceSound, EntranceSoundChoice};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::soundboard::builtin_sound;
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq)]
pub enum Entrance {
    Builtin(&'static str),
    Sound(StoredSound),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Guild(GuildId),
}

type StoredRow = (Option<String>, Option<i64>);

fn described(builtin: Option<String>, sound: Option<StoredSound>) -> Option<EntranceSound> {
    if let Some(sound) = sound {
        return Some(EntranceSound {
            builtin: None,
            sound_id: Some(sound.id),
            guild_id: Some(sound.guild_id),
            name: sound.name,
        });
    }
    builtin
        .as_deref()
        .and_then(builtin_sound)
        .map(|found| EntranceSound {
            builtin: Some(found.key.to_string()),
            sound_id: None,
            guild_id: None,
            name: found.name.to_string(),
        })
}

async fn sound_by_id(pool: &SqlitePool, sound_id: i64) -> sqlx::Result<Option<StoredSound>> {
    let row = sqlx::query_as::<_, (i64,)>("SELECT guild_id FROM guild_sounds WHERE id = ?")
        .bind(sound_id)
        .fetch_optional(pool)
        .await?;
    match row {
        Some((guild_id,)) => {
            sounds::find(
                pool,
                GuildId::from_u64(guild_id as u64),
                Snowflake::from_u64(sound_id as u64),
            )
            .await
        }
        None => Ok(None),
    }
}

async fn stored(pool: &SqlitePool, user_id: UserId, scope: Scope) -> sqlx::Result<StoredRow> {
    let row = match scope {
        Scope::Global => {
            sqlx::query_as::<_, StoredRow>(
                "SELECT entrance_builtin, entrance_sound_id FROM users WHERE id = ?",
            )
            .bind(user_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?
        }
        Scope::Guild(guild_id) => {
            sqlx::query_as::<_, StoredRow>(
                "SELECT entrance_builtin, entrance_sound_id FROM guild_members
                 WHERE guild_id = ? AND user_id = ?",
            )
            .bind(guild_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?
        }
    };
    Ok(row.unwrap_or((None, None)))
}

pub async fn describe(
    pool: &SqlitePool,
    user_id: UserId,
    scope: Scope,
) -> sqlx::Result<Option<EntranceSound>> {
    let (builtin, sound_id) = stored(pool, user_id, scope).await?;
    let sound = match sound_id {
        Some(id) => sound_by_id(pool, id).await?,
        None => None,
    };
    Ok(described(builtin, sound))
}

pub async fn sound_guild_for_member(
    pool: &SqlitePool,
    sound_id: Snowflake,
    user_id: UserId,
) -> sqlx::Result<Option<GuildId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT s.guild_id FROM guild_sounds s
         JOIN guild_members m ON m.guild_id = s.guild_id AND m.user_id = ?
         WHERE s.id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(sound_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(guild_id,)| GuildId::from_u64(guild_id as u64)))
}

pub async fn set(
    pool: &SqlitePool,
    user_id: UserId,
    scope: Scope,
    choice: Option<&EntranceSoundChoice>,
) -> sqlx::Result<bool> {
    let builtin = choice.and_then(|choice| choice.builtin.as_deref());
    let sound_id = choice
        .and_then(|choice| choice.sound_id)
        .map(|id| id.as_u64() as i64);
    let updated = match scope {
        Scope::Global => sqlx::query(
            "UPDATE users SET entrance_builtin = ?, entrance_sound_id = ?
             WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(builtin)
        .bind(sound_id)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected(),
        Scope::Guild(guild_id) => sqlx::query(
            "UPDATE guild_members SET entrance_builtin = ?, entrance_sound_id = ?
             WHERE guild_id = ? AND user_id = ?",
        )
        .bind(builtin)
        .bind(sound_id)
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected(),
    };
    Ok(updated > 0)
}

pub async fn effective(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Entrance>> {
    let local = stored(pool, user_id, Scope::Guild(guild_id)).await?;
    let (builtin, sound_id) = if local.0.is_some() || local.1.is_some() {
        local
    } else {
        stored(pool, user_id, Scope::Global).await?
    };
    if let Some(sound_id) = sound_id {
        return Ok(
            sounds::find(pool, guild_id, Snowflake::from_u64(sound_id as u64))
                .await?
                .map(Entrance::Sound),
        );
    }
    Ok(builtin
        .as_deref()
        .and_then(builtin_sound)
        .map(|found| Entrance::Builtin(found.key)))
}
