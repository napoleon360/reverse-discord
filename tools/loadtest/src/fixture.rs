use crate::http::Http;
use crate::millis;
use anyhow::{ensure, Context};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::{messages, search};
use rcord_db::Db;
use rcord_proto::ids::{ChannelId, GuildId, SnowflakeGenerator, UserId};
use rcord_proto::rest::{Channel, ChannelType, Guild, Invite, Message, SessionResponse};
use rcord_proto::social::SearchSort;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracing::info;

const SEED_WORKER: u8 = 200;
const PROGRESS_EVERY: u64 = 10_000;
const MIN_WORDS: u64 = 4;
const EXTRA_WORDS: u64 = 15;

const VOCABULARY: [&str; 96] = [
    "salut",
    "bonjour",
    "merci",
    "demain",
    "hier",
    "soir",
    "matin",
    "réunion",
    "équipe",
    "travail",
    "école",
    "cours",
    "examen",
    "devoir",
    "rendu",
    "serveur",
    "salon",
    "musique",
    "film",
    "série",
    "partie",
    "jeu",
    "match",
    "victoire",
    "défaite",
    "pause",
    "café",
    "repas",
    "midi",
    "week-end",
    "vacances",
    "train",
    "voiture",
    "vélo",
    "pluie",
    "soleil",
    "froid",
    "chaud",
    "photo",
    "vidéo",
    "lien",
    "fichier",
    "dossier",
    "code",
    "erreur",
    "correction",
    "version",
    "mise",
    "jour",
    "idée",
    "question",
    "réponse",
    "problème",
    "solution",
    "essai",
    "test",
    "rapide",
    "lent",
    "simple",
    "difficile",
    "facile",
    "important",
    "urgent",
    "plus",
    "tard",
    "bientôt",
    "maintenant",
    "toujours",
    "jamais",
    "souvent",
    "peut-être",
    "vraiment",
    "ensemble",
    "groupe",
    "ami",
    "amie",
    "classe",
    "prof",
    "note",
    "livre",
    "chapitre",
    "page",
    "écran",
    "micro",
    "casque",
    "réseau",
    "connexion",
    "coupure",
    "retour",
    "début",
    "fin",
    "semaine",
    "mois",
    "année",
    "heure",
    "minute",
];

const MARKERS: [Marker; 4] = [
    Marker {
        word: "zircon",
        every: 1_000,
        offset: 7,
    },
    Marker {
        word: "lanterne",
        every: 100,
        offset: 4,
    },
    Marker {
        word: "cerise",
        every: 10,
        offset: 1,
    },
    Marker {
        word: "projet",
        every: 2,
        offset: 0,
    },
];

