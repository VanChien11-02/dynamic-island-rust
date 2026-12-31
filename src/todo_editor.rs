use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM},
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemInformation::GetLocalTime,
        Time::{FileTimeToSystemTime, SystemTimeToFileTime},
    },
    UI::{
        Controls::*,
        HiDpi::GetDpiForSystem,
        Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, SetFocus},
        WindowsAndMessaging::*,
    },
};
// The native Windows date/time controls use light surfaces. Match the
// entire form to them instead of mixing white pickers with a dark dialog.
const BG: u32 = rgb(247, 249, 252);
const INPUT: u32 = rgb(255, 255, 255);
const INK: u32 = rgb(27, 42, 58);
const MUTED: u32 = rgb(80, 100, 124);
const ACCENT: u32 = rgb(8, 120, 97);
const ERROR: u32 = rgb(176, 43, 48);
const SECONDARY: u32 = rgb(232, 237, 244);
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}
struct Editor {
    hwnd: HWND,
    id: Option<u64>,
    title: HWND,
    date: HWND,
    time: HWND,
    all_day: bool,
    all_day_button: HWND,
    status: HWND,
    bg: HBRUSH,
    input: HBRUSH,
    body: HFONT,
    heading: HFONT,
    small: HFONT,
}
impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            for b in [self.bg, self.input] {
                if !b.is_null() {
                    DeleteObject(b);
                }
            }
            for f in [self.body, self.heading, self.small] {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
        }
    }
}
thread_local! {static EDITOR:RefCell<Option<Editor>>=const{RefCell::new(None)};}
pub fn is_open() -> bool {
    EDITOR.with(|e| e.borrow().is_some())
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h).max(0);
        let mut b = vec![0; n as usize + 1];
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
}
unsafe fn set_text(h: HWND, v: &str) {
    SetWindowTextW(h, wide(v).as_ptr());
}
fn local_date() -> SYSTEMTIME {
    let mut t = unsafe { zeroed() };
    unsafe {
        GetLocalTime(&mut t);
    }
    t
}
fn tomorrow() -> SYSTEMTIME {
    let t = local_date();
    unsafe {
        let mut ft: FILETIME = zeroed();
        if SystemTimeToFileTime(&t, &mut ft) == 0 {
            return t;
        }
        let ticks = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) + 864_000_000_000;
        let ft = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let mut tomorrow = zeroed();
        if FileTimeToSystemTime(&ft, &mut tomorrow) != 0 {
            tomorrow
        } else {
            t
        }
    }
}
fn parse_date(s: &str) -> SYSTEMTIME {
    let mut t = local_date();
    if crate::todo::valid_date(s) {
        t.wYear = s[..4].parse().unwrap();
        t.wMonth = s[5..7].parse().unwrap();
        t.wDay = s[8..].parse().unwrap();
    }
    t
}
unsafe fn pick_date(h: HWND, t: SYSTEMTIME) {
    SendMessageW(
        h,
        DTM_SETSYSTEMTIME,
        GDT_VALID as usize,
        (&t as *const SYSTEMTIME) as LPARAM,
    );
}
unsafe fn date_text(h: HWND) -> String {
    let mut t: SYSTEMTIME = zeroed();
    if SendMessageW(
        h,
        DTM_GETSYSTEMTIME,
        0,
        (&mut t as *mut SYSTEMTIME) as LPARAM,
    ) != GDT_VALID as isize
    {
        return String::new();
    }
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
unsafe fn pick_time(h: HWND, minute: u16) {
    let mut t = local_date();
    t.wHour = minute / 60;
    t.wMinute = minute % 60;
    t.wSecond = 0;
    t.wMilliseconds = 0;
    pick_date(h, t);
}
unsafe fn time_text(h: HWND) -> String {
    let mut t: SYSTEMTIME = zeroed();
    if SendMessageW(
        h,
        DTM_GETSYSTEMTIME,
        0,
        (&mut t as *mut SYSTEMTIME) as LPARAM,
    ) != GDT_VALID as isize
    {
        return String::new();
    }
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
pub unsafe fn handle_message(msg: &mut MSG) -> bool {
    let hwnd = EDITOR.with(|e| e.borrow().as_ref().map(|e| e.hwnd));
    if let Some(h) = hwnd {
        if msg.hwnd == h || IsChild(h, msg.hwnd) != 0 {
            if msg.message == WM_KEYDOWN && (msg.wParam == 13 || msg.wParam == 27) {
                SendMessageW(h, WM_COMMAND, if msg.wParam == 13 { 101 } else { 102 }, 0);
                return true;
            }
            return IsDialogMessageW(h, msg) != 0;
        }
    }
    false
}
pub fn open(owner: HWND, task: Option<crate::todo::Task>) {
    open_for_day(owner, task, &crate::todo::now().date);
}
pub fn open_for_day(owner: HWND, task: Option<crate::todo::Task>, day: &str) {
    open_inner(owner, task, day, true);
}
fn open_inner(owner: HWND, task: Option<crate::todo::Task>, day: &str, show: bool) {
    if let Some(h) = EDITOR.with(|e| e.borrow().as_ref().map(|e| e.hwnd)) {
        unsafe {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
        return;
    }
    unsafe {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        };
        InitCommonControlsEx(&controls);
        let inst = GetModuleHandleW(null());
        let class = wide("DynamicIslandTodoEditor");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(proc);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let scale = GetDpiForSystem().max(96) as f32 / 96.;
        let s = |n: i32| (n as f32 * scale).round() as i32;
        let style = WS_CAPTION | WS_SYSMENU | WS_OVERLAPPED;
        let ex = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: s(456),
            bottom: s(316),
        };
        AdjustWindowRectEx(&mut wr, style, 0, ex);
        let (width, height) = (wr.right - wr.left, wr.bottom - wr.top);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info);
        let mut p: RECT = zeroed();
        GetWindowRect(owner, &mut p);
        let x = ((p.left + p.right - width) / 2).clamp(
            info.rcWork.left,
            (info.rcWork.right - width).max(info.rcWork.left),
        );
        let y = (p.bottom + s(12)).clamp(
            info.rcWork.top,
            (info.rcWork.bottom - height).max(info.rcWork.top),
        );
        let h = CreateWindowExW(
            ex,
            class.as_ptr(),
            wide(if task.is_some() {
                "Dynamic Island — Edit task"
            } else {
                "Dynamic Island — Add task"
            })
            .as_ptr(),
            style,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            inst,
            null(),
        );
        if h.is_null() {
            return;
        }
        // Use the normal light title bar to match the native pickers.
        let dark = 0i32;
        if DwmSetWindowAttribute(h, 20, (&dark as *const i32).cast(), 4) < 0 {
            DwmSetWindowAttribute(h, 19, (&dark as *const i32).cast(), 4);
        }
        let font = |size, weight| {
            CreateFontW(
                -s(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        };
        let body = font(14, 400);
        let heading = font(22, 600);
        let small = font(12, 400);
        let bg = CreateSolidBrush(BG);
        let input = CreateSolidBrush(INPUT);
        let child =
            |cls: &str, value: &str, style: u32, x, y, w, height, id: usize, face: HFONT| {
                let c = CreateWindowExW(
                    0,
                    wide(cls).as_ptr(),
                    wide(value).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    s(x),
                    s(y),
                    s(w),
                    s(height),
                    h,
                    id as _,
                    inst,
                    null(),
                );
                if !c.is_null() {
                    SendMessageW(c, WM_SETFONT, face as usize, 1);
                }
                c
            };
        let label =
            |v: &str, x, y, w, height, id, face| child("STATIC", v, 0, x, y, w, height, id, face);
        let button = |v: &str, x, y, w, height, id| {
            child(
                "BUTTON",
                v,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                x,
                y,
                w,
                height,
                id,
                body,
            )
        };
        label(
            if task.is_some() {
                "Edit task"
            } else {
                "New task"
            },
            24,
            14,
            360,
            30,
            301,
            heading,
        );
        label(
            if task.is_some() {
                "Update the task details."
            } else {
                "Plan a task for your day."
            },
            24,
            44,
            408,
            20,
            302,
            small,
        );
        label("Task name", 24, 74, 408, 18, 303, small);
        let title = child(
            "EDIT",
            task.as_ref().map(|t| t.title.as_str()).unwrap_or(""),
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | WS_BORDER,
            24,
            94,
            408,
            33,
            201,
            body,
        );
        SendMessageW(
            title,
            EM_SETCUEBANNER,
            1,
            wide("e.g. Review project notes").as_ptr() as LPARAM,
        );
        let margin = s(8).max(1) as usize;
        SendMessageW(
            title,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            (margin | (margin << 16)) as LPARAM,
        );
        label("Date", 24, 141, 205, 18, 304, small);
        label("Reminder time", 244, 141, 188, 18, 305, small);
        let date = child(
            "SysDateTimePick32",
            "",
            WS_TABSTOP | DTS_SHORTDATEFORMAT,
            24,
            161,
            205,
            34,
            202,
            body,
        );
        SendMessageW(
            date,
            DTM_SETFORMATW,
            0,
            wide("dd MMM yyyy").as_ptr() as LPARAM,
        );
        pick_date(
            date,
            task.as_ref()
                .map(|t| parse_date(&t.date))
                .unwrap_or_else(|| parse_date(day)),
        );
        let all_day = task.as_ref().and_then(|t| t.minute).is_none();
        let time = child(
            "SysDateTimePick32",
            "",
            WS_TABSTOP | DTS_TIMEFORMAT | DTS_UPDOWN,
            244,
            161,
            188,
            34,
            203,
            body,
        );
        SendMessageW(time, DTM_SETFORMATW, 0, wide("HH:mm").as_ptr() as LPARAM);
        let default_minute = task.as_ref().and_then(|t| t.minute).unwrap_or(9 * 60);
        pick_time(time, default_minute);
        EnableWindow(time, if all_day { 0 } else { 1 });
        button("Today", 24, 203, 96, 28, 104);
        button("Tomorrow", 128, 203, 101, 28, 105);
        let all_day_button = child(
            "BUTTON",
            "All day (no reminder time)",
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            244,
            203,
            188,
            28,
            106,
            small,
        );
        SendMessageW(
            all_day_button,
            BM_SETCHECK,
            if all_day {
                BST_CHECKED as usize
            } else {
                BST_UNCHECKED as usize
            },
            0,
        );
        let status = label(status_text(all_day), 24, 240, 408, 28, 309, small);
        child(
            "STATIC", "", 0x10, // SS_ETCHEDHORZ
            24, 270, 408, 1, 310, small,
        );
        if task.is_some() {
            button("Delete", 24, 278, 90, 32, 103);
        }
        button("Cancel", 239, 278, 88, 32, 102);
        button(
            if task.is_some() {
                "Save changes"
            } else {
                "Add task"
            },
            335,
            278,
            97,
            32,
            101,
        );
        EDITOR.with(|e| {
            *e.borrow_mut() = Some(Editor {
                hwnd: h,
                id: task.map(|t| t.id),
                title,
                date,
                time,
                all_day,
                all_day_button,
                status,
                bg,
                input,
                body,
                heading,
                small,
            })
        });
        if show {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            SetFocus(title);
        }
    }
}
fn status_text(all_day: bool) -> &'static str {
    if all_day {
        "All-day task. No time reminder is set."
    } else {
        "Island will remind you at the selected time while it is running."
    }
}
unsafe fn capture_preview(h: HWND, filename: &str) -> std::io::Result<()> {
    // Render only our own test dialog, without activating it.
    ShowWindow(h, SW_SHOWNOACTIVATE);
    UpdateWindow(h);
    std::thread::sleep(std::time::Duration::from_millis(100));
    UpdateWindow(h);
    let mut r: RECT = zeroed();
    GetWindowRect(h, &mut r);
    let (w, height) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -height;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut raw = null_mut();
    let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
    if bitmap.is_null() || raw.is_null() {
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        return Err(std::io::Error::last_os_error());
    }
    let old = SelectObject(dc, bitmap);
    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> i32;
    }
    if PrintWindow(h, dc, 0) == 0 {
        PrintWindow(h, dc, 2);
    }
    ShowWindow(h, SW_HIDE);
    let pixels = std::slice::from_raw_parts(raw.cast::<u8>(), (w * height * 4) as usize);
    let mut p = tiny_skia::Pixmap::new(w as u32, height as u32)
        .ok_or_else(|| std::io::Error::other("preview allocation"))?;
    for (dst, src) in p.data_mut().chunks_exact_mut(4).zip(pixels.chunks_exact(4)) {
        dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    std::fs::create_dir_all("images")?;
    p.save_png(filename).map_err(std::io::Error::other)
}
pub fn check_editor(owner: HWND) -> bool {
    open_inner(owner, None, &crate::todo::now().date, false);
    let controls = EDITOR.with(|e| {
        e.borrow()
            .as_ref()
            .map(|e| (e.hwnd, e.title, e.date, e.time))
    });
    if let Some((h, title, date, time)) = controls {
        unsafe {
            set_text(title, "Review project notes");
            pick_time(time, 14 * 60 + 30);
            SendMessageW(h, WM_COMMAND, 106, 0);
            if let Err(e) = capture_preview(h, "images/preview-task-form.png") {
                eprintln!("Form preview: {e}");
            }
            set_text(title, "Native task test");
            SendMessageW(h, WM_COMMAND, 105, 0);
            if date_text(date)
                != format!(
                    "{:04}-{:02}-{:02}",
                    tomorrow().wYear,
                    tomorrow().wMonth,
                    tomorrow().wDay
                )
            {
                DestroyWindow(h);
                return false;
            }
            SendMessageW(h, WM_COMMAND, 104, 0);
            pick_time(time, 9 * 60);
            SendMessageW(h, WM_COMMAND, 106, 0);
            if !EDITOR.with(|e| {
                e.borrow().as_ref().is_some_and(|e| {
                    e.all_day
                        && SendMessageW(e.all_day_button, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
                        && IsWindowEnabled(e.time) == 0
                })
            }) {
                DestroyWindow(h);
                return false;
            }
            if let Err(e) = capture_preview(h, "images/preview-task-form-all-day.png") {
                eprintln!("All-day form preview: {e}");
            }
            SendMessageW(h, WM_COMMAND, 106, 0);
            if IsWindowEnabled(time) == 0 {
                DestroyWindow(h);
                return false;
            }
            pick_time(time, 9 * 60);
            SendMessageW(h, WM_COMMAND, 101, 0);
        }
        !is_open()
    } else {
        false
    }
}
unsafe fn draw_button(d: &DRAWITEMSTRUCT) {
    if d.CtlType != ODT_BUTTON {
        return;
    }
    let selected = d.itemState & ODS_SELECTED != 0;
    let primary = d.CtlID == 101;
    let fill = if primary {
        if selected {
            rgb(5, 96, 78)
        } else {
            ACCENT
        }
    } else if d.CtlID == 103 {
        if selected {
            rgb(251, 211, 214)
        } else {
            rgb(255, 232, 234)
        }
    } else if selected {
        rgb(209, 220, 232)
    } else {
        SECONDARY
    };
    let brush = CreateSolidBrush(fill);
    let old_brush = SelectObject(d.hDC, brush);
    let old_pen = SelectObject(d.hDC, GetStockObject(NULL_PEN));
    let r = d.rcItem;
    let bg = CreateSolidBrush(BG);
    FillRect(d.hDC, &r, bg);
    DeleteObject(bg);
    let radius = ((GetDpiForSystem().max(96) as f32 / 96.) * 8.).round() as i32;
    RoundRect(d.hDC, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(d.hDC, old_brush);
    SelectObject(d.hDC, old_pen);
    DeleteObject(brush);
    SetBkMode(d.hDC, TRANSPARENT as i32);
    SetTextColor(
        d.hDC,
        if primary {
            rgb(255, 255, 255)
        } else if d.CtlID == 103 {
            ERROR
        } else {
            INK
        },
    );
    let font = EDITOR.with(|e| e.borrow().as_ref().map(|e| e.body));
    let old_font = font.map(|f| SelectObject(d.hDC, f));
    let mut r = d.rcItem;
    DrawTextW(
        d.hDC,
        wide(&text(d.hwndItem)).as_ptr(),
        -1,
        &mut r,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    if let Some(f) = old_font {
        SelectObject(d.hDC, f);
    }
    if d.itemState & ODS_FOCUS != 0 {
        let mut focus = r;
        focus.left += 3;
        focus.top += 3;
        focus.right -= 3;
        focus.bottom -= 3;
        DrawFocusRect(d.hDC, &focus);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => {
            let mut r: RECT = zeroed();
            GetClientRect(h, &mut r);
            let brush = EDITOR.with(|e| e.borrow().as_ref().map(|e| e.bg));
            let b = brush.unwrap_or_else(|| CreateSolidBrush(BG));
            FillRect(w as HDC, &r, b);
            if brush.is_none() {
                DeleteObject(b);
            }
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = w as HDC;
            let id = GetDlgCtrlID(l as HWND);
            let b = EDITOR.with(|e| {
                e.borrow()
                    .as_ref()
                    .map(|e| if m == WM_CTLCOLOREDIT { e.input } else { e.bg })
            });
            if let Some(b) = b {
                SetBkColor(hdc, if m == WM_CTLCOLOREDIT { INPUT } else { BG });
                SetTextColor(
                    hdc,
                    if m == WM_CTLCOLOREDIT || matches!(id, 301 | 303 | 304 | 305 | 106) {
                        INK
                    } else if id == 309 && text(l as HWND).starts_with("Not saved") {
                        ERROR
                    } else {
                        MUTED
                    },
                );
                b as isize
            } else {
                DefWindowProcW(h, m, w, l)
            }
        }
        WM_DRAWITEM => {
            if l != 0 {
                draw_button(&*(l as *const DRAWITEMSTRUCT));
            }
            1
        }
        WM_COMMAND => match w & 0xffff {
            101 => {
                let data = EDITOR.with(|e| {
                    e.borrow().as_ref().map(|e| {
                        (
                            e.id,
                            text(e.title),
                            date_text(e.date),
                            if e.all_day {
                                String::new()
                            } else {
                                time_text(e.time)
                            },
                            e.status,
                        )
                    })
                });
                if let Some((id, title, date, time, status)) = data {
                    let mut result = Err(std::io::Error::other("Island unavailable"));
                    crate::with_app(|a| {
                        let jump = id.is_none()
                            || id
                                .and_then(|id| a.todo.tasks.iter().find(|t| t.id == id))
                                .is_some_and(|t| t.date != date);
                        result = a.todo.put(id, &title, &date, &time);
                        if result.is_ok() {
                            if jump {
                                a.saved_task_date(a.owner, &date);
                            } else {
                                a.todo_updated(a.owner);
                            }
                        }
                    });
                    match result {
                        Ok(()) => {
                            DestroyWindow(h);
                        }
                        Err(e) => {
                            if IsWindowVisible(h) == 0 {
                                DestroyWindow(h);
                            } else {
                                set_text(status, &format!("Not saved: {e}"));
                            }
                        }
                    }
                }
                0
            }
            102 => {
                DestroyWindow(h);
                0
            }
            103 => {
                let id = EDITOR.with(|e| e.borrow().as_ref().and_then(|e| e.id));
                if let Some(id) = id {
                    if MessageBoxW(
                        h,
                        wide("Delete this task?").as_ptr(),
                        wide("Dynamic Island").as_ptr(),
                        MB_YESNO | MB_ICONQUESTION,
                    ) == IDYES
                    {
                        let mut result = Err(std::io::Error::other("Island unavailable"));
                        crate::with_app(|a| {
                            result = a.todo.delete(id);
                            if result.is_ok() {
                                a.todo_updated(a.owner);
                            }
                        });
                        if result.is_ok() {
                            DestroyWindow(h);
                        } else {
                            MessageBoxW(
                                h,
                                wide("Could not delete task.").as_ptr(),
                                wide("Dynamic Island").as_ptr(),
                                MB_OK | MB_ICONWARNING,
                            );
                        }
                    }
                }
                0
            }
            104 | 105 => {
                if let Some(date) = EDITOR.with(|e| e.borrow().as_ref().map(|e| e.date)) {
                    pick_date(
                        date,
                        if w & 0xffff == 104 {
                            local_date()
                        } else {
                            tomorrow()
                        },
                    );
                }
                0
            }
            106 => {
                let fields = EDITOR.with(|e| {
                    let mut e = e.borrow_mut();
                    e.as_mut().map(|e| {
                        e.all_day = !e.all_day;
                        (e.time, e.all_day_button, e.status, e.all_day)
                    })
                });
                if let Some((time, button, status, all_day)) = fields {
                    EnableWindow(time, if all_day { 0 } else { 1 });
                    SendMessageW(
                        button,
                        BM_SETCHECK,
                        if all_day {
                            BST_CHECKED as usize
                        } else {
                            BST_UNCHECKED as usize
                        },
                        0,
                    );
                    set_text(status, status_text(all_day));
                    InvalidateRect(button, null(), 1);
                }
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        },
        WM_CLOSE => {
            DestroyWindow(h);
            0
        }
        WM_NCDESTROY => {
            EDITOR.with(|e| e.borrow_mut().take());
            DefWindowProcW(h, m, w, l)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
