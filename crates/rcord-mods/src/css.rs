use crate::RESERVED_Z_INDEX;

pub const CSS_BUDGET_BYTES: usize = 256 * 1024;
pub const CSS_NESTING_MAX: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ws,
    Comment,
    Ident,
    Function,
    At,
    Hash,
    Str,
    BadStr,
    Url,
    BadUrl,
    Number,
    Percentage,
    Dimension,
    Delim,
    Colon,
    Semicolon,
    Comma,
    OpenSquare,
    CloseSquare,
    OpenParen,
    CloseParen,
    OpenCurly,
    CloseCurly,
    Cdo,
    Cdc,
}

#[derive(Debug, Clone)]
struct Token {
    kind: Kind,
    value: String,
}

impl Token {
    fn new(kind: Kind, value: impl Into<String>) -> Self {
        Self {
            kind,
            value: value.into(),
        }
    }
}

fn is_digit(c: Option<char>) -> bool {
    matches!(c, Some('0'..='9'))
}

fn is_hex(c: Option<char>) -> bool {
    matches!(c, Some(value) if value.is_ascii_hexdigit())
}

fn is_name_start(c: Option<char>) -> bool {
    match c {
        Some(value) => value.is_ascii_alphabetic() || value == '_' || value as u32 >= 0x80,
        None => false,
    }
}

fn is_name(c: Option<char>) -> bool {
    is_name_start(c) || is_digit(c) || c == Some('-')
}

fn is_newline(c: Option<char>) -> bool {
    matches!(c, Some('\n') | Some('\r') | Some('\u{c}'))
}

fn is_space(c: Option<char>) -> bool {
    matches!(c, Some(' ') | Some('\t')) || is_newline(c)
}

fn valid_escape(first: Option<char>, second: Option<char>) -> bool {
    first == Some('\\') && second.is_some() && !is_newline(second)
}

fn starts_ident(a: Option<char>, b: Option<char>, c: Option<char>) -> bool {
    if a == Some('-') {
        return is_name_start(b) || b == Some('-') || valid_escape(b, c);
    }
    if is_name_start(a) {
        return true;
    }
    valid_escape(a, b)
}

fn starts_number(a: Option<char>, b: Option<char>, c: Option<char>) -> bool {
    if a == Some('+') || a == Some('-') {
        return is_digit(b) || (b == Some('.') && is_digit(c));
    }
    if a == Some('.') {
        return is_digit(b);
    }
    is_digit(a)
}

struct Tokenizer {
    chars: Vec<char>,
    index: usize,
}

