use super::*;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const FOLD: usize = 50;
pub const RECENT: usize = 51;
pub const NATIVE: usize = 52;
pub const VIDEO: usize = 53;
pub const WEB: usize = 54;
pub const IMAGE: usize = 55;
pub const GRID: usize = 56;
pub const COMPACT: usize = 57;
pub const SORT_NAME: usize = 58;
pub const SORT_TIME: usize = 59;
pub const SORT_TYPE: usize = 60;
pub const SOUND: usize = 61;
pub const DETAIL: usize = 62;
pub const CODE_TIMER: usize = 67;
const TYPES: [&str; 4] = ["Native", "Video", "Web", "Image"];
const PREFS: &str = "library-ui.json";
const PANEL: u32 = 0x050805;
const MUTE: u32 = 0x859b89;
const RAIL: u32 = 0x1f3821;
pub const BACKGROUNDS: [&str; 6] = [
    "Plain OLED",
    "Terminal Grid",
    "Starfield",
    "Synthwave",
    "CRT",
    "Self-Writing",
];
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: HMODULE, flags: u32) -> i32;
}
// PlaySound's asynchronous memory source must outlive every playback.
const WAV: &[u8] = include_bytes!("../../assets/TerminalConfirm.wav");
fn chime(enable: bool) {
    let ok = unsafe {
        if enable {
            PlaySoundW(WAV.as_ptr().cast(), null_mut(), 1 | 2 | 4)
        } else {
            PlaySoundW(null(), null_mut(), 0)
        }
    };
    if std::env::var_os("SMILEY_HOME").is_some() && std::env::var_os("SMILEY_SOUND_TEST").is_some()
    {
        use std::io::Write;
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(home().join("chime.log"))
        {
            let _ = writeln!(f, "{enable} {ok}");
        }
    }
}
pub fn preferences() -> Value {
    read_json::<Value>(&home().join(PREFS))
        .ok()
        .filter(Value::is_object)
        .unwrap_or(json!({}))
}
pub fn set_preference(key: &str, v: Value) -> Result<()> {
    let path = home().join(PREFS);
    let mut state = if path.try_exists()? {
        read_json::<Value>(&path)?
    } else {
        json!({})
    };
    ensure!(state.is_object(), "Invalid library appearance settings");
    state[key] = v;
    save(PREFS, &serde_json::to_vec(&state)?)
}
pub fn background(v: &Value) -> usize {
    v["background"]
        .as_u64()
        .filter(|n| *n < 6)
        .unwrap_or_default() as usize
}
#[derive(Default)]
pub struct View {
    pub kind: usize,
    pub recent: bool,
    pub sort: usize,
    pub compact: bool,
    pub rank: HashMap<String, usize>,
    pub trusted: Vec<String>,
    pub mode: usize,
    sound: bool,
    fold: bool,
    detail: bool,
    phase: usize,
    pending: Option<(isize, String)>,
    counts: [usize; 7],
}
impl View {
    pub fn load(fresh: bool) -> Self {
        let mut v = Self::default();
        if fresh && !home().join(PREFS).exists() {
            let _ = set_preference("sound", json!(true));
        }
        v.read_preferences();
        v.history();
        v
    }
    pub fn read_preferences(&mut self) {
        let v = preferences();
        self.mode = background(&v);
        let on = v["sound"].as_bool().unwrap_or(false);
        if self.sound && !on {
            chime(false);
        }
        self.sound = on;
    }
    fn history(&mut self) {
        let ids: Vec<String> = read_json(&home().join("recent.json")).unwrap_or_default();
        self.rank.clear();
        for (i, id) in ids.into_iter().enumerate() {
            self.rank.entry(id).or_insert(i);
        }
    }
    pub fn arm(&mut self, old: &str, new: &str, token: isize) {
        if new != old {
            self.pending = (token != 0).then(|| (token, new.into()));
        } else if let Some((t, id)) = &mut self.pending
            && id == new
            && token != 0
        {
            *t = token;
        }
    }
    fn accept(&mut self, token: isize, id: &str) -> bool {
        if token == 0
            || !self
                .pending
                .as_ref()
                .is_some_and(|(t, s)| *t == token && s == id)
        {
            return false;
        }
        self.pending = None;
        self.sound
    }
    pub fn rows(
        &mut self,
        entries: &[Item],
        tags: &[smiley::catalog::Tag],
        query: &str,
        only: bool,
    ) -> Vec<usize> {
        let mut rows = vec![];
        self.counts = [0; 7];
        let mut seen = std::collections::HashSet::new();
        for (i, item) in entries.iter().enumerate() {
            if !seen.insert(&item.id) {
                continue;
            }
            let t = &tags[i];
            let name = if item.damage().is_some() {
                &item.info.title
            } else {
                t.title(item)
            };
            let recent = self.rank.contains_key(&item.id);
            let kind = TYPES
                .iter()
                .position(|k| *k == item.backend())
                .map(|j| j + NATIVE)
                .unwrap_or_default();
            if !t.matches(name, query, false) {
                continue;
            }
            if self.kind == 0 || self.kind == kind {
                self.counts[0] += 1;
                self.counts[1] += usize::from(t.favorite);
                self.counts[2] += usize::from(recent);
            }
            if (only && !t.favorite) || (self.recent && !recent) {
                continue;
            }
            if kind != 0 {
                self.counts[3 + kind - NATIVE] += 1;
            }
            if self.kind == 0 || self.kind == kind {
                rows.push(i);
            }
        }
        rows.sort_by_cached_key(|&i| {
            let item = &entries[i];
            (
                if self.sort == SORT_TIME {
                    self.rank.get(&item.id).copied().unwrap_or(usize::MAX)
                } else {
                    0
                },
                if self.sort == SORT_TYPE {
                    item.backend()
                } else {
                    ""
                },
                if item.damage().is_some() {
                    item.info.title.to_lowercase()
                } else {
                    tags[i].title(item).to_lowercase()
                },
                &item.id,
            )
        });
        rows
    }
}
struct Plan {
    w: i32,
    h: i32,
    left: i32,
    right: i32,
    inner: i32,
    base: i32,
    rail: bool,
    small: bool,
    compact_inspector: bool,
}
impl Plan {
    fn new(w: i32, h: i32, v: &View) -> Self {
        let rail = v.fold || w < 1030;
        let left = if rail { 74 } else { 218 };
        let right = if v.detail { w - 52 } else { w - 304 };
        Self {
            w,
            h,
            left,
            right,
            inner: right + 22,
            base: h - if h < 843 { 300 } else { 407 },
            rail,
            small: h < 720,
            compact_inspector: h < 843,
        }
    }
}
impl Library {
    pub fn confirm_play(&mut self, h: HWND, token: isize) {
        self.view.history();
        if let Ok(cfg) = Config::load()
            && !host().is_null()
            && self.view.rank.get(&cfg.selected) == Some(&0)
            && self.view.accept(token, &cfg.selected)
        {
            chime(true);
        }
        if !self.report && (self.view.sort == SORT_TIME || self.view.recent) {
            self.filter(h);
        }
        self.read_status(h);
    }
    pub fn view_command(&mut self, h: HWND, id: usize) -> Result<()> {
        match id {
            FOLD => self.view.fold = !self.view.fold,
            DETAIL => self.view.detail = !self.view.detail,
            RECENT => {
                self.view.recent = !self.view.recent;
                if self.view.recent {
                    self.view.sort = SORT_TIME;
                }
            }
            NATIVE..=IMAGE => self.view.kind = if self.view.kind == id { 0 } else { id },
            GRID | COMPACT => self.view.compact = id == COMPACT,
            SORT_NAME..=SORT_TYPE => self.view.sort = id,
            SOUND => {
                set_preference("sound", json!(!self.view.sound))?;
                self.view.read_preferences();
            }
            _ => return Ok(()),
        }
        if matches!(id,RECENT..=IMAGE|SORT_NAME..=SORT_TYPE) {
            self.filter(h);
        }
        self.grid.rows = None;
        self.layout(h);
        self.visibility(h);
        Ok(())
    }
    pub fn visibility(&self, h: HWND) {
        for id in [DISPLAY, POLICY, 23, 24, 25, 31, STAR, RENAME, REMOVE] {
            show(h, id, !self.report && !self.view.detail);
        }
        for id in FOLD..=DETAIL {
            refresh(child(h, id));
        }
        title(
            h,
            SOUND,
            if self.view.sound {
                "Sound FX on"
            } else {
                "Sound FX off"
            },
        );
        title(
            h,
            DETAIL,
            if self.view.detail {
                "Expand inspector"
            } else {
                "Collapse inspector"
            },
        );
        title(
            h,
            FOLD,
            if self.view.fold {
                "Expand Explorer"
            } else {
                "Collapse Explorer"
            },
        );
    }
    pub fn place(&self, h: HWND, w: i32, height: i32) {
        let plan = Plan::new(w, height, &self.view);
        let Plan {
            left: l,
            right: r,
            inner: x,
            base: b,
            rail,
            small,
            compact_inspector,
            ..
        } = plan;
        let s = |n| scale(n, self.dpi);
        let put = |id, a, b, c, d| unsafe {
            MoveWindow(child(h, id), s(a), s(b), s(c), s(d), 1);
        };
        unsafe {
            EnableWindow(child(h, FOLD), (w >= 1030) as _);
        }
        let gap = if small { 34 } else { 38 }; // match the Explorer labels
        let sw = if rail { 38 } else { 166 };
        let y = height - 41;
        for (id, a, t, c, d) in [
            (20, w - 359, 26, 86, 32),
            (22, w - 265, 26, 96, 32),
            (21, w - 161, 26, 148, 32),
            (FOLD, if rail { 20 } else { 166 }, 105, 30, 25),
            (
                SEARCH,
                l + if r - l > 610 { 105 } else { 52 },
                103,
                r - l - if r - l > 610 { 405 } else { 352 },
                28,
            ),
            (CLEAR, r - 294, 102, 47, 30),
            (SORT_NAME, r - 237, 102, 62, 30),
            (SORT_TIME, r - 171, 102, 109, 30),
            (SORT_TYPE, r - 58, 102, 58, 30),
            (LIST, l, 164, r - l - 13, height - 272),
            (45, r - 10, 164, 10, height - 272),
            (DETAIL, w - 53, 104, 30, 25),
            (DISPLAY, x, b, 260, 180),
            (
                POLICY,
                x,
                b + if compact_inspector { 48 } else { 54 },
                260,
                185,
            ),
            (
                23,
                x,
                b + if compact_inspector { 86 } else { 94 },
                260,
                if compact_inspector { 32 } else { 36 },
            ),
            (
                31,
                x,
                b + if compact_inspector { 124 } else { 138 },
                127,
                if compact_inspector { 28 } else { 30 },
            ),
            (
                STAR,
                x + 133,
                b + if compact_inspector { 124 } else { 138 },
                127,
                if compact_inspector { 28 } else { 30 },
            ),
            (
                RENAME,
                x,
                b + if compact_inspector { 157 } else { 174 },
                127,
                if compact_inspector { 28 } else { 30 },
            ),
            (
                REMOVE,
                x + 133,
                b + if compact_inspector { 157 } else { 174 },
                127,
                if compact_inspector { 28 } else { 30 },
            ),
            (
                24,
                x + if compact_inspector { 0 } else { 7 },
                b + if compact_inspector { 211 } else { 300 },
                if compact_inspector { 127 } else { 120 },
                29,
            ),
            (
                25,
                x + 133,
                b + if compact_inspector { 211 } else { 300 },
                if compact_inspector { 127 } else { 120 },
                29,
            ),
            (26, 13, y, 94, 31),
            (UPDATE, 114, y, 166, 31),
            (SOUND, w - 351, y, 127, 31),
            (28, w - 216, y, 88, 31),
            (27, w - 120, y, 108, 31),
        ] {
            put(id, a, t, c, d)
        }
        for (j, id) in [ALL, STARS, RECENT, NATIVE, VIDEO, WEB, IMAGE]
            .into_iter()
            .enumerate()
        {
            put(
                id,
                if rail { 16 } else { 26 },
                if rail { 144 } else { 168 }
                    + j as i32 * gap
                    + if j >= 3 {
                        if rail { 16 } else { 40 }
                    } else {
                        0
                    },
                sw,
                32,
            );
        }
        for (j, id) in [GRID, COMPACT].into_iter().enumerate() {
            put(
                id,
                if rail { 16 } else { 26 + j as i32 * 85 },
                if rail {
                    418 + j as i32 * 37
                } else {
                    248 + 7 * gap
                },
                if rail { 38 } else { 81 },
                31,
            );
        }
        unsafe {
            EnableWindow(child(h, FOLD), (w >= 1030) as _);
        }
        self.visibility(h);
    }
    pub fn animation(&self, h: HWND) {
        unsafe {
            KillTimer(h, CODE_TIMER);
            if self.view.mode == 5
                && !self.report
                && !self.fx.reduced
                && IsWindowVisible(h) != 0
                && IsIconic(h) == 0
            {
                SetTimer(h, CODE_TIMER, 180, None);
            }
        }
    }
    pub fn type_tick(&mut self, h: HWND) {
        unsafe {
            if self.view.mode != 5
                || self.report
                || self.fx.reduced
                || IsIconic(h) != 0
                || IsWindowVisible(h) == 0
            {
                KillTimer(h, CODE_TIMER);
                return;
            }
            self.view.phase = (self.view.phase + 1) % 216;
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            r.left = scale(292, self.dpi);
            r.right -= scale(366, self.dpi);
            r.bottom = scale(81, self.dpi);
            InvalidateRect(h, &r, 0);
        }
    }
}

