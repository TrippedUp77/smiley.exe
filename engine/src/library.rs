use crate::desktop::wide;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env,
    fs::{self, File},
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::*;

mod removal;
mod starters;
pub use removal::{LibraryEdit, recover_interrupted_removals, remove_import};
pub use starters::seed_favorites;

pub fn home() -> PathBuf {
    env::var_os("SMILEY_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("Smiley")
        })
}
pub fn binary(name: &str) -> PathBuf {
    env::current_exe()
        .unwrap()
        .with_file_name(format!("{name}.exe"))
}
pub fn detect() -> Vec<PathBuf> {
    let local = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default());
    let mut roots = vec![local.join("Lively Wallpaper")];
    for p in fs::read_dir(local.join("Packages"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if p.file_name()
            .to_string_lossy()
            .to_lowercase()
            .contains("lively")
        {
            for suffix in [
                r"LocalCache\Local\Lively Wallpaper",
                "LocalState",
                r"LocalState\Lively Wallpaper",
            ] {
                roots.push(p.path().join(suffix))
            }
        }
    }
    let mut out = vec![];
    for p in roots {
        let mut paths = vec![p.join("Library")];
        if let Ok(v) = read_json::<serde_json::Value>(&p.join("Settings.json"))
            && let Some(path) = v["WallpaperDir"].as_str()
            && path.as_bytes().get(1) == Some(&b':')
        {
            paths.insert(0, PathBuf::from(path));
        }
        for path in paths {
            if (path.join("wallpapers").is_dir() || path.join(r"SaveData\wptmp").is_dir())
                && !out.contains(&path)
            {
                out.push(path)
            }
        }
    }
    out
}
pub fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    regular(p)?;
    ensure!(p.metadata()?.len() <= 2_097_152, "JSON exceeds 2 MiB");
    let s = fs::read_to_string(p)?;
    let s = s.trim_start_matches('\u{feff}');
    // Some Lively packages contain standalone JSON comment lines.
    if p.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("LivelyProperties.json"))
    {
        let cleaned = s
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(serde_json::from_str(&cleaned)?);
    }
    Ok(serde_json::from_str(s)?)
}
pub fn save(name: &str, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(home())?;
    let tmp = home().join(format!("{}.{}.tmp", name, std::process::id()));
    fs::write(&tmp, bytes)?;
    unsafe {
        if MoveFileExW(
            wide(tmp.to_str().context("Path")?).as_ptr(),
            wide(home().join(name).to_str().context("Path")?).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        ) == 0
        {
            let reason = std::io::Error::last_os_error();
            let _ = fs::remove_file(tmp);
            return Err(reason).with_context(|| format!("Cannot write {name}"));
        }
    }
    Ok(())
}
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub selected: String,
    pub screen: String,
    pub trusted: Vec<String>,
    pub always: bool,
    pub stop: bool,
    pub fullscreen: u8,
    pub pointer: u8,
    pub slow_input: bool,
    // Preserve fields written by a newer compatible manager.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}
