use super::*;
use std::os::windows::fs::OpenOptionsExt;

struct Starter {
    archive: &'static str,
    sha: &'static str,
    exe: &'static str,
    id: &'static str,
    receipt_prefix: &'static str,
    default_name: Option<&'static str>,
}
const LEGACY_DONE: &str = "raptors-inputfix-v1.done";
const STARTERS: [Starter; 3] = [
    Starter {
        archive: "DinoEye-Amber-DX12-InputFix.zip",
        sha: "ccb3deaae3b21110f2030b866646929ca148bd5448271cdf1ac8cfdbea75a8f4",
        exe: "ec5a63dbe51a96c489bdf0813af38011e37d228f6f72ac65b3e6e32523b0109b",
        id: "bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806",
        receipt_prefix: "raptor",
        default_name: None,
    },
    Starter {
        archive: "Red-Iris-Raptor-DX12-InputFix.zip",
        sha: "3b78651bf1dabe28555cb21dc2c63c6a47981fb2d73c51095a50b374c28ffea0",
        exe: "dd3205e11afb1c24e8fdbe5654a520cdc999fce1312e68d7744e05a64e4e2b38",
        id: "3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6",
        receipt_prefix: "raptor",
        default_name: None,
    },
    Starter {
        archive: "EventHorizon-Native-DX12-Lively.zip",
        sha: "85c1c82accfcd6fdefcf4d0e6c2e2100019d63e54b8da1556bb5bf5736d65c8c",
        exe: "4691a7445c9b5d7f8572b855ab8f2788fb076148d01d7cefa0177481650f8494",
        id: "bc06be80b08b1710498b7e3603bd323abb0165c1520a5b594e3fb04bc128eb02",
        receipt_prefix: "starter",
        default_name: Some("BlackHole Spectacle"),
    },
];

// A completed receipt records a previous registration, not whether the user
// currently has the package or its star. Never infer an unstar/delete from a
// global flag; nor overwrite an unreadable individual receipt.
fn read_receipt(name: &str) -> Result<Option<String>> {
    let path = home().join(name);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    regular(&path)?;
    ensure!(
        meta.is_file() && meta.len() == 64,
        "Invalid starter receipt {name}; original retained"
    );
    let f = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let mut id = String::new();
    f.take(65).read_to_string(&mut id)?;
    ensure!(
        valid_package_id(&id),
        "Invalid starter receipt {name}; original retained"
    );
    Ok(Some(id))
}

impl Starter {
    fn matches(&self, i: &Item) -> bool {
        i.backend() == "Native"
            && i.info.arguments.as_deref().unwrap_or("").is_empty()
            && hash_file(&i.entry).is_ok_and(|h| h == self.exe)
    }
    fn verified_item(&self, id: &str) -> Result<Item> {
        let item = Item::load(id)?;
        ensure!(self.matches(&item), "Unexpected starter executable");
        item.verify()?;
        Ok(item)
    }
    fn receipt_name(&self, state: &str) -> String {
        format!("{}-{}.{state}", self.receipt_prefix, self.exe)
    }
    fn completed(&self) -> Result<bool> {
        Ok(read_receipt(&self.receipt_name("done"))?.is_some())
    }
    fn apply(&self, dir: &Path, legacy_seen: bool) -> Result<()> {
        let marker = self.receipt_name("done");
        if self.completed()? {
            return Ok(());
        }
        let archive = dir.join(self.archive);
        regular(&archive)?;
        // Keep the archive pinned through normal ZIP validation and commit.
        let _pin = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&archive)?;
        ensure!(
            hash_file(&archive)? == self.sha,
            "Bundled ZIP checksum mismatch"
        );
        let pending = self.receipt_name("pending");
        let journal = home().join(&pending);
        let item = if let Some(id) = read_receipt(&pending)? {
            // The journal is written only after the verified package exists.
            // If removed in the meantime, respect that decision.
            match fs::symlink_metadata(home().join("library").join(&id)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    save(&marker, id.as_bytes())?;
                    let _ = fs::remove_file(journal);
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
            self.verified_item(&id)?
        } else {
            let library = home().join("library");
            if library.try_exists()? {
                regular(&library)?;
            }
            // Prefer a verified canonical import. A damaged item at the canonical
            // path must neither be overwritten nor hide a separately verified copy.
            let occupied = library.join(self.id).try_exists()?;
            match self.verified_item(self.id) {
                Ok(item) => item,
                Err(error) => match items()
                    .into_iter()
                    .find(|i| i.id != self.id && self.matches(i) && i.verify().is_ok())
                {
                    Some(other) => other,
                    None if occupied => return Err(error).context("Existing starter is damaged"),
                    None => {
                        migrate(&archive, true)?;
                        self.verified_item(self.id)?
                    }
                },
            }
        };
        let id = &item.id;
        save(&pending, id.as_bytes())?;
        // A legacy aggregate flag is only a hint to preserve an existing
        // explicit unstar when repairing a missing individual Raptor receipt.
        // For the new optional Event Horizon import, also respect an explicit
        // manual unstar of a pre-existing verified copy.
        crate::catalog::Tag::register_starter(
            &item,
            legacy_seen || self.default_name.is_some(),
            self.default_name,
        )?;
        save(&marker, id.as_bytes())?;
        let _ = fs::remove_file(journal);
        Ok(())
    }
}

