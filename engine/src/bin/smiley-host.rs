#![windows_subsystem = "windows"]
use anyhow::{Context, Result, ensure};
use smiley::{
    control::*,
    desktop::*,
    library::*,
    player::{Player, PointerMode},
    properties::{CHANGE, CHANGED},
};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::*, Power::*, RemoteDesktop::*,
            SystemServices::GUID_CONSOLE_DISPLAY_STATE, Threading::*,
        },
        UI::{Accessibility::*, HiDpi::*, Input::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const TRAY: u32 = WM_APP + 1;
const TRAY_EVENT: u32 = WM_APP + 4;
const CHECK: u32 = WM_APP + 2;
const POWER: u32 = WM_APP + 3;
const UPDATE_TIMER: usize = 8;
const TRAY_RETRY: usize = 9;
const UPDATE_HOUR_MS: u32 = 3_600_000;
const STATUS_RETRY_INITIAL_MS: u32 = 250;
const STATUS_RETRY_MAX_MS: u32 = 30_000;

fn write_status(s: &str) -> Result<()> {
    let dir = home();
    std::fs::create_dir_all(&dir)?;
    smiley::installation::atomic_write(&dir.join("status.txt"), s.as_bytes())
}
fn start_silent_check() {
    // Only installed Smiley copies participate. This is the existing Win32
    // manager binary in a short-lived, no-window mode, never a resident service.
    if std::env::var_os("SMILEY_HOME").is_some() {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let expected = std::path::PathBuf::from(local)
        .join("Programs")
        .join("Smiley")
        .join(env!("CARGO_PKG_VERSION"))
        .join("smiley-host.exe");
    let Some(actual) = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
    else {
        return;
    };
    if expected.canonicalize().ok().as_ref() != Some(&actual) {
        return;
    }
    // One short-lived worker. Exiting the host cannot orphan an updater process.
    let _ = std::thread::Builder::new().spawn(|| {
        let _ = smiley::updates::check_silent();
        smiley::updates::notify_manager();
    });
}

thread_local! {
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    static HOST: Cell<HWND> = const { Cell::new(null_mut()) };
    static LAYERS: Cell<(HWND, HWND, HWND)> = const { Cell::new((null_mut(), null_mut(), null_mut())) };
}

unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    kind: u32,
    hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if kind == EVENT_OBJECT_REORDER {
        let (parent, icon, wallpaper) = LAYERS.get();
        if hwnd.is_null() || ![parent, icon, wallpaper].contains(&hwnd) {
            return;
        }
    }
    HOST.with(|h| unsafe {
        PostMessageW(h.get(), CHECK, 0, 0);
    });
}
fn should_exit(message: u32, wparam: usize) -> bool {
    message == WM_CLOSE || (message == WM_ENDSESSION && wparam != 0)
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    unsafe {
        match m {
            // Explorer can deliver callbacks directly to this window procedure.
            // Defer work until the host owns the message loop again.
            TRAY => {
                PostMessageW(h, TRAY_EVENT, a, b);
                0
            }
            id if id != 0 && id == TASKBAR.get() => {
                PostMessageW(h, id, 0, 0);
                0
            }
            WM_POWERBROADCAST => {
                let state = match a as u32 {
                    PBT_POWERSETTINGCHANGE if b != 0 => {
                        let v = &*(b as *const POWERBROADCAST_SETTING);
                        if v.DataLength == 4 && v.Data[0] == 0 {
                            1
                        } else {
                            2
                        }
                    }
                    PBT_APMSUSPEND => 3,
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => 4,
                    _ => 0,
                };
                PostMessageW(h, POWER, state, 0);
                1
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
                PostMessageW(h, CHECK, 1, 0);
                0
            }
            WM_WTSSESSION_CHANGE => {
                PostMessageW(
                    h,
                    POWER,
                    if a as u32 == WTS_SESSION_LOCK {
                        5
                    } else if a as u32 == WTS_SESSION_UNLOCK {
                        6
                    } else {
                        0
                    },
                    0,
                );
                0
            }
            WM_CLOSE | WM_ENDSESSION if should_exit(m, a) => {
                PostQuitMessage(0);
                0
            }
            WM_ENDSESSION => 0, // A cancelled Windows shutdown is not an exit.
            _ => DefWindowProcW(h, m, a, b),
        }
    }
}
fn tray(h: HWND, add: bool) -> bool {
    unsafe {
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(GetModuleHandleW(null()), 101usize as _),
            ..Default::default()
        };
        let label = wide("smiley.exe  •  Wallpaper controls");
        icon.szTip[..label.len()].copy_from_slice(&label);
        Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &icon) != 0
            || (add && Shell_NotifyIconW(NIM_MODIFY, &icon) != 0)
    }
}
fn register_tray(h: HWND, attempt: u32) {
    unsafe {
        KillTimer(h, TRAY_RETRY);
        if !tray(h, true) && attempt < 6 {
            SetTimer(h, TRAY_RETRY, 250 << attempt, None);
        }
    }
}
fn menu(h: HWND, paused: bool) {
    unsafe {
        let menu = CreatePopupMenu();
        for (id, t) in [
            (OPEN, "&Open Smiley"),
            (TOGGLE, if paused { "&Resume" } else { "&Pause" }),
            (REQUEST_EXIT, "E&xit"),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(t).as_ptr());
        }
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        // Windows requires foreground ownership for a user-invoked tray menu to dismiss.
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            h,
            null(),
        );
        if id != 0 {
            PostMessageW(h, ACTION, id as _, 0);
        }
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
    }
}
#[derive(Default)]
struct Host {
    config: Config,
    player: Option<Player>,
    video: bool,
    placed: Option<(Desktop, [i32; 4])>,
    manual: bool,
    off: bool,
    sleep: bool,
    locked: bool,
    paused: bool,
    failures: u32,
    retry: Option<Instant>,
    status: String,
    status_retry: Option<Instant>,
    status_backoff_ms: u32,
    started: Option<Instant>,
    shell_requested: bool,
    last_point: Option<Instant>,
    settling: u32,
    request: isize,
    acknowledged: isize,
    switch: Option<isize>,
    last_played: String,
    ready: bool,
    config_loaded: bool,
    // Keep the token separate from request: an old live player must never
    // acknowledge an Apply whose new settings have not yet been read.
    config_retry: Option<(Instant, isize)>,
    config_backoff_ms: u32,
}
fn record_recent_at(path: &std::path::Path, id: &str) -> Result<()> {
    // Defaults are only valid when the history really does not exist. Never
    // overwrite a malformed, unreadable or non-regular history with a new list.
    let mut ids: Vec<String> = match std::fs::symlink_metadata(path) {
        Ok(_) => read_json(path).context("Cannot read recent.json; prior history preserved")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).context("Cannot inspect recent.json; prior history preserved"),
    };
    ensure!(
        ids.iter()
            .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
        "Invalid library IDs in recent.json; prior history preserved"
    );
    ids.retain(|s| s != id);
    ids.truncate(9999);
    ids.insert(0, id.into());
    smiley::installation::atomic_write(path, &serde_json::to_vec(&ids)?)
}
fn confirm_switch(id: &str, token: isize) {
    if !Config::load().is_ok_and(|c| c.selected == id) {
        return;
    }
    let _ = record_recent_at(&home().join("recent.json"), id);
    unsafe {
        let ui = FindWindowW(ui_name().as_ptr(), null());
        if !ui.is_null() {
            PostMessageW(ui, PLAY_CONFIRMED, 0, token);
        }
    }
}
impl Host {
    fn report(&mut self, s: String) {
        self.queue_status(s, Instant::now());
        self.flush_status();
    }
    fn queue_status(&mut self, s: String, now: Instant) {
        if s != self.status {
            // Only the latest real state is relevant; supersede a pending older
            // write without changing the underlying wallpaper lifecycle.
            self.status = s;
            self.status_retry = Some(now);
            self.status_backoff_ms = STATUS_RETRY_INITIAL_MS;
        }
    }
    fn try_status_write(
        &mut self,
        now: Instant,
        mut write: impl FnMut(&str) -> Result<()>,
    ) -> bool {
        if self.status_retry.is_none_or(|at| at > now) {
            return false;
        }
        if write(&self.status).is_ok() {
            self.status_retry = None;
            self.status_backoff_ms = 0;
            true
        } else {
            let delay = self.status_backoff_ms.max(STATUS_RETRY_INITIAL_MS);
            self.status_retry = Some(now + Duration::from_millis(delay.into()));
            self.status_backoff_ms = (delay * 2).min(STATUS_RETRY_MAX_MS);
            false
        }
    }
    fn flush_status(&mut self) {
        // The manager must only refresh after the committed status is visible.
        if self.try_status_write(Instant::now(), write_status) {
            unsafe {
                let ui = FindWindowW(ui_name().as_ptr(), null());
                if !ui.is_null() {
                    PostMessageW(ui, REFRESH_STATUS, 0, 0);
                }
            }
        }
    }
    fn wait_for_status(&self, now: Instant, lifecycle_wait: u32) -> u32 {
        // Reuse the existing host timer, but only shorten its deadline while
        // a real write is pending. An idle healthy host still waits INFINITE.
        self.status_retry.map_or(lifecycle_wait, |at| {
            let ms = at.saturating_duration_since(now).as_millis().max(1) as u32;
            lifecycle_wait.min(ms)
        })
    }
    fn acknowledge_applied(&mut self, outcome: usize) {
        let token = std::mem::take(&mut self.request);
        if token != 0 && token != self.acknowledged {
            self.acknowledged = token;
            unsafe {
                let ui = FindWindowW(ui_name().as_ptr(), null());
                if !ui.is_null() {
                    PostMessageW(ui, APPLIED, outcome, token);
                }
            }
        }
    }
    fn reload(&mut self, token: isize) -> bool {
        let result = if !self.config_loaded && token == 0 {
            // A fresh standalone host can legitimately start with no file.
            Config::load()
        } else {
            read_json(&home().join("settings.json"))
        };
        self.reload_config(result, token, Instant::now())
    }
    fn retry_due(&self, now: Instant) -> Option<isize> {
        self.config_retry
            .filter(|(at, _)| *at <= now)
            .map(|(_, token)| token)
    }
    fn wait_for_config(&self, now: Instant, wait: u32) -> u32 {
        self.config_retry.map_or(wait, |(at, _)| {
            wait.min(at.saturating_duration_since(now).as_millis().max(1) as u32)
        })
    }
    fn reload_config(&mut self, config: Result<Config>, token: isize, now: Instant) -> bool {
        self.request = 0;
        // Never confuse a failed read (e.g. a temporary sharing violation or
        // malformed JSON) with an intentional, valid empty selection.
        // The last accepted settings and player remain in service.
        let Ok(c) = config else {
            let delay = self.config_backoff_ms.max(250);
            self.config_retry = Some((now + Duration::from_millis(delay.into()), token));
            self.config_backoff_ms = (delay * 2).min(30_000);
            return false;
        };
        self.config_retry = None;
        self.config_backoff_ms = 0;
        self.config_loaded = true;
        let changed = self.config.screen != c.screen
            || self.config.selected != c.selected
            || self.config.trusted.contains(&c.selected) != c.trusted.contains(&c.selected);
        let released = !changed || self.stop();
        if c.selected.is_empty() {
            self.manual = false;
        }
        if self.config.selected != c.selected {
            self.switch = (token != 0 || !self.config.selected.is_empty()).then_some(token);
        } else if token != 0 && self.switch.is_some() {
            self.switch = Some(token);
        }
        self.config = c;
        self.failures = 0;
        self.retry = None;
        self.started = Some(now);
        if released {
            self.request = token;
        }
        released
    }
    fn stop(&mut self) -> bool {
        let released = self.player.take().is_none_or(|mut p| p.shutdown());
        self.placed = None;
        LAYERS.set((null_mut(), null_mut(), null_mut()));
        self.paused = false;
        self.settling = 0;
        released
    }
    fn sync(&mut self) -> Result<u32> {
        if !self.config_loaded {
            self.report("Waiting to read settings; retrying".into());
            return Ok(INFINITE);
        }
        let cfg = &self.config;
        if cfg.selected.is_empty() {
            self.stop();
            self.report("Idle • choose a wallpaper".into());
            return Ok(INFINITE);
        }
        let screens = monitors();
        let Some((_, r, work)) = screens
            .iter()
            .find(|m| cfg.screen.is_empty() || m.0 == cfg.screen)
        else {
            self.stop();
            self.report("Waiting for selected display".into());
            return Ok(5000);
        };
        let paused = self.manual
            || self.off
            || self.sleep
            || self.locked
            || if cfg.fullscreen != 0 && fullscreen(*r) {
                cfg.fullscreen == 1
            } else {
                !cfg.always && covered(*r, *work)
            };
        if paused && (cfg.stop || self.player.is_none()) {
            // An intentional pause must not suppress the selection acknowledgement.
            // Validate the exact package before acknowledging a deferred selection,
            // but leave the player stopped until playback is permitted.
            let pending = self.request != 0;
            if pending {
                Item::load(&cfg.selected)?.authorized(cfg)?;
            }
            let released = self.stop();
            if pending {
                ensure!(released, "Could not release the previous player");
            }
            self.report("Paused • player stopped".into());
            self.acknowledge_applied(APPLIED_DEFERRED);
            return Ok(3000);
        }
        let ctx = desktop(!self.shell_requested);
        self.shell_requested = true;
        let Ok(d) = ctx else {
            self.stop();
            self.shell_requested = false;
            self.report("Waiting for Explorer".into());
            return Ok(3000);
        };
        if self.player.is_none() {
            if self.failures >= 4 {
                return Ok(INFINITE);
            }
            if let Some(t) = self.retry
                && t > Instant::now()
            {
                return Ok((t - Instant::now()).as_millis().max(1) as u32);
            }
            let item = Item::load(&cfg.selected)?;
            item.authorized(cfg)?;
            let player = match item.backend() {
                "Native" => Player::launch(
                    &item.entry,
                    item.info.arguments.as_deref().unwrap_or(""),
                    &item.base,
                    PointerMode::for_backend("Native", item.clicks()),
                )?,
                kind => {
                    let exe = binary(&format!("smiley-{}", kind.to_lowercase()));
                    Player::launch(
                        &exe,
                        &item.id,
                        exe.parent().context("Missing player folder")?,
                        PointerMode::for_backend(kind, false),
                    )?
                }
            };
            self.ready = matches!(item.backend(), "Image" | "Native");
            self.video = item.backend() == "Video";
            self.player = Some(player);
        }
        let p = self.player.as_mut().unwrap();
        let found = if self.video {
            p.find()
                .context("Video playback failed. Check the file, codecs and Diagnostics")
        } else {
            p.find()
        };
        if !found? {
            return Ok(45);
        }
        let window = p.window;
        let placement = (d, [r.left, r.top, r.right, r.bottom]);
        let actual = rect(p.window);
        let place = self.placed != Some(placement)
            || unsafe { GetParent(p.window) } != d.parent
            || [actual.left, actual.top, actual.right, actual.bottom] != placement.1;
        if place {
            ensure!(self.settling < 8, "Player resisted monitor placement");
            self.settling += 1;
            attach(p.window, d, *r)?;
            self.placed = Some(placement);
            LAYERS.set((d.parent, d.after, p.window));
            unsafe {
                ShowWindowAsync(p.window, if paused { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
            self.report("Placing wallpaper…".into());
            return Ok(90);
        }
        if self.settling != 0
            || self.paused != paused
            || (self.ready && self.status.starts_with("Starting"))
        {
            self.settling = 0;
            unsafe {
                ShowWindowAsync(p.window, if paused { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
            self.paused = paused;
            let state = if paused {
                "Paused"
            } else if self.ready {
                "Playing"
            } else {
                "Starting"
            };
            let mut status = format!(
                "{state} • pid {} • {} × {} • HWND {:?}",
                p.id,
                r.right - r.left,
                r.bottom - r.top,
                p.window
            );
            if let Some(at) = self.started.take() {
                status += &format!(" • {} ms to attach", at.elapsed().as_millis())
            }
            self.report(status);
        }
        if !paused {
            repair_order(window, d);
        }
        if let Some(token) = self.take_play_confirmation(paused) {
            confirm_switch(&self.last_played, token);
        }
        if self.ready && self.request != 0 {
            self.acknowledge_applied(if paused {
                APPLIED_DEFERRED
            } else {
                APPLIED_PLAYING
            });
        }
        if self.player.as_ref().unwrap().started.elapsed().as_secs() > 60 {
            self.failures = 0
        }
        Ok(3000)
    }
    fn take_play_confirmation(&mut self, paused: bool) -> Option<isize> {
        if self.ready
            && !paused
            && self.config_retry.is_none()
            && !self.config.selected.is_empty()
            && self.last_played != self.config.selected
        {
            self.last_played.clone_from(&self.config.selected);
            // First visible playback must enter history even on a cold CLI
            // select/normal startup; zero can never arm a GUI switch sound.
            Some(self.switch.take().unwrap_or_default())
        } else {
            None
        }
    }
    fn retry_after_sync_error(&mut self, now: Instant) -> u32 {
        self.stop();
        // A failed renderer start is not a completed or superseded selection.
        // Keep the pending request and confirmation for the actual ready
        // player, including a later explicit reapply of this same wallpaper.
        self.failures += 1;
        let delay = 1u32 << self.failures.min(4);
        self.retry = Some(now + Duration::from_secs(delay as _));
        delay * 1000
    }
    fn check(&mut self) -> u32 {
        if let Some(token) = self.retry_due(Instant::now()) {
            self.reload(token);
        }
        let wait = match self.sync() {
            Ok(ms) => ms,
            Err(e) => {
                let delay = self.retry_after_sync_error(Instant::now());
                self.report(format!(
                    "{} • {e:#}",
                    if self.failures >= 4 {
                        "Stopped after 4 errors. Reapply to retry"
                    } else {
                        "Retrying"
                    }
                ));
                delay
            }
        };
        self.flush_status();
        let now = Instant::now();
        self.wait_for_config(now, self.wait_for_status(now, wait))
    }
    fn wants_pointer(&self) -> bool {
        self.player.as_ref().is_some_and(|p| {
            p.pointer_mode
                .listen(self.config.pointer, self.paused, self.placed.is_some())
        })
    }
    fn input(&mut self, b: isize) {
        unsafe {
            let Some(player) = &self.player else { return };
            if !self.wants_pointer() {
                return;
            }
            let mut raw = RAWINPUT::default();
            let mut n = size_of::<RAWINPUT>() as u32;
            if GetRawInputData(
                b as _,
                RID_INPUT,
                &mut raw as *mut _ as _,
                &mut n,
                size_of::<RAWINPUTHEADER>() as _,
            ) == u32::MAX
                || raw.header.dwType != RIM_TYPEMOUSE
            {
                return;
            }
            let down = raw.data.mouse.Anonymous.ulButtons & RI_MOUSE_LEFT_BUTTON_DOWN != 0;
            if !down
                && self.last_point.is_some_and(|t| {
                    t.elapsed() < Duration::from_millis(if self.config.slow_input { 33 } else { 8 })
                })
            {
                return;
            }
            self.last_point = Some(Instant::now());
            let mut point = POINT::default();
            if GetCursorPos(&mut point) == 0 {
                return;
            }
            let root = GetAncestor(WindowFromPoint(point), GA_ROOT);
            if root != GetShellWindow()
                && root != self.placed.unwrap().0.parent
                && !(class(root) == "WorkerW" && pid(root) == pid(GetShellWindow()))
            {
                return;
            }
            player.pointer(point, down && self.config.pointer == 0);
        }
    }
}
fn fullscreen(r: RECT) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null()
            || IsIconic(h) != 0
            || IsWindowVisible(h) == 0
            || matches!(
                class(h).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        {
            return false;
        }
        let a = rect(h);
        GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == 0
            && a.left <= r.left
            && a.top <= r.top
            && a.right >= r.right
            && a.bottom >= r.bottom
    }
}
fn run(startup: smiley::updates::Startup) -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = class_name();
        let lock = CreateMutexW(null(), 0, name.as_ptr());
        if lock.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let ready = startup.claim_role();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: name.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        ensure!(!h.is_null(), "Unable to initialize host");
        HOST.set(h);
        let restart = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR.set(restart);
        let power = RegisterPowerSettingNotification(
            h,
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let reorder_hook = SetWinEventHook(
            EVENT_OBJECT_REORDER,
            EVENT_OBJECT_REORDER,
            null_mut(),
            Some(event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        let raw = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: h,
        };
        let mut tray_attempt = 0;
        register_tray(h, tray_attempt);
        start_silent_check();
        SetTimer(h, UPDATE_TIMER, UPDATE_HOUR_MS, None);
        let mut state = Host::default();
        let token = if std::env::args().nth(1).as_deref() == Some("--apply") {
            std::env::args()
                .nth(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or_default()
        } else {
            0
        };
        state.reload(token);
        ready()?;
        let mut tick = true;
        let mut listening = false;
        'main: loop {
            if tick {
                KillTimer(h, 1);
                let wait = state.check();
                if wait != INFINITE {
                    SetTimer(h, 1, wait, None);
                }
                let want = state.wants_pointer();
                if listening != want {
                    let device = if want {
                        raw
                    } else {
                        RAWINPUTDEVICE {
                            dwFlags: RIDEV_REMOVE,
                            hwndTarget: null_mut(),
                            ..raw
                        }
                    };
                    if RegisterRawInputDevices(&device, 1, size_of_val(&device) as _) != 0 {
                        listening = want;
                    }
                }
                tick = false;
            }
            let handle = state.player.as_ref().map(|p| p.process);
            let result = MsgWaitForMultipleObjectsEx(
                handle.is_some() as _,
                handle.as_ref().map_or(null(), |p| p),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if result == WAIT_FAILED {
                break;
            }
            if result == WAIT_OBJECT_0 && handle.is_some() {
                tick = true;
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                match m.message {
                    WM_QUIT => {
                        let ui = FindWindowW(ui_name().as_ptr(), null());
                        if !ui.is_null() {
                            PostMessageW(ui, WM_CLOSE, 0, 0);
                        }
                        break 'main;
                    }
                    READY
                        if state
                            .player
                            .as_ref()
                            .is_some_and(|p| p.id as usize == m.wParam) =>
                    {
                        state.ready = true;
                        tick = true;
                    }
                    ACTION => {
                        if m.wParam == CHANGE {
                            if let Some(p) = &state.player
                                && !p.window.is_null()
                                && pid(p.window) == p.id
                                && class(p.window) == "Smiley.Media"
                            {
                                PostMessageW(p.window, CHANGED, m.lParam as _, 0);
                            }
                            continue;
                        }
                        match m.wParam {
                            APPLY => {
                                state.reload(m.lParam);
                            }
                            RELOAD => {
                                if state.reload(0) {
                                    confirm_reload(m.lParam);
                                }
                            }
                            PAUSE => state.manual = true,
                            RESUME => state.manual = false,
                            TOGGLE => state.manual = !state.manual,
                            OPEN => open_ui(),
                            REQUEST_EXIT => show_library(true),
                            QUIT => {
                                if m.lParam != QUIT_WAIT {
                                    let ui = FindWindowW(ui_name().as_ptr(), null());
                                    if !ui.is_null() {
                                        PostMessageW(ui, WM_CLOSE, 0, 0);
                                    }
                                }
                                break 'main;
                            }
                            _ => {}
                        }
                        tick = true
                    }
                    POWER => {
                        match m.wParam {
                            1 => state.off = true,
                            2 => state.off = false,
                            3 => state.sleep = true,
                            4 => state.sleep = false,
                            5 => state.locked = true,
                            6 => state.locked = false,
                            _ => {}
                        }
                        tick = true
                    }
                    TRAY_EVENT => match m.lParam as u32 & 0xffff {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT => open_ui(),
                        WM_RBUTTONUP | WM_CONTEXTMENU => menu(h, state.manual),
                        _ => {}
                    },
                    WM_INPUT => {
                        state.input(m.lParam);
                        DispatchMessageW(&m);
                    }
                    WM_TIMER if m.wParam == TRAY_RETRY => {
                        tray_attempt += 1;
                        register_tray(h, tray_attempt);
                    }
                    WM_TIMER if m.wParam == UPDATE_TIMER => start_silent_check(),
                    CHECK | WM_TIMER => tick = true,
                    x if x == restart => {
                        tray_attempt = 0;
                        register_tray(h, tray_attempt);
                        state.shell_requested = false;
                        state.failures = 0;
                        state.retry = None;
                        tick = true
                    }
                    _ => {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
            }
        }
        KillTimer(h, UPDATE_TIMER);
        state.stop();
        state.report("Offline".into());
        KillTimer(h, TRAY_RETRY);
        tray(h, false);
        UnhookWinEvent(hook);
        if !reorder_hook.is_null() {
            UnhookWinEvent(reorder_hook);
        }
        UnregisterPowerSettingNotification(power);
        WTSUnRegisterSessionNotification(h);
        DestroyWindow(h);
        CloseHandle(lock);
        Ok(())
    }
}
fn main() {
    let result = smiley::updates::begin("smiley-host.exe").and_then(|guard| match guard {
        Some(g) => run(g),
        None => Ok(()),
    });
    if let Err(e) = result {
        let _ = write_status(&format!("{e:#}"));
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    fn selected_config(id: &str) -> Config {
        Config {
            selected: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn recovered_renderer_confirms_pending_switch_once_when_ready_and_unpaused() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let now = Instant::now();
        let mut state = Host {
            config: selected_config(&a),
            config_loaded: true,
            last_played: a.clone(),
            ..Default::default()
        };
        assert!(state.reload_config(Ok(selected_config(&b)), 71, now));
        assert_eq!(state.switch, Some(71));
        assert_eq!(state.request, 71);
        assert_eq!(state.retry_after_sync_error(now), 2000);
        assert_eq!(state.request, 71);
        assert_eq!(state.switch, Some(71));
        assert_eq!(state.last_played, a);
        assert_eq!(state.take_play_confirmation(false), None);
        state.ready = true;
        assert_eq!(state.take_play_confirmation(true), None);
        assert_eq!(state.take_play_confirmation(false), Some(71));
        assert_eq!(state.last_played, b);
        assert_eq!(state.take_play_confirmation(false), None);
    }

    #[test]
    fn reapplying_after_four_errors_rearms_latest_token_without_duplicates() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let now = Instant::now();
        let mut state = Host {
            config: selected_config(&a),
            config_loaded: true,
            last_played: a,
            ..Default::default()
        };
        assert!(state.reload_config(Ok(selected_config(&b)), 71, now));
        for delay in [2000, 4000, 8000, 16000] {
            assert_eq!(state.retry_after_sync_error(now), delay);
        }
        assert_eq!(state.failures, 4);
        assert!(state.reload_config(Ok(selected_config(&b)), 72, now));
        assert_eq!(state.failures, 0);
        assert!(state.retry.is_none());
        assert_eq!(state.request, 72);
        state.ready = true;
        assert_eq!(state.take_play_confirmation(false), Some(72));
        assert_eq!(state.take_play_confirmation(false), None);
    }

    #[test]
    fn never_confirms_old_selection_while_new_settings_are_unreadable() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let c = "c".repeat(64);
        let now = Instant::now();
        let mut state = Host {
            config: selected_config(&a),
            config_loaded: true,
            last_played: a.clone(),
            ..Default::default()
        };
        assert!(state.reload_config(Ok(selected_config(&b)), 71, now));
        state.retry_after_sync_error(now);
        assert!(!state.reload_config(Err(anyhow::anyhow!("locked")), 72, now));
        state.ready = true;
        assert_eq!(state.take_play_confirmation(false), None);
        assert_eq!(state.last_played, a);
        assert!(state.reload_config(Ok(selected_config(&c)), 72, now));
        assert_eq!(state.take_play_confirmation(false), Some(72));
        assert_eq!(state.last_played, c);
        assert_eq!(state.take_play_confirmation(false), None);
    }

    #[test]
    fn first_actual_playback_records_silent_history_and_resume_does_not_reconfirm() {
        let a = "a".repeat(64);
        let now = Instant::now();
        let mut state = Host::default();
        assert!(state.reload_config(Ok(selected_config(&a)), 0, now));
        assert_eq!(state.take_play_confirmation(false), None);
        state.ready = true;
        assert_eq!(state.take_play_confirmation(true), None);
        assert_eq!(state.take_play_confirmation(false), Some(0));
        assert_eq!(state.last_played, a);
        assert_eq!(state.take_play_confirmation(true), None);
        assert_eq!(state.take_play_confirmation(false), None);
        assert!(state.reload_config(Ok(selected_config(&a)), 73, now));
        assert_eq!(state.take_play_confirmation(false), None);
    }

    fn recent_test_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "smiley-recent-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn malformed_history_is_preserved_and_only_absent_history_defaults() {
        use std::fs;
        let dir = recent_test_dir();
        let path = dir.join("recent.json");
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        record_recent_at(&path, &a).unwrap();
        assert_eq!(read_json::<Vec<String>>(&path).unwrap(), vec![a.clone()]);
        for malformed in [
            b"{".as_slice(),
            b"{}".as_slice(),
            br#"["not-a-digest"]"#.as_slice(),
        ] {
            fs::write(&path, malformed).unwrap();
            assert!(record_recent_at(&path, &b).is_err());
            assert_eq!(fs::read(&path).unwrap(), malformed);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        fs::write(&path, serde_json::to_vec(&vec![a.clone()]).unwrap()).unwrap();
        record_recent_at(&path, &b).unwrap();
        record_recent_at(&path, &b).unwrap();
        assert_eq!(read_json::<Vec<String>>(&path).unwrap(), vec![b, a]);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn locked_history_retains_bytes_without_leaking_temp_files() {
        use std::fs::{self, OpenOptions};
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let dir = recent_test_dir();
        let path = dir.join("recent.json");
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let original = serde_json::to_vec(&vec![a.clone()]).unwrap();
        fs::write(&path, &original).unwrap();
        for share in [0, FILE_SHARE_READ] {
            let lock = OpenOptions::new()
                .read(true)
                .share_mode(share)
                .open(&path)
                .unwrap();
            assert!(record_recent_at(&path, &b).is_err());
            drop(lock);
            assert_eq!(fs::read(&path).unwrap(), original);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        record_recent_at(&path, &b).unwrap();
        assert_eq!(read_json::<Vec<String>>(&path).unwrap(), vec![b, a]);
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn pending_status_recovers_without_waiting_for_a_state_change() {
        let mut state = Host::default();
        let now = Instant::now();
        state.queue_status("Playing".into(), now);
        let mut attempts = 0;
        assert!(!state.try_status_write(now, |_| {
            attempts += 1;
            Err(anyhow::anyhow!("sharing violation"))
        }));
        assert_eq!(attempts, 1);
        assert_eq!(
            state.wait_for_status(now, INFINITE),
            STATUS_RETRY_INITIAL_MS
        );
        state.queue_status("Playing".into(), now + Duration::from_millis(5));
        assert!(
            !state.try_status_write(now + Duration::from_millis(5), |_| {
                panic!("identical state must not reset retry deadline")
            })
        );
        let due = now + Duration::from_millis(STATUS_RETRY_INITIAL_MS.into());
        assert!(state.try_status_write(due, |s| {
            attempts += 1;
            assert_eq!(s, "Playing");
            Ok(())
        }));
        assert_eq!(attempts, 2);
        assert_eq!(state.wait_for_status(due, INFINITE), INFINITE);
        assert!(!state.try_status_write(due, |_| panic!("idle status must not poll")));
    }

    #[test]
    fn newest_status_wins_and_retry_is_bounded() {
        let mut state = Host::default();
        let mut now = Instant::now();
        state.queue_status("Placing".into(), now);
        for _ in 0..20 {
            assert!(!state.try_status_write(now, |_| Err(anyhow::anyhow!("locked"))));
            let wait = state.wait_for_status(now, INFINITE);
            assert!((STATUS_RETRY_INITIAL_MS..=STATUS_RETRY_MAX_MS).contains(&wait));
            now += Duration::from_millis(wait.into());
        }
        assert_eq!(state.status_backoff_ms, STATUS_RETRY_MAX_MS);
        now -= Duration::from_millis(1);
        state.queue_status("Paused".into(), now);
        assert!(state.try_status_write(now, |s| {
            assert_eq!(s, "Paused");
            Ok(())
        }));
        assert_eq!(state.wait_for_status(now, 3000), 3000);
    }

    #[test]
    fn locked_status_file_preserves_committed_text_and_cleans_failed_temp() {
        use std::fs::{self, OpenOptions};
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let dir = std::env::temp_dir().join(format!(
            "smiley-status-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("status.txt");
        fs::write(&path, "Placing").unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        let mut state = Host::default();
        let now = Instant::now();
        state.queue_status("Playing".into(), now);
        assert!(!state.try_status_write(now, |s| {
            smiley::installation::atomic_write(&path, s.as_bytes())
        }));
        assert_eq!(fs::read_to_string(&path).unwrap(), "Placing");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        drop(lock);
        let due = now + Duration::from_millis(STATUS_RETRY_INITIAL_MS.into());
        assert!(state.try_status_write(due, |s| {
            smiley::installation::atomic_write(&path, s.as_bytes())
        }));
        assert_eq!(fs::read_to_string(&path).unwrap(), "Playing");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn cold_read_recovers_and_only_the_latest_apply_token_can_be_acknowledged() {
        let mut state = Host::default();
        let mut now = Instant::now();
        let fail = || Err(anyhow::anyhow!("sharing violation"));
        assert!(!state.reload_config(fail(), 41, now));
        assert!(!state.config_loaded);
        assert_eq!(state.request, 0);
        assert_eq!(state.wait_for_config(now, INFINITE), 250);
        assert_eq!(state.retry_due(now), None);
        now += Duration::from_millis(250);
        assert_eq!(state.retry_due(now), Some(41));
        for _ in 0..12 {
            assert!(!state.reload_config(fail(), 42, now));
            let wait = state.wait_for_config(now, INFINITE);
            assert!((250..=30_000).contains(&wait));
            assert_eq!(state.retry_due(now), None);
            now += Duration::from_millis(wait.into());
            assert_eq!(state.retry_due(now), Some(42));
        }
        assert_eq!(state.config_backoff_ms, 30_000);
        assert!(state.reload_config(
            Ok(Config {
                selected: "pending".into(),
                ..Default::default()
            }),
            42,
            now
        ));
        assert!(state.config_loaded);
        assert_eq!(state.config.selected, "pending");
        assert_eq!(state.request, 42);
        assert_eq!(state.wait_for_config(now, INFINITE), INFINITE);
        assert_eq!(state.retry_due(now + Duration::from_secs(60)), None);
    }

    #[test]
    fn only_interactive_active_players_receive_pointer_input() {
        use PointerMode::*;
        for (kind, clicks, expected) in [
            ("Native", false, Move),
            ("Native", true, MoveAndClick),
            ("Web", false, MoveAndClick),
            ("Image", true, None),
            ("Video", true, None),
            ("Archive", true, None),
        ] {
            let mode = PointerMode::for_backend(kind, clicks);
            assert_eq!(mode, expected);
            assert_eq!(mode.listen(0, false, true), mode != None);
            assert_eq!(mode.listen(1, false, true), mode != None);
            assert!(!mode.listen(2, false, true));
            assert!(!mode.listen(0, true, true));
            assert!(!mode.listen(0, false, false));
        }
    }

    #[test]
    fn cancelled_shutdown_does_not_quit() {
        assert!(!should_exit(WM_ENDSESSION, 0));
        assert!(should_exit(WM_ENDSESSION, 1));
        assert!(should_exit(WM_CLOSE, 0));
        assert!(!should_exit(WM_DISPLAYCHANGE, 1));
    }

    #[test]
    fn invalid_reload_keeps_last_accepted_selection_and_pause_state() {
        let config = Config {
            selected: "a".repeat(64),
            screen: "display".into(),
            trusted: vec!["a".repeat(64)],
            ..Default::default()
        };
        let mut state = Host {
            config,
            manual: true,
            failures: 2,
            request: 99,
            status: "Paused".into(),
            ..Default::default()
        };
        assert!(!state.reload_config(
            Err(anyhow::anyhow!("settings unavailable")),
            0,
            Instant::now()
        ));
        assert_eq!(state.config.selected, "a".repeat(64));
        assert_eq!(state.config.screen, "display");
        assert_eq!(state.config.trusted, vec!["a".repeat(64)]);
        assert!(state.manual);
        assert_eq!(state.failures, 2);
        assert_eq!(state.status, "Paused");
        assert_eq!(state.request, 0);
    }

    #[test]
    fn explicit_valid_clear_still_resets_pause_and_selection() {
        let mut state = Host {
            config: Config {
                selected: "a".repeat(64),
                ..Default::default()
            },
            manual: true,
            ..Default::default()
        };
        assert!(state.reload_config(Ok(Config::default()), 0, Instant::now()));
        assert!(state.config.selected.is_empty());
        assert!(!state.manual);
        assert_eq!(state.failures, 0);
    }
}
