use super::audio::AudioScope;
use super::frame::{
    encode_video, fit, i420_len, Converter, Picture, Size, HEADER_LEN, I420_FORMAT, VIDEO_KIND,
};
use super::hdr::{
    half_to_f32, tone_map, HdrDisplay, ToneCurve, SCRGB_WHITE_NITS, SDR_WHITE_MAX_NITS,
};
use super::link::{
    Link, Outgoing, SlotMemory, AUDIO_BACKLOG, CREDIT_WINDOW, SHARED_SLOTS, SPARES_KEPT,
};
use super::programs::{plain_class, read_programs, Programs};
use super::server::{
    self, admits, client_frames, frame_header, presented_token, random_token, same_secret,
    ClientFrame,
};
use super::sources::{self, shareable, Source, WindowFacts};
use super::timing::Pacer;
use super::{audio_scope, Backend, CaptureRequest, Provision, Session, SharedPlan, Target};
use crate::audio_issue::AudioIssue;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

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

fn acknowledge(socket: &mut WebSocket<TcpStream>) {
    socket
        .send(Message::text("1"))
        .expect("acknowledgement sent");
}

fn silent_for(socket: &mut WebSocket<TcpStream>, quiet: Duration) -> bool {
    socket
        .get_ref()
        .set_read_timeout(Some(quiet))
        .expect("short read timeout");
    let silent = loop {
        match socket.read() {
            Ok(Message::Binary(_)) => break false,
            Ok(_) => continue,
            Err(_) => break true,
        }
    };
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout restored");
    silent
}

fn masked(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mask = [0x37u8, 0xfa, 0x21, 0x3d];
    let mut frame = vec![0x80 | opcode, 0x80 | payload.len() as u8];
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    frame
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
fn the_fused_conversion_matches_the_reference_formulas_on_every_pixel() {
    let size = size(6, 4);
    let mut pixels = Vec::new();
    for index in 0..(6 * 4) {
        let value = (index * 37 % 256) as u8;
        pixels.extend_from_slice(&[value, 255 - value, (value / 2) + 40, 255]);
    }
    let mut out = Vec::new();
    encode_video(&pixels, size, 24, 5, &mut out);
    let planes = &out[HEADER_LEN..];
    let reference = |b: i32, g: i32, r: i32| {
        (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16).clamp(16, 235) as u8
    };
    for row in 0..4 {
        for column in 0..6 {
            let at = (row * 6 + column) * 4;
            let expected = reference(
                i32::from(pixels[at]),
                i32::from(pixels[at + 1]),
                i32::from(pixels[at + 2]),
            );
            assert_eq!(planes[row * 6 + column], expected, "luma {row} {column}");
        }
    }
    let first_blue = planes[24];
    let average = |offsets: [usize; 4], channel: usize| {
        (offsets
            .iter()
            .map(|offset| i32::from(pixels[offset * 4 + channel]))
            .sum::<i32>()
            + 2)
            >> 2
    };
    let block = [0, 1, 6, 7];
    let (blue, green, red) = (average(block, 0), average(block, 1), average(block, 2));
    assert_eq!(
        first_blue,
        (((-26 * red - 86 * green + 112 * blue + 128) >> 8) + 128).clamp(16, 240) as u8
    );
    assert_eq!(
        planes[24 + 6],
        (((112 * red - 102 * green - 10 * blue + 128) >> 8) + 128).clamp(16, 240) as u8
    );
    let reused = out.as_ptr();
    encode_video(&pixels, size, 24, 6, &mut out);
    assert_eq!(out.as_ptr(), reused);
    assert_eq!(u64::from_le_bytes(out[8..16].try_into().unwrap()), 6);
}

#[test]
fn the_converter_keeps_same_size_frames_and_halves_by_box_averaging() {
    let quadrants = |width: usize, height: usize| {
        let mut pixels = Vec::new();
        for row in 0..height {
            for column in 0..width {
                let colour: [u8; 4] = match (row < height / 2, column < width / 2) {
                    (true, true) => [0, 0, 255, 255],
                    (true, false) => [0, 255, 0, 255],
                    (false, true) => [255, 0, 0, 255],
                    (false, false) => [255, 255, 255, 255],
                };
                pixels.extend_from_slice(&colour);
            }
        }
        pixels
    };
    let mut converter = Converter::default();
    let small = quadrants(4, 4);
    let mut direct = Vec::new();
    encode_video(&small, size(4, 4), 16, 3, &mut direct);
    let mut same = Vec::new();
    converter.encode(
        Picture {
            pixels: &small,
            size: size(4, 4),
            stride: 16,
        },
        size(4, 4),
        3,
        &mut same,
    );
    assert_eq!(same, direct);
    let large = quadrants(8, 8);
    let mut halved = Vec::new();
    converter.encode(
        Picture {
            pixels: &large,
            size: size(8, 8),
            stride: 32,
        },
        size(4, 4),
        3,
        &mut halved,
    );
    assert_eq!(video_header(&halved), Some(size(4, 4)));
    assert_eq!(halved, direct);
    let mut uniform = vec![0u8; 10 * 6 * 4];
    for pixel in uniform.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[40, 120, 200, 255]);
    }
    let mut scaled = Vec::new();
    converter.encode(
        Picture {
            pixels: &uniform,
            size: size(10, 6),
            stride: 40,
        },
        size(6, 4),
        0,
        &mut scaled,
    );
    let mut reference = Vec::new();
    encode_video(&uniform[..6 * 4 * 4], size(6, 4), 24, 0, &mut reference);
    assert_eq!(scaled, reference);
}

