use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Semaphore;

pub const PATH_VAR: &str = "RCORD_STOCKFISH_PATH";
pub const THREADS: u32 = 1;
pub const HASH_MB: u32 = 16;
pub const SLOTS: usize = 2;
pub const MOVETIME_MIN_MS: u64 = 50;
pub const MOVETIME_MAX_MS: u64 = 500;
pub const LEVELS: [u16; 5] = [1350, 1500, 1800, 2000, 2400];
pub const HANDSHAKE_LIMIT: Duration = Duration::from_secs(5);
pub const SEARCH_GRACE: Duration = Duration::from_secs(4);
pub const QUEUE_LIMIT: Duration = Duration::from_secs(6);
pub const QUIT_GRACE: Duration = Duration::from_millis(300);
pub const ANALYSIS_LINES_MAX: usize = 5;
pub const ANALYSIS_DEPTH_MAX: u32 = 30;
pub const ANALYSIS_MOVETIME_MIN_MS: u64 = 10;
pub const ANALYSIS_MOVETIME_MAX_MS: u64 = 5_000;
pub const PV_MOVES_MAX: usize = rcord_proto::chess_review::CHESS_REVIEW_PV_MAX;
const LINE_MAX: usize = 8 * 1024;
const LINES_MAX: usize = 20_000;
const FALLBACK_PATHS: [&str; 2] = ["/usr/games/stockfish", "/usr/local/bin/stockfish"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct EloRange {
    pub min: u16,
    pub max: u16,
}

impl EloRange {
    pub fn contains(&self, elo: u16) -> bool {
        (self.min..=self.max).contains(&elo)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineCommand {
    program: PathBuf,
    args: Vec<String>,
    envs: Vec<(String, String)>,
}

impl EngineCommand {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            envs: Vec::new(),
        }
    }

    pub fn arg(mut self, value: impl Into<String>) -> Self {
        self.args.push(value.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.envs.push((key.into(), value.into()));
        self
    }

    pub fn program(&self) -> &Path {
        &self.program
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UciError {
    Spawn,
    Io,
    Timeout,
    Closed,
    LineTooLong,
    Chatty,
    NoBestMove,
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Cp(i32),
    Mate(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub best: String,
    pub score: Option<Score>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvLine {
    pub rank: usize,
    pub depth: u32,
    pub score: Score,
    pub moves: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Handshake {
    pub name: Option<String>,
    pub elo: Option<EloRange>,
    pub limit_strength: bool,
}

impl Handshake {
    pub fn range(&self) -> Option<EloRange> {
        if self.limit_strength {
            self.elo
        } else {
            None
        }
    }
}

fn spin_bounds(line: &str) -> Option<EloRange> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let read = |label: &str| -> Option<u16> {
        let at = words.iter().position(|word| *word == label)?;
        words.get(at + 1)?.parse().ok()
    };
    let min = read("min")?;
    let max = read("max")?;
    (min <= max).then_some(EloRange { min, max })
}

fn option_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("option name ")?;
    let end = rest.find(" type ").unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn parse_score(line: &str) -> Option<Score> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at = words.iter().position(|word| *word == "score")?;
    let value: i32 = words.get(at + 2)?.parse().ok()?;
    match *words.get(at + 1)? {
        "cp" => Some(Score::Cp(value)),
        "mate" => Some(Score::Mate(value)),
        _ => None,
    }
}

fn uci_word(word: &str) -> bool {
    (4..=5).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn parse_info(line: &str) -> Option<PvLine> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.first() != Some(&"info")
        || words.get(1) == Some(&"string")
        || words
            .iter()
            .any(|word| *word == "lowerbound" || *word == "upperbound")
    {
        return None;
    }
    let read = |label: &str| -> Option<u32> {
        let at = words.iter().position(|word| *word == label)?;
        words.get(at + 1)?.parse().ok()
    };
    let score = parse_score(line)?;
    let start = words.iter().position(|word| *word == "pv")? + 1;
    let moves: Vec<String> = words[start..]
        .iter()
        .take_while(|word| uci_word(word))
        .take(PV_MOVES_MAX)
        .map(|word| (*word).to_string())
        .collect();
    if moves.is_empty() {
        return None;
    }
    Some(PvLine {
        rank: usize::try_from(read("multipv").unwrap_or(1)).unwrap_or(usize::MAX),
        depth: read("depth").unwrap_or(0),
        score,
        moves,
    })
}

pub struct Uci<R, W> {
    reader: R,
    writer: W,
    lines: usize,
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> Uci<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            lines: 0,
        }
    }

    pub async fn send(&mut self, line: &str) -> Result<(), UciError> {
        let mut framed = String::with_capacity(line.len() + 1);
        framed.push_str(line);
        framed.push('\n');
        self.writer
            .write_all(framed.as_bytes())
            .await
            .map_err(|_| UciError::Io)?;
        self.writer.flush().await.map_err(|_| UciError::Io)
    }

    pub async fn line(&mut self) -> Result<String, UciError> {
        self.lines += 1;
        if self.lines > LINES_MAX {
            return Err(UciError::Chatty);
        }
        let mut collected: Vec<u8> = Vec::new();
        loop {
            let available = self.reader.fill_buf().await.map_err(|_| UciError::Io)?;
            if available.is_empty() {
                return Err(UciError::Closed);
            }
            match available.iter().position(|byte| *byte == b'\n') {
                Some(end) => {
                    collected.extend_from_slice(&available[..end]);
                    self.reader.consume(end + 1);
                    break;
                }
                None => {
                    let taken = available.len();
                    collected.extend_from_slice(available);
                    self.reader.consume(taken);
                }
            }
            if collected.len() > LINE_MAX {
                return Err(UciError::LineTooLong);
            }
        }
        if collected.len() > LINE_MAX {
            return Err(UciError::LineTooLong);
        }
        Ok(String::from_utf8_lossy(&collected).trim().to_string())
    }

    pub async fn handshake(&mut self) -> Result<Handshake, UciError> {
        self.send("uci").await?;
        let mut found = Handshake::default();
        loop {
            let line = self.line().await?;
            if line == "uciok" {
                return Ok(found);
            }
            if let Some(name) = line.strip_prefix("id name ") {
                found.name = Some(name.chars().take(80).collect());
            }
            match option_name(&line) {
                Some("UCI_Elo") => found.elo = spin_bounds(&line),
                Some("UCI_LimitStrength") => found.limit_strength = true,
                _ => {}
            }
        }
    }

    pub async fn configure(&mut self, elo: Option<u16>) -> Result<(), UciError> {
        self.send(&format!("setoption name Threads value {THREADS}"))
            .await?;
        self.send(&format!("setoption name Hash value {HASH_MB}"))
            .await?;
        match elo {
            Some(elo) => {
                self.send("setoption name UCI_LimitStrength value true")
                    .await?;
                self.send(&format!("setoption name UCI_Elo value {elo}"))
                    .await?;
            }
            None => {
                self.send("setoption name UCI_LimitStrength value false")
                    .await?;
            }
        }
        self.send("ucinewgame").await?;
        self.send("isready").await?;
        loop {
            if self.line().await? == "readyok" {
                return Ok(());
            }
        }
    }

    pub async fn configure_analysis(&mut self, lines: usize) -> Result<(), UciError> {
        self.send(&format!("setoption name Threads value {THREADS}"))
            .await?;
        self.send(&format!("setoption name Hash value {HASH_MB}"))
            .await?;
        self.send("setoption name UCI_LimitStrength value false")
            .await?;
        self.send(&format!(
            "setoption name MultiPV value {}",
            lines.clamp(1, ANALYSIS_LINES_MAX)
        ))
        .await?;
        self.send("ucinewgame").await?;
        self.send("isready").await?;
        loop {
            if self.line().await? == "readyok" {
                return Ok(());
            }
        }
    }

    pub async fn analyse(
        &mut self,
        fen: &str,
        depth: u32,
        movetime_ms: u64,
    ) -> Result<Vec<PvLine>, UciError> {
        self.lines = 0;
        let depth = depth.clamp(1, ANALYSIS_DEPTH_MAX);
        let movetime = movetime_ms.clamp(ANALYSIS_MOVETIME_MIN_MS, ANALYSIS_MOVETIME_MAX_MS);
        self.send(&format!("position fen {fen}")).await?;
        self.send(&format!("go depth {depth} movetime {movetime}"))
            .await?;
        let mut found: Vec<PvLine> = Vec::new();
        loop {
            let line = self.line().await?;
            if line.starts_with("info ") {
                if let Some(info) =
                    parse_info(&line).filter(|info| (1..=ANALYSIS_LINES_MAX).contains(&info.rank))
                {
                    match found.iter_mut().find(|known| known.rank == info.rank) {
                        Some(known) => *known = info,
                        None => found.push(info),
                    }
                }
                continue;
            }
            if line.starts_with("bestmove") {
                found.sort_by_key(|line| line.rank);
                return if found.is_empty() {
                    Err(UciError::NoBestMove)
                } else {
                    Ok(found)
                };
            }
        }
    }

    pub async fn search(&mut self, fen: &str, movetime_ms: u64) -> Result<Search, UciError> {
        let movetime = movetime_ms.clamp(MOVETIME_MIN_MS, MOVETIME_MAX_MS);
        self.send(&format!("position fen {fen}")).await?;
        self.send(&format!("go movetime {movetime}")).await?;
        let mut score = None;
        loop {
            let line = self.line().await?;
            if line.starts_with("info ") {
                if let Some(found) = parse_score(&line) {
                    score = Some(found);
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("bestmove") {
                let best = rest
                    .split_whitespace()
                    .next()
                    .filter(|word| *word != "(none)" && *word != "0000")
                    .ok_or(UciError::NoBestMove)?;
                return Ok(Search {
                    best: best.chars().take(8).collect(),
                    score,
                });
            }
        }
    }
}

struct Process {
    child: Child,
    uci: Uci<BufReader<ChildStdout>, ChildStdin>,
}

impl Process {
    fn spawn(command: &EngineCommand) -> Result<(Self, u32), UciError> {
        let mut builder = Command::new(&command.program);
        builder
            .args(&command.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for (key, value) in &command.envs {
            builder.env(key, value);
        }
        let mut child = builder.spawn().map_err(|_| UciError::Spawn)?;
        let pid = child.id().unwrap_or(0);
        let stdin = child.stdin.take().ok_or(UciError::Spawn)?;
        let stdout = child.stdout.take().ok_or(UciError::Spawn)?;
        Ok((
            Self {
                child,
                uci: Uci::new(BufReader::new(stdout), stdin),
            },
            pid,
        ))
    }

    async fn close(mut self) {
        let _ = tokio::time::timeout(QUIT_GRACE, self.uci.send("quit")).await;
        let Self { mut child, uci } = self;
        drop(uci);
        if tokio::time::timeout(QUIT_GRACE, child.wait())
            .await
            .is_err()
        {
            let _ = child.kill().await;
        }
    }
}

pub struct Analyst {
    process: Process,
}

impl Analyst {
    pub async fn analyse(
        &mut self,
        fen: &str,
        depth: u32,
        movetime_ms: u64,
    ) -> Result<Vec<PvLine>, UciError> {
        let limit = Duration::from_millis(
            movetime_ms.clamp(ANALYSIS_MOVETIME_MIN_MS, ANALYSIS_MOVETIME_MAX_MS),
        ) + SEARCH_GRACE;
        tokio::time::timeout(limit, self.process.uci.analyse(fen, depth, movetime_ms))
            .await
            .map_err(|_| UciError::Timeout)?
    }

    pub async fn close(self) {
        self.process.close().await;
    }
}

pub struct Stockfish {
    command: EngineCommand,
    handshake: Handshake,
    slots: Semaphore,
    last_pid: AtomicU32,
}

impl Stockfish {
    pub fn locate() -> Option<EngineCommand> {
        if let Some(raw) = std::env::var_os(PATH_VAR).filter(|raw| !raw.is_empty()) {
            let path = PathBuf::from(raw);
            return path.is_file().then(|| EngineCommand::new(path));
        }
        let name = if cfg!(windows) {
            "stockfish.exe"
        } else {
            "stockfish"
        };
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(EngineCommand::new(candidate));
                }
            }
        }
        if cfg!(unix) {
            for fallback in FALLBACK_PATHS {
                let candidate = PathBuf::from(fallback);
                if candidate.is_file() {
                    return Some(EngineCommand::new(candidate));
                }
            }
        }
        None
    }

    pub async fn probe(command: EngineCommand) -> Result<Self, UciError> {
        let (mut process, pid) = Process::spawn(&command)?;
        let outcome = tokio::time::timeout(HANDSHAKE_LIMIT, process.uci.handshake()).await;
        process.close().await;
        let handshake = outcome.map_err(|_| UciError::Timeout)??;
        Ok(Self {
            command,
            handshake,
            slots: Semaphore::new(SLOTS),
            last_pid: AtomicU32::new(pid),
        })
    }

    pub fn range(&self) -> Option<EloRange> {
        self.handshake.range()
    }

    pub fn name(&self) -> Option<&str> {
        self.handshake.name.as_deref()
    }

    pub fn last_pid(&self) -> u32 {
        self.last_pid.load(Ordering::Relaxed)
    }

    pub async fn analyst(&self, lines: usize) -> Result<Analyst, UciError> {
        let (mut process, pid) = Process::spawn(&self.command)?;
        self.last_pid.store(pid, Ordering::Relaxed);
        let ready = tokio::time::timeout(HANDSHAKE_LIMIT, async {
            process.uci.handshake().await?;
            process.uci.configure_analysis(lines).await
        })
        .await;
        match ready {
            Ok(Ok(())) => Ok(Analyst { process }),
            Ok(Err(error)) => {
                process.close().await;
                Err(error)
            }
            Err(_) => {
                process.close().await;
                Err(UciError::Timeout)
            }
        }
    }

    pub async fn best_move(
        &self,
        fen: &str,
        elo: Option<u16>,
        movetime_ms: u64,
    ) -> Result<Search, UciError> {
        let elo = match (elo, self.range()) {
            (Some(wanted), Some(range)) if range.contains(wanted) => Some(wanted),
            (Some(_), _) => return Err(UciError::Busy),
            (None, _) => None,
        };
        let _slot = tokio::time::timeout(QUEUE_LIMIT, self.slots.acquire())
            .await
            .map_err(|_| UciError::Busy)?
            .map_err(|_| UciError::Busy)?;
        let (mut process, pid) = Process::spawn(&self.command)?;
        self.last_pid.store(pid, Ordering::Relaxed);
        let limit = Duration::from_millis(movetime_ms.clamp(MOVETIME_MIN_MS, MOVETIME_MAX_MS))
            + SEARCH_GRACE;
        let outcome = tokio::time::timeout(limit, async {
            process.uci.handshake().await?;
            process.uci.configure(elo).await?;
            process.uci.search(fen, movetime_ms).await
        })
        .await;
        process.close().await;
        outcome.map_err(|_| UciError::Timeout)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    const DOUBLE_VAR: &str = "RCORD_UCI_DOUBLE";
    const LOG_VAR: &str = "RCORD_UCI_LOG";
    const DOUBLE_TEST: &str = "activities::games::bots::stockfish::tests::uci_double";

    fn double_answers(mode: &str, line: &str) -> Vec<String> {
        let parts: Vec<&str> = mode.split(':').collect();
        let kind = parts.first().copied().unwrap_or("good");
        let reply = parts.get(1).copied().unwrap_or("e2e4");
        let min = parts.get(2).copied().unwrap_or("1320");
        if kind == "mute" {
            return Vec::new();
        }
        match line.split_whitespace().next().unwrap_or("") {
            "uci" => {
                let mut lines = vec!["id name Double UCI".to_string()];
                if kind != "noelo" {
                    lines.push("option name UCI_LimitStrength type check default false".into());
                    lines.push(format!(
                        "option name UCI_Elo type spin default {min} min {min} max 3190"
                    ));
                }
                lines.push("option name Threads type spin default 1 min 1 max 1024".into());
                lines.push("uciok".into());
                lines
            }
            "isready" => vec!["readyok".into()],
            "go" if kind == "silent" => Vec::new(),
            "go" if kind == "review" => vec![
                "info depth 1 seldepth 1 multipv 1 score cp 10 nodes 20 pv e2e4".into(),
                "info depth 2 seldepth 2 multipv 1 score cp 90 lowerbound nodes 40 pv d2d4".into(),
                "info string NNUE evaluation using nn-test.nnue pv a2a3".into(),
                "info depth 2 seldepth 3 multipv 1 score cp 31 nodes 80 nps 1 hashfull 0 tbhits 0 time 1 pv e2e4 e7e5 g1f3".into(),
                "info depth 2 seldepth 3 multipv 2 score cp 25 nodes 80 pv d2d4 d7d5".into(),
                "info depth 2 seldepth 3 multipv 3 score mate -4 nodes 80 pv g2g4 e7e5".into(),
                "info depth 2 currmove h2h3 currmovenumber 20".into(),
                "bestmove e2e4 ponder e7e5".into(),
            ],
            "go" => vec![
                format!(
                    "info depth 3 score cp {} pv {reply}",
                    parts.get(3).copied().unwrap_or("25")
                ),
                format!("bestmove {reply}"),
            ],
            _ => Vec::new(),
        }
    }

    #[test]
    fn uci_double() {
        let Ok(mode) = std::env::var(DOUBLE_VAR) else {
            return;
        };
        let log = std::env::var(LOG_VAR).ok();
        let stdin = std::io::stdin();
        let mut out = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if let Some(path) = &log {
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                {
                    let _ = writeln!(file, "{line}");
                }
            }
            if line.trim() == "quit" {
                break;
            }
            for answer in double_answers(&mode, line.trim()) {
                let _ = writeln!(out, "{answer}");
            }
            let _ = out.flush();
        }
        std::process::exit(0);
    }

    fn double(mode: &str, log: Option<&Path>) -> EngineCommand {
        let exe = std::env::current_exe().expect("test binary");
        let mut command = EngineCommand::new(exe)
            .arg(DOUBLE_TEST)
            .arg("--exact")
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env(DOUBLE_VAR, mode);
        if let Some(path) = log {
            command = command.env(LOG_VAR, path.display().to_string());
        }
        command
    }

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("rcord-uci-{name}-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[tokio::test]
    async fn the_protocol_reads_the_elo_bounds_and_sends_the_pi_budget() {
        let (client, server) = tokio::io::duplex(4096);
        let (client_read, client_write) = tokio::io::split(client);
        let (server_read, mut server_write) = tokio::io::split(server);
        let engine = tokio::spawn(async move {
            let mut reader = BufReader::new(server_read).lines();
            let mut seen = Vec::new();
            while let Ok(Some(line)) = reader.next_line().await {
                seen.push(line.clone());
                for answer in double_answers("good:g1f3:1350:-40", &line) {
                    server_write
                        .write_all(format!("{answer}\n").as_bytes())
                        .await
                        .expect("write");
                }
                if line.starts_with("go") {
                    break;
                }
            }
            seen
        });
        let mut uci = Uci::new(BufReader::new(client_read), client_write);
        let handshake = uci.handshake().await.expect("handshake");
        assert_eq!(
            handshake.range(),
            Some(EloRange {
                min: 1350,
                max: 3190
            })
        );
        assert_eq!(handshake.name.as_deref(), Some("Double UCI"));
        uci.configure(Some(1800)).await.expect("configure");
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let search = uci.search(start, 9_999).await.expect("search");
        assert_eq!(search.best, "g1f3");
        assert_eq!(search.score, Some(Score::Cp(-40)));
        let seen = engine.await.expect("engine");
        for wanted in [
            "uci",
            "setoption name Threads value 1",
            "setoption name Hash value 16",
            "setoption name UCI_LimitStrength value true",
            "setoption name UCI_Elo value 1800",
            "isready",
            &format!("position fen {start}"),
            "go movetime 500",
        ] {
            assert!(
                seen.iter().any(|line| line == wanted),
                "{wanted} missing from {seen:?}"
            );
        }
    }

    #[tokio::test]
    async fn an_engine_without_strength_limit_offers_no_level() {
        let (client, server) = tokio::io::duplex(4096);
        let (client_read, client_write) = tokio::io::split(client);
        let (server_read, mut server_write) = tokio::io::split(server);
        tokio::spawn(async move {
            let mut reader = BufReader::new(server_read).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                for answer in double_answers("noelo", &line) {
                    let _ = server_write
                        .write_all(format!("{answer}\n").as_bytes())
                        .await;
                }
            }
        });
        let mut uci = Uci::new(BufReader::new(client_read), client_write);
        assert_eq!(uci.handshake().await.expect("handshake").range(), None);
    }

    #[tokio::test]
    async fn an_endless_line_and_a_closed_pipe_are_refused() {
        let (client, mut server) = tokio::io::duplex(1 << 16);
        let (client_read, client_write) = tokio::io::split(client);
        server
            .write_all(&vec![b'x'; LINE_MAX + 10])
            .await
            .expect("flood");
        let mut uci = Uci::new(BufReader::new(client_read), client_write);
        assert_eq!(uci.line().await, Err(UciError::LineTooLong));
        drop(server);
        let (client, server) = tokio::io::duplex(64);
        drop(server);
        let (client_read, client_write) = tokio::io::split(client);
        let mut closed = Uci::new(BufReader::new(client_read), client_write);
        assert_eq!(closed.line().await, Err(UciError::Closed));
    }

    #[test]
    fn scores_and_options_are_parsed_from_engine_lines() {
        assert_eq!(
            parse_score("info depth 12 seldepth 18 score cp 31 nodes 1"),
            Some(Score::Cp(31))
        );
        assert_eq!(
            parse_score("info depth 9 score mate -3 pv a1a2"),
            Some(Score::Mate(-3))
        );
        assert_eq!(parse_score("info string hello"), None);
        assert_eq!(
            spin_bounds("option name UCI_Elo type spin default 1320 min 1320 max 3190"),
            Some(EloRange {
                min: 1320,
                max: 3190
            })
        );
        assert_eq!(
            option_name("option name Skill Level type spin default 20"),
            Some("Skill Level")
        );
    }

    #[tokio::test]
    async fn a_real_process_answers_through_the_full_session() {
        let log = scratch("good");
        let engine = Stockfish::probe(double("good:e7e5:1320", Some(&log)))
            .await
            .expect("probe");
        assert_eq!(
            engine.range(),
            Some(EloRange {
                min: 1320,
                max: 3190
            })
        );
        assert!(engine
            .range()
            .is_some_and(|range| LEVELS.iter().all(|level| range.contains(*level))));
        let fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let search = engine
            .best_move(fen, Some(1500), 120)
            .await
            .expect("search");
        assert_eq!(search.best, "e7e5");
        assert_eq!(
            super::super::legal_uci(fen, &search.best).as_deref(),
            Some("e7e5")
        );
        let sent = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        for wanted in [
            "setoption name Threads value 1",
            "setoption name Hash value 16",
            "setoption name UCI_LimitStrength value true",
            "setoption name UCI_Elo value 1500",
            "go movetime 120",
            "quit",
        ] {
            assert!(
                sent.lines().any(|line| line == wanted),
                "{wanted} missing from {sent}"
            );
        }
    }

    #[tokio::test]
    async fn a_higher_engine_floor_disables_the_lowest_level() {
        let engine = Stockfish::probe(double("good:e7e5:1400", None))
            .await
            .expect("probe");
        let range = engine.range().expect("range");
        assert!(!range.contains(1350) && range.contains(1500));
        assert_eq!(
            engine
                .best_move(
                    &crate::activities::games::chess::board::Position::start().fen(),
                    Some(1350),
                    100
                )
                .await,
            Err(UciError::Busy)
        );
    }

    #[tokio::test]
    async fn an_illegal_bestmove_is_returned_for_the_authoritative_check_to_refuse() {
        let engine = Stockfish::probe(double("good:e2e5", None))
            .await
            .expect("probe");
        let start = crate::activities::games::chess::board::Position::start().fen();
        let search = engine
            .best_move(&start, Some(1350), 80)
            .await
            .expect("search");
        assert_eq!(super::super::legal_uci(&start, &search.best), None);
    }

    #[tokio::test]
    async fn a_silent_engine_times_out_and_leaves_no_process_behind() {
        let engine = Stockfish::probe(double("silent", None))
            .await
            .expect("probe");
        let started = std::time::Instant::now();
        let start = crate::activities::games::chess::board::Position::start().fen();
        assert_eq!(
            engine.best_move(&start, Some(2000), 50).await,
            Err(UciError::Timeout)
        );
        assert!(started.elapsed() < SEARCH_GRACE + Duration::from_secs(3));
        let pid = engine.last_pid();
        assert_ne!(pid, 0);
        if cfg!(target_os = "linux") {
            assert!(
                !Path::new(&format!("/proc/{pid}")).exists(),
                "process {pid} still listed"
            );
        }
    }

    #[test]
    fn analysis_lines_keep_their_rank_depth_score_and_bounded_pv() {
        assert_eq!(
            parse_info(
                "info depth 14 seldepth 20 multipv 2 score cp -35 nodes 9 pv e7e5 g1f3 b8c6"
            ),
            Some(PvLine {
                rank: 2,
                depth: 14,
                score: Score::Cp(-35),
                moves: vec!["e7e5".into(), "g1f3".into(), "b8c6".into()],
            })
        );
        assert_eq!(
            parse_info("info depth 9 score mate 2 pv h5f7").map(|line| (line.rank, line.score)),
            Some((1, Score::Mate(2)))
        );
        assert_eq!(
            parse_info("info depth 9 score cp 50 upperbound pv e2e4"),
            None
        );
        assert_eq!(parse_info("info depth 9 score cp 50 nodes 3"), None);
        assert_eq!(parse_info("info string pv e2e4 score cp 3"), None);
        let long = format!("info depth 30 score cp 1 pv {}", ["e2e4"; 20].join(" "));
        assert_eq!(
            parse_info(&long).map(|line| line.moves.len()),
            Some(PV_MOVES_MAX)
        );
        assert_eq!(
            parse_info("info depth 3 score cp 1 pv e2e4 ;rm -rf e7e5").map(|line| line.moves),
            Some(vec!["e2e4".to_string()])
        );
    }

    #[tokio::test]
    async fn an_analysis_asks_for_three_lines_at_full_strength_and_reads_them_in_rank_order() {
        let (client, server) = tokio::io::duplex(8192);
        let (client_read, client_write) = tokio::io::split(client);
        let (server_read, mut server_write) = tokio::io::split(server);
        let engine = tokio::spawn(async move {
            let mut reader = BufReader::new(server_read).lines();
            let mut seen = Vec::new();
            while let Ok(Some(line)) = reader.next_line().await {
                seen.push(line.clone());
                for answer in double_answers("review", &line) {
                    server_write
                        .write_all(format!("{answer}\n").as_bytes())
                        .await
                        .expect("write");
                }
                if line.starts_with("go") {
                    break;
                }
            }
            seen
        });
        let mut uci = Uci::new(BufReader::new(client_read), client_write);
        uci.handshake().await.expect("handshake");
        uci.configure_analysis(3).await.expect("configure");
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let lines = uci.analyse(start, 99, 120).await.expect("analysis");
        assert_eq!(
            lines
                .iter()
                .map(|line| (line.rank, line.score, line.moves[0].as_str()))
                .collect::<Vec<_>>(),
            vec![
                (1, Score::Cp(31), "e2e4"),
                (2, Score::Cp(25), "d2d4"),
                (3, Score::Mate(-4), "g2g4"),
            ]
        );
        assert_eq!(lines[0].moves.len(), 3);
        let seen = engine.await.expect("engine");
        for wanted in [
            "setoption name Threads value 1",
            "setoption name Hash value 16",
            "setoption name UCI_LimitStrength value false",
            "setoption name MultiPV value 3",
            "ucinewgame",
            &format!("position fen {start}"),
            &format!("go depth {ANALYSIS_DEPTH_MAX} movetime 120"),
        ] {
            assert!(
                seen.iter().any(|line| line == wanted),
                "{wanted} missing from {seen:?}"
            );
        }
        assert!(!seen.iter().any(|line| line.contains("UCI_Elo")));
    }

    #[tokio::test]
    async fn a_persistent_analyst_answers_position_after_position_then_quits() {
        let log = scratch("review");
        let engine = Stockfish::probe(double("review", Some(&log)))
            .await
            .expect("probe");
        let mut analyst = engine.analyst(3).await.expect("analyst");
        let start = crate::activities::games::chess::board::Position::start().fen();
        for _ in 0..3 {
            let lines = analyst.analyse(&start, 12, 40).await.expect("analysis");
            assert_eq!(lines.len(), 3);
        }
        analyst.close().await;
        let sent = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        assert_eq!(sent.lines().filter(|line| *line == "uci").count(), 2);
        assert_eq!(
            sent.lines()
                .filter(|line| *line == "go depth 12 movetime 40")
                .count(),
            3
        );
        assert!(sent.lines().any(|line| line == "quit"));
        let silent = Stockfish::probe(double("silent", None))
            .await
            .expect("probe");
        let mut stuck = silent.analyst(3).await.expect("analyst");
        assert_eq!(stuck.analyse(&start, 12, 20).await, Err(UciError::Timeout));
        stuck.close().await;
    }

    #[tokio::test]
    async fn a_mute_or_missing_binary_is_reported_unavailable() {
        assert_eq!(
            Stockfish::probe(double("mute", None)).await.err(),
            Some(UciError::Timeout)
        );
        let missing =
            EngineCommand::new(std::env::temp_dir().join("rcord-no-such-stockfish-binary"));
        assert_eq!(Stockfish::probe(missing).await.err(), Some(UciError::Spawn));
    }

    #[tokio::test]
    async fn a_real_stockfish_finds_a_legal_move_and_a_mate_in_one() {
        let Some(command) = Stockfish::locate() else {
            return;
        };
        let engine = Stockfish::probe(command).await.expect("stockfish answers");
        let start = crate::activities::games::chess::board::Position::start().fen();
        let opening = engine.best_move(&start, None, 200).await.expect("search");
        assert!(
            super::super::legal_uci(&start, &opening.best).is_some(),
            "{}",
            opening.best
        );
        let mate = "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1";
        let found = engine.best_move(mate, None, 300).await.expect("search");
        assert_eq!(found.best, "a1a8");
    }
}
