use super::id_list;
use rcord_proto::ids::{MessageId, Snowflake, UserId};
use rcord_proto::interaction::{ActionRow, AppMessage, MessageInteraction, RichEmbed};
use rcord_proto::layout::{self, LayoutComponent, IS_COMPONENTS_V2};
use rcord_proto::rest::{spoiler_filename, Message};
use serde_json::{json, Value};
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::{HashMap, HashSet};

type AppRow = (
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
);

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

pub(crate) const LAID_OUT: &str = "components_json LIKE '{%'";

pub(crate) fn components_json(app: &AppMessage) -> String {
    if app.layout.is_empty() {
        json_of(serde_json::to_string(&app.components))
    } else {
        json!({ "flags": IS_COMPONENTS_V2, "components": app.layout }).to_string()
    }
}

pub(crate) fn read_components(raw: &str) -> (Vec<ActionRow>, Vec<LayoutComponent>) {
    if raw.starts_with('{') {
        let stored: Value = serde_json::from_str(raw).unwrap_or_default();
        let nodes = serde_json::from_value(stored["components"].clone()).unwrap_or_default();
        (Vec::new(), nodes)
    } else {
        (serde_json::from_str(raw).unwrap_or_default(), Vec::new())
    }
}

fn map_app(row: AppRow) -> (MessageId, AppMessage) {
    let (
        message_id,
        application_id,
        webhook_id,
        automation_id,
        feed_id,
        follow_id,
        author_name,
        author_avatar,
        embeds,
        components,
        interaction,
    ) = row;
    let (components, layout) = read_components(&components);
    (
        snowflake(message_id),
        AppMessage {
            application_id: application_id.map(snowflake),
            webhook_id: webhook_id.map(snowflake),
            automation_id: automation_id.map(snowflake),
            feed_id: feed_id.map(snowflake),
            follow_id: follow_id.map(snowflake),
            author_name,
            author_avatar_url: author_avatar,
            embeds: serde_json::from_str::<Vec<RichEmbed>>(&embeds).unwrap_or_default(),
            components,
            layout,
            interaction: interaction
                .and_then(|raw| serde_json::from_str::<MessageInteraction>(&raw).ok()),
            ephemeral: false,
        },
    )
}

fn json_of(value: serde_json::Result<String>) -> String {
    value.unwrap_or_else(|_| "[]".into())
}

pub async fn insert(
    pool: &SqlitePool,
    message_id: MessageId,
    app: &AppMessage,
) -> sqlx::Result<()> {
    let mut connection = pool.acquire().await?;
    save(&mut connection, message_id, app).await
}

pub(crate) async fn save(
    connection: &mut SqliteConnection,
    message_id: MessageId,
    app: &AppMessage,
) -> sqlx::Result<()> {
    let lifted = lifted_files(connection, "message_app_data", message_id, app).await?;
    sqlx::query(
        "INSERT INTO message_app_data
             (message_id, application_id, webhook_id, automation_id, feed_id, follow_id, author_name,
              author_avatar, embeds_json, components_json, interaction_json, personal_user_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (message_id) DO UPDATE SET
             embeds_json = excluded.embeds_json,
             components_json = excluded.components_json,
             interaction_json = excluded.interaction_json",
    )
    .bind(message_id.as_u64() as i64)
    .bind(app.application_id.map(|id| id.as_u64() as i64))
    .bind(app.webhook_id.map(|id| id.as_u64() as i64))
    .bind(app.automation_id.map(|id| id.as_u64() as i64))
    .bind(app.feed_id.map(|id| id.as_u64() as i64))
    .bind(app.follow_id.map(|id| id.as_u64() as i64))
    .bind(app.author_name.as_deref())
    .bind(app.author_avatar_url.as_deref())
    .bind(json_of(serde_json::to_string(&app.embeds)))
    .bind(components_json(app))
    .bind(
        app.interaction
            .as_ref()
            .map(|interaction| json_of(serde_json::to_string(interaction))),
    )
    .bind(app.launched_by().map(|id| id.as_u64() as i64))
    .execute(&mut *connection)
    .await?;
    let hidden = layout::cited_files(&app.layout, true);
    super::attachments::unveil_named(connection, "message_id", message_id, &lifted).await?;
    super::attachments::veil_named(connection, "message_id", message_id, &hidden).await
}

pub(crate) async fn lifted_files(
    connection: &mut SqliteConnection,
    table: &str,
    message_id: MessageId,
    app: &AppMessage,
) -> sqlx::Result<Vec<String>> {
    if app.layout.is_empty() {
        return Ok(Vec::new());
    }
    let stored: Option<String> = sqlx::query_scalar(&format!(
        "SELECT components_json FROM {table} WHERE message_id = ? AND {LAID_OUT}"
    ))
    .bind(message_id.as_u64() as i64)
    .fetch_optional(connection)
    .await?;
    let before = stored.map_or_else(Vec::new, |raw| read_components(&raw).1);
    let hidden = layout::cited_files(&app.layout, true);
    let cited = layout::cited_files(&app.layout, false);
    Ok(layout::cited_files(&before, true)
        .into_iter()
        .filter(|name| cited.contains(name) && !hidden.contains(name) && !spoiler_filename(name))
        .collect())
}

pub(crate) async fn is_laid_out(
    connection: &mut SqliteConnection,
    message_id: MessageId,
) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT 1 FROM message_app_data WHERE message_id = ? AND {LAID_OUT}"
    ))
    .bind(message_id.as_u64() as i64)
    .fetch_optional(connection)
    .await?;
    Ok(found.is_some())
}

