//! Opt-in synthetic renderer benchmark; never starts the actual desktop agent.
use crate::{calendar, config, focus, layout, media, monitor, power, render, todo, volume, window};
use std::{
    io,
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        HiDpi::{
            GetDpiForSystem, SetProcessDpiAwarenessContext,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        },
        WindowsAndMessaging::*,
    },
};

const FRAME: usize = 1;
const FINISH: usize = 2;

struct HiddenWindow(HWND);
impl Drop for HiddenWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

pub fn run(mode: &str, seconds: &str) -> io::Result<()> {
    let active = match mode {
        "idle" => false,
        "media" => true,
        _ => return Err(io::Error::other("benchmark mode must be idle or media")),
    };
    let seconds: u32 = seconds
        .parse()
        .ok()
        .filter(|s| (1..=600).contains(s))
        .ok_or_else(|| io::Error::other("benchmark duration must be 1..600 seconds"))?;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Dynamic Island benchmark (hidden)"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _window = HiddenWindow(hwnd);
    // Use in-memory fixtures only; no live media session, filesystem store, tray, or hooks.
    let renderer = render::Renderer::new()?;
    let cfg = config::Config::default();
    let scale = (unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0).min(3.0);
    let media = if active {
        media::State {
            available: true, active: true, title: "A deliberately very long synthetic title for the Dynamic Island marquee benchmark — instrumental session".into(),
            artist: "Demo Artist".into(), playing: true, can_toggle: true, can_next: true,
            can_prev: true, can_seek: true, art: Some(render::preview_art()),
            album_accent: Some([108, 178, 250]), duration: 200., position: 70.,
            ..Default::default()
        }
    } else {
        media::State::default()
    };
    if active && !renderer.title_overflows(&media.title, scale) {
        return Err(io::Error::other("benchmark title must overflow"));
    }
    let store = todo::Store {
        tasks: vec![],
        digest: String::new(),
        path: PathBuf::new(),
        error: String::new(),
    };
    let calendar = calendar::Calendar::new();
    let timer = focus::Timer::new(25, 5);
    let notice = (String::new(), String::new());
    let stats = monitor::Snapshot::default();
    let started = Instant::now();
    let render = || {
        let view = render::View {
            media: &media,
            title_age: started.elapsed().as_secs_f32() + 2.,
            todo: &store,
            calendar: &calendar,
            agenda_date: String::new(),
            agenda_rows: vec![],
            todo_offset: 0,
            todo_notice: &notice,
            todo_status: "",
            todo_undo: false,
            battery: power::Battery {
                percent: Some(82),
                plugged: Some(true),
                charging: true,
            },
            alert: None,
            bluetooth_name: "",
            bluetooth_devices: &[],
            bluetooth_offset: 0,
            volume: volume::State {
                available: active,
                percent: 58,
                mute: false,
            },
            timer: &timer,
            page: layout::Page::Media,
            pinned: active,
            focus_done: false,
            focus_save_error: false,
            hover: layout::Hit::Other,
            fx: 1.,
            slide: None,
            accent: media.album_accent.unwrap_or(cfg.accent),
            album_background: cfg.album_accent && media.active && media.album_accent.is_some(),
            seek_preview: None,
            stats: &stats,
        };
        // Same production rasterization and UpdateLayeredWindow, but never show the window.
        window::present(
            hwnd,
            &renderer,
            if active { 1. } else { 0. },
            scale,
            &view,
            &cfg,
            None,
        )
    };
    render()?;
    let interval = if active { 16 } else { 60_000 };
    unsafe {
        if SetTimer(hwnd, FRAME, interval, None) == 0
            || SetTimer(hwnd, FINISH, seconds * 1000, None) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut msg: MSG = zeroed();
        loop {
            let result = GetMessageW(&mut msg, hwnd, 0, 0);
            if result == -1 {
                return Err(io::Error::last_os_error());
            }
            if result == 0 {
                break;
            }
            match (msg.message, msg.wParam) {
                (WM_TIMER, FINISH) => break,
                (WM_TIMER, FRAME) => render()?,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        KillTimer(hwnd, FRAME);
        KillTimer(hwnd, FINISH);
    }
    Ok(())
}
