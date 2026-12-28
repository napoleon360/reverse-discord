use reqwest::Url;
use std::collections::HashMap;
use std::ops::Range;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

const MAX_DEPTH: usize = 6;
const ESCAPABLE: &str = "\\*_~|`>@<#[]-";
const LABEL_MAX: usize = 256;
const LINK_MAX: usize = 2048;
const STAMP_DIGITS_MAX: usize = 13;
const STAMP_LIMIT: u64 = 8_640_000_000_000;
const TOKEN_DIGITS_MAX: usize = 20;
const EMOJI_NAME_MIN: usize = 2;
const EMOJI_NAME_MAX: usize = 32;
const URL_STOPS: &str = "<>\"'`|";
const URL_TRAILING: &str = ".,;:!?'\")]";
const AUTHORITY_ENDS: &str = "/\\?#";
const STAMP_STYLES: &str = "tTdDfFR";
const DELIMITER_MARKS: &str = "*_~|";
const FENCE_LANGUAGE_MAX: usize = 24;
const FENCE_LANGUAGE: &str = "_+#.-";
pub(crate) const SPOILER_VEIL: &str = "[spoiler]";

pub(crate) mod marks {
    pub const FIRST: char = '\u{E000}';
    pub const LAST: char = '\u{E01F}';
    pub const STRONG: (char, char) = ('\u{E000}', '\u{E001}');
    pub const UNDERLINED: (char, char) = ('\u{E002}', '\u{E003}');
    pub const SLANTED: (char, char) = ('\u{E004}', '\u{E005}');
    pub const STRUCK: (char, char) = ('\u{E006}', '\u{E007}');
    pub const CODE: (char, char) = ('\u{E008}', '\u{E009}');
    pub const BLOCK: (char, char) = ('\u{E00A}', '\u{E00B}');
    pub const LINK: (char, char) = ('\u{E00C}', '\u{E00D}');
    pub const LINK_LABEL: char = '\u{E00E}';
    pub const LABEL: (char, char) = ('\u{E010}', '\u{E011}');
    pub const VEIL: char = '\u{E012}';
    pub const PARAGRAPH: (char, char) = ('\u{E014}', '\u{E015}');
    pub const QUOTE: (char, char) = ('\u{E016}', '\u{E017}');
    pub const HEADING: (char, char) = ('\u{E018}', '\u{E019}');
    pub const SMALL: (char, char) = ('\u{E01A}', '\u{E01B}');

