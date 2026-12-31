use super::app_media::{self, is_local_media};
use super::mentions::Naming;
use super::messages::{validated_content, CONTENT_MAX_CHARS};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rcord_proto::ids::UserId;
use rcord_proto::interaction::{
    attachment_name, components_problem, embeds_problem, AppMessage, InteractionMessage,
    MessageFile, RichEmbed,
};
use rcord_proto::layout::{
    file_problem, is_laid_out, layout_problem, medias, readable, respoken, spoken, Components,
    LayoutComponent, IS_COMPONENTS_V2, LAYOUT_CONTENT, LAYOUT_FLAGS, LAYOUT_INVALID_CODE,
    LAYOUT_LOCKED, LAYOUT_LOCKED_CODE, LAYOUT_MEDIA_REFUSED, LAYOUT_MEDIA_REFUSED_CODE, TEXT_BREAK,
};
use rcord_proto::ProtoError;
use std::borrow::Cow;

pub(super) struct Asked<'a> {
    pub content: &'a str,
    pub embeds: &'a [RichEmbed],
    pub components: &'a Components,
    pub flags: u32,
    pub files: &'a [MessageFile],
}

impl Asked<'_> {
    fn carries_text(&self) -> bool {
        !self.content.trim().is_empty() || !self.embeds.is_empty()
    }

    pub fn over(self, kept: u32) -> AppResult<Self> {
        if !is_laid_out(kept) || is_laid_out(self.flags) {
            return Ok(self);
        }
        if self.carries_text() {
            return Err(locked());
        }
        Ok(Self {
            flags: self.flags | IS_COMPONENTS_V2,
            ..self
        })
    }
}

impl<'a> From<&'a InteractionMessage> for Asked<'a> {
    fn from(data: &'a InteractionMessage) -> Self {
        Self {
            content: &data.content,
            embeds: &data.embeds,
            components: &data.components,
            flags: data.flags,
            files: &data.files,
        }
    }
}

pub(super) fn locked() -> AppError {
    AppError::Proto(ProtoError::new(LAYOUT_LOCKED_CODE, LAYOUT_LOCKED))
}

pub(super) fn invalid(problem: impl Into<String>) -> AppError {
    AppError::Proto(ProtoError::new(LAYOUT_INVALID_CODE, problem))
}

pub(super) fn missing_file() -> AppError {
    AppError::Proto(ProtoError::new(
        LAYOUT_MEDIA_REFUSED_CODE,
        "a file cited by the components is no longer attached to this message",
    ))
}

fn media_problem(nodes: &[LayoutComponent], files: &[MessageFile]) -> Option<String> {
    medias(nodes).iter().find_map(|media| {
        if attachment_name(media.url).is_some() {
            file_problem(media, files)
        } else {
            (!is_local_media(media.url)).then(|| LAYOUT_MEDIA_REFUSED.to_string())
        }
    })
}

pub(super) async fn parts(state: &AppState, asked: Asked<'_>) -> AppResult<AppMessage> {
    if !is_laid_out(asked.flags) {
        let components = asked.components.rows().map_err(AppError::BadRequest)?;
        if let Some(problem) =
            embeds_problem(asked.embeds).or_else(|| components_problem(&components))
        {
            return Err(AppError::BadRequest(problem));
        }
        let mut embeds = asked.embeds.to_vec();
        app_media::resolve_embeds(state, &mut embeds, asked.files).await?;
        return Ok(AppMessage {
            embeds,
            components,
            ..AppMessage::default()
        });
    }
    if asked.flags != IS_COMPONENTS_V2 {
        return Err(invalid(LAYOUT_FLAGS));
    }
    if asked.carries_text() {
        return Err(invalid(LAYOUT_CONTENT));
    }
    let layout = asked.components.layout().map_err(invalid)?;
    if let Some(problem) = layout_problem(&layout) {
        return Err(invalid(problem));
    }
    if let Some(problem) = media_problem(&layout, asked.files) {
        return Err(AppError::Proto(ProtoError::new(
            LAYOUT_MEDIA_REFUSED_CODE,
            problem,
        )));
    }
    Ok(AppMessage {
        layout,
        ..AppMessage::default()
    })
}

pub(super) fn as_sent(data: &InteractionMessage) -> AppMessage {
    if is_laid_out(data.flags) {
        AppMessage {
            layout: data.components.layout().unwrap_or_default(),
            ..AppMessage::default()
        }
    } else {
        AppMessage {
            embeds: data.embeds.clone(),
            components: data.components.rows().unwrap_or_default(),
            ..AppMessage::default()
        }
    }
}

fn laid(app: Option<&AppMessage>) -> Option<&[LayoutComponent]> {
    app.map(|app| app.layout.as_slice())
        .filter(|nodes| !nodes.is_empty())
}

pub(super) fn is_laid(app: Option<&AppMessage>) -> bool {
    laid(app).is_some()
}

pub(super) fn raw<'a>(app: Option<&AppMessage>, content: &'a str) -> Cow<'a, str> {
    laid(app).map_or(Cow::Borrowed(content), |nodes| Cow::Owned(spoken(nodes)))
}

pub(super) fn bounded(
    app: Option<&AppMessage>,
    spelled: &str,
    attached: usize,
) -> AppResult<String> {
    if !is_laid(app) {
        return validated_content(spelled, attached);
    }
    if spelled.chars().filter(|c| *c != TEXT_BREAK).count() > CONTENT_MAX_CHARS {
        return Err(invalid(format!(
            "the text_display components of a message hold at most {CONTENT_MAX_CHARS} characters in all"
        )));
    }
    Ok(spelled.to_string())
}

pub(super) fn respell(app: Option<&mut AppMessage>, text: &str) {
    if let Some(app) = app.filter(|app| !app.layout.is_empty()) {
        respoken(&mut app.layout, text);
    }
}

pub(super) fn shown(app: Option<&AppMessage>, text: String) -> String {
    laid(app).map_or(text, readable)
}

pub(super) fn naming(app: Option<&AppMessage>, launcher: Option<UserId>) -> Naming {
    if is_laid(app) {
        Naming::Identifiers
    } else {
        Naming::of(launcher)
    }
}
