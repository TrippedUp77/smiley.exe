use crate::library::*;
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    process::Command,
};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "smiley-test-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, name: &str, data: &str) {
        fs::write(self.0.join(name), data).unwrap();
    }
    fn archive(&self, names: &[&str]) -> PathBuf {
        let p = self.0.join("package.zip");
        let mut z = ZipWriter::new(File::create(&p).unwrap());
        for n in names {
            z.start_file(*n, SimpleFileOptions::default()).unwrap();
            z.write_all(if n.ends_with("json") { INFO } else { "test" }.as_bytes())
                .unwrap();
        }
        z.finish().unwrap();
        p
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const INFO: &str = r#"{"Type":0,"Title":"Safe test","FileName":"nested\\test.exe","Arguments":"--foo \"one two\"","Thumbnail":"missing.jpg"}"#;

#[test]
fn windows_paths() {
    for unsafe_name in [
        "",
        ".",
        "/foo",
        "C:foo",
        r"C:\bar",
        r"\\server\test",
        r"\\?\C:\test",
        r"../x",
        r"nice\..\x",
        "test:a",
        "a/b.",
        "file ",
        "nUl.bin",
        "COM1.foo",
        "x/LPT³",
        "CON .txt",
        "a//b",
        "a/\0",
        "file?",
    ] {
        assert!(relative(unsafe_name).is_err(), "{unsafe_name:?}");
    }
    assert_eq!(
        relative("data/雪.jpg").unwrap(),
        PathBuf::from(r"data\雪.jpg")
    );
}
#[test]
fn invalid_id() {
    for s in ["", "x", "../../evil", &"a".repeat(63), &"z".repeat(64)] {
        assert!(Item::load(s).is_err())
    }
}
#[test]
fn comments_preserve_urls() {
    let t = Temp::new();
    t.write(
        "LivelyProperties.json",
        "\u{feff}{\n // help\n \"url\":\"https://test/\"}",
    );
    let v: serde_json::Value = read_json(&t.0.join("LivelyProperties.json")).unwrap();
    assert_eq!(v["url"], "https://test/");
}
#[test]
fn migration_in_isolated_process() {
    // A child test isolates the data location without changing process-wide env in a parallel runner.
    if std::env::var_os("SMILEY_CHILD_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::migration_in_isolated_process"])
                .env("SMILEY_CHILD_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let s = Temp::new();
    let file = s.archive(&["root/LivelyInfo.json", "root/nested/test.exe"]);
    let before = hash_file(&file).unwrap();
    assert!(import(&file, false).unwrap().contains("Ready"));
    assert!(items().is_empty());
    assert!(
        import(&file, true)
            .unwrap()
            .contains("Missing or unsafe asset")
    );
    assert!(import(&file, true).unwrap().contains("Duplicate"));
    assert_eq!(items().len(), 1);
    let item = items().remove(0);
    assert_eq!(item.backend(), "Native");
    assert_eq!(item.info.arguments.as_deref(), Some("--foo \"one two\""));
    let mut c = Config::default();
    assert!(item.authorized(&c).is_err());
    c.trusted.push(item.id.clone());
    item.authorized(&c).unwrap();
    fs::write(item.base.join("new.dll"), "new payload").unwrap();
    assert!(item.authorized(&c).is_err());
    assert_eq!(before, hash_file(&file).unwrap());
    for bad in [
        "../outside",
        "x/../../other",
        "x/../x",
        r"x\..\a",
        "C:abs",
        "CON.exe",
        "name:stream",
        "root/nested/TEST.exe",
        "root/nested/second/LivelyInfo.json",
    ] {
        let file = s.archive(&["root/LivelyInfo.json", "root/nested/test.exe", bad]);
        assert!(import(&file, true).is_err(), "{bad}");
    }
    assert!(!home().join("outside").exists());
    let link = s.0.join("symlink.zip");
    let mut z = ZipWriter::new(File::create(&link).unwrap());
    z.add_symlink("link", "../outside", SimpleFileOptions::default())
        .unwrap();
    z.finish().unwrap();
    assert!(
        import(&link, true)
            .unwrap_err()
            .to_string()
            .contains("Link")
    );
    let t = Temp::new();
    for data in [
        "{",
        "{}",
        r#"{"Title":"x","Type":1,"FileName":"../index.html"}"#,
        INFO,
    ] {
        t.write("LivelyInfo.json", data);
        assert!(import(&t.0, true).is_err());
    }
    t.write(
        "LivelyInfo.json",
        r#"{"Title":"Other","Type":80,"FileName":"a.unknown"}"#,
    );
    t.write("a.unknown", "placeholder");
    assert!(import(&t.0, true).unwrap().contains("Unsupported"));
    let item = items()
        .into_iter()
        .find(|i| i.backend() == "Archive")
        .unwrap();
    assert!(item.authorized(&c).is_err());
    assert!(fs::read_dir(home()).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("stage-")
    }));
}

