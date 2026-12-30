//! Only the first normal launch after both roles exit can activate a staged update.
use super::*;
use crate::installation::{self, POINTER, atomic_write};
use std::{
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    process::Child,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    Storage::FileSystem::FILE_SHARE_READ,
    System::Threading::CreateMutexW,
};

fn staged_path() -> PathBuf {
    crate::library::home().join(format!("update-{VERSION}.exe"))
}

// The hourly worker stages at most one complete installer. Its name and the
// on-disk metadata are hints only. Neither can authorize execution.
pub(super) fn stage(offer: Option<&Release>) -> Result<()> {
    let path = staged_path();
    let Some(release) = offer else {
        let _ = fs::remove_file(path);
        return Ok(());
    };
    cache_installer(&path, release, |file| {
        get("github.com", &release.object(), release.size, file)
    })
}

fn cache_installer(
    path: &Path,
    release: &Release,
    fetch: impl FnOnce(&mut fs::File) -> Result<u64>,
) -> Result<()> {
    if verify_file(path, release).is_ok() {
        return Ok(());
    }
    let tmp = path.with_extension("partial");
    let _ = fs::remove_file(&tmp);
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        let n = fetch(&mut file)?;
        ensure!(n == release.size, "Truncated download");
        file.sync_all()?;
        drop(file);
        verify_file(&tmp, release)?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub(super) fn verify_file(path: &Path, release: &Release) -> Result<fs::File> {
    use std::os::windows::fs::MetadataExt;
    let f = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file()
            && meta.file_attributes() & 0x400 == 0
            && f.metadata()?.len() == release.size,
        "Installer file or length changed"
    );
    ensure!(
        hash_file(path)?.eq_ignore_ascii_case(&release.digest),
        "Installer SHA-256 mismatch"
    );
    Ok(f)
}

pub struct Startup {
    _lock: Option<super::CheckLock>,
    ready: Option<OwnedHandle>,
}
const TRIAL_ARG: &str = "--smiley-update-trial=";
const READY_MS: u32 = 15_000;

fn trial_event_name(role: &str, token: &str) -> Result<Vec<u16>> {
    ensure!(
        matches!(role, "Smiley.exe" | "smiley-host.exe")
            && token.len() == 40
            && token.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid update handoff"
    );
    Ok(wide(&format!(r"Local\Smiley.UpdateTrial.{role}.{token}")))
}

fn trial_startup(role: &str, token: &str) -> Result<Startup> {
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW};
    let event_name = trial_event_name(role, token)?;
    let root = installation::root()?.canonicalize()?;
    let folder = root.join(VERSION).canonicalize()?;
    let intended = folder.join(role).canonicalize()?;
    ensure!(
        folder.parent() == Some(root.as_path())
            && intended.parent() == Some(folder.as_path())
            && std::env::current_exe()?.canonicalize()? == intended,
        "Unrecognised update trial executable"
    );
    let raw = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr()) };
    ensure!(!raw.is_null(), "Update handoff is no longer active");
    // The updating parent owns the normal startup mutex for this whole trial.
    // Only its expressly launched role uses this event; children do not inherit
    // a process-wide opt-out, and ordinary launches still serialize and forward.
    Ok(Startup {
        _lock: None,
        ready: Some(unsafe { OwnedHandle::from_raw_handle(raw) }),
    })
}

