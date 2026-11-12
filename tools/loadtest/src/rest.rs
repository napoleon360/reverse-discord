use crate::fixture::Fixture;
use crate::http::{Http, Reply, Tally};
use crate::{distribution, distribution_json};
use anyhow::{ensure, Context};
use reqwest::Method;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

const PAGE: usize = 50;
const PAGE_LIMIT: &str = "50";

#[derive(clap::Args)]
pub struct RestArgs {
    #[arg(long)]
    pub state: PathBuf,
    #[arg(long, default_value_t = 300)]
    pub samples: usize,
    #[arg(long, default_value_t = 200)]
    pub search_samples: usize,
    #[arg(long, default_value_t = 200)]
    pub posts: usize,
    #[arg(long, default_value_t = 60)]
    pub read_pause_ms: u64,
    #[arg(long, default_value_t = 150)]
    pub post_pause_ms: u64,
}

struct Rotation<'a> {
    tokens: &'a [String],
    next: usize,
}

impl<'a> Rotation<'a> {
    fn new(tokens: &'a [String]) -> Self {
        Self { tokens, next: 0 }
    }

    fn token(&mut self) -> &'a str {
        let token = &self.tokens[self.next % self.tokens.len()];
        self.next += 1;
        token
    }
}

struct Measure {
    label: String,
    tally: Tally,
    anomalies: usize,
    detail: Value,
}

impl Measure {
    fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tally: Tally::default(),
            anomalies: 0,
            detail: Value::Null,
        }
    }

    fn report(&self) -> Value {
        let sorted = self.tally.sorted();
        println!(
            "{} (throttled {}, failed {}, anomalies {})",
            distribution(&self.label, &sorted),
            self.tally.throttled,
            self.tally.failed,
            self.anomalies
        );
        json!({
            "label": self.label,
            "latency": distribution_json(&sorted),
            "throttled": self.tally.throttled,
            "failed": self.tally.failed,
            "anomalies": self.anomalies,
            "detail": self.detail,
        })
    }
}

fn page_of(reply: &anyhow::Result<Reply>) -> Option<&Vec<Value>> {
    reply
        .as_ref()
        .ok()
        .filter(|reply| reply.succeeded())
        .and_then(|reply| reply.body.as_array())
}

async fn latest_pages(
    http: &Http,
    fixture: &Fixture,
    rotation: &mut Rotation<'_>,
    args: &RestArgs,
) -> Measure {
    let channel = fixture.corpus_channels[0];
    let path = format!("/channels/{channel}/messages");
    let mut measure = Measure::new(format!("GET {path}?limit=50 (latest page)"));
    for _ in 0..args.samples {
        let reply = http
            .call(
                Method::GET,
                &path,
                Some(rotation.token()),
                None,
                &[("limit", PAGE_LIMIT)],
            )
            .await;
        if page_of(&reply).is_some_and(|page| page.len() != PAGE) {
            measure.anomalies += 1;
        }
        measure.tally.add(&reply);
        tokio::time::sleep(Duration::from_millis(args.read_pause_ms)).await;
    }
    measure
}

async fn scroll_back(
    http: &Http,
    fixture: &Fixture,
    rotation: &mut Rotation<'_>,
    args: &RestArgs,
) -> Measure {
    let channel = fixture.corpus_channels[0];
    let path = format!("/channels/{channel}/messages");
    let mut measure = Measure::new(format!("GET {path}?limit=50&before=… (scroll back)"));
    let mut before: Option<String> = None;
    let mut read = 0usize;
    let mut pages = 0usize;
    while pages < args.samples {
        let cursor = before.clone();
        let mut query = vec![("limit", PAGE_LIMIT)];
        if let Some(cursor) = cursor.as_deref() {
            query.push(("before", cursor));
        }
        let reply = http
            .call(Method::GET, &path, Some(rotation.token()), None, &query)
            .await;
        let oldest = page_of(&reply).map(|page| {
            read += page.len();
            page.first()
                .and_then(|message| message["id"].as_str())
                .map(str::to_string)
        });
        measure.tally.add(&reply);
        pages += 1;
        match oldest {
            Some(Some(id)) => before = Some(id),
            Some(None) => break,
            None => {}
        }
        tokio::time::sleep(Duration::from_millis(args.read_pause_ms)).await;
    }
    let expected = fixture
        .corpus
        .as_ref()
        .and_then(|corpus| corpus.per_channel.first().copied());
    measure.detail = json!({ "pages": pages, "messages_read": read, "channel_messages": expected });
    if let Some(expected) = expected {
        if pages * PAGE > expected as usize && read != expected as usize {
            measure.anomalies += 1;
        }
    }
    measure
}

