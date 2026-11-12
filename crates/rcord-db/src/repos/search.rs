use super::id_list;
use super::messages::map_message;
use rcord_proto::ids::ChannelId;
use rcord_proto::rest::Message;
use rcord_proto::social::SearchSort;
use sqlx::SqlitePool;

const MAX_TERMS: usize = 16;
const MAX_TERM_CHARS: usize = 64;

type HitRow = (i64, i64, i64, String, i32, Option<i64>, i32, i32, f64);

#[derive(Clone, Debug)]
pub struct SearchPage {
    pub total: i64,
    pub hits: Vec<(Message, f64)>,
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
            m.mention_everyone, bm25(messages_fts) AS relevance
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))
     ORDER BY relevance, m.id DESC
     LIMIT ? OFFSET ?";

const DATE_STATEMENT: &str =
    "SELECT m.id, m.channel_id, m.author_id, m.content, m.edited, m.reply_to, m.pinned,
            m.mention_everyone, bm25(messages_fts) AS relevance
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
                relevance,
            )| {
                let message = map_message((
                    id, channel_id, author_id, content, edited, reply_to, pinned, everyone,
                ));
                (message, -relevance)
            },
        )
        .collect();
    Ok(SearchPage { total, hits })
}

#[cfg(test)]
mod tests {
    use super::*;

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
