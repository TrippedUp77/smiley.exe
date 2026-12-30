use super::*;
use std::os::windows::fs::OpenOptionsExt;

struct Starter {
    archive: &'static str,
    sha: &'static str,
    exe: &'static str,
    id: &'static str,
}
const RAPTORS: [Starter; 2] = [
    Starter {
        archive: "DinoEye-Amber-DX12-InputFix.zip",
        sha: "ccb3deaae3b21110f2030b866646929ca148bd5448271cdf1ac8cfdbea75a8f4",
        exe: "ec5a63dbe51a96c489bdf0813af38011e37d228f6f72ac65b3e6e32523b0109b",
        id: "bdaecf6a865e5984478694aa117e6486d805e93721d98a51dc5408e053377806",
    },
    Starter {
        archive: "Red-Iris-Raptor-DX12-InputFix.zip",
        sha: "3b78651bf1dabe28555cb21dc2c63c6a47981fb2d73c51095a50b374c28ffea0",
        exe: "dd3205e11afb1c24e8fdbe5654a520cdc999fce1312e68d7744e05a64e4e2b38",
        id: "3b83084b6b0ceb52e18c8e6379683e993661a8830236b2dfa8874b5c5b6607c6",
    },
];

impl Starter {
    fn matches(&self, i: &Item) -> bool {
        i.backend() == "Native"
            && i.info.arguments.as_deref().unwrap_or("").is_empty()
            && hash_file(&i.entry).is_ok_and(|h| h == self.exe)
    }
    fn verified_item(&self, id: &str) -> Result<Item> {
        let item = Item::load(id)?;
        ensure!(self.matches(&item), "Unexpected Raptor executable");
        item.verify()?;
        Ok(item)
    }
    fn apply(&self, dir: &Path) -> Result<()> {
        let marker = format!("raptor-{}.done", self.exe);
        if home().join(&marker).try_exists()? {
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
        let pending = format!("raptor-{}.pending", self.exe);
        let journal = home().join(&pending);
        let item = if journal.try_exists()? {
            let id = fs::read_to_string(&journal)?;
            ensure!(
                id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid import record"
            );
            // The journal is written only after the verified package exists.
            // If removed in the meantime, respect that decision.
            if !home().join("library").join(&id).try_exists()? {
                return save(&marker, id.as_bytes());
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
        let id = item.id;
        save(&pending, id.as_bytes())?;
        // Preserve aliases and unknown fields. Never default a damaged tag.
        let name = format!("tag-{id}.json");
        let path = home().join(&name);
        let mut tag: serde_json::Value = if path.try_exists()? {
            // Validate the original, including wrong types and duplicate known
            // fields, with exactly the schema used by the Favorites catalog.
            let _: crate::catalog::Tag =
                read_json(&path).context("Invalid favorite metadata; original retained")?;
            read_json(&path)?
        } else {
            serde_json::json!({})
        };
        ensure!(tag.is_object(), "Invalid favorite metadata");
        if tag.get("favorite").and_then(|v| v.as_bool()) != Some(true) {
            tag["favorite"] = true.into();
            save(&name, &serde_json::to_vec(&tag)?)?;
        }
        let visible: crate::catalog::Tag = read_json(&path)?;
        ensure!(visible.favorite, "Favorite was not saved");
        save(&marker, id.as_bytes())?;
        let _ = fs::remove_file(journal);
        Ok(())
    }
}

// Only the primary library manager runs this. The durable receipt survives
// removal, rollback and unstar. Never select, grant trust or notify the host.
pub fn seed_raptors() -> Result<()> {
    const DONE: &str = "raptors-inputfix-v1.done";
    if home().join(DONE).try_exists()? {
        return Ok(());
    }
    let _edit = LibraryEdit::begin()?;
    let exe = env::current_exe()?;
    let dir = exe.parent().context("Missing program directory")?;
    seed_from(dir)?;
    save(DONE, b"1")
}

fn seed_from(dir: &Path) -> Result<()> {
    // Each starter has its own durable receipt. Failure of one should not deprive
    // the user of the other, or cause a completed item to be re-starred on retry.
    let mut problems = Vec::new();
    for starter in &RAPTORS {
        if let Err(e) = starter.apply(dir) {
            problems.push(format!("{}: {e:#}", starter.archive));
        }
    }
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let official = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/raptors");
        let dir = root.join("archives");
        fs::create_dir(&dir).unwrap();
        let [amber, red] = &RAPTORS;
        fs::write(dir.join(amber.archive), b"bad archive").unwrap();
        fs::copy(official.join(red.archive), dir.join(red.archive)).unwrap();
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
            .find(|i| i.id != red.id && i.id != amber.id)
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
        for r in &RAPTORS {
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
        }
    }
}
