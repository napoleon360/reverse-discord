use super::id_list;
use super::message_apps::{components_json, read_components, LAID_OUT};
use rcord_proto::ids::{MessageId, Snowflake};
use rcord_proto::interaction::{AppMessage, MessageInteraction, RichEmbed};
use rcord_proto::social::DmMessage;
use sqlx::{Sqlite, SqliteConnection, SqlitePool};
use std::collections::HashMap;

type DmAppRow = (i64, Option<i64>, String, String, Option<String>);

fn json_of(value: serde_json::Result<String>) -> String {
    value.unwrap_or_else(|_| "[]".into())
}

fn map_app(row: DmAppRow) -> (MessageId, AppMessage) {
    let (message_id, application_id, embeds, components, interaction) = row;
    let (components, layout) = read_components(&components);
    (
        Snowflake::from_u64(message_id as u64),
        AppMessage {
            application_id: application_id.map(|id| Snowflake::from_u64(id as u64)),
            embeds: serde_json::from_str::<Vec<RichEmbed>>(&embeds).unwrap_or_default(),
            components,
            layout,
            interaction: interaction
                .and_then(|raw| serde_json::from_str::<MessageInteraction>(&raw).ok()),
            ..AppMessage::default()
        },
    )
}

pub async fn save<'e, E>(executor: E, message_id: MessageId, app: &AppMessage) -> sqlx::Result<()>
where
    E: sqlx::Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO dm_message_app_data
             (message_id, application_id, embeds_json, components_json, interaction_json,
              personal_user_id)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (message_id) DO UPDATE SET
             embeds_json = excluded.embeds_json,
             components_json = excluded.components_json,
             interaction_json = excluded.interaction_json",
    )
    .bind(message_id.as_u64() as i64)
    .bind(app.application_id.map(|id| id.as_u64() as i64))
    .bind(json_of(serde_json::to_string(&app.embeds)))
    .bind(components_json(app))
    .bind(
        app.interaction
            .as_ref()
            .map(|interaction| json_of(serde_json::to_string(interaction))),
    )
    .bind(app.launched_by().map(|id| id.as_u64() as i64))
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn is_laid_out(
    connection: &mut SqliteConnection,
    message_id: MessageId,
) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT 1 FROM dm_message_app_data WHERE message_id = ? AND {LAID_OUT}"
    ))
    .bind(message_id.as_u64() as i64)
    .fetch_optional(connection)
    .await?;
    Ok(found.is_some())
}

pub(crate) fn said_by(person: &str) -> String {
    format!(
        "SELECT id FROM dm_messages WHERE author_id = {person} AND deleted = 0
         UNION ALL
         SELECT message_id FROM dm_message_app_data WHERE personal_user_id = {person}"
    )
}

pub(crate) async fn among(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, AppMessage>> {
    let rows = sqlx::query_as::<_, DmAppRow>(
        "SELECT message_id, application_id, embeds_json, components_json, interaction_json
         FROM dm_message_app_data WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_app).collect())
}

pub async fn get(pool: &SqlitePool, message_id: MessageId) -> sqlx::Result<Option<AppMessage>> {
    let row = sqlx::query_as::<_, DmAppRow>(
        "SELECT message_id, application_id, embeds_json, components_json, interaction_json
         FROM dm_message_app_data WHERE message_id = ?",
    )
    .bind(message_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| map_app(row).1))
}

pub async fn attach(pool: &SqlitePool, listed: &mut [DmMessage]) -> sqlx::Result<()> {
    if listed.is_empty() {
        return Ok(());
    }
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut found = among(pool, &ids).await?;
    for message in listed.iter_mut() {
        message.dress(found.remove(&message.id));
    }
    Ok(())
}
