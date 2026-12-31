use crate::{desktop::wide, library::*};
use anyhow::{Result, ensure};
use std::{process::Command, ptr::null};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
pub const ACTION: u32 = WM_APP + 42;
pub const RELOAD: usize = 1;
pub const PAUSE: usize = 2;
pub const RESUME: usize = 3;
pub const QUIT: usize = 4;
/// A confirmed desktop shutdown is owned by the requesting manager, not by
/// the host's early WM_CLOSE. The host must finish teardown before that manager
/// closes. Old tray/CLI QUIT messages retain their original behavior.
pub const QUIT_WAIT: isize = 0x534d4c51;
fn host_present(name: &[u16]) -> Result<bool> {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if h.is_null() {
            ensure!(
                GetLastError() == ERROR_FILE_NOT_FOUND,
                "Cannot verify wallpaper host ownership"
            );
            Ok(false)
        } else {
            CloseHandle(h);
            Ok(true)
        }
    }
}

/// Verify, retain and wait on the exact host process. This is intentionally
/// not a process kill or a wait based only on a queued Win32 message.
/// The role lookup uses the current installed or isolated application role. A startup
/// reservation with no HWND must become ready or disappear before success.
pub fn shutdown_confirmed(timeout: std::time::Duration) -> Result<()> {
    shutdown_role_confirmed(
        &class_name(),
        || {
            use std::os::windows::fs::MetadataExt;
            let path = crate::library::binary("smiley-host");
            let m = std::fs::symlink_metadata(&path)?;
            ensure!(
                m.is_file() && m.file_attributes() & 0x400 == 0,
                "Wallpaper host executable is redirected"
            );
            let actual = path.canonicalize()?;
            ensure!(
                actual.parent() == std::env::current_exe()?.canonicalize()?.parent(),
                "Wallpaper host escaped its version folder"
            );
            Ok(actual)
        },
        timeout,
    )
}
fn shutdown_role_confirmed(
    name: &[u16],
    expected_binary: impl Fn() -> Result<std::path::PathBuf>,
    timeout: std::time::Duration,
) -> Result<()> {
    use std::{
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        path::PathBuf,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Threading::*;
    let start = Instant::now();
    let remaining = || timeout.saturating_sub(start.elapsed());
    let mut requested = false;
    loop {
        let h = unsafe { FindWindowW(name.as_ptr(), null()) };
        if h.is_null() {
            // Once our exact local process has exited, its handles are gone. An
            // unrelated desktop/session may still hold the named presence object;
            // its host is not ours to stop or wait for. Before identifying a host,
            // however, the presence object is an ambiguous startup reservation.
            if requested || !host_present(name)? {
                return Ok(());
            }
        } else {
            // Do not send a second QUIT to a host that appeared after the
            // acknowledged process was stopped. A new owner needs review.
            ensure!(
                !requested,
                "A wallpaper host became active again. Try SHUTDOWN again."
            );
            let pid = crate::desktop::pid(h);
            ensure!(pid != 0, "Cannot identify wallpaper host");
            let raw = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    pid,
                )
            };
            ensure!(!raw.is_null(), "Cannot wait for wallpaper host");
            let process = unsafe { OwnedHandle::from_raw_handle(raw) };
            let mut image = vec![0u16; 32768];
            let mut len = image.len() as u32;
            ensure!(
                unsafe {
                    QueryFullProcessImageNameW(
                        process.as_raw_handle(),
                        0,
                        image.as_mut_ptr(),
                        &mut len,
                    )
                } != 0,
                "Cannot verify wallpaper host executable"
            );
            let actual =
                PathBuf::from(String::from_utf16(&image[..len as usize])?).canonicalize()?;
            let expected = expected_binary()?;
            ensure!(
                actual == expected,
                "Wallpaper host executable mismatch; no shutdown was sent"
            );
            ensure!(
                crate::desktop::pid(h) == pid && unsafe { FindWindowW(name.as_ptr(), null()) } == h,
                "Wallpaper host changed before shutdown"
            );
            ensure!(
                unsafe { PostMessageW(h, ACTION, QUIT, QUIT_WAIT) } != 0,
                "Wallpaper host did not accept shutdown"
            );
            requested = true;
            let ms = remaining().as_millis().min(u32::MAX as u128 - 1) as u32;
            ensure!(
                unsafe { WaitForSingleObject(process.as_raw_handle(), ms) } == WAIT_OBJECT_0,
                "Wallpaper host did not finish shutting down. No process was forcibly terminated; try SHUTDOWN again."
            );
            continue;
        }
        ensure!(
            !remaining().is_zero(),
            "Wallpaper host is still stopping or starting. Try SHUTDOWN again."
        );
        std::thread::sleep(Duration::from_millis(25).min(remaining()));
    }
}

/// Refresh a running host only. The caller did not request desktop playback,
/// so a host disappearing during this operation is not permission to spawn it.
pub fn refresh_existing_host() -> Result<()> {
    let h = host();
    if !h.is_null() {
        ensure!(
            unsafe { PostMessageW(h, ACTION, RELOAD, 0) } != 0,
            "Host did not accept refresh"
        );
    }
    Ok(())
}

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
#[cfg(test)]
mod shutdown_tests {
    use super::*;
    use std::time::Duration;
    use windows_sys::Win32::System::Threading::*;
    #[test]
    fn offline_and_reserved_startup_timeout_do_not_close_foreign_roles() {
        let name = wide(&format!(
            "Local\\Smiley.QA.Shutdown.{}.{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let path = std::env::current_exe().unwrap();
        assert!(
            shutdown_role_confirmed(
                &name,
                || Ok(path.canonicalize()?),
                Duration::from_millis(15)
            )
            .is_ok()
        );
        unsafe {
            let mutex = CreateMutexW(null(), 0, name.as_ptr());
            assert!(!mutex.is_null());
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            assert!(
                shutdown_role_confirmed(
                    &name,
                    || Ok(path.canonicalize()?),
                    Duration::from_millis(40)
                )
                .is_err()
            );
            assert!(
                host_present(&name).unwrap(),
                "caller-owned role must remain"
            );
            CloseHandle(mutex);
        }
        assert!(
            shutdown_role_confirmed(
                &name,
                || Ok(path.canonicalize()?),
                Duration::from_millis(15)
            )
            .is_ok()
        );
    }
}