pub(super) struct TrialChild(Option<Child>);
impl Drop for TrialChild {
    fn drop(&mut self) {
        // Never terminate by name or PID lookup, only the child we spawned.
        // A later role, readiness, or pointer write can still fail.
        if let Some(child) = &mut self.0
            && child.try_wait().ok().flatten().is_none()
            && child.kill().is_ok()
        {
            let _ = child.wait();
        }
    }
}
impl TrialChild {
    fn check_alive(&mut self) -> Result<()> {
        ensure!(
            self.0
                .as_mut()
                .context("Missing update process")?
                .try_wait()?
                .is_none(),
            "Updated process exited before activation"
        );
        Ok(())
    }
}
fn await_ready(child: &mut TrialChild, event: &OwnedHandle, timeout: u32) -> Result<()> {
    use windows_sys::Win32::System::Threading::WaitForMultipleObjects;
    let handles = [
        child.0.as_ref().context("Missing child")?.as_raw_handle(),
        event.as_raw_handle(),
    ];
    match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) } {
        n if n == WAIT_OBJECT_0 + 1 => child.check_alive(),
        WAIT_OBJECT_0 => anyhow::bail!("Updated role exited before signalling readiness"),
        windows_sys::Win32::Foundation::WAIT_TIMEOUT => {
            anyhow::bail!("Updated role did not become ready in time")
        }
        _ => Err(std::io::Error::last_os_error()).context("Cannot wait for update readiness"),
    }
}
pub(super) fn trial_role(folder: &Path, role: &str) -> Result<TrialChild> {
    use windows_sys::Win32::System::Threading::CreateEventW;
    let token = format!(
        "{:08x}{:032x}",
        std::process::id(),
        UNIX_EPOCH.elapsed()?.as_nanos()
    );
    let event_name = trial_event_name(role, &token)?;
    let raw = unsafe { CreateEventW(null(), 1, 0, event_name.as_ptr()) };
    ensure!(!raw.is_null(), "Cannot create update readiness event");
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    ensure!(!exists, "Update handoff already exists");
    let mut child = TrialChild(Some(
        Command::new(folder.join(role))
            .arg(format!("{TRIAL_ARG}{token}"))
            .spawn()?,
    ));
    await_ready(&mut child, &event, READY_MS)?;
    Ok(child)
}
// Pointer publication is the commit, not a prerequisite for trying the child.
// On any earlier failure the old pointer is untouched. Uncommitted child
// handles own and cancel only those processes that participated in this trial.
fn select_when_ready(
    pointer: &Path,
    old: &str,
    next: &str,
    launch: impl FnOnce() -> Result<Vec<TrialChild>>,
) -> Result<()> {
    let mut children = launch()?;
    ensure!(!children.is_empty(), "No updated roles were launched");
    for child in &mut children {
        child.check_alive()?;
    }
    ensure!(
        fs::read_to_string(pointer)?.trim() == old,
        "Launcher selection changed"
    );
    atomic_write(pointer, next.as_bytes()).context("Could not publish the ready version")?;
    for mut child in children {
        drop(child.0.take());
    }
    Ok(())
}
impl Startup {
    pub(super) fn reserve() -> Result<Self> {
        let name = if std::env::var_os("SMILEY_HOME").is_some() {
            r"Local\Smiley.Start.1.Lab"
        } else {
            r"Local\Smiley.Start.1"
        };
        Ok(Self {
            _lock: Some(
                lock_named(name, 65000)?.context("Another installation is still in progress")?,
            ),
            ready: None,
        })
    }
    // Called just after acquiring the role mutex. Normal startups release the
    // reservation exactly as before and never create or poll a readiness event.
    pub fn claim_role(self) -> impl FnOnce() -> Result<()> {
        let ready = self.ready;
        drop(self._lock);
        move || {
            if let Some(event) = ready {
                ensure!(
                    unsafe {
                        windows_sys::Win32::System::Threading::SetEvent(event.as_raw_handle())
                    } != 0,
                    "Cannot signal update readiness"
                );
                // Do not enter the normal message loop while selection is provisional.
                // If the coordinator dies, its mutex is abandoned: exit unless the
                // durable pointer had already committed us.
                let _committed = Self::reserve()?;
                let root = installation::root()?;
                ensure!(
                    fs::read_to_string(root.join(POINTER))?.trim() == VERSION,
                    "Update trial was not committed"
                );
            }
            Ok(())
        }
    }
}
fn closed() -> bool {
    // The manager or host may already own a role mutex before creating its HWND.
    for name in [crate::control::class_name(), crate::control::ui_name()] {
        unsafe {
            let handle = CreateMutexW(null(), 0, name.as_ptr());
            if handle.is_null() {
                return false;
            }
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            CloseHandle(handle);
            if exists {
                return false;
            }
        }
    }
    true
}

