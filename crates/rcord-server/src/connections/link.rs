use super::providers::Identity;
use super::{flow_aad, Column, ConnectionService, LEGACY_SEALED_PREFIX};
use crate::state::AppState;
use rcord_db::repos::connections::{self, NewConnection, Saved, SealedRow, Tokens};
use rcord_proto::connections::{ConnectionMetadata, ConnectionProvider};
use rcord_proto::ids::{ConnectionId, UserId};
use serde::{Deserialize, Serialize};

pub const CLAIM_PURPOSE: &str = "claim";
pub const FLOW_DPOP_PURPOSE: &str = "flow-dpop";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linked {
    pub external_id: String,
    pub name: String,
    #[serde(default)]
    pub profile_url: Option<String>,
    #[serde(default)]
    pub metadata: ConnectionMetadata,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub dpop_key: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
}

impl Linked {
    pub fn of(identity: Identity) -> Self {
        Self {
            external_id: identity.external_id,
            name: identity.name,
            profile_url: identity.profile_url,
            metadata: identity.metadata,
            access_token: None,
            refresh_token: None,
            expires_at: None,
            dpop_key: None,
            session: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Persisted {
    Saved(ConnectionId),
    Full,
}

pub fn seal_pending(
    service: &ConnectionService,
    user_id: UserId,
    provider: ConnectionProvider,
    linked: &Linked,
) -> anyhow::Result<String> {
    let text = serde_json::to_string(linked)?;
    service.seal(&flow_aad(user_id, provider, CLAIM_PURPOSE), &text)
}

pub fn open_pending(
    service: &ConnectionService,
    user_id: UserId,
    provider: ConnectionProvider,
    sealed: &str,
) -> Option<Linked> {
    let text = service.open(&flow_aad(user_id, provider, CLAIM_PURPOSE), sealed)?;
    serde_json::from_str(&text).ok()
}

pub async fn persist(
    state: &AppState,
    user_id: UserId,
    provider: ConnectionProvider,
    linked: &Linked,
    now: i64,
) -> anyhow::Result<Persisted> {
    let service = &state.connections;
    let seal = |column: Column, plain: Option<&str>| -> anyhow::Result<Option<String>> {
        plain
            .map(|text| service.seal_token(user_id, provider, column, &linked.external_id, text))
            .transpose()
    };
    let access = seal(Column::Access, linked.access_token.as_deref())?;
    let refresh = seal(Column::Refresh, linked.refresh_token.as_deref())?;
    let dpop = seal(Column::Dpop, linked.dpop_key.as_deref())?;
    let saved = connections::save(
        &state.db.pool,
        NewConnection {
            id: state.next_id().await,
            user_id,
            provider,
            external_id: &linked.external_id,
            name: &linked.name,
            profile_url: linked.profile_url.as_deref(),
            metadata: &linked.metadata,
            tokens: Tokens {
                access_token: access.as_deref(),
                refresh_token: refresh.as_deref(),
                expires_at: linked.expires_at,
                dpop_key: dpop.as_deref(),
            },
            session: linked.session.as_deref(),
            now,
        },
    )
    .await?;
    Ok(match saved {
        Saved::Created(id) | Saved::Updated(id) => Persisted::Saved(id),
        Saved::Full => Persisted::Full,
    })
}

fn resealed(
    service: &ConnectionService,
    row: &SealedRow,
    column: Column,
    stored: Option<&str>,
) -> Result<Option<String>, ()> {
    let Some(stored) = stored else {
        return Ok(None);
    };
    if !stored.starts_with(LEGACY_SEALED_PREFIX) {
        return Ok(Some(stored.to_string()));
    }
    let plain = service
        .open_token(row.user_id, row.provider, column, &row.external_id, stored)
        .ok_or(())?;
    service
        .seal_token(row.user_id, row.provider, column, &row.external_id, &plain)
        .map(Some)
        .map_err(|_| ())
}

pub async fn reseal_legacy(state: &AppState) -> anyhow::Result<(usize, usize)> {
    let service = &state.connections;
    if !service.seals() {
        return Ok((0, 0));
    }
    let rows = connections::sealed_rows(&state.db.pool, LEGACY_SEALED_PREFIX).await?;
    let mut upgraded = 0;
    let mut unreadable = 0;
    for row in &rows {
        let access = resealed(service, row, Column::Access, row.access_token.as_deref());
        let refresh = resealed(service, row, Column::Refresh, row.refresh_token.as_deref());
        let dpop = resealed(service, row, Column::Dpop, row.dpop_key.as_deref());
        match (access, refresh, dpop) {
            (Ok(access), Ok(refresh), Ok(dpop)) => {
                if connections::reseal(
                    &state.db.pool,
                    row,
                    access.as_deref(),
                    refresh.as_deref(),
                    dpop.as_deref(),
                )
                .await?
                {
                    upgraded += 1;
                }
            }
            _ => unreadable += 1,
        }
    }
    Ok((upgraded, unreadable))
}
