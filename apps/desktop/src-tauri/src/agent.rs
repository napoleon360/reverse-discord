pub const AGENT_MARKER: &str = "rcord-desktop";

pub fn desktop_user_agent(engine_version: &str, app_version: &str) -> Option<String> {
    let major = engine_version
        .trim()
        .split('.')
        .next()
        .filter(|major| !major.is_empty() && major.bytes().all(|byte| byte.is_ascii_digit()))?;
    let app = app_version.trim();
    if app.is_empty()
        || !app
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
    {
        return None;
    }
    Some(format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36 Edg/{major}.0.0.0 {AGENT_MARKER}/{app}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_agent_keeps_the_engine_tokens_and_adds_its_marker() {
        let agent = desktop_user_agent("131.0.2903.70", "1.0.0").expect("agent");
        assert_eq!(
            agent,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0 rcord-desktop/1.0.0"
        );
        assert!(agent.len() < 256, "the server keeps 256 characters");
        assert_eq!(
            rcord_proto::security::describe_device(Some(&agent)).as_deref(),
            Some("rcord Desktop · Windows")
        );
        assert_eq!(
            desktop_user_agent(" 132.0.2957.115 beta ", "1.0.0-rc1").as_deref(),
            Some("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/132.0.0.0 Safari/537.36 Edg/132.0.0.0 rcord-desktop/1.0.0-rc1")
        );
        assert_eq!(desktop_user_agent("", "1.0.0"), None);
        assert_eq!(desktop_user_agent("beta", "1.0.0"), None);
        assert_eq!(desktop_user_agent("131.0", "1.0 0"), None);
    }
}
