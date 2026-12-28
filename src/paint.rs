//! Drawing with the processor: a picture in memory, letters from DirectWrite, one copy to the window.

use std::{collections::HashMap, mem::ManuallyDrop, path::PathBuf, ptr::null_mut, rc::Rc};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{DirectWrite::*, Gdi::*},
    },
    core::*,
};

/// 0xRRGGBB
pub type Rgb = u32;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn r(&self) -> i32 {
        self.x + self.w
    }
    pub fn b(&self) -> i32 {
        self.y + self.h
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.r() && y >= self.y && y < self.b()
    }
    pub fn inset(&self, d: i32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }
    pub fn and(&self, o: Rect) -> Self {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Self::new(x, y, (self.r().min(o.r()) - x).max(0), (self.b().min(o.b()) - y).max(0))
    }
}

/// `a` goes from 0 (all `d`) to 256 (all `s`).
#[inline]
pub fn mix(d: Rgb, s: Rgb, a: u32) -> Rgb {
    let i = 256 - a;
    (((d & 0xff00ff) * i + (s & 0xff00ff) * a) >> 8 & 0xff00ff) | (((d & 0xff00) * i + (s & 0xff00) * a) >> 8 & 0xff00)
}

/// A picture with its own colours, already multiplied by its alpha (0xAARRGGBB).
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub clip: Rect,
    dc: HDC,
    bmp: HBITMAP,
    px: *mut u32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bmp = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut px, None, 0).expect("no memory for the window picture");
            SelectObject(dc, bmp.into());
            Self { w, h, clip: Rect::new(0, 0, w, h), dc, bmp, px: px.cast() }
        }
    }

    pub fn px(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
    }

    pub fn show(&self, to: HDC) {
        unsafe {
            let _ = BitBlt(to, 0, 0, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY);
        }
    }

    /// Runs `f` with drawing limited to `r`.
    pub fn within<T>(&mut self, r: Rect, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = self.clip;
        self.clip = old.and(r);
        let out = f(self);
        self.clip = old;
        out
    }

    pub fn fill(&mut self, r: Rect, c: Rgb) {
        let r = r.and(self.clip);
        let w = self.w;
        for y in r.y..r.b() {
            let at = (y * w + r.x) as usize;
            self.px()[at..at + r.w as usize].fill(c);
        }
    }

    #[inline]
    fn dot(&mut self, x: i32, y: i32, c: Rgb, a: u32) {
        if a > 0 && self.clip.has(x, y) {
            let at = (y * self.w + x) as usize;
            let p = &mut self.px()[at];
            *p = mix(*p, c, a);
        }
    }

    /// Lays `c` over everything in `r`, for tints and selections.
    pub fn tint(&mut self, r: Rect, c: Rgb, a: u32) {
        let r = r.and(self.clip);
        let w = self.w;
        for y in r.y..r.b() {
            let at = (y * w + r.x) as usize;
            for p in &mut self.px()[at..at + r.w as usize] {
                *p = mix(*p, c, a);
            }
        }
    }

    /// Filled box with round corners.
    pub fn round(&mut self, r: Rect, rad: i32, c: Rgb) {
        self.ring(r, rad, r.w.max(r.h), c);
    }

    /// Border of a box with round corners, `t` thick, drawn inside `r`.
    pub fn ring(&mut self, r: Rect, rad: i32, t: i32, c: Rgb) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0);
        let full = t * 2 >= r.w || t * 2 >= r.h;
        if full {
            self.fill(Rect::new(r.x + rad, r.y, r.w - 2 * rad, r.h), c);
            self.fill(Rect::new(r.x, r.y + rad, rad, r.h - 2 * rad), c);
            self.fill(Rect::new(r.r() - rad, r.y + rad, rad, r.h - 2 * rad), c);
        } else {
            self.fill(Rect::new(r.x + rad, r.y, r.w - 2 * rad, t), c);
            self.fill(Rect::new(r.x + rad, r.b() - t, r.w - 2 * rad, t), c);
            self.fill(Rect::new(r.x, r.y + rad, t, r.h - 2 * rad), c);
            self.fill(Rect::new(r.r() - t, r.y + rad, t, r.h - 2 * rad), c);
        }
        let cover = |rad: f32, d: f32| (rad + 0.5 - d).clamp(0.0, 1.0);
        for y in 0..rad {
            for x in 0..rad {
                let (dx, dy) = ((rad - x) as f32 - 0.5, (rad - y) as f32 - 0.5);
                let d = (dx * dx + dy * dy).sqrt();
                let mut a = cover(rad as f32, d);
                if !full {
                    a -= cover((rad - t) as f32, d);
                }
                let a = (a * 256.0) as u32;
                for (px, py) in [(r.x + x, r.y + y), (r.r() - 1 - x, r.y + y), (r.x + x, r.b() - 1 - y), (r.r() - 1 - x, r.b() - 1 - y)] {
                    self.dot(px, py, c, a);
                }
            }
        }
    }

    /// Soft shadow around a box that floats, `far` pixels wide. `a` is its strength right at the edge.
    pub fn shadow(&mut self, r: Rect, rad: i32, far: i32, a: f32) {
        let low = far / 4;
        for y in r.y - far + low..r.b() + far + low {
            for x in r.x - far..r.r() + far {
                if r.inset(1).has(x, y) {
                    continue;
                }
                let dx = (r.x + rad - x).max(x - r.r() + rad + 1).max(0) as f32;
                let dy = (r.y + low + rad - y).max(y - r.b() - low + rad + 1).max(0) as f32;
                let d = ((dx * dx + dy * dy).sqrt() - rad as f32).max(0.0) / far as f32;
                let k = (1.0 - d).max(0.0);
                self.dot(x, y, 0, (k * k * a) as u32);
            }
        }
    }

    /// Mouse pointer, for films of the window.
    #[cfg(feature = "drive")]
    pub fn pointer(&mut self, x: i32, y: i32, size: i32) {
        use windows::Win32::UI::WindowsAndMessaging::*;
        if x < 0 {
            return;
        }
        unsafe {
            let Ok(c) = LoadCursorW(None, IDC_ARROW) else { return };
            let _ = DrawIconEx(self.dc, x, y, HICON(c.0), size, size, 0, None, DI_NORMAL);
            let _ = GdiFlush();
        }
    }

    /// The icon of the program.
    pub fn logo(&mut self, x: i32, y: i32, size: i32) {
        use windows::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
        let c = self.clip;
        unsafe {
            let Ok(i) = GetModuleHandleW(None).and_then(|m| LoadImageW(Some(m.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_SHARED)) else { return };
            let area = CreateRectRgn(c.x, c.y, c.r(), c.b());
            SelectClipRgn(self.dc, Some(area));
            let _ = DrawIconEx(self.dc, x, y, HICON(i.0), size, size, 0, None, DI_NORMAL);
            SelectClipRgn(self.dc, None);
            let _ = DeleteObject(area.into());
            // The pixels are written to directly from here on.
            let _ = GdiFlush();
        }
    }

    pub fn image(&mut self, x: i32, y: i32, im: &Image) {
        for v in 0..im.h {
            for u in 0..im.w {
                if self.clip.has(x + u, y + v) {
                    let s = im.px[(v * im.w + u) as usize];
                    let at = ((y + v) * self.w + x + u) as usize;
                    let p = &mut self.px()[at];
                    *p = over(*p, s);
                }
            }
        }
    }

    fn glyph(&mut self, x: i32, y: i32, g: &Glyph, c: Rgb) {
        let r = Rect::new(x + g.x, y + g.y, g.w, g.h);
        let v = r.and(self.clip);
        let w = self.w;
        // Text that is scrolled out of its field stands completely beside the visible part.
        if v.w <= 0 {
            return;
        }
        for yy in v.y..v.b() {
            let from = ((yy - r.y) * g.w + v.x - r.x) as usize;
            let to = (yy * w + v.x) as usize;
            let row = &mut self.px()[to..to + v.w as usize];
            if let Some(own) = &g.own {
                for (p, s) in row.iter_mut().zip(&own[from..]) {
                    *p = over(*p, *s);
                }
            } else {
                for (p, a) in row.iter_mut().zip(&g.a[from..]) {
                    if *a > 0 {
                        *p = mix(*p, c, *a as u32 + 1);
                    }
                }
            }
        }
    }
}