    pub fn reserved(character: char) -> bool {
        (FIRST..=LAST).contains(&character)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reference {
    User(u64),
    Role(u64),
    Channel(u64),
}

pub(crate) type Labels<'a> = &'a dyn Fn(Reference) -> Option<String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpotKind {
    At,
    User,
    Role,
    Channel,
    Everyone,
    Here,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub kind: SpotKind,
    pub bytes: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Node {
    Text(bool),
    Italic,
    Other,
}

#[derive(Clone, Copy, Default)]
struct Outline {
    first: Option<Node>,
    last: Option<Node>,
}

impl Outline {
    fn push(&mut self, node: Node) {
        if self.first.is_none() {
            self.first = Some(node);
        }
        self.last = Some(node);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Delimiter {
    mark: &'static str,
    italic: bool,
}

const STAR_ITALIC: Delimiter = Delimiter {
    mark: "*",
    italic: true,
};

const DELIMITERS: [Delimiter; 6] = [
    Delimiter {
        mark: "**",
        italic: false,
    },
    Delimiter {
        mark: "__",
        italic: false,
    },
    Delimiter {
        mark: "~~",
        italic: false,
    },
    Delimiter {
        mark: "||",
        italic: false,
    },
    STAR_ITALIC,
    Delimiter {
        mark: "_",
        italic: true,
    },
];

struct UrlRun {
    start: usize,
    tail: usize,
    closers: usize,
    balance: Vec<i64>,
}

#[derive(Default)]
struct Memo {
    known: HashMap<i64, Option<usize>>,
    run: Option<UrlRun>,
}

struct RawSpot {
    kind: SpotKind,
    start: usize,
    len: usize,
}

struct Inline<'a> {
    map: &'a [usize],
    spots: &'a mut Vec<RawSpot>,
    steps: &'a mut usize,
    out: &'a mut Vec<u16>,
    labels: Option<Labels<'a>>,
    marked: bool,
}

type Found = Option<(Node, usize)>;

fn unit(character: char) -> u16 {
    character as u16
}

fn at(source: &[u16], index: usize) -> Option<u16> {
    source.get(index).copied()
}

fn before(source: &[u16], index: usize, distance: usize) -> Option<u16> {
    index
        .checked_sub(distance)
        .and_then(|position| at(source, position))
}

fn among(set: &str, value: Option<u16>) -> bool {
    value.is_some_and(|value| set.encode_utf16().any(|member| member == value))
}

fn letter_or_number(character: char) -> bool {
    matches!(
        character.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

fn is_word(value: Option<u16>) -> bool {
    value
        .and_then(|value| char::from_u32(u32::from(value)))
        .is_some_and(|character| character == '_' || letter_or_number(character))
}

fn is_space(value: Option<u16>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value,
            0x0009..=0x000d
                | 0x0020
                | 0x00a0
                | 0x1680
                | 0x2000..=0x200a
                | 0x2028
                | 0x2029
                | 0x202f
                | 0x205f
                | 0x3000
                | 0xfeff
        )
    })
}

fn is_digit(value: Option<u16>) -> bool {
    value.is_some_and(|value| (unit('0')..=unit('9')).contains(&value))
}

fn word_code_point(source: &[u16], index: usize) -> bool {
    let Some(first) = at(source, index) else {
        return false;
    };
    let decoded = match at(source, index + 1) {
        Some(second) if (0xd800..0xdc00).contains(&first) && (0xdc00..0xe000).contains(&second) => {
            char::decode_utf16([first, second])
                .next()
                .and_then(Result::ok)
        }
        _ => char::from_u32(u32::from(first)),
    };
    decoded.is_some_and(|character| character == '_' || letter_or_number(character))
}

fn starts_with(source: &[u16], index: usize, prefix: &str) -> bool {
    prefix
        .encode_utf16()
        .enumerate()
        .all(|(offset, expected)| at(source, index + offset) == Some(expected))
}

fn safe_http(source: &[u16]) -> bool {
    let text = String::from_utf16_lossy(source);
    let trimmed =
        text.trim_matches(|character: char| is_space(u16::try_from(u32::from(character)).ok()));
    if trimmed.is_empty() {
        return false;
    }
    Url::parse(trimmed).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[derive(Clone, Copy)]
struct Part<'a> {
    units: &'a [u16],
    base: usize,
    record: bool,
    emit: bool,
}

impl<'a> Part<'a> {
    fn at(self, index: usize) -> Option<u16> {
        at(self.units, index)
    }

    fn starts(self, index: usize, prefix: &str) -> bool {
        starts_with(self.units, index, prefix)
    }

    fn slice(self, start: usize, end: usize, record: bool, emit: bool) -> Part<'a> {
        Part {
            units: &self.units[start..end],
            base: self.base + start,
            record,
            emit,
        }
    }
}

impl Inline<'_> {
    fn count(&mut self) {
        *self.steps += 1;
    }

    fn index_of(&mut self, source: &[u16], mark: &str, from: usize) -> Option<usize> {
        let length = mark.encode_utf16().count();
        let mut index = from;
        while index + length <= source.len() {
            self.count();
            if starts_with(source, index, mark) {
                return Some(index);
            }
            index += 1;
        }
        None
    }

    fn blank(&mut self, source: &[u16], start: usize, end: usize) -> bool {
        for index in start..end {
            self.count();
            if !is_space(at(source, index)) {
                return false;
            }
        }
        true
    }

    fn record(&mut self, part: Part, index: usize, len: usize, kind: SpotKind) {
        if part.record {
            self.spots.push(RawSpot {
                kind,
                start: self.map[part.base + index],
                len,
            });
        }
    }

    fn parse(&mut self, part: Part, depth: usize) -> Outline {
        let mut memo = Memo::default();
        let mut outline = Outline::default();
        let mut buffered: Option<bool> = None;
        let mut index = 0;
        while index < part.units.len() {
            self.count();
            let current = part.units[index];
            let next = part.at(index + 1);
            if current == unit('\\') && among(ESCAPABLE, next) {
                if part.emit {
                    self.out.extend(next);
                }
                buffered = buffered.or(Some(next == Some(unit('*'))));
                index += 2;
                continue;
            }
            match self.match_at(part, index, depth, &mut memo) {
                Some((node, end)) => {
                    if let Some(star) = buffered.take() {
                        outline.push(Node::Text(star));
                    }
                    outline.push(node);
                    if part.emit {
                        self.render(&part.units[index..end]);
                    }
                    index = end;
                }
                None => {
                    if part.emit {
                        self.out.push(current);
                    }
                    buffered = buffered.or(Some(current == unit('*')));
                    index += 1;
                }
            }
        }
        if let Some(star) = buffered {
            outline.push(Node::Text(star));
        }
        outline
    }

    fn match_at(&mut self, part: Part, index: usize, depth: usize, memo: &mut Memo) -> Found {
        let current = part.units[index];
        if current == unit('`') {
            return self.match_code(part.units, index);
        }
        if current == unit('h') {
            return self.match_link(part.units, index, memo);
        }
        if current == unit('<') {
            return self.match_token(part, index);
        }
        if current == unit('[') {
            return self.match_masked(part.units, index);
        }
        if current == unit('@') {
            self.record(part, index, 1, SpotKind::At);
            return self.match_broadcast(part, index);
        }
        if depth < MAX_DEPTH && among(DELIMITER_MARKS, Some(current)) {
            return self.match_delimiter(part, index, depth, memo);
        }
        None
    }

    fn match_code(&mut self, source: &[u16], index: usize) -> Found {
        let close = self.index_of(source, "`", index + 1)?;
        (close > index + 1).then_some((Node::Other, close + 1))
    }

    fn url_end(&mut self, source: &[u16], index: usize, memo: &mut Memo) -> usize {
        if let Some(run) = memo
            .run
            .as_ref()
            .filter(|run| index > run.start && index < run.tail)
        {
            let unbalanced = if run.closers == 0 {
                0
            } else {
                run.balance[run.tail - run.start] - run.balance[index - run.start]
            };
            let extra = usize::try_from(unbalanced.max(0)).unwrap_or(0);
            return run.tail + run.closers.min(extra);
        }
        let mut end = index;
        while end < source.len() && !is_space(at(source, end)) && !among(URL_STOPS, at(source, end))
        {
            self.count();
            end += 1;
        }
        let mut tail = end;
        while tail > index && among(URL_TRAILING, at(source, tail - 1)) {
            self.count();
            tail -= 1;
        }
        let mut closers = 0;
        while tail + closers < end && at(source, tail + closers) == Some(unit(')')) {
            self.count();
            closers += 1;
        }
        let mut balance = vec![0_i64];
        if closers > 0 {
            for value in &source[index..tail] {
                self.count();
                let step = match *value {
                    value if value == unit('(') => 1,
                    value if value == unit(')') => -1,
                    _ => 0,
                };
                balance.push(balance[balance.len() - 1] + step);
            }
        }
        let unbalanced = if closers == 0 {
            0
        } else {
            balance[tail - index]
        };
        let extra = usize::try_from(unbalanced.max(0)).unwrap_or(0);
        memo.run = Some(UrlRun {
            start: index,
            tail,
            closers,
            balance,
        });
        tail + closers.min(extra)
    }

    fn link_href(&mut self, text: &[u16]) -> bool {
        let Some(slashes) = self.index_of(text, "//", 0) else {
            return false;
        };
        let mut start = slashes + 2;
        while start < text.len() && among("/\\", at(text, start)) {
            self.count();
            start += 1;
        }
        let mut end = start;
        while end < text.len() && !among(AUTHORITY_ENDS, at(text, end)) {
            self.count();
            end += 1;
        }
        let authority = &text[..end];
        let control_tail = authority.last().is_some_and(|last| *last <= 0x1f);
        if end < text.len() && !control_tail && !safe_http(authority) {
            return false;
        }
        safe_http(text)
    }

    fn match_link(&mut self, source: &[u16], index: usize, memo: &mut Memo) -> Found {
        if is_word(before(source, index, 1)) {
            return None;
        }
        let head = if starts_with(source, index, "https://") {
            8
        } else if starts_with(source, index, "http://") {
            7
        } else {
            return None;
        };
        let first = at(source, index + head);
        if first.is_none() || is_space(first) || among(URL_STOPS, first) {
            return None;
        }
        let end = self.url_end(source, index, memo);
        self.link_href(&source[index..end])
            .then_some((Node::Other, end))
    }

    fn run_until(
        &mut self,
        source: &[u16],
        from: usize,
        max: usize,
        stops: impl Fn(Option<u16>) -> bool,
    ) -> Option<usize> {
        let mut index = from;
        while index < source.len() && !stops(at(source, index)) {
            self.count();
            if index - from >= max {
                return None;
            }
            index += 1;
        }
        Some(index)
    }

    fn match_masked(&mut self, source: &[u16], index: usize) -> Found {
        let label_end =
            self.run_until(source, index + 1, LABEL_MAX, |value| among("[]\n", value))?;
        if label_end == index + 1 || at(source, label_end) != Some(unit(']')) {
            return None;
        }
        if !starts_with(source, label_end + 1, "(https://") {
            return None;
        }
        let url_start = label_end + 2;
        let run_start = url_start + "https://".len();
        let url_end = self.run_until(source, run_start, LINK_MAX, |value| {
            is_space(value) || among("()<>", value)
        })?;
        if url_end == run_start || at(source, url_end) != Some(unit(')')) {
            return None;
        }
        let label = &source[index + 1..label_end];
        if label.iter().all(|value| is_space(Some(*value))) {
            return None;
        }
        safe_http(&source[url_start..url_end]).then_some((Node::Other, url_end + 1))
    }

    fn match_bracketed(&mut self, source: &[u16], index: usize) -> Found {
        let head = if starts_with(source, index + 1, "https://") {
            8
        } else if starts_with(source, index + 1, "http://") {
            7
        } else {
            return None;
        };
        let run_start = index + 1 + head;
        let end = self.run_until(source, run_start, LINK_MAX, |value| {
            is_space(value) || among("<>", value)
        })?;
        if end == run_start || at(source, end) != Some(unit('>')) {
            return None;
        }
        safe_http(&source[index + 1..end]).then_some((Node::Other, end + 1))
    }

    fn digits(&mut self, source: &[u16], from: usize, max: usize) -> Option<usize> {
        let mut index = from;
        while is_digit(at(source, index)) {
            self.count();
            index += 1;
        }
        (index > from && index - from <= max).then_some(index)
    }

    fn match_stamp(&mut self, source: &[u16], index: usize) -> Found {
        if !starts_with(source, index, "<t:") {
            return None;
        }
        let signed = at(source, index + 3) == Some(unit('-'));
        let digits_start = index + 3 + usize::from(signed);
        let digits_end = self.digits(source, digits_start, STAMP_DIGITS_MAX)?;
        let mut end = digits_end;
        if at(source, end) == Some(unit(':')) && among(STAMP_STYLES, at(source, end + 1)) {
            end += 2;
        }
        if at(source, end) != Some(unit('>')) {
            return None;
        }
        let value: u64 = String::from_utf16_lossy(&source[digits_start..digits_end])
            .parse()
            .ok()?;
        (value <= STAMP_LIMIT).then_some((Node::Other, end + 1))
    }

    fn match_emoji(&mut self, source: &[u16], index: usize) -> Found {
        let animated = at(source, index + 1) == Some(unit('a'));
        let colon = index + 1 + usize::from(animated);
        if at(source, colon) != Some(unit(':')) {
            return None;
        }
        let mut name_end = colon + 1;
        while at(source, name_end).is_some_and(|value| {
            char::from_u32(u32::from(value))
                .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
        }) {
            self.count();
            name_end += 1;
        }
        let length = name_end - colon - 1;
        if !(EMOJI_NAME_MIN..=EMOJI_NAME_MAX).contains(&length)
            || at(source, name_end) != Some(unit(':'))
        {
            return None;
        }
        let digits_end = self.digits(source, name_end + 1, TOKEN_DIGITS_MAX)?;
        (at(source, digits_end) == Some(unit('>'))).then_some((Node::Other, digits_end + 1))
    }

    fn match_id_token(&mut self, source: &[u16], index: usize, prefix: &str) -> Option<usize> {
        if !starts_with(source, index, prefix) {
            return None;
        }
        let digits_end = self.digits(source, index + prefix.len(), TOKEN_DIGITS_MAX)?;
        (at(source, digits_end) == Some(unit('>'))).then_some(digits_end + 1)
    }

    fn match_token(&mut self, part: Part, index: usize) -> Found {
        let next = part.at(index + 1);
        if next == Some(unit('t')) {
            return self.match_stamp(part.units, index);
        }
        if next == Some(unit('h')) {
            return self.match_bracketed(part.units, index);
        }
        if let Some(found) = self.match_emoji(part.units, index) {
            return Some(found);
        }
        for (prefix, kind) in [
            ("<@", SpotKind::User),
            ("<@&", SpotKind::Role),
            ("<#", SpotKind::Channel),
        ] {
            if let Some(end) = self.match_id_token(part.units, index, prefix) {
                self.record(part, index, end - index, kind);
                return Some((Node::Other, end));
            }
        }
        None
    }

    fn match_broadcast(&mut self, part: Part, index: usize) -> Found {
        if is_word(before(part.units, index, 1)) {
            return None;
        }
        let (kind, length) = if part.starts(index, "@everyone") {
            (SpotKind::Everyone, "@everyone".len())
        } else if part.starts(index, "@here") {
            (SpotKind::Here, "@here".len())
        } else {
            return None;
        };
        if word_code_point(part.units, index + length) {
            return None;
        }
        self.record(part, index, length, kind);
        Some((Node::Other, index + length))
    }

    fn valid_span(
        &mut self,
        source: &[u16],
        start: usize,
        close: usize,
        delimiter: Delimiter,
    ) -> bool {
        if close <= start {
            return false;
        }
        if !delimiter.italic {
            return !self.blank(source, start, close);
        }
        if is_space(at(source, start)) || is_space(at(source, close - 1)) {
            return false;
        }
        if delimiter.mark == "_" {
            return !is_word(before(source, start, 2)) && !is_word(at(source, close + 1));
        }
        true
    }

    fn trial(&mut self, part: Part, start: usize, end: usize, depth: usize) -> Outline {
        self.parse(part.slice(start, end, false, false), depth + 1)
    }

    fn bold_close(
        &mut self,
        part: Part,
        start: usize,
        depth: usize,
        memo: &mut Memo,
        floor: usize,
    ) -> Option<usize> {
        let key = i64::try_from(start * 2 + depth - floor).unwrap_or(i64::MAX);
        if let Some(known) = memo.known.get(&key) {
            return *known;
        }
        let mut close = self.index_of(part.units, "**", start);
        if let Some(found) = close {
            let italic_tail = part.at(found + 2) == Some(unit('*'))
                && part.at(found + 3) != Some(unit('*'))
                && depth + 1 < MAX_DEPTH;
            if italic_tail && self.trial(part, start, found + 1, depth).last == Some(Node::Italic) {
                close = Some(found + 1);
            }
        }
        memo.known.insert(key, close);
        close
    }

    fn leaves_star(&mut self, part: Part, start: usize, close: usize, depth: usize) -> bool {
        self.trial(part, start, close, depth).first == Some(Node::Text(true))
    }

    fn bold_chain(
        &mut self,
        part: Part,
        from: usize,
        depth: usize,
        memo: &mut Memo,
    ) -> Option<usize> {
        let mut walked = Vec::new();
        let mut found = None;
        let mut cursor = from;
        loop {
            self.count();
            let key = -1 - i64::try_from(cursor).unwrap_or(i64::MAX - 1);
            if let Some(known) = memo.known.get(&key) {
                found = *known;
                break;
            }
            walked.push(key);
            if !part.starts(cursor, "**") {
                found = Some(cursor);
                break;
            }
            let close = self.bold_close(part, cursor + 2, depth + 1, memo, depth);
            let next = match close {
                Some(close) if !self.blank(part.units, cursor + 2, close) => {
                    self.index_of(part.units, "*", close + 2)
                }
                _ => None,
            };
            match next {
                Some(next) => cursor = next,
                None => break,
            }
        }
        for key in walked {
            memo.known.insert(key, found);
        }
        found
    }

    fn italic_close(
        &mut self,
        part: Part,
        start: usize,
        depth: usize,
        memo: &mut Memo,
    ) -> Option<usize> {
        let naive = self.index_of(part.units, "*", start)?;
        if part.at(naive + 1) != Some(unit('*'))
            || self.valid_span(part.units, start, naive, STAR_ITALIC)
        {
            return Some(naive);
        }
        Some(self.bold_chain(part, naive, depth, memo).unwrap_or(naive))
    }

    fn closing_index(
        &mut self,
        part: Part,
        start: usize,
        delimiter: Delimiter,
        depth: usize,
        memo: &mut Memo,
    ) -> Option<usize> {
        if delimiter.mark == "**" {
            return self.bold_close(part, start, depth, memo, depth);
        }
        if delimiter == STAR_ITALIC {
            return self.italic_close(part, start, depth, memo);
        }
        self.index_of(part.units, delimiter.mark, start)
    }

    fn wrapped(
        &mut self,
        part: Part,
        delimiter: Delimiter,
        start: usize,
        close: usize,
        depth: usize,
    ) -> (Node, usize) {
        let veiled = delimiter.mark == "||";
        let frame = match delimiter.mark {
            "**" => marks::STRONG,
            "__" => marks::UNDERLINED,
            "~~" => marks::STRUCK,
            _ => marks::SLANTED,
        };
        let framed = part.emit && self.marked && !veiled;
        if framed {
            self.out.push(unit(frame.0));
        }
        self.parse(
            part.slice(start, close, part.record, part.emit && !veiled),
            depth + 1,
        );
        if framed {
            self.out.push(unit(frame.1));
        }
        if part.emit && veiled {
            if self.marked {
                self.out.push(unit(marks::VEIL));
            } else {
                self.push_text(SPOILER_VEIL);
            }
        }
        let node = if delimiter.italic {
            Node::Italic
        } else {
            Node::Other
        };
        (node, close + delimiter.mark.len())
    }

    fn italic_over_bold(
        &mut self,
        part: Part,
        index: usize,
        bold_end: usize,
        depth: usize,
        memo: &mut Memo,
    ) -> Found {
        let start = index + 1;
        let close = self.italic_close(part, start, depth, memo)?;
        if close < bold_end || !self.valid_span(part.units, start, close, STAR_ITALIC) {
            return None;
        }
        Some(self.wrapped(part, STAR_ITALIC, start, close, depth))
    }

    fn push_text(&mut self, text: &str) {
        self.out.extend(text.encode_utf16());
    }

    fn push_link(&mut self, address: &[u16], label: &[u16]) {
        if self.marked {
            self.out.push(unit(marks::LINK.0));
            self.out.extend_from_slice(address);
            self.out.push(unit(marks::LINK_LABEL));
        }
        self.out.extend_from_slice(label);
        if self.marked {
            self.out.push(unit(marks::LINK.1));
        }
    }

    fn push_framed(&mut self, frame: (char, char), units: &[u16]) {
        if self.marked {
            self.out.push(unit(frame.0));
        }
        self.out.extend_from_slice(units);
        if self.marked {
            self.out.push(unit(frame.1));
        }
    }

    fn render(&mut self, units: &[u16]) {
        let Some(first) = units.first().copied() else {
            return;
        };
        let last = units.len().saturating_sub(1);
        if first == unit('`') {
            self.push_framed(marks::CODE, &units[1..last]);
        } else if first == unit('[') {
            let label_end = units
                .iter()
                .position(|value| *value == unit(']'))
                .unwrap_or(1);
            let label = &units[1..label_end];
            let from = label
                .iter()
                .position(|value| !is_space(Some(*value)))
                .unwrap_or(label.len());
            let to = label
                .iter()
                .rposition(|value| !is_space(Some(*value)))
                .map_or(from, |end| end + 1);
            let address = units.get(label_end + 2..last).unwrap_or_default();
            self.push_link(address, &label[from..to]);
        } else if first == unit('<') {
            self.render_token(units);
        } else if first == unit('h') {
            self.push_link(units, units);
        } else if !among(DELIMITER_MARKS, Some(first)) {
            self.out.extend_from_slice(units);
        }
    }

    fn render_token(&mut self, units: &[u16]) {
        let last = units.len().saturating_sub(1);
        let reference = if starts_with(units, 0, "<@&") {
            digits_of(&units[3..last]).map(Reference::Role)
        } else if starts_with(units, 0, "<@") {
            digits_of(&units[2..last]).map(Reference::User)
        } else if starts_with(units, 0, "<#") {
            digits_of(&units[2..last]).map(Reference::Channel)
        } else {
            None
        };
        if let Some(reference) = reference {
            match self.labels.and_then(|labels| labels(reference)) {
                Some(label) => {
                    let label: Vec<u16> = label.encode_utf16().collect();
                    self.push_framed(marks::LABEL, &label);
                }
                None => self.out.extend_from_slice(units),
            }
            return;
        }
        if starts_with(units, 0, "<t") {
            let inner = String::from_utf16_lossy(&units[3..last]);
            self.push_text(&stamp_text(&inner));
        } else if starts_with(units, 0, "<h") {
            self.push_link(&units[1..last], &units[1..last]);
        } else {
            let colon = 1 + usize::from(at(units, 1) == Some(unit('a')));
            let name_end = (colon + 1..units.len())
                .find(|index| units[*index] == unit(':'))
                .unwrap_or(colon + 1);
            self.out.push(unit(':'));
            self.out.extend_from_slice(&units[colon + 1..name_end]);
            self.out.push(unit(':'));
        }
    }

    fn match_delimiter(
        &mut self,
        part: Part,
        index: usize,
        depth: usize,
        memo: &mut Memo,
    ) -> Found {
        for delimiter in DELIMITERS {
            if !part.starts(index, delimiter.mark) {
                continue;
            }
            let start = index + delimiter.mark.len();
            let Some(close) = self.closing_index(part, start, delimiter, depth, memo) else {
                continue;
            };
            if !self.valid_span(part.units, start, close, delimiter) {
                continue;
            }
            if delimiter.mark == "**"
                && part.at(start) == Some(unit('*'))
                && self.leaves_star(part, start, close, depth)
            {
                if let Some(wider) = self.italic_over_bold(part, index, close + 2, depth, memo) {
                    return Some(wider);
                }
            }
            return Some(self.wrapped(part, delimiter, start, close, depth));
        }
        None
    }
}

struct Normalized {
    units: Vec<u16>,
    origin: Vec<usize>,
}

fn normalized(content: &str) -> Normalized {
    let mut units = Vec::with_capacity(content.len());
    let mut origin = Vec::with_capacity(content.len());
    let mut characters = content.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        if character == '\r' {
            if characters.peek().is_some_and(|(_, next)| *next == '\n') {
                continue;
            }
            units.push(unit('\n'));
            origin.push(offset);
            continue;
        }
        let mut buffer = [0_u16; 2];
        for value in character.encode_utf16(&mut buffer) {
            units.push(*value);
            origin.push(offset);
        }
    }
    Normalized { units, origin }
}