impl Tokenizer {
    fn new(source: &str) -> Self {
        let normalized = source
            .replace("\r\n", "\n")
            .replace(['\r', '\u{c}'], "\n")
            .replace('\0', "\u{fffd}");
        Self {
            chars: normalized.chars().collect(),
            index: 0,
        }
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.index + offset).copied()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.chars.get(self.index).copied();
        self.index += 1;
        c
    }

    fn escape(&mut self) -> String {
        let first = match self.take() {
            Some(value) => value,
            None => return "\u{fffd}".into(),
        };
        if first.is_ascii_hexdigit() {
            let mut hex = String::from(first);
            while hex.len() < 6 && is_hex(self.peek(0)) {
                if let Some(next) = self.take() {
                    hex.push(next);
                }
            }
            if is_space(self.peek(0)) {
                self.take();
            }
            let point = u32::from_str_radix(&hex, 16).unwrap_or(0);
            return match char::from_u32(point) {
                Some(value) if point != 0 => value.to_string(),
                _ => "\u{fffd}".into(),
            };
        }
        first.to_string()
    }

    fn name(&mut self) -> String {
        let mut result = String::new();
        loop {
            let c = self.peek(0);
            if is_name(c) {
                if let Some(value) = self.take() {
                    result.push(value);
                }
            } else if valid_escape(c, self.peek(1)) {
                self.take();
                result.push_str(&self.escape());
            } else {
                return result;
            }
        }
    }

    fn numeric(&mut self) -> Token {
        let mut repr = String::new();
        if matches!(self.peek(0), Some('+') | Some('-')) {
            repr.extend(self.take());
        }
        while is_digit(self.peek(0)) {
            repr.extend(self.take());
        }
        if self.peek(0) == Some('.') && is_digit(self.peek(1)) {
            repr.extend(self.take());
            while is_digit(self.peek(0)) {
                repr.extend(self.take());
            }
        }
        let e = self.peek(0);
        if matches!(e, Some('e') | Some('E'))
            && (is_digit(self.peek(1))
                || (matches!(self.peek(1), Some('+') | Some('-')) && is_digit(self.peek(2))))
        {
            repr.extend(self.take());
            if matches!(self.peek(0), Some('+') | Some('-')) {
                repr.extend(self.take());
            }
            while is_digit(self.peek(0)) {
                repr.extend(self.take());
            }
        }
        if starts_ident(self.peek(0), self.peek(1), self.peek(2)) {
            self.name();
            return Token::new(Kind::Dimension, repr);
        }
        if self.peek(0) == Some('%') {
            self.take();
            return Token::new(Kind::Percentage, repr);
        }
        Token::new(Kind::Number, repr)
    }

    fn string(&mut self, quote: char) -> Token {
        let mut value = String::new();
        loop {
            let c = self.take();
            match c {
                None => return Token::new(Kind::Str, value),
                Some(current) if current == quote => return Token::new(Kind::Str, value),
                Some(_) if is_newline(c) => {
                    self.index -= 1;
                    return Token::new(Kind::BadStr, value);
                }
                Some('\\') => {
                    let next = self.peek(0);
                    if next.is_none() {
                        continue;
                    }
                    if is_newline(next) {
                        self.take();
                        continue;
                    }
                    value.push_str(&self.escape());
                }
                Some(current) => value.push(current),
            }
        }
    }

    fn bad_url(&mut self, value: String) -> Token {
        loop {
            let c = self.take();
            if c.is_none() || c == Some(')') {
                return Token::new(Kind::BadUrl, value);
            }
            if valid_escape(c, self.peek(0)) {
                self.escape();
            }
        }
    }

    fn url(&mut self) -> Token {
        while is_space(self.peek(0)) {
            self.take();
        }
        let mut value = String::new();
        loop {
            let c = self.take();
            let current = match c {
                None | Some(')') => return Token::new(Kind::Url, value),
                Some(current) => current,
            };
            if is_space(c) {
                while is_space(self.peek(0)) {
                    self.take();
                }
                if self.peek(0) == Some(')') || self.peek(0).is_none() {
                    self.take();
                    return Token::new(Kind::Url, value);
                }
                return self.bad_url(value);
            }
            let code = current as u32;
            if current == '"'
                || current == '\''
                || current == '('
                || code <= 0x08
                || code == 0x0b
                || (0x0e..=0x1f).contains(&code)
                || code == 0x7f
            {
                return self.bad_url(value);
            }
            if current == '\\' {
                if valid_escape(c, self.peek(0)) {
                    value.push_str(&self.escape());
                    continue;
                }
                return self.bad_url(value);
            }
            value.push(current);
        }
    }

    fn ident_like(&mut self) -> Token {
        let name = self.name();
        if name.to_lowercase() == "url" && self.peek(0) == Some('(') {
            self.take();
            let mut offset = 0;
            while is_space(self.peek(offset)) && is_space(self.peek(offset + 1)) {
                offset += 1;
            }
            let next = if is_space(self.peek(offset)) {
                self.peek(offset + 1)
            } else {
                self.peek(offset)
            };
            if next == Some('"') || next == Some('\'') {
                return Token::new(Kind::Function, name);
            }
            return self.url();
        }
        if self.peek(0) == Some('(') {
            self.take();
            return Token::new(Kind::Function, name);
        }
        Token::new(Kind::Ident, name)
    }

    fn next_token(&mut self) -> Option<Token> {
        let c = self.peek(0)?;
        if c == '/' && self.peek(1) == Some('*') {
            self.take();
            self.take();
            while self.peek(0).is_some()
                && !(self.peek(0) == Some('*') && self.peek(1) == Some('/'))
            {
                self.take();
            }
            self.take();
            self.take();
            return Some(Token::new(Kind::Comment, ""));
        }
        if is_space(Some(c)) {
            while is_space(self.peek(0)) {
                self.take();
            }
            return Some(Token::new(Kind::Ws, " "));
        }
        if c == '"' || c == '\'' {
            self.take();
            return Some(self.string(c));
        }
        if c == '#' {
            if is_name(self.peek(1)) || valid_escape(self.peek(1), self.peek(2)) {
                self.take();
                let name = self.name();
                return Some(Token::new(Kind::Hash, name));
            }
            self.take();
            return Some(Token::new(Kind::Delim, "#"));
        }
        if starts_number(Some(c), self.peek(1), self.peek(2)) {
            return Some(self.numeric());
        }
        if c == '<'
            && self.peek(1) == Some('!')
            && self.peek(2) == Some('-')
            && self.peek(3) == Some('-')
        {
            self.index += 4;
            return Some(Token::new(Kind::Cdo, ""));
        }
        if c == '-' && self.peek(1) == Some('-') && self.peek(2) == Some('>') {
            self.index += 3;
            return Some(Token::new(Kind::Cdc, ""));
        }
        if starts_ident(Some(c), self.peek(1), self.peek(2)) {
            return Some(self.ident_like());
        }
        if c == '@' {
            self.take();
            if starts_ident(self.peek(0), self.peek(1), self.peek(2)) {
                let name = self.name();
                return Some(Token::new(Kind::At, name));
            }
            return Some(Token::new(Kind::Delim, "@"));
        }
        self.take();
        let kind = match c {
            ':' => Kind::Colon,
            ';' => Kind::Semicolon,
            ',' => Kind::Comma,
            '[' => Kind::OpenSquare,
            ']' => Kind::CloseSquare,
            '(' => Kind::OpenParen,
            ')' => Kind::CloseParen,
            '{' => Kind::OpenCurly,
            '}' => Kind::CloseCurly,
            _ => Kind::Delim,
        };
        Some(Token::new(kind, c.to_string()))
    }
}