/// `s` is already multiplied by its alpha.
#[inline]
fn over(d: u32, s: u32) -> u32 {
    let i = 256 - (s >> 24) - (s >> 31);
    (((d & 0xff00ff) * i >> 8) & 0xff00ff).wrapping_add(s & 0xff00ff) | (((d & 0xff00) * i >> 8) & 0xff00).wrapping_add(s & 0xff00)
}

struct Glyph {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    a: Vec<u8>,
    own: Option<Vec<u32>>,
}

/// Which font to draw with. The four `Mono` styles are Hack or the font from the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Font {
    Mono = 0,
    Bold = 1,
    Italic = 2,
    BoldItalic = 3,
    Ui = 4,
    Icon = 5,
    /// `Ui`, semibold: titles and names of groups.
    Strong = 14,
}

// ponytail: fixed list of Windows fonts for signs that Hack lacks; ask DirectWrite's own fallback if a script is missing.
const SYMBOL: usize = 6;
const EMOJI: usize = 7;
const WINDOWS: [&str; 11] = ["SegUIVar.ttf", "SegoeIcons.ttf", "seguisym.ttf", "seguiemj.ttf", "segoeui.ttf", "msyh.ttc", "malgun.ttf", "Nirmala.ttc", "LeelawUI.ttf", "CascadiaMono.ttf", "seguisb.ttf"];

