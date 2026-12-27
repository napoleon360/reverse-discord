use crate::canonical::{canonical_username, is_format_character};
use crate::lookalike_forms::FORMS;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub const LOOKALIKE_NAME_CODE: i32 = 40167;
pub const LOOKALIKE_NAME: &str = "this name looks like one already taken";
pub const MIXED_ALPHABETS_CODE: i32 = 40168;
pub const MIXED_ALPHABETS: &str = "this name mixes alphabets whose letters look alike";

const COMBINING_BREVE: char = '\u{0306}';
const COMBINING_DOT_ABOVE: char = '\u{0307}';
const COMBINING_CEDILLA: char = '\u{0327}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alphabet {
    Latin,
    Greek,
    Coptic,
    Cyrillic,
    Armenian,
    Georgian,
    Cherokee,
    Canadian,
    Ancient,
    Lisu,
    African,
    American,
}

const ALPHABETS: &[(u32, u32, Alphabet)] = &[
    (0x0041, 0x024F, Alphabet::Latin),
    (0x0250, 0x02AF, Alphabet::Latin),
    (0x0370, 0x03E1, Alphabet::Greek),
    (0x03E2, 0x03EF, Alphabet::Coptic),
    (0x03F0, 0x03FF, Alphabet::Greek),
    (0x0400, 0x052F, Alphabet::Cyrillic),
    (0x0530, 0x058F, Alphabet::Armenian),
    (0x07C0, 0x07FF, Alphabet::African),
    (0x10A0, 0x10FF, Alphabet::Georgian),
    (0x13A0, 0x13FF, Alphabet::Cherokee),
    (0x1400, 0x167F, Alphabet::Canadian),
    (0x1680, 0x16FF, Alphabet::Ancient),
    (0x18B0, 0x18FF, Alphabet::Canadian),
    (0x1C80, 0x1C8F, Alphabet::Cyrillic),
    (0x1C90, 0x1CBF, Alphabet::Georgian),
    (0x1D00, 0x1D25, Alphabet::Latin),
    (0x1D26, 0x1D2A, Alphabet::Greek),
    (0x1D2B, 0x1D2B, Alphabet::Cyrillic),
    (0x1D2C, 0x1DBF, Alphabet::Latin),
    (0x1E00, 0x1EFF, Alphabet::Latin),
    (0x1F00, 0x1FFF, Alphabet::Greek),
    (0x2C00, 0x2C5F, Alphabet::Ancient),
    (0x2C60, 0x2C7F, Alphabet::Latin),
    (0x2C80, 0x2CFF, Alphabet::Coptic),
    (0x2D00, 0x2D2F, Alphabet::Georgian),
    (0x2D30, 0x2D7F, Alphabet::African),
    (0x2DE0, 0x2DFF, Alphabet::Cyrillic),
    (0xA4D0, 0xA4FF, Alphabet::Lisu),
    (0xA500, 0xA63F, Alphabet::African),
    (0xA640, 0xA69F, Alphabet::Cyrillic),
    (0xA6A0, 0xA6FF, Alphabet::African),
    (0xA720, 0xA7FF, Alphabet::Latin),
    (0xAB30, 0xAB64, Alphabet::Latin),
    (0xAB65, 0xAB65, Alphabet::Greek),
    (0xAB66, 0xAB69, Alphabet::Latin),
    (0xAB70, 0xABBF, Alphabet::Cherokee),
    (0x10100, 0x103FF, Alphabet::Ancient),
    (0x10400, 0x1044F, Alphabet::American),
    (0x10450, 0x1047F, Alphabet::Ancient),
    (0x104B0, 0x104FF, Alphabet::American),
    (0x10500, 0x107FF, Alphabet::Ancient),
    (0x11AB0, 0x11ABF, Alphabet::Canadian),
    (0x11FB0, 0x11FBF, Alphabet::Lisu),
    (0x16800, 0x16FFF, Alphabet::African),
    (0x1DF00, 0x1DFFF, Alphabet::Latin),
    (0x1E030, 0x1E08F, Alphabet::Cyrillic),
    (0x1E900, 0x1E95F, Alphabet::African),
];

fn alphabet_of(c: char) -> Option<Alphabet> {
    if c.is_ascii() && !c.is_ascii_alphabetic() {
        return None;
    }
    let point = u32::from(c);
    ALPHABETS
        .iter()
        .find(|(first, last, _)| (*first..=*last).contains(&point))
        .map(|(_, _, alphabet)| *alphabet)
}

pub fn mixes_alphabets(raw: &str) -> bool {
    let mut seen = None;
    raw.nfkc()
        .filter_map(alphabet_of)
        .any(|alphabet| *seen.get_or_insert(alphabet) != alphabet)
}

fn model_of(c: char) -> Option<&'static str> {
    static MODELS: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
    MODELS
        .get_or_init(|| {
            FORMS
                .iter()
                .flat_map(|(letters, forms)| forms.chars().map(move |form| (form, *letters)))
                .collect()
        })
        .get(&c)
        .copied()
}

fn push_mark(shape: &mut String, mark: char) {
    match mark {
        COMBINING_DOT_ABOVE if shape.ends_with(['i', 'j']) => {}
        '\u{030C}' => shape.push(COMBINING_BREVE),
        '\u{0326}' | '\u{0328}' => shape.push(COMBINING_CEDILLA),
        other => shape.push(other),
    }
}

