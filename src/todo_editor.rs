use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::*,
        HiDpi::{GetDpiForSystem, GetDpiForWindow},
        Input::KeyboardAndMouse::{EnableWindow, GetFocus, IsWindowEnabled, SetFocus},
        WindowsAndMessaging::*,
    },
};

const WIDTH: i32 = 520;
const HEIGHT: i32 = 448;
const BG: u32 = rgb(17, 21, 29);
const CARD: u32 = rgb(24, 30, 40);
const FIELD: u32 = rgb(34, 42, 55);
const LINE: u32 = rgb(53, 64, 80);
const TEXT: u32 = rgb(240, 245, 251);
const MUTED: u32 = rgb(155, 170, 190);
const ACCENT: u32 = rgb(78, 213, 172);
const INK: u32 = rgb(14, 30, 26);
const ERROR: u32 = rgb(255, 153, 148);
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Day {
    year: i32,
    month: i32,
    day: i32,
}
impl Day {
    fn parse(s: &str) -> Option<Self> {
        if !crate::todo::valid_date(s) {
            return None;
        }
        Some(Self {
            year: s[..4].parse().ok()?,
            month: s[5..7].parse().ok()?,
            day: s[8..].parse().ok()?,
        })
    }
    fn today() -> Self {
        Self::parse(&crate::todo::now().date).expect("Windows local date")
    }
    fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
    fn first(self) -> Self {
        Self { day: 1, ..self }
    }
    fn shift(self, days: i32) -> Option<Self> {
        Self::parse(&crate::todo::shift_date(&self.iso(), days)?)
    }
    fn shift_month(self, delta: i32) -> Option<Self> {
        let i = self.year * 12 + self.month - 1 + delta;
        let year = i.div_euclid(12);
        (1601..=9999).contains(&year).then_some(Self {
            year,
            month: i.rem_euclid(12) + 1,
            day: 1,
        })
    }
    // Gregorian weekday using Monday as index 0.
    fn weekday(self) -> usize {
        let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = self.year - i32::from(self.month < 3);
        ((y + y / 4 - y / 100 + y / 400 + offsets[(self.month - 1) as usize] + self.day + 6) % 7)
            as usize
    }
    fn label(self) -> String {
        format!(
            "{} {} {}",
            self.day,
            &MONTHS[(self.month - 1) as usize][..3],
            self.year
        )
    }
    fn grid(self) -> Vec<Option<Day>> {
        let first = self.first();
        let offset = first.weekday() as i32;
        (0..42).map(|i| first.shift(i - offset)).collect()
    }
}

