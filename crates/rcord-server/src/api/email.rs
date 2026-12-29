use super::account::announce_revocation;
use super::auth::{account_login_key, confirm_fresh, hash_blocking, password_rules};
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state;
use crate::gateway::voice_state::rounds::Mark;
use crate::mail::Mail;
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{post, put};
use axum::{Json, Router};
use rcord_db::repos::emails::{self, Confirmation};
use rcord_db::repos::{lockouts, sessions};
use rcord_proto::account::{
    normalize_email, well_formed_token, Accepted, PasswordResetConfirm, PasswordResetRequest,
    RemoveEmailRequest, SetEmailRequest, TokenRequest, EMAIL_DISABLED, EMAIL_DISABLED_CODE,
    EMAIL_VERIFY_TTL_SECS, INVALID_EMAIL, INVALID_EMAIL_CODE, INVALID_LINK, INVALID_LINK_CODE,
    PASSWORD_RESET_TTL_SECS, RESET_PASSWORD_PATH, VERIFY_EMAIL_PATH,
};
use rcord_proto::ids::UserId;
use rcord_proto::ProtoError;
use std::time::Duration;

const EMAIL_CHANGE_LIMIT: u32 = 5;
const EMAIL_CHANGE_WINDOW: Duration = Duration::from_secs(3_600);
const RESEND_LIMIT: u32 = 3;
const RESEND_WINDOW: Duration = Duration::from_secs(600);
const RESET_ADDRESS_LIMIT: u32 = 3;
const RESET_ADDRESS_WINDOW: Duration = Duration::from_secs(3_600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/email", put(set_email).delete(remove_email))
        .route("/users/@me/email/resend", post(resend))
        .route("/auth/email/verify", post(verify))
        .route("/auth/password-reset/request", post(request_reset))
        .route("/auth/password-reset/confirm", post(confirm_reset))
}

fn accepted() -> (StatusCode, Json<Accepted>) {
    (StatusCode::ACCEPTED, Json(Accepted { accepted: true }))
}

fn email_disabled() -> AppError {
    AppError::Proto(ProtoError::new(EMAIL_DISABLED_CODE, EMAIL_DISABLED))
}

fn invalid_email() -> AppError {
    AppError::Proto(ProtoError::new(INVALID_EMAIL_CODE, INVALID_EMAIL))
}

fn invalid_link() -> AppError {
    AppError::Proto(ProtoError::new(INVALID_LINK_CODE, INVALID_LINK))
}

fn digest(token: &str) -> String {
    sessions::token_hash(token)
}

fn require_mail(state: &AppState) -> AppResult<()> {
    if state.mail.enabled() {
        Ok(())
    } else {
        Err(email_disabled())
    }
}

fn verification_mail(state: &AppState, to: &str, token: &str) -> Option<Mail> {
    let link = state.mail.link(VERIFY_EMAIL_PATH, token)?;
    Some(Mail {
        to: to.to_string(),
        subject: "Vérifiez votre adresse e-mail rcord".into(),
        body: format!(
            "Bonjour,\n\nPour confirmer cette adresse sur votre compte rcord, ouvrez le lien ci-dessous puis cliquez sur « Vérifier l’adresse » :\n\n{link}\n\nCe lien est valable 30 minutes et ne sert qu’une fois. Si vous n’êtes pas à l’origine de cette demande, ignorez ce message : rien ne changera sur votre compte.\n"
        ),
    })
}

async fn send_verification(state: &AppState, user_id: UserId, email: &str) -> AppResult<()> {
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let token = generate_token();
    let stored = emails::request_change(
        pool,
        user_id,
        email,
        &digest(&token),
        now,
        now.saturating_add(EMAIL_VERIFY_TTL_SECS),
    )
    .await?;
    if !stored {
        return Err(AppError::Forbidden);
    }
    if !emails::taken_by_other(pool, email, user_id).await? {
        if let Some(mail) = verification_mail(state, email, &token) {
            state.mail.send(mail);
        }
    }
    Ok(())
}

pub async fn set_email(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SetEmailRequest>,
) -> AppResult<(StatusCode, Json<Accepted>)> {
    require_mail(&state)?;
    let email = normalize_email(&body.email).ok_or_else(invalid_email)?;
    state.throttle(
        &format!("email-change:{}", user.id),
        EMAIL_CHANGE_LIMIT,
        EMAIL_CHANGE_WINDOW,
    )?;
    confirm_fresh(&state, &user, &body.password).await?;
    let current = emails::state(&state.db.pool, user.id).await?;
    if current.email.as_deref() == Some(email.as_str()) && current.verified_at.is_some() {
        return Err(AppError::BadRequest(
            "this address is already verified on your account".into(),
        ));
    }
    send_verification(&state, user.id, &email).await?;
    Ok(accepted())
}

