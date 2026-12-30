use super::*;
use crate::control::{self, RELOAD};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
    System::Threading::CreateMutexW,
};

// Keep concurrent CLI writes out of the stop-and-remove transaction. The
// kernel releases the name when its last handle closes, even on process exit.
pub struct LibraryEdit(HANDLE);
impl LibraryEdit {
    pub fn begin() -> Result<Self> {
        let name = wide(&format!(
            r"Local\Smiley.Edit.{:x}",
            Sha256::digest(home().to_string_lossy().to_lowercase().as_bytes())
        ));
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            ensure!(!h.is_null(), "Cannot reserve the library for editing");
            let guard = Self(h);
            ensure!(
                GetLastError() != ERROR_ALREADY_EXISTS,
                "Another library change is in progress. Try again shortly."
            );
            Ok(guard)
        }
    }
}
impl Drop for LibraryEdit {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    Package,
    Profile,
    Prefs,
    Media,
    Tag,
}
impl Part {
    fn path(self, root: &Path, id: &str) -> PathBuf {
        match self {
            Self::Package => root.join("library").join(id),
            Self::Profile => root.join("profiles").join(id),
            Self::Prefs => root.join(format!("prefs-{id}.json")),
            Self::Media => root.join(format!("media-{id}.json")),
            Self::Tag => root.join(format!("tag-{id}.json")),
        }
    }
    fn exists(self, path: &Path) -> Result<bool> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
            Ok(_) => {
                regular(path)?;
                ensure!(
                    if matches!(self, Self::Package | Self::Profile) {
                        path.is_dir()
                    } else {
                        path.is_file()
                    },
                    "Unexpected data type at {}",
                    path.display()
                );
                Ok(true)
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RemovalRecord {
    version: u8,
    id: String,
    parts: Vec<Part>,
}
impl RemovalRecord {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && valid_package_id(&self.id)
                && self.parts.first() == Some(&Part::Package)
                && self.parts.windows(2).all(|p| p[0] < p[1]),
            "Invalid removal record"
        );
        Ok(())
    }
}

fn safe_root() -> Result<PathBuf> {
    let root = home();
    ensure!(
        root.is_absolute(),
        "Expected an absolute Smiley data folder"
    );
    regular(&root)?;
    if env::var_os("SMILEY_HOME").is_some() {
        let actual = root.canonicalize()?;
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            for name in ["Stillwater", "Lively Wallpaper"] {
                if let Ok(origin) = PathBuf::from(&local).join(name).canonicalize() {
                    ensure!(
                        !actual.starts_with(origin),
                        "Refusing to edit an original library"
                    );
                }
            }
        }
    }
    Ok(root)
}

// Only locally generated path components are allowed. Never derive a deletion
// path from a manifest, entry point, original filename or import report.
fn targets(id: &str) -> Result<Vec<(Part, PathBuf)>> {
    ensure!(valid_package_id(id), "Invalid wallpaper ID");
    let root = safe_root()?;
    regular(&root.join("library"))?;
    let package = Part::Package.path(&root, id);
    regular(&package)?;
    // Removal is a scoped operation on the exact generated ID directory, not
    // playback authorization. A broken or absent manifest is never consulted.
    // detach() checks the complete directory trees (including links and locks)
    // again before moving anything and rolls settings back on failure.
    ensure!(package.is_dir(), "Expected a package directory");
    let mut paths = vec![(Part::Package, package)];
    let profiles = root.join("profiles");
    if profiles.try_exists()? {
        regular(&profiles)?;
        let profile = profiles.join(id);
        if profile.try_exists()? {
            regular(&profile)?;
            ensure!(profile.is_dir(), "Invalid browser profile");
            paths.push((Part::Profile, profile));
        }
    }
    for part in [Part::Prefs, Part::Media, Part::Tag] {
        let file = part.path(&root, id);
        if part.exists(&file)? {
            paths.push((part, file));
        }
    }
    Ok(paths)
}

