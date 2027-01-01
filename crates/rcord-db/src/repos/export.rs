use super::erasing::{outlives, ERASED_ROOMS};
use super::{
    bookmarks, close_friends, full_profile, notes, polls, preferences, reminders, roles, sessions,
    users,
};
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, SessionId, UserId};
use rcord_proto::interaction::AppMessage;
use rcord_proto::safety::FamilyRole;
use rcord_proto::security::{
    describe_device, DataExport, ExportedAccount, ExportedAttachment, ExportedBookmark,
    ExportedDmMessage, ExportedGuild, ExportedMessage, ExportedPollVote, ExportedRelationship,
    ExportedSafety, SessionInfo, EXPORT_FORMAT, EXPORT_VERSION,
};
use sqlx::SqlitePool;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::future::Future;

pub const EXPORT_PAGE_ROWS: i64 = 500;
pub const FIRST_PAGE: i64 = i64::MIN;
const HIDDEN_ROOM: &str = "salon inaccessible";

type MessageRow = (
    i64,
    i64,
    i64,
    String,
    String,
    Option<i64>,
    i64,
    i64,
    i64,
    String,
);

type DmMessageRow = (i64, i64, String, Option<i64>, i64, i64, String);

type AttachmentRow = (
    i64,
    Option<i64>,
    Option<i64>,
    String,
    Option<String>,
    i64,
    i64,
    String,
);

fn snowflake(raw: i64) -> MessageId {
    MessageId::from_u64(raw as u64)
}

type AccountExportRow = (
    String,
    i64,
    i64,
    i64,
    Option<i64>,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<i64>,
);

async fn account(pool: &SqlitePool, id: i64) -> sqlx::Result<Option<ExportedAccount>> {
    let row = sqlx::query_as::<_, AccountExportRow>(
        "SELECT created_at, is_instance_admin, totp_enabled, storage_used_bytes,
                storage_quota_bytes, presence_status, email, email_verified_at, pending_email,
                username_changed_at
         FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let passkeys = super::passkeys::exported(pool, UserId::from_u64(id as u64)).await?;
    let (
        created_at,
        admin,
        totp,
        used,
        quota,
        presence,
        email,
        email_verified_at,
        pending_email,
        username_changed_at,
    ) = row;
    Ok(Some(ExportedAccount {
        created_at,
        is_instance_admin: admin != 0,
        totp_enabled: totp != 0,
        storage_used_bytes: used,
        storage_quota_bytes: quota,
        presence_status: PresenceStatus::parse(&presence).unwrap_or_default(),
        email,
        email_verified_at,
        pending_email,
        username_changed_at,
        passkeys,
    }))
}

type GuildExportRow = (
    i64,
    String,
    i64,
    Option<String>,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
);

async fn guilds(pool: &SqlitePool, id: i64) -> sqlx::Result<Vec<ExportedGuild>> {
    let rows = sqlx::query_as::<_, GuildExportRow>(
        "SELECT g.id, g.name, g.owner_id = gm.user_id, gm.nickname, gm.joined_at,
                gm.guild_bio, gm.accent_color, gm.guild_avatar_path
         FROM guild_members gm JOIN guilds g ON g.id = gm.guild_id
         WHERE gm.user_id = ? ORDER BY g.id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let user_id = UserId::from_u64(id as u64);
    let mut exported = Vec::with_capacity(rows.len());
    for (guild_id, name, owner, nick, joined_at, bio, accent_color, avatar_url) in rows {
        let guild_id = GuildId::from_u64(guild_id as u64);
        let server_profile = match super::profiles::get(pool, guild_id, user_id).await? {
            Some(mut profile) => {
                profile.entrance_sound = super::entrance::describe(
                    pool,
                    user_id,
                    super::entrance::Scope::Guild(guild_id),
                )
                .await?;
                Some(profile)
            }
            None => None,
        };
        exported.push(ExportedGuild {
            id: guild_id,
            name,
            owner: owner != 0,
            nick,
            joined_at,
            bio,
            accent_color: accent_color.and_then(|value| u32::try_from(value).ok()),
            avatar_url,
            server_profile,
        });
    }
    Ok(exported)
}

async fn relationships(pool: &SqlitePool, id: i64) -> sqlx::Result<Vec<ExportedRelationship>> {
    let rows = sqlx::query_as::<_, (i64, String, String, Option<String>)>(
        "SELECT r.target_id, u.username, r.kind, r.friend_nickname
         FROM relationships r JOIN users u ON u.id = r.target_id
         WHERE r.user_id = ? ORDER BY r.target_id",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(target, username, kind, nickname)| ExportedRelationship {
            user_id: UserId::from_u64(target as u64),
            username,
            kind,
            nickname,
        })
        .collect())
}

