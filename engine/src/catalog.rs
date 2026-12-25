use crate::library::*;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub name: String,
    pub favorite: bool,
}
impl Tag {
    pub fn load(i: &Item) -> Self {
        read_json(&home().join(format!("tag-{}.json", i.id))).unwrap_or_default()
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
    pub fn save(&self, item: &Item) -> Result<()> {
        let _edit = LibraryEdit::begin()?;
        Item::load(&item.id)?;
        save(&format!("tag-{}.json", item.id), &serde_json::to_vec(self)?)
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
}
