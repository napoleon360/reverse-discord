use unicode_normalization::UnicodeNormalization;

pub fn is_format_character(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

fn push_folded(target: &mut String, c: char) {
    match c {
        '\u{00DF}' | '\u{1E9E}' => target.push_str("ss"),
        '\u{03C2}' => target.push('\u{03C3}'),
        other => target.extend(other.to_lowercase()),
    }
}

pub fn folded_case(raw: &str) -> String {
    let composed: String = raw.nfkc().collect();
    let mut folded = String::with_capacity(composed.len());
    for c in composed.chars() {
        push_folded(&mut folded, c);
    }
    folded.nfkc().collect()
}

pub fn canonical_username(raw: &str) -> String {
    folded_case(raw.trim())
}

pub fn screened_text(raw: &str) -> String {
    let visible: String = raw
        .chars()
        .filter(|c| !is_format_character(*c) && (c.is_whitespace() || !c.is_control()))
        .collect();
    folded_case(&visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twins_that_only_differ_by_unicode_case_or_compatibility_share_one_canonical_form() {
        assert_eq!(canonical_username("kevin"), "kevin");
        assert_eq!(canonical_username("\u{212A}evin"), "kevin");
        assert_eq!(canonical_username("KEVIN"), "kevin");
        assert_eq!(canonical_username("\u{FF4B}evin"), "kevin");
        assert_eq!(
            canonical_username("\u{00C9}mile"),
            canonical_username("\u{00E9}mile")
        );
        assert_eq!(
            canonical_username("E\u{0301}mile"),
            canonical_username("\u{00C9}mile")
        );
        assert_eq!(canonical_username("Stra\u{00DF}e"), "strasse");
        assert_eq!(
            canonical_username("\u{212B}sa"),
            canonical_username("\u{00E5}sa")
        );
        assert_ne!(
            canonical_username("alice"),
            canonical_username("\u{0430}lice")
        );
    }

    #[test]
    fn screened_text_drops_invisible_format_characters_and_compatibility_forms() {
        assert_eq!(screened_text("arn\u{200B}aque"), "arnaque");
        assert_eq!(
            screened_text("\u{FF41}\u{FF52}\u{FF4E}\u{FF41}\u{FF51}\u{FF55}\u{FF45}"),
            "arnaque"
        );
        assert_eq!(screened_text("ARN\u{00AD}AQUE"), "arnaque");
        assert_eq!(screened_text("a\u{FE0F}b\u{E0041}c"), "abc");
        assert_eq!(
            screened_text("arn\u{2065}a\u{FFF0}q\u{1BCA0}u\u{E0080}e\u{E0FFF}"),
            "arnaque"
        );
        assert_eq!(screened_text("a\u{0}r\u{1D}n\u{7F}a\u{9F}que"), "arnaque");
        assert_eq!(screened_text("a\tb\r\nc\u{85}d"), "a\tb\r\nc\u{85}d");
        assert_eq!(screened_text("Bonjour à tous"), "bonjour à tous");
    }

    #[test]
    fn folding_is_stable_once_applied() {
        for sample in [
            "\u{212A}evin",
            "Stra\u{00DF}e",
            "\u{FB01}n",
            "\u{03A3}\u{03A3}",
        ] {
            let once = folded_case(sample);
            assert_eq!(folded_case(&once), once);
        }
    }
}