// The network worker never installs. On slow or unavailable connections the
// normal launch continues and the verified download is retained for retry.
fn fresh_offer() -> Result<Release> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let _ = tx.send(check_version(VERSION));
    })?;
    rx.recv_timeout(Duration::from_millis(2500))??
        .context("Release withdrawn")
}
pub(super) fn activate(
    root: &Path,
    old: &str,
    path: &Path,
    release: &Release,
    launch: impl FnOnce(&Path) -> Result<Vec<TrialChild>>,
) -> Result<()> {
    let next = release.version();
    ensure!(
        installation::valid_version(next)
            && version(next) > version(old)
            && (old.contains('-') || !next.contains('-')),
        "Ineligible update"
    );
    let pointer = root.join(POINTER);
    ensure!(
        fs::read_to_string(&pointer)?.trim() == old && closed(),
        "Installation is in use"
    );
    let pinned = verify_file(path, release)?;
    // Setup copies and verifies a side-by-side version only. It never touches
    // existing launcher files, the selection pointer, shortcuts or user data.
    let mut setup = Command::new(path)
        .args(["--quiet", "--stage-only"])
        .spawn()?;
    ensure!(
        unsafe { WaitForSingleObject(setup.as_raw_handle(), 15000) } == WAIT_OBJECT_0,
        "Staging timed out"
    );
    let status = setup.wait()?;
    drop(pinned);
    ensure!(status.success(), "Setup failed");
    let folder = root.join(next);
    ensure!(
        folder.canonicalize()?.parent() == Some(root.canonicalize()?.as_path()),
        "Unexpected installation directory"
    );
    for file in [
        "Smiley.exe",
        "smiley-host.exe",
        "smiley-video.exe",
        "smiley-web.exe",
        "smiley-image.exe",
        "smileyctl.exe",
        "WebView2Loader.dll",
    ] {
        ensure!(folder.join(file).is_file(), "Incomplete installation");
    }
    ensure!(
        fs::read_to_string(&pointer)?.trim() == old && closed(),
        "Launch state changed"
    );
    select_when_ready(&pointer, old, next, || launch(&folder))?;
    let _ = fs::remove_file(path);
    Ok(())
}
fn attempt(name: &str) -> Result<bool> {
    let path = staged_path();
    if !path.is_file() || !closed() {
        return Ok(false);
    }
    let Some(_check) = lock_check(0)? else {
        return Ok(false);
    };
    let root = installation::root()?;
    let offer = fresh_offer()?;
    activate(&root, VERSION, &path, &offer, |folder| {
        Ok(vec![trial_role(folder, name)?])
    })?;
    Ok(true)
}
// Hold the startup reservation until the caller has acquired its role mutex.
// Permanent launchers remain unchanged, including those installed before RC7.
pub fn begin(name: &str) -> Result<Option<Startup>> {
    if let Some(arg) = std::env::args_os().nth(1)
        && let Some(token) = arg.to_str().and_then(|s| s.strip_prefix(TRIAL_ARG))
    {
        return Ok(Some(trial_startup(name, token)?));
    }
    let guard = Startup::reserve()?;
    if installation::forward_if_redirected(name)? {
        return Ok(None);
    }
    if std::env::var_os("SMILEY_RUN_THIS_VERSION").is_none()
        && std::env::args_os().len() == 1
        && installed_role(name)
        && installation::root()?.join(POINTER).is_file()
    {
        match attempt(name) {
            Ok(true) => return Ok(None),
            Err(e) => {
                let _ = crate::library::save("update-error.txt", format!("{e:#}").as_bytes());
            }
            _ => {}
        }
    }
    Ok(Some(guard))
}

#[cfg(test)]
mod tests;