#[test]
fn the_pacer_caps_a_fast_screen_to_the_target_and_keeps_a_slow_one_whole() {
    let start = Instant::now();
    let mut pacer = Pacer::new(60);
    let mut emitted = 0;
    for tick in 0..239u32 {
        let now = start + Duration::from_secs_f64(f64::from(tick) / 239.0);
        if pacer.ready(now) {
            pacer.emitted(now);
            emitted += 1;
        }
    }
    assert!(
        (59..=61).contains(&emitted),
        "{emitted} frames from a 239 Hz screen"
    );
    let mut pacer = Pacer::new(60);
    let mut kept = 0;
    for tick in 0..60u32 {
        let jitter = if tick % 2 == 0 { 0.0015 } else { -0.0015 };
        let now = start + Duration::from_secs_f64(f64::from(tick) / 60.0 + jitter);
        if pacer.ready(now) {
            pacer.emitted(now);
            kept += 1;
        }
    }
    assert_eq!(kept, 60);
    let mut pacer = Pacer::new(30);
    pacer.emitted(start);
    assert!(!pacer.ready(start + Duration::from_millis(10)));
    assert!(pacer.wait(start).as_millis() >= 20);
    let late = start + Duration::from_secs(2);
    assert!(pacer.ready(late));
    pacer.emitted(late);
    assert!(!pacer.ready(late + Duration::from_millis(5)));
    pacer.retime(60);
    assert!(pacer.ready(late + Duration::from_millis(5)));
}

#[test]
fn the_credit_window_holds_video_until_the_client_acknowledges_and_recycles_buffers() {
    let link = Link::default();
    for index in 0..CREDIT_WINDOW {
        link.offer_video(vec![index as u8; 4]);
        assert_eq!(
            link.next(Duration::ZERO),
            Outgoing::Video(vec![index as u8; 4])
        );
    }
    link.offer_video(vec![7; 4]);
    link.offer_video(vec![8; 4]);
    assert_eq!(link.next(Duration::from_millis(20)), Outgoing::Idle);
    link.acknowledge(None);
    assert_eq!(link.next(Duration::ZERO), Outgoing::Video(vec![8; 4]));
    assert_eq!(link.take_spare(), vec![7; 4]);
    for _ in 0..(SPARES_KEPT + 2) {
        link.recycle(Vec::with_capacity(64));
    }
    let mut kept = 0;
    while link.take_spare().capacity() == 64 {
        kept += 1;
    }
    assert_eq!(kept, SPARES_KEPT);
    assert_eq!(link.dropped(), (1, 0));
}

#[test]
fn client_frames_are_read_as_credits_and_closes_and_headers_follow_rfc_6455() {
    let mut stream = masked(0x1, b"1");
    stream.extend(masked(0x2, &[1]));
    stream.extend(masked(0xA, b""));
    stream.extend(masked(0x8, &[0x03, 0xE8]));
    let partial = masked(0x1, b"1");
    stream.extend_from_slice(&partial[..3]);
    let (frames, consumed) = client_frames(&stream);
    assert_eq!(
        frames,
        vec![
            ClientFrame::Credit(None),
            ClientFrame::Credit(None),
            ClientFrame::Control,
            ClientFrame::Close
        ]
    );
    assert_eq!(consumed, stream.len() - 3);
    let (slots, _) =
        client_frames(&[masked(0x1, b"s2"), masked(0x1, b"s"), masked(0x1, b"sx1")].concat());
    assert_eq!(
        slots,
        vec![
            ClientFrame::Credit(Some(2)),
            ClientFrame::Credit(None),
            ClientFrame::Credit(None)
        ]
    );
    assert_eq!(
        client_frames(&[0x81, 0x01, b'1']).0,
        vec![ClientFrame::Invalid]
    );
    assert_eq!(
        client_frames(&[0x82, 0xFE, 0x01, 0x00]).0,
        vec![ClientFrame::Invalid]
    );
    assert_eq!(frame_header(0x2, 5).0[..2], [0x82, 5]);
    let (medium, used) = frame_header(0x2, 300);
    assert_eq!(&medium[..used], &[0x82, 126, 0x01, 0x2c]);
    let (large, used) = frame_header(0x2, 3_110_400);
    assert_eq!(
        &large[..used],
        &[0x82, 127, 0, 0, 0, 0, 0, 0x2f, 0x76, 0x00]
    );
}

