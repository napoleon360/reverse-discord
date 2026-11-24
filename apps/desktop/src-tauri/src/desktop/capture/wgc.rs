use super::frame::{Picture, Size};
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
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIFactory1,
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
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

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
}

impl WgcCapture {
    pub fn open(source: &Source, period: Duration) -> Result<WgcCapture, String> {
        if !supported() {
            return Err("Windows Graphics Capture is not supported".into());
        }
        let item = capture_item(source)?;
        let (device, context) = device_on(monitor_of(source))?;
        let dxgi: IDXGIDevice = device.cast().map_err(text)?;
        let rt_device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .and_then(|inspectable| inspectable.cast())
            .map_err(text)?;
        let pool_size = item.Size().map_err(text)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &rt_device,
            PIXEL_FORMAT,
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
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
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
                .Recreate(&self.rt_device, PIXEL_FORMAT, POOL_BUFFERS, content)
                .map_err(text)?;
            self.pool_size = content;
        }
        Ok(self.fresh)
    }

    pub fn read<T>(
        &self,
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
        let waited = started.elapsed();
        let stride = mapped.RowPitch as usize;
        let length = stride * (size.height as usize - 1) + size.width as usize * 4;
        let pixels = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), length) };
        let result = use_pixels(Picture {
            pixels,
            size: *size,
            stride,
        });
        unsafe { self.context.Unmap(texture, 0) };
        Ok((result, waited))
    }
}

impl Drop for WgcCapture {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
