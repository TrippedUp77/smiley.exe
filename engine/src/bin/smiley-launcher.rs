#![windows_subsystem = "windows"]
use anyhow::{Context, Result, ensure};
use smiley::{desktop::wide, installation};
use std::{env, process::Command, ptr::null_mut};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
fn run() -> Result<()> {
    let exe = env::current_exe()?;
    let name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .context("Unknown launcher")?;
    let root = installation::root()?;
    let folder = exe.parent().context("Missing launcher folder")?;
    ensure!(
        folder.canonicalize()? == root.canonicalize()?,
        "Run the installed Smiley launcher"
    );
    let name = if name.eq_ignore_ascii_case("Smiley.exe") {
        "Smiley.exe"
    } else if name.eq_ignore_ascii_case("smiley-host.exe") {
        "smiley-host.exe"
    } else {
        anyhow::bail!("Unknown launcher role")
    };
    let target = installation::selected(&root, name)?;
    if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--resolve-target")) {
        println!("{}", target.display());
        return Ok(());
    }
    Command::new(target).args(env::args_os().skip(1)).spawn()?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        unsafe {
            MessageBoxW(null_mut(),wide(&format!("Smiley could not launch.\\n{e:#}\\n\\nRe-run the Smiley installer or open a previous version directly.")).as_ptr(),wide("smiley.exe").as_ptr(),MB_OK|MB_ICONERROR);
        }
        std::process::exit(1);
    }
}
