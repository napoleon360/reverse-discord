use crate::ai_place::{Look, Standing};
use crate::api::applications::seat_official;
use crate::auth::{generate_token, AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::applications::{self, NewApplication};
use rcord_db::repos::official_bot::{self as repo, OfficialBot};
use rcord_db::repos::{instance, sessions, users};
use rcord_proto::application::{bot_username, Intents, OfficialBotStatus};
use rcord_proto::ids::{ApplicationId, GuildId, UserId};
use rcord_proto::instance_ai::OfficialAi;
use rcord_proto::Permissions;
use sqlx::SqlitePool;
use std::io::Write;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

pub const NAME: &str = "Nex";
pub const DESCRIPTION: &str =
    "Bot officiel de l’instance : aide, absences, minuteurs, modération et outils du serveur.";
pub const PROVISION_VAR: &str = "RCORD_OFFICIAL_BOT_PROVISION";
pub const AUTOSTART_VAR: &str = "RCORD_OFFICIAL_BOT_AUTOSTART";
const TOKEN_FOLDER: &str = "official-bot";
const TOKEN_FILE: &str = "token";
const STAGED_TOKEN_FILE: &str = "token.next";

pub const INTENTS: Intents = Intents::GUILDS
    .union(Intents::GUILD_MEMBERS)
    .union(Intents::GUILD_VOICE_STATES)
    .union(Intents::GUILD_MESSAGES)
    .union(Intents::DIRECT_MESSAGES)
    .union(Intents::MESSAGE_CONTENT);

pub const ROLE_PERMISSIONS: Permissions = Permissions::VIEW_CHANNEL
    .union(Permissions::SEND_MESSAGES)
    .union(Permissions::ATTACH_FILES)
    .union(Permissions::ADD_REACTIONS);

pub fn enabled(raw: Option<&str>) -> bool {
    raw.map(str::trim)
        .is_none_or(|value| !matches!(value, "0" | "false" | "off" | "non"))
}

pub fn flag(name: &str) -> bool {
    enabled(std::env::var(name).ok().as_deref())
}

pub fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN_FOLDER).join(TOKEN_FILE)
}

pub fn read_token(data_dir: &Path) -> Option<String> {
    std::fs::read_to_string(token_path(data_dir))
        .ok()
        .map(|raw| raw.trim().to_string())
        .filter(|token| !token.is_empty())
}

pub fn write_token(data_dir: &Path, token: &str) -> std::io::Result<()> {
    let folder = data_dir.join(TOKEN_FOLDER);
    std::fs::create_dir_all(&folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o750))?;
    }
    let staged = folder.join(STAGED_TOKEN_FILE);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&staged)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&staged, folder.join(TOKEN_FILE))
}

pub async fn create(
    pool: &SqlitePool,
    application_id: ApplicationId,
    bot_user_id: UserId,
    owner_id: UserId,
    data_dir: &Path,
    now: i64,
) -> anyhow::Result<OfficialBot> {
    let token = generate_token();
    let username = bot_username(NAME, application_id.as_u64());
    let hash = sessions::token_hash(&token);
    let draft = NewApplication {
        id: application_id,
        owner_id,
        name: NAME,
        description: DESCRIPTION,
        bot_user_id,
        bot_username: &username,
        token_hash: &hash,
        intents: INTENTS,
        created_at: now,
    };
    anyhow::ensure!(
        applications::create(pool, &draft, i64::MAX).await?,
        "the official application could not be created"
    );
    write_token(data_dir, &token)?;
    repo::designate(pool, application_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("the official application vanished after its creation"))
}

pub async fn rotate_token(
    pool: &SqlitePool,
    official: OfficialBot,
    data_dir: &Path,
) -> anyhow::Result<()> {
    let token = generate_token();
    anyhow::ensure!(
        applications::replace_token(pool, official.application_id, &sessions::token_hash(&token))
            .await?,
        "the official application is unknown"
    );
    write_token(data_dir, &token)?;
    Ok(())
}

pub async fn token_matches(
    pool: &SqlitePool,
    official: OfficialBot,
    data_dir: &Path,
) -> anyhow::Result<bool> {
    let Some(token) = read_token(data_dir) else {
        return Ok(false);
    };
    Ok(
        applications::authenticate(pool, &sessions::token_hash(&token))
            .await?
            .is_some_and(|auth| auth.application_id == official.application_id),
    )
}