fn check_tree(path: &Path, depth: usize) -> Result<()> {
    regular(path)?;
    ensure!(depth <= 100, "Excessive nesting in wallpaper data");
    if path.is_dir() {
        for child in fs::read_dir(path)? {
            check_tree(&child?.path(), depth + 1)?;
        }
    } else {
        ensure!(path.is_file(), "Invalid wallpaper file");
        // Check for locked files before moving any part of the package.
        use std::os::windows::fs::OpenOptionsExt;
        File::options()
            .access_mode(DELETE)
            .open(path)
            .with_context(|| {
                format!(
                    "Cannot remove {}. Close any apps using it and try again.",
                    path.display()
                )
            })?;
    }
    Ok(())
}

fn detach(id: &str) -> Result<PathBuf> {
    // Recheck after the host stopped and WebView2 finished writing its profile.
    let paths = targets(id)?;
    for (_, p) in &paths {
        // WebView2 may finish flushing its profile after its parent exits.
        // Retry only transient Windows file errors and only during removal.
        for attempt in 0..=5 {
            let Err(e) = check_tree(p, 0) else { break };
            if attempt == 5
                || !e
                    .downcast_ref::<io::Error>()
                    .is_some_and(|v| matches!(v.raw_os_error(), Some(2 | 3 | 5 | 32 | 33)))
            {
                return Err(e);
            }
            std::thread::sleep(std::time::Duration::from_millis(65 << attempt));
        }
    }
    let staging = home().join(format!(
        ".removing-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    fs::create_dir(&staging)?;
    // Every numeric slot is meaningful only alongside this typed record.
    // Flush it before the first move, so even a hard process exit is recoverable.
    let record = RemovalRecord {
        version: 1,
        id: id.to_owned(),
        parts: paths.iter().map(|(part, _)| *part).collect(),
    };
    let mut journal = File::create_new(staging.join("record.json"))?;
    io::Write::write_all(&mut journal, &serde_json::to_vec(&record)?)?;
    journal.sync_all()?;
    drop(journal);
    for (i, (_, p)) in paths.iter().enumerate() {
        // A browser subprocess may still hold the directory itself open.
        let dest = staging.join(i.to_string());
        let mut moved = move_no_replace(p, &dest);
        for delay in [65, 130, 260, 520, 1040] {
            if !matches!(
                moved.as_ref().err().and_then(io::Error::raw_os_error),
                Some(5 | 32 | 33)
            ) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if regular(p).is_err() {
                break;
            }
            moved = move_no_replace(p, &dest);
        }
        if let Err(e) = moved {
            for j in (0..i).rev() {
                move_no_replace(&staging.join(j.to_string()), &paths[j].1)
                    .with_context(|| format!("Remaining files are in {}", staging.display()))
                    .context(IncompleteRollback)?;
            }
            let _ = fs::remove_file(staging.join("record.json"));
            let _ = fs::remove_dir(&staging);
            return Err(e).with_context(|| {
                format!(
                    "Cannot move {}. Close any apps using it and retry",
                    p.display()
                )
            });
        }
    }
    // Commit the confirmed removal by changing its phase atomically before
    // beginning irreversible disposal. A crash during deletion can leave only
    // .removed-*; recovery will report, never restore or purge that partial tree.
    let committed = staging.with_file_name(
        staging
            .file_name()
            .and_then(|v| v.to_str())
            .context("Removal directory name")?
            .replacen(".removing-", ".removed-", 1),
    );
    // The final directory rename can also encounter a transient sharing
    // violation after individual slots moved successfully. Keep the journal
    // uncommitted and revalidate before each bounded, no-replace retry.
    let mut commit = move_no_replace(&staging, &committed);
    for delay in [65, 130, 260, 520] {
        if !matches!(
            commit.as_ref().err().and_then(io::Error::raw_os_error),
            Some(5 | 32 | 33)
        ) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(delay));
        if check_tree(&staging, 0).is_err() {
            continue;
        }
        commit = move_no_replace(&staging, &committed);
    }
    commit
        .with_context(|| format!("Remaining files are in {}", staging.display()))
        .context(IncompleteRollback)?;
    Ok(committed)
}

#[derive(Debug)]
struct IncompleteRollback;
impl std::fmt::Display for IncompleteRollback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Removal interrupted; recover the staged import after exiting the host")
    }
}
impl std::error::Error for IncompleteRollback {}

fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let path = |p: &Path| {
        p.to_str()
            .map(wide)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid removal path"))
    };
    let from = path(from)?;
    let to = path(to)?;
    // MoveFileEx without REPLACE_EXISTING never overwrites a new destination,
    // even if another process creates it after the preflight checks.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// Names are produced locally; malformed or unrelated names are never moved.