struct Face {
    face: Option<IDWriteFontFace>,
    em: f32,
    ascent: f32,
    descent: f32,
}

type Key = (u8, u16, u16, u8);

pub struct Fonts {
    dw: IDWriteFactory2,
    files: Vec<PathBuf>,
    faces: Vec<Option<Rc<Face>>>,
    chars: HashMap<(u8, char), (u8, u16)>,
    glyphs: HashMap<Key, Rc<Glyph>>,
    curve: [u8; 256],
    /// Pixels per 96-dpi pixel.
    pub scale: f32,
    /// Text size in 96-dpi pixels, before scaling.
    pub size: f32,
    /// Factor for the height of a line, and the font from the settings.
    tall: f32,
    family: String,
    /// Width, height and baseline of one character cell, in pixels.
    pub cw: i32,
    pub ch: i32,
    pub base: i32,
    pub missing_font: bool,
}

impl Fonts {
    pub fn new(dir: PathBuf, family: &str, size: f32, scale: f32) -> Result<Self> {
        let dw: IDWriteFactory2 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let win = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("Fonts");
        let mut files: Vec<PathBuf> = ["Regular", "Bold", "Italic", "BoldItalic"].iter().map(|s| dir.join(format!("Hack-{s}.ttf"))).collect();
        files.extend(WINDOWS.iter().map(|f| win.join(f)));
        // Light text on black looks thin with plain blending, so lift the middle tones a little.
        let curve = std::array::from_fn(|i| (255.0 * (i as f32 / 255.0).powf(0.82)).round() as u8);
        let mut f = Self { dw, faces: vec![None; files.len()], files, chars: HashMap::new(), glyphs: HashMap::new(), curve, scale, size, tall: 1.0, family: String::new(), cw: 8, ch: 18, base: 13, missing_font: false };
        f.look(family, 1.0);
        Ok(f)
    }

