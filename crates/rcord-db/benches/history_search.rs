use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use rcord_db::repos::messages::{self, NewMessage};
use rcord_db::repos::{dms, guilds, search, users};
use rcord_db::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Channel, ChannelType, Guild, HistoryWindow, Message};
use rcord_proto::social::{SearchSort, SEARCH_DEFAULT_LIMIT};
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

const GUILD: GuildId = GuildId::from_u64(1);
const AUTHORS: u64 = 10;
const CHANNELS: u64 = 10;
const FULL_CORPUS: u64 = 100_000;
const QUICK_CORPUS: u64 = 2_000;
const PAGE: i64 = 50;
const FIRST_MESSAGE: u64 = 1_000_000;
const FIRST_DM_MESSAGE: u64 = 5_000_000;
const CONVERSATIONS: u64 = 2_000;
const FIRST_CONVERSATION: u64 = 10_000;
const PEOPLE: u64 = 400;
const FIRST_PERSON: u64 = 100;
const CALLERS: [(u64, u64, u64); 3] = [(90, 0, 3), (91, 3, 50), (92, 53, 400)];
const FULL_SAMPLES: usize = 200;
const QUICK_SAMPLES: usize = 10;
const WORDS: [&str; 24] = [
    "salut", "réunion", "équipe", "travail", "école", "examen", "serveur", "salon", "musique",
    "partie", "café", "vacances", "photo", "fichier", "code", "erreur", "version", "idée",
    "question", "réponse", "semaine", "écran", "micro", "réseau",
];
const MARKERS: [(&str, u64, u64); 4] = [
    ("zircon", 1_000, 7),
    ("lanterne", 100, 4),
    ("cerise", 10, 1),
    ("projet", 2, 0),
];

struct Corpus {
    runtime: Runtime,
    pool: SqlitePool,
    path: PathBuf,
    channels: Vec<ChannelId>,
    messages: u64,
    callers: Vec<(UserId, Vec<ChannelId>)>,
}

