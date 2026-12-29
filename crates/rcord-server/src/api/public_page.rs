use super::mention_scan::{marked, marks, readable, Reference};
use crate::app::escape_attribute;
use rcord_proto::canonical::canonical_username;
use rcord_proto::ids::{AttachmentId, MessageId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use time::OffsetDateTime;

pub(super) const MEMBER: &str = "Membre";
const VEILED: &str = "Contenu masqué";
const VEILED_PICTURE: &str = "Image masquée";
const OTHER_FILE: &str = "Pièce jointe";
const POLL: &str = "Sondage";
const STICKER: &str = "Autocollant";
const INNER_ADDRESS: &str = "lien interne";
const HELD_LABEL: char = marks::LAST;
const EXCERPT_CHARS: usize = 120;
const HANDLE_MAX_CHARS: usize = 32;
const HANDLE_ENDINGS_MAX: usize = 3;
const PICTURE_MAX_EDGE: i64 = 480;
const CROWDS: [&str; 2] = ["everyone", "here"];
const PRIVATE_PATHS: [&str; 4] = ["/api/v1/", "/channels/", "/invite/", "rcord://"];
const PUBLIC_PATH: &str = "/public/";
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

const STYLE: &str = "\
:root{color-scheme:light dark;--fond:#fff;--texte:#1b1d22;--doux:#555b66;--trait:#d9dce3;--lien:#1f57c3;--bloc:#f1f2f5}\
@media (prefers-color-scheme:dark){:root{--fond:#16181d;--texte:#eceef2;--doux:#a9afbb;--trait:#30343d;--lien:#8ab4ff;--bloc:#20242c}}\
*{box-sizing:border-box}body{margin:0;background:var(--fond);color:var(--texte);font:16px/1.5 system-ui,sans-serif}\
main{max-width:46rem;margin:0 auto;padding:1.5rem 1rem 3rem}a{color:var(--lien)}\
header{border-bottom:1px solid var(--trait);padding-bottom:1rem}h1{font-size:1.4rem;margin:0;overflow-wrap:anywhere}\
header p{margin:.35rem 0 0;color:var(--doux);overflow-wrap:anywhere}\
ol{list-style:none;margin:0;padding:0}li{padding:1rem 0;border-bottom:1px solid var(--trait)}\
.qui{font-weight:600}time,.note,.reponse,small{color:var(--doux);font-size:.875rem}\
.reponse{margin:0 0 .25rem;padding-left:.6rem;border-left:2px solid var(--trait)}\
.texte{overflow-wrap:anywhere;unicode-bidi:isolate}.texte p,.texte blockquote,.texte h3,.texte pre{margin:.35rem 0;white-space:pre-wrap}\
.texte h3{font-size:1.1rem}blockquote{padding-left:.75rem;border-left:3px solid var(--trait)}\
code,pre{font-family:ui-monospace,monospace;font-size:.875rem;background:var(--bloc);border-radius:4px}code{padding:0 .25rem}pre{padding:.6rem;overflow-x:auto}\
.voile{background:var(--bloc);color:var(--doux);border-radius:4px;padding:0 .35rem}\
img{display:block;max-width:100%;height:auto;margin:.5rem 0;border-radius:6px}\
nav{display:flex;flex-wrap:wrap;gap:1rem;padding:1rem 0}nav a,.rejoindre{display:inline-block;padding:.6rem 0}\
footer{color:var(--doux);font-size:.875rem;padding-top:1rem}";

#[derive(Clone, Debug, Default)]
pub(super) struct Lexicon {
    pub names: HashMap<u64, String>,
    pub rooms: HashMap<u64, String>,
    pub accounts: HashMap<String, u64>,
    pub hosts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Picture {
    pub id: AttachmentId,
    pub width: i64,
    pub height: i64,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Picture(Picture),
    VeiledPicture,
    OtherFile,
    Poll,
    Sticker,
}

#[derive(Clone, Debug)]
pub(super) struct Quoted {
    pub author: u64,
    pub content: String,
    pub veiled: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub id: MessageId,
    pub author: u64,
    pub content: String,
    pub edited: bool,
    pub veiled: bool,
    pub reply: Option<Quoted>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Sheet {
    pub address: String,
    pub canonical: Option<String>,
    pub guild: String,
    pub room: String,
    pub topic: String,
    pub since: i64,
    pub invitation: Option<String>,
    pub entries: Vec<Entry>,
    pub older: Option<MessageId>,
    pub newer: Option<MessageId>,
    pub inner_page: bool,
}

fn name_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
}

fn joined_before(text: &str) -> bool {
    text.chars()
        .next_back()
        .is_some_and(|character| character.is_alphanumeric() || character == '_')
}

fn handle_at(rest: &str) -> &str {
    let end = rest
        .find(|character: char| !name_char(character))
        .unwrap_or(rest.len());
    &rest[..end]
}

fn readings(handle: &str) -> impl Iterator<Item = &str> {
    let kept = handle.trim_end_matches(['.', '-']).len();
    let longest = handle
        .char_indices()
        .nth(HANDLE_MAX_CHARS)
        .map_or(handle.len(), |(index, _)| index)
        .min(kept + HANDLE_ENDINGS_MAX);
    (kept.max(1)..=longest).rev().map(move |end| &handle[..end])
}

pub(super) fn handles<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found = HashSet::new();
    for text in texts {
        for (index, _) in text.match_indices('@') {
            found.extend(readings(handle_at(&text[index + 1..])).map(canonical_username));
        }
    }
    let mut listed: Vec<String> = found.into_iter().collect();
    listed.sort();
    listed
}

pub(super) fn written_handles<'a>(contents: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let shown: Vec<String> = contents
        .into_iter()
        .map(|content| marked(content, &|_| None))
        .collect();
    handles(shown.iter().map(String::as_str))
}