    /// Takes another font for the text, and another line height.
    pub fn look(&mut self, family: &str, tall: f32) {
        if family != self.family {
            self.family = family.into();
            self.faces[..4].fill(None);
            self.chars.clear();
            self.glyphs.clear();
            self.missing_font = !family.is_empty() && !family.eq_ignore_ascii_case("hack") && !self.use_family(family);
            if self.face(0).face.is_none() {
                // Swishell's own copy of Hack is gone.
                self.use_family("Consolas");
            }
        }
        self.tall = tall;
        self.measure();
    }

    /// Names of all fixed-width fonts of this PC, and Hack, which comes with Swishell.
    pub fn families(&self) -> Vec<String> {
        let mut out = vec!["Hack".to_string()];
        unsafe {
            let mut all = None;
            let _ = self.dw.GetSystemFontCollection(&mut all, false);
            let Some(all) = all else { return out };
            for i in 0..all.GetFontFamilyCount() {
                let name = || -> Result<Option<String>> {
                    let f = all.GetFontFamily(i)?;
                    let font: IDWriteFont1 = f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.cast()?;
                    if !font.IsMonospacedFont().as_bool() || font.IsSymbolFont().as_bool() {
                        return Ok(None);
                    }
                    let n = f.GetFamilyNames()?;
                    let (mut at, mut found) = (0, BOOL(0));
                    n.FindLocaleName(w!("en-us"), &mut at, &mut found)?;
                    let at = if found.as_bool() { at } else { 0 };
                    let mut b = vec![0u16; n.GetStringLength(at)? as usize + 1];
                    n.GetString(at, &mut b)?;
                    Ok(Some(String::from_utf16_lossy(&b[..b.len() - 1])))
                };
                out.extend(name().ok().flatten().filter(|n| n != "Hack"));
            }
        }
        out[1..].sort();
        out
    }

    /// An installed font.
    fn installed(&self, family: &str) -> Option<IDWriteFontFamily> {
        unsafe {
            let mut all = None;
            self.dw.GetSystemFontCollection(&mut all, false).ok()?;
            let all = all?;
            let (mut at, mut found) = (0, BOOL(0));
            all.FindFamilyName(&HSTRING::from(family), &mut at, &mut found).ok()?;
            if found.as_bool() { all.GetFontFamily(at).ok() } else { None }
        }
    }

    /// Takes the four text styles from an installed font.
    fn use_family(&mut self, family: &str) -> bool {
        unsafe {
            let Some(fam) = self.installed(family) else { return false };
            for (i, (w, s)) in [(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL), (DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL), (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_ITALIC), (DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_ITALIC)].into_iter().enumerate() {
                let Ok(face) = fam.GetFirstMatchingFont(w, DWRITE_FONT_STRETCH_NORMAL, s).and_then(|f| f.CreateFontFace()) else { return false };
                self.faces[i] = Some(Rc::new(Face::new(Some(face))));
            }
            true
        }
    }

    pub fn set(&mut self, size: f32, scale: f32) {
        if (size, scale) != (self.size, self.scale) {
            (self.size, self.scale) = (size, scale);
            self.glyphs.clear();
            self.measure();
        }
    }

    fn measure(&mut self) {
        let em = self.size * self.scale;
        let f = self.face(0);
        self.cw = (self.advance(0, '0', em).round() as i32).max(1);
        self.ch = ((em * 1.25 * self.tall).round() as i32).max(1);
        self.base = ((self.ch as f32 - (f.ascent + f.descent) * em) / 2.0 + f.ascent * em).round() as i32;
    }

    /// 96-dpi pixels to real pixels.
    pub fn s(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn face(&mut self, i: usize) -> Rc<Face> {
        if let Some(f) = &self.faces[i] {
            return f.clone();
        }
        // The semibold of the variable font only comes from the list of installed fonts. Windows 10 has the older file.
        let own = if i == Font::Strong as usize { self.installed("Segoe UI Variable Text").and_then(|f| unsafe { f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).and_then(|f| f.CreateFontFace()) }.ok()) } else { None };
        let face = own.map_or_else(|| unsafe {
            self.dw.CreateFontFileReference(&HSTRING::from(self.files[i].as_path()), None).and_then(|file| {
                let kind = if self.files[i].extension().is_some_and(|e| e == "ttc") { DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION } else { DWRITE_FONT_FACE_TYPE_TRUETYPE };
                self.dw.CreateFontFace(kind, &[Some(file)], 0, DWRITE_FONT_SIMULATIONS_NONE)
            })
        }, Ok);
        let f = Rc::new(Face::new(face.ok()));
        self.faces[i] = Some(f.clone());
        f
    }