fn line_rest_ok(units: &[u16]) -> bool {
    !units
        .iter()
        .any(|value| *value == 0x2028 || *value == 0x2029)
        && units.iter().any(|value| !is_space(Some(*value)))
}

fn block_frame(quote: bool) -> (char, char) {
    if quote {
        marks::QUOTE
    } else {
        marks::PARAGRAPH
    }
}

struct Scanner<'a> {
    units: &'a [u16],
    spots: Vec<RawSpot>,
    steps: usize,
    out: Vec<u16>,
    labels: Option<Labels<'a>>,
    marked: bool,
}

impl Scanner<'_> {
    fn inline(&mut self, ranges: &[Range<usize>]) {
        let mut block = Vec::new();
        let mut map = Vec::new();
        for (position, range) in ranges.iter().enumerate() {
            if position > 0 {
                block.push(unit('\n'));
                map.push(ranges[position - 1].end);
            }
            block.extend_from_slice(&self.units[range.clone()]);
            map.extend(range.clone());
        }
        if block.iter().all(|value| is_space(Some(*value))) {
            return;
        }
        self.separate();
        let mut inline = Inline {
            map: &map,
            spots: &mut self.spots,
            steps: &mut self.steps,
            out: &mut self.out,
            labels: self.labels,
            marked: self.marked,
        };
        inline.parse(
            Part {
                units: &block,
                base: 0,
                record: true,
                emit: self.labels.is_some(),
            },
            0,
        );
    }

    fn text_blocks(&mut self, mut start: usize, mut end: usize) {
        let newline = unit('\n');
        while start < end && self.units[start] == newline {
            start += 1;
        }
        while end > start && self.units[end - 1] == newline {
            end -= 1;
        }
        let mut pending: Vec<Range<usize>> = Vec::new();
        let mut quote = false;
        let mut line_start = start;
        loop {
            self.steps += 1;
            let line_end = (line_start..end)
                .find(|index| self.units[*index] == newline)
                .unwrap_or(end);
            self.steps += line_end - line_start;
            let line = &self.units[line_start..line_end];
            let hashes = line.iter().take_while(|value| **value == unit('#')).count();
            let heading = (1..=3).contains(&hashes)
                && at(line, hashes) == Some(unit(' '))
                && line_rest_ok(&line[hashes + 1..]);
            let subtext = !heading && starts_with(line, 0, "-# ") && line_rest_ok(&line[3..]);
            if heading || subtext {
                self.framed_inline(block_frame(quote), &pending);
                pending.clear();
                quote = false;
                let skip = if heading { hashes + 1 } else { 3 };
                let frame = if heading {
                    marks::HEADING
                } else {
                    marks::SMALL
                };
                self.framed_inline(frame, std::slice::from_ref(&(line_start + skip..line_end)));
            } else {
                let quoted = if line.len() == 1 && line[0] == unit('>') {
                    Some(line_end..line_end)
                } else if starts_with(line, 0, "> ") {
                    Some(line_start + 2..line_end)
                } else {
                    None
                };
                if quoted.is_some() != quote {
                    self.framed_inline(block_frame(quote), &pending);
                    pending.clear();
                    quote = quoted.is_some();
                }
                pending.push(quoted.unwrap_or(line_start..line_end));
            }
            if line_end >= end {
                break;
            }
            line_start = line_end + 1;
        }
        self.framed_inline(block_frame(quote), &pending);
    }

    fn framed_inline(&mut self, frame: (char, char), ranges: &[Range<usize>]) {
        if !self.marked {
            self.inline(ranges);
            return;
        }
        let opened = self.out.len();
        self.out.push(unit(frame.0));
        self.inline(ranges);
        if self.out.len() == opened + 1 {
            self.out.truncate(opened);
        } else {
            self.out.push(unit(frame.1));
        }
    }

    fn separate(&mut self) {
        if self.labels.is_some() && !self.marked && !self.out.is_empty() {
            self.out.push(unit('\n'));
        }
    }

    fn fenced(&mut self, open: usize, close: usize) {
        if self.labels.is_none() {
            return;
        }
        let inner = &self.units[open + 3..close];
        let language = inner
            .iter()
            .take(FENCE_LANGUAGE_MAX + 1)
            .take_while(|value| {
                char::from_u32(u32::from(**value)).is_some_and(|character| {
                    character.is_ascii_alphanumeric() || FENCE_LANGUAGE.contains(character)
                })
            })
            .count();
        let body = if (1..=FENCE_LANGUAGE_MAX).contains(&language)
            && at(inner, language) == Some(unit('\n'))
        {
            &inner[language + 1..]
        } else {
            inner
        };
        if body.iter().all(|value| is_space(Some(*value))) {
            return;
        }
        self.separate();
        if self.marked {
            self.out.push(unit(marks::BLOCK.0));
        }
        self.out.extend_from_slice(body);
        if self.marked {
            self.out.push(unit(marks::BLOCK.1));
        }
    }

    fn find(&mut self, mark: &str, from: usize) -> Option<usize> {
        let length = mark.len();
        let mut index = from;
        while index + length <= self.units.len() {
            self.steps += 1;
            if starts_with(self.units, index, mark) {
                return Some(index);
            }
            index += 1;
        }
        None
    }

    fn run(&mut self) {
        let mut cursor = 0;
        while let Some(open) = self.find("```", cursor) {
            let Some(close) = self.find("```", open + 3) else {
                break;
            };
            if open > cursor {
                self.text_blocks(cursor, open);
            }
            self.fenced(open, close);
            cursor = close + 3;
        }
        if cursor < self.units.len() {
            self.text_blocks(cursor, self.units.len());
        }
    }
}