fn token_end(rest: &str, prefix: &str) -> Option<(u64, usize)> {
    let digits = rest.strip_prefix(prefix)?;
    let end = digits.find(|character: char| !character.is_ascii_digit())?;
    if end == 0 || !digits[end..].starts_with('>') {
        return None;
    }
    let id = digits[..end].parse().unwrap_or(0);
    Some((id, prefix.len() + end + 1))
}

fn emoji_end(rest: &str) -> Option<(&str, usize)> {
    let body = rest
        .strip_prefix("<a:")
        .or_else(|| rest.strip_prefix("<:"))?;
    let offset = rest.len() - body.len();
    let name_end = body.find(':')?;
    let name = &body[..name_end];
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let digits = &body[name_end + 1..];
    let end = digits.find(|character: char| !character.is_ascii_digit())?;
    (end > 0 && digits[end..].starts_with('>')).then_some((name, offset + name_end + 1 + end + 1))
}

impl Lexicon {
    pub fn name(&self, user: u64) -> &str {
        self.names.get(&user).map_or(MEMBER, String::as_str)
    }

    pub fn label(&self, reference: Reference) -> String {
        let named = match reference {
            Reference::User(id) => format!("@{}", self.name(id)),
            Reference::Role(_) => "@rôle".to_string(),
            Reference::Channel(id) => self
                .rooms
                .get(&id)
                .map_or_else(|| "#salon".to_string(), |name| format!("#{name}")),
        };
        named
            .chars()
            .filter(|character| !marks::reserved(*character))
            .collect()
    }