    /// Font and glyph number for a character. Falls back to Windows' fonts for signs the wanted font lacks.
    fn find(&mut self, font: usize, c: char) -> (u8, u16) {
        if let Some(v) = self.chars.get(&(font as u8, c)) {
            return *v;
        }
        let emoji = matches!(c as u32, 0x1F000..=0x1FAFF | 0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55);
        let mut out = (font as u8, 0);
        let order: Vec<usize> = if emoji && font != Font::Icon as usize { vec![EMOJI, font] } else { vec![font] };
        for i in order.into_iter().chain(SYMBOL..self.files.len()) {
            let g = self.face(i).index(c);
            if g != 0 {
                out = (i as u8, g);
                break;
            }
        }
        self.chars.insert((font as u8, c), out);
        out
    }

    fn advance(&mut self, font: usize, c: char, em: f32) -> f32 {
        let (i, g) = self.find(font, c);
        self.face(i as usize).advance(g) * em
    }

    fn glyph(&mut self, i: u8, g: u16, em: f32, part: u8) -> Rc<Glyph> {
        let key = (i, g, (em * 8.0) as u16, part);
        if let Some(v) = self.glyphs.get(&key) {
            return v.clone();
        }
        let face = self.face(i as usize);
        let v = Rc::new(unsafe { self.raster(&face, g, em, part as f32 / 4.0, i as usize == EMOJI) });
        self.glyphs.insert(key, v.clone());
        v
    }

