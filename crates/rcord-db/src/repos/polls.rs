use super::erasing::outlives;
use super::id_list;
use super::reactions::Board;
use rcord_proto::ids::{MessageId, UserId};
use rcord_proto::poll::{AnswerId, Poll};
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::{HashMap, HashSet};

type PollRow = (i64, String, String, i32);

const fn column(board: Board) -> &'static str {
    match board {
        Board::Channel => "message_id",
        Board::Dm => "dm_message_id",
    }
}

pub(crate) async fn insert(
    tx: &mut Transaction<'static, Sqlite>,
    board: Board,
    message_id: MessageId,
    poll: &Poll,
) -> sqlx::Result<()> {
    let texts: Vec<&str> = poll
        .answers
        .iter()
        .map(|answer| answer.text.as_str())
        .collect();
    let answers =
        serde_json::to_string(&texts).map_err(|error| sqlx::Error::Encode(Box::new(error)))?;
    let id = message_id.as_u64() as i64;
    sqlx::query(&format!(
        "INSERT INTO polls (id, {}, question, answers, allow_multiselect) VALUES (?, ?, ?, ?, ?)",
        column(board)
    ))
    .bind(id)
    .bind(id)
    .bind(&poll.question)
    .bind(answers)
    .bind(i32::from(poll.allow_multiselect))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn discard(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM polls WHERE id = ?")
        .bind(message_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn decode(row: PollRow) -> Option<(i64, Poll)> {
    let (id, question, answers, allow_multiselect) = row;
    let texts: Vec<String> = serde_json::from_str(&answers).ok()?;
    Some((id, Poll::fresh(question, texts, allow_multiselect != 0)))
}

async fn counts(pool: &SqlitePool, polls: &str) -> sqlx::Result<Vec<(i64, i64, i64)>> {
    sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT poll_id, answer_id, COUNT(*) FROM poll_votes
         WHERE poll_id IN (SELECT value FROM json_each(?))
         GROUP BY poll_id, answer_id",
    )
    .bind(polls)
    .fetch_all(pool)
    .await
}

async fn voters(pool: &SqlitePool, polls: &str) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT poll_id, COUNT(DISTINCT user_id) FROM poll_votes
         WHERE poll_id IN (SELECT value FROM json_each(?))
         GROUP BY poll_id",
    )
    .bind(polls)
    .fetch_all(pool)
    .await
}

async fn chosen(pool: &SqlitePool, polls: &str, viewer: UserId) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT poll_id, answer_id FROM poll_votes
         WHERE user_id = ? AND poll_id IN (SELECT value FROM json_each(?))",
    )
    .bind(viewer.as_u64() as i64)
    .bind(polls)
    .fetch_all(pool)
    .await
}

fn clamp(count: i64) -> u32 {
    u32::try_from(count.max(0)).unwrap_or(u32::MAX)
}

async fn load(
    pool: &SqlitePool,
    ids: &[MessageId],
    viewer: UserId,
) -> sqlx::Result<HashMap<MessageId, Poll>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, PollRow>(
        "SELECT id, question, answers, allow_multiselect FROM polls
         WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    let mut polls: HashMap<MessageId, Poll> = rows
        .into_iter()
        .filter_map(decode)
        .map(|(id, poll)| (MessageId::from_u64(id as u64), poll))
        .collect();
    if polls.is_empty() {
        return Ok(polls);
    }
    let found: Vec<MessageId> = polls.keys().copied().collect();
    let found = id_list(&found);
    let (counted, voted, mine) = tokio::try_join!(
        counts(pool, &found),
        voters(pool, &found),
        chosen(pool, &found, viewer)
    )?;
    let tallies: HashMap<(i64, i64), i64> = counted
        .into_iter()
        .map(|(poll_id, answer_id, count)| ((poll_id, answer_id), count))
        .collect();
    let mine: HashSet<(i64, i64)> = mine.into_iter().collect();
    for (id, count) in voted {
        if let Some(poll) = polls.get_mut(&MessageId::from_u64(id as u64)) {
            poll.voters = clamp(count);
        }
    }
    for (id, poll) in &mut polls {
        let poll_id = id.as_u64() as i64;
        for answer in &mut poll.answers {
            let key = (poll_id, i64::from(answer.answer_id));
            answer.votes = clamp(tallies.get(&key).copied().unwrap_or_default());
            answer.me_voted = mine.contains(&key);
        }
    }
    Ok(polls)
}

pub async fn get(
    pool: &SqlitePool,
    message_id: MessageId,
    viewer: UserId,
) -> sqlx::Result<Option<Poll>> {
    Ok(load(pool, &[message_id], viewer).await?.remove(&message_id))
}

pub async fn attach(
    pool: &SqlitePool,
    messages: &mut [Message],
    viewer: UserId,
) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut polls = load(pool, &ids, viewer).await?;
    for message in messages {
        message.poll = polls.remove(&message.id);
    }
    Ok(())
}

pub async fn attach_dm(
    pool: &SqlitePool,
    messages: &mut [DmMessage],
    viewer: UserId,
) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut polls = load(pool, &ids, viewer).await?;
    for message in messages {
        message.poll = polls.remove(&message.id);
    }
    Ok(())
}

pub async fn vote(
    pool: &SqlitePool,
    message_id: MessageId,
    user_id: UserId,
    answer_ids: &[AnswerId],
) -> sqlx::Result<()> {
    let poll_id = message_id.as_u64() as i64;
    let voter = user_id.as_u64() as i64;
    let mut tx = super::begin_immediate(pool).await?;
    sqlx::query("DELETE FROM poll_votes WHERE poll_id = ? AND user_id = ?")
        .bind(poll_id)
        .bind(voter)
        .execute(&mut *tx)
        .await?;
    for answer_id in answer_ids {
        sqlx::query(
            "INSERT OR IGNORE INTO poll_votes (poll_id, user_id, answer_id) VALUES (?, ?, ?)",
        )
        .bind(poll_id)
        .bind(voter)
        .bind(i64::from(*answer_id))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn votes_of(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<(MessageId, Vec<AnswerId>)>> {
    let standing = outlives("poll_votes.poll_id");
    let rows = sqlx::query_as::<_, (i64, i64)>(&format!(
        "SELECT poll_id, answer_id FROM poll_votes WHERE user_id = ? AND {standing}
         ORDER BY poll_id, answer_id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let mut grouped: Vec<(MessageId, Vec<AnswerId>)> = Vec::new();
    for (poll_id, answer_id) in rows {
        let id = MessageId::from_u64(poll_id as u64);
        let answer = AnswerId::try_from(answer_id).unwrap_or_default();
        match grouped.last_mut() {
            Some((last, answers)) if *last == id => answers.push(answer),
            _ => grouped.push((id, vec![answer])),
        }
    }
    Ok(grouped)
}