fn valid_stage_name(name: &str) -> bool {
    name.strip_prefix(".removing-")
        .and_then(|s| s.split_once('-'))
        .is_some_and(|(pid, stamp)| {
            !pid.is_empty()
                && pid.bytes().all(|c| c.is_ascii_digit())
                && pid.parse::<u32>().is_ok()
                && !stamp.is_empty()
                && stamp.bytes().all(|c| c.is_ascii_digit())
                && stamp.parse::<u128>().is_ok()
        })
}

fn check_parent(path: &Path) -> Result<()> {
    let parent = path.parent().context("Missing recovery parent")?;
    regular(parent)?;
    ensure!(parent.is_dir(), "Invalid recovery parent");
    Ok(())
}

fn forget_selection(id: &str) -> Result<()> {
    // A stale configuration must never automatically launch a recovered copy.
    // Preserve unrelated settings and require normal trust/selection again.
    let mut cfg = Config::load()?;
    let active = cfg.selected.eq_ignore_ascii_case(id);
    let count = cfg.trusted.len();
    if active {
        cfg.selected.clear();
    }
    cfg.trusted.retain(|v| !v.eq_ignore_ascii_case(id));
    if active || count != cfg.trusted.len() {
        cfg.save()?;
    }
    Ok(())
}

fn recover_recorded(root: &Path, stage: &Path) -> Result<String> {
    let path = stage.join("record.json");
    let record: RemovalRecord = read_json(&path).context("Cannot read removal record")?;
    record.validate()?;
    // Extra files, unexpected slots, invalid types, links and collisions are
    // ambiguous. Leave the entire stage untouched if preflight fails.
    for file in fs::read_dir(stage)? {
        let name = file?.file_name();
        ensure!(
            name == "record.json"
                || (0..record.parts.len()).any(|i| name == i.to_string().as_str()),
            "Unexpected files in removal stage"
        );
    }
    let mut moves = Vec::new();
    let mut package_staged = false;
    for (i, part) in record.parts.iter().copied().enumerate() {
        let source = stage.join(i.to_string());
        let dest = part.path(root, &record.id);
        check_parent(&dest)?;
        let staged = part.exists(&source)?;
        let present = part.exists(&dest)?;
        ensure!(
            !(staged && present),
            "Recovery collision at {}; both copies retained",
            dest.display()
        );
        ensure!(staged || present, "Missing removal data for {part:?}");
        if staged {
            check_tree(&source, 0)?;
            if part == Part::Package {
                package_staged = true;
            }
            moves.push((source, dest));
        }
    }
    if package_staged {
        let package = stage.join("0");
        ensure!(
            digest(&package)? == record.id,
            "Staged package no longer matches its recorded ID; manual review required"
        );
        inspect(&package.join("files"), &record.id)?;
        forget_selection(&record.id)?;
    } else if !moves.is_empty() {
        // If the package is already back, only merge missing sidecars into a
        // verified identical item. Never attach them to a different package.
        Item::load(&record.id)?.verify()?;
    }
    let count = moves.len();
    // Restore the package last, so a resumed interruption never makes a
    // recovered entry visible before its previously moved sidecars are back.
    for (source, dest) in moves.into_iter().rev() {
        check_parent(&dest)?;
        regular(&source)?;
        move_no_replace(&source, &dest)?;
    }
    regular(&path)?;
    fs::remove_file(path)?;
    fs::remove_dir(stage)?;
    Ok(format!(
        "Recovered interrupted removal {} ({count} moved part(s)). No trust was granted.",
        record.id
    ))
}

