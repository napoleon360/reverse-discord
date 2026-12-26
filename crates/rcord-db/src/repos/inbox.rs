use super::dms;
use super::messages::map_message;
use rcord_proto::ids::{GuildId, MessageId, UserId};
use rcord_proto::inbox::MentionReason;
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use sqlx::SqlitePool;

type ChannelHitRow = (
    i64,
    i64,
    i64,
    String,
    i32,
    Option<i64>,
    i32,
    i32,
    i32,
    Option<i64>,
    i32,
    Option<i64>,
    i32,
    i64,
    i64,
);

type DmHitRow = (
    i64,
    i64,
    i64,
    String,
    i32,
    Option<i64>,
    i32,
    i32,
    i32,
    i32,
    Option<i64>,
    i64,
);

const CHANNEL_FIELDS: &str = "m.id, m.channel_id, m.author_id, m.content, m.edited, m.reply_to, m.pinned,
     m.mention_everyone, m.embeds_suppressed, m.thread_id, m.silent, m.expires_at, m.spoiler AS spoiler, c.guild_id AS guild_id";
const CHANNEL_LIVE: &str =
    "m.deleted = 0 AND m.thread_id IS NULL AND m.author_id <> ?1 AND m.id < ?2
     AND (?4 IS NULL OR c.guild_id = ?4)
     AND EXISTS (SELECT 1 FROM guild_members g WHERE g.guild_id = c.guild_id AND g.user_id = ?1)
     AND NOT EXISTS (SELECT 1 FROM user_ignores ig WHERE ig.user_id = ?1 AND ig.target_user_id = m.author_id)";
const DM_FIELDS: &str = "m.id, m.dm_id, m.author_id, m.content, m.edited, m.reply_to_id, m.pinned,
     m.mention_everyone, m.embeds_suppressed, m.silent, m.expires_at";
const DM_LIVE: &str = "m.deleted = 0 AND m.author_id <> ?1 AND m.id < ?2
     AND EXISTS (SELECT 1 FROM dm_recipients r
                 WHERE r.dm_id = m.dm_id AND r.user_id = ?1 AND r.request_status IS NULL)
     AND NOT EXISTS (SELECT 1 FROM user_ignores ig WHERE ig.user_id = ?1 AND ig.target_user_id = m.author_id)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelMention {
    pub guild_id: GuildId,
    pub message: Message,
    pub reason: MentionReason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DmMention {
    pub message: DmMessage,
    pub reason: MentionReason,
}

fn cursor(before: Option<MessageId>) -> i64 {
    before.map_or(i64::MAX, |id| id.as_u64() as i64)
}

pub async fn channel_mentions(
    pool: &SqlitePool,
    user_id: UserId,
    before: Option<MessageId>,
    limit: i64,
) -> sqlx::Result<Vec<ChannelMention>> {
    channel_mentions_in(pool, user_id, None, before, limit).await
}

pub async fn channel_mentions_in(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: Option<GuildId>,
    before: Option<MessageId>,
    limit: i64,
) -> sqlx::Result<Vec<ChannelMention>> {
    let user = MentionReason::User.code();
    let role = MentionReason::Role.code();
    let everyone = MentionReason::Everyone.code();
    let rows = sqlx::query_as::<_, ChannelHitRow>(&format!(
        "SELECT id, channel_id, author_id, content, edited, reply_to, pinned, mention_everyone,
                embeds_suppressed, thread_id, silent, expires_at, spoiler, guild_id, MIN(reason)
         FROM (
             SELECT * FROM (
                 SELECT {CHANNEL_FIELDS}, {user} AS reason
                 FROM message_mentions mm
                 JOIN messages m ON m.id = mm.message_id
                 JOIN channels c ON c.id = m.channel_id
                 WHERE mm.user_id = ?1 AND {CHANNEL_LIVE}
                 ORDER BY m.id DESC LIMIT ?3)
             UNION ALL
             SELECT * FROM (
                 SELECT {CHANNEL_FIELDS}, {role} AS reason
                 FROM member_roles mr
                 JOIN message_role_mentions mrm ON mrm.role_id = mr.role_id
                 JOIN messages m ON m.id = mrm.message_id
                 JOIN channels c ON c.id = m.channel_id AND c.guild_id = mr.guild_id
                 WHERE mr.user_id = ?1 AND {CHANNEL_LIVE}
                 ORDER BY m.id DESC LIMIT ?3)
             UNION ALL
             SELECT * FROM (
                 SELECT {CHANNEL_FIELDS}, {everyone} AS reason
                 FROM guild_members gm
                 JOIN channels c ON c.guild_id = gm.guild_id
                 JOIN messages m ON m.channel_id = c.id AND m.mention_everyone = 1
                 WHERE gm.user_id = ?1 AND {CHANNEL_LIVE}
                 ORDER BY m.id DESC LIMIT ?3)
         )
         GROUP BY id
         ORDER BY id DESC
         LIMIT ?3"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(cursor(before))
    .bind(limit.max(1))
    .bind(guild_id.map(|id| id.as_u64() as i64))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                channel_id,
                author_id,
                content,
                edited,
                reply_to,
                pinned,
                everyone,
                suppressed,
                thread_id,
                silent,
                expires_at,
                spoiler,
                guild_id,
                reason,
            )| ChannelMention {
                guild_id: GuildId::from_u64(guild_id as u64),
                message: map_message((
                    id, channel_id, author_id, content, edited, reply_to, pinned, everyone,
                    suppressed, thread_id, silent, expires_at, spoiler,
                )),
                reason: MentionReason::from_code(reason),
            },
        )
        .collect())
}

pub async fn dm_mentions(
    pool: &SqlitePool,
    user_id: UserId,
    before: Option<MessageId>,
    limit: i64,
) -> sqlx::Result<Vec<DmMention>> {
    let user = MentionReason::User.code();
    let close_friend = MentionReason::CloseFriend.code();
    let rows = sqlx::query_as::<_, DmHitRow>(&format!(
        "SELECT id, dm_id, author_id, content, edited, reply_to_id, pinned, mention_everyone,
                embeds_suppressed, silent, expires_at, MIN(reason)
         FROM (
             SELECT * FROM (
                 SELECT {DM_FIELDS}, {user} AS reason
                 FROM dm_message_mentions dmm
                 JOIN dm_messages m ON m.id = dmm.message_id
                 WHERE dmm.user_id = ?1 AND {DM_LIVE}
                 ORDER BY m.id DESC LIMIT ?3)
             UNION ALL
             SELECT * FROM (
                 SELECT {DM_FIELDS}, {close_friend} AS reason
                 FROM dm_recipients own
                 JOIN dm_messages m ON m.dm_id = own.dm_id
                 JOIN user_close_friends cf ON cf.user_id = ?1 AND cf.friend_id = m.author_id
                 WHERE own.user_id = ?1 AND {DM_LIVE}
                 ORDER BY m.id DESC LIMIT ?3)
         )
         GROUP BY id
         ORDER BY id DESC
         LIMIT ?3"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(cursor(before))
    .bind(limit.max(1))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                dm_id,
                author_id,
                content,
                edited,
                reply_to,
                pinned,
                everyone,
                suppressed,
                silent,
                expires_at,
                reason,
            )| DmMention {
                message: dms::map_message((
                    id, dm_id, author_id, content, edited, reply_to, pinned, everyone, suppressed,
                    silent, expires_at, None, None, None,
                )),
                reason: MentionReason::from_code(reason),
            },
        )
        .collect())
}
