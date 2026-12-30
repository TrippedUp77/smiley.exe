use crate::{desktop::wide, library::*};
use anyhow::{Result, ensure};
use std::{process::Command, ptr::null};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
pub const ACTION: u32 = WM_APP + 42;
pub const RELOAD: usize = 1;
pub const PAUSE: usize = 2;
pub const RESUME: usize = 3;
pub const QUIT: usize = 4;
pub const REQUEST_EXIT: usize = 9;
pub const CONFIRM_EXIT: u32 = WM_APP + 81;
pub const OPEN: usize = 5;
pub const TOGGLE: usize = 6;
pub fn class_name() -> Vec<u16> {
    let mut s = String::from("Smiley.Host.1");
    if std::env::var_os("SMILEY_HOME").is_some() {
        s.push_str(".Lab")
    }
    wide(&s)
}
pub fn host() -> HWND {
    unsafe { FindWindowW(class_name().as_ptr(), null()) }
}
pub fn send(action: usize) -> Result<()> {
    let h = host();
    if h.is_null() {
        ensure!(action == RELOAD || action == RESUME, "Host is offline");
        Command::new(binary("smiley-host")).spawn()?;
    } else {
        ensure!(
            unsafe { PostMessageW(h, ACTION, action, 0) } != 0,
            "Host did not accept command"
        )
    }
    Ok(())
}
pub fn ui_name() -> Vec<u16> {
    wide(if std::env::var_os("SMILEY_HOME").is_some() {
        "Smiley.Library.1.Lab"
    } else {
        "Smiley.Library.1"
    })
}
pub fn open_ui() {
    show_library(false);
}
// Use the observed HWND rather than searching twice. Post the request before
// attempting activation; the primary may still be importing on its UI thread.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // HWND is an opaque Win32 handle.
pub fn deliver_library_request(h: HWND, confirm: bool) -> Result<()> {
    unsafe {
        ensure!(!h.is_null(), "Library window is not available");
        if confirm {
            ensure!(
                PostMessageW(h, CONFIRM_EXIT, 0, 0) != 0,
                "Library did not accept the Exit request"
            );
        }
        let shown = ShowWindowAsync(h, SW_RESTORE) != 0;
        SetForegroundWindow(h);
        ensure!(confirm || shown, "Library could not be shown");
        Ok(())
    }
}

pub fn show_library(confirm: bool) {
    let result = unsafe {
        let h = FindWindowW(ui_name().as_ptr(), null());
        if h.is_null() {
            let mut cmd = Command::new(binary("Smiley"));
            if confirm {
                cmd.arg("--confirm-exit");
            }
            cmd.spawn().map(|_| ()).map_err(anyhow::Error::from)
        } else {
            deliver_library_request(h, confirm)
        }
    };
    if let Err(e) = result {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(&format!(
                    "Cannot reach the Smiley library: {e:#}. Try again."
                ))
                .as_ptr(),
                wide("Smiley").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

// One-shot acknowledgement for destructive library edits only. No idle polling.
fn reload_name(token: isize) -> Vec<u16> {
    wide(&format!(r"Local\Smiley.Reload.{token:x}"))
}
pub fn confirm_reload(token: isize) {
    use windows_sys::Win32::System::Threading::*;
    if token != 0 {
        unsafe {
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, reload_name(token).as_ptr());
            if !event.is_null() {
                SetEvent(event);
                CloseHandle(event);
            }
        }
    }
}
pub(crate) fn wait_for_reload() -> Result<()> {
    use windows_sys::Win32::System::Threading::*;
    let h = host();
    if h.is_null() {
        return Ok(());
    }
    let token = (std::time::UNIX_EPOCH.elapsed()?.as_nanos() as isize) | 1;
    unsafe {
        let event = CreateEventW(null(), 0, 0, reload_name(token).as_ptr());
        ensure!(!event.is_null(), "Cannot prepare the playback check");
        let ok = GetLastError() != ERROR_ALREADY_EXISTS
            && PostMessageW(h, ACTION, RELOAD, token) != 0
            && WaitForSingleObject(event, 6000) == WAIT_OBJECT_0;
        CloseHandle(event);
        ensure!(
            ok,
            "Smiley could not confirm the player was released. Exit the tray host and try again."
        );
    }
    Ok(())
}
pub const APPLY: usize = 8;
pub const REFRESH_STATUS: u32 = WM_APP + 74;
pub const APPLIED: u32 = WM_APP + 75;
// APPLIED acknowledges an accepted selection, not necessarily visible playback.
// Zero preserves compatibility with earlier hosts for a successfully attached player.
pub const APPLIED_PLAYING: usize = 0;
pub const APPLIED_DEFERRED: usize = 1;
pub const PLAY_CONFIRMED: u32 = WM_APP + 85;
pub const READY: u32 = WM_APP + 76;
pub fn apply_confirmed(token: isize) -> Result<()> {
    let h = host();
    if h.is_null() {
        Command::new(binary("smiley-host"))
            .arg("--apply")
            .arg(token.to_string())
            .spawn()?;
    } else {
        ensure!(
            unsafe { PostMessageW(h, ACTION, APPLY, token) } != 0,
            "Host did not accept wallpaper"
        );
    }
    Ok(())
}
pub fn media_ready() {
    unsafe {
        let h = host();
        if !h.is_null() {
            PostMessageW(h, READY, std::process::id() as usize, 0);
        }
    }
}
