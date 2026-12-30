use crate::desktop::*;
use anyhow::{Context, Result, bail, ensure};
use std::{
    path::Path,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::{JobObjects::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PointerMode {
    None,
    Move,
    MoveAndClick,
}
impl PointerMode {
    pub fn listen(self, policy: u8, paused: bool, placed: bool) -> bool {
        self != Self::None && policy != 2 && !paused && placed
    }
    pub fn for_backend(kind: &str, native_clicks: bool) -> Self {
        match kind {
            "Web" => Self::MoveAndClick,
            "Native" if native_clicks => Self::MoveAndClick,
            "Native" => Self::Move,
            _ => Self::None,
        }
    }
}

pub struct Player {
    job: HANDLE,
    pub process: HANDLE,
    pub id: u32,
    pub window: HWND,
    pub pointer_mode: PointerMode,
    pub started: Instant,
}
impl Drop for Player {
    fn drop(&mut self) {
        self.shutdown();
    }
}
impl Player {
    pub fn shutdown(&mut self) -> bool {
        unsafe {
            if self.process.is_null() && self.job.is_null() {
                return true;
            }
            if !self.window.is_null() && pid(self.window) == self.id {
                PostMessageW(self.window, WM_CLOSE, 0, 0);
                WaitForSingleObject(self.process, 550);
            }
            if !self.job.is_null() {
                CloseHandle(self.job);
                self.job = null_mut();
            }
            if self.process.is_null() {
                return true;
            }
            let stopped = WaitForSingleObject(self.process, 2000) == WAIT_OBJECT_0;
            CloseHandle(self.process);
            self.process = null_mut();
            stopped
        }
    }
    pub fn launch(exe: &Path, args: &str, dir: &Path, pointer_mode: PointerMode) -> Result<Self> {
        unsafe {
            let started = Instant::now();
            let path = exe.to_str().context("Invalid executable path")?;
            ensure!(
                exe.is_absolute() && exe.is_file() && !args.contains('\0'),
                "Executable unavailable"
            );
            let mut cmd = wide(&format!("\"{path}\" {args}"));
            let job = CreateJobObjectW(null(), null());
            ensure!(!job.is_null(), "Cannot create player job");
            let mut player = Self {
                job,
                process: null_mut(),
                id: 0,
                window: null_mut(),
                pointer_mode,
                started,
            };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            ensure!(
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as _,
                    size_of_val(&limits) as _
                ) != 0,
                "Cannot secure player job"
            );
            let si = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as _,
                dwFlags: STARTF_USESHOWWINDOW,
                wShowWindow: SW_SHOWNOACTIVATE as _,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            ensure!(
                CreateProcessW(
                    wide(path).as_ptr(),
                    cmd.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    CREATE_SUSPENDED | CREATE_NO_WINDOW,
                    null(),
                    wide(dir.to_str().context("Invalid working directory")?).as_ptr(),
                    &si,
                    &mut pi
                ) != 0,
                "Launch failed: {}",
                std::io::Error::last_os_error()
            );
            player.process = pi.hProcess;
            player.id = pi.dwProcessId;
            let ok = AssignProcessToJobObject(job, pi.hProcess) != 0
                && ResumeThread(pi.hThread) != u32::MAX;
            CloseHandle(pi.hThread);
            if !ok {
                TerminateProcess(pi.hProcess, 1);
                bail!("Could not supervise player")
            }
            Ok(player)
        }
    }
    pub fn find(&mut self) -> Result<bool> {
        unsafe {
            ensure!(
                WaitForSingleObject(self.process, 0) == WAIT_TIMEOUT,
                "Player exited"
            );
            if !self.window.is_null() {
                ensure!(
                    IsWindow(self.window) != 0 && pid(self.window) == self.id,
                    "Player window lost"
                );
                return Ok(true);
            }
            for h in windows() {
                if pid(h) == self.id
                    && IsWindowVisible(h) != 0
                    && GetWindow(h, GW_OWNER).is_null()
                    && class(h) != "ConsoleWindowClass"
                {
                    // DXGI and GUI frameworks may create temporary top-level helper windows.
                    let r = rect(h);
                    if (r.right - r.left < 32 || r.bottom - r.top < 32)
                        && !class(h).starts_with("Smiley.")
                    {
                        continue;
                    }
                    self.window = h;
                    return Ok(true);
                }
            }
            ensure!(
                self.started.elapsed() < Duration::from_secs(15),
                "No player window in 15 seconds"
            );
            Ok(false)
        }
    }
    pub fn pointer(&self, mut p: POINT, down: bool) {
        unsafe {
            if self.pointer_mode == PointerMode::None
                || self.window.is_null()
                || pid(self.window) != self.id
                || ScreenToClient(self.window, &mut p) == 0
            {
                return;
            }
            let mut r = RECT::default();
            GetClientRect(self.window, &mut r);
            if p.x < 0 || p.y < 0 || p.x >= r.right || p.y >= r.bottom {
                return;
            }
            let pos = (p.x | (p.y << 16)) as isize;
            PostMessageW(self.window, WM_MOUSEMOVE, 0, pos);
            if self.pointer_mode == PointerMode::MoveAndClick && down {
                PostMessageW(self.window, WM_LBUTTONDOWN, 1, pos);
                PostMessageW(self.window, WM_LBUTTONUP, 0, pos);
            }
        }
    }
}
pub fn selftest() -> Result<()> {
    let d = desktop(true)?;
    let r = monitors()[0].1;
    let exe = std::env::current_exe()?;
    let mut player = Player::launch(&exe, "fixture", exe.parent().unwrap(), PointerMode::Move)?;
    while !player.find()? {
        thread::sleep(Duration::from_millis(30))
    }
    attach(player.window, d, r)?;
    thread::sleep(Duration::from_millis(300));
    let a = rect(player.window);
    ensure!(
        (a.left, a.top, a.right, a.bottom) == (r.left, r.top, r.right, r.bottom),
        "Incorrect player geometry: {},{} {}x{}",
        a.left,
        a.top,
        a.right,
        a.bottom
    );
    println!(
        "Attached fixture PID {} at {}x{} under {:?} in {:?} including 300ms settle",
        player.id,
        a.right - a.left,
        a.bottom - a.top,
        d,
        player.started.elapsed()
    );
    Ok(())
}
pub fn fixture() {
    unsafe {
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Smiley test"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            64,
            64,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        let mut m = MSG::default();
        while IsWindow(h) != 0 && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
}
