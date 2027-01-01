#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unreachable_patterns)]
mod benchmark;
mod bluetooth;
mod calendar;
mod config;
mod devices;
mod focus;
mod fullscreen;
mod layout;
mod media;
mod monitor;
mod power;
mod render;
mod todo;
mod todo_editor;
mod tray;
mod typography;
mod volume;
mod window;

use layout::{Hit, Page};
use render::{Renderer, View};
use std::{
    cell::RefCell,
    io,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{
            GetDpiForSystem, SetProcessDpiAwarenessContext,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        },
        Input::KeyboardAndMouse::{
            GetCapture, GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
            TRACKMOUSEEVENT,
        },
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "DynamicIslandRustV01";
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const ANIMATE: usize = 1;
const HOVER: usize = 2;
const COLLAPSE: usize = 3;
const PROGRESS: usize = 4;
const POPUP: usize = 5;
const FOCUS: usize = 6;
const SYSTEM: usize = 7;
const FULLSCREEN_CONFIRM: usize = 8;
const CLOCK: usize = 9;
const FX: usize = 10;
const TODAY: usize = 11;
const TODO_UNDO: usize = 12;
const TAB_FRAME: usize = 13;
const BLUETOOTH_BATTERY: usize = 14;
const TAB_DURATION_MS: u64 = 240;

struct Tween {
    from: f32,
    to: f32,
    start: Instant,
}
struct TabTransition {
    previous: tiny_skia::Pixmap,
    start: Instant,
    direction: f32,
}
struct Drag {
    start: POINT,
    anchor: POINT,
    moved: bool,
}
struct App {
    renderer: Renderer,
    owner: HWND,
    todo: todo::Store,
    calendar: calendar::Calendar,
    agenda_date: Option<String>,
    browse_calendar: calendar::Calendar,
    todo_offset: usize,
    todo_notice: (String, String),
    todo_status: String,
    undo_task: Option<todo::Task>,
    calendar_summary: String,
    config: config::Config,
    config_path: PathBuf,
    position_path: PathBuf,
    anchor: Option<POINT>,
    drag: Option<Drag>,
    monitor: monitor::Monitor,
    seek_preview: Option<f32>,
    scale: f32,
    value: f32,
    animation: Option<Tween>,
    hovered: bool,
    pinned: bool,
    visible: bool,
    fullscreen: bool,
    fullscreen_pending: bool,
    media: media::State,
    new_media: media::NewMedia,
    title_since: Instant,
    battery: power::Battery,
    worker: Option<media::Worker>,
    alert: Option<power::Alert>,
    bluetooth: Option<bluetooth::Watch>,
    bluetooth_name: String,
    bluetooth_devices: Vec<bluetooth::Device>,
    bluetooth_offset: usize,
    bluetooth_return: Page,
    bluetooth_timer: bool,
    popup: bool,
    page: Page,
    restore_page: Option<Page>,
    audio: Option<volume::Audio>,
    volume: volume::State,
    timer: focus::Timer,
    focus_done: bool,
    focus_save_error: bool,
    hover_hit: Hit,
    transition: Option<Instant>,
    tab_transition: Option<TabTransition>,
    tab_press_blocked: bool,
    progress_period: u32,
}
impl App {
    fn new(config: config::Config, config_path: PathBuf) -> io::Result<Self> {
        let position_path = config_path.with_file_name("position.txt");
        let anchor = std::fs::read_to_string(&position_path).ok().and_then(|s| {
            let (x, y) = s.trim().split_once(',')?;
            Some(POINT {
                x: x.parse().ok()?,
                y: y.parse().ok()?,
            })
        });
        Ok(Self {
            renderer: Renderer::new()?,
            owner: null_mut(),
            todo: todo::Store::load(config_path.with_file_name("todo.tsv")),
            calendar: calendar::Calendar::new(),
            agenda_date: None,
            browse_calendar: calendar::Calendar::new(),
            todo_offset: 0,
            todo_notice: (String::new(), String::new()),
            todo_status: String::new(),
            undo_task: None,
            calendar_summary: std::fs::read_to_string(
                config_path.with_file_name("calendar.summary"),
            )
            .unwrap_or_default(),
            config,
            config_path,
            position_path,
            anchor,
            drag: None,
            monitor: monitor::Monitor::new(),
            seek_preview: None,
            scale: (unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0).min(3.0)
                * config.size_percent as f32
                / 100.0,
            value: 0.,
            animation: None,
            hovered: false,
            pinned: false,
            visible: true,
            fullscreen: false,
            fullscreen_pending: false,
            media: media::State::default(),
            new_media: media::NewMedia::default(),
            title_since: Instant::now(),
            battery: power::Battery::read(),
            worker: None,
            alert: None,
            bluetooth: None,
            bluetooth_name: String::new(),
            bluetooth_devices: vec![],
            bluetooth_offset: 0,
            bluetooth_return: Page::Media,
            bluetooth_timer: false,
            popup: false,
            page: Page::Media,
            restore_page: None,
            audio: None,
            volume: volume::State::default(),
            timer: focus::Timer::new(config.focus_minutes, config.break_minutes),
            focus_done: false,
            focus_save_error: false,
            hover_hit: Hit::Other,
            transition: None,
            tab_transition: None,
            tab_press_blocked: false,
            progress_period: 0,
        })
    }
    fn selected_date(&self) -> String {
        self.agenda_date.clone().unwrap_or_else(|| todo::now().date)
    }
    fn selected_calendar(&self) -> &calendar::Calendar {
        if self.selected_date() == todo::now().date {
            &self.calendar
        } else {
            &self.browse_calendar
        }
    }
    fn agenda_rows(&self) -> Vec<todo::AgendaItem<'_>> {
        let date = self.selected_date();
        let today = todo::now().date;
        let cal = self.selected_calendar();
        let events = if cal.date == date {
            cal.events.as_slice()
        } else {
            &[]
        };
        todo::agenda(&self.todo, events, &date, &today)
    }
    fn today_len(&self) -> usize {
        self.agenda_rows().len()
    }
    fn refresh_agenda(&mut self, hwnd: HWND) {
        let date = self.selected_date();
        if date == todo::now().date {
            self.calendar.request(hwnd);
        } else {
            self.browse_calendar
                .request_day(hwnd, date, calendar::BROWSE_UPDATE);
        }
    }
    fn change_day(&mut self, hwnd: HWND, delta: Option<i32>) {
        let today = todo::now().date;
        self.agenda_date = delta
            .and_then(|d| todo::shift_date(&self.selected_date(), d))
            .filter(|d| d != &today);
        self.todo_offset = 0;
        if self.calendar.connected && self.selected_calendar().date != self.selected_date() {
            self.refresh_agenda(hwnd);
        }
        let _ = self.redraw(hwnd);
    }
    fn saved_task_date(&mut self, hwnd: HWND, date: &str) {
        self.agenda_date = (date != todo::now().date).then(|| date.to_string());
        self.todo_offset = 0;
        if self.calendar.connected && self.selected_calendar().date != self.selected_date() {
            self.refresh_agenda(hwnd);
        }
        self.todo_updated(hwnd);
    }
    fn todo_updated(&mut self, hwnd: HWND) {
        self.todo_offset = self
            .todo_offset
            .min(self.today_len().saturating_sub(1) / 3 * 3);
        self.todo_status.clear();
        self.sync_today(hwnd);
        if self.displayed() {
            let _ = self.redraw(hwnd);
        }
    }
    fn sync_today(&self, hwnd: HWND) {
        unsafe {
            KillTimer(hwnd, TODAY);
            if self.todo.has_pending() || self.calendar.connected {
                SetTimer(hwnd, TODAY, 30000, None);
            }
        }
    }
    fn todo_tick(&mut self, hwnd: HWND) {
        let n = todo::now();
        if self.calendar.should_refresh(&n.date) {
            self.calendar.request(hwnd);
        }
        if self.displayed() && !self.popup && !self.hovered && !todo_editor::is_open() {
            let local = self.todo.reminder(&n);
            match local {
                Ok(Some(notice)) => {
                    self.todo_notice = notice;
                    self.popup(hwnd, Some(power::Alert::Todo), None);
                }
                Ok(None) => {
                    if let Some(event) = self.calendar.due(&n) {
                        self.todo_notice = ("Calendar event starting".into(), event);
                        self.popup(hwnd, Some(power::Alert::Todo), None);
                    } else if self.calendar.connected
                        && self.calendar.date == n.date
                        && !self.calendar.events.is_empty()
                        && self.calendar_summary != n.date
                    {
                        self.calendar_summary = n.date.clone();
                        let _ = std::fs::write(
                            self.config_path.with_file_name("calendar.summary"),
                            &n.date,
                        );
                        self.todo_notice = (
                            format!("Calendar: {} events today", self.calendar.events.len()),
                            self.calendar.events[0].title.clone(),
                        );
                        self.popup(hwnd, Some(power::Alert::Todo), None);
                    }
                }
                Err(e) => {
                    self.todo_status = "Reminder save failed".into();
                    eprintln!("Todo: {e}");
                }
            }
        }
        if self.displayed() && self.page == Page::Today && self.value >= 0.98 {
            let _ = self.redraw(hwnd);
        }
    }
    fn displayed(&self) -> bool {
        self.visible && !self.fullscreen
    }
    fn view(&self) -> View<'_> {
        View {
            media: &self.media,
            title_age: self.title_since.elapsed().as_secs_f32(),
            todo: &self.todo,
            calendar: if self.page == Page::Today {
                self.selected_calendar()
            } else {
                &self.calendar
            },
            agenda_date: if self.page == Page::Today {
                self.selected_date()
            } else {
                String::new()
            },
            agenda_rows: if self.page == Page::Today {
                self.agenda_rows()
            } else {
                Vec::new()
            },
            todo_offset: self.todo_offset,
            todo_notice: &self.todo_notice,
            todo_status: &self.todo_status,
            todo_undo: self.undo_task.is_some(),
            battery: self.battery,
            alert: self.alert,
            bluetooth_name: &self.bluetooth_name,
            bluetooth_devices: &self.bluetooth_devices,
            bluetooth_offset: self.bluetooth_offset,
            volume: self.volume,
            timer: &self.timer,
            page: self.page,
            pinned: self.pinned,
            focus_done: self.focus_done,
            focus_save_error: self.focus_save_error,
            hover: self.hover_hit,
            fx: self
                .transition
                .map(|t| (t.elapsed().as_secs_f32() / 0.32).clamp(0., 1.))
                .unwrap_or(1.),
            slide: self.tab_transition.as_ref().map(|t| render::PageSlide {
                previous: &t.previous,
                progress: layout::tween(0., 1., t.start.elapsed(), TAB_DURATION_MS).0,
                direction: t.direction,
            }),
            accent: if self.config.album_accent {
                self.media.album_accent.unwrap_or(self.config.accent)
            } else {
                self.config.accent
            },
            album_background: self.config.album_accent
                && self.media.active
                && self.media.album_accent.is_some(),
            seek_preview: self.seek_preview,
            stats: &self.monitor.data,
        }
    }
    fn redraw(&self, hwnd: HWND) -> io::Result<()> {
        window::present(
            hwnd,
            &self.renderer,
            self.value,
            self.scale,
            &self.view(),
            &self.config,
            self.anchor,
        )
    }
    fn wanted_progress(&self) -> u32 {
        if !self.displayed()
            || self.animation.is_some()
            || self.alert.is_some()
            || self.tab_transition.is_some()
        {
            return 0;
        }
        if self.value <= 0.01 && self.media.playing && !self.timer.running() {
            // Compact title is static. Refresh only the decorative EQ and progress at 8 Hz.
            125
        } else if self.value >= 0.98 && self.page == Page::Media && self.media.active {
            if self.renderer.title_overflows(&self.media.title, self.scale) {
                16
            } else if self.media.playing && self.media.duration > 0. {
                1000
            } else {
                0
            }
        } else {
            0
        }
    }
    fn wants_clock(&self) -> bool {
        self.displayed()
            && self.animation.is_none()
            && self.value <= 0.01
            && !self.timer.running()
            && !self.media.playing
            && self.alert.is_none()
    }
    fn sync_progress(&mut self, hwnd: HWND) {
        let needed = self.wanted_progress();
        unsafe {
            if needed != self.progress_period {
                KillTimer(hwnd, PROGRESS);
                self.progress_period = if needed > 0 && SetTimer(hwnd, PROGRESS, needed, None) != 0
                {
                    needed
                } else {
                    0
                };
            }
            KillTimer(hwnd, CLOCK);
            if self.wants_clock() {
                let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = zeroed();
                windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
                SetTimer(
                    hwnd,
                    CLOCK,
                    60050 - t.wSecond as u32 * 1000 - t.wMilliseconds as u32,
                    None,
                );
            }
        }
        self.sync_system(hwnd);
        self.sync_bluetooth(hwnd);
    }
    fn end_tab_transition(&mut self, hwnd: HWND) {
        self.tab_transition = None;
        unsafe {
            KillTimer(hwnd, TAB_FRAME);
        }
    }
    fn begin_tab_transition(&mut self, hwnd: HWND, next: Page) {
        if self.page == next
            || !self.displayed()
            || self.value < 0.98
            || self.animation.is_some()
            || self.alert.is_some()
        {
            return;
        }
        let direction = layout::tab_direction(self.page, next);
        // Capture the current visible panel, even halfway through another switch.
        let previous = self.renderer.capture_panel(self.scale, &self.view()).ok();
        self.end_tab_transition(hwnd);
        self.transition = None;
        unsafe {
            KillTimer(hwnd, FX);
        }
        if let Some(previous) = previous {
            if unsafe { SetTimer(hwnd, TAB_FRAME, 16, None) } != 0 {
                self.tab_transition = Some(TabTransition {
                    previous,
                    start: Instant::now(),
                    direction,
                });
            }
        }
    }
    fn tab_frame(&mut self, hwnd: HWND) {
        let done = !self.displayed()
            || self.value < 0.98
            || self
                .tab_transition
                .as_ref()
                .is_none_or(|t| t.start.elapsed() >= Duration::from_millis(TAB_DURATION_MS));
        if done {
            self.end_tab_transition(hwnd);
            self.sync_progress(hwnd);
        }
        if self.displayed() {
            let _ = self.redraw(hwnd);
        }
    }
    fn flash(&mut self, hwnd: HWND) {
        if self.displayed() && self.value >= 0.98 && self.tab_transition.is_none() {
            self.transition = Some(Instant::now());
            unsafe {
                SetTimer(hwnd, FX, 33, None);
            }
        }
    }
    fn flash_tick(&mut self, hwnd: HWND) {
        if self
            .transition
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(320))
            || !self.displayed()
        {
            self.transition = None;
            unsafe {
                KillTimer(hwnd, FX);
            }
        }
        if self.displayed() {
            let _ = self.redraw(hwnd);
        }
    }
    fn sync_system(&mut self, hwnd: HWND) {
        let needed = self.displayed()
            && self.animation.is_none()
            && self.value >= 0.98
            && self.page == Page::System
            && self.alert.is_none();
        if needed && !self.monitor.running {
            self.monitor.start();
            unsafe {
                SetTimer(hwnd, SYSTEM, 1000, None);
            }
            let _ = self.redraw(hwnd);
        } else if !needed && self.monitor.running {
            self.monitor.stop();
            unsafe {
                KillTimer(hwnd, SYSTEM);
            }
        }
    }
    fn stop_system(&mut self, hwnd: HWND) {
        self.monitor.stop();
        unsafe {
            KillTimer(hwnd, SYSTEM);
        }
    }
    fn popup(&mut self, hwnd: HWND, alert: Option<power::Alert>, page: Option<Page>) {
        if !self.displayed() {
            return;
        }
        self.end_tab_transition(hwnd);
        if let Some(page) = page {
            if !self.hovered && !self.pinned && self.restore_page.is_none() {
                self.restore_page = Some(self.page);
            }
            self.page = page;
        }
        self.alert = alert;
        self.hover_hit = Hit::Other;
        self.popup = true;
        self.flash(hwnd);
        unsafe {
            KillTimer(hwnd, COLLAPSE);
            SetTimer(hwnd, POPUP, 3200, None);
        }
        self.animate(hwnd, 1.);
        self.sync_progress(hwnd);
    }
    fn set_bluetooth_devices(&mut self, hwnd: HWND, devices: Vec<bluetooth::Device>) {
        if self.bluetooth_devices == devices {
            return;
        }
        let nav_changed = self.bluetooth_devices.is_empty() != devices.is_empty();
        self.bluetooth_devices = devices;
        self.bluetooth_offset = self
            .bluetooth_offset
            .min(self.bluetooth_devices.len().saturating_sub(1) / 3 * 3);
        if self.bluetooth_devices.is_empty() {
            if self.page == Page::Bluetooth {
                self.page = self.bluetooth_return;
                self.title_since = Instant::now();
            }
            if self.restore_page == Some(Page::Bluetooth) {
                self.restore_page = Some(self.bluetooth_return);
            }
        }
        if nav_changed {
            self.end_tab_transition(hwnd);
            self.hover_hit = Hit::Other;
            // A changing nav layout must not turn a held click into a different tab.
            if self.drag.is_none() && unsafe { GetKeyState(1) } < 0 {
                self.tab_press_blocked = true;
            }
        }
        if self.displayed() && self.value > 0.42 {
            let _ = self.redraw(hwnd);
        }
        self.sync_progress(hwnd);
    }
    fn bluetooth_changed(&mut self, hwnd: HWND) {
        if let Some(w) = self.bluetooth.as_ref() {
            let snapshot = w.snapshot();
            let event = w.latest();
            self.set_bluetooth_devices(hwnd, snapshot);
            if let Some(event) = event {
                if self.page == Page::Bluetooth && self.displayed() {
                    self.refresh_bluetooth(hwnd);
                }
                self.bluetooth_popup(hwnd, event);
            }
        }
    }
    fn refresh_bluetooth(&self, hwnd: HWND) {
        if let Some(w) = self.bluetooth.as_ref() {
            w.refresh_batteries(hwnd);
        }
    }
    fn sync_bluetooth(&mut self, hwnd: HWND) {
        let needed = self.displayed()
            && self.value >= 0.98
            && self.animation.is_none()
            && self.page == Page::Bluetooth
            && self.alert.is_none()
            && !self.bluetooth_devices.is_empty();
        if needed != self.bluetooth_timer {
            unsafe {
                KillTimer(hwnd, BLUETOOTH_BATTERY);
            }
            self.bluetooth_timer =
                needed && unsafe { SetTimer(hwnd, BLUETOOTH_BATTERY, 30000, None) } != 0;
            if needed {
                self.refresh_bluetooth(hwnd);
            }
        }
    }
    fn bluetooth_popup(&mut self, hwnd: HWND, event: bluetooth::Event) {
        let alert = if event.connected {
            power::Alert::BluetoothIn
        } else {
            power::Alert::BluetoothOut
        };
        if self.alert == Some(alert) && self.bluetooth_name == event.name {
            return;
        }
        if !self.displayed() || self.drag.is_some() || todo_editor::is_open() {
            return;
        }
        self.bluetooth_name = event.name;
        self.popup(hwnd, Some(alert), None);
    }
    fn popup_end(&mut self, hwnd: HWND) {
        unsafe {
            KillTimer(hwnd, POPUP);
        }
        self.popup = false;
        self.alert = None;
        self.focus_done = false;
        if let Some(old) = self.restore_page.take() {
            if !self.hovered && !self.pinned {
                self.page = old;
            }
        }
        if !self.pinned && !self.hovered {
            self.animate(hwnd, 0.)
        } else if self.displayed() {
            let _ = self.redraw(hwnd);
        }
        self.sync_progress(hwnd);
    }
    fn media_changed(&mut self, hwnd: HWND) {
        if let Some(next) = self.worker.as_ref().and_then(|w| w.latest()) {
            self.apply_media(hwnd, next);
        }
    }
    fn apply_media(&mut self, hwnd: HWND, next: media::State) {
        // Always observe, even if auto-expand is disabled/hidden, so resuming or
        // toggling the preference cannot replay a stale notification.
        let new_playback = self.new_media.observe(&next);
        let compact_changed = !self.media.same_compact(&next);
        if next.title != self.media.title {
            self.title_since = Instant::now();
        }
        self.media = next;
        if new_playback
            && self.config.auto_expand_media
            && self.displayed()
            && !self.hovered
            && !self.pinned
            && self.alert.is_none()
            && self.drag.is_none()
            && !todo_editor::is_open()
        {
            self.popup(hwnd, None, Some(Page::Media));
        } else {
            if new_playback && self.page == Page::Media && self.alert.is_none() {
                self.flash(hwnd);
            }
            if self.displayed() && (compact_changed || self.value > 0.01) {
                let _ = self.redraw(hwnd);
            }
        }
        self.sync_progress(hwnd);
    }
    fn toggle_auto_expand_media(&mut self, hwnd: HWND) {
        let enable = !self.config.auto_expand_media;
        match config::save_auto_expand_media(&self.config_path, enable) {
            Ok(()) => {
                self.config.auto_expand_media = enable;
                // Dismiss an automatic media popup only; keep alerts and manual
                // pinned/hovered panels available.
                if !enable && self.popup && self.alert.is_none() && self.page == Page::Media {
                    self.popup_end(hwnd);
                }
            }
            Err(e) => {
                eprintln!("Auto-expand preference: {e}");
                unsafe {
                    MessageBoxW(
                        hwnd,
                        wide("Could not save auto-expand setting. Check config.ini.").as_ptr(),
                        wide("Dynamic Island").as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
        }
    }
    fn battery_changed(&mut self, hwnd: HWND) {
        let next = power::Battery::read();
        if next == self.battery {
            return;
        }
        let alert = next.alert_from(self.battery);
        self.battery = next;
        if let Some(a) = alert {
            self.popup(hwnd, Some(a), None);
        } else if self.displayed() {
            let _ = self.redraw(hwnd);
        }
    }
    fn volume_changed(&mut self, hwnd: HWND, next: volume::State) {
        if next == self.volume {
            return;
        }
        self.volume = next;
        if !self.hovered && !self.pinned && self.alert.is_none() && self.displayed() {
            self.popup(hwnd, Some(power::Alert::Volume), None);
        } else if self.displayed() && self.alert == Some(power::Alert::Volume) {
            self.popup(hwnd, Some(power::Alert::Volume), None);
        } else if self.displayed()
            && matches!(self.page, Page::Audio | Page::Media)
            && self.value > 0.01
        {
            let _ = self.redraw(hwnd);
        }
    }
    fn refresh_audio(&mut self) {
        if let Some(a) = &self.audio {
            self.volume = a.read();
        }
    }
    fn focus_tick(&mut self, hwnd: HWND) {
        if self.timer.complete(Instant::now()) {
            unsafe {
                KillTimer(hwnd, FOCUS);
            }
            self.focus_done = true;
            self.popup(hwnd, None, Some(Page::Tools));
        } else if self.displayed() && (self.value < 0.98 || self.page == Page::Tools) {
            let _ = self.redraw(hwnd);
        }
        if !self.timer.running() {
            unsafe {
                KillTimer(hwnd, FOCUS);
            }
            self.sync_progress(hwnd);
        }
    }
    fn tick(&mut self, hwnd: HWND) {
        if let Some(t) = &self.animation {
            let (v, done) =
                layout::tween(t.from, t.to, t.start.elapsed(), self.config.animation_ms);
            self.value = v;
            if done {
                self.animation = None;
                unsafe {
                    KillTimer(hwnd, ANIMATE);
                }
                self.sync_progress(hwnd);
            }
            if let Err(e) = self.redraw(hwnd) {
                eprintln!("Render: {e}");
                self.animation = None;
                unsafe {
                    KillTimer(hwnd, ANIMATE);
                }
            }
        }
    }
    fn animate(&mut self, hwnd: HWND, target: f32) {
        if target < 0.98 {
            self.end_tab_transition(hwnd);
            self.stop_system(hwnd);
        }
        if !self.displayed() || self.drag.is_some() {
            return;
        }
        self.tick(hwnd);
        if (self.value - target).abs() > 0.1 && (self.value <= 0.01 || self.value >= 0.98) {
            self.title_since = Instant::now();
        }
        if (self.value - target).abs() < 0.001 {
            self.value = target;
            self.animation = None;
            unsafe {
                KillTimer(hwnd, ANIMATE);
            }
            let _ = self.redraw(hwnd);
            self.sync_progress(hwnd);
            return;
        }
        self.animation = Some(Tween {
            from: self.value,
            to: target,
            start: Instant::now(),
        });
        self.sync_progress(hwnd);
        if unsafe { SetTimer(hwnd, ANIMATE, 16, None) } == 0 {
            self.value = target;
            self.animation = None;
            let _ = self.redraw(hwnd);
            self.sync_progress(hwnd);
        }
    }
    fn tab_input_blocked(&self, lp: LPARAM) -> bool {
        if self.tab_transition.is_none() {
            return false;
        }
        let x = (lp as u16 as i16) as f32 / self.scale;
        let y = ((lp as usize >> 16) as u16 as i16) as f32 / self.scale;
        // The fixed nav remains live; moving content cannot trigger controls.
        !((146.0..=166.0).contains(&y) && (15.0..359.0).contains(&x))
    }
    fn drag_start(&mut self, hwnd: HWND, lp: LPARAM) {
        // The pill/header is draggable; actual buttons and sliders keep their clicks.
        if !self.displayed() || self.alert.is_some() || self.hit(lp) != Hit::Other {
            return;
        }
        let mut r: RECT = unsafe { zeroed() };
        let Some(start) = screen_point(hwnd, lp) else {
            return;
        };
        unsafe {
            if GetWindowRect(hwnd, &mut r) == 0 {
                return;
            }
            KillTimer(hwnd, HOVER);
            KillTimer(hwnd, COLLAPSE);
            KillTimer(hwnd, ANIMATE);
            SetCapture(hwnd);
        }
        self.animation = None;
        self.drag = Some(Drag {
            start,
            anchor: POINT {
                x: r.left + (r.right - r.left) / 2,
                y: r.top,
            },
            moved: false,
        });
    }
    fn drag_move(&mut self, hwnd: HWND, lp: LPARAM) -> bool {
        let Some(d) = self.drag.as_mut() else {
            return false;
        };
        let Some(p) = screen_point(hwnd, lp) else {
            return true;
        };
        let dx = p.x - d.start.x;
        let dy = p.y - d.start.y;
        if !d.moved && dx.abs().max(dy.abs()) < (4. * self.scale).round() as i32 {
            return true;
        }
        d.moved = true;
        let p = POINT {
            x: d.anchor.x + dx,
            y: d.anchor.y + dy,
        };
        self.anchor = Some(p);
        let b = layout::bounds(self.value, self.scale);
        if let Ok(dst) = window::destination(
            b.width as i32,
            b.height as i32,
            self.scale,
            &self.config,
            Some(p),
        ) {
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    dst.x,
                    dst.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        true
    }
    fn drag_finish(&mut self, hwnd: HWND) -> bool {
        let Some(d) = self.drag.take() else {
            return false;
        };
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
        }
        if d.moved {
            // Persist the actual visible center/top, rather than an off-screen cursor.
            let mut r: RECT = unsafe { zeroed() };
            if unsafe { GetWindowRect(hwnd, &mut r) } != 0 {
                let anchor = POINT {
                    x: r.left + (r.right - r.left) / 2,
                    y: r.top,
                };
                self.anchor = Some(anchor);
                if let Err(e) =
                    std::fs::write(&self.position_path, format!("{},{}\n", anchor.x, anchor.y))
                {
                    eprintln!("Position: {e}");
                }
            }
            self.leave(hwnd);
            self.sync_progress(hwnd);
        }
        d.moved
    }
    fn reset_position(&mut self, hwnd: HWND) {
        self.drag_finish(hwnd);
        self.anchor = None;
        if let Err(e) = std::fs::remove_file(&self.position_path) {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("Position reset: {e}");
            }
        }
        if self.displayed() {
            let _ = self.redraw(hwnd);
        }
    }
    fn enter(&mut self, hwnd: HWND) {
        if self.hovered || !self.displayed() {
            return;
        }
        self.hovered = true;
        unsafe {
            KillTimer(hwnd, COLLAPSE);
            let mut ev = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut ev);
            if !self.pinned && !self.popup {
                SetTimer(hwnd, HOVER, 160, None);
            }
        }
    }
    fn leave(&mut self, hwnd: HWND) {
        let redraw = self.seek_preview.take().is_some() || self.hover_hit != Hit::Other;
        self.hover_hit = Hit::Other;
        if redraw {
            let _ = self.redraw(hwnd);
        }
        self.hovered = false;
        unsafe {
            KillTimer(hwnd, HOVER);
            if !self.pinned && !self.popup {
                SetTimer(hwnd, COLLAPSE, 220, None);
            }
        }
    }
    fn hit(&self, lp: LPARAM) -> Hit {
        if self.value < 0.98 || self.alert.is_some() {
            return Hit::Other;
        }
        let x = (lp as u16 as i16) as f32 / self.scale;
        let y = ((lp as usize >> 16) as u16 as i16) as f32 / self.scale;
        let hit = layout::hit(self.page, x, y, !self.bluetooth_devices.is_empty());
        match hit {
            Hit::TodoToggle(row) | Hit::TodoEdit(row) | Hit::TodoTrash(row) => {
                match self.agenda_rows().get(self.todo_offset + row) {
                    Some(todo::AgendaItem::Task(t)) => {
                        if matches!(hit, Hit::TodoTrash(_)) && !t.done {
                            Hit::TodoEdit(row)
                        } else {
                            hit
                        }
                    }
                    Some(todo::AgendaItem::Event(_)) => Hit::CalendarEvent,
                    None => Hit::CalendarEvent,
                }
            }
            Hit::TodoUndo if self.undo_task.is_none() => Hit::CalendarEvent,
            _ => hit,
        }
    }
    fn set_volume(&mut self, hwnd: HWND, pct: u8) {
        if let Some(audio) = &self.audio {
            if audio.set(pct).is_ok() {
                self.refresh_audio();
                let _ = self.redraw(hwnd);
            }
        }
    }
    fn click(&mut self, hwnd: HWND, lp: LPARAM) {
        if self.tab_input_blocked(lp) {
            return;
        }
        if self.alert == Some(power::Alert::Todo) {
            unsafe {
                KillTimer(hwnd, POPUP);
                KillTimer(hwnd, COLLAPSE);
            }
            self.popup = false;
            self.alert = None;
            self.restore_page = None;
            self.page = Page::Today;
            self.agenda_date = None;
            self.todo_offset = 0;
            self.pinned = true;
            self.animate(hwnd, 1.);
            return;
        }
        if let Some(last) = self.seek_preview.take() {
            let f = match self.hit(lp) {
                Hit::Seek(p) => p as f32 / 100.,
                _ => last,
            };
            if self.media.active && self.media.can_seek && self.media.duration > 0.0 {
                if let Some(w) = &self.worker {
                    w.seek(f);
                    self.media.position = self.media.duration * f as f64;
                    self.media.observed = Instant::now();
                }
            }
            let _ = self.redraw(hwnd);
            return;
        }
        match self.hit(lp) {
            Hit::Seek(percent) => {
                self.seek_preview = None;
                if self.media.active && self.media.can_seek && self.media.duration > 0.0 {
                    let f = percent as f32 / 100.0;
                    if let Some(w) = &self.worker {
                        w.seek(f);
                        self.media.position = self.media.duration * f as f64;
                        self.media.observed = Instant::now();
                    }
                }
                let _ = self.redraw(hwnd);
                return;
            }
            Hit::Media(c) => {
                if self.media.permits(c) {
                    if let Some(w) = &self.worker {
                        w.control(c);
                    }
                }
                return;
            }
            Hit::Page(p) => {
                if p == Page::Bluetooth {
                    if self.bluetooth_devices.is_empty() {
                        return;
                    }
                    if self.page != Page::Bluetooth {
                        self.bluetooth_return = self.page;
                        self.bluetooth_offset = 0;
                    }
                }
                self.begin_tab_transition(hwnd, p);
                self.page = p;
                if p == Page::Media {
                    self.title_since = Instant::now();
                }
                self.hover_hit = Hit::Other;
                self.seek_preview = None;
                self.restore_page = None;
                self.focus_done = false;
                if p == Page::Audio {
                    self.refresh_audio();
                }
                let _ = self.redraw(hwnd);
                self.sync_progress(hwnd);
                return;
            }
            Hit::BluetoothRefresh => {
                self.refresh_bluetooth(hwnd);
                return;
            }
            Hit::BluetoothPage(delta) => {
                let max = self.bluetooth_devices.len().saturating_sub(1) / 3 * 3;
                self.bluetooth_offset =
                    (self.bluetooth_offset as i32 + delta * 3).clamp(0, max as i32) as usize;
                let _ = self.redraw(hwnd);
                return;
            }
            Hit::Volume(p) => {
                self.set_volume(hwnd, p);
                return;
            }
            Hit::Mute => {
                if let Some(audio) = &self.audio {
                    let _ = audio.toggle_mute();
                    self.refresh_audio();
                    let _ = self.redraw(hwnd);
                }
                return;
            }
            Hit::TodoPage(delta) => {
                let max = self.today_len().saturating_sub(1) / 3 * 3;
                self.todo_offset =
                    (self.todo_offset as i32 + delta * 3).clamp(0, max as i32) as usize;
                let _ = self.redraw(hwnd);
                return;
            }
            Hit::TodoDate(delta) => {
                self.change_day(hwnd, Some(delta));
                return;
            }
            Hit::TodoToday => {
                self.change_day(hwnd, None);
                return;
            }
            Hit::TodoSource => {
                self.refresh_agenda(hwnd);
                let _ = self.redraw(hwnd);
                return;
            }
            Hit::TodoAdd => {
                todo_editor::open_for_day(hwnd, None, &self.selected_date());
                return;
            }
            Hit::CalendarEvent => {
                return;
            }
            Hit::TodoTrash(row) => {
                {
                    let task = self
                        .agenda_rows()
                        .get(self.todo_offset + row)
                        .and_then(|item| match item {
                            todo::AgendaItem::Task(t) if t.done => Some((*t).clone()),
                            _ => None,
                        });
                    if let Some(t) = task {
                        match self.todo.delete(t.id) {
                            Ok(()) => {
                                self.undo_task = Some(t);
                                unsafe {
                                    SetTimer(hwnd, TODO_UNDO, 10000, None);
                                }
                                self.todo_updated(hwnd);
                            }
                            Err(e) => {
                                self.todo_status = "Task delete failed".into();
                                eprintln!("Todo: {e}");
                                let _ = self.redraw(hwnd);
                            }
                        }
                    }
                }
                return;
            }
            Hit::TodoUndo => {
                if let Some(task) = self.undo_task.clone() {
                    match self.todo.restore(task) {
                        Ok(()) => {
                            self.undo_task = None;
                            unsafe {
                                KillTimer(hwnd, TODO_UNDO);
                            }
                            self.todo_updated(hwnd);
                        }
                        Err(e) => {
                            self.todo_status = "Undo failed".into();
                            eprintln!("Todo: {e}");
                            let _ = self.redraw(hwnd);
                        }
                    }
                }
                return;
            }
            Hit::TodoToggle(row) | Hit::TodoEdit(row) => {
                {
                    let task = self
                        .agenda_rows()
                        .get(self.todo_offset + row)
                        .and_then(|item| match item {
                            todo::AgendaItem::Task(t) => Some((*t).clone()),
                            _ => None,
                        });
                    if let Some(t) = task {
                        if matches!(self.hit(lp), Hit::TodoToggle(_)) {
                            match self.todo.toggle(t.id) {
                                Ok(()) => self.todo_updated(hwnd),
                                Err(e) => {
                                    self.todo_status = "Task save failed".into();
                                    eprintln!("Todo: {e}");
                                    let _ = self.redraw(hwnd);
                                }
                            }
                        } else {
                            todo_editor::open(hwnd, Some(t));
                        }
                    }
                }
                return;
            }
            Hit::TimerAdjust(phase, delta) => {
                if self.timer.running() {
                    return;
                }
                let step = if unsafe { GetKeyState(0x11) } < 0 {
                    5
                } else {
                    1
                };
                let minutes = self.timer.adjusted_minutes(phase, delta * step);
                if minutes == self.timer.minutes(phase) {
                    return;
                }
                let (focus, rest) = match phase {
                    focus::Phase::Focus => (minutes, self.timer.minutes(focus::Phase::Break)),
                    focus::Phase::Break => (self.timer.minutes(focus::Phase::Focus), minutes),
                };
                match config::save_minutes(&self.config_path, focus, rest) {
                    Ok(()) => {
                        self.focus_save_error = false;
                        self.config.focus_minutes = focus;
                        self.config.break_minutes = rest;
                        self.timer.set_minutes(phase, minutes);
                        self.focus_done = false;
                    }
                    Err(e) => {
                        self.focus_save_error = true;
                        eprintln!("Pomodoro settings: {e}");
                    }
                }
                let _ = self.redraw(hwnd);
                self.sync_progress(hwnd);
                return;
            }
            Hit::TimerToggle => {
                self.focus_done = false;
                self.timer.toggle(Instant::now());
                unsafe {
                    if self.timer.running() {
                        SetTimer(hwnd, FOCUS, 1000, None);
                    } else {
                        KillTimer(hwnd, FOCUS);
                    }
                }
                let _ = self.redraw(hwnd);
                self.sync_progress(hwnd);
                return;
            }
            Hit::TimerReset => {
                self.focus_done = false;
                self.timer.reset();
                unsafe {
                    KillTimer(hwnd, FOCUS);
                }
                let _ = self.redraw(hwnd);
                self.sync_progress(hwnd);
                return;
            }
            Hit::Other => {}
        }
        unsafe {
            KillTimer(hwnd, HOVER);
            KillTimer(hwnd, COLLAPSE);
            KillTimer(hwnd, POPUP);
        }
        self.popup = false;
        self.alert = None;
        self.restore_page = None;
        self.pinned = !self.pinned;
        self.animate(hwnd, if self.pinned { 1. } else { 0. });
    }
    fn reconcile_visibility(&mut self, hwnd: HWND) {
        self.drag_finish(hwnd);
        self.hovered = false;
        self.hover_hit = Hit::Other;
        self.transition = None;
        self.end_tab_transition(hwnd);
        self.tab_press_blocked = false;
        self.progress_period = 0;
        self.pinned = false;
        self.animation = None;
        self.value = 0.;
        self.seek_preview = None;
        self.stop_system(hwnd);
        self.popup = false;
        self.alert = None;
        if let Some(page) = self.restore_page.take() {
            self.page = page;
        }
        unsafe {
            for id in [ANIMATE, HOVER, COLLAPSE, POPUP, PROGRESS, CLOCK, FX] {
                KillTimer(hwnd, id);
            }
        }
        if self.displayed() {
            if self.redraw(hwnd).is_ok() {
                unsafe {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
        } else {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.sync_progress(hwnd);
        tray::set_visible(hwnd, self.visible);
    }
    fn visibility(&mut self, hwnd: HWND, visible: bool) {
        self.visible = visible;
        self.reconcile_visibility(hwnd);
    }
    fn check_fullscreen(&mut self, hwnd: HWND) {
        let new = self.config.hide_fullscreen && fullscreen::is_fullscreen(hwnd);
        if new && !self.fullscreen {
            // Ignore short-lived foreground transitions (e.g. Show Desktop / task switching).
            if !self.fullscreen_pending {
                self.fullscreen_pending =
                    unsafe { SetTimer(hwnd, FULLSCREEN_CONFIRM, 200, None) } != 0;
            }
            return;
        }
        unsafe {
            KillTimer(hwnd, FULLSCREEN_CONFIRM);
        }
        self.fullscreen_pending = false;
        if self.fullscreen && !new {
            self.fullscreen = false;
            self.reconcile_visibility(hwnd);
        }
        if self.displayed() {
            unsafe {
                // Explorer can reorder or hide tool windows during Show Desktop.
                if fullscreen::shell_foreground() || IsWindowVisible(hwnd) == 0 {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
        }
    }
    fn confirm_fullscreen(&mut self, hwnd: HWND) {
        unsafe {
            KillTimer(hwnd, FULLSCREEN_CONFIRM);
        }
        if !self.fullscreen_pending {
            return;
        }
        self.fullscreen_pending = false;
        if self.config.hide_fullscreen && fullscreen::is_fullscreen(hwnd) {
            self.fullscreen = true;
            self.reconcile_visibility(hwnd);
        } else {
            self.check_fullscreen(hwnd);
        }
    }
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|x| {
        if let Ok(mut s) = x.try_borrow_mut() {
            if let Some(a) = s.as_mut() {
                f(a)
            }
        }
    });
}
fn tray_settings() -> (bool, bool) {
    APP.with(|s| {
        s.try_borrow()
            .ok()
            .and_then(|a| a.as_ref().map(|a| (a.visible, a.config.auto_expand_media)))
            .unwrap_or((true, true))
    })
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn screen_point(hwnd: HWND, lp: LPARAM) -> Option<POINT> {
    let mut p = POINT {
        x: lp as u16 as i16 as i32,
        y: ((lp as usize >> 16) as u16 as i16) as i32,
    };
    (unsafe { ClientToScreen(hwnd, &mut p) } != 0).then_some(p)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            with_app(|a| {
                a.tab_press_blocked = a.tab_input_blocked(lp);
                if !a.tab_press_blocked {
                    a.drag_start(hwnd, lp);
                }
            });
            0
        }
        WM_MOUSEMOVE => {
            with_app(|a| {
                if a.drag_move(hwnd, lp) {
                    return;
                }
                a.enter(hwnd);
                if a.tab_input_blocked(lp) || (a.tab_press_blocked && wp & 1 != 0) {
                    return;
                }
                let hover = match a.hit(lp) {
                    h @ (Hit::Media(_)
                    | Hit::Page(_)
                    | Hit::Mute
                    | Hit::TimerToggle
                    | Hit::TimerReset
                    | Hit::TimerAdjust(_, _)
                    | Hit::TodoAdd
                    | Hit::TodoSource
                    | Hit::TodoDate(_)
                    | Hit::TodoToday
                    | Hit::TodoPage(_)
                    | Hit::TodoToggle(_)
                    | Hit::TodoEdit(_)
                    | Hit::TodoTrash(_)
                    | Hit::TodoUndo
                    | Hit::BluetoothRefresh
                    | Hit::BluetoothPage(_)) => h,
                    _ => Hit::Other,
                };
                if a.hover_hit != hover {
                    a.hover_hit = hover;
                    if a.displayed() {
                        let _ = a.redraw(hwnd);
                    }
                }
                if wp & 1 != 0 {
                    match a.hit(lp) {
                        Hit::Volume(p) => a.set_volume(hwnd, p),
                        Hit::Seek(p) if a.media.can_seek && a.media.duration > 0.0 => {
                            a.seek_preview = Some(p as f32 / 100.0);
                            let _ = a.redraw(hwnd);
                        }
                        _ => {}
                    }
                }
            });
            0
        }
        WM_MOUSEWHEEL => {
            with_app(|a| {
                if a.page == Page::Today
                    && a.value >= 0.98
                    && a.alert.is_none()
                    && a.tab_transition.is_none()
                {
                    let delta = ((wp >> 16) as u16) as i16;
                    let max = a.today_len().saturating_sub(3);
                    a.todo_offset = (a.todo_offset as i32 + if delta > 0 { -1 } else { 1 })
                        .clamp(0, max as i32) as usize;
                    let _ = a.redraw(hwnd);
                }
            });
            0
        }
        WM_MOUSELEAVE_MSG => {
            with_app(|a| {
                if a.drag.is_none() {
                    a.leave(hwnd);
                }
            });
            0
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            with_app(|a| {
                if a.drag.is_some() && !a.drag_finish(hwnd) {
                    a.leave(hwnd);
                    a.sync_progress(hwnd);
                }
            });
            0
        }
        WM_LBUTTONUP => {
            with_app(|a| {
                if std::mem::take(&mut a.tab_press_blocked) {
                    return;
                }
                if !a.drag_finish(hwnd) {
                    a.click(hwnd, lp);
                }
            });
            0
        }
        WM_RBUTTONUP => {
            let (visible, auto_expand) = tray_settings();
            tray::menu(hwnd, visible, auto_expand);
            0
        }
        WM_TIMER => {
            with_app(|a| match wp {
                ANIMATE => a.tick(hwnd),
                HOVER => {
                    KillTimer(hwnd, HOVER);
                    if a.hovered && a.displayed() {
                        a.animate(hwnd, 1.);
                    }
                }
                COLLAPSE => {
                    KillTimer(hwnd, COLLAPSE);
                    if !a.hovered && !a.pinned && !a.popup {
                        a.animate(hwnd, 0.);
                    }
                }
                PROGRESS => {
                    if a.wanted_progress() != 0 {
                        let _ = a.redraw(hwnd);
                    } else {
                        a.sync_progress(hwnd);
                    }
                }
                CLOCK => {
                    if a.wants_clock() {
                        let _ = a.redraw(hwnd);
                    }
                    a.sync_progress(hwnd);
                }
                FX => a.flash_tick(hwnd),
                TAB_FRAME => a.tab_frame(hwnd),
                BLUETOOTH_BATTERY => {
                    if a.bluetooth_timer {
                        a.refresh_bluetooth(hwnd);
                    } else {
                        KillTimer(hwnd, BLUETOOTH_BATTERY);
                    }
                }
                TODAY => a.todo_tick(hwnd),
                TODO_UNDO => {
                    KillTimer(hwnd, TODO_UNDO);
                    a.undo_task = None;
                    if a.displayed() && a.page == Page::Today {
                        let _ = a.redraw(hwnd);
                    }
                }
                POPUP => a.popup_end(hwnd),
                FOCUS => a.focus_tick(hwnd),
                FULLSCREEN_CONFIRM => a.confirm_fullscreen(hwnd),
                SYSTEM => {
                    if a.displayed()
                        && a.page == Page::System
                        && a.value >= 0.98
                        && a.alert.is_none()
                    {
                        a.monitor.sample();
                        let _ = a.redraw(hwnd);
                    } else {
                        a.stop_system(hwnd);
                    }
                }
                _ => {}
            });
            0
        }
        media::UPDATE => {
            with_app(|a| a.media_changed(hwnd));
            0
        }
        volume::UPDATE => {
            with_app(|a| {
                a.volume_changed(
                    hwnd,
                    volume::State {
                        available: true,
                        percent: (wp as u8).min(100),
                        mute: lp != 0,
                    },
                )
            });
            0
        }
        calendar::UPDATE => {
            with_app(|a| {
                a.calendar.receive();
                if a.calendar.connected {
                    let _ = std::fs::write(a.config_path.with_file_name("calendar.enabled"), "1");
                }
                a.todo_offset = a.todo_offset.min(a.today_len().saturating_sub(1) / 3 * 3);
                a.sync_today(hwnd);
                a.todo_tick(hwnd);
                if a.displayed() {
                    let _ = a.redraw(hwnd);
                }
            });
            0
        }
        calendar::BROWSE_UPDATE => {
            with_app(|a| {
                a.browse_calendar.receive();
                if a.calendar.connected
                    && a.selected_date() != todo::now().date
                    && a.browse_calendar.date != a.selected_date()
                {
                    a.refresh_agenda(hwnd);
                }
                a.todo_offset = a.todo_offset.min(a.today_len().saturating_sub(1) / 3 * 3);
                if a.displayed() {
                    let _ = a.redraw(hwnd);
                }
            });
            0
        }
        bluetooth::UPDATE => {
            with_app(|a| a.bluetooth_changed(hwnd));
            0
        }
        devices::AUDIO_CHANGED => {
            with_app(|a| {
                a.audio = volume::Audio::open(hwnd).ok();
                a.volume = a.audio.as_ref().map(|v| v.read()).unwrap_or_default();
                // Keep the Bluetooth card visible if headphone connection also changed audio.
                if a.displayed()
                    && !matches!(
                        a.alert,
                        Some(power::Alert::BluetoothIn | power::Alert::BluetoothOut)
                    )
                {
                    a.popup(hwnd, Some(power::Alert::AudioChanged), None);
                }
            });
            0
        }
        WM_DEVICECHANGE => {
            if let Some(alert) = devices::usb_alert(wp, lp) {
                with_app(|a| a.popup(hwnd, Some(alert), None));
            }
            1
        }
        fullscreen::UPDATE => {
            fullscreen::acknowledge();
            with_app(|a| a.check_fullscreen(hwnd));
            0
        }
        WM_POWERBROADCAST => {
            if wp as u32 == PBT_POWERSETTINGCHANGE {
                with_app(|a| a.battery_changed(hwnd));
            } else if wp as u32 == PBT_APMRESUMEAUTOMATIC {
                with_app(|a| a.todo_tick(hwnd));
            }
            1
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            with_app(|a| {
                a.check_fullscreen(hwnd);
                if a.displayed() {
                    let _ = a.redraw(hwnd);
                }
            });
            0
        }
        tray::MSG_TRAY if lp as u32 == WM_RBUTTONUP || lp as u32 == WM_LBUTTONUP => {
            let (visible, auto_expand) = tray_settings();
            tray::menu(hwnd, visible, auto_expand);
            0
        }
        tray::SHOW_EXISTING => {
            with_app(|a| a.visibility(hwnd, true));
            0
        }
        WM_COMMAND => {
            match wp & 0xffff {
                tray::SHOW_HIDE => with_app(|a| a.visibility(hwnd, !a.visible)),
                tray::AUTO_EXPAND_MEDIA => with_app(|a| a.toggle_auto_expand_media(hwnd)),
                tray::RESET_POSITION => with_app(|a| a.reset_position(hwnd)),
                tray::CALENDAR_DISCONNECT => with_app(|a| {
                    let path = a.config_path.with_file_name("calendar.enabled");
                    if let Err(e) = std::fs::remove_file(&path) {
                        if e.kind() != io::ErrorKind::NotFound {
                            a.todo_status = "Could not disconnect on restart".into();
                            eprintln!("Calendar: {e}");
                        }
                    }
                    a.calendar = calendar::Calendar::new();
                    a.agenda_date = None;
                    a.browse_calendar = calendar::Calendar::new();
                    a.todo_offset = 0;
                    a.sync_today(hwnd);
                    if a.displayed() {
                        let _ = a.redraw(hwnd);
                    }
                }),
                tray::CONFIG => with_app(|a| {
                    let notepad = PathBuf::from(
                        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
                    )
                    .join("System32")
                    .join("notepad.exe");
                    let _ = std::process::Command::new(notepad)
                        .arg(&a.config_path)
                        .spawn();
                }),
                tray::EXIT => PostQuitMessage(0),
                _ => {}
            }
            0
        }
        WM_CLOSE | WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn create_window() -> io::Result<HWND> {
    unsafe {
        let class = wide(CLASS);
        let title = wide("Dynamic Island");
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        if RegisterClassW(&wc) == 0 {
            return Err(io::Error::last_os_error());
        }
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            156,
            34,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(hwnd)
        }
    }
}
fn check_clicks(hwnd: HWND, duration: u64) -> io::Result<()> {
    fn width(hwnd: HWND) -> io::Result<i32> {
        let mut r: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(r.right - r.left)
    }
    fn pump(ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        let mut msg: MSG = unsafe { zeroed() };
        while Instant::now() < until {
            unsafe {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    // Force a known final frame in synthetic UI tests without pumping unrelated
    // calendar/power messages during isolated task checks.
    let settle_tab = || {
        with_app(|a| {
            if let Some(t) = a.tab_transition.as_mut() {
                t.start = Instant::now() - Duration::from_millis(TAB_DURATION_MS);
            }
        });
        unsafe {
            SendMessageW(hwnd, WM_TIMER, TAB_FRAME, 0);
        }
    };
    let compact = width(hwnd)?;
    // Dispatch mouse messages to the isolated test island; never move the real cursor.
    let rect = || {
        let mut r: RECT = unsafe { zeroed() };
        unsafe {
            GetWindowRect(hwnd, &mut r);
        }
        r
    };
    let original = rect();
    let lp =
        |x: i32, y: i32| -> LPARAM { (x as u16 as usize | ((y as u16 as usize) << 16)) as LPARAM };
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, lp(30, 15));
        SendMessageW(hwnd, WM_MOUSEMOVE, 1, lp(110, 135));
        SendMessageW(hwnd, WM_LBUTTONUP, 0, lp(30, 15));
    }
    let moved = rect();
    let saved = APP.with(|s| {
        let a = s.borrow();
        let a = a.as_ref().unwrap();
        a.anchor.is_some() && a.position_path.exists() && !a.pinned
    });
    if moved.top - original.top != 120 || !saved {
        return Err(io::Error::other("Native drag/persist failed"));
    }
    unsafe {
        SendMessageW(hwnd, WM_COMMAND, tray::RESET_POSITION, 0);
    }
    let reset = rect();
    let cleared = APP.with(|s| {
        let a = s.borrow();
        let a = a.as_ref().unwrap();
        a.anchor.is_none() && !a.position_path.exists()
    });
    if (reset.left, reset.top) != (original.left, original.top) || !cleared {
        return Err(io::Error::other("Native reset position failed"));
    }
    println!("Native drag and reset: position saved, restored, and cleared.");
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, 0);
    }
    pump(duration + 220);
    let expanded = width(hwnd)?;
    let scale = APP.with(|s| s.borrow().as_ref().unwrap().scale);
    let point = |x: f32, y: f32| -> LPARAM {
        ((x * scale).round() as u16 as usize | (((y * scale).round() as u16 as usize) << 16))
            as LPARAM
    };
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(330., 120.));
    }
    let audio_page = APP.with(|s| s.borrow().as_ref().is_some_and(|a| a.page == Page::Audio));
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(58., 156.));
    }
    let back = APP.with(|s| s.borrow().as_ref().is_some_and(|a| a.page == Page::Media));
    if !audio_page || !back {
        return Err(io::Error::other("Media audio navigation failed"));
    }
    let animated = APP.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|a| a.tab_transition.is_some())
    });
    pump(TAB_DURATION_MS + 100);
    let settled = APP.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|a| a.tab_transition.is_none())
    });
    if !animated || !settled {
        return Err(io::Error::other("Native tab transition lifecycle failed"));
    }
    println!("Native Media → Audio → Media navigation and rapid retarget, tab timer stopped OK.");
    let test_path = std::env::temp_dir().join(format!(
        "dynamic-island-pomodoro-{}.ini",
        std::process::id()
    ));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&test_path)?;
        std::io::Write::write_all(
            &mut f,
            b"# native test\nsize_percent=110\nfocus_minutes=25\nbreak_minutes=5\n",
        )?;
    }
    let (old_path, old_timer, old_config) = APP.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.as_mut().unwrap();
        (
            std::mem::replace(&mut a.config_path, test_path.clone()),
            std::mem::replace(&mut a.timer, focus::Timer::new(25, 5)),
            a.config,
        )
    });
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(144., 156.));
    }
    settle_tab();
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(340., 72.));
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(340., 105.));
    }
    let saved = std::fs::read_to_string(&test_path);
    let edited = APP.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.as_mut().unwrap();
        let f = a.timer.minutes(focus::Phase::Focus);
        let b = a.timer.minutes(focus::Phase::Break);
        let valid = !a.focus_save_error
            && (f == 26 || f == 30)
            && (b == 6 || b == 10)
            && saved.as_ref().is_ok_and(|t| {
                t.contains(&format!("focus_minutes={f}"))
                    && t.contains(&format!("break_minutes={b}"))
                    && t.contains("size_percent=110")
            });
        a.config_path = old_path;
        a.timer = old_timer;
        a.config = old_config;
        valid
    });
    std::fs::remove_file(&test_path)?;
    if !edited {
        return Err(io::Error::other(
            "Native Pomodoro editing or config save failed",
        ));
    }
    println!(
        "Native Pomodoro edit: both durations changed and saved; real user settings untouched."
    );
    let test_todo = std::env::temp_dir().join(format!(
        "dynamic-island-native-todo-{}.tsv",
        std::process::id()
    ));
    if test_todo.exists() {
        return Err(io::Error::other("Native todo test file already exists"));
    }
    let original = APP.with(|s| {
        let mut s = s.borrow_mut();
        std::mem::replace(
            &mut s.as_mut().unwrap().todo,
            todo::Store::load(test_todo.clone()),
        )
    });
    let created = todo_editor::check_editor(hwnd);
    let initial = todo::Store::load(test_todo.clone());
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(316., 156.));
    }
    settle_tab();
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(90., 49.));
    }
    let selected = APP.with(|s| s.borrow().as_ref().unwrap().selected_date());
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(165., 21.));
    }
    let next_day = APP.with(|s| s.borrow().as_ref().unwrap().selected_date());
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(210., 21.));
    }
    let returned = APP.with(|s| s.borrow().as_ref().unwrap().selected_date());
    if todo::shift_date(&selected, 1).as_deref() != Some(&next_day) || returned != selected {
        return Err(io::Error::other(format!("Agenda date navigation failed: selected {selected}, next {next_day}, returned {returned}")));
    }
    println!("Native agenda date arrows and Today reset OK.");
    let changed = todo::Store::load(test_todo.clone());
    unsafe {
        // Outgoing and incoming task rows are visual only while the tab is moving.
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(58., 156.));
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(342., 49.));
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(316., 156.));
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, point(342., 49.));
    }
    settle_tab();
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(342., 49.));
    }
    let guarded = todo::Store::load(test_todo.clone())
        .tasks
        .first()
        .is_some_and(|t| t.done);
    if !guarded {
        return Err(io::Error::other("A sliding task accepted an unsafe click"));
    }
    println!("Tab transition: outgoing and incoming task clicks ignored; held press also ignored.");
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(342., 49.));
    }
    let deleted = todo::Store::load(test_todo.clone()).tasks.is_empty();
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(211., 139.));
    }
    let restored = todo::Store::load(test_todo.clone())
        .tasks
        .first()
        .is_some_and(|t| t.done);
    APP.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.as_mut().unwrap();
        a.todo = original;
        a.todo_offset = 0;
        a.sync_today(hwnd);
    });
    if test_todo.exists() {
        std::fs::remove_file(test_todo)?;
    }
    if !created
        || initial.tasks.len() != 1
        || initial.tasks[0].title != "Native task test"
        || changed.tasks.len() != 1
        || !changed.tasks[0].done
        || !deleted
        || !restored
    {
        return Err(io::Error::other("Native todo editor/checklist test failed"));
    }
    println!("Native todo: editor saved task, checkbox, trash and Undo persisted; real task file untouched.");
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(230., 156.));
    }
    pump(1250);
    let system_ok = APP.with(|s| {
        s.borrow().as_ref().is_some_and(|a| {
            a.page == Page::System
                && a.monitor.running
                && a.monitor.data.cpu.is_some()
                && a.monitor.data.ram.is_some()
        })
    });
    if !system_ok {
        return Err(io::Error::other("System page sampling test failed"));
    }
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, point(58., 156.));
    }
    let stopped = APP.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|a| a.page == Page::Media && !a.monitor.running)
    });
    if !stopped {
        return Err(io::Error::other("System polling failed to stop"));
    }
    println!("System timer: starts in System, stops when leaving the page.");
    settle_tab();
    if expanded <= compact * 3 / 2 {
        return Err(io::Error::other("Click expansion failed"));
    }
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONUP, 0, 0);
    }
    pump(duration + 220);
    let collapsed = width(hwnd)?;
    if collapsed != compact {
        return Err(io::Error::other("Click collapse failed"));
    }
    println!("Native click/animation test: {compact} -> {expanded} -> {collapsed}");
    let live_ok = APP.with(|s| {
        let mut state = s.borrow_mut();
        let a = state.as_mut().unwrap();
        a.config.hide_fullscreen = false;
        a.fullscreen = false;
        a.visibility(hwnd, true);
        let idle = a.wants_clock() && a.progress_period == 0;
        a.media.active = true;
        a.media.playing = true;
        a.sync_progress(hwnd);
        let playing = a.progress_period == 125 && !a.wants_clock();
        a.media.title = "Long title to verify smooth marquee ".repeat(8);
        a.sync_progress(hwnd);
        let compact_static = a.progress_period == 125;
        a.value = 1.;
        a.page = Page::Media;
        a.sync_progress(hwnd);
        let expanded_marquee = a.progress_period == 16;
        a.page = Page::Tools;
        a.sync_progress(hwnd);
        let other_tab = a.progress_period == 0;
        a.page = Page::Media;
        a.value = 0.;
        a.sync_progress(hwnd);
        let collapsed_again = a.progress_period == 125;
        a.timer.toggle(Instant::now());
        a.sync_progress(hwnd);
        let focus = a.progress_period == 0 && !a.wants_clock();
        a.timer.reset();
        a.media = media::State::default();
        a.sync_progress(hwnd);
        let idle_again = a.progress_period == 0 && a.wants_clock();
        idle && playing
            && compact_static
            && expanded_marquee
            && other_tab
            && collapsed_again
            && focus
            && idle_again
    });
    if !live_ok {
        return Err(io::Error::other("Live activity timer test failed"));
    }
    println!(
        "Live activity timers: compact long title stays at 8 FPS, expanded Media overflow at 16 ms, other tabs stop marquee, focus override and idle restored."
    );
    let popup_config = std::env::temp_dir().join(format!(
        "dynamic-island-media-popup-{}.ini",
        std::process::id()
    ));
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&popup_config)?;
        std::io::Write::write_all(
            &mut file,
            b"# synthetic test\nfocus_minutes=25\nauto_expand_media=true\n",
        )?;
    }
    let sample = |title: &str, playing| media::State {
        active: true,
        available: true,
        source: "synthetic browser".into(),
        title: title.into(),
        playing,
        ..Default::default()
    };
    let media_popup_ok = APP.with(|s| {
        let mut state = s.borrow_mut();
        let a = state.as_mut().unwrap();
        let original_path = std::mem::replace(&mut a.config_path, popup_config.clone());
        let original_config = a.config;
        a.config.auto_expand_media = true;
        a.new_media = media::NewMedia::default();
        a.visibility(hwnd, true);
        a.page = Page::Today;
        a.apply_media(hwnd, sample("Preview one", false));
        let paused_first = !a.popup;
        a.apply_media(hwnd, sample("Preview one", true));
        let first = a.popup && a.page == Page::Media && a.restore_page == Some(Page::Today);
        a.popup_end(hwnd);
        a.apply_media(hwnd, sample("Preview one", false));
        a.apply_media(hwnd, media::State::default());
        a.apply_media(hwnd, sample("Preview one", true));
        let resumed = !a.popup;
        a.apply_media(hwnd, sample("Preview two", false));
        let waiting = !a.popup;
        a.apply_media(hwnd, sample("Preview two", true));
        let next = a.popup;
        a.toggle_auto_expand_media(hwnd);
        let disabled = !a.popup
            && !a.config.auto_expand_media
            && std::fs::read_to_string(&popup_config).is_ok_and(|s| {
                s.contains("auto_expand_media=false") && s.contains("focus_minutes=25")
            });
        a.apply_media(hwnd, sample("Preview three", true));
        let suppressed = !a.popup;
        a.toggle_auto_expand_media(hwnd);
        a.apply_media(hwnd, sample("Preview three", true));
        let no_replay = !a.popup
            && a.config.auto_expand_media
            && std::fs::read_to_string(&popup_config)
                .is_ok_and(|s| s.contains("auto_expand_media=true"));
        a.apply_media(hwnd, sample("Preview four", true));
        let reenabled = a.popup;
        a.popup_end(hwnd);
        a.visibility(hwnd, false);
        a.apply_media(hwnd, sample("Preview five", true));
        let hidden = !a.popup;
        a.visibility(hwnd, true);
        a.apply_media(hwnd, sample("Preview five", true));
        let hidden_no_replay = !a.popup;
        a.config_path = original_path;
        a.config = original_config;
        a.media = media::State::default();
        a.new_media = media::NewMedia::default();
        a.visibility(hwnd, true);
        paused_first
            && first
            && resumed
            && waiting
            && next
            && disabled
            && suppressed
            && no_replay
            && reenabled
            && hidden
            && hidden_no_replay
    });
    std::fs::remove_file(&popup_config)?;
    if !media_popup_ok {
        return Err(io::Error::other(
            "Native media auto-expand or preference persistence failed",
        ));
    }
    println!("Native media auto-expand: first/new playback, no pause/resume replay, saved tray preference, hidden state preserved.");
    unsafe {
        let mut d: DEV_BROADCAST_DEVICEINTERFACE_W = zeroed();
        d.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        d.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        d.dbcc_classguid = windows_sys::Win32::Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE;
        SendMessageW(
            hwnd,
            WM_DEVICECHANGE,
            DBT_DEVICEARRIVAL as usize,
            (&d as *const DEV_BROADCAST_DEVICEINTERFACE_W) as LPARAM,
        );
    }
    let popup_ok = APP.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|a| a.alert == Some(power::Alert::UsbIn) && a.popup)
    });
    if !popup_ok {
        return Err(io::Error::other("Synthetic USB popup failed"));
    }
    println!("Synthetic USB event dispatched to popup.");
    let bluetooth_ok = APP.with(|s| {
        let mut state = s.borrow_mut();
        let a = state.as_mut().unwrap();
        a.bluetooth_popup(
            hwnd,
            bluetooth::Event {
                connected: true,
                name: "Demo headphones".into(),
            },
        );
        let connected = a.alert == Some(power::Alert::BluetoothIn)
            && a.popup
            && a.bluetooth_name == "Demo headphones";
        a.bluetooth_popup(
            hwnd,
            bluetooth::Event {
                connected: false,
                name: "Demo headphones".into(),
            },
        );
        connected && a.alert == Some(power::Alert::BluetoothOut) && a.popup
    });
    if !bluetooth_ok {
        return Err(io::Error::other("Synthetic Bluetooth popup failed"));
    }
    println!("Synthetic Bluetooth connect and disconnect cards passed.");
    let dynamic_ok = APP.with(|s| {
        let mut state = s.borrow_mut();
        let a = state.as_mut().unwrap();
        a.popup_end(hwnd);
        a.animation = None;
        a.value = 1.;
        a.page = Page::Tools;
        a.alert = None;
        a.set_bluetooth_devices(
            hwnd,
            vec![
                bluetooth::Device {
                    name: "Demo headphones".into(),
                    battery: Some(67),
                },
                bluetooth::Device {
                    name: "Demo mouse".into(),
                    battery: None,
                },
            ],
        );
        let shown = a.hit(point(325., 156.)) == Hit::Page(Page::Bluetooth);
        a.click(hwnd, point(325., 156.));
        let selected = a.page == Page::Bluetooth && a.bluetooth_return == Page::Tools;
        a.set_bluetooth_devices(
            hwnd,
            vec![bluetooth::Device {
                name: "Demo mouse".into(),
                battery: None,
            }],
        );
        let retained = a.page == Page::Bluetooth;
        a.set_bluetooth_devices(hwnd, vec![]);
        let hidden = a.page == Page::Tools && a.hit(point(325., 156.)) == Hit::Page(Page::Today);
        shown && selected && retained && hidden
    });
    if !dynamic_ok {
        return Err(io::Error::other("Dynamic Bluetooth tab test failed"));
    }
    println!("Dynamic Bluetooth tab: appears, selects, remains with one device, disappears and restores previous page.");
    let visibility_ok = APP.with(|s| {
        let mut state = s.borrow_mut();
        let a = state.as_mut().unwrap();
        a.config.hide_fullscreen = false;
        a.fullscreen = false;
        a.visible = true;
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
        a.check_fullscreen(hwnd);
        let recovered = unsafe { IsWindowVisible(hwnd) != 0 };
        a.visibility(hwnd, false);
        a.check_fullscreen(hwnd);
        let manual_hide = unsafe { IsWindowVisible(hwnd) == 0 };
        recovered && manual_hide
    });
    if !visibility_ok {
        return Err(io::Error::other(
            "Automatic recovery/manual Hide test failed",
        ));
    }
    println!("Visibility: restores externally hidden Island; preserves manual Hide.");
    Ok(())
}
fn run() -> io::Result<()> {
    let mut benchmark_args = std::env::args().skip(1);
    if benchmark_args.next().as_deref() == Some("--benchmark") {
        return benchmark::run(
            benchmark_args.next().as_deref().unwrap_or(""),
            benchmark_args.next().as_deref().unwrap_or("30"),
        );
    }
    if std::env::args().any(|a| a == "--check-calendar") {
        calendar::probe();
        return Ok(());
    }
    if std::env::args().any(|a| a == "--check-media") {
        let (manager, session) = media::probe()?;
        let b = power::Battery::read();
        println!(
            "Media manager: {manager}; active session: {session}; battery: {:?}; plugged: {:?}",
            b.percent, b.plugged
        );
        return Ok(());
    }
    let check = std::env::args().any(|a| a == "--check");
    let preview = std::env::args().any(|a| a == "--preview");
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let (config, path) = config::load()?;
    let mut app = App::new(config, path)?;
    if check {
        app.anchor = None;
        app.position_path = std::env::temp_dir().join(format!(
            "dynamic-island-position-{}.txt",
            std::process::id()
        ));
    }
    if preview {
        std::fs::create_dir_all("images")?;
        // Public demo fixtures only: never expose real tasks, apps or machine statistics.
        app.config = config::Config::default();
        app.todo.tasks.clear();
        app.timer = focus::Timer::new(25, 5);
        app.media = media::State {
            available: true,
            active: true,
            title: "Midnight Skyline — live session".into(),
            artist: "Demo Artist".into(),
            playing: true,
            can_toggle: true,
            can_next: true,
            can_prev: true,
            can_seek: true,
            album_accent: Some([108, 178, 250]),
            art: Some(render::preview_art()),
            duration: 200.,
            position: 70.,
            ..Default::default()
        };
        app.volume = volume::State {
            available: true,
            percent: 58,
            mute: false,
        };
        app.battery = power::Battery {
            percent: Some(82),
            plugged: Some(true),
            charging: true,
        };
        app.renderer
            .draw(0., 2., &app.view())?
            .save_png("images/preview-compact.png")
            .map_err(io::Error::other)?;
        app.title_since = Instant::now();
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-expanded.png")
            .map_err(io::Error::other)?;
        app.media.album_accent = Some([250, 135, 36]);
        app.renderer
            .draw(0., 2., &app.view())?
            .save_png("images/preview-compact-warm.png")
            .map_err(io::Error::other)?;
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-expanded-warm.png")
            .map_err(io::Error::other)?;
        app.media.album_accent = Some([108, 178, 250]);
        // Generate a synthetic half-frame for visual review; no user data changes.
        let previous = app.renderer.capture_panel(2., &app.view())?;
        app.page = Page::Tools;
        app.tab_transition = Some(TabTransition {
            previous,
            start: Instant::now() - Duration::from_millis(TAB_DURATION_MS / 2),
            direction: 1.,
        });
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-tab-transition.png")
            .map_err(io::Error::other)?;
        app.tab_transition = None;
        app.page = Page::Media;
        app.title_since = Instant::now() - Duration::from_secs(5);
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-title-scroll.png")
            .map_err(io::Error::other)?;
        app.title_since = Instant::now();
        app.alert = Some(power::Alert::Volume);
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-volume.png")
            .map_err(io::Error::other)?;
        app.alert = Some(power::Alert::UsbIn);
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-usb.png")
            .map_err(io::Error::other)?;
        app.alert = None;
        app.page = Page::Bluetooth;
        app.bluetooth_devices = vec![bluetooth::Device {
            name: "Demo headphones".into(),
            battery: Some(72),
        }];
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-bluetooth.png")
            .map_err(io::Error::other)?;
        app.bluetooth_devices.clear();
        app.page = Page::Media;
        app.alert = None;
        app.media.playing = false;
        app.media.active = false;
        app.media.album_accent = None;
        app.renderer
            .draw(0., 2., &app.view())?
            .save_png("images/preview-idle.png")
            .map_err(io::Error::other)?;
        app.timer.toggle(Instant::now() - Duration::from_secs(360));
        app.renderer
            .draw(0., 2., &app.view())?
            .save_png("images/preview-focus.png")
            .map_err(io::Error::other)?;
        app.page = Page::Audio;
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-audio.png")
            .map_err(io::Error::other)?;
        app.page = Page::Tools;
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-tools.png")
            .map_err(io::Error::other)?;
        app.timer.toggle(Instant::now());
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-tools-edit.png")
            .map_err(io::Error::other)?;
        app.page = Page::System;
        app.monitor.data = monitor::Snapshot {
            cpu: Some(24),
            ram: Some(48),
            ram_used: 7.68,
            ram_total: 16.,
            disks: vec![
                monitor::Disk {
                    label: "C:".into(),
                    percent: 54,
                    free_gib: 230.,
                    total_gib: 500.,
                },
                monitor::Disk {
                    label: "D:".into(),
                    percent: 35,
                    free_gib: 650.,
                    total_gib: 1000.,
                },
            ],
            history: [12, 17, 22, 18, 30, 25, 19, 24, 31, 24]
                .into_iter()
                .collect(),
        };
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-system.png")
            .map_err(io::Error::other)?;
        app.monitor.stop();
        app.page = Page::Today;
        let today = todo::now().date;
        app.todo.tasks = vec![
            todo::Task {
                id: 1,
                title: "Review Rust notes (preview)".into(),
                date: today.clone(),
                minute: Some(540),
                done: false,
                notified: false,
            },
            todo::Task {
                id: 2,
                title: "Finish backend exercise".into(),
                date: today.clone(),
                minute: Some(900),
                done: false,
                notified: false,
            },
            todo::Task {
                id: 3,
                title: "Plan next week".into(),
                date: today,
                minute: None,
                done: true,
                notified: false,
            },
        ];
        app.calendar.connected = true;
        app.calendar.date = todo::now().date;
        app.calendar.events = vec![calendar::Event {
            title: "Lab class (preview)".into(),
            time: "10:30".into(),
            minute: Some(630),
        }];
        app.calendar.status = "1 calendar event (preview)".into();
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-today.png")
            .map_err(io::Error::other)?;
        app.todo_notice = ("2 tasks today".into(), "Review Rust notes (preview)".into());
        app.alert = Some(power::Alert::Todo);
        app.renderer
            .draw(1., 2., &app.view())?
            .save_png("images/preview-todo-reminder.png")
            .map_err(io::Error::other)?;
        return Ok(());
    }
    let class = wide(CLASS);
    let old = unsafe { FindWindowW(class.as_ptr(), null()) };
    if !check && !old.is_null() {
        unsafe {
            PostMessageW(old, tray::SHOW_EXISTING, 0, 0);
        }
        return Ok(());
    }
    let hwnd = create_window()?;
    app.owner = hwnd;
    if let Err(e) = app.redraw(hwnd) {
        unsafe {
            DestroyWindow(hwnd);
        }
        return Err(e);
    }
    let power_watch = power::Watch::start(hwnd);
    let device_watch = devices::Watch::start(hwnd);
    let mut bluetooth_watch = bluetooth::Watch::start(hwnd)
        .map_err(|e| eprintln!("Bluetooth watch: {e}"))
        .ok();
    if !check {
        app.bluetooth = bluetooth_watch.take();
    }
    let fullscreen_watch = fullscreen::Watch::start(hwnd);
    app.audio = volume::Audio::open(hwnd).ok();
    app.refresh_audio();
    let audio_supported = app.volume.available;
    if !check {
        app.worker = Some(media::Worker::start(hwnd));
    }
    APP.with(|s| *s.borrow_mut() = Some(app));
    let tray = match tray::Tray::new(hwnd) {
        Ok(t) => t,
        Err(e) => {
            unsafe {
                DestroyWindow(hwnd);
            }
            return Err(e);
        }
    };
    let mut result = Ok(());
    if check {
        result = check_clicks(hwnd, config.animation_ms);
        with_app(|a| {
            a.monitor.start();
            std::thread::sleep(Duration::from_millis(250));
            a.monitor.sample();
            println!(
                "System monitor: CPU {:?}, RAM {:?}, drives {}",
                a.monitor.data.cpu,
                a.monitor.data.ram,
                a.monitor.data.disks.len()
            );
            a.monitor.stop();
        });
        println!(
            "Device watches: USB {}, audio output {}",
            device_watch.usb_ok(),
            device_watch.audio_ok()
        );
        with_app(|_a| {
            println!(
                "Bluetooth watch started: {}; initial enumeration complete: {}",
                bluetooth_watch.is_some(),
                bluetooth_watch.as_ref().is_some_and(|w| w.ready())
            )
        });
        if let Some(w) = bluetooth_watch.as_ref() {
            w.refresh_batteries(hwnd);
            std::thread::sleep(Duration::from_millis(750));
            let list = w.snapshot();
            println!(
                "Bluetooth snapshot: {} connected, {} battery values",
                list.len(),
                list.iter().filter(|d| d.battery.is_some()).count()
            );
        }
        println!(
            "Battery watch: {}; fullscreen hooks: {}; Core Audio endpoint: {}",
            power_watch.count(),
            fullscreen_watch.count(),
            audio_supported
        );
    } else {
        with_app(|a| {
            a.fullscreen = config.hide_fullscreen && fullscreen::is_fullscreen(hwnd);
            a.reconcile_visibility(hwnd);
            a.sync_today(hwnd);
            a.todo_tick(hwnd);
            if a.config_path.with_file_name("calendar.enabled").exists() {
                a.calendar.request(hwnd);
            }
        });
        let mut msg: MSG = unsafe { zeroed() };
        loop {
            match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
                -1 => {
                    result = Err(io::Error::last_os_error());
                    break;
                }
                0 => break,
                _ => unsafe {
                    if !todo_editor::handle_message(&mut msg) {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                },
            }
        }
    }
    drop(fullscreen_watch);
    drop(power_watch);
    drop(device_watch);
    drop(tray);
    APP.with(|s| s.borrow_mut().take());
    unsafe {
        DestroyWindow(hwnd);
    }
    result
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Dynamic Island: {e}");
        if !std::env::args().any(|a| {
            a == "--check" || a == "--preview" || a == "--check-media" || a == "--benchmark"
        }) {
            let msg = wide(&format!("Dynamic Island: {e}"));
            let title = wide("Dynamic Island");
            unsafe {
                MessageBoxW(null_mut(), msg.as_ptr(), title.as_ptr(), MB_ICONERROR);
            }
        }
        std::process::exit(1);
    }
}
