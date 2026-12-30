use crate::library::*;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub name: String,
    pub favorite: bool,
}
// Keep the original JSON object alongside the typed view. Read the bytes once
// (not twice from a file that may have changed). The typed parse rejects invalid
// known field types and ambiguous duplicate known keys before any edit can write.
struct Document {
    tag: Tag,
    raw: Value,
}
impl Document {
    fn read(path: &Path) -> Result<Self> {
        const LIMIT: u64 = 2_097_152;
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    tag: Tag::default(),
                    raw: json!({}),
                });
            }
            Err(e) => return Err(e.into()),
        };
        ensure!(
            meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Invalid favorite metadata file"
        );
        let file = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)?;
        ensure!(
            file.metadata()?.len() <= LIMIT,
            "Favorite metadata exceeds 2 MiB"
        );
        let mut text = String::new();
        file.take(LIMIT + 1).read_to_string(&mut text)?;
        ensure!(
            text.len() as u64 <= LIMIT,
            "Favorite metadata exceeds 2 MiB"
        );
        let text = text.trim_start_matches('\u{feff}');
        let tag = serde_json::from_str::<Tag>(text)?;
        let raw: Value = serde_json::from_str(text)?;
        ensure!(raw.is_object(), "Invalid favorite metadata object");
        Ok(Self { tag, raw })
    }
}
enum Change<'a> {
    Favorite(bool),
    Name(&'a str),
}
impl Tag {
    // A catalog can still display entries whose metadata temporarily cannot be
    // read. This snapshot is never used as the source document for a mutation.
    pub fn load(i: &Item) -> Self {
        Self::read(i).unwrap_or_default()
    }
    pub fn read(i: &Item) -> Result<Self> {
        Ok(Document::read(&home().join(format!("tag-{}.json", i.id)))?.tag)
    }
    pub fn title<'a>(&'a self, i: &'a Item) -> &'a str {
        if self.name.is_empty() {
            &i.info.title
        } else {
            &self.name
        }
    }
    pub fn rename(&mut self, title: &str, original: &str) -> Result<()> {
        let title = title.trim();
        ensure!(
            !title.is_empty()
                && title.encode_utf16().count() <= 160
                && !title.chars().any(char::is_control),
            "Enter a name between 1 and 160 characters."
        );
        self.name = if title == original {
            String::new()
        } else {
            title.to_owned()
        };
        Ok(())
    }
    // Name is the sole field changed here; an empty string explicitly selects
    // the original name, as in the manager's Original name action.
    pub fn set_name(item: &Item, name: &str) -> Result<Self> {
        Self::change(item, Change::Name(name))
    }
    pub fn set_favorite(item: &Item, on: bool) -> Result<Self> {
        Self::change(item, Change::Favorite(on))
    }
    fn change(item: &Item, change: Change<'_>) -> Result<Self> {
        let _edit = LibraryEdit::begin()?;
        let current = Item::load(&item.id)?;
        let filename = format!("tag-{}.json", current.id);
        let mut doc = Document::read(&home().join(&filename))
            .context("Could not read favorite metadata; the original file was retained")?;
        match change {
            Change::Favorite(on) => {
                if on == doc.tag.favorite {
                    return Ok(doc.tag);
                }
                doc.tag.favorite = on;
                doc.raw["favorite"] = json!(on);
            }
            Change::Name(name) => {
                let previous = doc.tag.name.clone();
                if name.is_empty() {
                    doc.tag.name.clear();
                } else {
                    doc.tag.rename(name, &current.info.title)?;
                }
                if doc.tag.name == previous {
                    return Ok(doc.tag);
                }
                doc.raw["name"] = json!(doc.tag.name);
            }
        }
        save(&filename, &serde_json::to_vec(&doc.raw)?)?;
        Ok(doc.tag)
    }
    /// Starter registration already holds the library edit reservation. Preserve
    /// existing aliases/unknown fields and, when previous registration or an
    /// explicit manual choice is plausible, preserve an explicit unstar.
    pub(crate) fn register_starter(
        item: &Item,
        preserve_explicit_unstar: bool,
        default_name: Option<&str>,
    ) -> Result<()> {
        let filename = format!("tag-{}.json", item.id);
        let mut doc = Document::read(&home().join(&filename))
            .context("Invalid favorite metadata; original retained")?;
        let preserve_unstar =
            preserve_explicit_unstar && doc.raw.get("favorite") == Some(&json!(false));
        let mut changed = false;
        if !preserve_unstar && !doc.tag.favorite {
            doc.tag.favorite = true;
            doc.raw["favorite"] = json!(true);
            changed = true;
        }
        if !preserve_unstar
            && doc.raw.get("name").is_none()
            && let Some(name) = default_name
        {
            doc.tag.rename(name, &item.info.title)?;
            doc.raw["name"] = json!(doc.tag.name);
            changed = true;
        }
        if changed {
            save(&filename, &serde_json::to_vec(&doc.raw)?)?;
        }
        let visible = Tag::read(item)?;
        ensure!(
            visible.favorite == doc.tag.favorite && visible.name == doc.tag.name,
            "Starter metadata was not saved"
        );
        Ok(())
    }

