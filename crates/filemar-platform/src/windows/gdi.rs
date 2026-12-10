//! Converting GDI icons and bitmaps into RGBA images, and RGBA images into icons (tray).

use crate::types::Image;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    GetDIBits, GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Converts BGRA rows (Windows DIBs) to RGBA in place. `premultiplied`: undo premultiplied alpha.
fn bgra_to_rgba(pixels: &mut [u8], premultiplied: bool) {
    for p in pixels.as_chunks_mut::<4>().0.iter_mut() {
        p.swap(0, 2);
        if premultiplied && p[3] != 0 && p[3] != 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Bitmaps without an alpha channel arrive with alpha 0 everywhere: make them opaque.
fn fix_missing_alpha(pixels: &mut [u8]) {
    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    }
}

/// Deletes a GDI object on drop.
struct GdiObject(HGDIOBJ);

impl Drop for GdiObject {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the wrapper owns the object, and no device context has it selected.
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

fn bitmap_size(bitmap: HBITMAP) -> Option<(i32, i32)> {
    let mut bm = BITMAP::default();
    // SAFETY: `bm` is a `BITMAP` of the announced size; an invalid handle only makes the call fail.
    let got = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut bm).cast())) };
    (got != 0 && bm.bmWidth > 0 && bm.bmHeight > 0).then_some((bm.bmWidth, bm.bmHeight.abs()))
}

/// Top-down 32-bit BGRA pixels of a bitmap.
fn bitmap_bits(bitmap: HBITMAP, width: i32, height: i32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: the screen's device context, released below.
    let dc = unsafe { GetDC(None) };
    // SAFETY: `pixels` holds `height` rows of `width` 32-bit pixels, exactly what the header asks the call to write.
    let lines =
        unsafe { GetDIBits(dc, bitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) };
    // SAFETY: `dc` came from `GetDC(None)` above.
    unsafe { ReleaseDC(None, dc) };
    (lines == height).then_some(pixels)
}

/// Converts a bitmap (e.g. a shell thumbnail with premultiplied alpha) and deletes it.
pub(crate) fn take_bitmap(bitmap: HBITMAP, premultiplied: bool) -> Option<Image> {
    let _guard = GdiObject(bitmap.into());
    let (w, h) = bitmap_size(bitmap)?;
    let mut px = bitmap_bits(bitmap, w, h)?;
    fix_missing_alpha(&mut px);
    bgra_to_rgba(&mut px, premultiplied);
    Some(Image { width: w as u32, height: h as u32, rgba: px })
}

/// Converts an icon and destroys it.
pub(crate) fn take_icon(icon: HICON) -> Option<Image> {
    if icon.is_invalid() {
        return None;
    }
    let image = icon_image(icon);
    // SAFETY: the caller hands the icon over, and it is not used after this.
    unsafe {
        let _ = DestroyIcon(icon);
    }
    image
}

fn icon_image(icon: HICON) -> Option<Image> {
    let mut info = ICONINFO::default();
    // SAFETY: `info` is a valid out value; the two bitmaps it receives are deleted by the guards below.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let _color = GdiObject(info.hbmColor.into());
    let _mask = GdiObject(info.hbmMask.into());
    if info.hbmColor.is_invalid() {
        return None; // monochrome icon: not used for file types
    }
    let (w, h) = bitmap_size(info.hbmColor)?;
    let mut px = bitmap_bits(info.hbmColor, w, h)?;
    if px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        // Old-style icon without alpha: transparency comes from the AND mask (white = transparent).
        let mask = bitmap_bits(info.hbmMask, w, h)?;
        for (p, m) in px.as_chunks_mut::<4>().0.iter_mut().zip(mask.as_chunks::<4>().0.iter()) {
            p[3] = if m[0] == 0 { 255 } else { 0 };
        }
    }
    bgra_to_rgba(&mut px, false);
    Some(Image { width: w as u32, height: h as u32, rgba: px })
}

/// Creates an icon from an RGBA image (caller destroys it with `DestroyIcon`).
pub(crate) fn create_icon(image: &Image) -> Option<HICON> {
    // The DIB holds exactly `w * h` pixels: a buffer of another length would be read or written out of bounds.
    let pixels = (image.width as usize).checked_mul(image.height as usize)?;
    if pixels == 0 || image.rgba.len() != pixels.checked_mul(4)? {
        return None;
    }
    let (w, h) = (i32::try_from(image.width).ok()?, i32::try_from(image.height).ok()?);
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    // SAFETY: the header describes a 32-bit bitmap and `bits` is a valid out value; the section is deleted by the guard
    // below.
    let color = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    let _color = GdiObject(color.into());
    // SAFETY: the section holds `w * h` 32-bit pixels, which is `image.rgba.len()` bytes (checked above), and lives
    // until `_color` is dropped.
    let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), image.rgba.len()) };
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(image.rgba.as_chunks::<4>().0.iter()) {
        d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
    }
    // SAFETY: no pixel data is passed, so the call reads no memory.
    let mask = unsafe { CreateBitmap(w, h, 1, 1, None) };
    let _mask = GdiObject(mask.into());
    let icon_info = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() };
    // SAFETY: both bitmaps are alive; the icon gets its own copies of them.
    unsafe { CreateIconIndirect(&icon_info) }.ok()
}
