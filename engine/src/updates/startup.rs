//! Only the first normal launch after both roles exit can activate a staged update.
use super::*;
use crate::installation::{self, POINTER, atomic_write};
use std::{os::windows::fs::OpenOptionsExt, path::Path};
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
    _lock: super::CheckLock,
}
impl Startup {
    pub(super) fn reserve() -> Result<Self> {
        let name = if std::env::var_os("SMILEY_HOME").is_some() {
            r"Local\Smiley.Start.1.Lab"
        } else {
            r"Local\Smiley.Start.1"
        };
        Ok(Self {
            _lock: lock_named(name, 30000)?.context("Another installation is still in progress")?,
        })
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
    launch: impl FnOnce(&Path) -> Result<()>,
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
    use std::os::windows::io::AsRawHandle;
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
    atomic_write(&pointer, next.as_bytes())?;
    if let Err(error) = launch(&folder) {
        atomic_write(&pointer, old.as_bytes()).context("Could not restore launcher selection")?;
        return Err(error);
    }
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
        Command::new(folder.join(name))
            .args(std::env::args_os().skip(1))
            .spawn()?;
        Ok(())
    })?;
    Ok(true)
}
// Hold the startup reservation until the caller has acquired its role mutex.
// Permanent launchers remain unchanged, including those installed before RC7.
pub fn begin(name: &str) -> Result<Option<Startup>> {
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
