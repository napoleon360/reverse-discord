use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::messages::CONTENT_MAX_CHARS;
use super::moderation::require_participation;
use super::profile_media::{render_blocking, serve_public, stage_field};
use super::uploads::{invalid_multipart, io_failure};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::maintenance::{emoji_dir, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, Detected, Fit, ImageKind, RenderOptions};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get};
use axum::{Json, Router};
use rcord_db::repos::emojis::{self, InsertOutcome};
use rcord_proto::emoji::{
    find_tokens, is_emoji_name, CustomEmoji, EmojiId, EmojiToken, GuildEmojisUpdateEvent,
    EMOJI_MAX_BYTES, EMOJI_MAX_EDGE, EMOJI_NAME_MAX_CHARS, EMOJI_NAME_MIN_CHARS,
    GUILD_EMOJIS_UPDATE,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::Permissions;
use serde_json::json;
use std::collections::HashMap;
use std::time::Duration;

const CHANGE_LIMIT: u32 = 10;
const CHANGE_WINDOW: Duration = Duration::from_secs(600);
const NAME_FIELD_MAX_BYTES: usize = 128;
const TOKENS_PER_MESSAGE_MAX: usize = 200;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/emojis",
            get(list)
                .post(upload)
                .layer(DefaultBodyLimit::max(EMOJI_MAX_BYTES + 64 * 1024)),
        )
        .route("/guilds/{guild_id}/emojis/{emoji_id}", delete(remove))
        .route("/emojis/{name}", get(serve))
}

pub(super) fn parse_file_name(name: &str) -> Option<(EmojiId, bool)> {
    let (id, extension) = name.rsplit_once('.')?;
    let animated = match extension {
        "png" => false,
        "gif" => true,
        _ => return None,
    };
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((Snowflake::parse_decimal(id)?, animated))
}

fn validated_name(raw: Option<String>) -> AppResult<String> {
    let name = raw.unwrap_or_default().trim().to_string();
    if is_emoji_name(&name) {
        Ok(name)
    } else {
        Err(AppError::BadRequest(format!(
            "name must contain {EMOJI_NAME_MIN_CHARS} to {EMOJI_NAME_MAX_CHARS} letters, digits or underscores"
        )))
    }
}

fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("emoji:{user_id}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

pub(super) async fn announce(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    let emojis = emojis::list_for_guild(&state.db.pool, guild_id).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_EMOJIS_UPDATE,
        GatewayEvent::payload(&GuildEmojisUpdateEvent { guild_id, emojis }),
    ));
    Ok(())
}

pub(super) async fn canonical_content(
    state: &AppState,
    author: UserId,
    content: &str,
) -> AppResult<String> {
    let usable = usable_in(state, author, content).await?;
    Ok(respelled(content, |token| {
        usable
            .get(&token.id)
            .map(|emoji| emoji.token().canonical())
            .unwrap_or_else(|| token.shortcode())
    }))
}

pub(super) async fn launched_content(
    state: &AppState,
    launcher: UserId,
    content: &str,
) -> AppResult<String> {
    let usable = usable_in(state, launcher, content).await?;
    Ok(as_launched(content, &usable))
}

fn as_launched(content: &str, usable: &HashMap<EmojiId, CustomEmoji>) -> String {
    let shown = respelled(content, |token| match usable.get(&token.id) {
        Some(emoji) => EmojiToken {
            animated: emoji.animated,
            ..token.clone()
        }
        .canonical(),
        None => token.shortcode(),
    });
    if shown.trim().chars().count() > CONTENT_MAX_CHARS {
        as_shortcodes(content)
    } else {
        shown
    }
}

