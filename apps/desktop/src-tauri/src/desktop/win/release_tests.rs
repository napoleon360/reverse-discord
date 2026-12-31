use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_F23, VK_F24, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

const RELEASE_BUDGET: Duration = Duration::from_millis(250);
const PRESS_BUDGET: Duration = Duration::from_millis(500);

type Stamped = (u32, HotKeyState, Instant);

fn key(code: VIRTUAL_KEY, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "SendInput refused the synthetic key");
}

fn pump(wait: Duration) -> Vec<Stamped> {
    let deadline = Instant::now() + wait;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            seen.push((event.id(), event.state(), Instant::now()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    seen
}

fn first(seen: &[Stamped], hotkey: HotKey, state: HotKeyState) -> Option<Instant> {
    seen.iter()
        .find(|(id, event, _)| *id == hotkey.id() && *event == state)
        .map(|(_, _, at)| *at)
}

fn count(seen: &[Stamped], hotkey: HotKey, state: HotKeyState) -> usize {
    seen.iter()
        .filter(|(id, event, _)| *id == hotkey.id() && *event == state)
        .count()
}

#[test]
#[ignore = "injects F23 and F24 key presses into the interactive desktop session"]
fn a_held_global_shortcut_reports_its_release() {
    let manager = GlobalHotKeyManager::new().expect("hotkey manager");
    let bare = HotKey::new(None, Code::F24);
    let chord = HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::F23);
    manager.register(bare).expect("F24 registered");
    manager.register(chord).expect("Ctrl+Shift+F23 registered");
    pump(Duration::from_millis(50));

    let mut report = Vec::new();
    for hold in [
        Duration::from_millis(30),
        Duration::from_millis(400),
        Duration::from_millis(1500),
    ] {
        let down = Instant::now();
        key(VK_F24, false);
        let held = pump(hold);
        key(VK_F24, true);
        let up = Instant::now();
        let after = pump(Duration::from_millis(400));
        let pressed = first(&held, bare, HotKeyState::Pressed)
            .or_else(|| first(&after, bare, HotKeyState::Pressed))
            .expect("pressed event");
        assert!(pressed - down < PRESS_BUDGET, "press reported late");
        if hold >= Duration::from_millis(100) {
            assert_eq!(
                count(&held, bare, HotKeyState::Released),
                0,
                "release reported while the key was still held ({hold:?})"
            );
        }
        let released = first(&after, bare, HotKeyState::Released).expect("released event");
        let latency = released.saturating_duration_since(up);
        assert!(latency < RELEASE_BUDGET, "release latency {latency:?}");
        let presses =
            count(&held, bare, HotKeyState::Pressed) + count(&after, bare, HotKeyState::Pressed);
        assert_eq!(presses, 1, "MOD_NOREPEAT keeps a single press per hold");
        report.push((hold, latency));
    }

    key(VK_CONTROL, false);
    key(VK_SHIFT, false);
    key(VK_F23, false);
    let held = pump(Duration::from_millis(300));
    key(VK_SHIFT, true);
    key(VK_CONTROL, true);
    let still = pump(Duration::from_millis(300));
    key(VK_F23, true);
    let up = Instant::now();
    let after = pump(Duration::from_millis(400));
    assert!(
        first(&held, chord, HotKeyState::Pressed).is_some(),
        "chord pressed"
    );
    assert_eq!(
        count(&still, chord, HotKeyState::Released),
        0,
        "lifting the modifiers alone does not release the chord"
    );
    let released = first(&after, chord, HotKeyState::Released).expect("chord released");
    let chord_latency = released.saturating_duration_since(up);
    assert!(
        chord_latency < RELEASE_BUDGET,
        "chord release latency {chord_latency:?}"
    );

    manager.unregister(bare).expect("F24 unregistered");
    manager.unregister(chord).expect("chord unregistered");
    for (hold, latency) in report {
        println!("hold {hold:?}: release reported {latency:?} after the key went up");
    }
    println!("Ctrl+Shift+F23: release reported {chord_latency:?} after F23 went up");
}
