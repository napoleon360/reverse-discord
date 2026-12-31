use super::frame::{Picture, Size};
use super::hdr::{HdrDisplay, ToneCurve, SCRGB_WHITE_NITS};
use super::sources::Source;
use super::timing::Signal;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{factory, Interface};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
    GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIFactory1, IDXGIOutput6,
};
use windows::Win32::Graphics::Gdi::{
    MonitorFromRect, MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

const POOL_BUFFERS: i32 = 2;
const SDR_PIXELS: (DirectXPixelFormat, DXGI_FORMAT) = (
    DirectXPixelFormat::B8G8R8A8UIntNormalized,
    DXGI_FORMAT_B8G8R8A8_UNORM,
);
const HDR_PIXELS: (DirectXPixelFormat, DXGI_FORMAT) = (
    DirectXPixelFormat::R16G16B16A16Float,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
);
const SDR_WHITE_LEVEL_UNIT: f32 = 1000.0;

pub struct Apartment(bool);

fn keep_multithreaded_apartment() {
    static KEPT: OnceLock<bool> = OnceLock::new();
    KEPT.get_or_init(|| unsafe { CoIncrementMTAUsage() }.is_ok());
}

impl Apartment {
    pub fn enter() -> Apartment {
        keep_multithreaded_apartment();
        Apartment(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

fn supported() -> bool {
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

fn request_borderless() {
    static REQUESTED: OnceLock<()> = OnceLock::new();
    REQUESTED.get_or_init(|| {
        let _ = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
            .and_then(|request| request.join());
    });
}

fn text(error: windows::core::Error) -> String {
    error.to_string()
}

fn monitor_of(source: &Source) -> HMONITOR {
    unsafe {
        match source {
            Source::Screen { area } => MonitorFromRect(area, MONITOR_DEFAULTTONEAREST),
            Source::Window { hwnd, .. } => MonitorFromWindow(*hwnd, MONITOR_DEFAULTTONEAREST),
        }
    }
}

fn adapter_for(monitor: HMONITOR) -> Option<IDXGIAdapter> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    for index in 0.. {
        let adapter = unsafe { factory.EnumAdapters1(index) }.ok()?;
        for output in 0.. {
            let Ok(found) = (unsafe { adapter.EnumOutputs(output) }) else {
                break;
            };
            if unsafe { found.GetDesc() }.is_ok_and(|description| description.Monitor == monitor) {
                return adapter.cast().ok();
            }
        }
    }
    None
}

fn device_name(name: &[u16; 32]) -> &[u16] {
    let end = name
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(name.len());
    &name[..end]
}

fn sdr_white_nits(gdi_name: &[u16; 32]) -> Option<f32> {
    let mut path_count = 0u32;
    let mut mode_count = 0u32;
    let sized = unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    };
    if sized != ERROR_SUCCESS {
        return None;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    let queried = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    };
    if queried != ERROR_SUCCESS {
        return None;
    }
    paths.truncate(path_count as usize);
    for path in &paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            viewGdiDeviceName: [0; 32],
        };
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0
            || device_name(&source.viewGdiDeviceName) != device_name(gdi_name)
        {
            continue;
        }
        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            SDRWhiteLevel: 0,
        };
        if unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } != 0 {
            return None;
        }
        return Some(white.SDRWhiteLevel as f32 / SDR_WHITE_LEVEL_UNIT * SCRGB_WHITE_NITS);
    }
    None
}

fn hdr_display(monitor: HMONITOR) -> Option<HdrDisplay> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    for index in 0.. {
        let adapter = unsafe { factory.EnumAdapters1(index) }.ok()?;
        for output in 0.. {
            let Ok(found) = (unsafe { adapter.EnumOutputs(output) }) else {
                break;
            };
            let Ok(described) = found
                .cast::<IDXGIOutput6>()
                .and_then(|advanced| unsafe { advanced.GetDesc1() })
            else {
                continue;
            };
            if described.Monitor != monitor {
                continue;
            }
            if described.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 {
                return None;
            }
            let white = sdr_white_nits(&described.DeviceName).unwrap_or(SCRGB_WHITE_NITS);
            return Some(HdrDisplay::new(white, described.MaxLuminance));
        }
    }
    None
}

fn create_device(
    adapter: Option<&IDXGIAdapter>,
) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let mut device = None;
    let mut context = None;
    let driver = if adapter.is_some() {
        D3D_DRIVER_TYPE_UNKNOWN
    } else {
        D3D_DRIVER_TYPE_HARDWARE
    };
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .map_err(text)?;
    }
    match (device, context) {
        (Some(device), Some(context)) => Ok((device, context)),
        _ => Err("D3D11CreateDevice returned no device".into()),
    }
}

fn device_on(monitor: HMONITOR) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let adapter = adapter_for(monitor);
    let created = match adapter.as_ref() {
        Some(owner) => create_device(Some(owner)).or_else(|_| create_device(None)),
        None => create_device(None),
    }?;
    if let Ok(guard) = created.0.cast::<ID3D11Multithread>() {
        unsafe {
            let _ = guard.SetMultithreadProtected(true);
        }
    }
    Ok(created)
}

fn capture_item(source: &Source) -> Result<GraphicsCaptureItem, String> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(text)?;
    unsafe {
        match source {
            Source::Screen { .. } => interop.CreateForMonitor(monitor_of(source)),
            Source::Window { hwnd, .. } => interop.CreateForWindow(*hwnd),
        }
    }
    .map_err(text)
}

