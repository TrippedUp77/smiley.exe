use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, IsWindowEnabled, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent,
};
thread_local! {
 static PREVIEW:Cell<Option<std::time::Instant>>=const{Cell::new(None)};
 static DRAG:Cell<Option<(HWND,i32)>>=const{Cell::new(None)};
 static HOT:Cell<HWND>=const{Cell::new(null_mut())};
}
pub fn hot(h: HWND) -> bool {
    HOT.get() == h
}
pub fn frame(dc: HDC, r: RECT, color: u32, t: i32) {
    fill(dc, rect_xy(r.left, r.top, r.right - r.left, t), color);
    fill(
        dc,
        rect_xy(r.left, r.bottom - t, r.right - r.left, t),
        color,
    );
    fill(dc, rect_xy(r.left, r.top, t, r.bottom - r.top), color);
    fill(dc, rect_xy(r.right - t, r.top, t, r.bottom - r.top), color);
}
pub fn button(d: &DRAWITEMSTRUCT, f: HFONT, dpi: i32) {
    unsafe {
        let mut label = [0; 256];
        let n = GetWindowTextW(d.hwndItem, label.as_mut_ptr(), 256);
        let label = String::from_utf16_lossy(&label[..n as usize]);
        let s = |v| scale(v, dpi);
        let r = d.rcItem;
        let dc = d.hDC;
        let active = hot(d.hwndItem);
        let disabled = d.itemState & ODS_DISABLED != 0 || IsWindowEnabled(d.hwndItem) == 0;
        let accent = matches!(d.CtlID, 23 | 29)
            || (matches!(d.CtlID, 35 | 36)
                && UI.with(|u| u.try_borrow().is_ok_and(|u| u.grid.only == (d.CtlID == 36))));
        let focused = d.itemState & ODS_FOCUS != 0;
        let pressed = d.itemState & ODS_SELECTED != 0;
        let (base, ink, outline) = if disabled {
            (0x100f0e, 0x87918b, 0x2a3228)
        } else if pressed {
            (MAGENTA, BG, MAGENTA)
        } else if d.CtlID == 27 {
            (if active { 0x3a4059 } else { 0x14224a }, 0x9ecaff, 0x6189ff)
        } else if accent {
            (if active { 0xafffc5 } else { LAVENDER }, BG, LAVENDER)
        } else if active || focused {
            (SELECTED, WHITE, if focused { MAGENTA } else { LAVENDER })
        } else if label.contains("●") {
            (SELECTED, LAVENDER, LAVENDER)
        } else {
            (
                TILE,
                if d.CtlID == REMOVE as u32 {
                    0x90a2ff
                } else if d.CtlID == 31 {
                    MAGENTA
                } else {
                    WHITE
                },
                if d.CtlID == 31 { LAVENDER } else { LINE },
            )
        };
        fill(dc, r, base);
        frame(dc, r, outline, s(1));
        if !disabled && !pressed {
            fill(
                dc,
                rect_xy(s(1), s(1), r.right - s(2), s(1)),
                if accent { 0xbcffbd } else { 0x354333 },
            );
        }
        if focused {
            frame(
                dc,
                rect_xy(s(3), s(3), r.right - s(6), r.bottom - s(6)),
                if accent { BG } else { LAVENDER },
                s(1),
            );
        }
        text(dc, f, r, &label, ink, true);
    }
}
fn field(h: HWND, kind: usize, dc: HDC) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let s = |x| scale(x, GetDpiForWindow(h) as i32);
        let focused = GetFocus() == h;
        let color = if focused {
            MAGENTA
        } else if hot(h) {
            LAVENDER
        } else {
            LINE
        };
        let disabled = IsWindowEnabled(h) == 0;
        fill(dc, r, if kind == 1 { BG } else { TILE });
        if kind == 1 {
            let mut label = [0; 512];
            let n = GetWindowTextW(h, label.as_mut_ptr(), 512);
            let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
            frame(dc, r, color, s(1));
            text(
                dc,
                font,
                rect_xy(s(10), 0, r.right - s(44), r.bottom),
                &String::from_utf16_lossy(&label[..n as usize]),
                if disabled { DIM } else { WHITE },
                false,
            );
            let center = r.right - s(16);
            let y = r.bottom / 2;
            for i in 0..5 {
                let w = s(5 - i);
                fill(
                    dc,
                    rect_xy(center - w, y + s(i) - s(2), w * 2, s(1)),
                    LAVENDER,
                );
            }
        } else {
            let rail = Rail::new(
                r.right,
                r.bottom,
                SendMessageW(h, TBM_GETRANGEMAX, 0, 0) as i32,
            );
            let center = rail.pixel(SendMessageW(h, TBM_GETPOS, 0, 0) as i32);
            let y = r.bottom / 2;
            fill(dc, rect_xy(rail.start, y - s(2), rail.span, s(4)), LINE);
            fill(
                dc,
                rect_xy(rail.start, y - s(2), (center - rail.start).max(0), s(4)),
                LAVENDER,
            );
            fill(
                dc,
                rect_xy(center - s(5), y - s(9), s(10), s(18)),
                if hot(h) || focused { MAGENTA } else { WHITE },
            );
            if focused {
                frame(dc, r, MAGENTA, s(1));
            }
        }
    }
}
// The painted rail is centered in the client rectangle. Native hit testing
// instead uses the themed channel and pages outside its thumb.
struct Rail {
    start: i32,
    span: i32,
    max: i32,
}
impl Rail {
    fn new(w: i32, h: i32, max: i32) -> Self {
        let start = (h * 6 + 14) / 28;
        Self {
            start,
            span: (w - start * 2).max(1),
            max: max.max(1),
        }
    }
    fn pixel(&self, pos: i32) -> i32 {
        self.start
            + ((pos as i64 * self.span as i64 + self.max as i64 / 2) / self.max as i64) as i32
    }
    fn value(&self, x: i32) -> i32 {
        (((x - self.start).clamp(0, self.span) as i64 * self.max as i64 + self.span as i64 / 2)
            / self.span as i64) as i32
    }
}
const RETRY_SLIDER: usize = 0x534d;
const PREVIEW_SLIDER: usize = 0x534e;
pub fn retry_slider(h: HWND, failed: bool) -> bool {
    unsafe {
        let key = w!("Smiley.SliderRetry");
        let count = GetPropW(h, key) as usize;
        if failed
            && count < 5
            && SetPropW(h, key, (count + 1) as _) != 0
            && SetTimer(h, RETRY_SLIDER, 30 << count, None) != 0
        {
            return true;
        }
        if count != 0 {
            KillTimer(h, RETRY_SLIDER);
            RemovePropW(h, key);
        }
        false
    }
}
fn slider_pointer(h: HWND, m: u32, b: isize) -> bool {
    unsafe {
        if matches!(m, WM_CAPTURECHANGED | WM_CANCELMODE | WM_NCDESTROY) {
            if DRAG.get().is_some_and(|(owner, _)| owner == h) {
                DRAG.set(None);
                KillTimer(h, PREVIEW_SLIDER);
                if m != WM_NCDESTROY {
                    SendMessageW(GetParent(h), WM_HSCROLL, TB_ENDTRACK as _, h as _);
                }
                if GetCapture() == h {
                    ReleaseCapture();
                }
            }
            return false;
        }
        let down = matches!(m, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
        if !down && !matches!(m, WM_MOUSEMOVE | WM_LBUTTONUP) {
            return false;
        }
        let mut r = RECT::default();
        let offset = if down {
            0
        } else if let Some((owner, offset)) = DRAG.get()
            && owner == h
            && GetCapture() == h
        {
            offset
        } else {
            return false;
        };
        if GetClientRect(h, &mut r) == 0 || IsWindowEnabled(h) == 0 {
            return false;
        }
        let rail = Rail::new(
            r.right,
            r.bottom,
            SendMessageW(h, TBM_GETRANGEMAX, 0, 0) as i32,
        );
        let pos = SendMessageW(h, TBM_GETPOS, 0, 0) as i32;
        let x = b as i16 as i32;
        if down {
            SetFocus(h);
            PREVIEW.set(None);
            SetCapture(h);
            if GetCapture() != h {
                return true;
            }
            let delta = x - rail.pixel(pos);
            let grab = delta.abs() <= rail.start && pos > 0 && pos < rail.max;
            DRAG.set(Some((h, if grab { delta } else { 0 })));
            if grab {
                return true;
            }
        }
        let value = rail.value(x - offset);
        if value != pos && x - offset != rail.pixel(pos) {
            SendMessageW(h, TBM_SETPOS, 1, value as _);
            // Keep the thumb responsive between write-through preference commits.
            let now = std::time::Instant::now();
            if PREVIEW
                .get()
                .is_none_or(|last| now.duration_since(last).as_millis() >= 24)
            {
                KillTimer(h, PREVIEW_SLIDER);
                PREVIEW.set(Some(now));
                SendMessageW(GetParent(h), WM_HSCROLL, TB_THUMBTRACK as _, h as _);
            } else {
                SetTimer(h, PREVIEW_SLIDER, 24, None);
            }
        }
        if m == WM_LBUTTONUP {
            KillTimer(h, PREVIEW_SLIDER);
            DRAG.set(None);
            ReleaseCapture();
            SendMessageW(GetParent(h), WM_HSCROLL, TB_ENDTRACK as _, h as _);
        }
        true
    }
}
unsafe extern "system" fn watch(
    h: HWND,
    m: u32,
    a: usize,
    b: isize,
    id: usize,
    kind: usize,
) -> isize {
    unsafe {
        if kind == 2 && m == WM_TIMER && a == PREVIEW_SLIDER {
            KillTimer(h, PREVIEW_SLIDER);
            if GetCapture() == h {
                PREVIEW.set(Some(std::time::Instant::now()));
                SendMessageW(GetParent(h), WM_HSCROLL, TB_THUMBTRACK as _, h as _);
            }
            return 0;
        }
        if kind == 2 && m == WM_TIMER && a == RETRY_SLIDER {
            KillTimer(h, RETRY_SLIDER);
            if !GetPropW(h, w!("Smiley.SliderRetry")).is_null() {
                SendMessageW(GetParent(h), WM_HSCROLL, TB_ENDTRACK as _, h as _);
            }
            return 0;
        }
        if kind == 2 && (m != WM_MOUSEMOVE || a & 1 != 0) && slider_pointer(h, m, b) {
            return 0;
        }
        if m == WM_NCDESTROY {
            if hot(h) {
                HOT.set(null_mut());
            }
            RemoveWindowSubclass(h, Some(watch), id);
            return DefSubclassProc(h, m, a, b);
        }
        if m == WM_MOUSEMOVE {
            if !hot(h) {
                HOT.set(h);
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                refresh(h);
            }
        } else if m == WM_MOUSELEAVE {
            if hot(h) {
                HOT.set(null_mut())
            }
            refresh(h);
        }
        if (kind == 3 || kind == 4)
            && let Some(r) = grid::dispatch(h, m, a, b, kind == 4)
        {
            return r;
        }
        if kind == 1 || kind == 2 {
            if m == WM_PAINT {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                field(h, kind, dc);
                EndPaint(h, &ps);
                return 0;
            }
            if m == WM_PRINTCLIENT || m == WM_PRINT && a != 0 {
                field(h, kind, a as _);
                return 0;
            }
            if matches!(
                m,
                WM_SETFOCUS | WM_KILLFOCUS | WM_KEYDOWN | WM_LBUTTONUP | CB_SETCURSEL | TBM_SETPOS
            ) {
                refresh(h);
            }
        }
        DefSubclassProc(h, m, a, b)
    }
}
pub fn skin(h: HWND) {
    unsafe {
        let kind = match class(h).to_lowercase().as_str() {
            "combobox" => 1,
            "msctls_trackbar32" => 2,
            "listbox" => 3,
            _ if GetDlgCtrlID(h) == 45 => 4,
            _ => 0,
        };
        SetWindowTheme(h, w!("DarkMode_Explorer"), null());
        SetWindowSubclass(h, Some(watch), 1, kind);
    }
}

#[cfg(test)]
mod slider_tests {
    use super::*;
    #[test]
    fn scaled_rail_and_signed_drag_coordinates() {
        for dpi in [96, 144, 288] {
            for max in [7, 100, 200, 1000000] {
                let rail = Rail::new(393 * dpi / 96, 28 * dpi / 96, max);
                assert_eq!(rail.value(-200), 0);
                assert_eq!(rail.value(5000), max);
                for x in rail.start..=rail.start + rail.span {
                    let value = rail.value(x);
                    assert!(value <= max && value >= 0);
                    if max >= rail.span {
                        assert_eq!(rail.pixel(value), x)
                    } else {
                        assert_eq!(rail.value(rail.pixel(value)), value)
                    }
                }
            }
        }
    }
}
