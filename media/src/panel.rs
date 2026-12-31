use super::*;
use serde_json::{Value, json};
use smiley::properties::{Sheet, number, range};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
pub const TBM_GETPOS: u32 = WM_USER;
const ROWS: usize = 7;
const FIRST: usize = 200;
pub const BACK: usize = 41;
pub const RESET: usize = 42;
pub const PREV: usize = 43;
pub const NEXT: usize = 44;

fn limitation(k: &str, title: &str, audio: bool) -> Option<&'static str> {
    match (title, k) {
        ("Field Tracker", "showSys") => return Some("System telemetry is unavailable."),
        ("Field Tracker", "showAudio") | ("Neo Tokyo", "titolo" | "attesaSegnale") => {
            return Some("Now playing metadata is unavailable.");
        }
        ("Zorp Pop", "suono") => return Some("HTML wallpaper sound is muted."),
        _ => {}
    }
    (audio
        && matches!(
            k,
            "audioReact"
                | "audioAttivo"
                | "reattivita"
                | "beatFlash"
                | "lampo"
                | "scatto"
                | "beatScan"
                | "beat"
                | "react"
                | "reactivity"
        )
        || (title == "Field Lines" && matches!(k, "audio" | "sens")))
    .then_some("System audio input is unavailable.")
}
pub struct Panel {
    pub sheet: Sheet,
    name: String,
    pub heading: String,
    keys: Vec<String>,
    page: usize,
    pub general: bool,
    audio: bool,
}
fn caption(p: &Value, k: &str) -> String {
    let label = p["text"]
        .as_str()
        .filter(|x| !x.is_empty())
        .or_else(|| p["value"].as_str())
        .unwrap_or(k);
    label.replace('\n', " ")
}
fn choices(label: &str, items: Value, help: &str) -> Value {
    json!({"type":"dropdown","text":label,"items":items,"help":help})
}
fn general(screens: &[String]) -> Result<Sheet> {
    let c = Config::load()?;
    let mut fields = json!({});
    fields["screen"] = choices(
        "Monitor",
        json!(
            screens
                .iter()
                .map(|s| s.trim_start_matches(r"\\.\"))
                .collect::<Vec<_>>()
        ),
        "One display at a time. Repositions the current wallpaper.",
    );
    fields["policy"] = choices(
        "When the desktop is covered",
        json!([
            "Pause and keep in memory",
            "Keep playing",
            "Stop and release memory"
        ]),
        "Stop also releases the player on manual pause, lock and display off.",
    );
    fields["fullscreen"] = choices(
        "Fullscreen applications",
        json!(["Follow coverage policy", "Always pause", "Keep playing"]),
        "Applies to a borderless foreground window covering the display.",
    );
    fields["pointer"] = choices(
        "Desktop mouse",
        json!(["Movement and supported clicks", "Movement only", "Disabled"]),
        "Clicks are limited to HTML and capture-safe bundled native builds.",
    );
    fields["slow"] = json!({"type":"checkbox","text":"Limit pointer updates","help":"Forward movement at most every 33 ms instead of 8 ms."});
    fields["startup"] = json!({"type":"checkbox","text":"Launch at login","help":"Start the background host using your Startup folder."});
    fields["shortcut"] = json!({"type":"checkbox","text":"Desktop shortcut","help":"Open the library from a shortcut on your desktop."});
    let values = json!({"screen":screens.iter().position(|s|s==&c.screen).unwrap_or_default(),"policy":if c.always{1}else if c.stop{2}else{0},"fullscreen":c.fullscreen,"pointer":c.pointer,"slow":c.slow_input,"startup":shortcut_path(true).exists(),"shortcut":shortcut_path(false).exists()});
    let prefs = preferences();
    let mut values = values;
    fields["background"] = choices(
        "Library background",
        json!(BACKGROUNDS),
        "Applies to the manager only. Plain OLED disables decoration.",
    );
    values["background"] = json!(background(&prefs));
    fields["sound"] = json!({"type":"checkbox","text":"Sound FX","help":"Play Terminal Confirm after a new wallpaper starts."});
    values["sound"] = json!(prefs["sound"].as_bool().unwrap_or(false));
    Ok(Sheet {
        id: String::new(),
        fields,
        values,
    })
}
impl Panel {
    pub fn new(item: Option<&Item>, screens: &[String]) -> Result<Self> {
        let (sheet, name) = if let Some(i) = item {
            (Sheet::load(i)?, i.info.title.clone())
        } else {
            (general(screens)?, "Settings".to_string())
        };
        let keys = sheet
            .fields
            .as_object()
            .context("No property schema")?
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        ensure!(!keys.is_empty(), "This wallpaper has no editable settings");
        Ok(Self {
            sheet,
            heading: name.clone(),
            name,
            keys,
            page: 0,
            general: item.is_none(),
            audio: item
                .and_then(|i| i.info.arguments.as_deref())
                .is_some_and(|a| a.split_whitespace().any(|s| s == "--audio")),
        })
    }
    pub fn appearance(&self) -> bool {
        self.general && self.page == 1
    }
    fn pages(&self) -> usize {
        self.keys.len().div_ceil(ROWS)
    }
    fn current(&self) -> impl Iterator<Item = (usize, &String)> {
        self.keys
            .iter()
            .skip(self.page * ROWS)
            .take(ROWS)
            .enumerate()
    }
    fn caption_for(&self, k: &str) -> String {
        if limitation(k, &self.name, self.audio).is_some() {
            return "Unavailable".into();
        }
        let v = &self.sheet.values[k];
        let p = &self.sheet.fields[k];
        match p["type"].as_str() {
            Some("checkbox") => {
                if v == true {
                    "●   On".into()
                } else {
                    "○   Off".into()
                }
            }
            Some("button") => p["value"].as_str().unwrap_or("Run").into(),
            Some("color" | "textbox") => v.as_str().unwrap_or_default().to_owned(),
            _ => caption(p, k),
        }
    }
    pub fn clear(h: HWND) {
        unsafe {
            for id in FIRST..FIRST + ROWS {
                let c = child(h, id);
                if !c.is_null() {
                    DestroyWindow(c);
                }
            }
            for id in BACK..=NEXT {
                show(h, id, false);
            }
        }
    }
    pub fn mount(&self, h: HWND, font: HFONT, dpi: i32) {
        unsafe {
            Self::clear(h);
            show(h, BACK, true);
            show(h, RESET, !self.general);
            for id in [PREV, NEXT] {
                show(h, id, self.pages() > 1);
            }
            EnableWindow(child(h, PREV), (self.page > 0) as _);
            EnableWindow(child(h, NEXT), (self.page + 1 < self.pages()) as _);
            for (i, key) in self.current() {
                let p = &self.sheet.fields[key];
                let v = &self.sheet.values[key];
                let ty = p["type"].as_str().unwrap_or_default();
                let id = FIRST + i;
                let (class, style) = match ty {
                    "slider" => (w!("msctls_trackbar32"), TBS_NOTICKS),
                    "dropdown" | "folderDropdown" => {
                        (w!("COMBOBOX"), CBS_DROPDOWNLIST as u32 | WS_VSCROLL)
                    }
                    "textbox" => (w!("EDIT"), WS_BORDER | ES_AUTOHSCROLL as u32),
                    "button" | "checkbox" | "color" => (w!("BUTTON"), BS_OWNERDRAW as u32),
                    _ => continue,
                };
                let window = CreateWindowExW(
                    0,
                    class,
                    wide(&self.caption_for(key)).as_ptr(),
                    WS_CHILD | WS_TABSTOP | style,
                    0,
                    0,
                    1,
                    1,
                    h,
                    id as _,
                    GetModuleHandleW(null()),
                    null(),
                );
                skin(window);
                SendMessageW(window, WM_SETFONT, font as _, 1);
                if ty == "slider" {
                    let (a, b, step) = range(p);
                    let end = ((b - a) / step).round().min(1_000_000.) as isize;
                    SendMessageW(window, TBM_SETRANGEMAX, 1, end);
                    SendMessageW(
                        window,
                        TBM_SETPOS,
                        1,
                        ((v.as_f64().unwrap_or(a) - a) / step).round() as _,
                    );
                    SendMessageW(window, TBM_SETPAGESIZE, 0, (end / 10).max(1));
                } else if ty == "dropdown" || ty == "folderDropdown" {
                    SendMessageW(window, CB_SETITEMHEIGHT, usize::MAX, scale(24, dpi) as _);
                    let mut selected = v.as_u64().unwrap_or_default() as usize;
                    for (j, x) in p["items"].as_array().into_iter().flatten().enumerate() {
                        if x == v {
                            selected = j;
                        }
                        SendMessageW(
                            window,
                            CB_ADDSTRING,
                            0,
                            wide(x.as_str().unwrap_or_default()).as_ptr() as _,
                        );
                    }
                    SendMessageW(window, CB_SETCURSEL, selected, 0);
                } else if ty == "textbox" {
                    SendMessageW(window, EM_SETLIMITTEXT, 1024, 0);
                }
                if (v.is_null() && ty != "button")
                    || (ty == "button" && !self.sheet.live())
                    || limitation(key, &self.name, self.audio).is_some()
                {
                    EnableWindow(window, 0);
                }
                ShowWindow(window, SW_SHOWNA);
            }
            self.layout(h, dpi);
            refresh(h);
        }
    }
    pub fn layout(&self, h: HWND, dpi: i32) {
        unsafe {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let s = |n| scale(n, dpi);
            let w = r.right * 96 / dpi;
            let height = r.bottom * 96 / dpi;
            let row = (height - 198) / ROWS as i32;
            for (i, key) in self.current() {
                let c = child(h, FIRST + i);
                if c.is_null() {
                    continue;
                }
                let ty = self.sheet.fields[key]["type"].as_str().unwrap_or_default();
                let x = w * 55 / 100;
                let width = w - x - 48;
                let y = 107 + row * i as i32 + row / 2;
                let ch = if ty == "slider" { 28 } else { 32 };
                let top = y - ch / 2 + if ty.contains("ropdown") { 2 } else { 0 };
                let ww = if ty == "slider" {
                    width - 67
                } else if ty == "checkbox" {
                    122
                } else {
                    width
                };
                MoveWindow(
                    c,
                    s(if ty == "checkbox" { w - 48 - ww } else { x }),
                    s(top),
                    s(ww),
                    s(if ty.contains("ropdown") { 260 } else { ch }),
                    1,
                );
            }
            for (id, x, ww) in [
                (BACK, 26, 144),
                (RESET, 182, 178),
                (PREV, w - 284, 114),
                (NEXT, w - 154, 126),
            ] {
                MoveWindow(child(h, id), s(x), s(height - 60), s(ww), s(36), 1);
            }
        }
    }
    pub fn paint(&self, dc: HDC, r: RECT, dpi: i32, f: [HFONT; 4]) {
        let s = |n| scale(n, dpi);
        let w = r.right * 96 / dpi;
        let height = r.bottom * 96 / dpi;
        let row = (height - 198) / ROWS as i32;
        let eyebrow = if self.appearance() {
            "SETTINGS   /   LIBRARY & SOUND"
        } else if self.general {
            "SYSTEM   /   PLAYBACK & INPUT"
        } else if self.sheet.live() {
            "CUSTOMIZE   /   LIVE CHANGES"
        } else {
            "CUSTOMIZE   /   SAVED FOR NEXT PLAY"
        };
        text(
            dc,
            f[3],
            rect_xy(s(28), s(14), s(w - 220), s(22)),
            eyebrow,
            LAVENDER,
            false,
        );
        text(
            dc,
            f[2],
            rect_xy(s(26), s(39), s(w - 230), s(42)),
            &self.heading,
            WHITE,
            false,
        );
        text(
            dc,
            f[3],
            rect_xy(s(w - 164), s(37), s(140), s(26)),
            &format!("{:02}  /  {:02}", self.page + 1, self.pages()),
            MAGENTA,
            true,
        );
        for (i, key) in self.current() {
            let p = &self.sheet.fields[key];
            let v = &self.sheet.values[key];
            let label = caption(p, key);
            let y = 107 + row * i as i32;
            let width = w * 55 / 100 - 66;
            let ty = p["type"].as_str().unwrap_or_default();
            let help = if let Some(reason) = limitation(key, &self.name, self.audio) {
                reason
            } else if ty == "button" && !self.sheet.live() {
                "Start or resume playback to use this action."
            } else {
                p["help"].as_str().unwrap_or("")
            };
            let top = s(y) + s(row) / 2;
            fill(
                dc,
                rect_xy(s(26), s(y), s(w - 52), s(row - 3)),
                if ty == "label" { SELECTED } else { TILE },
            );
            text(
                dc,
                f[1],
                rect_xy(
                    s(44),
                    top - s(if help.is_empty() { 13 } else { 23 }),
                    s(width),
                    s(24),
                ),
                &label,
                if ty == "label" { LAVENDER } else { WHITE },
                false,
            );
            if !help.is_empty() {
                text(
                    dc,
                    f[0],
                    rect_xy(s(44), top, s(width), s(23)),
                    help,
                    DIM,
                    false,
                );
            }
            if ty == "slider" && limitation(key, &self.name, self.audio).is_none() {
                text(
                    dc,
                    f[1],
                    rect_xy(s(w - 106), top - s(15), s(70), s(30)),
                    &v.to_string(),
                    LAVENDER,
                    true,
                );
            }
            if ty == "color"
                && let Some(hex) = v.as_str()
                && let Ok(col) = u32::from_str_radix(hex.trim_start_matches('#'), 16)
            {
                fill(
                    dc,
                    rect_xy(s(w * 55 / 100 - 33), top - s(10), s(20), s(20)),
                    col.swap_bytes() >> 8,
                );
            }
        }
    }
    fn refresh_merged_controls(&self, h: HWND, active: usize, before: &Value) {
        // A different process may have saved another control since this panel
        // opened. Reflect the merged snapshot without rebuilding the trackbar
        // that the user is currently dragging.
        for (i, key) in self.current() {
            let id = FIRST + i;
            let v = &self.sheet.values[key];
            if id == active || before[key] == *v {
                continue;
            }
            let window = child(h, id);
            if window.is_null() {
                continue;
            }
            let p = &self.sheet.fields[key];
            unsafe {
                if v.is_null() {
                    EnableWindow(window, 0);
                    continue;
                }
                match p["type"].as_str() {
                    Some("slider") => {
                        let (a, _, step) = range(p);
                        SendMessageW(
                            window,
                            TBM_SETPOS,
                            1,
                            ((v.as_f64().unwrap_or(a) - a) / step).round() as _,
                        );
                    }
                    Some("dropdown") => {
                        sendto(h, id, CB_SETCURSEL, v.as_u64().unwrap_or_default() as _, 0);
                    }
                    Some("folderDropdown") => {
                        if let Some(pos) = p["items"]
                            .as_array()
                            .and_then(|a| a.iter().position(|x| x == v))
                        {
                            sendto(h, id, CB_SETCURSEL, pos, 0);
                        }
                    }
                    Some("textbox" | "checkbox" | "color") => title(h, id, &self.caption_for(key)),
                    _ => {}
                }
                EnableWindow(
                    window,
                    limitation(key, &self.name, self.audio).is_none() as _,
                );
            }
            refresh(window);
        }
    }
    pub fn change(&mut self, h: HWND, id: usize, screens: &[String]) -> Result<()> {
        unsafe {
            let key = self
                .keys
                .get(self.page * ROWS + id - FIRST)
                .context("No field")?
                .clone();
            let k = key.as_str();
            let p = &self.sheet.fields[k];
            let val = &self.sheet.values[k];
            let ty = p["type"].as_str().unwrap_or_default().to_string();
            let value = match ty.as_str() {
                "checkbox" => json!(val != true),
                "slider" => {
                    let (a, b, step) = range(p);
                    number((a + step * sendto(h, id, TBM_GETPOS, 0, 0) as f64).clamp(a, b))
                }
                "textbox" => {
                    let mut text = [0; 1025];
                    let n = GetWindowTextW(child(h, id), text.as_mut_ptr(), 1025);
                    json!(String::from_utf16_lossy(&text[..n as usize]))
                }
                "dropdown" | "folderDropdown" => {
                    let i = sendto(h, id, CB_GETCURSEL, 0, 0);
                    if i < 0 {
                        return Ok(());
                    }
                    if ty == "dropdown" {
                        json!(i)
                    } else {
                        p["items"][i as usize].clone()
                    }
                }
                "button" => return self.sheet.press(k),
                "color" => {
                    let mut palette = [0u32; 16];
                    let rgb = u32::from_str_radix(
                        val.as_str().unwrap_or("#000000").trim_start_matches('#'),
                        16,
                    )?;
                    let mut dialog = CHOOSECOLORW {
                        lStructSize: size_of::<CHOOSECOLORW>() as _,
                        hwndOwner: h,
                        rgbResult: rgb.swap_bytes() >> 8,
                        lpCustColors: palette.as_mut_ptr(),
                        Flags: CC_RGBINIT | CC_FULLOPEN,
                        ..Default::default()
                    };
                    if ChooseColorW(&mut dialog) == 0 {
                        return Ok(());
                    }
                    json!(format!("#{:06X}", dialog.rgbResult.swap_bytes() >> 8))
                }
                _ => return Ok(()),
            };
            if &value == val {
                return Ok(());
            }
            if self.general {
                if matches!(k, "sound" | "background") {
                    set_preference(k, value.clone())?;
                    self.sheet.values[k] = value;
                    if k == "sound" {
                        title(h, id, &self.caption_for(k));
                        refresh(child(h, id));
                    }
                    refresh(h);
                    return Ok(());
                }
                if matches!(k, "startup" | "shortcut") {
                    if toggle_shortcut(h, k == "startup")? {
                        self.sheet.values[k] = value;
                        title(h, id, &self.caption_for(k));
                        refresh(child(h, id));
                    }
                    return Ok(());
                }
                let _edit = LibraryEdit::begin()?;
                let mut c = Config::load()?;
                let idx = value.as_u64().unwrap_or_default() as usize;
                match k {
                    "screen" => {
                        c.screen = screens.get(idx).context("Display disconnected")?.clone()
                    }
                    "policy" => {
                        c.stop = idx == 2;
                        c.always = idx == 1;
                    }
                    "fullscreen" => c.fullscreen = idx as u8,
                    "pointer" => c.pointer = idx as u8,
                    "slow" => c.slow_input = value == true,
                    _ => return Ok(()),
                }
                c.save()?;
                if !host().is_null() {
                    refresh_existing_host()?;
                }
                self.sheet.values[k] = value;
            } else {
                let before = self.sheet.values.clone();
                let result = self.sheet.set(k, value);
                self.refresh_merged_controls(h, id, &before);
                result?;
            }
            if matches!(ty.as_str(), "checkbox" | "color") {
                title(h, id, &self.caption_for(k));
                refresh(child(h, id));
            }
            refresh(h);
            Ok(())
        }
    }
    pub fn navigate(&mut self, id: usize) -> Result<()> {
        match id {
            PREV => self.page = self.page.saturating_sub(1),
            NEXT => self.page = (self.page + 1).min(self.pages() - 1),
            RESET if !self.general => self.sheet.reset()?,
            _ => {}
        }
        Ok(())
    }
}
