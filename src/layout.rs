use crate::media::Control;
use std::time::Duration;
pub const COMPACT: (f32, f32) = (188., 36.);
pub const EXPANDED: (f32, f32) = (374., 172.);
pub const TIMER_BUTTON_X: f32 = 147.;
pub const TIMER_TOGGLE_Y: f32 = 61.;
pub const TIMER_RESET_Y: f32 = 112.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Media,
    Audio,
    Tools,
    System,
    Today,
    Bluetooth,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Media(Control),
    Page(Page),
    Volume(u8),
    Seek(u8),
    Mute,
    TimerToggle,
    TimerReset,
    TimerAdjust(crate::focus::Phase, i32),
    TodoAdd,
    TodoSource,
    TodoDate(i32),
    TodoToday,
    CalendarEvent,
    TodoPage(i32),
    TodoToggle(usize),
    TodoEdit(usize),
    TodoTrash(usize),
    TodoUndo,
    BluetoothRefresh,
    BluetoothPage(i32),
    Other,
}
pub const BASE_PAGES: [Page; 4] = [Page::Media, Page::Tools, Page::System, Page::Today];
const BLUETOOTH_PAGES: [Page; 5] = [
    Page::Media,
    Page::Tools,
    Page::System,
    Page::Today,
    Page::Bluetooth,
];
pub fn nav_pages(bluetooth: bool) -> &'static [Page] {
    if bluetooth {
        &BLUETOOTH_PAGES
    } else {
        &BASE_PAGES
    }
}
pub fn nav_width(bluetooth: bool) -> f32 {
    344. / nav_pages(bluetooth).len() as f32
}
pub fn tab_direction(from: Page, to: Page) -> f32 {
    let index = |p| match p {
        Page::Media => 0,
        Page::Audio => 1,
        Page::Tools => 2,
        Page::System => 3,
        Page::Today => 4,
        Page::Bluetooth => 5,
    };
    if index(to) >= index(from) {
        1.
    } else {
        -1.
    }
}
pub fn hit(page: Page, x: f32, y: f32, bluetooth: bool) -> Hit {
    if (146.0..=166.0).contains(&y) && (15.0..359.0).contains(&x) {
        return Hit::Page(
            nav_pages(bluetooth)[((x - 15.) / nav_width(bluetooth))
                .floor()
                .min((nav_pages(bluetooth).len() - 1) as f32)
                as usize],
        );
    }
    match page {
        Page::Bluetooth if bluetooth && (8.0..32.0).contains(&y) && (288.0..359.0).contains(&x) => {
            Hit::BluetoothRefresh
        }
        Page::Bluetooth
            if bluetooth && (126.0..145.0).contains(&y) && (296.0..325.0).contains(&x) =>
        {
            Hit::BluetoothPage(-1)
        }
        Page::Bluetooth
            if bluetooth && (126.0..145.0).contains(&y) && (328.0..359.0).contains(&x) =>
        {
            Hit::BluetoothPage(1)
        }
        Page::Media if (304.0..360.0).contains(&x) && (101.0..142.0).contains(&y) => {
            Hit::Page(Page::Audio)
        }
        Page::Audio if (13.0..75.0).contains(&x) && (7.0..32.0).contains(&y) => {
            Hit::Page(Page::Media)
        }
        Page::Media if (71.0..=96.0).contains(&y) && (10.0..364.0).contains(&x) => {
            Hit::Seek((((x - 17.) / 340.).clamp(0., 1.) * 100.).round() as u8)
        }
        Page::Media if (100.0..=142.0).contains(&y) => {
            if (86.0..126.0).contains(&x) {
                Hit::Media(Control::Prev)
            } else if (163.0..211.0).contains(&x) {
                Hit::Media(Control::Toggle)
            } else if (248.0..288.0).contains(&x) {
                Hit::Media(Control::Next)
            } else {
                Hit::Other
            }
        }
        Page::Audio if (43.0..=115.0).contains(&y) => {
            if (20.0..72.0).contains(&x) {
                Hit::Mute
            } else if (79.0..345.0).contains(&x) && (70.0..100.0).contains(&y) {
                Hit::Volume((((x - 89.) / 244.).clamp(0., 1.) * 100.).round() as u8)
            } else {
                Hit::Other
            }
        }
        Page::Tools if (y - TIMER_TOGGLE_Y).abs() <= 21. && (x - TIMER_BUTTON_X).abs() <= 22. => {
            Hit::TimerToggle
        }
        Page::Tools if (y - TIMER_RESET_Y).abs() <= 21. && (x - TIMER_BUTTON_X).abs() <= 22. => {
            Hit::TimerReset
        }
        Page::Tools
            if (56.0..=123.0).contains(&y)
                && ((264.0..288.0).contains(&x) || (327.0..353.0).contains(&x)) =>
        {
            let phase = if y < 89. {
                crate::focus::Phase::Focus
            } else {
                crate::focus::Phase::Break
            };
            Hit::TimerAdjust(phase, if x < 289. { -1 } else { 1 })
        }
        Page::Today if (8.0..=31.).contains(&y) => {
            if (15.0..43.0).contains(&x) {
                Hit::TodoDate(-1)
            } else if (151.0..181.0).contains(&x) {
                Hit::TodoDate(1)
            } else if (185.0..237.0).contains(&x) || (44.0..150.0).contains(&x) {
                Hit::TodoToday
            } else if (240.0..302.0).contains(&x) {
                Hit::TodoSource
            } else if (306.0..359.0).contains(&x) {
                Hit::TodoAdd
            } else {
                Hit::Other
            }
        }
        Page::Today if (132.0..146.0).contains(&y) => {
            if (180.0..244.0).contains(&x) {
                Hit::TodoUndo
            } else if (296.0..325.0).contains(&x) {
                Hit::TodoPage(-1)
            } else if (328.0..359.0).contains(&x) {
                Hit::TodoPage(1)
            } else {
                Hit::Other
            }
        }
        Page::Today if (34.0..132.0).contains(&y) && (15.0..359.0).contains(&x) => {
            let row = ((y - 34.) / 33.).floor() as usize;
            if (77.0..107.0).contains(&x) {
                Hit::TodoToggle(row)
            } else if x >= 326. {
                Hit::TodoTrash(row)
            } else {
                Hit::TodoEdit(row)
            }
        }
        _ => Hit::Other,
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub width: u32,
    pub height: u32,
    pub radius: f32,
}
pub fn bounds(progress: f32, scale: f32) -> Bounds {
    let p = progress.clamp(0., 1.);
    let lerp = |a: f32, b: f32| a + (b - a) * p;
    Bounds {
        width: (lerp(COMPACT.0, EXPANDED.0) * scale).round().max(1.) as u32,
        height: (lerp(COMPACT.1, EXPANDED.1) * scale).round().max(1.) as u32,
        radius: lerp(18., 27.) * scale,
    }
}
pub fn tween(from: f32, to: f32, elapsed: Duration, duration_ms: u64) -> (f32, bool) {
    let t = (elapsed.as_secs_f32() * 1000. / duration_ms.max(1) as f32).clamp(0., 1.);
    let smooth = t * t * t * (t * (6. * t - 15.) + 10.);
    (from + (to - from) * smooth, t >= 1.)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_slide_follows_navigation_order() {
        assert_eq!(tab_direction(Page::Media, Page::Today), 1.);
        assert_eq!(tab_direction(Page::Today, Page::Tools), -1.);
        assert_eq!(tab_direction(Page::Media, Page::Audio), 1.);
        assert_eq!(tab_direction(Page::Audio, Page::Media), -1.);
    }
    #[test]
    fn dynamic_navigation() {
        assert_eq!(nav_pages(false).len(), 4);
        assert_eq!(nav_pages(true).len(), 5);
        for (i, page) in nav_pages(true).iter().copied().enumerate() {
            assert_eq!(
                hit(
                    Page::Media,
                    15. + (i as f32 + 0.5) * nav_width(true),
                    156.,
                    true
                ),
                Hit::Page(page)
            );
        }
        assert_eq!(hit(Page::Media, 325., 156., false), Hit::Page(Page::Today));
        assert_eq!(
            hit(Page::Media, 325., 156., true),
            Hit::Page(Page::Bluetooth)
        );
    }
    #[test]
    fn geometry_and_tween() {
        assert_eq!(bounds(0., 1.).width, 188);
        assert_eq!(bounds(1., 1.).height, 172);
        assert_eq!(bounds(0., 1.5).width, 282);
        assert_eq!(tween(1., 0., Duration::from_millis(115), 230), (0.5, false));
    }
    #[test]
    fn hit_regions_match_controls() {
        assert_eq!(
            hit(Page::Media, 187., 120., false),
            Hit::Media(Control::Toggle)
        );
        assert_eq!(hit(Page::Media, 187., 79., false), Hit::Seek(50));
        assert_eq!(hit(Page::Audio, 211., 85., false), Hit::Volume(50));
        assert_eq!(
            hit(Page::Tools, TIMER_BUTTON_X, TIMER_TOGGLE_Y, false),
            Hit::TimerToggle
        );
        assert_eq!(
            hit(Page::Tools, TIMER_BUTTON_X, TIMER_RESET_Y, false),
            Hit::TimerReset
        );
        assert_eq!(hit(Page::Tools, 66., 86., false), Hit::Other);
        assert_eq!(
            hit(Page::Tools, 276., 72., false),
            Hit::TimerAdjust(crate::focus::Phase::Focus, -1)
        );
        assert_eq!(
            hit(Page::Tools, 340., 105., false),
            Hit::TimerAdjust(crate::focus::Phase::Break, 1)
        );
        for (i, page) in BASE_PAGES.into_iter().enumerate() {
            assert_eq!(
                hit(
                    Page::Media,
                    15. + (i as f32 + 0.5) * nav_width(false),
                    156.,
                    false
                ),
                Hit::Page(page)
            );
        }
        assert_eq!(hit(Page::Media, 190., 156., false), Hit::Page(Page::System));
        assert_eq!(hit(Page::Media, 325., 156., false), Hit::Page(Page::Today));
        assert_eq!(hit(Page::Today, 90., 50., false), Hit::TodoToggle(0));
        assert_eq!(hit(Page::Today, 159., 85., false), Hit::TodoEdit(1));
        assert_eq!(hit(Page::Today, 342., 50., false), Hit::TodoTrash(0));
        assert_eq!(hit(Page::Media, 330., 120., false), Hit::Page(Page::Audio));
        assert_eq!(hit(Page::Audio, 45., 20., false), Hit::Page(Page::Media));
    }
}
