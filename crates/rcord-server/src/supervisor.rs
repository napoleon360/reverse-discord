use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{info, warn};

pub const NEX_DIR_VAR: &str = "RCORD_NEX_DIR";
pub const PYTHON_VAR: &str = "NEX_PYTHON";
pub const SUPERVISED_VAR: &str = "NEX_SUPERVISED";
pub const MIN_DELAY: Duration = Duration::from_secs(1);
pub const MAX_DELAY: Duration = Duration::from_secs(300);
pub const STABLE_RUN: Duration = Duration::from_secs(600);
const STOP_GRACE: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const PACKAGE: &str = "nex_rcord";
const PASSED_VARS: [&str; 16] = [
    "PATH",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "USERPROFILE",
    "LOCALAPPDATA",
    "APPDATA",
    "LANG",
    "LC_ALL",
    "TZ",
    "PYTHONUTF8",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub python: PathBuf,
    pub nex_dir: PathBuf,
    pub url: String,
    pub data_dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    Nex,
    Python,
}

impl Missing {
    pub const fn explain(&self) -> &'static str {
        match self {
            Self::Nex => "bots/nex-rcord was not found (set RCORD_NEX_DIR): the server runs without its official bot",
            Self::Python => "no Python 3.11 or later was found (create bots/nex-rcord/.venv or set NEX_PYTHON): the server runs without its official bot",
        }
    }
}

pub fn local_url(bind: SocketAddr) -> String {
    let address = match bind {
        SocketAddr::V4(v4) if v4.ip().is_unspecified() => {
            SocketAddr::from(([127, 0, 0, 1], v4.port()))
        }
        SocketAddr::V6(v6) if v6.ip().is_unspecified() => {
            SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, v6.port()))
        }
        other => other,
    };
    format!("http://{address}")
}

fn holds_nex(folder: &Path) -> bool {
    folder.join(PACKAGE).join("__main__.py").is_file()
}

pub fn nex_dir(configured: Option<PathBuf>, cwd: &Path, exe: Option<&Path>) -> Option<PathBuf> {
    if let Some(folder) = configured {
        return holds_nex(&folder).then_some(folder);
    }
    let relative = Path::new("bots").join("nex-rcord");
    std::iter::once(cwd)
        .chain(exe.into_iter().flat_map(Path::ancestors))
        .map(|base| base.join(&relative))
        .find(|candidate| holds_nex(candidate))
}

pub fn sdk_path(nex_dir: &Path) -> Option<PathBuf> {
    let sdk = nex_dir.parent()?.parent()?.join("sdk").join("python");
    sdk.join("rcord_bot")
        .join("__init__.py")
        .is_file()
        .then_some(sdk)
}

fn venv_python(nex_dir: &Path) -> [PathBuf; 2] {
    let venv = nex_dir.join(".venv");
    [
        venv.join("Scripts").join("python.exe"),
        venv.join("bin").join("python"),
    ]
}

pub fn python_version(output: &str) -> Option<(u32, u32)> {
    let text = output.trim().strip_prefix("Python ")?;
    let mut parts = text.split('.');
    let major = parts.next()?.trim().parse().ok()?;
    let minor = parts
        .next()?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()?;
    Some((major, minor))
}

async fn recent_enough(python: &Path) -> bool {
    let probe = Command::new(python)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let Ok(Ok(output)) = tokio::time::timeout(PROBE_TIMEOUT, probe).await else {
        return false;
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    python_version(&text).is_some_and(|version| version >= (3, 11))
}

pub fn python_candidates(nex_dir: &Path, configured: Option<PathBuf>) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = configured.into_iter().collect();
    candidates.extend(
        venv_python(nex_dir)
            .into_iter()
            .filter(|path| path.is_file()),
    );
    candidates.extend(["python3", "python"].map(PathBuf::from));
    candidates
}

pub async fn find_python(nex_dir: &Path, configured: Option<PathBuf>) -> Option<PathBuf> {
    let candidates = python_candidates(nex_dir, configured);
    for candidate in candidates {
        if recent_enough(&candidate).await {
            return Some(candidate);
        }
    }
    None
}

pub async fn locate(bind: SocketAddr, data_dir: &Path) -> Result<Plan, Missing> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let exe = std::env::current_exe().ok();
    let configured = std::env::var_os(NEX_DIR_VAR).map(PathBuf::from);
    let folder = nex_dir(configured, &cwd, exe.as_deref()).ok_or(Missing::Nex)?;
    let python = find_python(&folder, std::env::var_os(PYTHON_VAR).map(PathBuf::from))
        .await
        .ok_or(Missing::Python)?;
    Ok(Plan {
        python,
        nex_dir: folder,
        url: local_url(bind),
        data_dir: data_dir.to_path_buf(),
    })
}

