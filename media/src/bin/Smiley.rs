#![windows_subsystem = "windows"]
use anyhow::{Context, Result, ensure};
use smiley::{art::*, control::*, desktop::*, library::*};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    fs,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{Receiver, channel},
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::*},
        UI::{
            Controls::{Dialogs::*, *},
            HiDpi::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
#[path = "../explorer.rs"]
mod explorer;
#[path = "../grid.rs"]
mod grid;
use explorer::*;
#[path = "../panel.rs"]
mod panel;
use grid::*;
#[path = "../console.rs"]
mod console;
use console::*;
use panel::*;
#[path = "../pin_identity.rs"]
mod pin_identity;
use smiley::updates;
enum UpdateResult {
    Checked(Option<updates::Release>),
    Downloaded(updates::Staged),
}
const UPDATE: usize = 48;
const UPDATE_DONE: u32 = WM_APP + 82;
const UPDATE_TIMER: usize = 8;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
fn release_notes(changelog: &str, version: &str) -> Option<String> {
    let heading = format!("## {version}");
    let mut matching = false;
    let mut lines = Vec::new();
    for line in changelog.lines() {
        if line.starts_with("## ") {
            if matching {
                break;
            }
            matching = line == heading
                || line
                    .strip_prefix(&heading)
                    .is_some_and(|tail| tail.starts_with(' '));
        } else if matching {
            lines.push(line);
        }
    }
    let body = lines.join("\n");
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_owned())
}
fn notes_marker(version: &str) -> String {
    format!("release-notes-{version}.seen")
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, IsWindowEnabled, SetFocus,
};
fn apply_token(
    previous: &Config,
    next: &Config,
    host_online: bool,
    pending: isize,
    fresh: isize,
) -> isize {
    if !host_online || previous.selected != next.selected || previous.screen != next.screen {
        fresh
    } else {
        // Reapplying the same selection should not create a second celebration
        // or cancel an already-pending acknowledgement for that selection.
        pending
    }
}
// Only fields the operator chose may change. In particular, a previously
// trusted item is not a new grant if someone revoked it before the worker ran.
struct SelectionEdit {
    id: String,
    grant: bool,
    display: String,
    choose_display: bool,
    policy: Option<isize>,
}
impl SelectionEdit {
    fn merge(self, previous: &Config, requires_trust: bool) -> Result<Config> {
        let mut next = previous.clone();
        if self.grant && !next.trusted.contains(&self.id) {
            next.trusted.push(self.id.clone());
        }
        ensure!(
            !requires_trust || next.trusted.contains(&self.id),
            "Trust changed; review this wallpaper again"
        );
        next.selected = self.id;
        if self.choose_display || next.screen.is_empty() {
            next.screen = self.display;
        }
        if let Some(policy) = self.policy {
            ensure!((0..=2).contains(&policy), "Choose a playback policy");
            next.always = policy == 1;
            next.stop = policy == 2;
        }
        Ok(next)
    }
    fn commit(self) -> Result<(Config, Config)> {
        let _edit = LibraryEdit::begin()?;
        let previous = Config::load()?;
        let item = Item::load(&self.id)?;
        let next = self.merge(&previous, item.requires_trust())?;
        item.authorized(&next)?;
        next.save()?;
        Ok((previous, next))
    }
}
fn consume_applied(pending: &mut isize, token: isize, outcome: usize) -> bool {
    if token != 0 && token == *pending && matches!(outcome, APPLIED_PLAYING | APPLIED_DEFERRED) {
        *pending = 0;
        true
    } else {
        false
    }
}
const MAGENTA: u32 = 0xadffac;
const SELECTED: u32 = 0x102711;
const LIST: usize = 10;
const DISPLAY: usize = 11;
const POLICY: usize = 12;
const REPORT: usize = 13;
const REMOVE: usize = 32;

const DONE: u32 = WM_APP + 20;
const LINE: u32 = 0x2f4932;
const BG: u32 = 0x000000;
const TILE: u32 = 0x090e0a;
const LAVENDER: u32 = 0x41ff00;
const WHITE: u32 = 0xe5f8e8;
const DIM: u32 = 0xb0c0af;
type Job = Receiver<Result<String>>;
type SelectionJob = Receiver<Result<(Config, Config)>>;
#[derive(Default)]
struct Library {
    dpi: i32,
    fonts: [HFONT; 4],
    brush: HBRUSH,
    entries: Vec<Item>,
    schemas: std::collections::HashSet<String>,
    checking: Option<SelectionJob>,
    shown_display: usize,
    shown_policy: isize,
    grid: Grid,
    view: View,
    fx: Effects,
    dialog: u8,
    selected: usize,
    screens: Vec<String>,
    preview: Vec<PathBuf>,
    rx: Option<Job>,
    close_pending: bool,
    exit_pending: bool,
    shutdown_job: Option<Receiver<Result<()>>>,
    committing: bool,
    removing: Option<usize>,
    recovery_report: String,
    report: bool,
    patch_notes: bool,
    panel: Option<Panel>,
    logo: HICON,
    update_job: Option<Receiver<Result<UpdateResult>>>,
    update_manual: bool,
    update_release: Option<updates::Release>,
    staged_update: Option<updates::Staged>,
    pending_update: Option<updates::Pending>,
}
// Only scalar, one-shot manager notifications are retained. Paint, timer,
// control and pointer-bearing Win32 messages keep their original handling.
const APPLY_DONE: u32 = WM_APP + 80;
const SHUTDOWN_DONE: u32 = WM_APP + 86;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UiEvent {
    h: HWND,
    message: u32,
    a: usize,
    b: isize,
}
fn retained_message(message: u32) -> bool {
    matches!(
        message,
        APPLY_DONE
            | SHUTDOWN_DONE
            | CONFIRM_EXIT
            | REFRESH_STATUS
            | PLAY_CONFIRMED
            | APPLIED
            | updates::CACHE_CHANGED
            | UPDATE_DONE
            | DONE
            | WM_CLOSE
    )
}
thread_local! {
    static UI: RefCell<Library> = RefCell::new(Library::default());
    static WAITING_UI: RefCell<VecDeque<UiEvent>> = const { RefCell::new(VecDeque::new()) };
    static DRAINING_UI: Cell<bool> = const { Cell::new(false) };
}
fn retain_event(waiting: &RefCell<VecDeque<UiEvent>>, event: UiEvent) {
    let mut waiting = waiting.borrow_mut();
    // Each worker has at most one completion in flight. Duplicate notices
    // with identical payloads (including an Apply acknowledgement token) are
    // idempotent; keep a single copy while a modal loop owns the UI.
    if !waiting.contains(&event) {
        waiting.push_back(event);
    }
}
fn with_ui_event<T, R>(
    state: &RefCell<T>,
    waiting: &RefCell<VecDeque<UiEvent>>,
    event: UiEvent,
    handle: impl FnOnce(&mut T, UiEvent) -> R,
) -> Option<R> {
    if let Ok(mut state) = state.try_borrow_mut() {
        Some(handle(&mut state, event))
    } else {
        retain_event(waiting, event);
        None
    }
}
fn ui(f: impl FnOnce(&mut Library)) {
    let handled = UI.with(|u| {
        if let Ok(mut x) = u.try_borrow_mut() {
            f(&mut x);
            true
        } else {
            false
        }
    });
    // The RefCell borrow is gone, so buffered notifications may now run.
    if handled {
        drain_ui_events();
    }
}
fn receive_ui_event(event: UiEvent) {
    if run_ui_event(event) {
        drain_ui_events();
    }
}
fn run_ui_event(event: UiEvent) -> bool {
    let Some(close) = UI.with(|state| {
        WAITING_UI.with(|waiting| with_ui_event(state, waiting, event, dispatch_ui_event))
    }) else {
        return false;
    };
    // DestroyWindow can synchronously dispatch more messages. Do this only
    // after releasing the Library borrow.
    if close {
        unsafe { DestroyWindow(event.h) };
    }
    true
}
fn drain_ui_events() {
    DRAINING_UI.with(|draining| {
        if draining.replace(true) {
            return;
        }
        // Native modal loops can receive events reentrantly while a handler
        // runs; those events append to this FIFO. Never repost them into the
        // modal loop, nor recurse into another drain.
        while let Some(event) = WAITING_UI.with(|waiting| waiting.borrow_mut().pop_front()) {
            if unsafe { IsWindow(event.h) } != 0 && !run_ui_event(event) {
                break;
            }
        }
        draining.set(false);
    });
}
fn finish_window_request(u: &mut Library, h: HWND) {
    if let Some(message) = u.take_pending_window_request() {
        WAITING_UI.with(|waiting| {
            retain_event(
                waiting,
                UiEvent {
                    h,
                    message,
                    a: 0,
                    b: 0,
                },
            );
        });
    }
}
impl Library {
    fn request_close(&mut self) -> bool {
        if self.shutdown_job.is_some() {
            return false; // The confirmed shutdown owns closure after process exit.
        }
        if self.rx.is_some() || self.checking.is_some() {
            self.close_pending = true;
            false
        } else {
            true
        }
    }
    fn take_pending_window_request(&mut self) -> Option<u32> {
        if std::mem::take(&mut self.exit_pending) {
            self.close_pending = false;
            Some(CONFIRM_EXIT)
        } else if std::mem::take(&mut self.close_pending) {
            Some(WM_CLOSE)
        } else {
            None
        }
    }
}
fn dispatch_ui_event(u: &mut Library, event: UiEvent) -> bool {
    let UiEvent { h, message, a, b } = event;
    unsafe {
        match message {
            APPLY_DONE => {
                let result = (|| -> Result<()> {
                    let (previous, c) = u
                        .checking
                        .take()
                        .context("Verification cancelled")?
                        .recv()??;
                    let fresh = (std::time::UNIX_EPOCH.elapsed()?.as_nanos() as isize) | 1;
                    let token = apply_token(&previous, &c, !host().is_null(), u.fx.request, fresh);
                    apply_confirmed(token)?;
                    u.displays(h);
                    u.display_policy(h);
                    u.fx.request = token;
                    u.view.arm(&previous.selected, &c.selected, token);
                    u.grid.active = c.selected;
                    u.grid.status = "Starting.".into();
                    Ok(())
                })();
                if let Err(e) = result {
                    u.read_status(h);
                    alert(h, &format!("{e:#}"))
                }
                finish_window_request(u, h);
                u.available(h);
                refresh(h);
                refresh(child(h, LIST));
                SetTimer(h, 1, 1300, None);
            }
            SHUTDOWN_DONE => u.finish_shutdown(h),
            CONFIRM_EXIT => {
                if u.dialog >= 2 {
                    return false;
                }
                if u.rx.is_some() || u.checking.is_some() {
                    u.exit_pending = true;
                    return false;
                }
                if u.dialog == 1 {
                    let _ = u.command(h, CANCEL);
                }
                if u.panel.is_some() {
                    let _ = u.command(h, BACK);
                }
                if u.patch_notes {
                    let _ = u.close_patch_notes(h, false);
                } else if u.report {
                    let _ = u.command(h, 30);
                }
                let _ = u.command(h, 27);
            }
            REFRESH_STATUS => {
                u.read_status(h);
                u.available(h);
            }
            PLAY_CONFIRMED => u.confirm_play(h, b),
            APPLIED => {
                if consume_applied(&mut u.fx.request, b, a) {
                    u.read_status(h);
                    // An accepted selection can also be deferred by the host.
                    if !u.report && u.dialog == 0 && u.panel.is_none() {
                        u.effect(h, 2)
                    }
                }
            }
            updates::CACHE_CHANGED => {
                if u.update_job.is_none() && u.staged_update.is_none() && u.pending_update.is_none()
                {
                    u.update_release = updates::cached();
                    u.update_button(h);
                }
            }
            UPDATE_DONE => u.finish_update_job(h),
            DONE => {
                if let Err(e) = u.done(h) {
                    alert(h, &format!("{e:#}"))
                }
                finish_window_request(u, h);
            }
            WM_CLOSE => {
                let close = u.request_close();
                if !close {
                    title(h, REPORT, "Finishing the current operation before closing.");
                }
                return close;
            }
            _ => unreachable!("only scalar retained messages reach this handler"),
        }
    }
    false
}