#[test]
fn removal_is_scoped_and_recovers_from_lock() {
    if std::env::var_os("SMILEY_REMOVAL_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::removal_is_scoped_and_recovers_from_lock"])
                .env("SMILEY_REMOVAL_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    use std::os::windows::fs::OpenOptionsExt;
    let source = Temp::new();
    source.write("index.html", "first");
    source.write(
        "LivelyInfo.json",
        r#"{"Type":1,"Title":"Same","FileName":"index.html"}"#,
    );
    fs::create_dir(source.0.join("wallpapers")).unwrap();
    source.write("wallpapers/test.png", "original");
    import(&source.0, true).unwrap();
    let item = items().pop().unwrap();
    source.write("index.html", "second");
    import(&source.0, true).unwrap();
    let other = items().into_iter().find(|v| v.id != item.id).unwrap();
    let cfg = Config {
        selected: item.id.clone(),
        trusted: vec![item.id.clone(), other.id.clone()],
        slow_input: true,
        ..Default::default()
    };
    cfg.save().unwrap();
    for i in [&item, &other] {
        crate::catalog::Tag::set_favorite(i, true).unwrap();
        crate::catalog::Tag::set_name(i, "Alias").unwrap();
        assert_eq!(crate::catalog::Tag::load(i).title(i), "Alias");
        save(&format!("prefs-{}.json", i.id), b"{}").unwrap();
        save(&format!("media-{}.json", i.id), b"{}").unwrap();
        let sub = home().join("profiles").join(&i.id);
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("session"), "profile").unwrap();
    }
    for invalid in ["", "..", r"..\..", &"a".repeat(63), &"g".repeat(64)] {
        assert!(remove_import(invalid).is_err());
    }
    let busy = LibraryEdit::begin().unwrap();
    assert!(remove_import(&item.id).is_err());
    drop(busy);
    let guard = File::options()
        .read(true)
        .share_mode(1)
        .open(&item.entry)
        .unwrap();
    assert!(remove_import(&item.id).is_err());
    assert_eq!(Config::load().unwrap().selected, item.id);
    assert_eq!(Config::load().unwrap().trusted, cfg.trusted);
    assert!(item.entry.is_file());
    drop(guard);
    remove_import(&item.id).unwrap();
    let cfg = Config::load().unwrap();
    assert!(cfg.selected.is_empty() && cfg.slow_input);
    assert_eq!(cfg.trusted, vec![other.id.clone()]);
    assert_eq!(items().len(), 1);
    other.verify().unwrap();
    for p in [
        "tag-{}.json",
        "profiles/{}",
        "library/{}",
        "prefs-{}.json",
        "media-{}.json",
    ] {
        assert!(!home().join(p.replace("{}", &item.id)).exists());
        assert!(home().join(p.replace("{}", &other.id)).exists());
    }
    assert_eq!(
        fs::read_to_string(source.0.join("wallpapers/test.png")).unwrap(),
        "original"
    );
    assert!(remove_import(&item.id).is_err());
    source.write("index.html", "first");
    import(&source.0, true).unwrap();
    assert!(Item::load(&item.id).is_ok());
    assert!(!Config::load().unwrap().trusted.contains(&item.id));
}