fn tokenize(source: &str) -> Vec<Token> {
    let mut tokenizer = Tokenizer::new(source);
    let mut tokens = Vec::new();
    while let Some(token) = tokenizer.next_token() {
        tokens.push(token);
    }
    tokens
}

enum Item {
    Declaration {
        name: String,
        value: Vec<Token>,
    },
    Style {
        prelude: Vec<Token>,
        items: Vec<Item>,
    },
    At {
        name: String,
        prelude: Vec<Token>,
        items: Option<Vec<Item>>,
    },
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn peek_kind(&self) -> Option<Kind> {
        self.peek().map(|token| token.kind)
    }

    fn skip_space(&mut self) {
        while matches!(self.peek_kind(), Some(Kind::Ws) | Some(Kind::Comment)) {
            self.index += 1;
        }
    }

    fn component(&mut self, into: &mut Vec<Token>) {
        let token = self.tokens[self.index].clone();
        self.index += 1;
        let closer = match token.kind {
            Kind::OpenParen | Kind::Function => Some(Kind::CloseParen),
            Kind::OpenSquare => Some(Kind::CloseSquare),
            Kind::OpenCurly => Some(Kind::CloseCurly),
            _ => None,
        };
        into.push(token);
        let Some(closer) = closer else {
            return;
        };
        while self.index < self.tokens.len() {
            if self.tokens[self.index].kind == closer {
                into.push(self.tokens[self.index].clone());
                self.index += 1;
                return;
            }
            self.component(into);
        }
    }