pub fn next_delay(current: Duration, ran_for: Duration) -> (Duration, Duration) {
    let wait = if ran_for >= STABLE_RUN {
        MIN_DELAY
    } else {
        current
    };
    (wait, wait.saturating_mul(2).min(MAX_DELAY))
}

fn passed_environment() -> Vec<(OsString, OsString)> {
    std::env::vars_os()
        .filter(|(name, _)| {
            let text = name.to_string_lossy().to_ascii_uppercase();
            PASSED_VARS.contains(&text.as_str())
                || (text.starts_with("NEX_") && text != "NEX_TOKEN")
        })
        .collect()
}

fn spawn(plan: &Plan, token: &str) -> std::io::Result<Child> {
    let mut command = Command::new(&plan.python);
    command
        .arg("-m")
        .arg(PACKAGE)
        .current_dir(&plan.nex_dir)
        .env_clear()
        .envs(passed_environment())
        .env("RCORD_URL", &plan.url)
        .env("RCORD_BOT_TOKEN", token)
        .env(SUPERVISED_VAR, "1")
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .kill_on_drop(true);
    if let Some(sdk) = sdk_path(&plan.nex_dir) {
        command.env("PYTHONPATH", sdk);
    }
    command.spawn()
}

async fn stop_child(mut child: Child, pipe: Option<ChildStdin>) {
    drop(pipe);
    match tokio::time::timeout(STOP_GRACE, child.wait()).await {
        Ok(Ok(status)) => info!(%status, "official bot stopped"),
        _ => {
            let _ = child.kill().await;
            warn!("official bot did not stop in time and was killed");
        }
    }
}

async fn supervise(
    mut child: Child,
    stop: &mut watch::Receiver<bool>,
) -> Option<std::io::Result<std::process::ExitStatus>> {
    let pipe = child.stdin.take();
    let exited = tokio::select! {
        status = child.wait() => Some(status),
        _ = stop.wait_for(|stopped| *stopped) => None,
    };
    if exited.is_none() {
        stop_child(child, pipe).await;
        return None;
    }
    drop(pipe);
    exited
}

async fn pause(delay: Duration, stop: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        () = tokio::time::sleep(delay) => false,
        _ = stop.wait_for(|stopped| *stopped) => true,
    }
}

async fn run(plan: Plan, mut stop: watch::Receiver<bool>) {
    let mut delay = MIN_DELAY;
    loop {
        if *stop.borrow() {
            return;
        }
        let Some(token) = crate::official_bot::read_token(&plan.data_dir) else {
            warn!("the official bot token file is missing: run rcord-cli admin official-bot rotate-token");
            if pause(MAX_DELAY, &mut stop).await {
                return;
            }
            continue;
        };
        let started = Instant::now();
        let child = match spawn(&plan, &token) {
            Ok(child) => child,
            Err(error) => {
                warn!(%error, "the official bot could not be started");
                let (wait, next) = next_delay(delay, Duration::ZERO);
                delay = next;
                if pause(wait, &mut stop).await {
                    return;
                }
                continue;
            }
        };
        info!(pid = child.id().unwrap_or_default(), "official bot started");
        let Some(status) = supervise(child, &mut stop).await else {
            return;
        };
        match status {
            Ok(status) => warn!(%status, "official bot exited"),
            Err(error) => warn!(%error, "official bot could not be awaited"),
        }
        let (wait, next) = next_delay(delay, started.elapsed());
        delay = next;
        if pause(wait, &mut stop).await {
            return;
        }
    }
}

pub struct Supervisor {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Supervisor {
    pub fn start(plan: Plan) -> Self {
        let (stop, receiver) = watch::channel(false);
        let task = tokio::spawn(run(plan, receiver));
        Self { stop, task }
    }

