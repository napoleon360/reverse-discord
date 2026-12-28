use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use rcord_db::repos::family::Moment;
use rcord_db::repos::system::{self as repo, NewAnnouncement, Placed, Slot};
use rcord_proto::ids::{SessionId, SnowflakeGenerator, UserId};
use rcord_proto::notices::{changelog_content, LoginAlertState, SystemCard};
use rcord_proto::rest::User;
use rcord_proto::social::{DmChannel, DmMessage, DmMessageCreateEvent, DM_MESSAGE_CREATE};
use rcord_proto::system::{
    announcement_content, announcement_problem, is_reserved_name, CreateSystemAnnouncementRequest,
    SystemAnnouncement, SystemNoticeKind, ANNOUNCEMENT_BATCH, GLOBAL_ANNOUNCEMENT_INTERVAL_SECS,
    RESERVED_NAME, RESERVED_NAME_CODE, SYSTEM_ACCOUNT_LOCKED, SYSTEM_ACCOUNT_LOCKED_CODE,
    SYSTEM_DM_READ_ONLY, SYSTEM_DM_READ_ONLY_CODE, SYSTEM_USERNAME, WARNING_REASON_MAX_CHARS,
};
use rcord_proto::ProtoError;
use sqlx::SqlitePool;
use std::time::Duration;
use tokio::sync::Mutex;
use tracing::{info, warn};

const LOGIN_NOTICE_LIMIT: u32 = 20;
const NOTICE_WINDOW: Duration = Duration::from_secs(3_600);
const INLINE_MAX_CHARS: usize = 160;

pub fn locked() -> AppError {
    AppError::Refused(ProtoError::new(
        SYSTEM_ACCOUNT_LOCKED_CODE,
        SYSTEM_ACCOUNT_LOCKED,
    ))
}

pub fn read_only() -> AppError {
    AppError::Refused(ProtoError::new(
        SYSTEM_DM_READ_ONLY_CODE,
        SYSTEM_DM_READ_ONLY,
    ))
}

pub fn refuse_reserved(name: &str) -> AppResult<()> {
    if is_reserved_name(name) {
        Err(AppError::Proto(ProtoError::new(
            RESERVED_NAME_CODE,
            RESERVED_NAME,
        )))
    } else {
        Ok(())
    }
}

pub async fn ensure(state: &AppState) -> AppResult<UserId> {
    let new_id = state.next_id().await;
    let seeded = repo::ensure_account(&state.db.pool, new_id).await?;
    if seeded.created {
        info!(user_id = %seeded.id, username = %seeded.username, "official rcord account created");
    }
    if seeded.username != SYSTEM_USERNAME {
        warn!(
            username = %seeded.username,
            "a human account already owns the name rcord: the official account uses a reserved fallback name"
        );
    }
    let _ = state.system_account.set(seeded.id);
    Ok(seeded.id)
}

pub async fn account_id(state: &AppState) -> AppResult<Option<UserId>> {
    if let Some(id) = state.system_account.get() {
        return Ok(Some(*id));
    }
    let found = repo::account_id(&state.db.pool).await?;
    if let Some(id) = found {
        let _ = state.system_account.set(id);
    }
    Ok(found)
}

pub async fn is_system(state: &AppState, user_id: UserId) -> AppResult<bool> {
    match state.system_account.get() {
        Some(id) => Ok(*id == user_id),
        None => Ok(repo::is_system(&state.db.pool, user_id).await?),
    }
}

pub async fn refuse_system(state: &AppState, user_id: UserId) -> AppResult<()> {
    if is_system(state, user_id).await? {
        Err(locked())
    } else {
        Ok(())
    }
}

pub async fn refuse_any_system(state: &AppState, user_ids: &[UserId]) -> AppResult<()> {
    if repo::includes_system(&state.db.pool, user_ids).await? {
        Err(locked())
    } else {
        Ok(())
    }
}