fn memory_of(arena: &mut [Vec<u8>]) -> Vec<SlotMemory> {
    arena
        .iter_mut()
        .map(|slot| SlotMemory {
            address: slot.as_mut_ptr() as usize,
            length: slot.len(),
        })
        .collect()
}

#[test]
fn shared_slots_are_announced_by_header_freed_by_their_acknowledgement_and_bypassed_when_too_small()
{
    let mut arena: Vec<Vec<u8>> = (0..SHARED_SLOTS).map(|_| vec![0u8; 64]).collect();
    let link = Link::with_slots(memory_of(&mut arena));
    let header = super::frame::video_header(size(4, 2), 9);
    let announce = |link: &Link, fill: u8| {
        let mut claim = link.claim_slot(28).expect("a free slot");
        claim.bytes(28).fill(fill);
        let slot = claim.slot;
        link.offer_slot(claim, header);
        slot
    };
    let first = announce(&link, 1);
    let Outgoing::Shared(sent) = link.next(Duration::ZERO) else {
        panic!("a shared header");
    };
    assert_eq!(sent[0], super::frame::SHARED_VIDEO_KIND);
    assert_eq!(usize::from(u16::from_le_bytes([sent[6], sent[7]])), first);
    assert_eq!(&sent[1..6], &header[1..6]);
    assert_eq!(&sent[8..], &header[8..]);
    let second = announce(&link, 2);
    assert!(matches!(link.next(Duration::ZERO), Outgoing::Shared(_)));
    let third = announce(&link, 3);
    assert_ne!(third, first);
    assert_ne!(third, second);
    assert_eq!(link.next(Duration::from_millis(20)), Outgoing::Idle);
    let stolen = announce(&link, 4);
    assert_eq!(stolen, third);
    assert_eq!(link.dropped().0, 1);
    link.acknowledge(Some(first));
    let Outgoing::Shared(resent) = link.next(Duration::ZERO) else {
        panic!("the pending slot once a credit came back");
    };
    assert_eq!(
        usize::from(u16::from_le_bytes([resent[6], resent[7]])),
        third
    );
    assert_eq!(arena[third][0], 4);
    assert_eq!(arena[first][0], 1);
    assert!(link.claim_slot(65).is_none());
    link.offer_video(vec![7; 65]);
    assert_eq!(link.next(Duration::from_millis(20)), Outgoing::Idle);
    link.acknowledge(Some(second));
    assert_eq!(link.next(Duration::ZERO), Outgoing::Video(vec![7; 65]));
    assert_eq!(link.claim_slot(28).map(|claim| claim.slot), Some(first));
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
fn a_window_chosen_by_its_number_passes_the_filter_of_the_list() {
    let own = 1;
    assert_eq!(sources::refusal("7", &application(), false, own), None);
    assert_eq!(
        sources::refusal("7", &application(), true, own).as_deref(),
        Some("rcord cannot share its own window")
    );
    let changes: [fn(&mut WindowFacts); 5] = [
        |facts| facts.visible = false,
        |facts| facts.cloaked = true,
        |facts| facts.tool_window = true,
        |facts| facts.owned = true,
        |facts| facts.class_name = "Shell_TrayWnd".into(),
    ];
    for change in changes {
        let mut facts = application();
        change(&mut facts);
        assert_eq!(
            sources::refusal("7", &facts, false, own).as_deref(),
            Some("window 7 cannot be shared"),
            "{facts:?}"
        );
        assert_eq!(sources::refusal("7", &application(), false, own), None);
    }
    let mut minimized = application();
    minimized.minimized = true;
    assert_eq!(sources::refusal("7", &minimized, false, own), None);
}

#[test]
fn a_number_given_to_another_program_is_refused_and_a_title_lost_for_a_moment_is_not() {
    let own = 99;
    let offers = [sources::Offer {
        window: 7,
        process: application().process_id,
    }];
    let mut untitled = application();
    untitled.title = "  ".into();
    let kept = sources::recognized(&offers, 7, untitled.clone()).expect("the same window");
    assert_eq!(sources::refusal("7", &kept, false, own), None);
    let unknown = sources::recognized(&offers, 8, untitled).expect("never offered");
    assert!(sources::refusal("8", &unknown, false, own).is_some());
    let mut other = application();
    other.process_id += 1;
    assert_eq!(sources::recognized(&offers, 7, other.clone()), None);
    assert_eq!(sources::recognized(&[], 7, other.clone()), Some(other));
    let mut hidden = application();
    hidden.visible = false;
    let hidden = sources::recognized(&offers, 7, hidden).expect("the same window");
    assert!(sources::refusal("7", &hidden, false, own).is_some());
}

#[test]
fn the_real_windows_the_list_hides_are_refused_by_their_number() {
    let offered: Vec<String> = sources::shareable_windows()
        .into_iter()
        .map(|(hwnd, _)| sources::window_id(hwnd))
        .collect();
    let mut refused = 0;
    for hwnd in sources::top_level_windows() {
        let id = sources::window_id(hwnd);
        if offered.contains(&id) || shareable(&sources::facts_of(hwnd), sources::own_process()) {
            continue;
        }
        if let Ok(source) = sources::resolve("window", &id) {
            assert!(
                shareable(&sources::facts_of(hwnd), sources::own_process()),
                "{source:?}"
            );
            continue;
        }
        refused += 1;
    }
    assert!(refused > 0);
    assert!(sources::resolve("window", "0").is_err());
    assert!(sources::resolve("window", "abc").is_err());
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
    link.offer_video(vec![6; 200]);
    assert_eq!(next_binary(&mut client), Some(vec![6; 200]));
    link.offer_video(vec![5; 70_000]);
    assert!(silent_for(&mut client, Duration::from_millis(300)));
    acknowledge(&mut client);
    assert_eq!(next_binary(&mut client), Some(vec![5; 70_000]));
    acknowledge(&mut client);
    acknowledge(&mut client);
    link.offer_video(vec![4]);
    assert_eq!(next_binary(&mut client), Some(vec![4]));
    link.halt();
    let started = Instant::now();
    worker.join().expect("socket thread joined");
    assert!(started.elapsed() < STOP_BUDGET);
    assert!(closed_soon(&mut client));
}

fn start_with(capture_audio: bool, backend: Backend) -> Session {
    Session::start(
        CaptureRequest {
            source_kind: "screen".into(),
            source_id: primary_screen(),
            target: Target::new(320, 180, 10),
            capture_audio,
            backend,
            engine: Some(sources::own_process()),
        },
        None,
    )
    .expect("native capture session")
}

fn start(capture_audio: bool) -> Session {
    start_with(capture_audio, Backend::Automatic)
}

fn streams_frames_and_stops(backend: Backend, expected: &str) {
    let session = start_with(false, backend);
    let ticket = session.ticket().clone();
    assert_eq!(ticket.source_kind, "screen");
    assert_eq!(ticket.credits, CREDIT_WINDOW);
    assert!(ticket.width <= 320 && ticket.height <= 180);
    assert_eq!(ticket.audio, None);
    assert_eq!(ticket.audio_issue, None);
    let mut client = connect(ticket.port, &format!("?token={}", ticket.token)).expect("admitted");
    let mut frames = 0;
    while frames < 4 {
        let message = next_binary(&mut client).expect("a video frame");
        let found = video_header(&message).expect("an I420 frame");
        assert!(found.width <= 320 && found.height <= 180 && found.width.is_multiple_of(2));
        acknowledge(&mut client);
        frames += 1;
    }
    let live = session.report();
    assert_eq!(live.backend, expected);
    assert!(live.sent >= 4);
    assert!(live.width <= 320 && live.height <= 180);
    assert!(live.acquire.count >= 1 && live.convert.count >= 4);
    let started = Instant::now();
    let report = session.stop();
    assert!(started.elapsed() < STOP_BUDGET);
    assert!(report.sent >= live.sent);
    assert!(report.sent_fps > 0.0);
    assert!(closed_soon(&mut client));
    assert!(refused(ticket.port));
}

#[test]
fn a_native_capture_streams_frames_through_windows_graphics_capture_and_stops_cleanly() {
    streams_frames_and_stops(Backend::Automatic, "wgc");
}

#[test]
fn the_gdi_fallback_still_streams_frames_and_stops_cleanly() {
    streams_frames_and_stops(Backend::Gdi, "gdi");
}

#[test]
fn a_session_with_shared_slots_sends_headers_and_writes_frames_into_the_slots() {
    let mut arena: Vec<Vec<u8>> = (0..SHARED_SLOTS).map(|_| vec![0u8; 200_000]).collect();
    let memory = memory_of(&mut arena);
    let released = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&released);
    let asked = Arc::new(std::sync::Mutex::new(None));
    let noted = Arc::clone(&asked);
    let provision: Provision = Box::new(move |length, tag| {
        *noted.lock().expect("noted") = Some((length, tag));
        Some(SharedPlan {
            slots: memory,
            release: Box::new(move || flag.store(true, Ordering::SeqCst)),
        })
    });
    let session = Session::start(
        CaptureRequest {
            source_kind: "screen".into(),
            source_id: primary_screen(),
            target: Target::new(320, 180, 10),
            capture_audio: false,
            backend: Backend::Automatic,
            engine: None,
        },
        Some(provision),
    )
    .expect("native capture session");
    let ticket = session.ticket().clone();
    assert_eq!(ticket.shared_slots, SHARED_SLOTS as u32);
    let (length, tag) = asked.lock().expect("asked").expect("provision called");
    assert_eq!(tag, ticket.port);
    assert!(length >= HEADER_LEN + i420_len(size(ticket.width, ticket.height)));
    let mut client = connect(ticket.port, &format!("?token={}", ticket.token)).expect("admitted");
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..5 {
        let message = next_binary(&mut client).expect("a shared header");
        assert_eq!(message.len(), HEADER_LEN);
        assert_eq!(message[0], super::frame::SHARED_VIDEO_KIND);
        let slot = usize::from(u16::from_le_bytes([message[6], message[7]]));
        assert!(slot < SHARED_SLOTS);
        let stored = &arena[slot];
        let mut expected = message.clone();
        expected[0] = VIDEO_KIND;
        expected[6] = 0;
        expected[7] = 0;
        assert_eq!(&stored[..HEADER_LEN], &expected[..]);
        let found = video_header(
            &stored[..HEADER_LEN
                + i420_len(size(
                    u32::from(u16::from_le_bytes([stored[2], stored[3]])),
                    u32::from(u16::from_le_bytes([stored[4], stored[5]])),
                ))],
        )
        .expect("an I420 frame in the slot");
        assert!(found.width <= 320 && found.height <= 180);
        let luma = &stored[HEADER_LEN..HEADER_LEN + (found.width * found.height) as usize];
        assert!(luma.iter().all(|value| (16..=235).contains(value)));
        seen.insert(slot);
        client
            .send(Message::text(format!("s{slot}")))
            .expect("slot acknowledged");
    }
    assert!(seen.contains(&0), "{seen:?}");
    assert!(!released.load(Ordering::SeqCst));
    let report = session.stop();
    assert!(report.sent >= 5);
    assert!(released.load(Ordering::SeqCst));
    assert!(closed_soon(&mut client));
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
fn the_sound_of_a_screen_never_includes_the_engine_that_plays_the_call() {
    let screen = Source::Screen {
        area: Default::default(),
    };
    for programs in [desk(&[]), Programs::default()] {
        assert_eq!(
            audio_scope(&screen, Some(77), &programs, 20),
            Ok(AudioScope::AllButProcess(77))
        );
        assert_eq!(
            audio_scope(&screen, None, &programs, 20),
            Err(AudioIssue::Inseparable)
        );
    }
}

#[test]
fn the_sound_of_a_window_is_taken_only_from_a_program_known_to_have_no_link_with_rcord() {
    let heard = |process: u32, programs: &Programs| {
        let window = Source::Window {
            hwnd: Default::default(),
            process,
        };
        audio_scope(&window, Some(21), programs, 20)
    };
    let programs = desk(&[(9, 4, 1, "session.exe"), (40, 10, 8, "firefox.exe")]);
    for process in [30, 40, 4] {
        let linked = process == 4;
        let expected = if linked {
            Err(AudioIssue::Inseparable)
        } else {
            Ok(AudioScope::Process(process))
        };
        assert_eq!(heard(process, &programs), expected, "{process}");
    }
    for (why, process) in [
        ("rcord", 20),
        ("its engine", 21),
        ("a child of its engine", 22),
        ("started rcord", 10),
        ("started what started rcord", 9),
        ("gone", 99),
    ] {
        assert_eq!(
            heard(process, &programs),
            Err(AudioIssue::Inseparable),
            "{why}"
        );
    }
    assert_eq!(
        heard(30, &Programs::default()),
        Err(AudioIssue::Inseparable),
        "nothing could be read"
    );
}

#[test]
fn a_window_taken_over_by_another_program_ends_the_capture() {
    let hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() };
    let process = sources::process_of(hwnd);
    assert!(!super::gone(&Source::Window { hwnd, process }));
    let another = process + 1;
    assert!(super::gone(&Source::Window {
        hwnd,
        process: another
    }));
}

