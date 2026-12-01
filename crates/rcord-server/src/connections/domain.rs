use super::dns::DnsError;
use super::ConnectionService;
use crate::storage::unfurl::{is_public_address, literal_address};
use rcord_proto::connections::{
    domain_record_name, domain_well_known_url, record_matches, DomainMethod,
};
use reqwest::dns::{Name, Resolve, Resolving};
use reqwest::header::{ACCEPT, HOST, LOCATION};
use reqwest::{Client, StatusCode, Url};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

pub const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
pub const WELL_KNOWN_MAX_BYTES: usize = 4 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_REDIRECTS: usize = 3;
const HTTPS_PORT: u16 = 443;
const USER_AGENT: &str = "rcord-domain-verification/1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DomainFailure {
    #[error("the verification record was not found")]
    NotFound,
    #[error("the domain does not point to a public address")]
    Refused,
    #[error("the domain could not be reached")]
    Unreachable,
}

struct NoLookup;

impl Resolve for NoLookup {
    fn resolve(&self, _name: Name) -> Resolving {
        Box::pin(async {
            Err(Box::new(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "only addresses checked beforehand are reachable",
            )) as Box<dyn std::error::Error + Send + Sync>)
        })
    }
}

fn dns_failure(error: DnsError) -> DomainFailure {
    match error {
        DnsError::Name => DomainFailure::NotFound,
        DnsError::NoResolver
        | DnsError::Timeout
        | DnsError::Malformed
        | DnsError::Failed(_)
        | DnsError::Transport => DomainFailure::Unreachable,
    }
}

pub async fn by_dns(
    service: &ConnectionService,
    domain: &str,
    token: &str,
) -> Result<(), DomainFailure> {
    let records = service
        .dns
        .txt(&domain_record_name(domain))
        .await
        .map_err(dns_failure)?;
    if records.iter().any(|record| record_matches(record, token)) {
        Ok(())
    } else {
        Err(DomainFailure::NotFound)
    }
}

fn redirect_host_allowed(host: &str) -> bool {
    literal_address(host).is_some() || rcord_proto::connections::validated_domain(host).is_ok()
}

async fn checked_addresses(
    service: &ConnectionService,
    host: &str,
) -> Result<Vec<SocketAddr>, DomainFailure> {
    let addresses = match literal_address(host) {
        Some(address) => vec![address],
        None => service.dns.addresses(host).await.map_err(dns_failure)?,
    };
    if addresses.is_empty() {
        return Err(DomainFailure::Unreachable);
    }
    if addresses.iter().any(|address| !is_public_address(*address)) {
        return Err(DomainFailure::Refused);
    }
    Ok(addresses
        .into_iter()
        .map(|address| SocketAddr::new(address, HTTPS_PORT))
        .collect())
}

fn client(pinned: bool, host: &str, addresses: &[SocketAddr]) -> Result<Client, DomainFailure> {
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .referer(false)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(FETCH_TIMEOUT)
        .pool_max_idle_per_host(0)
        .user_agent(USER_AGENT)
        .dns_resolver(Arc::new(NoLookup));
    if !pinned {
        builder = builder.https_only(true).resolve_to_addrs(host, addresses);
    }
    builder.build().map_err(|_| DomainFailure::Unreachable)
}

