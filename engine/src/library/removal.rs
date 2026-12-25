use super::*;
use crate::control::{self, RELOAD};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
};

// Keep concurrent CLI writes out of the stop-and-remove transaction. The
// kernel releases the name when its last handle closes, even on process exit.
pub struct LibraryEdit(HANDLE);
impl LibraryEdit {
    pub fn begin() -> Result<Self> {
        let name = wide(&format!(
            r"Local\Smiley.Edit.{:x}",
            Sha256::digest(home().to_string_lossy().to_lowercase().as_bytes())
        ));
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            ensure!(!h.is_null(), "Cannot reserve the library for editing");
            let guard = Self(h);
            ensure!(
                GetLastError() != ERROR_ALREADY_EXISTS,
                "Another library change is in progress. Try again shortly."
            );
            Ok(guard)
        }
    }
}
impl Drop for LibraryEdit {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// Only locally generated path components are allowed. Never derive a deletion
// path from a manifest, entry point, original filename or import report.
fn targets(id: &str) -> Result<Vec<PathBuf>> {
    ensure!(
        id.len() == 64
            && id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "Invalid wallpaper ID"
    );
    let root = home();
    ensure!(
        root.is_absolute(),
        "Expected an absolute Smiley data folder"
    );
    regular(&root)?;
    if env::var_os("SMILEY_HOME").is_some() {
        let actual = root.canonicalize()?;
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            for name in ["Stillwater", "Lively Wallpaper"] {
                if let Ok(origin) = PathBuf::from(&local).join(name).canonicalize() {
                    ensure!(
                        !actual.starts_with(origin),
                        "Refusing to edit an original library"
                    );
                }
            }
        }
    }
    regular(&root.join("library"))?;
    let package = root.join("library").join(id);
    regular(&package)?;
    Item::load(id)?;
    let mut paths = vec![package];
    let profiles = root.join("profiles");
    if profiles.try_exists()? {
        regular(&profiles)?;
        let profile = profiles.join(id);
        if profile.try_exists()? {
            regular(&profile)?;
            ensure!(profile.is_dir(), "Invalid browser profile");
            paths.push(profile);
        }
    }
    for prefix in ["prefs", "media", "tag"] {
        let file = root.join(format!("{prefix}-{id}.json"));
        if file.try_exists()? {
            regular(&file)?;
            ensure!(file.is_file(), "Invalid settings file");
            paths.push(file);
        }
    }
    Ok(paths)
}

fn check_tree(path: &Path, depth: usize) -> Result<()> {
    regular(path)?;
    ensure!(depth <= 100, "Excessive nesting in wallpaper data");
    if path.is_dir() {
        for child in fs::read_dir(path)? {
            check_tree(&child?.path(), depth + 1)?;
        }
    } else {
        ensure!(path.is_file(), "Invalid wallpaper file");
        // Check for locked files before moving any part of the package.
        use std::os::windows::fs::OpenOptionsExt;
        File::options()
            .access_mode(DELETE)
            .open(path)
            .with_context(|| {
                format!(
                    "Cannot remove {}. Close any apps using it and try again.",
                    path.display()
                )
            })?;
    }
    Ok(())
}

fn detach(id: &str) -> Result<PathBuf> {
    // Recheck after the host stopped and WebView2 finished writing its profile.
    let paths = targets(id)?;
    for p in &paths {
        // WebView2 may finish flushing its profile after its parent exits.
        // Retry only transient Windows file errors and only during removal.
        for attempt in 0..=5 {
            let Err(e) = check_tree(p, 0) else { break };
            if attempt == 5
                || !e
                    .downcast_ref::<io::Error>()
                    .is_some_and(|v| matches!(v.raw_os_error(), Some(2 | 3 | 5 | 32 | 33)))
            {
                return Err(e);
            }
            std::thread::sleep(std::time::Duration::from_millis(65 << attempt));
        }
    }
    let staging = home().join(format!(
        ".removing-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    fs::create_dir(&staging)?;
    for (i, p) in paths.iter().enumerate() {
        // A browser subprocess may still hold the directory itself open.
        let dest = staging.join(i.to_string());
        let mut moved = fs::rename(p, &dest);
        for delay in [65, 130, 260, 520, 1040] {
            if !matches!(
                moved.as_ref().err().and_then(io::Error::raw_os_error),
                Some(5 | 32 | 33)
            ) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if regular(p).is_err() {
                break;
            }
            moved = fs::rename(p, &dest);
        }
        if let Err(e) = moved {
            for j in (0..i).rev() {
                fs::rename(staging.join(j.to_string()), &paths[j]).with_context(|| {
                    format!(
                        "Could not fully restore the import. Remaining files are in {}",
                        staging.display()
                    )
                })?;
            }
            let _ = fs::remove_dir(&staging);
            return Err(e).with_context(|| {
                format!(
                    "Cannot move {}. Close any apps using it and retry",
                    p.display()
                )
            });
        }
    }
    Ok(staging)
}

pub fn remove_import(id: &str) -> Result<()> {
    let _edit = LibraryEdit::begin()?;
    targets(id)?;
    let settings = home().join("settings.json");
    let before: Config = if settings.try_exists()? {
        read_json(&settings)?
    } else {
        Config::default()
    };
    let mut next = before.clone();
    let active = next.selected.eq_ignore_ascii_case(id);
    if active {
        next.selected.clear();
    }
    next.trusted.retain(|v| !v.eq_ignore_ascii_case(id));
    let changed = active || before.trusted != next.trusted;
    if changed {
        next.save()?;
    }
    let result = control::wait_for_reload().and_then(|()| detach(id));
    let staging = match result {
        Ok(folder) => folder,
        Err(err) => {
            if changed {
                before
                    .save()
                    .context("Could not restore the previous playback selection")?;
                if !control::host().is_null() {
                    let _ = control::send(RELOAD);
                }
            }
            return Err(err);
        }
    };
    // Nothing is destroyed until all moves succeed. Only this private folder
    // can be deleted recursively. Never remove the library or profile roots.
    fs::remove_dir_all(&staging).with_context(|| {
        format!(
            "Wallpaper removed. Windows could not finish clearing {}",
            staging.display()
        )
    })
}