pub async fn resend(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<(StatusCode, Json<Accepted>)> {
    require_mail(&state)?;
    state.throttle(
        &format!("email-resend:{}", user.id),
        RESEND_LIMIT,
        RESEND_WINDOW,
    )?;
    let current = emails::state(&state.db.pool, user.id).await?;
    let pending = current
        .pending
        .ok_or_else(|| AppError::BadRequest("no address is waiting for verification".into()))?;
    send_verification(&state, user.id, &pending).await?;
    Ok(accepted())
}

pub async fn remove_email(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<RemoveEmailRequest>,
) -> AppResult<StatusCode> {
    state.throttle(
        &format!("email-change:{}", user.id),
        EMAIL_CHANGE_LIMIT,
        EMAIL_CHANGE_WINDOW,
    )?;
    confirm_fresh(&state, &user, &body.password).await?;
    let current = emails::state(&state.db.pool, user.id).await?;
    if current.email.is_none() && current.pending.is_none() {
        return Ok(StatusCode::NO_CONTENT);
    }
    emails::remove(&state.db.pool, user.id).await?;
    if current.email.is_some() {
        crate::system::notify(&state, user.id, crate::system::Notice::EmailRemoved);
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn verify(
    State(state): State<AppState>,
    Json(body): Json<TokenRequest>,
) -> AppResult<Json<Accepted>> {
    let token = body.token.trim().to_ascii_lowercase();
    if !well_formed_token(&token) {
        return Err(invalid_link());
    }
    let now = AppState::now_secs() as i64;
    match emails::confirm(&state.db.pool, &digest(&token), now).await? {
        Confirmation::Confirmed {
            user_id, previous, ..
        } => {
            crate::system::notify(&state, user_id, crate::system::Notice::EmailChanged);
            if let Some(previous) = previous {
                state.mail.send(Mail {
                    to: previous,
                    subject: "Votre adresse e-mail rcord a été remplacée".into(),
                    body: "Bonjour,\n\nUne nouvelle adresse e-mail vient d’être vérifiée sur votre compte rcord : cette adresse-ci ne sert plus à réinitialiser votre mot de passe.\n\nSi vous n’êtes pas à l’origine de ce changement, connectez-vous, changez votre mot de passe et vérifiez votre adresse dans Paramètres → Mon compte.\n".into(),
                });
            }
            Ok(Json(Accepted { accepted: true }))
        }
        Confirmation::Taken | Confirmation::Invalid => Err(invalid_link()),
    }
}

pub async fn request_reset(
    State(state): State<AppState>,
    Json(body): Json<PasswordResetRequest>,
) -> AppResult<(StatusCode, Json<Accepted>)> {
    require_mail(&state)?;
    let email = normalize_email(&body.email).ok_or_else(invalid_email)?;
    state.throttle(
        &format!("reset-address:{}", digest(&email)),
        RESET_ADDRESS_LIMIT,
        RESET_ADDRESS_WINDOW,
    )?;
    let worker = state.clone();
    tokio::spawn(async move {
        if let Err(error) = issue_reset(&worker, &email).await {
            tracing::warn!(%error, "a password reset could not be prepared");
        }
    });
    Ok(accepted())
}

async fn issue_reset(state: &AppState, email: &str) -> AppResult<()> {
    let pool = &state.db.pool;
    let Some(user_id) = emails::reset_owner(pool, email).await? else {
        return Ok(());
    };
    let now = AppState::now_secs() as i64;
    let token = generate_token();
    emails::issue_reset(
        pool,
        user_id,
        email,
        &digest(&token),
        now,
        now.saturating_add(PASSWORD_RESET_TTL_SECS),
    )
    .await?;
    let Some(link) = state.mail.link(RESET_PASSWORD_PATH, &token) else {
        return Ok(());
    };
    state.mail.send(Mail {
        to: email.to_string(),
        subject: "Réinitialisation de votre mot de passe rcord".into(),
        body: format!(
            "Bonjour,\n\nUne réinitialisation du mot de passe de votre compte rcord a été demandée. Pour choisir un nouveau mot de passe, ouvrez le lien ci-dessous :\n\n{link}\n\nCe lien est valable 20 minutes et ne sert qu’une fois. La réinitialisation fermera toutes vos sessions ; la double authentification et vos passkeys resteront actives.\n\nSi vous n’êtes pas à l’origine de cette demande, ignorez ce message : votre mot de passe actuel reste valable.\n"
        ),
    });
    Ok(())
}

pub(super) fn sever(state: &AppState, user_id: UserId) {
    state.events.close_links();
    voice_state::leave(state, user_id);
    crate::gateway::activities::forget(state, user_id);
    state.activity_apps.forget_user(user_id);
    announce_revocation(state, user_id, Cut::Everything);
}

pub async fn confirm_reset(
    State(state): State<AppState>,
    Json(body): Json<PasswordResetConfirm>,
) -> AppResult<Json<Accepted>> {
    let token = body.token.trim().to_ascii_lowercase();
    if !well_formed_token(&token) {
        return Err(invalid_link());
    }
    let pool = &state.db.pool;
    let hash = digest(&token);
    let now = AppState::now_secs() as i64;
    let (target, username) = emails::reset_target(pool, &hash, now)
        .await?
        .ok_or_else(invalid_link)?;
    password_rules(&body.new_password, &username)?;
    let password_hash = hash_blocking(body.new_password).await?;
    let now = AppState::now_secs() as i64;
    let reset = Change::of(&state, Mark::Person(target))
        .write(emails::reset_password(pool, &hash, &password_hash, now))
        .await?
        .ok_or_else(invalid_link)?;
    sever(&state, reset.user_id);
    lockouts::clear(pool, &account_login_key(reset.user_id)).await?;
    crate::system::notify(
        &state,
        reset.user_id,
        crate::system::Notice::PasswordResetByEmail {
            revoked_sessions: reset.revoked_sessions,
        },
    );
    state.mail.send(Mail {
        to: reset.email,
        subject: "Votre mot de passe rcord a été réinitialisé".into(),
        body: "Bonjour,\n\nLe mot de passe de votre compte rcord vient d’être réinitialisé et toutes vos sessions ont été fermées.\n\nSi vous n’êtes pas à l’origine de cette réinitialisation, demandez un nouveau lien depuis l’écran de connexion puis vérifiez vos appareils et votre adresse e-mail.\n".into(),
    });
    Ok(Json(Accepted { accepted: true }))
}