    fn block(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        loop {
            self.skip_space();
            let Some(kind) = self.peek_kind() else {
                return items;
            };
            match kind {
                Kind::CloseCurly => {
                    self.index += 1;
                    return items;
                }
                Kind::Semicolon => {
                    self.index += 1;
                    continue;
                }
                Kind::At => {
                    items.push(self.at_rule());
                    continue;
                }
                _ => {}
            }
            let mut collected = Vec::new();
            let mut nested = false;
            while self.index < self.tokens.len() {
                let next = self.tokens[self.index].kind;
                if next == Kind::Semicolon || next == Kind::CloseCurly {
                    break;
                }
                if next == Kind::OpenCurly {
                    nested = true;
                    break;
                }
                self.component(&mut collected);
            }
            if nested {
                self.index += 1;
                let inner = self.block();
                items.push(Item::Style {
                    prelude: collected,
                    items: inner,
                });
                continue;
            }
            if self.peek_kind() == Some(Kind::Semicolon) {
                self.index += 1;
            }
            if let Some(declaration) = to_declaration(&collected) {
                items.push(declaration);
            }
        }
    }

    fn at_rule(&mut self) -> Item {
        let name = self.tokens[self.index].value.to_lowercase();
        self.index += 1;
        let mut prelude = Vec::new();
        while self.index < self.tokens.len() {
            match self.tokens[self.index].kind {
                Kind::Semicolon => {
                    self.index += 1;
                    return Item::At {
                        name,
                        prelude,
                        items: None,
                    };
                }
                Kind::CloseCurly => {
                    return Item::At {
                        name,
                        prelude,
                        items: None,
                    }
                }
                Kind::OpenCurly => {
                    self.index += 1;
                    let items = self.block();
                    return Item::At {
                        name,
                        prelude,
                        items: Some(items),
                    };
                }
                _ => self.component(&mut prelude),
            }
        }
        Item::At {
            name,
            prelude,
            items: None,
        }
    }

    fn stylesheet(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        loop {
            self.skip_space();
            let Some(kind) = self.peek_kind() else {
                return items;
            };
            if matches!(
                kind,
                Kind::Cdo | Kind::Cdc | Kind::Semicolon | Kind::CloseCurly
            ) {
                self.index += 1;
                continue;
            }
            if kind == Kind::At {
                items.push(self.at_rule());
                continue;
            }
            let mut prelude = Vec::new();
            let mut opened = false;
            while self.index < self.tokens.len() {
                if self.tokens[self.index].kind == Kind::OpenCurly {
                    opened = true;
                    self.index += 1;
                    break;
                }
                self.component(&mut prelude);
            }
            if opened {
                let inner = self.block();
                items.push(Item::Style {
                    prelude,
                    items: inner,
                });
            }
        }
    }
}

fn blank(token: &Token) -> bool {
    matches!(token.kind, Kind::Ws | Kind::Comment)
}

fn trim_space(tokens: &[Token]) -> Vec<Token> {
    let mut start = 0;
    let mut end = tokens.len();
    while start < end && blank(&tokens[start]) {
        start += 1;
    }
    while end > start && blank(&tokens[end - 1]) {
        end -= 1;
    }
    tokens[start..end].to_vec()
}

fn to_declaration(tokens: &[Token]) -> Option<Item> {
    let trimmed = trim_space(tokens);
    let head = trimmed.first()?;
    if head.kind != Kind::Ident {
        return None;
    }
    let mut index = 1;
    while trimmed.get(index).is_some_and(blank) {
        index += 1;
    }
    if trimmed.get(index).map(|token| token.kind) != Some(Kind::Colon) {
        return None;
    }
    let mut value = trim_space(&trimmed[index + 1..]);
    if value
        .last()
        .is_some_and(|last| last.kind == Kind::Ident && last.value.to_lowercase() == "important")
    {
        let before = trim_space(&value[..value.len() - 1]);
        if before
            .last()
            .is_some_and(|bang| bang.kind == Kind::Delim && bang.value == "!")
        {
            value = trim_space(&before[..before.len() - 1]);
        }
    }
    Some(Item::Declaration {
        name: head.value.clone(),
        value,
    })
}