// Only the primary library manager runs this. The durable receipt survives
// removal, rollback and unstar. Never select, grant trust or notify the host.
pub fn seed_favorites() -> Result<()> {
    let exe = env::current_exe()?;
    let dir = exe.parent().context("Missing program directory")?;
    seed_in(dir)
}

fn seed_in(dir: &Path) -> Result<()> {
    // The old aggregate flag can arrive on a second device without its library
    // or item-specific receipts. Never let it suppress an unregistered starter.
    if STARTERS
        .iter()
        .all(|starter| starter.completed().is_ok_and(|done| done))
    {
        return Ok(());
    }
    let _edit = LibraryEdit::begin()?;
    seed_from(dir)
}

fn seed_from(dir: &Path) -> Result<()> {
    let legacy_seen = !matches!(
        fs::symlink_metadata(home().join(LEGACY_DONE)),
        Err(e) if e.kind() == io::ErrorKind::NotFound
    );
    // Each starter has its own durable receipt. Failure of one should not deprive
    // the user of the others, or cause a completed item to be re-starred on retry.
    let mut problems = Vec::new();
    for starter in &STARTERS {
        if let Err(e) = starter.apply(dir, legacy_seen) {
            problems.push(format!("{}: {e:#}", starter.archive));
        }
    }
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    // Keep the historical flag for older versions during rollback, but do not
    // consult it as a completion gate and do not overwrite a copied flag.
    if !legacy_seen {
        save(LEGACY_DONE, b"1")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn official_dir() -> PathBuf {
        env::var_os("SMILEY_STARTER_TEST_BUNDLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/raptors"))
    }

    #[test]
    fn clean_and_stale_aggregate_seed_all_three() {
        const CHILD: &str = "SMILEY_STARTER_CLEAN_CASE";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!(
                "smiley-seed-clean-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let _cleanup = Stage(root.clone());
            for case in ["clean", "legacy-marker-only"] {
                let status = std::process::Command::new(env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "library::starters::tests::clean_and_stale_aggregate_seed_all_three",
                    ])
                    .env(CHILD, case)
                    .env("SMILEY_HOME", root.join(case))
                    .status()
                    .unwrap();
                assert!(status.success(), "{case}");
            }
            return;
        }
        let legacy = env::var(CHILD).unwrap() == "legacy-marker-only";
        if legacy {
            // The RC1 startup function returned success without touching the
            // library for exactly this marker-only profile.
            save(LEGACY_DONE, b"1").unwrap();
        }
        assert!(items().is_empty());
        seed_in(&official_dir()).unwrap();
        assert_eq!(items().len(), STARTERS.len());
        for starter in &STARTERS {
            let item = starter.verified_item(starter.id).unwrap();
            let tag = crate::catalog::Tag::load(&item);
            assert!(tag.favorite, "missing {}", starter.archive);
            assert!(starter.completed().unwrap());
            assert!(item.clicks());
            if let Some(name) = starter.default_name {
                assert_eq!(tag.name, name);
                let mut changed_arguments = item.clone();
                changed_arguments.info.arguments = Some("--different".into());
                assert!(!changed_arguments.clicks());
            }
        }
        assert!(!home().join("settings.json").exists());
        assert_eq!(fs::read(home().join(LEGACY_DONE)).unwrap(), b"1");
        seed_in(&official_dir()).unwrap();
        assert_eq!(items().len(), STARTERS.len());
    }

    #[test]
    fn upgrade_adds_third_and_preserves_registered_user_choices() {
        const CHILD: &str = "SMILEY_STARTER_UPGRADE_CASE";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!(
                "smiley-seed-upgrade-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let _cleanup = Stage(root.clone());
            let status = std::process::Command::new(env::current_exe().unwrap())
                .args(["--exact", "library::starters::tests::upgrade_adds_third_and_preserves_registered_user_choices"])
                .env(CHILD, &root)
                .env("SMILEY_HOME", root.join("data"))
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let root = PathBuf::from(env::var_os(CHILD).unwrap());
        assert_eq!(home(), root.join("data"));
        let official = official_dir();
        let [amber, red, blackhole] = &STARTERS;
        // Simulate the two registered Favorites and aggregate flag of RC1.
        amber.apply(&official, false).unwrap();
        red.apply(&official, false).unwrap();
        save(LEGACY_DONE, b"1").unwrap();
        let amber_tag = format!("tag-{}.json", amber.id);
        let original_tag = br#"{"name":"My amber","favorite":false,"future":{"keep":72}}"#;
        save(&amber_tag, original_tag).unwrap();
        fs::remove_dir_all(home().join("library").join(red.id)).unwrap();
        fs::remove_file(home().join(format!("tag-{}.json", red.id))).unwrap();
        // Unrelated selection, trust and prefs must survive update startup.
        let movie = root.join("movie.mp4");
        fs::write(&movie, b"fixture").unwrap();
        migrate(&movie, true).unwrap();
        let movie = items()
            .into_iter()
            .find(|i| i.backend() == "Video")
            .unwrap();
        let config = Config {
            selected: movie.id.clone(),
            trusted: vec![amber.id.into()],
            ..Default::default()
        };
        config.save().unwrap();
        save(&format!("prefs-{}.json", movie.id), br#"{"saturation":45}"#).unwrap();
        let prior_config = fs::read(home().join("settings.json")).unwrap();

        // One unavailable new package must not erase existing receipts/choices.
        let dir = root.join("archives");
        fs::create_dir(&dir).unwrap();
        assert!(seed_in(&dir).is_err());
        assert!(!blackhole.completed().unwrap());
        fs::copy(
            official.join(blackhole.archive),
            dir.join(blackhole.archive),
        )
        .unwrap();
        seed_in(&dir).unwrap();
        let blackhole_item = blackhole.verified_item(blackhole.id).unwrap();
        assert!(crate::catalog::Tag::load(&blackhole_item).favorite);
        assert_eq!(
            crate::catalog::Tag::load(&blackhole_item).name,
            "BlackHole Spectacle"
        );
        assert_eq!(fs::read(home().join(&amber_tag)).unwrap(), original_tag);
        assert!(Item::load(red.id).is_err());
        assert_eq!(items().len(), 3);
        assert_eq!(
            fs::read(home().join("settings.json")).unwrap(),
            prior_config
        );
        assert_eq!(
            fs::read(home().join(format!("prefs-{}.json", movie.id))).unwrap(),
            br#"{"saturation":45}"#
        );

        // A missing individual Raptor receipt with an old aggregate flag must
        // preserve a surviving explicit unstar. A valid deletion receipt
        // remains authoritative, even with the corresponding package absent.
        fs::remove_file(home().join(amber.receipt_name("done"))).unwrap();
        fs::copy(official.join(amber.archive), dir.join(amber.archive)).unwrap();
        seed_in(&dir).unwrap();
        assert_eq!(fs::read(home().join(amber_tag)).unwrap(), original_tag);
        assert!(amber.completed().unwrap());
        assert!(Item::load(red.id).is_err());

        // A previously imported Event Horizon with an explicit manual unstar
        // and name must be reused and not overwritten or duplicated.
        let bh_tag = format!("tag-{}.json", blackhole.id);
        let manual = br#"{"name":"My horizon","favorite":false,"extra":82}"#;
        save(&bh_tag, manual).unwrap();
        fs::remove_file(home().join(blackhole.receipt_name("done"))).unwrap();
        seed_in(&dir).unwrap();
        assert!(blackhole.completed().unwrap());
        assert_eq!(fs::read(home().join(&bh_tag)).unwrap(), manual);
        assert_eq!(items().len(), 3);
        assert_eq!(
            fs::read(home().join("settings.json")).unwrap(),
            prior_config
        );

        // Invalid individual metadata is neither silently accepted nor erased;
        // its failure does not prevent another unregistered item from retrying.
        save(&blackhole.receipt_name("done"), b"invalid receipt").unwrap();
        fs::remove_file(home().join(amber.receipt_name("done"))).unwrap();
        assert!(seed_in(&dir).is_err());
        assert!(amber.completed().unwrap());
        assert_eq!(
            fs::read(home().join(blackhole.receipt_name("done"))).unwrap(),
            b"invalid receipt"
        );
        assert_eq!(fs::read(home().join(bh_tag)).unwrap(), manual);
    }

    // Use a private child process so changing SMILEY_HOME cannot redirect a
    // concurrent test or touch the real library. Never start a host or renderer.
    #[test]
    fn partial_seed_reuses_verified_alternate_and_preserves_metadata() {
        const CHILD: &str = "SMILEY_STARTER_FIX_TEST_HOME";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!(
                "smiley-starters-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let _cleanup = Stage(root.clone());
            let result = std::process::Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "library::starters::tests::partial_seed_reuses_verified_alternate_and_preserves_metadata",
                ])
                .env(CHILD, &root)
                .env("SMILEY_HOME", root.join("data"))
                .status()
                .unwrap();
            assert!(result.success());
            return;
        }
        let root = PathBuf::from(env::var_os(CHILD).unwrap());
        assert_eq!(home(), root.join("data"));
        assert!(root.starts_with(env::temp_dir()));
        let official = official_dir();
        let dir = root.join("archives");
        fs::create_dir(&dir).unwrap();
        let [amber, red, blackhole] = &STARTERS;
        fs::write(dir.join(amber.archive), b"bad archive").unwrap();
        fs::copy(official.join(red.archive), dir.join(red.archive)).unwrap();
        fs::copy(
            official.join(blackhole.archive),
            dir.join(blackhole.archive),
        )
        .unwrap();
        assert!(
            seed_from(&dir)
                .unwrap_err()
                .to_string()
                .contains(amber.archive)
        );
        let red_tag = format!("tag-{}.json", red.id);
        assert!(
            read_json::<crate::catalog::Tag>(&home().join(&red_tag))
                .unwrap()
                .favorite
        );
        save(&red_tag, br#"{"favorite":false}"#).unwrap();

        fs::copy(official.join(amber.archive), dir.join(amber.archive)).unwrap();
        migrate(&dir.join(amber.archive), true).unwrap();
        let damaged = Item::load(amber.id).unwrap().entry;
        fs::write(&damaged, b"leave this file alone").unwrap();
        assert!(seed_from(&dir).is_err());

        let source = root.join("alternate");
        fs::create_dir(&source).unwrap();
        extract(&dir.join(amber.archive), &source).unwrap();
        let manifest = source.join("LivelyInfo.json");
        let mut body = fs::read(&manifest).unwrap();
        body.push(b' ');
        fs::write(manifest, body).unwrap();
        migrate(&source, true).unwrap();
        let alias = items()
            .into_iter()
            .find(|i| i.id != red.id && i.id != amber.id && i.id != blackhole.id)
            .unwrap();
        let tag = format!("tag-{}.json", alias.id);
        let receipt = home().join(format!("raptor-{}.done", amber.exe));
        for bad in [
            r#"{"name":null,"favorite":true,"future":7}"#,
            r#"{"name":"Alias","favorite":"yes"}"#,
            r#"{"favorite":false,"favorite":true}"#,
        ] {
            save(&tag, bad.as_bytes()).unwrap();
            assert!(seed_from(&dir).is_err());
            assert!(!receipt.exists());
            assert_eq!(fs::read(home().join(&tag)).unwrap(), bad.as_bytes());
        }
        save(&tag, br#"{"name":"Alias","future":{"version":7}}"#).unwrap();
        seed_from(&dir).unwrap();
        let shown = crate::catalog::Tag::load(&alias);
        assert_eq!(shown.name, "Alias");
        assert!(shown.favorite);
        let metadata: serde_json::Value = read_json(&home().join(&tag)).unwrap();
        assert_eq!(metadata["future"]["version"], 7);
        assert_eq!(fs::read_to_string(&receipt).unwrap(), alias.id);
        assert_eq!(fs::read(damaged).unwrap(), b"leave this file alone");
        assert!(
            !read_json::<crate::catalog::Tag>(&home().join(red_tag))
                .unwrap()
                .favorite
        );
        assert!(!home().join("settings.json").exists());
    }

    #[test]
    fn official_release_archives() {
        for r in &STARTERS {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../assets/raptors")
                .join(r.archive);
            assert_eq!(hash_file(&path).unwrap(), r.sha);
            let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
            let info: Info =
                serde_json::from_reader(zip.by_name("LivelyInfo.json").unwrap()).unwrap();
            assert_eq!(info.kind, 0);
            let mut sha = Sha256::new();
            io::copy(&mut zip.by_name(&info.file_name).unwrap(), &mut sha).unwrap();
            assert_eq!(format!("{:x}", sha.finalize()), r.exe);
            if r.default_name.is_some() {
                let mut license = String::new();
                zip.by_name("LICENSE")
                    .unwrap()
                    .read_to_string(&mut license)
                    .unwrap();
                assert!(license.contains("MIT License") && license.contains("TrippedUp77"));
            }
        }
        let notices = official_dir().join("EventHorizon-Third-Party-Notices.zip");
        assert_eq!(
            hash_file(&notices).unwrap(),
            "0944937db9056af4cc37e9d0834bf46416351478b4ca79b9580e9cf420c93415"
        );
    }
}
