use super::link::SlotMemory;
use super::SharedPlan;
use crate::desktop::MAIN_WINDOW;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use tauri::webview::PlatformWebview;
use tauri::{AppHandle, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment12, ICoreWebView2SharedBuffer, ICoreWebView2_17,
    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
};
use windows::core::{Interface, PCWSTR};

const PROVISION_TIMEOUT: Duration = Duration::from_secs(3);

thread_local! {
    static POSTED: RefCell<HashMap<u16, Vec<ICoreWebView2SharedBuffer>>> = RefCell::new(HashMap::new());
}

fn text(error: windows::core::Error) -> String {
    error.to_string()
}

fn close_all(buffers: Vec<ICoreWebView2SharedBuffer>) {
    for buffer in buffers {
        unsafe {
            let _ = buffer.Close();
        }
    }
}

fn announcement(tag: u16, slot: usize) -> Vec<u16> {
    format!("{{\"rcord_capture\":{tag},\"slot\":{slot}}}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

fn post(
    webview: &PlatformWebview,
    count: usize,
    length: usize,
    tag: u16,
) -> Result<Vec<SlotMemory>, String> {
    let environment: ICoreWebView2Environment12 = webview.environment().cast().map_err(text)?;
    let core: ICoreWebView2_17 = unsafe { webview.controller().CoreWebView2() }
        .and_then(|core| core.cast())
        .map_err(text)?;
    let mut made: Vec<ICoreWebView2SharedBuffer> = Vec::new();
    let mut memory = Vec::new();
    for slot in 0..count {
        let created = unsafe { environment.CreateSharedBuffer(length as u64) }.and_then(|buffer| {
            let mut address = std::ptr::null_mut();
            unsafe { buffer.Buffer(&mut address)? };
            let note = announcement(tag, slot);
            unsafe {
                core.PostSharedBufferToScript(
                    &buffer,
                    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
                    PCWSTR(note.as_ptr()),
                )?;
            }
            Ok((buffer, address))
        });
        match created {
            Ok((buffer, address)) if !address.is_null() => {
                memory.push(SlotMemory {
                    address: address as usize,
                    length,
                });
                made.push(buffer);
            }
            Ok((buffer, _)) => {
                made.push(buffer);
                close_all(made);
                return Err("shared buffer without memory".into());
            }
            Err(error) => {
                close_all(made);
                return Err(text(error));
            }
        }
    }
    POSTED.with(|posted| {
        if let Some(previous) = posted.borrow_mut().insert(tag, made) {
            close_all(previous);
        }
    });
    Ok(memory)
}

fn browser_process(webview: &PlatformWebview) -> Option<u32> {
    let mut process = 0u32;
    let core = unsafe { webview.controller().CoreWebView2() }.ok()?;
    unsafe { core.BrowserProcessId(&mut process) }.ok()?;
    (process != 0).then_some(process)
}

pub fn engine_process(app: &AppHandle) -> Option<u32> {
    let window = app.get_webview_window(MAIN_WINDOW)?;
    let (sender, receiver) = mpsc::channel();
    window
        .with_webview(move |webview| {
            let _ = sender.send(browser_process(&webview));
        })
        .ok()?;
    receiver.recv_timeout(PROVISION_TIMEOUT).ok().flatten()
}

fn release(app: &AppHandle, tag: u16) {
    let _ = app.run_on_main_thread(move || {
        POSTED.with(|posted| {
            if let Some(buffers) = posted.borrow_mut().remove(&tag) {
                close_all(buffers);
            }
        });
    });
}

pub fn provision(app: &AppHandle, count: usize, length: usize, tag: u16) -> Option<SharedPlan> {
    let window = app.get_webview_window(MAIN_WINDOW)?;
    let (sender, receiver) = mpsc::channel();
    window
        .with_webview(move |webview| {
            let _ = sender.send(post(&webview, count, length, tag));
        })
        .ok()?;
    match receiver.recv_timeout(PROVISION_TIMEOUT) {
        Ok(Ok(slots)) => {
            let handle = app.clone();
            Some(SharedPlan {
                slots,
                release: Box::new(move || release(&handle, tag)),
            })
        }
        Ok(Err(error)) => {
            tracing::warn!(
                "shared capture buffers unavailable, frames go through the socket: {error}"
            );
            None
        }
        Err(_) => {
            tracing::warn!("shared capture buffers timed out, frames go through the socket");
            release(app, tag);
            None
        }
    }
}
