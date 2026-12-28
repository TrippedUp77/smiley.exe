//! Stable launcher and installed-version selection. No running launcher service.
use crate::{desktop::wide, library::binary};
use anyhow::{Context, Result, ensure};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

pub const APP_ID: &str = "TrippedUp77.Smiley";
pub const POINTER: &str = "current-version.txt";
pub fn root() -> Result<PathBuf> {
    let local = if let Some(data) = env::var_os("SMILEY_HOME") {
        let data = PathBuf::from(data);
        ensure!(data.is_absolute(), "Absolute isolated path required");
        data.parent()
            .context("Missing isolated root")?
            .join("Install")
    } else {
        PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing local app data")?)
    };
    Ok(local.join("Programs").join("Smiley"))
}
pub fn valid_version(s: &str) -> bool {
    let (core, pre) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    let valid_num = |n: &str| {
        !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
            && n.parse::<u16>().is_ok()
            && (n.len() == 1 || !n.starts_with('0'))
    };
    core.split('.').count() == 3
        && core.split('.').all(valid_num)
        && pre.is_none_or(|p| p.strip_prefix("rc.").is_some_and(valid_num))
}
pub fn selected(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        matches!(name, "Smiley.exe" | "smiley-host.exe"),
        "Unknown launcher target"
    );
    let pointer = root.join(POINTER);
    ensure!(
        fs::metadata(&pointer)?.len() <= 64,
        "Invalid version pointer"
    );
    let selected = fs::read_to_string(pointer)?;
    let v = selected.trim();
    ensure!(valid_version(v), "Invalid installed version");
    let normalized = root.canonicalize()?;
    let folder = root.join(v).canonicalize()?;
    ensure!(
        folder.parent() == Some(normalized.as_path()),
        "Version directory is not in Smiley's installation"
    );
    let path = folder.join(name).canonicalize()?;
    ensure!(
        path.parent() == Some(folder.as_path()) && path.is_file(),
        "Missing installed executable"
    );
    Ok(path)
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("Missing file directory")?;
    let temp = dir.join(format!(
        ".smiley-{}-{}.tmp",
        std::process::id(),
        UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    let result = (|| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        ensure!(
            unsafe {
                MoveFileExW(
                    wide(&temp.to_string_lossy()).as_ptr(),
                    wide(&path.to_string_lossy()).as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            } != 0,
            "Could not update launcher selection"
        );
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
fn in_versioned_install(name: &str) -> Option<(PathBuf, PathBuf)> {
    let root = root().ok()?;
    let normalized = root.canonicalize().ok()?;
    let current = env::current_exe().ok()?.canonicalize().ok()?;
    let folder = current.parent()?;
    if folder.parent() != Some(normalized.as_path())
        || !folder.file_name()?.to_str().is_some_and(valid_version)
        || !current.file_name()?.eq_ignore_ascii_case(name)
    {
        return None;
    }
    Some((root, current))
}
pub fn shortcut_target(name: &str) -> PathBuf {
    let exe = format!("{name}.exe");
    if let Some((root, _)) = in_versioned_install(&exe) {
        let launcher = root.join(&exe);
        if launcher.is_file() && root.join(POINTER).is_file() {
            return launcher;
        }
    }
    binary(name)
}
pub fn stable_manager() -> Option<PathBuf> {
    let (root, _) = in_versioned_install("Smiley.exe")?;
    let path = root.join("Smiley.exe");
    (path.is_file() && root.join(POINTER).is_file()).then_some(path)
}
pub fn forward_if_redirected(name: &str) -> Result<bool> {
    // Explicit rollback means run the selected version folder itself.
    if env::args_os().any(|a| a == "--run-this-version") {
        // Startup precedes worker threads. Children inherit the opt-out.
        unsafe {
            env::set_var("SMILEY_RUN_THIS_VERSION", "1");
        }
    }
    if env::var_os("SMILEY_RUN_THIS_VERSION").is_some() {
        return Ok(false);
    }
    let Some((root, current)) = in_versioned_install(name) else {
        return Ok(false);
    };
    if !root.join(POINTER).is_file() {
        return Ok(false);
    }
    let target = selected(&root, name)?;
    if target == current {
        return Ok(false);
    }
    Command::new(target).args(env::args_os().skip(1)).spawn()?;
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_versions() {
        for s in ["0.4.1-rc.3", "0.4.1", "15.5.7-rc.10"] {
            assert!(valid_version(s));
        }
        for s in [
            "../other",
            "0.4.1/evil",
            "0.4.01",
            "0.4.1-rc.-1",
            "0.4",
            "0.4.1\\foo",
        ] {
            assert!(!valid_version(s));
        }
    }
}