pub async fn messages_page(
    pool: &SqlitePool,
    user_id: UserId,
    after: i64,
    limit: i64,
) -> sqlx::Result<Vec<ExportedMessage>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT m.id, c.guild_id, m.channel_id, c.name, m.content, m.reply_to,
                m.edited, m.pinned, m.spoiler, m.created_at
         FROM (
             SELECT id FROM (
                 SELECT id FROM messages
                 WHERE author_id = ?1 AND deleted = 0 AND id > ?2
                   AND channel_id NOT IN {ERASED_ROOMS}
                 ORDER BY id LIMIT ?3)
             UNION
             SELECT id FROM (
                 SELECT own.id FROM message_app_data a JOIN messages own ON own.id = a.message_id
                 WHERE a.personal_user_id = ?1 AND own.deleted = 0 AND a.message_id > ?2
                   AND own.channel_id NOT IN {ERASED_ROOMS}
                 ORDER BY a.message_id LIMIT ?3)
         ) said
         JOIN messages m ON m.id = said.id
         JOIN channels c ON c.id = m.channel_id
         ORDER BY m.id LIMIT ?3"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let ids: Vec<MessageId> = rows.iter().map(|row| snowflake(row.0)).collect();
    let mut apps = super::message_apps::among(pool, &ids).await?;
    let mut seen: HashMap<i64, Vec<ChannelId>> = HashMap::new();
    for row in &rows {
        if let Entry::Vacant(guild) = seen.entry(row.1) {
            let guild_id = GuildId::from_u64(row.1 as u64);
            guild.insert(
                roles::visible_channel_ids(pool, guild_id, user_id)
                    .await?
                    .unwrap_or_default(),
            );
        }
    }
    let shown = |guild: i64, channel: i64| {
        seen.get(&guild)
            .is_some_and(|rooms| rooms.contains(&ChannelId::from_u64(channel as u64)))
    };
    Ok(rows
        .into_iter()
        .map(
            |(
                message,
                guild,
                channel,
                channel_name,
                content,
                reply_to,
                edited,
                pinned,
                spoiler,
                created_at,
            )| {
                ExportedMessage {
                    id: snowflake(message),
                    guild_id: GuildId::from_u64(guild as u64),
                    channel_id: ChannelId::from_u64(channel as u64),
                    channel_name: if shown(guild, channel) {
                        channel_name
                    } else {
                        HIDDEN_ROOM.to_string()
                    },
                    content,
                    reply_to: reply_to.map(snowflake),
                    edited: edited != 0,
                    pinned: pinned != 0,
                    spoiler: spoiler != 0,
                    created_at,
                    app: launched(apps.remove(&snowflake(message)), user_id),
                }
            },
        )
        .collect())
}

fn launched(app: Option<AppMessage>, user_id: UserId) -> Option<Box<AppMessage>> {
    app.filter(|app| app.launched_by() == Some(user_id))
        .map(Box::new)
}

pub async fn dm_messages_page(
    pool: &SqlitePool,
    user_id: UserId,
    after: i64,
    limit: i64,
) -> sqlx::Result<Vec<ExportedDmMessage>> {
    let rows = sqlx::query_as::<_, DmMessageRow>(
        "SELECT m.id, m.dm_id, m.content, m.reply_to_id, m.edited, m.pinned, m.created_at
         FROM (
             SELECT id FROM (
                 SELECT id FROM dm_messages
                 WHERE author_id = ?1 AND deleted = 0 AND group_event IS NULL AND id > ?2
                 ORDER BY id LIMIT ?3)
             UNION
             SELECT id FROM (
                 SELECT own.id FROM dm_message_app_data a
                 JOIN dm_messages own ON own.id = a.message_id
                 WHERE a.personal_user_id = ?1 AND own.deleted = 0 AND a.message_id > ?2
                 ORDER BY a.message_id LIMIT ?3)
         ) said
         JOIN dm_messages m ON m.id = said.id
         ORDER BY m.id LIMIT ?3",
    )
    .bind(user_id.as_u64() as i64)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let ids: Vec<MessageId> = rows.iter().map(|row| snowflake(row.0)).collect();
    let mut apps = super::dm_apps::among(pool, &ids).await?;
    Ok(rows
        .into_iter()
        .map(
            |(message, dm, content, reply_to, edited, pinned, created_at)| ExportedDmMessage {
                id: snowflake(message),
                dm_id: ChannelId::from_u64(dm as u64),
                content,
                reply_to: reply_to.map(snowflake),
                edited: edited != 0,
                pinned: pinned != 0,
                created_at,
                app: launched(apps.remove(&snowflake(message)), user_id),
            },
        )
        .collect())
}

