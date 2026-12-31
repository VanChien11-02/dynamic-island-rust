use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO,
            MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
        },
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::*,
    },
};
pub const UPDATE: u32 = WM_APP + 5;
static TARGET: AtomicUsize = AtomicUsize::new(0);
static PENDING: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn callback(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_OBJECT_LOCATIONCHANGE
        && (object != 0 || child != 0 || hwnd != GetForegroundWindow())
    {
        return;
    }
    let target = TARGET.load(Ordering::Relaxed) as HWND;
    if !target.is_null() && !PENDING.swap(true, Ordering::Relaxed) {
        if PostMessageW(target, UPDATE, 0, 0) == 0 {
            PENDING.store(false, Ordering::Relaxed);
        }
    }
}
pub struct Watch(Vec<HWINEVENTHOOK>);
impl Watch {
    pub fn start(hwnd: HWND) -> Self {
        TARGET.store(hwnd as usize, Ordering::Relaxed);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let mut hooks = Vec::new();
        for event in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_LOCATIONCHANGE] {
            let h =
                unsafe { SetWinEventHook(event, event, null_mut(), Some(callback), 0, 0, flags) };
            if !h.is_null() {
                hooks.push(h);
            }
        }
        Self(hooks)
    }
    pub fn count(&self) -> usize {
        self.0.len()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        TARGET.store(0, Ordering::Relaxed);
        PENDING.store(false, Ordering::Relaxed);
        for &h in &self.0 {
            unsafe {
                UnhookWinEvent(h);
            }
        }
    }
}
pub fn acknowledge() {
    PENDING.store(false, Ordering::Relaxed)
}
fn shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "SHELLDLL_DefView"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
    )
}
fn is_shell(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    unsafe {
        if h == GetShellWindow() || h == GetDesktopWindow() {
            return true;
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(h, class.as_mut_ptr(), class.len() as i32);
        len > 0 && shell_class(&String::from_utf16_lossy(&class[..len as usize]))
    }
}
pub fn shell_foreground() -> bool {
    is_shell(unsafe { GetForegroundWindow() })
}
pub fn is_fullscreen(own: HWND) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || h == own || is_shell(h) || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            h,
            windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        ) >= 0
            && cloaked != 0
        {
            return false;
        }
        let screen = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        if screen != MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) {
            return false;
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        if IsZoomed(h) != 0 && (style & WS_CAPTION) == WS_CAPTION {
            return false;
        }
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(screen, &mut info) == 0 {
            return false;
        }
        let mut r: RECT = zeroed();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut r as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) < 0
            && GetWindowRect(h, &mut r) == 0
        {
            return false;
        }
        let m = info.rcMonitor;
        covers(
            r.left, r.top, r.right, r.bottom, m.left, m.top, m.right, m.bottom,
        )
    }
}
fn covers(l: i32, t: i32, r: i32, b: i32, sl: i32, st: i32, sr: i32, sb: i32) -> bool {
    l <= sl + 2 && t <= st + 2 && r >= sr - 2 && b >= sb - 2
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_and_shell_never_count_as_fullscreen() {
        for class in [
            "Progman",
            "WorkerW",
            "SHELLDLL_DefView",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "MultitaskingViewFrame",
            "TaskSwitcherWnd",
        ] {
            assert!(shell_class(class), "{class}");
        }
        assert!(!shell_class("Chrome_WidgetWin_1"));
        assert!(!shell_class("CabinetWClass"));
        assert!(!shell_class("SDL_app"));
    }

    #[test]
    fn excludes_work_area_only() {
        assert!(covers(0, 0, 1920, 1080, 0, 0, 1920, 1080));
        assert!(!covers(0, 0, 1920, 1040, 0, 0, 1920, 1080));
    }
}
