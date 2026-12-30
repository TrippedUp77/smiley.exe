use super::*;

#[test]
fn startup_serializes_process_roles() {
    let name = format!(r"Local\Smiley.Test.Start.{}", std::process::id());
    let guard = lock_named(&name, 0).unwrap().unwrap();
    let other = name.clone();
    assert!(
        std::thread::spawn(move || lock_named(&other, 0).unwrap().is_none())
            .join()
            .unwrap()
    );
    drop(guard);
    assert!(lock_named(&name, 0).unwrap().is_some());
}

#[test]
fn reject_channel_changes_and_downgrades() {
    let dir = std::env::temp_dir();
    for (old, tag) in [
        ("0.4.1", "v0.4.2-rc.9"),
        ("0.4.1", "v0.4.1"),
        ("0.4.1-rc.7", "v0.4.1-rc.6"),
    ] {
        let release = Release {
            tag: tag.into(),
            size: 1,
            digest: String::new(),
        };
        assert_eq!(
            activate(&dir, old, &dir, &release, |_| panic!())
                .unwrap_err()
                .to_string(),
            "Ineligible update"
        );
    }
}

#[test]
fn spawned_but_unready_process_does_not_select_the_new_version() -> Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CreateEventW};
    let dir = std::env::temp_dir().join(format!(
        "Smiley-trial-{}-{}",
        std::process::id(),
        UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    fs::create_dir(&dir)?;
    let pointer = dir.join(POINTER);
    fs::write(&pointer, b"1.0.0")?;
    let raw = unsafe { CreateEventW(null(), 1, 0, null()) };
    ensure!(!raw.is_null(), "Could not create test event");
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    let result = select_when_ready(&pointer, "1.0.0", "1.1.0", || {
        // Exit success without a ready signal is still a failed launch.
        let mut child = TrialChild(Some(
            Command::new("cmd.exe")
                .args(["/D", "/C", "exit 0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?,
        ));
        await_ready(&mut child, &event, 5000)?;
        Ok(vec![child])
    });
    assert!(format!("{:#}", result.unwrap_err()).contains("exited before signalling readiness"));
    assert_eq!(fs::read_to_string(pointer)?, "1.0.0");
    fs::remove_dir_all(dir)?;
    Ok(())
}

// The previous installer is unchanged. Exercise the candidate's complete
// handoff protocol in a disposable installation after packaging.
#[test]
#[ignore = "requires packaged builds and an isolated Windows lab"]
fn staged_upgrade_and_rollback() -> Result<()> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let lab = project.join("lab").canonicalize()?;
    let root = installation::root()?;
    ensure!(
        std::env::var_os("SMILEY_HOME").is_some() && root.canonicalize()?.starts_with(lab),
        "Refusing live profile"
    );
    let setup = project.join("dist").join(VERSION).join("SmileySetup.exe");
    let path = staged_path();
    let old = "0.4.1-rc.7";
    let pointer = root.join(POINTER);
    let guard = Startup::reserve()?;
    let candidate = Release {
        tag: format!("v{VERSION}"),
        size: setup.metadata()?.len(),
        digest: hash_file(&setup)?,
    };
    let old_active = || fs::read_to_string(&pointer).unwrap().trim() == old;
    assert!(old_active() && closed());
    // A partial transfer must not become eligible. A verified stage is reused.
    assert!(
        cache_installer(&path, &candidate, |file| {
            file.write_all(b"incomplete")?;
            Ok(10)
        })
        .is_err()
    );
    assert!(!path.exists() && !path.with_extension("partial").exists());
    cache_installer(&path, &candidate, |file| {
        Ok(std::io::copy(&mut fs::File::open(&setup)?, file)?)
    })?;
    cache_installer(&path, &candidate, |_| panic!("duplicate download"))?;
    let mut bad = candidate.clone();
    bad.digest = "0".repeat(64);
    assert!(activate(&root, old, &path, &bad, |_| panic!()).is_err());
    assert!(old_active());
    let role = unsafe { CreateMutexW(null(), 0, crate::control::class_name().as_ptr()) };
    assert!(!role.is_null());
    assert!(activate(&root, old, &path, &candidate, |_| panic!()).is_err());
    unsafe {
        CloseHandle(role);
    }
    assert!(old_active());
    let blocked = root.join(VERSION);
    fs::write(&blocked, b"test")?;
    assert!(activate(&root, old, &path, &candidate, |_| panic!()).is_err());
    fs::remove_file(blocked)?;
    assert!(old_active());
    let mut reached = false;
    let fail = activate(&root, old, &path, &candidate, |_| {
        reached = true;
        anyhow::bail!("Simulated spawn failure")
    });
    assert!(fail.is_err() && reached && old_active() && path.is_file());
    use std::os::windows::io::AsHandle;
    let mut launched = None;
    activate(&root, old, &path, &candidate, |folder| {
        let role = trial_role(folder, "Smiley.exe")?;
        let process = role.0.as_ref().unwrap();
        launched = Some((process.id(), process.as_handle().try_clone_to_owned()?));
        Ok(vec![role])
    })?;
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(&pointer)?, VERSION);
    drop(guard);
    let (child_pid, child) = launched.unwrap();
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    for _ in 0..80 {
        let h = unsafe { FindWindowW(crate::control::ui_name().as_ptr(), null()) };
        let mut pid = 0;
        if !h.is_null()
            && unsafe { GetWindowThreadProcessId(h, &mut pid) } != 0
            && pid == child_pid
            && unsafe { IsWindowVisible(h) } != 0
        {
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            ensure!(
                unsafe { WaitForSingleObject(child.as_raw_handle(), 5000) } == WAIT_OBJECT_0,
                "Manager did not exit"
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    unsafe {
        windows_sys::Win32::System::Threading::TerminateProcess(child.as_raw_handle(), 1);
    }
    anyhow::bail!("Updated manager did not open")
}
