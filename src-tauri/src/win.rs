//! Win32 glue: low-level keyboard hook, key injection, foreground app lookup.

use crate::config::Step;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::Sender,
        Mutex, OnceLock,
    },
    time::Instant,
};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Controls::Dialogs::{
                GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NODEREFERENCELINKS, OPENFILENAMEW,
            },
            Input::KeyboardAndMouse::{
                MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
                KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
                VIRTUAL_KEY,
            },
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                CallNextHookEx, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
                SetWindowsHookExW, SystemParametersInfoW, HC_ACTION, KBDLLHOOKSTRUCT,
                LLKHF_INJECTED, MSG, SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED, SW_SHOWNORMAL,
                WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
            },
        },
    },
};

/// Virtual-key code each pedal sends (set from the pedal's own config); F22–F24 until read.
static TRIGGER_VKS: [AtomicU32; 3] = [
    AtomicU32::new(0x85),
    AtomicU32::new(0x86),
    AtomicU32::new(0x87),
];

pub fn set_triggers(vks: [u32; 3]) {
    for (t, v) in TRIGGER_VKS.iter().zip(vks) {
        t.store(v, Ordering::Relaxed);
    }
}
const EXTENDED: &[u16] = &[
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2C, 0x2D, 0x2E, 0x5B, 0x5C, 0x5D, 0x6F, 0x90,
    0xA3, 0xA5,
];

static PEDAL_TX: OnceLock<Sender<(usize, bool)>> = OnceLock::new();
static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);

/// Installs the keyboard hook on its own thread. Pedal keys are swallowed and sent as
/// `(pedal, down)`; other real (non-injected) keys feed the macro recorder.
pub fn start_hook(tx: Sender<(usize, bool)>) {
    let _ = PEDAL_TX.set(tx);
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(None).ok();
        let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module.map(Into::into), 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

unsafe extern "system" fn hook_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            let down = w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN;
            if let Some(p) = TRIGGER_VKS
                .iter()
                .position(|v| v.load(Ordering::Relaxed) == k.vkCode)
            {
                if let Some(tx) = PEDAL_TX.get() {
                    let _ = tx.send((p, down));
                }
                return LRESULT(1);
            }
            if record(k.vkCode as u16, down) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// Groups raw key events into steps: everything pressed until all keys are up again is one step.
/// A key is *held* if another key went down while it was pressed, otherwise it is a *tap*.
/// So Ctrl+1+2 held together = hold [Ctrl, 1] + tap 2, and Ctrl held while tapping 1 and 2 =
/// hold [Ctrl] + taps [1, 2]; both play back exactly as recorded.
struct Recording {
    /// When the previous step ended (all keys released).
    last: Instant,
    down: Vec<u16>,
    /// Keys of the current step in press order, with "another key went down meanwhile".
    group: Vec<(u16, bool)>,
    delay: u32,
    steps: Vec<Step>,
}

impl Recording {
    fn event(&mut self, vk: u16, down: bool) {
        if down == self.down.contains(&vk) {
            return; // auto-repeat, or release of a key pressed before recording
        }
        let now = Instant::now();
        if !down {
            self.down.retain(|&v| v != vk);
            if self.down.is_empty() {
                self.steps.push(self.current(false));
                self.group.clear();
                self.last = now;
            }
            return;
        }
        if self.group.is_empty() {
            self.delay = if self.steps.is_empty() {
                0
            } else {
                now.duration_since(self.last).as_millis() as u32
            };
        }
        for (k, held) in &mut self.group {
            if self.down.contains(k) {
                *held = true;
            }
        }
        self.down.push(vk);
        self.group.push((vk, false));
    }

    /// `live`: keys still down count as held, so the live view shows what is being held right now.
    fn current(&self, live: bool) -> Step {
        let held = |g: &(u16, bool)| g.1 || (live && self.down.contains(&g.0));
        let pick = |h: bool| {
            self.group
                .iter()
                .filter(|g| held(g) == h)
                .map(|g| g.0)
                .collect()
        };
        Step {
            hold: pick(true),
            taps: pick(false),
            delay: self.delay,
        }
    }

    fn snapshot(&self, live: bool) -> Vec<Step> {
        let mut out = self.steps.clone();
        if !self.group.is_empty() {
            out.push(self.current(live));
        }
        out
    }
}

/// Feeds the recorder; returns true while recording, so the key is kept from other apps
/// (Alt+Tab, Win, … are recorded instead of acting).
fn record(vk: u16, down: bool) -> bool {
    match RECORDING.lock().unwrap().as_mut() {
        Some(r) => {
            r.event(vk, down);
            true
        }
        None => false,
    }
}

pub fn start_recording() {
    *RECORDING.lock().unwrap() = Some(Recording {
        last: Instant::now(),
        down: vec![],
        group: vec![],
        delay: 0,
        steps: vec![],
    });
}

/// Steps recorded so far, for the live view.
pub fn recorded_steps() -> Vec<Step> {
    RECORDING
        .lock()
        .unwrap()
        .as_ref()
        .map(|r| r.snapshot(true))
        .unwrap_or_default()
}

pub fn stop_recording() -> Vec<Step> {
    RECORDING
        .lock()
        .unwrap()
        .take()
        .map(|r| r.snapshot(false))
        .unwrap_or_default()
}

pub fn send_key(vk: u16, down: bool) {
    let mut flags = if down {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    if EXTENDED.contains(&vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Full path of the executable that owns `hwnd`.
pub unsafe fn exe_path_of(hwnd: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        .is_ok();
    let _ = CloseHandle(h);
    ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

pub fn exe_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

/// Windows' keyboard repeat delay and interval (Control Panel › Keyboard), in ms.
pub fn repeat_timing() -> (u64, u64) {
    let (mut delay, mut speed) = (1u32, 31u32);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETKEYBOARDDELAY,
            0,
            Some(&mut delay as *mut _ as _),
            Default::default(),
        );
        let _ = SystemParametersInfoW(
            SPI_GETKEYBOARDSPEED,
            0,
            Some(&mut speed as *mut _ as _),
            Default::default(),
        );
    }
    // delay 0..3 = 250..1000 ms; speed 0..31 = ~2.5..30 repeats per second
    (
        (delay as u64 + 1) * 250,
        (1000.0 / (2.5 + speed as f64 * 27.5 / 31.0)) as u64,
    )
}

/// Opens `path` the way Explorer would (programs, files, folders, URLs, shortcuts).
pub fn run(path: &str, args: &str) {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, args) = (wide(path), wide(args));
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR(args.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Windows "Open" dialog; returns the chosen file.
pub fn pick_file() -> Option<String> {
    let mut buf = [0u16; 1024];
    let filter: Vec<u16> = "Programs\0*.exe;*.bat;*.cmd;*.ps1;*.lnk\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    unsafe { GetOpenFileNameW(&mut ofn) }.as_bool().then(|| {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    })
}

pub fn foreground_exe() -> String {
    unsafe { exe_path_of(GetForegroundWindow()) }
        .map(|p| exe_name(&p))
        .unwrap_or_default()
}
