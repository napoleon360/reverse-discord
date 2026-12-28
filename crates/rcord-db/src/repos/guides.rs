use super::begin_immediate;
use rcord_proto::guide::{ExportedGuideTask, GuideResource, GuideTask, GuideTaskKind};
use rcord_proto::ids::{ChannelId, GuildId, RoleId, UserId};
use sqlx::SqlitePool;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredGuide {
    pub enabled: bool,
    pub welcome: String,
    pub author_id: Option<UserId>,
    pub tasks: Vec<GuideTask>,
    pub resources: Vec<GuideResource>,
    pub updated_at: i64,
}

pub async fn get(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<StoredGuide>> {
    let row = sqlx::query_as::<_, (bool, String, Option<i64>, String, String, i64)>(
        "SELECT enabled, welcome, author_id, tasks_json, resources_json, updated_at
         FROM guild_guides WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(enabled, welcome, author_id, tasks, resources, updated_at)| StoredGuide {
            enabled,
            welcome,
            author_id: author_id.map(|id| UserId::from_u64(id as u64)),
            tasks: serde_json::from_str(&tasks).unwrap_or_default(),
            resources: serde_json::from_str(&resources).unwrap_or_default(),
            updated_at,
        },
    ))
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    guide: &StoredGuide,
    read: Option<i64>,
) -> sqlx::Result<bool> {
    let guild = guild_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (String, i64)>(
        "SELECT tasks_json, updated_at FROM guild_guides WHERE guild_id = ?",
    )
    .bind(guild)
    .fetch_optional(&mut *tx)
    .await?;
    if current.as_ref().map(|(_, updated_at)| *updated_at) != read {
        tx.rollback().await?;
        return Ok(false);
    }
    let before = current
        .map(|(tasks, _)| serde_json::from_str::<Vec<GuideTask>>(&tasks).unwrap_or_default())
        .unwrap_or_default();
    let kept: Vec<&str> = guide
        .tasks
        .iter()
        .filter(|task| {
            before.iter().any(|known| {
                (&known.id, known.kind, known.channel_id) == (&task.id, task.kind, task.channel_id)
            })
        })
        .map(|task| task.id.as_str())
        .collect();
    sqlx::query(
        "INSERT INTO guild_guides (guild_id, enabled, welcome, author_id, tasks_json, resources_json, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             enabled = excluded.enabled,
             welcome = excluded.welcome,
             author_id = excluded.author_id,
             tasks_json = excluded.tasks_json,
             resources_json = excluded.resources_json,
             updated_at = excluded.updated_at",
    )
    .bind(guild)
    .bind(guide.enabled)
    .bind(&guide.welcome)
    .bind(guide.author_id.map(|id| id.as_u64() as i64))
    .bind(serde_json::json!(guide.tasks).to_string())
    .bind(serde_json::json!(guide.resources).to_string())
    .bind(guide.updated_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM guild_guide_progress
         WHERE guild_id = ? AND task_id NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(guild)
    .bind(serde_json::json!(kept).to_string())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn done(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT task_id FROM guild_guide_progress WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(task,)| task).collect())
}

pub async fn fact(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    task: &GuideTask,
) -> sqlx::Result<bool> {
    let statement = match task.kind {
        GuideTaskKind::AcceptRules => {
            "SELECT NOT EXISTS (SELECT 1 FROM guild_screening_pending
                                WHERE guild_id = ?1 AND user_id = ?2) AND ?3 IS NULL"
        }
        GuideTaskKind::ReadChannel => {
            "SELECT EXISTS (SELECT 1 FROM channel_read_states r
                            JOIN channels c ON c.id = r.channel_id AND c.guild_id = ?1
                            WHERE r.user_id = ?2 AND r.channel_id = ?3 AND r.last_read_message_id > 0)"
        }
        GuideTaskKind::PostMessage => {
            "SELECT EXISTS (SELECT 1 FROM messages m
                            JOIN channels c ON c.id = m.channel_id AND c.guild_id = ?1
                            WHERE m.author_id = ?2 AND m.channel_id = ?3 AND m.deleted = 0)"
        }
        GuideTaskKind::ChooseRole => {
            "SELECT EXISTS (SELECT 1 FROM member_roles mr
                            WHERE mr.guild_id = ?1 AND mr.user_id = ?2 AND ?3 IS NULL
                              AND mr.role_id <> ?1
                              AND NOT EXISTS (SELECT 1 FROM application_installs a
                                              WHERE a.guild_id = ?1 AND a.role_id = mr.role_id))"
        }
        GuideTaskKind::CompleteProfile => {
            "SELECT EXISTS (SELECT 1 FROM guild_members
                            WHERE guild_id = ?1 AND user_id = ?2 AND ?3 IS NULL
                              AND (nickname IS NOT NULL OR guild_avatar_path IS NOT NULL
                                   OR guild_bio IS NOT NULL))"
        }
    };
    let (done,) = sqlx::query_as::<_, (bool,)>(statement)
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .bind(task.channel_id.map(|id| id.as_u64() as i64))
        .fetch_one(pool)
        .await?;
    Ok(done)
}

pub async fn has_messages(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<bool> {
    let (found,) = sqlx::query_as::<_, (bool,)>(
        "SELECT EXISTS (SELECT 1 FROM messages WHERE channel_id = ? AND deleted = 0)",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(found)
}

pub async fn offers_a_role(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    let offered: Vec<RoleId> = super::onboarding::get(pool, guild_id)
        .await?
        .filter(|found| found.enabled)
        .map(|found| {
            found
                .prompts
                .into_iter()
                .flat_map(|prompt| prompt.options)
                .flat_map(|option| option.role_ids)
                .collect()
        })
        .unwrap_or_default();
    if offered.is_empty() {
        return Ok(false);
    }
    let known = super::roles::list(pool, guild_id).await?;
    Ok(known.iter().any(|role| offered.contains(&role.id)))
}

pub async fn record(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    task_ids: &[String],
    now: i64,
) -> sqlx::Result<bool> {
    if task_ids.is_empty() {
        return Ok(false);
    }
    let recorded = sqlx::query(
        "INSERT OR IGNORE INTO guild_guide_progress (guild_id, user_id, task_id, done_at)
         SELECT m.guild_id, m.user_id, t.value, ?3
         FROM guild_members m, json_each(?4) t
         WHERE m.guild_id = ?1 AND m.user_id = ?2",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .bind(serde_json::json!(task_ids).to_string())
    .execute(pool)
    .await?;
    Ok(recorded.rows_affected() > 0)
}

pub async fn is_hidden(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM guild_guide_hidden WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn set_hidden(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    hidden: bool,
    now: i64,
) -> sqlx::Result<()> {
    let statement = if hidden {
        "INSERT OR IGNORE INTO guild_guide_hidden (guild_id, user_id, hidden_at)
         SELECT guild_id, user_id, ?3 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2"
    } else {
        "DELETE FROM guild_guide_hidden WHERE guild_id = ?1 AND user_id = ?2 AND ?3 IS NOT NULL"
    };
    sqlx::query(statement)
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .bind(now)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn existing_channels(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<HashSet<ChannelId>> {
    let rows = sqlx::query_as::<_, (i64,)>("SELECT id FROM channels WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedGuideTask>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT guild_id, task_id, done_at FROM guild_guide_progress
         WHERE user_id = ? ORDER BY guild_id, done_at, task_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id, task_id, done_at)| ExportedGuideTask {
            guild_id: GuildId::from_u64(guild_id as u64),
            task_id,
            done_at,
        })
        .collect())
}