    pub fn matches(&self, title: &str, query: &str, only: bool) -> bool {
        (!only || self.favorite) && title.to_lowercase().contains(&query.trim().to_lowercase())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_name_and_filter() {
        let mut t = Tag::default();
        t.rename("  ÉCHO Ship ", "Old").unwrap();
        assert!(!t.matches(&t.name, "écho", true));
        t.favorite = true;
        let mut t: Tag = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert!(t.matches(&t.name, " éChO ", true));
        assert!(!t.matches(&t.name, "old", false));
        assert!(t.rename("\n", "Old").is_err());
        assert!(t.rename(&"x".repeat(161), "Old").is_err());
        t.rename("Old", "Old").unwrap();
        assert!(t.favorite && t.name.is_empty());
    }
    #[test]
    fn explicit_edits_merge_latest_tag_and_never_replace_unreadable_metadata() -> Result<()> {
        const CHILD: &str = "SMILEY_TAG_EDIT_TEST_ROOT";
        if std::env::var_os(CHILD).is_none() {
            struct Temp(std::path::PathBuf);
            impl Drop for Temp {
                fn drop(&mut self) {
                    let _ = fs::remove_dir_all(&self.0);
                }
            }
            let root = std::env::temp_dir().join(format!(
                "smiley-tags-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed()?.as_nanos(),
            ));
            fs::create_dir(&root)?;
            let _cleanup = Temp(root.clone());
            ensure!(
                std::process::Command::new(std::env::current_exe()?)
                    .args(["--exact", "catalog::tests::explicit_edits_merge_latest_tag_and_never_replace_unreadable_metadata"])
                    .env(CHILD, &root)
                    .env("SMILEY_HOME", root.join("data"))
                    .status()?
                    .success(),
                "Isolated tag edit test failed"
            );
            return Ok(());
        }
        let root = std::path::PathBuf::from(std::env::var_os(CHILD).unwrap());
        ensure!(
            root.starts_with(std::env::temp_dir()) && home() == root.join("data"),
            "Refusing non-isolated tag test"
        );
        let source = root.join("source");
        fs::create_dir(&source)?;
        fs::write(source.join("index.html"), b"fixture")?;
        fs::write(
            source.join("LivelyInfo.json"),
            br#"{"Type":1,"Title":"Original","FileName":"index.html"}"#,
        )?;
        import(&source, true)?;
        let item = items().pop().context("Missing test import")?;
        let path = home().join(format!("tag-{}.json", item.id));
        let metadata = || read_json::<Value>(&path);
        // Missing is the only condition that permits defaults, and a one-field
        // change need not manufacture unrelated fields in a new document.
        assert!(!Tag::read(&item)?.favorite);
        Tag::set_favorite(&item, true)?;
        assert_eq!(metadata()?, json!({"favorite":true}));
        fs::write(&path, br#"{"name":"KUDA QA unique movie","favorite":false,"extra":82,"future":{"keep":[4,true]}}"#)?;
        let displayed = Tag::load(&item);
        Tag::set_favorite(&item, !displayed.favorite)?;
        assert_eq!(
            metadata()?,
            json!({"name":"KUDA QA unique movie","favorite":true,"extra":82,"future":{"keep":[4,true]}})
        );
        // An external change between rendering and editing must be merged.
        fs::write(&path, br#"{"name":"Updated elsewhere","favorite":false,"extra":83,"future":{"keep":[4,true]}}"#)?;
        Tag::set_favorite(&item, true)?;
        assert_eq!(
            metadata()?,
            json!({"name":"Updated elsewhere","favorite":true,"extra":83,"future":{"keep":[4,true]}})
        );
        fs::write(&path, br#"{"name":"Updated elsewhere","favorite":false,"extra":84,"future":{"keep":[4,true]}}"#)?;
        let updated = Tag::set_name(&item, "Renamed")?;
        assert_eq!(updated.name, "Renamed");
        assert!(!updated.favorite);
        assert_eq!(
            metadata()?,
            json!({"name":"Renamed","favorite":false,"extra":84,"future":{"keep":[4,true]}})
        );
        let cleared = Tag::set_name(&item, "")?;
        assert_eq!(cleared.title(&item), "Original");
        assert_eq!(
            metadata()?,
            json!({"name":"","favorite":false,"extra":84,"future":{"keep":[4,true]}})
        );
        // Editing must reject, never repair by default, any unreadable document.
        for bad in [
            r#"{"name":null,"favorite":false,"extra":82}"#,
            r#"{"name":"Alias","favorite":"false","extra":82}"#,
            r#"{"favorite":false,"favorite":true,"extra":82}"#,
            r#"["Alias",false]"#,
            "{broken",
        ] {
            fs::write(&path, bad)?;
            assert!(Tag::read(&item).is_err());
            assert!(Tag::set_favorite(&item, true).is_err());
            assert!(Tag::set_name(&item, "New").is_err());
            assert_eq!(fs::read(&path)?, bad.as_bytes());
        }
        let original = br#"{"name":"Alias","favorite":false,"extra":82}"#;
        fs::write(&path, original)?;
        let lock = fs::File::options().read(true).share_mode(0).open(&path)?;
        assert!(Tag::read(&item).is_err());
        assert!(Tag::set_favorite(&item, true).is_err());
        assert!(Tag::set_name(&item, "New").is_err());
        drop(lock);
        let reservation = LibraryEdit::begin()?;
        assert!(Tag::set_name(&item, "New").is_err());
        drop(reservation);
        assert_eq!(fs::read(&path)?, original);
        Tag::set_name(&item, "New")?;
        assert_eq!(
            metadata()?,
            json!({"name":"New","favorite":false,"extra":82})
        );
        Ok(())
    }
}
