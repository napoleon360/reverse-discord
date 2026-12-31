use super::messages::NewMessage;
use super::{guilds, id_list, messages, search, users};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Channel, ChannelType, Guild, Message};
use rcord_proto::social::SearchSort;
use sqlx::SqlitePool;

const AUTHOR: UserId = UserId::from_u64(1);
const FIRST_GUILD: GuildId = GuildId::from_u64(100);
const SECOND_GUILD: GuildId = GuildId::from_u64(200);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const PROJECTS: ChannelId = ChannelId::from_u64(112);
const ELSEWHERE: ChannelId = ChannelId::from_u64(210);
const FIRST_MESSAGE: u64 = 1_000;
const CORPUS: u64 = 180;

const REFERENCE_COUNT: &str = "SELECT COUNT(*)
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))";

const REFERENCE_RELEVANCE: &str = "SELECT m.id, bm25(messages_fts) AS relevance
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))
     ORDER BY relevance, m.id DESC
     LIMIT ? OFFSET ?";

const REFERENCE_DATE: &str = "SELECT m.id, bm25(messages_fts) AS relevance
     FROM messages_fts
     JOIN messages m ON m.id = messages_fts.rowid
     WHERE messages_fts MATCH ?
       AND m.deleted = 0
       AND m.channel_id IN (SELECT value FROM json_each(?))
     ORDER BY m.id DESC
     LIMIT ? OFFSET ?";

fn text_channel(id: ChannelId, guild_id: GuildId, position: i32) -> Channel {
    Channel {
        id,
        guild_id,
        name: format!("salon-{id}"),
        kind: ChannelType::Text,
        parent_id: None,
        position,
        topic: String::new(),
        slowmode_secs: 0,
        user_limit: 0,
        voice_status: String::new(),
        is_temp_voice_generator: false,
        temp_voice_owner_id: None,
        is_announcement: false,
        default_spoiler: false,
        permission_overwrites: Vec::new(),
        summaries_disabled: false,
        voice_encrypted: false,
        nsfw: false,
        public_web: false,
    }
}

fn content(index: u64) -> String {
    let subject = ["projet", "projet projet", "réunion", "projet lanterne"][(index % 4) as usize];
    let filler = ["alpha", "alpha beta", "gamma delta epsilon"][(index % 3) as usize];
    format!("{subject} {filler}")
}

fn channel_of(index: u64) -> ChannelId {
    [GENERAL, PROJECTS, ELSEWHERE][(index % 3) as usize]
}

async fn corpus() -> SqlitePool {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    users::insert(&pool, AUTHOR, "alice", "hash")
        .await
        .expect("user");
    for (guild_id, channels) in [
        (
            FIRST_GUILD,
            vec![
                text_channel(GENERAL, FIRST_GUILD, 0),
                text_channel(PROJECTS, FIRST_GUILD, 1),
            ],
        ),
        (SECOND_GUILD, vec![text_channel(ELSEWHERE, SECOND_GUILD, 0)]),
    ] {
        let guild = Guild {
            id: guild_id,
            name: format!("guilde-{guild_id}"),
            owner_id: AUTHOR,
            icon_url: None,
            banner_url: None,
            summaries_enabled: false,
            summaries_adult_rooms: false,
        };
        guilds::create(&pool, &guild, &channels)
            .await
            .expect("guild");
    }
    for index in 0..CORPUS {
        let draft = Message::plain(
            MessageId::from_u64(FIRST_MESSAGE + index),
            channel_of(index),
            AUTHOR,
            content(index),
        );
        let created = messages::create(
            &pool,
            &NewMessage {
                message: &draft,
                attachment_ids: &[],
                notified: &[],
            },
        )
        .await
        .expect("message");
        assert!(created);
    }
    for deleted in [FIRST_MESSAGE + 4, FIRST_MESSAGE + 9, FIRST_MESSAGE + 172] {
        sqlx::query("UPDATE messages SET deleted = 1 WHERE id = ?")
            .bind(deleted as i64)
            .execute(&pool)
            .await
            .expect("soft delete");
    }
    sqlx::query("UPDATE messages SET channel_id = ? WHERE id = ?")
        .bind(ELSEWHERE.as_u64() as i64)
        .bind((FIRST_MESSAGE + 12) as i64)
        .execute(&pool)
        .await
        .expect("moved message");
    sqlx::query("UPDATE messages SET content = ?, edited = 1 WHERE id = ?")
        .bind("compte rendu sans le mot clef")
        .bind((FIRST_MESSAGE + 16) as i64)
        .execute(&pool)
        .await
        .expect("edited message");
    pool
}

