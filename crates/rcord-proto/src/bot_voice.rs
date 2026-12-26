use crate::ids::{ChannelId, GuildId, UserId};
use crate::voice::VoiceMode;
use serde::{Deserialize, Serialize};

pub const VOICE_SERVER_UPDATE: &str = "VOICE_SERVER_UPDATE";
pub const VOICE_STATE_REFUSED: &str = "VOICE_STATE_REFUSED";
pub const BOT_VOICE_PATH: &str = "/voice/bot";
pub const OPUS_FRAME_MAX_BYTES: usize = 1_275;
pub const BOT_VOICE_PACKET_MAX_BYTES: usize = 1 + OPUS_FRAME_MAX_BYTES;
pub const BOT_VOICE_PACKET_US: u32 = 20_000;
pub const BOT_VOICE_FRAME_MS: u32 = 20;
pub const BOT_VOICE_FRAMES_PER_SECOND: u32 = 50;
pub const BOT_VOICE_BURST: u32 = 10;
pub const BOT_VOICE_BYTES_PER_SECOND: usize = 64 * 1024;
pub const BOT_VOICE_PER_CHANNEL: usize = 2;
pub const BOT_VOICE_PER_INSTANCE: usize = 16;
pub const BOT_VOICE_PER_OWNER: usize = 4;
pub const BOT_VOICE_TICKET_TTL_SECS: u64 = 60;
pub const BOT_VOICE_TICKET_BYTES: usize = 32;
pub const BOT_VOICE_HELLO_TIMEOUT_MS: u64 = 3_000;
pub const BOT_VOICE_SPEAKING_HOLD_MS: u64 = 300;
pub const BOT_VOICE_ABUSE_WINDOW_SECS: u64 = 10;
pub const BOT_VOICE_ABUSE_DROPS: u32 = 250;
pub const BOT_VOICE_RECHECK_MS: u64 = 2_000;
pub const BOT_VOICE_CONTROL_MAX_BYTES: usize = 4_096;
pub const BOT_VOICE_REFUSED_CODE: i32 = 40087;
pub const BOT_VOICE_CROWDED_CODE: i32 = 40088;
pub const BOT_VOICE_REFUSED: &str =
    "a bot joins only guild voice channels where it may view, connect and speak";
pub const BOT_VOICE_CROWDED: &str =
    "too many bots are already in this voice channel or on this instance";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotVoiceServerUpdate {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub endpoint: String,
    pub ticket: String,
    pub expires_in_secs: u64,
    pub mode: VoiceMode,
    pub frame_ms: u32,
    pub packet_max_bytes: usize,
    pub frames_per_second: u32,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStateRefused {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    pub code: i32,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BotVoiceClientMessage {
    Hello { token: String, ticket: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BotVoiceServerMessage {
    Ready {
        user_id: UserId,
        channel_id: ChannelId,
        mode: VoiceMode,
        frame_ms: u32,
        packet_max_bytes: usize,
        frames_per_second: u32,
    },
    Listeners {
        count: usize,
    },
    Error {
        message: String,
    },
}

fn frame_duration_us(config: u8) -> u32 {
    match config {
        0..=11 => [10_000, 20_000, 40_000, 60_000][usize::from(config % 4)],
        12..=15 => [10_000, 20_000][usize::from(config % 2)],
        _ => [2_500, 5_000, 10_000, 20_000][usize::from(config % 4)],
    }
}

pub fn opus_packet_duration_us(packet: &[u8]) -> Option<u32> {
    let toc = *packet.first()?;
    let frame = frame_duration_us(toc >> 3);
    let frames = match toc & 0b11 {
        0 => 1,
        1 => {
            if packet.len().is_multiple_of(2) {
                return None;
            }
            2
        }
        2 => {
            let first = usize::from(*packet.get(1)?);
            let length = if first >= 252 {
                first + 4 * usize::from(*packet.get(2)?)
            } else {
                first
            };
            let header = if first >= 252 { 3 } else { 2 };
            if length > OPUS_FRAME_MAX_BYTES || header + length > packet.len() {
                return None;
            }
            2
        }
        _ => {
            let count = u32::from(*packet.get(1)? & 0b0011_1111);
            if count == 0 {
                return None;
            }
            count
        }
    };
    let total = frame.checked_mul(frames)?;
    (total <= 120_000).then_some(total)
}

pub fn admissible_bot_packet(packet: &[u8]) -> bool {
    (1..=BOT_VOICE_PACKET_MAX_BYTES).contains(&packet.len())
        && opus_packet_duration_us(packet) == Some(BOT_VOICE_PACKET_US)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn packet(config: u8, code: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![(config << 3) | code];
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn only_single_twenty_millisecond_opus_packets_are_admitted() {
        assert_eq!(
            opus_packet_duration_us(&packet(31, 0, &[1; 60])),
            Some(20_000)
        );
        assert!(admissible_bot_packet(&packet(31, 0, &[1; 60])));
        assert!(admissible_bot_packet(&packet(9, 0, &[1; 40])));
        assert!(admissible_bot_packet(&packet(15, 0, &[1; 40])));
        assert!(!admissible_bot_packet(&packet(10, 0, &[1; 40])));
        assert!(!admissible_bot_packet(&packet(30, 0, &[1; 40])));
        assert!(admissible_bot_packet(&packet(30, 1, &[1; 40])));
        assert!(!admissible_bot_packet(&packet(30, 1, &[1; 41])));
        assert!(admissible_bot_packet(&packet(30, 2, &[10; 30])));
        assert!(!admissible_bot_packet(&packet(30, 2, &[200; 30])));
        assert!(admissible_bot_packet(&packet(29, 3, &[4, 1, 1, 1])));
        assert!(!admissible_bot_packet(&packet(29, 3, &[0, 1])));
        assert!(!admissible_bot_packet(&packet(31, 3, &[63, 1])));
        assert!(!admissible_bot_packet(&[]));
        assert!(admissible_bot_packet(&packet(
            31,
            0,
            &[7; OPUS_FRAME_MAX_BYTES]
        )));
        assert!(!admissible_bot_packet(&packet(
            31,
            0,
            &[7; OPUS_FRAME_MAX_BYTES + 1]
        )));
        assert_eq!(opus_packet_duration_us(&packet(3, 3, &[2])), Some(120_000));
        assert_eq!(opus_packet_duration_us(&packet(3, 3, &[3])), None);
    }

    #[test]
    fn the_bot_voice_messages_are_tagged_by_operation() {
        let hello: BotVoiceClientMessage = serde_json::from_value(json!({
            "op": "hello",
            "token": "Bot abc",
            "ticket": "def"
        }))
        .expect("hello");
        assert!(matches!(hello, BotVoiceClientMessage::Hello { ticket, .. } if ticket == "def"));
        let ready = serde_json::to_value(BotVoiceServerMessage::Ready {
            user_id: UserId::from_u64(7),
            channel_id: ChannelId::from_u64(8),
            mode: VoiceMode::P2p,
            frame_ms: BOT_VOICE_FRAME_MS,
            packet_max_bytes: BOT_VOICE_PACKET_MAX_BYTES,
            frames_per_second: BOT_VOICE_FRAMES_PER_SECOND,
        })
        .expect("ready");
        assert_eq!(ready["op"], "ready");
        assert_eq!(ready["user_id"], "7");
        assert_eq!(ready["packet_max_bytes"], 1_276);
        assert_eq!(BOT_VOICE_PATH, "/voice/bot");
    }
}