async fn search(
    http: &Http,
    fixture: &Fixture,
    rotation: &mut Rotation<'_>,
    args: &RestArgs,
    query: &str,
    sort: &str,
    expected: Option<u64>,
) -> Measure {
    let path = format!("/guilds/{}/search", fixture.guild_id);
    let mut measure = Measure::new(format!("GET {path}?q={query}&sort={sort}"));
    let mut totals = Vec::new();
    for _ in 0..args.search_samples {
        let reply = http
            .call(
                Method::GET,
                &path,
                Some(rotation.token()),
                None,
                &[("q", query), ("sort", sort)],
            )
            .await;
        if let Ok(answer) = &reply {
            if answer.succeeded() {
                let total = answer.body["total"].as_u64();
                if expected.is_some() && total != expected {
                    measure.anomalies += 1;
                }
                if !totals.contains(&total) {
                    totals.push(total);
                }
            }
        }
        measure.tally.add(&reply);
        tokio::time::sleep(Duration::from_millis(args.read_pause_ms)).await;
    }
    measure.detail = json!({ "expected_total": expected, "totals_seen": totals });
    measure
}

async fn posts(
    http: &Http,
    fixture: &Fixture,
    rotation: &mut Rotation<'_>,
    args: &RestArgs,
) -> Measure {
    let path = format!("/channels/{}/messages", fixture.probe_channel);
    let mut measure = Measure::new(format!("POST {path}"));
    for index in 0..args.posts {
        let body = json!({ "content": format!("mesure d'envoi numéro {index}") });
        let reply = http
            .call(
                Method::POST,
                &path,
                Some(rotation.token()),
                Some(&body),
                &[],
            )
            .await;
        measure.tally.add(&reply);
        tokio::time::sleep(Duration::from_millis(args.post_pause_ms)).await;
    }
    measure
}

fn expected_total(fixture: &Fixture, words: &[&str]) -> Option<u64> {
    let corpus = fixture.corpus.as_ref()?;
    let count = |word: &str| {
        corpus
            .markers
            .iter()
            .find(|marker| marker.word == word)
            .map(|marker| marker.messages)
    };
    match words {
        [word] => count(word),
        ["projet", "lanterne"] => count("lanterne"),
        _ => None,
    }
}

pub async fn run(http: &Http, args: &RestArgs) -> anyhow::Result<()> {
    let fixture = Fixture::load(&args.state)?;
    ensure!(
        fixture.corpus.is_some(),
        "seed the fixture before measuring the REST routes"
    );
    let tokens = fixture.tokens();
    let mut rotation = Rotation::new(&tokens);
    let mut measures = vec![
        latest_pages(http, &fixture, &mut rotation, args).await,
        scroll_back(http, &fixture, &mut rotation, args).await,
    ];
    let queries: [(&[&str], &str); 6] = [
        (&["zircon"], "relevance"),
        (&["lanterne"], "relevance"),
        (&["cerise"], "relevance"),
        (&["projet"], "relevance"),
        (&["projet"], "date"),
        (&["projet", "lanterne"], "relevance"),
    ];
    for (words, sort) in queries {
        let query = words.join(" ");
        let expected = expected_total(&fixture, words);
        measures.push(search(http, &fixture, &mut rotation, args, &query, sort, expected).await);
    }
    measures.push(posts(http, &fixture, &mut rotation, args).await);
    let reports: Vec<Value> = measures.iter().map(Measure::report).collect();
    let summary = json!({
        "mode": "rest",
        "corpus_messages": fixture.corpus.as_ref().map(|corpus| corpus.messages),
        "measures": reports,
    });
    println!(
        "summary {}",
        serde_json::to_string(&summary).context("summary")?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Account, Corpus, MarkerCount};
    use rcord_proto::ids::{ChannelId, GuildId, UserId};

    #[test]
    fn rotations_cycle_through_every_account() {
        let tokens = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let mut rotation = Rotation::new(&tokens);
        let taken: Vec<&str> = (0..7).map(|_| rotation.token()).collect();
        assert_eq!(taken, ["a", "b", "c", "a", "b", "c", "a"]);
    }

    #[test]
    fn expected_totals_come_from_the_seeded_markers() {
        let mut fixture = Fixture {
            guild_id: GuildId::from_u64(1),
            corpus_channels: vec![ChannelId::from_u64(2)],
            probe_channel: ChannelId::from_u64(3),
            voice_channel: ChannelId::from_u64(4),
            accounts: vec![Account {
                username: "lt".into(),
                id: UserId::from_u64(5),
                token: "t".into(),
            }],
            corpus: None,
        };
        assert_eq!(expected_total(&fixture, &["zircon"]), None);
        fixture.corpus = Some(Corpus {
            messages: 1_000,
            per_channel: vec![1_000],
            markers: vec![
                MarkerCount {
                    word: "zircon".into(),
                    messages: 1,
                },
                MarkerCount {
                    word: "lanterne".into(),
                    messages: 10,
                },
            ],
        });
        assert_eq!(expected_total(&fixture, &["zircon"]), Some(1));
        assert_eq!(expected_total(&fixture, &["projet", "lanterne"]), Some(10));
        assert_eq!(expected_total(&fixture, &["absent"]), None);
        assert_eq!(expected_total(&fixture, &["zircon", "cerise"]), None);
    }
}
