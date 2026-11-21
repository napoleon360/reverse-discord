use super::dms;
use super::id_list;
use super::messages::map_message;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::{DmMessage, SearchSort};
use sqlx::SqlitePool;

const MAX_TERMS: usize = 16;
const MAX_TERM_CHARS: usize = 64;
pub const DM_SCOPE_TERMS: usize = 64;

type HitRow = (i64, i64, i64, String, i32, Option<i64>, i32, i32, i32, f64);

#[derive(Clone, Debug)]
pub struct SearchPage {
    pub total: i64,
    pub hits: Vec<(Message, f64)>,
}

#[derive(Clone, Debug)]
pub struct DmSearchPage {
    pub total: i64,
    pub hits: Vec<(DmMessage, f64)>,
}

pub fn match_expression(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .take(MAX_TERMS)
        .map(|term| {
            let bounded: String = term.chars().take(MAX_TERM_CHARS).collect();
            format!("\"{}\"*", bounded.replace('"', "\"\""))
        })
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

const COUNT_STATEMENT: &str = "SELECT COUNT(*)
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))";

const RELEVANCE_STATEMENT: &str =
    "SELECT m.id, m.channel_id, m.author_id, m.content, m.edited, m.reply_to, m.pinned,
            m.mention_everyone, m.embeds_suppressed, bm25(messages_fts) AS relevance
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))
     ORDER BY relevance, m.id DESC
     LIMIT ? OFFSET ?";

const DATE_STATEMENT: &str =
    "SELECT m.id, m.channel_id, m.author_id, m.content, m.edited, m.reply_to, m.pinned,
            m.mention_everyone, m.embeds_suppressed, bm25(messages_fts) AS relevance
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))
     ORDER BY messages_fts.rowid DESC
     LIMIT ? OFFSET ?";

async fn total(pool: &SqlitePool, expression: &str, channels: &str) -> sqlx::Result<i64> {
    let (total,) = sqlx::query_as::<_, (i64,)>(COUNT_STATEMENT)
        .bind(expression)
        .bind(channels)
        .fetch_one(pool)
        .await?;
    Ok(total)
}

async fn page(
    pool: &SqlitePool,
    expression: &str,
    channels: &str,
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<HitRow>> {
    let statement = match sort {
        SearchSort::Relevance => RELEVANCE_STATEMENT,
        SearchSort::Date => DATE_STATEMENT,
    };
    sqlx::query_as::<_, HitRow>(statement)
        .bind(expression)
        .bind(channels)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

pub async fn messages(
    pool: &SqlitePool,
    expression: &str,
    channel_ids: &[ChannelId],
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<SearchPage> {
    if channel_ids.is_empty() {
        return Ok(SearchPage {
            total: 0,
            hits: Vec::new(),
        });
    }
    let channels = id_list(channel_ids);
    let (total, rows) = tokio::try_join!(
        total(pool, expression, &channels),
        page(pool, expression, &channels, sort, limit, offset)
    )?;
    let hits = rows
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
                relevance,
            )| {
                let message = map_message((
                    id, channel_id, author_id, content, edited, reply_to, pinned, everyone,
                    suppressed,
                ));
                (message, -relevance)
            },
        )
        .collect();
    Ok(SearchPage { total, hits })
}

pub fn dm_expression(terms: &str, scope: &[ChannelId]) -> String {
    if scope.is_empty() || scope.len() > DM_SCOPE_TERMS {
        return format!("{{content}} : ({terms})");
    }
    let conversations = scope
        .iter()
        .map(|id| format!("\"{}\"", id.as_u64()))
        .collect::<Vec<_>>()
        .join(" OR ");
    format!("{{content}} : ({terms}) AND {{dm_id}} : ({conversations})")
}

const DM_COUNT_STATEMENT: &str = "SELECT COUNT(*)
     FROM dm_messages_fts
     JOIN dm_messages m ON m.id = dm_messages_fts.rowid
     WHERE dm_messages_fts MATCH ?
       AND m.deleted = 0
       AND m.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)";

const DM_RELEVANCE_STATEMENT: &str =
    "SELECT m.id, m.dm_id, m.author_id, m.content, m.edited, m.reply_to_id, m.pinned,
            m.mention_everyone, m.embeds_suppressed, bm25(dm_messages_fts, 1.0, 0.0) AS relevance
     FROM dm_messages_fts
     JOIN dm_messages m ON m.id = dm_messages_fts.rowid
     WHERE dm_messages_fts MATCH ?
       AND m.deleted = 0
       AND m.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)
     ORDER BY relevance, m.id DESC
     LIMIT ? OFFSET ?";