fn digits_of(units: &[u16]) -> Option<u64> {
    String::from_utf16_lossy(units).parse().ok()
}

fn stamp_text(inner: &str) -> String {
    let (raw, style) = inner.split_once(':').unwrap_or((inner, "f"));
    let Some(moment) = raw
        .parse::<i64>()
        .ok()
        .and_then(|seconds| time::OffsetDateTime::from_unix_timestamp(seconds).ok())
    else {
        return inner.to_string();
    };
    let date = format!(
        "{:02}/{:02}/{}",
        moment.day(),
        u8::from(moment.month()),
        moment.year()
    );
    let clock = format!("{:02}:{:02}", moment.hour(), moment.minute());
    match style {
        "t" => format!("{clock} UTC"),
        "T" => format!("{clock}:{:02} UTC", moment.second()),
        "d" | "D" => date,
        _ => format!("{date} {clock} UTC"),
    }
}

pub(crate) fn readable(content: &str, labels: Labels<'_>) -> String {
    rendered(content, labels, false)
}

pub(crate) fn marked(content: &str, labels: Labels<'_>) -> String {
    let plain: String = content
        .chars()
        .map(|character| {
            if marks::reserved(character) {
                char::REPLACEMENT_CHARACTER
            } else {
                character
            }
        })
        .collect();
    rendered(&plain, labels, true)
}

