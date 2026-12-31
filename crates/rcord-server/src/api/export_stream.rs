use axum::body::Body;
use futures_util::stream;
use rcord_db::repos::export::{
    self, attachment_cursor, dm_message_cursor, message_cursor, EXPORT_PAGE_ROWS, FIRST_PAGE,
};
use rcord_proto::ids::UserId;
use rcord_proto::security::DataExport;
use serde::Serialize;
use sqlx::SqlitePool;
use std::future::Future;
use std::io;
use tokio::sync::mpsc;
use tracing::warn;

pub const CHUNK_BYTES: usize = 64 * 1024;
const CHUNKS_IN_FLIGHT: usize = 4;

type Chunk = Result<Vec<u8>, io::Error>;

enum Interrupted {
    Gone,
    Failed(anyhow::Error),
}

struct Writer {
    buffer: Vec<u8>,
    sender: mpsc::Sender<Chunk>,
}

impl Writer {
    fn raw(&mut self, text: &str) {
        self.buffer.extend_from_slice(text.as_bytes());
    }

    fn value(&mut self, value: &impl Serialize) -> Result<(), Interrupted> {
        serde_json::to_writer(&mut self.buffer, value)
            .map_err(|error| Interrupted::Failed(error.into()))
    }

    fn key(&mut self, key: &str) -> Result<(), Interrupted> {
        self.raw(",");
        self.value(&key)?;
        self.raw(":");
        Ok(())
    }

    fn field(&mut self, key: &str, value: &impl Serialize) -> Result<(), Interrupted> {
        self.key(key)?;
        self.value(value)
    }

    async fn flush(&mut self) -> Result<(), Interrupted> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let chunk = std::mem::replace(&mut self.buffer, Vec::with_capacity(CHUNK_BYTES));
        self.sender
            .send(Ok(chunk))
            .await
            .map_err(|_| Interrupted::Gone)
    }

    async fn pages<T, F, Fut>(
        &mut self,
        key: &str,
        mut page: F,
        cursor: fn(&T) -> i64,
    ) -> Result<(), Interrupted>
    where
        T: Serialize,
        F: FnMut(i64) -> Fut,
        Fut: Future<Output = sqlx::Result<Vec<T>>>,
    {
        self.key(key)?;
        self.raw("[");
        let mut after = FIRST_PAGE;
        let mut first = true;
        loop {
            let batch = page(after)
                .await
                .map_err(|error| Interrupted::Failed(error.into()))?;
            let full = batch.len() as i64 == EXPORT_PAGE_ROWS;
            for row in &batch {
                if !first {
                    self.raw(",");
                }
                first = false;
                self.value(row)?;
                if self.buffer.len() >= CHUNK_BYTES {
                    self.flush().await?;
                }
            }
            match batch.last() {
                Some(last) if full => after = cursor(last),
                _ => break,
            }
        }
        self.raw("]");
        Ok(())
    }
}

async fn write_all(
    pool: &SqlitePool,
    user_id: UserId,
    head: DataExport,
    out: &mut Writer,
) -> Result<(), Interrupted> {
    let DataExport {
        format,
        version,
        generated_at,
        profile,
        account,
        guilds,
        relationships,
        messages: _,
        dm_messages: _,
        attachments: _,
        sessions,
        settings,
        bookmarks,
        poll_votes,
        notes,
        close_friends,
        online_alerts,
        ignored_users,
        gif_favorites,
        reminders,
        keybinds,
        showcase,
        connections,
        onboarding_answers,
        library_gifs,
        scheduled_messages,
        chess_exercises,
        marketplace,
        safety,
        guild_applications,
        guide_progress,
        guild_boosts,
        public_names,
        invite_waits,
        authorized_applications,
        personal_applications,
    } = head;
    out.raw("{\"format\":");
    out.value(&format)?;
    out.field("version", &version)?;
    out.field("generated_at", &generated_at)?;
    out.field("profile", &profile)?;
    out.field("account", &account)?;
    out.field("guilds", &guilds)?;
    out.field("relationships", &relationships)?;
    out.pages(
        "messages",
        |after| export::messages_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        message_cursor,
    )
    .await?;
    out.pages(
        "dm_messages",
        |after| export::dm_messages_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        dm_message_cursor,
    )
    .await?;
    out.pages(
        "attachments",
        |after| export::attachments_page(pool, user_id, after, EXPORT_PAGE_ROWS),
        attachment_cursor,
    )
    .await?;
    out.field("sessions", &sessions)?;
    out.field("settings", &settings)?;
    out.field("bookmarks", &bookmarks)?;
    out.field("poll_votes", &poll_votes)?;
    out.field("notes", &notes)?;
    out.field("close_friends", &close_friends)?;
    if !online_alerts.is_empty() {
        out.field("online_alerts", &online_alerts)?;
    }
    if !ignored_users.is_empty() {
        out.field("ignored_users", &ignored_users)?;
    }
    out.field("gif_favorites", &gif_favorites)?;
    out.field("reminders", &reminders)?;
    out.field("keybinds", &keybinds)?;
    out.field("showcase", &showcase)?;
    out.field("connections", &connections)?;
    if !onboarding_answers.is_empty() {
        out.field("onboarding_answers", &onboarding_answers)?;
    }
    if !library_gifs.is_empty() {
        out.field("library_gifs", &library_gifs)?;
    }
    if !scheduled_messages.is_empty() {
        out.field("scheduled_messages", &scheduled_messages)?;
    }
    if !chess_exercises.is_empty() {
        out.field("chess_exercises", &chess_exercises)?;
    }
    if !marketplace.is_empty() {
        out.field("marketplace", &marketplace)?;
    }
    if let Some(safety) = safety {
        out.field("safety", &safety)?;
    }
    if !guild_applications.is_empty() {
        out.field("guild_applications", &guild_applications)?;
    }
    if !guide_progress.is_empty() {
        out.field("guide_progress", &guide_progress)?;
    }
    if !guild_boosts.is_empty() {
        out.field("guild_boosts", &guild_boosts)?;
    }
    if !public_names.is_empty() {
        out.field("public_names", &public_names)?;
    }
    if !invite_waits.is_empty() {
        out.field("invite_waits", &invite_waits)?;
    }
    if !personal_applications.is_empty() {
        out.field("personal_applications", &personal_applications)?;
    }
    if !authorized_applications.is_empty() {
        out.field("authorized_applications", &authorized_applications)?;
    }
    out.raw("}");
    out.flush().await
}

pub fn body(pool: SqlitePool, user_id: UserId, head: DataExport) -> Body {
    let (sender, receiver) = mpsc::channel::<Chunk>(CHUNKS_IN_FLIGHT);
    tokio::spawn(async move {
        let mut out = Writer {
            buffer: Vec::with_capacity(CHUNK_BYTES),
            sender,
        };
        if let Err(Interrupted::Failed(error)) = write_all(&pool, user_id, head, &mut out).await {
            warn!(%error, "data export interrupted");
            let _ = out
                .sender
                .send(Err(io::Error::other("data export interrupted")))
                .await;
        }
    });
    Body::from_stream(stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|chunk| (chunk, receiver))
    }))
}
