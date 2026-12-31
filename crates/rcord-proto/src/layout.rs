use crate::embed::is_false;
use crate::interaction::{
    attachment_name, optional, row_problem, ActionRow, Button, Component, MessageFile,
    RICH_COLOR_MAX, RICH_URL_MAX_CHARS,
};
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Number, Value};
use std::fmt;

pub const IS_COMPONENTS_V2: u32 = 1 << 15;
pub const LAYOUT_COMPONENTS_MAX: usize = 40;
pub const LAYOUT_DEPTH_MAX: usize = 3;
pub const LAYOUT_TEXT_MAX_CHARS: usize = 4_000;
pub const LAYOUT_JSON_MAX_BYTES: usize = 64 * 1024;
pub const SECTION_TEXTS_MAX: usize = 3;
pub const GALLERY_ITEMS_MAX: usize = 10;
pub const MEDIA_DESCRIPTION_MAX_CHARS: usize = 1_024;
pub const LAYOUT_INVALID_CODE: i32 = 40200;
pub const LAYOUT_MEDIA_REFUSED_CODE: i32 = 40201;
pub const LAYOUT_MEDIA_REFUSED: &str =
    "a component media must be attachment://name of a file of this message, or a media address given by this server";
pub const LAYOUT_LOCKED_CODE: i32 = 40202;
pub const LAYOUT_LOCKED: &str =
    "a message sent with IS_COMPONENTS_V2 keeps this flag: edit it with components only";
pub const LAYOUT_CONTENT: &str =
    "content, embeds, polls and stickers must be empty with IS_COMPONENTS_V2: use text_display";
pub const LAYOUT_EMPTY: &str = "IS_COMPONENTS_V2 needs at least one component";
pub const LAYOUT_FLAGS: &str =
    "with IS_COMPONENTS_V2, flags is exactly 32768: ask for a private or a silent message with ephemeral or silent";
pub const LAYOUT_FLAG_MISSING: &str =
    "container, section, text_display, media_gallery, file and separator need flags IS_COMPONENTS_V2 (32768)";
pub const LAYOUT_TOO_DEEP: &str = "components nest at most 3 levels";
pub const LAYOUT_TOO_MANY: &str = "a message holds at most 40 components";
pub const LAYOUT_TOO_LARGE: &str = "the components of a message hold at most 64 KiB of JSON";
pub const LAYOUT_CONTROLS_REFUSED: &str =
    "a webhook only sends link buttons: nothing answers a click on its messages";
pub const TEXT_BREAK: char = '\u{1F}';