fn rendered(content: &str, labels: Labels<'_>, marked: bool) -> String {
    let text = normalized(content);
    let mut scanner = Scanner {
        units: &text.units,
        spots: Vec::new(),
        steps: 0,
        out: Vec::new(),
        labels: Some(labels),
        marked,
    };
    scanner.run();
    String::from_utf16_lossy(&scanner.out)
}

pub(crate) fn references(content: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for spot in live_spots(content) {
        let digits: String = content[spot.bytes]
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        let Ok(id) = digits.parse::<u64>() else {
            continue;
        };
        let reference = match spot.kind {
            SpotKind::User => Reference::User(id),
            SpotKind::Role => Reference::Role(id),
            SpotKind::Channel => Reference::Channel(id),
            SpotKind::At | SpotKind::Everyone | SpotKind::Here => continue,
        };
        if !found.contains(&reference) {
            found.push(reference);
        }
    }
    found
}

fn scan(content: &str) -> (Vec<Spot>, usize) {
    let text = normalized(content);
    let mut scanner = Scanner {
        units: &text.units,
        spots: Vec::new(),
        steps: 0,
        out: Vec::new(),
        labels: None,
        marked: false,
    };
    scanner.run();
    let spots = scanner
        .spots
        .into_iter()
        .map(|spot| {
            let start = text.origin[spot.start];
            Spot {
                kind: spot.kind,
                bytes: start..start + spot.len,
            }
        })
        .collect();
    (spots, scanner.steps)
}

