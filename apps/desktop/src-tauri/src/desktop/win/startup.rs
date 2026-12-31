use crate::desktop::AUTOSTART_FLAG;
use windows_registry::{Type, CURRENT_USER};

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const ALLOWED: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn quoted(program: &str) -> String {
    format!("\"{program}\" {AUTOSTART_FLAG}")
}

fn needs_quotes(stored: &str, program: &str) -> bool {
    stored.trim_end() == format!("{program} {AUTOSTART_FLAG}")
}

fn program() -> Result<String, String> {
    std::env::current_exe()
        .map(|path| path.display().to_string())
        .map_err(|error| error.to_string())
}

fn write(name: &str, program: &str) -> windows_registry::Result<()> {
    CURRENT_USER
        .create(RUN)?
        .set_string(name, quoted(program))?;
    match CURRENT_USER.options().write().open(APPROVED) {
        Ok(approved) => approved.set_bytes(name, Type::Bytes, &ALLOWED),
        Err(_) => Ok(()),
    }
}

pub fn enable(name: &str) -> Result<(), String> {
    write(name, &program()?).map_err(|error| error.to_string())
}

pub fn repair(name: &str) {
    let Ok(program) = program() else {
        return;
    };
    let stored = CURRENT_USER
        .open(RUN)
        .and_then(|run| run.get_string(name))
        .unwrap_or_default();
    if !needs_quotes(&stored, &program) {
        return;
    }
    let repaired = CURRENT_USER
        .create(RUN)
        .and_then(|run| run.set_string(name, quoted(&program)));
    if let Err(error) = repaired {
        tracing::warn!(%error, "the startup entry could not be quoted");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_command_is_quoted_and_only_an_entry_of_this_program_is_repaired() {
        let program = r"C:\Mes programmes\rcord.exe";
        let command = quoted(program);
        assert_eq!(command, "\"C:\\Mes programmes\\rcord.exe\" --autostart");
        assert!(needs_quotes(
            r"C:\Mes programmes\rcord.exe --autostart",
            program
        ));
        for kept in [
            command.as_str(),
            "",
            r"C:\Autre\rcord.exe --autostart",
            r"C:\Mes programmes\rcord.exe --autostart --autre",
        ] {
            assert!(!needs_quotes(kept, program), "{kept}");
        }
    }
}
