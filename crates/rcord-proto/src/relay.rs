use crate::ids::{ChannelId, UserId};
use crate::voice::VideoSource;
use serde::{Deserialize, Serialize};

pub const RELAY_PATH: &str = "/voice/relay";
pub const RELAY_HELLO_TIMEOUT_MS: u64 = 5_000;
pub const RELAY_AUDIO_MAX_BYTES: usize = 1_500;
pub const RELAY_VIDEO_MAX_BYTES: usize = 512 * 1024;
pub const RELAY_UPLINK_HEADER_BYTES: usize = 10;
pub const RELAY_DOWNLINK_HEADER_BYTES: usize = 18;
pub const RELAY_MESSAGE_MAX_BYTES: usize = RELAY_VIDEO_MAX_BYTES + RELAY_DOWNLINK_HEADER_BYTES;
pub const RELAY_CONTROL_MAX_BYTES: usize = 16 * 1024;
pub const RELAY_UNREACHABLE_MAX: usize = 64;
pub const RELAY_WATCH_MAX: usize = 8;
pub const RELAY_BYTES_PER_SECOND: usize = 1_536 * 1024;
pub const RELAY_FLAG_KEYFRAME: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelayKind {
    Audio,
    Screen,
    Camera,
    ScreenAudio,
}

impl RelayKind {
    pub const fn code(self) -> u8 {
        match self {
            Self::Audio => 1,
            Self::Screen => 2,
            Self::Camera => 3,
            Self::ScreenAudio => 4,
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Audio),
            2 => Some(Self::Screen),
            3 => Some(Self::Camera),
            4 => Some(Self::ScreenAudio),
            _ => None,
        }
    }

    pub const fn is_video(self) -> bool {
        matches!(self, Self::Screen | Self::Camera)
    }

    pub const fn max_payload(self) -> usize {
        match self {
            Self::Audio | Self::ScreenAudio => RELAY_AUDIO_MAX_BYTES,
            Self::Screen | Self::Camera => RELAY_VIDEO_MAX_BYTES,
        }
    }

    pub const fn of_source(source: VideoSource) -> Self {
        match source {
            VideoSource::Screen => Self::Screen,
            VideoSource::Camera => Self::Camera,
        }
    }

    pub const fn source(self) -> Option<VideoSource> {
        match self {
            Self::Audio | Self::ScreenAudio => None,
            Self::Screen => Some(VideoSource::Screen),
            Self::Camera => Some(VideoSource::Camera),
        }
    }

    pub const fn stream(self) -> Option<VideoSource> {
        match self {
            Self::Audio => None,
            Self::Screen | Self::ScreenAudio => Some(VideoSource::Screen),
            Self::Camera => Some(VideoSource::Camera),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelayStream {
    pub user_id: UserId,
    pub source: VideoSource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RelayClientMessage {
    Hello {
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        webrtc: Option<bool>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unreachable: Vec<UserId>,
    },
    Status {
        webrtc: bool,
        #[serde(default)]
        unreachable: Vec<UserId>,
    },
    Watch {
        #[serde(default)]
        streams: Vec<RelayStream>,
    },
    Keyframe {
        user_id: UserId,
        source: VideoSource,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayDemand {
    pub audio: bool,
    pub screen: bool,
    pub camera: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframe: Vec<VideoSource>,
}

impl RelayDemand {
    pub fn wants(&self, kind: RelayKind) -> bool {
        match kind {
            RelayKind::Audio => self.audio,
            RelayKind::Screen | RelayKind::ScreenAudio => self.screen,
            RelayKind::Camera => self.camera,
        }
    }

    pub fn same_flows(&self, other: &Self) -> bool {
        self.audio == other.audio && self.screen == other.screen && self.camera == other.camera
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RelayServerMessage {
    Ready {
        user_id: UserId,
        channel_id: ChannelId,
        audio_max_bytes: usize,
        video_max_bytes: usize,
    },
    Peers {
        present: Vec<UserId>,
        relay_only: Vec<UserId>,
    },
    Demand(RelayDemand),
    Error {
        message: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayUplink<'a> {
    pub kind: RelayKind,
    pub flags: u8,
    pub timestamp_us: u64,
    pub payload: &'a [u8],
}

impl<'a> RelayUplink<'a> {
    pub fn parse(frame: &'a [u8]) -> Option<Self> {
        let header = frame.first_chunk::<RELAY_UPLINK_HEADER_BYTES>()?;
        let kind = RelayKind::from_code(header[0])?;
        let payload = &frame[RELAY_UPLINK_HEADER_BYTES..];
        if payload.is_empty() || payload.len() > kind.max_payload() {
            return None;
        }
        let mut stamp = [0u8; 8];
        stamp.copy_from_slice(&header[2..10]);
        Some(Self {
            kind,
            flags: header[1],
            timestamp_us: u64::from_be_bytes(stamp),
            payload,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut frame = Vec::with_capacity(RELAY_UPLINK_HEADER_BYTES + self.payload.len());
        frame.push(self.kind.code());
        frame.push(self.flags);
        frame.extend_from_slice(&self.timestamp_us.to_be_bytes());
        frame.extend_from_slice(self.payload);
        frame
    }

    pub fn is_keyframe(&self) -> bool {
        self.flags & RELAY_FLAG_KEYFRAME != 0
    }

    pub fn downlink(&self, sender: UserId) -> Vec<u8> {
        let mut frame = Vec::with_capacity(RELAY_DOWNLINK_HEADER_BYTES + self.payload.len());
        frame.push(self.kind.code());
        frame.push(self.flags);
        frame.extend_from_slice(&sender.as_u64().to_be_bytes());
        frame.extend_from_slice(&self.timestamp_us.to_be_bytes());
        frame.extend_from_slice(self.payload);
        frame
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayDownlink<'a> {
    pub kind: RelayKind,
    pub flags: u8,
    pub sender: UserId,
    pub timestamp_us: u64,
    pub payload: &'a [u8],
}

impl<'a> RelayDownlink<'a> {
    pub fn parse(frame: &'a [u8]) -> Option<Self> {
        let header = frame.first_chunk::<RELAY_DOWNLINK_HEADER_BYTES>()?;
        let kind = RelayKind::from_code(header[0])?;
        let mut sender = [0u8; 8];
        sender.copy_from_slice(&header[2..10]);
        let mut stamp = [0u8; 8];
        stamp.copy_from_slice(&header[10..18]);
        Some(Self {
            kind,
            flags: header[1],
            sender: UserId::from_u64(u64::from_be_bytes(sender)),
            timestamp_us: u64::from_be_bytes(stamp),
            payload: &frame[RELAY_DOWNLINK_HEADER_BYTES..],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn kinds_round_trip_through_their_codes() {
        for kind in [
            RelayKind::Audio,
            RelayKind::Screen,
            RelayKind::Camera,
            RelayKind::ScreenAudio,
        ] {
            assert_eq!(RelayKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(RelayKind::from_code(0), None);
        assert_eq!(RelayKind::from_code(5), None);
        assert!(!RelayKind::Audio.is_video());
        assert!(!RelayKind::ScreenAudio.is_video());
        assert!(RelayKind::Screen.is_video() && RelayKind::Camera.is_video());
        assert_eq!(RelayKind::of_source(VideoSource::Screen), RelayKind::Screen);
        assert_eq!(RelayKind::Camera.source(), Some(VideoSource::Camera));
        assert_eq!(RelayKind::Audio.source(), None);
        assert_eq!(RelayKind::ScreenAudio.source(), None);
        assert_eq!(RelayKind::ScreenAudio.stream(), Some(VideoSource::Screen));
        assert_eq!(RelayKind::Audio.stream(), None);
        assert_eq!(RelayKind::ScreenAudio.max_payload(), RELAY_AUDIO_MAX_BYTES);
        let demand = RelayDemand {
            screen: true,
            ..RelayDemand::default()
        };
        assert!(demand.wants(RelayKind::ScreenAudio));
        assert!(!RelayDemand::default().wants(RelayKind::ScreenAudio));
    }

    #[test]
    fn uplink_frames_are_parsed_bounded_and_rewritten_for_listeners() {
        let frame = RelayUplink {
            kind: RelayKind::Screen,
            flags: RELAY_FLAG_KEYFRAME,
            timestamp_us: 1_234_567_890_123,
            payload: &[9, 8, 7, 6],
        };
        let bytes = frame.encode();
        assert_eq!(bytes.len(), RELAY_UPLINK_HEADER_BYTES + 4);
        let parsed = RelayUplink::parse(&bytes).expect("uplink");
        assert_eq!(parsed, frame);
        assert!(parsed.is_keyframe());
        let relayed = parsed.downlink(UserId::from_u64(9_007_199_254_740_993));
        let heard = RelayDownlink::parse(&relayed).expect("downlink");
        assert_eq!(heard.kind, RelayKind::Screen);
        assert_eq!(heard.flags, RELAY_FLAG_KEYFRAME);
        assert_eq!(heard.sender, UserId::from_u64(9_007_199_254_740_993));
        assert_eq!(heard.timestamp_us, 1_234_567_890_123);
        assert_eq!(heard.payload, &[9, 8, 7, 6]);

        assert!(RelayUplink::parse(&bytes[..RELAY_UPLINK_HEADER_BYTES]).is_none());
        assert!(RelayUplink::parse(&bytes[..5]).is_none());
        let mut unknown = bytes.clone();
        unknown[0] = 7;
        assert!(RelayUplink::parse(&unknown).is_none());
        let stereo = RelayUplink {
            kind: RelayKind::ScreenAudio,
            flags: 0,
            timestamp_us: 20_000,
            payload: &[0u8; RELAY_AUDIO_MAX_BYTES + 1],
        }
        .encode();
        assert!(RelayUplink::parse(&stereo).is_none());
        let music = RelayUplink {
            kind: RelayKind::ScreenAudio,
            flags: 0,
            timestamp_us: 20_000,
            payload: &[3u8; 240],
        };
        let relayed = music.encode();
        assert_eq!(RelayUplink::parse(&relayed), Some(music));
        let loud = RelayUplink {
            kind: RelayKind::Audio,
            flags: 0,
            timestamp_us: 0,
            payload: &[0u8; RELAY_AUDIO_MAX_BYTES + 1],
        }
        .encode();
        assert!(RelayUplink::parse(&loud).is_none());
        let wide = RelayUplink {
            kind: RelayKind::Camera,
            flags: 0,
            timestamp_us: 0,
            payload: &vec![0u8; RELAY_AUDIO_MAX_BYTES + 1],
        }
        .encode();
        assert!(RelayUplink::parse(&wide).is_some());
    }

    #[test]
    fn control_messages_have_stable_json_shapes() {
        let hello: RelayClientMessage =
            serde_json::from_value(json!({ "op": "hello", "token": "secret" })).expect("hello");
        assert_eq!(
            hello,
            RelayClientMessage::Hello {
                token: "secret".into(),
                webrtc: None,
                unreachable: Vec::new()
            }
        );
        let resumed: RelayClientMessage = serde_json::from_value(
            json!({ "op": "hello", "token": "secret", "webrtc": false, "unreachable": ["4"] }),
        )
        .expect("hello with a status");
        assert_eq!(
            resumed,
            RelayClientMessage::Hello {
                token: "secret".into(),
                webrtc: Some(false),
                unreachable: vec![UserId::from_u64(4)]
            }
        );
        let status: RelayClientMessage =
            serde_json::from_value(json!({ "op": "status", "webrtc": false })).expect("status");
        assert_eq!(
            status,
            RelayClientMessage::Status {
                webrtc: false,
                unreachable: Vec::new()
            }
        );
        let watch: RelayClientMessage = serde_json::from_value(json!({
            "op": "watch",
            "streams": [{ "user_id": "7", "source": "screen" }]
        }))
        .expect("watch");
        assert_eq!(
            watch,
            RelayClientMessage::Watch {
                streams: vec![RelayStream {
                    user_id: UserId::from_u64(7),
                    source: VideoSource::Screen
                }]
            }
        );
        assert!(serde_json::from_value::<RelayClientMessage>(json!({ "op": "shout" })).is_err());

        let demand = RelayServerMessage::Demand(RelayDemand {
            audio: true,
            screen: false,
            camera: true,
            keyframe: vec![VideoSource::Camera],
        });
        assert_eq!(
            serde_json::to_value(&demand).expect("demand json"),
            json!({ "op": "demand", "audio": true, "screen": false, "camera": true, "keyframe": ["camera"] })
        );
        let quiet = RelayServerMessage::Demand(RelayDemand::default());
        assert_eq!(
            serde_json::to_value(&quiet).expect("demand json"),
            json!({ "op": "demand", "audio": false, "screen": false, "camera": false })
        );
        let peers = RelayServerMessage::Peers {
            present: vec![UserId::from_u64(1), UserId::from_u64(2)],
            relay_only: vec![UserId::from_u64(2)],
        };
        assert_eq!(
            serde_json::to_value(&peers).expect("peers json"),
            json!({ "op": "peers", "present": ["1", "2"], "relay_only": ["2"] })
        );
    }
}
