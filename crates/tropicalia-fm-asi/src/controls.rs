//! Controller shortcuts while the station plays: hold d-pad left (which opens the radio wheel) and press B for the
//! next song, X for the previous one, Y to pause or resume, RB / LB for the station volume, the left stick click for
//! shuffle and the right stick click for repeat (Circle, Square, Triangle, R1, L1, L3, R3 on a DualSense).
//!
//! The pads are read directly, only while the game window is in front: XInput pads through XInput, and Sony DualSense
//! pads (which are not XInput devices) from their HID input reports, opened read-only and shared, so the game still
//! gets every report. The game sees the buttons too.

use std::time::{Duration, Instant};

/// Buttons in XInput's layout (DualSense reports are converted to it).
pub const DPAD_LEFT: u16 = 0x0004;
pub const L3: u16 = 0x0040;
pub const R3: u16 = 0x0080;
pub const LB: u16 = 0x0100;
pub const RB: u16 = 0x0200;
pub const B: u16 = 0x2000;
pub const X: u16 = 0x4000;
pub const Y: u16 = 0x8000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Next,
    Previous,
    PlayPause,
    Shuffle,
    Repeat,
    SeekForward,
    SeekBack,
    VolumeUp,
    VolumeDown,
}

/// The configured keys and what they do, in a fixed order (the index is the key's place in the key states).
pub fn bindings(k: &tropicalia_fm_core::config::Keys) -> Vec<(u8, Action)> {
    [
        (k.next, Action::Next),
        (k.previous, Action::Previous),
        (k.play_pause, Action::PlayPause),
        (k.shuffle, Action::Shuffle),
        (k.repeat, Action::Repeat),
        (k.seek_forward, Action::SeekForward),
        (k.seek_back, Action::SeekBack),
        (k.volume_up, Action::VolumeUp),
        (k.volume_down, Action::VolumeDown),
    ]
    .into_iter()
    .filter_map(|(vk, a)| vk.map(|vk| (vk, a)))
    .fold(Vec::new(), |mut out, (vk, a)| {
        // one key, one action: the first listed wins (the settings file warns about the clash)
        if !out.iter().any(|(k, _)| *k == vk) {
            out.push((vk, a));
        }
        out
    })
}

/// Turns button states into actions: a press of B / X / Y / LB / RB / L3 / R3 while d-pad left is held.
#[derive(Debug, Default)]
pub struct Combo {
    last: u16,
}

impl Combo {
    pub fn feed(&mut self, buttons: u16) -> Option<Action> {
        let pressed = buttons & !self.last;
        self.last = buttons;
        if buttons & DPAD_LEFT == 0 {
            return None;
        }
        [
            (B, Action::Next),
            (X, Action::Previous),
            (Y, Action::PlayPause),
            (RB, Action::VolumeUp),
            (LB, Action::VolumeDown),
            (L3, Action::Shuffle),
            (R3, Action::Repeat),
        ]
        .into_iter()
        .find(|(b, _)| pressed & b != 0)
        .map(|(_, a)| a)
    }
}

pub const SONY: u16 = 0x054c;
pub const DUALSENSE_PRODUCTS: [u16; 2] = [0x0ce6, 0x0df2];

/// A DualSense input report (as read, report id first) reduced to the buttons the shortcuts use, in XInput's layout.
///
/// Layout (public documentation of the DualSense report, e.g. Linux's hid-playstation driver): one byte holds the
/// d-pad hat in its low nibble (0 up, clockwise, 8 centred) and Square 0x10, Cross 0x20, Circle 0x40, Triangle 0x80;
/// the next byte holds L1 0x01, R1 0x02, L3 0x40, R3 0x80. They are bytes 8 and 9 of the USB report 0x01 (64 bytes),
/// 9 and 10 of the Bluetooth report 0x31, and 5 and 6 of the short Bluetooth report 0x01 a pad sends until it is
/// asked for full reports.
pub fn dualsense_buttons(report: &[u8]) -> Option<u16> {
    let at = match (report.first()?, report.len()) {
        (0x01, n) if n >= 64 => 8,
        (0x01, n) if n >= 10 => 5,
        (0x31, n) if n >= 78 => 9,
        _ => return None,
    };
    let b = report[at];
    let c = report[at + 1];
    let mut out = 0u16;
    if matches!(b & 0x0f, 5..=7) {
        out |= DPAD_LEFT;
    }
    if b & 0x40 != 0 {
        out |= B; // Circle
    }
    if b & 0x10 != 0 {
        out |= X; // Square
    }
    if b & 0x80 != 0 {
        out |= Y; // Triangle
    }
    for (bit, button) in [(0x01, LB), (0x02, RB), (0x40, L3), (0x80, R3)] {
        if c & bit != 0 {
            out |= button;
        }
    }
    Some(out)
}

