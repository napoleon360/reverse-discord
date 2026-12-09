use lettre::message::header::ContentType;
use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

pub const HOST_VAR: &str = "RCORD_SMTP_HOST";
pub const PORT_VAR: &str = "RCORD_SMTP_PORT";
pub const USER_VAR: &str = "RCORD_SMTP_USER";
pub const PASS_VAR: &str = "RCORD_SMTP_PASS";
pub const FROM_VAR: &str = "RCORD_SMTP_FROM";
pub const TLS_VAR: &str = "RCORD_SMTP_TLS";
pub const STARTTLS_PORT: u16 = 587;
pub const SMTPS_PORT: u16 = 465;
pub const SMTP_TIMEOUT: Duration = Duration::from_secs(15);
pub const DELIVERY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

pub type Delivery<'a> = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send + 'a>>;

pub trait MailTransport: Send + Sync {
    fn deliver(&self, mail: Mail) -> Delivery<'_>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TlsMode {
    StartTls,
    Implicit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmtpSettings {
    pub host: String,
    pub port: u16,
    pub credentials: Option<(String, String)>,
    pub from: String,
    pub tls: TlsMode,
}

impl SmtpSettings {
    pub fn parse(
        host: &str,
        port: &str,
        user: &str,
        pass: &str,
        from: &str,
        tls: &str,
    ) -> anyhow::Result<Option<Self>> {
        let host = host.trim();
        if host.is_empty() {
            return Ok(None);
        }
        anyhow::ensure!(
            host.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
            "{HOST_VAR} must be a host name such as smtp.example.org"
        );
        let tls = match tls.trim().to_ascii_lowercase().as_str() {
            "" | "starttls" => TlsMode::StartTls,
            "tls" | "smtps" | "implicit" => TlsMode::Implicit,
            other => anyhow::bail!(
                "{TLS_VAR}={other} is not supported: use starttls (port 587) or tls (port 465)"
            ),
        };
        let port = match port.trim() {
            "" => match tls {
                TlsMode::StartTls => STARTTLS_PORT,
                TlsMode::Implicit => SMTPS_PORT,
            },
            raw => raw
                .parse::<u16>()
                .map_err(|_| anyhow::anyhow!("{PORT_VAR} must be a port number"))?,
        };
        anyhow::ensure!(
            port != 25,
            "{PORT_VAR}=25 is refused: send through an authenticated relay on 587 (STARTTLS) or 465 (TLS)"
        );
        anyhow::ensure!(port != 0, "{PORT_VAR} must be a port number");
        let credentials = match (user.trim(), pass) {
            ("", "") => None,
            ("", _) | (_, "") => {
                anyhow::bail!("{USER_VAR} and {PASS_VAR} must be set together")
            }
            (user, pass) => Some((user.to_string(), pass.to_string())),
        };
        let from = from.trim();
        anyhow::ensure!(
            from.parse::<Mailbox>().is_ok(),
            "{FROM_VAR} must be a sender address such as \"rcord <rcord@example.org>\""
        );
        Ok(Some(Self {
            host: host.to_string(),
            port,
            credentials,
            from: from.to_string(),
            tls,
        }))
    }
}

pub struct SmtpTransport {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpTransport {
    pub fn new(settings: &SmtpSettings, hello: &str) -> anyhow::Result<Self> {
        let parameters = TlsParameters::new(settings.host.clone())?;
        let tls = match settings.tls {
            TlsMode::StartTls => Tls::Required(parameters),
            TlsMode::Implicit => Tls::Wrapper(parameters),
        };
        let mut builder =
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(settings.host.clone())
                .port(settings.port)
                .tls(tls)
                .timeout(Some(SMTP_TIMEOUT))
                .hello_name(ClientId::Domain(hello.to_string()));
        if let Some((user, pass)) = &settings.credentials {
            builder = builder.credentials(Credentials::new(user.clone(), pass.clone()));
        }
        Ok(Self {
            transport: builder.build(),
            from: settings.from.parse()?,
        })
    }
}

fn category(error: &lettre::transport::smtp::Error) -> &'static str {
    if error.is_timeout() {
        "timeout"
    } else if error.is_tls() {
        "tls"
    } else if error.is_permanent() {
        "rejected"
    } else if error.is_transient() {
        "deferred"
    } else if error.is_client() {
        "client"
    } else {
        "connection"
    }
}

impl MailTransport for SmtpTransport {
    fn deliver(&self, mail: Mail) -> Delivery<'_> {
        Box::pin(async move {
            let to: Mailbox = mail
                .to
                .parse()
                .map_err(|_| anyhow::anyhow!("invalid recipient"))?;
            let message = Message::builder()
                .from(self.from.clone())
                .to(to)
                .subject(mail.subject)
                .header(ContentType::TEXT_PLAIN)
                .body(mail.body)
                .map_err(|_| anyhow::anyhow!("message could not be built"))?;
            self.transport
                .send(message)
                .await
                .map(|_| ())
                .map_err(|error| anyhow::anyhow!("smtp delivery failed: {}", category(&error)))
        })
    }
}

pub struct MailService {
    transport: Option<Arc<dyn MailTransport>>,
    public_url: Option<String>,
}

