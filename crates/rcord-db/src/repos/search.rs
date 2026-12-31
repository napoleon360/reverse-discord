use super::dms;
use super::id_list;
use super::messages::map_message;
use super::reactions::Board;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::{DmMessage, SearchFilters, SearchHas, SearchSort};
use sqlx::query::QueryAs;
use sqlx::sqlite::SqliteArguments;
use sqlx::{Sqlite, SqlitePool};

const MAX_TERMS: usize = 16;
const MAX_TERM_CHARS: usize = 64;
pub const DM_SCOPE_TERMS: usize = 64;

type HitRow = (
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
    f64,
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
    f64,
);

const MESSAGE_FIELDS: &str =
    "m.id, m.channel_id, m.author_id, m.content, m.edited, m.reply_to, m.pinned,
            m.mention_everyone, m.embeds_suppressed, m.thread_id, m.silent, m.expires_at, m.spoiler";
const DM_MESSAGE_FIELDS: &str =
    "m.id, m.dm_id, m.author_id, m.content, m.edited, m.reply_to_id, m.pinned,
            m.mention_everyone, m.embeds_suppressed, m.silent, m.expires_at";
const INDEXED_MESSAGES: &str = "FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))";
const LISTED_MESSAGES: &str = "FROM messages m
     WHERE m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))";
const INDEXED_DM_MESSAGES: &str = "FROM dm_messages_fts
     JOIN dm_messages m ON m.id = dm_messages_fts.rowid
     WHERE dm_messages_fts MATCH ?
       AND m.deleted = 0
       AND m.group_event IS NULL
       AND m.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)";
const LISTED_DM_MESSAGES: &str = "FROM dm_messages m
     WHERE m.deleted = 0
       AND m.group_event IS NULL
       AND m.dm_id IN (SELECT value FROM json_each(?))
       AND m.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    pub sort: SearchSort,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Narrowing {
    pub author_id: Option<i64>,
    pub before: Option<i64>,
    pub after: Option<i64>,
    pub has: Option<SearchHas>,
}

fn bound(id: rcord_proto::Snowflake) -> i64 {
    i64::try_from(id.as_u64()).unwrap_or(i64::MAX)
}

const fn has_clause(has: SearchHas, board: Board) -> &'static str {
    match (has, board) {
        (SearchHas::File, Board::Channel) => {
            " AND EXISTS (SELECT 1 FROM attachments a WHERE a.message_id = m.id)"
        }
        (SearchHas::File, Board::Dm) => {
            " AND EXISTS (SELECT 1 FROM attachments a WHERE a.dm_message_id = m.id)"
        }
        (SearchHas::Image, Board::Channel) => {
            " AND EXISTS (SELECT 1 FROM attachments a WHERE a.message_id = m.id AND a.content_type LIKE 'image/%')"
        }
        (SearchHas::Image, Board::Dm) => {
            " AND EXISTS (SELECT 1 FROM attachments a WHERE a.dm_message_id = m.id AND a.content_type LIKE 'image/%')"
        }
        (SearchHas::Link, _) => {
            " AND (m.content LIKE '%http://%' OR m.content LIKE '%https://%')"
        }
        (SearchHas::Embed, _) => " AND m.embeds_suppressed = 0 AND m.content LIKE '%https://%'",
    }
}

impl Narrowing {
    pub fn of(filters: &SearchFilters) -> Self {
        Self {
            author_id: filters.author_id.map(bound),
            before: filters.before_id().map(bound),
            after: filters.after_id().map(bound),
            has: filters.has,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.author_id.is_none()
            && self.before.is_none()
            && self.after.is_none()
            && self.has.is_none()
    }

    fn clause(&self, board: Board) -> String {
        let mut clause = String::new();
        if self.author_id.is_some() {
            let said = match board {
                Board::Channel => super::message_apps::said_by("?"),
                Board::Dm => super::dm_apps::said_by("?"),
            };
            clause.push_str(&format!(" AND m.id IN ({said})"));
        }
        if self.before.is_some() {
            clause.push_str(" AND m.id < ?");
        }
        if self.after.is_some() {
            clause.push_str(" AND m.id > ?");
        }
        if let Some(has) = self.has {
            clause.push_str(has_clause(has, board));
        }
        clause
    }

    fn bind<'q, O>(
        &self,
        query: QueryAs<'q, Sqlite, O, SqliteArguments<'q>>,
    ) -> QueryAs<'q, Sqlite, O, SqliteArguments<'q>> {
        [self.author_id, self.author_id, self.before, self.after]
            .into_iter()
            .flatten()
            .fold(query, |query, value| query.bind(value))
    }
}

