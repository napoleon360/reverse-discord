use super::frame::{encode_video, fit, i420_len, Size, HEADER_LEN, I420_FORMAT, VIDEO_KIND};
use super::link::{Link, Outgoing, AUDIO_BACKLOG};
use super::server::{self, admits, presented_token, random_token, same_secret};
use super::sources::{self, shareable, WindowFacts};
use super::{CaptureRequest, Session, Target};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const STOP_BUDGET: Duration = Duration::from_secs(3);

fn size(width: u32, height: u32) -> Size {
    Size { width, height }
}

fn application() -> WindowFacts {
    WindowFacts {
        visible: true,
        title: "Bloc-notes".into(),
        class_name: "Notepad".into(),
        width: 1024,
        height: 768,
        process_id: 4242,
        ..Default::default()
    }
}

fn connect(port: u16, query: &str) -> Result<WebSocket<TcpStream>, String> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| error.to_string())?;
    let url = format!("ws://127.0.0.1:{port}{}{query}", server::CAPTURE_PATH);
    tungstenite::client(url, stream)
        .map(|(socket, _)| socket)
        .map_err(|error| error.to_string())
}

fn next_binary(socket: &mut WebSocket<TcpStream>) -> Option<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Binary(data)) => return Some(data.to_vec()),
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
    None
}

fn closed_soon(socket: &mut WebSocket<TcpStream>) -> bool {
    let deadline = Instant::now() + STOP_BUDGET;
    while Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Close(_)) | Err(_) => return true,
            Ok(_) => continue,
        }
    }
    false
}

fn refused(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&address, Duration::from_secs(3)).is_err()
}

fn primary_screen() -> String {
    sources::per_monitor_dpi();
    sources::monitors()
        .into_iter()
        .find(|monitor| monitor.primary)
        .or_else(|| sources::monitors().into_iter().next())
        .map(|monitor| monitor.device)
        .expect("a connected monitor")
}

fn video_header(message: &[u8]) -> Option<Size> {
    if message.len() < HEADER_LEN || message[0] != VIDEO_KIND || message[1] != I420_FORMAT {
        return None;
    }
    let found = size(
        u32::from(u16::from_le_bytes([message[2], message[3]])),
        u32::from(u16::from_le_bytes([message[4], message[5]])),
    );
    (message.len() == HEADER_LEN + i420_len(found)).then_some(found)
}

#[test]
fn fitting_keeps_the_aspect_ratio_even_sides_and_never_upscales() {
    assert_eq!(fit(size(2560, 1440), size(1920, 1080)), size(1920, 1080));
    assert_eq!(fit(size(1920, 1200), size(1280, 720)), size(1152, 720));
    assert_eq!(fit(size(3440, 1440), size(1920, 1080)), size(1920, 802));
    assert_eq!(fit(size(801, 601), size(1920, 1080)), size(800, 600));
    assert_eq!(fit(size(0, 0), size(1280, 720)), size(1280, 720));
}

#[test]
fn bgra_pixels_become_bt709_limited_i420() {
    let red = [0u8, 0, 255, 255];
    let white = [255u8, 255, 255, 255];
    let row = [red, red, white, white].concat();
    let pixels = [row.clone(), row].concat();
    let mut out = Vec::new();
    encode_video(&pixels, size(4, 2), 16, 77, &mut out);
    assert_eq!(video_header(&out), Some(size(4, 2)));
    assert_eq!(u64::from_le_bytes(out[8..16].try_into().unwrap()), 77);
    let planes = &out[HEADER_LEN..];
    assert_eq!(&planes[..8], &[63, 63, 235, 235, 63, 63, 235, 235]);
    assert_eq!(&planes[8..10], &[102, 128]);
    assert_eq!(&planes[10..12], &[240, 128]);
}

