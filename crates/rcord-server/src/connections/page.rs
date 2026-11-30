use crate::app::escape_attribute;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, SET_COOKIE,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rcord_proto::e2ee::encode_base64url;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const STYLE: &str = ":root{color-scheme:dark light}body{margin:0;min-height:100vh;display:grid;place-items:center;font:16px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif;background:#1e1f22;color:#f2f3f5}main{max-width:28rem;margin:1rem;padding:2rem;border-radius:16px;background:#2b2d31;box-shadow:0 8px 24px rgb(0 0 0/35%)}h1{margin:0 0 .75rem;font-size:1.25rem}p{margin:.5rem 0;color:#dbdee1}.ok h1{color:#57f287}.ko h1{color:#ff8a8f}@media (prefers-color-scheme:light){body{background:#f2f3f5;color:#060607}main{background:#fff;box-shadow:0 8px 24px rgb(0 0 0/12%)}p{color:#313338}.ok h1{color:#1a7f3c}.ko h1{color:#c0262d}}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Linked,
    Invalid,
    Expired,
    OtherBrowser,
    Cancelled,
    ProviderFailed,
    Unavailable,
    Full,
    TooManyRequests,
    AccountGone,
}

impl Outcome {
    pub fn status(self) -> StatusCode {
        match self {
            Self::Linked => StatusCode::OK,
            Self::Invalid | Self::Expired | Self::Cancelled | Self::Full => StatusCode::BAD_REQUEST,
            Self::OtherBrowser | Self::AccountGone => StatusCode::FORBIDDEN,
            Self::ProviderFailed => StatusCode::BAD_GATEWAY,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Linked => "linked",
            Self::Invalid => "invalid",
            Self::Expired => "expired",
            Self::OtherBrowser => "other_browser",
            Self::Cancelled => "cancelled",
            Self::ProviderFailed => "provider_failed",
            Self::Unavailable => "unavailable",
            Self::Full => "full",
            Self::TooManyRequests => "too_many_requests",
            Self::AccountGone => "account_gone",
        }
    }
}

pub fn style_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| {
        let encoded = encode_base64url(&Sha256::digest(STYLE.as_bytes()))
            .replace('-', "+")
            .replace('_', "/");
        let padding = (4 - encoded.len() % 4) % 4;
        format!("sha256-{encoded}{}", "=".repeat(padding))
    })
}

pub fn content_policy() -> String {
    format!(
        "default-src 'none'; style-src '{}'; img-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        style_hash()
    )
}

pub fn message(outcome: Outcome, service: &str, detail: Option<(&str, &str)>) -> (String, String) {
    match outcome {
        Outcome::Linked => {
            let body = match detail {
                Some((external, account)) => format!(
                    "Le compte {service} « {external} » est maintenant relié au compte rcord « {account} »."
                ),
                None => format!("Le compte {service} est maintenant relié à votre compte rcord."),
            };
            (format!("Compte {service} connecté"), body)
        }
        Outcome::Invalid => (
            "Lien de connexion invalide".into(),
            "Ce lien de connexion n'est pas valide. Relancez la connexion depuis rcord.".into(),
        ),
        Outcome::Expired => (
            "Lien de connexion expiré".into(),
            "Ce lien de connexion a expiré ou a déjà servi. Relancez la connexion depuis Paramètres → Connexions.".into(),
        ),
        Outcome::OtherBrowser => (
            "Connexion refusée".into(),
            "Cette connexion a été lancée depuis un autre navigateur ou un autre compte rcord. Relancez-la depuis rcord, dans ce navigateur.".into(),
        ),
        Outcome::Cancelled => (
            "Connexion annulée".into(),
            format!("La connexion à {service} a été annulée. Aucun compte n'a été relié."),
        ),
        Outcome::ProviderFailed => (
            "Vérification impossible".into(),
            format!("{service} n'a pas pu confirmer le compte. Réessayez dans un instant."),
        ),
        Outcome::Unavailable => (
            "Connexion non configurée".into(),
            format!("La connexion {service} n'est pas configurée sur ce serveur rcord."),
        ),
        Outcome::Full => (
            "Limite atteinte".into(),
            "Votre compte rcord a atteint le nombre maximal de connexions. Retirez-en une avant d'en ajouter une autre.".into(),
        ),
        Outcome::TooManyRequests => (
            "Trop de tentatives".into(),
            "Trop de tentatives de connexion depuis cette adresse. Patientez une minute avant de recommencer.".into(),
        ),
        Outcome::AccountGone => (
            "Compte introuvable".into(),
            "Le compte rcord qui a lancé cette connexion n'existe plus.".into(),
        ),
    }
}

pub fn render(outcome: Outcome, service: &str, detail: Option<(&str, &str)>) -> String {
    let (title, body) = message(outcome, service, detail);
    let class = if outcome == Outcome::Linked {
        "ok"
    } else {
        "ko"
    };
    format!(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><title>{} · rcord</title><style>{STYLE}</style></head><body><main class=\"{class}\" data-outcome=\"{}\"><h1>{}</h1><p>{}</p><p>Vous pouvez fermer cet onglet et revenir dans rcord.</p></main></body></html>",
        escape_attribute(&title),
        outcome.code(),
        escape_attribute(&title),
        escape_attribute(&body)
    )
}

pub fn respond(
    outcome: Outcome,
    service: &str,
    detail: Option<(&str, &str)>,
    cookie: Option<String>,
) -> Response {
    let mut response = (outcome.status(), render(outcome, service, detail)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    if let Ok(policy) = HeaderValue::from_str(&content_policy()) {
        headers.insert(CONTENT_SECURITY_POLICY, policy);
    }
    if let Some(cookie) = cookie.and_then(|value| HeaderValue::from_str(&value).ok()) {
        headers.append(SET_COOKIE, cookie);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_escape_names_and_carry_no_script() {
        let page = render(
            Outcome::Linked,
            "GitHub",
            Some(("<script>alert(1)</script>", "alice\"x")),
        );
        assert!(!page.contains("<script"));
        assert!(page.contains("&lt;script&gt;"));
        assert!(page.contains("alice&quot;x"));
        assert!(page.contains("data-outcome=\"linked\""));
        let policy = content_policy();
        assert!(policy.contains("default-src 'none'"));
        assert!(!policy.contains("script-src"));
        assert!(!policy.contains("unsafe"));
        let hash = style_hash();
        assert!(hash.starts_with("sha256-") && hash.ends_with('='));
        assert_eq!(hash.len(), 7 + 44);
        for outcome in [
            Outcome::Invalid,
            Outcome::Expired,
            Outcome::OtherBrowser,
            Outcome::Cancelled,
            Outcome::ProviderFailed,
            Outcome::Unavailable,
            Outcome::Full,
            Outcome::TooManyRequests,
            Outcome::AccountGone,
        ] {
            assert!(outcome.status().as_u16() >= 400, "{outcome:?}");
            assert!(render(outcome, "Steam", None).contains("fermer cet onglet"));
        }
    }
}