fn recover_legacy(root: &Path, stage: &Path) -> Result<String> {
    // Before the journal, slot 0 was always the package but later numeric slots
    // were optional. Never guess the identity of those unlabelled sidecars.
    let mut files = fs::read_dir(stage)?;
    let entry = files.next().context("Empty legacy removal folder")??;
    ensure!(
        entry.file_name() == "0" && files.next().is_none(),
        "Legacy removal has ambiguous numbered data; manual review required"
    );
    drop(files);
    let source = stage.join("0");
    regular(&source)?;
    ensure!(source.is_dir(), "Missing legacy package directory");
    check_tree(&source, 0)?;
    let id = digest(&source)?;
    ensure!(valid_package_id(&id), "Invalid recovered package ID");
    inspect(&source.join("files"), &id)?;
    let dest = Part::Package.path(root, &id);
    check_parent(&dest)?;
    ensure!(
        !Part::Package.exists(&dest)?,
        "Recovery collision at {}; both copies retained",
        dest.display()
    );
    // A valid package alone could be the last trace of a completed deletion.
    // A matching sidecar that never moved is evidence of incomplete detachment.
    let mut evidence = false;
    for part in [Part::Prefs, Part::Media, Part::Tag] {
        evidence |= part.exists(&part.path(root, &id))?;
    }
    let profile = Part::Profile.path(root, &id);
    if profile.parent().is_some_and(Path::is_dir) {
        check_parent(&profile)?;
        evidence |= Part::Profile.exists(&profile)?;
    }
    ensure!(
        evidence,
        "Legacy removal phase cannot be established; manual review required"
    );
    forget_selection(&id)?;
    move_no_replace(&source, &dest)?;
    fs::remove_dir(stage)?;
    Ok(format!(
        "Recovered interrupted legacy removal {id}. Existing preferences retained; no trust was granted."
    ))
}

/// Run only on explicit recovery or manager startup, never during healthy idle
/// playback. Recovery only moves known, incomplete transaction data back to
/// absent destinations. Unknown or committed remnants are retained and reported.
pub fn recover_interrupted_removals() -> Result<String> {
    let root = home();
    if !root.try_exists()? {
        return Ok(String::new());
    }
    let root = safe_root()?;
    let mut stages = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".removing-") || name.starts_with(".removed-") {
            stages.push((name, entry.path()));
        }
    }
    if stages.is_empty() {
        return Ok(String::new());
    }
    stages.sort_by(|a, b| a.0.cmp(&b.0));
    let _edit = LibraryEdit::begin()?;
    let mut report = Vec::new();
    for (name, stage) in stages {
        let result = (|| -> Result<String> {
            ensure!(
                valid_stage_name(&name),
                "Unrecognised or committed removal; manual review required"
            );
            regular(&stage)?;
            ensure!(stage.is_dir(), "Invalid removal directory");
            // Do not put previously detached content underneath an active host
            // with an older in-memory selection or a live WebView profile.
            ensure!(
                control::host().is_null(),
                "Exit the tray host and reopen the library to recover this import"
            );
            match fs::symlink_metadata(stage.join("record.json")) {
                Ok(_) => recover_recorded(&root, &stage),
                Err(e) if e.kind() == io::ErrorKind::NotFound => recover_legacy(&root, &stage),
                Err(e) => Err(e.into()),
            }
        })();
        report.push(match result {
            Ok(message) => message,
            Err(e) => format!("Kept {}: {e:#}", stage.display()),
        });
    }
    Ok(report.join("\n"))
}

pub fn remove_import(id: &str) -> Result<()> {
    let _edit = LibraryEdit::begin()?;
    targets(id)?;
    let settings = home().join("settings.json");
    let before: Config = if settings.try_exists()? {
        read_json(&settings)?
    } else {
        Config::default()
    };
    let mut next = before.clone();
    let active = next.selected.eq_ignore_ascii_case(id);
    if active {
        next.selected.clear();
    }
    next.trusted.retain(|v| !v.eq_ignore_ascii_case(id));
    let changed = active || before.trusted != next.trusted;
    if changed {
        next.save()?;
    }
    let result = control::wait_for_reload().and_then(|()| detach(id));
    let staging = match result {
        Ok(folder) => folder,
        Err(err) => {
            if changed && !err.is::<IncompleteRollback>() {
                before
                    .save()
                    .context("Could not restore the previous playback selection")?;
                if !control::host().is_null() {
                    let _ = control::send(RELOAD);
                }
            }
            return Err(err);
        }
    };
    // Nothing is destroyed until all moves succeed. Only this private folder
    // can be deleted recursively. Never remove the library or profile roots.
    fs::remove_dir_all(&staging).with_context(|| {
        format!(
            "Wallpaper removed. Windows could not finish clearing {}",
            staging.display()
        )
    })
}