async fn read_capped(mut response: reqwest::Response) -> Result<Vec<u8>, DomainFailure> {
    if response
        .content_length()
        .is_some_and(|length| length > WELL_KNOWN_MAX_BYTES as u64)
    {
        return Err(DomainFailure::NotFound);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| DomainFailure::Unreachable)?
    {
        if body.len() + chunk.len() > WELL_KNOWN_MAX_BYTES {
            return Err(DomainFailure::NotFound);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn fetch_well_known(
    service: &ConnectionService,
    domain: &str,
) -> Result<Vec<u8>, DomainFailure> {
    let mut current =
        Url::parse(&domain_well_known_url(domain)).map_err(|_| DomainFailure::NotFound)?;
    for _ in 0..=MAX_REDIRECTS {
        if current.scheme() != "https"
            || !current.username().is_empty()
            || current.password().is_some()
        {
            return Err(DomainFailure::Refused);
        }
        let host = current
            .host_str()
            .filter(|host| !host.is_empty())
            .ok_or(DomainFailure::Refused)?
            .to_string();
        if !redirect_host_allowed(&host) {
            return Err(DomainFailure::Refused);
        }
        let pin = service.web.pin(&host);
        let response = match pin {
            Some(address) => {
                let mut target = Url::parse(&format!("http://{address}/"))
                    .map_err(|_| DomainFailure::Unreachable)?;
                target.set_path(current.path());
                target.set_query(current.query());
                client(true, &host, &[])?
                    .get(target)
                    .header(HOST, host.as_str())
                    .header(ACCEPT, "text/plain")
                    .send()
                    .await
            }
            None => {
                if current.port_or_known_default() != Some(HTTPS_PORT) {
                    return Err(DomainFailure::Refused);
                }
                let addresses = checked_addresses(service, &host).await?;
                let mut target = current.clone();
                target.set_fragment(None);
                client(false, &host, &addresses)?
                    .get(target)
                    .header(ACCEPT, "text/plain")
                    .send()
                    .await
            }
        }
        .map_err(|_| DomainFailure::Unreachable)?;
        if pin.is_none()
            && response
                .remote_addr()
                .is_some_and(|peer| !is_public_address(peer.ip()))
        {
            return Err(DomainFailure::Refused);
        }
        let status = response.status();
        if matches!(
            status,
            StatusCode::MOVED_PERMANENTLY
                | StatusCode::FOUND
                | StatusCode::SEE_OTHER
                | StatusCode::TEMPORARY_REDIRECT
                | StatusCode::PERMANENT_REDIRECT
        ) {
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or(DomainFailure::NotFound)?;
            current = current
                .join(location)
                .map_err(|_| DomainFailure::NotFound)?;
            continue;
        }
        if status.is_client_error() {
            return Err(DomainFailure::NotFound);
        }
        if !status.is_success() {
            return Err(DomainFailure::Unreachable);
        }
        return read_capped(response).await;
    }
    Err(DomainFailure::Refused)
}

pub async fn by_http(
    service: &ConnectionService,
    domain: &str,
    token: &str,
) -> Result<(), DomainFailure> {
    let body = tokio::time::timeout(FETCH_TIMEOUT, fetch_well_known(service, domain))
        .await
        .map_err(|_| DomainFailure::Unreachable)??;
    let text = String::from_utf8_lossy(&body);
    if text.lines().any(|line| record_matches(line, token)) {
        Ok(())
    } else {
        Err(DomainFailure::NotFound)
    }
}

pub async fn verify(
    service: &ConnectionService,
    domain: &str,
    token: &str,
    method: DomainMethod,
) -> Result<DomainMethod, DomainFailure> {
    match method {
        DomainMethod::Dns => by_dns(service, domain, token)
            .await
            .map(|_| DomainMethod::Dns),
        DomainMethod::Http => by_http(service, domain, token)
            .await
            .map(|_| DomainMethod::Http),
        DomainMethod::Any => match by_dns(service, domain, token).await {
            Ok(()) => Ok(DomainMethod::Dns),
            Err(by_record) => match by_http(service, domain, token).await {
                Ok(()) => Ok(DomainMethod::Http),
                Err(DomainFailure::Refused) => Err(DomainFailure::Refused),
                Err(DomainFailure::NotFound) => Err(DomainFailure::NotFound),
                Err(DomainFailure::Unreachable) => Err(by_record),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_only_follow_public_looking_names_or_literal_addresses() {
        assert!(redirect_host_allowed("bob-blog.org"));
        assert!(redirect_host_allowed("203.0.113.9"));
        for refused in [
            "nas",
            "nas.lan",
            "box.home",
            "printer.internal",
            "localhost",
            "router.local",
        ] {
            assert!(!redirect_host_allowed(refused), "{refused}");
        }
    }
}