pub async fn attachments_page(
    pool: &SqlitePool,
    user_id: UserId,
    after: i64,
    limit: i64,
) -> sqlx::Result<Vec<ExportedAttachment>> {
    let standing = outlives("attachments.message_id");
    let rows = sqlx::query_as::<_, AttachmentRow>(&format!(
        "SELECT id, message_id, dm_message_id, filename, content_type, size_bytes, spoiler, created_at
         FROM attachments WHERE uploader_id = ? AND id > ? AND {standing} ORDER BY id LIMIT ?"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                attachment,
                message,
                dm_message,
                filename,
                content_type,
                size_bytes,
                spoiler,
                created_at,
            )| {
                ExportedAttachment {
                    id: AttachmentId::from_u64(attachment as u64),
                    message_id: message.map(snowflake),
                    dm_message_id: dm_message.map(snowflake),
                    filename,
                    content_type,
                    size_bytes,
                    spoiler: spoiler != 0,
                    created_at,
                }
            },
        )
        .collect())
}

pub async fn session_infos(
    pool: &SqlitePool,
    user_id: UserId,
    current: SessionId,
) -> sqlx::Result<Vec<SessionInfo>> {
    Ok(sessions::active(pool, user_id)
        .await?
        .into_iter()
        .map(|session| SessionInfo {
            current: session.id == current,
            id: session.id,
            device: describe_device(session.user_agent.as_deref()),
            user_agent: session.user_agent,
            ip_addr: session.ip_addr,
            created_at: session.created_at,
            last_seen_at: session.last_seen_at,
            expires_at: session.expires_at,
        })
        .collect())
}

pub fn message_cursor(message: &ExportedMessage) -> i64 {
    message.id.as_u64() as i64
}

pub fn dm_message_cursor(message: &ExportedDmMessage) -> i64 {
    message.id.as_u64() as i64
}

pub fn attachment_cursor(attachment: &ExportedAttachment) -> i64 {
    attachment.id.as_u64() as i64
}

async fn every_page<T, F, Fut>(mut page: F, cursor: fn(&T) -> i64) -> sqlx::Result<Vec<T>>
where
    F: FnMut(i64) -> Fut,
    Fut: Future<Output = sqlx::Result<Vec<T>>>,
{
    let mut rows = Vec::new();
    let mut after = FIRST_PAGE;
    loop {
        let batch = page(after).await?;
        let full = batch.len() as i64 == EXPORT_PAGE_ROWS;
        if let Some(last) = batch.last() {
            after = cursor(last);
        }
        rows.extend(batch);
        if !full {
            return Ok(rows);
        }
    }
}

pub async fn collect(
    pool: &SqlitePool,
    user_id: UserId,
    current: SessionId,
    generated_at: i64,
) -> sqlx::Result<Option<DataExport>> {
    let Some(mut exported) = head(pool, user_id, current, generated_at).await? else {
        return Ok(None);
    };
    exported.messages = every_page(
        |after| messages_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        message_cursor,
    )
    .await?;
    exported.dm_messages = every_page(
        |after| dm_messages_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        dm_message_cursor,
    )
    .await?;
    exported.attachments = every_page(
        |after| attachments_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        attachment_cursor,
    )
    .await?;
    Ok(Some(exported))
}

async fn safety(pool: &SqlitePool, user_id: UserId, now: i64) -> sqlx::Result<ExportedSafety> {
    let family_links = super::family::links(pool, user_id, now).await?;
    let mut shared_with_parents = Vec::new();
    for link in &family_links {
        if link.role == FamilyRole::Youth {
            shared_with_parents.extend(super::family::overview(pool, link.id, now).await?);
        }
    }
    Ok(ExportedSafety {
        settings: super::safety::settings(pool, user_id).await?,
        family_links,
        shared_with_parents,
    })
}