#[test]
fn invalid_optional_web_controls_are_distinct_from_preference_errors() {
    use crate::properties::{ControlsUnavailable, PlaybackPrefs, Sheet};
    if std::env::var_os("SMILEY_WEB_CONTROLS_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::invalid_optional_web_controls_are_distinct_from_preference_errors"
                ])
                .env("SMILEY_WEB_CONTROLS_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let source = Temp::new();
    source.write("index.html", "<title>Local fixture</title>");
    source.write(
        "LivelyInfo.json",
        r#"{"Type":1,"Title":"Fixture","FileName":"index.html"}"#,
    );
    source.write("LivelyProperties.json", "{");
    assert!(
        import(&source.0, true)
            .unwrap()
            .contains("Invalid properties preserved")
    );
    let item = items().pop().unwrap();
    assert_eq!(item.backend(), "Web");
    item.verify().unwrap();
    let path = home().join(format!("prefs-{}.json", item.id));
    let mut playback = PlaybackPrefs::default();
    assert!(Sheet::load(&item).unwrap_err().is::<ControlsUnavailable>());
    assert!(
        playback
            .refresh(&item)
            .unwrap_err()
            .is::<ControlsUnavailable>()
    );
    assert!(!playback.has_snapshot());
    assert!(!path.exists());
    assert!(Config::load().unwrap().trusted.is_empty());

    source.write(
        "LivelyProperties.json",
        r#"{"level":{"type":"slider","min":0,"max":100,"value":34}}"#,
    );
    import(&source.0, true).unwrap();
    let valid = items().into_iter().find(|i| i.id != item.id).unwrap();
    let (sheet, retry) = playback.refresh(&valid).unwrap();
    assert_eq!(sheet.values["level"], 34);
    assert!(retry.is_none());
    assert!(Config::load().unwrap().trusted.is_empty());
}