fn score(relevance: f64) -> f64 {
    if relevance == 0.0 {
        0.0
    } else {
        -relevance
    }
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

async fn total(
    pool: &SqlitePool,
    expression: Option<&str>,
    channels: &str,
    narrowing: &Narrowing,
) -> sqlx::Result<i64> {
    let source = if expression.is_some() {
        INDEXED_MESSAGES
    } else {
        LISTED_MESSAGES
    };
    let statement = format!(
        "SELECT COUNT(*) {source}{}",
        narrowing.clause(Board::Channel)
    );
    let mut query = sqlx::query_as::<_, (i64,)>(&statement);
    if let Some(expression) = expression {
        query = query.bind(expression);
    }
    let (total,) = narrowing.bind(query.bind(channels)).fetch_one(pool).await?;
    Ok(total)
}

async fn page(
    pool: &SqlitePool,
    expression: Option<&str>,
    channels: &str,
    narrowing: &Narrowing,
    paging: Paging,
) -> sqlx::Result<Vec<HitRow>> {
    let narrowed = narrowing.clause(Board::Channel);
    let statement = match (expression, paging.sort) {
        (Some(_), SearchSort::Relevance) => format!(
            "SELECT {MESSAGE_FIELDS}, bm25(messages_fts) AS relevance {INDEXED_MESSAGES}{narrowed}
             ORDER BY relevance, m.id DESC LIMIT ? OFFSET ?"
        ),
        (Some(_), SearchSort::Date) => format!(
            "SELECT {MESSAGE_FIELDS}, bm25(messages_fts) AS relevance {INDEXED_MESSAGES}{narrowed}
             ORDER BY messages_fts.rowid DESC LIMIT ? OFFSET ?"
        ),
        (None, _) => format!(
            "SELECT {MESSAGE_FIELDS}, 0.0 AS relevance {LISTED_MESSAGES}{narrowed}
             ORDER BY m.id DESC LIMIT ? OFFSET ?"
        ),
    };
    let mut query = sqlx::query_as::<_, HitRow>(&statement);
    if let Some(expression) = expression {
        query = query.bind(expression);
    }
    narrowing
        .bind(query.bind(channels))
        .bind(paging.limit)
        .bind(paging.offset)
        .fetch_all(pool)
        .await
}

pub async fn filtered_messages(
    pool: &SqlitePool,
    expression: Option<&str>,
    channel_ids: &[ChannelId],
    narrowing: &Narrowing,
    paging: Paging,
) -> sqlx::Result<SearchPage> {
    if channel_ids.is_empty() || (expression.is_none() && narrowing.is_empty()) {
        return Ok(SearchPage {
            total: 0,
            hits: Vec::new(),
        });
    }
    let channels = id_list(channel_ids);
    let (total, rows) = tokio::try_join!(
        total(pool, expression, &channels, narrowing),
        page(pool, expression, &channels, narrowing, paging)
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
                thread_id,
                silent,
                expires_at,
                spoiler,
                relevance,
            )| {
                let message = map_message((
                    id, channel_id, author_id, content, edited, reply_to, pinned, everyone,
                    suppressed, thread_id, silent, expires_at, spoiler,
                ));
                (message, score(relevance))
            },
        )
        .collect();
    Ok(SearchPage { total, hits })
}

pub async fn messages(
    pool: &SqlitePool,
    expression: &str,
    channel_ids: &[ChannelId],
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<SearchPage> {
    filtered_messages(
        pool,
        Some(expression),
        channel_ids,
        &Narrowing::default(),
        Paging {
            sort,
            limit,
            offset,
        },
    )
    .await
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

struct DmScope<'a> {
    user_id: UserId,
    expression: Option<String>,
    listed: String,
    narrowing: &'a Narrowing,
}

impl DmScope<'_> {
    const fn source(&self) -> &'static str {
        if self.expression.is_some() {
            INDEXED_DM_MESSAGES
        } else {
            LISTED_DM_MESSAGES
        }
    }

    fn bind<'q, O>(
        &'q self,
        query: QueryAs<'q, Sqlite, O, SqliteArguments<'q>>,
    ) -> QueryAs<'q, Sqlite, O, SqliteArguments<'q>> {
        let scoped = match &self.expression {
            Some(expression) => query.bind(expression.as_str()),
            None => query.bind(self.listed.as_str()),
        };
        self.narrowing
            .bind(scoped.bind(self.user_id.as_u64() as i64))
    }
}

async fn dm_total(pool: &SqlitePool, scope: &DmScope<'_>) -> sqlx::Result<i64> {
    let statement = format!(
        "SELECT COUNT(*) {}{}",
        scope.source(),
        scope.narrowing.clause(Board::Dm)
    );
    let (total,) = scope
        .bind(sqlx::query_as::<_, (i64,)>(&statement))
        .fetch_one(pool)
        .await?;
    Ok(total)
}

