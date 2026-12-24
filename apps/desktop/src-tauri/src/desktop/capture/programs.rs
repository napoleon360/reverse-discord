use std::collections::HashMap;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub parent: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Programs(HashMap<u32, Program>);

fn entry_name(entry: &PROCESSENTRY32W) -> String {
    let length = entry
        .szExeFile
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..length])
}

impl Programs {
    pub fn now() -> Programs {
        let mut found = HashMap::new();
        let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return Programs(found);
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
        while more {
            found.insert(
                entry.th32ProcessID,
                Program {
                    parent: entry.th32ParentProcessID,
                    name: entry_name(&entry),
                },
            );
            more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
        }
        unsafe {
            let _ = CloseHandle(snapshot);
        }
        Programs(found)
    }

    #[cfg(test)]
    pub fn of(entries: &[(u32, u32, &str)]) -> Programs {
        Programs(
            entries
                .iter()
                .map(|(process, parent, name)| {
                    (
                        *process,
                        Program {
                            parent: *parent,
                            name: (*name).to_string(),
                        },
                    )
                })
                .collect(),
        )
    }

    pub fn ancestry(&self, process: u32) -> Vec<u32> {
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
}
