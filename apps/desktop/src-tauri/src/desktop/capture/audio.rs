use super::frame::encode_audio;
use super::link::Link;
use crate::audio_issue::{classify, AudioIssue};
use serde::Serialize;
use std::mem::ManuallyDrop;
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, Ref, GUID, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE,
    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, BLOB, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

const OUTPUT_CHANNELS: u16 = 2;
const PROCESS_RATE: u32 = 48_000;
const BUFFER_HNS: i64 = 200_000;
const ACTIVATION_TIMEOUT_MS: u32 = 3_000;
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const WAIT_MS: u32 = 20;
const FORMAT_PCM: u16 = 1;
const FORMAT_FLOAT: u16 = 3;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_PCM: GUID = GUID::from_u128(0x0000_0001_0000_0010_8000_00aa_0038_9b71);
const SUBTYPE_FLOAT: GUID = GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioScope {
    Process(u32),
    AllButProcess(u32),
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    Application,
    SystemWithoutRcord,
    System,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub mode: AudioMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    Float32,
    Int16,
    Int32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    encoding: Encoding,
    channels: u16,
    sample_rate: u32,
}

struct Apartment;

impl Apartment {
    fn enter() -> Option<Apartment> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .is_ok()
            .then_some(Apartment)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Event(HANDLE);

unsafe impl Send for Event {}

unsafe impl Sync for Event {}

impl Event {
    fn new() -> Result<Event, String> {
        unsafe { CreateEventW(None, false, false, None) }
            .map(Event)
            .map_err(|error| error.to_string())
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activation {
    done: std::sync::Arc<Event>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for Activation_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        unsafe { SetEvent(self.done.0) }
    }
}

fn wave_format(encoding: Encoding, channels: u16, sample_rate: u32) -> WAVEFORMATEX {
    let (tag, bits) = match encoding {
        Encoding::Float32 => (FORMAT_FLOAT, 32u16),
        Encoding::Int16 => (FORMAT_PCM, 16u16),
        Encoding::Int32 => (FORMAT_PCM, 32u16),
    };
    let block = channels * bits / 8;
    WAVEFORMATEX {
        wFormatTag: tag,
        nChannels: channels,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: bits,
        cbSize: 0,
    }
}

fn layout_of(format: *const WAVEFORMATEX) -> Option<Layout> {
    let base = unsafe { std::ptr::read_unaligned(format) };
    let (tag, bits) = if base.wFormatTag == FORMAT_EXTENSIBLE && base.cbSize >= 22 {
        let extended = unsafe { std::ptr::read_unaligned(format.cast::<WAVEFORMATEXTENSIBLE>()) };
        let sub = extended.SubFormat;
        let tag = if sub == SUBTYPE_FLOAT {
            FORMAT_FLOAT
        } else if sub == SUBTYPE_PCM {
            FORMAT_PCM
        } else {
            0
        };
        (tag, base.wBitsPerSample)
    } else {
        (base.wFormatTag, base.wBitsPerSample)
    };
    let encoding = match (tag, bits) {
        (FORMAT_FLOAT, 32) => Encoding::Float32,
        (FORMAT_PCM, 16) => Encoding::Int16,
        (FORMAT_PCM, 32) => Encoding::Int32,
        _ => return None,
    };
    (base.nChannels > 0 && base.nSamplesPerSec > 0).then_some(Layout {
        encoding,
        channels: base.nChannels,
        sample_rate: base.nSamplesPerSec,
    })
}

fn process_client(scope: AudioScope) -> Result<IAudioClient, String> {
    let (process, mode): (u32, PROCESS_LOOPBACK_MODE) = match scope {
        AudioScope::Process(process) => {
            (process, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
        }
        AudioScope::AllButProcess(process) => {
            (process, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)
        }
    };
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process,
                ProcessLoopbackMode: mode,
            },
        },
    };
    let mut variant = ManuallyDrop::new(PROPVARIANT::default());
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&params as *const AUDIOCLIENT_ACTIVATION_PARAMS)
                .cast_mut()
                .cast(),
        };
    }
    let done = std::sync::Arc::new(Event::new()?);
    let handler: IActivateAudioInterfaceCompletionHandler = Activation {
        done: std::sync::Arc::clone(&done),
    }
    .into();
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant as *const PROPVARIANT),
            &handler,
        )
    }
    .map_err(|error| error.to_string())?;
    if unsafe { WaitForSingleObject(done.0, ACTIVATION_TIMEOUT_MS) } != WAIT_OBJECT_0 {
        return Err("process loopback activation timed out".into());
    }
    let mut result = HRESULT(0);
    let mut activated: Option<windows::core::IUnknown> = None;
    unsafe { operation.GetActivateResult(&mut result, &mut activated) }
        .map_err(|error| error.to_string())?;
    result.ok().map_err(|error| error.to_string())?;
    activated
        .ok_or_else(|| "process loopback returned no client".to_string())?
        .cast::<IAudioClient>()
        .map_err(|error| error.to_string())
}

struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Event,
    layout: Layout,
    mode: AudioMode,
}

fn start_client(
    client: IAudioClient,
    format: &WAVEFORMATEX,
    layout: Layout,
    mode: AudioMode,
    convert: bool,
) -> Result<Stream, String> {
    let mut flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    if convert {
        flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
    }
    unsafe {
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_HNS, 0, format, None)
            .map_err(|error| error.to_string())?;
        let event = Event::new()?;
        client
            .SetEventHandle(event.0)
            .map_err(|error| error.to_string())?;
        let capture: IAudioCaptureClient =
            client.GetService().map_err(|error| error.to_string())?;
        client.Start().map_err(|error| error.to_string())?;
        Ok(Stream {
            client,
            capture,
            event,
            layout,
            mode,
        })
    }
}

