use super::limits;
use crate::attenuation::{Processes, Session, SessionManager};
use crate::desktop::attenuation::FormFactorEntry;
use crate::desktop::platform::SystemAudioBackend;
use std::collections::HashMap;
use windows::core::{Interface, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    eAll, eCapture, eRender, AudioSessionStateExpired, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, IMMEndpoint, ISimpleAudioVolume,
    MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32, PROPVARIANT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

const FORM_FACTORS: [&str; 11] = [
    "remote-network",
    "speakers",
    "line-level",
    "headphones",
    "microphone",
    "headset",
    "handset",
    "digital-passthrough",
    "spdif",
    "digital-display",
    "unknown",
];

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

struct Snapshot(HANDLE);

impl Drop for Snapshot {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Variant(PROPVARIANT);

impl Variant {
    fn read(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<Variant> {
        unsafe { store.GetValue(key) }.ok().map(Variant)
    }

    fn text(&self) -> Option<String> {
        let raw = unsafe { PropVariantToStringAlloc(&self.0) }.ok()?;
        let text = unsafe { raw.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
        text
    }

    fn number(&self) -> Option<u32> {
        unsafe { PropVariantToUInt32(&self.0) }.ok()
    }
}

impl Drop for Variant {
    fn drop(&mut self) {
        unsafe {
            let _ = PropVariantClear(&mut self.0);
        }
    }
}

fn owned_text(raw: PWSTR) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    let text = unsafe { raw.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
    text
}

fn exe_name(entry: &PROCESSENTRY32W) -> String {
    let length = entry
        .szExeFile
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..length])
}

fn processes() -> Option<Processes> {
    let mut found = Processes::default();
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let snapshot = Snapshot(handle);
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let mut step = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while step.is_ok() {
        found.insert(
            entry.th32ProcessID,
            entry.th32ParentProcessID,
            &exe_name(&entry),
        );
        step = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    step.is_err_and(|error| error.code() == ERROR_NO_MORE_FILES.to_hresult())
        .then_some(found)
}

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
}

fn endpoints(
    devices: &IMMDeviceEnumerator,
    flow: windows::Win32::Media::Audio::EDataFlow,
) -> Vec<IMMDevice> {
    let Ok(collection) = (unsafe { devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else {
        return Vec::new();
    };
    let count = unsafe { collection.GetCount() }.unwrap_or(0);
    (0..count)
        .filter_map(|index| unsafe { collection.Item(index) }.ok())
        .collect()
}

struct WasapiSessions {
    devices: Option<IMMDeviceEnumerator>,
    volumes: HashMap<String, ISimpleAudioVolume>,
    _apartment: Apartment,
}

impl WasapiSessions {
    fn new(apartment: Apartment) -> Self {
        Self {
            devices: enumerator(),
            volumes: HashMap::new(),
            _apartment: apartment,
        }
    }
}

impl SessionManager for WasapiSessions {
    fn sessions(&mut self) -> Result<(Vec<Session>, Option<Processes>), String> {
        let devices = self
            .devices
            .as_ref()
            .ok_or_else(|| "the audio device enumerator is unavailable".to_string())?;
        let mut found = Vec::new();
        let mut volumes = HashMap::new();
        for device in endpoints(devices, eRender) {
            let Ok(manager) =
                (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
            else {
                continue;
            };
            let Ok(list) = (unsafe { manager.GetSessionEnumerator() }) else {
                continue;
            };
            let count = unsafe { list.GetCount() }.unwrap_or(0);
            for index in 0..count {
                let Ok(control) = (unsafe { list.GetSession(index) }) else {
                    continue;
                };
                let Ok(control) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if unsafe { control.IsSystemSoundsSession() }.0 == 0
                    || unsafe { control.GetState() }
                        .is_ok_and(|state| state == AudioSessionStateExpired)
                {
                    continue;
                }
                let Ok(pid) = (unsafe { control.GetProcessId() }) else {
                    continue;
                };
                let Some(key) = unsafe { control.GetSessionInstanceIdentifier() }
                    .ok()
                    .and_then(owned_text)
                else {
                    continue;
                };
                let group = unsafe { control.GetSessionIdentifier() }
                    .ok()
                    .and_then(owned_text)
                    .unwrap_or_default();
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                let Ok(level) = (unsafe { volume.GetMasterVolume() }) else {
                    continue;
                };
                found.push(Session {
                    key: key.clone(),
                    group,
                    pid,
                    volume: level,
                });
                volumes.insert(key, volume);
            }
        }
        let running = processes();
        found.retain(|session| {
            limits::may_attenuate(
                running
                    .as_ref()
                    .and_then(|known| known.executable(session.pid)),
            )
        });
        self.volumes = volumes;
        Ok((found, running))
    }

    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String> {
        let control = self
            .volumes
            .get(key)
            .ok_or_else(|| "the audio session has ended".to_string())?;
        unsafe { control.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null()) }
            .map_err(|error| error.to_string())
    }
}

fn form_factor(store: &IPropertyStore) -> &'static str {
    Variant::read(store, &PKEY_AudioEndpoint_FormFactor)
        .and_then(|value| value.number())
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| FORM_FACTORS.get(index).copied())
        .unwrap_or("unknown")
}

fn describe(device: &IMMDevice) -> Option<FormFactorEntry> {
    let flow = match unsafe { device.cast::<IMMEndpoint>().ok()?.GetDataFlow() }.ok()? {
        value if value == eRender => "render",
        value if value == eCapture => "capture",
        _ => return None,
    };
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let name = Variant::read(&store, &PKEY_Device_FriendlyName)?.text()?;
    Some(FormFactorEntry {
        name: name.chars().take(200).collect(),
        flow,
        factor: form_factor(&store),
    })
}

fn list_form_factors() -> Vec<FormFactorEntry> {
    let Some(_apartment) = Apartment::enter() else {
        return Vec::new();
    };
    let Some(devices) = enumerator() else {
        return Vec::new();
    };
    endpoints(&devices, eAll)
        .iter()
        .filter_map(describe)
        .collect()
}

pub struct Audio;

impl SystemAudioBackend for Audio {
    fn mixer(&self) -> Option<Box<dyn SessionManager>> {
        let apartment = Apartment::enter()?;
        Some(Box::new(WasapiSessions::new(apartment)))
    }

    fn form_factors(&self) -> Vec<FormFactorEntry> {
        list_form_factors()
    }
}