fn push_letter(shape: &mut String, letter: char) {
    match letter {
        'I' | '1' | '|' => shape.push('l'),
        '0' => shape.push('o'),
        '\u{0300}'..='\u{036F}' => push_mark(shape, letter),
        other => shape.extend(other.to_lowercase()),
    }
}

fn shape_of(name: &str) -> String {
    let mut shape = String::with_capacity(name.len());
    if name.is_ascii() {
        for letter in name.chars() {
            push_letter(&mut shape, letter);
        }
    } else {
        for c in name.nfkc().filter(|c| !is_format_character(*c)) {
            match model_of(c) {
                Some(letters) => letters.chars().for_each(|c| push_letter(&mut shape, c)),
                None => {
                    for part in std::iter::once(c).nfd() {
                        match model_of(part) {
                            Some(letters) => {
                                letters.chars().for_each(|c| push_letter(&mut shape, c));
                            }
                            None => push_letter(&mut shape, part),
                        }
                    }
                }
            }
        }
    }
    if shape.contains("rn") || shape.contains("vv") {
        shape = shape.replace("rn", "m").replace("vv", "w");
    }
    shape
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameShape {
    written: String,
    lowered: String,
}

impl NameShape {
    pub fn of(raw: &str) -> Self {
        let name = raw.trim();
        Self {
            written: shape_of(name),
            lowered: shape_of(&canonical_username(name)),
        }
    }

    pub fn is_blank(&self) -> bool {
        self.written.is_empty()
    }

    pub fn resembles(&self, other: &Self) -> bool {
        self.written == other.written
            || self.lowered == other.lowered
            || self.written == other.lowered
            || self.lowered == other.written
    }

    pub fn keys(&self) -> [&str; 2] {
        [&self.written, &self.lowered]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alike(left: &str, right: &str) -> bool {
        NameShape::of(left).resembles(&NameShape::of(right))
    }

    #[test]
    fn names_that_look_the_same_share_a_shape() {
        for (left, right) in [
            ("alice", "\u{0430}\u{217C}\u{0456}\u{0441}\u{0435}"),
            ("alice", "aIice"),
            ("ALICE", "aIice"),
            ("alice", "a1ice"),
            ("bob", "b0b"),
            ("Ian", "lan"),
            ("marin", "mar\u{0131}n"),
            ("marin", "mar\u{0131}\u{0307}n"),
            ("modern", "modem"),
            ("wolf", "vvolf"),
            ("\u{0441}\u{043E}\u{0441}\u{043E}", "coco"),
            ("\u{FF41}lice", "alice"),
            ("alice", "alice\u{3164}"),
            ("\u{01CE}na", "\u{0103}na"),
            ("\u{0219}tefan", "\u{015F}tefan"),
        ] {
            assert!(alike(left, right), "{left:?} and {right:?} look the same");
        }
    }

    #[test]
    fn names_that_read_differently_stay_apart() {
        for (left, right) in [
            ("ian", "lan"),
            ("rene", "ren\u{00E9}"),
            ("el\u{00E8}ne", "el\u{00E9}ne"),
            ("jean-luc", "jean.luc"),
            ("jean_luc", "jeanluc"),
            ("user1", "user2"),
            ("user10", "user11"),
            (
                "\u{0418}\u{0432}\u{0430}\u{043D}",
                "\u{0410}\u{043D}\u{043D}\u{0430}",
            ),
            ("\u{3055}\u{304F}\u{3089}", "\u{3055}\u{304F}\u{308A}"),
            (
                "\u{0645}\u{062D}\u{0645}\u{062F}",
                "\u{0623}\u{062D}\u{0645}\u{062F}",
            ),
        ] {
            assert!(!alike(left, right), "{left:?} and {right:?} are two names");
        }
        assert!(NameShape::of("\u{3164}\u{3164}").is_blank());
        assert!(!NameShape::of("_-").is_blank());
    }

    #[test]
    fn only_alphabets_with_shared_shapes_refuse_to_be_mixed() {
        for mixed in [
            "\u{0430}lice",
            "alic\u{0435}",
            "p\u{03B1}ul",
            "\u{0391}\u{0412}\u{0415}",
            "\u{0585}scar",
            "\u{13AA}lice",
            "\u{A4EE}lice",
        ] {
            assert!(mixes_alphabets(mixed), "{mixed:?} mixes alphabets");
        }
        for single in [
            "alice",
            "\u{00C9}lo\u{00EF}se",
            "Nguy\u{1EC5}n",
            "\u{0418}\u{0432}\u{0430}\u{043D}-1990",
            "\u{0391}\u{03BB}\u{03AD}\u{03BE}\u{03B7}\u{03C2}",
            "\u{0645}\u{062D}\u{0645}\u{062F}",
            "\u{3055}\u{304F}\u{3089}",
            "\u{5C71}\u{7530}taro",
            "\u{AE40}\u{BBFC}jun",
            "\u{FF41}lice",
        ] {
            assert!(!mixes_alphabets(single), "{single:?} is accepted");
        }
    }
}