    unsafe fn mask(&self, run: &DWRITE_GLYPH_RUN, x: f32) -> Option<(Rect, Vec<u8>)> {
        unsafe {
            let a = self.dw.CreateGlyphRunAnalysis(run, None, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_MEASURING_MODE_NATURAL, DWRITE_GRID_FIT_MODE_ENABLED, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, x, 0.0).ok()?;
            let b = a.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1).ok()?;
            let r = Rect::new(b.left, b.top, b.right - b.left, b.bottom - b.top);
            if r.w <= 0 || r.h <= 0 {
                return None;
            }
            let mut v = vec![0; (r.w * r.h) as usize];
            a.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &b, &mut v).ok()?;
            Some((r, v))
        }
    }

    unsafe fn raster(&self, face: &Face, g: u16, em: f32, x: f32, colour: bool) -> Glyph {
        let none = Glyph { x: 0, y: 0, w: 0, h: 0, a: vec![], own: None };
        let Some(ff) = &face.face else { return none };
        let mut run = DWRITE_GLYPH_RUN { fontFace: ManuallyDrop::new(Some(ff.clone())), fontEmSize: em, glyphCount: 1, glyphIndices: &g, ..Default::default() };
        let out = unsafe {
            let layers = if colour { self.dw.TranslateColorGlyphRun(0.0, 0.0, &run, None, DWRITE_MEASURING_MODE_NATURAL, None, 0).ok() } else { None };
            match layers {
                Some(l) => {
                    let mut parts = vec![];
                    while l.MoveNext().is_ok_and(|b| b.as_bool()) {
                        let Ok(p) = l.GetCurrentRun() else { break };
                        if let Some(m) = self.mask(&(*p).glyphRun, (*p).baselineOriginX) {
                            parts.push((m.0, m.1, (*p).runColor));
                        }
                    }
                    let (x0, y0) = (parts.iter().map(|p| p.0.x).min().unwrap_or(0), parts.iter().map(|p| p.0.y).min().unwrap_or(0));
                    let (w, h) = (parts.iter().map(|p| p.0.r()).max().unwrap_or(0) - x0, parts.iter().map(|p| p.0.b()).max().unwrap_or(0) - y0);
                    let mut own = vec![0u32; (w * h) as usize];
                    for (r, m, c) in parts {
                        for (n, a) in m.iter().enumerate() {
                            let k = *a as f32 / 255.0 * c.a;
                            let one = |v: f32| (v * k * 255.0).round() as u32;
                            let s = ((k * 255.0).round() as u32) << 24 | one(c.r) << 16 | one(c.g) << 8 | one(c.b);
                            let at = ((r.y - y0 + n as i32 / r.w) * w + r.x - x0 + n as i32 % r.w) as usize;
                            let i = 256 - (s >> 24) - (s >> 31);
                            own[at] = s.wrapping_add(((own[at] >> 24) * i >> 8) << 24).wrapping_add((own[at] & 0xff00ff) * i >> 8 & 0xff00ff).wrapping_add((own[at] & 0xff00) * i >> 8 & 0xff00);
                        }
                    }
                    Glyph { x: x0, y: y0, w, h, a: vec![], own: Some(own) }
                }
                None => match self.mask(&run, x) {
                    Some((r, mut a)) => {
                        a.iter_mut().for_each(|v| *v = self.curve[*v as usize]);
                        Glyph { x: r.x, y: r.y, w: r.w, h: r.h, a, own: None }
                    }
                    None => none,
                },
            }
        };
        unsafe { ManuallyDrop::drop(&mut run.fontFace) };
        out
    }

    /// Draws one character into `cells` cells of the text grid. `y` is the top of the row.
    pub fn cell(&mut self, cv: &mut Canvas, font: Font, c: char, x: i32, y: i32, cells: i32, colour: Rgb) {
        let em = self.size * self.scale;
        if boxes(cv, x, y, self.cw, self.ch, self.s(1.0).max(1), c, colour) {
            return;
        }
        let (i, g) = self.find(font as usize, c);
        let (mut e, mut dx) = (em, 0);
        if i > 3 {
            // A sign from another font: fit it into its cells and centre it.
            let (room, wide) = ((cells * self.cw) as f32, self.face(i as usize).advance(g) * em);
            if wide > room * 1.15 {
                e = em * (room * 1.15 / wide).max(0.72);
            }
            dx = ((room - self.face(i as usize).advance(g) * e) / 2.0).round() as i32;
        }
        let gl = self.glyph(i, g, e, 0);
        if cells == 0 {
            // An accent of its own. Fonts disagree on where it starts, so its ink goes to the middle of the letter.
            dx = (self.cw - gl.w) / 2 - gl.x;
        }
        cv.glyph(x + dx, y + self.base, &gl, colour);
    }

    /// Draws text with its natural widths. `y` is the baseline. Returns where it ends.
    pub fn text(&mut self, cv: &mut Canvas, font: Font, size: f32, x: f32, y: i32, t: &str, colour: Rgb) -> f32 {
        let em = size * self.scale;
        let mut x = x;
        for c in t.chars() {
            let (i, g) = self.find(font as usize, c);
            let q = (x * 4.0).round() as i32;
            let gl = self.glyph(i, g, em, q.rem_euclid(4) as u8);
            cv.glyph(q.div_euclid(4), y, &gl, colour);
            x += self.face(i as usize).advance(g) * em;
        }
        x
    }

    pub fn width(&mut self, font: Font, size: f32, t: &str) -> f32 {
        let em = size * self.scale;
        t.chars().map(|c| self.advance(font as usize, c, em)).sum()
    }

    /// Shortens `t` with an ellipsis until it fits into `room` pixels.
    pub fn fit(&mut self, font: Font, size: f32, t: &str, room: f32) -> String {
        if self.width(font, size, t) <= room {
            return t.into();
        }
        let mut left = room - self.width(font, size, "…");
        let mut out: String = t.chars().take_while(|c| { left -= self.advance(font as usize, *c, size * self.scale); left >= 0.0 }).collect();
        out.truncate(out.trim_end().len());
        out + "…"
    }

    /// Baseline that centres capital letters in a box from `y` with height `h`.
    pub fn mid(&mut self, font: Font, size: f32, y: i32, h: i32) -> i32 {
        let f = self.face(font as usize);
        let em = size * self.scale;
        if font == Font::Icon {
            return y + (h as f32 / 2.0 + em * (f.ascent - f.descent) / 2.0).round() as i32;
        }
        y + (h as f32 / 2.0 + em * 0.36).round() as i32
    }

    pub fn icon(&mut self, cv: &mut Canvas, c: char, size: f32, r: Rect, colour: Rgb) {
        let y = self.mid(Font::Icon, size, r.y, r.h);
        let x = r.x as f32 + (r.w as f32 - size * self.scale) / 2.0;
        self.text(cv, Font::Icon, size, x.round(), y, &c.to_string(), colour);
    }
}

