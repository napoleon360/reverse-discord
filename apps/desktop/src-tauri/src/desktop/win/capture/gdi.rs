use super::frame::{fit, Size};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject,
    FillRect, GdiFlush, GetDC, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode,
    StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HALFTONE,
    HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetClassLongPtrW, GetCursorInfo, GetIconInfo, GetWindowRect, IsHungAppWindow,
    IsIconic, IsWindow, LoadIconW, SendMessageTimeoutW, CURSORINFO, CURSOR_SHOWING, DI_NORMAL,
    GCLP_HICON, HICON, ICONINFO, ICON_BIG, IDI_APPLICATION, PW_RENDERFULLCONTENT, SMTO_ABORTIFHUNG,
    WM_GETICON,
};

pub const THUMBNAIL: Size = Size {
    width: 320,
    height: 180,
};
const THUMBNAIL_QUALITY: u8 = 72;
const ICON_SIDE: i32 = 64;
const ICON_BACKDROP: u32 = 0x0031_2d2b;
const ICON_TIMEOUT_MS: u32 = 60;

pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    size: Size,
}

impl Canvas {
    pub fn new(size: Size) -> Result<Canvas, String> {
        let width = i32::try_from(size.width).map_err(|error| error.to_string())?;
        let height = i32::try_from(size.height).map_err(|error| error.to_string())?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) if !bits.is_null() => bitmap,
                Ok(bitmap) => {
                    let _ = DeleteObject(bitmap.into());
                    let _ = DeleteDC(dc);
                    return Err("CreateDIBSection returned no pixels".into());
                }
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error.to_string());
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            SetStretchBltMode(dc, HALFTONE);
            let _ = SetBrushOrgEx(dc, 0, 0, None);
            Ok(Canvas {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                size,
            })
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn stride(&self) -> usize {
        self.size.width as usize * 4
    }

    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, self.stride() * self.size.height as usize)
        }
    }

    fn fill(&self, color: u32) {
        let area = RECT {
            left: 0,
            top: 0,
            right: self.size.width as i32,
            bottom: self.size.height as i32,
        };
        unsafe {
            let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(color));
            FillRect(self.dc, &area, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    fn rgb(&self) -> Vec<u8> {
        self.pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
            .collect()
    }

    pub fn jpeg_data_url(&self) -> Result<String, String> {
        let mut encoded = Vec::new();
        JpegEncoder::new_with_quality(&mut encoded, THUMBNAIL_QUALITY)
            .encode(
                &self.rgb(),
                self.size.width,
                self.size.height,
                ExtendedColorType::Rgb8,
            )
            .map_err(|error| error.to_string())?;
        Ok(format!(
            "data:image/jpeg;base64,{}",
            STANDARD.encode(encoded)
        ))
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub fn width_of(rect: &RECT) -> u32 {
    (rect.right - rect.left).max(0) as u32
}

pub fn height_of(rect: &RECT) -> u32 {
    (rect.bottom - rect.top).max(0) as u32
}

fn size_of_rect(rect: &RECT) -> Size {
    Size {
        width: width_of(rect),
        height: height_of(rect),
    }
}

fn draw_cursor(canvas: &Canvas, origin: &RECT) {
    let source = size_of_rect(origin);
    if source.width == 0 || source.height == 0 {
        return;
    }
    unsafe {
        let mut info = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut info).is_err()
            || info.flags != CURSOR_SHOWING
            || info.hCursor.is_invalid()
        {
            return;
        }
        let point = info.ptScreenPos;
        if point.x < origin.left
            || point.x >= origin.right
            || point.y < origin.top
            || point.y >= origin.bottom
        {
            return;
        }
        let icon = HICON(info.hCursor.0);
        let mut details = ICONINFO::default();
        let (hot_x, hot_y) = if GetIconInfo(icon, &mut details).is_ok() {
            if !details.hbmMask.is_invalid() {
                let _ = DeleteObject(details.hbmMask.into());
            }
            if !details.hbmColor.is_invalid() {
                let _ = DeleteObject(details.hbmColor.into());
            }
            (details.xHotspot as i32, details.yHotspot as i32)
        } else {
            (0, 0)
        };
        let scale_x = f64::from(canvas.size.width) / f64::from(source.width);
        let scale_y = f64::from(canvas.size.height) / f64::from(source.height);
        let x = (f64::from(point.x - origin.left) * scale_x) as i32 - hot_x;
        let y = (f64::from(point.y - origin.top) * scale_y) as i32 - hot_y;
        let _ = DrawIconEx(canvas.dc, x, y, icon, 0, 0, 0, None, DI_NORMAL);
    }
}

fn copy_into(
    canvas: &Canvas,
    source: HDC,
    area: &RECT,
    flags: windows::Win32::Graphics::Gdi::ROP_CODE,
) -> Result<(), String> {
    let wanted = canvas.size;
    let width = width_of(area) as i32;
    let height = height_of(area) as i32;
    unsafe {
        if wanted.width as i32 == width && wanted.height as i32 == height {
            BitBlt(
                canvas.dc,
                0,
                0,
                width,
                height,
                Some(source),
                area.left,
                area.top,
                flags,
            )
            .map_err(|error| error.to_string())
        } else if StretchBlt(
            canvas.dc,
            0,
            0,
            wanted.width as i32,
            wanted.height as i32,
            Some(source),
            area.left,
            area.top,
            width,
            height,
            flags,
        )
        .as_bool()
        {
            Ok(())
        } else {
            Err("StretchBlt failed".into())
        }
    }
}

pub fn grab_screen(area: &RECT, canvas: &Canvas) -> Result<(), String> {
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err("GetDC failed".into());
        }
        let copied = copy_into(canvas, screen, area, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, screen);
        copied?;
    }
    draw_cursor(canvas, area);
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum WindowShot {
    Taken,
    Hidden,
    Gone,
}

pub fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    (width_of(&rect) > 0 && height_of(&rect) > 0).then_some(rect)
}

