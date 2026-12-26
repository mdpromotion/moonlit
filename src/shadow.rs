use std::ptr::{null, null_mut};
use tao::{platform::windows::WindowExtWindows, window::Window};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

// An owned, click-through popup follows the host even during the native sizing loop.
// Only pixels outside the host have alpha. Windows destroys the popup with its owner.
pub fn set(window: &Window, pinned: bool) {
    let host = window.hwnd() as HWND;
    unsafe {
        let existing = RemovePropW(host, w!("CinemaShadow"));
        if !existing.is_null() {
            RemoveWindowSubclass(host, Some(follow), 1);
            DestroyWindow(existing);
        }
        if !pinned {
            return;
        }
        let shadow = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            host,
            null_mut(),
            null_mut(),
            null(),
        );
        if shadow.is_null() {
            return;
        }
        if SetWindowSubclass(host, Some(follow), 1, shadow as usize) == 0 {
            DestroyWindow(shadow);
            return;
        }
        if SetPropW(host, w!("CinemaShadow"), shadow) == 0 {
            RemoveWindowSubclass(host, Some(follow), 1);
            DestroyWindow(shadow);
            return;
        }
        sync(host, shadow);
    }
}

#[cfg(test)]
pub fn attached(window: &Window) -> bool {
    unsafe {
        let host = window.hwnd() as HWND;
        let popup = GetPropW(host, w!("CinemaShadow"));
        if popup.is_null() {
            return false;
        }
        let mut s = RECT::default();
        assert_ne!(IsWindowVisible(popup), 0);
        let pos = window.inner_position().unwrap();
        let size = window.inner_size();
        GetWindowRect(popup, &mut s);
        assert_eq!(
            (s.left, s.top, s.right, s.bottom),
            (
                pos.x - PAD,
                pos.y - PAD,
                pos.x + size.width as i32 + PAD,
                pos.y + size.height as i32 + PAD
            )
        );
        true
    }
}

unsafe extern "system" fn follow(
    host: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    data: usize,
) -> isize {
    unsafe {
        let result = DefSubclassProc(host, msg, wp, lp);
        if msg == WM_WINDOWPOSCHANGED {
            sync(host, data as HWND);
        }
        result
    }
}

const PAD: i32 = 32;
const CORNER: i32 = 8;

// GetWindowRect includes the invisible resize margins. Anchor the shadow to
// the actual content, in screen coordinates, even while dragging across displays.
fn content_rect(host: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        if GetClientRect(host, &mut r) == 0 || ClientToScreen(host, &mut origin) == 0 {
            return None;
        }
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + r.right,
        bottom: origin.y + r.bottom,
    })
}

unsafe fn sync(host: HWND, shadow: HWND) {
    unsafe {
        let Some(r) = content_rect(host) else { return };
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromWindow(host, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        );
        let m = monitor.rcMonitor;
        if IsWindowVisible(host) == 0
            || IsIconic(host) != 0
            || IsZoomed(host) != 0
            || (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
        {
            ShowWindow(shadow, SW_HIDE);
            return;
        }
        let pos = POINT {
            x: r.left - PAD,
            y: r.top - PAD,
        };
        let size = SIZE {
            cx: r.right - r.left + 2 * PAD,
            cy: r.bottom - r.top + 2 * PAD,
        };
        let mut old = RECT::default();
        GetWindowRect(shadow, &mut old);
        if (old.right - old.left != size.cx || old.bottom - old.top != size.cy)
            && !paint(shadow, pos, size)
        {
            ShowWindow(shadow, SW_HIDE);
            return;
        }
        SetWindowPos(
            shadow,
            null_mut(),
            pos.x,
            pos.y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
    }
}

fn alpha(x: i32, y: i32, w: i32, h: i32) -> u32 {
    let edge = (PAD - x).max(x - w + PAD + 1);
    let vertical = (PAD - y).max(y - h + PAD + 1);
    let dx = (edge + CORNER).max(0) as f32;
    let dy = (vertical + CORNER).max(0) as f32;
    let d = dx.hypot(dy) - CORNER as f32;
    if d <= 0.0 {
        return 0;
    }
    // Soft ambient falloff, slightly deeper below the window.
    let direction = dy / (d + CORNER as f32);
    let spread = 10.0 + if y < PAD { -2.0 } else { 2.0 } * direction;
    (68.0 * (-0.5 * (d / spread).powi(2)).exp() + 26.0 * (-d / 3.0).exp()).round() as u32
}

#[test]
fn shadow_fades_from_content_edge() {
    let w = 1220 + 2 * PAD;
    let h = 820 + 2 * PAD;
    for (x, y, dx, dy) in [
        (PAD, h / 2, -1, 0),
        (w - PAD - 1, h / 2, 1, 0),
        (w / 2, PAD, 0, -1),
        (w / 2, h - PAD - 1, 0, 1),
    ] {
        let sample = |i| alpha(x + i * dx, y + i * dy, w, h);
        assert_eq!(sample(0), 0);
        assert!(sample(1) > 0);
        assert!((1..PAD).all(|i| sample(i) >= sample(i + 1)));
        assert!(sample(PAD) <= 2);
    }
    assert!(alpha(PAD, PAD, w, h) > 0);
    assert_eq!(alpha(PAD + CORNER, PAD + CORNER, w, h), 0);
}

unsafe fn paint(shadow: HWND, pos: POINT, size: SIZE) -> bool {
    unsafe {
        let (w, h) = (size.cx, size.cy);
        let margin = PAD + CORNER;
        if w <= 2 * margin || h <= 2 * margin || i64::from(w) * i64::from(h) > 64_000_000 {
            return false;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(dc);
            return false;
        }
        let old = SelectObject(dc, bmp);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
        pixels.fill(0);
        for (y, row) in pixels.chunks_exact_mut(w as usize).enumerate() {
            let y = y as i32;
            for x in 0..margin {
                let pixel = alpha(x, y, w, h) << 24;
                row[x as usize] = pixel;
                row[(w - 1 - x) as usize] = pixel;
            }
            if y < PAD || y >= h - PAD {
                row[margin as usize..(w - margin) as usize].fill(alpha(margin, y, w, h) << 24);
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        let ok = UpdateLayeredWindow(
            shadow,
            null_mut(),
            &pos,
            &size,
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ok != 0
    }
}