impl Config {
    pub fn load() -> Result<Self> {
        Self::read_at(&home().join("settings.json"))
    }
    pub(crate) fn read_at(path: &Path) -> Result<Self> {
        // Defaults are only correct for a genuinely absent file. If a file
        // disappears after this check or cannot be parsed, do not overwrite it.
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).context("Cannot inspect settings.json"),
            Ok(_) => read_json(path).context("Cannot read settings.json; prior settings preserved"),
        }
    }
    pub fn save(&self) -> Result<()> {
        save("settings.json", &serde_json::to_vec_pretty(self)?)
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Info {
    pub title: String,
    #[serde(rename = "Type")]
    pub kind: i32,
    pub file_name: String,
    pub arguments: Option<String>,
    pub thumbnail: Option<String>,
    pub preview: Option<String>,
    pub author: Option<String>,
    pub is_absolute_path: Option<bool>,
}
#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub base: PathBuf,
    pub info: Info,
    pub entry: PathBuf,
    pub thumb: Option<PathBuf>,
    pub warnings: Vec<String>,
    // Only catalog_items constructs a damaged row. It is never a loadable Item.
    damage: Option<String>,
}
impl Item {
    pub fn damage(&self) -> Option<&str> {
        self.damage.as_deref()
    }
    pub fn backend(&self) -> &'static str {
        if self.damage.is_some() {
            return "Damaged";
        }
        let ext = extension(&self.entry);
        match (self.info.kind, ext.as_str()) {
            (0, "exe") => "Native",
            (1 | 2, "html" | "htm") => "Web",
            (3 | 7 | 12, "mp4" | "wmv" | "mov" | "m4v" | "webm" | "mkv") => "Video",
            (3 | 7 | 10 | 12, "jpg" | "jpeg" | "png" | "bmp" | "gif") => "Image",
            _ => "Archive",
        }
    }
    pub fn requires_trust(&self) -> bool {
        matches!(self.backend(), "Native" | "Web")
    }
    pub fn load(id: &str) -> Result<Self> {
        ensure!(
            id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid library ID"
        );
        let path = home().join("library").join(id);
        regular(&path)?;
        let item = inspect(&path.join("files"), id)?;
        Ok(item)
    }
    pub fn verify(&self) -> Result<()> {
        ensure!(self.damage.is_none(), "Damaged import cannot be verified");
        ensure!(
            digest(self.base.parent().context("Missing package folder")?)? == self.id,
            "Package changed. Reimport and review this version."
        );
        Ok(())
    }
    pub fn authorized(&self, c: &Config) -> Result<()> {
        ensure!(self.damage.is_none(), "Damaged import cannot be played");
        ensure!(self.backend() != "Archive", "Unsupported wallpaper type");
        ensure!(
            !self.requires_trust() || c.trusted.contains(&self.id),
            "Trust required for {}",
            self.info.title
        );
        self.verify()
    }
    pub fn clicks(&self) -> bool {
        self.backend() == "Native"
            && match hash_file(&self.entry).as_deref() {
                Ok(
                    "ec5a63dbe51a96c489bdf0813af38011e37d228f6f72ac65b3e6e32523b0109b"
                    | "dd3205e11afb1c24e8fdbe5654a520cdc999fce1312e68d7744e05a64e4e2b38",
                ) => true,
                // The released Event Horizon native build is capture-free.
                // Enable its intended click interaction only with the original
                // empty arguments, after the usual separate package trust.
                Ok("4691a7445c9b5d7f8572b855ab8f2788fb076148d01d7cefa0177481650f8494") => {
                    self.info.arguments.as_deref().unwrap_or("").is_empty()
                }
                _ => false,
            }
    }
}
pub fn items() -> Vec<Item> {
    let mut items = fs::read_dir(home().join("library"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| Item::load(f.file_name().to_str()?).ok())
        .collect::<Vec<_>>();
    items.sort_by_cached_key(|i| i.info.title.to_lowercase());
    items
}
// The canonical library key is generated by the package digest, never supplied
// by a damaged manifest. Keep the exact validation used for scoped removal.
fn valid_package_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// The catalog keeps structurally unreadable imports visible and identifiable.
/// Unlike items(), this can return non-playable placeholders. Never derive
/// their paths, titles, thumbnails or arguments from a broken manifest.
pub fn catalog_items() -> Vec<Item> {
    let library = home().join("library");
    if regular(&library).is_err() {
        return Vec::new();
    }
    let mut entries = fs::read_dir(&library)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let id = file.file_name().into_string().ok()?;
            if !valid_package_id(&id) {
                return None;
            }
            Some(match Item::load(&id) {
                Ok(item) => item,
                Err(e) => Item {
                    info: Info {
                        title: format!("Damaged import [{}]", &id[..12]),
                        kind: -1,
                        file_name: String::new(),
                        arguments: None,
                        thumbnail: None,
                        preview: None,
                        author: None,
                        is_absolute_path: None,
                    },
                    id,
                    base: PathBuf::new(),
                    entry: PathBuf::new(),
                    thumb: None,
                    warnings: Vec::new(),
                    damage: Some(format!("{e:#}")),
                },
            })
        })
        .collect::<Vec<_>>();
    entries.sort_by_cached_key(|i| i.info.title.to_lowercase());
    entries
}

fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn inspect(p: &Path, id: &str) -> Result<Item> {
    regular(p)?;
    let info: Info = read_json(&p.join("LivelyInfo.json")).context("Invalid LivelyInfo.json")?;
    ensure!(
        !info.title.trim().is_empty()
            && info.title.len() <= 512
            && !info.title.chars().any(char::is_control),
        "Invalid title"
    );
    ensure!(
        !info.is_absolute_path.unwrap_or(false),
        "External file reference. Export a portable ZIP first"
    );
    ensure!(
        info.arguments.as_deref().unwrap_or("").len() < 30000
            && !info.arguments.as_deref().unwrap_or("").contains('\0'),
        "Invalid arguments"
    );
    let entry = p.join(relative(&info.file_name)?);
    ensure!(entry.is_file(), "Entry missing: {}", info.file_name);
    let mut component = p.to_owned();
    for part in entry.strip_prefix(p)?.components() {
        component.push(part);
        regular(&component)?;
    }
    let mut warnings = vec![];
    let mut asset = |s: &Option<String>| {
        let s = s.as_deref().filter(|s| !s.is_empty())?;
        if let Ok(path) = relative(s)
            && p.join(&path).is_file()
        {
            return Some(p.join(path));
        }
        warnings.push(format!("Missing or unsafe asset {s}"));
        None
    };
    let thumb = asset(&info.thumbnail);
    asset(&info.preview);
    if p.join("LivelyProperties.json").exists()
        && read_json::<serde_json::Value>(&p.join("LivelyProperties.json")).is_err()
    {
        warnings.push("Invalid properties preserved".into())
    }
    let mut item = Item {
        id: id.into(),
        base: p.into(),
        info,
        entry,
        thumb,
        warnings,
        damage: None,
    };
    if item.backend() == "Archive" {
        item.warnings
            .push(format!("Unsupported type {}. Copy only", item.info.kind))
    }
    Ok(item)
}
pub fn relative(s: &str) -> Result<PathBuf> {
    let mut path = PathBuf::new();
    ensure!(s.len() <= 1024 && !s.is_empty(), "Invalid path length");
    for c in s.split(['\\', '/']) {
        let key = c.split('.').next().unwrap().trim_end().to_uppercase();
        ensure!(
            !c.is_empty()
                && !c.ends_with(['.', ' '])
                && !c.chars().any(|c| c.is_control() || ":*?\"<>|".contains(c))
                && !matches!(
                    key.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
                )
                && !((key.starts_with("COM") || key.starts_with("LPT"))
                    && key[3..].chars().count() == 1
                    && key[3..].chars().next().unwrap().is_numeric()),
            "Unsafe component {c:?}"
        );
        path.push(c)
    }
    Ok(path)
}
fn regular(p: &Path) -> Result<()> {
    ensure!(
        p.symlink_metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "Links and reparse points are prohibited"
    );
    Ok(())
}
const LIMIT: u64 = 2 * 1024 * 1024 * 1024;
fn walk(root: &Path) -> Result<Vec<PathBuf>> {
    fn visit(
        dir: &Path,
        list: &mut Vec<PathBuf>,
        depth: usize,
        count: &mut usize,
        total: &mut u64,
    ) -> Result<()> {
        regular(dir)?;
        ensure!(depth <= 32, "Too many nested directories");
        for e in fs::read_dir(dir)? {
            let e = e?;
            *count += 1;
            ensure!(*count <= 10000, "Too many files");
            relative(e.file_name().to_str().context("Invalid Unicode")?)?;
            let p = e.path();
            regular(&p)?;
            if p.is_dir() {
                visit(&p, list, depth + 1, count, total)?
            } else {
                ensure!(p.is_file(), "Not a file");
                *total = total.saturating_add(p.metadata()?.len());
                ensure!(*total <= LIMIT, "Over 2 GiB");
                list.push(p)
            }
        }
        Ok(())
    }
    let mut list = vec![];
    visit(root, &mut list, 0, &mut 0, &mut 0)?;
    list.sort();
    Ok(list)
}
pub fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn hash_file(p: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    io::copy(&mut File::open(p)?, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}
pub fn digest(root: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    for p in walk(root)? {
        sha.update(
            p.strip_prefix(root)?
                .to_str()
                .context("Invalid Unicode")?
                .as_bytes(),
        );
        sha.update([0]);
        sha.update(p.metadata()?.len().to_le_bytes());
        io::copy(&mut File::open(p)?, &mut sha)?;
    }
    Ok(format!("{:x}", sha.finalize()))
}
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    for p in walk(from)? {
        let dest = to.join(p.strip_prefix(from)?);
        fs::create_dir_all(dest.parent().unwrap())?;
        io::copy(&mut File::open(&p)?, &mut File::create_new(dest)?)?;
    }
    Ok(())
}
fn extract(from: &Path, to: &Path) -> Result<()> {
    ensure!(from.metadata()?.len() <= LIMIT, "Oversized ZIP");
    let mut zip = zip::ZipArchive::new(File::open(from)?)?;
    ensure!(
        zip.len() <= 10000 && !zip.has_overlapping_files()?,
        "Too many or overlapping entries"
    );
    let mut used = HashSet::new();
    let mut total = 0u64;
    for n in 0..zip.len() {
        let mut f = zip.by_index(n)?;
        ensure!(!f.is_symlink() && !f.encrypted(), "Link or encrypted entry");
        let name = relative(f.name().strip_suffix('/').unwrap_or(f.name()))?;
        ensure!(
            name.components().count() <= 32 && used.insert(name.to_string_lossy().to_uppercase()),
            "Duplicate or deeply nested ZIP entry"
        );
        let path = to.join(name);
        if f.is_dir() {
            fs::create_dir_all(path)?;
            continue;
        }
        let size = f.size();
        total = total.saturating_add(size);
        ensure!(total <= LIMIT, "Expanded ZIP exceeds 2 GiB");
        fs::create_dir_all(path.parent().unwrap())?;
        let mut out = File::create_new(path)?;
        ensure!(
            io::copy(&mut (&mut f).take(size + 1), &mut out)? == size,
            "ZIP size mismatch"
        );
    }
    Ok(())
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn migrate(p: &Path, commit: bool) -> Result<String> {
    regular(p)?;
    let root = home();
    fs::create_dir_all(&root)?;
    let dir = root.join(format!(
        "stage-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    fs::create_dir(&dir)?;
    let stage = Stage(dir);
    let files = stage.0.join("files");
    if p.is_dir() {
        ensure!(
            !stage.0.canonicalize()?.starts_with(p.canonicalize()?),
            "Source includes destination"
        );
        let _guard = if p.parent().is_some_and(is_cache) {
            Some(cache_guard(p)?)
        } else {
            None
        };
        inspect(p, "")?;
        copy_tree(p, &files)?;
        if _guard.is_some() {
            ensure!(
                digest(p)? == digest(&files)?,
                "Video package changed during import"
            );
        }
        if let Some(lib) = p.parent().and_then(Path::parent) {
            let saved = lib
                .join(r"SaveData\wpdata")
                .join(p.file_name().context("Folder name")?);
            if saved.is_dir() {
                copy_tree(&saved, &stage.0.join("custom"))?
            }
        }
    } else if extension(p) == "zip" {
        let unpack = stage.0.join("unpack");
        extract(p, &unpack)?;
        let found = walk(&unpack)?
            .into_iter()
            .filter(|q| {
                q.file_name()
                    .unwrap()
                    .eq_ignore_ascii_case("LivelyInfo.json")
            })
            .collect::<Vec<_>>();
        ensure!(found.len() == 1, "Expected one LivelyInfo.json");
        fs::rename(found[0].parent().unwrap(), &files)?;
        if unpack.exists() {
            fs::remove_dir_all(unpack)?;
        }
    } else {
        let kind = match extension(p).as_str() {
            "mp4" | "wmv" | "mov" | "m4v" | "webm" | "mkv" => 3,
            "jpg" | "jpeg" | "bmp" | "gif" | "png" => 12,
            _ => bail!("Select a Lively ZIP, folder, video or image"),
        };
        let file = p
            .file_name()
            .unwrap()
            .to_str()
            .context("Invalid filename")?;
        ensure!(p.metadata()?.len() <= LIMIT, "Over 2 GiB");
        fs::create_dir(&files)?;
        fs::copy(p, files.join(relative(file)?))?;
        fs::write(
            files.join("LivelyInfo.json"),
            serde_json::to_vec(
                &serde_json::json!({"Type":kind,"FileName":file,"Title":p.file_stem().unwrap().to_string_lossy(),"Thumbnail":if kind==12{Some(file)}else{None}}),
            )?,
        )?;
    }
    let item = inspect(&files, "")?;
    let id = digest(&stage.0)?;
    let dest = root.join("library").join(&id);
    let custom = if stage.0.join("custom").exists() {
        " + saved settings"
    } else {
        ""
    };
    let status = if dest.exists() {
        ensure!(
            digest(&dest)? == id,
            "Existing package modified. Quarantined from playback. Remove import {id} in Smiley after reviewing it, then import the original again."
        );
        "Duplicate"
    } else if commit {
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::rename(&stage.0, dest)?;
        "Copied"
    } else {
        "Ready"
    };
    Ok(format!(
        "{status} | {} | {}{custom} | {} {}",
        item.backend(),
        item.info.title,
        id,
        item.warnings.join(", ")
    ))
}
fn is_cache(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("wptmp"))
}
fn cache_guard(p: &Path) -> Result<Vec<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut locks = Vec::new();
    for file in walk(p)? {
        ensure!(
            !matches!(
                extension(&file).as_str(),
                "tmp" | "part" | "crdownload" | "download" | "partial"
            ),
            "Incomplete temporary file"
        );
        let f = File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&file)?;
        ensure!(f.metadata()?.len() > 0, "Empty package file");
        locks.push(f);
    }
    let item = inspect(p, "")?;
    ensure!(
        item.backend() == "Video" && item.warnings.is_empty(),
        "Only complete portable video packages are eligible in wptmp"
    );
    validate_container(&item.entry)?;
    Ok(locks)
}
fn validate_container(path: &Path) -> Result<()> {
    use std::io::{Seek, SeekFrom};
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    ensure!(len >= 32, "Truncated video");
    match extension(path).as_str() {
        "mp4" | "mov" | "m4v" => {
            let (mut pos, mut index, mut data) = (0, false, false);
            for _ in 0..10000 {
                if pos == len {
                    break;
                }
                file.seek(SeekFrom::Start(pos))?;
                let mut header = [0; 8];
                file.read_exact(&mut header)?;
                let mut size = u32::from_be_bytes(header[..4].try_into()?) as u64;
                if size == 1 {
                    let mut extended = [0; 8];
                    file.read_exact(&mut extended)?;
                    size = u64::from_be_bytes(extended);
                    ensure!(size >= 16, "Invalid extended box");
                }
                ensure!(size >= 8 && size <= len - pos, "Incomplete MP4 box");
                index |= &header[4..] == b"moov" && size > 16;
                data |= &header[4..] == b"mdat" && size > 16;
                pos += size;
            }
            ensure!(pos == len && index && data, "Missing MP4 index or media");
        }
        "mkv" | "webm" => {
            let mut head = vec![0; len.min(65536) as usize];
            file.read_exact(&mut head)?;
            ensure!(
                head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
                "Missing EBML header"
            );
            let offset = head
                .windows(4)
                .position(|a| a == [0x18, 0x53, 0x80, 0x67])
                .context("Missing video segment")?
                + 4;
            let first = *head.get(offset).context("Missing segment length")?;
            let n = first.leading_zeros() as usize + 1;
            ensure!(n <= 8 && offset + n <= head.len(), "Invalid segment size");
            let mut size = (first & (0xffu16 >> n) as u8) as u64;
            for b in &head[offset + 1..offset + n] {
                size = (size << 8) + u64::from(*b);
            }
            ensure!(
                size > 0 && size != (1u64 << (7 * n)) - 1 && size <= len - (offset + n) as u64,
                "Unknown or incomplete video segment"
            );
        }
        "wmv" => {
            // A partial ASF file may already have a valid header signature.
            // Require the declared file size from the File Properties object.
            let mut header = [0; 30];
            file.read_exact(&mut header)?;
            let end = u64::from_le_bytes(header[16..24].try_into()?);
            ensure!(
                header[..4] == [0x30, 0x26, 0xb2, 0x75] && end < len,
                "Invalid ASF header"
            );
            let mut pos = 30;
            let mut complete = false;
            for _ in 0..10000 {
                if pos >= end {
                    break;
                }
                file.seek(SeekFrom::Start(pos))?;
                let mut object = [0; 24];
                file.read_exact(&mut object)?;
                let size = u64::from_le_bytes(object[16..].try_into()?);
                ensure!(size >= 24 && size <= end - pos, "Invalid ASF object");
                if object[..16]
                    == [
                        0xa1, 0xdc, 0xab, 0x8c, 0x47, 0xa9, 0xcf, 0x11, 0x8e, 0xe4, 0, 0xc0, 0x0c,
                        0x20, 0x53, 0x65,
                    ]
                {
                    ensure!(size >= 104, "Missing ASF properties");
                    let mut properties = [0; 24];
                    file.read_exact(&mut properties)?;
                    complete = u64::from_le_bytes(properties[16..].try_into()?) == len;
                    break;
                }
                pos += size;
            }
            ensure!(complete, "Unknown or incomplete ASF file");
        }
        _ => bail!("Unsupported temporary video"),
    }
    Ok(())
}
pub fn import(input: &Path, commit: bool) -> Result<String> {
    regular(input)?;
    let mut paths = vec![];
    if !input.join("LivelyInfo.json").is_file() {
        if input.join("wallpapers").is_dir() {
            paths.push(input.join("wallpapers"));
        }
        if input.join(r"SaveData\wptmp").is_dir() {
            regular(&input.join("SaveData"))?;
            paths.push(input.join(r"SaveData\wptmp"));
        }
    }
    if paths.is_empty() {
        paths.push(input.to_owned());
    }
    let mut report = String::new();
    for input in paths {
        if input.is_dir() && !input.join("LivelyInfo.json").is_file() {
            regular(&input)?;
            for e in fs::read_dir(&input)? {
                let p = e?.path();
                if p.is_dir() || (!is_cache(&input) && extension(&p) == "zip") {
                    report += &format!(
                        "{}\n",
                        migrate(&p, commit)
                            .unwrap_or_else(|e| format!("Skipped {} | {e:#}", p.display()))
                    )
                }
            }
        } else {
            report += &migrate(&input, commit)?;
        }
    }
    ensure!(!report.is_empty(), "No packages found");
    if commit {
        save("migration.txt", report.as_bytes())?
    }
    Ok(report)
}