#[test]
fn preferences_edits_preserve_corrupt_files_and_merge_latest_values() {
    use crate::properties::{PlaybackPrefs, Sheet};
    use serde_json::json;
    use std::os::windows::fs::OpenOptionsExt;
    if std::env::var_os("SMILEY_PREFS_EDIT_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::preferences_edits_preserve_corrupt_files_and_merge_latest_values"
                ])
                .env("SMILEY_PREFS_EDIT_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let source = Temp::new();
    let clip = source.0.join("clip.mp4");
    let mut boxes = vec![];
    for name in [b"moov", b"mdat"] {
        boxes.extend(32u32.to_be_bytes());
        boxes.extend(name);
        boxes.extend([0; 24]);
    }
    fs::write(&clip, boxes).unwrap();
    import(&clip, true).unwrap();
    let item = items().pop().unwrap();
    let path = home().join(format!("prefs-{}.json", item.id));

    // Missing is safe; malformed/locked is not. A previously opened panel
    // must not commit either a changed key or Reset against a bad file.
    let mut panel = Sheet::load(&item).unwrap();
    assert_eq!(panel.values["brightness"], 100);
    let invalid = b"{\"brightness\":51,\"saturation\":83,\"loop\":false,";
    fs::write(&path, invalid).unwrap();
    assert!(Sheet::load(&item).is_err());
    assert!(panel.set("scaling", json!(1)).is_err());
    assert!(panel.reset().is_err());
    assert_eq!(fs::read(&path).unwrap(), invalid);
    assert_eq!(panel.values["brightness"], 100);

    for invalid in [b"null".as_slice(), b"[]".as_slice()] {
        fs::write(&path, invalid).unwrap();
        assert!(Sheet::load(&item).is_err());
        assert!(panel.set("brightness", json!(70)).is_err());
        assert_eq!(fs::read(&path).unwrap(), invalid);
    }

    let original = json!({
        "brightness":85, "saturation":125, "loop":false,
        "futureMetadata":{"revision":9,"keep":true},
        "volume":24,"speed":1.5
    });
    fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
    let raw = fs::read(&path).unwrap();
    let lock = File::options()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(Sheet::load(&item).is_err());
    assert!(panel.set("brightness", json!(120)).is_err());
    drop(lock);
    assert_eq!(fs::read(&path).unwrap(), raw);

    let mut gui = Sheet::load(&item).unwrap();
    let mut cli = Sheet::load(&item).unwrap();
    cli.set("saturation", json!(47)).unwrap();
    gui.set("brightness", json!(120)).unwrap();
    let disk: serde_json::Value = read_json(&path).unwrap();
    assert_eq!(disk["brightness"], 120);
    assert_eq!(disk["saturation"], 47);
    assert_eq!(disk["loop"], false);
    for key in ["futureMetadata", "volume", "speed"] {
        assert_eq!(disk[key], original[key], "lost preference {key}");
    }
    assert_eq!(gui.values["saturation"], 47);

    // A busy library transaction and a denied atomic replace both leave the
    // committed snapshot and the in-memory controls intact.
    let raw = fs::read(&path).unwrap();
    let previous = gui.values.clone();
    let busy = LibraryEdit::begin().unwrap();
    assert!(gui.set("loop", json!(true)).is_err());
    drop(busy);
    let lock = File::options()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    assert!(gui.reset().is_err());
    drop(lock);
    assert_eq!(gui.values, previous);
    assert_eq!(fs::read(&path).unwrap(), raw);

    // Playback continues with last-good values; a retry is only needed while
    // the file is unavailable, and recovery updates the live values.
    let mut playback = PlaybackPrefs::default();
    let (sheet, retry) = playback.refresh(&item).unwrap();
    assert_eq!(sheet.values["brightness"], 120);
    assert!(retry.is_none());
    fs::write(&path, invalid).unwrap();
    let (sheet, retry) = playback.refresh(&item).unwrap();
    assert_eq!(sheet.values["brightness"], 120);
    assert_eq!(sheet.values["saturation"], 47);
    assert_eq!(retry, Some(250));
    let (_, retry) = playback.refresh(&item).unwrap();
    assert_eq!(retry, Some(500));
    assert_eq!(fs::read(&path).unwrap(), invalid);
    let mut cold = PlaybackPrefs::default();
    let (sheet, retry) = cold.refresh(&item).unwrap();
    assert_eq!(sheet.values["brightness"], 100);
    assert_eq!(retry, Some(250));
    assert_eq!(fs::read(&path).unwrap(), invalid);
    fs::write(&path, &raw).unwrap();

    // Explicit Reset resets currently supported fields only, preserving
    // unknown metadata and audio/rate settings until capabilities return.
    gui.reset().unwrap();
    let after: serde_json::Value = read_json(&path).unwrap();
    assert_eq!(after["brightness"], 100);
    assert_eq!(after["saturation"], 100);
    assert_eq!(after["scaling"], 0);
    assert_eq!(after["loop"], true);
    for key in ["futureMetadata", "volume", "speed"] {
        assert_eq!(after[key], original[key], "reset lost {key}");
    }
    let (sheet, retry) = playback.refresh(&item).unwrap();
    assert_eq!(sheet.values["brightness"], 100);
    assert!(retry.is_none());

    // Once capabilities are available, the preserved values are usable.
    save(
        &format!("media-{}.json", item.id),
        br#"{"audio":true,"low":0.25,"high":2}"#,
    )
    .unwrap();
    let restored = Sheet::load(&item).unwrap();
    assert_eq!(restored.values["volume"], 24);
    assert_eq!(restored.values["speed"], 1.5);
}