fn scale(n: i32, d: i32) -> i32 {
    (n * d + 48) / 96
}
fn child(h: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(h, id as _) }
}
fn sendto(h: HWND, id: usize, m: u32, a: usize, b: isize) -> isize {
    unsafe { SendMessageW(child(h, id), m, a, b) }
}
fn title(h: HWND, id: usize, t: &str) {
    unsafe {
        SetWindowTextW(child(h, id), wide(t).as_ptr());
    }
}
fn show(h: HWND, id: usize, on: bool) {
    unsafe {
        ShowWindow(child(h, id), if on { SW_SHOWNA } else { SW_HIDE });
    }
}
fn refresh(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
// Move children without copying stale client pixels or forcing a nested paint.
// Once their final rectangles are in place, invalidate the parent and children together.
fn move_control(h: HWND, x: i32, y: i32, w: i32, hgt: i32) {
    unsafe {
        SetWindowPos(
            h,
            null_mut(),
            x,
            y,
            w,
            hgt,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS,
        );
    }
}
fn redraw_layout(h: HWND) {
    unsafe {
        RedrawWindow(
            h,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_NOERASE,
        );
    }
}
fn ask(h: HWND, s: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(s).as_ptr(),
            w!("smiley.exe"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
fn alert(h: HWND, s: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(s).as_ptr(),
            w!("smiley.exe"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn shortcut_path(startup: bool) -> PathBuf {
    let mut path = [0u16; 260];
    unsafe {
        SHGetFolderPathW(
            null_mut(),
            if startup {
                CSIDL_STARTUP
            } else {
                CSIDL_DESKTOPDIRECTORY
            } as i32,
            null_mut(),
            0,
            path.as_mut_ptr(),
        );
    }
    PathBuf::from(String::from_utf16_lossy(&path).trim_end_matches('\0')).join(if startup {
        "Smiley Host.lnk"
    } else {
        "Smiley.lnk"
    })
}
fn toggle_shortcut(h: HWND, startup: bool) -> Result<bool> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
            UI::Shell::{IShellLinkW, ShellLink},
        },
        core::{Interface, PCWSTR},
    };
    let path = shortcut_path(startup);
    ensure!(path.is_absolute(), "Windows user folder unavailable");
    let location = if startup { "Startup folder" } else { "desktop" };
    if !ask(
        h,
        &format!(
            "{} the shortcut {} your {location}?",
            if path.exists() { "Remove" } else { "Create" },
            if path.exists() { "from" } else { "in" }
        ),
    ) {
        return Ok(false);
    }
    if path.exists() {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let saved: IPersistFile = link.cast()?;
            saved.Load(
                PCWSTR(wide(&path.to_string_lossy()).as_ptr()),
                windows::Win32::System::Com::STGM_READ,
            )?;
            let mut icon = [0; 1024];
            let mut index = 0;
            link.GetIconLocation(&mut icon, &mut index)?;
            let icon = String::from_utf16_lossy(&icon);
            let expected = if startup {
                "smiley-host.exe"
            } else {
                "Smiley.exe"
            };
            ensure!(
                PathBuf::from(icon.trim_end_matches('\0'))
                    .file_name()
                    .is_some_and(|f| f.eq_ignore_ascii_case(expected)),
                "Shortcut is not owned by Smiley. No changes made."
            );
        }
        fs::remove_file(path)?;
    } else {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let exe = wide(
                &smiley::installation::shortcut_target(if startup {
                    "smiley-host"
                } else {
                    "Smiley"
                })
                .to_string_lossy(),
            );
            link.SetPath(PCWSTR(exe.as_ptr()))?;
            link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
            if !startup && smiley::installation::stable_manager().is_some() {
                pin_identity::shortcut_identity(&link)?;
            }
            let save: IPersistFile = link.cast()?;
            save.Save(PCWSTR(wide(&path.to_string_lossy()).as_ptr()), true)?;
        }
    }
    Ok(true)
}
#[path = "../skin.rs"]
mod skin;
use skin::*;
fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        let b = CreateSolidBrush(c);
        FillRect(dc, &r, b);
        DeleteObject(b);
    }
}
fn rect_xy(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn text(dc: HDC, f: HFONT, mut r: RECT, s: &str, c: u32, center: bool) {
    unsafe {
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, c);
        DrawTextW(
            dc,
            wide(s).as_ptr().cast_mut(),
            -1,
            &mut r,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_END_ELLIPSIS
                | DT_NOPREFIX
                | if center { DT_CENTER } else { DT_LEFT },
        );
        SelectObject(dc, old);
    }
}
fn choose(h: HWND, dir: bool) -> Option<PathBuf> {
    unsafe {
        let mut path = [0u16; 32768];
        if dir {
            let b = BROWSEINFOW {
                hwndOwner: h,
                lpszTitle: w!("Choose a Lively Library, wallpapers or package folder"),
                ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                ..Default::default()
            };
            let id = SHBrowseForFolderW(&b);
            if id.is_null() {
                return None;
            }
            let ok = SHGetPathFromIDListW(id, path.as_mut_ptr());
            CoTaskMemFree(id as _);
            if ok == 0 {
                return None;
            }
        } else {
            let mut b = OPENFILENAMEW {
                lStructSize: size_of::<OPENFILENAMEW>() as _,
                hwndOwner: h,
                lpstrFile: path.as_mut_ptr(),
                nMaxFile: path.len() as _,
                lpstrFilter: w!(
                    "Wallpapers\0*.zip;*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.mp4;*.wmv;*.mov;*.m4v;*.webm;*.mkv\0\0"
                ),
                Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
                ..Default::default()
            };
            if GetOpenFileNameW(&mut b) == 0 {
                return None;
            }
        }
        Some(String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0)?]).into())
    }
}
impl Library {
    fn fonts(&mut self, h: HWND) {
        unsafe {
            self.dpi = GetDpiForWindow(h) as i32;
            for (i, (size, weight)) in [(13, 400), (14, 600), (28, 700), (12, 500)]
                .iter()
                .enumerate()
            {
                let f = CreateFontW(
                    -scale(*size, self.dpi),
                    0,
                    0,
                    0,
                    *weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as _,
                    0,
                    0,
                    CLEARTYPE_QUALITY as _,
                    0,
                    if i == 3 || i == 2 {
                        w!("Consolas")
                    } else {
                        w!("Segoe UI")
                    },
                );
                let old = std::mem::replace(&mut self.fonts[i], f);
                if i == 0 {
                    for id in [REPORT, DISPLAY, POLICY, SEARCH, FIELD] {
                        sendto(h, id, WM_SETFONT, f as _, 1);
                    }
                }
                if !old.is_null() {
                    DeleteObject(old);
                }
            }
            sendto(
                h,
                LIST,
                LB_SETITEMHEIGHT,
                0,
                scale(84, self.dpi).min(255) as _,
            );
        }
    }
    fn setup(&mut self, h: HWND) {
        unsafe {
            self.brush = CreateSolidBrush(BG);
            self.logo = LoadImageW(
                GetModuleHandleW(null()),
                101usize as _,
                IMAGE_ICON,
                256,
                256,
                LR_SHARED,
            );
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as _,
                dwICC: ICC_BAR_CLASSES,
            });
            for (id, label) in [
                (20, "Add file"),
                (21, "Import Lively library"),
                (22, "Add folder"),
                (23, "Apply wallpaper"),
                (24, "Pause"),
                (25, "Resume"),
                (26, "Diagnostics"),
                (UPDATE, "Check for updates"),
                (27, "SHUTDOWN"),
                (28, "Settings"),
                (31, "Customize"),
                (REMOVE, "Delete…"),
                (SEARCH, ""),
                (CLEAR, "Clear"),
                (ALL, "All wallpapers"),
                (FOLD, "Collapse Explorer"),
                (RECENT, "Recently used"),
                (NATIVE, "Native"),
                (VIDEO, "Video"),
                (WEB, "Web"),
                (IMAGE, "Image"),
                (GRID, "Grid"),
                (COMPACT, "Compact"),
                (SORT_NAME, "Name"),
                (SORT_TIME, "Recently used"),
                (SORT_TYPE, "Type"),
                (SOUND, "Sound FX"),
                (DETAIL, "Collapse inspector"),
                (STARS, "Favorites"),
                (STAR, "☆ Favorite"),
                (RENAME, "Rename…"),
                (FIELD, ""),
                (CANCEL, "Cancel"),
                (OK, "Save"),
                (RESET_NAME, "Original name"),
                (45, ""),
                (BACK, "Back to library"),
                (RESET, "Reset to defaults"),
                (PREV, "Previous"),
                (NEXT, "Next"),
                (29, "Copy to library"),
                (30, "Back to library"),
                (LIST, ""),
                (DISPLAY, ""),
                (POLICY, ""),
                (REPORT, ""),
            ] {
                let (class, style) = match id {
                    SEARCH | FIELD => (w!("EDIT"), ES_AUTOHSCROLL | WS_BORDER as i32),
                    LIST => (
                        w!("LISTBOX"),
                        LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT,
                    ),
                    DISPLAY | POLICY => (w!("COMBOBOX"), CBS_DROPDOWNLIST | WS_VSCROLL as i32),
                    REPORT => (
                        w!("EDIT"),
                        ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | WS_VSCROLL as i32,
                    ),
                    _ => (w!("BUTTON"), BS_OWNERDRAW),
                };
                CreateWindowExW(
                    0,
                    class,
                    wide(label).as_ptr(),
                    WS_TABSTOP | WS_CHILD | style as u32,
                    0,
                    0,
                    1,
                    1,
                    h,
                    id as _,
                    GetModuleHandleW(null()),
                    null(),
                );
            }
            for id in 10..=DETAIL {
                let ctl = child(h, id);
                if !ctl.is_null() {
                    skin(ctl);
                }
            }
            install_tips(h);
            let ch = scale(26, GetDpiForWindow(h) as i32);
            for id in [DISPLAY, POLICY] {
                sendto(h, id, CB_SETITEMHEIGHT, usize::MAX, ch as _);
            }
            self.fonts(h);
            sendto(
                h,
                SEARCH,
                0x1501,
                1,
                wide("Search wallpapers    Ctrl+F").as_ptr() as _,
            );
            for id in [SEARCH, FIELD] {
                sendto(h, id, EM_SETLIMITTEXT, 160, 0);
            }
            for id in [SEARCH, FIELD] {
                sendto(
                    h,
                    id,
                    EM_SETMARGINS,
                    (EC_LEFTMARGIN | EC_RIGHTMARGIN) as _,
                    scale(6, self.dpi) as isize * 65537,
                );
            }
            self.fx.init();
            for t in [
                "Pause when covered",
                "Always play while awake",
                "Stop player when covered",
            ] {
                sendto(h, POLICY, CB_ADDSTRING, 0, wide(t).as_ptr() as _);
            }
            self.display_policy(h);
            self.displays(h);
            self.populate(h);
            self.mode(h, false);
            DragAcceptFiles(h, 1);
        }
    }
    fn display_policy(&mut self, h: HWND) {
        self.shown_policy = Config::load().map_or(-1, |c| {
            if c.always {
                1
            } else if c.stop {
                2
            } else {
                0
            }
        });
        sendto(h, POLICY, CB_SETCURSEL, self.shown_policy as usize, 0);
    }
    fn displays(&mut self, h: HWND) {
        sendto(h, DISPLAY, CB_RESETCONTENT, 0, 0);
        self.screens.clear();
        let c = Config::load().ok();
        let mut sel = 0;
        for (name, r, _) in monitors() {
            if c.as_ref().is_some_and(|c| name == c.screen) {
                sel = self.screens.len()
            }
            let t = format!(
                "{}   •   {} × {}",
                name.trim_start_matches(r"\\.\"),
                r.right - r.left,
                r.bottom - r.top
            );
            sendto(h, DISPLAY, CB_ADDSTRING, 0, wide(&t).as_ptr() as _);
            self.screens.push(name);
        }
        self.shown_display = sel;
        sendto(h, DISPLAY, CB_SETCURSEL, sel, 0);
    }
    fn mode(&mut self, h: HWND, report: bool) {
        self.stop_scroll(h);
        self.report = report;
        for id in FOLD..=DETAIL {
            show(h, id, !report);
        }
        self.animation(h);
        for id in [
            LIST, DISPLAY, POLICY, 20, 21, 22, 23, 24, 25, 26, 27, 28, 31, REMOVE, SEARCH, CLEAR,
            ALL, STARS, STAR, RENAME, UPDATE,
        ] {
            show(h, id, !report);
        }
        if !report {
            self.visibility(h);
        }
        show(h, LIST, !report && !self.grid.shown.is_empty());
        show(h, 45, !report && !self.grid.shown.is_empty());
        self.available(h);
        show(h, REPORT, report);
        show(
            h,
            29,
            report && self.rx.is_none() && !self.preview.is_empty(),
        );
        show(h, 30, report && self.rx.is_none());
        refresh(h);
    }
    fn show_patch_notes(&mut self, h: HWND) -> bool {
        if home().join(notes_marker(VERSION)).is_file() {
            return false;
        }
        let Some(notes) = release_notes(CHANGELOG, VERSION) else {
            return false;
        };
        self.patch_notes = true;
        self.preview.clear();
        self.stop_fx(h);
        self.mode(h, true);
        title(
            h,
            REPORT,
            &format!("VERSION {VERSION}\n\n{notes}\n\nDismiss to return to your library.\n")
                .replace('\n', "\r\n"),
        );
        title(h, 30, "Dismiss");
        show(h, 29, false);
        unsafe {
            SetFocus(child(h, 30));
        }
        refresh(h);
        true
    }
    fn close_patch_notes(&mut self, h: HWND, remember: bool) -> Result<()> {
        let result = if remember {
            save(&notes_marker(VERSION), VERSION.as_bytes())
        } else {
            Ok(())
        };
        self.patch_notes = false;
        title(h, 30, "Back to library");
        self.mode(h, false);
        unsafe {
            SetFocus(child(h, SEARCH));
        }
        result.context("Could not remember release-notes dismissal; they may show again")
    }
    fn available(&self, h: HWND) {
        unsafe {
            let item = self.entries.get(self.selected);
            EnableWindow(
                child(h, 31),
                item.is_some_and(|v| {
                    v.backend() == "Video" || (v.backend() == "Web" && self.schemas.contains(&v.id))
                }) as _,
            );
            EnableWindow(
                child(h, 23),
                item.is_some_and(|v| !matches!(v.backend(), "Archive" | "Damaged")) as _,
            );
            EnableWindow(child(h, REMOVE), (item.is_some() && self.rx.is_none()) as _);
            for id in [STAR, RENAME] {
                EnableWindow(
                    child(h, id),
                    item.is_some_and(|v| v.damage().is_none()) as _,
                );
            }
            title(
                h,
                STAR,
                if self
                    .grid
                    .tags
                    .get(self.selected)
                    .is_some_and(|t| t.favorite)
                {
                    "★ Unfavorite"
                } else {
                    "☆ Favorite"
                },
            );
            EnableWindow(child(h, CLEAR), (!self.grid.query.is_empty()) as _);
            let applied = !self.grid.active.is_empty();
            EnableWindow(
                child(h, 24),
                (applied && !host().is_null() && !self.grid.status.starts_with("Paused")) as _,
            );
            EnableWindow(
                child(h, 25),
                (applied && !self.grid.status.starts_with("Playing")) as _,
            );
        }
    }
    fn layout(&mut self, h: HWND) {
        if let Some(ed) = &self.panel {
            ed.layout(h, self.dpi);
            refresh(h);
            return;
        }

        unsafe {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let s = |v| scale(v, self.dpi.max(96));
            let w = r.right * 96 / self.dpi.max(96);
            let height = r.bottom * 96 / self.dpi.max(96);
            self.place(h, w, height);
            let mid = w / 2;
            let cy = height / 2;
            for (id, l, t, a, b) in [
                (REPORT, 20, 90, w - 40, height - 165),
                (29, w - 202, height - 53, 180, 34),
                (30, 20, height - 53, 152, 34),
                (FIELD, mid - 212, cy - 6, 424, 30),
                (RESET_NAME, mid - 212, cy + 50, 138, 34),
                (CANCEL, mid + 6, cy + 50, 98, 34),
                (OK, mid + 112, cy + 50, 100, 34),
            ] {
                move_control(child(h, id), s(l), s(t), s(a), s(b));
            }
            self.reveal(h);
            redraw_layout(h)
        }
    }
    fn draw(&mut self, d: &DRAWITEMSTRUCT) {
        if d.CtlID == 45 {
            self.grid.bar(d)
        } else if d.CtlID != LIST as u32 && !self.explorer_button(d) {
            button(d, self.fonts[0], self.dpi)
        }
    }
    fn start(&mut self, h: HWND, paths: Vec<PathBuf>, commit: bool) {
        if self.dialog != 0
            || self.patch_notes
            || self.checking.is_some()
            || self.panel.is_some()
            || self.rx.is_some()
            || paths.is_empty()
        {
            return;
        }
        self.preview = paths.clone();
        self.committing = commit;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.mode(h, true);
        title(
            h,
            REPORT,
            if commit {
                "Copying files…"
            } else {
                "Checking files and saved settings…"
            },
        );
        let hwnd = h as usize;
        thread::spawn(move || {
            let mut s = String::new();
            for p in paths {
                s += &format!(
                    "{}\n{}\n\n",
                    p.display(),
                    import(&p, commit).unwrap_or_else(|e| format!("Skipped | {e:#}"))
                );
            }
            if commit {
                let _ = save("migration.txt", s.as_bytes());
            }
            let _ = tx.send(Ok(s));
            unsafe {
                PostMessageW(hwnd as _, DONE, 0, 0);
            }
        });
    }
    fn remove(&mut self, h: HWND) -> Result<()> {
        if self.report || self.rx.is_some() || self.panel.is_some() {
            return Ok(());
        }
        let Some(item) = self.entries.get(self.selected) else {
            return Ok(());
        };
        ensure!(
            self.grid
                .shown
                .get(sendto(h, LIST, LB_GETCURSEL, 0, 0) as usize)
                == Some(&self.selected),
            "Select the wallpaper again."
        );
        let id = item.id.clone();
        let action = if Config::load()?.selected == id {
            "Playback will stop. No other wallpaper will start automatically.\n\n"
        } else {
            ""
        };
        let question = format!(
            "Remove “{}” from smiley.exe?\n\n{action}This permanently deletes smiley.exe’s imported copy and its saved settings. Your source files and Lively library will stay untouched.\n\n{}  •  {}",
            self.name(self.selected),
            item.backend(),
            &id[..12]
        );
        let question = if let Some(reason) = item.damage() {
            format!(
                "{question}\n\nDamaged import: {id}\n{reason}\nAfter removal, you can import the original package again."
            )
        } else {
            question
        };
        if !ask(h, &question) {
            return Ok(());
        }
        // Drop any cached images before changing the library.
        self.grid.cache.clear();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.removing = self.grid.shown.iter().position(|&i| i == self.selected);
        self.mode(h, true);
        title(h, REPORT, "Removing wallpaper…");
        let hwnd = h as usize;
        thread::spawn(move || {
            let _ = tx.send(remove_import(&id).map(|_| String::new()));
            unsafe {
                PostMessageW(hwnd as _, DONE, 0, 0);
            }
        });
        Ok(())
    }
    fn done(&mut self, h: HWND) -> Result<()> {
        let result = self.rx.take().context("Missing library operation")?.recv();
        if self.removing.is_some() {
            self.populate(h);
            self.removing = None;
            self.mode(h, false);
            refresh(child(h, LIST));
            refresh(child(h, 45));
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(child(
                    h,
                    if self.entries.is_empty() { 20 } else { LIST },
                ));
                SetTimer(h, 1, 500, None);
            }
            result??;
            return Ok(());
        }
        let report = result??;
        if self.committing {
            self.preview.clear();
            self.populate(h);
        } else if !report.contains("Ready |") {
            self.preview.clear()
        }
        let intro = if self.committing {
            "Copy complete. Originals untouched."
        } else {
            "Review before copying. Imported apps and web pages require separate trust."
        };
        title(
            h,
            REPORT,
            &format!("{intro}\r\n\r\n{}", report.replace('\n', "\r\n")),
        );
        self.mode(h, true);
        Ok(())
    }
    fn apply(&mut self, h: HWND) -> Result<()> {
        let item = self
            .entries
            .get(self.selected)
            .context("Choose or import a wallpaper first")?;
        ensure!(
            item.damage().is_none(),
            "Damaged import cannot play. See Diagnostics or remove it first."
        );
        let current = Config::load()?;
        let grant = item.requires_trust() && !current.trusted.contains(&item.id);
        if grant {
            let question = format!(
                "Trust this exact {} package and its arguments?\n\n{}\n{}\n{}\n\nSHA-256  {}\n\nApplications run with your user permissions. Web pages can access the network. Only continue if you trust the source.",
                item.backend(),
                item.info.title,
                item.entry.display(),
                item.info.arguments.as_deref().unwrap_or(""),
                item.id
            );
            if !ask(h, &question) {
                return Ok(());
            }
        }
        let display = sendto(h, DISPLAY, CB_GETCURSEL, 0, 0) as usize;
        let mode = sendto(h, POLICY, CB_GETCURSEL, 0, 0);
        let edit = SelectionEdit {
            id: item.id.clone(),
            grant,
            display: self
                .screens
                .get(display)
                .context("Choose a display")?
                .clone(),
            choose_display: display != self.shown_display
                || (!current.screen.is_empty() && !self.screens.contains(&current.screen)),
            policy: (mode != self.shown_policy).then_some(mode),
        };
        let (tx, rx) = channel();
        self.checking = Some(rx);
        let hwnd = h as usize;

        thread::spawn(move || {
            let _ = tx.send(edit.commit());
            unsafe {
                PostMessageW(hwnd as _, APPLY_DONE, 0, 0);
            }
        });
        Ok(())
    }
    fn update_button(&self, h: HWND) {
        title(
            h,
            UPDATE,
            if self.update_job.is_some() && self.update_manual {
                "Checking / downloading..."
            } else if self.staged_update.is_some() {
                "Install update"
            } else if self.update_release.is_some() {
                "Update available!"
            } else {
                "Check for updates"
            },
        );
        unsafe {
            EnableWindow(
                child(h, UPDATE),
                (self.update_job.is_none() && self.pending_update.is_none()) as _,
            );
        }
        refresh(child(h, UPDATE));
    }
    fn start_update_check(&mut self, h: HWND, manual: bool) {
        if self.update_job.is_some() {
            return;
        }
        if !updates::installed() {
            if manual {
                alert(
                    h,
                    "The updater is available in installed versions of Smiley. Portable copies can download a new release directly from GitHub.",
                );
            }
            return;
        }
        self.update_manual = manual;
        let (tx, rx) = channel();
        self.update_job = Some(rx);
        self.update_button(h);
        let hwnd = h as usize;
        thread::spawn(move || {
            let result = if manual {
                updates::check()
            } else {
                updates::check_silent()
            };
            let _ = tx.send(result.map(UpdateResult::Checked));
            unsafe {
                PostMessageW(hwnd as _, UPDATE_DONE, 0, 0);
            }
        });
    }
    fn update_command(&mut self, h: HWND) -> Result<()> {
        if self.report || self.panel.is_some() || self.update_job.is_some() {
            return Ok(());
        }
        if let Some(staged) = self.staged_update.take() {
            if !ask(h,&format!("Install Smiley {} now?

The manager and wallpaper host will close, the new version will be installed separately, and your existing library and settings will be kept. The previous version remains available.", staged.release.version())){
                self.staged_update=Some(staged);
                return Ok(());
            }
            self.pending_update = Some(updates::Pending::prepare(staged)?);
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            return Ok(());
        }
        if let Some(release) = self.update_release.clone() {
            if !ask(h,&format!("Smiley {} is available.

Download and verify the official GitHub installer ({:.1} MiB)? Manual installation requires confirmation. Automatic updates are applied on a future cold start.",release.version(),release.size as f64/1048576.0)){return Ok(());}
            let (tx, rx) = channel();
            self.update_job = Some(rx);
            self.update_manual = true;
            self.update_button(h);
            let hwnd = h as usize;
            thread::spawn(move || {
                let _ = tx.send(updates::download(release).map(UpdateResult::Downloaded));
                unsafe {
                    PostMessageW(hwnd as _, UPDATE_DONE, 0, 0);
                }
            });
        } else {
            self.start_update_check(h, true);
        }
        Ok(())
    }
    fn finish_update_job(&mut self, h: HWND) {
        let Some(rx) = self.update_job.take() else {
            return;
        };
        let manual = std::mem::take(&mut self.update_manual);
        match rx.recv() {
            Ok(Ok(UpdateResult::Checked(release))) => {
                self.update_release = if manual {
                    release
                } else {
                    updates::cached().or(release)
                };
                if manual && self.update_release.is_none() {
                    alert(
                        h,
                        &format!("Smiley {} is up to date.", env!("CARGO_PKG_VERSION")),
                    );
                }
            }
            Ok(Ok(UpdateResult::Downloaded(staged))) => {
                self.staged_update = Some(staged);
                if manual {
                    alert(
                        h,
                        "Installer verified. Click Install update when you're ready.",
                    );
                }
            }
            Ok(Err(e)) => {
                if manual {
                    alert(
                        h,
                        &format!(
                            "Update unavailable.
{e:#}

Your current installation has not changed."
                        ),
                    );
                }
            }
            Err(_) => {
                if manual {
                    alert(
                        h,
                        "Update check ended unexpectedly. Your current installation has not changed.",
                    );
                }
            }
        }
        self.update_button(h);
    }
    fn command(&mut self, h: HWND, id: usize) -> Result<()> {
        if self.patch_notes {
            return if id == 30 {
                self.close_patch_notes(h, true)
            } else {
                Ok(())
            };
        }
        if self.rx.is_some()
            || self.checking.is_some() && !matches!(id, LIST | SEARCH | CLEAR | ALL | STARS)
            || self.dialog != 0 && !matches!(id, CANCEL | OK | RESET_NAME)
        {
            return Ok(());
        }
        match id {
            FOLD..=DETAIL if !self.report => {
                self.view_command(h, id)?;
                return Ok(());
            }
            LIST => self.pick(h, sendto(h, LIST, LB_GETCURSEL, 0, 0) as usize),
            SEARCH | CLEAR | ALL | STARS => {
                if id == CLEAR {
                    title(h, SEARCH, "");
                    unsafe {
                        SetFocus(child(h, SEARCH));
                    }
                }
                if id == ALL || id == STARS {
                    self.grid.only = id == STARS;
                    self.view.recent = false;
                    if id == ALL {
                        self.view.kind = 0;
                    }
                }
                self.grid.query = value(h, SEARCH);
                self.filter(h);
                return Ok(());
            }
            STAR => self.edit_tag(h, None)?,
            RENAME | 27 | CANCEL | RESET_NAME | OK => return self.dialog_action(h, id),
            20 | 22 => {
                if let Some(p) = choose(h, id == 22) {
                    self.start(h, vec![p], false)
                }
            }
            21 => {
                let mut paths = detect();
                if paths.is_empty() {
                    paths.extend(choose(h, true));
                }
                self.start(h, paths, false);
            }
            23 => self.apply(h)?,
            REMOVE => self.remove(h)?,
            UPDATE => self.update_command(h)?,
            24 => send(PAUSE)?,
            25 => send(RESUME)?,
            26 => {
                self.preview.clear();
                // Refresh on explicit Diagnostics, not an idle health scanner.
                self.populate(h);
                let mut damage = String::new();
                for item in &self.entries {
                    if let Some(reason) = item.damage() {
                        damage += &format!("\n{}\n{reason}\n", item.id);
                    }
                }
                if !damage.is_empty() {
                    damage = format!(
                        "\nDamaged imports (not playable). Use All, select the damaged card, then Delete after reviewing the confirmation. Reimport the original to restore it.\n{damage}"
                    );
                }
                let recovery = if self.recovery_report.is_empty() {
                    String::new()
                } else {
                    format!("\nInterrupted removal recovery\n{}\n", self.recovery_report)
                };
                self.mode(h, true);
                title(
                    h,
                    REPORT,
                    &format!(
                          "{}\n\n{}\nData folder   {}\n{}{}{damage}{recovery}\nLast import\n{}",
                        fs::read_to_string(home().join("status.txt")).unwrap_or_default(),
                        describe(),
                        home().display(),
                          fs::read_to_string(home().join("video-error.txt"))
                              .map(|error| format!("\nLast recorded video error (may be from an earlier session)\n{error}\n"))
                              .unwrap_or_default(),
                        fs::read_to_string(home().join("web-error.txt"))
                            .map(|error| format!("\nLast recorded Web issue (may be from an earlier session)\n{error}\n"))
                            .unwrap_or_default(),
                        fs::read_to_string(home().join("migration.txt")).unwrap_or_default()
                    )
                    .replace('\n', "\r\n"),
                );
            }
            28 | 31 => {
                let mut editor = Panel::new(
                    if id == 31 {
                        Some(
                            self.entries
                                .get(self.selected)
                                .context("Select a wallpaper")?,
                        )
                    } else {
                        None
                    },
                    &self.screens,
                )?;
                self.mode(h, true);
                show(h, REPORT, false);
                show(h, 30, false);
                if id == 31 {
                    editor.heading = self.name(self.selected).to_owned();
                }
                self.panel = Some(editor);
                self.panel
                    .as_ref()
                    .unwrap()
                    .mount(h, self.fonts[0], self.dpi);
            }
            BACK => {
                Panel::clear(h);
                self.panel = None;
                self.displays(h);
                self.display_policy(h);
                self.mode(h, false);
                self.layout(h);
                if self.view.recent || self.view.sort == SORT_TIME {
                    self.filter(h);
                }
            }
            RESET | PREV | NEXT => {
                if let Some(editor) = &mut self.panel {
                    editor.navigate(id)?;
                    editor.mount(h, self.fonts[0], self.dpi);
                }
            }
            200..=206 => {
                if let Some(editor) = &mut self.panel {
                    editor.change(h, id, &self.screens)?;
                    if editor.general {
                        self.view.read_preferences();
                        self.animation(h);
                    }
                }
            }
            29 => self.start(h, self.preview.clone(), true),
            30 => {
                self.preview.clear();
                self.mode(h, false);
            }
            _ => {}
        }
        self.available(h);
        refresh(h);
        unsafe {
            SetTimer(h, 1, 1300, None);
        }
        Ok(())
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    unsafe {
        match m {
            WM_GETMINMAXINFO => {
                let d = GetDpiForWindow(h) as i32;
                (*(b as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: scale(870, d),
                    y: scale(704, d),
                };
                0
            }
            WM_MEASUREITEM => {
                (*(b as *mut MEASUREITEMSTRUCT)).itemHeight =
                    scale(84, GetDpiForWindow(h) as i32).min(255) as u32;
                1
            }
            x if retained_message(x) => {
                receive_ui_event(UiEvent {
                    h,
                    message: x,
                    a,
                    b,
                });
                0
            }
            WM_SHOWWINDOW if a == 0 => {
                ui(|u| {
                    u.stop_scroll(h);
                    KillTimer(h, CODE_TIMER);
                    u.stop_fx(h);
                    if u.dialog == 3 {
                        u.exit(h)
                    }
                });
                DefWindowProcW(h, m, a, b)
            }
            WM_SIZE if a == SIZE_MINIMIZED as usize => {
                ui(|u| {
                    u.stop_scroll(h);
                    KillTimer(h, CODE_TIMER);
                    u.stop_fx(h);
                    if u.dialog == 3 {
                        u.exit(h)
                    }
                });
                0
            }
            WM_MOUSEWHEEL => {
                if IsWindowVisible(child(h, LIST)) != 0 {
                    SendMessageW(child(h, LIST), m, a, b);
                }
                0
            }
            WM_SIZE => {
                ui(|u| {
                    u.layout(h);
                    u.animation(h);
                });
                0
            }
            WM_SETTINGCHANGE => {
                ui(|u| {
                    u.fx.motion_preference();
                    if u.fx.reduced {
                        u.stop_scroll(h);
                    }
                    u.animation(h);
                    refresh(h);
                });
                DefWindowProcW(h, m, a, b)
            }
            WM_DISPLAYCHANGE => {
                ui(|u| {
                    u.displays(h);
                    if u.panel.is_some() {
                        let _ = u.command(h, BACK);
                    }
                });
                0
            }
            WM_DPICHANGED => {
                let r = *(b as *const RECT);
                ui(|u| {
                    u.fonts(h);
                    if let Some(p) = &u.panel {
                        p.mount(h, u.fonts[0], u.dpi);
                    }
                });
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                0
            }
            WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                SetBkColor(a as _, BG);
                SetTextColor(a as _, WHITE);
                UI.with(|u| {
                    u.try_borrow()
                        .map_or(GetStockObject(BLACK_BRUSH) as _, |x| x.brush as _)
                })
            }
            WM_ERASEBKGND => 1,
            WM_DRAWITEM => {
                ui(|u| u.draw(&*(b as *const DRAWITEMSTRUCT)));
                1
            }
            WM_PAINT => {
                if UI.with(|u| u.try_borrow().is_err()) {
                    ValidateRect(h, null());
                } else {
                    ui(|u| u.paint(h));
                }
                0
            }
            WM_TIMER if a == CODE_TIMER => {
                ui(|u| u.type_tick(h));
                0
            }
            WM_SHOWWINDOW if a != 0 => {
                ui(|u| u.animation(h));
                DefWindowProcW(h, m, a, b)
            }
            WM_TIMER if a == UPDATE_TIMER => {
                ui(|u| {
                    if host().is_null() {
                        u.start_update_check(h, false);
                    }
                });
                0
            }
            WM_TIMER if a == SCROLL_TIMER => {
                ui(|u| u.scroll_tick(h));
                0
            }
            WM_TIMER if a == 2 => {
                ui(|u| u.tick(h));
                0
            }
            WM_TIMER => {
                KillTimer(h, 1);
                ui(|u| {
                    u.available(h);
                    u.read_status(h);
                });
                refresh(h);
                0
            }
            WM_HSCROLL if b != 0 => {
                let id = GetDlgCtrlID(b as _);
                if (200..=206).contains(&id) && child(h, id as _) == b as HWND {
                    PostMessageW(h, WM_APP + 19, id as _, b);
                }
                0
            }
            WM_COMMAND => {
                let id = a & 65535;
                if UI.with(|u| u.try_borrow().is_ok())
                    && (a >> 16 == 0
                        || (id == SEARCH && a >> 16 == EN_CHANGE as usize)
                        || (id == LIST && a >> 16 == LBN_SELCHANGE as usize)
                        || ((200..=206).contains(&id)
                            && matches!((a >> 16) as u32, CBN_SELCHANGE | EN_CHANGE)))
                {
                    PostMessageW(h, WM_APP + 19, a & 65535, 0);
                }
                0
            }
            x if x == WM_APP + 19 => {
                if b != 0 && child(h, a) != b as HWND {
                    return 0;
                }
                ui(|u| {
                    let result = u.command(h, a);
                    if b != 0 {
                        let transient = result
                            .as_ref()
                            .err()
                            .and_then(|e| e.downcast_ref::<std::io::Error>())
                            .is_some_and(|e| matches!(e.raw_os_error(), Some(5 | 32 | 33)));
                        if retry_slider(b as HWND, transient) {
                            return;
                        }
                    }
                    if let Err(e) = result {
                        alert(h, &format!("{e:#}"))
                    }
                });
                0
            }
            WM_DROPFILES => {
                let mut paths = vec![];
                for i in 0..DragQueryFileW(a as _, u32::MAX, null_mut(), 0) {
                    let mut b = [0; 32768];
                    let n = DragQueryFileW(a as _, i, b.as_mut_ptr(), 32768);
                    paths.push(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])));
                }
                DragFinish(a as _);
                ui(|u| u.start(h, paths, false));
                0
            }
            WM_DESTROY => {
                KillTimer(h, UPDATE_TIMER);
                KillTimer(h, SCROLL_TIMER);
                KillTimer(h, 2);
                KillTimer(h, 1);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(h, m, a, b),
        }
    }
}
fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--silent-update-check") {
        if updates::installed() {
            let _ = updates::check_silent();
            updates::notify_manager();
        }
        return Ok(());
    }
    let Some(startup) = updates::begin("Smiley.exe")? else {
        return Ok(());
    };
    if smiley::installation::stable_manager().is_some() {
        let _ = pin_identity::process_identity();
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        if let Err(e) = upgrade() {
            alert(
                null_mut(),
                &format!(
                    "Library migration did not finish.\n{e:#}\nThe original library is unchanged."
                ),
            );
            return Ok(());
        }
        let _g = GraphicsToken::start();
        let class = ui_name();
        let name = class.as_ptr();
        let confirm = std::env::args().nth(1).as_deref() == Some("--confirm-exit");
        let lock = windows_sys::Win32::System::Threading::CreateMutexW(null(), 0, name);
        ensure!(!lock.is_null(), "Cannot reserve the library window");
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let ready = startup.claim_role();
        if existing || !FindWindowW(name, null()).is_null() {
            // Bounded compatibility wait for a manager that owns the mutex but
            // has not registered its window yet. Never claim a lost request worked.
            let mut delivery = Err(anyhow::anyhow!(
                "The library did not become ready. Try the request again."
            ));
            for _ in 0..80 {
                let target = FindWindowW(name, null());
                if !target.is_null() {
                    delivery = deliver_library_request(target, confirm);
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(25));
            }
            CloseHandle(lock);
            if let Err(e) = &delivery {
                alert(null_mut(), &format!("{e:#}"));
            }
            return delivery;
        }
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hIcon: LoadIconW(GetModuleHandleW(null()), 101usize as _),
            lpszClassName: name,
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let d = GetDpiForSystem() as i32;
        let width = scale(1440, d)
            .min(GetSystemMetrics(SM_CXSCREEN) - scale(26, d))
            .max(scale(870, d));
        let height = scale(900, d)
            .min(GetSystemMetrics(SM_CYSCREEN) - scale(72, d))
            .max(scale(704, d));
        let h = CreateWindowExW(
            0,
            name,
            w!("Smiley.EXE  /  Wallpaper library"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            (GetSystemMetrics(SM_CXSCREEN) - width).max(0) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - height).max(0) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        ensure!(!h.is_null(), "Cannot open library");
        // The HWND now exists: an Exit request during import stays in its Win32
        // queue until the library is populated and the normal message loop runs.
        // Restore only validated incomplete removal transactions before
        // registering starters or populating the library. Exit-only launches
        // deliberately leave recovery for the next normal manager open.
        let recovery_report = if confirm {
            String::new()
        } else {
            recover_interrupted_removals()
                .unwrap_or_else(|e| format!("Interrupted removal recovery deferred: {e:#}"))
        };
        let fresh_library =
            !home().join("settings.json").exists() && !home().join("library").exists() && !confirm;
        let seed_error = if confirm {
            None
        } else {
            seed_favorites().err()
        };
        SendMessageW(
            h,
            WM_SETICON,
            ICON_SMALL as _,
            LoadImageW(
                GetModuleHandleW(null()),
                101usize as _,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            ) as _,
        );
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as _, &BG as *const _ as _, 4);
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            &1i32 as *const _ as _,
            4,
        );
        ui(|u| {
            u.view = View::load(fresh_library);
            u.setup(h);
            u.layout(h);
            u.read_status(h);
        });
        if let Some(launcher) = smiley::installation::stable_manager() {
            let _ = pin_identity::window_identity(windows::Win32::Foundation::HWND(h), &launcher);
        }
        ShowWindow(h, SW_SHOWNORMAL);
        if updates::installed() {
            SetTimer(h, UPDATE_TIMER, updates::INTERVAL_MS, None);
        }
        if confirm {
            PostMessageW(h, CONFIRM_EXIT, 0, 0);
        } else {
            ui(|u| {
                u.recovery_report = recovery_report;
                let mut startup_report = u.recovery_report.clone();
                if let Some(e) = &seed_error {
                    startup_report += &format!(
                        "\nBundled Favorites could not finish importing. Reopen the library to retry.\n{e:#}"
                    );
                }
                if !startup_report.is_empty() {
                    // A modal popup before the message loop can strand a tray
                    // request. Show a dismissible report in the actual manager.
                    u.mode(h, true);
                    title(h, REPORT, &startup_report.replace('\n', "\r\n"));
                } else if !u.show_patch_notes(h) {
                    u.effect(h, 1);
                }
                u.start_update_check(h, false);
            });
        }
        ready()?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if matches!(msg.message, WM_KEYDOWN | WM_LBUTTONDOWN) {
                let mut used = false;
                ui(|u| {
                    if u.fx.kind == 1 {
                        u.stop_fx(h);
                        refresh(h);
                        if msg.wParam == 27 {
                            used = true;
                            return;
                        }
                    }
                    if msg.message != WM_KEYDOWN {
                        return;
                    }
                    let key = msg.wParam;
                    let focus = GetFocus();
                    let mut cmd = 0;
                    if u.patch_notes {
                        if matches!(key, 13 | 27) {
                            cmd = 30;
                        }
                    } else if u.dialog != 0 {
                        if key == 27 {
                            cmd = CANCEL
                        }
                        if key == 13 {
                            cmd = if focus == child(h, OK) || focus == child(h, FIELD) {
                                OK
                            } else if focus == child(h, RESET_NAME) {
                                RESET_NAME
                            } else {
                                CANCEL
                            }
                        }
                    } else if u.panel.is_some() {
                        if key == 27 {
                            cmd = BACK
                        }
                    } else if !u.report {
                        let ctrl = GetKeyState(17) < 0;
                        if key == 70 && ctrl {
                            SetFocus(child(h, SEARCH));
                            sendto(h, SEARCH, EM_SETSEL, 0, -1);
                            used = true;
                        } else if key == 27 && !u.grid.query.is_empty() {
                            cmd = CLEAR
                        } else if key == 13 && focus == child(h, SEARCH) {
                            SetFocus(child(h, LIST));
                            used = true
                        } else if key == 113 {
                            cmd = RENAME
                        } else if focus == child(h, LIST) {
                            cmd = match key {
                                13 => 23,
                                32 => STAR,
                                46 => REMOVE,
                                _ => 0,
                            };
                        }
                    }
                    if cmd != 0 {
                        if IsWindowEnabled(child(h, cmd)) != 0 {
                            PostMessageW(h, WM_APP + 19, cmd, 0);
                        }
                        used = true;
                    }
                });
                if used {
                    continue;
                }
            }
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        ui(|u| {
            u.grid.cache.clear();
            u.fx.free();
            DeleteObject(u.brush);
            for f in u.fonts {
                DeleteObject(f);
            }
        });
        let mut pending = None;
        ui(|u| pending = u.pending_update.take());
        CloseHandle(lock);
        CoUninitialize();
        if let Some(update) = pending
            && let Err(e) = update.run()
        {
            alert(
                null_mut(),
                &format!(
                    "Update did not complete.\n{e:#}\n\nThe previous Smiley version remains available."
                ),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod release_note_tests {
    use super::*;
    #[test]
    fn current_release_notes_are_bundled_and_scoped() {
        let notes = release_notes(CHANGELOG, VERSION).expect("Missing current release notes");
        assert!(notes.contains("SHUTDOWN"));
        assert!(notes.contains("15 seconds"));
        assert!(notes.contains("refresh"));
        assert!(!notes.contains("individual completion receipts"));
        assert_eq!(VERSION, "0.4.7");
        assert!(!notes.contains("Amber Raptor (DinoEye Amber)"));
        assert!(!notes.contains("silently download eligible releases"));
    }

    #[test]
    fn release_notes_match_an_exact_version_and_marker_is_versioned() {
        let sample = "# Notes\n## 1.0.0-rc.40\nwrong\n## 1.0.0 (stable)\nstable\n## 1.0.0-rc.4 (test)\nright\n## 1.0.0-rc.3\nold\n";
        assert_eq!(release_notes(sample, "1.0.0").as_deref(), Some("stable"));
        assert_eq!(
            release_notes(sample, "1.0.0-rc.4").as_deref(),
            Some("right")
        );
        assert!(release_notes(sample, "1.0.0-rc.5").is_none());
        assert_ne!(notes_marker("1.0.0-rc.4"), notes_marker("1.0.0-rc.5"));
    }
}

#[cfg(test)]
mod apply_animation_tests {
    use super::*;

    fn config(id: &str, screen: &str) -> Config {
        Config {
            selected: id.into(),
            screen: screen.into(),
            ..Default::default()
        }
    }

    #[test]
    fn selection_commit_preserves_settings_and_honours_latest_trust() -> Result<()> {
        use std::{fs, os::windows::fs::OpenOptionsExt, process::Command};
        if std::env::var_os("SMILEY_APPLY_COMMIT_TEST").is_none() {
            let dir = std::env::temp_dir().join(format!(
                "smiley-apply-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed()?.as_nanos()
            ));
            fs::create_dir(&dir)?;
            let result = Command::new(std::env::current_exe()?)
                .args(["--exact", "apply_animation_tests::selection_commit_preserves_settings_and_honours_latest_trust"])
                .env("SMILEY_APPLY_COMMIT_TEST", &dir)
                .env("SMILEY_HOME", dir.join("data")).status();
            fs::remove_dir_all(dir)?;
            assert!(result?.success());
            return Ok(());
        }
        let root = PathBuf::from(std::env::var_os("SMILEY_APPLY_COMMIT_TEST").unwrap());
        assert_eq!(home(), root.join("data"));
        let source = root.join("source");
        fs::create_dir(&source)?;
        fs::write(source.join("index.html"), "<p>local fixture</p>")?;
        fs::write(
            source.join("LivelyInfo.json"),
            r#"{"Type":1,"Title":"Local","FileName":"index.html"}"#,
        )?;
        import(&source, true)?;
        let id = items().pop().context("fixture was not imported")?.id;
        let edit = |grant| SelectionEdit {
            id: id.clone(),
            grant,
            display: "old display".into(),
            choose_display: false,
            policy: None,
        };
        let path = home().join("settings.json");
        assert!(Config::load()?.selected.is_empty());
        let old = edit(false); // Manager opened before settings changed.
        let saved = br#"{"selected":"old","trusted":["unrelated"],"screen":"new display","fullscreen":2,"pointer":2,"slow_input":true,"stop":true,"future":{"keep":1}}"#;
        fs::write(&path, saved)?;
        assert!(old.commit().is_err(), "old trust must never be restored");
        assert_eq!(fs::read(&path)?, saved);
        let lock = fs::File::options().read(true).share_mode(0).open(&path)?;
        assert!(edit(true).commit().is_err());
        drop(lock);
        assert_eq!(fs::read(&path)?, saved);
        fs::write(&path, "{broken")?;
        assert!(edit(true).commit().is_err());
        assert_eq!(fs::read(&path)?, b"{broken");
        fs::write(&path, saved)?;
        let guard = LibraryEdit::begin()?;
        assert!(edit(true).commit().is_err());
        drop(guard);
        assert_eq!(fs::read(&path)?, saved);
        edit(true).commit()?;
        let current = Config::load()?;
        assert_eq!(current.selected, id);
        assert_eq!(current.trusted, vec!["unrelated".to_string(), id]);
        assert_eq!(current.screen, "new display");
        assert!(current.slow_input && current.stop && !current.always);
        assert_eq!((current.pointer, current.fullscreen), (2, 2));
        assert_eq!(current.extra["future"]["keep"], 1);

        // Reuse this isolated imported fixture. Duplicate titles must not
        // identify a package, and broken entries always retain their own label.
        let mut web = Item::load(&current.selected)?;
        web.id = "b".repeat(64);
        let mut image = web.clone();
        image.id = "a".repeat(64);
        image.info.kind = 12;
        image.entry = PathBuf::from("tile.jpg");
        let broken = "c".repeat(64);
        fs::create_dir(home().join("library").join(&broken))?;
        let damaged = catalog_items()
            .into_iter()
            .find(|i| i.id == broken)
            .unwrap();
        assert!(damaged.damage().is_some());
        let rows = vec![web.clone(), image, web, damaged];
        let mut tags = vec![smiley::catalog::Tag::default(); 4];
        tags[0].favorite = true;
        tags[3].name = "Hidden alias".into();
        let mut v = View::default();
        assert_eq!(v.rows(&rows, &tags, "local", false), [1, 0]);
        assert_eq!(v.rows(&rows, &tags, "damaged", false), [3]);
        v.sort = SORT_TYPE;
        assert_eq!(v.rows(&rows, &tags, "", false), [3, 1, 0]);
        v.sort = SORT_TIME;
        v.rank.insert(rows[0].id.clone(), 0);
        assert_eq!(v.rows(&rows, &tags, "local", false), [0, 1]);
        v.recent = true;
        v.kind = WEB;
        assert_eq!(v.rows(&rows, &tags, "local", true), [0]);
        v.kind = IMAGE;
        assert!(v.rows(&rows, &tags, "local", true).is_empty());
        Ok(())
    }

    #[test]
    fn new_selection_gets_token_independent_of_playback_policy() {
        let from = config("a", "display");
        let mut to = config("b", "display");
        assert_eq!(apply_token(&from, &to, true, 0, 11), 11);
        to.stop = true;
        assert_eq!(apply_token(&from, &to, true, 0, 13), 13);
    }

    #[test]
    fn repeated_apply_preserves_single_pending_token() {
        let c = config("a", "display");
        assert_eq!(apply_token(&c, &c, true, 0, 11), 0);
        assert_eq!(apply_token(&c, &c, true, 7, 11), 7);
        let mut policy_only = c.clone();
        policy_only.always = true;
        assert_eq!(apply_token(&c, &policy_only, true, 0, 11), 0);
        assert_eq!(apply_token(&c, &c, false, 7, 11), 11);
        assert_eq!(apply_token(&c, &config("a", "other"), true, 7, 11), 11);
    }

    #[test]
    fn deferred_and_playing_acknowledgements_are_one_shot() {
        for outcome in [APPLIED_PLAYING, APPLIED_DEFERRED] {
            let mut request = 11;
            assert!(!consume_applied(&mut request, 9, outcome));
            assert_eq!(request, 11);
            assert!(!consume_applied(&mut request, 11, 99));
            assert_eq!(request, 11);
            assert!(consume_applied(&mut request, 11, outcome));
            assert_eq!(request, 0);
            assert!(!consume_applied(&mut request, 11, outcome));
            assert!(!consume_applied(&mut request, 0, outcome));
        }
    }
}

#[cfg(test)]
mod retained_ui_tests {
    use super::*;

    fn event(message: u32, a: usize, b: isize) -> UiEvent {
        // Tests only exercise the queue, never Win32 or the desktop.
        UiEvent {
            h: 1usize as HWND,
            message,
            a,
            b,
        }
    }

    #[test]
    fn modal_borrow_retains_critical_payloads_in_order() {
        let state = RefCell::new(Vec::new());
        let waiting = RefCell::new(VecDeque::new());
        let events = [
            event(CONFIRM_EXIT, 0, 0),
            event(SHUTDOWN_DONE, 0, 0),
            event(DONE, 0, 0),
            event(APPLY_DONE, 0, 0),
            event(APPLIED, APPLIED_DEFERRED, 189),
            event(UPDATE_DONE, 0, 0),
            event(REFRESH_STATUS, 0, 0),
            event(updates::CACHE_CHANGED, 0, 0),
            event(WM_CLOSE, 0, 0),
        ];
        let borrowed = state.borrow_mut();
        for event in events {
            assert!(retained_message(event.message));
            assert!(with_ui_event(&state, &waiting, event, |s, e| s.push(e)).is_none());
        }
        // A redundant acknowledgement with identical payload is idempotent.
        assert!(with_ui_event(&state, &waiting, events[3], |s, e| s.push(e)).is_none());
        assert!(borrowed.is_empty());
        assert_eq!(waiting.borrow().len(), events.len());
        drop(borrowed);
        for expected in events {
            let queued = waiting.borrow_mut().pop_front().unwrap();
            assert_eq!(queued, expected);
            with_ui_event(&state, &waiting, queued, |s, e| s.push(e)).unwrap();
        }
        assert_eq!(state.into_inner(), events);
        assert!(waiting.borrow().is_empty());
        for excluded in [WM_PAINT, WM_COMMAND, WM_DROPFILES, WM_TIMER, WM_DPICHANGED] {
            assert!(!retained_message(excluded));
        }
    }

    #[test]
    fn nested_modal_appends_events_without_reentering_handler() {
        let state = RefCell::new(Vec::new());
        let waiting = RefCell::new(VecDeque::new());
        let first = event(DONE, 0, 0);
        let second = event(APPLIED, APPLIED_PLAYING, 41);
        with_ui_event(&state, &waiting, first, |s, e| {
            s.push(e);
            assert!(with_ui_event(&state, &waiting, second, |s, e| s.push(e)).is_none());
            assert_eq!(*s, [first]);
        })
        .unwrap();
        let queued = waiting.borrow_mut().pop_front().unwrap();
        with_ui_event(&state, &waiting, queued, |s, e| s.push(e)).unwrap();
        assert_eq!(state.into_inner(), [first, second]);
        assert!(waiting.borrow().is_empty());
    }

    #[test]
    fn early_host_close_cannot_bypass_shutdown_confirmation() {
        let (_tx, rx) = channel();
        let mut u = Library {
            shutdown_job: Some(rx),
            ..Library::default()
        };
        assert!(!u.request_close());
        assert!(!u.close_pending);
        assert_eq!(u.take_pending_window_request(), None);
        u.shutdown_job.take();
        assert!(u.request_close());
    }
    #[test]
    fn close_waits_for_apply_and_exit_has_priority() {
        let mut u = Library::default();
        let (_tx, rx) = channel();
        u.checking = Some(rx);
        assert!(!u.request_close());
        assert!(u.close_pending);
        u.checking.take();
        assert_eq!(u.take_pending_window_request(), Some(WM_CLOSE));
        assert_eq!(u.take_pending_window_request(), None);
        assert!(u.request_close());

        let (_tx, rx) = channel();
        u.rx = Some(rx);
        assert!(!u.request_close());
        u.exit_pending = true;
        u.rx.take();
        assert_eq!(u.take_pending_window_request(), Some(CONFIRM_EXIT));
        assert_eq!(u.take_pending_window_request(), None);
    }
}