impl Face {
    fn new(face: Option<IDWriteFontFace>) -> Self {
        let mut m = DWRITE_FONT_METRICS::default();
        if let Some(f) = &face {
            unsafe { f.GetMetrics(&mut m) };
        }
        let em = (m.designUnitsPerEm as f32).max(1.0);
        Self { face, em, ascent: m.ascent as f32 / em, descent: m.descent as f32 / em }
    }
    fn index(&self, c: char) -> u16 {
        let mut g = 0;
        if let Some(f) = &self.face {
            let _ = unsafe { f.GetGlyphIndices(&(c as u32), 1, &mut g) };
        }
        g
    }
    fn advance(&self, g: u16) -> f32 {
        let mut m = DWRITE_GLYPH_METRICS::default();
        if let Some(f) = &self.face {
            let _ = unsafe { f.GetDesignGlyphMetrics(&g, 1, &mut m, false) };
        }
        m.advanceWidth as f32 / self.em
    }
}

/// Arms of the signs from U+2500: up, right, down, left. 0 = none, 1 = thin, 2 = thick, 3 = double.
const ARMS: &[u8; 512] = b"\
0101020210102020010102021010202001010202101020200110021001200220\
0011001200210022110012002100220010011002200120021110121021101120\
2120221012202220101110122011102120212012102220220111011202110212\
0121012202210222110111021201120221012102220122021111111212111212\
2111112121212112221111221221221212222122222122220101020210102020\
0303303003100130033000130031003313003100330010033001300313103130\
3330101330313033031301310333130331013303131331313333011000111001\
1100000000000000000110000100001000022000020000200201102001022010";