    pub fn inner_address(&self, word: &str) -> bool {
        let lowered = word.to_lowercase().replace('\\', "/");
        if PRIVATE_PATHS.iter().any(|path| lowered.contains(path)) {
            return true;
        }
        self.hosts.iter().any(|host| {
            lowered.match_indices(host.as_str()).any(|(index, _)| {
                let before = lowered[..index].chars().next_back();
                let after = &lowered[index + host.len()..];
                let bounded = !before.is_some_and(name_char)
                    && !after
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '-');
                let path = after
                    .find(['/', '?', '#'])
                    .map_or("", |start| &after[start..]);
                let climbs = path.contains("..") || path.contains("%2e");
                bounded && path.len() > 1 && (climbs || !path.starts_with(PUBLIC_PATH))
            })
        })
    }

    pub fn cleaned(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut start = 0;
        while start < text.len() {
            let rest = &text[start..];
            let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if word_end == 0 {
                let space = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..space]);
                start += space;
                continue;
            }
            let word = &rest[..word_end];
            if self.inner_address(word) {
                out.push_str(INNER_ADDRESS);
            } else {
                self.clean_word(word, &mut out);
            }
            start += word_end;
        }
        out
    }

    fn clean_word(&self, word: &str, out: &mut String) {
        let mut index = 0;
        while index < word.len() {
            let rest = &word[index..];
            let token = token_end(rest, "<@&")
                .map(|(id, end)| (Reference::Role(id), end))
                .or_else(|| {
                    token_end(rest, "<@!")
                        .or_else(|| token_end(rest, "<@"))
                        .map(|(id, end)| (Reference::User(id), end))
                })
                .or_else(|| token_end(rest, "<#").map(|(id, end)| (Reference::Channel(id), end)));
            if let Some((reference, end)) = token {
                out.push_str(&self.label(reference));
                index += end;
                continue;
            }
            if let Some((name, end)) = emoji_end(rest) {
                let _ = write!(out, ":{name}:");
                index += end;
                continue;
            }
            if let Some(after) = rest.strip_prefix('@') {
                if !joined_before(&word[..index]) {
                    if let Some((name, length)) = self.addressed(after) {
                        let _ = write!(out, "@{name}");
                        index += 1 + length;
                        continue;
                    }
                }
            }
            let step = rest.chars().next().map_or(1, char::len_utf8);
            out.push_str(&rest[..step]);
            index += step;
        }
    }

    fn addressed(&self, after: &str) -> Option<(&str, usize)> {
        let handle = handle_at(after);
        for name in readings(handle) {
            if let Some(user) = self.accounts.get(&canonical_username(name)) {
                return Some((self.name(*user), name.len()));
            }
        }
        let kept = handle.trim_end_matches(['.', '-']);
        (!kept.is_empty() && !CROWDS.contains(&kept)).then_some((MEMBER, kept.len()))
    }
}

fn escaped(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' | '\t' => out.push(character),
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => {}
            other if other.is_control() || marks::reserved(other) => {}
            other => out.push(other),
        }
    }
    out
}

pub(super) fn single_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

const FRAMES: [((char, char), &str, &str); 11] = [
    (marks::STRONG, "<strong>", "</strong>"),
    (marks::UNDERLINED, "<u>", "</u>"),
    (marks::SLANTED, "<em>", "</em>"),
    (marks::STRUCK, "<s>", "</s>"),
    (marks::CODE, "<code>", "</code>"),
    (marks::BLOCK, "<pre>", "</pre>"),
    (marks::PARAGRAPH, "<p>", "</p>"),
    (marks::QUOTE, "<blockquote>", "</blockquote>"),
    (marks::HEADING, "<h3>", "</h3>"),
    (marks::SMALL, "<p><small>", "</small></p>"),
    (marks::LABEL, "", ""),
];