pub fn refuse_system_dm(channel: &DmChannel) -> AppResult<()> {
    if channel.is_system_dm {
        Err(read_only())
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    NewLogin {
        address: Option<String>,
        agent: Option<String>,
        new_device: bool,
        session_id: Option<SessionId>,
    },
    PasswordChanged {
        revoked_sessions: u64,
    },
    TotpEnabled,
    TotpDisabled,
    BackupCodesRegenerated,
    ExportReady,
    Warned {
        reason: String,
    },
    Suspended,
    Restored,
    PasswordReset,
    QuotaChanged {
        quota_bytes: Option<i64>,
    },
    LoginLocked {
        failures: u32,
        address: Option<String>,
        agent: Option<String>,
    },
    RefreshReplayed {
        address: Option<String>,
        agent: Option<String>,
    },
    Changelog {
        version: String,
        previous: String,
        highlights: Vec<String>,
    },
    PasswordResetByEmail {
        revoked_sessions: u64,
    },
    EmailChanged,
    EmailRemoved,
    PasskeyAdded {
        label: String,
    },
    PasskeyRemoved {
        label: String,
    },
    PasskeyCloned {
        label: String,
    },
    QrLoginApproved {
        address: Option<String>,
        agent: Option<String>,
    },
    FamilyRequested {
        name: String,
    },
    FamilyLinked {
        name: String,
    },
    FamilyEnded {
        name: String,
        linked: bool,
    },
    FamilyLock {
        name: String,
        locked: bool,
    },
    ApplicationAccepted {
        guild: String,
    },
    ApplicationRefused {
        guild: String,
    },
}

pub fn inline(value: Option<&str>) -> String {
    let cleaned: String = value
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '`' | '<' | '>' | '[' | ']' | '*' | '_' | '|'))
        .take(INLINE_MAX_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "inconnu".into()
    } else {
        trimmed.to_string()
    }
}