fn desk(others: &[(u32, u32, i64, &str)]) -> Programs {
    let mut entries = vec![
        (4, 0, 1, "system"),
        (10, 9, 2, "explorer.exe"),
        (20, 10, 5, "rcord.exe"),
        (21, 20, 6, "msedgewebview2.exe"),
        (22, 21, 7, "msedgewebview2.exe"),
        (30, 10, 5, "jeu.exe"),
    ];
    entries.extend_from_slice(others);
    Programs::of(&entries)
}

#[test]
fn only_a_program_without_any_link_to_rcord_or_a_web_engine_is_apart() {
    assert!(desk(&[]).apart(30, 20));
    assert!(desk(&[(40, 4, 6, "service.exe"), (41, 40, 7, "jeu2.exe")]).apart(41, 20));
    assert!(desk(&[(40, 30, 7, "jeu-son.exe")]).apart(30, 20));
    for (why, process, others) in [
        ("rcord itself", 20, vec![]),
        ("the engine of rcord", 22, vec![]),
        ("started rcord", 10, vec![]),
        ("started by rcord", 40, vec![(40, 20, 8, "jeu2.exe")]),
        (
            "started by a child of rcord",
            41,
            vec![(40, 20, 8, "a.exe"), (41, 40, 9, "b.exe")],
        ),
        ("a browser", 40, vec![(40, 10, 8, "firefox.exe")]),
        ("another rcord", 40, vec![(40, 10, 8, "rcord.exe")]),
        ("copies the screen", 40, vec![(40, 10, 8, "obs64.exe")]),
        ("shows another computer", 40, vec![(40, 10, 8, "mstsc.exe")]),
        (
            "holds a web engine",
            40,
            vec![(40, 10, 8, "outil.exe"), (41, 40, 9, "msedgewebview2.exe")],
        ),
        (
            "holds one further down",
            40,
            vec![
                (40, 10, 8, "outil.exe"),
                (41, 40, 9, "a.exe"),
                (42, 41, 10, "qtwebengineprocess.exe"),
            ],
        ),
        (
            "started a browser",
            40,
            vec![(40, 10, 8, "lanceur.exe"), (41, 40, 9, "chrome.exe")],
        ),
        (
            "started another rcord",
            40,
            vec![(40, 10, 8, "lanceur.exe"), (41, 40, 9, "rcord.exe")],
        ),
        (
            "only hosts the window",
            40,
            vec![(40, 4, 8, "applicationframehost.exe")],
        ),
        ("without a name", 40, vec![(40, 10, 8, "")]),
        ("without a birth", 40, vec![(40, 10, 0, "jeu2.exe")]),
        (
            "a parent without a birth",
            41,
            vec![(40, 10, 0, "a.exe"), (41, 40, 9, "jeu2.exe")],
        ),
        (
            "a parent born after it",
            41,
            vec![(40, 10, 9, "a.exe"), (41, 40, 8, "jeu2.exe")],
        ),
        (
            "a reused ancestor further up",
            42,
            vec![
                (40, 10, 9, "a.exe"),
                (41, 40, 8, "b.exe"),
                (42, 41, 10, "jeu2.exe"),
            ],
        ),
        (
            "a circle",
            40,
            vec![(40, 41, 8, "a.exe"), (41, 40, 8, "b.exe")],
        ),
        ("gone", 99, vec![]),
    ] {
        assert!(!desk(&others).apart(process, 20), "{why}");
    }
    assert!(!desk(&[]).apart(30, 77), "rcord is missing from the list");
    assert!(!Programs::default().apart(30, 20), "nothing could be read");
}

