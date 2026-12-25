// Win32 HWND and HDC values are opaque OS handles. No pointee is read by Rust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
use anyhow::{Result, bail, ensure};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn class(h: HWND) -> String {
    let mut buf = [0; 128];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 128) };
    String::from_utf16_lossy(&buf[..n as usize])
}
pub fn pid(h: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(h, &mut id) };
    id
}
pub fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) };
    r
}
pub fn monitors() -> Vec<(String, RECT, RECT)> {
    unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, p: isize) -> i32 {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
            if GetMonitorInfoW(h, &mut info.monitorInfo) != 0 {
                let name = String::from_utf16_lossy(&info.szDevice)
                    .trim_end_matches('\0')
                    .to_owned();
                (*(p as *mut Vec<(String, RECT, RECT)>)).push((
                    name,
                    info.monitorInfo.rcMonitor,
                    info.monitorInfo.rcWork,
                ));
            }
            1
        }
    }
    let mut list = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), &mut list as *mut _ as _) };
    list
}
pub fn windows() -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, p: isize) -> i32 {
        unsafe { (*(p as *mut Vec<HWND>)).push(h) };
        1
    }
    let mut list = Vec::new();
    unsafe { EnumWindows(Some(add), &mut list as *mut _ as _) };
    list
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desktop {
    pub parent: HWND,
    pub after: HWND,
    pub shell: HWND,
}
pub fn desktop(spawn: bool) -> Result<Desktop> {
    unsafe {
        let shell = GetShellWindow();
        ensure!(!shell.is_null(), "Waiting for Explorer");
        let owner = pid(shell);
        if spawn {
            let mut value = 0;
            SendMessageTimeoutW(shell, 0x052c, 0xd, 1, SMTO_ABORTIFHUNG, 800, &mut value);
        }
        for h in windows() {
            if pid(h) != owner {
                continue;
            }
            let view = FindWindowExW(h, null_mut(), w!("SHELLDLL_DefView"), null());
            if view.is_null() {
                continue;
            }
            // Raised desktop: the layered icon view and wallpaper are siblings.
            if h == shell
                && (!FindWindowExW(h, null_mut(), w!("WorkerW"), null()).is_null()
                    || GetWindowLongW(view, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0)
            {
                return Ok(Desktop {
                    parent: h,
                    after: view,
                    shell,
                });
            }
            let worker = FindWindowExW(null_mut(), h, w!("WorkerW"), null());
            if !worker.is_null() && pid(worker) == owner {
                return Ok(Desktop {
                    parent: worker,
                    after: HWND_TOP,
                    shell,
                });
            }
        }
        bail!("Explorer wallpaper layer unavailable")
    }
}
pub fn attach(h: HWND, d: Desktop, r: RECT) -> Result<()> {
    unsafe {
        ensure!(
            IsWindow(h) != 0 && IsWindow(d.parent) != 0,
            "Desktop changed during attach"
        );
        let style = (GetWindowLongW(h, GWL_STYLE) as u32
            & !(WS_POPUP
                | WS_CAPTION
                | WS_THICKFRAME
                | WS_SYSMENU
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX))
            | WS_CHILD;
        let mut ex = (GetWindowLongW(h, GWL_EXSTYLE) as u32
            & !(WS_EX_APPWINDOW | WS_EX_TOPMOST | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE))
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW;
        if !d.after.is_null() {
            ex |= WS_EX_LAYERED;
        }
        SetWindowLongW(h, GWL_STYLE, style as _);
        SetWindowLongW(h, GWL_EXSTYLE, ex as _);
        if ex & WS_EX_LAYERED != 0 {
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        }
        if GetParent(h) != d.parent {
            SetParent(h, d.parent);
        }
        ensure!(
            GetParent(h) == d.parent,
            "SetParent failed ({})",
            std::io::Error::last_os_error()
        );
        let mut p = POINT {
            x: r.left,
            y: r.top,
        };
        ScreenToClient(d.parent, &mut p);
        ensure!(
            SetWindowPos(
                h,
                d.after,
                p.x,
                p.y,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS
            ) != 0,
            "Placement failed"
        );
        Ok(())
    }
}
// Win32 lists children in descending Z-order. On a raised desktop, the icon
// view must always precede our wallpaper. Do not alter Explorer windows.
pub fn repair_order(h: HWND, d: Desktop) {
    unsafe {
        if d.after.is_null() || GetParent(h) != d.parent || GetParent(d.after) != d.parent {
            return;
        }
        let mut above = GetWindow(h, GW_HWNDPREV);
        for _ in 0..128 {
            if above == d.after {
                return;
            }
            if above.is_null() {
                break;
            }
            above = GetWindow(above, GW_HWNDPREV);
        }
        SetWindowPos(
            h,
            d.after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        );
    }
}
// Our own rendered child windows must never promote themselves over the
// shell's icon view. This runs only for actual Z-order changes, not frames.
pub fn constrain_raised_order(h: HWND, pos: &mut WINDOWPOS) {
    unsafe {
        if pos.flags & SWP_NOZORDER != 0 {
            return;
        }
        let shell = GetShellWindow();
        if shell.is_null() || GetParent(h) != shell {
            return;
        }
        let view = FindWindowExW(shell, null_mut(), w!("SHELLDLL_DefView"), null());
        if !view.is_null()
            && (GetWindowLongW(view, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0
                || !FindWindowExW(shell, null_mut(), w!("WorkerW"), null()).is_null())
        {
            pos.hwndInsertAfter = view;
            pos.flags |= SWP_NOACTIVATE;
        }
    }
}
pub fn covered(r: RECT, work: RECT) -> bool {
    unsafe {
        let remaining = CreateRectRgnIndirect(&work);
        if remaining.is_null() {
            return false;
        }
        let mut hidden = false;
        for h in windows() {
            if h == GetShellWindow() {
                break;
            }
            if IsWindowVisible(h) == 0
                || IsIconic(h) != 0
                || GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_TRANSPARENT | WS_EX_LAYERED) != 0
            {
                continue;
            }
            if matches!(
                class(h).as_str(),
                "WorkerW" | "Progman" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                continue;
            }
            let mut cloak = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, &mut cloak as *mut _ as _, 4);
            if cloak != 0 {
                continue;
            }
            let mut a = rect(h);
            DwmGetWindowAttribute(
                h,
                DWMWA_EXTENDED_FRAME_BOUNDS as _,
                &mut a as *mut _ as _,
                size_of::<RECT>() as _,
            );
            if a.right <= r.left || a.bottom <= r.top || a.left >= r.right || a.top >= r.bottom {
                continue;
            }
            let cut = CreateRectRgnIndirect(&a);
            let result = CombineRgn(remaining, remaining, cut, RGN_DIFF);
            DeleteObject(cut);
            if result == NULLREGION {
                hidden = true;
                break;
            }
        }
        DeleteObject(remaining);
        hidden
    }
}
pub fn describe() -> String {
    unsafe {
        let mut s = format!("Desktop {:?}\n", desktop(false));
        for (name, r, _) in monitors() {
            s += &format!(
                "{name} {}x{} at {},{}\n",
                r.right - r.left,
                r.bottom - r.top,
                r.left,
                r.top
            )
        }
        for h in windows() {
            if !matches!(class(h).as_str(), "WorkerW" | "Progman") {
                continue;
            }
            let mut j = h;
            loop {
                let a = rect(j);
                s += &format!(
                    "{j:?} {} pid={} ex={:x} [{},{} - {},{}]\n",
                    class(j),
                    pid(j),
                    GetWindowLongW(j, GWL_EXSTYLE),
                    a.left,
                    a.top,
                    a.right,
                    a.bottom
                );
                j = FindWindowExW(h, if j == h { null_mut() } else { j }, null(), null());
                if j.is_null() {
                    break;
                }
            }
        }
        s
    }
}