/// Lines and blocks are drawn by hand, so that they join from cell to cell. Returns false for other characters.
fn boxes(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, t: i32, c: char, col: Rgb) -> bool {
    let n = c as u32;
    let eighth = |v: i32, k: u32| (v * k as i32 + 4) / 8;
    match n {
        // Dashed and diagonal lines come from the font.
        0x2504..=0x250B | 0x254C..=0x254F | 0x2571..=0x2573 => return false,
        0x256D..=0x2570 => arc(cv, x, y, w, h, t, n == 0x256D || n == 0x2570, n < 0x256F, col),
        0x2500..=0x257F => {
            let at = (n - 0x2500) as usize * 4;
            let arm = |k: usize| ARMS[at + k % 4] - b'0';
            let (mx, my) = (x + w / 2, y + h / 2);
            // A stroke from the middle to the edge. `side` shifts it sideways, `start` along its way.
            let mut bar = |k: usize, side: i32, start: i32, th: i32| {
                let lo = th / 2;
                cv.fill(
                    match k {
                        0 => Rect::new(mx + side - lo, y, th, my - start - y),
                        1 => Rect::new(mx + start, my + side - lo, x + w - mx - start, th),
                        2 => Rect::new(mx + side - lo, my + start, th, y + h - my - start),
                        _ => Rect::new(x, my + side - lo, mx - start - x, th),
                    },
                    col,
                )
            };
            for k in 0..4 {
                // `p` lies on the negative side (left or up) of this arm, `q` on the positive side.
                let (p, q) = if k % 2 == 0 { (arm(3), arm(1)) } else { (arm(0), arm(2)) };
                let th = |v: u8| if v == 2 { t * 2 + t / 2 } else { t };
                // The far edge of a stroke differs by a pixel depending on its direction.
                let past = |v: i32| if k == 1 || k == 2 { -(v / 2) } else { -(v - v / 2) };
                match arm(k) {
                    0 => {}
                    3 => {
                        for (side, a, b) in [(-t, p, q), (t, q, p)] {
                            let start = match (a, b) { (3, _) => t + past(t), (0, 3) => -t + past(t), _ => past(t) };
                            bar(k, side, start, t);
                        }
                    }
                    v => {
                        let start = if p != 3 && q != 3 { past(th(p.max(q).max(v))) } else if arm(k + 2) > 0 { 0 } else if p > 0 && q > 0 { t + past(t) } else { -t + past(t) };
                        bar(k, 0, start, th(v));
                    }
                }
            }
        }
        0x2580 => cv.fill(Rect::new(x, y, w, h / 2), col),
        0x2581..=0x2588 => { let k = eighth(h, n - 0x2580); cv.fill(Rect::new(x, y + h - k, w, k), col) }
        0x2589..=0x258F => cv.fill(Rect::new(x, y, eighth(w, 0x2590 - n), h), col),
        0x2590 => cv.fill(Rect::new(x + w / 2, y, w - w / 2, h), col),
        0x2591..=0x2593 => cv.tint(Rect::new(x, y, w, h), col, (n - 0x2590) * 64),
        0x2594 => cv.fill(Rect::new(x, y, w, eighth(h, 1).max(1)), col),
        0x2595 => { let k = eighth(w, 1).max(1); cv.fill(Rect::new(x + w - k, y, k, h), col) }
        0x2596..=0x259F => {
            // Quarters: 1 = top left, 2 = top right, 4 = bottom left, 8 = bottom right.
            let q = [4u8, 8, 1, 13, 9, 7, 11, 2, 6, 14][(n - 0x2596) as usize];
            let (a, b) = (w / 2, h / 2);
            for (bit, r) in [(1, Rect::new(x, y, a, b)), (2, Rect::new(x + a, y, w - a, b)), (4, Rect::new(x, y + b, a, h - b)), (8, Rect::new(x + a, y + b, w - a, h - b))] {
                if q & bit != 0 {
                    cv.fill(r, col);
                }
            }
        }
        _ => return false,
    }
    true
}

/// Round corner of a frame, with its straight ends.
fn arc(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, t: i32, right: bool, down: bool, col: Rgb) {
    let r = (w.min(h) / 2) as f32;
    let mid = |v: i32| (v - t / 2) as f32 + t as f32 / 2.0;
    let (sx, sy) = (mid(x + w / 2), mid(y + h / 2));
    let (ox, oy) = (if right { sx + r } else { sx - r }, if down { sy + r } else { sy - r });
    for py in y..y + h {
        for px in x..x + w {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let (bend_x, bend_y) = (if right { fx < ox } else { fx > ox }, if down { fy < oy } else { fy > oy });
            let d = match (bend_x, bend_y) {
                (true, true) => ((fx - ox).hypot(fy - oy) - r).abs(),
                (false, true) => (fy - sy).abs(),
                (true, false) => (fx - sx).abs(),
                _ => continue,
            };
            cv.dot(px, py, col, ((t as f32 / 2.0 + 0.5 - d).clamp(0.0, 1.0) * 256.0) as u32);
        }
    }
}

/// The window's own picture is only drawn with this module, so the window handle is needed just here.
pub fn repaint(w: HWND) {
    // Before the window exists, "no window" would mean every window on the screen.
    if !w.is_invalid() {
        let _ = unsafe { InvalidateRect(Some(w), None, false) };
    }
}