pub async fn head(
    pool: &SqlitePool,
    user_id: UserId,
    current: SessionId,
    generated_at: i64,
) -> sqlx::Result<Option<DataExport>> {
    let id = user_id.as_u64() as i64;
    let Some(profile) = users::find_by_id(pool, user_id).await? else {
        return Ok(None);
    };
    let Some(account) = account(pool, id).await? else {
        return Ok(None);
    };
    Ok(Some(DataExport {
        format: EXPORT_FORMAT.to_string(),
        version: EXPORT_VERSION,
        generated_at,
        profile,
        account,
        guilds: guilds(pool, id).await?,
        relationships: relationships(pool, id).await?,
        messages: Vec::new(),
        dm_messages: Vec::new(),
        attachments: Vec::new(),
        sessions: session_infos(pool, user_id, current).await?,
        settings: preferences::settings(pool, user_id).await?,
        bookmarks: bookmarks::exported(pool, user_id)
            .await?
            .into_iter()
            .map(|(key, direct, created_at)| ExportedBookmark {
                id: key.id,
                message_id: key.message_id,
                direct,
                attachment_id: key.attachment_id,
                created_at,
            })
            .collect(),
        poll_votes: polls::votes_of(pool, user_id)
            .await?
            .into_iter()
            .map(|(message_id, answer_ids)| ExportedPollVote {
                message_id,
                answer_ids,
            })
            .collect(),
        notes: notes::exported(pool, user_id).await?,
        close_friends: close_friends::exported(pool, user_id).await?,
        online_alerts: super::online_alerts::exported(pool, user_id).await?,
        ignored_users: super::ignores::exported(pool, user_id).await?,
        gif_favorites: super::chat::gif_favorites(pool, user_id)
            .await?
            .into_iter()
            .map(|favorite| rcord_proto::security::ExportedGifFavorite {
                key: favorite.key,
                attachment_id: favorite.attachment_id,
                media_url: favorite.media_url,
                title: favorite.title,
                added_at: favorite.added_at,
            })
            .collect(),
        reminders: reminders::exported(pool, user_id).await?,
        keybinds: super::keybinds::get(pool, user_id).await?.keybinds,
        showcase: full_profile::details(
            pool,
            user_id,
            full_profile::DetailsView {
                activities: full_profile::ActivityAudience::Everything,
                guild: None,
                now: generated_at,
                own: true,
                moderator: false,
                supporter: false,
            },
        )
        .await?
        .unwrap_or_default(),
        connections: super::connections::own(pool, user_id).await?,
        onboarding_answers: super::onboarding::exported(pool, user_id)
            .await?
            .into_iter()
            .map(|answers| rcord_proto::security::ExportedOnboardingAnswers {
                guild_id: answers.guild_id,
                option_ids: answers.option_ids,
                completed_at: answers.completed_at,
            })
            .collect(),
        library_gifs: super::gif_library::uploaded_by(pool, user_id)
            .await?
            .into_iter()
            .map(|gif| rcord_proto::security::ExportedLibraryGif {
                id: gif.id,
                title: gif.title,
                tags: gif.tags,
                content_type: gif.content_type,
                size_bytes: gif.size_bytes,
                created_at: gif.created_at,
            })
            .collect(),
        scheduled_messages: super::scheduled::exported(pool, user_id)
            .await?
            .into_iter()
            .map(
                |scheduled| rcord_proto::security::ExportedScheduledMessage {
                    id: scheduled.id,
                    guild_id: scheduled.guild_id,
                    channel_id: scheduled.channel_id,
                    dm_id: scheduled.dm_id,
                    attachment_names: scheduled
                        .attachments
                        .iter()
                        .map(|stored| stored.filename.clone())
                        .collect(),
                    content: scheduled.content,
                    reply_to: scheduled.reply_to,
                    silent: scheduled.silent,
                    send_at: scheduled.send_at,
                    status: scheduled.status,
                    failure: scheduled.failure,
                    message_id: scheduled.message_id,
                    created_at: scheduled.created_at,
                },
            )
            .collect(),
        chess_exercises: super::chess_exercises::exported(pool, user_id).await?,
        marketplace: super::marketplace::exported(pool, user_id).await?,
        safety: Some(safety(pool, user_id, generated_at).await?),
        guild_applications: super::admission::exported(pool, user_id, generated_at).await?,
        guide_progress: super::guides::exported(pool, user_id).await?,
        guild_boosts: super::boosts::exported(pool, user_id).await?,
        public_names: super::public_web::exported_names(pool, user_id).await?,
        invite_waits: super::insights::exported(pool, user_id).await?,
        authorized_applications: super::oauth::exported(pool, user_id).await?,
        personal_applications: super::user_apps::exported(pool, user_id).await?,
    }))
}