/// A press waits this long to be acted on; older ones are dropped, never acted on late.
pub const FRESH: Duration = Duration::from_secs(2);

/// Presses not yet acted on.
#[derive(Debug, Default)]
pub struct Queue {
    items: Vec<(Instant, Action)>,
}

impl Queue {
    pub fn push(&mut self, a: Action) {
        self.items.push((Instant::now(), a));
    }

    pub fn take(&mut self) -> Vec<Action> {
        self.items.drain(..).filter(|(t, _)| t.elapsed() < FRESH).map(|(_, a)| a).collect()
    }
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::logging::info;
    use std::sync::atomic::{AtomicU16, Ordering};
    use std::sync::{Arc, Mutex};

    static QUEUE: Mutex<Queue> = Mutex::new(Queue { items: Vec::new() });

    /// Presses since the last call (only fresh ones).
    pub fn take() -> Vec<Action> {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn game_in_front() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        // SAFETY: read-only queries about the foreground window.
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            pid == std::process::id()
        }
    }

    fn xinput(slot: u32) -> Option<u16> {
        use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
        // SAFETY: XInputGetState fills the struct we pass.
        let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
        (unsafe { XInputGetState(slot, &mut s) } == 0).then_some(s.Gamepad.wButtons)
    }

    /// HID device paths of connected DualSense pads.
    fn dualsense_paths() -> Vec<Vec<u16>> {
        use windows_sys::Win32::UI::Input::{
            GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICEINFO, RIDI_DEVICENAME,
            RID_DEVICE_INFO, RIM_TYPEHID,
        };
        let mut out = Vec::new();
        let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0u32;
        // SAFETY: the documented two-call pattern; buffers are sized as the API reports.
        unsafe {
            if GetRawInputDeviceList(std::ptr::null_mut(), &mut n, size) != 0 || n == 0 {
                return out;
            }
            let mut list = vec![std::mem::zeroed::<RAWINPUTDEVICELIST>(); n as usize];
            let got = GetRawInputDeviceList(list.as_mut_ptr(), &mut n, size);
            if got == u32::MAX {
                return out;
            }
            for d in &list[..got as usize] {
                if d.dwType != RIM_TYPEHID {
                    continue;
                }
                let mut info: RID_DEVICE_INFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
                let mut len = info.cbSize;
                if GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICEINFO, &mut info as *mut _ as _, &mut len) == u32::MAX {
                    continue;
                }
                let hid = info.Anonymous.hid;
                if hid.dwVendorId != SONY as u32 || !DUALSENSE_PRODUCTS.contains(&(hid.dwProductId as u16)) {
                    continue;
                }
                let mut chars = 0u32;
                GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICENAME, std::ptr::null_mut(), &mut chars);
                let mut name = vec![0u16; chars as usize + 1];
                if GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICENAME, name.as_mut_ptr() as _, &mut chars) == u32::MAX {
                    continue;
                }
                if let Some(end) = name.iter().position(|&c| c == 0) {
                    name.truncate(end + 1);
                }
                out.push(name);
            }
        }
        out
    }

    /// Read one DualSense until it goes away, publishing its buttons.
    fn read_dualsense(path: Vec<u16>, state: Arc<AtomicU16>) {
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, ReadFile, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        // SAFETY: opening a HID device read-only and shared; reading reports into our buffer; closing on exit.
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                return;
            }
            let mut buf = [0u8; 256];
            loop {
                let mut got = 0u32;
                if ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut got, std::ptr::null_mut()) == 0 {
                    break;
                }
                if let Some(b) = dualsense_buttons(&buf[..got as usize]) {
                    state.store(b, Ordering::Relaxed);
                }
            }
            state.store(0, Ordering::Relaxed);
            CloseHandle(h);
        }
    }

    /// The keyboard thread: each configured key is one press per push, only while the game window is in front.
    pub fn spawn_keyboard(keys: Vec<(u8, Action)>) {
        use tropicalia_fm_core::keys::Edges;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        if keys.is_empty() {
            return;
        }
        let _ = std::thread::Builder::new().name("tropicalia-fm keyboard".into()).spawn(move || {
            let mut edges = Edges::new(keys.len());
            loop {
                std::thread::sleep(Duration::from_millis(15));
                if !game_in_front() {
                    edges.reset();
                    continue;
                }
                // SAFETY: a read-only query of a key's state.
                let down: Vec<bool> = keys.iter().map(|(vk, _)| unsafe { GetAsyncKeyState(*vk as i32) } < 0).collect();
                for i in edges.feed(&down) {
                    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(keys[i].1);
                }
            }
        });
    }

    /// The controller thread, for the life of the game.
    pub fn spawn() {
        let _ = std::thread::Builder::new().name("tropicalia-fm controls".into()).spawn(|| {
            let mut combo = Combo::default();
            let mut connected = [false; 4];
            let mut last_scan = Instant::now() - Duration::from_secs(10);
            let mut pads: Vec<(Vec<u16>, Arc<AtomicU16>, std::thread::JoinHandle<()>)> = Vec::new();
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let scan = last_scan.elapsed() >= Duration::from_secs(2);
                if scan {
                    last_scan = Instant::now();
                    pads.retain(|(_, _, t)| !t.is_finished());
                    for path in dualsense_paths() {
                        if !pads.iter().any(|(p, _, _)| *p == path) {
                            info("controls: DualSense found");
                            let state = Arc::new(AtomicU16::new(0));
                            let (p2, s2) = (path.clone(), state.clone());
                            if let Ok(t) = std::thread::Builder::new()
                                .name("tropicalia-fm dualsense".into())
                                .spawn(move || read_dualsense(p2, s2))
                            {
                                pads.push((path, state, t));
                            }
                        }
                    }
                }
                let mut buttons = 0u16;
                for (slot, on) in connected.iter_mut().enumerate() {
                    // an empty XInput slot is slow to ask: only every scan
                    if *on || scan {
                        let s = xinput(slot as u32);
                        *on = s.is_some();
                        buttons |= s.unwrap_or(0);
                    }
                }
                for (_, s, _) in &pads {
                    buttons |= s.load(Ordering::Relaxed);
                }
                if !game_in_front() {
                    buttons = 0;
                }
                if let Some(a) = combo.feed(buttons) {
                    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push(a);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_counts_only_with_dpad_left_held_and_once_per_press() {
        let mut c = Combo::default();
        assert_eq!(c.feed(B), None, "B alone does nothing");
        assert_eq!(c.feed(0), None);
        assert_eq!(c.feed(DPAD_LEFT), None);
        assert_eq!(c.feed(DPAD_LEFT | B), Some(Action::Next));
        assert_eq!(c.feed(DPAD_LEFT | B), None, "held, not pressed again");
        assert_eq!(c.feed(DPAD_LEFT), None);
        assert_eq!(c.feed(DPAD_LEFT | X), Some(Action::Previous));
        assert_eq!(c.feed(DPAD_LEFT | X | Y), Some(Action::PlayPause));
        assert_eq!(c.feed(DPAD_LEFT | RB), Some(Action::VolumeUp));
        assert_eq!(c.feed(DPAD_LEFT | RB | LB), Some(Action::VolumeDown));
        assert_eq!(c.feed(DPAD_LEFT | L3), Some(Action::Shuffle));
        assert_eq!(c.feed(DPAD_LEFT | R3), Some(Action::Repeat));
        assert_eq!(c.feed(RB), None, "without d-pad left nothing happens");
    }

    #[test]
    fn dualsense_reports_are_read_from_the_documented_layout() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[8] = 0x06 | 0x40; // hat left, Circle
        assert_eq!(dualsense_buttons(&usb), Some(DPAD_LEFT | B));
        usb[8] = 0x08 | 0x10; // centred, Square
        assert_eq!(dualsense_buttons(&usb), Some(X));
        usb[8] = 0x08;
        usb[9] = 0x01 | 0x02 | 0x40 | 0x80; // L1, R1, L3, R3
        assert_eq!(dualsense_buttons(&usb), Some(LB | RB | L3 | R3));
        let mut bt = [0u8; 78];
        bt[0] = 0x31;
        bt[9] = 0x07 | 0x80; // hat up-left, Triangle
        assert_eq!(dualsense_buttons(&bt), Some(DPAD_LEFT | Y));
        let mut short = [0u8; 10];
        short[0] = 0x01;
        short[5] = 0x05;
        assert_eq!(dualsense_buttons(&short), Some(DPAD_LEFT));
        assert_eq!(dualsense_buttons(&[0x02; 64]), None);
        assert_eq!(dualsense_buttons(&[]), None);
    }

    #[test]
    fn bindings_skip_keys_that_are_off() {
        let k = tropicalia_fm_core::config::Keys { shuffle: None, ..Default::default() };
        let b = bindings(&k);
        assert_eq!(b.len(), 8);
        assert!(b.iter().all(|(_, a)| *a != Action::Shuffle));
        assert!(b.contains(&(0x66, Action::Next)));
    }

    #[test]
    fn a_key_used_twice_keeps_only_its_first_action() {
        let k = tropicalia_fm_core::config::Keys { previous: Some(0x66), ..Default::default() };
        let b = bindings(&k);
        assert_eq!(b.iter().filter(|(vk, _)| *vk == 0x66).count(), 1);
        assert!(b.contains(&(0x66, Action::Next)));
    }

    #[test]
    fn stale_presses_are_dropped() {
        let mut q = Queue::default();
        q.push(Action::Next);
        q.items.push((Instant::now() - FRESH - Duration::from_millis(1), Action::Previous));
        assert_eq!(q.take(), vec![Action::Next]);
        assert!(q.take().is_empty());
    }
}