pub async fn prepare(
    state: &AppState,
    system_id: UserId,
    provision: bool,
) -> anyhow::Result<Option<OfficialBot>> {
    let pool = &state.db.pool;
    let data_dir = &state.config.data_dir;
    let mut official = repo::designated(pool).await?;
    if official.is_none() && provision {
        match repo::designation_key(pool).await? {
            None => {
                let application_id = state.next_id().await;
                let bot_user_id = state.next_id().await;
                let now = AppState::now_secs() as i64;
                let created =
                    create(pool, application_id, bot_user_id, system_id, data_dir, now).await?;
                info!(application_id = %created.application_id, bot_user_id = %created.bot_user_id, "official bot Nex created");
                official = Some(created);
            }
            Some(value) if value == repo::CLEARED => {
                info!("no official bot: the designation was cleared with rcord-cli admin official-bot clear");
            }
            Some(value) => {
                warn!(application_id = %value, "the designated official bot is missing or disabled: designate another one with rcord-cli admin official-bot set");
            }
        }
    }
    let Some(official) = official else {
        return Ok(None);
    };
    let owned = applications::get(pool, official.application_id)
        .await?
        .is_some_and(|record| record.owner_id == system_id);
    if owned && provision && !token_matches(pool, official, data_dir).await? {
        rotate_token(pool, official, data_dir).await?;
        info!("official bot token written to the data folder");
    }
    join_everywhere(state, official, system_id).await;
    Ok(Some(official))
}

pub async fn join_everywhere(state: &AppState, official: OfficialBot, actor: UserId) -> usize {
    let missing = match repo::guilds_to_join(&state.db.pool, official.bot_user_id).await {
        Ok(missing) => missing,
        Err(error) => {
            warn!(%error, "servers without the official bot could not be listed");
            return 0;
        }
    };
    let mut joined = 0;
    for guild_id in missing {
        match seat_official(state, official, guild_id, actor).await {
            Ok(true) => joined += 1,
            Ok(false) => {}
            Err(error) => warn!(%error, %guild_id, "the official bot could not join a server"),
        }
    }
    if joined > 0 {
        info!(joined, "official bot added to existing servers");
    }
    joined
}

pub async fn welcome(state: &AppState, guild_id: GuildId) {
    let official = match repo::designated(&state.db.pool).await {
        Ok(Some(official)) => official,
        Ok(None) => return,
        Err(error) => {
            warn!(%error, "official bot could not be looked up");
            return;
        }
    };
    let actor = match crate::system::account_id(state).await {
        Ok(Some(system_id)) => system_id,
        _ => official.bot_user_id,
    };
    if let Err(error) = seat_official(state, official, guild_id, actor).await {
        warn!(%error, %guild_id, "the official bot could not join a new server");
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/official-bot", get(status))
        .route("/official-bot/ai", get(ai_settings))
}

async fn status(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<OfficialBotStatus>> {
    let Some(official) = repo::designated(&state.db.pool).await? else {
        return Ok(Json(OfficialBotStatus {
            user: None,
            online: false,
        }));
    };
    let user = users::find_by_id(&state.db.pool, official.bot_user_id).await?;
    let online = user.is_some() && crate::gateway::presence::is_connected(official.bot_user_id);
    Ok(Json(OfficialBotStatus { user, online }))
}

async fn ai_settings(State(state): State<AppState>, caller: Caller) -> AppResult<Json<OfficialAi>> {
    if !caller.is_bot() || !repo::is_official(&state.db.pool, caller.id).await? {
        return Err(AppError::Forbidden);
    }
    let settings = instance::ai_settings(&state.db.pool).await?;
    let engine = state.engine_watch.look(&settings, Look::WORK).await;
    let ai = Standing::of(&settings, engine.as_ref());
    if ai != Standing::Ready {
        return Ok(Json(OfficialAi {
            ai_pause: ai.pause(),
            ..OfficialAi::default()
        }));
    }
    Ok(Json(OfficialAi {
        enabled: true,
        endpoint: settings.endpoint,
        model: settings.model,
        place: engine.map(|engine| engine.place),
        ai_pause: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_accept_the_usual_negations() {
        assert!(enabled(None));
        assert!(enabled(Some("1")));
        assert!(enabled(Some("oui")));
        for off in ["0", " 0 ", "false", "off", "non"] {
            assert!(!enabled(Some(off)), "{off}");
        }
    }

    #[test]
    fn the_official_role_never_administers() {
        assert!(!ROLE_PERMISSIONS.contains(Permissions::ADMINISTRATOR));
        assert!(!ROLE_PERMISSIONS.contains(Permissions::MANAGE_GUILD));
        assert!(ROLE_PERMISSIONS.contains(Permissions::SEND_MESSAGES | Permissions::VIEW_CHANNEL));
        assert!(INTENTS.contains(Intents::DIRECT_MESSAGES | Intents::MESSAGE_CONTENT));
    }

    #[test]
    fn the_token_file_is_replaced_whole_and_private() {
        let folder = std::env::temp_dir().join(format!(
            "rcord-official-token-{}-{}",
            std::process::id(),
            AppState::now_secs()
        ));
        write_token(&folder, "premier").expect("write");
        write_token(&folder, "second").expect("rewrite");
        assert_eq!(read_token(&folder).as_deref(), Some("second"));
        assert!(!folder.join(TOKEN_FOLDER).join(STAGED_TOKEN_FILE).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_path(&folder))
                .expect("metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