pub fn install_tips(h: HWND) {
    unsafe {
        let tip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_ALWAYSTIP,
            0,
            0,
            0,
            0,
            h,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if tip.is_null() {
            return;
        }
        for (id, label) in [
            (ALL, w!("All wallpapers")),
            (STARS, w!("Favorites")),
            (RECENT, w!("Recently used")),
            (NATIVE, w!("Native applications")),
            (VIDEO, w!("Video")),
            (WEB, w!("Web")),
            (IMAGE, w!("Image")),
            (GRID, w!("Grid view")),
            (COMPACT, w!("Compact view")),
            (DETAIL, w!("Toggle inspector")),
            (FOLD, w!("Toggle Explorer")),
            (SOUND, w!("Toggle wallpaper switch sound")),
            (SORT_NAME, w!("Sort by name")),
            (SORT_TIME, w!("Sort by last playback")),
            (SORT_TYPE, w!("Sort by type")),
        ] {
            let tool = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                hwnd: h,
                uId: child(h, id) as usize,
                uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                lpszText: label.cast_mut(),
                ..Default::default()
            };
            SendMessageW(tip, TTM_ADDTOOLW, 0, &tool as *const _ as _);
        }
    }
}

// Use the same centered outline on cards and in both sidebar widths.
// Equal stems and a continuous diagonal avoid the broken bitmap staircase.
fn native_letter(dc: HDC, r: RECT, color: u32) {
    let size = (r.right - r.left).min(r.bottom - r.top);
    let height = (size * 8 + 5) / 10;
    let width = (height * 4 + 2) / 5;
    let stroke = ((height + 3) / 6).max(1);
    let inset = (stroke * 3 + 1) / 2;
    let x = r.left + (r.right - r.left - width) / 2;
    let y = r.top + (r.bottom - r.top - height) / 2;
    let points = [
        (0, 0),
        (stroke, 0),
        (width - stroke, height - inset),
        (width - stroke, 0),
        (width, 0),
        (width, height),
        (width - stroke, height),
        (stroke, inset),
        (stroke, height),
        (0, height),
    ]
    .map(|(a, b)| POINT { x: x + a, y: y + b });
    unsafe {
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let prior = SetDCBrushColor(dc, color);
        Polygon(dc, points.as_ptr(), points.len() as _);
        SetDCBrushColor(dc, prior);
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}
pub fn glyph(dc: HDC, id: usize, r: RECT, color: u32) {
    let patterns: [u16; 11] = match id {
        NATIVE => return native_letter(dc, r, color),
        VIDEO => [0, 216, 292, 216, 0, 505, 263, 261, 263, 505, 0],
        WEB => [56, 84, 146, 146, 254, 130, 130, 130, 68, 56, 0],
        IMAGE => [0, 1023, 513, 649, 837, 547, 617, 693, 771, 1023, 0],
        RECENT => [56, 68, 146, 273, 273, 281, 257, 130, 68, 56, 0],
        COMPACT => [0, 0, 895, 0, 0, 895, 0, 0, 895, 0, 0],
        _ => [0, 0, 462, 462, 462, 0, 462, 462, 462, 0, 0],
    };
    let size = (r.right - r.left).min(r.bottom - r.top);
    let x = r.left + (r.right - r.left - size) / 2;
    let y = r.top + (r.bottom - r.top - size) / 2;
    unsafe {
        let old = SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, color);
        for (row, bits) in patterns.iter().enumerate() {
            for k in 0..10 {
                if bits & (512 >> k) != 0 {
                    let a = k * size / 10;
                    let b = row as i32 * size / 11;
                    PatBlt(
                        dc,
                        x + a,
                        y + b,
                        (k + 1) * size / 10 - a,
                        ((row as i32 + 1) * size / 11 - b).max(1),
                        PATCOPY,
                    );
                }
            }
        }
        SelectObject(dc, old);
    }
}
pub fn star(dc: HDC, r: RECT, filled: bool, dpi: i32) {
    let color = if filled { GOLD } else { DIM };
    let radius = ((r.right - r.left).min(r.bottom - r.top) as f32) * 0.345;
    let mut pts = [POINT::default(); 10];
    for (j, p) in pts.iter_mut().enumerate() {
        let a = j as f32 * std::f32::consts::PI / 5.;
        let len = if j % 2 == 0 { radius } else { radius * 0.47 };
        p.x = (r.left + r.right) / 2 + (len * a.sin()).round() as i32;
        p.y = (r.top + r.bottom) / 2 - (len * a.cos()).round() as i32;
    }
    unsafe {
        let pen = CreatePen(PS_SOLID, scale(1, dpi), color);
        let old = SelectObject(dc, pen);
        let brush = SelectObject(
            dc,
            GetStockObject(if filled { DC_BRUSH } else { HOLLOW_BRUSH }),
        );
        SetDCBrushColor(dc, color);
        Polygon(dc, pts.as_ptr(), 10);
        SelectObject(dc, brush);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
impl Library {
    pub fn explorer_button(&self, d: &DRAWITEMSTRUCT) -> bool {
        let id = d.CtlID as usize;
        if !matches!(id, ALL | STARS | FOLD..=DETAIL) {
            return false;
        }
        let dc = d.hDC;
        let r = d.rcItem;
        let s = |n| scale(n, self.dpi);
        let v = &self.view;
        let selected = match id {
            ALL => !self.grid.only && !v.recent && v.kind == 0,
            STARS => self.grid.only,
            RECENT => v.recent,
            NATIVE..=IMAGE => v.kind == id,
            GRID => !v.compact,
            COMPACT => v.compact,
            SORT_NAME => v.sort == 0 || v.sort == id,
            SORT_TIME | SORT_TYPE => v.sort == id,
            _ => false,
        };
        let hot = hot(d.hwndItem);
        let focus = d.itemState & ODS_FOCUS != 0;
        let ink = if d.itemState & ODS_DISABLED != 0 {
            MUTE
        } else if selected || hot {
            LAVENDER
        } else {
            WHITE
        };
        fill(
            dc,
            r,
            if d.itemState & ODS_SELECTED != 0 {
                LINE
            } else if selected {
                0x0b2508
            } else if hot {
                SELECTED
            } else {
                PANEL
            },
        );
        if selected || hot || focus || id >= GRID || id == FOLD {
            frame(
                dc,
                r,
                if focus {
                    WHITE
                } else if hot || selected {
                    0x358636
                } else {
                    LINE
                },
                s(1),
            );
        }
        if matches!(id, ALL | STARS | RECENT..=IMAGE) {
            let slot = match id {
                ALL => 0,
                STARS => 1,
                _ => id - RECENT + 2,
            };
            if selected {
                fill(dc, rect_xy(0, 0, s(3), r.bottom), LAVENDER);
            }
            let center = if r.right < s(60) { r.right / 2 } else { s(19) };
            if id == STARS {
                star(
                    dc,
                    rect_xy(center - s(11), r.bottom / 2 - s(11), s(22), s(22)),
                    true,
                    self.dpi,
                );
            } else {
                glyph(
                    dc,
                    id,
                    rect_xy(center - s(7), r.bottom / 2 - s(7), s(14), s(14)),
                    if selected { ink } else { DIM },
                );
            }
            if r.right > s(60) {
                text(
                    dc,
                    self.fonts[0],
                    rect_xy(s(34), 0, r.right - s(70), r.bottom),
                    &value(unsafe { GetParent(d.hwndItem) }, id),
                    ink,
                    false,
                );
                text(
                    dc,
                    self.fonts[3],
                    rect_xy(r.right - s(36), 0, s(34), r.bottom),
                    &v.counts[slot].to_string(),
                    DIM,
                    true,
                );
            }
        } else if id == SOUND {
            text(
                dc,
                self.fonts[0],
                rect_xy(s(5), 0, s(63), r.bottom),
                "Sound FX",
                ink,
                true,
            );
            let on = v.sound;
            let track = rect_xy(s(70), s(4), s(51), r.bottom - s(8));
            fill(dc, track, BG);
            frame(dc, track, if on { LAVENDER } else { LINE }, s(1));
            let knob = rect_xy(s(if on { 100 } else { 73 }), s(7), s(18), r.bottom - s(14));
            fill(dc, knob, if on { LAVENDER } else { MUTE });
            frame(dc, knob, WHITE, 1);
            fill(
                dc,
                rect_xy(knob.left, knob.bottom - s(3), s(18), s(3)),
                if on { 0x259622 } else { LINE },
            );
            text(
                dc,
                self.fonts[3],
                rect_xy(s(if on { 71 } else { 92 }), 0, s(28), r.bottom),
                if on { "ON" } else { "OFF" },
                if on { LAVENDER } else { DIM },
                true,
            );
        } else if matches!(id, GRID | COMPACT) && r.right < s(60) {
            glyph(
                dc,
                id,
                rect_xy(r.right / 2 - s(8), r.bottom / 2 - s(8), s(16), s(16)),
                ink,
            );
        } else {
            let label = match id {
                FOLD => {
                    if v.fold {
                        "›"
                    } else {
                        "‹"
                    }
                }
                DETAIL => {
                    if v.detail {
                        "‹"
                    } else {
                        "›"
                    }
                }
                GRID => "▦  Grid",
                COMPACT => "Compact",
                SORT_NAME if selected => "Name ↑",
                SORT_NAME => "Name",
                SORT_TIME => "Recently used",
                SORT_TYPE => "Type",
                _ => "",
            };
            text(
                dc,
                self.fonts[if id == DETAIL || id == FOLD { 1 } else { 0 }],
                r,
                label,
                ink,
                true,
            );
        }
        true
    }
    pub fn backdrop(&self, dc: HDC, r: RECT) {
        let s = |v| scale(v, self.dpi);
        let w = r.right;
        let h = r.bottom;
        let mode = self.view.mode;
        let line = |x, y, x2, y2| unsafe {
            MoveToEx(dc, x, y, null_mut());
            LineTo(dc, x2, y2);
        };
        unsafe {
            let old = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, 0x071409);
            match mode {
                1 => {
                    for x in (0..w).step_by(s(22) as usize) {
                        line(x, 0, x, h);
                    }
                    for y in (0..h).step_by(s(22) as usize) {
                        line(0, y, w, y);
                    }
                }
                2 => {
                    let mut n = 15491u32;
                    for _ in 0..((w / s(24)) * (h / s(24))) {
                        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                        let x = (n >> 8) as i32 % w.max(1);
                        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                        let y = (n >> 8) as i32 % h.max(1);
                        let t = s(if n.is_multiple_of(13) { 2 } else { 1 });
                        if RectVisible(dc, &rect_xy(x, y, t, t)) != 0 {
                            fill(
                                dc,
                                rect_xy(x, y, t, t),
                                [0x397442, 0x444d4b, 0x183620, 0x101d16][(n >> 12) as usize % 4],
                            );
                        }
                    }
                }
                3 => {
                    let mid = w / 2;
                    for i in -22..=22 {
                        line(mid, s(24), mid + i * s(144), h);
                    }
                    for j in 1..=20 {
                        let y = s(24) + (h - s(24)) * j * j / 400;
                        line(0, y, w, y);
                    }
                    SetDCPenColor(dc, 0x14381a);
                    line(mid - s(210), s(82), mid, s(24));
                    line(mid, s(24), mid + s(210), s(82));
                }
                4 => {
                    for y in (0..h).step_by(s(4) as usize) {
                        line(0, y, w, y);
                    }
                }
                5 => {
                    let src = [
                        "impl Library {",
                        "  fn show(&self, desktop: &Desktop) {",
                        "    let target = self.selection();",
                        "    desktop.present(target);",
                        "  }",
                        "}",
                        "fn frame(input: Cursor) -> Scene {",
                        "  let mut scene = Scene::new();",
                        "  scene.follow(input.position());",
                        "  scene.draw();",
                        "  scene",
                        "}",
                    ];
                    let available = w - s(660);
                    let cols = (available / s(222)).clamp(1, 3);
                    for col in 0..cols {
                        for row in 0..5 {
                            let line =
                                src[((self.view.phase / 36) + row + col as usize * 5) % src.len()];
                            let len = if row == 4 && !self.fx.reduced {
                                (self.view.phase % 36).min(line.len())
                            } else {
                                line.len()
                            };
                            text(
                                dc,
                                self.fonts[3],
                                rect_xy(
                                    s(292) + col * available / cols,
                                    s(4 + row as i32 * 15),
                                    available / cols - s(6),
                                    s(15),
                                ),
                                &line[..len],
                                0x17421c,
                                false,
                            );
                        }
                    }
                }
                _ => {}
            }
            SelectObject(dc, old);
        }
    }
}

impl Library {
    pub fn dashboard(&mut self, dc: HDC, r: RECT) {
        let d = self.dpi.max(96);
        let s = |x| scale(x, d);
        let f = self.fonts;
        let rect = |x, y, w, h| rect_xy(s(x), s(y), s(w), s(h));
        let label = |x, y, w, h, t: &str, c| text(dc, f[3], rect(x, y, w, h), t, c, false);
        let Plan {
            w,
            h,
            left: l,
            right: right_edge,
            inner: x,
            base: b,
            rail,
            small,
            compact_inspector,
        } = Plan::new(r.right * 96 / d, r.bottom * 96 / d, &self.view);
        let width = right_edge - l;
        label(
            l + 2,
            102,
            if width > 610 { 99 } else { 49 },
            30,
            if width > 610 {
                "SEARCH  Ctrl+F"
            } else {
                "SEARCH"
            },
            DIM,
        );
        fill(dc, rect(0, 83, w, 1), LINE);
        fill(dc, rect(0, h - 51, w, 51), PANEL);
        fill(dc, rect(0, h - 51, w, 1), LINE);
        let left = rect(12, 98, l - 24, h - 157);
        fill(dc, left, PANEL);
        frame(dc, left, LINE, s(1));
        let gap = if small { 34 } else { 38 };
        if !rail {
            label(26, 104, 130, 26, "EXPLORER", WHITE);
            for (y, t) in [
                (139, "LIBRARY"),
                (172 + gap * 3, "FILTER BY TYPE"),
                (220 + 7 * gap, "VIEW"),
            ] {
                fill(dc, rect(23, y - 3, 171, 1), RAIL);
                label(30, y, 156, 26, t, DIM);
            }
            if h > 755 {
                fill(dc, rect(23, h - 163, 171, 1), LINE);
                label(29, h - 156, 150, 22, "LOCAL LIBRARY", WHITE);
                for (i, t) in [
                    format!("{} wallpapers", self.entries.len()),
                    format!(
                        "{} favorites",
                        self.grid.tags.iter().filter(|v| v.favorite).count()
                    ),
                    format!("Displays   {}", self.screens.len()),
                ]
                .iter()
                .enumerate()
                {
                    text(
                        dc,
                        f[0],
                        rect(29, h - 132 + 19 * i as i32, 160, 18),
                        t,
                        DIM,
                        false,
                    );
                }
            }
        }
        let filter = if self.grid.only {
            "FAVORITES"
        } else if self.view.recent {
            "RECENTLY USED"
        } else {
            "ALL WALLPAPERS"
        };
        let kind = if self.view.kind == 0 {
            String::new()
        } else {
            format!("  /  {}", TYPES[self.view.kind - NATIVE].to_uppercase())
        };
        label(
            l + 2,
            135,
            width - 109,
            26,
            &format!("LIBRARY  /  {filter}{kind}"),
            LAVENDER,
        );
        let count = format!("{:02} OF {:02}", self.grid.shown.len(), self.entries.len());
        text(
            dc,
            f[3],
            rect(right_edge - 103, 135, 103, 26),
            &count,
            DIM,
            true,
        );
        if self.grid.shown.is_empty() {
            text(
                dc,
                f[1],
                rect(l, h / 2 - 17, width, 32),
                if self.entries.is_empty() {
                    "Add your first wallpaper"
                } else {
                    "No matching wallpapers"
                },
                WHITE,
                true,
            );
            text(
                dc,
                f[0],
                rect(l, h / 2 + 14, width, 29),
                if self.entries.is_empty() {
                    "Add a file, folder or Lively library above."
                } else {
                    "Choose All wallpapers or clear the search."
                },
                DIM,
                true,
            );
        }
        let online = !host().is_null();
        let playing = online && self.grid.status.starts_with("Playing");
        let paused = online && self.grid.status.starts_with("Paused");
        let now = self
            .entries
            .iter()
            .position(|i| i.id == self.grid.active)
            .map(|i| self.name(i).to_string())
            .unwrap_or_default();
        let state_text = self.grid.status.clone();
        let status = if playing {
            "PLAYING"
        } else if paused {
            "PAUSED"
        } else if !online {
            "OFFLINE"
        } else {
            state_text.split(" • ").next().unwrap_or_default()
        };
        let strip = rect(l, h - 101, width, 34);
        fill(dc, strip, PANEL);
        frame(dc, strip, LINE, s(1));
        let led = if online { LAVENDER } else { MUTE };
        fill(dc, rect(l + 9, h - 88, 8, 8), led);
        label(
            l + 25,
            h - 97,
            105,
            26,
            if online {
                "HOST ONLINE"
            } else {
                "HOST OFFLINE"
            },
            led,
        );
        label(
            l + 131,
            h - 97,
            width - 233,
            26,
            &if online && !now.is_empty() {
                format!("{status}  /  {now}")
            } else if online {
                status.to_owned()
            } else {
                "No active host".into()
            },
            WHITE,
        );
        text(
            dc,
            f[3],
            rect(right_edge - 96, h - 97, 94, 26),
            &format!("{} / {}", self.grid.shown.len(), self.entries.len()),
            DIM,
            true,
        );
        if w > 1030 {
            label(
                298,
                h - 42,
                w - 660,
                31,
                if w > 1190 {
                    "↑ ↓ ← →  Navigate    SPACE  Favorite    ENTER  Apply    F2  Rename    CTRL+F  Search"
                } else {
                    "SPACE Favorite   ENTER Apply   F2 Rename"
                },
                DIM,
            );
        }
        if self.view.detail {
            return;
        }
        let inspector = rect(x - 11, 98, 282, h - 157);
        fill(dc, inspector, PANEL);
        frame(dc, inspector, LINE, s(1));
        label(x, 103, 211, 26, "SELECTED WALLPAPER", WHITE);
        fill(dc, rect(x - 10, 134, 280, 1), LINE);
        let ph = (b - 291).clamp(16, 145);
        let i = self.selected;
        if ph >= 40 {
            let preview = rect(x, 145, 260, ph);
            if let Some(img) = self.picture(i) {
                fill(dc, preview, 0);
                img.draw_fit(dc, preview.left, preview.top, s(260), s(ph));
            } else {
                text(dc, f[3], preview, "NO PREVIEW", MUTE, true);
            }
            frame(dc, preview, LINE, s(1));
        }
        if let Some(item) = self.entries.get(i) {
            let name = self.name(i);
            let active = item.id == self.grid.active;
            let damaged = item.damage().is_some();
            let backend = item.backend();
            let top = if ph < 40 { 139 } else { 150 + ph };
            label(
                x,
                top,
                255,
                18,
                &format!(
                    "{}  /  {}",
                    backend.to_uppercase(),
                    if b - top < 140 && self.grid.tags[i].favorite {
                        "★ FAVORITE"
                    } else {
                        "PACKAGE"
                    }
                ),
                DIM,
            );
            text(dc, f[1], rect(x, top + 18, 260, 23), name, WHITE, false);
            if b - top >= 140 {
                let fav = self.grid.tags[i].favorite;
                star(dc, rect(x, top + 41, 18, 18), fav, d);
                label(
                    x + 23,
                    top + 41,
                    231,
                    18,
                    if fav { "Favorite" } else { "Not a favorite" },
                    if fav { GOLD } else { DIM },
                );
            }
            let state = if damaged {
                "DAMAGED  /  SEE DIAGNOSTICS"
            } else if active && playing {
                "SELECTED  /  PLAYING"
            } else if active && paused {
                "SELECTED  /  PAUSED"
            } else if active && online {
                "SELECTED  /  PENDING"
            } else {
                "SELECTED  /  NOT PLAYING"
            };
            fill(dc, rect(x, b - 77, 260, 49), 0x09170a);
            fill(
                dc,
                rect(x, b - 77, 3, 49),
                if damaged { GOLD } else { LAVENDER },
            );
            label(
                x + 9,
                b - 75,
                244,
                21,
                state,
                if damaged { GOLD } else { LAVENDER },
            );
            label(
                x + 9,
                b - 54,
                244,
                20,
                if damaged {
                    "Inspect or remove this import"
                } else if active && playing {
                    "Active on your desktop"
                } else if !active && playing {
                    "Apply to switch wallpapers"
                } else {
                    "Playback follows desktop policy"
                },
                DIM,
            );
            let trust = if damaged {
                "Damaged"
            } else if item.requires_trust() {
                if self.view.trusted.contains(&item.id) {
                    "Trusted ID"
                } else {
                    "Approval required"
                }
            } else if backend == "Archive" {
                "Unsupported"
            } else {
                "Local media"
            };
            let package_top = b + if compact_inspector { 186 } else { 210 };
            label(x, package_top, 80, 23, "PACKAGE", DIM);
            text(
                dc,
                f[3],
                rect(x + 84, package_top, 174, 23),
                trust,
                if damaged { GOLD } else { WHITE },
                true,
            );
        }
        label(x, b - 24, 248, 22, "DISPLAY", DIM);
        label(
            x,
            b + if compact_inspector { 26 } else { 32 },
            248,
            21,
            "PLAYBACK POLICY",
            DIM,
        );
        // The footer already shows current playback; reclaim the duplicate card on short windows.
        if compact_inspector {
            return;
        }
        frame(dc, rect(x, b + 241, 260, 96), LINE, s(1));
        label(
            x + 10,
            b + 246,
            240,
            21,
            if playing {
                "●  NOW PLAYING"
            } else if paused {
                "Ⅱ  PAUSED"
            } else if online {
                "HOST ONLINE"
            } else {
                "HOST OFFLINE"
            },
            led,
        );
        text(
            dc,
            f[1],
            rect(x + 10, b + 268, 240, 24),
            if playing || paused {
                &now
            } else if online {
                status
            } else {
                "No active wallpaper"
            },
            WHITE,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chime_matches_latest_id_and_consumes_once() {
        let mut view = View {
            sound: true,
            ..Default::default()
        };
        view.arm("a", "a", 42);
        assert!(!view.accept(42, "a"));
        view.arm("a", "b", 43);
        view.arm("b", "c", 44);
        assert!(!view.accept(43, "b"));
        assert!(!view.accept(44, "b"));
        assert!(view.accept(44, "c"));
        assert!(!view.accept(44, "c"));
        view.arm("c", "d", 45);
        view.sound = false;
        assert!(!view.accept(45, "d"));
        view.sound = true;
        assert!(!view.accept(45, "d"));
    }
    #[test]
    fn backgrounds_and_audio_integrity() {
        for v in [
            json!(null),
            json!({}),
            json!({"background":6}),
            json!({"background":-1}),
            json!({"background":"3"}),
        ] {
            assert_eq!(background(&v), 0);
        }
        for n in 0..6 {
            assert_eq!(background(&json!({"background":n})), n);
        }
        assert_eq!(
            hash_bytes(WAV),
            "8853b0afebbf5c4b289d9a04caa932d25dea6379e644b58ce23164a675806397"
        );
    }
    #[test]
    fn responsive_rails_and_actions_at_four_scales() {
        for dpi in [96, 144, 192, 288] {
            for width in [850, 880, 1029, 1030, 1140, 1440, 1920] {
                for height in [660, 700, 767, 864, 1080] {
                    for fold in [true, false] {
                        let v = View {
                            fold,
                            ..Default::default()
                        };
                        let plan = Plan::new(width, height, &v);
                        let s = |n| scale(n, dpi);
                        assert!(s(plan.right - plan.left - 405) >= s(54));
                        let action_end = if plan.compact_inspector { 240 } else { 329 };
                        assert!(s(plan.base + action_end) < s(height - 59));
                        let ph = (plan.base - 291).clamp(16, 145);
                        assert!(ph >= 40, "preview missing at {width}x{height}");
                        assert!(150 + ph + 41 <= plan.base - 77);
                        assert!(s(plan.inner + 260) < s(width));
                        assert_eq!(plan.rail, fold || width < 1030);
                    }
                }
            }
        }
    }
}
