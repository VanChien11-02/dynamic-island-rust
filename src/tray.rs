use std::{
    io,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
            NOTIFYICONDATAW,
        },
        WindowsAndMessaging::*,
    },
};

pub const MSG_TRAY: u32 = WM_APP + 1;
pub const SHOW_HIDE: usize = 1;
pub const EXIT: usize = 2;
pub const CONFIG: usize = 3;
pub const APPS: usize = 4;
pub const CALENDAR_DISCONNECT: usize = 5;
pub const RESET_POSITION: usize = 6;
pub const AUTO_EXPAND_MEDIA: usize = 7;
pub const SHOW_EXISTING: u32 = WM_APP + 2;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn data(hwnd: HWND, visible: bool) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_TIP;
    let tip = if visible {
        "Dynamic Island - Running"
    } else {
        "Dynamic Island - Hidden"
    };
    for (out, c) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
        *out = c;
    }
    data
}
// Use the same ICO file as the Desktop shortcut. Fall back if it is missing.
fn custom_icon() -> HICON {
    let Ok(exe) = std::env::current_exe() else {
        return null_mut();
    };
    for folder in exe.ancestors().skip(1).take(3) {
        let path = folder.join("assets").join("dynamic-island-light.ico");
        if !path.is_file() {
            continue;
        }
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        return unsafe {
            LoadImageW(
                null_mut(),
                path.as_ptr(),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_LOADFROMFILE,
            ) as HICON
        };
    }
    embedded_icon()
}
// ICO bytes are also compiled into the executable, so the standalone release
// keeps its tray icon even without an assets directory.
fn embedded_icon() -> HICON {
    let ico = include_bytes!("../assets/dynamic-island-light.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let requested = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let width = |entry: &[u8]| if entry[0] == 0 { 256 } else { entry[0] as i32 };
    let Some(entry) = ico.get(6..6 + 16 * count).and_then(|table| {
        table
            .chunks_exact(16)
            .min_by_key(|e| (width(e) - requested).abs())
    }) else {
        return null_mut();
    };
    let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
    let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
    let Some(image) = ico.get(offset..offset.saturating_add(len)) else {
        return null_mut();
    };
    unsafe {
        CreateIconFromResourceEx(
            image.as_ptr(),
            image.len() as u32,
            1,
            0x00030000,
            requested,
            requested,
            0,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_icon_loads_without_external_assets() {
        let icon = embedded_icon();
        assert!(!icon.is_null());
        unsafe {
            DestroyIcon(icon);
        }
    }
}
pub struct Tray {
    hwnd: HWND,
    owned_icon: HICON,
}
impl Tray {
    pub fn new(hwnd: HWND) -> io::Result<Self> {
        let icon = custom_icon();
        let mut data = data(hwnd, true);
        data.uFlags |= NIF_ICON | NIF_MESSAGE;
        data.uCallbackMessage = MSG_TRAY;
        data.hIcon = if icon.is_null() {
            unsafe { LoadIconW(null_mut(), IDI_INFORMATION) }
        } else {
            icon
        };
        if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
            if !icon.is_null() {
                unsafe {
                    DestroyIcon(icon);
                }
            }
            return Err(io::Error::other("Cannot register notification area icon"));
        }
        #[cfg(debug_assertions)]
        println!(
            "Tray icon: {}",
            if icon.is_null() {
                "fallback"
            } else {
                "custom ICO loaded"
            }
        );
        Ok(Self {
            hwnd,
            owned_icon: icon,
        })
    }
}
pub fn set_visible(hwnd: HWND, visible: bool) {
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data(hwnd, visible));
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &data(self.hwnd, false));
            if !self.owned_icon.is_null() {
                DestroyIcon(self.owned_icon);
            }
        }
    }
}
pub fn menu(hwnd: HWND, visible: bool, auto_expand_media: bool) {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        AppendMenuW(
            hmenu,
            MF_STRING,
            SHOW_HIDE,
            wide(if visible {
                "Hide island"
            } else {
                "Show island"
            })
            .as_ptr(),
        );
        AppendMenuW(
            hmenu,
            MF_STRING,
            RESET_POSITION,
            wide("Reset position").as_ptr(),
        );
        AppendMenuW(
            hmenu,
            MF_STRING
                | if auto_expand_media {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            AUTO_EXPAND_MEDIA,
            wide("Auto-expand new media").as_ptr(),
        );
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            hmenu,
            MF_STRING,
            CONFIG,
            wide("Edit config (restart to apply)").as_ptr(),
        );
        AppendMenuW(
            hmenu,
            MF_STRING,
            APPS,
            wide("Edit launcher shortcuts").as_ptr(),
        );
        AppendMenuW(
            hmenu,
            MF_STRING,
            CALENDAR_DISCONNECT,
            wide("Disconnect Windows Calendar").as_ptr(),
        );
        AppendMenuW(hmenu, MF_STRING, EXIT, wide("Exit").as_ptr());
        let mut p: POINT = zeroed();
        if GetCursorPos(&mut p) != 0 {
            SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                hwnd,
                null(),
            );
            if command != 0 {
                PostMessageW(hwnd, WM_COMMAND, command as usize, 0);
            }
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        DestroyMenu(hmenu);
    }
}
