use crate::app::escape_attribute;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, SET_COOKIE,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rcord_proto::e2ee::encode_base64url;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const STYLE: &str = ":root{color-scheme:dark light}body{margin:0;min-height:100vh;display:grid;place-items:center;font:16px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif;background:#1e1f22;color:#f2f3f5}main{max-width:28rem;margin:1rem;padding:2rem;border-radius:16px;background:#2b2d31;box-shadow:0 8px 24px rgb(0 0 0/35%)}h1{margin:0 0 .75rem;font-size:1.25rem}p{margin:.5rem 0;color:#dbdee1}.ok h1{color:#57f287}.ko h1{color:#ff8a8f}code{display:block;margin:1rem 0;padding:.75rem;border-radius:8px;background:#1e1f22;font:600 1.25rem/1.4 ui-monospace,Consolas,monospace;letter-spacing:.05em;text-align:center;user-select:all;overflow-wrap:anywhere}@media (prefers-color-scheme:light){body{background:#f2f3f5;color:#060607}main{background:#fff;box-shadow:0 8px 24px rgb(0 0 0/12%)}p{color:#313338}code{background:#f2f3f5}.ok h1{color:#1a7f3c}.ko h1{color:#c0262d}}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Linked,
    Claim,
    Invalid,
    Expired,
    OtherBrowser,
    Cancelled,
    ProviderFailed,
    Unavailable,
    Full,
    TooManyRequests,
    AccountGone,
    NoAccount,
}

impl Outcome {
    pub fn status(self) -> StatusCode {
        match self {
            Self::Linked | Self::Claim => StatusCode::OK,
            Self::Invalid | Self::Expired | Self::Cancelled | Self::Full | Self::NoAccount => {
                StatusCode::BAD_REQUEST
            }
            Self::OtherBrowser | Self::AccountGone => StatusCode::FORBIDDEN,
            Self::ProviderFailed => StatusCode::BAD_GATEWAY,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Linked => "linked",
            Self::Claim => "claim",
            Self::Invalid => "invalid",
            Self::Expired => "expired",
            Self::OtherBrowser => "other_browser",
            Self::Cancelled => "cancelled",
            Self::ProviderFailed => "provider_failed",
            Self::Unavailable => "unavailable",
            Self::Full => "full",
            Self::TooManyRequests => "too_many_requests",
            Self::AccountGone => "account_gone",
            Self::NoAccount => "no_account",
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
        Outcome::Claim => {
            let body = match detail {
                Some((external, account)) => format!(
                    "Le compte {service} « {external} » sera relié au compte rcord « {account} » quand vous saisirez ce code dans rcord, dans la fenêtre de connexion restée ouverte."
                ),
                None => format!("Saisissez ce code dans rcord pour terminer la connexion {service}."),
            };
            (format!("Dernière étape pour {service}"), body)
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
        Outcome::NoAccount => (
            format!("Aucun profil {service} à relier"),
            format!("Ce compte {service} n'a pas encore de chaîne ni de profil public. Créez-le chez {service}, puis relancez la connexion depuis rcord."),
        ),
    }
}

pub fn render(outcome: Outcome, service: &str, detail: Option<(&str, &str)>) -> String {
    let (title, body) = message(outcome, service, detail);
    page_of(
        outcome,
        &title,
        &body,
        "<p>Vous pouvez fermer cet onglet et revenir dans rcord.</p>",
    )
}

fn page_of(outcome: Outcome, title: &str, body: &str, tail: &str) -> String {
    let class = if matches!(outcome, Outcome::Linked | Outcome::Claim) {
        "ok"
    } else {
        "ko"
    };
    format!(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><title>{} · rcord</title><style>{STYLE}</style></head><body><main class=\"{class}\" data-outcome=\"{}\"><h1>{}</h1><p>{}</p>{tail}</main></body></html>",
        escape_attribute(title),
        outcome.code(),
        escape_attribute(title),
        escape_attribute(body)
    )
}

pub fn render_claim(service: &str, external: &str, account: &str, code: &str) -> String {
    let (title, body) = message(Outcome::Claim, service, Some((external, account)));
    let tail = format!(
        "<code data-claim-code>{}</code><p>Ce code expire dans 10 minutes et ne sert qu'une fois. Si vous n'avez pas lancé cette connexion vous-même depuis rcord, fermez cette page et ne communiquez ce code à personne.</p>",
        escape_attribute(code)
    );
    page_of(Outcome::Claim, &title, &body, &tail)
}

pub fn respond_claim(
    service: &str,
    external: &str,
    account: &str,
    code: &str,
    cookie: Option<String>,
) -> Response {
    finish(
        Outcome::Claim,
        render_claim(service, external, account, code),
        cookie,
    )
}

pub fn respond(
    outcome: Outcome,
    service: &str,
    detail: Option<(&str, &str)>,
    cookie: Option<String>,
) -> Response {
    finish(outcome, render(outcome, service, detail), cookie)
}

fn finish(outcome: Outcome, page: String, cookie: Option<String>) -> Response {
    let mut response = (outcome.status(), page).into_response();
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
        let claim = render_claim("Reddit", "u/<b>", "alice", "ABCD-EFGH-JKMN-PQRS-TUVW-XYZ2");
        assert!(claim.contains("data-outcome=\"claim\""));
        assert!(claim.contains("<code data-claim-code>ABCD-EFGH-JKMN-PQRS-TUVW-XYZ2</code>"));
        assert!(claim.contains("u/&lt;b&gt;"));
        assert!(claim.contains("compte rcord « alice »"));
        assert!(!claim.contains("<script"));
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
            Outcome::NoAccount,
        ] {
            assert!(outcome.status().as_u16() >= 400, "{outcome:?}");
            assert!(render(outcome, "Steam", None).contains("fermer cet onglet"));
        }
    }
}
