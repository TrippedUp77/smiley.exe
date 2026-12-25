#![windows_subsystem = "windows"]
use smiley::{art::*, library::*};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
thread_local! {static IMAGE:RefCell<Option<Picture>>=const{RefCell::new(None)};}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    unsafe {
        match m {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
            WM_NCHITTEST => HTTRANSPARENT as _,
            WM_WINDOWPOSCHANGING if b != 0 => {
                smiley::desktop::constrain_raised_order(h, &mut *(b as *mut WINDOWPOS));
                DefWindowProcW(h, m, a, b)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                IMAGE.with_borrow(|pic| {
                    if let Some(pic) = pic {
                        pic.draw(dc, 0, 0, r.right, r.bottom)
                    }
                });
                EndPaint(h, &ps);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, m, a, b),
        }
    }
}
fn main() -> anyhow::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _g = GraphicsToken::start();
        let item = Item::load(&std::env::args().nth(1).unwrap_or_default())?;
        anyhow::ensure!(item.backend() == "Image", "Invalid type");
        let pic =
            Picture::load(&item.entry, 0).ok_or_else(|| anyhow::anyhow!("Unreadable image"))?;
        IMAGE.replace(Some(pic));
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: Some(proc),
            lpszClassName: w!("Smiley.Picture"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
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
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
        IMAGE.replace(None);
        Ok(())
    }
}
