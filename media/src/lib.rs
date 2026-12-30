// Win32 HWND and HDC values are opaque OS handles. No pointee is read by Rust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
use anyhow::{Result, ensure};
use smiley::library::*;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub const UPDATE: u32 = WM_APP + 30;
pub const PREFERENCES_RETRY: usize = 2;
pub fn preference_retry_timer(h: HWND, delay: Option<u32>) {
    unsafe {
        if let Some(ms) = delay {
            SetTimer(h, PREFERENCES_RETRY, ms, None);
        } else {
            KillTimer(h, PREFERENCES_RETRY);
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    unsafe {
        match m {
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
            WM_NCHITTEST => HTTRANSPARENT as _,
            WM_WINDOWPOSCHANGING if b != 0 => {
                smiley::desktop::constrain_raised_order(h, &mut *(b as *mut WINDOWPOS));
                DefWindowProcW(h, m, a, b)
            }
            WM_SIZE | WM_SHOWWINDOW => {
                PostMessageW(h, UPDATE, 0, 0);
                DefWindowProcW(h, m, a, b)
            }
            _ => DefWindowProcW(h, m, a, b),
        }
    }
}
pub fn create(kind: &str) -> Result<(HWND, Item)> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let item = Item::load(&std::env::args().nth(1).unwrap_or_default())?;
        ensure!(item.backend() == kind, "Wrong player");
        item.authorized(&Config::load()?)?;
        let wc = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: Some(proc),
            lpszClassName: w!("Smiley.Media"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            wc.lpszClassName,
            w!("Smiley"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        ensure!(!h.is_null(), "Media window creation failed");
        Ok((h, item))
    }
}
pub fn pump(h: HWND, mut event: impl FnMut(&MSG) -> Result<()>) -> Result<()> {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == h {
                event(&msg)?
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
pub fn finish(result: Result<()>, log: &str) {
    if let Err(e) = result {
        let _ = save(log, format!("{e:#}").as_bytes());
    }
    unsafe { CoUninitialize() }
}
