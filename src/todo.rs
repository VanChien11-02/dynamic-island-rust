use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub date: String,
    pub minute: Option<u16>,
    pub done: bool,
    pub notified: bool,
}
#[derive(Clone, Debug)]
pub struct Now {
    pub date: String,
    pub minute: u16,
}
pub fn now() -> Now {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut t);
    }
    Now {
        date: format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        minute: t.wHour * 60 + t.wMinute,
    }
}
pub fn valid_date(s: &str) -> bool {
    if s.len() != 10 || s.as_bytes()[4] != b'-' || s.as_bytes()[7] != b'-' {
        return false;
    }
    let Some(y) = s.get(0..4).and_then(|x| x.parse::<u32>().ok()) else {
        return false;
    };
    let Some(m) = s.get(5..7).and_then(|x| x.parse::<usize>().ok()) else {
        return false;
    };
    let Some(d) = s.get(8..10).and_then(|x| x.parse::<u32>().ok()) else {
        return false;
    };
    if !(1601..=9999).contains(&y) || !(1..=12).contains(&m) {
        return false;
    }
    let days = [
        31,
        if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
            29
        } else {
            28
        },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    (1..=days[m - 1]).contains(&d)
}
pub fn date_system(s: &str) -> Option<SYSTEMTIME> {
    if !valid_date(s) {
        return None;
    }
    Some(SYSTEMTIME {
        wYear: s[..4].parse().ok()?,
        wMonth: s[5..7].parse().ok()?,
        wDay: s[8..].parse().ok()?,
        wDayOfWeek: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    })
}
pub fn shift_date(s: &str, days: i32) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime},
    };
    unsafe {
        let t = date_system(s)?;
        let mut ft: FILETIME = std::mem::zeroed();
        if SystemTimeToFileTime(&t, &mut ft) == 0 {
            return None;
        }
        let ticks = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64;
        let value = ticks.checked_add(days as i64 * 864_000_000_000)?;
        if value < 0 {
            return None;
        }
        let ft = FILETIME {
            dwHighDateTime: (value as u64 >> 32) as u32,
            dwLowDateTime: value as u32,
        };
        let mut next: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut next) == 0 {
            return None;
        }
        let result = format!("{:04}-{:02}-{:02}", next.wYear, next.wMonth, next.wDay);
        valid_date(&result).then_some(result)
    }
}
pub fn compact_date(s: &str) -> String {
    let Some(t) = date_system(s) else {
        return s.into();
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut day = t;
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime},
    };
    unsafe {
        let mut ft: FILETIME = std::mem::zeroed();
        if SystemTimeToFileTime(&t, &mut ft) != 0 {
            FileTimeToSystemTime(&ft, &mut day);
        }
    }
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    if s[..4] != now().date[..4] {
        format!(
            "{} {}, {}",
            months[(t.wMonth - 1) as usize],
            t.wDay,
            t.wYear
        )
    } else {
        format!(
            "{}, {} {}",
            weekdays[day.wDayOfWeek.min(6) as usize],
            months[(t.wMonth - 1) as usize],
            t.wDay
        )
    }
}
#[derive(Clone, Copy)]
pub enum AgendaItem<'a> {
    Task(&'a Task),
    Event(&'a crate::calendar::Event),
}
impl AgendaItem<'_> {
    fn key(&self, date: &str) -> (u8, u16) {
        match self {
            Self::Task(t) if !t.done && t.date.as_str() < date => (0, t.minute.unwrap_or(0)),
            Self::Task(t) => (
                if t.done {
                    3
                } else if t.minute.is_none() {
                    1
                } else {
                    2
                },
                t.minute.unwrap_or(0),
            ),
            Self::Event(e) => (
                if e.minute.is_none() { 1 } else { 2 },
                e.minute.unwrap_or(0),
            ),
        }
    }
}
pub fn agenda<'a>(
    store: &'a Store,
    events: &'a [crate::calendar::Event],
    date: &str,
    today: &str,
) -> Vec<AgendaItem<'a>> {
    let mut rows: Vec<_> = store
        .tasks
        .iter()
        .filter(|t| t.date == date || (date == today && !t.done && t.date.as_str() < today))
        .map(AgendaItem::Task)
        .collect();
    rows.extend(events.iter().map(AgendaItem::Event));
    rows.sort_by_key(|r| r.key(date));
    rows
}
pub fn parse_time(s: &str) -> Option<Option<u16>> {
    if s.trim().is_empty() {
        return Some(None);
    }
    let (h, m) = s.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(Some(h * 60 + m))
}
pub fn time_label(t: Option<u16>) -> String {
    t.map(|t| format!("{:02}:{:02}", t / 60, t % 60))
        .unwrap_or_default()
}
pub fn validate(title: &str, date: &str, time: &str) -> io::Result<(String, String, Option<u16>)> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 180 || title.contains(['\t', '\r', '\n']) {
        return Err(io::Error::other(
            "Enter a title (1–180 characters, one line).",
        ));
    }
    let date = date.trim();
    if !valid_date(date) {
        return Err(io::Error::other("Use a valid date: YYYY-MM-DD."));
    }
    let minute = parse_time(time.trim())
        .ok_or_else(|| io::Error::other("Use HH:MM (24-hour) or leave time blank."))?;
    Ok((title.into(), date.into(), minute))
}
#[derive(Clone)]
pub struct Store {
    pub tasks: Vec<Task>,
    pub digest: String,
    pub path: PathBuf,
    pub error: String,
}
impl Store {
    pub fn load(path: PathBuf) -> Self {
        match fs::read_to_string(&path) {
            Ok(s) => match Self::parse(path.clone(), &s) {
                Ok(x) => x,
                Err(e) => Self {
                    tasks: vec![],
                    digest: String::new(),
                    path,
                    error: e.to_string(),
                },
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self {
                tasks: vec![],
                digest: String::new(),
                path,
                error: String::new(),
            },
            Err(e) => Self {
                tasks: vec![],
                digest: String::new(),
                path,
                error: e.to_string(),
            },
        }
    }
    fn parse(path: PathBuf, s: &str) -> io::Result<Self> {
        let mut store = Self {
            tasks: vec![],
            digest: String::new(),
            path,
            error: String::new(),
        };
        for line in s.lines() {
            if let Some(date) = line.strip_prefix("#digest=") {
                store.digest = date.to_string();
                continue;
            }
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<_> = line.splitn(6, '\t').collect();
            if fields.len() != 6 {
                return Err(io::Error::other(
                    "Invalid todo.tsv; existing file preserved",
                ));
            }
            let id = fields[0].parse::<u64>().map_err(io::Error::other)?;
            if store.tasks.iter().any(|t| t.id == id)
                || !matches!(fields[3], "0" | "1")
                || !matches!(fields[4], "0" | "1")
            {
                return Err(io::Error::other("Invalid task record"));
            }
            let (title, date, minute) = validate(fields[5], fields[1], fields[2])?;
            store.tasks.push(Task {
                id,
                title,
                date,
                minute,
                done: fields[3] == "1",
                notified: fields[4] == "1",
            });
        }
        Ok(store)
    }
    fn save(&self) -> io::Result<()> {
        if !self.error.is_empty() {
            return Err(io::Error::other(self.error.clone()));
        }
        let mut text = format!("# Dynamic Island local tasks\n#digest={}\n", self.digest);
        for t in &self.tasks {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                t.id,
                t.date,
                time_label(t.minute),
                u8::from(t.done),
                u8::from(t.notified),
                t.title
            ));
        }
        let temp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = (|| {
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temp, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
    pub fn put(&mut self, id: Option<u64>, title: &str, date: &str, time: &str) -> io::Result<()> {
        let (title, date, minute) = validate(title, date, time)?;
        let mut next = self.clone();
        if let Some(id) = id {
            let t = next
                .tasks
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or_else(|| io::Error::other("Task no longer exists"))?;
            if t.date != date || t.minute != minute {
                t.notified = false;
            }
            t.title = title;
            t.date = date;
            t.minute = minute;
        } else {
            if next.tasks.len() >= 1000 {
                return Err(io::Error::other("Task limit reached"));
            }
            let id = next
                .tasks
                .iter()
                .map(|t| t.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| io::Error::other("Task ID exhausted"))?;
            next.tasks.push(Task {
                id,
                title,
                date,
                minute,
                done: false,
                notified: false,
            });
        }
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn toggle(&mut self, id: u64) -> io::Result<()> {
        let mut next = self.clone();
        let t = next
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| io::Error::other("Task no longer exists"))?;
        t.done = !t.done;
        if !t.done {
            t.notified = false;
        }
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn delete(&mut self, id: u64) -> io::Result<()> {
        let mut next = self.clone();
        next.tasks.retain(|t| t.id != id);
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn restore(&mut self, mut task: Task) -> io::Result<()> {
        let mut next = self.clone();
        if next.tasks.iter().any(|t| t.id == task.id) {
            task.id = next
                .tasks
                .iter()
                .map(|t| t.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| io::Error::other("Task ID exhausted"))?;
        }
        next.tasks.push(task);
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn ordered(&self, _date: &str) -> Vec<&Task> {
        let mut list: Vec<_> = self.tasks.iter().collect();
        list.sort_by(|a, b| {
            (a.done, a.date.as_str(), a.minute.unwrap_or(1440), a.id).cmp(&(
                b.done,
                b.date.as_str(),
                b.minute.unwrap_or(1440),
                b.id,
            ))
        });
        list
    }
    pub fn pending(&self, date: &str) -> usize {
        self.tasks
            .iter()
            .filter(|t| !t.done && t.date.as_str() <= date)
            .count()
    }
    pub fn has_pending(&self) -> bool {
        self.tasks.iter().any(|t| !t.done)
    }
    pub fn reminder(&mut self, n: &Now) -> io::Result<Option<(String, String)>> {
        if self.pending(&n.date) == 0 || !self.error.is_empty() {
            return Ok(None);
        }
        let mut next = self.clone();
        let due: Vec<_> = self
            .tasks
            .iter()
            .filter(|t| {
                !t.done
                    && !t.notified
                    && t.minute.is_some()
                    && (t.date < n.date || (t.date == n.date && t.minute.unwrap() <= n.minute))
            })
            .collect();
        let daily = self.digest != n.date;
        if !daily && due.is_empty() {
            return Ok(None);
        }
        next.digest = n.date.clone();
        for t in &mut next.tasks {
            if due.iter().any(|d| d.id == t.id) {
                t.notified = true;
            }
        }
        let result = if !due.is_empty() {
            (
                format!(
                    "{} task{} due",
                    due.len(),
                    if due.len() == 1 { "" } else { "s" }
                ),
                due[0].title.clone(),
            )
        } else {
            (
                format!("{} tasks today", self.pending(&n.date)),
                self.ordered(&n.date)
                    .first()
                    .map(|t| t.title.clone())
                    .unwrap_or_default(),
            )
        };
        next.save()?;
        *self = next;
        Ok(Some(result))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_time() {
        assert_eq!(shift_date("2026-12-31", 1).as_deref(), Some("2027-01-01"));
        assert_eq!(shift_date("2028-03-01", -1).as_deref(), Some("2028-02-29"));
        assert!(valid_date("2028-02-29"));
        assert!(!valid_date("2027-02-29"));
        assert_eq!(parse_time("23:59"), Some(Some(1439)));
        assert_eq!(parse_time(""), Some(None));
        assert_eq!(parse_time("24:01"), None);
    }
    #[test]
    fn agenda_merges_by_day_and_time_with_overdue_and_completed() {
        let date = "2026-12-31";
        let mk = |id, title: &str, date: &str, minute, done| Task {
            id,
            title: title.into(),
            date: date.into(),
            minute,
            done,
            notified: false,
        };
        let store = Store {
            tasks: vec![
                mk(1, "Evening", date, Some(1020), false),
                mk(2, "Overdue", "2026-12-30", None, false),
                mk(3, "Tomorrow", "2027-01-01", None, false),
                mk(4, "All day", date, None, false),
                mk(5, "Done", date, Some(300), true),
            ],
            digest: String::new(),
            path: PathBuf::new(),
            error: String::new(),
        };
        let events = vec![crate::calendar::Event {
            title: "Morning event".into(),
            time: "09:00".into(),
            minute: Some(540),
        }];
        let rows = agenda(&store, &events, date, date);
        let labels: Vec<_> = rows
            .iter()
            .map(|r| match r {
                AgendaItem::Task(t) => t.title.as_str(),
                AgendaItem::Event(e) => e.title.as_str(),
            })
            .collect();
        assert_eq!(
            labels,
            vec!["Overdue", "All day", "Morning event", "Evening", "Done"]
        );
        assert_eq!(agenda(&store, &[], "2027-01-01", date).len(), 1);
    }
    #[test]
    fn completed_before_deadline_has_no_reminder_and_overdue_survives_resume() {
        let path =
            std::env::temp_dir().join(format!("di-todo-resume-test-{}.tsv", std::process::id()));
        assert!(!path.exists());
        let mut s = Store::load(path.clone());
        s.put(None, "Completed", "2026-12-31", "09:00").unwrap();
        s.toggle(1).unwrap();
        s.put(None, "Pending future", "2027-01-01", "12:00")
            .unwrap();
        assert!(s
            .reminder(&Now {
                date: "2026-12-31".into(),
                minute: 600
            })
            .unwrap()
            .is_none());
        assert!(s
            .reminder(&Now {
                date: "2027-01-02".into(),
                minute: 100
            })
            .unwrap()
            .is_some());
        assert!(s
            .reminder(&Now {
                date: "2027-01-02".into(),
                minute: 101
            })
            .unwrap()
            .is_none());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn persisted_sort_and_reminders() {
        let p = std::env::temp_dir().join(format!("di-todo-test-{}.tsv", std::process::id()));
        let _ = fs::remove_file(&p);
        let mut s = Store::load(p.clone());
        s.put(None, "Study Rust", "2026-12-31", "09:00").unwrap();
        s.put(None, "Later", "2027-01-01", "").unwrap();
        let n = Now {
            date: "2026-12-31".into(),
            minute: 540,
        };
        assert_eq!(s.pending(&n.date), 1);
        assert!(s.reminder(&n).unwrap().is_some());
        assert!(s.reminder(&n).unwrap().is_none());
        let mut r = Store::load(p.clone());
        assert!(r.reminder(&n).unwrap().is_none());
        r.toggle(1).unwrap();
        assert_eq!(r.pending(&n.date), 0);
        r.delete(2).unwrap();
        assert_eq!(r.tasks.len(), 1);
        fs::remove_file(p).unwrap();
    }
}