const ALLOWED_AT_RULES: [&str; 11] = [
    "media",
    "supports",
    "keyframes",
    "-webkit-keyframes",
    "font-face",
    "layer",
    "container",
    "scope",
    "property",
    "counter-style",
    "starting-style",
];
const BLOCK_AT_RULES: [&str; 6] = [
    "media",
    "supports",
    "layer",
    "container",
    "scope",
    "starting-style",
];
const URL_FUNCTIONS: [&str; 2] = ["url", "src"];
const IMAGE_FUNCTIONS: [&str; 4] = ["image-set", "-webkit-image-set", "image", "src"];
const NETWORK_SCHEMES: [&str; 5] = ["http:", "https:", "ftp:", "ws:", "wss:"];
const SCRIPT_SCHEMES: [&str; 2] = ["javascript:", "vbscript:"];
const SENSITIVE_ATTRIBUTES: [&str; 5] = [
    "value",
    "autocomplete",
    "data-token",
    "data-secret",
    "data-code",
];
const SENSITIVE_PARTS: [&str; 12] = [
    "pass",
    "token",
    "secret",
    "otp",
    "mfa",
    "csrf",
    "backup",
    "recovery",
    "credential",
    "apikey",
    "api-key",
    "private",
];
const SENSITIVE_KEYWORDS: [&str; 15] = [
    "password",
    "passwd",
    "token",
    "secret",
    "totp",
    "otp",
    "mfa",
    "csrf",
    "backup",
    "recovery",
    "credential",
    "apikey",
    "api-key",
    "private",
    "one-time-code",
];
const SAFE_INPUT_TYPES: [&str; 17] = [
    "text", "search", "checkbox", "radio", "range", "number", "url", "color", "file", "button",
    "submit", "reset", "date", "time", "email", "tel", "image",
];
const MATH_FUNCTIONS: [&str; 23] = [
    "calc",
    "min",
    "max",
    "clamp",
    "round",
    "mod",
    "rem",
    "abs",
    "sign",
    "pow",
    "sqrt",
    "hypot",
    "log",
    "exp",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "-webkit-calc",
    "-moz-calc",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Image,
    Font,
}

fn clean_url(value: &str) -> String {
    let stripped: String = value
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    stripped
        .trim_matches(|c: char| (c as u32) <= 0x20)
        .to_lowercase()
}

fn image_data(cleaned: &str) -> bool {
    ["png", "jpeg", "gif", "webp", "avif", "svg+xml"]
        .iter()
        .any(|kind| {
            let prefix = format!("data:image/{kind}");
            cleaned.starts_with(&prefix)
                && matches!(
                    cleaned[prefix.len()..].chars().next(),
                    Some(';') | Some(',')
                )
        })
}

fn font_data(cleaned: &str) -> bool {
    let rest = if let Some(rest) = cleaned.strip_prefix("data:font/") {
        rest
    } else if let Some(rest) = cleaned.strip_prefix("data:application/font-") {
        rest
    } else if let Some(rest) = cleaned.strip_prefix("data:application/x-font-") {
        rest
    } else {
        return false;
    };
    let subtype: String = rest
        .chars()
        .take_while(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '+' | '-')
        })
        .collect();
    !subtype.is_empty() && matches!(rest[subtype.len()..].chars().next(), Some(';') | Some(','))
}

fn url_verdict(value: &str, context: Context) -> Option<&'static str> {
    let cleaned = clean_url(value);
    if SCRIPT_SCHEMES
        .iter()
        .any(|scheme| cleaned.starts_with(scheme))
    {
        return Some("script-scheme");
    }
    if cleaned.starts_with("//")
        || cleaned.starts_with("\\\\")
        || NETWORK_SCHEMES
            .iter()
            .any(|scheme| cleaned.starts_with(scheme))
    {
        return Some("network-url");
    }
    if context == Context::Image && (cleaned.starts_with('#') || image_data(&cleaned)) {
        return None;
    }
    if context == Context::Font && font_data(&cleaned) {
        return None;
    }
    Some("unsafe-url")
}

fn sensitive_word(value: &str) -> bool {
    let lowered = value.to_lowercase();
    SENSITIVE_PARTS.iter().any(|part| lowered.contains(part))
}

