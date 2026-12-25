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

// Retarget only the optional links created by the installed manager. Do not
// opt anyone in, follow redirected link files, or rewrite custom commands.
fn update_optional(path: PathBuf, folder: &std::path::Path, name: &str) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    if !path.try_exists()? || path.symlink_metadata()?.file_attributes() & 0x400 != 0 {
        return Ok(());
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        let dest = wide(&path.to_string_lossy());
        file.Load(
            PCWSTR(dest.as_ptr()),
            windows::Win32::System::Com::STGM_READ,
        )?;
        let mut target = [0; 1024];
        let mut icon = [0; 1024];
        let mut args = [0; 1024];
        let mut index = 0;
        link.GetPath(&mut target, null_mut(), 0)?;
        link.GetIconLocation(&mut icon, &mut index)?;
        link.GetArguments(&mut args)?;
        let old = PathBuf::from(String::from_utf16_lossy(&target).trim_end_matches('\0'));
        let new = folder.join(name);
        if args[0] != 0
            || index != 0
            || target != icon
            || old == new
            || old
                .file_name()
                .is_none_or(|n| !n.eq_ignore_ascii_case(name))
            || old.parent().and_then(std::path::Path::parent) != folder.parent()
        {
            return Ok(());
        }
        let exe = wide(&new.to_string_lossy());
        link.SetPath(PCWSTR(exe.as_ptr()))?;
        link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        link.SetWorkingDirectory(PCWSTR(wide(&folder.to_string_lossy()).as_ptr()))?;
        file.Save(PCWSTR(dest.as_ptr()), true)?;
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
    let (programs, startup, desktop) = if isolated.is_some() {
        let path = local.join("Start Menu");
        fs::create_dir_all(&path)?;
        (path, local.join("Startup"), local.join("Desktop"))
    } else {
        (
            user_folder(CSIDL_PROGRAMS)?,
            user_folder(CSIDL_STARTUP)?,
            user_folder(CSIDL_DESKTOPDIRECTORY)?,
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
        "THIRD-PARTY.txt",
        "README.md",
        "COMPATIBILITY.md",
        "AFTER-ACTION.md",
        "SHA256SUMS.txt",
    ] {
        let src = payload(&dir, name)?;
        let dest = folder.join(name);
        let hash = hash_bytes(&src);
        if name.ends_with(".exe") || name.ends_with(".dll") {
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
        let mut output = fs::File::create_new(&dest)?;
        if let Err(e) = output.write_all(&src).and_then(|_| output.sync_all()) {
            drop(output);
            let _ = fs::remove_file(&dest);
            return Err(e.into());
        }
        drop(output);
        ensure!(hash_file(&dest)? == hash, "Copy failed for {name}");
    }
    let migration = upgrade()?;
    update_optional(startup.join("Smiley Host.lnk"), &folder, "smiley-host.exe")?;
    update_optional(desktop.join("Smiley.lnk"), &folder, "Smiley.exe")?;
    let exe = wide(&folder.join("Smiley.exe").to_string_lossy());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(exe.as_ptr()))?;
        link.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        link.SetWorkingDirectory(PCWSTR(wide(&folder.to_string_lossy()).as_ptr()))?;
        link.SetDescription(PCWSTR(w!("Because it makes you smile.")))?;
        let save: IPersistFile = link.cast()?;
        save.Save(PCWSTR(wide(&link_path.to_string_lossy()).as_ptr()), true)?;
    }
    Ok(format!(
        "Installed smiley.exe in {}\nStart Menu shortcut created.\n{migration}",
        folder.display()
    ))
}
fn main() {
    let quiet = env::args().any(|a| a == "--quiet");
    unsafe {
        if !quiet
            && MessageBoxW(
                null_mut(),
                w!(
                    "Install smiley.exe for this user and create a Start Menu shortcut? Existing Smiley login and desktop shortcuts will be updated.\n\nAn existing Stillwater library will be copied only if Smiley has no data folder."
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