struct Marker {
    word: &'static str,
    every: u64,
    offset: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub id: UserId,
    pub token: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MarkerCount {
    pub word: String,
    pub messages: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Corpus {
    pub messages: u64,
    pub per_channel: Vec<u64>,
    pub markers: Vec<MarkerCount>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Fixture {
    pub guild_id: GuildId,
    pub corpus_channels: Vec<ChannelId>,
    pub probe_channel: ChannelId,
    pub voice_channel: ChannelId,
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub corpus: Option<Corpus>,
}

impl Fixture {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("reading the fixture {}", path.display()))?;
        let fixture: Self = serde_json::from_str(&raw)
            .with_context(|| format!("parsing the fixture {}", path.display()))?;
        ensure!(!fixture.accounts.is_empty(), "the fixture has no account");
        ensure!(
            !fixture.corpus_channels.is_empty(),
            "the fixture has no corpus channel"
        );
        Ok(fixture)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        std::fs::write(path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("writing the fixture {}", path.display()))
    }

    pub fn tokens(&self) -> Vec<String> {
        self.accounts
            .iter()
            .map(|account| account.token.clone())
            .collect()
    }
}

#[derive(clap::Args)]
pub struct SetupArgs {
    #[arg(long)]
    pub state: PathBuf,
    #[arg(long, default_value_t = 11)]
    pub members: usize,
    #[arg(long, default_value_t = 10)]
    pub corpus_channels: usize,
}

#[derive(clap::Args)]
pub struct SeedArgs {
    #[arg(long)]
    pub state: PathBuf,
    #[arg(long, env = "DATABASE_URL")]
    pub database_url: String,
    #[arg(long, default_value_t = 100_000)]
    pub messages: u64,
}

async fn register(http: &Http, username: &str, password: &str) -> anyhow::Result<Account> {
    let session: SessionResponse = serde_json::from_value(
        http.expect(
            Method::POST,
            "/auth/register",
            None,
            Some(&json!({ "username": username, "password": password })),
        )
        .await
        .with_context(|| format!("registering {username}"))?,
    )?;
    Ok(Account {
        username: username.to_string(),
        id: session.user.id,
        token: session.token,
    })
}

async fn create_text_channel(
    http: &Http,
    token: &str,
    guild_id: GuildId,
    name: &str,
) -> anyhow::Result<ChannelId> {
    let channel: Channel = serde_json::from_value(
        http.expect(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            Some(token),
            Some(&json!({ "name": name, "kind": "text" })),
        )
        .await?,
    )?;
    Ok(channel.id)
}

pub async fn setup(http: &Http, args: &SetupArgs) -> anyhow::Result<()> {
    ensure!(args.corpus_channels >= 1, "at least one corpus channel");
    let stamp = unix_now_ms() % 1_000_000_000;
    let password = format!("charge-{stamp}-mot-de-passe");
    let owner = register(http, &format!("lt_{stamp}_owner"), &password).await?;
    let guild: Guild = serde_json::from_value(
        http.expect(
            Method::POST,
            "/guilds",
            Some(&owner.token),
            Some(&json!({ "name": "Charge" })),
        )
        .await?,
    )?;
    let channels: Vec<Channel> = serde_json::from_value(
        http.expect(
            Method::GET,
            &format!("/guilds/{}/channels", guild.id),
            Some(&owner.token),
            None,
        )
        .await?,
    )?;
    let mut corpus_channels: Vec<ChannelId> = channels
        .iter()
        .filter(|channel| channel.kind == ChannelType::Text)
        .map(|channel| channel.id)
        .collect();
    let voice_channel = channels
        .iter()
        .find(|channel| channel.kind == ChannelType::Voice)
        .map(|channel| channel.id)
        .context("the guild has no voice channel")?;
    corpus_channels.truncate(args.corpus_channels);
    while corpus_channels.len() < args.corpus_channels {
        let name = format!("corpus-{}", corpus_channels.len() + 1);
        corpus_channels.push(create_text_channel(http, &owner.token, guild.id, &name).await?);
    }
    let probe_channel = create_text_channel(http, &owner.token, guild.id, "sondes").await?;
    let invite: Invite = serde_json::from_value(
        http.expect(
            Method::POST,
            &format!("/guilds/{}/invites", guild.id),
            Some(&owner.token),
            Some(&json!({ "max_uses": null, "ttl_secs": null })),
        )
        .await?,
    )?;
    let mut accounts = vec![owner];
    for index in 1..=args.members {
        let member = register(http, &format!("lt_{stamp}_m{index}"), &password).await?;
        http.expect(
            Method::POST,
            &format!("/invites/{}", invite.code),
            Some(&member.token),
            None,
        )
        .await
        .with_context(|| format!("{} joins the guild", member.username))?;
        accounts.push(member);
    }
    let fixture = Fixture {
        guild_id: guild.id,
        corpus_channels,
        probe_channel,
        voice_channel,
        accounts,
        corpus: None,
    };
    fixture.save(&args.state)?;
    println!(
        "fixture written to {}: guild {}, {} corpus channels, probe channel {}, voice channel {}, {} accounts",
        args.state.display(),
        fixture.guild_id,
        fixture.corpus_channels.len(),
        fixture.probe_channel,
        fixture.voice_channel,
        fixture.accounts.len()
    );
    Ok(())
}

fn mix(mut state: u64) -> u64 {
    state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^ (state >> 31)
}

fn markers_of(index: u64) -> impl Iterator<Item = &'static Marker> {
    MARKERS
        .iter()
        .filter(move |marker| index % marker.every == marker.offset)
}

fn sentence(index: u64) -> String {
    let mut state = mix(index);
    let length = MIN_WORDS + state % EXTRA_WORDS;
    let mut words: Vec<&str> = (0..length)
        .map(|_| {
            state = mix(state);
            VOCABULARY[(state % VOCABULARY.len() as u64) as usize]
        })
        .collect();
    for marker in markers_of(index) {
        state = mix(state);
        let at = (state % (words.len() as u64 + 1)) as usize;
        words.insert(at, marker.word);
    }
    words.join(" ")
}