pub(crate) fn said_by(person: &str) -> String {
    format!(
        "SELECT id FROM messages WHERE author_id = {person} AND deleted = 0
         UNION ALL
         SELECT message_id FROM message_app_data WHERE personal_user_id = {person}"
    )
}

pub(crate) async fn among(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, AppMessage>> {
    let rows = sqlx::query_as::<_, AppRow>(
        "SELECT message_id, application_id, webhook_id, automation_id, feed_id, follow_id, author_name, author_avatar,
                embeds_json, components_json, interaction_json
         FROM message_app_data WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_app).collect())
}

pub async fn get(pool: &SqlitePool, message_id: MessageId) -> sqlx::Result<Option<AppMessage>> {
    let row = sqlx::query_as::<_, AppRow>(
        "SELECT message_id, application_id, webhook_id, automation_id, feed_id, follow_id, author_name, author_avatar,
                embeds_json, components_json, interaction_json
         FROM message_app_data WHERE message_id = ?",
    )
    .bind(message_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| map_app(row).1))
}

pub async fn attach(pool: &SqlitePool, listed: &mut [Message]) -> sqlx::Result<()> {
    if listed.is_empty() {
        return Ok(());
    }
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut apps = among(pool, &ids).await?;
    let mut authors: Vec<UserId> = listed.iter().map(|message| message.author_id).collect();
    authors.sort_unstable();
    authors.dedup();
    let bots: HashSet<UserId> = super::applications::bots_among(pool, &authors).await?;
    for message in listed.iter_mut() {
        message.author_bot = bots.contains(&message.author_id);
        if let Some(app) = apps.remove(&message.id) {
            message.dress(Some(app));
        }
    }
    Ok(())
}

pub async fn media_texts(pool: &SqlitePool, marker: &str) -> sqlx::Result<Vec<String>> {
    let pattern = format!("%{marker}%");
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT author_avatar FROM message_app_data WHERE author_avatar LIKE ?1
         UNION ALL SELECT embeds_json FROM message_app_data WHERE embeds_json LIKE ?1
         UNION ALL SELECT components_json FROM message_app_data WHERE components_json LIKE ?1
         UNION ALL SELECT embeds_json FROM dm_message_app_data WHERE embeds_json LIKE ?1
         UNION ALL SELECT components_json FROM dm_message_app_data WHERE components_json LIKE ?1
         UNION ALL SELECT avatar_hash FROM webhooks WHERE avatar_hash LIKE ?1
         UNION ALL SELECT icon_hash FROM applications WHERE icon_hash LIKE ?1",
    )
    .bind(pattern)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(text,)| text).collect())
}