const INPUT_DEPTH_MAX: usize = 16;
const INPUT_VALUES_MAX: usize = 8_192;
const INPUT_TEXT_MAX_BYTES: usize = 512 * 1024;
const CONTAINER_KIND: &str = "container";
const ROW_KIND: &str = "action_row";
const VEIL: &str = "||";
const LINE_MARKS: [&str; 5] = ["### ", "## ", "# ", "-# ", "> "];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaRef {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextDisplay {
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaItem {
    pub media: MediaRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaGallery {
    pub items: Vec<MediaItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDisplay {
    pub file: MediaRef,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    #[default]
    Small,
    Large,
}

const fn shown() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Separator {
    #[serde(default = "shown")]
    pub divider: bool,
    #[serde(default)]
    pub spacing: Spacing,
}

impl Default for Separator {
    fn default() -> Self {
        Self {
            divider: true,
            spacing: Spacing::Small,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SectionText {
    TextDisplay(TextDisplay),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Accessory {
    Thumbnail(MediaItem),
    Button(Button),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub components: Vec<SectionText>,
    pub accessory: Accessory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    ActionRow(ActionRow),
    Section(Section),
    TextDisplay(TextDisplay),
    MediaGallery(MediaGallery),
    File(FileDisplay),
    Separator(Separator),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_color: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
    pub components: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ContainerTag {
    Container(Container),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutComponent {
    Container(Container),
    Block(Block),
}

impl Serialize for LayoutComponent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Container(container) => {
                ContainerTag::Container(container.clone()).serialize(serializer)
            }
            Self::Block(block) => block.serialize(serializer),
        }
    }
}

fn kind_of(value: &Value) -> &str {
    match value.get("type") {
        Some(Value::String(kind)) => kind.as_str(),
        _ if value.get("components").is_some() => ROW_KIND,
        _ => "",
    }
}

fn named_row(mut value: Value) -> Value {
    let kind = kind_of(&value).to_string();
    if let (ROW_KIND, Some(object)) = (kind.as_str(), value.as_object_mut()) {
        object.insert("type".into(), Value::String(ROW_KIND.into()));
    }
    value
}

fn typed(value: Value) -> Result<LayoutComponent, serde_json::Error> {
    if kind_of(&value) != CONTAINER_KIND {
        return serde_json::from_value(named_row(value)).map(LayoutComponent::Block);
    }
    let mut value = value;
    if let Some(Value::Array(children)) = value.get_mut("components") {
        for child in children.iter_mut() {
            *child = named_row(child.take());
        }
    }
    serde_json::from_value(value)
        .map(|ContainerTag::Container(inner)| LayoutComponent::Container(inner))
}

impl<'de> Deserialize<'de> for LayoutComponent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        typed(value).map_err(serde::de::Error::custom)
    }
}

pub(crate) fn known_components<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<LayoutComponent>, D::Error> {
    let nodes = match Value::deserialize(deserializer)? {
        Value::Array(listed) => Components::of(listed).map(|read| read.nodes),
        _ => Ok(Vec::new()),
    };
    Ok(nodes.unwrap_or_default())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Allowance {
    values: usize,
    bytes: usize,
    exceeded: Option<&'static str>,
}

impl Allowance {
    fn take(&mut self, bytes: usize) -> bool {
        if self.exceeded.is_none() {
            if self.values == 0 || self.bytes < bytes {
                self.exceeded = Some(LAYOUT_TOO_LARGE);
            } else {
                self.values -= 1;
                self.bytes -= bytes;
            }
        }
        self.exceeded.is_none()
    }
}

struct Bounded<'a> {
    depth: usize,
    left: &'a mut Allowance,
}

impl<'de> DeserializeSeed<'de> for Bounded<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        if self.depth > INPUT_DEPTH_MAX {
            self.left.exceeded.get_or_insert(LAYOUT_TOO_DEEP);
        }
        if self.left.exceeded.is_some() {
            return IgnoredAny::deserialize(deserializer).map(|_| Value::Null);
        }
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Bounded<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        self.left.take(1);
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        self.left.take(8);
        Ok(Value::Number(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        self.left.take(8);
        Ok(Value::Number(value.into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        self.left.take(8);
        Ok(Number::from_f64(value).map_or(Value::Null, Value::Number))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        let kept = self.left.take(value.len());
        Ok(if kept {
            Value::String(value.to_string())
        } else {
            Value::Null
        })
    }

    fn visit_none<E>(self) -> Result<Value, E> {
        self.left.take(1);
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        self.left.take(1);
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        let Bounded { depth, left } = self;
        left.take(1);
        let mut listed = Vec::new();
        while let Some(value) = access.next_element_seed(Bounded {
            depth: depth + 1,
            left: &mut *left,
        })? {
            if left.exceeded.is_none() {
                listed.push(value);
            }
        }
        Ok(Value::Array(listed))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        let Bounded { depth, left } = self;
        left.take(1);
        let mut object = Map::new();
        while let Some(key) = access.next_key::<String>()? {
            let kept = left.take(key.len());
            let value = access.next_value_seed(Bounded {
                depth: depth + 1,
                left: &mut *left,
            })?;
            if kept && left.exceeded.is_none() {
                object.insert(key, value);
            }
        }
        Ok(Value::Object(object))
    }
}

fn children(value: &Value) -> impl Iterator<Item = &Value> {
    let listed = value
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    listed.chain(value.get("accessory"))
}

fn measured(value: &Value) -> (usize, usize) {
    let mut count = 1;
    let mut depth = 0;
    for child in children(value) {
        let (within, below) = measured(child);
        count += within;
        depth = depth.max(below);
    }
    (count, depth + 1)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Components {
    nodes: Vec<LayoutComponent>,
    problem: Option<String>,
}

impl Components {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.problem.is_none()
    }

    fn refused(problem: impl Into<String>) -> Self {
        Self {
            nodes: Vec::new(),
            problem: Some(problem.into()),
        }
    }

    pub fn rows(&self) -> Result<Vec<ActionRow>, String> {
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        self.nodes
            .iter()
            .map(|node| match node {
                LayoutComponent::Block(Block::ActionRow(row)) => Ok(row.clone()),
                _ => Err(LAYOUT_FLAG_MISSING.to_string()),
            })
            .collect()
    }

    pub fn layout(&self) -> Result<Vec<LayoutComponent>, String> {
        match &self.problem {
            Some(problem) => Err(problem.clone()),
            None => Ok(self.nodes.clone()),
        }
    }

    fn of(listed: Vec<Value>) -> Result<Self, serde_json::Error> {
        let plain = listed.iter().all(|value| kind_of(value) == ROW_KIND);
        let (count, depth) = listed.iter().map(measured).fold((0, 0), |held, found| {
            (held.0 + found.0, held.1.max(found.1))
        });
        if depth > LAYOUT_DEPTH_MAX {
            return Ok(Self::refused(LAYOUT_TOO_DEEP));
        }
        if !plain && count > LAYOUT_COMPONENTS_MAX {
            return Ok(Self::refused(LAYOUT_TOO_MANY));
        }
        let mut nodes = Vec::with_capacity(listed.len());
        for value in listed {
            match typed(value) {
                Ok(node) => nodes.push(node),
                Err(error) if plain => return Err(error),
                Err(error) => return Ok(Self::refused(format!("invalid component: {error}"))),
            }
        }
        Ok(Self {
            nodes,
            problem: None,
        })
    }
}

impl From<Vec<ActionRow>> for Components {
    fn from(rows: Vec<ActionRow>) -> Self {
        Self {
            nodes: rows
                .into_iter()
                .map(|row| LayoutComponent::Block(Block::ActionRow(row)))
                .collect(),
            problem: None,
        }
    }
}

impl From<Vec<LayoutComponent>> for Components {
    fn from(nodes: Vec<LayoutComponent>) -> Self {
        Self {
            nodes,
            problem: None,
        }
    }
}

impl Serialize for Components {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.nodes.serialize(serializer)
    }
}

fn bounded<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Result<Value, &'static str>, D::Error> {
    let mut left = Allowance {
        values: INPUT_VALUES_MAX,
        bytes: INPUT_TEXT_MAX_BYTES,
        exceeded: None,
    };
    let read = Bounded {
        depth: 0,
        left: &mut left,
    }
    .deserialize(deserializer)?;
    Ok(left.exceeded.map_or(Ok(read), Err))
}

impl<'de> Deserialize<'de> for Components {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match bounded(deserializer)? {
            Err(problem) => Ok(Self::refused(problem)),
            Ok(Value::Array(listed)) => Self::of(listed).map_err(serde::de::Error::custom),
            Ok(_) => Err(serde::de::Error::custom("components must be a list")),
        }
    }
}

pub(crate) fn any_components<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Components, D::Error> {
    Ok(match bounded(deserializer)? {
        Err(problem) => Components::refused(problem),
        Ok(Value::Array(listed)) => {
            Components::of(listed).unwrap_or_else(|error| Components::refused(error.to_string()))
        }
        Ok(_) => Components::default(),
    })
}

pub(crate) fn any_flags<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let read = bounded(deserializer)?.ok().and_then(|value| value.as_u64());
    Ok(read
        .and_then(|flags| u32::try_from(flags).ok())
        .unwrap_or_default())
}

pub(crate) fn named_flags<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u32>, D::Error> {
    any_flags(deserializer).map(Some)
}

pub fn is_laid_out(flags: u32) -> bool {
    flags & IS_COMPONENTS_V2 != 0
}

pub(crate) fn no_flags(flags: &u32) -> bool {
    *flags == 0
}

struct Placed<'a> {
    block: &'a Block,
    hidden: bool,
}

fn blocks(nodes: &[LayoutComponent]) -> Vec<Placed<'_>> {
    let mut placed = Vec::new();
    for node in nodes {
        match node {
            LayoutComponent::Block(block) => placed.push(Placed {
                block,
                hidden: false,
            }),
            LayoutComponent::Container(container) => {
                placed.extend(container.components.iter().map(|block| Placed {
                    block,
                    hidden: container.spoiler,
                }));
            }
        }
    }
    placed
}

fn block_texts_mut(block: &mut Block) -> Vec<&mut String> {
    match block {
        Block::TextDisplay(text) => vec![&mut text.content],
        Block::Section(section) => section
            .components
            .iter_mut()
            .map(|SectionText::TextDisplay(text)| &mut text.content)
            .collect(),
        _ => Vec::new(),
    }
}

fn texts_mut(nodes: &mut [LayoutComponent]) -> Vec<&mut String> {
    nodes
        .iter_mut()
        .flat_map(|node| match node {
            LayoutComponent::Block(block) => block_texts_mut(block),
            LayoutComponent::Container(container) => container
                .components
                .iter_mut()
                .flat_map(block_texts_mut)
                .collect(),
        })
        .collect()
}

fn section_texts(section: &Section) -> impl Iterator<Item = &str> {
    section
        .components
        .iter()
        .map(|SectionText::TextDisplay(text)| text.content.as_str())
}

pub fn spoken(nodes: &[LayoutComponent]) -> String {
    plain_texts(nodes).join(&TEXT_BREAK.to_string())
}

pub fn respoken(nodes: &mut [LayoutComponent], joined: &str) {
    for (text, next) in texts_mut(nodes).into_iter().zip(joined.split(TEXT_BREAK)) {
        *text = next.to_string();
    }
}

pub fn reworded(nodes: &mut [LayoutComponent], mut word: impl FnMut(&str) -> String) {
    for text in texts_mut(nodes) {
        *text = word(text);
    }
}

fn component_labels(component: &Component) -> Vec<&str> {
    let mut texts = Vec::new();
    match component {
        Component::Button(button) => texts.extend(button.label.as_deref()),
        Component::Select(select) => {
            texts.extend(select.placeholder.as_deref());
            for option in &select.options {
                texts.push(option.label.as_str());
                texts.extend(option.description.as_deref());
            }
        }
        Component::UserSelect(select)
        | Component::RoleSelect(select)
        | Component::MentionableSelect(select)
        | Component::ChannelSelect(select) => texts.extend(select.placeholder.as_deref()),
    }
    texts
}

fn plain_texts(nodes: &[LayoutComponent]) -> Vec<&str> {
    blocks(nodes)
        .into_iter()
        .flat_map(|placed| match placed.block {
            Block::TextDisplay(text) => vec![text.content.as_str()],
            Block::Section(section) => section_texts(section).collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn fragments(nodes: &[LayoutComponent]) -> Vec<&str> {
    let mut found = Vec::new();
    for placed in blocks(nodes) {
        match placed.block {
            Block::TextDisplay(text) => found.push(text.content.as_str()),
            Block::Section(section) => {
                found.extend(section_texts(section));
                match &section.accessory {
                    Accessory::Thumbnail(item) => found.extend(item.description.as_deref()),
                    Accessory::Button(button) => found.extend(button.label.as_deref()),
                }
            }
            Block::MediaGallery(gallery) => {
                found.extend(
                    gallery
                        .items
                        .iter()
                        .filter_map(|item| item.description.as_deref()),
                );
            }
            Block::ActionRow(row) => {
                found.extend(row.components.iter().flat_map(component_labels));
            }
            Block::File(_) | Block::Separator(_) => {}
        }
    }
    found
}

fn links(nodes: &[LayoutComponent]) -> Vec<&str> {
    let mut found = Vec::new();
    for placed in blocks(nodes) {
        match placed.block {
            Block::Section(Section {
                accessory: Accessory::Button(button),
                ..
            }) => found.extend(button.url.as_deref()),
            Block::ActionRow(row) => {
                found.extend(
                    row.components
                        .iter()
                        .filter_map(|component| match component {
                            Component::Button(button) => button.url.as_deref(),
                            _ => None,
                        }),
                );
            }
            _ => {}
        }
    }
    found
}

const fn is_mark(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '|' | '`' | '#' | '>')
}

pub fn cut_words(parts: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let mut held = String::new();
    let mut joined = false;
    for part in parts {
        let read = crate::canonical::screened_text(part);
        let bare = read.trim_matches(|c: char| c.is_whitespace() || is_mark(c));
        if bare.is_empty() {
            continue;
        }
        let lead: String = bare.chars().take_while(|c| c.is_alphanumeric()).collect();
        if !held.is_empty() && !lead.is_empty() {
            held.push_str(&lead);
            joined = true;
        }
        if joined && lead == bare {
            continue;
        }
        if joined {
            found.push(std::mem::take(&mut held));
            joined = false;
        }
        let tail: Vec<char> = bare
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        held = tail.into_iter().rev().collect();
    }
    if joined {
        found.push(held);
    }
    found
}

pub fn written_parts(nodes: &[LayoutComponent]) -> String {
    let mut text = String::new();
    for part in fragments(nodes).into_iter().chain(links(nodes)) {
        text.push('\n');
        text.push_str(part);
    }
    text
}

pub fn hides_a_part(nodes: &[LayoutComponent]) -> bool {
    readable(nodes).contains(VEIL)
}

pub fn screened_parts(nodes: &[LayoutComponent]) -> String {
    let read = fragments(nodes);
    let mut text = written_parts(nodes);
    let mut words = cut_words(&read);
    for word in cut_words(&plain_texts(nodes)) {
        if !words.contains(&word) {
            words.push(word);
        }
    }
    for word in words {
        text.push('\n');
        text.push_str(&word);
    }
    text
}

fn unmarked(text: &str, marks: &[char]) -> String {
    text.replace(marks, "")
}

fn toneless(text: &str) -> String {
    let mut before = None;
    let mut rest = text.chars().peekable();
    let mut kept = String::with_capacity(text.len());
    while let Some(character) = rest.next() {
        let joins = before.is_some_and(char::is_alphanumeric)
            && rest.peek().copied().is_some_and(char::is_alphanumeric);
        match character {
            '|' | '`' | '\\' | '*' | '~' => {}
            '_' if !joins => {}
            _ => kept.push(character),
        }
        before = Some(character);
    }
    kept
}

fn steady(text: &str) -> bool {
    let parts: Vec<&str> = text.split(VEIL).collect();
    !text.contains(['`', '\\'])
        && !text.contains("|||")
        && !parts.len().is_multiple_of(2)
        && parts
            .iter()
            .skip(1)
            .step_by(2)
            .all(|part| !part.trim().is_empty() && !part.contains('\n') && toneless(part) == **part)
}

fn veiled(text: &str) -> String {
    let lines: Vec<String> = toneless(text)
        .lines()
        .map(|line| {
            let line = line.trim();
            let bare = LINE_MARKS
                .iter()
                .find_map(|mark| line.strip_prefix(mark))
                .map_or(line, str::trim_start);
            if bare.is_empty() {
                String::new()
            } else {
                format!("{VEIL}{bare}{VEIL}")
            }
        })
        .collect();
    lines.join("\n")
}

fn settled(text: &str) -> String {
    let plain = |part: &str| unmarked(part, &['|', '`', '\\']);
    match (text.find(VEIL), text.rfind(VEIL)) {
        _ if steady(text) => text.to_string(),
        (Some(first), Some(last)) if last > first + 1 => format!(
            "{}{}{}",
            plain(&text[..first]),
            veiled(&text[first..last]),
            plain(&text[last..])
        ),
        _ => plain(text),
    }
}

fn shown_text(text: &str, hidden: bool, guarded: bool) -> String {
    if hidden {
        veiled(text)
    } else if guarded {
        settled(text)
    } else {
        text.to_string()
    }
}

fn counted(count: usize, one: &str, many: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {many}")),
    }
}

fn outline(nodes: &[LayoutComponent]) -> String {
    let (mut medias, mut files, mut buttons, mut menus) = (0, 0, 0, 0);
    for placed in blocks(nodes) {
        match placed.block {
            Block::MediaGallery(gallery) => medias += gallery.items.len(),
            Block::File(_) => files += 1,
            Block::ActionRow(row) => {
                let picked = row
                    .components
                    .iter()
                    .filter(|component| component.is_menu())
                    .count();
                menus += picked;
                buttons += row.components.len() - picked;
            }
            Block::Section(_) | Block::TextDisplay(_) | Block::Separator(_) => {}
        }
    }
    let parts: Vec<String> = [
        counted(medias, "média", "médias"),
        counted(files, "fichier", "fichiers"),
        counted(buttons, "bouton", "boutons"),
        counted(menus, "menu", "menus"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "Message mis en page par une application.".into()
    } else {
        format!(
            "Message mis en page par une application : {}.",
            parts.join(", ")
        )
    }
}

pub fn readable(nodes: &[LayoutComponent]) -> String {
    let placed = blocks(nodes);
    let guarded = placed.iter().any(|placed| match placed.block {
        Block::MediaGallery(gallery) => {
            placed.hidden || gallery.items.iter().any(|item| item.spoiler)
        }
        Block::Section(section) => {
            placed.hidden
                || matches!(&section.accessory, Accessory::Thumbnail(item) if item.spoiler)
        }
        _ => placed.hidden,
    }) || fragments(nodes).iter().any(|text| text.contains(VEIL));
    let mut lines: Vec<String> = Vec::new();
    let mut room = LAYOUT_TEXT_MAX_CHARS;
    let mut described = |item: &MediaItem, hidden: bool| {
        let description = item.description.as_deref()?;
        room = room.checked_sub(description.chars().count())?;
        Some(shown_text(
            &format!("Média : {description}"),
            hidden || item.spoiler,
            guarded,
        ))
    };
    for Placed { block, hidden } in placed {
        match block {
            Block::TextDisplay(text) => lines.push(shown_text(&text.content, hidden, guarded)),
            Block::Section(section) => {
                lines.extend(section_texts(section).map(|text| shown_text(text, hidden, guarded)));
                if let Accessory::Thumbnail(item) = &section.accessory {
                    lines.extend(described(item, hidden));
                }
            }
            Block::MediaGallery(gallery) => {
                lines.extend(
                    gallery
                        .items
                        .iter()
                        .filter_map(|item| described(item, hidden)),
                );
            }
            Block::ActionRow(_) | Block::File(_) | Block::Separator(_) => {}
        }
    }
    if lines.iter().all(|line| line.trim().is_empty()) {
        outline(nodes)
    } else {
        lines.join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaUse {
    Thumbnail,
    Gallery,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CitedMedia<'a> {
    pub url: &'a str,
    pub usage: MediaUse,
    pub hidden: bool,
}

pub fn medias(nodes: &[LayoutComponent]) -> Vec<CitedMedia<'_>> {
    let mut found = Vec::new();
    for Placed { block, hidden } in blocks(nodes) {
        match block {
            Block::Section(Section {
                accessory: Accessory::Thumbnail(item),
                ..
            }) => found.push(CitedMedia {
                url: &item.media.url,
                usage: MediaUse::Thumbnail,
                hidden: hidden || item.spoiler,
            }),
            Block::MediaGallery(gallery) => {
                found.extend(gallery.items.iter().map(|item| CitedMedia {
                    url: &item.media.url,
                    usage: MediaUse::Gallery,
                    hidden: hidden || item.spoiler,
                }));
            }
            Block::File(display) => found.push(CitedMedia {
                url: &display.file.url,
                usage: MediaUse::File,
                hidden: hidden || display.spoiler,
            }),
            _ => {}
        }
    }
    found
}

pub fn cited_files(nodes: &[LayoutComponent], hidden_only: bool) -> Vec<String> {
    let mut names: Vec<String> = medias(nodes)
        .into_iter()
        .filter(|media| media.hidden || !hidden_only)
        .filter_map(|media| attachment_name(media.url).map(str::to_string))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

pub fn file_problem(media: &CitedMedia<'_>, files: &[MessageFile]) -> Option<String> {
    let name = attachment_name(media.url)?;
    let Some(file) = files.iter().find(|file| file.filename == name) else {
        return Some(format!(
            "attachment://{name} does not name a file of this message"
        ));
    };
    let shown = match media.usage {
        MediaUse::Thumbnail => file.image,
        MediaUse::Gallery => file.image || file.video,
        MediaUse::File => true,
    };
    (!shown).then(|| match media.usage {
        MediaUse::Thumbnail => format!("attachment://{name} must be an image to fill a thumbnail"),
        _ => format!("attachment://{name} must be an image or a video to fill a gallery"),
    })
}

pub fn control(nodes: &[LayoutComponent], custom_id: &str) -> Option<Component> {
    for placed in blocks(nodes) {
        let found = match placed.block {
            Block::ActionRow(row) => row
                .components
                .iter()
                .find(|component| component.custom_id() == Some(custom_id))
                .cloned(),
            Block::Section(Section {
                accessory: Accessory::Button(button),
                ..
            }) if button.custom_id.as_deref() == Some(custom_id) => {
                Some(Component::Button(button.clone()))
            }
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn has_controls(nodes: &[LayoutComponent]) -> bool {
    blocks(nodes).iter().any(|placed| match placed.block {
        Block::ActionRow(row) => row
            .components
            .iter()
            .any(|component| component.custom_id().is_some()),
        Block::Section(Section {
            accessory: Accessory::Button(button),
            ..
        }) => button.custom_id.is_some(),
        _ => false,
    })
}

fn text_problem(text: &TextDisplay, total: &mut usize) -> Option<&'static str> {
    let length = text.content.chars().count();
    let shaped = !text.content.trim().is_empty()
        && !text
            .content
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t');
    if !shaped {
        return Some("a text_display needs a visible text without control characters");
    }
    *total += length;
    (*total > LAYOUT_TEXT_MAX_CHARS)
        .then_some("the text_display components of a message hold at most 4000 characters in all")
}

fn media_problem(url: &str) -> Option<&'static str> {
    (url.is_empty() || url.chars().count() > RICH_URL_MAX_CHARS)
        .then_some("a media needs a url of 1 to 2000 characters")
}

fn item_problem(item: &MediaItem) -> Option<&'static str> {
    if !optional(&item.description, MEDIA_DESCRIPTION_MAX_CHARS) {
        return Some("a media description holds 1 to 1024 characters");
    }
    media_problem(&item.media.url)
}

fn section_problem(section: &Section, total: &mut usize, seen: &mut Vec<String>) -> Option<String> {
    if section.components.is_empty() || section.components.len() > SECTION_TEXTS_MAX {
        return Some("a section holds 1 to 3 text_display components".into());
    }
    for SectionText::TextDisplay(text) in &section.components {
        if let Some(problem) = text_problem(text, total) {
            return Some(problem.into());
        }
    }
    match &section.accessory {
        Accessory::Thumbnail(item) => item_problem(item).map(Into::into),
        Accessory::Button(button) => row_problem(
            &ActionRow {
                components: vec![Component::Button(button.clone())],
            },
            seen,
        ),
    }
}

fn block_problem(block: &Block, total: &mut usize, seen: &mut Vec<String>) -> Option<String> {
    match block {
        Block::TextDisplay(text) => text_problem(text, total).map(Into::into),
        Block::Section(section) => section_problem(section, total, seen),
        Block::MediaGallery(gallery) => {
            if gallery.items.is_empty() || gallery.items.len() > GALLERY_ITEMS_MAX {
                return Some("a media_gallery holds 1 to 10 items".into());
            }
            gallery.items.iter().find_map(item_problem).map(Into::into)
        }
        Block::File(display) => media_problem(&display.file.url)
            .or_else(|| {
                attachment_name(&display.file.url)
                    .is_none()
                    .then_some("a file component only takes attachment://name")
            })
            .map(Into::into),
        Block::Separator(_) => None,
        Block::ActionRow(row) => row_problem(row, seen),
    }
}

fn size_of(nodes: &[LayoutComponent]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            LayoutComponent::Block(block) => block_size(block),
            LayoutComponent::Container(container) => {
                1 + container.components.iter().map(block_size).sum::<usize>()
            }
        })
        .sum()
}

fn block_size(block: &Block) -> usize {
    match block {
        Block::ActionRow(row) => 1 + row.components.len(),
        Block::Section(section) => 2 + section.components.len(),
        _ => 1,
    }
}

pub fn layout_problem(nodes: &[LayoutComponent]) -> Option<String> {
    if nodes.is_empty() {
        return Some(LAYOUT_EMPTY.into());
    }
    if size_of(nodes) > LAYOUT_COMPONENTS_MAX {
        return Some(LAYOUT_TOO_MANY.into());
    }
    let mut total = 0;
    let mut seen = Vec::new();
    for node in nodes {
        let problem = match node {
            LayoutComponent::Block(block) => block_problem(block, &mut total, &mut seen),
            LayoutComponent::Container(container) => {
                if container
                    .accent_color
                    .is_some_and(|color| color > RICH_COLOR_MAX)
                {
                    return Some("accent_color goes from 0 to 16777215".into());
                }
                if container.components.is_empty() {
                    return Some("a container holds at least one component".into());
                }
                container
                    .components
                    .iter()
                    .find_map(|block| block_problem(block, &mut total, &mut seen))
            }
        };
        if problem.is_some() {
            return problem;
        }
    }
    let bytes = serde_json::to_vec(nodes).map_or(usize::MAX, |encoded| encoded.len());
    (bytes > LAYOUT_JSON_MAX_BYTES).then(|| LAYOUT_TOO_LARGE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::{AppMessage, ButtonStyle, InteractionMessage};
    use crate::rest::{CreateMessageRequest, Message};
    use crate::webhook::ExecuteWebhookRequest;
    use crate::Snowflake;
    use serde_json::json;

    fn read(value: Value) -> Components {
        serde_json::from_value(value).expect("components")
    }

    fn text(content: &str) -> LayoutComponent {
        LayoutComponent::Block(Block::TextDisplay(TextDisplay {
            content: content.into(),
        }))
    }

    fn file(filename: &str, image: bool, video: bool) -> MessageFile {
        MessageFile {
            id: Snowflake::from_u64(1),
            filename: filename.into(),
            image,
            video,
        }
    }

    fn full() -> Value {
        json!([
            {
                "type": "container",
                "accent_color": 0x5865F2,
                "components": [
                    { "type": "text_display", "content": "# Sortie" },
                    {
                        "type": "section",
                        "components": [{ "type": "text_display", "content": "Version 2" }],
                        "accessory": {
                            "type": "button", "style": "primary", "label": "Voir", "custom_id": "notes"
                        }
                    },
                    { "type": "separator", "spacing": "large" },
                    {
                        "type": "media_gallery",
                        "items": [
                            { "media": { "url": "attachment://a.png" }, "description": "Un chat" },
                            { "media": { "url": "attachment://b.mp4" }, "spoiler": true }
                        ]
                    },
                    {
                        "type": "action_row",
                        "components": [{
                            "type": "button", "style": "link", "label": "Site", "url": "https://example.org/"
                        }]
                    }
                ]
            },
            { "type": "file", "file": { "url": "attachment://notes.pdf" } }
        ])
    }

    #[test]
    fn a_whole_tree_travels_unchanged() {
        let nodes = read(full()).layout().expect("layout");
        assert_eq!(layout_problem(&nodes), None);
        let wire = serde_json::to_value(&nodes).expect("json");
        let again: Vec<LayoutComponent> = serde_json::from_value(wire.clone()).expect("nodes");
        assert_eq!(again, nodes);
        assert_eq!(wire[0]["type"], "container");
        assert_eq!(wire[0]["components"][2]["divider"], true);
        assert_eq!(
            cited_files(&nodes, false),
            ["a.png", "b.mp4", "notes.pdf"].map(String::from)
        );
        assert_eq!(cited_files(&nodes, true), ["b.mp4".to_string()]);
        let twice = [nodes.clone(), nodes.clone()].concat();
        assert_eq!(cited_files(&twice, false), cited_files(&nodes, false));
        assert_eq!(
            control(&nodes, "notes").and_then(|found| found.custom_id().map(String::from)),
            Some("notes".into())
        );
        assert!(has_controls(&nodes));
        assert!(control(&nodes, "autre").is_none());
    }

    #[test]
    fn rows_without_the_flag_keep_their_old_shape() {
        let body: CreateMessageRequest = serde_json::from_value(json!({
            "content": "Choix",
            "components": [{ "components": [{ "type": "button", "style": "secondary", "label": "Oui", "custom_id": "oui" }] }]
        }))
        .expect("body");
        assert_eq!(body.flags, 0);
        assert_eq!(body.components.rows().expect("rows").len(), 1);
        for (kind, flags) in [(json!(1), json!("a")), (json!(null), json!(-1))] {
            let edit: crate::rest::EditMessageRequest = serde_json::from_value(json!({
                "content": "Choix",
                "flags": flags,
                "components": [{ "type": kind, "components": [{ "type": "button", "style": "secondary", "label": "Oui", "custom_id": "oui" }] }]
            }))
            .expect("an older edit");
            assert!(!edit.flags.is_some_and(is_laid_out));
            let rows = edit.components.expect("components").rows().expect("rows");
            assert_eq!(rows.len(), 1);
        }
        let app = AppMessage {
            components: body.components.rows().expect("rows"),
            ..AppMessage::default()
        };
        let mut message = Message::plain(
            Snowflake::from_u64(1),
            Snowflake::from_u64(2),
            Snowflake::from_u64(3),
            "Choix",
        );
        message.dress(Some(app));
        let wire = serde_json::to_value(&message).expect("json");
        assert!(wire.get("flags").is_none());
        assert!(wire["app"].get("layout").is_none());
        assert_eq!(
            wire["app"]["components"],
            json!([{ "components": [{ "type": "button", "style": "secondary", "label": "Oui", "custom_id": "oui" }] }])
        );
        assert_eq!(
            read(json!([{ "type": "text_display", "content": "a" }])).rows(),
            Err(LAYOUT_FLAG_MISSING.to_string())
        );
        assert!(serde_json::from_value::<InteractionMessage>(json!({
            "components": [{ "components": [{ "type": "unknown" }] }]
        }))
        .is_err());
    }

    #[test]
    fn depth_count_and_size_are_refused_before_the_tree_is_kept() {
        let row = json!({ "type": "action_row", "components": [
            { "type": "button", "style": "secondary", "label": "a", "custom_id": "a" }
        ] });
        let nested = json!([{ "type": "container", "components": [
            { "type": "container", "components": [row] }
        ] }]);
        assert_eq!(read(nested).layout(), Err(LAYOUT_TOO_DEEP.to_string()));
        let mut deep = json!({ "type": "text_display", "content": "fond" });
        for _ in 0..30 {
            deep = json!({ "type": "container", "components": [deep] });
        }
        assert_eq!(
            read(json!([deep])).layout(),
            Err(LAYOUT_TOO_DEEP.to_string())
        );
        let forty: Vec<Value> = (0..40).map(|_| json!({ "type": "separator" })).collect();
        assert_eq!(
            layout_problem(&read(json!(forty)).layout().expect("40")),
            None
        );
        let more: Vec<Value> = (0..41).map(|_| json!({ "type": "separator" })).collect();
        assert_eq!(read(json!(more)).layout(), Err(LAYOUT_TOO_MANY.to_string()));
        let held = json!([
            { "type": "container", "components": (0..39).map(|_| json!({ "type": "separator" })).collect::<Vec<_>>() },
            { "type": "separator" }
        ]);
        assert_eq!(read(held).layout(), Err(LAYOUT_TOO_MANY.to_string()));
        let wide = json!([{ "type": "text_display", "content": "é".repeat(INPUT_TEXT_MAX_BYTES) }]);
        assert_eq!(read(wide).layout(), Err(LAYOUT_TOO_LARGE.to_string()));
        let many: Vec<Value> = (0..INPUT_VALUES_MAX + 1).map(|_| json!(1)).collect();
        assert_eq!(
            read(json!(many)).layout(),
            Err(LAYOUT_TOO_LARGE.to_string())
        );
        let open = "[".repeat(200_000);
        assert!(serde_json::from_str::<Components>(&open).is_err());
    }

    #[test]
    fn texts_descriptions_and_identifiers_are_bounded() {
        assert_eq!(
            layout_problem(&[]),
            Some(LAYOUT_EMPTY.to_string()),
            "an empty tree says nothing"
        );
        assert_eq!(layout_problem(&[text(&"é".repeat(4_000))]), None);
        assert!(layout_problem(&[text(&"a".repeat(2_001)), text(&"b".repeat(2_000))]).is_some());
        assert!(layout_problem(&[text("  \n")]).is_some());
        assert!(layout_problem(&[text("a\u{1F}b")]).is_some());
        let shaped = |value: Value| {
            read(value)
                .layout()
                .map_or_else(Some, |nodes| layout_problem(&nodes))
        };
        let button =
            json!({ "type": "button", "style": "secondary", "label": "a", "custom_id": "same" });
        let twice = json!([
            { "type": "action_row", "components": [button] },
            { "type": "section", "components": [{ "type": "text_display", "content": "a" }], "accessory": button }
        ]);
        assert_eq!(shaped(twice), Some("custom_id same appears twice".into()));
        let item = json!({ "media": { "url": "attachment://a.png" } });
        let eleven = json!([{ "type": "media_gallery", "items": vec![item.clone(); 11] }]);
        assert!(shaped(eleven).is_some());
        assert!(shaped(json!([{ "type": "media_gallery", "items": [] }])).is_some());
        let mut told = item;
        told["description"] = json!("d".repeat(1_025));
        assert!(shaped(json!([{ "type": "media_gallery", "items": [told] }])).is_some());
        assert!(
            shaped(json!([{ "type": "file", "file": { "url": "https://example.org/a" } }]))
                .is_some()
        );
        assert!(shaped(json!([{ "type": "container", "components": [] }])).is_some());
        assert!(shaped(json!([{ "type": "container", "accent_color": 0x0100_0000, "components": [{ "type": "separator" }] }])).is_some());
        assert!(shaped(json!([{ "type": "section", "components": [{ "type": "text_display", "content": "a" }] }])).is_some());
        assert!(shaped(json!([{ "type": "carrousel" }])).is_some());
        assert!(shaped(json!([{ "type": 10, "content": "a" }])).is_some());
    }

    #[test]
    fn a_media_names_a_file_that_can_be_shown_there() {
        let nodes = read(full()).layout().expect("layout");
        let files = [
            file("a.png", true, false),
            file("b.mp4", false, true),
            file("notes.pdf", false, false),
        ];
        let problems = |files: &[MessageFile]| -> Vec<String> {
            medias(&nodes)
                .iter()
                .filter_map(|media| file_problem(media, files))
                .collect()
        };
        assert!(problems(&files).is_empty());
        assert_eq!(problems(&files[..2]).len(), 1);
        assert_eq!(problems(&[file("a.png", false, false)]).len(), 3);
        let thumbnail = CitedMedia {
            url: "attachment://b.mp4",
            usage: MediaUse::Thumbnail,
            hidden: false,
        };
        assert!(file_problem(&thumbnail, &files).is_some());
    }

    #[test]
    fn the_readable_text_keeps_hidden_parts_hidden() {
        let nodes = read(json!([
            { "type": "text_display", "content": "Avant `code" },
            { "type": "container", "spoiler": true, "components": [
                { "type": "text_display", "content": "La fin || révélée \\" },
                { "type": "media_gallery", "items": [
                    { "media": { "url": "attachment://a.png" }, "description": "Le coupable" }
                ] }
            ] }
        ]))
        .layout()
        .expect("layout");
        assert_eq!(
            readable(&nodes),
            "Avant code\n||La fin  révélée||\n||Média : Le coupable||"
        );
        let hidden = |content: &str| json!({ "type": "container", "spoiler": true, "components": [{ "type": "text_display", "content": content }] });
        let shown = |blocks: Value| readable(&read(blocks).layout().expect("layout"));
        assert_eq!(
            shown(json!([hidden(
                "Fin :\n\n## Le *jardinier*\n> avoue_\n-# le mot_clé"
            )])),
            "||Fin :||\n\n||Le jardinier||\n||avoue||\n||le mot_clé||"
        );
        assert_eq!(
            shown(json!([
                { "type": "text_display", "content": "Le `code` : ||42||" },
                hidden("fin")
            ])),
            "Le code : ||42||\n||fin||"
        );
        assert_eq!(
            shown(json!([
                { "type": "text_display", "content": "Si `a || b`" },
                { "type": "text_display", "content": "alors ||c||" }
            ])),
            "Si a  b\nalors ||c||"
        );
        let bare = read(json!([
            { "type": "media_gallery", "items": [
                { "media": { "url": "attachment://a.png" } },
                { "media": { "url": "attachment://b.png" } }
            ] },
            { "type": "action_row", "components": [
                { "type": "button", "style": "secondary", "label": "a", "custom_id": "a" }
            ] }
        ]))
        .layout()
        .expect("layout");
        assert_eq!(
            readable(&bare),
            "Message mis en page par une application : 2 médias, 1 bouton."
        );
        assert_eq!(
            readable(&[text("Bonjour `x`"), text("**Suite**")]),
            "Bonjour `x`\n**Suite**"
        );
    }

    #[test]
    fn a_word_cut_between_two_blocks_is_read_whole() {
        assert_eq!(cut_words(&["inter", "dit"]), ["interdit"]);
        assert_eq!(cut_words(&["mot **in**", "ter", "dit. Fin"]), ["interdit"]);
        assert_eq!(cut_words(&["in", "**", "\u{200B}", "terdit"]), ["interdit"]);
        let split = read(json!([
            { "type": "section", "components": [{ "type": "text_display", "content": "inter" }],
              "accessory": { "type": "button", "style": "secondary", "label": "ici", "custom_id": "a" } },
            { "type": "text_display", "content": "dit" }
        ]))
        .layout()
        .expect("layout");
        assert!(screened_parts(&split)
            .lines()
            .any(|line| line == "interdit"));
        assert!(cut_words(&["fini.", "Autre"]).is_empty());
        assert!(cut_words(&["seul"]).is_empty());
        let nodes = read(full()).layout().expect("layout");
        let screened = screened_parts(&nodes);
        for part in [
            "Sortie",
            "Version 2",
            "Voir",
            "Un chat",
            "Site",
            "https://example.org/",
        ] {
            assert!(screened.contains(part), "{part} is screened");
        }
    }

    #[test]
    fn texts_leave_and_come_back_block_by_block() {
        let mut nodes = read(full()).layout().expect("layout");
        assert_eq!(spoken(&nodes), "# Sortie\u{1F}Version 2");
        respoken(&mut nodes, "# Départ\u{1F}Version 3");
        assert_eq!(spoken(&nodes), "# Départ\u{1F}Version 3");
        reworded(&mut nodes, str::to_uppercase);
        assert_eq!(spoken(&nodes), "# DÉPART\u{1F}VERSION 3");
    }

    #[test]
    fn a_webhook_body_with_foreign_parts_is_still_read() {
        for components in [
            json!(null),
            json!([{ "type": 1, "components": [] }]),
            json!("x"),
        ] {
            let body: ExecuteWebhookRequest = serde_json::from_value(json!({
                "content": "build", "components": components, "flags": null
            }))
            .expect("body");
            assert_eq!((body.content.as_str(), body.flags), ("build", 0));
        }
        let app: AppMessage = serde_json::from_value(json!({
            "layout": [{ "type": "hologram" }]
        }))
        .expect("an unknown component does not break the message");
        assert!(app.layout.is_empty());
        let kept: AppMessage = serde_json::from_value(json!({ "layout": full() })).expect("app");
        assert_eq!(kept.flags(), IS_COMPONENTS_V2);
        assert!(matches!(
            kept.control("notes"),
            Some(Component::Button(button)) if button.style == ButtonStyle::Primary
        ));
    }
}