pub fn visible_bounds(hwnd: HWND) -> Option<RECT> {
    let outer = window_rect(hwnd)?;
    let mut bounds = RECT::default();
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    };
    let inside = read.is_ok()
        && bounds.left >= outer.left
        && bounds.top >= outer.top
        && bounds.right <= outer.right
        && bounds.bottom <= outer.bottom
        && width_of(&bounds) > 0
        && height_of(&bounds) > 0;
    Some(if inside { bounds } else { outer })
}

pub fn alive(hwnd: HWND) -> bool {
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

pub fn minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

pub struct WindowGrabber {
    hwnd: HWND,
    scratch: Option<Canvas>,
}

impl WindowGrabber {
    pub fn new(hwnd: HWND) -> WindowGrabber {
        WindowGrabber {
            hwnd,
            scratch: None,
        }
    }

    pub fn grab(&mut self, canvas: &Canvas) -> Result<WindowShot, String> {
        if !alive(self.hwnd) {
            return Ok(WindowShot::Gone);
        }
        if minimized(self.hwnd) || unsafe { IsHungAppWindow(self.hwnd).as_bool() } {
            return Ok(WindowShot::Hidden);
        }
        let Some(outer) = window_rect(self.hwnd) else {
            return Ok(WindowShot::Hidden);
        };
        let bounds = visible_bounds(self.hwnd).unwrap_or(outer);
        let full = size_of_rect(&outer);
        if self.scratch.as_ref().map(Canvas::size) != Some(full) {
            self.scratch = Some(Canvas::new(full)?);
        }
        let Some(scratch) = self.scratch.as_ref() else {
            return Ok(WindowShot::Hidden);
        };
        let printed = unsafe {
            PrintWindow(
                self.hwnd,
                scratch.dc,
                PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT),
            )
            .as_bool()
        };
        if !printed {
            return Ok(WindowShot::Hidden);
        }
        let local = RECT {
            left: bounds.left - outer.left,
            top: bounds.top - outer.top,
            right: bounds.right - outer.left,
            bottom: bounds.bottom - outer.top,
        };
        copy_into(canvas, scratch.dc, &local, SRCCOPY)?;
        draw_cursor(canvas, &bounds);
        Ok(WindowShot::Taken)
    }
}

fn window_icon(hwnd: HWND) -> HICON {
    unsafe {
        let mut result = 0usize;
        let answered = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ICON_TIMEOUT_MS,
            Some(&mut result),
        );
        if answered.0 != 0 && result != 0 {
            return HICON(result as *mut c_void);
        }
        let class_icon = GetClassLongPtrW(hwnd, GCLP_HICON);
        if class_icon != 0 {
            return HICON(class_icon as *mut c_void);
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub fn paint_icon(canvas: &Canvas, hwnd: HWND) {
    canvas.fill(ICON_BACKDROP);
    let icon = window_icon(hwnd);
    if icon.is_invalid() {
        return;
    }
    let side = ICON_SIDE.min(canvas.size.height as i32 / 2).max(16);
    let x = (canvas.size.width as i32 - side) / 2;
    let y = (canvas.size.height as i32 - side) / 2;
    unsafe {
        let _ = DrawIconEx(canvas.dc, x, y, icon, side, side, 0, None, DI_NORMAL);
    }
}

pub fn icon_thumbnail(hwnd: HWND) -> Result<String, String> {
    let canvas = Canvas::new(THUMBNAIL)?;
    paint_icon(&canvas, hwnd);
    canvas.jpeg_data_url()
}

pub fn screen_thumbnail(area: &RECT) -> Result<String, String> {
    let canvas = Canvas::new(fit(size_of_rect(area), THUMBNAIL))?;
    grab_screen(area, &canvas)?;
    canvas.jpeg_data_url()
}

pub fn window_thumbnail(hwnd: HWND) -> Result<String, String> {
    if minimized(hwnd) || unsafe { IsHungAppWindow(hwnd).as_bool() } {
        return icon_thumbnail(hwnd);
    }
    let Some(bounds) = visible_bounds(hwnd) else {
        return icon_thumbnail(hwnd);
    };
    let canvas = Canvas::new(fit(size_of_rect(&bounds), THUMBNAIL))?;
    let mut grabber = WindowGrabber::new(hwnd);
    match grabber.grab(&canvas)? {
        WindowShot::Taken => canvas.jpeg_data_url(),
        WindowShot::Hidden | WindowShot::Gone => icon_thumbnail(hwnd),
    }
}
