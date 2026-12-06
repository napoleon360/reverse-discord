use crate::canonical::is_format_character;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

pub fn fold_guess(raw: &str) -> String {
    let mut folded = String::with_capacity(raw.len());
    let mut pending_space = false;
    for c in raw.nfkd() {
        if is_combining_mark(c) || is_format_character(c) {
            continue;
        }
        let pieces: &str = match c {
            '\u{0153}' | '\u{0152}' => "oe",
            '\u{00E6}' | '\u{00C6}' => "ae",
            '\u{00DF}' | '\u{1E9E}' => "ss",
            '\u{2019}' | '\u{2018}' | '\u{02BC}' | '`' => "'",
            _ => "",
        };
        if !pieces.is_empty() {
            if pending_space && !folded.is_empty() {
                folded.push(' ');
            }
            pending_space = false;
            folded.push_str(pieces);
            continue;
        }
        if c.is_whitespace() || c == '-' || c == '\u{2010}' || c == '\u{2011}' || c == '_' {
            pending_space = true;
            continue;
        }
        if c.is_control() {
            continue;
        }
        if pending_space && !folded.is_empty() {
            folded.push(' ');
        }
        pending_space = false;
        folded.extend(c.to_lowercase());
    }
    folded
}

pub fn levenshtein(left: &str, right: &str) -> usize {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != cb);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

pub fn within_one(left: &str, right: &str) -> bool {
    let (a, b) = (left.chars().count(), right.chars().count());
    a.abs_diff(b) <= 1 && levenshtein(left, right) == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_fold_accents_case_ligatures_hyphens_and_spaces() {
        assert_eq!(fold_guess("  Éléphant "), "elephant");
        assert_eq!(fold_guess("CŒUR"), "coeur");
        assert_eq!(fold_guess("Ex æquo"), "ex aequo");
        assert_eq!(fold_guess("arc-en-ciel"), "arc en ciel");
        assert_eq!(fold_guess("arc   en\tciel"), "arc en ciel");
        assert_eq!(fold_guess("pomme de\u{00A0}terre"), "pomme de terre");
        assert_eq!(fold_guess("l’été"), "l'ete");
        assert_eq!(fold_guess("ﬁlet"), "filet");
        assert_eq!(fold_guess("ça\u{200B}"), "ca");
        assert_eq!(fold_guess(""), "");
    }

    #[test]
    fn distances_count_insertions_deletions_and_substitutions() {
        assert_eq!(levenshtein("chat", "chat"), 0);
        assert_eq!(levenshtein("chat", "chats"), 1);
        assert_eq!(levenshtein("chat", "cht"), 1);
        assert_eq!(levenshtein("chat", "chut"), 1);
        assert_eq!(levenshtein("chat", "chien"), 3);
        assert_eq!(levenshtein("", "abc"), 3);
        assert!(within_one("girafe", "giraffe"));
        assert!(within_one("girafe", "girafa"));
        assert!(!within_one("girafe", "girafe"));
        assert!(!within_one("girafe", "giraffes"));
        assert!(!within_one("chat", "tchao"));
    }
}