pub(super) fn body(content: &str, words: &Lexicon) -> String {
    let label = |reference| Some(words.label(reference));
    let source = marked(content, &label);
    let mut html = String::with_capacity(source.len() * 2);
    let mut run = String::new();
    let mut address: Option<String> = None;
    let mut labelled = false;
    for character in source.chars() {
        if !marks::reserved(character) {
            run.push(character);
            continue;
        }
        let text = std::mem::take(&mut run);
        if character == marks::LINK_LABEL {
            address = Some(text);
            continue;
        }
        if character == marks::LINK.1 {
            html.push_str(&link(address.take().as_deref(), &text, words));
            continue;
        }
        if labelled {
            html.push_str(&escaped(&text));
        } else {
            html.push_str(&escaped(&words.cleaned(&text)));
        }
        labelled = character == marks::LABEL.0;
        if character == marks::VEIL {
            let _ = write!(html, "<span class=\"voile\">{VEILED}</span>");
        }
        for ((open, close), start, end) in FRAMES {
            if character == open {
                html.push_str(start);
            } else if character == close {
                html.push_str(end);
            }
        }
    }
    html.push_str(&escaped(&words.cleaned(&run)));
    html
}

fn link(address: Option<&str>, label: &str, words: &Lexicon) -> String {
    let Some(address) = address else {
        return escaped(&words.cleaned(label));
    };
    let bare = address == label;
    let web = address.starts_with("https://") || address.starts_with("http://");
    if words.inner_address(address) || !web {
        return if bare {
            escaped(INNER_ADDRESS)
        } else {
            escaped(&words.cleaned(label))
        };
    }
    let shown = if bare {
        escaped(label)
    } else {
        escaped(&words.cleaned(label))
    };
    format!(
        "<a href=\"{}\" rel=\"nofollow noopener noreferrer ugc\">{shown}</a>",
        escape_attribute(address)
    )
}

fn with_labels(text: &str, labels: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, part) in text.split(HELD_LABEL).enumerate() {
        if index % 2 == 0 {
            out.push_str(part);
        } else if let Some(label) = part.parse().ok().and_then(|at: usize| labels.get(at)) {
            out.push_str(label);
        }
    }
    out
}

fn excerpt(content: &str, words: &Lexicon) -> String {
    let labels = RefCell::new(Vec::new());
    let hold = |reference| {
        let mut held = labels.borrow_mut();
        held.push(words.label(reference));
        Some(format!("{HELD_LABEL}{}{HELD_LABEL}", held.len() - 1))
    };
    let content: String = content
        .chars()
        .filter(|character| !marks::reserved(*character))
        .collect();
    let cleaned = words.cleaned(&readable(&content, &hold));
    let plain = single_line(&with_labels(&cleaned, &labels.borrow()));
    let mut cut: String = plain.chars().take(EXCERPT_CHARS).collect();
    if plain.chars().count() > EXCERPT_CHARS {
        cut.push('…');
    }
    escaped(&cut)
}

fn moment(id: MessageId) -> OffsetDateTime {
    let seconds = i64::try_from(id.timestamp_ms() / 1_000).unwrap_or(0);
    OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

fn day(at: OffsetDateTime) -> String {
    let month = MONTHS[usize::from(u8::from(at.month())) - 1];
    format!("{} {month} {}", at.day(), at.year())
}

fn stamp(id: MessageId) -> String {
    let at = moment(id);
    format!(
        "<time datetime=\"{:04}-{:02}-{:02}T{:02}:{:02}Z\">{} à {:02}:{:02} UTC</time>",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        day(at),
        at.hour(),
        at.minute()
    )
}

fn note(text: &str) -> String {
    format!("<p class=\"note\">{text}</p>")
}

fn item(item: &Item, words: &Lexicon) -> String {
    match item {
        Item::Picture(picture) => {
            let description = picture
                .description
                .as_deref()
                .map(|text| single_line(&words.cleaned(text)))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| "Image".to_string());
            let edge = picture.width.max(picture.height).max(1);
            let kept = edge.min(PICTURE_MAX_EDGE);
            format!(
                "<img src=\"/public/i/{}\" width=\"{}\" height=\"{}\" loading=\"lazy\" alt=\"{}\">",
                picture.id,
                (picture.width * kept / edge).max(1),
                (picture.height * kept / edge).max(1),
                escape_attribute(&description)
            )
        }
        Item::VeiledPicture => note(VEILED_PICTURE),
        Item::OtherFile => note(OTHER_FILE),
        Item::Poll => note(POLL),
        Item::Sticker => note(STICKER),
    }
}

