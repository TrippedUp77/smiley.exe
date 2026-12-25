use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
thread_local! {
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
            let mut thumb = RECT::default();
            SendMessageW(h, TBM_GETTHUMBRECT, 0, &mut thumb as *mut _ as _);
            let center = (thumb.left + thumb.right) / 2;
            let y = r.bottom / 2;
            fill(dc, rect_xy(s(6), y - s(2), r.right - s(12), s(4)), LINE);
            fill(
                dc,
                rect_xy(s(6), y - s(2), (center - s(6)).max(0), s(4)),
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
unsafe extern "system" fn watch(
    h: HWND,
    m: u32,
    a: usize,
    b: isize,
    id: usize,
    kind: usize,
) -> isize {
    unsafe {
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