impl Default for MailService {
    fn default() -> Self {
        Self::disabled()
    }
}

impl MailService {
    pub fn disabled() -> Self {
        Self {
            transport: None,
            public_url: None,
        }
    }

    pub fn new(transport: Arc<dyn MailTransport>, public_url: &str) -> Self {
        Self {
            transport: Some(transport),
            public_url: Some(public_url.trim_end_matches('/').to_string()),
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let read = |name: &str| std::env::var(name).unwrap_or_default();
        let Some(settings) = SmtpSettings::parse(
            &read(HOST_VAR),
            &read(PORT_VAR),
            &read(USER_VAR),
            &read(PASS_VAR),
            &read(FROM_VAR),
            &read(TLS_VAR),
        )?
        else {
            return Ok(Self::disabled());
        };
        let public_url =
            crate::connections::parse_public_url(&read(crate::connections::PUBLIC_URL_VAR))?
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "{HOST_VAR} needs {}: links in e-mails are built from it only",
                        crate::connections::PUBLIC_URL_VAR
                    )
                })?;
        let hello = reqwest::Url::parse(&public_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "rcord.invalid".into());
        let transport = SmtpTransport::new(&settings, &hello)?;
        info!(
            port = settings.port,
            tls = ?settings.tls,
            authenticated = settings.credentials.is_some(),
            "outgoing e-mail enabled"
        );
        Ok(Self::new(Arc::new(transport), &public_url))
    }

    pub fn enabled(&self) -> bool {
        self.transport.is_some() && self.public_url.is_some()
    }

    pub fn link(&self, path: &str, token: &str) -> Option<String> {
        let base = self.public_url.as_deref()?;
        Some(format!("{base}{path}#token={token}"))
    }

    pub fn send(&self, mail: Mail) {
        let Some(transport) = self.transport.clone() else {
            return;
        };
        tokio::spawn(async move {
            match tokio::time::timeout(DELIVERY_TIMEOUT, transport.deliver(mail)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => warn!(%error, "an e-mail could not be delivered"),
                Err(_) => warn!("an e-mail delivery timed out"),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(
        host: &str,
        port: &str,
        user: &str,
        pass: &str,
        from: &str,
        tls: &str,
    ) -> anyhow::Result<Option<SmtpSettings>> {
        SmtpSettings::parse(host, port, user, pass, from, tls)
    }

    #[test]
    fn smtp_stays_off_without_a_host_and_defaults_to_starttls_on_587() {
        assert_eq!(parse("", "", "", "", "", "").expect("off"), None);
        let settings = parse(
            "smtp.exemple.fr",
            "",
            "rcord",
            "secret",
            "rcord <rcord@exemple.fr>",
            "",
        )
        .expect("parsed")
        .expect("on");
        assert_eq!(settings.port, 587);
        assert_eq!(settings.tls, TlsMode::StartTls);
        let implicit = parse("smtp.exemple.fr", "", "", "", "rcord@exemple.fr", "tls")
            .expect("parsed")
            .expect("on");
        assert_eq!(implicit.port, 465);
        assert_eq!(implicit.tls, TlsMode::Implicit);
        assert_eq!(implicit.credentials, None);
    }

    #[test]
    fn port_25_plain_text_and_half_credentials_are_refused() {
        let refused = parse("smtp.exemple.fr", "25", "", "", "rcord@exemple.fr", "")
            .expect_err("port 25")
            .to_string();
        assert!(refused.contains("587"));
        assert!(parse("smtp.exemple.fr", "", "", "", "rcord@exemple.fr", "none").is_err());
        assert!(parse("smtp.exemple.fr", "", "rcord", "", "rcord@exemple.fr", "").is_err());
        assert!(parse("smtp.exemple.fr", "", "", "", "pas une adresse", "").is_err());
        assert!(parse("smtp exemple", "", "", "", "rcord@exemple.fr", "").is_err());
        assert!(parse("smtp.exemple.fr", "abc", "", "", "rcord@exemple.fr", "").is_err());
    }

    #[tokio::test]
    async fn both_tls_modes_build_a_transport_without_connecting() {
        for tls in ["starttls", "tls"] {
            let settings = parse(
                "smtp.exemple.fr",
                "",
                "rcord",
                "secret",
                "rcord <rcord@exemple.fr>",
                tls,
            )
            .expect("parsed")
            .expect("on");
            assert!(
                SmtpTransport::new(&settings, "rcord.exemple.fr").is_ok(),
                "{tls}"
            );
        }
    }

    #[test]
    fn links_come_from_the_public_url_and_carry_the_token_in_the_fragment() {
        struct Silent;
        impl MailTransport for Silent {
            fn deliver(&self, _mail: Mail) -> Delivery<'_> {
                Box::pin(async { Ok(()) })
            }
        }
        let service = MailService::new(Arc::new(Silent), "https://rcord.exemple.fr/");
        assert!(service.enabled());
        assert_eq!(
            service.link("/reset-password", "abc").as_deref(),
            Some("https://rcord.exemple.fr/reset-password#token=abc")
        );
        assert!(!MailService::disabled().enabled());
        assert_eq!(MailService::disabled().link("/verify-email", "abc"), None);
    }
}
