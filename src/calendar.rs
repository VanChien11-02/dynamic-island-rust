use std::{
    mem::zeroed,
    ptr::null,
    sync::mpsc::{self, Receiver},
};
use windows::{
    ApplicationModel::Appointments::{
        AppointmentManager, AppointmentProperties, AppointmentStoreAccessType,
        FindAppointmentsOptions,
    },
    Foundation::{DateTime, TimeSpan},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, SYSTEMTIME},
    System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
        TzSpecificLocalTimeToSystemTime,
    },
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
pub const UPDATE: u32 = WM_APP + 7;
pub const BROWSE_UPDATE: u32 = WM_APP + 8;
#[derive(Clone, Debug)]
pub struct Event {
    pub title: String,
    pub time: String,
    pub minute: Option<u16>,
}
pub struct Calendar {
    pub events: Vec<Event>,
    pub status: String,
    pub date: String,
    pub connected: bool,
    rx: Option<Receiver<Result<(u32, Vec<Event>), String>>>,
    notified: Vec<String>,
    last_sync: Option<std::time::Instant>,
}
impl Calendar {
    pub fn new() -> Self {
        Self {
            events: vec![],
            status: "Connect Windows Calendar".into(),
            date: String::new(),
            connected: false,
            rx: None,
            notified: vec![],
            last_sync: None,
        }
    }
    pub fn should_refresh(&self, date: &str) -> bool {
        self.connected
            && self.rx.is_none()
            && (self.date != date || self.last_sync.is_some_and(|t| t.elapsed().as_secs() >= 900))
    }
    pub fn request(&mut self, hwnd: HWND) {
        self.request_day(hwnd, crate::todo::now().date, UPDATE);
    }
    pub fn request_day(&mut self, hwnd: HWND, date: String, message: u32) {
        if self.rx.is_some() {
            return;
        }
        if self.date != date {
            self.events.clear();
            self.notified.clear();
        }
        self.date = date.clone();
        self.status = "Checking calendar...".into();
        self.last_sync = Some(std::time::Instant::now());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let hwnd = hwnd as usize;
        std::thread::spawn(move || {
            let r = read_day(&date);
            let _ = tx.send(r);
            unsafe {
                PostMessageW(hwnd as HWND, message, 0, 0);
            }
        });
    }
    pub fn receive(&mut self) {
        if let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            match r {
                Ok((calendars, events)) => {
                    self.connected = calendars > 0 || !events.is_empty();
                    self.status = if !self.connected {
                        "No calendars exposed by Windows".into()
                    } else if events.is_empty() {
                        "No events on this day".into()
                    } else {
                        format!("{} calendar events", events.len())
                    };
                    self.events = events;
                }
                Err(e) => {
                    self.connected = false;
                    self.events.clear();
                    self.status = "Windows calendar unavailable".into();
                    eprintln!("Windows calendar: {e}");
                }
            }
        }
    }
    pub fn due(&mut self, n: &crate::todo::Now) -> Option<String> {
        if self.date != n.date {
            return None;
        }
        let event = self.events.iter().find(|e| {
            e.minute.is_some_and(|m| m <= n.minute && n.minute - m < 2)
                && !self.notified.contains(&format!("{} {}", e.time, e.title))
        })?;
        self.notified
            .push(format!("{} {}", event.time, event.title));
        Some(event.title.clone())
    }
}
fn ticks(ft: FILETIME) -> i64 {
    ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64
}
fn filetime(t: i64) -> FILETIME {
    FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t as u64 >> 32) as u32,
    }
}
fn midnight_range(date: &str) -> Option<(i64, i64)> {
    unsafe {
        let local = crate::todo::date_system(date)?;
        let mut pseudo: FILETIME = zeroed();
        if SystemTimeToFileTime(&local, &mut pseudo) == 0 {
            return None;
        }
        let mut tomorrow: SYSTEMTIME = zeroed();
        if FileTimeToSystemTime(&filetime(ticks(pseudo) + 864_000_000_000), &mut tomorrow) == 0 {
            return None;
        }
        let conv = |l: &SYSTEMTIME| -> Option<i64> {
            let mut utc: SYSTEMTIME = zeroed();
            let mut ft: FILETIME = zeroed();
            if TzSpecificLocalTimeToSystemTime(null(), l, &mut utc) == 0
                || SystemTimeToFileTime(&utc, &mut ft) == 0
            {
                None
            } else {
                Some(ticks(ft))
            }
        };
        let start = conv(&local)?;
        Some((start, conv(&tomorrow)? - start))
    }
}
fn local_minute(t: i64) -> Option<u16> {
    unsafe {
        let mut utc: SYSTEMTIME = zeroed();
        let mut local: SYSTEMTIME = zeroed();
        if FileTimeToSystemTime(&filetime(t), &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0
        {
            None
        } else {
            Some(local.wHour * 60 + local.wMinute)
        }
    }
}
pub fn probe() {
    match read_day(&crate::todo::now().date) {
        Ok((calendars, events)) => println!(
            "Windows Calendar store readable: {calendars} calendars, {} events today",
            events.len()
        ),
        Err(e) => println!("Windows Calendar read unavailable: {e}"),
    }
}
fn read_day(date: &str) -> Result<(u32, Vec<Event>), String> {
    let (start, length) = midnight_range(date).ok_or("Cannot determine local date")?;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).map_err(|e| e.to_string())?;
    }
    let result = (|| -> windows::core::Result<(u32, Vec<Event>)> {
        let store = AppointmentManager::RequestStoreAsync(
            AppointmentStoreAccessType::AllCalendarsReadOnly,
        )?
        .get()?;
        let calendars = store.FindAppointmentCalendarsAsync()?.get()?.Size()?;
        let options = FindAppointmentsOptions::new()?;
        // Request only titles and timing, not bodies, invitees, or locations.
        let props = options.FetchProperties()?;
        props.Clear()?;
        props.Append(&AppointmentProperties::Subject()?)?;
        props.Append(&AppointmentProperties::StartTime()?)?;
        props.Append(&AppointmentProperties::AllDay()?)?;
        options.SetMaxCount(100)?;
        let appointments = store
            .FindAppointmentsAsyncWithOptions(
                DateTime {
                    UniversalTime: start,
                },
                TimeSpan { Duration: length },
                &options,
            )?
            .get()?;
        let mut events = vec![];
        for i in 0..appointments.Size()? {
            let a = appointments.GetAt(i)?;
            let subject = a.Subject().map(|s| s.to_string_lossy()).unwrap_or_default();
            let title = if subject.trim().is_empty() {
                "Calendar event".to_string()
            } else {
                subject
            };
            let all_day = a.AllDay().unwrap_or(false);
            let raw = a.StartTime().ok().map(|x| x.UniversalTime);
            let minute = if all_day || raw.is_some_and(|t| t < start) {
                None
            } else {
                raw.and_then(local_minute)
            };
            let time = if all_day {
                "All day".into()
            } else if minute.is_none() {
                "Ongoing".into()
            } else {
                crate::todo::time_label(minute)
            };
            events.push(Event {
                title,
                time,
                minute,
            });
        }
        events.sort_by_key(|e| e.minute.unwrap_or(0));
        Ok((calendars, events))
    })();
    unsafe {
        RoUninitialize();
    }
    result.map_err(|e| e.to_string())
}