#[test]
fn the_window_of_a_web_engine_is_known_by_its_class() {
    for class_name in ["UnityWndClass", "Notepad", "SDL_app", "Qt663QWindowIcon"] {
        assert!(plain_class(class_name), "{class_name}");
    }
    for class_name in [
        "Chrome_WidgetWin_0",
        "Chrome_WidgetWin_1",
        "Chrome_RenderWidgetHostHWND",
        "MozillaWindowClass",
        "MozillaCompositorWindowClass",
        "CefBrowserWindow",
        "",
    ] {
        assert!(!plain_class(class_name), "{class_name}");
    }
}

#[test]
fn a_whole_screen_is_never_isolated() {
    let session = start(false);
    let ticket = serde_json::to_value(session.ticket()).expect("a ticket for the page");
    session.stop();
    assert_eq!(ticket["source_kind"], "screen");
    assert_eq!(ticket["isolated"], false);
}

#[test]
fn the_list_of_programs_is_read_from_the_system_with_their_parents_and_births() {
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "set /p answer="])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("a child program");
    let own = sources::own_process();
    let programs = Programs::now();
    let descends = programs.descends(child.id(), own);
    let apart = programs.apart(child.id(), own);
    let _ = child.kill();
    let _ = child.wait();
    assert!(descends && !apart);
    assert!(!programs.apart(own, own));
}