fn entry(entry: &Entry, words: &Lexicon) -> String {
    let mut html = format!("<li id=\"m{}\">", entry.id);
    if let Some(reply) = &entry.reply {
        let quoted = if reply.veiled {
            VEILED.to_string()
        } else {
            excerpt(&reply.content, words)
        };
        let _ = write!(
            html,
            "<p class=\"reponse\">En réponse à {} : {quoted}</p>",
            escaped(&single_line(words.name(reply.author)))
        );
    }
    let _ = write!(
        html,
        "<div><span class=\"qui\">{}</span> {}{}</div>",
        escaped(&single_line(words.name(entry.author))),
        stamp(entry.id),
        if entry.edited {
            " <small>(modifié)</small>"
        } else {
            ""
        }
    );
    if entry.veiled {
        html.push_str(&note(VEILED));
    } else if !entry.content.is_empty() {
        let _ = write!(
            html,
            "<div class=\"texte\" dir=\"auto\">{}</div>",
            body(&entry.content, words)
        );
    }
    for listed in &entry.items {
        html.push_str(&item(listed, words));
    }
    html.push_str("</li>");
    html
}

pub(super) fn document(sheet: &Sheet, words: &Lexicon) -> String {
    let room = escaped(&single_line(&sheet.room));
    let guild = escaped(&single_line(&sheet.guild));
    let topic = escaped(&single_line(&words.cleaned(&sheet.topic)));
    let since = OffsetDateTime::from_unix_timestamp(sheet.since)
        .map(day)
        .unwrap_or_default();
    let mut html = String::from(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">",
    );
    let _ = write!(html, "<title>#{room} · {guild}</title>");
    if sheet.inner_page {
        html.push_str("<meta name=\"robots\" content=\"noindex,follow,noarchive\">");
    } else {
        html.push_str("<meta name=\"robots\" content=\"noarchive\">");
    }
    if let Some(canonical) = &sheet.canonical {
        let _ = write!(
            html,
            "<link rel=\"canonical\" href=\"{}\">",
            escape_attribute(canonical)
        );
    }
    let _ = write!(
        html,
        "<style>{STYLE}</style></head><body><main><header><h1>#{room}</h1><p>{guild}</p>"
    );
    if !topic.is_empty() {
        let _ = write!(html, "<p>{topic}</p>");
    }
    let _ = write!(
        html,
        "<p>Messages écrits ici depuis le {since}, lisibles sans compte.</p>"
    );
    if let Some(invitation) = &sheet.invitation {
        let _ = write!(
            html,
            "<a class=\"rejoindre\" href=\"{}\">Rejoindre le serveur</a>",
            escape_attribute(invitation)
        );
    }
    html.push_str("</header>");
    if sheet.entries.is_empty() {
        html.push_str("<p>Aucun message public pour l’instant.</p>");
    } else {
        html.push_str("<ol>");
        for listed in &sheet.entries {
            html.push_str(&entry(listed, words));
        }
        html.push_str("</ol>");
    }
    let address = escape_attribute(&sheet.address);
    if sheet.older.is_some() || sheet.newer.is_some() || sheet.inner_page {
        html.push_str("<nav aria-label=\"Pages\">");
        if let Some(id) = sheet.older {
            let _ = write!(
                html,
                "<a href=\"{address}?avant={id}\">Messages plus anciens</a>"
            );
        }
        if let Some(id) = sheet.newer {
            let _ = write!(
                html,
                "<a href=\"{address}?apres={id}\">Messages plus récents</a>"
            );
        }
        if sheet.inner_page {
            let _ = write!(html, "<a href=\"{address}\">Derniers messages</a>");
        }
        html.push_str("</nav>");
    }
    html.push_str("<footer>Page publique d’un serveur rcord. Un membre qui n’a pas choisi de montrer son nom apparaît comme « Membre ».</footer></main></body></html>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Lexicon {
        Lexicon {
            names: HashMap::from([(7, "Zoé <b>".to_string())]),
            rooms: HashMap::from([(30, "accueil".to_string())]),
            accounts: HashMap::from([("zoe".to_string(), 7), ("j.r-".to_string(), 7)]),
            hosts: vec!["chat.example.org".to_string()],
        }
    }

    #[test]
    fn every_mark_of_a_message_becomes_a_tag_and_every_letter_is_escaped() {
        let words = words();
        for (content, expected) in [
            ("a < b & \"c\"", "<p>a &lt; b &amp; &quot;c&quot;</p>"),
            (
                "<script>alert(1)</script>",
                "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>",
            ),
            (
                "**<b>** __<u>__ *<i>* ~~<s>~~",
                "<p><strong>&lt;b&gt;</strong> <u>&lt;u&gt;</u> <em>&lt;i&gt;</em> <s>&lt;s&gt;</s></p>",
            ),
            ("`<img onerror=x>`", "<p><code>&lt;img onerror=x&gt;</code></p>"),
            (
                "```html\n<script>\n```",
                "<pre>&lt;script&gt;\n</pre>",
            ),
            ("# <h1>", "<h3>&lt;h1&gt;</h3>"),
            ("-# <small>", "<p><small>&lt;small&gt;</small></p>"),
            ("> <q>\nfin", "<blockquote>&lt;q&gt;</blockquote><p>fin</p>"),
            (
                "https://example.org/?a=\"b&c=<d>",
                "<p><a href=\"https://example.org/?a=\" rel=\"nofollow noopener noreferrer ugc\">https://example.org/?a=</a>&quot;b&amp;c=&lt;d&gt;</p>",
            ),
            (
                "[<b>ici</b>](https://example.org/?a=1&b='2')",
                "<p><a href=\"https://example.org/?a=1&amp;b=&#39;2&#39;\" rel=\"nofollow noopener noreferrer ugc\">&lt;b&gt;ici&lt;/b&gt;</a></p>",
            ),
        ] {
            assert_eq!(body(content, &words), expected, "{content}");
        }
        for hostile in [
            "[clic](javascript:alert(1))",
            "javascript:alert(1)",
            "[clic](data:text/html,<script>)",
        ] {
            assert!(!body(hostile, &words).contains("href"), "{hostile}");
        }
    }

    #[test]
    fn forged_markers_never_become_tags() {
        let forged =
            "\u{E000}gras\u{E001} \u{E00C}javascript:alert(1)\u{E00E}clic\u{E00D} \u{E00A}";
        assert_eq!(
            body(forged, &words()),
            "<p>\u{FFFD}gras\u{FFFD} \u{FFFD}javascript:alert(1)\u{FFFD}clic\u{FFFD} \u{FFFD}</p>"
        );
        let mut named = words();
        named
            .names
            .insert(1, "\u{E00C}https://x\u{E00E}piège\u{E00D}".to_string());
        assert!(!body("<@1>", &named).contains("href"));
    }

    #[test]
    fn an_endless_name_asks_for_a_handful_of_readings() {
        for tail in [".", "-", ".-"] {
            let endless = format!("@zoe{}", tail.repeat(3_996 / tail.len()));
            let found = handles([endless.as_str()]);
            let weight: usize = found.iter().map(String::len).sum();
            assert!(
                found.len() <= HANDLE_ENDINGS_MAX + 1 && weight <= 2 * HANDLE_MAX_CHARS,
                "{} readings of {weight} bytes",
                found.len()
            );
            assert!(found.contains(&"zoe".to_string()));
            assert!(body(&endless, &words()).starts_with("<p>@Zoé &lt;b&gt;"));
        }
        let stranger = "a".repeat(HANDLE_MAX_CHARS + 1);
        assert!(handles([format!("@{stranger}").as_str()]).is_empty());
        assert_eq!(
            body(&format!("@{stranger}.."), &words()),
            "<p>@Membre..</p>"
        );
    }

    #[test]
    fn a_private_character_never_opens_what_a_spoiler_hides() {
        for hidden in [
            "||a|\u{E000}|secret||",
            "||a\u{E012}|\u{E01F}|secret||",
            "\\\u{E000}||secret||",
            "`\u{E00A}`||secret||",
        ] {
            let shown = body(hidden, &words());
            assert!(!shown.contains("secret"), "{hidden:?} {shown}");
            assert!(shown.contains(VEILED), "{hidden:?} {shown}");
        }
    }

    #[test]
    fn mentions_never_tell_who_or_where() {
        let words = words();
        for (content, expected) in [
            ("<@1> et <@7>", "<p>@Membre et @Zoé &lt;b&gt;</p>"),
            ("<@!1>", "<p>@Membre</p>"),
            ("<@&5>", "<p>@rôle</p>"),
            ("<#30> puis <#31>", "<p>#accueil puis #salon</p>"),
            (
                "`<@1> <#31> <@&5>`",
                "<p><code>@Membre #salon @rôle</code></p>",
            ),
            ("```\n<@1> <#31>\n```", "<pre>\n@Membre #salon\n</pre>"),
            ("\\<@1> \\<#31>", "<p>@Membre #salon</p>"),
            (
                "@alice, @Alice. @zoe",
                "<p>@Membre, @Membre. @Zoé &lt;b&gt;</p>",
            ),
            ("`@alice`", "<p><code>@Membre</code></p>"),
            ("@j.r.", "<p>@Membre.</p>"),
            ("@j.r-!", "<p>@Zoé &lt;b&gt;!</p>"),
            ("@inconnu a@alice @... @", "<p>@Membre a@alice @... @</p>"),
            ("@everyone @here.", "<p>@everyone @here.</p>"),
            (
                "<:content:99> `<a:dance:99>`",
                "<p>:content: <code>:dance:</code></p>",
            ),
        ] {
            assert_eq!(body(content, &words), expected, "{content}");
        }
    }

    #[test]
    fn a_name_typed_by_hand_never_tells_whether_an_account_has_it() {
        let words = words();
        for end in ["", ".", "-", "!", ", oui", ".-", " @"] {
            let known = body(&format!("salut @alice{end}"), &words);
            let unknown = body(&format!("salut @personne{end}"), &words);
            assert_eq!(known, unknown, "{end}");
            assert!(known.contains("@Membre"), "{known}");
        }
    }

    #[test]
    fn spoilers_and_inner_addresses_leave_no_trace() {
        let words = words();
        let veil = "<span class=\"voile\">Contenu masqué</span>";
        assert_eq!(
            body("a ||secret <@1>|| b", &words),
            format!("<p>a {veil} b</p>")
        );
        assert_eq!(
            body("**||secret||**", &words),
            format!("<p><strong>{veil}</strong></p>")
        );
        for private in [
            "https://chat.example.org/api/v1/attachments/9?sig=abc",
            "https://autre.example.org/api/v1/attachments/9?sig=abc",
            "https://chat.example.org/channels/1/2",
            "https://CHAT.example.org/invite/secret",
            "https://chat.example.org:8443/invite/secret",
            "`https://chat.example.org/invite/secret`",
            "/api/v1/attachments/9?sig=abc",
            "xhttps://chat.example.org/quelque/part",
            "rcord://invite/secret",
            "https://chat.example.org\\api\\v1\\attachments\\9?sig=abc",
            "https://chat.example.org./%69nvite/secret",
            "https://chat.example.org?code=secret",
            "https://chat.example.org/public/%2E%2e/%69nvite/secret",
        ] {
            let shown = body(private, &words);
            assert!(shown.contains(INNER_ADDRESS), "{private} {shown}");
            assert!(
                !shown.contains("secret") && !shown.contains("sig="),
                "{shown}"
            );
            assert!(!shown.contains("href"), "{shown}");
        }
        let masked = body("[ici](https://chat.example.org/invite/secret)", &words);
        assert_eq!(masked, "<p>ici</p>");
        for open in [
            "https://chat.example.org/public/g/1/c/2",
            "https://notchat.example.org/page",
        ] {
            assert!(body(open, &words).contains("href"), "{open}");
        }
    }

    #[test]
    fn excerpts_are_short_plain_and_veiled() {
        let words = words();
        assert_eq!(
            excerpt("**a**\n<b> ||c|| <@1>", &words),
            "a &lt;b&gt; [spoiler] @Membre"
        );
        assert_eq!(
            excerpt(
                "<@7> et <@7>, <#30> \u{E01F}1\u{E01F} @zoe @al**ice** https://chat.example.org/<@7>",
                &words
            ),
            "@Zoé &lt;b&gt; et @Zoé &lt;b&gt;, #accueil 1 @Zoé &lt;b&gt; @Membre lien interne"
        );
        let long = excerpt(&"é".repeat(400), &words);
        assert_eq!(long.chars().count(), EXCERPT_CHARS + 1);
    }

    #[test]
    fn a_page_escapes_its_names_and_never_carries_a_script() {
        let words = words();
        let sheet = Sheet {
            address: "/public/g/1/c/2".into(),
            canonical: Some("https://chat.example.org/public/g/1/c/2".into()),
            guild: "</title><script>g".into(),
            room: "salon\"><script>".into(),
            topic: "sujet <img> @alice <#31>".into(),
            since: 1_900_000_000,
            invitation: Some("/invite/les-amis".into()),
            entries: vec![Entry {
                id: MessageId::from_u64(9),
                author: 7,
                content: "bonjour".into(),
                edited: true,
                veiled: false,
                reply: Some(Quoted {
                    author: 1,
                    content: "<i>avant</i>".into(),
                    veiled: false,
                }),
                items: vec![
                    Item::Picture(Picture {
                        id: AttachmentId::from_u64(5),
                        width: 960,
                        height: 480,
                        description: Some("\" onload=\"x".into()),
                    }),
                    Item::VeiledPicture,
                    Item::OtherFile,
                    Item::Poll,
                    Item::Sticker,
                ],
            }],
            older: Some(MessageId::from_u64(9)),
            newer: None,
            inner_page: false,
        };
        let page = document(&sheet, &words);
        assert!(
            !page.contains("<script") && !page.contains("<img>"),
            "{page}"
        );
        assert!(!page.contains("onload=\"x"), "{page}");
        assert!(page.contains("sujet &lt;img&gt; @Membre #salon"));
        assert!(page.contains("En réponse à Membre : &lt;i&gt;avant&lt;/i&gt;"));
        assert!(page.contains("<img src=\"/public/i/5\" width=\"480\" height=\"240\""));
        assert!(page.contains("href=\"/invite/les-amis\""));
        assert!(page.contains("?avant=9"));
        assert!(page.contains("(modifié)"));
        for line in [VEILED_PICTURE, OTHER_FILE, POLL, STICKER] {
            assert!(page.contains(line), "{line}");
        }
        let empty = document(&Sheet::default(), &words);
        assert!(empty.contains("Aucun message public"));
    }

    #[test]
    fn handles_are_looked_up_under_every_reading() {
        assert_eq!(
            handles(["@Alice. @j.r- mail a@b.c @", "**@zoe**"]),
            ["alice", "alice.", "b.c", "j.r", "j.r-", "zoe"]
        );
        assert_eq!(written_handles(["@jean\\_paul"]), ["jean_paul"]);
    }
}