#[test]
fn damaged_import_is_listed_and_can_be_removed_without_loading_manifest() {
    if std::env::var_os("SMILEY_DAMAGED_IMPORT_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::damaged_import_is_listed_and_can_be_removed_without_loading_manifest",
                ])
                .env("SMILEY_DAMAGED_IMPORT_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }

    // This regression tests the import, catalog, trust and removal transactions,
    // not media decoding. The original file stays in a separate temp directory.
    let source = Temp::new();
    let movie = source.0.join("middle.mp4");
    fs::write(&movie, b"local test movie bytes").unwrap();
    let original = hash_file(&movie).unwrap();
    import(&movie, true).unwrap();
    let item = items().pop().unwrap();
    let id = item.id.clone();
    let manifest = item.base.join("LivelyInfo.json");
    let other = source.0.join("other.png");
    fs::write(&other, b"unrelated local fixture").unwrap();
    import(&other, true).unwrap();
    let other_id = items().into_iter().find(|i| i.id != id).unwrap().id;

    let cfg = Config {
        selected: id.clone(),
        trusted: vec![id.clone(), other_id.clone()],
        screen: "unchanged screen".into(),
        slow_input: true,
        ..Default::default()
    };
    cfg.save().unwrap();
    let prefs = format!("prefs-{id}.json");
    let tag = format!("tag-{id}.json");
    save(&prefs, br#"{"saturation":37}"#).unwrap();
    save(&tag, br#"{"name":"My movie","favorite":true}"#).unwrap();
    // The reproduced stable-release incident: FileName is missing.
    let damage = br#"{"Title":"middle","Type":3}"#;
    fs::write(&manifest, damage).unwrap();
    assert!(Item::load(&id).is_err());
    assert_eq!(items().len(), 1);

    let row = catalog_items().into_iter().find(|i| i.id == id).unwrap();
    assert_eq!(row.backend(), "Damaged");
    assert!(row.damage().unwrap().contains("Invalid LivelyInfo.json"));
    assert!(row.thumb.is_none() && row.entry.as_os_str().is_empty());
    assert!(row.verify().is_err());
    assert!(row.authorized(&cfg).is_err());
    let error = import(&movie, true).unwrap_err().to_string();
    assert!(error.contains("Existing package modified") && error.contains(&id));

    // Listing and reimport do not repair, delete, revoke trust or change the
    // user's saved metadata. Only the explicit removal transaction may do so.
    assert_eq!(fs::read(&manifest).unwrap(), damage);
    assert_eq!(
        fs::read(home().join(&prefs)).unwrap(),
        br#"{"saturation":37}"#
    );
    assert!(crate::catalog::Tag::load(&row).favorite);
    assert_eq!(Config::load().unwrap().selected, cfg.selected);
    assert_eq!(Config::load().unwrap().trusted, cfg.trusted);

    let unknown = home().join("library").join("not-an-id");
    fs::create_dir(&unknown).unwrap();
    assert!(catalog_items().iter().all(|i| i.id != "not-an-id"));
    assert!(remove_import("not-an-id").is_err());
    let not_directory = "f".repeat(64);
    let sentinel = home().join("library").join(&not_directory);
    fs::write(&sentinel, b"keep this non-package file").unwrap();
    assert!(remove_import(&not_directory).is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep this non-package file");

    remove_import(&id).unwrap();
    assert!(!manifest.exists());
    assert!(!home().join(&prefs).exists() && !home().join(&tag).exists());
    assert!(catalog_items().iter().all(|i| i.id != id));
    let after = Config::load().unwrap();
    assert!(after.selected.is_empty() && after.slow_input);
    assert_eq!(after.screen, cfg.screen);
    assert_eq!(after.trusted, vec![other_id.clone()]);
    Item::load(&other_id).unwrap().verify().unwrap();
    assert!(unknown.is_dir());
    assert_eq!(hash_file(&movie).unwrap(), original);
    import(&movie, true).unwrap();
    Item::load(&id).unwrap().verify().unwrap();
    assert!(!Config::load().unwrap().trusted.contains(&id));
}

#[test]
fn interrupted_removal_recovery_preserves_data_and_never_overwrites() {
    if std::env::var_os("SMILEY_REMOVAL_RECOVERY_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::interrupted_removal_recovery_preserves_data_and_never_overwrites",
                ])
                .env("SMILEY_REMOVAL_RECOVERY_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    use serde_json::json;
    let source = Temp::new();
    let library = home().join("library");
    let import_movie = |name: &str| {
        let original = source.0.join(name);
        fs::write(&original, name.as_bytes()).unwrap();
        import(&original, true).unwrap();
        items()
            .into_iter()
            .find(|i| i.entry.file_name().is_some_and(|v| v == name))
            .unwrap()
            .id
    };
    let record = |stage: &std::path::Path, id: &str, parts: &[&str]| {
        fs::create_dir(stage).unwrap();
        fs::write(
            stage.join("record.json"),
            serde_json::to_vec(&json!({"version":1,"id":id,"parts":parts})).unwrap(),
        )
        .unwrap();
    };
    let legacy = import_movie("middle.mp4");
    let other = import_movie("unrelated.mp4");
    let legacy_pref = home().join(format!("prefs-{legacy}.json"));
    fs::write(&legacy_pref, br#"{"saturation":37}"#).unwrap();
    let cfg = Config {
        selected: legacy.clone(),
        trusted: vec![legacy.clone(), other.clone()],
        slow_input: true,
        ..Default::default()
    };
    cfg.save().unwrap();
    let legacy_stage = home().join(".removing-12345-123456789");
    fs::create_dir(&legacy_stage).unwrap();
    // Match the shipped-version incident exactly: only slot zero was moved;
    // the preference sidecar still lives at its original, digest-derived path.
    fs::rename(library.join(&legacy), legacy_stage.join("0")).unwrap();
    assert!(Item::load(&legacy).is_err());
    let report = recover_interrupted_removals().unwrap();
    assert!(report.contains("Recovered interrupted legacy removal") && report.contains(&legacy));
    assert!(!legacy_stage.exists());
    Item::load(&legacy).unwrap().verify().unwrap();
    assert_eq!(fs::read(&legacy_pref).unwrap(), br#"{"saturation":37}"#);
    let after = Config::load().unwrap();
    assert!(after.selected.is_empty() && after.slow_input);
    assert_eq!(after.trusted, vec![other.clone()]);

    // A new durable record maps both staged and not-yet-detached fields.
    let newer = import_movie("newer.mp4");
    let newer_pref = home().join(format!("prefs-{newer}.json"));
    let newer_tag = home().join(format!("tag-{newer}.json"));
    fs::write(&newer_pref, br#"{"saturation":64}"#).unwrap();
    fs::write(&newer_tag, br#"{"favorite":true}"#).unwrap();
    let partial = home().join(".removing-12345-223456789");
    record(&partial, &newer, &["package", "prefs", "tag"]);
    fs::rename(library.join(&newer), partial.join("0")).unwrap();
    fs::rename(&newer_pref, partial.join("1")).unwrap();
    assert!(recover_interrupted_removals().unwrap().contains(&newer));
    assert!(!partial.exists());
    Item::load(&newer).unwrap().verify().unwrap();
    assert_eq!(fs::read(&newer_pref).unwrap(), br#"{"saturation":64}"#);
    assert_eq!(fs::read(&newer_tag).unwrap(), br#"{"favorite":true}"#);

    // The package was already restored before interruption. Restore only an
    // actually missing sidecar, preserving the original and current selection.
    let media = home().join(format!("media-{newer}.json"));
    let partial_sidecar = home().join(".removing-12345-323456789");
    record(&partial_sidecar, &newer, &["package", "prefs", "media"]);
    fs::write(partial_sidecar.join("2"), br#"{"audio":true}"#).unwrap();
    let selected = Config {
        selected: newer.clone(),
        trusted: vec![other.clone(), newer.clone()],
        slow_input: true,
        ..Default::default()
    };
    selected.save().unwrap();
    recover_interrupted_removals().unwrap();
    assert!(!partial_sidecar.exists());
    assert_eq!(fs::read(&media).unwrap(), br#"{"audio":true}"#);
    assert_eq!(Config::load().unwrap().selected, selected.selected);
    assert_eq!(Config::load().unwrap().trusted, selected.trusted);

    // A newly created destination or a dubious/committed stage must never be
    // overwritten or purged by recovery, even if the old record looks valid.
    let collision = home().join(".removing-12345-423456789");
    record(&collision, &newer, &["package", "prefs"]);
    fs::write(collision.join("1"), br#"{"saturation":1}"#).unwrap();
    let committed = home().join(".removed-12345-523456789");
    record(&committed, &newer, &["package", "prefs"]);
    fs::write(committed.join("1"), br#"{"saturation":2}"#).unwrap();
    let ambiguous = home().join(".removing-12345-623456789");
    fs::create_dir(&ambiguous).unwrap();
    fs::create_dir(ambiguous.join("0")).unwrap();
    fs::write(ambiguous.join("1"), b"unidentified data").unwrap();
    let invalid = home().join(".removing-12345-723456789");
    record(&invalid, "../outside", &["package"]);
    fs::create_dir(invalid.join("0")).unwrap();
    let before = fs::read(home().join("settings.json")).unwrap();
    let report = recover_interrupted_removals().unwrap();
    assert!(report.contains("Recovery collision"));
    assert!(report.contains("committed removal"));
    assert!(report.contains("ambiguous numbered data"));
    assert!(report.contains("Invalid removal record"));
    assert_eq!(fs::read(&newer_pref).unwrap(), br#"{"saturation":64}"#);
    assert_eq!(
        fs::read(collision.join("1")).unwrap(),
        br#"{"saturation":1}"#
    );
    assert_eq!(
        fs::read(committed.join("1")).unwrap(),
        br#"{"saturation":2}"#
    );
    assert_eq!(fs::read(ambiguous.join("1")).unwrap(), b"unidentified data");
    assert!(invalid.join("0").is_dir());
    assert_eq!(fs::read(home().join("settings.json")).unwrap(), before);
    assert!(source.0.join("middle.mp4").is_file());
    Item::load(&other).unwrap().verify().unwrap();
}

#[test]
fn cached_video_and_controls() {
    if std::env::var_os("SMILEY_VIDEO_TEST").is_none() {
        let data = Temp::new();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::cached_video_and_controls"])
                .env("SMILEY_VIDEO_TEST", "1")
                .env("SMILEY_HOME", &data.0)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let root = Temp::new();
    let cache = root.0.join("SaveData/wptmp");
    let dir = cache.join("clip");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir(root.0.join("wallpapers")).unwrap();
    fs::write(
        dir.join("LivelyInfo.json"),
        r#"{"Title":"Clip","Type":7,"FileName":"clip.mp4"}"#,
    )
    .unwrap();
    let path = dir.join("clip.mp4");
    let skipped = || {
        assert!(import(&root.0, true).unwrap().contains("Skipped"));
        assert!(items().is_empty());
    };
    skipped();
    // Short EBML unknown sizes can be smaller than the incomplete payload.
    for (name, prefix) in [
        (
            "clip.webm",
            &[0x1a, 0x45, 0xdf, 0xa3, 0x18, 0x53, 0x80, 0x67, 0xff][..],
        ),
        ("clip.wmv", &[0x30, 0x26, 0xb2, 0x75][..]),
    ] {
        fs::write(
            dir.join("LivelyInfo.json"),
            format!(r#"{{"Title":"Clip","Type":7,"FileName":"{name}"}}"#),
        )
        .unwrap();
        let mut bytes = prefix.to_vec();
        bytes.resize(512, 0);
        fs::write(dir.join(name), bytes).unwrap();
        skipped();
        fs::remove_file(dir.join(name)).unwrap();
    }
    fs::write(
        dir.join("LivelyInfo.json"),
        r#"{"Title":"Clip","Type":7,"FileName":"clip.mp4"}"#,
    )
    .unwrap();
    fs::write(&path, [0; 64]).unwrap();
    skipped();
    let mut boxes = vec![];
    for name in [b"moov", b"mdat"] {
        boxes.extend(32u32.to_be_bytes());
        boxes.extend(name);
        boxes.extend([0; 24]);
    }
    fs::write(&path, &boxes[..60]).unwrap();
    skipped();
    fs::write(&path, &boxes).unwrap();
    let part = dir.join("clip.part");
    fs::write(&part, b"partial").unwrap();
    skipped();
    fs::remove_file(part).unwrap();
    let guard = File::options().write(true).open(&path).unwrap();
    skipped();
    drop(guard);
    assert!(import(&root.0, false).unwrap().contains("Ready | Video"));
    import(&root.0, true).unwrap();
    assert!(import(&root.0, true).unwrap().contains("Duplicate"));
    assert_eq!(items().len(), 1);
    let first = items().pop().unwrap();
    use crate::properties::Sheet;
    use serde_json::json;
    let mut controls = Sheet::load(&first).unwrap();
    controls.set("brightness", json!(50)).unwrap();
    controls.set("saturation", json!(0)).unwrap();
    assert!(controls.set("brightness", json!(201)).is_err());
    assert!(controls.set("saturation", json!(-1)).is_err());
    assert_eq!(Sheet::load(&first).unwrap().values["brightness"], 50);
    import(&path, true).unwrap();
    let other = items().into_iter().find(|i| i.id != first.id).unwrap();
    assert_eq!(Sheet::load(&other).unwrap().values["saturation"], 100);
    controls.reset().unwrap();
    let saved = Sheet::load(&first).unwrap();
    assert_eq!(saved.values["brightness"], 100);
    assert_eq!(saved.values["saturation"], 100);
    fs::remove_file(first.entry).unwrap();
    assert!(Item::load(&first.id).is_err());
    assert_eq!(fs::read(path).unwrap(), boxes);
}