async fn dm_page(
    pool: &SqlitePool,
    scope: &DmScope<'_>,
    paging: Paging,
) -> sqlx::Result<Vec<DmHitRow>> {
    let narrowed = scope.narrowing.clause(Board::Dm);
    let statement = match (&scope.expression, paging.sort) {
        (Some(_), SearchSort::Relevance) => format!(
            "SELECT {DM_MESSAGE_FIELDS}, bm25(dm_messages_fts, 1.0, 0.0) AS relevance
             {INDEXED_DM_MESSAGES}{narrowed}
             ORDER BY relevance, m.id DESC LIMIT ? OFFSET ?"
        ),
        (Some(_), SearchSort::Date) => format!(
            "SELECT {DM_MESSAGE_FIELDS}, bm25(dm_messages_fts, 1.0, 0.0) AS relevance
             {INDEXED_DM_MESSAGES}{narrowed}
             ORDER BY dm_messages_fts.rowid DESC LIMIT ? OFFSET ?"
        ),
        (None, _) => format!(
            "SELECT {DM_MESSAGE_FIELDS}, 0.0 AS relevance {LISTED_DM_MESSAGES}{narrowed}
             ORDER BY m.id DESC LIMIT ? OFFSET ?"
        ),
    };
    scope
        .bind(sqlx::query_as::<_, DmHitRow>(&statement))
        .bind(paging.limit)
        .bind(paging.offset)
        .fetch_all(pool)
        .await
}

pub async fn filtered_dm_messages(
    pool: &SqlitePool,
    terms: Option<&str>,
    user_id: UserId,
    scope: &[ChannelId],
    narrowing: &Narrowing,
    paging: Paging,
) -> sqlx::Result<DmSearchPage> {
    if scope.is_empty() || (terms.is_none() && narrowing.is_empty()) {
        return Ok(DmSearchPage {
            total: 0,
            hits: Vec::new(),
        });
    }
    let scoped = DmScope {
        user_id,
        expression: terms.map(|terms| dm_expression(terms, scope)),
        listed: id_list(scope),
        narrowing,
    };
    let (total, rows) = tokio::try_join!(dm_total(pool, &scoped), dm_page(pool, &scoped, paging))?;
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
                silent,
                expires_at,
                relevance,
            )| {
                let message = dms::map_message((
                    id, dm_id, author_id, content, edited, reply_to, pinned, everyone, suppressed,
                    silent, expires_at, None, None, None,
                ));
                (message, score(relevance))
            },
        )
        .collect();
    Ok(DmSearchPage { total, hits })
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
    filtered_dm_messages(
        pool,
        Some(terms),
        user_id,
        scope,
        &Narrowing::default(),
        Paging {
            sort,
            limit,
            offset,
        },
    )
    .await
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
    fn filters_become_bound_clauses_in_a_fixed_order() {
        let none = Narrowing::default();
        assert!(none.is_empty());
        assert_eq!(none.clause(Board::Channel), "");
        let narrowed = Narrowing {
            author_id: Some(7),
            before: Some(90),
            after: Some(10),
            has: Some(SearchHas::Image),
        };
        assert!(!narrowed.is_empty());
        let clause = narrowed.clause(Board::Channel);
        assert!(clause.starts_with(" AND m.id IN (SELECT id FROM messages WHERE author_id = ? "));
        assert!(
            clause.contains(" WHERE personal_user_id = ?) AND m.id < ? AND m.id > ? AND EXISTS")
        );
        assert!(clause.contains("a.message_id = m.id"));
        let direct = narrowed.clause(Board::Dm);
        assert!(direct.starts_with(" AND m.id IN (SELECT id FROM dm_messages WHERE author_id = ? "));
        assert!(
            direct.contains("FROM dm_message_app_data WHERE personal_user_id = ?) AND m.id < ?")
        );
        assert!(direct.contains("a.dm_message_id = m.id"));
        assert_eq!(clause.matches('?').count(), 4);
        assert_eq!(direct.matches('?').count(), 4);
        for has in SearchHas::ALL {
            for board in [Board::Channel, Board::Dm] {
                assert!(has_clause(has, board).starts_with(" AND "));
                assert!(!has_clause(has, board).contains('?'));
            }
        }
        let resolved = Narrowing::of(&SearchFilters {
            author_id: Some(UserId::from_u64(7)),
            before: Some(rcord_proto::Snowflake::from_u64(u64::MAX)),
            after: None,
            has: Some(SearchHas::Link),
        });
        assert_eq!(resolved.author_id, Some(7));
        assert_eq!(resolved.before, Some(i64::MAX));
        assert_eq!(resolved.after, None);
        assert_eq!(score(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(score(-2.5), 2.5);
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