const LISTED: usize = std::mem::size_of::<SYSTEM_PROCESS_INFORMATION>();
const NAME_AT: usize = 2 * LISTED;
const LISTING_WORDS: usize = NAME_AT / 8 + 8;

fn listing(spoil: impl Fn(&mut [SYSTEM_PROCESS_INFORMATION], usize)) -> Vec<u64> {
    let mut words = vec![0u64; LISTING_WORDS];
    let base = words.as_mut_ptr() as usize;
    let name: Vec<u16> = "Jeu.EXE".encode_utf16().collect();
    unsafe {
        std::ptr::copy_nonoverlapping(name.as_ptr(), (base + NAME_AT) as *mut u16, name.len());
    }
    let entries =
        unsafe { std::slice::from_raw_parts_mut(base as *mut SYSTEM_PROCESS_INFORMATION, 2) };
    entries[0].NextEntryOffset = LISTED as u32;
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.UniqueProcessId.0 = (40 + index) as *mut std::ffi::c_void;
        entry.ImageName.Buffer.0 = (base + NAME_AT) as *mut u16;
        entry.ImageName.Length = (name.len() * 2) as u16;
    }
    spoil(entries, base);
    words
}

#[test]
fn a_list_of_programs_that_does_not_hold_together_is_refused_without_a_crash() {
    let whole = read_programs(&listing(|_, _| ())).expect("a readable list");
    assert_eq!(whole.len(), 2);
    assert_eq!(whole[&41].name, "jeu.exe");
    type Spoil = fn(&mut [SYSTEM_PROCESS_INFORMATION], usize);
    let spoilt: [(&str, Spoil); 8] = [
        ("next entry past the end", |entries, _| {
            entries[1].NextEntryOffset = 1 << 20;
        }),
        ("next entry out of step", |entries, _| {
            entries[0].NextEntryOffset = LISTED as u32 + 4;
        }),
        ("next entry cut by the end", |entries, _| {
            entries[1].NextEntryOffset = 64;
        }),
        ("name before the list", |entries, base| {
            entries[1].ImageName.Buffer.0 = (base - 64) as *mut u16;
        }),
        ("name longer than the list", |entries, _| {
            entries[1].ImageName.Length = u16::MAX - 1;
        }),
        ("name at an odd address", |entries, base| {
            entries[1].ImageName.Buffer.0 = (base + NAME_AT + 1) as *mut u16;
        }),
        ("name at the end of the memory", |entries, _| {
            entries[1].ImageName.Buffer.0 = (usize::MAX - 1) as *mut u16;
        }),
        ("a process number too large", |entries, _| {
            entries[1].UniqueProcessId.0 = (1usize << 40) as *mut std::ffi::c_void;
        }),
    ];
    for (why, spoil) in spoilt {
        assert_eq!(read_programs(&listing(spoil)), None, "{why}");
    }
    for words in 0..LISTED / 8 {
        assert_eq!(read_programs(&vec![0; words]), None, "{words} words");
    }
}

