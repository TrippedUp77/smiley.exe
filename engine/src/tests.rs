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
        let mut t = crate::catalog::Tag::load(i);
        t.favorite = true;
        t.rename("Alias", &i.info.title).unwrap();
        t.save(i).unwrap();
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