fn quoted_reason(reason: &str) -> String {
    reason
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(WARNING_REASON_MAX_CHARS)
        .collect::<String>()
        .lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn readable_bytes(bytes: i64) -> String {
    const MIB: i64 = 1024 * 1024;
    const GIB: i64 = 1024 * MIB;
    if bytes >= GIB {
        format!("{:.1} Gio", bytes as f64 / GIB as f64)
    } else {
        format!("{} Mio", bytes / MIB)
    }
}

impl Notice {
    pub const fn kind(&self) -> SystemNoticeKind {
        match self {
            Self::NewLogin { .. }
            | Self::PasswordChanged { .. }
            | Self::TotpEnabled
            | Self::TotpDisabled
            | Self::BackupCodesRegenerated
            | Self::LoginLocked { .. }
            | Self::RefreshReplayed { .. }
            | Self::PasswordResetByEmail { .. }
            | Self::EmailChanged
            | Self::EmailRemoved
            | Self::PasskeyAdded { .. }
            | Self::PasskeyRemoved { .. }
            | Self::PasskeyCloned { .. }
            | Self::QrLoginApproved { .. }
            | Self::FamilyRequested { .. }
            | Self::FamilyLinked { .. }
            | Self::FamilyEnded { .. }
            | Self::FamilyLock { .. } => SystemNoticeKind::Security,
            Self::ExportReady => SystemNoticeKind::Export,
            Self::Warned { .. }
            | Self::Suspended
            | Self::Restored
            | Self::PasswordReset
            | Self::QuotaChanged { .. }
            | Self::ApplicationAccepted { .. }
            | Self::ApplicationRefused { .. } => SystemNoticeKind::Moderation,
            Self::Changelog { .. } => SystemNoticeKind::Announcement,
        }
    }

    pub fn card(&self) -> Option<SystemCard> {
        match self {
            Self::NewLogin {
                session_id: Some(session_id),
                ..
            } => Some(SystemCard::LoginAlert {
                session_id: *session_id,
                state: LoginAlertState::Pending,
            }),
            Self::Changelog {
                version, previous, ..
            } => Some(SystemCard::Changelog {
                version: version.clone(),
                previous_version: Some(previous.clone()),
            }),
            _ => None,
        }
    }

    pub fn content(&self) -> String {
        match self {
            Self::NewLogin {
                address,
                agent,
                new_device,
                ..
            } => format!(
                "**Nouvelle connexion à votre compte**\n\nUne connexion vient d’avoir lieu depuis {}.\n\n- Adresse : `{}`\n- Appareil : `{}`\n\nSi c’était vous, il n’y a rien à faire. Sinon, changez votre mot de passe et fermez les sessions inconnues dans **Appareils et sessions**.",
                if *new_device {
                    "un appareil que rcord ne connaissait pas encore"
                } else {
                    "une adresse que rcord ne connaissait pas encore"
                },
                inline(address.as_deref()),
                inline(agent.as_deref())
            ),
            Self::PasswordChanged { revoked_sessions } => format!(
                "**Mot de passe modifié**\n\nLe mot de passe de votre compte vient d’être changé. {} autre(s) session(s) ont été fermées.\n\nSi vous n’êtes pas à l’origine de ce changement, réinitialisez votre mot de passe et vérifiez vos **Appareils et sessions**.",
                revoked_sessions
            ),
            Self::TotpEnabled => "**Double authentification activée**\n\nVotre compte demande désormais un code de votre application d’authentification à chaque connexion. Gardez vos codes de secours en lieu sûr.".into(),
            Self::TotpDisabled => "**Double authentification désactivée**\n\nVotre compte ne demande plus de code à la connexion. Si ce n’était pas vous, changez votre mot de passe et réactivez la double authentification dans **Appareils et sessions**.".into(),
            Self::BackupCodesRegenerated => "**Codes de secours régénérés**\n\nDe nouveaux codes de secours ont été créés : les anciens ne fonctionnent plus.".into(),
            Self::ExportReady => "**Votre export de données est prêt**\n\nL’export RGPD de votre compte a été généré et son téléchargement a commencé. Il contient vos messages, vos réglages et la liste de vos fichiers.".into(),
            Self::Warned { reason } => format!(
                "**Avertissement de l’administration de l’instance**\n\nUn administrateur de cette instance vous adresse l’avertissement suivant :\n\n{}\n\nCe message est consigné. Merci d’en tenir compte.",
                quoted_reason(reason)
            ),
            Self::Suspended => "**Compte suspendu**\n\nUn administrateur de l’instance a suspendu votre compte : toutes vos sessions ont été fermées.".into(),
            Self::Restored => "**Compte réactivé**\n\nUn administrateur de l’instance a levé la suspension de votre compte.".into(),
            Self::PasswordReset => "**Mot de passe réinitialisé par l’administration**\n\nUn administrateur de l’instance a réinitialisé votre mot de passe et fermé vos sessions. La double authentification a été désactivée.".into(),
            Self::QuotaChanged { quota_bytes } => match quota_bytes {
                Some(bytes) => format!(
                    "**Quota de stockage modifié**\n\nVotre quota de stockage est désormais de **{}**.",
                    readable_bytes(*bytes)
                ),
                None => "**Quota de stockage modifié**\n\nVotre compte suit désormais le quota par défaut de l’instance.".into(),
            },
            Self::LoginLocked {
                failures,
                address,
                agent,
            } => format!(
                "**Tentatives de connexion bloquées**\n\n{failures} essais de mot de passe faux d’affilée viennent d’être faits sur votre compte : les connexions depuis un appareil inconnu sont suspendues quelques minutes.\n\n- Dernière adresse : `{}`\n- Appareil : `{}`\n\nSi ce n’était pas vous, choisissez un mot de passe plus long et activez la double authentification dans **Appareils et sessions**.",
                inline(address.as_deref()),
                inline(agent.as_deref())
            ),
            Self::RefreshReplayed { address, agent } => format!(
                "**Session fermée : jeton volé détecté**\n\nUn ancien jeton de rafraîchissement de votre session vient d’être présenté une seconde fois, signe qu’il a été copié. rcord a fermé cette session sur tous les appareils qui la partageaient.\n\n- Adresse : `{}`\n- Appareil : `{}`\n\nReconnectez-vous, changez votre mot de passe et vérifiez vos **Appareils et sessions**.",
                inline(address.as_deref()),
                inline(agent.as_deref())
            ),
            Self::Changelog {
                version,
                highlights,
                ..
            } => changelog_content(version, highlights),
            Self::PasswordResetByEmail { revoked_sessions } => format!(
                "**Mot de passe réinitialisé par e-mail**\n\nLe mot de passe de votre compte vient d’être réinitialisé avec le lien envoyé à votre adresse vérifiée. {revoked_sessions} session(s) ont été fermées et les appareils de confiance oubliés. La double authentification et vos passkeys restent actives.\n\nSi vous n’êtes pas à l’origine de cette réinitialisation, changez votre mot de passe et vérifiez votre adresse e-mail dans **Mon compte**."
            ),
            Self::EmailChanged => "**Adresse e-mail vérifiée**\n\nUne nouvelle adresse e-mail vient d’être vérifiée sur votre compte : elle sert désormais à réinitialiser votre mot de passe.\n\nSi ce n’était pas vous, changez votre mot de passe et retirez cette adresse dans **Mon compte**.".into(),
            Self::EmailRemoved => "**Adresse e-mail retirée**\n\nL’adresse e-mail de votre compte vient d’être retirée : la réinitialisation du mot de passe par e-mail n’est plus possible.".into(),
            Self::PasskeyAdded { label } => format!(
                "**Passkey ajoutée**\n\nLa passkey « {} » peut désormais ouvrir une session sur votre compte sans mot de passe.\n\nSi ce n’était pas vous, supprimez-la dans **Mon compte** et changez votre mot de passe.",
                inline(Some(label))
            ),
            Self::PasskeyRemoved { label } => format!(
                "**Passkey supprimée**\n\nLa passkey « {} » ne peut plus ouvrir de session sur votre compte.",
                inline(Some(label))
            ),
            Self::PasskeyCloned { label } => format!(
                "**Passkey refusée : copie possible**\n\nLe compteur de signatures de la passkey « {} » est revenu en arrière, signe qu’elle a pu être copiée. La connexion a été refusée.\n\nSupprimez cette passkey dans **Mon compte**, puis ajoutez-en une nouvelle.",
                inline(Some(label))
            ),
            Self::QrLoginApproved { address, agent } => format!(
                "**Connexion par QR Code approuvée**\n\nVous venez d’approuver la connexion d’un autre appareil par QR Code.\n\n- Adresse : `{}`\n- Appareil : `{}`\n\nSi ce n’était pas vous, fermez cette session dans **Appareils et sessions** et changez votre mot de passe.",
                inline(address.as_deref()),
                inline(agent.as_deref())
            ),
            Self::FamilyRequested { name } => format!(
                "**Demande de lien familial**\n\n« {} » a utilisé votre code et demande à relier son compte au vôtre. Rien n’est partagé tant que vous n’avez pas accepté.\n\nOuvrez **Paramètres**, **Espace Famille** pour lire ce qui serait partagé, puis accepter ou refuser.",
                inline(Some(name))
            ),
            Self::FamilyLinked { name } => format!(
                "**Lien familial actif**\n\nVotre compte est maintenant relié à celui de « {} ». Vous voyez tous les deux exactement la même chose dans **Paramètres**, **Espace Famille**, et chacun peut rompre le lien à tout moment.",
                inline(Some(name))
            ),
            Self::FamilyEnded { name, linked } => {
                if *linked {
                    format!(
                        "**Lien familial rompu**\n\nLe lien entre votre compte et celui de « {} » n’existe plus : plus rien n’est partagé et l’historique partagé a été effacé.",
                        inline(Some(name))
                    )
                } else {
                    format!(
                        "**Demande de lien familial annulée**\n\nLa demande entre votre compte et celui de « {} » n’existe plus. Rien n’a été partagé.",
                        inline(Some(name))
                    )
                }
            }
            Self::ApplicationAccepted { guild } => format!(
                "**Candidature acceptée**\n\nL’équipe de « {} » a accepté votre candidature : le serveur est maintenant dans votre liste. Si l’équipe a prévu un règlement, vous le lirez en entrant.",
                inline(Some(guild))
            ),
            Self::ApplicationRefused { guild } => format!(
                "**Candidature refusée**\n\nL’équipe de « {} » n’a pas retenu votre candidature. Si elle a laissé un motif, vous le trouverez dans **Découvrir**, **Mes candidatures**.",
                inline(Some(guild))
            ),
            Self::FamilyLock { name, locked } => {
                if *locked {
                    format!(
                        "**Protection verrouillée**\n\n« {} » a verrouillé la protection de votre compte : elle reste active tant que le lien familial existe. Vous pouvez rompre ce lien à tout moment.",
                        inline(Some(name))
                    )
                } else {
                    format!(
                        "**Protection déverrouillée**\n\n« {} » a retiré le verrou : vous pouvez de nouveau désactiver la protection de votre compte.",
                        inline(Some(name))
                    )
                }
            }
        }
    }
}

pub fn notify(state: &AppState, user_id: UserId, notice: Notice) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Some(setting) = crate::api::family::setting_of(&notice) {
            crate::api::family::witness(&state, user_id, Moment::Setting(setting)).await;
        }
        if let Err(error) = deliver_now(&state, user_id, notice).await {
            warn!(%error, %user_id, "official notice not delivered");
        }
    });
}