async fn reference(
    pool: &SqlitePool,
    expression: &str,
    channels: &[ChannelId],
    sort: SearchSort,
    limit: i64,
    offset: i64,
) -> (i64, Vec<(u64, f64)>) {
    let list = id_list(channels);
    let (total,) = sqlx::query_as::<_, (i64,)>(REFERENCE_COUNT)
        .bind(expression)
        .bind(&list)
        .fetch_one(pool)
        .await
        .expect("reference count");
    let statement = match sort {
        SearchSort::Relevance => REFERENCE_RELEVANCE,
        SearchSort::Date => REFERENCE_DATE,
    };
    let rows = sqlx::query_as::<_, (i64, f64)>(statement)
        .bind(expression)
        .bind(&list)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
        .expect("reference page");
    let hits = rows
        .into_iter()
        .map(|(id, relevance)| (id as u64, -relevance))
        .collect();
    (total, hits)
}

#[tokio::test]
async fn search_pages_match_the_reference_queries_row_for_row() {
    let pool = corpus().await;
    let expressions = [
        "\"projet\"*",
        "\"alpha\"*",
        "\"projet\"* \"alpha\"*",
        "\"lanterne\"*",
        "\"réu\"*",
        "\"absent\"*",
    ];
    let scopes: [&[ChannelId]; 5] = [
        &[GENERAL],
        &[GENERAL, PROJECTS],
        &[GENERAL, PROJECTS, ELSEWHERE],
        &[ELSEWHERE],
        &[ChannelId::from_u64(999)],
    ];
    let windows = [(25, 0), (5, 0), (5, 3), (7, 40), (50, 0), (10, 5_000)];
    let mut compared = 0;
    let mut tied_pages = 0;
    for expression in expressions {
        for scope in scopes {
            for sort in [SearchSort::Relevance, SearchSort::Date] {
                for (limit, offset) in windows {
                    let page = search::messages(&pool, expression, scope, sort, limit, offset)
                        .await
                        .expect("search");
                    let (total, expected) =
                        reference(&pool, expression, scope, sort, limit, offset).await;
                    let found: Vec<(u64, f64)> = page
                        .hits
                        .iter()
                        .map(|(message, score)| (message.id.as_u64(), *score))
                        .collect();
                    assert_eq!(
                        page.total, total,
                        "total for {expression} in {scope:?} by {sort:?}"
                    );
                    assert_eq!(
                        found, expected,
                        "page for {expression} in {scope:?} by {sort:?} at {limit}/{offset}"
                    );
                    assert!(page
                        .hits
                        .iter()
                        .all(|(message, _)| scope.contains(&message.channel_id)));
                    if found.windows(2).any(|pair| pair[0].1 == pair[1].1) {
                        tied_pages += 1;
                    }
                    compared += 1;
                }
            }
        }
    }
    assert_eq!(compared, 360);
    assert!(tied_pages > 20);
}

#[tokio::test]
async fn deleted_moved_and_edited_messages_follow_the_index() {
    let pool = corpus().await;
    let everywhere = [GENERAL, PROJECTS, ELSEWHERE];
    let page = search::messages(&pool, "\"projet\"*", &everywhere, SearchSort::Date, 200, 0)
        .await
        .expect("search");
    let ids: Vec<u64> = page.hits.iter().map(|(m, _)| m.id.as_u64()).collect();
    assert_eq!(page.total as usize, ids.len());
    assert!(ids.windows(2).all(|pair| pair[0] > pair[1]));
    for gone in [FIRST_MESSAGE + 4, FIRST_MESSAGE + 9, FIRST_MESSAGE + 172] {
        assert!(!ids.contains(&gone));
    }
    assert!(!ids.contains(&(FIRST_MESSAGE + 16)));
    let moved = page
        .hits
        .iter()
        .find(|(message, _)| message.id.as_u64() == FIRST_MESSAGE + 12)
        .expect("moved message is still indexed");
    assert_eq!(moved.0.channel_id, ELSEWHERE);
    let first_guild = search::messages(
        &pool,
        "\"projet\"*",
        &[GENERAL, PROJECTS],
        SearchSort::Relevance,
        200,
        0,
    )
    .await
    .expect("search");
    assert!(first_guild
        .hits
        .iter()
        .all(|(message, _)| message.id.as_u64() != FIRST_MESSAGE + 12));
    let edited = search::messages(
        &pool,
        "\"clef\"*",
        &everywhere,
        SearchSort::Relevance,
        25,
        0,
    )
    .await
    .expect("search");
    assert_eq!(edited.total, 1);
    assert_eq!(edited.hits[0].0.id.as_u64(), FIRST_MESSAGE + 16);
    let nowhere = search::messages(&pool, "\"projet\"*", &[], SearchSort::Date, 25, 0)
        .await
        .expect("search");
    assert_eq!(nowhere.total, 0);
    assert!(nowhere.hits.is_empty());
}
