use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AudioIssue {
    Refused,
    Busy,
    Unsupported,
    Timeout,
    Inseparable,
    Failed,
}

const ACCESS_DENIED: u32 = 0x8007_0005;
const DEVICE_IN_USE: u32 = 0x8889_000A;
const EXCLUSIVE_MODE_NOT_ALLOWED: u32 = 0x8889_000E;
const NOT_IMPLEMENTED: u32 = 0x8000_4001;
const CLASS_NOT_REGISTERED: u32 = 0x8004_0154;
const ELEMENT_NOT_FOUND: u32 = 0x8007_0490;
const NOT_SUPPORTED: u32 = 0x8007_0032;

fn codes(detail: &str) -> Vec<u32> {
    let lowered = detail.to_ascii_lowercase();
    lowered
        .match_indices("0x")
        .filter_map(|(start, _)| {
            let digits = lowered.get(start + 2..start + 10)?;
            if digits.len() == 8 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                u32::from_str_radix(digits, 16).ok()
            } else {
                None
            }
        })
        .collect()
}

fn issue_of(code: u32) -> AudioIssue {
    match code {
        ACCESS_DENIED => AudioIssue::Refused,
        DEVICE_IN_USE | EXCLUSIVE_MODE_NOT_ALLOWED => AudioIssue::Busy,
        NOT_IMPLEMENTED | CLASS_NOT_REGISTERED | ELEMENT_NOT_FOUND | NOT_SUPPORTED => {
            AudioIssue::Unsupported
        }
        _ => AudioIssue::Failed,
    }
}

pub fn classify(detail: &str) -> AudioIssue {
    let from_codes = codes(detail).into_iter().map(issue_of).min();
    let timed_out = detail.to_ascii_lowercase().contains("timed out");
    match (from_codes, timed_out) {
        (Some(issue), _) if issue != AudioIssue::Failed => issue,
        (_, true) => AudioIssue::Timeout,
        (Some(issue), false) => issue,
        (None, false) => AudioIssue::Failed,
    }
}

pub fn player_of_the_call(engine: Option<u32>) -> Result<u32, AudioIssue> {
    engine.ok_or(AudioIssue::Inseparable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_error_codes_name_the_reason_audio_was_not_captured() {
        assert_eq!(
            classify("Access is denied. (0x80070005)"),
            AudioIssue::Refused
        );
        assert_eq!(
            classify("Accès refusé. (0x80070005); Le périphérique est utilisé (0x8889000A)"),
            AudioIssue::Refused
        );
        assert_eq!(
            classify("no process loopback format accepted; device in use (0x8889000a)"),
            AudioIssue::Busy
        );
        assert_eq!(classify("(0x8889000E)"), AudioIssue::Busy);
        assert_eq!(
            classify("Not implemented (0x80004001); unsupported mix format"),
            AudioIssue::Unsupported
        );
        assert_eq!(
            classify("Class not registered (0x80040154)"),
            AudioIssue::Unsupported
        );
        assert_eq!(
            classify("Element not found. (0x80070490)"),
            AudioIssue::Unsupported
        );
        assert_eq!(classify("(0x80070032)"), AudioIssue::Unsupported);
    }

    #[test]
    fn a_timeout_or_an_unknown_failure_is_still_reported() {
        assert_eq!(
            classify("process loopback activation timed out; unsupported mix format"),
            AudioIssue::Timeout
        );
        assert_eq!(
            classify("process loopback activation timed out; Unspecified error (0x80004005)"),
            AudioIssue::Timeout
        );
        assert_eq!(
            classify("Unspecified error (0x80004005)"),
            AudioIssue::Failed
        );
        assert_eq!(classify("COM initialisation failed"), AudioIssue::Failed);
        assert_eq!(classify("0x8007"), AudioIssue::Failed);
        assert_eq!(classify("0xZZZZZZZZ"), AudioIssue::Failed);
    }

    #[test]
    fn a_call_whose_player_is_unknown_cannot_be_left_out_of_the_sound() {
        assert_eq!(player_of_the_call(Some(77)), Ok(77));
        assert_eq!(player_of_the_call(None), Err(AudioIssue::Inseparable));
        assert_eq!(
            serde_json::to_string(&AudioIssue::Inseparable).expect("serialise"),
            "\"inseparable\""
        );
    }

    #[test]
    fn the_issue_is_sent_to_the_page_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&Some(AudioIssue::Unsupported)).expect("serialise"),
            "\"unsupported\""
        );
        assert_eq!(
            serde_json::to_string(&None::<AudioIssue>).expect("serialise"),
            "null"
        );
    }
}
