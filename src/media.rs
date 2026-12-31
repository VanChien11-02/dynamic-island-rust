use std::{
    io,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::Instant,
};
use windows::{
    Foundation::{EventRegistrationToken, TypedEventHandler},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    },
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
pub const UPDATE: u32 = WM_APP + 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}
#[derive(Clone, Debug)]
pub struct State {
    pub available: bool,
    pub active: bool,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub timeline_start: i64,
    pub album_accent: Option<[u8; 3]>,
    pub art: Option<Art>,
    pub position: f64,
    pub duration: f64,
    pub observed: Instant,
}
impl Default for State {
    fn default() -> Self {
        Self {
            available: false,
            active: false,
            source: String::new(),
            title: String::new(),
            artist: String::new(),
            playing: false,
            can_toggle: false,
            can_next: false,
            can_prev: false,
            can_seek: false,
            timeline_start: 0,
            album_accent: None,
            art: None,
            position: 0.0,
            duration: 0.0,
            observed: Instant::now(),
        }
    }
}
impl State {
    pub fn same_compact(&self, other: &Self) -> bool {
        self.active == other.active
            && self.playing == other.playing
            && self.title == other.title
            && self.album_accent == other.album_accent
            && self.art == other.art
    }
    pub fn progress(&self) -> Option<f32> {
        if self.duration <= 0.0 {
            return None;
        }
        let pos = self.position
            + if self.playing {
                self.observed.elapsed().as_secs_f64()
            } else {
                0.0
            };
        Some((pos / self.duration).clamp(0.0, 1.0) as f32)
    }
    pub fn permits(&self, c: Control) -> bool {
        self.active
            && match c {
                Control::Prev => self.can_prev,
                Control::Toggle => self.can_toggle,
                Control::Next => self.can_next,
            }
    }
}
// Remember the last actually played item, not merely the previous playback state.
// Some browsers briefly drop their media session on pause, so keep this identity
// even through a missing session. Only Windows-provided titles/sources are used.
#[derive(Default)]
pub struct NewMedia {
    last: Option<(String, String)>,
}
impl NewMedia {
    pub fn observe(&mut self, state: &State) -> bool {
        let title = state.title.trim();
        let source = state.source.trim();
        if !state.active || !state.playing || title.is_empty() {
            return false;
        }
        if let Some((previous_source, previous_title)) = self.last.as_mut() {
            if previous_title == title
                && (source.is_empty() || previous_source.is_empty() || previous_source == source)
            {
                if previous_source.is_empty() && !source.is_empty() {
                    *previous_source = source.into();
                }
                return false;
            }
        }
        self.last = Some((source.into(), title.into()));
        true
    }
}
#[cfg(test)]
mod new_media_tests {
    use super::*;
    fn item(title: &str, source: &str, playing: bool) -> State {
        State {
            active: true,
            title: title.into(),
            source: source.into(),
            playing,
            ..State::default()
        }
    }
    #[test]
    fn initial_and_new_playback_expand_once_not_pause_resume() {
        let mut track = NewMedia::default();
        assert!(!track.observe(&item("First", "browser", false)));
        assert!(track.observe(&item("First", "browser", true)));
        assert!(!track.observe(&item("First", "browser", true)));
        assert!(!track.observe(&item("First", "browser", false)));
        assert!(!track.observe(&State::default())); // session can disappear during pause
        assert!(!track.observe(&item("First", "browser", true)));
        assert!(!track.observe(&item("Second", "browser", false)));
        assert!(track.observe(&item("Second", "browser", true)));
        assert!(!track.observe(&item("Second", "browser", true)));
        assert!(track.observe(&item("Third", "browser", true)));
    }
    #[test]
    fn delayed_metadata_and_source_do_not_trigger_duplicates() {
        let mut track = NewMedia::default();
        assert!(!track.observe(&item("", "browser", true)));
        assert!(track.observe(&item("Video", "", true)));
        assert!(!track.observe(&item("Video", "browser", true)));
        assert!(!track.observe(&item("Video", "", true)));
        assert!(track.observe(&item("Video", "other-app", true)));
        assert!(!track.observe(&item("Video", "other-app", false)));
        assert!(!track.observe(&item("Video", "other-app", true)));
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Prev,
    Toggle,
    Next,
}
#[derive(Clone, Copy)]
enum Command {
    Session,
    Metadata,
    Playback,
    Control(Control),
    Seek(f32),
    Stop,
}
pub struct Worker {
    tx: Sender<Command>,
    rx: Receiver<State>,
}
impl Worker {
    pub fn start(hwnd: HWND) -> Self {
        let (tx, commands) = mpsc::channel();
        let (updates, rx) = mpsc::channel();
        let event_tx = tx.clone();
        let hwnd = hwnd as usize;
        std::thread::spawn(move || {
            let result = worker_loop(hwnd, &event_tx, commands, &updates);
            if let Err(err) = result {
                eprintln!("Media session unavailable: {err}");
                publish(hwnd, &updates, State::default());
            }
        });
        Self { tx, rx }
    }
    pub fn latest(&self) -> Option<State> {
        self.rx.try_iter().last()
    }
    pub fn seek(&self, fraction: f32) {
        let _ = self.tx.send(Command::Seek(fraction));
    }
    pub fn control(&self, c: Control) {
        let _ = self.tx.send(Command::Control(c));
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
    }
}
fn publish(hwnd: usize, tx: &Sender<State>, state: State) {
    if tx.send(state).is_ok() {
        unsafe {
            PostMessageW(hwnd as HWND, UPDATE, 0, 0);
        }
    }
}
struct Apartment;
impl Apartment {
    fn enter() -> windows::core::Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}

fn square_crop(w: u32, h: u32) -> Option<(u32, u32, BitmapBounds)> {
    let short = w.min(h);
    if short == 0 {
        return None;
    }
    let side = short.min(256);
    let scale = |v: u32| ((v as u64 * side as u64 + short as u64 / 2) / short as u64) as u32;
    let (w, h) = (scale(w), scale(h));
    Some((
        w,
        h,
        BitmapBounds {
            X: (w - side) / 2,
            Y: (h - side) / 2,
            Width: side,
            Height: side,
        },
    ))
}
fn thumbnail(p: &Properties) -> Option<Art> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let d = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    let (w, h) = (d.PixelWidth().ok()?, d.PixelHeight().ok()?);
    let (w, h, bounds) = square_crop(w, h)?;
    let t = BitmapTransform::new().ok()?;
    t.SetScaledWidth(w).ok()?;
    t.SetScaledHeight(h).ok()?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    t.SetBounds(bounds).ok()?;
    let side = bounds.Width;
    let bytes = d
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .get()
        .ok()?
        .DetachPixelData()
        .ok()?;
    if bytes.len() != side as usize * side as usize * 4 {
        return None;
    }
    Some(Art {
        width: side,
        height: side,
        rgba: bytes.to_vec().into(),
    })
}
fn metadata(session: &Session, state: &mut State) {
    if let Ok(p) = session.TryGetMediaPropertiesAsync().and_then(|a| a.get()) {
        state.title = p.Title().map(|x| x.to_string_lossy()).unwrap_or_default();
        state.artist = p.Artist().map(|x| x.to_string_lossy()).unwrap_or_default();
        state.art = thumbnail(&p);
        state.album_accent = state.art.as_ref().and_then(album_color);
    }
}
fn playback(session: &Session, state: &mut State) {
    if let Ok(p) = session.GetPlaybackInfo() {
        state.playing = p.PlaybackStatus().ok() == Some(PlaybackStatus::Playing);
        if let Ok(c) = p.Controls() {
            state.can_prev = c.IsPreviousEnabled().unwrap_or(false);
            state.can_next = c.IsNextEnabled().unwrap_or(false);
            state.can_seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
            state.can_toggle = if state.playing {
                c.IsPauseEnabled().unwrap_or(false)
            } else {
                c.IsPlayEnabled().unwrap_or(false)
            };
        }
    }
    if let Ok(t) = session.GetTimelineProperties() {
        let start = t.StartTime().map(|x| x.Duration).unwrap_or(0);
        let end = t.EndTime().map(|x| x.Duration).unwrap_or(0);
        let pos = t.Position().map(|x| x.Duration).unwrap_or(0);
        state.timeline_start = start;
        state.duration = (end.saturating_sub(start).max(0) as f64) / 10_000_000.0;
        state.position = (pos.saturating_sub(start).max(0) as f64) / 10_000_000.0;
    }
    state.observed = Instant::now();
}
struct SessionWatch {
    session: Session,
    metadata: Option<EventRegistrationToken>,
    playback: Option<EventRegistrationToken>,
    timeline: Option<EventRegistrationToken>,
}
impl SessionWatch {
    fn new(session: Session, tx: &Sender<Command>) -> Self {
        let a = tx.clone();
        let b = tx.clone();
        let c = tx.clone();
        let metadata = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(Command::Metadata);
                Ok(())
            }))
            .ok();
        let playback = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = b.send(Command::Playback);
                Ok(())
            }))
            .ok();
        let timeline = session
            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = c.send(Command::Playback);
                Ok(())
            }))
            .ok();
        Self {
            session,
            metadata,
            playback,
            timeline,
        }
    }
}
impl Drop for SessionWatch {
    fn drop(&mut self) {
        if let Some(t) = self.metadata {
            let _ = self.session.RemoveMediaPropertiesChanged(t);
        }
        if let Some(t) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(t);
        }
        if let Some(t) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(t);
        }
    }
}
fn worker_loop(
    hwnd: usize,
    tx: &Sender<Command>,
    rx: Receiver<Command>,
    updates: &Sender<State>,
) -> windows::core::Result<()> {
    let _apartment = Apartment::enter()?;
    let manager = Manager::RequestAsync()?.get()?;
    let notifier = tx.clone();
    let token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = notifier.send(Command::Session);
        Ok(())
    }))?;
    let mut watch: Option<SessionWatch> = None;
    let mut state = State {
        available: true,
        ..State::default()
    };
    let mut cmd = Command::Session;
    loop {
        match cmd {
            Command::Stop => break,
            Command::Session => {
                watch = None;
                state = State {
                    available: true,
                    ..State::default()
                };
                if let Ok(session) = manager.GetCurrentSession() {
                    state.active = true;
                    state.source = session
                        .SourceAppUserModelId()
                        .map(|x| x.to_string_lossy())
                        .unwrap_or_default();
                    metadata(&session, &mut state);
                    playback(&session, &mut state);
                    watch = Some(SessionWatch::new(session, tx));
                }
            }
            Command::Metadata => {
                if let Some(w) = &watch {
                    metadata(&w.session, &mut state);
                    playback(&w.session, &mut state);
                }
            }
            Command::Playback => {
                if let Some(w) = &watch {
                    playback(&w.session, &mut state);
                }
            }
            Command::Seek(fraction) => {
                if let Some(w) = &watch {
                    if state.can_seek {
                        if let Some(ticks) =
                            seek_ticks(state.timeline_start, state.duration, fraction)
                        {
                            match w
                                .session
                                .TryChangePlaybackPositionAsync(ticks)
                                .and_then(|a| a.get())
                            {
                                Ok(true) => {
                                    state.position =
                                        state.duration * fraction.clamp(0.0, 1.0) as f64;
                                    state.observed = Instant::now();
                                }
                                Ok(false) => {
                                    playback(&w.session, &mut state);
                                }
                                Err(e) => {
                                    eprintln!("Seek: {e}");
                                    playback(&w.session, &mut state);
                                }
                            }
                        }
                    }
                }
            }
            Command::Control(control) => {
                if let Some(w) = &watch {
                    if state.permits(control) {
                        let result = match control {
                            Control::Prev => w.session.TrySkipPreviousAsync(),
                            Control::Toggle => w.session.TryTogglePlayPauseAsync(),
                            Control::Next => w.session.TrySkipNextAsync(),
                        };
                        if let Err(err) = result.and_then(|a| a.get()) {
                            eprintln!("Media action: {err}")
                        }
                        playback(&w.session, &mut state);
                    }
                }
            }
        }
        publish(hwnd, updates, state.clone());
        cmd = match rx.recv() {
            Ok(c) => c,
            Err(_) => break,
        };
    }
    drop(watch);
    let _ = manager.RemoveCurrentSessionChanged(token);
    Ok(())
}
pub fn probe() -> io::Result<(bool, bool)> {
    let _a = Apartment::enter().map_err(io::Error::other)?;
    let m = Manager::RequestAsync()
        .and_then(|a| a.get())
        .map_err(io::Error::other)?;
    if let Ok(session) = m.GetCurrentSession() {
        let mut state = State {
            available: true,
            active: true,
            ..State::default()
        };
        metadata(&session, &mut state);
        playback(&session, &mut state);
        if let Some(art) = &state.art {
            println!("Square artwork: {}x{}", art.width, art.height);
        }
        println!(
            "Metadata: title={} artist={} album_art={} playback_control={} timeline={}",
            !state.title.is_empty(),
            !state.artist.is_empty(),
            state.art.is_some(),
            state.can_toggle,
            state.duration > 0.0
        );
        println!(
            "Seek supported: {}; album accent extracted: {}",
            state.can_seek && state.duration > 0.0,
            state.album_accent.is_some()
        );
        Ok((true, true))
    } else {
        Ok((true, false))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_is_bounded_and_controls_require_session() {
        let mut s = State {
            duration: 120.0,
            position: 60.0,
            can_next: true,
            ..State::default()
        };
        assert_eq!(s.progress(), Some(0.5));
        assert!(!s.permits(Control::Next));
        s.active = true;
        assert!(s.permits(Control::Next));
        s.position = 200.0;
        assert_eq!(s.progress(), Some(1.0));
    }
}

pub fn album_color(art: &Art) -> Option<[u8; 3]> {
    let mut weight = [0u64; 64];
    let mut sums = [[0u64; 3]; 64];
    for p in art.rgba.chunks_exact(4) {
        let a = p[3] as u32;
        if a < 180 {
            continue;
        }
        let c = [
            (p[0] as u32 * 255 / a).min(255),
            (p[1] as u32 * 255 / a).min(255),
            (p[2] as u32 * 255 / a).min(255),
        ];
        let max = *c.iter().max()?;
        let min = *c.iter().min()?;
        if max - min < 35 || max < 70 {
            continue;
        }
        let i = ((c[0] / 64) * 16 + (c[1] / 64) * 4 + c[2] / 64) as usize;
        let w = (max - min) as u64;
        weight[i] += w;
        for k in 0..3 {
            sums[i][k] += c[k] as u64 * w;
        }
    }
    let (i, &w) = weight.iter().enumerate().max_by_key(|(_, x)| *x)?;
    if w == 0 {
        return None;
    }
    let mut c = [
        (sums[i][0] / w) as u8,
        (sums[i][1] / w) as u8,
        (sums[i][2] / w) as u8,
    ];
    let luma = (54 * c[0] as u32 + 183 * c[1] as u32 + 19 * c[2] as u32) / 256;
    if luma < 125 {
        for x in &mut c {
            *x = ((u32::from(*x) * 60 + 255 * 40) / 100) as u8;
        }
    } else if luma > 220 {
        for x in &mut c {
            *x = (u32::from(*x) * 88 / 100) as u8;
        }
    }
    Some(c)
}
pub fn seek_ticks(start: i64, duration: f64, fraction: f32) -> Option<i64> {
    if !duration.is_finite() || duration <= 0.0 || !fraction.is_finite() {
        return None;
    }
    Some(
        start.saturating_add(
            (duration * 10_000_000.0 * fraction.clamp(0.0, 1.0) as f64).round() as i64,
        ),
    )
}
#[cfg(test)]
mod v04_tests {
    use super::*;
    #[test]
    fn seek_is_clamped_and_uses_timeline_offset() {
        assert_eq!(seek_ticks(10_000_000, 100., 0.5), Some(510_000_000));
        assert_eq!(seek_ticks(0, 100., 1.2), Some(1_000_000_000));
        assert_eq!(seek_ticks(0, 0., 0.5), None);
    }
    #[test]
    fn square_crop_preserves_center_without_upscaling() {
        let (w, h, b) = square_crop(1920, 1080).unwrap();
        assert_eq!(
            (w, h, b.X, b.Y, b.Width, b.Height),
            (455, 256, 99, 0, 256, 256)
        );
        let (w, h, b) = square_crop(90, 180).unwrap();
        assert_eq!(
            (w, h, b.X, b.Y, b.Width, b.Height),
            (90, 180, 0, 45, 90, 90)
        );
        assert!(square_crop(0, 120).is_none());
    }
    #[test]
    fn color_extracts_saturated_pixels_and_rejects_gray() {
        let a = Art {
            width: 2,
            height: 1,
            rgba: vec![20, 80, 220, 255, 20, 80, 220, 255].into(),
        };
        let c = album_color(&a).unwrap();
        assert!(c[2] > c[0]);
        assert!(album_color(&Art {
            width: 1,
            height: 1,
            rgba: vec![100, 100, 100, 255].into()
        })
        .is_none());
    }
}