#[test]
fn the_newest_frame_supersedes_an_unsent_one_and_audio_stays_bounded() {
    let link = Link::default();
    link.offer_video(vec![1]);
    link.offer_video(vec![2]);
    assert_eq!(link.take_spare(), vec![1]);
    for index in 0..(AUDIO_BACKLOG + 5) {
        link.offer_audio(vec![index as u8]);
    }
    assert_eq!(link.next(Duration::ZERO), Outgoing::Audio(vec![5]));
    let mut audio = 1;
    while let Outgoing::Audio(_) = link.next(Duration::ZERO) {
        audio += 1;
    }
    assert_eq!(audio, AUDIO_BACKLOG);
    assert_eq!(link.dropped(), (1, 5));
    assert_eq!(link.next(Duration::from_millis(5)), Outgoing::Idle);
    link.halt();
    assert_eq!(link.next(Duration::from_secs(5)), Outgoing::Halted);
    assert!(!link.sleep(Duration::from_secs(5)));
}

#[test]
fn the_window_filter_keeps_only_shareable_application_windows() {
    let own = 99;
    assert!(shareable(&application(), own));
    let refused = [
        WindowFacts {
            visible: false,
            ..application()
        },
        WindowFacts {
            cloaked: true,
            ..application()
        },
        WindowFacts {
            title: "   ".into(),
            ..application()
        },
        WindowFacts {
            width: 0,
            ..application()
        },
        WindowFacts {
            height: 0,
            ..application()
        },
        WindowFacts {
            process_id: own,
            ..application()
        },
        WindowFacts {
            tool_window: true,
            ..application()
        },
        WindowFacts {
            owned: true,
            ..application()
        },
        WindowFacts {
            no_activate: true,
            ..application()
        },
        WindowFacts {
            class_name: "Shell_TrayWnd".into(),
            ..application()
        },
        WindowFacts {
            class_name: "Progman".into(),
            ..application()
        },
    ];
    for facts in &refused {
        assert!(!shareable(facts, own), "{facts:?}");
    }
    assert!(shareable(
        &WindowFacts {
            tool_window: true,
            app_window: true,
            ..application()
        },
        own
    ));
    assert!(shareable(
        &WindowFacts {
            minimized: true,
            ..application()
        },
        own
    ));
}

#[test]
fn enumeration_finds_a_screen_with_a_thumbnail_and_filters_windows() {
    let listed = sources::list().expect("capture sources");
    assert!(!listed.screens.is_empty());
    assert_eq!(
        listed
            .screens
            .iter()
            .filter(|screen| screen.primary)
            .count(),
        1
    );
    for (index, screen) in listed.screens.iter().enumerate() {
        assert!(screen.width > 0 && screen.height > 0);
        assert_eq!(
            screen.name,
            format!("Écran {} ({}×{})", index + 1, screen.width, screen.height)
        );
        let thumbnail = screen
            .thumbnail_data_url
            .as_deref()
            .expect("screen thumbnail");
        assert!(thumbnail.starts_with("data:image/jpeg;base64,"));
        assert!(thumbnail.len() > 200);
    }
    let own = sources::own_process();
    for window in &listed.windows {
        assert!(!window.title.trim().is_empty());
        assert!(window.width > 0 && window.height > 0);
        let raw: usize = window.id.parse().expect("numeric window id");
        let hwnd = windows::Win32::Foundation::HWND(raw as *mut std::ffi::c_void);
        assert_ne!(sources::process_of(hwnd), own);
        assert!(window
            .thumbnail_data_url
            .as_deref()
            .is_some_and(|url| url.starts_with("data:image/jpeg;base64,")));
    }
}

#[test]
fn tokens_are_random_and_compared_in_full() {
    let first = random_token().unwrap();
    let second = random_token().unwrap();
    assert_eq!(first.len(), 64);
    assert!(first.chars().all(|character| character.is_ascii_hexdigit()));
    assert_ne!(first, second);
    assert!(same_secret(&first, &first.clone()));
    assert!(!same_secret(&first, &second));
    assert!(!same_secret(&first, &first[..63]));
    let good = format!("/capture?token={first}");
    assert!(admits(&good, &first));
    assert_eq!(presented_token(&good), Some(first.as_str()));
    assert!(!admits(&format!("/other?token={first}"), &first));
    assert!(!admits("/capture", &first));
    assert!(!admits(&format!("/capture?token={}", &first[..32]), &first));
    assert!(!admits(&format!("/capture?token={second}"), &first));
}

