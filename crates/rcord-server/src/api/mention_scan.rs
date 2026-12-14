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
}

impl<'a> Part<'a> {
    fn at(self, index: usize) -> Option<u16> {
        at(self.units, index)
    }

    fn starts(self, index: usize, prefix: &str) -> bool {
        starts_with(self.units, index, prefix)
    }

    fn slice(self, start: usize, end: usize, record: bool) -> Part<'a> {
        Part {
            units: &self.units[start..end],
            base: self.base + start,
            record,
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
                    index = end;
                }
                None => {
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
        self.parse(part.slice(start, end, false), depth + 1)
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
        self.parse(part.slice(start, close, part.record), depth + 1);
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

struct Scanner<'a> {
    units: &'a [u16],
    spots: Vec<RawSpot>,
    steps: usize,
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
        let mut inline = Inline {
            map: &map,
            spots: &mut self.spots,
            steps: &mut self.steps,
        };
        inline.parse(
            Part {
                units: &block,
                base: 0,
                record: true,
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
                self.inline(&pending);
                pending.clear();
                quote = false;
                let skip = if heading { hashes + 1 } else { 3 };
                self.inline(std::slice::from_ref(&(line_start + skip..line_end)));
            } else {
                let quoted = if line.len() == 1 && line[0] == unit('>') {
                    Some(line_end..line_end)
                } else if starts_with(line, 0, "> ") {
                    Some(line_start + 2..line_end)
                } else {
                    None
                };
                if quoted.is_some() != quote {
                    self.inline(&pending);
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
        self.inline(&pending);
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
            cursor = close + 3;
        }
        if cursor < self.units.len() {
            self.text_blocks(cursor, self.units.len());
        }
    }
}

fn scan(content: &str) -> (Vec<Spot>, usize) {
    let text = normalized(content);
    let mut scanner = Scanner {
        units: &text.units,
        spots: Vec::new(),
        steps: 0,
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