pub(super) fn live_spots(content: &str) -> Vec<Spot> {
    scan(content).0
}

pub(super) fn word_char(character: char) -> bool {
    character == '_' || letter_or_number(character)
}

pub(super) fn word_unit(character: char) -> bool {
    character.len_utf16() == 1 && word_char(character)
}

pub(super) fn previous_is_word(content: &str, index: usize) -> bool {
    content[..index].chars().next_back().is_some_and(word_unit)
}

#[cfg(test)]
pub(super) fn steps(content: &str) -> usize {
    scan(content).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(content: &str, spot: &Spot) -> Option<String> {
        let text = &content[spot.bytes.clone()];
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        match spot.kind {
            SpotKind::User => Some(format!("u:{digits}")),
            SpotKind::Role => Some(format!("r:{digits}")),
            SpotKind::Channel => Some(format!("c:{digits}")),
            SpotKind::Everyone => Some("everyone".to_string()),
            SpotKind::Here => Some("here".to_string()),
            SpotKind::At => None,
        }
    }

    fn directory(reference: Reference) -> Option<String> {
        match reference {
            Reference::User(10) => Some("@Alice".to_string()),
            Reference::User(11) => Some("@bob".to_string()),
            Reference::User(12) => Some("@jean-luc.p".to_string()),
            Reference::Role(20) => Some("@Modérateurs".to_string()),
            Reference::Role(21) => Some("@Chefs de projet".to_string()),
            Reference::Role(22) => Some("@Chefs".to_string()),
            Reference::Role(23) => Some("@Secret".to_string()),
            Reference::Role(1) => Some("@everyone".to_string()),
            Reference::Channel(5) => Some("#général".to_string()),
            Reference::Channel(_) => Some("#salon inaccessible".to_string()),
            Reference::User(_) | Reference::Role(_) => None,
        }
    }

    fn flat(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn every_mark_is_removed_from_the_readable_text() {
        for (content, expected) in [
            ("**gras**", "gras"),
            ("*italique* et _aussi_", "italique et aussi"),
            ("__souligné__", "souligné"),
            ("~~barré~~", "barré"),
            ("# Titre", "Titre"),
            ("## Sous-titre", "Sous-titre"),
            ("### Petit titre", "Petit titre"),
            ("-# note", "note"),
            ("> cité\n> encore", "cité encore"),
            ("`code`", "code"),
            ("```js\nlet a = 1;\n```", "let a = 1;"),
            ("```\nbrut\n```", "brut"),
            ("[le site](https://exemple.fr)", "le site"),
            ("[  espacé  ](https://exemple.fr)", "espacé"),
            ("<https://exemple.fr/a>", "https://exemple.fr/a"),
            ("https://exemple.fr/**x**", "https://exemple.fr/**x**"),
            ("***__~~tout~~__***", "tout"),
            ("**gras _et italique_**", "gras et italique"),
            ("\\*pas italique\\*", "*pas italique*"),
            ("\\# pas un titre", "# pas un titre"),
            ("\\<@10>", "<@10>"),
            ("`**brut**`", "**brut**"),
            ("**non fermé", "**non fermé"),
            ("<:chat:123>", ":chat:"),
            ("<a:danse:456>", ":danse:"),
            ("<t:0:d>", "01/01/1970"),
            ("<t:0>", "01/01/1970 00:00 UTC"),
            ("<t:0:R>", "01/01/1970 00:00 UTC"),
            ("<t:3600:t>", "01:00 UTC"),
            ("@everyone et @here", "@everyone et @here"),
        ] {
            let readable = flat(&readable(content, &directory));
            assert_eq!(readable, expected, "{content:?}");
        }
    }

    #[test]
    fn mentions_become_names_and_spoilers_stay_veiled() {
        for (content, expected) in [
            ("<@10> <@&20> <#5>", "@Alice @Modérateurs #général"),
            ("<@99> <@&98>", "<@99> <@&98>"),
            ("<#77>", "#salon inaccessible"),
            ("**<@12>**", "@jean-luc.p"),
            ("`<@10>`", "<@10>"),
            ("Fin : ||le majordome||", "Fin : [spoiler]"),
            ("||court||", "[spoiler]"),
            ("||**très** long secret avec <@10>||", "[spoiler]"),
            ("**||caché||**", "[spoiler]"),
            ("`||` ||caché||", "|| [spoiler]"),
            ("\\||pas caché\\||", "||pas caché||"),
        ] {
            let readable = flat(&readable(content, &directory));
            assert_eq!(readable, expected, "{content:?}");
        }
        assert_eq!(
            references("<@10> `<@11>` <@&20> <#5> <@10> ||<@12>||"),
            vec![
                Reference::User(10),
                Reference::Role(20),
                Reference::Channel(5),
                Reference::User(12)
            ]
        );
    }

    #[test]
    fn the_readable_text_follows_the_shared_mention_cases() {
        let cases: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../docs/protocol/mentions-cases.json"
        ))
        .expect("the shared cases are valid JSON");
        let cases = cases["cases"].as_array().expect("a list of cases");
        assert!(cases.len() >= 30);
        for case in cases {
            let stored = case["stored"].as_str().expect("stored");
            let text = readable(stored, &directory);
            for label in case["shown"].as_array().expect("shown") {
                let label = label.as_str().expect("label");
                let name = match label.split_once(':') {
                    Some(("user", id)) => directory(Reference::User(id.parse().expect("id"))),
                    Some(("role", id)) => directory(Reference::Role(id.parse().expect("id"))),
                    Some(("channel", id)) => directory(Reference::Channel(id.parse().expect("id"))),
                    _ => Some(format!("@{label}")),
                }
                .expect("a known name");
                assert!(
                    text.contains(&name) || text.contains(SPOILER_VEIL),
                    "{stored:?} -> {text:?} lacks {name}"
                );
            }
        }
    }

    #[test]
    fn the_scan_finds_the_mentions_the_renderer_shows_across_the_shared_corpus() {
        let corpus: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../docs/protocol/mentions-corpus.json"
        ))
        .expect("the shared corpus is valid JSON");
        let entries = corpus.as_array().expect("a list of entries");
        assert!(entries.len() >= 1000);
        for entry in entries {
            let text = entry["text"].as_str().expect("text");
            let expected: Vec<String> = entry["live"]
                .as_array()
                .expect("live")
                .iter()
                .map(|value| value.as_str().expect("label").to_string())
                .collect();
            let found: Vec<String> = live_spots(text)
                .iter()
                .filter_map(|spot| label(text, spot))
                .collect();
            assert_eq!(found, expected, "{text:?}");
        }
    }
}