    pub async fn stop(self) {
        let _ = self.stop.send(true);
        let _ = tokio::time::timeout(STOP_GRACE + PROBE_TIMEOUT, self.task).await;
    }
}

pub async fn launch(bind: SocketAddr, data_dir: &Path) -> Option<Supervisor> {
    match locate(bind, data_dir).await {
        Ok(plan) => {
            info!(python = %plan.python.display(), folder = %plan.nex_dir.display(), "starting the official bot");
            Some(Supervisor::start(plan))
        }
        Err(missing) => {
            warn!("{}", missing.explain());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_double_up_to_five_minutes_and_reset_after_a_stable_run() {
        let mut delay = MIN_DELAY;
        let mut waits = Vec::new();
        for _ in 0..12 {
            let (wait, next) = next_delay(delay, Duration::from_secs(3));
            waits.push(wait.as_secs());
            delay = next;
        }
        assert_eq!(waits[..10], [1, 2, 4, 8, 16, 32, 64, 128, 256, 300]);
        assert_eq!(waits[11], 300);
        let (wait, next) = next_delay(MAX_DELAY, STABLE_RUN);
        assert_eq!((wait, next), (MIN_DELAY, MIN_DELAY * 2));
    }

    #[test]
    fn python_versions_are_read_from_the_banner() {
        assert_eq!(python_version("Python 3.11.9\n"), Some((3, 11)));
        assert_eq!(python_version("Python 3.12.0rc1"), Some((3, 12)));
        assert_eq!(python_version("Python 3.9.18"), Some((3, 9)));
        assert!(python_version("Python 3.9.18").is_some_and(|version| version < (3, 11)));
        assert_eq!(python_version("bash: python: command not found"), None);
    }

    #[test]
    fn the_child_reaches_the_server_on_the_loopback() {
        assert_eq!(
            local_url(SocketAddr::from(([0, 0, 0, 0], 8080))),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            local_url(SocketAddr::from(([127, 0, 0, 1], 9000))),
            "http://127.0.0.1:9000"
        );
        assert_eq!(
            local_url(SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 8080))),
            "http://[::1]:8080"
        );
    }

    #[test]
    fn a_missing_nex_folder_is_reported_not_fatal() {
        let empty = std::env::temp_dir().join(format!("rcord-no-nex-{}", std::process::id()));
        assert_eq!(nex_dir(Some(empty.clone()), &empty, None), None);
        assert!(Missing::Nex.explain().contains("RCORD_NEX_DIR"));
        assert!(Missing::Python.explain().contains("NEX_PYTHON"));
    }

    #[test]
    fn the_repository_sdk_is_found_next_to_nex() {
        let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let nex = checkout.join("bots").join("nex-rcord");
        let sdk = sdk_path(&nex).expect("the checkout holds sdk/python");
        assert!(sdk.join("rcord_bot").join("client.py").is_file());
        let empty = std::env::temp_dir().join(format!("rcord-no-sdk-{}", std::process::id()));
        assert_eq!(sdk_path(&empty.join("bots").join("nex-rcord")), None);
    }

    #[test]
    fn an_explicit_python_comes_before_the_virtual_environment() {
        let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let nex = checkout.join("bots").join("nex-rcord");
        let chosen = PathBuf::from("/opt/python3.12/bin/python3");
        let candidates = python_candidates(&nex, Some(chosen.clone()));
        assert_eq!(candidates.first(), Some(&chosen));
        assert_eq!(
            candidates[candidates.len() - 2..],
            [PathBuf::from("python3"), PathBuf::from("python")]
        );
        assert_eq!(
            python_candidates(&nex, None).last(),
            Some(&PathBuf::from("python"))
        );
    }

    #[tokio::test]
    async fn the_supervised_child_keeps_its_input_open_until_the_server_stops() {
        let child = Command::new("sort")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("sort reads its input until the end");
        let (stop, mut receiver) = watch::channel(false);
        let watched = tokio::spawn(async move { supervise(child, &mut receiver).await });
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        assert!(
            !watched.is_finished(),
            "the child saw the end of its input while the server was still running"
        );
        let _ = stop.send(true);
        let outcome = tokio::time::timeout(STOP_GRACE + Duration::from_secs(5), watched)
            .await
            .expect("the child stops once its input closes")
            .expect("supervision task");
        assert!(outcome.is_none());
    }

    #[test]
    fn server_secrets_never_reach_the_bot() {
        let passed: Vec<String> = passed_environment()
            .into_iter()
            .map(|(name, _)| name.to_string_lossy().to_ascii_uppercase())
            .collect();
        for secret in [
            "RCORD_TOTP_SECRET",
            "RCORD_VOICE_TOKEN_SECRET",
            "RCORD_ATTACHMENT_URL_SECRET",
            "NEX_TOKEN",
        ] {
            assert!(!passed.contains(&secret.to_string()), "{secret}");
        }
    }
}