pub async fn deliver_now(state: &AppState, user_id: UserId, notice: Notice) -> AppResult<bool> {
    let pool = &state.db.pool;
    let Some(system_id) = account_id(state).await? else {
        return Ok(false);
    };
    if user_id == system_id {
        return Ok(false);
    }
    let throttled = matches!(notice, Notice::NewLogin { .. })
        && !state.rate_limiter.allow(
            &format!("system-login-notice:{user_id}"),
            LOGIN_NOTICE_LIMIT,
            NOTICE_WINDOW,
        );
    if throttled {
        return Ok(false);
    }
    let kind = notice.kind();
    if !kind.always_delivered() && !repo::wants_announcements(pool, user_id).await? {
        return Ok(false);
    }
    let Some(user) = repo::reachable(pool, user_id).await? else {
        return Ok(false);
    };
    let Some(system) = repo::account(pool).await? else {
        return Ok(false);
    };
    let content = notice.content();
    let card = notice.card();
    let slot = Slot {
        user_id,
        new_dm_id: state.next_id().await,
        message_id: state.next_id().await,
    };
    let placed = repo::deliver_with_card(
        pool,
        system_id,
        &[slot],
        kind,
        &content,
        card.as_ref(),
        AppState::now_secs() as i64,
    )
    .await?;
    let delivered = !placed.is_empty();
    for placed in placed {
        broadcast_one(state, &system, &user, placed, kind, &content, card.as_ref());
    }
    Ok(delivered)
}

