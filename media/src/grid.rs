use super::*;
use smiley::catalog::Tag;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, ReleaseCapture, SetCapture, SetFocus,
};
// Keep GDI+ thumbnail compositing in CPU-addressable storage.
unsafe fn surface(dc: HDC, width: i32, height: i32) -> HBITMAP {
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) }
}
pub const SCROLL_TIMER: usize = 3;

// Reuse only complete, offscreen rows. The window itself may contain a
// partially painted frame and must never be used as the scroll source.
pub(super) struct Rows {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    origin: Option<i32>,
    width: i32,
    height: i32,
    step: i32,
    focus: bool,
}
impl Rows {
    fn new(screen: HDC, width: i32, height: i32, step: i32, focus: bool) -> Option<Self> {
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 8 * 1024 * 1024 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(screen);
            if dc.is_null() {
                return None;
            }
            let bitmap = surface(screen, width, height);
            let old = if bitmap.is_null() {
                null_mut()
            } else {
                SelectObject(dc, bitmap)
            };
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                old,
                origin: None,
                width,
                height,
                step,
                focus,
            })
        }
    }
    fn shift(&mut self, origin: i32) -> (i32, i32) {
        let Some(old) = self.origin.replace(origin) else {
            return (0, self.height);
        };
        let dy = origin - old;
        if dy == 0 {
            return (0, 0);
        }
        let kept = self.height - dy.abs();
        if kept <= 0
            || unsafe {
                BitBlt(
                    self.dc,
                    0,
                    (-dy).max(0),
                    self.width,
                    kept,
                    self.dc,
                    0,
                    dy.max(0),
                    SRCCOPY,
                )
            } == 0
        {
            return (0, self.height);
        }
        if dy > 0 {
            (kept, self.height)
        } else {
            (0, -dy)
        }
    }
}
impl Drop for Rows {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
struct Glide {
    last: Instant,
    from: i32,
    to: i32,
    start: Instant,
    duration: Duration,
}
impl Glide {
    fn at(&self, now: Instant) -> i32 {
        let t =
            (now.duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64()).min(1.);
        self.to - ((self.to - self.from) as f64 * (1. - t).powi(2)).round() as i32
    }
}
pub const SEARCH: usize = 33;
pub const CLEAR: usize = 34;
pub const ALL: usize = 35;
pub const STARS: usize = 36;
pub const STAR: usize = 37;
pub const RENAME: usize = 38;
pub const FIELD: usize = 39;
pub const CANCEL: usize = 40;
pub const OK: usize = 46;
pub const RESET_NAME: usize = 47;
pub const GOLD: u32 = 0x4dd8ff;
#[derive(Default)]
pub struct Grid {
    pub tags: Vec<Tag>,
    pub shown: Vec<usize>,
    pub only: bool,
    compact: bool,
    pub query: String,
    pub active: String,
    pub status: String,
    offset: i32,
    cols: i32,
    width: i32,
    height: i32,
    step: i32,
    gap: i32,
    hover: Option<usize>,
    wheel: i32,
    glide: Option<Glide>,
    scrolling: bool,
    pub(super) rows: Option<Rows>,
    grip: Option<i32>,
    pub cache: VecDeque<(usize, Option<Thumbnail>)>,
}
impl Grid {
    // A full repaint visits cards in order. An LRU smaller than that pass
    // evicts the next card before every lookup. Include the extra scroll
    // row (also covers partial rows) and one off-grid inspector preview.
    fn thumbnail_limit(&self) -> usize {
        let rows = (self.height.max(0) as usize).div_ceil(self.step.max(1) as usize);
        ((rows + 1) * self.cols.clamp(1, 9) as usize + 1).clamp(24, 64)
    }
    fn thumbnail(
        &mut self,
        i: usize,
        load: impl FnOnce() -> Option<Thumbnail>,
    ) -> Option<&Thumbnail> {
        let limit = self.thumbnail_limit();
        let cache = &mut self.cache;
        if let Some(at) = cache.iter().position(|(k, _)| *k == i) {
            let entry = cache.remove(at).unwrap();
            cache.push_front(entry);
        } else {
            if cache.len() >= limit {
                cache.pop_back();
            }
            cache.push_front((i, load()));
        }
        cache.front()?.1.as_ref()
    }
    fn max(&self) -> i32 {
        ((self.shown.len() as i32 + self.cols - 1) / self.cols.max(1) * self.step - self.height)
            .max(0)
    }
    fn cell(&self) -> i32 {
        (self.width + self.gap) / self.cols.max(1)
    }
    fn geometry(&mut self, list: HWND, d: i32) {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(list, &mut r);
        }
        self.width = r.right;
        self.height = r.bottom;
        self.gap = scale(10, d);
        self.cols = ((r.right + self.gap)
            / scale(
                if self.compact {
                    163
                } else if r.right < scale(530, d) {
                    211
                } else {
                    248
                },
                d,
            ))
        .clamp(1, 9);
        self.step = ((self.cell() - self.gap) * 9 / 16)
            .min(scale(if self.compact { 92 } else { 136 }, d))
            + scale(55, d);
        self.cache.truncate(self.thumbnail_limit());
        self.offset = self.offset.clamp(0, self.max());
    }
    fn card(&self, j: usize) -> RECT {
        self.card_at(j, self.offset)
    }
    fn card_at(&self, j: usize, offset: i32) -> RECT {
        let col = j as i32 % self.cols;
        rect_xy(
            col * self.cell(),
            j as i32 / self.cols * self.step - offset,
            self.cell() - self.gap,
            self.step - self.gap,
        )
    }
    fn hit(&self, b: isize) -> Option<usize> {
        let x = b as i16 as i32;
        let y = (b >> 16) as i16 as i32;
        if x < 0
            || y < 0
            || x >= self.width
            || y >= self.height
            || self.cell() <= 0
            || self.step <= 0
        {
            return None;
        }
        let j = ((y + self.offset) / self.step * self.cols + x / self.cell()) as usize;
        let r = self.card(j);
        (j < self.shown.len() && x < r.right && y < r.bottom).then_some(j)
    }
    fn thumb(&self) -> (i32, i32) {
        let len = (self.height * self.height / (self.height + self.max()).max(1))
            .max(2 * self.gap)
            .min(self.height);
        ((self.height - len) * self.offset / self.max().max(1), len)
    }
    pub fn bar(&self, d: &DRAWITEMSTRUCT) {
        let (y, len) = self.thumb();
        fill(d.hDC, d.rcItem, 0x100d09);
        if self.max() > 0 {
            fill(
                d.hDC,
                rect_xy(0, y, d.rcItem.right, len),
                if hot(d.hwndItem) { LAVENDER } else { 0x54755b },
            )
        }
    }
}
pub fn value(h: HWND, id: usize) -> String {
    let mut buf = [0; 1025];
    let n = unsafe { GetWindowTextW(child(h, id), buf.as_mut_ptr(), 1025) };
    String::from_utf16_lossy(&buf[..n as usize])
}
impl Library {
    pub fn name(&self, i: usize) -> &str {
        let item = &self.entries[i];
        if item.damage().is_some() {
            &item.info.title
        } else {
            self.grid.tags[i].title(item)
        }
    }
    pub fn picture(&mut self, i: usize) -> Option<&Thumbnail> {
        if self.removing.is_some() || i >= self.entries.len() {
            return None;
        }
        self.grid.thumbnail(i, || {
            self.entries[i]
                .thumb
                .as_ref()
                .and_then(|p| Thumbnail::load(p, 320))
        })
    }
    pub fn populate(&mut self, h: HWND) {
        let keep = self.entries.get(self.selected).map(|i| i.id.clone());
        self.entries = catalog_items();
        self.schemas = self
            .entries
            .iter()
            .filter(|i| {
                i.damage().is_none()
                    && i.base.join("LivelyProperties.json").is_file()
                    && !i
                        .warnings
                        .iter()
                        .any(|w| w == "Invalid properties preserved")
            })
            .map(|i| i.id.clone())
            .collect();
        self.grid.tags = self.entries.iter().map(Tag::load).collect();
        self.grid.cache.clear();
        if let Ok(c) = Config::load() {
            self.grid.active = c.selected;
        }
        self.selected = self
            .entries
            .iter()
            .position(|i| Some(&i.id) == keep.as_ref())
            .or_else(|| self.entries.iter().position(|i| i.id == self.grid.active))
            .unwrap_or(usize::MAX);
        self.filter(h);
    }
    pub fn filter(&mut self, h: HWND) {
        let rows = self.view.rows(
            &self.entries,
            &self.grid.tags,
            &self.grid.query,
            self.grid.only,
        );
        let pick = rows
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or(self.removing.unwrap_or(0))
            .min(rows.len().saturating_sub(1));
        self.grid.shown = rows;
        self.grid.hover = None;
        sendto(h, LIST, WM_SETREDRAW, 0, 0);
        sendto(h, LIST, LB_RESETCONTENT, 0, 0);
        for &i in &self.grid.shown {
            sendto(h, LIST, LB_ADDSTRING, 0, wide(self.name(i)).as_ptr() as _);
        }
        sendto(h, LIST, WM_SETREDRAW, 1, 0);
        if self.grid.shown.is_empty() {
            self.grid.offset = 0;
        }
        self.pick(h, pick);
        if self.removing.is_none() && self.dialog == 0 && self.panel.is_none() {
            self.mode(h, false);
        }
        refresh(child(h, ALL));
        refresh(child(h, STARS));
    }
    pub fn pick(&mut self, h: HWND, j: usize) {
        self.selected = self.grid.shown.get(j).copied().unwrap_or(usize::MAX);
        sendto(
            h,
            LIST,
            LB_SETCURSEL,
            if self.selected == usize::MAX {
                usize::MAX
            } else {
                j
            },
            0,
        );
        self.reveal(h);
        self.available(h);
        refresh(h);
    }
    pub fn reveal(&mut self, h: HWND) {
        self.stop_scroll(h);
        self.grid.compact = self.view.compact;
        self.grid.geometry(child(h, LIST), self.dpi.max(96));
        if let Some(j) = self.grid.shown.iter().position(|&i| i == self.selected) {
            let r = self.grid.card(j);
            self.grid.offset =
                (self.grid.offset + r.top.min(0) + (r.bottom - self.grid.height).max(0))
                    .clamp(0, self.grid.max());
        }
        refresh(child(h, LIST));
        refresh(child(h, 45));
    }
    pub fn edit_tag(&mut self, h: HWND, name: Option<String>) -> Result<()> {
        let i = self.selected;
        let item = self.entries.get(i).context("Select a wallpaper first")?;
        ensure!(
            item.damage().is_none(),
            "Damaged import; see Diagnostics or remove it"
        );
        let tag = if let Some(s) = name {
            Tag::set_name(item, &s)?
        } else {
            // Apply the requested displayed state against the latest metadata.
            Tag::set_favorite(item, !self.grid.tags[i].favorite)?
        };
        self.grid.tags[i] = tag;
        self.filter(h);
        Ok(())
    }
    pub fn stop_scroll(&mut self, h: HWND) {
        unsafe {
            KillTimer(h, SCROLL_TIMER);
        }
        self.grid.glide = None;
        self.grid.rows = None;
        self.grid.scrolling = false;
        self.grid.wheel = 0;
    }
    fn move_grid(&mut self, h: HWND, y: i32) {
        let g = &mut self.grid;
        let next = y.clamp(0, g.max());
        if g.offset == next {
            return;
        }
        g.offset = next;
        g.hover = None;
        g.scrolling = true;
        refresh(child(h, LIST));
        refresh(child(h, 45));
    }
    fn schedule(&mut self, h: HWND) {
        // Keep the row cache briefly between wheel notches, then release it.
        let interval = if self.grid.glide.is_some() { 15 } else { 160 };
        if unsafe { SetTimer(h, SCROLL_TIMER, interval, None) } == 0 {
            if let Some(glide) = self.grid.glide.take() {
                self.move_grid(h, glide.to);
            }
            self.stop_scroll(h);
        }
    }
    fn wheel_input(&mut self, h: HWND, delta: i32) {
        let g = &mut self.grid;
        g.wheel += delta * scale(87, self.dpi);
        let dy = -g.wheel / 120;
        g.wheel %= 120;
        if dy == 0 {
            return;
        }
        let base = g
            .glide
            .as_ref()
            .map(|v| v.to)
            .filter(|&y| (y - g.offset).signum() == dy.signum())
            .unwrap_or(g.offset);
        let to = (base + dy).clamp(0, g.max());
        let running = g.glide.is_some();
        if self.fx.reduced || to == g.offset {
            g.glide = None;
            self.move_grid(h, to);
            self.schedule(h);
            return;
        }
        let now = Instant::now();
        let last = g.glide.as_ref().map_or(now, |a| a.last);
        let glide = Glide {
            last,
            from: g.offset,
            to,
            start: last,
            duration: Duration::from_millis(if delta.abs() < 120 { 65 } else { 125 }),
        };
        g.glide = Some(glide);
        // Do not reset a pending tick when another delta arrives. Touchpad
        // events can arrive faster than WM_TIMER.
        if !running {
            // Move immediately on the first notch, even before the first timer tick.
            let first = (to - g.offset).signum() * ((to - g.offset).abs() / 9).max(1);
            let y = g.offset + first;
            if let Some(glide) = &mut g.glide {
                glide.from = y;
            }
            self.move_grid(h, y);
            self.schedule(h);
        }
    }
    pub fn scroll_tick(&mut self, h: HWND) {
        let list = child(h, LIST);
        if unsafe { IsIconic(h) != 0 || IsWindowVisible(list) == 0 } {
            self.stop_scroll(h);
            return;
        }
        if let Some(glide) = &mut self.grid.glide {
            let now = Instant::now();
            glide.last = now;
            let y = glide.at(now);
            let done = y == glide.to;
            self.move_grid(h, y);
            if done {
                self.grid.glide = None;
                self.schedule(h);
            }
        } else {
            self.stop_scroll(h);
            let mut pt = POINT::default();
            unsafe {
                if GetCursorPos(&mut pt) != 0
                    && WindowFromPoint(pt) == list
                    && ScreenToClient(list, &mut pt) != 0
                {
                    self.input(
                        list,
                        WM_MOUSEMOVE,
                        0,
                        ((pt.y as isize) << 16) | pt.x as isize,
                    );
                }
            }
        }
    }
    fn paint_grid(&mut self, h: HWND, dc: HDC) {
        let started = Instant::now();
        self.grid.geometry(h, self.dpi.max(96));
        let g = &mut self.grid;
        let offset = g.offset;
        let height = g.height;
        let width = g.width;
        let step = g.step;
        if g.scrolling && step > 0 {
            let origin = offset / step * step;
            let size = ((height + step - 1) / step + 1) * step;
            let focus = unsafe { GetFocus() == h };
            let buffer = g
                .rows
                .take()
                .filter(|b| {
                    b.width == width && b.height == size && b.step == step && b.focus == focus
                })
                .or_else(|| Rows::new(dc, width, size, step, focus));
            if let Some(mut rows) = buffer {
                let cold = rows.origin.is_none();
                let (top, bottom) = rows.shift(origin);
                unsafe {
                    if top < bottom {
                        let state = SaveDC(rows.dc);
                        IntersectClipRect(rows.dc, 0, top, width, bottom);
                        fill(rows.dc, rect_xy(0, top, width, bottom - top), BG);
                        self.render(h, rows.dc, origin, size);
                        RestoreDC(rows.dc, state);
                    }
                    if BitBlt(
                        dc,
                        0,
                        0,
                        width,
                        height,
                        rows.dc,
                        0,
                        offset - origin,
                        SRCCOPY,
                    ) != 0
                    {
                        // The first frame may decode a new row. Don't let this
                        // work consume most of the remaining glide.
                        if cold && let Some(glide) = &mut self.grid.glide {
                            let now = Instant::now();
                            glide.start += now.duration_since(started);
                            glide.last = now;
                        }
                        self.grid.rows = Some(rows);
                        return;
                    }
                }
            }
        }
        self.render(h, dc, offset, height);
    }
    fn render(&mut self, h: HWND, dc: HDC, offset: i32, viewport: i32) {
        let d = self.dpi.max(96);
        let s = |x| scale(x, d);
        let f = self.fonts;
        let g = &self.grid;
        if g.step <= 0 || g.cols <= 0 || viewport <= 0 || g.width <= 0 {
            return;
        }
        let start = (offset / g.step * g.cols) as usize;
        let last = (((offset + viewport) / g.step + 1) * g.cols) as usize;
        let bounds = rect_xy(0, 0, g.width, viewport);
        let end = last.min(g.shown.len());
        let focus = unsafe { GetFocus() == h };
        // One scratch tile per paint. Explicit bounds also protect PrintWindow
        // callers whose DC has a viewport origin outside this child.
        let scratch = unsafe { CreateCompatibleDC(dc) };
        if scratch.is_null() {
            return;
        }
        let bitmap = unsafe { surface(dc, g.cell(), g.step) };
        if bitmap.is_null() {
            unsafe {
                DeleteDC(scratch);
            }
            return;
        }
        let previous = unsafe { SelectObject(scratch, bitmap) };
        for j in start..end {
            let r = self.grid.card_at(j, offset);
            let i = self.grid.shown[j];
            let w = r.right - r.left;
            let a = r.bottom - r.top - s(45);
            let dest = r;
            let hgt = r.bottom - r.top;
            if unsafe { RectVisible(dc, &r) } == 0 {
                continue;
            }
            let screen = dc;
            let dc = scratch;
            let (x, y) = (0, 0);
            let r = rect_xy(0, 0, w, hgt);
            let on = i == self.selected;
            let active = self.grid.active == self.entries[i].id
                && (self.grid.status.starts_with("Playing")
                    || self.grid.status.starts_with("Paused"));
            let hovered = self.grid.hover == Some(j);
            let edge = if on {
                LAVENDER
            } else if hovered {
                WHITE
            } else {
                LINE
            };
            fill(
                dc,
                r,
                if on {
                    SELECTED
                } else if hovered {
                    0x21271d
                } else {
                    TILE
                },
            );
            if let Some(img) = self.picture(i) {
                img.draw(dc, x + s(2), y + s(2), w - s(4), a - s(2));
            } else {
                fill(
                    dc,
                    rect_xy(x + s(2), y + s(2), w - s(4), a - s(2)),
                    0x100f08,
                );
                text(
                    dc,
                    f[2],
                    rect_xy(x, y, w, a),
                    &format!("[ {} ]", self.entries[i].backend().to_uppercase()),
                    DIM,
                    true,
                );
            }
            let damaged = self.entries[i].damage().is_some();
            if active || on || damaged {
                let a0 = if damaged {
                    "DAMAGED"
                } else if active && self.grid.status.starts_with("Playing") {
                    "● PLAYING"
                } else if active {
                    "Ⅱ PAUSED"
                } else {
                    "▣ SELECTED"
                };
                let badge = rect_xy(s(8), a - s(27), s(82), s(22));
                let col = if damaged { GOLD } else { LAVENDER };
                fill(dc, badge, if active || damaged { col } else { BG });
                frame(dc, badge, col, s(1));
                text(
                    dc,
                    f[3],
                    badge,
                    a0,
                    if active || damaged { BG } else { col },
                    true,
                );
                if on && (active || damaged) {
                    let z = rect_xy(s(8), s(8), s(78), s(20));
                    fill(dc, z, BG);
                    text(dc, f[3], z, "SELECTED", LAVENDER, true);
                }
            }
            // Damaged imports are identifiable by their ID and backend, but
            // they expose no star/edit action. Keep the existing tag unchanged.
            if self.entries[i].damage().is_none() {
                let star = rect_xy(r.right - s(34), y + s(7), s(27), s(25));
                fill(dc, star, BG);
                frame(dc, star, LINE, s(1));
                explorer::star(dc, star, self.grid.tags[i].favorite, d);
            }
            text(
                dc,
                f[1],
                rect_xy(x + s(10), y + a + s(2), w - s(20), s(22)),
                self.name(i),
                if on { LAVENDER } else { WHITE },
                false,
            );
            let kind = match self.entries[i].backend() {
                "Native" => NATIVE,
                "Video" => VIDEO,
                "Image" => IMAGE,
                "Web" => WEB,
                _ => ALL,
            };
            glyph(dc, kind, rect_xy(s(11), a + s(25), s(13), s(13)), DIM);
            text(
                dc,
                f[3],
                rect_xy(x + s(30), y + a + s(23), w - s(40), s(17)),
                &self.entries[i].backend().to_uppercase(),
                DIM,
                false,
            );
            frame(dc, r, edge, s(if on { 2 } else { 1 }));
            if focus && on {
                frame(
                    dc,
                    rect_xy(x + s(3), y + s(3), w - s(6), r.bottom - y - s(6)),
                    WHITE,
                    1,
                );
            }
            let top = dest.top.max(0);
            let height = dest.bottom.min(bounds.bottom) - top;
            if height > 0 {
                unsafe {
                    BitBlt(
                        screen,
                        dest.left,
                        top,
                        w,
                        height,
                        scratch,
                        0,
                        top - dest.top,
                        SRCCOPY,
                    );
                }
            }
        }
        unsafe {
            SelectObject(scratch, previous);
            DeleteObject(bitmap);
            DeleteDC(scratch);
        }
        let g = &self.grid;
        for c in 1..=g.cols {
            let x = c * g.cell() - g.gap;
            fill(
                dc,
                rect_xy(
                    x,
                    0,
                    if c == g.cols {
                        (g.width - x).max(0)
                    } else {
                        g.gap
                    },
                    bounds.bottom,
                ),
                BG,
            );
        }
        for row in (start as i32 / g.cols)..=(end as i32 / g.cols) {
            let y = (row + 1) * g.step - offset - g.gap;
            let top = y.max(0);
            let bottom = (y + g.gap).min(viewport);
            if bottom > top {
                fill(dc, rect_xy(0, top, g.width, bottom - top), BG);
            }
        }
        let n = g.shown.len() as i32;
        let y = n / g.cols * g.step - offset;
        let x = n % g.cols * g.cell();
        let top = y.max(0);
        let bottom = (y + g.step).min(viewport);
        if bottom > top {
            fill(dc, rect_xy(x, top, g.width - x, bottom - top), BG);
        }
        if y + g.step < viewport {
            fill(
                dc,
                rect_xy(0, y + g.step, g.width, viewport - y - g.step),
                BG,
            )
        }
    }
    fn input(&mut self, h: HWND, m: u32, a: usize, b: isize) {
        let parent = unsafe { GetParent(h) };
        if self.grid.shown.is_empty() {
            return;
        }
        let j = self
            .grid
            .shown
            .iter()
            .position(|&i| i == self.selected)
            .unwrap_or_default();
        match m {
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let hit = if m == WM_MOUSELEAVE || self.grid.scrolling {
                    None
                } else {
                    self.grid.hit(b)
                };
                if hit != self.grid.hover {
                    for k in [hit, self.grid.hover].into_iter().flatten() {
                        unsafe {
                            InvalidateRect(h, &self.grid.card(k), 0);
                        }
                    }
                    self.grid.hover = hit;
                }
            }
            WM_MOUSEWHEEL => {
                self.wheel_input(parent, (a >> 16) as i16 as i32);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Some(k) = self.grid.hit(b) {
                    let r = self.grid.card(k);
                    let star = (scale(7, self.dpi)..=scale(34, self.dpi))
                        .contains(&(r.right - b as i16 as i32))
                        && (scale(7, self.dpi)..=scale(32, self.dpi))
                            .contains(&((b >> 16) as i16 as i32 - r.top));
                    unsafe {
                        SetFocus(h);
                    }
                    let playable_row = self.entries[self.grid.shown[k]].damage().is_none();
                    if star && playable_row && self.checking.is_none() {
                        self.pick(parent, k);
                        if let Err(e) = self.edit_tag(parent, None) {
                            alert(parent, &e.to_string())
                        }
                    } else {
                        self.pick(parent, k);
                        if playable_row && m == WM_LBUTTONDBLCLK {
                            unsafe {
                                PostMessageW(parent, WM_APP + 19, 23, 0);
                            }
                        }
                    }
                }
            }
            WM_KEYDOWN => {
                let c = self.grid.cols;
                let n = self.grid.shown.len() as i32;
                let page = (self.grid.height / self.grid.step.max(1)).max(1) * c;
                let next = match a {
                    37 => j as i32 - 1,
                    39 => j as i32 + 1,
                    38 => j as i32 - c,
                    40 => j as i32 + c,
                    36 => 0,
                    35 => n - 1,
                    33 => j as i32 - page,
                    34 => j as i32 + page,
                    _ => return,
                };
                self.pick(parent, next.clamp(0, n - 1) as _);
            }
            _ => {}
        }
    }
}
pub fn dispatch(h: HWND, m: u32, a: usize, b: isize, bar: bool) -> Option<isize> {
    unsafe {
        if bar {
            if m == WM_LBUTTONUP || m == WM_CAPTURECHANGED {
                ui(|u| u.grid.grip = None);
                if m == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                return Some(0);
            }
            if m == WM_LBUTTONDOWN || (m == WM_MOUSEMOVE && a & 1 != 0) {
                if m == WM_LBUTTONDOWN {
                    SetCapture(h);
                }
                ui(|u| {
                    let parent = GetParent(h);
                    let y = (b >> 16) as i16 as i32;
                    let (top, len) = u.grid.thumb();
                    if m == WM_LBUTTONDOWN {
                        u.grid.glide = None;
                        u.schedule(parent);
                        let inside = (top..top + len).contains(&y);
                        u.grid.grip = Some(if inside { y - top } else { len / 2 });
                        if inside {
                            return;
                        }
                    }
                    if let Some(grip) = u.grid.grip {
                        let travel = (u.grid.height - len).max(1);
                        let target = (i64::from((y - grip).clamp(0, travel))
                            * i64::from(u.grid.max())
                            + i64::from(travel / 2))
                            / i64::from(travel);
                        u.move_grid(parent, target as i32);
                        u.schedule(parent);
                    }
                });
                return Some(0);
            }
            return None;
        }
        match m {
            WM_ERASEBKGND => return Some(1),
            WM_PAINT => {
                if UI.with(|u| u.try_borrow().is_err()) {
                    // Never let the stock list box paint over the tile grid during layout.
                    ValidateRect(h, null());
                    return Some(0);
                }
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                ui(|u| u.paint_grid(h, dc));
                EndPaint(h, &ps);
                return Some(0);
            }
            WM_PRINTCLIENT | WM_PRINT if a != 0 => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                let dc = a as HDC;
                let state = SaveDC(dc);
                IntersectClipRect(dc, 0, 0, r.right, r.bottom);
                ui(|u| u.render(h, dc, u.grid.offset, u.grid.height));
                RestoreDC(dc, state);
                return Some(0);
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
            | WM_KEYDOWN => {
                ui(|u| u.input(h, m, a, b));
                return Some(0);
            }
            WM_LBUTTONUP | WM_CHAR => return Some(0),
            WM_SETFOCUS | WM_KILLFOCUS => refresh(h),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn repeated_dense_paints_reuse_partial_rows_and_inspector() {
        let mut grid = Grid {
            cols: 7,
            height: 1896,
            step: 441,
            ..Grid::default()
        };
        let mut loads = 0;
        for _ in 0..12 {
            for id in 0..43 {
                grid.thumbnail(id, || {
                    loads += 1;
                    None
                });
            }
        }
        assert_eq!(loads, 43);
    }

    #[test]
    fn cache_is_bounded_and_shrinks_on_layout() {
        let mut grid = Grid {
            cols: 9,
            height: 6000,
            step: 147,
            ..Grid::default()
        };
        for id in 0..200 {
            grid.thumbnail(id, || None);
        }
        assert_eq!(grid.cache.len(), 64);
        grid.height = 480;
        grid.cols = 3;
        grid.cache.truncate(grid.thumbnail_limit());
        assert_eq!(grid.cache.len(), 24);
        assert_eq!(grid.cache.front().unwrap().0, 199);
        assert_eq!(grid.cache.back().unwrap().0, 176);
    }
}