impl Drop for Corpus {
    fn drop(&mut self) {
        self.runtime.block_on(self.pool.close());
        for suffix in ["", "-wal", "-shm"] {
            let mut file = self.path.clone().into_os_string();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
    }
}

fn author(index: u64) -> UserId {
    UserId::from_u64(10 + index % AUTHORS)
}

fn channel(index: u64) -> ChannelId {
    ChannelId::from_u64(100 + index)
}

fn content(index: u64) -> String {
    let mut words: Vec<&str> = (0..8)
        .map(|position| WORDS[((index * 7 + position * 13) % WORDS.len() as u64) as usize])
        .collect();
    for (word, every, offset) in MARKERS {
        if index % every == offset {
            words.push(word);
        }
    }
    words.join(" ")
}

fn full_run() -> bool {
    std::env::args().any(|argument| argument == "--bench")
}

fn corpus_size() -> u64 {
    if full_run() {
        FULL_CORPUS
    } else {
        QUICK_CORPUS
    }
}

fn conversation(index: u64) -> ChannelId {
    ChannelId::from_u64(FIRST_CONVERSATION + index % CONVERSATIONS)
}

fn conversation_of(message: u64) -> ChannelId {
    conversation(message.wrapping_mul(2_654_435_761) >> 11)
}

async fn direct_corpus(pool: &SqlitePool, messages: u64) -> Vec<(UserId, Vec<ChannelId>)> {
    let mut tx = pool.begin().await.expect("transaction");
    let people = CALLERS
        .iter()
        .map(|(caller, _, _)| (*caller, format!("appelant{caller}")))
        .chain((0..PEOPLE).map(|person| (FIRST_PERSON + person, format!("personne{person}"))));
    for (id, name) in people {
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, ?)")
            .bind(id as i64)
            .bind(name)
            .bind("hash")
            .execute(&mut *tx)
            .await
            .expect("person");
    }
    for index in 0..CONVERSATIONS {
        let id = conversation(index).as_u64() as i64;
        let owner = CALLERS
            .iter()
            .find(|(_, first, count)| (*first..first + count).contains(&index))
            .map_or(FIRST_PERSON + (index * 7) % PEOPLE, |(caller, _, _)| {
                *caller
            });
        let other = FIRST_PERSON + (index * 13 + 1) % PEOPLE;
        sqlx::query("INSERT INTO dm_channels (id, is_group) VALUES (?, 0)")
            .bind(id)
            .execute(&mut *tx)
            .await
            .expect("conversation");
        for member in [owner, other] {
            sqlx::query("INSERT OR IGNORE INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
                .bind(id)
                .bind(member as i64)
                .execute(&mut *tx)
                .await
                .expect("recipient");
        }
    }
    for index in 0..messages {
        sqlx::query("INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (?, ?, ?, ?)")
            .bind((FIRST_DM_MESSAGE + index) as i64)
            .bind(conversation_of(index).as_u64() as i64)
            .bind((FIRST_PERSON + index % PEOPLE) as i64)
            .bind(content(index))
            .execute(&mut *tx)
            .await
            .expect("direct message");
    }
    tx.commit().await.expect("direct corpus commit");
    let mut callers = Vec::new();
    for (caller, _, _) in CALLERS {
        let user_id = UserId::from_u64(caller);
        let scope = dms::conversation_ids(pool, user_id)
            .await
            .expect("caller conversations");
        callers.push((user_id, scope));
    }
    callers
}

fn build(messages: u64) -> Corpus {
    let runtime = Runtime::new().expect("tokio runtime");
    let path = std::env::temp_dir().join(format!(
        "rcord-bench-{}-{}.db",
        std::process::id(),
        messages
    ));
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let channels: Vec<ChannelId> = (0..CHANNELS).map(channel).collect();
    let pool = runtime.block_on(async {
        let pool = Db::connect(&url).await.expect("bench database").pool;
        for index in 0..AUTHORS {
            users::insert(&pool, author(index), &format!("auteur{index}"), "hash")
                .await
                .expect("author");
        }
        let defaults: Vec<Channel> = channels
            .iter()
            .enumerate()
            .map(|(position, id)| Channel {
                id: *id,
                guild_id: GUILD,
                name: format!("salon-{position}"),
                kind: ChannelType::Text,
                parent_id: None,
                position: position as i32,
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
            })
            .collect();
        let guild = Guild {
            id: GUILD,
            name: "Banc".into(),
            owner_id: author(0),
            icon_url: None,
            banner_url: None,
            summaries_enabled: false,
            summaries_adult_rooms: false,
        };
        guilds::create(&pool, &guild, &defaults)
            .await
            .expect("guild");
        let started = Instant::now();
        let mut tx = pool.begin().await.expect("transaction");
        for index in 0..messages {
            sqlx::query(
                "INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, ?, ?, ?)",
            )
            .bind((FIRST_MESSAGE + index) as i64)
            .bind(channel(index % CHANNELS).as_u64() as i64)
            .bind(author(index).as_u64() as i64)
            .bind(content(index))
            .execute(&mut *tx)
            .await
            .expect("corpus message");
        }
        tx.commit().await.expect("corpus commit");
        println!(
            "corpus of {messages} messages over {CHANNELS} channels inserted in {:.1} s",
            started.elapsed().as_secs_f64()
        );
        let started = Instant::now();
        let callers = direct_corpus(&pool, messages).await;
        println!(
            "corpus of {messages} direct messages over {CONVERSATIONS} conversations inserted in {:.1} s",
            started.elapsed().as_secs_f64()
        );
        (pool, callers)
    });
    let (pool, callers) = pool;
    Corpus {
        runtime,
        pool,
        path,
        channels,
        messages,
        callers,
    }
}

fn verify(corpus: &Corpus) {
    corpus.runtime.block_on(async {
        for (word, every, offset) in MARKERS {
            let expression = search::match_expression(word).expect("expression");
            let page = search::messages(
                &corpus.pool,
                &expression,
                &corpus.channels,
                SearchSort::Date,
                1,
                0,
            )
            .await
            .expect("search");
            let expected = (0..corpus.messages)
                .filter(|index| index % every == offset)
                .count() as i64;
            assert_eq!(page.total, expected, "{word}");
        }
        let latest = messages::history(&corpus.pool, channel(0), HistoryWindow::Latest, PAGE)
            .await
            .expect("history");
        assert_eq!(latest.len(), PAGE as usize);
        let terms = search::match_expression("projet").expect("terms");
        for (user_id, scope) in &corpus.callers {
            let page = search::dm_messages(
                &corpus.pool,
                &terms,
                *user_id,
                scope,
                SearchSort::Date,
                1,
                0,
            )
            .await
            .expect("direct search");
            let expected = (0..corpus.messages)
                .filter(|index| index % 2 == 0 && scope.contains(&conversation_of(*index)))
                .count() as i64;
            assert_eq!(page.total, expected, "caller {user_id}");
        }
    });
}

fn percentile(sorted: &[Duration], rank: f64) -> f64 {
    let position = (sorted.len() as f64 * rank).ceil() as usize;
    sorted[position.clamp(1, sorted.len()) - 1].as_secs_f64() * 1_000.0
}

fn direct_latency(corpus: &Corpus) {
    let samples = if full_run() {
        FULL_SAMPLES
    } else {
        QUICK_SAMPLES
    };
    let terms = search::match_expression("projet").expect("terms");
    for (user_id, scope) in &corpus.callers {
        for sort in [SearchSort::Relevance, SearchSort::Date] {
            let mut timings: Vec<Duration> = corpus.runtime.block_on(async {
                let mut timings = Vec::with_capacity(samples);
                for _ in 0..samples {
                    let started = Instant::now();
                    search::dm_messages(
                        &corpus.pool,
                        &terms,
                        *user_id,
                        scope,
                        sort,
                        i64::from(SEARCH_DEFAULT_LIMIT),
                        0,
                    )
                    .await
                    .expect("direct search");
                    timings.push(started.elapsed());
                }
                timings
            });
            timings.sort_unstable();
            println!(
                "direct search, term in half of {} direct messages, caller in {} conversations, {sort:?}: p50 {:.2} ms, p95 {:.2} ms over {samples} requests",
                corpus.messages,
                scope.len(),
                percentile(&timings, 0.50),
                percentile(&timings, 0.95)
            );
        }
    }
}

fn direct_text(c: &mut Criterion, corpus: &Corpus) {
    let mut group = c.benchmark_group(format!("dm_search_in_{}", corpus.messages));
    let terms = search::match_expression("projet").expect("terms");
    for (user_id, scope) in &corpus.callers {
        for sort in [SearchSort::Relevance, SearchSort::Date] {
            let label = format!("projet_{}_conversations_{sort:?}", scope.len()).to_lowercase();
            group.bench_function(BenchmarkId::from_parameter(label), |b| {
                b.iter(|| {
                    corpus.runtime.block_on(async {
                        search::dm_messages(
                            &corpus.pool,
                            &terms,
                            *user_id,
                            scope,
                            sort,
                            i64::from(SEARCH_DEFAULT_LIMIT),
                            0,
                        )
                        .await
                        .expect("direct search")
                    })
                })
            });
        }
    }
    group.finish();
}

fn history(c: &mut Criterion, corpus: &Corpus) {
    let per_channel = corpus.messages / CHANNELS;
    let middle = MessageId::from_u64(FIRST_MESSAGE + (per_channel / 2) * CHANNELS);
    let mut group = c.benchmark_group(format!("history_page_of_50_in_{per_channel}"));
    let windows = [
        ("latest", HistoryWindow::Latest),
        ("before_middle", HistoryWindow::Before(middle)),
        ("around_middle", HistoryWindow::Around(middle)),
    ];
    for (name, window) in windows {
        group.bench_function(name, |b| {
            b.iter(|| {
                corpus.runtime.block_on(async {
                    messages::history(&corpus.pool, channel(0), window, PAGE)
                        .await
                        .expect("history")
                })
            })
        });
    }
    group.finish();
}

fn full_text(c: &mut Criterion, corpus: &Corpus) {
    let mut group = c.benchmark_group(format!("search_in_{}", corpus.messages));
    let queries = [
        ("zircon", SearchSort::Relevance),
        ("lanterne", SearchSort::Relevance),
        ("cerise", SearchSort::Relevance),
        ("projet", SearchSort::Relevance),
        ("projet", SearchSort::Date),
    ];
    for (word, sort) in queries {
        let expression = search::match_expression(word).expect("expression");
        let label = format!("{word}_{sort:?}").to_lowercase();
        group.bench_with_input(BenchmarkId::from_parameter(label), &expression, |b, e| {
            b.iter(|| {
                corpus.runtime.block_on(async {
                    search::messages(
                        &corpus.pool,
                        e,
                        &corpus.channels,
                        sort,
                        i64::from(SEARCH_DEFAULT_LIMIT),
                        0,
                    )
                    .await
                    .expect("search")
                })
            })
        });
    }
    group.finish();
}

fn writes(c: &mut Criterion, corpus: &Corpus) {
    let mut next = FIRST_MESSAGE + corpus.messages;
    let name = format!("message_create_beside_{}", corpus.messages);
    c.bench_function(&name, |b| {
        b.iter(|| {
            next += 1;
            let message = Message::plain(
                MessageId::from_u64(next),
                channel(next % CHANNELS),
                author(next),
                content(next),
            );
            corpus.runtime.block_on(async {
                messages::create(
                    &corpus.pool,
                    &NewMessage {
                        message: &message,
                        attachment_ids: &[],
                        notified: &[],
                    },
                )
                .await
                .expect("message")
            })
        })
    });
}

fn database(c: &mut Criterion) {
    let corpus = build(corpus_size());
    verify(&corpus);
    direct_latency(&corpus);
    history(c, &corpus);
    full_text(c, &corpus);
    direct_text(c, &corpus);
    writes(c, &corpus);
}

criterion_group!(benches, database);
criterion_main!(benches);
