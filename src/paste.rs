//! Clipboard, and pictures as PNG files.

use crate::{paint::Image, store};
use std::{path::{Path, PathBuf}, time::{Duration, SystemTime}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::HBITMAP, Imaging::*},
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        System::{Com::*, DataExchange::*, Memory::*, Ole::*, SystemInformation::GetLocalTime},
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::*,
};

pub enum Clip {
    Text(String),
    Files(Vec<String>),
    /// A picture that is now a file.
    Picture(PathBuf),
    Nothing,
}

struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Another program may hold the clipboard for a moment.
fn open(w: HWND) -> Option<Open> {
    for _ in 0..10 {
        if unsafe { OpenClipboard(Some(w)) }.is_ok() {
            return Some(Open);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = HGLOBAL(GetClipboardData(format).ok()?.0);
        let p = GlobalLock(h) as *const u8;
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p, GlobalSize(h)).to_vec();
        let _ = GlobalUnlock(h);
        Some(v)
    }
}

pub fn files(d: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(d, u32::MAX, None))
            .map(|i| {
                let mut b = vec![0; DragQueryFileW(d, i, None) as usize + 1];
                let n = DragQueryFileW(d, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..n])
            })
            .collect()
    }
}

/// Text first, then copied files, then a picture. `Err`: what to tell the user.
pub fn get(w: HWND) -> std::result::Result<Clip, &'static str> {
    unsafe {
        let _open = open(w).ok_or("The clipboard is in use by another program. Try again.")?;
        if let Some(b) = bytes(CF_UNICODETEXT.0 as u32) {
            let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            return Ok(Clip::Text(String::from_utf16_lossy(&u)));
        }
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            return Ok(Clip::Files(files(HDROP(h.0))));
        }
        const FAIL: &str = "The picture could not be saved.";
        if let Some(png) = bytes(RegisterClipboardFormatW(w!("PNG"))).filter(|b| b.starts_with(b"\x89PNG")) {
            let p = new_file();
            // The memory block can be larger than the picture. Everything after the last chunk is rubbish.
            let end = png.windows(8).position(|w| w == b"IEND\xaeB`\x82").map_or(png.len(), |i| i + 8);
            std::fs::write(&p, &png[..end]).map_err(|_| FAIL)?;
            return Ok(Clip::Picture(p));
        }
        if let Ok(h) = GetClipboardData(CF_BITMAP.0 as u32) {
            let p = new_file();
            let f = wic().map_err(|_| FAIL)?;
            let b = f.CreateBitmapFromHBITMAP(HBITMAP(h.0), Default::default(), WICBitmapIgnoreAlpha).map_err(|_| FAIL)?;
            encode(&f, &b.into(), &p).map_err(|_| FAIL)?;
            return Ok(Clip::Picture(p));
        }
        Ok(Clip::Nothing)
    }
}

pub fn put(w: HWND, t: &str) -> bool {
    unsafe {
        let Some(_open) = open(w) else { return false };
        let u: Vec<u16> = t.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) else { return false };
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            return false;
        }
        p.copy_from_nonoverlapping(u.as_ptr(), u.len());
        let _ = GlobalUnlock(h);
        EmptyClipboard().is_ok() && SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0))).is_ok()
    }
}

fn dir() -> PathBuf {
    let d = store::folder().join("pasted");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Name from the date and time, for example `1227-111502.png`.
fn new_file() -> PathBuf {
    let t = unsafe { GetLocalTime() };
    let name = format!("{:02}{:02}-{:02}{:02}{:02}", t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let d = dir();
    (0..).map(|i| d.join(if i == 0 { format!("{name}.png") } else { format!("{name}-{i}.png") })).find(|p| !p.exists()).unwrap()
}

/// Deletes pasted pictures that are older than 7 days.
pub fn tidy() {
    let old = SystemTime::now() - Duration::from_secs(7 * 24 * 3600);
    for f in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        if f.path().extension().is_some_and(|e| e == "png") && f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

pub fn is_picture(p: &str) -> bool {
    let p = p.to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"].iter().any(|e| p.ends_with(e))
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

unsafe fn encode(f: &IWICImagingFactory, from: &IWICBitmapSource, to: &Path) -> Result<()> {
    unsafe {
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(to), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_FAIL)?;
        frame.Initialize(None)?;
        frame.WriteSource(from, std::ptr::null())?;
        frame.Commit()?;
        e.Commit()
    }
}

/// Saves a drawn picture (0xRRGGBB) as PNG.
#[cfg(any(test, feature = "drive"))]
pub fn save_png(to: &Path, w: i32, h: i32, px: &[u32]) -> Result<()> {
    unsafe {
        let f = wic()?;
        let raw = std::slice::from_raw_parts(px.as_ptr().cast(), px.len() * 4);
        let b = f.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppBGR, w as u32 * 4, raw)?;
        encode(&f, &b.into(), to)
    }
}

/// Small version of a picture file that fits into `w` x `h`.
pub fn thumb(path: &Path, w: i32, h: i32) -> Result<Image> {
    unsafe {
        let f = wic()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = d.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (w as f32 / iw as f32).min(h as f32 / ih as f32).min(1.0);
        let (tw, th) = (((iw as f32 * k) as u32).max(1), ((ih as f32 * k) as u32).max(1));
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u32; (tw * th) as usize];
        c.CopyPixels(std::ptr::null(), tw * 4, std::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4))?;
        Ok(Image { w: tw as i32, h: th as i32, px })
    }
}

/// A path as an argument: in quotes if it needs them.
pub fn path_text(p: &str) -> String {
    if p.contains([' ', '\'', '&', '(', ')', ';', ',']) { format!("\"{p}\"") } else { p.into() }
}

const _: u32 = FILE_ATTRIBUTE_NORMAL.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_there_and_back() {
        let p = std::env::temp_dir().join(format!("swishell-test-{}.png", std::process::id()));
        let px: Vec<u32> = (0..64 * 32).map(|i| if i % 64 < 32 { 0xFF0000 } else { 0x0000FF }).collect();
        save_png(&p, 64, 32, &px).unwrap();
        let t = thumb(&p, 16, 16).unwrap();
        assert_eq!((t.w, t.h, t.px[0], t.px[15]), (16, 8, 0xFFFF0000, 0xFF0000FF));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(path_text("C:\\a b.png"), "\"C:\\a b.png\"");
    }
}
