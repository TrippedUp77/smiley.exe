// Win32 HWND and HDC values are opaque OS handles. No pointee is read by Rust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
use crate::desktop::wide;
use std::{path::Path, ptr::null_mut};
use windows_sys::Win32::Graphics::{Gdi::HDC, GdiPlus::*};
pub struct GraphicsToken(usize);
impl GraphicsToken {
    pub fn start() -> Self {
        unsafe {
            let mut t = 0;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                SuppressExternalCodecs: 1,
                ..Default::default()
            };
            GdiplusStartup(&mut t, &input, null_mut());
            Self(t)
        }
    }
}
impl Drop for GraphicsToken {
    fn drop(&mut self) {
        unsafe {
            if self.0 != 0 {
                GdiplusShutdown(self.0)
            }
        }
    }
}
pub struct Picture(*mut GpImage, u32, u32);
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0);
        }
    }
}
impl Picture {
    pub fn load(p: &Path, limit: u32) -> Option<Self> {
        unsafe {
            let mut image = null_mut();
            if GdipLoadImageFromFile(wide(p.to_str()?).as_ptr(), &mut image) != 0 {
                return None;
            }
            let mut pic = Self(image, 0, 0);
            GdipGetImageWidth(image, &mut pic.1);
            GdipGetImageHeight(image, &mut pic.2);
            if pic.1 == 0 || pic.2 == 0 || pic.1 as u64 * pic.2 as u64 > 100_000_000 {
                return None;
            }
            if limit > 0 && pic.1.max(pic.2) > limit {
                let scale = limit as f64 / pic.1.max(pic.2) as f64;
                let w = (pic.1 as f64 * scale).max(1.) as u32;
                let h = (pic.2 as f64 * scale).max(1.) as u32;
                let mut small = null_mut();
                if GdipGetImageThumbnail(image, w, h, &mut small, 0, null_mut()) == 0 {
                    return Some(Self(small, w, h));
                }
                return None;
            }
            Some(pic)
        }
    }
    pub fn draw(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let mut g = null_mut();
            if GdipCreateFromHDC(dc, &mut g) != 0 {
                return;
            }
            let scale = (w as f64 / self.1 as f64).max(h as f64 / self.2 as f64);
            let sw = (w as f64 / scale).round() as i32;
            let sh = (h as f64 / scale).round() as i32;
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
            GdipDrawImageRectRectI(
                g,
                self.0,
                x,
                y,
                w,
                h,
                (self.1 as i32 - sw) / 2,
                (self.2 as i32 - sh) / 2,
                sw,
                sh,
                UnitPixel,
                null(),
                0,
                null_mut(),
            );
            GdipDeleteGraphics(g);
        }
    }
}
use std::ptr::null;
use windows_sys::Win32::Graphics::Gdi::*;

/// Materialize the small bitmap once so scrolling never resamples through
/// the image decoder or keeps the source thumbnail file open.
pub struct Thumbnail(HBITMAP, i32, i32);
impl Thumbnail {
    pub fn load(p: &Path, limit: u32) -> Option<Self> {
        let img = Picture::load(p, limit)?;
        unsafe {
            let mut kind = 0;
            let mut bitmap = null_mut();
            if GdipGetImageType(img.0, &mut kind) != 0
                || kind != ImageTypeBitmap
                || GdipCreateHBITMAPFromBitmap(img.0.cast(), &mut bitmap, 0xff000000) != 0
            {
                return None;
            }
            Some(Self(bitmap, img.1 as i32, img.2 as i32))
        }
    }
    pub fn draw(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let scale = (w as f64 / self.1 as f64).max(h as f64 / self.2 as f64);
        let sw = ((w as f64 / scale).round() as i32).max(1);
        let sh = ((h as f64 / scale).round() as i32).max(1);
        self.blit(dc, x, y, w, h, (self.1 - sw) / 2, (self.2 - sh) / 2, sw, sh);
    }

    /// Fit the entire source in the inspector without changing its aspect ratio.
    pub fn draw_fit(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32) {
        if let Some((fw, fh)) = fit_dimensions(self.1, self.2, w, h) {
            self.blit(
                dc,
                x + (w - fw) / 2,
                y + (h - fh) / 2,
                fw,
                fh,
                0,
                0,
                self.1,
                self.2,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn blit(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32) {
        unsafe {
            let src = CreateCompatibleDC(dc);
            if src.is_null() {
                return;
            }
            let obj = SelectObject(src, self.0);
            let state = SaveDC(dc);
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            StretchBlt(dc, x, y, w, h, src, sx, sy, sw, sh, SRCCOPY);
            RestoreDC(dc, state);
            SelectObject(src, obj);
            DeleteDC(src);
        }
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

fn fit_dimensions(sw: i32, sh: i32, w: i32, h: i32) -> Option<(i32, i32)> {
    if sw <= 0 || sh <= 0 || w <= 0 || h <= 0 {
        return None;
    }
    let ratio = (w as f64 / sw as f64).min(h as f64 / sh as f64);
    Some((
        (sw as f64 * ratio).round().clamp(1., w as f64) as i32,
        (sh as f64 * ratio).round().clamp(1., h as f64) as i32,
    ))
}

#[cfg(test)]
mod fit_tests {
    use super::fit_dimensions;
    #[test]
    fn inspector_contains_wide_tall_and_square_sources() {
        assert_eq!(fit_dimensions(320, 200, 260, 78), Some((125, 78)));
        assert_eq!(fit_dimensions(1920, 1080, 260, 145), Some((258, 145)));
        assert_eq!(fit_dimensions(200, 320, 260, 80), Some((50, 80)));
        assert_eq!(fit_dimensions(100, 100, 260, 80), Some((80, 80)));
        assert_eq!(fit_dimensions(320, 200, 0, 80), None);
    }
}
