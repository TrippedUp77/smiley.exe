use crate::{control::*, library::*};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::fs;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CHANGE: usize = 7;
pub const CHANGED: u32 = WM_APP + 66;
#[derive(Clone, Default, Debug)]
pub struct Sheet {
    pub id: String,
    pub fields: Value,
    pub values: Value,
}
pub fn number(n: f64) -> Value {
    if n.fract().abs() < 1e-8 {
        json!(n as i64)
    } else {
        json!((n * 1e6).round() / 1e6)
    }
}
pub fn range(p: &Value) -> (f64, f64, f64) {
    let low = p["min"].as_f64().unwrap_or(0.);
    let high = p["max"].as_f64().unwrap_or(100.).max(low);
    let step = p["step"].as_f64().filter(|s| *s > 0.).unwrap_or_else(|| {
        let count = p["tick"].as_f64().unwrap_or_default();
        if count > 1. && high > low {
            (high - low) / (count - 1.)
        } else {
            1.
        }
    });
    (low, high, step)
}
fn valid(p: &Value, v: &Value) -> bool {
    match p["type"].as_str().unwrap_or("") {
        "slider" => {
            let (l, h, _) = range(p);
            v.as_f64().is_some_and(|x| x >= l && x <= h)
        }
        "dropdown" => v
            .as_u64()
            .is_some_and(|n| p["items"].as_array().is_some_and(|a| n < a.len() as u64)),
        "folderDropdown" => p["items"].as_array().is_some_and(|a| a.contains(v)),
        "color" => v.as_str().is_some_and(|v| {
            v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|x| x.is_ascii_hexdigit())
        }),
        "textbox" => v
            .as_str()
            .is_some_and(|x| x.len() <= 4096 && !x.contains('\0')),
        "checkbox" => v.is_boolean(),
        _ => false,
    }
}
fn video(id: &str) -> Value {
    let cap = read_json::<Value>(&home().join(format!("media-{id}.json"))).unwrap_or_default();
    let mut fields = json!({
    "brightness":{"text":"Brightness (%)","type":"slider","min":0,"max":200,"step":1,"value":100},
    "saturation":{"text":"Saturation (%)","type":"slider","min":0,"max":200,"step":1,"value":100},
    "scaling":{"text":"Scaling","type":"dropdown","items":["Fit","Fill and crop","Stretch"],"value":0},
    "loop":{"text":"Loop playback","type":"checkbox","value":true}
    });
    if cap["audio"] == true {
        fields["volume"] = json!({"text":"Volume (%)","type":"slider","min":0,"max":100,"value":0})
    }
    if let (Some(low), Some(high)) = (cap["low"].as_f64(), cap["high"].as_f64()) {
        let a = (low.max(0.25) * 4.).ceil() / 4.;
        let b = (high.min(2.) * 4.).floor() / 4.;
        if a <= 1. && b >= 1. && a < b {
            fields["speed"] = json!({"text":"Playback speed (×)","type":"slider","min":a,"max":b,"step":0.25,"value":1})
        }
    }
    if cap.is_null() {
        fields["info"] =
            json!({"type":"label","value":"Play once to detect audio and rate support."});
    }
    fields
}
impl Sheet {
    pub fn load(item: &Item) -> Result<Self> {
        let mut fields = match item.backend() {
            "Video" => video(&item.id),
            "Web" => read_json::<Value>(&item.base.join("LivelyProperties.json"))
                .context("No readable wallpaper controls")?,
            _ => anyhow::bail!("This player exposes no customization interface"),
        };
        let props = fields
            .as_object_mut()
            .context("Expected a property object")?;
        ensure!(props.len() <= 512, "Too many controls");
        // Lively's built-in reset action is implemented by the panel footer.
        if props
            .get("reset")
            .is_some_and(|p| p["type"] == "button" && p["value"] == "Restore defaults")
        {
            props.shift_remove("reset");
        }
        for p in props.values_mut() {
            if p["type"] == "folderDropdown" {
                let mut choices = vec![];
                if let Some(folder) = p["folder"].as_str().and_then(|s| relative(s).ok()) {
                    let filter = p["filter"].as_str().unwrap_or("*.*");
                    for file in fs::read_dir(item.base.join(folder))
                        .into_iter()
                        .flatten()
                        .flatten()
                    {
                        if !file.file_type().is_ok_and(|t| t.is_file()) {
                            continue;
                        }
                        let name = file.file_name().to_string_lossy().into_owned();
                        if filter.split('|').any(|part| {
                            part == "*.*"
                                || name
                                    .to_lowercase()
                                    .ends_with(&part.trim_start_matches('*').to_lowercase())
                        }) {
                            choices.push(name)
                        }
                    }
                }
                choices.sort();
                p["items"] = json!(choices);
                if !valid(p, &p["value"]) {
                    p["value"] = p["items"][0].clone();
                }
            }
        }
        let index = Config::load()?
            .screen
            .trim_start_matches(r"\\.\DISPLAY")
            .parse::<u32>()
            .unwrap_or(1);
        let custom = item
            .base
            .parent()
            .unwrap()
            .join("custom")
            .join(index.to_string())
            .join("LivelyProperties.json");
        let saved = read_json::<Value>(&custom).unwrap_or_default();
        let local =
            read_json::<Value>(&home().join(format!("prefs-{}.json", item.id))).unwrap_or_default();
        let mut values = json!({});
        for (k, p) in props.iter() {
            if let Some(v) = [&local[k], &saved[k]["value"], &p["value"]]
                .into_iter()
                .find(|v| valid(p, v))
            {
                values[k] = v.clone();
            }
        }
        Ok(Self {
            id: item.id.clone(),
            fields,
            values,
        })
    }
    pub fn payload(&self) -> Value {
        let mut values = self.values.clone();
        for (k, v) in values.as_object_mut().unwrap() {
            let p = &self.fields[k];
            if p["type"] == "folderDropdown"
                && let (Some(folder), Some(file)) = (p["folder"].as_str(), v.as_str())
            {
                *v = json!(format!("{}/{}", folder.replace('\\', "/"), file));
            }
        }
        values
    }
    pub fn set(&mut self, key: &str, v: Value) -> Result<()> {
        let p = &self.fields[key];
        ensure!(valid(p, &v), "Invalid value for {key}");
        let previous = std::mem::replace(&mut self.values[key], v);
        if let Err(e) = self.commit(0) {
            self.values[key] = previous;
            return Err(e);
        }
        Ok(())
    }
    pub fn press(&self, key: &str) -> Result<()> {
        ensure!(self.fields[key]["type"] == "button", "Unknown action");
        let i = self
            .fields
            .as_object()
            .unwrap()
            .keys()
            .position(|k| k == key)
            .context("No button")?;
        ensure!(self.live(), "Play this wallpaper before using its buttons");
        self.signal(i + 1)
    }
    pub fn live(&self) -> bool {
        self.selected_on_host()
            && fs::read_to_string(home().join("status.txt"))
                .is_ok_and(|s| s.starts_with("Playing "))
    }
    fn selected_on_host(&self) -> bool {
        !host().is_null() && Config::load().is_ok_and(|c| c.selected == self.id)
    }
    fn signal(&self, action: usize) -> Result<()> {
        if self.selected_on_host() {
            ensure!(
                unsafe { PostMessageW(host(), ACTION, CHANGE, action as _) } != 0,
                "Cannot notify player"
            );
        }
        Ok(())
    }
    fn commit(&self, action: usize) -> Result<()> {
        save(
            &format!("prefs-{}.json", self.id),
            &serde_json::to_vec_pretty(&self.values)?,
        )?;
        self.signal(action)
    }
    pub fn reset(&mut self) -> Result<()> {
        for (k, p) in self.fields.as_object().unwrap() {
            if valid(p, &p["value"]) {
                self.values[k] = p["value"].clone()
            }
        }
        self.commit(0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_types() {
        assert_eq!(
            range(&json!({"min":1,"max":100,"tick":100})),
            (1., 100., 1.)
        );
        assert_eq!(number(0.1 + 0.2), json!(0.3));
    }
    #[test]
    fn reject_invalid() {
        assert!(!valid(&json!({"type":"color"}), &json!("yellow")));
        assert!(!valid(&json!({"type":"dropdown","items":["a"]}), &json!(1)));
    }
    #[test]
    fn paths() {
        let s = Sheet {
            fields: json!({"f":{"type":"folderDropdown","folder":"pics"}}),
            values: json!({"f":"test.png"}),
            ..Default::default()
        };
        assert_eq!(s.payload()["f"], "pics/test.png");
        assert_eq!(s.values["f"], "test.png");
    }
}