struct Editor {
    hwnd: HWND,
    id: Option<u64>,
    title: HWND,
    time: HWND,
    selected: Day,
    month: Day,
    today: Day,
    all_day: bool,
    days: Vec<Option<Day>>,
    cells: Vec<HWND>,
    controls: Vec<HWND>,
    timed_controls: Vec<HWND>,
    mode_controls: [HWND; 2],
    error: String,
    scale: f32,
    field_brush: HBRUSH,
    bg_brush: HBRUSH,
    body: HFONT,
    heading: HFONT,
    small: HFONT,
    big_time: HFONT,
}
impl Editor {
    fn s(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.s(x),
            top: self.s(y),
            right: self.s(x + w),
            bottom: self.s(y + h),
        }
    }
}
impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            for b in [self.field_brush, self.bg_brush] {
                if !b.is_null() {
                    DeleteObject(b);
                }
            }
            for f in [self.body, self.heading, self.small, self.big_time] {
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
unsafe fn set_text(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
fn parse_clock(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    if h.is_empty()
        || h.len() > 2
        || m.len() != 2
        || !h.bytes().all(|b| b.is_ascii_digit())
        || !m.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
fn minute_text(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}
fn redraw(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn clear_error(h: HWND) {
    EDITOR.with(|e| {
        if let Ok(mut s) = e.try_borrow_mut() {
            if let Some(a) = s.as_mut() {
                a.error.clear();
            }
        }
    });
    redraw(h);
}
unsafe fn refresh_calendar(h: HWND, focus_selected: bool) {
    let updates = EDITOR.with(|e| {
        let mut s = e.borrow_mut();
        let a = s.as_mut()?;
        a.days = a.month.grid();
        Some((
            a.cells
                .iter()
                .copied()
                .zip(a.days.iter().copied())
                .collect::<Vec<_>>(),
            a.selected,
            a.controls.clone(),
        ))
    });
    if let Some((cells, chosen, controls)) = updates {
        let mut target = null_mut();
        for (button, day) in cells {
            if let Some(day) = day {
                set_text(button, &day.iso());
                EnableWindow(button, 1);
                let style = GetWindowLongPtrW(button, GWL_STYLE) as u32;
                // One calendar tab stop: arrow keys navigate between dates.
                SetWindowLongPtrW(
                    button,
                    GWL_STYLE,
                    ((style & !WS_TABSTOP) | if day == chosen { WS_TABSTOP } else { 0 }) as isize,
                );
                if day == chosen {
                    target = button;
                }
            } else {
                set_text(button, "");
                EnableWindow(button, 0);
            }
            InvalidateRect(button, null(), 0);
        }
        // If the user browses a different month, keep a keyboard entry point.
        if target.is_null() {
            if let Some(button) = EDITOR.with(|e| {
                e.borrow().as_ref().and_then(|a| {
                    a.cells
                        .iter()
                        .zip(a.days.iter())
                        .find_map(|(b, d)| d.filter(|d| d.month == a.month.month).map(|_| *b))
                })
            }) {
                let style = GetWindowLongPtrW(button, GWL_STYLE) as u32;
                SetWindowLongPtrW(button, GWL_STYLE, (style | WS_TABSTOP) as isize);
            }
        }
        for c in controls {
            InvalidateRect(c, null(), 0);
        }
        if focus_selected && !target.is_null() {
            SetFocus(target);
        }
        redraw(h);
    }
}
unsafe fn select_day(h: HWND, day: Day, focus_selected: bool) {
    EDITOR.with(|e| {
        if let Some(a) = e.borrow_mut().as_mut() {
            a.selected = day;
            a.month = day.first();
            a.error.clear();
        }
    });
    refresh_calendar(h, focus_selected);
}
unsafe fn change_month(h: HWND, delta: i32) {
    EDITOR.with(|e| {
        if let Some(a) = e.borrow_mut().as_mut() {
            if let Some(m) = a.month.shift_month(delta) {
                a.month = m;
            }
        }
    });
    refresh_calendar(h, false);
}
unsafe fn set_mode(h: HWND, all_day: bool) {
    let handles = EDITOR.with(|e| {
        let mut s = e.borrow_mut();
        let a = s.as_mut()?;
        a.all_day = all_day;
        a.error.clear();
        Some((a.time, a.mode_controls, a.timed_controls.clone()))
    });
    if let Some((time, modes, timed)) = handles {
        EnableWindow(time, if all_day { 0 } else { 1 });
        for ctl in timed {
            EnableWindow(ctl, if all_day { 0 } else { 1 });
            InvalidateRect(ctl, null(), 0);
        }
        for ctl in modes {
            InvalidateRect(ctl, null(), 0);
        }
        redraw(h);
    }
}
unsafe fn set_minute(h: HWND, m: u16) {
    if let Some(time) = EDITOR.with(|e| e.borrow().as_ref().map(|a| a.time)) {
        set_text(time, &minute_text(m));
        clear_error(h);
    }
}
unsafe fn step_time(h: HWND, delta: i32) {
    let data = EDITOR.with(|e| e.borrow().as_ref().map(|a| (a.time, a.all_day)));
    if let Some((time, false)) = data {
        let m = parse_clock(&text(time)).unwrap_or(9 * 60);
        set_minute(h, (m as i32 + delta).clamp(0, 1439) as u16);
    }
}
pub unsafe fn handle_message(msg: &mut MSG) -> bool {
    let info = EDITOR.with(|e| {
        e.borrow()
            .as_ref()
            .map(|a| (a.hwnd, a.time, a.selected, a.cells.contains(&msg.hwnd)))
    });
    if let Some((h, time, selected, calendar)) = info {
        if msg.hwnd == h || IsChild(h, msg.hwnd) != 0 {
            if msg.message == WM_KEYDOWN {
                let k = msg.wParam;
                if k == 13 || k == 27 {
                    SendMessageW(h, WM_COMMAND, if k == 13 { 101 } else { 102 }, 0);
                    return true;
                }
                if calendar {
                    let delta = match k {
                        37 => Some(-1),
                        38 => Some(-7),
                        39 => Some(1),
                        40 => Some(7),
                        _ => None,
                    };
                    if let Some(delta) = delta {
                        if let Some(d) =
                            Day::parse(&text(msg.hwnd)).unwrap_or(selected).shift(delta)
                        {
                            select_day(h, d, true);
                        }
                        return true;
                    }
                }
                if msg.hwnd == time && (k == 38 || k == 40) {
                    step_time(h, if k == 38 { 15 } else { -15 });
                    return true;
                }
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
    if let Some(h) = EDITOR.with(|e| e.borrow().as_ref().map(|a| a.hwnd)) {
        unsafe {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
        return;
    }
    unsafe {
        let inst = GetModuleHandleW(null());
        let class = wide("DynamicIslandTodoEditorModern");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(proc);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.style = CS_DROPSHADOW;
        RegisterClassW(&wc);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let dpi = GetDpiForWindow(owner)
            .max(96)
            .max(GetDpiForSystem().max(96));
        let scale = (dpi as f32 / 96.)
            .min(((info.rcWork.right - info.rcWork.left - 12) as f32 / WIDTH as f32).max(0.5))
            .min(((info.rcWork.bottom - info.rcWork.top - 12) as f32 / HEIGHT as f32).max(0.5));
        let s = |n: i32| (n as f32 * scale).round() as i32;
        let (width, height) = (s(WIDTH), s(HEIGHT));
        let mut r: RECT = zeroed();
        GetWindowRect(owner, &mut r);
        let x = ((r.left + r.right - width) / 2).clamp(
            info.rcWork.left,
            (info.rcWork.right - width).max(info.rcWork.left),
        );
        let y = (r.bottom + s(12)).clamp(
            info.rcWork.top,
            (info.rcWork.bottom - height).max(info.rcWork.top),
        );
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide(if task.is_some() {
                "Dynamic Island — Edit task"
            } else {
                "Dynamic Island — Add task"
            })
            .as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN | WS_SYSMENU,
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
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, s(22), s(22));
        if !region.is_null() && SetWindowRgn(h, region, 0) == 0 {
            DeleteObject(region);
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
        let body = font(15, 400);
        let heading = font(23, 600);
        let small = font(12, 400);
        let big_time = font(23, 500);
        let child = |cls: &str, value: &str, styles, x, y, w, hh, id: usize, face: HFONT| {
            let c = CreateWindowExW(
                0,
                wide(cls).as_ptr(),
                wide(value).as_ptr(),
                WS_CHILD | WS_VISIBLE | styles,
                s(x),
                s(y),
                s(w),
                s(hh),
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
        let button = |value: &str, x, y, w, hh, id: usize| {
            child(
                "BUTTON",
                value,
                BS_OWNERDRAW as u32 | if id < 500 { WS_TABSTOP } else { 0 },
                x,
                y,
                w,
                hh,
                id,
                small,
            )
        };
        let title = child(
            "EDIT",
            task.as_ref().map(|t| t.title.as_str()).unwrap_or(""),
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            36,
            105,
            448,
            25,
            201,
            body,
        );
        SendMessageW(
            title,
            EM_SETCUEBANNER,
            0,
            wide("What do you need to do?").as_ptr() as LPARAM,
        );
        SendMessageW(title, EM_SETLIMITTEXT, 360, 0);
        SendMessageW(
            title,
            EM_SETMARGINS,
            (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
            0,
        );
        let close = button("×", 464, 16, 32, 32, 102);
        let prev = button("‹", 235, 156, 24, 27, 108);
        let next = button("›", 261, 156, 24, 27, 109);
        let cells: Vec<HWND> = (0..42)
            .map(|i| {
                button(
                    "",
                    34 + ((i % 7) as i32) * 36,
                    205 + ((i / 7) as i32) * 23,
                    33,
                    22,
                    500 + i,
                )
            })
            .collect();
        let today_button = button("Today", 38, 345, 112, 25, 104);
        let tomorrow_button = button("Tomorrow", 158, 345, 124, 25, 105);
        let all_day_button = button("All day", 320, 188, 80, 31, 106);
        let timed_button = button("Set time", 404, 188, 80, 31, 107);
        let default_minute = task.as_ref().and_then(|t| t.minute).unwrap_or(9 * 60);
        let time = child(
            "EDIT",
            &minute_text(default_minute),
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_CENTER as u32,
            353,
            240,
            98,
            29,
            203,
            big_time,
        );
        SendMessageW(time, EM_SETLIMITTEXT, 5, 0);
        let minus = button("−", 323, 234, 29, 36, 110);
        let plus = button("+", 452, 234, 29, 36, 111);
        let p1 = button("09:00", 320, 283, 51, 29, 112);
        let p2 = button("12:00", 376, 283, 51, 29, 113);
        let p3 = button("18:00", 432, 283, 52, 29, 114);
        let cancel = button("Cancel", 306, 406, 86, 34, 115);
        let save = button(
            if task.is_some() {
                "Save changes"
            } else {
                "Add task"
            },
            400,
            406,
            96,
            34,
            101,
        );
        let mut controls = vec![
            close,
            prev,
            next,
            today_button,
            tomorrow_button,
            all_day_button,
            timed_button,
            minus,
            plus,
            p1,
            p2,
            p3,
            cancel,
            save,
        ];
        if task.is_some() {
            controls.push(button("Delete", 24, 406, 80, 34, 103));
        }
        let today = Day::today();
        let selected = task
            .as_ref()
            .and_then(|t| Day::parse(&t.date))
            .or_else(|| Day::parse(day))
            .unwrap_or(today);
        let all_day = task.as_ref().and_then(|t| t.minute).is_none();
        EDITOR.with(|e| {
            *e.borrow_mut() = Some(Editor {
                hwnd: h,
                id: task.map(|t| t.id),
                title,
                time,
                selected,
                month: selected.first(),
                today,
                all_day,
                days: vec![],
                cells,
                controls,
                timed_controls: vec![minus, plus, p1, p2, p3],
                mode_controls: [all_day_button, timed_button],
                error: String::new(),
                scale,
                field_brush: CreateSolidBrush(FIELD),
                bg_brush: CreateSolidBrush(BG),
                body,
                heading,
                small,
                big_time,
            })
        });
        refresh_calendar(h, false);
        set_mode(h, all_day);
        if show {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            SetFocus(title);
        }
    }
}
unsafe fn rounded(dc: HDC, r: RECT, radius: i32, fill: u32, outline: Option<u32>) {
    let brush = CreateSolidBrush(fill);
    let old_b = SelectObject(dc, brush);
    let pen = outline.map(|c| CreatePen(PS_SOLID, 1, c));
    let old_p = SelectObject(dc, pen.unwrap_or_else(|| GetStockObject(NULL_PEN)));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, old_b);
    SelectObject(dc, old_p);
    DeleteObject(brush);
    if let Some(p) = pen {
        DeleteObject(p);
    }
}
unsafe fn draw_text(dc: HDC, s: &str, mut r: RECT, font: HFONT, color: u32, flags: u32) {
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}
unsafe fn draw_form(a: &Editor, dc: HDC) {
    let mut r: RECT = zeroed();
    GetClientRect(a.hwnd, &mut r);
    FillRect(dc, &r, a.bg_brush);
    rounded(dc, r, a.s(22), BG, Some(LINE));
    let t = |value: &str, x, y, w, h, font, color, flags| {
        draw_text(dc, value, a.rect(x, y, w, h), font, color, flags)
    };
    t(
        if a.id.is_some() {
            "Edit task"
        } else {
            "New task"
        },
        24,
        16,
        420,
        34,
        a.heading,
        TEXT,
        DT_SINGLELINE,
    );
    t(
        "Plan a task and an optional reminder.",
        24,
        48,
        420,
        21,
        a.small,
        MUTED,
        DT_SINGLELINE,
    );
    t("TASK NAME", 24, 77, 472, 16, a.small, MUTED, DT_SINGLELINE);
    let focus = GetFocus();
    rounded(
        dc,
        a.rect(24, 94, 472, 45),
        a.s(14),
        FIELD,
        Some(if focus == a.title { ACCENT } else { LINE }),
    );
    rounded(dc, a.rect(24, 148, 272, 226), a.s(18), CARD, Some(LINE));
    rounded(dc, a.rect(308, 148, 188, 226), a.s(18), CARD, Some(LINE));
    t(
        &format!("{} {}", MONTHS[(a.month.month - 1) as usize], a.month.year),
        38,
        162,
        193,
        24,
        a.body,
        TEXT,
        DT_SINGLELINE,
    );
    for (i, day) in ["M", "T", "W", "T", "F", "S", "S"].into_iter().enumerate() {
        t(
            day,
            34 + i as i32 * 36,
            191,
            33,
            16,
            a.small,
            MUTED,
            DT_CENTER | DT_SINGLELINE,
        );
    }
    t("REMINDER", 320, 161, 164, 18, a.small, MUTED, DT_SINGLELINE);
    rounded(
        dc,
        a.rect(320, 231, 164, 44),
        a.s(13),
        FIELD,
        Some(if focus == a.time && !a.all_day {
            ACCENT
        } else {
            LINE
        }),
    );
    t(
        if a.all_day {
            "No time reminder. This task stays in your daily agenda."
        } else {
            "24-hour time · type directly or use the quick presets. Island must be running."
        },
        320,
        322,
        164,
        49,
        a.small,
        MUTED,
        DT_WORDBREAK,
    );
    let status = if !a.error.is_empty() {
        a.error.clone()
    } else if a.all_day {
        format!("{}  ·  All day", a.selected.label())
    } else {
        format!("{}  ·  {} reminder", a.selected.label(), text(a.time))
    };
    t(
        &status,
        24,
        383,
        472,
        18,
        a.small,
        if a.error.is_empty() { MUTED } else { ERROR },
        DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}
unsafe fn draw_button(d: &DRAWITEMSTRUCT) {
    if d.CtlType != ODT_BUTTON {
        return;
    }
    EDITOR.with(|cell| {
        let Ok(s) = cell.try_borrow() else {
            return;
        };
        let Some(a) = s.as_ref() else {
            return;
        };
        let id = d.CtlID as usize;
        let pressed = d.itemState & ODS_SELECTED != 0;
        let hot = d.itemState & ODS_HOTLIGHT != 0;
        let disabled = d.itemState & ODS_DISABLED != 0;
        let mut name = text(d.hwndItem);
        let day = if id >= 500 { Day::parse(&name) } else { None };
        if let Some(day) = day {
            name = day.day.to_string();
        }
        let selected = day == Some(a.selected)
            || (id == 106 && a.all_day)
            || (id == 107 && !a.all_day)
            || (id == 104 && a.selected == a.today)
            || (id == 105 && a.selected == a.today.shift(1).unwrap_or(a.today));
        let today = day == Some(a.today);
        let card = id >= 500
            || matches!(
                id,
                104 | 105 | 106 | 107 | 108 | 109 | 110 | 111 | 112 | 113 | 114
            );
        let background = if matches!(id, 110 | 111) {
            FIELD
        } else if card {
            CARD
        } else {
            BG
        };
        let (mut fill, mut color, outline) = if id == 101 {
            (ACCENT, INK, None)
        } else if id == 103 {
            (rgb(57, 35, 45), ERROR, None)
        } else if selected {
            (ACCENT, INK, None)
        } else if today {
            (CARD, ACCENT, Some(ACCENT))
        } else if id >= 500 {
            (
                CARD,
                if day.is_some_and(|d| d.month == a.month.month && d.year == a.month.year) {
                    TEXT
                } else {
                    rgb(99, 114, 136)
                },
                None,
            )
        } else if matches!(id, 110 | 111) {
            (FIELD, TEXT, None)
        } else {
            (FIELD, TEXT, None)
        };
        if disabled {
            fill = background;
            color = rgb(91, 103, 121);
        }
        if !disabled && !selected && id != 101 && (pressed || hot) {
            fill = rgb(51, 65, 82);
        }
        if pressed && (selected || id == 101) {
            fill = rgb(49, 175, 139);
        }
        let brush = CreateSolidBrush(background);
        FillRect(d.hDC, &d.rcItem, brush);
        DeleteObject(brush);
        let mut r = d.rcItem;
        if id >= 500 {
            r.left += a.s(1);
            r.top += a.s(1);
            r.right -= a.s(1);
            r.bottom -= a.s(1);
        }
        rounded(
            d.hDC,
            r,
            a.s(if id >= 500 { 12 } else { 10 }),
            fill,
            outline,
        );
        let face = if matches!(id, 102 | 108 | 109 | 110 | 111) {
            a.body
        } else {
            a.small
        };
        draw_text(
            d.hDC,
            &name,
            d.rcItem,
            face,
            color,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        if d.itemState & ODS_FOCUS != 0 {
            let focus = RECT {
                left: r.left + 2,
                top: r.top + 2,
                right: r.right - 2,
                bottom: r.bottom - 2,
            };
            let pen = CreatePen(
                PS_SOLID,
                1,
                if selected || id == 101 { INK } else { ACCENT },
            );
            let old = SelectObject(d.hDC, pen);
            let b = SelectObject(d.hDC, GetStockObject(NULL_BRUSH));
            RoundRect(
                d.hDC,
                focus.left,
                focus.top,
                focus.right,
                focus.bottom,
                a.s(8),
                a.s(8),
            );
            SelectObject(d.hDC, b);
            SelectObject(d.hDC, old);
            DeleteObject(pen);
        }
    });
}
unsafe fn show_error(h: HWND, msg: String) {
    EDITOR.with(|e| {
        if let Some(a) = e.borrow_mut().as_mut() {
            a.error = format!("Not saved: {msg}");
        }
    });
    redraw(h);
}
unsafe fn save(h: HWND) {
    let data = EDITOR.with(|e| {
        e.borrow().as_ref().map(|a| {
            (
                a.id,
                text(a.title),
                a.selected.iso(),
                a.all_day,
                text(a.time),
            )
        })
    });
    if let Some((id, title, date, all_day, raw)) = data {
        let time = if all_day {
            String::new()
        } else if let Some(m) = parse_clock(&raw) {
            minute_text(m)
        } else {
            show_error(h, "Enter a valid time (HH:mm).".into());
            return;
        };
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
            Err(e) => show_error(h, e.to_string()),
        }
    }
}
unsafe fn delete(h: HWND) {
    let id = EDITOR.with(|e| e.borrow().as_ref().and_then(|a| a.id));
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
                show_error(h, "Could not delete task.".into());
            }
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            EDITOR.with(|e| {
                if let Ok(s) = e.try_borrow() {
                    if let Some(a) = s.as_ref() {
                        draw_form(a, dc);
                    }
                }
            });
            EndPaint(h, &ps);
            0
        }
        WM_NCHITTEST => {
            let mut point = POINT {
                x: l as u16 as i16 as i32,
                y: ((l as usize >> 16) as u16 as i16) as i32,
            };
            ScreenToClient(h, &mut point);
            let header = EDITOR.with(|e| {
                e.borrow()
                    .as_ref()
                    .is_some_and(|a| point.y >= 0 && point.y < a.s(70) && point.x < a.s(456))
            });
            if header {
                HTCAPTION as isize
            } else {
                DefWindowProcW(h, m, w, l)
            }
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let id = GetDlgCtrlID(l as HWND);
            let b = EDITOR.with(|e| {
                e.try_borrow()
                    .ok()
                    .and_then(|s| s.as_ref().map(|a| (a.field_brush, a.bg_brush, a.all_day)))
            });
            if let Some((field, bg, all_day)) = b {
                let input = matches!(id, 201 | 203);
                let dc = w as HDC;
                SetBkColor(dc, if input { FIELD } else { BG });
                SetTextColor(dc, if id == 203 && all_day { MUTED } else { TEXT });
                if input {
                    field as isize
                } else {
                    bg as isize
                }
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
        WM_COMMAND => {
            let id = (w & 0xffff) as usize;
            let notification = ((w >> 16) & 0xffff) as u32;
            match id {
                101 => save(h),
                102 | 115 => {
                    DestroyWindow(h);
                }
                103 => delete(h),
                104 => select_day(h, Day::today(), false),
                105 => {
                    if let Some(day) = Day::today().shift(1) {
                        select_day(h, day, false);
                    }
                }
                106 => set_mode(h, true),
                107 => set_mode(h, false),
                108 => change_month(h, -1),
                109 => change_month(h, 1),
                110 => step_time(h, -15),
                111 => step_time(h, 15),
                112 => set_minute(h, 9 * 60),
                113 => set_minute(h, 12 * 60),
                114 => set_minute(h, 18 * 60),
                201 | 203 => {
                    if notification == EN_CHANGE {
                        clear_error(h);
                    } else {
                        redraw(h);
                    }
                }
                500..=541 => {
                    let day = EDITOR.with(|e| {
                        e.borrow()
                            .as_ref()
                            .and_then(|a| a.days.get(id - 500).copied().flatten())
                    });
                    if let Some(day) = day {
                        select_day(h, day, true);
                    }
                }
                _ => return DefWindowProcW(h, m, w, l),
            }
            0
        }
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
    let controls = EDITOR.with(|e| e.borrow().as_ref().map(|a| (a.hwnd, a.title, a.time)));
    let Some((h, title, time)) = controls else {
        return false;
    };
    unsafe {
        set_text(title, "Review project notes");
        SendMessageW(h, WM_COMMAND, 107, 0);
        set_minute(h, 14 * 60 + 30);
        if let Err(e) = capture_preview(h, "images/preview-task-form.png") {
            eprintln!("Form preview: {e}");
        }
        let today = Day::today();
        SendMessageW(h, WM_COMMAND, 105, 0);
        let tomorrow = EDITOR.with(|e| e.borrow().as_ref().map(|a| a.selected));
        if tomorrow != today.shift(1) {
            DestroyWindow(h);
            return false;
        }
        // Browsing a month must not silently change the selected date.
        SendMessageW(h, WM_COMMAND, 109, 0);
        let browsed = EDITOR.with(|e| e.borrow().as_ref().map(|a| (a.selected, a.month)));
        if browsed != tomorrow.and_then(|d| d.first().shift_month(1).map(|m| (d, m))) {
            DestroyWindow(h);
            return false;
        }
        SendMessageW(h, WM_COMMAND, 108, 0);
        let cell = EDITOR.with(|e| {
            e.borrow()
                .as_ref()
                .and_then(|a| a.days.iter().position(|d| *d == Some(today)))
        });
        // Today may be outside this grid at a boundary; the quick shortcut always works.
        if let Some(i) = cell {
            SendMessageW(h, WM_COMMAND, 500 + i, 0);
            if EDITOR.with(|e| e.borrow().as_ref().map(|a| a.selected)) != Some(today) {
                DestroyWindow(h);
                return false;
            }
        }
        SendMessageW(h, WM_COMMAND, 104, 0);
        if EDITOR.with(|e| e.borrow().as_ref().map(|a| a.selected)) != Some(today) {
            DestroyWindow(h);
            return false;
        }
        SendMessageW(h, WM_COMMAND, 106, 0);
        if !EDITOR.with(|e| {
            e.borrow()
                .as_ref()
                .is_some_and(|a| a.all_day && IsWindowEnabled(a.time) == 0)
        }) {
            DestroyWindow(h);
            return false;
        }
        if let Err(e) = capture_preview(h, "images/preview-task-form-all-day.png") {
            eprintln!("All-day preview: {e}");
        }
        SendMessageW(h, WM_COMMAND, 107, 0);
        if IsWindowEnabled(time) == 0 {
            DestroyWindow(h);
            return false;
        }
        set_text(time, "25:00");
        SendMessageW(h, WM_COMMAND, 101, 0);
        if !EDITOR.with(|e| {
            e.borrow()
                .as_ref()
                .is_some_and(|a| a.error.contains("valid time"))
        }) {
            if IsWindow(h) != 0 {
                DestroyWindow(h);
            }
            return false;
        }
        SendMessageW(h, WM_COMMAND, 112, 0);
        SendMessageW(h, WM_COMMAND, 111, 0);
        if text(time) != "09:15" {
            DestroyWindow(h);
            return false;
        }
        SendMessageW(h, WM_COMMAND, 110, 0);
        set_text(title, "Native task test");
        SendMessageW(h, WM_COMMAND, 101, 0);
    }
    !is_open()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_month_grid_and_year_edges() {
        let d = Day::parse("2024-02-01").unwrap();
        assert_eq!(d.weekday(), 3);
        let grid = d.grid();
        assert!(grid.contains(&Day::parse("2024-02-29")));
        assert_eq!(grid[0].unwrap().iso(), "2024-01-29");
        assert_eq!(
            Day::parse("2026-12-31")
                .unwrap()
                .shift_month(1)
                .unwrap()
                .iso(),
            "2027-01-01"
        );
        assert_eq!(Day::parse("1601-01-01").unwrap().shift_month(-1), None);
    }
    #[test]
    fn editable_clock_validates_and_normalizes() {
        assert_eq!(parse_clock("9:30"), Some(570));
        assert_eq!(minute_text(570), "09:30");
        assert_eq!(parse_clock("23:59"), Some(1439));
        assert_eq!(parse_clock("24:00"), None);
        assert_eq!(parse_clock("09:60"), None);
        assert_eq!(parse_clock(""), None);
    }
}
