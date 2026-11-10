//! Voice signaling exchanged over the gateway, then WebRTC toward the SFU.

use crate::ids::{ChannelId, GuildId, UserId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceServerUpdate {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    /// UDP endpoint of rcord-voice (ICE-lite, single port).
    pub endpoint: String,
    /// One-time token validated by the SFU.
    pub token: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceJoinRequest {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceTokenClaims {
    pub user_id: UserId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub exp: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SdpOffer {
    pub sdp: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IceCandidate {
    pub candidate: String,
    pub sdp_mid: Option<String>,
    pub sdp_mline_index: Option<u32>,
}
