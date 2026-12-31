use crate::audio_issue::AudioIssue;
use serde::{Deserialize, Serialize};

pub const MIN_SIDE: u32 = 16;
pub const MAX_SIDE: u32 = 4096;
const MAX_FPS: u32 = 60;
const MIN_FPS: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub bounds: Size,
    pub fps: u32,
}

impl Target {
    pub fn new(width: u32, height: u32, fps: u32) -> Target {
        Target {
            bounds: Size {
                width: width.clamp(MIN_SIDE, MAX_SIDE),
                height: height.clamp(MIN_SIDE, MAX_SIDE),
            },
            fps: fps.clamp(MIN_FPS, MAX_FPS),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Automatic,
    Gdi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureRequest {
    pub source_kind: String,
    pub source_id: String,
    pub target: Target,
    pub capture_audio: bool,
    pub backend: Backend,
    pub engine: Option<u32>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    Application,
    SystemWithoutRcord,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub mode: AudioMode,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CaptureTicket {
    pub port: u16,
    pub token: String,
    pub path: &'static str,
    pub source_kind: &'static str,
    pub source_id: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub credits: u32,
    pub shared_slots: u32,
    pub audio: Option<AudioFormat>,
    pub audio_issue: Option<AudioIssue>,
    pub isolated: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ScreenSource {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub thumbnail_data_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct WindowSource {
    pub id: String,
    pub title: String,
    pub app_name: String,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
    pub thumbnail_data_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CaptureSources {
    pub screens: Vec<ScreenSource>,
    pub windows: Vec<WindowSource>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Stage {
    pub count: u64,
    pub mean_ms: f64,
    pub max_ms: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CaptureReport {
    pub backend: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub elapsed_ms: u64,
    pub fresh: u64,
    pub repeated: u64,
    pub sent: u64,
    pub superseded: u64,
    pub sent_fps: f64,
    pub acquire: Stage,
    pub convert: Stage,
    pub send: Stage,
    pub interval: Stage,
}
