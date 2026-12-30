#![windows_subsystem = "windows"]
use anyhow::{Context, Result, ensure};
use smiley::{desktop::wide, library::*};
use std::{env, fs, path::PathBuf, ptr::null_mut};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{Interface, PCWSTR},
};
use windows_sys::{
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
#[path = "../pin_identity.rs"]
#[allow(dead_code)]
mod pin_identity;
include!(concat!(env!("OUT_DIR"), "/payload.rs"));
fn payload(dir: &std::path::Path, name: &str) -> Result<std::borrow::Cow<'static, [u8]>> {
    Ok(match bundled(name) {
        Some(bytes) => std::borrow::Cow::Borrowed(bytes),
        None => std::borrow::Cow::Owned(fs::read(dir.join(name))?),
    })
}
fn user_folder(id: u32) -> Result<PathBuf> {
    let mut path = [0; 260];
    unsafe {
        ensure!(
            SHGetFolderPathW(null_mut(), id as _, null_mut(), 0, path.as_mut_ptr()) >= 0,
            "Windows user folder unavailable"
        );
    }
    let dir = PathBuf::from(String::from_utf16_lossy(&path).trim_end_matches('\0'));
    ensure!(dir.is_absolute(), "Missing Windows user folder");
    Ok(dir)
}

// Migrate only existing shortcuts whose exact target is a known Smiley
// manager/host inside this installation root. Preserve custom args, names,
// descriptions, working directories and icons. Never edit Taskband registry.
fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
fn retarget_link(path: &std::path::Path, root: &std::path::Path) -> Result<bool> {
    use std::os::windows::fs::MetadataExt;
    if !path.try_exists()? || path.symlink_metadata()?.file_attributes() & 0x400 != 0 {
        return Ok(false);
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        let dest = wide(&path.to_string_lossy());
        file.Load(
            PCWSTR(dest.as_ptr()),
            windows::Win32::System::Com::STGM_READWRITE,
        )?;
        let mut target = [0; 1024];
        let mut icon = [0; 1024];
        let mut work = [0; 1024];
        let mut args = [0; 1024];
        let mut index = 0;
        link.GetPath(&mut target, null_mut(), 0)?;
        link.GetIconLocation(&mut icon, &mut index)?;
        link.GetWorkingDirectory(&mut work)?;
        link.GetArguments(&mut args)?;
        let old = PathBuf::from(String::from_utf16_lossy(&target).trim_end_matches('\0'));
        let args = String::from_utf16_lossy(&args);
        if args.contains("--run-this-version") {
            return Ok(false);
        }
        let Some(filename) = old.file_name().and_then(|n| n.to_str()) else {
            return Ok(false);
        };
        let name = if filename.eq_ignore_ascii_case("Smiley.exe") {
            "Smiley.exe"
        } else if filename.eq_ignore_ascii_case("smiley-host.exe") {
            "smiley-host.exe"
        } else {
            return Ok(false);
        };
        let new = root.join(name);
        // A stable link requires no write on subsequent upgrades.
        if same_path(&old, &new) {
            return Ok(true);
        }
        let Some(folder) = old.parent() else {
            return Ok(false);
        };
        if !folder
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(smiley::installation::valid_version)
            || !folder
                .parent()
                .is_some_and(|parent| same_path(parent, root))
            || !old.is_file()
        {
            return Ok(false);
        }
        let exe = wide(&new.to_string_lossy());
        let icon_path = PathBuf::from(String::from_utf16_lossy(&icon).trim_end_matches('\0'));
        let old_work = PathBuf::from(String::from_utf16_lossy(&work).trim_end_matches('\0'));
        link.SetPath(PCWSTR(exe.as_ptr()))?;
        if index == 0 && (icon[0] == 0 || same_path(&icon_path, &old)) {
            link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        } else {
            link.SetIconLocation(PCWSTR(icon.as_ptr()), index)?;
        }
        // SetPath can normalize the existing relative working directory.
        // Explicitly restore the original value when it is a custom directory.
        if work[0] == 0 || same_path(&old_work, folder) {
            link.SetWorkingDirectory(PCWSTR(wide(&root.to_string_lossy()).as_ptr()))?;
        } else {
            link.SetWorkingDirectory(PCWSTR(work.as_ptr()))?;
        }
        if name == "Smiley.exe" {
            pin_identity::shortcut_identity(&link)
                .context("Set Smiley taskbar application identity")?;
        }
        file.Save(PCWSTR(dest.as_ptr()), true)
            .context("Save migrated Smiley shortcut")?;
        Ok(true)
    }
}
fn migrate_links(dir: &std::path::Path, root: &std::path::Path) -> (u32, u32) {
    use std::os::windows::fs::MetadataExt;
    let Ok(meta) = dir.symlink_metadata() else {
        return (0, 0);
    };
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 1);
    };
    let mut migrated = 0;
    let mut unavailable = 0;
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|s| s.eq_ignore_ascii_case("lnk")) {
            match retarget_link(&p, root) {
                Ok(true) => migrated += 1,
                Ok(false) => {}
                Err(_) => unavailable += 1,
            }
        }
    }
    (migrated, unavailable)
}
// A crash may strand a private staging file, but never a half-written shortcut target.
// Publication must not replace a file created by a concurrent setup or the user.
fn publish_launcher(
    dest: &std::path::Path,
    expected: &str,
    write: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let dir = dest.parent().context("Missing launcher directory")?;
    let temp = dir.join(format!(
        ".smiley-launcher-{}-{}.tmp",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    let mut f = fs::File::create_new(&temp)?;
    let result = (|| -> Result<()> {
        write(&mut f)?;
        f.sync_all()?;
        drop(f);
        ensure!(
            hash_file(&temp)?.eq_ignore_ascii_case(expected),
            "Stable launcher copy failed"
        );
        if unsafe {
            MoveFileExW(
                wide(&temp.to_string_lossy()).as_ptr(),
                wide(&dest.to_string_lossy()).as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error())
                .context("Could not publish stable launcher; existing file preserved");
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
fn stable_launchers(root: &std::path::Path, payload: &[u8], sums: &str) -> Result<()> {
    use std::io::Write;
    use std::os::windows::fs::MetadataExt;
    let hash = hash_bytes(payload);
    ensure!(
        sums.lines()
            .any(|s| s.eq_ignore_ascii_case(&format!("{hash}  smiley-launcher.exe"))),
        "Stable launcher checksum mismatch"
    );
    let manifest = root.join("launcher.sha256");
    let known = if manifest.try_exists()? {
        ensure!(
            manifest.symlink_metadata()?.file_attributes() & 0x400 == 0,
            "Invalid launcher manifest"
        );
        let old = fs::read_to_string(&manifest)?;
        ensure!(
            old.trim().len() == 64 && old.trim().bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid existing launcher manifest"
        );
        old.trim().to_owned()
    } else {
        hash.clone()
    };
    for name in ["Smiley.exe", "smiley-host.exe"] {
        let dest = root.join(name);
        if dest.try_exists()? {
            ensure!(
                dest.symlink_metadata()?.file_attributes() & 0x400 == 0
                    && hash_file(&dest)?.eq_ignore_ascii_case(&known),
                "Existing stable launcher conflict: {name}. Preserved."
            );
        } else {
            // First installation or repair of the identical launcher only.
            ensure!(
                known.eq_ignore_ascii_case(&hash),
                "Previous stable launcher is missing. Restore it before upgrading."
            );
            publish_launcher(&dest, &known, |f| Ok(f.write_all(payload)?))?;
        }
    }
    if !manifest.try_exists()? {
        smiley::installation::atomic_write(&manifest, known.as_bytes())?;
    }
    Ok(())
}
fn ensure_start_link(path: PathBuf, root: &std::path::Path) -> Result<()> {
    if retarget_link(&path, root)? {
        return Ok(());
    }
    let path = if path.try_exists()? {
        path.with_file_name("smiley.exe.lnk")
    } else {
        path
    };
    if retarget_link(&path, root)? {
        return Ok(());
    }
    ensure!(
        !path.try_exists()?,
        "An unrelated Start Menu shortcut already uses the Smiley name. Preserved."
    );
    let exe = wide(&root.join("Smiley.exe").to_string_lossy());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(exe.as_ptr()))?;
        link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        link.SetWorkingDirectory(PCWSTR(wide(&root.to_string_lossy()).as_ptr()))?;
        link.SetDescription(PCWSTR(w!("Because it makes you smile.")))?;
        pin_identity::shortcut_identity(&link)
            .context("Set Smiley taskbar application identity")?;
        let save: IPersistFile = link.cast()?;
        save.Save(PCWSTR(wide(&path.to_string_lossy()).as_ptr()), true)?;
    }
    Ok(())
}
fn install() -> Result<String> {
    let dir = env::current_exe()?
        .parent()
        .context("Source folder")?
        .to_owned();
    // In a portable sandbox keep both program files and the shortcut
    // alongside the isolated data, without changing the real Start menu.
    let isolated = env::var_os("SMILEY_HOME").map(PathBuf::from);
    let local = if let Some(data) = &isolated {
        ensure!(data.is_absolute(), "Absolute data path required");
        data.parent()
            .context("Missing sandbox root")?
            .join("Install")
    } else {
        PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing local app data")?)
    };
    let root = local.join("Programs").join("Smiley");
    let folder = root.join(env!("CARGO_PKG_VERSION"));
    let (programs, startup, desktop, taskbar) = if isolated.is_some() {
        let path = local.join("Start Menu");
        fs::create_dir_all(&path)?;
        (
            path,
            local.join("Startup"),
            local.join("Desktop"),
            local.join("TaskBar"),
        )
    } else {
        (
            user_folder(CSIDL_PROGRAMS)?,
            user_folder(CSIDL_STARTUP)?,
            user_folder(CSIDL_DESKTOPDIRECTORY)?,
            user_folder(CSIDL_APPDATA)?
                .join("Microsoft")
                .join("Internet Explorer")
                .join("Quick Launch")
                .join("User Pinned")
                .join("TaskBar"),
        )
    };
    let link_path = programs.join("Smiley.lnk");
    ensure!(link_path.is_absolute(), "Missing Start Menu path");
    let manifest = payload(&dir, "SHA256SUMS.txt")?;
    let sums = std::str::from_utf8(&manifest)?;
    fs::create_dir_all(&folder)?;
    for name in [
        "Smiley.exe",
        "smiley-host.exe",
        "smiley-image.exe",
        "smiley-video.exe",
        "smiley-web.exe",
        "smileyctl.exe",
        "WebView2Loader.dll",
        "DinoEye-Amber-DX12-InputFix.zip",
        "Red-Iris-Raptor-DX12-InputFix.zip",
        "EventHorizon-Native-DX12-Lively.zip",
        "EventHorizon-Third-Party-Notices.zip",
        "THIRD-PARTY.txt",
        "README.md",
        "CHANGELOG.md",
        "COMPATIBILITY.md",
        "AFTER-ACTION.md",
        "PRIVACY.md",
        "SECURITY.md",
        "SHA256SUMS.txt",
    ] {
        let src = payload(&dir, name)?;
        let dest = folder.join(name);
        let hash = hash_bytes(&src);
        if name.ends_with(".zip") || name.ends_with(".exe") || name.ends_with(".dll") {
            ensure!(
                sums.lines()
                    .any(|s| s.eq_ignore_ascii_case(&format!("{hash}  {name}"))),
                "Checksum mismatch for {name}"
            );
        }
        if dest.try_exists()? {
            ensure!(
                hash_file(&dest)? == hash,
                "A different {name} is already installed in {}. Preserved.",
                folder.display()
            );
            continue;
        }
        use std::io::Write;
        // Interrupted staging must never strand a partial file at its final name.
        let temp = folder.join(format!(".{name}.{}.partial", std::process::id()));
        let mut output = fs::File::create_new(&temp)?;
        if let Err(e) = output.write_all(&src).and_then(|_| output.sync_all()) {
            drop(output);
            let _ = fs::remove_file(&temp);
            return Err(e.into());
        }
        drop(output);
        let result = (|| -> Result<()> {
            ensure!(hash_file(&temp)? == hash, "Copy failed for {name}");
            // MoveFileW fails if a different installer has already created dest.
            ensure!(
                unsafe {
                    windows_sys::Win32::Storage::FileSystem::MoveFileW(
                        wide(&temp.to_string_lossy()).as_ptr(),
                        wide(&dest.to_string_lossy()).as_ptr(),
                    )
                } != 0,
                "Could not publish {name}"
            );
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result?;
    }
    if env::args().any(|arg| arg == "--stage-only") {
        return Ok("Verified side-by-side update".into());
    }
    let migration = upgrade()?;
    let launcher = payload(&dir, "smiley-launcher.exe")?;
    stable_launchers(&root, &launcher, sums)?;
    ensure_start_link(link_path, &root)?;
    // Publish the pointer only after the last fallible shortcut operation.
    smiley::installation::atomic_write(
        &root.join(smiley::installation::POINTER),
        env!("CARGO_PKG_VERSION").as_bytes(),
    )?;
    let mut migrated = 0;
    let mut skipped = 0;
    for dir in [&programs, &startup, &desktop, &taskbar] {
        let (a, b) = migrate_links(dir, &root);
        migrated += a;
        skipped += b;
    }
    Ok(format!(
        "Installed smiley.exe in {}\\nPermanent shortcut target: {}\\nSmiley links recognised: {migrated}; unavailable links left alone: {skipped}.\\n{migration}",
        folder.display(),
        root.join("Smiley.exe").display()
    ))
}
fn main() {
    let quiet = env::args().any(|a| a == "--quiet");
    unsafe {
        if !quiet
            && MessageBoxW(
                null_mut(),
                w!(
                    "Install smiley.exe for this user and create a Start Menu shortcut? Existing Smiley shortcuts are migrated to permanent launcher paths where recognised. Custom arguments and unrelated links are untouched.\n\nAn existing Stillwater library will be copied only if Smiley has no data folder."
                ),
                w!("smiley.exe Setup"),
                MB_OKCANCEL | MB_ICONINFORMATION,
            ) != IDOK
        {
            return;
        }
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as _);
        let result = install();
        CoUninitialize();
        let msg = match &result {
            Ok(s) => s.clone(),
            Err(e) => format!("Installation incomplete\n{e:#}"),
        };
        if !quiet {
            MessageBoxW(
                null_mut(),
                wide(&msg).as_ptr(),
                w!("smiley.exe Setup"),
                MB_OK
                    | if result.is_ok() {
                        MB_ICONINFORMATION
                    } else {
                        MB_ICONERROR
                    },
            );
        } else {
            println!("{msg}");
        }
        if result.is_err() {
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod launcher_repair_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn interrupted_fresh_launcher_publication_retries_without_overwriting_conflicts() -> Result<()>
    {
        let root = env::temp_dir().join(format!(
            "smiley-setup-test-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed()?.as_nanos()
        ));
        fs::create_dir(&root)?;
        let dest = root.join("Smiley.exe");
        let bytes = b"complete launcher payload";
        let hash = hash_bytes(bytes);
        let sums = format!("{hash}  smiley-launcher.exe");
        let result = publish_launcher(&dest, &hash, |f| {
            f.write_all(&bytes[..3])?;
            assert!(!dest.try_exists()?);
            anyhow::bail!("interrupted")
        });
        assert!(result.is_err() && !dest.try_exists()?);
        // A hard termination can leave a staging file; future setups ignore it.
        fs::write(root.join(".smiley-launcher-abandoned.tmp"), &bytes[..3])?;
        stable_launchers(&root, bytes, &sums)?;
        assert_eq!(fs::read(&dest)?, bytes);
        assert_eq!(fs::read(root.join("smiley-host.exe"))?, bytes);
        assert_eq!(fs::read_to_string(root.join("launcher.sha256"))?, hash);
        fs::write(&dest, b"unrelated existing file")?;
        assert!(publish_launcher(&dest, &hash, |f| Ok(f.write_all(bytes)?)).is_err());
        assert!(stable_launchers(&root, bytes, &sums).is_err());
        assert_eq!(fs::read(&dest)?, b"unrelated existing file");
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