async fn usable_in(
    state: &AppState,
    author: UserId,
    content: &str,
) -> AppResult<HashMap<EmojiId, CustomEmoji>> {
    let spans = find_tokens(content);
    if spans.is_empty() {
        return Ok(HashMap::new());
    }
    let mut ids: Vec<EmojiId> = spans.iter().map(|span| span.token.id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.truncate(TOKENS_PER_MESSAGE_MAX);
    Ok(emojis::usable(&state.db.pool, author, &ids)
        .await?
        .into_iter()
        .map(|emoji| (emoji.id, emoji))
        .collect())
}

pub(super) fn as_shortcodes(content: &str) -> String {
    respelled(content, EmojiToken::shortcode)
}

fn respelled(content: &str, spelled: impl Fn(&EmojiToken) -> String) -> String {
    let mut rewritten = String::with_capacity(content.len());
    let mut cursor = 0usize;
    for span in find_tokens(content) {
        rewritten.push_str(&content[cursor..span.start]);
        rewritten.push_str(&spelled(&span.token));
        cursor = span.end;
    }
    rewritten.push_str(&content[cursor..]);
    rewritten
}

pub(super) enum ReactionEmoji {
    Unicode(String),
    Custom(EmojiToken),
}

pub(super) fn reaction_emoji(raw: &str) -> Option<ReactionEmoji> {
    if raw.contains(':') {
        EmojiToken::parse(raw).map(ReactionEmoji::Custom)
    } else {
        super::reactions::valid_emoji(raw).then(|| ReactionEmoji::Unicode(raw.to_string()))
    }
}

pub(super) fn stored_reaction(raw: &str) -> AppResult<String> {
    match reaction_emoji(raw) {
        Some(ReactionEmoji::Unicode(emoji)) => Ok(emoji),
        Some(ReactionEmoji::Custom(token)) => Ok(token.canonical()),
        None => Err(invalid_reaction()),
    }
}

fn invalid_reaction() -> AppError {
    AppError::BadRequest(
        "emoji must be a single emoji of at most 32 bytes or a custom emoji <:name:id>".into(),
    )
}

pub(super) async fn usable_reaction(
    state: &AppState,
    user_id: UserId,
    raw: &str,
) -> AppResult<String> {
    match reaction_emoji(raw) {
        Some(ReactionEmoji::Unicode(emoji)) => Ok(emoji),
        Some(ReactionEmoji::Custom(token)) => {
            let found = emojis::usable(&state.db.pool, user_id, &[token.id]).await?;
            found
                .into_iter()
                .next()
                .map(|emoji| emoji.token().canonical())
                .ok_or_else(|| {
                    AppError::BadRequest("custom emojis come from a server you belong to".into())
                })
        }
        None => Err(invalid_reaction()),
    }
}

struct Submission {
    name: Option<String>,
    head: Option<Vec<u8>>,
}

async fn read_submission(
    multipart: &mut Multipart,
    staged: &std::path::Path,
) -> AppResult<Submission> {
    let mut submission = Submission {
        name: None,
        head: None,
    };
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        match field.name() {
            Some("name") => {
                let text = field.text().await.map_err(invalid_multipart)?;
                if text.len() > NAME_FIELD_MAX_BYTES {
                    return Err(AppError::BadRequest("name is too long".into()));
                }
                submission.name = Some(text);
            }
            Some("file") => {
                if submission.head.is_some() {
                    return Err(AppError::BadRequest(
                        "only one file field is allowed".into(),
                    ));
                }
                submission.head = Some(stage_field(field, staged, EMOJI_MAX_BYTES).await?);
            }
            _ => {}
        }
    }
    Ok(submission)
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<CustomEmoji>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(
        emojis::list_for_guild(&state.db.pool, guild_id).await?,
    ))
}

async fn store(
    state: &AppState,
    id: EmojiId,
    head: &[u8],
    staged: &std::path::Path,
) -> AppResult<bool> {
    let kind = match media::sniff(head, None) {
        Detected::Image(kind @ (ImageKind::Png | ImageKind::Gif | ImageKind::WebP)) => kind,
        _ => {
            return Err(AppError::BadRequest(
                "an emoji must be a PNG, WebP or GIF image".into(),
            ))
        }
    };
    let directory = emoji_dir(&state.config);
    let rendered = render_blocking(
        state,
        kind,
        staged.to_path_buf(),
        directory.join(emojis::static_file(id)),
        directory.join(emojis::animated_file(id)),
        RenderOptions {
            fit: Fit::Within(EMOJI_MAX_EDGE, EMOJI_MAX_EDGE),
            jpeg_for_opaque: false,
            keep_animation: true,
        },
        crate::storage::media::Framing::default(),
    )
    .await?;
    Ok(rendered.animated)
}

pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<CustomEmoji>)> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    require_participation(&state, guild_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let directory = emoji_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let id = state.next_id().await;
    let staged = directory.join(format!("{id}{UPLOAD_SUFFIX}"));
    let stored = match read_submission(&mut multipart, &staged).await {
        Ok(submission) => match (validated_name(submission.name), submission.head) {
            (Ok(name), Some(head)) => store(&state, id, &head, &staged)
                .await
                .map(|animated| (name, animated)),
            (Err(error), _) => Err(error),
            (Ok(_), None) => Err(AppError::BadRequest("file field is required".into())),
        },
        Err(error) => Err(error),
    };
    let _ = local_fs::remove(&staged).await;
    let files = emojis::files_of(id, true);
    let (name, animated) = match stored {
        Ok(stored) => stored,
        Err(error) => {
            local_fs::remove_all(&directory, &files).await;
            return Err(error);
        }
    };
    let most = usize::try_from(super::boosts::limits(&state, guild_id).await?.emojis).unwrap_or(0);
    let emoji = CustomEmoji {
        id,
        guild_id,
        name,
        creator_id: user.id,
        animated,
        created_at: AppState::now_secs() as i64,
    };
    let outcome = emojis::insert(&state.db.pool, &emoji, most).await;
    let refusal = match outcome {
        Ok(InsertOutcome::Created) => None,
        Ok(InsertOutcome::NameTaken) => Some(AppError::BadRequest(
            "this server already has an emoji with that name".into(),
        )),
        Ok(InsertOutcome::GuildFull) => Some(AppError::BadRequest(format!(
            "a server holds at most {most} emojis"
        ))),
        Err(error) => Some(error.into()),
    };
    if let Some(refusal) = refusal {
        local_fs::remove_all(&directory, &files).await;
        return Err(refusal);
    }
    announce(&state, guild_id).await?;
    Audit::new(guild_id, user.id, AuditActionType::EmojiCreate)
        .target(emoji.id)
        .changes(json!({ "name": emoji.name, "animated": emoji.animated }))
        .record(&state)
        .await;
    Ok((StatusCode::CREATED, Json(emoji)))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, emoji_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let emoji_id = Snowflake::from_u64(emoji_id);
    require_member(&state, guild_id, user.id).await?;
    let emoji = emojis::get(&state.db.pool, emoji_id)
        .await?
        .filter(|emoji| emoji.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    if emoji.creator_id != user.id {
        require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    }
    throttle_changes(&state, user.id)?;
    let removed = emojis::delete(&state.db.pool, guild_id, emoji_id)
        .await?
        .ok_or(AppError::NotFound)?;
    local_fs::remove_all(
        &emoji_dir(&state.config),
        &emojis::files_of(removed.id, removed.animated),
    )
    .await;
    announce(&state, guild_id).await?;
    Audit::new(guild_id, user.id, AuditActionType::EmojiDelete)
        .target(removed.id)
        .changes(json!({ "name": removed.name }))
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn serve(
    State(state): State<AppState>,
    Path(name): Path<String>,
    request: Request,
) -> AppResult<Response> {
    let (id, animated) = parse_file_name(&name).ok_or(AppError::NotFound)?;
    let emoji = emojis::get(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if animated && !emoji.animated {
        return Err(AppError::NotFound);
    }
    let (file, content_type) = if animated {
        (emojis::animated_file(id), "image/gif")
    } else {
        (emojis::static_file(id), "image/png")
    };
    serve_public(&emoji_dir(&state.config).join(file), content_type, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_file_names_name_an_identifier_and_a_format() {
        assert_eq!(
            parse_file_name("123.png"),
            Some((Snowflake::from_u64(123), false))
        );
        assert_eq!(
            parse_file_name("123.gif"),
            Some((Snowflake::from_u64(123), true))
        );
        for refused in ["123.jpg", "abc.png", ".png", "123", "1.2.png", "../1.png"] {
            assert_eq!(parse_file_name(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_custom_emoji_returns_to_its_name() {
        assert_eq!(
            as_shortcodes("bravo <:party:42> et <a:danse:43> 👍"),
            "bravo :party: et :danse: 👍"
        );
        assert_eq!(as_shortcodes("rien"), "rien");
    }

    #[test]
    fn an_emoji_keeps_the_name_an_application_gave_it_whoever_may_use_it() {
        let emoji = CustomEmoji {
            id: Snowflake::from_u64(42),
            guild_id: Snowflake::from_u64(1),
            name: "nom_du_serveur".into(),
            creator_id: Snowflake::from_u64(2),
            animated: true,
            created_at: 0,
        };
        let usable = HashMap::from([(emoji.id, emoji)]);
        let written = "bravo <:essai:42>";
        let shown = as_launched(written, &usable);
        assert_eq!(shown, "bravo <a:essai:42>");
        let hidden = as_launched(written, &HashMap::new());
        assert_eq!(hidden, "bravo :essai:");
        assert_eq!(as_shortcodes(&shown), as_shortcodes(&hidden));
        let full = format!("{}<:essai:42>", "é".repeat(CONTENT_MAX_CHARS - 11));
        assert_eq!(full.chars().count(), CONTENT_MAX_CHARS);
        assert_eq!(as_launched(&full, &usable), as_shortcodes(&full));
    }

    #[test]
    fn reactions_accept_unicode_and_canonical_custom_emojis() {
        assert_eq!(stored_reaction("👍").ok().as_deref(), Some("👍"));
        assert_eq!(
            stored_reaction("party:42").ok().as_deref(),
            Some("<:party:42>")
        );
        assert_eq!(
            stored_reaction("<a:party:42>").ok().as_deref(),
            Some("<a:party:42>")
        );
        assert!(stored_reaction("abc").is_err());
        assert!(stored_reaction("<:p:1>").is_err());
        assert!(validated_name(Some("  ok_2 ".into())).is_ok());
        assert!(validated_name(Some("é".into())).is_err());
        assert!(validated_name(None).is_err());
    }
}
