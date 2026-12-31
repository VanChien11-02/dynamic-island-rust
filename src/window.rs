use crate::render::Renderer;
use std::{
    io,
    mem::{size_of, zeroed},
    ptr::null_mut,
    slice,
};
use tiny_skia::Pixmap;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA},
};

pub fn present(
    hwnd: HWND,
    renderer: &Renderer,
    progress: f32,
    scale: f32,
    view: &crate::render::View,
    config: &crate::config::Config,
    anchor: Option<POINT>,
) -> io::Result<()> {
    let pix = renderer.draw(progress, scale, view)?;
    unsafe { layer(hwnd, &pix, scale, config, anchor) }
}
pub fn destination(
    w: i32,
    h: i32,
    scale: f32,
    config: &crate::config::Config,
    anchor: Option<POINT>,
) -> io::Result<POINT> {
    unsafe {
        let monitor = MonitorFromPoint(
            anchor.unwrap_or(POINT { x: 0, y: 0 }),
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        let work = info.rcWork;
        if let Some(p) = anchor {
            return Ok(clamp_anchor(p, work, w, h));
        }
        Ok(POINT {
            x: match config.position {
                crate::config::Position::Left => work.left + (8.0 * scale) as i32,
                crate::config::Position::Center => work.left + (work.right - work.left - w) / 2,
                crate::config::Position::Right => work.right - w - (8.0 * scale) as i32,
            },
            y: work.top + (config.offset_y as f32 * scale).round() as i32,
        })
    }
}
fn clamp_anchor(p: POINT, work: RECT, w: i32, h: i32) -> POINT {
    POINT {
        x: p.x
            .saturating_sub(w / 2)
            .clamp(work.left, (work.right - w).max(work.left)),
        y: p.y.clamp(work.top, (work.bottom - h).max(work.top)),
    }
}
unsafe fn layer(
    hwnd: HWND,
    pix: &Pixmap,
    scale: f32,
    config: &crate::config::Config,
    anchor: Option<POINT>,
) -> io::Result<()> {
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let dst = destination(w, h, scale, config, anchor)?;
    let src = POINT { x: 0, y: 0 };
    let size = SIZE { cx: w, cy: h };
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return Err(io::Error::last_os_error());
    }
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
        let err = io::Error::last_os_error();
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        return Err(err);
    }
    let old = SelectObject(dc, bitmap);
    if old.is_null() {
        let err = io::Error::last_os_error();
        DeleteObject(bitmap);
        DeleteDC(dc);
        return Err(err);
    }
    let data = slice::from_raw_parts_mut(raw.cast::<u8>(), pix.data().len());
    for (dst, src) in data.chunks_exact_mut(4).zip(pix.data().chunks_exact(4)) {
        dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
    }
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let ok = UpdateLayeredWindow(
        hwnd,
        null_mut(),
        &dst,
        &size,
        dc,
        &src,
        0,
        &blend,
        ULW_ALPHA,
    );
    let error = if ok == 0 {
        Some(io::Error::last_os_error())
    } else {
        None
    };
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moved_island_stays_on_screen_and_keeps_center() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let p = POINT { x: 1000, y: 400 };
        assert_eq!(clamp_anchor(p, work, 188, 36).x + 94, 1000);
        assert_eq!(clamp_anchor(p, work, 374, 172).x + 187, 1000);
        let a = clamp_anchor(POINT { x: -10, y: 1200 }, work, 374, 172);
        assert_eq!((a.x, a.y), (0, 868));
    }
}