fn attribute_sensitive(name: &str, operator: &str, value: Option<&str>, negated: bool) -> bool {
    if SENSITIVE_ATTRIBUTES.contains(&name) || sensitive_word(name) {
        return true;
    }
    let Some(value) = value else {
        return false;
    };
    if sensitive_word(value) {
        return true;
    }
    if operator != "="
        && SENSITIVE_KEYWORDS
            .iter()
            .any(|keyword| keyword.contains(value))
    {
        return true;
    }
    name == "type" && (operator != "=" || !SAFE_INPUT_TYPES.contains(&value) || negated)
}

fn attribute_issue(inside: &[Token], negated: bool) -> bool {
    let parts: Vec<&Token> = inside.iter().filter(|part| !blank(part)).collect();
    if parts
        .iter()
        .any(|part| !matches!(part.kind, Kind::Ident | Kind::Str | Kind::Delim))
    {
        return true;
    }
    let Some(name_index) = parts.iter().position(|part| part.kind == Kind::Ident) else {
        return true;
    };
    let name = parts[name_index].value.to_lowercase();
    let mut cursor = name_index + 1;
    let mut operator = String::new();
    while let Some(part) = parts.get(cursor) {
        if part.kind != Kind::Delim {
            break;
        }
        operator.push_str(&part.value);
        cursor += 1;
    }
    let value = if operator.is_empty() {
        None
    } else {
        parts.get(cursor).map(|target| target.value.to_lowercase())
    };
    attribute_sensitive(&name, &operator, value.as_deref(), negated)
}

