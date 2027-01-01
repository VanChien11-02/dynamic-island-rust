use crate::layout;
use fontdue::{Font, FontSettings};
use std::{io, path::PathBuf};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point,
    SpreadMode, Transform,
};

pub struct Renderer {
    font: Font,
    native_text: crate::typography::TextCache,
}
fn color(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let (right, bottom) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(right - r, y);
    p.quad_to(right, y, right, y + r);
    p.line_to(right, bottom - r);
    p.quad_to(right, bottom, right - r, bottom);
    p.line_to(x + r, bottom);
    p.quad_to(x, bottom, x, bottom - r);
    p.line_to(x, y + r);
    p.quad_to(x, y, x + r, y);
    p.close();
    p.finish()
}
fn fill(p: &mut Pixmap, path: Option<Path>, c: Color) {
    if let Some(path) = path {
        let mut paint = Paint::default();
        paint.set_color(c);
        paint.anti_alias = true;
        p.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}
fn round(p: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    fill(p, rounded(x, y, w, h, r), c)
}
fn circle(p: &mut Pixmap, x: f32, y: f32, r: f32, c: Color) {
    fill(p, PathBuilder::from_circle(x, y, r), c)
}

fn gradient(
    p: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    top: Color,
    bottom: Color,
) {
    if let (Some(path), Some(shader)) = (
        rounded(x, y, w, h, radius),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w * 0.32, y + h),
            vec![GradientStop::new(0., top), GradientStop::new(1., bottom)],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        p.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}
// One rounded diagonal gradient for both island sizes. Keep the bright end
// below text contrast thresholds; the bottom right is nearly black.
fn album_backdrop(p: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, radius: f32, accent: [u8; 3]) {
    let shade = |strength: f32| {
        let channel = |v: u8| (5. + v as f32 * strength).round() as u8;
        color(
            channel(accent[0]),
            channel(accent[1]),
            channel(accent[2]),
            255,
        )
    };
    if let (Some(path), Some(shader)) = (
        rounded(x, y, w, h, radius),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w, y + h),
            vec![
                GradientStop::new(0., shade(0.60)),
                GradientStop::new(0.40, shade(0.32)),
                GradientStop::new(0.78, shade(0.075)),
                GradientStop::new(1., color(5, 5, 7, 255)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        p.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn stroke_arc(
    p: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    start: f32,
    sweep: f32,
    width: f32,
    ink: Color,
) {
    if sweep <= 0.0001 {
        return;
    }
    let steps = (sweep * 12.).ceil().max(2.) as usize;
    let mut path = PathBuilder::new();
    for i in 0..=steps {
        let theta = start + sweep * i as f32 / steps as f32;
        let (x, y) = (cx + radius * theta.cos(), cy + radius * theta.sin());
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.set_color(ink);
        paint.anti_alias = true;
        p.stroke_path(
            &path,
            &paint,
            &tiny_skia::Stroke {
                width,
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

fn draw_art(
    p: &mut Pixmap,
    art: Option<&crate::media::Art>,
    x: f32,
    y: f32,
    size: f32,
    opacity: f32,
    accent: [u8; 3],
) {
    let alpha = (opacity * 255.) as u8;
    let radius = size * 0.22;
    gradient(
        p,
        x,
        y,
        size,
        size,
        radius,
        color(accent[0], accent[1], accent[2], alpha),
        color(22, 28, 41, alpha),
    );
    if let Some(art) = art {
        if let Some(img) = tiny_skia::PixmapRef::from_bytes(&art.rgba, art.width, art.height) {
            if let (Some(path), Some(mut mask)) = (
                rounded(x, y, size, size, radius),
                Mask::new(p.width(), p.height()),
            ) {
                mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
                let factor = size / art.width.min(art.height) as f32;
                let tx = x + (size - img.width() as f32 * factor) / 2.;
                let ty = y + (size - img.height() as f32 * factor) / 2.;
                let paint = tiny_skia::PixmapPaint {
                    opacity,
                    quality: if size >= 64. {
                        tiny_skia::FilterQuality::Bicubic
                    } else {
                        tiny_skia::FilterQuality::Bilinear
                    },
                    ..Default::default()
                };
                p.draw_pixmap(
                    0,
                    0,
                    img,
                    &paint,
                    Transform::from_row(factor, 0., 0., factor, tx, ty),
                    Some(&mask),
                );
                return;
            }
        }
    }
    circle(
        p,
        x + size * 0.5,
        y + size * 0.5,
        size * 0.25,
        color(239, 244, 250, alpha),
    );
    circle(
        p,
        x + size * 0.5,
        y + size * 0.5,
        size * 0.09,
        color(17, 23, 30, alpha),
    );
}
fn equalizer(p: &mut Pixmap, x: f32, y: f32, s: f32, phase: f32, ink: Color) {
    for i in 0..5 {
        let h = (5. + 9. * (0.5 + 0.5 * (phase * 4. + i as f32 * 1.9).sin())) * s;
        round(
            p,
            x + i as f32 * 4.6 * s,
            y - h / 2.,
            2.6 * s,
            h,
            1.3 * s,
            ink,
        );
    }
}
fn battery_icon(
    p: &mut Pixmap,
    x: f32,
    y: f32,
    s: f32,
    percent: Option<u8>,
    ink: Color,
    alpha: u8,
) {
    round(p, x, y, 23. * s, 12. * s, 3. * s, color(83, 92, 106, alpha));
    round(
        p,
        x + s,
        y + s,
        21. * s,
        10. * s,
        2.5 * s,
        color(12, 15, 20, alpha),
    );
    if let Some(v) = percent {
        round(
            p,
            x + 2. * s,
            y + 2. * s,
            19. * s * v as f32 / 100.,
            8. * s,
            1.8 * s,
            ink,
        );
    }
    round(p, x + 24. * s, y + 3.5 * s, 2. * s, 5. * s, 1. * s, ink);
}
fn clock_text() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
    }
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
pub fn preview_art() -> crate::media::Art {
    let mut p = Pixmap::new(256, 256).unwrap();
    gradient(
        &mut p,
        0.,
        0.,
        256.,
        256.,
        0.,
        color(80, 156, 234, 255),
        color(43, 22, 74, 255),
    );
    circle(&mut p, 168., 80., 64., color(255, 198, 147, 255));
    for (x, y, r) in [(56., 232., 136.), (200., 292., 172.), (248., 312., 140.)] {
        circle(&mut p, x, y, r, color(22, 35, 64, 255));
    }
    crate::media::Art {
        width: 256,
        height: 256,
        rgba: p.take().into(),
    }
}
impl Renderer {
    pub fn new() -> io::Result<Self> {
        let root =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
                .join("Fonts");
        let data = std::fs::read(root.join("segoeui.ttf"))
            .or_else(|_| std::fs::read(root.join("arial.ttf")))?;
        let font = Font::from_bytes(data, FontSettings::default()).map_err(io::Error::other)?;
        Ok(Self {
            font,
            native_text: crate::typography::TextCache::default(),
        })
    }
    pub fn title_overflows(&self, title: &str, scale: f32) -> bool {
        let title = if title.is_empty() {
            "Now playing"
        } else {
            title
        };
        self.native_text.width(title, scale * 17.) > scale * 207.
    }
    // fontdue gives an alpha mask. Blend it into tiny-skia's premultiplied RGBA surface.
    fn text(
        &self,
        p: &mut Pixmap,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        rgb: [u8; 3],
        opacity: f32,
    ) {
        if text
            .chars()
            .any(|c| self.font.lookup_glyph_index(c) == 0 && !c.is_control())
        {
            let max = (p.width() as f32 - x).max(0.);
            self.native_text
                .draw(p, text, x, baseline, size, max, rgb, opacity, None, 1.);
            return;
        }
        let width = p.width() as i32;
        let height = p.height() as i32;
        let mut pen = x;
        for ch in text.chars() {
            let (m, mask) = self.font.rasterize(ch, size);
            let ox = pen.round() as i32 + m.xmin;
            let oy = baseline.round() as i32 - m.ymin - m.height as i32;
            for gy in 0..m.height {
                for gx in 0..m.width {
                    let (px, py) = (ox + gx as i32, oy + gy as i32);
                    if px < 0 || py < 0 || px >= width || py >= height {
                        continue;
                    }
                    let a =
                        (mask[gy * m.width + gx] as f32 * opacity.clamp(0.0, 1.0)).round() as u16;
                    if a == 0 {
                        continue;
                    }
                    let idx = ((py * width + px) * 4) as usize;
                    let pixels = p.data_mut();
                    let inv = 255 - a;
                    for c in 0..3 {
                        pixels[idx + c] =
                            ((rgb[c] as u16 * a + pixels[idx + c] as u16 * inv + 127) / 255) as u8;
                    }
                    pixels[idx + 3] = (a + (pixels[idx + 3] as u16 * inv + 127) / 255) as u8;
                }
            }
            pen += m.advance_width;
        }
    }
    fn text_fit(
        &self,
        p: &mut Pixmap,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        max: f32,
        rgb: [u8; 3],
        opacity: f32,
    ) {
        if text
            .chars()
            .any(|c| self.font.lookup_glyph_index(c) == 0 && !c.is_control())
        {
            self.native_text
                .draw(p, text, x, baseline, size, max, rgb, opacity, None, 1.);
            return;
        }
        let dots = "...";
        let dotw = dots
            .chars()
            .map(|c| self.font.metrics(c, size).advance_width)
            .sum::<f32>();
        let full = text
            .chars()
            .map(|c| self.font.metrics(c, size).advance_width)
            .sum::<f32>();
        if full <= max {
            self.text(p, text, x, baseline, size, rgb, opacity);
            return;
        }
        let mut output = String::new();
        let mut w = 0.0;
        for ch in text.chars() {
            let cw = self.font.metrics(ch, size).advance_width;
            if w + cw + dotw > max {
                break;
            }
            output.push(ch);
            w += cw;
        }
        output.push_str(dots);
        self.text(p, &output, x, baseline, size, rgb, opacity);
    }
    pub fn draw(&self, progress: f32, scale: f32, ui: &View) -> io::Result<Pixmap> {
        self.draw_inner(progress, scale, ui, false)
    }
    pub fn capture_panel(&self, scale: f32, ui: &View) -> io::Result<Pixmap> {
        self.draw_inner(1., scale, ui, true)
    }
    fn draw_inner(
        &self,
        progress: f32,
        scale: f32,
        ui: &View,
        panel_only: bool,
    ) -> io::Result<Pixmap> {
        use crate::{layout::Page, media::Control, power::Alert};
        let b = layout::bounds(progress, scale);
        let mut p = Pixmap::new(b.width, b.height)
            .ok_or_else(|| io::Error::other("Cannot allocate render buffer"))?;
        let (w, h) = (b.width as f32, b.height as f32);
        let s = scale;
        let a = |v: f32| v * s;
        let accent = ui.accent;
        let battery = ui.battery;
        let media = ui.media;
        let ac = |alpha| color(accent[0], accent[1], accent[2], alpha);
        let tint =
            |base: u8, k: f32, channel: u8| (base as f32 + channel as f32 * k).min(255.) as u8;
        let heat = 0.10 + 0.13 * (1. - ui.fx);
        gradient(
            &mut p,
            0.,
            0.,
            w,
            h,
            b.radius,
            color(
                tint(45, 0.22, accent[0]),
                tint(48, 0.22, accent[1]),
                tint(52, 0.22, accent[2]),
                255,
            ),
            color(38, 42, 51, 255),
        );
        if ui.album_background {
            album_backdrop(&mut p, s, s, w - 2. * s, h - 2. * s, b.radius - s, accent);
        } else {
            gradient(
                &mut p,
                s,
                s,
                w - 2. * s,
                h - 2. * s,
                b.radius - s,
                color(
                    tint(12, heat, accent[0]),
                    tint(13, heat, accent[1]),
                    tint(17, heat, accent[2]),
                    255,
                ),
                color(8, 10, 14, 255),
            );
        }
        let battery_text = battery
            .percent
            .map(|v| format!("{v}%"))
            .unwrap_or_else(|| "--%".into());
        let battery_color = if battery.plugged == Some(true) {
            accent
        } else if battery.percent.is_some_and(|v| v <= 20) {
            [248, 124, 117]
        } else {
            [196, 205, 220]
        };
        let compact = (1.0 - progress * 2.1).clamp(0.0, 1.0);
        if compact > 0.0 {
            let alpha = (compact * 255.0) as u8;
            let now = std::time::Instant::now();
            if ui.timer.running() {
                circle(&mut p, a(20.), a(18.), a(11.), color(38, 54, 52, alpha));
                circle(&mut p, a(20.), a(18.), a(8.), color(11, 16, 19, alpha));
                round(&mut p, a(19.), a(11.), a(2.), a(7.), a(1.), ac(alpha));
                round(&mut p, a(19.), a(17.), a(6.), a(2.), a(1.), ac(alpha));
                self.text(
                    &mut p,
                    &ui.timer.label(now),
                    a(36.),
                    a(23.),
                    a(15.),
                    [245, 247, 252],
                    compact,
                );
                self.text(
                    &mut p,
                    ui.timer.phase_label(),
                    a(98.),
                    a(20.),
                    a(10.),
                    accent,
                    compact,
                );
                round(
                    &mut p,
                    a(98.),
                    a(24.),
                    a(72.),
                    a(3.),
                    a(1.5),
                    color(48, 56, 68, alpha),
                );
                round(
                    &mut p,
                    a(98.),
                    a(24.),
                    a(72.) * ui.timer.progress(now),
                    a(3.),
                    a(1.5),
                    ac(alpha),
                );
            } else if media.active && media.playing {
                draw_art(
                    &mut p,
                    media.art.as_ref(),
                    a(8.),
                    a(6.),
                    a(24.),
                    compact,
                    accent,
                );
                let title = if media.title.is_empty() {
                    "Now playing"
                } else {
                    &media.title
                };
                self.native_text.draw(
                    &mut p,
                    title,
                    a(39.),
                    a(20.),
                    a(12.),
                    a(108.),
                    [244, 246, 251],
                    compact,
                    None,
                    s,
                );
                if let Some(v) = media.progress() {
                    round(
                        &mut p,
                        a(39.),
                        a(25.),
                        a(105.),
                        a(2.2),
                        a(1.1),
                        color(47, 55, 67, alpha),
                    );
                    round(
                        &mut p,
                        a(39.),
                        a(25.),
                        a(105.) * v,
                        a(2.2),
                        a(1.1),
                        ac(alpha),
                    );
                }
                equalizer(
                    &mut p,
                    a(154.),
                    a(18.),
                    s,
                    media.observed.elapsed().as_secs_f32() + media.position as f32,
                    ac(alpha),
                );
            } else {
                let pending = ui.todo.pending(&crate::todo::now().date);
                if pending > 0 {
                    circle(&mut p, a(17.), a(18.), a(9.), ac(alpha));
                    let label = if pending > 9 {
                        "9+".into()
                    } else {
                        pending.to_string()
                    };
                    self.text(
                        &mut p,
                        &label,
                        a(if pending > 9 { 11. } else { 14. }),
                        a(21.5),
                        a(9.),
                        [10, 20, 22],
                        compact,
                    );
                } else {
                    circle(&mut p, a(17.), a(18.), a(4.), ac(alpha));
                }
                self.text(
                    &mut p,
                    &clock_text(),
                    a(30.),
                    a(23.),
                    a(14.),
                    [241, 245, 250],
                    compact,
                );
                round(
                    &mut p,
                    a(92.),
                    a(10.),
                    a(1.),
                    a(16.),
                    a(0.5),
                    color(66, 73, 86, alpha),
                );
                battery_icon(
                    &mut p,
                    a(105.),
                    a(12.),
                    s,
                    battery.percent,
                    color(battery_color[0], battery_color[1], battery_color[2], alpha),
                    alpha,
                );
                self.text(
                    &mut p,
                    &battery_text,
                    a(138.),
                    a(23.),
                    a(12.),
                    battery_color,
                    compact,
                );
            }
        }
        let reveal = ((progress - 0.42) / 0.58).clamp(0.0, 1.0) * (0.72 + 0.28 * ui.fx);
        if reveal <= 0.0 {
            return Ok(p);
        }
        let alpha = (255.0 * reveal) as u8;
        if ui.alert == Some(Alert::Todo) {
            round(
                &mut p,
                a(17.),
                a(18.),
                a(48.),
                a(48.),
                a(14.),
                color(28, 54, 51, alpha),
            );
            round(&mut p, a(28.), a(29.), a(26.), a(26.), a(5.), ac(alpha));
            self.text(&mut p, "!", a(38.), a(48.), a(19.), [10, 19, 20], reveal);
            self.text_fit(
                &mut p,
                &ui.todo_notice.0,
                a(79.),
                a(43.),
                a(19.),
                w - a(96.),
                [244, 247, 252],
                reveal,
            );
            round(
                &mut p,
                a(17.),
                a(83.),
                w - a(34.),
                a(53.),
                a(14.),
                color(27, 33, 44, alpha),
            );
            self.text_fit(
                &mut p,
                &ui.todo_notice.1,
                a(30.),
                a(113.),
                a(14.),
                w - a(60.),
                [238, 242, 250],
                reveal,
            );
            self.text(
                &mut p,
                "Open Today to see your plan",
                a(22.),
                a(155.),
                a(11.),
                accent,
                reveal,
            );
            return Ok(p);
        }
        if let Some(alert) = ui.alert {
            let (title, subtitle) = match alert {
                Alert::Plugged => (
                    "Power connected",
                    if battery.charging {
                        "Charging your laptop"
                    } else {
                        "Connected to power"
                    },
                ),
                Alert::Unplugged => ("On battery", "AC power disconnected"),
                Alert::Low => ("Low battery", "Plug in to continue working"),
                Alert::Volume => (
                    if ui.volume.mute { "Muted" } else { "Volume" },
                    "System audio",
                ),
                Alert::UsbIn => ("USB connected", "Windows detected a USB device"),
                Alert::UsbOut => ("USB disconnected", "Device removed"),
                Alert::BluetoothIn => (
                    "Bluetooth connected",
                    if ui.bluetooth_name.is_empty() {
                        "Wireless device connected"
                    } else {
                        ui.bluetooth_name
                    },
                ),
                Alert::BluetoothOut => (
                    "Bluetooth disconnected",
                    if ui.bluetooth_name.is_empty() {
                        "Wireless device disconnected"
                    } else {
                        ui.bluetooth_name
                    },
                ),
                Alert::AudioChanged => ("Audio output changed", "Default playback device updated"),
                Alert::Todo => ("Today", "Task reminder"),
            };
            round(
                &mut p,
                a(17.),
                a(17.),
                a(52.),
                a(52.),
                a(15.),
                color(24, 37, 36, alpha),
            );
            match alert {
                Alert::Volume | Alert::AudioChanged => {
                    speaker_icon(&mut p, a(43.), a(43.), s * 1.6, ui.volume.mute, ac(alpha))
                }
                Alert::BluetoothIn | Alert::BluetoothOut => {
                    round(
                        &mut p,
                        a(17.),
                        a(17.),
                        a(52.),
                        a(52.),
                        a(15.),
                        color(20, 42, 78, alpha),
                    );
                    let mut path = PathBuilder::new();
                    path.move_to(0., -13.);
                    path.line_to(9., -5.);
                    path.line_to(-9., 9.);
                    path.move_to(-9., -9.);
                    path.line_to(9., 5.);
                    path.line_to(0., 13.);
                    path.line_to(0., -13.);
                    if let Some(path) = path.finish() {
                        let mut paint = Paint::default();
                        paint.set_color(color(100, 169, 255, alpha));
                        paint.anti_alias = true;
                        p.stroke_path(
                            &path,
                            &paint,
                            &tiny_skia::Stroke {
                                width: 2.6,
                                line_cap: tiny_skia::LineCap::Round,
                                line_join: tiny_skia::LineJoin::Round,
                                ..Default::default()
                            },
                            Transform::from_row(s, 0., 0., s, a(43.), a(43.)),
                            None,
                        );
                    }
                }
                Alert::UsbIn | Alert::UsbOut => {
                    round(&mut p, a(31.), a(33.), a(24.), a(24.), a(6.), ac(alpha));
                    round(
                        &mut p,
                        a(36.),
                        a(24.),
                        a(14.),
                        a(12.),
                        a(2.),
                        color(205, 219, 235, alpha),
                    );
                    for xx in [39., 46.] {
                        round(
                            &mut p,
                            a(xx),
                            a(27.),
                            a(2.),
                            a(5.),
                            a(0.5),
                            color(20, 28, 38, alpha),
                        );
                    }
                }
                _ => battery_icon(
                    &mut p,
                    a(27.),
                    a(34.),
                    s * 1.2,
                    battery.percent,
                    ac(alpha),
                    alpha,
                ),
            }
            self.text_fit(
                &mut p,
                title,
                a(82.),
                a(35.),
                a(18.),
                w - a(100.),
                [245, 247, 251],
                reveal,
            );
            self.text_fit(
                &mut p,
                subtitle,
                a(82.),
                a(57.),
                a(12.),
                w - a(100.),
                [161, 170, 190],
                reveal,
            );
            let percent = match alert {
                Alert::Volume | Alert::AudioChanged => ui
                    .volume
                    .available
                    .then_some(if ui.volume.mute { 0 } else { ui.volume.percent }),
                Alert::Plugged | Alert::Unplugged | Alert::Low => battery.percent,
                _ => None,
            };
            if h > a(120.)
                && matches!(
                    alert,
                    Alert::UsbIn | Alert::UsbOut | Alert::BluetoothIn | Alert::BluetoothOut
                )
            {
                let label = if matches!(alert, Alert::UsbIn | Alert::BluetoothIn) {
                    "CONNECTED"
                } else {
                    "DISCONNECTED"
                };
                round(
                    &mut p,
                    a(20.),
                    a(93.),
                    w - a(40.),
                    a(38.),
                    a(14.),
                    color(26, 32, 43, alpha),
                );
                let status = match alert {
                    Alert::BluetoothIn => color(100, 169, 255, alpha),
                    Alert::BluetoothOut => color(146, 155, 169, alpha),
                    _ => ac(alpha),
                };
                circle(&mut p, a(36.), a(112.), a(4.), status);
                self.text(
                    &mut p,
                    label,
                    a(50.),
                    a(116.),
                    a(13.),
                    [220, 230, 245],
                    reveal,
                );
            } else if h > a(120.) {
                let pct_text = percent.map(|p| format!("{p}%")).unwrap_or("--%".into());
                self.text(
                    &mut p,
                    &pct_text,
                    a(20.),
                    a(119.),
                    a(29.),
                    battery_color,
                    reveal,
                );
                round(
                    &mut p,
                    a(112.),
                    a(104.),
                    w - a(132.),
                    a(10.),
                    a(5.),
                    color(30, 34, 42, alpha),
                );
                if let Some(v) = percent {
                    round(
                        &mut p,
                        a(112.),
                        a(104.),
                        (w - a(132.)) * v as f32 / 100.,
                        a(10.),
                        a(5.),
                        ac(alpha),
                    );
                }
            }
            return Ok(p);
        }
        // Only allocate a separate content surface while switching tabs.
        // The rounded backdrop, tab bar and pin dot stay fixed.
        let slide = ui.slide.as_ref().filter(|_| progress >= 0.98);
        if panel_only {
            p.fill(Color::TRANSPARENT);
        }
        let backdrop = if slide.is_some() {
            Some(std::mem::replace(
                &mut p,
                Pixmap::new(b.width, b.height)
                    .ok_or_else(|| io::Error::other("Cannot allocate tab frame"))?,
            ))
        } else {
            None
        };
        // The page navigation and hit regions share logical coordinates with layout::hit.
        match ui.page {
            Page::Media => {
                draw_art(
                    &mut p,
                    media.art.as_ref(),
                    a(15.),
                    a(8.),
                    a(64.),
                    reveal,
                    accent,
                );
                let title = if media.active {
                    if media.title.is_empty() {
                        "Media session"
                    } else {
                        &media.title
                    }
                } else {
                    "No active media"
                };
                let sub = if media.active {
                    if media.artist.is_empty() {
                        if media.playing {
                            "Playing"
                        } else {
                            "Paused"
                        }
                    } else {
                        &media.artist
                    }
                } else if media.available {
                    "Play music or video"
                } else {
                    "Media access unavailable"
                };
                self.native_text.draw(
                    &mut p,
                    title,
                    a(91.),
                    a(33.),
                    a(17.),
                    (w - a(167.)).max(0.),
                    [246, 247, 251],
                    reveal,
                    media.active.then_some(ui.title_age),
                    s,
                );
                self.native_text.draw(
                    &mut p,
                    sub,
                    a(91.),
                    a(54.),
                    a(12.5),
                    (w - a(167.)).max(0.),
                    [146, 156, 178],
                    reveal,
                    None,
                    s,
                );
                self.text(
                    &mut p,
                    &battery_text,
                    w - a(50.),
                    a(33.),
                    a(11.5),
                    battery_color,
                    reveal,
                );
                if battery.plugged == Some(true) {
                    self.text(
                        &mut p,
                        if battery.charging {
                            "Charging"
                        } else {
                            "Plugged"
                        },
                        w - a(61.),
                        a(49.),
                        a(9.0),
                        battery_color,
                        reveal,
                    );
                }
                if h > a(100.) {
                    let barx = a(17.);
                    let barw = w - a(34.);
                    round(
                        &mut p,
                        barx,
                        a(77.),
                        barw,
                        a(4.),
                        a(2.),
                        color(37, 41, 51, alpha),
                    );
                    if let Some(v) = ui.seek_preview.or_else(|| media.progress()) {
                        round(&mut p, barx, a(77.), barw * v, a(4.), a(2.), ac(alpha));
                        if media.can_seek {
                            circle(
                                &mut p,
                                barx + barw * v,
                                a(79.),
                                a(3.5),
                                color(245, 247, 251, alpha),
                            );
                        }
                        let time = |secs: f64| {
                            let n = secs.max(0.) as u64;
                            format!("{}:{:02}", n / 60, n % 60)
                        };
                        self.text(
                            &mut p,
                            &time(media.duration * v as f64),
                            barx,
                            a(94.),
                            a(10.),
                            [147, 157, 179],
                            reveal,
                        );
                        let total = time(media.duration);
                        self.text(
                            &mut p,
                            &total,
                            w - a(47.),
                            a(94.),
                            a(10.),
                            [147, 157, 179],
                            reveal,
                        );
                    }
                }
                if h > a(137.) {
                    let play = media.permits(Control::Toggle);
                    for (c, cx) in [
                        (Control::Prev, 106.),
                        (Control::Toggle, 187.),
                        (Control::Next, 268.),
                    ] {
                        let enabled = media.permits(c);
                        let hot = enabled && ui.hover == crate::layout::Hit::Media(c);
                        if hot {
                            circle(
                                &mut p,
                                a(cx),
                                a(120.),
                                a(if c == Control::Toggle { 24. } else { 20. }),
                                ac((alpha as f32 * 0.36) as u8),
                            );
                        }
                        if c == Control::Toggle {
                            circle(
                                &mut p,
                                a(cx),
                                a(120.),
                                a(21.),
                                if enabled {
                                    ac(alpha)
                                } else {
                                    color(32, 37, 45, alpha)
                                },
                            );
                        } else {
                            circle(
                                &mut p,
                                a(cx),
                                a(120.),
                                a(17.),
                                if hot {
                                    color(54, 64, 79, alpha)
                                } else {
                                    color(21, 25, 33, alpha)
                                },
                            );
                        }
                        let ink = if !enabled {
                            color(91, 101, 119, alpha)
                        } else if c == Control::Toggle && play {
                            color(8, 14, 17, alpha)
                        } else {
                            color(238, 241, 250, alpha)
                        };
                        transport_icon(&mut p, a(cx), a(120.), s, c, media.playing, ink);
                    }
                    round(
                        &mut p,
                        a(304.),
                        a(101.),
                        a(55.),
                        a(40.),
                        a(12.),
                        if ui.hover == crate::layout::Hit::Page(Page::Audio) {
                            color(55, 68, 82, alpha)
                        } else {
                            color(27, 34, 45, alpha)
                        },
                    );
                    speaker_icon(
                        &mut p,
                        a(331.5),
                        a(112.),
                        s * 0.7,
                        ui.volume.mute,
                        ac(alpha),
                    );
                    let vol = if ui.volume.available {
                        format!("{}%", ui.volume.percent)
                    } else {
                        "--%".into()
                    };
                    let vw = vol
                        .chars()
                        .map(|c| self.font.metrics(c, a(10.)).advance_width)
                        .sum::<f32>();
                    self.text(
                        &mut p,
                        &vol,
                        a(331.5) - vw / 2.,
                        a(135.),
                        a(10.),
                        [207, 219, 238],
                        reveal,
                    );
                }
            }
            Page::Audio => {
                round(
                    &mut p,
                    a(15.),
                    a(8.),
                    a(57.),
                    a(25.),
                    a(10.),
                    if ui.hover == crate::layout::Hit::Page(Page::Media) {
                        color(60, 73, 90, alpha)
                    } else {
                        color(32, 39, 50, alpha)
                    },
                );
                self.text(&mut p, "< Media", a(21.), a(24.), a(11.), accent, reveal);
                self.text(
                    &mut p,
                    "System volume",
                    a(87.),
                    a(26.),
                    a(17.),
                    [243, 247, 252],
                    reveal,
                );
                if h > a(135.) {
                    round(
                        &mut p,
                        a(15.),
                        a(40.),
                        a(344.),
                        a(96.),
                        a(18.),
                        color(23, 29, 40, alpha),
                    );
                    circle(
                        &mut p,
                        a(47.),
                        a(82.),
                        a(24.),
                        if ui.hover == crate::layout::Hit::Mute {
                            color(56, 71, 84, alpha)
                        } else {
                            color(34, 45, 55, alpha)
                        },
                    );
                    speaker_icon(&mut p, a(47.), a(82.), s * 1.3, ui.volume.mute, ac(alpha));
                    let label = if !ui.volume.available {
                        "--%".into()
                    } else if ui.volume.mute {
                        "Muted".into()
                    } else {
                        format!("{}%", ui.volume.percent)
                    };
                    self.text(
                        &mut p,
                        &label,
                        a(89.),
                        a(65.),
                        a(18.),
                        [243, 247, 252],
                        reveal,
                    );
                    let frac = if ui.volume.mute || !ui.volume.available {
                        0.
                    } else {
                        ui.volume.percent as f32 / 100.
                    };
                    round(
                        &mut p,
                        a(89.),
                        a(80.),
                        a(244.),
                        a(8.),
                        a(4.),
                        color(49, 58, 72, alpha),
                    );
                    round(
                        &mut p,
                        a(89.),
                        a(80.),
                        a(244.) * frac,
                        a(8.),
                        a(4.),
                        ac(alpha),
                    );
                    if ui.volume.available {
                        circle(
                            &mut p,
                            a(89. + 244. * frac),
                            a(84.),
                            a(6.),
                            color(246, 249, 255, alpha),
                        );
                    }
                    self.text(
                        &mut p,
                        if ui.volume.available {
                            "Default Windows audio output"
                        } else {
                            "Audio output unavailable"
                        },
                        a(89.),
                        a(114.),
                        a(11.),
                        [153, 166, 189],
                        reveal,
                    );
                }
            }
            Page::Tools => {
                self.text(
                    &mut p,
                    "Pomodoro",
                    a(17.),
                    a(27.),
                    a(17.),
                    [244, 247, 252],
                    reveal,
                );
                let help = if ui.timer.running() {
                    "Pause to edit durations"
                } else {
                    "Ctrl + click: 5 min"
                };
                self.text(
                    &mut p,
                    help,
                    a(203.),
                    a(26.),
                    a(10.),
                    [194, 205, 220],
                    reveal,
                );
                if h > a(136.) {
                    let now = std::time::Instant::now();
                    let phase_color = match ui.timer.phase {
                        crate::focus::Phase::Focus => [104, 228, 193],
                        crate::focus::Phase::Break => [255, 192, 112],
                    };
                    let phase_ink = color(phase_color[0], phase_color[1], phase_color[2], alpha);
                    // A timer dial with a remaining-time ring, minute marks and exact time.
                    let (cx, cy, r) = (a(66.), a(86.), a(46.));
                    circle(&mut p, cx, cy, r + a(2.), color(10, 14, 18, alpha));
                    circle(&mut p, cx, cy, r - a(4.), color(19, 25, 30, alpha));
                    let start = -std::f32::consts::FRAC_PI_2;
                    let full = std::f32::consts::TAU;
                    stroke_arc(
                        &mut p,
                        cx,
                        cy,
                        r - a(2.),
                        start,
                        full,
                        a(4.),
                        color(52, 64, 69, alpha),
                    );
                    let remaining = 1. - ui.timer.progress(now);
                    stroke_arc(
                        &mut p,
                        cx,
                        cy,
                        r - a(2.),
                        start,
                        full * remaining,
                        a(4.),
                        phase_ink,
                    );
                    for i in 0..12 {
                        let theta = start + full * i as f32 / 12.;
                        let radius = r - a(10.);
                        circle(
                            &mut p,
                            cx + radius * theta.cos(),
                            cy + radius * theta.sin(),
                            a(if i % 3 == 0 { 1.4 } else { 0.8 }),
                            color(116, 133, 141, alpha),
                        );
                    }
                    let label = if ui.focus_save_error {
                        "SAVE FAILED"
                    } else if ui.focus_done {
                        "COMPLETE"
                    } else {
                        ui.timer.phase_label()
                    };
                    let state = if ui.timer.running() {
                        "RUNNING"
                    } else if ui.focus_done {
                        "NEXT UP"
                    } else if ui.timer.progress(now) > 0. {
                        "PAUSED"
                    } else {
                        "READY"
                    };
                    let center_text =
                        |p: &mut Pixmap, txt: &str, y: f32, size: f32, ink: [u8; 3]| {
                            let width = txt
                                .chars()
                                .map(|c| self.font.metrics(c, a(size)).advance_width)
                                .sum::<f32>();
                            self.text(p, txt, cx - width / 2., a(y), a(size), ink, reveal);
                        };
                    center_text(&mut p, label, 68., 9., phase_color);
                    center_text(&mut p, &ui.timer.label(now), 92., 23., [246, 248, 252]);
                    center_text(&mut p, state, 106., 8., [158, 174, 181]);

                    // Separate large play/pause and reset targets beside the dial.
                    let bx = layout::TIMER_BUTTON_X;
                    let toggle_y = layout::TIMER_TOGGLE_Y;
                    let reset_y = layout::TIMER_RESET_Y;
                    if ui.hover == layout::Hit::TimerToggle {
                        circle(
                            &mut p,
                            a(bx),
                            a(toggle_y),
                            a(19.),
                            color(
                                phase_color[0],
                                phase_color[1],
                                phase_color[2],
                                (alpha as f32 * 0.28) as u8,
                            ),
                        );
                    }
                    circle(&mut p, a(bx), a(toggle_y), a(16.), phase_ink);
                    transport_icon(
                        &mut p,
                        a(bx),
                        a(toggle_y),
                        s * 0.95,
                        Control::Toggle,
                        ui.timer.running(),
                        color(10, 20, 22, alpha),
                    );
                    circle(
                        &mut p,
                        a(bx),
                        a(reset_y),
                        a(15.),
                        if ui.hover == layout::Hit::TimerReset {
                            color(72, 84, 99, alpha)
                        } else {
                            color(35, 43, 53, alpha)
                        },
                    );
                    stroke_arc(
                        &mut p,
                        a(bx),
                        a(reset_y),
                        a(6.),
                        -0.7,
                        5.2,
                        a(1.7),
                        color(235, 240, 250, alpha),
                    );
                    triangle(
                        &mut p,
                        [
                            (a(bx + 5.), a(reset_y - 7.)),
                            (a(bx + 8.), a(reset_y - 1.)),
                            (a(bx + 1.), a(reset_y - 2.)),
                        ],
                        color(235, 240, 250, alpha),
                    );

                    round(
                        &mut p,
                        a(186.),
                        a(35.),
                        a(173.),
                        a(102.),
                        a(16.),
                        color(18, 24, 32, alpha),
                    );
                    self.text(
                        &mut p,
                        "SESSION LENGTH",
                        a(199.),
                        a(51.),
                        a(10.),
                        [156, 171, 192],
                        reveal,
                    );
                    for (phase, cy, label) in [
                        (crate::focus::Phase::Focus, 72., "Focus"),
                        (crate::focus::Phase::Break, 105., "Break"),
                    ] {
                        self.text(
                            &mut p,
                            label,
                            a(199.),
                            a(cy + 4.),
                            a(12.),
                            [239, 244, 252],
                            reveal,
                        );
                        let enabled = !ui.timer.running();
                        for (delta, cx) in [(-1, 276.), (1, 340.)] {
                            let hot = enabled
                                && ui.hover == crate::layout::Hit::TimerAdjust(phase, delta);
                            circle(
                                &mut p,
                                a(cx),
                                a(cy),
                                a(10.),
                                if hot {
                                    color(65, 78, 95, alpha)
                                } else {
                                    color(36, 43, 55, alpha)
                                },
                            );
                            let ink = if enabled {
                                color(235, 241, 252, alpha)
                            } else {
                                color(96, 109, 127, alpha)
                            };
                            round(&mut p, a(cx - 4.), a(cy - 0.8), a(8.), a(1.6), a(0.8), ink);
                            if delta > 0 {
                                round(&mut p, a(cx - 0.8), a(cy - 4.), a(1.6), a(8.), a(0.8), ink);
                            }
                        }
                        let txt = format!("{}m", ui.timer.minutes(phase));
                        let txt_w = txt
                            .chars()
                            .map(|c| self.font.metrics(c, a(11.)).advance_width)
                            .sum::<f32>();
                        self.text(
                            &mut p,
                            &txt,
                            a(308.) - txt_w / 2.,
                            a(cy + 4.),
                            a(11.),
                            if enabled {
                                [224, 234, 249]
                            } else {
                                [137, 150, 168]
                            },
                            reveal,
                        );
                    }
                    self.text(
                        &mut p,
                        if ui.timer.running() {
                            "Settings locked while running"
                        } else {
                            "Adjust focus and break"
                        },
                        a(199.),
                        a(128.),
                        a(9.),
                        [139, 153, 174],
                        reveal,
                    );
                }
            }

            Page::System => {
                self.text(
                    &mut p,
                    "System monitor",
                    a(17.),
                    a(27.),
                    a(15.),
                    [245, 247, 252],
                    reveal,
                );
                self.text(
                    &mut p,
                    &battery_text,
                    w - a(50.),
                    a(27.),
                    a(11.5),
                    battery_color,
                    reveal,
                );
                if h > a(80.) {
                    for x in [15., 190.] {
                        round(
                            &mut p,
                            a(x),
                            a(36.),
                            a(169.),
                            a(45.),
                            a(12.),
                            color(22, 25, 34, alpha),
                        );
                    }
                    self.text(
                        &mut p,
                        "CPU",
                        a(25.),
                        a(51.),
                        a(10.),
                        [153, 164, 185],
                        reveal,
                    );
                    self.text(
                        &mut p,
                        &ui.stats.cpu.map(|n| format!("{n}%")).unwrap_or("--".into()),
                        a(25.),
                        a(71.),
                        a(18.),
                        accent,
                        reveal,
                    );
                    if ui.stats.history.len() >= 2 {
                        let mut line = PathBuilder::new();
                        let count = ui.stats.history.len();
                        for (i, val) in ui.stats.history.iter().enumerate() {
                            let x = a(97. + 73. * i as f32 / (count - 1) as f32);
                            let y = a(70. - 25. * (*val as f32 / 100.));
                            if i == 0 {
                                line.move_to(x, y)
                            } else {
                                line.line_to(x, y)
                            }
                        }
                        if let Some(path) = line.finish() {
                            let mut paint = Paint::default();
                            paint.set_color(ac(alpha));
                            let stroke = tiny_skia::Stroke {
                                width: a(1.5),
                                line_cap: tiny_skia::LineCap::Round,
                                ..Default::default()
                            };
                            p.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                        }
                    }
                    self.text(
                        &mut p,
                        "RAM",
                        a(201.),
                        a(51.),
                        a(10.),
                        [153, 164, 185],
                        reveal,
                    );
                    self.text(
                        &mut p,
                        &ui.stats.ram.map(|n| format!("{n}%")).unwrap_or("--".into()),
                        a(201.),
                        a(71.),
                        a(18.),
                        accent,
                        reveal,
                    );
                    if ui.stats.ram.is_some() {
                        self.text_fit(
                            &mut p,
                            &format!("{:.1}/{:.1} GiB", ui.stats.ram_used, ui.stats.ram_total),
                            a(268.),
                            a(70.),
                            a(10.),
                            a(81.),
                            [177, 187, 205],
                            reveal,
                        );
                    }
                }
                if h > a(132.) {
                    for (i, d) in ui.stats.disks.iter().take(2).enumerate() {
                        let x = 15. + 175. * i as f32;
                        round(
                            &mut p,
                            a(x),
                            a(88.),
                            a(169.),
                            a(44.),
                            a(12.),
                            color(22, 25, 34, alpha),
                        );
                        let label = format!("Disk {}  {}%", d.label, d.percent);
                        self.text_fit(
                            &mut p,
                            &label,
                            a(x + 10.),
                            a(102.),
                            a(10.),
                            a(149.),
                            [180, 189, 207],
                            reveal,
                        );
                        self.text_fit(
                            &mut p,
                            &format!("{:.1}/{:.0} GiB free", d.free_gib, d.total_gib),
                            a(x + 10.),
                            a(115.),
                            a(10.),
                            a(149.),
                            [153, 164, 185],
                            reveal,
                        );
                        round(
                            &mut p,
                            a(x + 10.),
                            a(122.),
                            a(149.),
                            a(3.),
                            a(1.5),
                            color(47, 50, 64, alpha),
                        );
                        round(
                            &mut p,
                            a(x + 10.),
                            a(122.),
                            a(149.) * d.percent as f32 / 100.,
                            a(3.),
                            a(1.5),
                            ac(alpha),
                        );
                    }
                }
            }
            Page::Bluetooth => {
                let blue = [100, 169, 255];
                let blue_ink = color(blue[0], blue[1], blue[2], alpha);
                nav_icon(&mut p, Page::Bluetooth, a(24.), a(20.), a(1.25), blue_ink);
                self.text(
                    &mut p,
                    "Bluetooth",
                    a(39.),
                    a(25.),
                    a(16.),
                    [245, 247, 252],
                    reveal,
                );
                let count = ui.bluetooth_devices.len();
                self.text(
                    &mut p,
                    &format!("{count} connected"),
                    a(163.),
                    a(24.),
                    a(11.),
                    blue,
                    reveal,
                );
                round(
                    &mut p,
                    a(293.),
                    a(9.),
                    a(65.),
                    a(22.),
                    a(8.),
                    if ui.hover == crate::layout::Hit::BluetoothRefresh {
                        color(39, 54, 78, alpha)
                    } else {
                        color(26, 40, 63, alpha)
                    },
                );
                self.text(&mut p, "Refresh", a(304.), a(24.), a(11.), blue, reveal);
                if count == 1 {
                    let d = &ui.bluetooth_devices[0];
                    round(
                        &mut p,
                        a(15.),
                        a(37.),
                        a(344.),
                        a(100.),
                        a(16.),
                        color(23, 29, 40, alpha),
                    );
                    round(
                        &mut p,
                        a(26.),
                        a(49.),
                        a(50.),
                        a(50.),
                        a(15.),
                        color(22, 47, 83, alpha),
                    );
                    nav_icon(&mut p, Page::Bluetooth, a(51.), a(74.), a(2.6), blue_ink);
                    self.text_fit(
                        &mut p,
                        &d.name,
                        a(87.),
                        a(65.),
                        a(17.),
                        a(190.),
                        [244, 247, 252],
                        reveal,
                    );
                    circle(&mut p, a(91.), a(80.), a(3.), color(105, 221, 170, alpha));
                    self.text(
                        &mut p,
                        "Connected",
                        a(100.),
                        a(84.),
                        a(11.),
                        [143, 164, 185],
                        reveal,
                    );
                    if let Some(b) = d.battery {
                        let ink = if b <= 20 {
                            color(249, 130, 123, alpha)
                        } else {
                            blue_ink
                        };
                        battery_icon(&mut p, a(285.), a(52.), a(1.05), Some(b), ink, alpha);
                        self.text(
                            &mut p,
                            &format!("{b}%"),
                            a(284.),
                            a(88.),
                            a(19.),
                            [245, 247, 251],
                            reveal,
                        );
                        round(
                            &mut p,
                            a(87.),
                            a(113.),
                            a(259.),
                            a(6.),
                            a(3.),
                            color(48, 56, 68, alpha),
                        );
                        round(
                            &mut p,
                            a(87.),
                            a(113.),
                            a(259.) * b as f32 / 100.,
                            a(6.),
                            a(3.),
                            ink,
                        );
                    } else {
                        battery_icon(
                            &mut p,
                            a(301.),
                            a(53.),
                            a(1.05),
                            None,
                            color(131, 145, 165, alpha),
                            alpha,
                        );
                        self.text(
                            &mut p,
                            "--%",
                            a(298.),
                            a(88.),
                            a(18.),
                            [165, 175, 191],
                            reveal,
                        );
                        self.text(
                            &mut p,
                            "Battery not reported by Windows",
                            a(87.),
                            a(120.),
                            a(11.),
                            [143, 164, 185],
                            reveal,
                        );
                    }
                } else {
                    for (i, d) in ui
                        .bluetooth_devices
                        .iter()
                        .skip(ui.bluetooth_offset)
                        .take(3)
                        .enumerate()
                    {
                        let y = 35. + i as f32 * 31.;
                        round(
                            &mut p,
                            a(15.),
                            a(y),
                            a(344.),
                            a(28.),
                            a(9.),
                            color(23, 29, 40, alpha),
                        );
                        nav_icon(
                            &mut p,
                            Page::Bluetooth,
                            a(31.),
                            a(y + 14.),
                            a(1.05),
                            blue_ink,
                        );
                        self.text_fit(
                            &mut p,
                            &d.name,
                            a(47.),
                            a(y + 18.),
                            a(13.),
                            a(218.),
                            [244, 247, 251],
                            reveal,
                        );
                        let ink = if d.battery.is_some_and(|b| b <= 20) {
                            color(249, 130, 123, alpha)
                        } else if d.battery.is_some() {
                            blue_ink
                        } else {
                            color(131, 145, 165, alpha)
                        };
                        battery_icon(&mut p, a(277.), a(y + 8.), a(0.88), d.battery, ink, alpha);
                        let pct = d.battery.map(|b| format!("{b}%")).unwrap_or("--%".into());
                        self.text(
                            &mut p,
                            &pct,
                            a(310.),
                            a(y + 18.),
                            a(12.),
                            [220, 230, 242],
                            reveal,
                        );
                    }
                    if count > 3 {
                        self.text(
                            &mut p,
                            &format!(
                                "{}–{} / {count}",
                                ui.bluetooth_offset + 1,
                                (ui.bluetooth_offset + 3).min(count)
                            ),
                            a(17.),
                            a(141.),
                            a(10.),
                            [154, 170, 190],
                            reveal,
                        );
                        for (x, ch, delta, enabled) in [
                            (296., "‹", -1, ui.bluetooth_offset > 0),
                            (328., "›", 1, ui.bluetooth_offset + 3 < count),
                        ] {
                            round(
                                &mut p,
                                a(x),
                                a(128.),
                                a(29.),
                                a(16.),
                                a(7.),
                                if enabled && ui.hover == crate::layout::Hit::BluetoothPage(delta) {
                                    color(42, 56, 76, alpha)
                                } else {
                                    color(28, 34, 46, alpha)
                                },
                            );
                            self.text(
                                &mut p,
                                ch,
                                a(x + 11.),
                                a(140.),
                                a(13.),
                                if enabled { blue } else { [92, 101, 116] },
                                reveal,
                            );
                        }
                    } else {
                        self.text(
                            &mut p,
                            "Battery shown when reported by Windows",
                            a(17.),
                            a(141.),
                            a(10.),
                            [143, 154, 173],
                            reveal,
                        );
                    }
                }
            }
            Page::Today => {
                let today = crate::todo::now().date;
                let date = &ui.agenda_date;
                let rows = &ui.agenda_rows;
                let count = rows.len();
                let same_day = date == &today;
                let label = crate::todo::compact_date(date);
                for (x, width, label, hot, selected) in [
                    (
                        15.,
                        28.,
                        "‹",
                        ui.hover == crate::layout::Hit::TodoDate(-1),
                        false,
                    ),
                    (
                        151.,
                        30.,
                        "›",
                        ui.hover == crate::layout::Hit::TodoDate(1),
                        false,
                    ),
                    (
                        185.,
                        52.,
                        "Today",
                        ui.hover == crate::layout::Hit::TodoToday,
                        same_day,
                    ),
                    (
                        240.,
                        62.,
                        "Sync",
                        ui.hover == crate::layout::Hit::TodoSource,
                        false,
                    ),
                    (
                        306.,
                        53.,
                        "+ Add",
                        ui.hover == crate::layout::Hit::TodoAdd,
                        true,
                    ),
                ] {
                    round(
                        &mut p,
                        a(x),
                        a(9.),
                        a(width),
                        a(24.),
                        a(9.),
                        if selected && label == "+ Add" {
                            ac(alpha)
                        } else if hot {
                            color(55, 65, 83, alpha)
                        } else if selected {
                            color(39, 64, 58, alpha)
                        } else {
                            color(31, 39, 50, alpha)
                        },
                    );
                    let size = if width < 32. { 15. } else { 11.5 };
                    let tw = label
                        .chars()
                        .map(|c| self.font.metrics(c, a(size)).advance_width)
                        .sum::<f32>();
                    self.text(
                        &mut p,
                        label,
                        a(x + width / 2.) - tw / 2.,
                        a(25.),
                        a(size),
                        if label == "+ Add" {
                            [12, 20, 25]
                        } else {
                            accent
                        },
                        reveal,
                    );
                }
                self.text_fit(
                    &mut p,
                    &label,
                    a(50.),
                    a(25.),
                    a(16.),
                    a(101.),
                    [243, 247, 252],
                    reveal,
                );
                if h > a(133.) {
                    if count == 0 {
                        self.text(
                            &mut p,
                            "No plans for this day",
                            a(23.),
                            a(74.),
                            a(16.),
                            [233, 242, 251],
                            reveal,
                        );
                        self.text_fit(
                            &mut p,
                            "Add a task or sync your Windows calendar.",
                            a(23.),
                            a(99.),
                            a(11.5),
                            a(327.),
                            [147, 162, 185],
                            reveal,
                        );
                    }
                    for i in 0..3 {
                        let index = ui.todo_offset + i;
                        let Some(item) = rows.get(index) else {
                            continue;
                        };
                        let y = 34. + 33. * i as f32;
                        let hot = ui.hover == crate::layout::Hit::TodoToggle(i)
                            || ui.hover == crate::layout::Hit::TodoEdit(i)
                            || ui.hover == crate::layout::Hit::TodoTrash(i);
                        let (time, title, done, calendar, overdue) = match item {
                            crate::todo::AgendaItem::Task(t) => (
                                if t.date.as_str() < today.as_str() && !t.done {
                                    "Overdue".into()
                                } else if let Some(m) = t.minute {
                                    crate::todo::time_label(Some(m))
                                } else {
                                    "All day".into()
                                },
                                t.title.as_str(),
                                t.done,
                                false,
                                t.date < today && !t.done,
                            ),
                            crate::todo::AgendaItem::Event(event) => {
                                (event.time.clone(), event.title.as_str(), false, true, false)
                            }
                        };
                        self.text_fit(
                            &mut p,
                            &time,
                            a(17.),
                            a(y + 19.),
                            a(10.5),
                            a(52.),
                            if overdue {
                                [255, 153, 148]
                            } else {
                                [154, 168, 191]
                            },
                            reveal,
                        );
                        round(
                            &mut p,
                            a(76.),
                            a(y + 1.),
                            a(283.),
                            a(30.),
                            a(9.),
                            if hot && !calendar {
                                color(37, 47, 60, alpha)
                            } else {
                                color(23, 30, 42, alpha)
                            },
                        );
                        // Separate accent rails identify editable local tasks vs read-only calendar events.
                        let rail = if calendar {
                            color(121, 165, 255, alpha)
                        } else {
                            ac(alpha)
                        };
                        round(&mut p, a(76.), a(y + 5.), a(3.), a(22.), a(1.5), rail);
                        if calendar {
                            circle(&mut p, a(92.), a(y + 16.), a(4.), rail);
                        } else {
                            if done {
                                circle(&mut p, a(92.), a(y + 16.), a(8.), ac(alpha));
                                let mut check = PathBuilder::new();
                                check.move_to(a(88.), a(y + 16.));
                                check.line_to(a(91.), a(y + 19.));
                                check.line_to(a(96.), a(y + 12.));
                                if let Some(path) = check.finish() {
                                    let mut paint = Paint::default();
                                    paint.set_color(color(11, 22, 23, alpha));
                                    paint.anti_alias = true;
                                    p.stroke_path(
                                        &path,
                                        &paint,
                                        &tiny_skia::Stroke {
                                            width: a(1.7),
                                            line_cap: tiny_skia::LineCap::Round,
                                            line_join: tiny_skia::LineJoin::Round,
                                            ..Default::default()
                                        },
                                        Transform::identity(),
                                        None,
                                    );
                                }
                            } else {
                                circle(
                                    &mut p,
                                    a(92.),
                                    a(y + 16.),
                                    a(8.),
                                    color(87, 102, 122, alpha),
                                );
                                circle(&mut p, a(92.), a(y + 16.), a(6.), color(23, 30, 42, alpha));
                            }
                        }
                        let max = if calendar {
                            185.
                        } else if done {
                            214.
                        } else {
                            240.
                        };
                        self.text_fit(
                            &mut p,
                            title,
                            a(107.),
                            a(y + 20.),
                            a(12.),
                            a(max),
                            if done {
                                [132, 146, 166]
                            } else {
                                [237, 243, 252]
                            },
                            reveal,
                        );
                        if calendar {
                            self.text_fit(
                                &mut p,
                                "Calendar",
                                a(300.),
                                a(y + 20.),
                                a(9.),
                                a(53.),
                                [121, 165, 255],
                                reveal,
                            );
                        }
                        if done {
                            let hot = ui.hover == crate::layout::Hit::TodoTrash(i);
                            let cx = 342.;
                            let cy = y + 16.;
                            let ink = color(244, 135, 143, alpha);
                            round(
                                &mut p,
                                a(327.),
                                a(y + 3.),
                                a(29.),
                                a(26.),
                                a(9.),
                                if hot {
                                    color(87, 46, 56, alpha)
                                } else {
                                    color(46, 36, 46, alpha)
                                },
                            );
                            round(&mut p, a(cx - 7.), a(cy - 6.), a(14.), a(1.7), a(0.8), ink);
                            round(&mut p, a(cx - 3.5), a(cy - 8.), a(7.), a(2.), a(0.8), ink);
                            round(
                                &mut p,
                                a(cx - 5.5),
                                a(cy - 3.5),
                                a(11.),
                                a(10.5),
                                a(2.),
                                ink,
                            );
                            for dx in [-2., 2.] {
                                round(
                                    &mut p,
                                    a(cx + dx - 0.5),
                                    a(cy - 1.8),
                                    a(1.),
                                    a(7.),
                                    a(0.5),
                                    color(47, 37, 47, alpha),
                                );
                            }
                        }
                    }
                    let status = if !ui.todo_status.is_empty() {
                        ui.todo_status
                    } else if ui.calendar.date == *date {
                        &ui.calendar.status
                    } else {
                        "Sync Windows calendar"
                    };
                    self.text_fit(
                        &mut p,
                        status,
                        a(17.),
                        a(142.),
                        a(9.3),
                        a(156.),
                        [145, 161, 184],
                        reveal,
                    );
                    if ui.todo_undo {
                        round(
                            &mut p,
                            a(179.),
                            a(132.5),
                            a(65.),
                            a(12.),
                            a(6.),
                            if ui.hover == crate::layout::Hit::TodoUndo {
                                color(67, 88, 83, alpha)
                            } else {
                                color(31, 58, 53, alpha)
                            },
                        );
                        self.text(&mut p, "Undo", a(196.), a(142.), a(9.5), accent, reveal);
                    }
                    let items = if count > 0 {
                        format!("{}/{}", (ui.todo_offset + 1).min(count), count)
                    } else {
                        "0".into()
                    };
                    self.text(
                        &mut p,
                        &items,
                        a(251.),
                        a(142.),
                        a(9.2),
                        [145, 161, 184],
                        reveal,
                    );
                    for (x, label, enabled, delta) in [
                        (296., "‹", ui.todo_offset > 0, -1),
                        (329., "›", ui.todo_offset + 3 < count, 1),
                    ] {
                        round(
                            &mut p,
                            a(x),
                            a(132.5),
                            a(29.),
                            a(12.),
                            a(6.),
                            if enabled && ui.hover == crate::layout::Hit::TodoPage(delta) {
                                color(55, 65, 83, alpha)
                            } else {
                                color(31, 39, 50, alpha)
                            },
                        );
                        self.text(
                            &mut p,
                            label,
                            a(x + 11.),
                            a(142.),
                            a(10.),
                            if enabled { accent } else { [83, 97, 115] },
                            reveal,
                        );
                    }
                }
            }
        }
        if let (Some(mut background), Some(slide)) = (backdrop, slide) {
            let t = slide.progress.clamp(0., 1.);
            let d = a(20.) * slide.direction;
            let mut mask = Mask::new(b.width, b.height);
            if let (Some(mask), Some(path)) = (
                mask.as_mut(),
                rounded(s, s, w - 2. * s, h - 2. * s, b.radius - s),
            ) {
                mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
                if let Some(rect) = tiny_skia::Rect::from_xywh(0., 0., w, a(146.)) {
                    mask.intersect_path(
                        &PathBuilder::from_rect(rect),
                        FillRule::Winding,
                        true,
                        Transform::identity(),
                    );
                }
            }
            // Fade through with light overlap, avoiding doubled labels at midpoint.
            let out = (1. - t * 2.).clamp(0., 1.);
            let incoming = ((t - 0.24) / 0.76).clamp(0., 1.);
            for (layer, dx, opacity) in
                [(slide.previous, -d * t, out), (&p, d * (1. - t), incoming)]
            {
                if opacity > 0. {
                    background.draw_pixmap(
                        0,
                        0,
                        layer.as_ref(),
                        &tiny_skia::PixmapPaint {
                            opacity,
                            quality: tiny_skia::FilterQuality::Bilinear,
                            ..Default::default()
                        },
                        Transform::from_translate(dx, 0.),
                        mask.as_ref(),
                    );
                }
            }
            p = background;
        }
        if panel_only {
            return Ok(p);
        }
        if h > a(164.) {
            round(
                &mut p,
                a(15.),
                a(146.),
                a(344.),
                a(20.),
                a(10.),
                color(25, 28, 37, alpha),
            );
            let has_bluetooth = !ui.bluetooth_devices.is_empty();
            let nav_width = layout::nav_width(has_bluetooth);
            for (i, page) in layout::nav_pages(has_bluetooth).iter().copied().enumerate() {
                let x = 15. + nav_width * i as f32;
                let active = ui.page == page || (page == Page::Media && ui.page == Page::Audio);
                if active || ui.hover == crate::layout::Hit::Page(page) {
                    round(
                        &mut p,
                        a(x),
                        a(146.),
                        a(nav_width),
                        a(20.),
                        a(10.),
                        if active {
                            color(45, 50, 63, alpha)
                        } else {
                            color(37, 42, 54, alpha)
                        },
                    );
                    if active {
                        round(
                            &mut p,
                            a(x + nav_width / 2. - 6.),
                            a(164.),
                            a(12.),
                            a(1.5),
                            a(0.75),
                            ac(alpha),
                        );
                    }
                }
                nav_icon(
                    &mut p,
                    page,
                    a(x + nav_width / 2.),
                    a(155.),
                    a(1.),
                    if page == Page::Bluetooth {
                        color(100, 169, 255, alpha)
                    } else if active || ui.hover == crate::layout::Hit::Page(page) {
                        color(237, 242, 250, alpha)
                    } else {
                        color(159, 170, 190, alpha)
                    },
                );
            }
        }
        if ui.pinned {
            circle(&mut p, w - a(10.), a(10.), a(2.3), ac(alpha));
        }
        Ok(p)
    }
}

pub struct PageSlide<'a> {
    pub previous: &'a Pixmap,
    pub progress: f32,
    pub direction: f32,
}
pub struct View<'a> {
    pub media: &'a crate::media::State,
    pub title_age: f32,
    pub todo: &'a crate::todo::Store,
    pub calendar: &'a crate::calendar::Calendar,
    pub agenda_date: String,
    pub agenda_rows: Vec<crate::todo::AgendaItem<'a>>,
    pub todo_offset: usize,
    pub todo_notice: &'a (String, String),
    pub todo_status: &'a str,
    pub todo_undo: bool,
    pub battery: crate::power::Battery,
    pub alert: Option<crate::power::Alert>,
    pub bluetooth_name: &'a str,
    pub bluetooth_devices: &'a [crate::bluetooth::Device],
    pub bluetooth_offset: usize,
    pub volume: crate::volume::State,
    pub timer: &'a crate::focus::Timer,
    pub page: crate::layout::Page,
    pub pinned: bool,
    pub focus_done: bool,
    pub focus_save_error: bool,
    pub hover: crate::layout::Hit,
    pub fx: f32,
    pub slide: Option<PageSlide<'a>>,
    pub accent: [u8; 3],
    pub album_background: bool,
    pub seek_preview: Option<f32>,
    pub stats: &'a crate::monitor::Snapshot,
}
fn triangle(p: &mut Pixmap, points: [(f32, f32); 3], c: Color) {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    path.line_to(points[1].0, points[1].1);
    path.line_to(points[2].0, points[2].1);
    path.close();
    fill(p, path.finish(), c);
}
// Native vector navigation glyphs, so no icon-font dependency or missing glyphs.
fn nav_icon(p: &mut Pixmap, page: layout::Page, x: f32, y: f32, s: f32, c: Color) {
    use layout::Page;
    let mut paint = Paint::default();
    paint.set_color(c);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width: 1.35,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let tr = Transform::from_row(s, 0., 0., s, x, y);
    let mut path = PathBuilder::new();
    match page {
        Page::Media | Page::Audio => {
            // Two joined eighth notes.
            circle(p, x - 4.5 * s, y + 4.8 * s, 2.05 * s, c);
            circle(p, x + 4.2 * s, y + 2.6 * s, 2.05 * s, c);
            path.move_to(-2.8, 4.5);
            path.line_to(-2.8, -4.8);
            path.line_to(5.9, -7.);
            path.line_to(5.9, 2.3);
            path.move_to(-2.8, -1.7);
            path.line_to(5.9, -3.9);
        }
        Page::Tools => {
            if let Some(ring) = PathBuilder::from_circle(0., 1., 5.9) {
                p.stroke_path(&ring, &paint, &stroke, tr, None);
            }
            path.move_to(-1.8, -6.9);
            path.line_to(1.8, -6.9);
            path.move_to(0., -6.9);
            path.line_to(0., -4.9);
            path.move_to(4.6, -4.);
            path.line_to(5.9, -5.2);
            path.move_to(0., -2.5);
            path.line_to(0., 1.);
            path.line_to(2.5, 2.1);
        }
        Page::System => {
            for (i, h) in [3.2, 6.0, 8.7, 12.].into_iter().enumerate() {
                round(
                    p,
                    x + (-7. + 4.0 * i as f32) * s,
                    y + (5. - h) * s,
                    2.6 * s,
                    h * s,
                    0.8 * s,
                    c,
                );
            }
            path.move_to(-7.0, 6.8);
            path.line_to(7.0, 6.8);
        }
        Page::Bluetooth => {
            path.move_to(0., -7.);
            path.line_to(4.8, -2.7);
            path.line_to(-4.8, 5.);
            path.move_to(-4.8, -5.);
            path.line_to(4.8, 2.7);
            path.line_to(0., 7.);
            path.line_to(0., -7.);
        }
        Page::Today => {
            if let Some(frame) = rounded(-6.9, -5.5, 13.8, 12.7, 1.8) {
                p.stroke_path(&frame, &paint, &stroke, tr, None);
            }
            path.move_to(-3.7, -7.2);
            path.line_to(-3.7, -4.);
            path.move_to(3.7, -7.2);
            path.line_to(3.7, -4.);
            path.move_to(-6.9, -1.9);
            path.line_to(6.9, -1.9);
            path.move_to(-2.8, 2.4);
            path.line_to(-0.8, 4.4);
            path.line_to(3.1, 0.7);
        }
    }
    if let Some(glyph) = path.finish() {
        p.stroke_path(&glyph, &paint, &stroke, tr, None);
    }
}

fn transport_icon(
    p: &mut Pixmap,
    x: f32,
    y: f32,
    s: f32,
    control: crate::media::Control,
    playing: bool,
    c: Color,
) {
    use crate::media::Control;
    match control {
        Control::Toggle if playing => {
            round(p, x - 5. * s, y - 7. * s, 3.8 * s, 14. * s, 1.3 * s, c);
            round(p, x + 1.3 * s, y - 7. * s, 3.8 * s, 14. * s, 1.3 * s, c);
        }
        Control::Toggle => triangle(
            p,
            [
                (x - 4.5 * s, y - 7.5 * s),
                (x - 4.5 * s, y + 7.5 * s),
                (x + 7.5 * s, y),
            ],
            c,
        ),
        Control::Prev => {
            round(p, x - 8. * s, y - 6. * s, 2.7 * s, 12. * s, 1. * s, c);
            triangle(
                p,
                [
                    (x - 3. * s, y),
                    (x + 7. * s, y - 6.5 * s),
                    (x + 7. * s, y + 6.5 * s),
                ],
                c,
            );
        }
        Control::Next => {
            round(p, x + 5.3 * s, y - 6. * s, 2.7 * s, 12. * s, 1. * s, c);
            triangle(
                p,
                [
                    (x + 3. * s, y),
                    (x - 7. * s, y - 6.5 * s),
                    (x - 7. * s, y + 6.5 * s),
                ],
                c,
            );
        }
    }
}

fn speaker_icon(p: &mut Pixmap, x: f32, y: f32, s: f32, muted: bool, c: Color) {
    let mut shape = PathBuilder::new();
    shape.move_to(x - 9. * s, y - 3. * s);
    shape.line_to(x - 5. * s, y - 3. * s);
    shape.line_to(x + 0.5 * s, y - 7. * s);
    shape.line_to(x + 0.5 * s, y + 7. * s);
    shape.line_to(x - 5. * s, y + 3. * s);
    shape.line_to(x - 9. * s, y + 3. * s);
    shape.close();
    fill(p, shape.finish(), c);
    let mut waves = PathBuilder::new();
    if muted {
        waves.move_to(x + 4. * s, y - 3. * s);
        waves.line_to(x + 10. * s, y + 3. * s);
        waves.move_to(x + 10. * s, y - 3. * s);
        waves.line_to(x + 4. * s, y + 3. * s);
    } else {
        waves.move_to(x + 4. * s, y - 4. * s);
        waves.quad_to(x + 8. * s, y, x + 4. * s, y + 4. * s);
        waves.move_to(x + 7. * s, y - 7. * s);
        waves.quad_to(x + 13. * s, y, x + 7. * s, y + 7. * s);
    }
    if let Some(path) = waves.finish() {
        let mut paint = Paint::default();
        paint.set_color(c);
        let stroke = tiny_skia::Stroke {
            width: 1.4 * s,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        p.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn album_gradient_fades_diagonally_in_both_sizes() {
        for (w, h) in [(188, 36), (374, 172)] {
            for accent in [[250, 135, 36], [100, 165, 250]] {
                let mut p = Pixmap::new(w, h).unwrap();
                album_backdrop(&mut p, 0., 0., w as f32, h as f32, 12., accent);
                let first = p.pixel(14, 12).unwrap();
                let last = p.pixel(w - 15, h - 13).unwrap();
                assert_eq!(first.alpha(), 255);
                assert_eq!(last.alpha(), 255);
                assert!(first.red() as u16 + first.green() as u16 + first.blue() as u16 > 100);
                assert!(last.red() < 30 && last.green() < 30 && last.blue() < 30);
                if accent[0] > accent[2] {
                    assert!(first.red() > first.blue());
                } else {
                    assert!(first.blue() > first.red());
                }
            }
        }
    }
}