const DM_DATE_STATEMENT: &str =
    "SELECT m.id, m.dm_id, m.author_id, m.content, m.edited, m.reply_to_id, m.pinned,
            m.mention_everyone, m.embeds_suppressed, bm25(dm_messages_fts, 1.0, 0.0) AS relevance
     FROM dm_messages_fts
     JOIN dm_messages m ON m.id = dm_messages_fts.rowid
     WHERE dm_messages_fts MATCH ?
       AND m.deleted = 0
       AND m.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)
     ORDER BY dm_messages_fts.rowid DESC
     LIMIT ? OFFSET ?";

async fn dm_total(pool: &SqlitePool, expression: &str, user_id: UserId) -> sqlx::Result<i64> {
    let (total,) = sqlx::query_as::<_, (i64,)>(DM_COUNT_STATEMENT)
        .bind(expression)
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(total)
}

async fn dm_page(
    pool: &SqlitePool,
    expression: &str,
    user_id: UserId,
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<HitRow>> {
    let statement = match sort {
        SearchSort::Relevance => DM_RELEVANCE_STATEMENT,
        SearchSort::Date => DM_DATE_STATEMENT,
    };
    sqlx::query_as::<_, HitRow>(statement)
        .bind(expression)
        .bind(user_id.as_u64() as i64)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

pub async fn dm_messages(
    pool: &SqlitePool,
    terms: &str,
    user_id: UserId,
    scope: &[ChannelId],
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<DmSearchPage> {
    if scope.is_empty() {
        return Ok(DmSearchPage {
            total: 0,
            hits: Vec::new(),
        });
    }
    let expression = dm_expression(terms, scope);
    let (total, rows) = tokio::try_join!(
        dm_total(pool, &expression, user_id),
        dm_page(pool, &expression, user_id, sort, limit, offset)
    )?;
    let hits = rows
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
                relevance,
            )| {
                let message = dms::map_message((
                    id, dm_id, author_id, content, edited, reply_to, pinned, everyone, suppressed,
                ));
                (message, -relevance)
            },
        )
        .collect();
    Ok(DmSearchPage { total, hits })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_message_expressions_stay_in_the_content_column_and_scope_small_sets() {
        let terms = match_expression("salut 42").expect("terms");
        let one = dm_expression(&terms, &[ChannelId::from_u64(7)]);
        assert_eq!(
            one,
            "{content} : (\"salut\"* \"42\"*) AND {dm_id} : (\"7\")"
        );
        let wide: Vec<ChannelId> = (1..=DM_SCOPE_TERMS as u64 + 1)
            .map(ChannelId::from_u64)
            .collect();
        assert_eq!(
            dm_expression(&terms, &wide),
            "{content} : (\"salut\"* \"42\"*)"
        );
        let edge: Vec<ChannelId> = (1..=DM_SCOPE_TERMS as u64)
            .map(ChannelId::from_u64)
            .collect();
        assert!(dm_expression(&terms, &edge).ends_with("OR \"64\")"));
    }

    #[test]
    fn terms_become_quoted_prefix_phrases() {
        assert_eq!(match_expression("rust"), Some("\"rust\"*".into()));
        assert_eq!(
            match_expression("  hello   wörld "),
            Some("\"hello\"* \"wörld\"*".into())
        );
    }

    #[test]
    fn fts_operators_and_quotes_are_neutralised() {
        assert_eq!(
            match_expression("foo AND bar"),
            Some("\"foo\"* \"AND\"* \"bar\"*".into())
        );
        assert_eq!(
            match_expression("say \"hi\" NEAR(x)"),
            Some("\"say\"* \"\"\"hi\"\"\"* \"NEAR(x)\"*".into())
        );
        assert_eq!(
            match_expression("content:secret -x"),
            Some("\"content:secret\"* \"-x\"*".into())
        );
    }

    #[test]
    fn queries_without_any_searchable_term_are_rejected() {
        assert_eq!(match_expression(""), None);
        assert_eq!(match_expression("   "), None);
        assert_eq!(match_expression("\" * ^ ( ) -"), None);
    }

    #[test]
    fn term_count_and_length_are_bounded() {
        let many = vec!["a"; MAX_TERMS + 5].join(" ");
        let expression = match_expression(&many).expect("bounded expression");
        assert_eq!(expression.split(' ').count(), MAX_TERMS);
        let long = "é".repeat(MAX_TERM_CHARS + 10);
        let expression = match_expression(&long).expect("truncated term");
        assert_eq!(expression.chars().count(), MAX_TERM_CHARS + 3);
    }
}