pub async fn seed(args: &SeedArgs) -> anyhow::Result<()> {
    let mut fixture = Fixture::load(&args.state)?;
    ensure!(fixture.corpus.is_none(), "this fixture is already seeded");
    let db = Db::connect(&args.database_url).await?;
    let channels = fixture.corpus_channels.clone();
    let authors: Vec<UserId> = fixture.accounts.iter().map(|account| account.id).collect();
    let mut ids = SnowflakeGenerator::new(SEED_WORKER);
    let mut per_channel = vec![0u64; channels.len()];
    let mut counts = vec![0u64; MARKERS.len()];
    let started = Instant::now();
    for index in 0..args.messages {
        let slot = (index % channels.len() as u64) as usize;
        let author = authors[(index % authors.len() as u64) as usize];
        let message = Message::plain(ids.generate(), channels[slot], author, sentence(index));
        messages::insert(&db.pool, &message).await?;
        per_channel[slot] += 1;
        for (position, marker) in MARKERS.iter().enumerate() {
            if index % marker.every == marker.offset {
                counts[position] += 1;
            }
        }
        if (index + 1) % PROGRESS_EVERY == 0 {
            info!(inserted = index + 1, "seeding");
        }
    }
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let mut markers = Vec::with_capacity(MARKERS.len());
    for (marker, expected) in MARKERS.iter().zip(&counts) {
        let expression = search::match_expression(marker.word).context("marker expression")?;
        let page =
            search::messages(&db.pool, &expression, &channels, SearchSort::Date, 1, 0).await?;
        ensure!(
            page.total == *expected as i64,
            "the full-text index holds {} messages with {} instead of {expected}",
            page.total,
            marker.word
        );
        markers.push(MarkerCount {
            word: marker.word.to_string(),
            messages: *expected,
        });
    }
    db.pool.close().await;
    let rate = args.messages as f64 / (elapsed_ms.max(1) as f64 / 1000.0);
    println!(
        "seeded {} messages in {} ({rate:.0} messages/s), per channel {:?}",
        args.messages,
        millis(Some(elapsed_ms)),
        per_channel
    );
    for marker in &markers {
        println!(
            "full-text index: {} in {} messages",
            marker.word, marker.messages
        );
    }
    fixture.corpus = Some(Corpus {
        messages: args.messages,
        per_channel,
        markers,
    });
    fixture.save(&args.state)?;
    let summary = json!({
        "mode": "seed",
        "messages": args.messages,
        "elapsed_ms": elapsed_ms,
        "rate_per_s": rate.round(),
        "corpus": fixture.corpus,
    });
    println!("summary {summary}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_are_deterministic_and_carry_their_markers() {
        assert_eq!(sentence(42), sentence(42));
        assert_ne!(sentence(42), sentence(43));
        let words = |index: u64| -> Vec<String> {
            sentence(index)
                .split(' ')
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        assert!(words(7).contains(&"zircon".to_string()));
        assert!(words(1_007).contains(&"zircon".to_string()));
        assert!(!words(8).contains(&"zircon".to_string()));
        assert!(words(4).contains(&"lanterne".to_string()));
        assert!(words(4).contains(&"projet".to_string()));
        assert!(words(11).contains(&"cerise".to_string()));
        assert!(!words(11).contains(&"projet".to_string()));
        for index in 0..500 {
            let count = words(index).len() as u64;
            let marked = markers_of(index).count() as u64;
            assert!((MIN_WORDS + marked..MIN_WORDS + EXTRA_WORDS + marked).contains(&count));
        }
    }

    #[test]
    fn markers_follow_their_period_and_never_prefix_the_vocabulary() {
        let tally = |word: &str| {
            (0..100_000u64)
                .filter(|index| markers_of(*index).any(|marker| marker.word == word))
                .count()
        };
        assert_eq!(tally("zircon"), 100);
        assert_eq!(tally("lanterne"), 1_000);
        assert_eq!(tally("cerise"), 10_000);
        assert_eq!(tally("projet"), 50_000);
        for marker in &MARKERS {
            assert!(VOCABULARY.iter().all(|word| !word.starts_with(marker.word)));
        }
    }

    #[test]
    fn fixtures_round_trip_with_string_identifiers() {
        let fixture = Fixture {
            guild_id: GuildId::from_u64(9_007_199_254_740_993),
            corpus_channels: vec![ChannelId::from_u64(2)],
            probe_channel: ChannelId::from_u64(3),
            voice_channel: ChannelId::from_u64(4),
            accounts: vec![Account {
                username: "lt_owner".into(),
                id: UserId::from_u64(5),
                token: "jeton".into(),
            }],
            corpus: None,
        };
        let raw = serde_json::to_value(&fixture).expect("fixture JSON");
        assert_eq!(raw["guild_id"], "9007199254740993");
        let back: Fixture = serde_json::from_value(raw).expect("fixture back");
        assert_eq!(back.tokens(), ["jeton"]);
        assert!(back.corpus.is_none());
    }
}
