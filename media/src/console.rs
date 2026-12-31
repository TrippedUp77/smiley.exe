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
    pub fn motion_preference(&mut self) {
        unsafe {
            let mut enabled = 0i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut _ as _,
                0,
            );
            self.reduced = enabled == 0;
        }
    }
    pub fn init(&mut self) {
        self.motion_preference();
        unsafe {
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
            self.view.trusted = c.trusted;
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
    pub fn exit(&mut self, h: HWND) {
        if self.shutdown_job.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.shutdown_job = Some(rx);
        self.close_pending = false;
        refresh(h);
        let target = h as usize;
        thread::spawn(move || {
            let result = shutdown_confirmed(std::time::Duration::from_secs(15));
            if tx.send(result).is_ok() {
                unsafe {
                    PostMessageW(target as HWND, SHUTDOWN_DONE, 0, 0);
                }
            }
        });
    }
    pub fn finish_shutdown(&mut self, h: HWND) {
        let Some(job) = self.shutdown_job.take() else {
            return;
        };
        self.close_pending = false;
        self.exit_pending = false;
        match job
            .recv()
            .context("Shutdown confirmation was interrupted")
            .and_then(|r| r)
        {
            Ok(()) => unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            },
            Err(err) => {
                self.stop_fx(h);
                self.dialog = 0;
                self.mode(h, false);
                self.read_status(h);
                self.available(h);
                refresh(h);
                alert(h, &format!("{err:#}"));
            }
        };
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
                if panel.appearance() {
                    let y = s(121) + 2 * ((r.bottom - s(198)) / 7);
                    let area = rect_xy(s(28), y + s(30), r.right - s(56), r.bottom - y - s(108));
                    text(
                        dc,
                        f[3],
                        rect_xy(s(28), y, r.right - s(56), s(22)),
                        &format!(
                            "LIBRARY PREVIEW   /   {}",
                            BACKGROUNDS[self.view.mode].to_uppercase()
                        ),
                        DIM,
                        false,
                    );
                    let saved = SaveDC(dc);
                    if saved != 0 {
                        IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
                        SetViewportOrgEx(dc, area.left, area.top, null_mut());
                        self.backdrop(
                            dc,
                            rect_xy(0, 0, area.right - area.left, area.bottom - area.top),
                        );
                        RestoreDC(dc, saved);
                    }
                    frame(dc, area, LINE, s(1));
                }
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
                            if self.shutdown_job.is_some() {
                                "Stopping wallpaper host..."
                            } else {
                                "okay bye loser"
                            }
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
                self.backdrop(dc, r);
                if ps.rcPaint.top < s(83) {
                    let hop = if self.fx.kind == 2 && !self.fx.reduced {
                        [0, -4, -7, -6, -3, 2, 0, 0][self.fx.step]
                    } else {
                        0
                    };
                    DrawIconEx(
                        dc,
                        s(18),
                        s(14 + hop),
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
                    text(
                        dc,
                        f[2],
                        rect_xy(s(86), s(11), s(110), s(38)),
                        "Smiley",
                        LAVENDER,
                        false,
                    );
                    text(
                        dc,
                        f[2],
                        rect_xy(s(178), s(11), s(96), s(38)),
                        ".EXE",
                        WHITE,
                        false,
                    );
                    text(
                        dc,
                        f[0],
                        rect_xy(s(87), s(49), s(202), s(23)),
                        "Because it makes you smile.",
                        WHITE,
                        false,
                    );
                }
                if ps.rcPaint.bottom > s(81) {
                    self.dashboard(dc, r);
                }
            }
            EndPaint(h, &ps);
        }
    }
}