fn open_process(scope: AudioScope) -> Result<Stream, String> {
    let mode = match scope {
        AudioScope::Process(_) => AudioMode::Application,
        AudioScope::AllButProcess(_) => AudioMode::SystemWithoutRcord,
    };
    let mut last = String::from("no process loopback format accepted");
    for encoding in [Encoding::Float32, Encoding::Int16] {
        let client = process_client(scope)?;
        let format = wave_format(encoding, OUTPUT_CHANNELS, PROCESS_RATE);
        let layout = Layout {
            encoding,
            channels: OUTPUT_CHANNELS,
            sample_rate: PROCESS_RATE,
        };
        match start_client(client, &format, layout, mode, true) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn open_system() -> Result<Stream, String> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(|error| error.to_string())?;
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|error| error.to_string())?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|error| error.to_string())?;
        let mix = client.GetMixFormat().map_err(|error| error.to_string())?;
        let layout = layout_of(mix);
        let started = match layout {
            Some(layout) => start_client(client, &*mix, layout, AudioMode::System, false),
            None => Err("unsupported mix format".to_string()),
        };
        CoTaskMemFree(Some(mix.cast_const().cast()));
        started
    }
}

fn open(scope: AudioScope) -> Result<Stream, String> {
    match open_process(scope) {
        Ok(stream) => Ok(stream),
        Err(process_error) => {
            open_system().map_err(|system_error| format!("{process_error}; {system_error}"))
        }
    }
}

fn stereo(data: *const u8, frames: usize, layout: Layout, out: &mut Vec<f32>) {
    let channels = usize::from(layout.channels);
    let width = match layout.encoding {
        Encoding::Float32 | Encoding::Int32 => 4,
        Encoding::Int16 => 2,
    };
    let bytes = unsafe { std::slice::from_raw_parts(data, frames * channels * width) };
    let sample = |frame: usize, channel: usize| -> f32 {
        let at = (frame * channels + channel) * width;
        match layout.encoding {
            Encoding::Float32 => {
                f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
            }
            Encoding::Int16 => f32::from(i16::from_le_bytes([bytes[at], bytes[at + 1]])) / 32_768.0,
            Encoding::Int32 => {
                i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as f32
                    / 2_147_483_648.0
            }
        }
    };
    out.clear();
    out.reserve(frames * 2);
    for frame in 0..frames {
        let left = sample(frame, 0);
        let right = if channels > 1 { sample(frame, 1) } else { left };
        out.push(left);
        out.push(right);
    }
}

impl Stream {
    fn format(&self) -> AudioFormat {
        AudioFormat {
            sample_rate: self.layout.sample_rate,
            channels: OUTPUT_CHANNELS,
            mode: self.mode,
        }
    }

    fn pump(&self, link: &Link, epoch: Instant) {
        let mut samples = Vec::new();
        while !link.halted() {
            unsafe {
                let _ = WaitForSingleObject(self.event.0, WAIT_MS);
            }
            loop {
                let pending = match unsafe { self.capture.GetNextPacketSize() } {
                    Ok(pending) => pending,
                    Err(_) => return,
                };
                if pending == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if unsafe {
                    self.capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                }
                .is_err()
                {
                    return;
                }
                if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                    samples.clear();
                    samples.resize(frames as usize * 2, 0.0);
                } else {
                    stereo(data, frames as usize, self.layout, &mut samples);
                }
                let _ = unsafe { self.capture.ReleaseBuffer(frames) };
                if frames > 0 {
                    let stamp = epoch.elapsed().as_micros() as u64;
                    link.offer_audio(encode_audio(
                        &samples,
                        OUTPUT_CHANNELS,
                        self.layout.sample_rate,
                        stamp,
                    ));
                }
            }
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

pub fn spawn(
    scope: AudioScope,
    link: Arc<Link>,
    epoch: Instant,
) -> Result<(JoinHandle<()>, Result<AudioFormat, AudioIssue>), String> {
    let (opened, answer) = sync_channel::<Result<AudioFormat, String>>(1);
    let worker = std::thread::Builder::new()
        .name("rcord-capture-audio".into())
        .spawn(move || {
            let Some(_apartment) = Apartment::enter() else {
                let _ = opened.send(Err("COM initialisation failed".into()));
                return;
            };
            match open(scope) {
                Ok(stream) => {
                    if opened.send(Ok(stream.format())).is_ok() {
                        stream.pump(&link, epoch);
                    }
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                }
            }
        })
        .map_err(|error| error.to_string())?;
    let format = match answer.recv_timeout(OPEN_TIMEOUT) {
        Ok(Ok(format)) => Ok(format),
        Ok(Err(error)) => {
            let issue = classify(&error);
            tracing::warn!(?issue, "system audio capture unavailable: {error}");
            Err(issue)
        }
        Err(RecvTimeoutError::Timeout) => {
            tracing::warn!("system audio capture did not open within {OPEN_TIMEOUT:?}");
            Err(AudioIssue::Timeout)
        }
        Err(RecvTimeoutError::Disconnected) => Err(AudioIssue::Failed),
    };
    Ok((worker, format))
}