/// Migrate only into an absent data directory. Commit a verified sibling tree
/// in one rename. Never write through the legacy path or merge with a live one.
pub fn upgrade() -> Result<String> {
    let dest = home();
    if dest.try_exists()? {
        return Ok("Existing Smiley data retained".into());
    }
    let src = dest.with_file_name("Stillwater");
    if !src.is_dir() || !src.join("library").is_dir() {
        return Ok("No legacy library found".into());
    }
    regular(&src)?;
    regular(&src.join("library"))?;
    let staging = dest.with_file_name(format!(
        ".smiley-upgrade-{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed()?.as_nanos()
    ));
    fs::create_dir(&staging)?;
    let tmp = Stage(staging);
    fs::create_dir(tmp.0.join("library"))?;
    let mut ids = HashSet::new();
    for entry in fs::read_dir(src.join("library"))? {
        let entry = entry?;
        let id = entry.file_name().to_string_lossy().to_string();
        if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let copy = tmp.0.join("library").join(&id);
        copy_tree(&entry.path(), &copy)?;
        ensure!(
            digest(&copy)? == id,
            "Changed package {id}. Source left intact."
        );
        inspect(&copy.join("files"), &id)?;
        for prefix in ["prefs", "media"] {
            let name = format!("{prefix}-{id}.json");
            let file = src.join(&name);
            if file.is_file() {
                regular(&file)?;
                fs::copy(file, tmp.0.join(name))?;
            }
        }
        for name in ["Local Storage", "IndexedDB"] {
            let rel = PathBuf::from("profiles")
                .join(&id)
                .join("EBWebView")
                .join("Default")
                .join(name);
            let data = src.join(&rel);
            if data.is_dir() {
                copy_tree(&data, &tmp.0.join(rel))?;
            }
        }
        ids.insert(id);
    }
    if src.join("settings.json").exists() {
        let mut c: Config = read_json(&src.join("settings.json"))?;
        c.trusted.retain(|id| ids.contains(id));
        if !ids.contains(&c.selected) {
            c.selected.clear();
        }
        fs::write(tmp.0.join("settings.json"), serde_json::to_vec_pretty(&c)?)?;
    }
    let summary = format!(
        "Copied and verified {} Stillwater packages. Original data retained.",
        ids.len()
    );
    fs::write(tmp.0.join("migration.txt"), &summary)?;
    ensure!(
        !dest.try_exists()?,
        "Destination now exists. No changes made."
    );
    // No MOVEFILE_REPLACE_EXISTING flag. A concurrent first launch cannot overwrite data.
    unsafe {
        ensure!(
            MoveFileExW(
                wide(&tmp.0.to_string_lossy()).as_ptr(),
                wide(&dest.to_string_lossy()).as_ptr(),
                MOVEFILE_WRITE_THROUGH
            ) != 0,
            "Cannot commit migration: {}",
            std::io::Error::last_os_error()
        );
    }
    Ok(summary)
}
