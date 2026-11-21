pub const INVITE_EVENT: &str = "rcord:invite";
const SCHEME_PREFIX: &str = "rcord://";
const INVITE_HOST: &str = "invite";
const CODE_MAX_CHARS: usize = 64;

fn well_formed_code(code: &str) -> bool {
    (1..=CODE_MAX_CHARS).contains(&code.len())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn invite_code(argument: &str) -> Option<String> {
    let link = argument.trim();
    let scheme = link.get(..SCHEME_PREFIX.len())?;
    if !scheme.eq_ignore_ascii_case(SCHEME_PREFIX) {
        return None;
    }
    let target = link[SCHEME_PREFIX.len()..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    let (host, path) = target.split_once('/')?;
    if !host.eq_ignore_ascii_case(INVITE_HOST) {
        return None;
    }
    let code = path.strip_suffix('/').unwrap_or(path);
    well_formed_code(code).then(|| code.to_string())
}

pub fn invite_from_arguments<I, S>(arguments: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    arguments
        .into_iter()
        .find_map(|argument| invite_code(argument.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_links_yield_their_code_and_nothing_else_does() {
        assert_eq!(
            invite_code("rcord://invite/0123456789abcdef").as_deref(),
            Some("0123456789abcdef")
        );
        assert_eq!(
            invite_code("  RCORD://Invite/AbC_12-3/  ").as_deref(),
            Some("AbC_12-3")
        );
        assert_eq!(
            invite_code("rcord://invite/abc?source=mail#top").as_deref(),
            Some("abc")
        );
        for refused in [
            "",
            "rcord://",
            "rcord://invite",
            "rcord://invite/",
            "rcord://invite//",
            "rcord://invite/a/b",
            "rcord://invite/a b",
            "rcord://invite/a%20b",
            "rcord://invite/été",
            "rcord://invite/\"--flag",
            "rcord://settings/abc",
            "rcord:/invite/abc",
            "rcord:invite/abc",
            "https://pi.example/invite/abc",
            "--autostart",
            "é",
        ] {
            assert_eq!(invite_code(refused), None, "{refused}");
        }
        let oversized = format!("rcord://invite/{}", "a".repeat(CODE_MAX_CHARS + 1));
        assert_eq!(invite_code(&oversized), None);
        let longest = format!("rcord://invite/{}", "a".repeat(CODE_MAX_CHARS));
        assert_eq!(
            invite_code(&longest).map(|code| code.len()),
            Some(CODE_MAX_CHARS)
        );
    }

    #[test]
    fn the_first_invitation_among_the_launch_arguments_wins() {
        let launched = [
            "C:\\Users\\moi\\AppData\\Local\\rcord\\rcord.exe",
            "--autostart",
            "rcord://invite/premier",
            "rcord://invite/second",
        ];
        assert_eq!(invite_from_arguments(launched).as_deref(), Some("premier"));
        assert_eq!(invite_from_arguments(["rcord.exe", "--autostart"]), None);
        assert_eq!(invite_from_arguments(Vec::<String>::new()), None);
        assert_eq!(
            invite_from_arguments(vec![String::from("rcord://invite/abc")]).as_deref(),
            Some("abc")
        );
        assert_eq!(INVITE_EVENT, "rcord:invite");
    }
}
