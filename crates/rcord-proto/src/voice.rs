use crate::ids::{ChannelId, GuildId, UserId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const SFU_CONTROL_MAX_BYTES: usize = 256 * 1024;
pub const SFU_SESSIONS_LISTED_MAX: usize = 2_000;
pub const SFU_CONTROL_SKEW_SECS: u64 = 30;
pub const SFU_SDP_MAX_BYTES: usize = 96 * 1024;
pub const SFU_SUBSCRIPTIONS_MAX: usize = 64;
pub const SFU_MID_MAX_BYTES: usize = 32;
pub const SFU_PUBLICATIONS_MAX: usize = 3;
pub const WHISPER_TARGETS_MAX: usize = 10;
pub const FRAME_MARKER: [u8; 2] = [0xe2, 0xee];
pub const FRAME_TRAILER_MIN_BYTES: usize = 19;
const SFU_REQUEST_CONTEXT: &[u8] = b"rcord.voice.control.request.v1";
const SFU_REPLY_CONTEXT: &[u8] = b"rcord.voice.control.reply.v1";
const SFU_FEED_CONTEXT: &[u8] = b"rcord.voice.feed.open.v1";

const TOKEN_VERSION: u8 = 1;
const TOKEN_CONTEXT: &[u8] = b"rcord.voice.token.v1";
const TOKEN_USER_ID: Range<usize> = 1..9;
const TOKEN_GUILD_ID: Range<usize> = 9..17;
const TOKEN_CHANNEL_ID: Range<usize> = 17..25;
const TOKEN_EXP: Range<usize> = 25..33;
const TOKEN_SSRC: Range<usize> = 33..37;
const TOKEN_BODY_LEN: usize = TOKEN_SSRC.end;
const TOKEN_RAW_LEN: usize = TOKEN_BODY_LEN + SHA256_DIGEST_LEN;
const TOKEN_HEX_LEN: usize = TOKEN_RAW_LEN * 2;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

pub const TRANSPORT_CC_EXTENSION_ID: u8 = 3;

const SHA256_BLOCK_LEN: usize = 64;
const SHA256_DIGEST_LEN: usize = 32;
const SHA256_INITIAL_STATE: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const SHA256_ROUND_CONSTANTS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn is_sealed_frame(frame: &[u8]) -> bool {
    let Some(end) = frame
        .len()
        .checked_sub(FRAME_MARKER.len() + 1)
        .filter(|_| frame.ends_with(&FRAME_MARKER))
    else {
        return false;
    };
    let size = usize::from(frame[end] & 0x7f);
    frame[end] >= 0x80
        && (FRAME_TRAILER_MIN_BYTES..=frame.len()).contains(&size)
        && frame[end + 3 - size + 8..end]
            .iter()
            .all(|byte| *byte >= 0x80)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceMode {
    Sfu,
    #[default]
    P2p,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceServerUpdate {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub mode: VoiceMode,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    pub ssrc: u32,
    #[serde(default)]
    pub participants: Vec<UserId>,
    #[serde(default)]
    pub ice_servers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<TurnCredentials>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnCredentials {
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
    pub ttl_secs: u64,
    pub expires_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoiceTarget {
    Guild {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
    Dm(ChannelId),
}

impl VoiceTarget {
    pub fn guild_id(&self) -> Option<GuildId> {
        match self {
            Self::Guild { guild_id, .. } => Some(*guild_id),
            Self::Dm(_) => None,
        }
    }

    pub fn channel_id(&self) -> ChannelId {
        match self {
            Self::Guild { channel_id, .. } => *channel_id,
            Self::Dm(dm_id) => *dm_id,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceJoinRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returning: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encrypts_media: bool,
}

impl VoiceJoinRequest {
    pub fn guild(guild_id: GuildId, channel_id: ChannelId) -> Self {
        Self {
            guild_id: Some(guild_id),
            channel_id: Some(channel_id),
            ..Self::default()
        }
    }

    pub fn target(&self) -> Option<VoiceTarget> {
        match (self.guild_id, self.channel_id, self.dm_id) {
            (Some(guild_id), Some(channel_id), None) => Some(VoiceTarget::Guild {
                guild_id,
                channel_id,
            }),
            (None, None, Some(dm_id)) => Some(VoiceTarget::Dm(dm_id)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceTokenClaims {
    pub user_id: UserId,
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub exp: u64,
    pub ssrc: u32,
}

impl VoiceTokenClaims {
    pub fn encode_signed(&self, secret: &str) -> String {
        let body = self.token_body();
        let mac = token_mac(secret, &body);
        let mut token = String::with_capacity(TOKEN_HEX_LEN);
        push_hex(&mut token, &body);
        push_hex(&mut token, &mac);
        token
    }

    pub fn decode_verified(token: &str, secret: &str, now_secs: u64) -> Option<Self> {
        if secret.is_empty() {
            return None;
        }
        let raw = decode_token_hex(token)?;
        let (body, mac) = raw.split_at(TOKEN_BODY_LEN);
        if !constant_time_eq(mac, &token_mac(secret, body)) {
            return None;
        }
        if body.first() != Some(&TOKEN_VERSION) {
            return None;
        }
        let user_id = u64::from_be_bytes(token_field(body, TOKEN_USER_ID)?);
        let guild_id = u64::from_be_bytes(token_field(body, TOKEN_GUILD_ID)?);
        let channel_id = u64::from_be_bytes(token_field(body, TOKEN_CHANNEL_ID)?);
        let exp = u64::from_be_bytes(token_field(body, TOKEN_EXP)?);
        let ssrc = u32::from_be_bytes(token_field(body, TOKEN_SSRC)?);
        if now_secs >= exp {
            return None;
        }
        Some(Self {
            user_id: UserId::from_u64(user_id),
            guild_id: (guild_id != 0).then(|| GuildId::from_u64(guild_id)),
            channel_id: ChannelId::from_u64(channel_id),
            exp,
            ssrc,
        })
    }

    fn token_body(&self) -> [u8; TOKEN_BODY_LEN] {
        let mut body = [0u8; TOKEN_BODY_LEN];
        body[0] = TOKEN_VERSION;
        body[TOKEN_USER_ID].copy_from_slice(&self.user_id.as_u64().to_be_bytes());
        let guild_id = self.guild_id.map_or(0, |guild_id| guild_id.as_u64());
        body[TOKEN_GUILD_ID].copy_from_slice(&guild_id.to_be_bytes());
        body[TOKEN_CHANNEL_ID].copy_from_slice(&self.channel_id.as_u64().to_be_bytes());
        body[TOKEN_EXP].copy_from_slice(&self.exp.to_be_bytes());
        body[TOKEN_SSRC].copy_from_slice(&self.ssrc.to_be_bytes());
        body
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoSource {
    Screen,
    Camera,
}

impl VideoSource {
    pub const ALL: [VideoSource; 2] = [VideoSource::Screen, VideoSource::Camera];

    pub fn index(self) -> usize {
        match self {
            VideoSource::Screen => 0,
            VideoSource::Camera => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamQuality {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "720p30")]
    Hd720,
    #[serde(rename = "1080p30")]
    Hd1080,
    #[serde(rename = "720p60")]
    Hd720p60,
    #[serde(rename = "1080p60")]
    Hd1080p60,
    #[serde(rename = "1440p60")]
    Qhd1440p60,
    #[serde(rename = "1440p30")]
    Qhd1440,
    #[serde(rename = "2160p30")]
    Uhd2160,
    #[serde(rename = "2160p60")]
    Uhd2160p60,
    #[serde(rename = "high")]
    High,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "data_saver")]
    DataSaver,
}

impl StreamQuality {
    pub const PROFILES: [StreamQuality; 8] = [
        StreamQuality::Hd720,
        StreamQuality::Hd1080,
        StreamQuality::Hd720p60,
        StreamQuality::Hd1080p60,
        StreamQuality::Qhd1440p60,
        StreamQuality::Qhd1440,
        StreamQuality::Uhd2160,
        StreamQuality::Uhd2160p60,
    ];

    pub const VIEWER_CHOICES: [StreamQuality; 4] = [
        StreamQuality::Auto,
        StreamQuality::High,
        StreamQuality::Medium,
        StreamQuality::DataSaver,
    ];

    pub fn is_auto(&self) -> bool {
        *self == StreamQuality::Auto
    }

    pub fn is_profile(self) -> bool {
        self.height().is_some()
    }

    pub fn height(self) -> Option<u32> {
        match self {
            StreamQuality::Auto
            | StreamQuality::High
            | StreamQuality::Medium
            | StreamQuality::DataSaver => None,
            StreamQuality::Hd720 | StreamQuality::Hd720p60 => Some(720),
            StreamQuality::Hd1080 | StreamQuality::Hd1080p60 => Some(1080),
            StreamQuality::Qhd1440 | StreamQuality::Qhd1440p60 => Some(1440),
            StreamQuality::Uhd2160 | StreamQuality::Uhd2160p60 => Some(2160),
        }
    }

    pub fn frame_rate(self) -> Option<u32> {
        match self {
            StreamQuality::Auto
            | StreamQuality::High
            | StreamQuality::Medium
            | StreamQuality::DataSaver => None,
            StreamQuality::Hd720
            | StreamQuality::Hd1080
            | StreamQuality::Qhd1440
            | StreamQuality::Uhd2160 => Some(30),
            StreamQuality::Hd720p60
            | StreamQuality::Hd1080p60
            | StreamQuality::Qhd1440p60
            | StreamQuality::Uhd2160p60 => Some(60),
        }
    }
}

pub const VIDEO_CODECS_MAX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    Av1,
    Vp9,
    H265,
    H264,
    Vp8,
}

impl VideoCodec {
    pub const PREFERENCE: [VideoCodec; 5] = [
        VideoCodec::Av1,
        VideoCodec::Vp9,
        VideoCodec::H265,
        VideoCodec::H264,
        VideoCodec::Vp8,
    ];

    pub const LEGACY: [VideoCodec; 2] = [VideoCodec::Vp8, VideoCodec::H264];

    pub fn as_str(self) -> &'static str {
        match self {
            VideoCodec::Av1 => "av1",
            VideoCodec::Vp9 => "vp9",
            VideoCodec::H265 => "h265",
            VideoCodec::H264 => "h264",
            VideoCodec::Vp8 => "vp8",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuCodecs {
    #[serde(default)]
    pub send: Vec<VideoCodec>,
    #[serde(default)]
    pub receive: Vec<VideoCodec>,
}

impl SfuCodecs {
    pub fn legacy() -> Self {
        Self {
            send: VideoCodec::LEGACY.to_vec(),
            receive: VideoCodec::LEGACY.to_vec(),
        }
    }

    pub fn is_valid(&self) -> bool {
        let distinct = |codecs: &[VideoCodec]| {
            codecs.len() <= VIDEO_CODECS_MAX
                && codecs
                    .iter()
                    .enumerate()
                    .all(|(index, codec)| !codecs[..index].contains(codec))
        };
        distinct(&self.send) && distinct(&self.receive)
    }

    pub fn sends(&self, codec: VideoCodec) -> bool {
        self.send.contains(&codec)
    }

    pub fn receives(&self, codec: VideoCodec) -> bool {
        self.receive.contains(&codec)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuCodecNotice {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub source: VideoSource,
    pub codec: VideoCodec,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuLimits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_kbps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub egress_kbps: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCodecUpdate {
    pub channel_id: ChannelId,
    pub source: VideoSource,
    pub codec: VideoCodec,
}

pub const VOICE_RIGHTS_UPDATE: &str = "VOICE_RIGHTS_UPDATE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceRightsStatus {
    Suspended,
    Ready,
    Reduced,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceRight {
    Connect,
    Speak,
    Stream,
    Priority,
    Stage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRightsEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub status: VoiceRightsStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<VoiceRight>,
}

pub const VOICE_CODEC_UPDATE: &str = "VOICE_CODEC_UPDATE";
pub const VOICE_AGREEMENTS: &str = "VOICE_AGREEMENTS";
pub const AGREEMENTS_NONCE_MAX_BYTES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceAgreementsRequest {
    pub nonce: String,
}

impl VoiceAgreementsRequest {
    pub fn is_valid(&self) -> bool {
        (1..=AGREEMENTS_NONCE_MAX_BYTES).contains(&self.nonce.len())
            && self.nonce.chars().all(|c| c.is_ascii_graphic())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceAgreementsEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub nonce: String,
    pub voice_replay: Vec<UserId>,
    pub stream_clips: Vec<UserId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    #[default]
    Video,
    Audio,
}

impl TrackKind {
    pub fn is_video(&self) -> bool {
        *self == TrackKind::Video
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SimulcastLayer {
    Low,
    Mid,
    High,
}

impl SimulcastLayer {
    pub const ALL: [SimulcastLayer; 3] = [
        SimulcastLayer::Low,
        SimulcastLayer::Mid,
        SimulcastLayer::High,
    ];

    pub fn index(self) -> usize {
        match self {
            SimulcastLayer::Low => 0,
            SimulcastLayer::Mid => 1,
            SimulcastLayer::High => 2,
        }
    }

    pub fn from_rid(rid: Option<&str>) -> Self {
        match rid {
            Some("low" | "l" | "q") => SimulcastLayer::Low,
            Some("mid" | "m") => SimulcastLayer::Mid,
            _ => SimulcastLayer::High,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuSubscription {
    pub mid: String,
    pub user_id: UserId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<VideoSource>,
    #[serde(default, skip_serializing_if = "StreamQuality::is_auto")]
    pub quality: StreamQuality,
    #[serde(default, skip_serializing_if = "TrackKind::is_video")]
    pub track: TrackKind,
}

impl SfuSubscription {
    pub fn audio(mid: impl Into<String>, user_id: UserId) -> Self {
        Self {
            mid: mid.into(),
            user_id,
            source: None,
            quality: StreamQuality::Auto,
            track: TrackKind::Video,
        }
    }

    pub fn video(
        mid: impl Into<String>,
        user_id: UserId,
        source: VideoSource,
        quality: StreamQuality,
    ) -> Self {
        Self {
            mid: mid.into(),
            user_id,
            source: Some(source),
            quality,
            track: TrackKind::Video,
        }
    }

    pub fn screen_audio(mid: impl Into<String>, user_id: UserId) -> Self {
        Self {
            mid: mid.into(),
            user_id,
            source: Some(VideoSource::Screen),
            quality: StreamQuality::Auto,
            track: TrackKind::Audio,
        }
    }

    pub fn is_screen_audio(&self) -> bool {
        self.source == Some(VideoSource::Screen) && self.track == TrackKind::Audio
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuPublication {
    pub mid: String,
    pub source: VideoSource,
    #[serde(default, skip_serializing_if = "TrackKind::is_video")]
    pub track: TrackKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<StreamQuality>,
}

impl SfuPublication {
    pub fn video(
        mid: impl Into<String>,
        source: VideoSource,
        profile: Option<StreamQuality>,
    ) -> Self {
        Self {
            mid: mid.into(),
            source,
            track: TrackKind::Video,
            profile: profile.filter(|quality| quality.is_profile()),
        }
    }

    pub fn screen_audio(mid: impl Into<String>) -> Self {
        Self {
            mid: mid.into(),
            source: VideoSource::Screen,
            track: TrackKind::Audio,
            profile: None,
        }
    }

    pub fn is_valid_track(&self) -> bool {
        self.track.is_video() || self.source == VideoSource::Screen
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuOfferRequest {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub sdp: Option<String>,
    #[serde(default)]
    pub subscriptions: Vec<SfuSubscription>,
    #[serde(default)]
    pub publications: Vec<SfuPublication>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codecs: Option<SfuCodecs>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStreamRequest {
    #[serde(default)]
    pub self_stream: Option<bool>,
    #[serde(default)]
    pub self_video: Option<bool>,
    #[serde(default)]
    pub whisper_targets: Option<Vec<UserId>>,
    #[serde(default)]
    pub priority_speaking: Option<bool>,
    #[serde(default)]
    pub allow_voice_replay: Option<bool>,
    #[serde(default)]
    pub allow_stream_clips: Option<bool>,
}

impl VoiceStreamRequest {
    pub fn is_empty(&self) -> bool {
        !self.changes_video()
            && self.whisper_targets.is_none()
            && self.priority_speaking.is_none()
            && self.allow_voice_replay.is_none()
            && self.allow_stream_clips.is_none()
    }

    pub fn only_withdraws_consents(&self) -> bool {
        !self.changes_video()
            && self.whisper_targets.is_none()
            && self.priority_speaking.is_none()
            && self.allow_voice_replay != Some(true)
            && self.allow_stream_clips != Some(true)
    }

    pub fn enables_video(&self) -> bool {
        self.self_stream == Some(true) || self.self_video == Some(true)
    }

    pub fn changes_video(&self) -> bool {
        self.self_stream.is_some() || self.self_video.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuOfferResponse {
    pub session: String,
    #[serde(default)]
    pub sdp: Option<String>,
    #[serde(default)]
    pub limits: SfuLimits,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub codecs: Vec<VoiceCodecUpdate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuProbeToken {
    pub channel_id: ChannelId,
    pub token: String,
    pub ssrc: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceModeration {
    #[serde(default)]
    pub server_mute: Option<bool>,
    #[serde(default)]
    pub server_deaf: Option<bool>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub disconnect: Option<bool>,
}

impl VoiceModeration {
    pub fn is_empty(&self) -> bool {
        self.server_mute.is_none()
            && self.server_deaf.is_none()
            && self.channel_id.is_none()
            && self.disconnect.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SfuCommand {
    Offer {
        user_id: UserId,
        channel_id: ChannelId,
        #[serde(default)]
        token: Option<String>,
        #[serde(default)]
        session: Option<String>,
        sdp: String,
        #[serde(default)]
        subscriptions: Vec<SfuSubscription>,
        #[serde(default)]
        publications: Vec<SfuPublication>,
        mute: bool,
        deaf: bool,
        #[serde(default)]
        stream: bool,
        #[serde(default)]
        video: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        whisper_targets: Vec<UserId>,
        #[serde(default, skip_serializing_if = "crate::embed::is_false")]
        silenced: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        codecs: Option<SfuCodecs>,
        #[serde(default, skip_serializing_if = "crate::embed::is_false")]
        encrypted: bool,
    },
    Subscribe {
        user_id: UserId,
        channel_id: ChannelId,
        session: String,
        subscriptions: Vec<SfuSubscription>,
    },
    State {
        user_id: UserId,
        channel_id: ChannelId,
        mute: bool,
        deaf: bool,
        #[serde(default)]
        stream: bool,
        #[serde(default)]
        video: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        whisper_targets: Vec<UserId>,
        #[serde(default, skip_serializing_if = "crate::embed::is_false")]
        silenced: bool,
    },
    Disconnect {
        user_id: UserId,
        #[serde(default)]
        channel_id: Option<ChannelId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    Status,
    Inspect {
        user_id: UserId,
        channel_id: ChannelId,
    },
    Codecs,
    Sessions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuSession {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub session: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuParticipantStatus {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub connected: bool,
    pub mute: bool,
    pub deaf: bool,
    pub frames_in: u64,
    pub frames_out: u64,
    pub frames_dropped: u64,
    pub downlink_kbps: u32,
    #[serde(default)]
    pub rtt_ms: Option<u32>,
    #[serde(default)]
    pub twcc_kbps: Option<u32>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub video: bool,
    #[serde(default)]
    pub video_frames_in: u64,
    #[serde(default)]
    pub video_frames_out: u64,
    #[serde(default)]
    pub keyframe_requests: u64,
    #[serde(default)]
    pub nacks: u64,
    #[serde(default)]
    pub publishing: Vec<SfuPublishStatus>,
    #[serde(default)]
    pub watching: Vec<SfuWatchStatus>,
    #[serde(default)]
    pub screen_audio_frames_in: u64,
    #[serde(default)]
    pub screen_audio_frames_out: u64,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub injected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_permille: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_kbps: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuFeedOpen {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub mute: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuPublishStatus {
    pub source: VideoSource,
    pub layers: Vec<SimulcastLayer>,
    #[serde(default, skip_serializing_if = "TrackKind::is_video")]
    pub track: TrackKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<StreamQuality>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<VideoCodec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_kbps: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audience: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capped: Vec<SimulcastLayer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuWatchStatus {
    pub user_id: UserId,
    pub source: VideoSource,
    pub quality: StreamQuality,
    #[serde(default)]
    pub layer: Option<SimulcastLayer>,
    #[serde(default)]
    pub target: Option<SimulcastLayer>,
    pub frames: u64,
    #[serde(default, skip_serializing_if = "TrackKind::is_video")]
    pub track: TrackKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<VideoCodec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SfuReply {
    Answer {
        session: String,
        sdp: String,
    },
    Done {
        applied: bool,
    },
    Status {
        participants: Vec<SfuParticipantStatus>,
        #[serde(default)]
        rooms: Vec<SfuRoomStatus>,
    },
    Participant {
        #[serde(default)]
        status: Option<Box<SfuParticipantStatus>>,
    },
    Codecs {
        #[serde(default)]
        notices: Vec<SfuCodecNotice>,
        #[serde(default)]
        limits: SfuLimits,
    },
    Sessions {
        sessions: Vec<SfuSession>,
    },
    Error {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuRoomStatus {
    pub channel_id: ChannelId,
    pub participants: usize,
    pub packets_forwarded: u64,
    pub packets_dropped: u64,
    pub packets_lost: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SfuOnce<'a, T> {
    #[serde(flatten)]
    pub message: &'a T,
    pub once: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfuEnvelope {
    pub at: u64,
    pub body: String,
    pub mac: String,
}

impl SfuEnvelope {
    pub fn seal_request<T: Serialize>(secret: &str, at: u64, message: &T) -> Self {
        Self::seal(secret, SFU_REQUEST_CONTEXT, "", at, message)
    }

    pub fn open_request<T: DeserializeOwned>(&self, secret: &str, now_secs: u64) -> Option<T> {
        self.open(secret, SFU_REQUEST_CONTEXT, "", now_secs)
    }

    pub fn once(&self) -> Option<String> {
        #[derive(Deserialize)]
        struct Numbered {
            #[serde(default)]
            once: Option<String>,
        }
        serde_json::from_str::<Numbered>(&self.body).ok()?.once
    }

    pub fn seal_feed<T: Serialize>(secret: &str, at: u64, open: &T) -> Self {
        Self::seal(secret, SFU_FEED_CONTEXT, "", at, open)
    }

    pub fn open_feed(&self, secret: &str, now_secs: u64) -> Option<SfuFeedOpen> {
        self.open(secret, SFU_FEED_CONTEXT, "", now_secs)
    }

    pub fn seal_reply<T: Serialize>(
        secret: &str,
        request: &SfuEnvelope,
        at: u64,
        message: &T,
    ) -> Self {
        Self::seal(secret, SFU_REPLY_CONTEXT, &request.mac, at, message)
    }

    pub fn open_reply<T: DeserializeOwned>(
        &self,
        secret: &str,
        request: &SfuEnvelope,
        now_secs: u64,
    ) -> Option<T> {
        self.open(secret, SFU_REPLY_CONTEXT, &request.mac, now_secs)
    }

    fn seal<T: Serialize>(
        secret: &str,
        context: &[u8],
        binding: &str,
        at: u64,
        message: &T,
    ) -> Self {
        let body = serde_json::to_string(message).unwrap_or_default();
        let mac = control_mac(secret, context, binding, at, &body);
        Self { at, body, mac }
    }

    fn open<T: DeserializeOwned>(
        &self,
        secret: &str,
        context: &[u8],
        binding: &str,
        now_secs: u64,
    ) -> Option<T> {
        if secret.is_empty() || self.at.abs_diff(now_secs) > SFU_CONTROL_SKEW_SECS {
            return None;
        }
        let expected = control_mac(secret, context, binding, self.at, &self.body);
        if !constant_time_eq(expected.as_bytes(), self.mac.as_bytes()) {
            return None;
        }
        serde_json::from_str(&self.body).ok()
    }
}

fn control_mac(secret: &str, context: &[u8], binding: &str, at: u64, body: &str) -> String {
    let mac = hmac_sha256(
        secret.as_bytes(),
        &[
            context,
            &(binding.len() as u64).to_be_bytes(),
            binding.as_bytes(),
            &at.to_be_bytes(),
            body.as_bytes(),
        ],
    );
    let mut hex = String::with_capacity(SHA256_DIGEST_LEN * 2);
    push_hex(&mut hex, &mac);
    hex
}

fn token_mac(secret: &str, body: &[u8]) -> [u8; SHA256_DIGEST_LEN] {
    hmac_sha256(secret.as_bytes(), &[TOKEN_CONTEXT, body])
}

fn token_field<const N: usize>(body: &[u8], field: Range<usize>) -> Option<[u8; N]> {
    body.get(field)?.try_into().ok()
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        out.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
}

fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}

fn decode_token_hex(token: &str) -> Option<[u8; TOKEN_RAW_LEN]> {
    let digits = token.as_bytes();
    if digits.len() != TOKEN_HEX_LEN {
        return None;
    }
    let mut raw = [0u8; TOKEN_RAW_LEN];
    for (index, byte) in raw.iter_mut().enumerate() {
        *byte = (hex_value(digits[index * 2])? << 4) | hex_value(digits[index * 2 + 1])?;
    }
    Some(raw)
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    std::hint::black_box(diff) == 0
}

pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; SHA256_DIGEST_LEN] {
    let mut block_key = [0u8; SHA256_BLOCK_LEN];
    if key.len() > SHA256_BLOCK_LEN {
        let mut hasher = Sha256::new();
        hasher.update(key);
        block_key[..SHA256_DIGEST_LEN].copy_from_slice(&hasher.finalize());
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(&block_key.map(|byte| byte ^ 0x36));
    for part in parts {
        inner.update(part);
    }
    let mut outer = Sha256::new();
    outer.update(&block_key.map(|byte| byte ^ 0x5c));
    outer.update(&inner.finalize());
    outer.finalize()
}

struct Sha256 {
    state: [u32; 8],
    block: [u8; SHA256_BLOCK_LEN],
    filled: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: SHA256_INITIAL_STATE,
            block: [0; SHA256_BLOCK_LEN],
            filled: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        for &byte in data {
            self.block[self.filled] = byte;
            self.filled += 1;
            if self.filled == SHA256_BLOCK_LEN {
                sha256_compress(&mut self.state, &self.block);
                self.filled = 0;
            }
        }
    }

    fn finalize(mut self) -> [u8; SHA256_DIGEST_LEN] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.filled != SHA256_BLOCK_LEN - 8 {
            self.update(&[0]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut digest = [0u8; SHA256_DIGEST_LEN];
        for (index, word) in self.state.iter().enumerate() {
            digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        digest
    }
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8; SHA256_BLOCK_LEN]) {
    let mut schedule = [0u32; 64];
    for (index, word) in schedule.iter_mut().take(16).enumerate() {
        let at = index * 4;
        *word = u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]]);
    }
    for index in 16..64 {
        let w15 = schedule[index - 15];
        let w2 = schedule[index - 2];
        let sigma0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let sigma1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        schedule[index] = schedule[index - 16]
            .wrapping_add(sigma0)
            .wrapping_add(schedule[index - 7])
            .wrapping_add(sigma1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (&constant, &word) in SHA256_ROUND_CONSTANTS.iter().zip(schedule.iter()) {
        let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let temp1 = h
            .wrapping_add(sum1)
            .wrapping_add(choice)
            .wrapping_add(constant)
            .wrapping_add(word);
        let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = sum0.wrapping_add(majority);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *slot = slot.wrapping_add(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "rcord voice test secret";
    const REFERENCE_TOKEN: &str = concat!(
        "01",
        "0102030405060708",
        "1112131415161718",
        "2122232425262728",
        "3132333435363738",
        "41424344",
        "557689ef9dcbfbc88faf434c56699314bde6512c17f5fb6cfa030b3d6dca8cb3",
    );

    fn sample_claims() -> VoiceTokenClaims {
        VoiceTokenClaims {
            user_id: UserId::from_u64(0x0102_0304_0506_0708),
            guild_id: Some(GuildId::from_u64(0x1112_1314_1516_1718)),
            channel_id: ChannelId::from_u64(0x2122_2324_2526_2728),
            exp: 0x3132_3334_3536_3738,
            ssrc: 0x4142_4344,
        }
    }

    fn hex(bytes: &[u8]) -> String {
        let mut out = String::new();
        push_hex(&mut out, bytes);
        out
    }

    fn sha256_hex(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hex(&hasher.finalize())
    }

    #[test]
    fn sha256_matches_fips_180_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn hmac_sha256_matches_rfc_4231_vectors() {
        assert_eq!(
            hex(&hmac_sha256(&[0x0b; 20], &[b"Hi There"])),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex(&hmac_sha256(
                b"Jefe",
                &[b"what do ya want ", b"for nothing?"]
            )),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                &[b"Test Using Larger Than Block-Size Key - Hash Key First"]
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn token_round_trips_with_stable_encoding() {
        let claims = sample_claims();
        let token = claims.encode_signed(SECRET);
        assert_eq!(token, REFERENCE_TOKEN);
        assert_eq!(token, claims.encode_signed(SECRET));
        assert_eq!(token.len(), TOKEN_HEX_LEN);
        let decoded = VoiceTokenClaims::decode_verified(&token, SECRET, claims.exp - 1)
            .expect("token signed with the same secret before expiry");
        assert_eq!(decoded.user_id, claims.user_id);
        assert_eq!(decoded.guild_id, claims.guild_id);
        assert_eq!(decoded.channel_id, claims.channel_id);
        assert_eq!(decoded.exp, claims.exp);
        assert_eq!(decoded.ssrc, claims.ssrc);
    }

    #[test]
    fn private_call_tokens_carry_no_guild() {
        let claims = VoiceTokenClaims {
            guild_id: None,
            ..sample_claims()
        };
        let token = claims.encode_signed(SECRET);
        assert_eq!(token.len(), TOKEN_HEX_LEN);
        assert_eq!(&token[18..34], "0000000000000000");
        let decoded = VoiceTokenClaims::decode_verified(&token, SECRET, claims.exp - 1)
            .expect("private call token");
        assert_eq!(decoded.guild_id, None);
        assert_eq!(decoded.channel_id, claims.channel_id);
    }

    #[test]
    fn join_requests_name_exactly_one_target() {
        let guild = GuildId::from_u64(3);
        let channel = ChannelId::from_u64(4);
        let dm = ChannelId::from_u64(5);
        let parse = |value: serde_json::Value| -> Option<VoiceTarget> {
            serde_json::from_value::<VoiceJoinRequest>(value)
                .ok()
                .and_then(|request| request.target())
        };
        assert_eq!(
            parse(serde_json::json!({ "guild_id": "3", "channel_id": "4" })),
            Some(VoiceTarget::Guild {
                guild_id: guild,
                channel_id: channel
            })
        );
        assert_eq!(
            parse(serde_json::json!({ "dm_id": "5" })),
            Some(VoiceTarget::Dm(dm))
        );
        assert_eq!(parse(serde_json::json!({ "channel_id": "4" })), None);
        assert_eq!(
            parse(serde_json::json!({ "guild_id": "3", "channel_id": "4", "dm_id": "5" })),
            None
        );
        assert_eq!(parse(serde_json::json!({})), None);
        let private = VoiceJoinRequest {
            dm_id: Some(dm),
            ..VoiceJoinRequest::default()
        };
        assert_eq!(
            serde_json::to_value(private).expect("dm request"),
            serde_json::json!({ "dm_id": "5" })
        );
        assert_eq!(
            VoiceJoinRequest::guild(guild, channel).target(),
            Some(VoiceTarget::Guild {
                guild_id: guild,
                channel_id: channel
            })
        );
        assert_eq!(VoiceTarget::Dm(dm).guild_id(), None);
        assert_eq!(VoiceTarget::Dm(dm).channel_id(), dm);
    }

    #[test]
    fn a_join_request_is_an_entry_asked_by_the_person_unless_it_says_otherwise() {
        let parse = |value: serde_json::Value| {
            serde_json::from_value::<VoiceJoinRequest>(value).expect("a join request")
        };
        assert!(!parse(serde_json::json!({ "guild_id": "3", "channel_id": "4" })).returning);
        let back = parse(serde_json::json!({ "dm_id": "5", "returning": true }));
        assert!(back.returning);
        assert_eq!(
            serde_json::to_value(back).expect("a return"),
            serde_json::json!({ "dm_id": "5", "returning": true })
        );
    }

    #[test]
    fn an_order_carries_its_own_number_and_a_relay_that_ignores_it_still_reads_the_order() {
        let secret = "0123456789abcdef0123456789abcdef";
        let numbered = |once: &str, command: &SfuCommand| {
            let order = SfuOnce {
                message: command,
                once: once.to_owned(),
            };
            SfuEnvelope::seal_request(secret, 1_000, &order)
        };
        for command in [
            SfuCommand::Status,
            SfuCommand::Disconnect {
                user_id: UserId::from_u64(7),
                channel_id: Some(ChannelId::from_u64(9)),
                session: None,
            },
        ] {
            let first = numbered("a1", &command);
            let second = numbered("b2", &command);
            assert_ne!(first.mac, second.mac);
            assert_eq!(first.once().as_deref(), Some("a1"));
            assert_eq!(
                first.open_request::<SfuCommand>(secret, 1_000),
                Some(command.clone())
            );
            let plain = SfuEnvelope::seal_request(secret, 1_000, &command);
            assert_eq!(plain.once(), None);
        }
        let open = SfuFeedOpen {
            user_id: UserId::from_u64(7),
            channel_id: ChannelId::from_u64(9),
            mute: false,
        };
        let order = SfuOnce {
            message: &open,
            once: "c3".to_owned(),
        };
        let feed = SfuEnvelope::seal_feed(secret, 1_000, &order);
        assert_eq!(feed.once().as_deref(), Some("c3"));
        assert_eq!(feed.open_feed(secret, 1_000), Some(open));
    }

    #[test]
    fn control_envelopes_are_signed_bound_and_time_limited() {
        let secret = "0123456789abcdef0123456789abcdef";
        let command = SfuCommand::State {
            user_id: UserId::from_u64(7),
            channel_id: ChannelId::from_u64(9),
            mute: true,
            deaf: false,
            stream: false,
            video: false,
            whisper_targets: vec![UserId::from_u64(8)],
            silenced: true,
        };
        let request = SfuEnvelope::seal_request(secret, 1_000, &command);
        assert_eq!(request.mac.len(), SHA256_DIGEST_LEN * 2);
        assert_eq!(
            request.open_request::<SfuCommand>(secret, 1_000),
            Some(command.clone())
        );
        assert_eq!(
            request.open_request::<SfuCommand>(secret, 1_000 + SFU_CONTROL_SKEW_SECS),
            Some(command.clone())
        );
        assert!(request
            .open_request::<SfuCommand>(secret, 1_001 + SFU_CONTROL_SKEW_SECS)
            .is_none());
        assert!(request
            .open_request::<SfuCommand>("another secret of thirty-two bytes", 1_000)
            .is_none());
        assert!(request.open_request::<SfuCommand>("", 1_000).is_none());
        let mut forged = request.clone();
        forged.body = forged.body.replace("true", "false");
        assert!(forged.open_request::<SfuCommand>(secret, 1_000).is_none());
        let mut shifted = request.clone();
        shifted.at += 1;
        assert!(shifted.open_request::<SfuCommand>(secret, 1_000).is_none());

        let reply = SfuReply::Done { applied: true };
        let sealed = SfuEnvelope::seal_reply(secret, &request, 1_002, &reply);
        assert_eq!(
            sealed.open_reply::<SfuReply>(secret, &request, 1_002),
            Some(reply.clone())
        );
        assert!(sealed.open_request::<SfuReply>(secret, 1_002).is_none());
        let other = SfuEnvelope::seal_request(secret, 1_000, &SfuCommand::Status);
        assert!(sealed
            .open_reply::<SfuReply>(secret, &other, 1_002)
            .is_none());
        assert!(request
            .open_reply::<SfuCommand>(secret, &request, 1_000)
            .is_none());

        let wire = serde_json::to_value(&command).expect("command json");
        assert_eq!(wire["op"], "STATE");
        assert_eq!(wire["user_id"], "7");
        let offer: SfuCommand = serde_json::from_value(serde_json::json!({
            "op": "OFFER",
            "user_id": "7",
            "channel_id": "9",
            "sdp": "v=0",
            "mute": false,
            "deaf": false
        }))
        .expect("offer without token or session");
        assert!(matches!(
            offer,
            SfuCommand::Offer {
                token: None,
                session: None,
                ..
            }
        ));
        assert_eq!(
            serde_json::to_value(SfuReply::Error {
                reason: "invalid_token".into()
            })
            .expect("reply json"),
            serde_json::json!({ "op": "ERROR", "reason": "invalid_token" })
        );
        assert_eq!(
            serde_json::to_value(VoiceMode::Sfu).expect("mode json"),
            serde_json::json!("sfu")
        );
        assert!(VoiceModeration::default().is_empty());
        let moderation: VoiceModeration =
            serde_json::from_value(serde_json::json!({ "channel_id": "4" }))
                .expect("moderation json");
        assert_eq!(moderation.channel_id, Some(ChannelId::from_u64(4)));
        assert!(!moderation.is_empty());
    }

    #[test]
    fn video_subscriptions_publications_and_layers_have_stable_json_shapes() {
        let audio = SfuSubscription::audio("0", UserId::from_u64(3));
        assert_eq!(
            serde_json::to_value(&audio).expect("audio json"),
            serde_json::json!({ "mid": "0", "user_id": "3" })
        );
        let video = SfuSubscription::video(
            "4",
            UserId::from_u64(3),
            VideoSource::Screen,
            StreamQuality::Hd1080,
        );
        let wire = serde_json::to_value(&video).expect("video json");
        assert_eq!(
            wire,
            serde_json::json!({ "mid": "4", "user_id": "3", "source": "screen", "quality": "1080p30" })
        );
        assert_eq!(
            serde_json::from_value::<SfuSubscription>(wire).expect("round trip"),
            video
        );
        let defaulted: SfuSubscription = serde_json::from_value(
            serde_json::json!({ "mid": "5", "user_id": "3", "source": "camera" }),
        )
        .expect("quality defaults to auto");
        assert_eq!(defaulted.quality, StreamQuality::Auto);
        assert_eq!(defaulted.source, Some(VideoSource::Camera));
        assert!(serde_json::from_value::<SfuSubscription>(
            serde_json::json!({ "mid": "5", "user_id": "3", "quality": "4k" })
        )
        .is_err());
        assert_eq!(
            serde_json::to_value(StreamQuality::Hd720).expect("quality json"),
            serde_json::json!("720p30")
        );

        let request: SfuOfferRequest = serde_json::from_value(serde_json::json!({
            "session": "k",
            "sdp": "v=0",
            "publications": [{ "mid": "1", "source": "screen" }]
        }))
        .expect("offer with a publication");
        assert_eq!(
            request.publications,
            [SfuPublication::video("1", VideoSource::Screen, None)]
        );
        let legacy: SfuCommand = serde_json::from_value(serde_json::json!({
            "op": "STATE",
            "user_id": "7",
            "channel_id": "9",
            "mute": false,
            "deaf": false
        }))
        .expect("state without stream flags");
        assert!(matches!(
            &legacy,
            SfuCommand::State {
                stream: false,
                video: false,
                whisper_targets,
                ..
            } if whisper_targets.is_empty()
        ));
        let quiet = serde_json::to_value(&legacy).expect("state json");
        assert!(quiet.get("whisper_targets").is_none());
        let whispering: SfuCommand = serde_json::from_value(serde_json::json!({
            "op": "STATE",
            "user_id": "7",
            "channel_id": "9",
            "mute": false,
            "deaf": false,
            "whisper_targets": ["8", 12]
        }))
        .expect("state with whisper targets");
        assert!(matches!(
            &whispering,
            SfuCommand::State { whisper_targets, .. }
                if whisper_targets == &[UserId::from_u64(8), UserId::from_u64(12)]
        ));

        assert_eq!(SimulcastLayer::from_rid(Some("low")), SimulcastLayer::Low);
        assert_eq!(SimulcastLayer::from_rid(Some("q")), SimulcastLayer::Low);
        assert_eq!(SimulcastLayer::from_rid(Some("mid")), SimulcastLayer::Mid);
        assert_eq!(SimulcastLayer::from_rid(Some("high")), SimulcastLayer::High);
        assert_eq!(SimulcastLayer::from_rid(None), SimulcastLayer::High);
        assert!(SimulcastLayer::Low < SimulcastLayer::Mid);
        assert!(SimulcastLayer::Mid < SimulcastLayer::High);
        assert_eq!(VideoSource::Camera.index(), 1);

        let stream = VoiceStreamRequest {
            self_stream: Some(false),
            self_video: Some(true),
            whisper_targets: None,
            priority_speaking: None,
            allow_voice_replay: None,
            allow_stream_clips: None,
        };
        assert!(stream.enables_video());
        let consent: VoiceStreamRequest =
            serde_json::from_value(serde_json::json!({ "allow_voice_replay": false }))
                .expect("replay consent request");
        assert_eq!(consent.allow_voice_replay, Some(false));
        assert!(!consent.is_empty() && !consent.changes_video());
        let clips: VoiceStreamRequest =
            serde_json::from_value(serde_json::json!({ "allow_stream_clips": true }))
                .expect("clips consent request");
        assert_eq!(clips.allow_stream_clips, Some(true));
        assert_eq!(clips.allow_voice_replay, None);
        assert!(!clips.is_empty() && !clips.changes_video());
        assert!(VoiceStreamRequest::default().is_empty() && !stream.is_empty());
        let priority: VoiceStreamRequest =
            serde_json::from_value(serde_json::json!({ "priority_speaking": true }))
                .expect("priority request");
        assert_eq!(priority.priority_speaking, Some(true));
        assert!(!priority.is_empty() && !priority.changes_video());
        assert!(stream.changes_video());
        assert!(!VoiceStreamRequest::default().enables_video());
        assert!(!VoiceStreamRequest::default().changes_video());
        let whisper: VoiceStreamRequest =
            serde_json::from_value(serde_json::json!({ "whisper_targets": ["5"] }))
                .expect("whisper request");
        assert_eq!(whisper.whisper_targets, Some(vec![UserId::from_u64(5)]));
        assert!(!whisper.changes_video());
        let back: VoiceStreamRequest =
            serde_json::from_value(serde_json::json!({ "whisper_targets": [] }))
                .expect("whisper reset");
        assert_eq!(back.whisper_targets, Some(Vec::new()));
    }

    #[test]
    fn a_full_list_of_open_sessions_fits_one_control_reply() {
        assert_eq!(
            serde_json::to_value(SfuCommand::Sessions).expect("command json"),
            serde_json::json!({ "op": "SESSIONS" })
        );
        let open = SfuSession {
            user_id: UserId::from_u64(i64::MAX as u64),
            channel_id: ChannelId::from_u64(i64::MAX as u64),
            session: "0123456789abcdef0123456789abcdef".into(),
        };
        let reply = SfuReply::Sessions {
            sessions: vec![open.clone(); SFU_SESSIONS_LISTED_MAX],
        };
        let secret = "0123456789abcdef0123456789abcdef";
        let request = SfuEnvelope::seal_request(secret, 1_000, &SfuCommand::Sessions);
        let sealed = SfuEnvelope::seal_reply(secret, &request, 1_000, &reply);
        let encoded = serde_json::to_vec(&sealed).expect("reply json");
        assert!(encoded.len() < SFU_CONTROL_MAX_BYTES, "{}", encoded.len());
        assert_eq!(
            sealed.open_reply::<SfuReply>(secret, &request, 1_000),
            Some(reply)
        );
        assert_eq!(
            serde_json::to_value(&open).expect("session json"),
            serde_json::json!({
                "user_id": i64::MAX.to_string(),
                "channel_id": i64::MAX.to_string(),
                "session": "0123456789abcdef0123456789abcdef",
            })
        );
    }

    #[test]
    fn sixty_frame_profiles_and_screen_audio_tracks_have_stable_json_shapes() {
        let names = StreamQuality::PROFILES
            .iter()
            .map(|quality| serde_json::to_value(quality).expect("quality json"))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "720p30", "1080p30", "720p60", "1080p60", "1440p60", "1440p30", "2160p30",
                "2160p60"
            ]
            .map(serde_json::Value::from)
        );
        for quality in StreamQuality::PROFILES {
            let wire = serde_json::to_value(quality).expect("quality json");
            assert_eq!(
                serde_json::from_value::<StreamQuality>(wire).expect("quality round trip"),
                quality
            );
        }
        assert_eq!(StreamQuality::Hd1080p60.frame_rate(), Some(60));
        assert_eq!(StreamQuality::Hd1080.frame_rate(), Some(30));
        assert_eq!(StreamQuality::Qhd1440p60.height(), Some(1440));
        assert_eq!(StreamQuality::Hd720p60.height(), Some(720));
        assert_eq!(StreamQuality::Auto.height(), None);
        assert!(serde_json::from_value::<StreamQuality>(serde_json::json!("4320p60")).is_err());
        assert_eq!(StreamQuality::Uhd2160p60.height(), Some(2160));
        assert_eq!(StreamQuality::Qhd1440.frame_rate(), Some(30));
        for choice in StreamQuality::VIEWER_CHOICES {
            assert!(!choice.is_profile());
            assert_eq!(choice.frame_rate(), None);
        }
        assert_eq!(
            serde_json::to_value(StreamQuality::VIEWER_CHOICES).expect("choices json"),
            serde_json::json!(["auto", "high", "medium", "data_saver"])
        );
        assert_eq!(
            SfuPublication::video("1", VideoSource::Screen, Some(StreamQuality::DataSaver)).profile,
            None
        );
        assert_eq!(
            serde_json::to_value(VideoCodec::PREFERENCE).expect("codecs json"),
            serde_json::json!(["av1", "vp9", "h265", "h264", "vp8"])
        );
        for codec in VideoCodec::PREFERENCE {
            assert_eq!(serde_json::to_value(codec).expect("codec"), codec.as_str());
        }
        let codecs: SfuCodecs = serde_json::from_value(
            serde_json::json!({ "send": ["vp9", "vp8"], "receive": ["av1", "vp9", "h264", "vp8"] }),
        )
        .expect("codec support parses");
        assert!(
            codecs.is_valid() && codecs.sends(VideoCodec::Vp9) && !codecs.sends(VideoCodec::Av1)
        );
        assert!(codecs.receives(VideoCodec::Av1));
        assert!(
            serde_json::from_value::<SfuCodecs>(serde_json::json!({ "send": ["mpeg2"] })).is_err()
        );
        let crowded = SfuCodecs {
            send: vec![VideoCodec::Vp8; VIDEO_CODECS_MAX + 1],
            receive: Vec::new(),
        };
        assert!(!crowded.is_valid());
        let doubled = SfuCodecs {
            send: vec![VideoCodec::Vp9, VideoCodec::Vp8, VideoCodec::Vp9],
            receive: Vec::new(),
        };
        assert!(!doubled.is_valid());
        assert!(SfuCodecs::legacy().is_valid());
        assert!(SfuCodecs::legacy().receives(VideoCodec::H264));
        let response: SfuOfferResponse =
            serde_json::from_value(serde_json::json!({ "session": "s", "sdp": null }))
                .expect("legacy response");
        assert_eq!(response.limits, SfuLimits::default());

        let heard = SfuSubscription::screen_audio("7", UserId::from_u64(3));
        let wire = serde_json::to_value(&heard).expect("screen audio json");
        assert_eq!(
            wire,
            serde_json::json!({ "mid": "7", "user_id": "3", "source": "screen", "track": "audio" })
        );
        let parsed: SfuSubscription = serde_json::from_value(wire).expect("round trip");
        assert!(parsed.is_screen_audio());
        assert!(!SfuSubscription::video(
            "4",
            UserId::from_u64(3),
            VideoSource::Screen,
            StreamQuality::Hd1080p60
        )
        .is_screen_audio());

        let published =
            SfuPublication::video("1", VideoSource::Screen, Some(StreamQuality::Qhd1440p60));
        assert_eq!(
            serde_json::to_value(&published).expect("publication json"),
            serde_json::json!({ "mid": "1", "source": "screen", "profile": "1440p60" })
        );
        assert_eq!(
            SfuPublication::video("1", VideoSource::Camera, Some(StreamQuality::Auto)).profile,
            None
        );
        let audio = SfuPublication::screen_audio("2");
        assert_eq!(
            serde_json::to_value(&audio).expect("audio publication json"),
            serde_json::json!({ "mid": "2", "source": "screen", "track": "audio" })
        );
        assert!(audio.is_valid_track());
        let camera_audio: SfuPublication = serde_json::from_value(
            serde_json::json!({ "mid": "3", "source": "camera", "track": "audio" }),
        )
        .expect("camera audio parses");
        assert!(!camera_audio.is_valid_track());
        assert_eq!(SFU_PUBLICATIONS_MAX, 3);
    }

    #[test]
    fn token_is_rejected_when_expired_forged_or_malformed() {
        let claims = sample_claims();
        let token = claims.encode_signed(SECRET);
        assert!(VoiceTokenClaims::decode_verified(&token, SECRET, claims.exp).is_none());
        assert!(VoiceTokenClaims::decode_verified(&token, SECRET, u64::MAX).is_none());
        assert!(VoiceTokenClaims::decode_verified(&token, "another secret", 0).is_none());
        assert!(VoiceTokenClaims::decode_verified(&token, "", 0).is_none());
        assert!(VoiceTokenClaims::decode_verified(&claims.encode_signed(""), "", 0).is_none());
        assert!(VoiceTokenClaims::decode_verified("", SECRET, 0).is_none());
        assert!(VoiceTokenClaims::decode_verified(&token[2..], SECRET, 0).is_none());
        assert!(VoiceTokenClaims::decode_verified(&format!("{token}00"), SECRET, 0).is_none());
        assert!(VoiceTokenClaims::decode_verified(&token.to_uppercase(), SECRET, 0).is_none());
        for index in 0..token.len() {
            let mut forged = token.clone().into_bytes();
            forged[index] = if forged[index] == b'0' { b'1' } else { b'0' };
            let forged = String::from_utf8(forged).expect("hexadecimal token");
            assert!(VoiceTokenClaims::decode_verified(&forged, SECRET, 0).is_none());
        }
    }
}
