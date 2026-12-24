use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{FILETIME, STATUS_INFO_LENGTH_MISMATCH};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

const FIRST_WORDS: usize = 1 << 16;
const ATTEMPTS: usize = 6;
const BORN_AT: usize = 24;
const WINDOW_HOST: &str = "applicationframehost.exe";
const ENGINE_CLASSES: [&str; 3] = ["chrome_", "mozilla", "cef"];
const WEB_PROGRAMS: [&str; 29] = [
    "rcord.exe",
    "rcord-desktop.exe",
    "msedgewebview2.exe",
    "msedge.exe",
    "chrome.exe",
    "chromium.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "browser.exe",
    "thorium.exe",
    "iridium.exe",
    "whale.exe",
    "duckduckgo.exe",
    "firefox.exe",
    "librewolf.exe",
    "waterfox.exe",
    "floorp.exe",
    "zen.exe",
    "mullvadbrowser.exe",
    "palemoon.exe",
    "seamonkey.exe",
    "basilisk.exe",
    "wwahost.exe",
    "qtwebengineprocess.exe",
    "cefsharp.browsersubprocess.exe",
    "steamwebhelper.exe",
    "epicwebhelper.exe",
];

const SCREEN_PROGRAMS: [&str; 20] = [
    "obs64.exe",
    "obs32.exe",
    "xsplit.core.exe",
    "mstsc.exe",
    "msrdc.exe",
    "msra.exe",
    "quickassist.exe",
    "teamviewer.exe",
    "anydesk.exe",
    "rustdesk.exe",
    "parsecd.exe",
    "moonlight.exe",
    "vncviewer.exe",
    "tvnviewer.exe",
    "magnify.exe",
    "vmware.exe",
    "vmplayer.exe",
    "vmconnect.exe",
    "virtualboxvm.exe",
    "zoom.exe",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub parent: u32,
    pub born: i64,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Programs(HashMap<u32, Program>);

fn shows_web_pages(name: &str) -> bool {
    WEB_PROGRAMS.contains(&name)
}

pub fn plain_class(class_name: &str) -> bool {
    let lowered = class_name.to_lowercase();
    !lowered.is_empty()
        && !ENGINE_CLASSES
            .iter()
            .any(|engine| lowered.starts_with(engine))
}

fn snapshot() -> Option<Vec<u64>> {
    let mut words = vec![0u64; FIRST_WORDS];
    for _ in 0..ATTEMPTS {
        let room = words.len() * size_of::<u64>();
        let mut needed = 0u32;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                words.as_mut_ptr().cast::<c_void>(),
                u32::try_from(room).ok()?,
                &mut needed,
            )
        };
        if status.is_ok() {
            return Some(words);
        }
        if status != STATUS_INFO_LENGTH_MISMATCH {
            return None;
        }
        words.resize(room.max(needed as usize) * 2 / size_of::<u64>(), 0);
    }
    None
}

fn read_name(entry: &SYSTEM_PROCESS_INFORMATION, held: std::ops::Range<usize>) -> Option<String> {
    let start = entry.ImageName.Buffer.0 as usize;
    let units = usize::from(entry.ImageName.Length) / size_of::<u16>();
    if start == 0 {
        return Some(String::new());
    }
    let end = start.checked_add(units * size_of::<u16>())?;
    if !start.is_multiple_of(size_of::<u16>()) || start < held.start || end > held.end {
        return None;
    }
    let text = unsafe { std::slice::from_raw_parts(entry.ImageName.Buffer.0, units) };
    Some(String::from_utf16_lossy(text).to_lowercase())
}

pub fn read_programs(words: &[u64]) -> Option<HashMap<u32, Program>> {
    let base = words.as_ptr() as usize;
    let held = base..base + std::mem::size_of_val(words);
    let mut found = HashMap::new();
    let mut at = base;
    loop {
        if !at.is_multiple_of(size_of::<u64>())
            || at + size_of::<SYSTEM_PROCESS_INFORMATION>() > held.end
        {
            return None;
        }
        let entry = unsafe { &*(at as *const SYSTEM_PROCESS_INFORMATION) };
        let born = entry.Reserved1[BORN_AT..].first_chunk::<8>()?;
        found.insert(
            u32::try_from(entry.UniqueProcessId.0 as usize).ok()?,
            Program {
                parent: u32::try_from(entry.Reserved2 as usize).ok()?,
                born: i64::from_ne_bytes(*born),
                name: read_name(entry, held.clone())?,
            },
        );
        if entry.NextEntryOffset == 0 {
            return Some(found);
        }
        at += entry.NextEntryOffset as usize;
    }
}

fn own_birth() -> Option<i64> {
    let mut born = FILETIME::default();
    let mut rest = [FILETIME::default(); 3];
    let [ended, kernel, user] = &mut rest;
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, ended, kernel, user) }.ok()?;
    Some((i64::from(born.dwHighDateTime) << 32) | i64::from(born.dwLowDateTime))
}

impl Programs {
    pub fn now() -> Programs {
        let own = unsafe { GetCurrentProcessId() };
        let found = snapshot()
            .and_then(|words| read_programs(&words))
            .unwrap_or_default();
        let readable = found
            .get(&own)
            .is_some_and(|program| Some(program.born) == own_birth());
        Programs(if readable { found } else { HashMap::new() })
    }

    #[cfg(test)]
    pub fn of(entries: &[(u32, u32, i64, &str)]) -> Programs {
        Programs(
            entries
                .iter()
                .map(|(process, parent, born, name)| {
                    (
                        *process,
                        Program {
                            parent: *parent,
                            born: *born,
                            name: (*name).to_string(),
                        },
                    )
                })
                .collect(),
        )
    }

    fn ancestry(&self, process: u32) -> Vec<u32> {
        let mut chain = vec![process];
        let mut current = process;
        while let Some(program) = self.0.get(&current) {
            if program.parent == 0 || chain.contains(&program.parent) {
                break;
            }
            current = program.parent;
            chain.push(current);
        }
        chain
    }

    pub fn descends(&self, process: u32, ancestor: u32) -> bool {
        self.ancestry(process).contains(&ancestor)
    }

    pub fn unrelated(&self, process: u32, own: u32) -> bool {
        self.0.contains_key(&process)
            && self.0.contains_key(&own)
            && !self.descends(process, own)
            && !self.descends(own, process)
    }

    fn sure_lineage(&self, process: u32) -> bool {
        let mut child: Option<&Program> = None;
        for ancestor in self.ancestry(process) {
            let Some(program) = self.0.get(&ancestor) else {
                return child.is_some();
            };
            if program.born <= 0 || child.is_some_and(|child| child.born < program.born) {
                return false;
            }
            child = Some(program);
        }
        child.is_some_and(|oldest| oldest.parent == 0)
    }

    pub fn apart(&self, process: u32, own: u32) -> bool {
        let Some(program) = self.0.get(&process) else {
            return false;
        };
        self.unrelated(process, own)
            && !program.name.is_empty()
            && program.name != WINDOW_HOST
            && !SCREEN_PROGRAMS.contains(&program.name.as_str())
            && self.sure_lineage(process)
            && !self.0.iter().any(|(other, facts)| {
                shows_web_pages(&facts.name) && self.descends(*other, process)
            })
    }
}