#[test]
fn the_capture_socket_refuses_a_wrong_token_and_admits_the_right_one_once() {
    let link = Arc::new(Link::default());
    let endpoint = server::bind().expect("loopback listener");
    let port = endpoint.port;
    let token = endpoint.token.clone();
    let worker = server::serve(endpoint, Arc::clone(&link)).expect("socket thread");
    let wrong = connect(port, &format!("?token={}", "0".repeat(64)));
    assert!(wrong.is_err_and(|error| error.contains("403")));
    assert!(connect(port, "").is_err());
    let mut client = connect(port, &format!("?token={token}")).expect("admitted with the token");
    link.offer_video(vec![9, 8, 7]);
    assert_eq!(next_binary(&mut client), Some(vec![9, 8, 7]));
    assert!(refused(port));
    link.halt();
    let started = Instant::now();
    worker.join().expect("socket thread joined");
    assert!(started.elapsed() < STOP_BUDGET);
    assert!(closed_soon(&mut client));
}

fn start(capture_audio: bool) -> Session {
    Session::start(CaptureRequest {
        source_kind: "screen".into(),
        source_id: primary_screen(),
        target: Target::new(320, 180, 10),
        capture_audio,
    })
    .expect("native capture session")
}

#[test]
fn a_native_capture_streams_frames_and_stops_cleanly() {
    let session = start(false);
    let ticket = session.ticket().clone();
    assert_eq!(ticket.source_kind, "screen");
    assert!(ticket.width <= 320 && ticket.height <= 180);
    assert_eq!(ticket.audio, None);
    let mut client = connect(ticket.port, &format!("?token={}", ticket.token)).expect("admitted");
    let mut frames = 0;
    while frames < 3 {
        let message = next_binary(&mut client).expect("a video frame");
        let found = video_header(&message).expect("an I420 frame");
        assert!(found.width <= 320 && found.height <= 180 && found.width.is_multiple_of(2));
        frames += 1;
    }
    let started = Instant::now();
    session.stop();
    assert!(started.elapsed() < STOP_BUDGET);
    assert!(closed_soon(&mut client));
    assert!(refused(ticket.port));
}

#[test]
fn closing_the_socket_stops_the_capture() {
    let session = start(false);
    let ticket = session.ticket().clone();
    let mut client = connect(ticket.port, &format!("?token={}", ticket.token)).expect("admitted");
    assert!(next_binary(&mut client).is_some());
    client.close(None).expect("close frame");
    let _ = client.flush();
    drop(client);
    let deadline = Instant::now() + STOP_BUDGET;
    while session.running() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!session.running());
    let started = Instant::now();
    session.stop();
    assert!(started.elapsed() < STOP_BUDGET);
}

#[test]
fn an_unclaimed_session_stops_without_a_client_and_audio_follows() {
    let session = start(true);
    let ticket = session.ticket().clone();
    if let Some(audio) = ticket.audio {
        assert_eq!(audio.channels, 2);
        assert!(audio.sample_rate >= 8_000);
    }
    assert!(session.running());
    let started = Instant::now();
    session.stop();
    assert!(started.elapsed() < STOP_BUDGET);
    assert!(refused(ticket.port));
}

#[test]
fn a_minimized_window_is_replaced_by_its_icon_on_the_backdrop() {
    let canvas = super::gdi::Canvas::new(size(320, 180)).expect("surface");
    let desktop = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() };
    super::gdi::paint_icon(&canvas, desktop);
    let pixels = canvas.pixels();
    assert_eq!(&pixels[..3], &[0x31, 0x2d, 0x2b]);
    let stride = canvas.stride();
    let centre = 90 * stride + 160 * 4;
    let backdrop = [0x31u8, 0x2d, 0x2b];
    let drawn = (0..32).any(|offset| {
        let at = centre - 64 + offset * 4;
        pixels[at..at + 3] != backdrop
    });
    assert!(drawn);
}