pub(crate) fn broadcast_one(
    state: &AppState,
    system: &User,
    user: &User,
    placed: Placed,
    kind: SystemNoticeKind,
    content: &str,
    card: Option<&SystemCard>,
) {
    let channel = DmChannel {
        id: placed.dm_id,
        is_group: false,
        name: None,
        recipients: vec![system.clone(), user.clone()],
        owner_id: None,
        icon_url: None,
        saved_notes: false,
        is_encrypted: false,
        is_system_dm: true,
        call_encrypted: false,
    };
    let message = DmMessage {
        system_notice_kind: Some(kind),
        system_card: card.cloned().map(Box::new),
        ..DmMessage::plain(placed.message_id, placed.dm_id, system.id, content)
    };
    let payload = GatewayEvent::payload(&DmMessageCreateEvent { channel, message });
    let _ = state
        .events
        .send(GatewayEvent::user(user.id, DM_MESSAGE_CREATE, payload));
}

#[derive(Debug)]
pub enum AnnounceError {
    Invalid(&'static str),
    TooSoon,
    UnknownTarget,
    NoSystemAccount,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for AnnounceError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<AnnounceError> for AppError {
    fn from(error: AnnounceError) -> Self {
        match error {
            AnnounceError::Invalid(message) => AppError::BadRequest(message.into()),
            AnnounceError::TooSoon => AppError::TooManyRequests,
            AnnounceError::UnknownTarget => AppError::NotFound,
            AnnounceError::NoSystemAccount => AppError::Unavailable,
            AnnounceError::Database(error) => AppError::Sqlx(error),
        }
    }
}

impl std::fmt::Display for AnnounceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::TooSoon => {
                formatter.write_str("one instance-wide announcement per minute at most")
            }
            Self::UnknownTarget => formatter.write_str("no reachable account has this id"),
            Self::NoSystemAccount => formatter.write_str("the official rcord account is missing"),
            Self::Database(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for AnnounceError {}

pub struct Delivery {
    pub user: User,
    pub placed: Placed,
}

pub async fn publish<F>(
    pool: &SqlitePool,
    ids: &Mutex<SnowflakeGenerator>,
    author_id: Option<UserId>,
    request: &CreateSystemAnnouncementRequest,
    now: i64,
    mut on_batch: F,
) -> Result<SystemAnnouncement, AnnounceError>
where
    F: FnMut(Vec<Delivery>),
{
    if let Some(issue) = announcement_problem(&request.title, &request.body) {
        return Err(AnnounceError::Invalid(issue.message()));
    }
    let system_id = repo::account_id(pool)
        .await?
        .ok_or(AnnounceError::NoSystemAccount)?;
    if request.target_user_id.is_none() {
        if let Some(last) = repo::last_global_at(pool).await? {
            if now.saturating_sub(last) < GLOBAL_ANNOUNCEMENT_INTERVAL_SECS {
                return Err(AnnounceError::TooSoon);
            }
        }
    }
    let target = match request.target_user_id {
        Some(target_id) => Some(
            repo::reachable(pool, target_id)
                .await?
                .ok_or(AnnounceError::UnknownTarget)?,
        ),
        None => None,
    };
    let id = ids.lock().await.generate();
    let title = request.title.trim();
    let body = request.body.trim();
    repo::insert_announcement(
        pool,
        &NewAnnouncement {
            id,
            author_id,
            severity: request.severity,
            title,
            body,
            target_user_id: request.target_user_id,
            created_at: now,
        },
    )
    .await?;
    let kind = request.severity.notice_kind();
    let forced = kind.always_delivered();
    let content = announcement_content(request.severity, title, body);
    let mut delivered: i64 = 0;
    match target {
        Some(user) => {
            if forced || repo::wants_announcements(pool, user.id).await? {
                delivered += place(
                    pool,
                    ids,
                    system_id,
                    vec![user],
                    kind,
                    &content,
                    &mut on_batch,
                )
                .await?;
            }
        }
        None => {
            let mut after = None;
            loop {
                let page = repo::audience_page(pool, forced, after, ANNOUNCEMENT_BATCH).await?;
                let Some(last) = page.last().map(|user| user.id) else {
                    break;
                };
                let full = page.len() == ANNOUNCEMENT_BATCH;
                delivered +=
                    place(pool, ids, system_id, page, kind, &content, &mut on_batch).await?;
                after = Some(last);
                tokio::task::yield_now().await;
                if !full {
                    break;
                }
            }
        }
    }
    let stored = repo::set_recipient_count(pool, id, delivered)
        .await?
        .ok_or(AnnounceError::Database(sqlx::Error::RowNotFound))?;
    Ok(stored)
}

async fn place<F>(
    pool: &SqlitePool,
    ids: &Mutex<SnowflakeGenerator>,
    system_id: UserId,
    users: Vec<User>,
    kind: SystemNoticeKind,
    content: &str,
    on_batch: &mut F,
) -> Result<i64, AnnounceError>
where
    F: FnMut(Vec<Delivery>),
{
    let slots = {
        let mut generator = ids.lock().await;
        users
            .iter()
            .map(|user| Slot {
                user_id: user.id,
                new_dm_id: generator.generate(),
                message_id: generator.generate(),
            })
            .collect::<Vec<_>>()
    };
    let placed = repo::deliver(pool, system_id, &slots, kind, content).await?;
    let count = placed.len() as i64;
    let batch = users
        .into_iter()
        .zip(placed)
        .map(|(user, placed)| Delivery { user, placed })
        .collect();
    on_batch(batch);
    Ok(count)
}

pub async fn announce(
    state: &AppState,
    author_id: UserId,
    request: &CreateSystemAnnouncementRequest,
) -> AppResult<SystemAnnouncement> {
    let mut batches: Vec<Vec<Delivery>> = Vec::new();
    let now = AppState::now_secs() as i64;
    let announcement = publish(
        &state.db.pool,
        &state.ids,
        Some(author_id),
        request,
        now,
        |batch| batches.push(batch),
    )
    .await?;
    info!(
        announcement_id = %announcement.id,
        %author_id,
        severity = announcement.severity.as_str(),
        target = ?announcement.target_user_id,
        recipients = announcement.recipient_count,
        "official announcement published"
    );
    let Some(system) = repo::account(&state.db.pool).await? else {
        return Ok(announcement);
    };
    let kind = announcement.severity.notice_kind();
    let content = announcement_content(
        announcement.severity,
        &announcement.title,
        &announcement.body,
    );
    let state = state.clone();
    tokio::spawn(async move {
        for (index, batch) in batches.into_iter().enumerate() {
            if index > 0 {
                tokio::time::sleep(state.announcement_pace).await;
            }
            for delivery in batch {
                broadcast_one(
                    &state,
                    &system,
                    &delivery.user,
                    delivery.placed,
                    kind,
                    &content,
                    None,
                );
            }
        }
    });
    Ok(announcement)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_classified_and_never_echo_markup_from_the_request() {
        let login = Notice::NewLogin {
            address: Some("203.0.113.0".into()),
            agent: Some("Mozilla `x` <script>**gras**</script>".into()),
            new_device: true,
            session_id: Some(SessionId::from_u64(9)),
        };
        assert_eq!(login.kind(), SystemNoticeKind::Security);
        assert_eq!(
            login.card(),
            Some(SystemCard::LoginAlert {
                session_id: SessionId::from_u64(9),
                state: LoginAlertState::Pending,
            })
        );
        assert_eq!(Notice::TotpEnabled.card(), None);
        let changelog = Notice::Changelog {
            version: "0.2.0".into(),
            previous: "0.1.0".into(),
            highlights: vec!["Horodatages".into()],
        };
        assert_eq!(changelog.kind(), SystemNoticeKind::Announcement);
        assert!(changelog.content().contains("v0.2.0"));
        let text = login.content();
        assert!(text.contains("`203.0.113.0`"));
        assert!(!text.contains("<script>"));
        assert!(!text.contains("**gras**"));
        assert!(text.contains("Appareils et sessions"));
        assert_eq!(Notice::ExportReady.kind(), SystemNoticeKind::Export);
        assert_eq!(Notice::Suspended.kind(), SystemNoticeKind::Moderation);
        let warned = Notice::Warned {
            reason: "Spam répété\ndans #général".into(),
        };
        assert!(warned.content().contains("> Spam répété\n> dans #général"));
        assert_eq!(inline(None), "inconnu");
        assert_eq!(inline(Some("  \u{7} ")), "inconnu");
        assert!(Notice::QuotaChanged {
            quota_bytes: Some(512 * 1024 * 1024)
        }
        .content()
        .contains("512 Mio"));
        assert!(refuse_reserved("Système").is_err());
        assert!(refuse_reserved("alice").is_ok());
    }
}