fn selector_issue(prelude: &[Token]) -> bool {
    let mut stack: Vec<String> = Vec::new();
    let mut index = 0;
    while index < prelude.len() {
        let token = &prelude[index];
        match token.kind {
            Kind::Function => {
                stack.push(token.value.to_lowercase());
                index += 1;
                continue;
            }
            Kind::OpenParen => {
                stack.push("(".into());
                index += 1;
                continue;
            }
            Kind::CloseParen => {
                stack.pop();
                index += 1;
                continue;
            }
            _ => {}
        }
        if token.kind == Kind::Hash && sensitive_word(&token.value) {
            return true;
        }
        if token.kind == Kind::Delim
            && token.value == "."
            && prelude
                .get(index + 1)
                .is_some_and(|next| next.kind == Kind::Ident && sensitive_word(&next.value))
        {
            return true;
        }
        if token.kind != Kind::OpenSquare {
            index += 1;
            continue;
        }
        let mut inside = Vec::new();
        let mut depth = 1;
        let mut cursor = index + 1;
        while cursor < prelude.len() && depth > 0 {
            let next = &prelude[cursor];
            if next.kind == Kind::OpenSquare {
                depth += 1;
            } else if next.kind == Kind::CloseSquare {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            inside.push(next.clone());
            cursor += 1;
        }
        if attribute_issue(&inside, stack.iter().any(|entry| entry == "not")) {
            return true;
        }
        index = cursor + 1;
    }
    false
}

fn protected_name(value: &str) -> bool {
    let lowered = value.to_lowercase();
    lowered.contains("rcord-protected") || lowered.contains("rcord-safe-guard")
}

fn protected_selector(prelude: &[Token]) -> bool {
    prelude.iter().any(|token| {
        matches!(token.kind, Kind::Ident | Kind::Hash | Kind::Str) && protected_name(&token.value)
    })
}

fn protected_declaration(name: &str, tokens: &[Token]) -> bool {
    protected_name(name)
        || tokens.iter().any(|token| {
            matches!(token.kind, Kind::Ident | Kind::Function) && protected_name(&token.value)
        })
}

fn number_of(token: &Token) -> Option<f64> {
    if !matches!(
        token.kind,
        Kind::Number | Kind::Dimension | Kind::Percentage
    ) {
        return None;
    }
    match token.value.parse::<f64>() {
        Ok(value) if value.is_finite() => Some(value.abs()),
        _ => Some(f64::INFINITY),
    }
}

fn reserved_value(name: &str, tokens: &[Token]) -> bool {
    let lowered = name.to_lowercase();
    let custom = lowered.starts_with("--");
    if !custom && lowered != "z-index" {
        return false;
    }
    if tokens
        .iter()
        .any(|token| number_of(token).unwrap_or(0.0) >= RESERVED_Z_INDEX)
    {
        return true;
    }
    let functions: Vec<String> = tokens
        .iter()
        .filter(|token| token.kind == Kind::Function)
        .map(|token| token.value.to_lowercase())
        .collect();
    if !custom {
        return functions.iter().any(|function| function != "var");
    }
    if !functions
        .iter()
        .any(|function| MATH_FUNCTIONS.contains(&function.as_str()))
    {
        return false;
    }
    if functions
        .iter()
        .any(|function| matches!(function.as_str(), "pow" | "exp" | "hypot"))
    {
        return true;
    }
    let product = tokens
        .iter()
        .filter_map(number_of)
        .filter(|value| *value > 1.0)
        .fold(1.0, |product, value| product * value);
    product >= RESERVED_Z_INDEX
}

fn value_issue(tokens: &[Token], context: Context, custom: bool) -> Option<&'static str> {
    let mut stack: Vec<String> = Vec::new();
    for token in tokens {
        match token.kind {
            Kind::BadUrl | Kind::BadStr => return Some("syntax"),
            Kind::Url => {
                if let Some(verdict) = url_verdict(&token.value, context) {
                    return Some(verdict);
                }
            }
            Kind::Function => {
                let name = token.value.to_lowercase();
                if name == "expression" || name.ends_with("-expression") {
                    return Some("expression");
                }
                if name == "var"
                    && stack.iter().any(|outer| {
                        IMAGE_FUNCTIONS.contains(&outer.as_str())
                            || URL_FUNCTIONS.contains(&outer.as_str())
                    })
                {
                    return Some("unsafe-url");
                }
                stack.push(name);
            }
            Kind::OpenParen => stack.push("(".into()),
            Kind::CloseParen => {
                stack.pop();
            }
            Kind::Ident => {
                let lowered = token.value.to_lowercase();
                if lowered == "expression" {
                    return Some("expression");
                }
                if stack.last().map(String::as_str) == Some("attr")
                    && (SENSITIVE_ATTRIBUTES.contains(&lowered.as_str())
                        || sensitive_word(&lowered))
                {
                    return Some("sensitive-selector");
                }
            }
            Kind::Str => {
                let cleaned = clean_url(&token.value);
                if SCRIPT_SCHEMES.iter().any(|scheme| cleaned.contains(scheme)) {
                    return Some("script-scheme");
                }
                match stack.last() {
                    Some(top)
                        if URL_FUNCTIONS.contains(&top.as_str())
                            || IMAGE_FUNCTIONS.contains(&top.as_str()) =>
                    {
                        if let Some(verdict) = url_verdict(&token.value, context) {
                            return Some(verdict);
                        }
                    }
                    _ => {
                        if custom && url_verdict(&token.value, context) == Some("network-url") {
                            return Some("network-url");
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn balanced(tokens: &[Token]) -> bool {
    let mut stack: Vec<Kind> = Vec::new();
    for token in tokens {
        match token.kind {
            Kind::Function | Kind::OpenParen => stack.push(Kind::CloseParen),
            Kind::OpenSquare => stack.push(Kind::CloseSquare),
            Kind::OpenCurly => stack.push(Kind::CloseCurly),
            Kind::CloseParen | Kind::CloseSquare | Kind::CloseCurly
                if stack.pop() != Some(token.kind) =>
            {
                return false;
            }
            _ => {}
        }
    }
    stack.is_empty()
}

fn declaration_issue(name: &str, value: &[Token], context: Context) -> Option<&'static str> {
    let lowered = name.to_lowercase();
    if !balanced(value) {
        return Some("syntax");
    }
    if lowered == "behavior" || lowered == "-ms-behavior" {
        return Some("behavior");
    }
    if lowered == "-moz-binding" || lowered == "binding" {
        return Some("binding");
    }
    if protected_declaration(name, value) || reserved_value(name, value) {
        return Some("protected");
    }
    value_issue(value, context, lowered.starts_with("--")).map(|issue| {
        if context == Context::Font && issue != "script-scheme" {
            "font-face"
        } else {
            issue
        }
    })
}

fn items_issue(items: &[Item], context: Context, depth: usize) -> Option<&'static str> {
    for item in items {
        let issue = match item {
            Item::Declaration { name, value } => declaration_issue(name, value, context),
            other => rule_issue(other, depth + 1),
        };
        if issue.is_some() {
            return issue;
        }
    }
    None
}

fn rule_issue(item: &Item, depth: usize) -> Option<&'static str> {
    if depth > 12 {
        return Some("syntax");
    }
    match item {
        Item::Declaration { .. } => None,
        Item::Style { prelude, items } => {
            let prelude = trim_space(prelude);
            if prelude.is_empty() || !balanced(&prelude) {
                return Some("syntax");
            }
            if protected_selector(&prelude) {
                return Some("protected");
            }
            if selector_issue(&prelude) {
                return Some("sensitive-selector");
            }
            if let Some(issue) = value_issue(&prelude, Context::Image, false) {
                return Some(issue);
            }
            items_issue(items, Context::Image, depth)
        }
        Item::At {
            name,
            prelude,
            items,
        } => {
            if name == "charset" {
                return None;
            }
            if name == "import" {
                return Some("import");
            }
            if !ALLOWED_AT_RULES.contains(&name.as_str()) {
                return Some("at-rule");
            }
            let prelude = trim_space(prelude);
            if !balanced(&prelude) {
                return Some("syntax");
            }
            if protected_selector(&prelude) {
                return Some("protected");
            }
            if selector_issue(&prelude) {
                return Some("sensitive-selector");
            }
            if let Some(issue) = value_issue(&prelude, Context::Image, false) {
                return Some(issue);
            }
            let Some(items) = items else {
                return if name == "layer" {
                    None
                } else {
                    Some("syntax")
                };
            };
            if name == "font-face" {
                let external = items.iter().any(|entry| match entry {
                    Item::Declaration { name, value } if name.to_lowercase() == "src" => {
                        value_issue(value, Context::Font, false).is_some()
                    }
                    _ => false,
                });
                if external
                    || items
                        .iter()
                        .any(|entry| !matches!(entry, Item::Declaration { .. }))
                {
                    return Some("font-face");
                }
            }
            let context = if name == "font-face" {
                Context::Font
            } else {
                Context::Image
            };
            if BLOCK_AT_RULES.contains(&name.as_str())
                || name == "keyframes"
                || name == "-webkit-keyframes"
            {
                items_issue(items, context, depth)
            } else {
                for entry in items {
                    if let Item::Declaration { name, value } = entry {
                        if let Some(issue) = declaration_issue(name, value, context) {
                            return Some(issue);
                        }
                    }
                }
                None
            }
        }
    }
}

fn too_deep(tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    for token in tokens {
        match token.kind {
            Kind::OpenParen | Kind::Function | Kind::OpenSquare | Kind::OpenCurly => {
                depth += 1;
                if depth > CSS_NESTING_MAX {
                    return true;
                }
            }
            Kind::CloseParen | Kind::CloseSquare | Kind::CloseCurly => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    false
}

pub fn css_issue(source: &str) -> Option<&'static str> {
    if source.len() > CSS_BUDGET_BYTES {
        return Some("budget");
    }
    let tokens = tokenize(source);
    if too_deep(&tokens) {
        return Some("syntax");
    }
    let mut parser = Parser { tokens, index: 0 };
    for item in parser.stylesheet() {
        if matches!(item, Item::Declaration { .. }) {
            continue;
        }
        if let Some(issue) = rule_issue(&item, 0) {
            return Some(issue);
        }
    }
    None
}
