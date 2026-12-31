use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PREFIX: &str = "rcord-essai test ";
const HOME: &str = "https://chat.example.org";
const WORK: &str = "http://127.0.0.1:9444/rcord";

#[derive(Default)]
struct Shelf {
    entries: Mutex<BTreeMap<String, Vec<u8>>>,
    absent: AtomicBool,
    full: AtomicBool,
    cuts: AtomicBool,
    stuck: AtomicBool,
}

#[derive(Clone, Default)]
struct MemoryVault(Arc<Shelf>);

impl MemoryVault {
    fn names(&self) -> Vec<String> {
        self.0
            .entries
            .lock()
            .expect("shelf")
            .keys()
            .cloned()
            .collect()
    }

    fn put(&self, name: &str, secret: &[u8]) {
        self.0
            .entries
            .lock()
            .expect("shelf")
            .insert(name.to_owned(), secret.to_vec());
    }
}

impl SecureVaultBackend for MemoryVault {
    fn ready(&self) -> bool {
        !self.0.absent.load(Ordering::Relaxed)
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, VaultIssue> {
        if !self.ready() {
            return Err(VaultIssue::Unavailable);
        }
        Ok(self.0.entries.lock().expect("shelf").get(name).cloned())
    }

    fn write(&self, name: &str, _: &str, secret: &[u8]) -> Result<(), VaultIssue> {
        if !self.ready() {
            return Err(VaultIssue::Unavailable);
        }
        if self.0.full.load(Ordering::Relaxed) {
            return Err(VaultIssue::Refused);
        }
        let kept = if self.0.cuts.load(Ordering::Relaxed) {
            &secret[..secret.len() / 2]
        } else {
            secret
        };
        self.put(name, kept);
        Ok(())
    }

    fn erase(&self, name: &str) -> Result<(), VaultIssue> {
        if self.0.stuck.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.0.entries.lock().expect("shelf").remove(name);
        Ok(())
    }
}

fn vault() -> (Vault, MemoryVault) {
    let shelf = MemoryVault::default();
    (Vault::new(Box::new(shelf.clone()), PREFIX), shelf)
}

fn token(digit: char) -> String {
    digit.to_string().repeat(TOKEN_LEN)
}

#[test]
fn five_accounts_on_two_servers_each_keep_their_own_entry() {
    let (vault, shelf) = vault();
    let places = [
        (HOME, "1", 'a'),
        (HOME, "2", 'b'),
        (HOME, "3", 'c'),
        (WORK, "1", 'd'),
        (WORK, "18446744073709551615", 'e'),
    ];
    for (server, account, digit) in places {
        vault
            .adopt(server, account, &token(digit))
            .expect("adopted");
    }
    for (server, account, digit) in places {
        let kept = vault.read(server, account).expect("read").expect("kept");
        assert_eq!(kept.token, token(digit));
    }
    let names = shelf.names();
    assert_eq!(names.len(), places.len());
    for name in &names {
        assert!(name.starts_with(PREFIX));
        assert!(!name.contains('@'));
        assert!(places
            .iter()
            .all(|(_, _, digit)| !name.contains(&token(*digit))));
    }
    vault.erase(HOME, "1").expect("erased");
    assert_eq!(vault.read(HOME, "1"), Ok(None));
    assert!(vault.read(WORK, "1").expect("read").is_some());
    vault.erase(HOME, "1").expect("erased twice");
}

#[test]
fn a_moved_session_never_replaces_the_one_already_in_the_vault() {
    let (vault, _) = vault();
    let first = vault.adopt(HOME, "7", &token('a')).expect("adopted");
    let again = vault.adopt(HOME, "7", &token('a')).expect("adopted twice");
    let other = vault.adopt(HOME, "7", &token('b')).expect("kept as it was");
    assert_eq!(first, again);
    assert_eq!(first, other);
    assert_eq!(vault.read(HOME, "7"), Ok(Some(first)));
}

#[test]
fn a_renewed_session_always_ranks_after_the_copies_known_before_it() {
    let (vault, _) = vault();
    let first = vault.adopt(HOME, "7", &token('a')).expect("adopted");
    assert_eq!(first.turn, 0);
    let second = vault.store(HOME, "7", &token('b'), 5).expect("stored");
    assert_eq!(second.turn, 5);
    let third = vault.store(HOME, "7", &token('c'), 9).expect("stored");
    assert_eq!(third.turn, 9);
    assert_eq!(vault.store(HOME, "7", &token('c'), 9), Ok(third.clone()));
    assert_eq!(vault.read(HOME, "7"), Ok(Some(third)));
}

#[test]
fn a_write_that_ends_late_never_covers_a_newer_session() {
    let (vault, _) = vault();
    let newest = vault.store(HOME, "7", &token('c'), 9).expect("stored");
    for (digit, turn) in [('b', 5), ('b', 9), ('d', 1)] {
        assert_eq!(
            vault.store(HOME, "7", &token(digit), turn),
            Err(VaultIssue::Stale)
        );
    }
    assert_eq!(
        vault.store(HOME, "7", &token('d'), 0),
        Err(VaultIssue::Invalid)
    );
    assert_eq!(vault.read(HOME, "7"), Ok(Some(newest)));
}

#[test]
fn an_unreadable_entry_is_no_session_and_may_be_written_over() {
    let (vault, shelf) = vault();
    let name = entry_name(PREFIX, HOME, "7").expect("name");
    for damaged in [
        &b""[..],
        b"{",
        b"{\"turn\":1,\"token\":\"court\"}",
        &[0xff, 0xfe, 0x00],
    ] {
        shelf.put(&name, damaged);
        assert_eq!(vault.read(HOME, "7"), Ok(None));
    }
    let kept = vault.adopt(HOME, "7", &token('a')).expect("adopted");
    assert_eq!(kept.token, token('a'));
}

#[test]
fn a_write_that_is_refused_cut_or_impossible_is_reported() {
    let (vault, shelf) = vault();
    let kept = vault.adopt(HOME, "7", &token('a')).expect("adopted");
    shelf.0.full.store(true, Ordering::Relaxed);
    assert_eq!(
        vault.store(HOME, "7", &token('b'), 5),
        Err(VaultIssue::Refused)
    );
    assert_eq!(vault.read(HOME, "7"), Ok(Some(kept)));
    shelf.0.full.store(false, Ordering::Relaxed);
    shelf.0.cuts.store(true, Ordering::Relaxed);
    assert_eq!(
        vault.store(HOME, "7", &token('b'), 5),
        Err(VaultIssue::Altered)
    );
    assert_eq!(
        vault.adopt(HOME, "8", &token('b')),
        Err(VaultIssue::Altered)
    );
    shelf.0.absent.store(true, Ordering::Relaxed);
    assert!(!vault.ready());
    assert_eq!(vault.read(HOME, "7"), Err(VaultIssue::Unavailable));
    assert_eq!(
        vault.adopt(HOME, "7", &token('b')),
        Err(VaultIssue::Unavailable)
    );
}

#[test]
fn an_entry_that_stays_after_its_removal_is_reported() {
    let (vault, shelf) = vault();
    vault.adopt(HOME, "7", &token('a')).expect("adopted");
    shelf.0.stuck.store(true, Ordering::Relaxed);
    assert_eq!(vault.erase(HOME, "7"), Err(VaultIssue::Altered));
}

#[test]
fn a_name_outside_the_sessions_of_rcord_is_refused_everywhere() {
    let (vault, shelf) = vault();
    let long = format!("https://{}.org", "a".repeat(300));
    let servers = [
        "",
        "https://",
        "chat.example.org",
        "ftp://chat.example.org",
        "TERMSRV/bureau",
        "https://chat.example.org compte 1",
        "https://chat.example.org\\autre",
        "https://chat.example.org/../autre",
        "https://chat.example.org//autre",
        "https://chat.example.org/",
        "https://Chat.example.org",
        "https://alice@chat.example.org",
        "https://chat.example.org?x=1",
        "https://chat.example.org#x",
        "https://chat.example.org/*",
        "https://chat.example.org\0",
        "https://chat.example.org\n",
        long.as_str(),
    ];
    let accounts = [
        "",
        "abc",
        "1 compte 2",
        "../1",
        "1\\2",
        "1\0",
        "-1",
        "184467440737095516150",
    ];
    for (server, account) in servers
        .into_iter()
        .map(|server| (server, "1"))
        .chain(accounts.into_iter().map(|account| (HOME, account)))
    {
        assert_eq!(
            vault.read(server, account),
            Err(VaultIssue::Invalid),
            "{server} {account}"
        );
        assert_eq!(
            vault.adopt(server, account, &token('a')),
            Err(VaultIssue::Invalid)
        );
        assert_eq!(
            vault.store(server, account, &token('a'), 5),
            Err(VaultIssue::Invalid)
        );
        assert_eq!(vault.erase(server, account), Err(VaultIssue::Invalid));
    }
    for refused in ["", "court", &"A".repeat(TOKEN_LEN), &"a".repeat(3000)] {
        assert_eq!(vault.adopt(HOME, "1", refused), Err(VaultIssue::Invalid));
        assert_eq!(vault.store(HOME, "1", refused, 5), Err(VaultIssue::Invalid));
    }
    assert!(shelf.names().is_empty());
}

#[test]
fn the_largest_entry_stays_under_the_limit_of_windows() {
    let secret = serde_json::to_vec(&Kept {
        turn: u64::MAX,
        token: token('f'),
    })
    .expect("json");
    assert!(secret.len() < SECRET_MAX / 10);
}
