use anyhow::{Context, ensure};
use smiley::{control::*, desktop::*, library::*, player::*};
fn main() -> anyhow::Result<()> {
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    // Set/reset and explicit removal reserve their transactions internally.
    let _edit = matches!(cmd.as_str(), "import" | "select" | "press")
        .then(LibraryEdit::begin)
        .transpose()?;
    match cmd.as_str() {
        "migrate" => println!("{}", upgrade()?),
        "fixture" => fixture(),
        "selftest" => selftest()?,
        "desktop" => println!("{}", describe()),
        "detect" => {
            for p in detect() {
                println!("{}", p.display())
            }
        }
        "list" => {
            for i in catalog_items() {
                if let Some(reason) = i.damage() {
                    println!(
                        "{} | Damaged | {} | {}",
                        i.id,
                        i.info.title,
                        reason.replace(['\r', '\n'], " ")
                    );
                } else {
                    println!("{} | {} | {}", i.id, i.backend(), i.info.title);
                }
            }
        }
        "recover-removals" => {
            ensure!(
                args.next().as_deref() == Some("--restore-safe") && args.next().is_none(),
                "Use recover-removals --restore-safe to restore only validated incomplete removals. Ambiguous data will be retained."
            );
            let report = recover_interrupted_removals()?;
            if report.is_empty() {
                println!("No interrupted removals found.");
            } else {
                println!("{report}");
            }
        }
        "remove" => {
            let id = args.next().context("Expected full ID")?;
            ensure!(
                args.next().as_deref() == Some("--confirm-remove-import") && args.next().is_none(),
                "Removing permanently deletes this Smiley import and its settings. Use remove ID --confirm-remove-import to confirm."
            );
            remove_import(&id)?;
            println!("Removed Smiley import {id}; source files untouched.");
        }
        "preview" | "import" => println!(
            "{}",
            import(
                std::path::Path::new(&args.next().context("Expected source")?),
                cmd == "import"
            )?
        ),
        "select" => {
            let item = Item::load(&args.next().context("Expected full ID")?)?;
            let mut c = Config::load()?;
            for a in args {
                match a.as_str() {
                    "--trust-this-digest" => c.trusted.push(item.id.clone()),
                    "--always" => c.always = true,
                    "--automatic" => c.always = false,
                    _ => {
                        ensure!(monitors().iter().any(|m| m.0 == a), "Unknown display");
                        c.screen = a
                    }
                }
            }
            item.authorized(&c)?;
            c.selected = item.id;
            c.trusted.sort();
            c.trusted.dedup();
            c.save()?;
            send(RELOAD)?
        }
        "props" | "set" | "press" | "reset" => {
            let item = Item::load(&args.next().context("Expected ID")?)?;
            let mut sheet = smiley::properties::Sheet::load(&item)?;
            match cmd.as_str() {
                "set" => sheet.set(
                    &args.next().context("Expected key")?,
                    serde_json::from_str(&args.next().context("Expected JSON value")?)?,
                )?,
                "press" => sheet.press(&args.next().context("Expected button")?)?,
                "reset" => sheet.reset()?,
                _ => {}
            }
            println!("{}", sheet.values);
        }
        "pause" => send(PAUSE)?,
        "resume" => send(RESUME)?,
        "quit" => send(QUIT)?,
        "reload" => send(RELOAD)?,
        "status" => println!(
            "host={:?} {}",
            host(),
            std::fs::read_to_string(home().join("status.txt")).unwrap_or_default()
        ),
        _ => println!(
            "smileyctl migrate | props ID | set ID KEY JSON | press ID KEY | reset ID | desktop | selftest | detect | preview PATH | import PATH | list | remove ID --confirm-remove-import | recover-removals --restore-safe | select ID [--trust-this-digest] [--always|--automatic] [DISPLAY] | pause | resume | quit | status"
        ),
    }
    Ok(())
}