#[test]
fn a_program_started_by_rcord_belongs_to_rcord_at_any_depth() {
    let programs = desk(&[(40, 41, 8, "a.exe"), (41, 40, 9, "b.exe")]);
    for (process, expected) in [(20, true), (21, true), (22, true), (30, false), (10, false)] {
        assert_eq!(programs.descends(process, 20), expected, "{process}");
    }
    assert!(!programs.descends(40, 20));
    assert!(Programs::default().descends(20, 20));
}

#[test]
fn an_unclaimed_session_stops_without_a_client_and_audio_follows() {
    let session = start(true);
    let ticket = session.ticket().clone();
    match ticket.audio {
        Some(audio) => {
            assert_eq!(audio.channels, 2);
            assert!(audio.sample_rate >= 8_000);
            assert_eq!(ticket.audio_issue, None);
        }
        None => assert!(ticket.audio_issue.is_some()),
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

fn reference_taps(source: u32, target: u32) -> Vec<(usize, usize, u32)> {
    let last = u64::from(source - 1);
    (0..u64::from(target))
        .map(|index| {
            let centre = ((2 * index + 1) * u64::from(source) * 256) / (2 * u64::from(target));
            let position = centre.saturating_sub(128);
            let first = (position / 256).min(last);
            (
                first as usize,
                (first + 1).min(last) as usize,
                (position % 256) as u32,
            )
        })
        .collect()
}

fn reference_scale(pixels: &[u8], source: Size, stride: usize, target: Size) -> Vec<u8> {
    let columns = reference_taps(source.width, target.width);
    let rows = reference_taps(source.height, target.height);
    let mut out = Vec::with_capacity(target.width as usize * target.height as usize * 4);
    for (upper, lower, vertical) in &rows {
        for (left, right, horizontal) in &columns {
            let at = |row: usize, column: usize, channel: usize| {
                u32::from(pixels[row * stride + column * 4 + channel])
            };
            for channel in 0..3 {
                let top = at(*upper, *left, channel) * (256 - horizontal)
                    + at(*upper, *right, channel) * horizontal;
                let bottom = at(*lower, *left, channel) * (256 - horizontal)
                    + at(*lower, *right, channel) * horizontal;
                let mixed = top * (256 - vertical) + bottom * vertical;
                out.push(((mixed + 32768) >> 16) as u8);
            }
            out.push(255);
        }
    }
    out
}

#[test]
fn scaling_matches_a_plain_bilinear_reference_with_padded_rows() {
    let source = size(37, 23);
    let stride = 37 * 4 + 12;
    let pixels: Vec<u8> = (0..stride * 23)
        .map(|index| ((index * 2_654_435_761usize) >> 13) as u8)
        .collect();
    let mut converter = Converter::default();
    for target in [size(20, 14), size(30, 18), size(50, 30), size(2, 2)] {
        let mut scaled = Vec::new();
        converter.encode(
            Picture {
                pixels: &pixels,
                size: source,
                stride,
            },
            target,
            9,
            &mut scaled,
        );
        let reference = reference_scale(&pixels, source, stride, target);
        let mut expected = Vec::new();
        encode_video(
            &reference,
            target,
            target.width as usize * 4,
            9,
            &mut expected,
        );
        assert_eq!(scaled, expected, "{target:?}");
    }
}

fn plain_srgb(linear: f64) -> u8 {
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

fn scrgb(nits: f32) -> f32 {
    nits / SCRGB_WHITE_NITS
}

#[test]
fn half_floats_decode_like_ieee_binary16() {
    assert_eq!(half_to_f32(0x0000), 0.0);
    assert_eq!(half_to_f32(0x3c00), 1.0);
    assert_eq!(half_to_f32(0xc000), -2.0);
    assert_eq!(half_to_f32(0x4100), 2.5);
    assert_eq!(half_to_f32(0x7bff), 65_504.0);
    assert_eq!(half_to_f32(0x0001), 1.0 / 16_777_216.0);
    assert_eq!(half_to_f32(0x7c00), f32::INFINITY);
    assert!(half_to_f32(0x7e00).is_nan());
}

#[test]
fn hdr_tone_mapping_keeps_shadows_exact_and_rolls_highlights_off_up_to_the_peak() {
    let display = HdrDisplay::new(200.0, 1000.0);
    assert_eq!(tone_map(0.0, display), 0);
    assert_eq!(tone_map(-0.5, display), 0);
    assert_eq!(tone_map(f32::NAN, display), 0);
    assert_eq!(tone_map(scrgb(40.0), display), plain_srgb(0.2));
    assert_eq!(tone_map(scrgb(10.0), display), plain_srgb(0.05));
    assert_eq!(tone_map(scrgb(1000.0), display), 255);
    assert_eq!(tone_map(scrgb(4000.0), display), 255);
    let white = tone_map(scrgb(200.0), display);
    let bright = tone_map(scrgb(400.0), display);
    let brighter = tone_map(scrgb(550.0), display);
    assert!(
        white < bright && bright < brighter && brighter < 255,
        "{white} {bright} {brighter}"
    );
    assert_eq!(white, 229);
    let mut previous = 0;
    for step in 0..=2_000u16 {
        let mapped = tone_map(scrgb(f32::from(step)), display);
        assert!(mapped >= previous, "{step} nits");
        previous = mapped;
    }
}

#[test]
fn an_hdr_display_without_headroom_maps_its_sdr_white_to_full_white() {
    let display = HdrDisplay::new(200.0, 150.0);
    assert_eq!(display.peak_nits, 200.0);
    assert_eq!(tone_map(scrgb(200.0), display), 255);
    assert_eq!(tone_map(scrgb(100.0), display), plain_srgb(0.5));
    assert_eq!(tone_map(scrgb(600.0), display), 255);
    let unknown = HdrDisplay::new(f32::NAN, f32::INFINITY);
    assert_eq!(unknown, HdrDisplay::new(SCRGB_WHITE_NITS, SCRGB_WHITE_NITS));
    assert_eq!(tone_map(1.0, unknown), 255);
}

#[test]
fn an_aberrant_sdr_white_level_stays_within_the_windows_brightness_range() {
    let blinding = HdrDisplay::new(4.0e9, 0.0);
    assert_eq!(blinding.sdr_white_nits, SDR_WHITE_MAX_NITS);
    assert_eq!(tone_map(scrgb(SDR_WHITE_MAX_NITS), blinding), 255);
    assert_eq!(
        tone_map(scrgb(SDR_WHITE_MAX_NITS / 2.0), blinding),
        plain_srgb(0.5)
    );
    let dim = HdrDisplay::new(0.5, 1000.0);
    assert_eq!(dim.sdr_white_nits, SCRGB_WHITE_NITS);
    assert_eq!(dim.peak_nits, 1000.0);
}

#[test]
fn half_float_pictures_become_bgra_rows_through_the_tone_curve() {
    let display = HdrDisplay::new(200.0, 1000.0);
    let curve = ToneCurve::new(display);
    let stride = 32;
    let mut pixels = vec![0xee; stride + 3 * 8];
    let texels: [[u16; 4]; 6] = [
        [0x4100, 0x0000, 0x0000, 0x3c00],
        [0x0000, 0x4100, 0x0000, 0x3c00],
        [0x0000, 0x0000, 0x4100, 0x3c00],
        [0x3800, 0x3800, 0x3800, 0x3c00],
        [0xbc00, 0x0000, 0x7c00, 0x3c00],
        [0x0000, 0x0000, 0x0000, 0x0000],
    ];
    for (index, texel) in texels.iter().enumerate() {
        let start = (index / 3) * stride + (index % 3) * 8;
        for (channel, value) in texel.iter().enumerate() {
            pixels[start + channel * 2..start + channel * 2 + 2]
                .copy_from_slice(&value.to_le_bytes());
        }
    }
    let mut out = Vec::new();
    let picture = curve.convert(&pixels, size(3, 2), stride, &mut out);
    assert_eq!(picture.stride, 12);
    assert_eq!(picture.size, size(3, 2));
    let white = tone_map(2.5, display);
    let half = tone_map(0.5, display);
    assert_eq!(
        picture.pixels,
        [
            0, 0, white, 255, 0, white, 0, 255, white, 0, 0, 255, half, half, half, 255, 255, 0, 0,
            255, 0, 0, 0, 255,
        ]
    );
}
