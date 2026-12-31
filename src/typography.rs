use std::{
    cell::RefCell,
    collections::VecDeque,
    mem::{size_of, zeroed},
    ptr::null_mut,
    rc::Rc,
};
use tiny_skia::Pixmap;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
struct Strip {
    width: usize,
    height: usize,
    ascent: i32,
    alpha: Vec<u8>,
}
#[derive(Default)]
pub struct TextCache(RefCell<VecDeque<(String, i32, Rc<Strip>)>>);
impl TextCache {
    fn strip(&self, text: &str, size: f32) -> Option<Rc<Strip>> {
        let px = size.round().clamp(5., 120.) as i32;
        if let Some(hit) = self
            .0
            .borrow()
            .iter()
            .find(|(t, s, _)| t == text && *s == px)
            .map(|(_, _, v)| Rc::clone(v))
        {
            return Some(hit);
        }
        let strip = Rc::new(rasterize(text, px)?);
        let mut cache = self.0.borrow_mut();
        if cache.len() >= 10 {
            cache.pop_front();
        }
        cache.push_back((text.to_string(), px, Rc::clone(&strip)));
        Some(strip)
    }
    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.strip(text, size).map_or(0., |s| s.width as f32)
    }
    pub fn draw(
        &self,
        p: &mut Pixmap,
        text: &str,
        x: f32,
        base: f32,
        size: f32,
        max: f32,
        rgb: [u8; 3],
        opacity: f32,
        age: Option<f32>,
        scale: f32,
    ) {
        let Some(strip) = self.strip(text, size) else {
            return;
        };
        let width = strip.width as f32;
        if max <= 0. || width <= 0. {
            return;
        }
        let overflow = width > max;
        let left = x.round() as i32;
        let right = (x + max).round() as i32;
        if let Some(age) = age.filter(|_| overflow) {
            let (offset, loopw) = marquee(width, max, age, scale);
            let fade = (if offset > 0. { 6. * scale } else { 0. }, 6. * scale);
            blend(p, &strip, x - offset, base, left, right, rgb, opacity, fade);
            if offset + max > loopw {
                blend(
                    p,
                    &strip,
                    x - offset + loopw,
                    base,
                    left,
                    right,
                    rgb,
                    opacity,
                    fade,
                );
            }
        } else {
            // Non-scrolling labels have a hard clip; use an ellipsis if oversized.
            if overflow {
                let dots = self.strip("…", size);
                let dw = dots.as_ref().map_or(0., |d| d.width as f32);
                let clipped = (x + max - dw).round() as i32;
                blend(p, &strip, x, base, left, clipped, rgb, opacity, (0., 0.));
                if let Some(d) = dots {
                    blend(
                        p,
                        &d,
                        x + max - dw,
                        base,
                        left,
                        right,
                        rgb,
                        opacity,
                        (0., 0.),
                    );
                }
            } else {
                blend(p, &strip, x, base, left, right, rgb, opacity, (0., 0.));
            }
        }
    }
}
fn marquee(width: f32, max: f32, age: f32, scale: f32) -> (f32, f32) {
    if width <= max {
        return (0., width);
    }
    let cycle = width + 32. * scale;
    let speed = 42. * scale;
    let period = 1.1 + cycle / speed;
    let phase = age.max(0.) % period;
    ((phase - 1.1).max(0.) * speed, cycle)
}
fn blend(
    p: &mut Pixmap,
    s: &Strip,
    x: f32,
    baseline: f32,
    left: i32,
    right: i32,
    rgb: [u8; 3],
    opacity: f32,
    fade: (f32, f32),
) {
    let ox = x.floor() as i32;
    let fraction = x - ox as f32;
    let oy = baseline.round() as i32 - s.ascent;
    let (pw, ph) = (p.width() as i32, p.height() as i32);
    let start = (left.max(0) - ox).clamp(0, s.width as i32);
    let end = (right.min(pw) - ox).clamp(0, s.width as i32 + 1);
    if end <= start {
        return;
    }
    let data = p.data_mut();
    for y in 0..s.height {
        let yy = oy + y as i32;
        if yy < 0 || yy >= ph {
            continue;
        }
        for sx in start..end {
            let x = ox + sx;
            let l = if fade.0 > 0. {
                ((x - left) as f32 / fade.0).clamp(0., 1.)
            } else {
                1.
            };
            let r = if fade.1 > 0. {
                ((right - x) as f32 / fade.1).clamp(0., 1.)
            } else {
                1.
            };
            let sample = |i: i32| {
                if (0..s.width as i32).contains(&i) {
                    s.alpha[y * s.width + i as usize] as f32
                } else {
                    0.
                }
            };
            // Interpolate neighbouring mask pixels for genuinely subpixel scrolling.
            let alpha = sample(sx) * (1. - fraction) + sample(sx - 1) * fraction;
            let a = (alpha * opacity.clamp(0., 1.) * l * r).round() as u16;
            if a == 0 {
                continue;
            }
            let idx = ((yy * pw + ox + sx) * 4) as usize;
            let inv = 255 - a;
            for c in 0..3 {
                data[idx + c] =
                    ((rgb[c] as u16 * a + data[idx + c] as u16 * inv + 127) / 255) as u8;
            }
            data[idx + 3] = (a + (data[idx + 3] as u16 * inv + 127) / 255) as u8;
        }
    }
}
fn rasterize(text: &str, px: i32) -> Option<Strip> {
    // Native GDI uses Windows' linked fonts and text shaping for CJK and Unicode.
    let wide: Vec<u16> = text
        .chars()
        .take(1024)
        .collect::<String>()
        .encode_utf16()
        .collect();
    if wide.is_empty() {
        return None;
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let face: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        if font.is_null() {
            DeleteDC(dc);
            return None;
        }
        let oldfont = SelectObject(dc, font);
        let mut r: RECT = zeroed();
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut r,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut tm);
        let w = (r.right - r.left + 3).clamp(1, 16384);
        let h = (r.bottom - r.top + 4).max(tm.tmHeight + 4).clamp(1, 512);
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut raw = null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
        if bitmap.is_null() || raw.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            SelectObject(dc, oldfont);
            DeleteObject(font);
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        std::ptr::write_bytes(raw.cast::<u8>(), 0, (w * h * 4) as usize);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ffffff);
        SetTextAlign(dc, TA_LEFT | TA_TOP | TA_NOUPDATECP);
        let mut target = RECT {
            left: 0,
            top: 1,
            right: w,
            bottom: h,
        };
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut target,
            DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP,
        );
        let bytes = std::slice::from_raw_parts(raw.cast::<u8>(), (w * h * 4) as usize);
        let alpha = bytes
            .chunks_exact(4)
            .map(|p| p[0].max(p[1]).max(p[2]))
            .collect();
        SelectObject(dc, old);
        SelectObject(dc, oldfont);
        DeleteObject(bitmap);
        DeleteObject(font);
        DeleteDC(dc);
        Some(Strip {
            width: w as usize,
            height: h as usize,
            ascent: tm.tmAscent + 1,
            alpha,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marquee_delays_and_loops() {
        assert_eq!(marquee(100., 150., 20., 1.).0, 0.);
        assert_eq!(marquee(300., 120., 1., 1.).0, 0.);
        assert!(marquee(300., 120., 4., 1.).0 > 50.);
        assert!(marquee(300., 120., 100., 1.).0 < 332.);
    }
    #[test]
    fn unicode_title_produces_native_mask() {
        let mask = rasterize("【imase】NIGHT DANCER（MV）", 24).unwrap();
        assert!(mask.width > 150);
        assert!(mask.alpha.iter().any(|&a| a > 100));
    }
}
