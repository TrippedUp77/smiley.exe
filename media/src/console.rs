use super::*;
use std::time::Instant;
#[derive(Default)]
pub struct Effects {
    icons: [HICON; 3],
    pub reduced: bool,
    pub kind: u8,
    step: usize,
    since: Option<Instant>,
    pub request: isize,
}
impl Effects {
    pub fn init(&mut self) {
        unsafe {
            let mut enabled = 0i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut _ as _,
                0,
            );
            self.reduced = enabled == 0;
            for (i, bytes) in [
                include_bytes!("../../assets/face1.dib"),
                include_bytes!("../../assets/face2.dib"),
                include_bytes!("../../assets/face3.dib"),
            ]
            .iter()
            .enumerate()
            {
                self.icons[i] = CreateIconFromResourceEx(
                    bytes.as_ptr(),
                    bytes.len() as _,
                    1,
                    0x30000,
                    144,
                    144,
                    0,
                );
            }
        }
    }
    pub fn free(&mut self) {
        for icon in self.icons {
            unsafe {
                DestroyIcon(icon);
            }
        }
    }
}
fn logo(dc: HDC, x: i32, y: i32, d: i32) {
    let s = |a| scale(a, d);
    let letters = [
        [0, 0, 15, 16, 14, 1, 30],
        [0, 0, 26, 21, 21, 21, 21],
        [4, 0, 12, 4, 4, 4, 14],
        [12, 4, 4, 4, 4, 4, 14],
        [0, 0, 14, 17, 31, 16, 15],
        [0, 0, 17, 17, 15, 1, 14],
        [0, 0, 0, 0, 0, 0, 4],
        [0, 0, 14, 17, 31, 16, 15],
        [0, 0, 17, 10, 4, 10, 17],
        [0, 0, 14, 17, 31, 16, 15],
    ];
    for (k, bits) in letters.iter().enumerate() {
        for (row, b) in bits.iter().enumerate() {
            for col in 0..5 {
                if b & (16 >> col) != 0 {
                    fill(
                        dc,
                        rect_xy(
                            x + s(k as i32 * 18 + col * 3),
                            y + s(row as i32 * 3),
                            s(3),
                            s(3),
                        ),
                        if k < 6 { LAVENDER } else { WHITE },
                    );
                }
            }
        }
    }
}
fn sky(dc: HDC, r: RECT, d: i32) {
    let s = |a| scale(a, d);
    for i in 0..18 {
        let l = (17 - i) as u32;
        fill(dc, rect_xy(0, s(4 * i), r.right, s(5)), l * 0x010201);
    }
    let mut n = 71083u32;
    for _ in 0..(r.right / s(6).max(1)) {
        n = n.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = n as i32 & 0x7fffffff;
        let x = x % r.right.max(1);
        let y = s(((n >> 20) % 72) as i32);
        let c = if n.is_multiple_of(9) {
            0xadccab
        } else {
            0x52724b
        };
        if x > s(294) || y < s(8) || y > s(64) {
            fill(dc, rect_xy(x, y, s(1), s(1)), c);
            if n.is_multiple_of(21) {
                fill(dc, rect_xy(x - s(2), y, s(5), s(1)), c);
                fill(dc, rect_xy(x, y - s(2), s(1), s(5)), c);
            }
        }
    }
}
impl Library {
    pub fn read_status(&mut self, h: HWND) {
        self.grid.rows = None;
        if let Ok(c) = Config::load() {
            self.grid.active = c.selected;
        }
        self.grid.status = if host().is_null() {
            "Host offline".into()
        } else {
            fs::read_to_string(home().join("status.txt")).unwrap_or_default()
        };
        refresh(child(h, LIST));
        refresh(h);
    }
    pub fn stop_fx(&mut self, h: HWND) {
        unsafe {
            KillTimer(h, 2);
        }
        self.fx.kind = 0;
        self.fx.since = None;
        self.fx.step = 0;
    }
    pub fn effect(&mut self, h: HWND, kind: u8) {
        self.stop_fx(h);
        unsafe {
            if IsIconic(h) != 0 || IsWindowVisible(h) == 0 || kind == 1 && self.fx.reduced {
                return;
            }
            self.fx.kind = kind;
            self.fx.since = Some(Instant::now());
            self.tick(h);
        }
    }
    pub fn tick(&mut self, h: HWND) {
        unsafe {
            KillTimer(h, 2);
            let Some(since) = self.fx.since else { return };
            let kind = self.fx.kind;
            let ms = since.elapsed().as_millis() as u32;
            let end = match kind {
                1 => 540,
                2 => 576,
                _ => 310,
            };
            let step = if kind == 3 || self.fx.reduced {
                end
            } else {
                end / 8
            };
            self.fx.step = (ms / step).min(7) as usize;
            if ms >= end
                || IsIconic(h) != 0
                || IsWindowVisible(h) == 0
                || SetTimer(h, 2, step - ms % step, None) == 0
            {
                self.stop_fx(h);
                if kind == 3 {
                    self.exit(h);
                    return;
                }
            }
            let s = |a| scale(a, self.dpi);
            InvalidateRect(
                h,
                &rect_xy(0, 0, s(if kind == 1 { 430 } else { 80 }), s(76)),
                0,
            );
        }
    }
    pub fn exit(&self, h: HWND) {
        let _ = send(QUIT);
        unsafe {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }
    pub fn dialog_action(&mut self, h: HWND, id: usize) -> Result<()> {
        unsafe {
            if self.dialog == 3 {
                return Ok(());
            }
            if id == 27 || id == RENAME {
                if self.report
                    || self.panel.is_some()
                    || id == RENAME && self.selected >= self.entries.len()
                {
                    return Ok(());
                }
                self.stop_fx(h);
                self.dialog = if id == 27 { 2 } else { 1 };
                self.mode(h, true);
                for i in [REPORT, 29, 30] {
                    show(h, i, false)
                }
                if id == RENAME {
                    title(h, FIELD, self.name(self.selected));
                    sendto(h, FIELD, EM_SETSEL, 0, -1);
                }
                title(h, OK, if id == 27 { "SHUTDOWN" } else { "Save" });
                show(h, FIELD, id == RENAME);
                show(h, RESET_NAME, id == RENAME);
                show(h, CANCEL, true);
                show(h, OK, true);
                SetFocus(child(h, if id == 27 { CANCEL } else { FIELD }));
            } else if self.dialog != 0 {
                if id == OK && self.dialog == 2 {
                    show(h, CANCEL, false);
                    show(h, OK, false);
                    self.dialog = 3;
                    refresh(h);
                    self.effect(h, 3);
                    if self.fx.kind == 0 {
                        self.exit(h)
                    }
                    return Ok(());
                }
                if self.dialog == 1 && id != CANCEL {
                    let name = if id == RESET_NAME {
                        String::new()
                    } else {
                        let s = value(h, FIELD);
                        ensure!(!s.trim().is_empty(), "Enter a wallpaper name.");
                        s
                    };
                    self.edit_tag(h, Some(name))?;
                }
                for i in [FIELD, RESET_NAME, CANCEL, OK] {
                    show(h, i, false)
                }
                self.dialog = 0;
                self.mode(h, false);
                self.reveal(h);
                SetFocus(child(
                    h,
                    if self.grid.shown.is_empty() {
                        SEARCH
                    } else {
                        LIST
                    },
                ));
            }
            refresh(h);
            Ok(())
        }
    }
    pub fn paint(&mut self, h: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            fill(dc, r, BG);
            let d = self.dpi.max(96);
            let s = |a| scale(a, d);
            let f = self.fonts;
            if let Some(panel) = &self.panel {
                panel.paint(dc, r, d, f);
            } else if self.dialog != 0 {
                sky(dc, r, d);
                let x = r.right / 2;
                let y = r.bottom / 2;
                let card = rect_xy(x - s(242), y - s(153), s(484), s(265));
                fill(dc, card, TILE);
                frame(
                    dc,
                    card,
                    if self.dialog == 2 { GOLD } else { LAVENDER },
                    s(1),
                );
                if self.dialog == 1 {
                    text(
                        dc,
                        f[3],
                        rect_xy(x - s(212), y - s(124), s(424), s(23)),
                        "LIBRARY   /   DISPLAY NAME",
                        LAVENDER,
                        false,
                    );
                    text(
                        dc,
                        f[2],
                        rect_xy(x - s(212), y - s(91), s(424), s(42)),
                        "Rename wallpaper",
                        WHITE,
                        false,
                    );
                    text(
                        dc,
                        f[0],
                        rect_xy(x - s(212), y - s(46), s(424), s(28)),
                        "Only the name in smiley.exe will change.",
                        DIM,
                        false,
                    );
                } else {
                    let bye = self.dialog == 3;
                    DrawIconEx(
                        dc,
                        x - s(51),
                        y - s(134),
                        self.fx.icons[if bye { 2 } else { 1 }],
                        s(102),
                        s(102),
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                    text(
                        dc,
                        if bye { f[2] } else { f[1] },
                        rect_xy(x - s(236), y - s(24), s(472), s(48)),
                        if bye {
                            "okay bye loser"
                        } else {
                            "are you sure u want to boot smiley.exe down?"
                        },
                        if bye { LAVENDER } else { WHITE },
                        true,
                    );
                }
            } else if self.report {
                sky(dc, r, d);
                text(
                    dc,
                    f[2],
                    rect_xy(s(20), s(15), s(440), s(42)),
                    if self.patch_notes {
                        "smiley.exe  /  What's new"
                    } else {
                        "smiley.exe  /  Library"
                    },
                    LAVENDER,
                    false,
                );
                if self.patch_notes {
                    text(
                        dc,
                        f[0],
                        rect_xy(s(20), s(56), r.right - s(40), s(25)),
                        "RELEASE NOTES   /   Dismiss or press Esc to continue",
                        DIM,
                        false,
                    );
                }
            } else {
                let w = r.right;
                let bottom = r.bottom;
                let x = w - s(287);
                let dy = sidebar_offset(bottom * 96 / d);
                if ps.rcPaint.top < s(80) {
                    sky(dc, r, d);
                    let hop = if self.fx.kind == 2 && !self.fx.reduced {
                        [0, -4, -7, -6, -3, 2, 0, 0][self.fx.step]
                    } else {
                        0
                    };
                    DrawIconEx(
                        dc,
                        s(16),
                        s(11 + hop),
                        if self.fx.kind == 2 {
                            self.fx.icons[0]
                        } else {
                            self.logo
                        },
                        s(55),
                        s(55),
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                    logo(dc, s(82), s(13), d);
                    text(
                        dc,
                        f[0],
                        rect_xy(s(82), s(40), s(222), s(22)),
                        "Because it makes you smile.",
                        WHITE,
                        false,
                    );
                    if self.fx.kind == 1 {
                        let boot = [
                            "C:> _",
                            "C:> smi_",
                            "C:> smiley_",
                            "C:> smiley.exe",
                            "C:> smiley.exe",
                            "[ READY ]",
                            "[ READY ]",
                            "[ READY ]",
                        ];
                        text(
                            dc,
                            f[3],
                            rect_xy(s(301), s(23), s(125), s(32)),
                            boot[self.fx.step],
                            LAVENDER,
                            false,
                        );
                        for k in 0..=self.fx.step as i32 {
                            fill(dc, rect_xy(s(82 + k * 21), s(65), s(18), s(3)), LAVENDER)
                        }
                    }
                    fill(dc, rect_xy(0, s(76), w, s(1)), LINE);
                    fill(dc, rect_xy(s(18), s(76), s(68), s(1)), LAVENDER);
                }
                if ps.rcPaint.bottom > s(78) {
                    let i = self.selected;
                    let pick = i < self.entries.len();
                    text(
                        dc,
                        f[3],
                        rect_xy(s(205), s(93), s(110), s(32)),
                        "SEARCH  Ctrl+F",
                        DIM,
                        false,
                    );
                    let cap = if self.grid.only {
                        "FAVORITES"
                    } else {
                        "LIBRARY"
                    };
                    text(
                        dc,
                        f[3],
                        rect_xy(x, s(91), s(269), s(32)),
                        &format!(
                            "{cap}  /  {:02} OF {:02}",
                            self.grid.shown.len(),
                            self.entries.len()
                        ),
                        LAVENDER,
                        false,
                    );
                    let area = rect_xy(x, s(138), s(269), s(127 - dy));
                    fill(dc, area, TILE);
                    if let Some(pic) = self.picture(i) {
                        pic.draw(dc, x, s(138), s(269), s(127 - dy));
                    } else {
                        DrawIconEx(
                            dc,
                            x + s(108),
                            s(176 - dy / 2),
                            self.logo,
                            s(52),
                            s(52),
                            0,
                            null_mut(),
                            DI_NORMAL,
                        );
                    }
                    frame(dc, area, LINE, s(1));
                    if pick {
                        let mut bounds = rect_xy(x, s(272 - dy), s(269), s(41));
                        let old = SelectObject(dc, f[1]);
                        SetBkMode(dc, TRANSPARENT as _);
                        SetTextColor(dc, WHITE);
                        DrawTextW(
                            dc,
                            wide(self.name(i)).as_ptr().cast_mut(),
                            -1,
                            &mut bounds,
                            DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | DT_EDITCONTROL,
                        );
                        SelectObject(dc, old);
                    } else {
                        let a = w - s(330);
                        frame(dc, rect_xy(s(18), s(138), a, bottom - s(206)), LINE, s(1));
                        let (msg, sub) = if self.entries.is_empty() {
                            (
                                "Library empty",
                                "Add a file, drop a ZIP or import from Lively.",
                            )
                        } else if self.grid.query.is_empty() {
                            (
                                "No favorites yet",
                                "Select All and click a star to add a favorite.",
                            )
                        } else {
                            ("No matches", "Clear search or try a different name.")
                        };
                        text(
                            dc,
                            f[2],
                            rect_xy(s(18), bottom / 2 - s(18), a, s(40)),
                            msg,
                            LAVENDER,
                            true,
                        );
                        text(
                            dc,
                            f[0],
                            rect_xy(s(18), bottom / 2 + s(26), a, s(32)),
                            sub,
                            DIM,
                            true,
                        );
                    }
                    for (label, y) in [("DISPLAY", 319), ("PLAYBACK POLICY", 378)] {
                        text(
                            dc,
                            f[3],
                            rect_xy(x, s(y - dy), s(267), s(20)),
                            label,
                            DIM,
                            false,
                        );
                    }
                    fill(dc, rect_xy(x, s(571 - dy), s(269), s(1)), LINE);
                    fill(dc, rect_xy(s(18), bottom - s(59), w - s(36), s(1)), LINE);
                    let status = self.grid.status.split(" • ").next().unwrap_or_default();
                    let label = self
                        .entries
                        .iter()
                        .position(|v| v.id == self.grid.active)
                        .map(|k| format!("{}  /  {}", status, self.name(k)))
                        .unwrap_or_else(|| status.into());
                    text(
                        dc,
                        f[0],
                        rect_xy(s(344), bottom - s(48), w - s(616), s(32)),
                        &label,
                        LAVENDER,
                        false,
                    );
                }
            }
            EndPaint(h, &ps);
        }
    }
}