fn interval(period: Duration) -> TimeSpan {
    TimeSpan {
        Duration: (period.as_nanos() / 100).min(i64::MAX as u128) as i64,
    }
}

fn extent(size: SizeInt32) -> Size {
    Size {
        width: size.Width.max(0) as u32,
        height: size.Height.max(0) as u32,
    }
}

pub struct WgcCapture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    rt_device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrived: Arc<Signal>,
    token: i64,
    pool_size: SizeInt32,
    staging: Option<(ID3D11Texture2D, Size)>,
    fresh: bool,
    tone: Option<(ToneCurve, Vec<u8>)>,
}

impl WgcCapture {
    pub fn open(source: &Source, period: Duration) -> Result<WgcCapture, String> {
        if !supported() {
            return Err("Windows Graphics Capture is not supported".into());
        }
        let item = capture_item(source)?;
        let (device, context) = device_on(monitor_of(source))?;
        let tone =
            hdr_display(monitor_of(source)).map(|display| (ToneCurve::new(display), Vec::new()));
        let (pixel_format, _) = if tone.is_some() {
            HDR_PIXELS
        } else {
            SDR_PIXELS
        };
        let dxgi: IDXGIDevice = device.cast().map_err(text)?;
        let rt_device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .and_then(|inspectable| inspectable.cast())
            .map_err(text)?;
        let pool_size = item.Size().map_err(text)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &rt_device,
            pixel_format,
            POOL_BUFFERS,
            pool_size,
        )
        .map_err(text)?;
        let arrived = Arc::new(Signal::new()?);
        let raised = Arc::clone(&arrived);
        let token = pool
            .FrameArrived(&TypedEventHandler::new(move |_, _| {
                raised.raise();
                Ok(())
            }))
            .map_err(text)?;
        let session = pool.CreateCaptureSession(&item).map_err(text)?;
        let _ = session.SetIsCursorCaptureEnabled(true);
        request_borderless();
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(interval(period));
        session.StartCapture().map_err(text)?;
        Ok(WgcCapture {
            device,
            context,
            rt_device,
            pool,
            session,
            arrived,
            token,
            pool_size,
            staging: None,
            fresh: false,
            tone,
        })
    }

    pub fn signal(&self) -> &Signal {
        &self.arrived
    }

    pub fn retime(&self, period: Duration) {
        let _ = self.session.SetMinUpdateInterval(interval(period));
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn filled(&self) -> bool {
        self.staging.is_some()
    }

    pub fn consumed(&mut self) {
        self.fresh = false;
    }

    fn pixels(&self) -> (DirectXPixelFormat, DXGI_FORMAT) {
        if self.tone.is_some() {
            HDR_PIXELS
        } else {
            SDR_PIXELS
        }
    }

    fn staging_for(&mut self, size: Size) -> Result<ID3D11Texture2D, String> {
        if let Some((texture, current)) = &self.staging {
            if *current == size {
                return Ok(texture.clone());
            }
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: size.width,
            Height: size.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: self.pixels().1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&description, None, Some(&mut texture))
        }
        .map_err(text)?;
        let texture = texture.ok_or("CreateTexture2D returned no texture")?;
        self.staging = Some((texture.clone(), size));
        Ok(texture)
    }

    pub fn drain(&mut self) -> Result<bool, String> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(previous) = newest.replace(frame) {
                let _ = previous.Close();
            }
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let content = frame.ContentSize().map_err(text)?;
        let surface = frame.Surface().map_err(text)?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(text)?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }.map_err(text)?;
        let mut description = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut description) };
        let copied = Size {
            width: extent(content).width.min(description.Width),
            height: extent(content).height.min(description.Height),
        };
        if copied.width >= 2 && copied.height >= 2 {
            let staging = self.staging_for(copied)?;
            let region = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: copied.width,
                bottom: copied.height,
                back: 1,
            };
            unsafe {
                self.context.CopySubresourceRegion(
                    &staging,
                    0,
                    0,
                    0,
                    0,
                    &texture,
                    0,
                    Some(&region),
                );
            }
            self.fresh = true;
        }
        let _ = frame.Close();
        let resized =
            content.Width != self.pool_size.Width || content.Height != self.pool_size.Height;
        if resized && content.Width > 0 && content.Height > 0 {
            self.pool
                .Recreate(&self.rt_device, self.pixels().0, POOL_BUFFERS, content)
                .map_err(text)?;
            self.pool_size = content;
        }
        Ok(self.fresh)
    }

    pub fn read<T>(
        &mut self,
        use_pixels: impl FnOnce(Picture<'_>) -> T,
    ) -> Result<(T, Duration), String> {
        let (texture, size) = self.staging.as_ref().ok_or("nothing captured yet")?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let started = Instant::now();
        unsafe {
            self.context
                .Map(texture, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(text)?;
        }
        let stride = mapped.RowPitch as usize;
        let texel = if self.tone.is_some() { 8 } else { 4 };
        let length = stride * (size.height as usize - 1) + size.width as usize * texel;
        let pixels = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), length) };
        match self.tone.as_mut() {
            Some((curve, converted)) => {
                let picture = curve.convert(pixels, *size, stride, converted);
                unsafe { self.context.Unmap(texture, 0) };
                let waited = started.elapsed();
                Ok((use_pixels(picture), waited))
            }
            None => {
                let waited = started.elapsed();
                let result = use_pixels(Picture {
                    pixels,
                    size: *size,
                    stride,
                });
                unsafe { self.context.Unmap(texture, 0) };
                Ok((result, waited))
            }
        }
    }
}

impl Drop for WgcCapture {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
