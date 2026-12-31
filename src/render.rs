// Render the exact UTF-8 line with OpenType shaping before sending any pixels.
// Both graphics protocols share the same antialiased mask and glyph positions.
use ab_glyph_rasterizer::{point, Point, Rasterizer};
use base64::{engine::general_purpose::STANDARD, Engine};
use rustybuzz::{
    ttf_parser::{GlyphId, OutlineBuilder},
    Direction, Face, UnicodeBuffer,
};
use std::fmt::Write;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Kitty,
    Sixel,
    Text,
}
impl Mode {
    pub fn detect() -> Self {
        let term = std::env::var("TERM").unwrap_or_default();
        if std::env::var_os("TMUX").is_some() || term.starts_with("screen") {
            Self::Text
        } else if term.contains("kitty") || std::env::var_os("KITTY_WINDOW_ID").is_some() {
            Self::Kitty
        } else if term.starts_with("foot") || std::env::var_os("KONSOLE_VERSION").is_some() {
            Self::Sixel
        } else {
            Self::Text
        }
    }
    pub fn parse(s: &str) -> anyhow::Result<Self> {
        Ok(match s {
            "kitty" => Self::Kitty,
            "sixel" => Self::Sixel,
            "text" => Self::Text,
            "auto" => Self::detect(),
            _ => anyhow::bail!("Use auto, kitty, sixel or text"),
        })
    }
}
pub const FONTS: [&str; 8] = [
    "Noto Kufi Arabic",
    "Kawkab Mono",
    "Noto Sans Arabic",
    "Cascadia Mono",
    "Noto Naskh Arabic",
    "IBM Plex Sans Arabic",
    "DejaVu Sans",
    "System Arabic",
];
// Optional local choices. Every line has an embedded fallback, even on a bare system.
static EXTRA: [std::sync::OnceLock<Option<Vec<u8>>>; 5] = [const { std::sync::OnceLock::new() }; 5];
fn local(n: usize) -> Option<Face<'static>> {
    let bytes = EXTRA[n].get_or_init(|| {
        let path = [
            "TTF/CascadiaMono.ttf",
            "noto/NotoNaskhArabic-Regular.ttf",
            "TTF/IBMPlexSansArabic-Regular.ttf",
            "TTF/DejaVuSans.ttf",
            "TTF/DejaVuSans.ttf",
        ][n];
        let file = std::path::Path::new("/usr/share/fonts").join(path);
        let file = if n == 4 {
            std::env::var_os("QURAN_ARABIC_FONT")
                .map(std::path::PathBuf::from)
                .unwrap_or(file)
        } else {
            file
        };
        if file.is_file() && file.metadata().ok()?.len() < 16_000_000 {
            std::fs::read(file).ok()
        } else {
            None
        }
    });
    Face::from_slice(bytes.as_ref()?, 0)
}
#[derive(PartialEq)]
pub struct Line {
    pub center: bool,
    pub mode: Mode,
    pub text: &'static str,
    pub rtl: bool,
    pub size: usize,
    pub w: usize,
    pub h: usize,
    pub bg: Color,
    pub fg: Color,
    pub font: u32,
}
type Layout = (&'static str, usize, usize, bool, u32, bool);
#[derive(Default)]
struct Cache {
    wraps: std::collections::VecDeque<(Layout, Vec<&'static str>)>,
    images: std::collections::VecDeque<(Line, Box<str>)>,
    bytes: usize,
}
pub struct Fonts {
    faces: [std::cell::OnceCell<Face<'static>>; 4],
    cache: std::cell::RefCell<Cache>,
    extras: [std::cell::OnceCell<Option<Face<'static>>>; 5],
}
impl Fonts {
    pub fn wrap(
        &self,
        text: &'static str,
        f: Option<&Face>,
        size: usize,
        width: usize,
        rtl: bool,
        font: u32,
    ) -> Vec<&'static str> {
        let key = (text, size, width, rtl, font, f.is_some());
        let mut cache = self.cache.borrow_mut();
        if let Some((_, v)) = cache.wraps.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        let v = lines(text, f, size, width, rtl);
        if cache.wraps.len() == 64 {
            cache.wraps.pop_front();
        }
        cache.wraps.push_back((key, v.clone()));
        v
    }
    pub fn paint(&self, out: &mut String, key: Line, f: &Face) {
        let mut cache = self.cache.borrow_mut();
        if let Some(i) = cache.images.iter().position(|(k, _)| *k == key) {
            let entry = cache.images.remove(i).unwrap();
            out.push_str(&entry.1);
            cache.images.push_back(entry);
            return;
        }
        let alpha = raster(f, key.text, key.rtl, key.size, key.w, key.h, key.center);
        let start = out.len();
        image(out, key.mode, &alpha, key.w, key.bg, key.fg);
        let data = &out[start..];
        // Keep the shaded and plain variants of a widescreen page together.
        const LIMIT: usize = 768 * 1024;
        if data.len() <= LIMIT {
            while cache.bytes + data.len() > LIMIT || cache.images.len() >= 64 {
                cache.bytes -= cache.images.pop_front().unwrap().1.len();
            }
            cache.bytes += data.len();
            cache.images.push_back((key, data.into()));
        }
    }
    pub fn new() -> Self {
        Self {
            faces: Default::default(),
            extras: Default::default(),
            cache: Default::default(),
        }
    }
    fn embedded(&self, n: usize) -> &Face<'static> {
        let data: [&[u8]; 4] = [
            include_bytes!("../assets/kufi.ttf"),
            include_bytes!("../assets/kawkab.ttf"),
            include_bytes!("../assets/arabic.ttf"),
            include_bytes!("../assets/jetbrains.ttf"),
        ];
        self.faces[n].get_or_init(|| Face::from_slice(data[n], 0).unwrap())
    }
    pub fn arabic(&self, n: usize, s: &str) -> &Face<'static> {
        if n == 1
            && s.chars()
                .all(|c| PAUSES.contains(&c) || self.embedded(1).glyph_index(c).is_some())
        {
            return self.embedded(1);
        }
        if n < 3 {
            return self.face(n, s);
        }
        let f = self.extras[n - 3].get_or_init(|| local(n - 3));
        if let Some(face) = f {
            if s.chars().all(|c| face.glyph_index(c).is_some()) {
                return face;
            }
        }
        self.embedded(0)
    }
    pub fn face(&self, n: usize, s: &str) -> &Face<'static> {
        let f = self.embedded(n);
        if s.chars().all(|c| f.glyph_index(c).is_some()) {
            f
        } else if n == 3 {
            self.embedded(1)
        } else {
            self.embedded(0)
        }
    }
}
struct Pen<'a> {
    r: &'a mut Rasterizer,
    x: f32,
    y: f32,
    k: f32,
    last: Point,
    start: Point,
}
impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        point(self.x + x * self.k, self.y - y * self.k)
    }
}
impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.last = self.at(x, y);
        self.start = self.last
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.r.draw_line(self.last, p);
        self.last = p
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        let p = self.at(a, b);
        self.r.draw_quad(self.last, self.at(x, y), p);
        self.last = p
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        let p = self.at(c, d);
        self.r
            .draw_cubic(self.last, self.at(x, y), self.at(a, b), p);
        self.last = p
    }
    fn close(&mut self) {
        self.r.draw_line(self.last, self.start);
        self.last = self.start
    }
}
fn shape(f: &Face, s: &str, rtl: bool) -> rustybuzz::GlyphBuffer {
    let mut b = UnicodeBuffer::new();
    b.push_str(s);
    b.set_direction(if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    });
    b.guess_segment_properties();
    rustybuzz::shape(f, &[], b)
}
// Bind pause signs to the preceding word without changing any source bytes.
pub fn words(s: &str) -> impl Iterator<Item = &str> {
    let mut starts = s
        .match_indices(' ')
        .filter(|(i, _)| !s[i + 1..].starts_with(PAUSES))
        .map(|(i, _)| i)
        .chain(std::iter::once(s.len()));
    let mut start = 0;
    std::iter::from_fn(move || {
        let end = starts.next()?;
        let w = &s[start..end];
        start = end + 1;
        Some(w)
    })
}
const PAUSES: [char; 7] = ['ۖ', 'ۗ', 'ۘ', 'ۙ', 'ۚ', 'ۛ', 'ۜ'];

// In this corpus each pause sign combines with a space. Keep that pair
// together in the fallback face, without splitting any joined Arabic word.
fn runs<'a, 'b>(
    f: &'a Face<'b>,
    s: &str,
    rtl: bool,
) -> Vec<(&'a Face<'b>, rustybuzz::GlyphBuffer)> {
    if !rtl
        || !s
            .chars()
            .any(|c| PAUSES.contains(&c) && f.glyph_index(c).is_none())
    {
        return vec![(f, shape(f, s, rtl))];
    }
    static FALLBACK: std::sync::OnceLock<Face<'static>> = std::sync::OnceLock::new();
    let fallback =
        FALLBACK.get_or_init(|| Face::from_slice(include_bytes!("../assets/kufi.ttf"), 0).unwrap());
    let mut result = Vec::new();
    let mut end = s.len();
    for (i, c) in s.rmatch_indices(PAUSES) {
        let next = i + c.len();
        let start = i - usize::from(s[..i].ends_with(' '));
        if next < end {
            result.push((f, shape(f, &s[next..end], true)));
        }
        result.push((fallback, shape(fallback, &s[start..next], true)));
        end = start;
    }
    if end > 0 {
        result.push((f, shape(f, &s[..end], true)));
    }
    result
}
pub fn advance(s: &str, font: Option<&Face>, size: usize, rtl: bool) -> f32 {
    match font {
        Some(f) => runs(f, s, rtl)
            .iter()
            .map(|(face, g)| {
                g.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>() as f32 * size as f32
                    / face.units_per_em() as f32
            })
            .sum(),
        None => s.width() as f32,
    }
}
pub fn lines<'a>(
    s: &'a str,
    font: Option<&Face>,
    size: usize,
    width: usize,
    rtl: bool,
) -> Vec<&'a str> {
    let mut lines = vec![];
    let mut used = 0.;
    let mut start = 0;
    let gap = advance(" ", font, size, rtl);
    for part in words(s) {
        let advance = advance(part, font, size, rtl);
        let i = part.as_ptr() as usize - s.as_ptr() as usize;
        if i > start && used + advance > width as f32 {
            lines.push(s[start..i].trim_end());
            start = i;
            used = 0.
        }
        used += advance + gap;
    }
    if start < s.len() {
        lines.push(s[start..].trim_end())
    }
    lines
}
pub fn mask(f: &Face, s: &str, rtl: bool, size: usize, w: usize, h: usize) -> Vec<u8> {
    raster(f, s, rtl, size, w, h, false)
}
pub fn reading_mask(f: &Face, s: &str, rtl: bool, size: usize, w: usize, h: usize) -> Vec<u8> {
    raster(f, s, rtl, size, w, h, true)
}
fn raster(f: &Face, s: &str, rtl: bool, size: usize, w: usize, h: usize, center: bool) -> Vec<u8> {
    let groups = runs(f, s, rtl);
    let mut glyphs = Vec::new();
    let mut pen = 0f32;
    let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, f32::MIN, f32::MAX);
    for (face, g) in &groups {
        let scale = size as f32 / face.units_per_em() as f32;
        for (info, pos) in g.glyph_infos().iter().zip(g.glyph_positions()) {
            let id = GlyphId(info.glyph_id as u16);
            if let Some(b) = face.glyph_bounding_box(id) {
                let x = pen + pos.x_offset as f32 * scale;
                let y = pos.y_offset as f32 * scale;
                left = left.min(x + b.x_min as f32 * scale);
                right = right.max(x + b.x_max as f32 * scale);
                top = top.max(y + b.y_max as f32 * scale);
                bottom = bottom.min(y + b.y_min as f32 * scale);
                glyphs.push((*face, id, x, y, scale));
            }
            pen += pos.x_advance as f32 * scale;
        }
    }
    if glyphs.is_empty() {
        return vec![0; w * h];
    }
    let fit = 1f32
        .min((w - 4) as f32 / (right - left).max(1.))
        .min((h - 4) as f32 / (top - bottom).max(1.));
    let x = if center {
        (w as f32 - (left + right) * fit) / 2.
    } else if rtl {
        w as f32 - 2. - right * fit
    } else {
        2. - left * fit
    };
    let y = (h as f32 + (top + bottom) * fit) / 2.;
    let mut r = Rasterizer::new(w, h);
    for (face, id, dx, dy, scale) in glyphs {
        let mut p = Pen {
            r: &mut r,
            x: x + dx * fit,
            y: y - dy * fit,
            k: scale * fit,
            last: point(0., 0.),
            start: point(0., 0.),
        };
        face.outline_glyph(id, &mut p);
    }
    let mut data = vec![0; w * h];
    r.for_each_pixel(|i, v| data[i] = (v * 255.) as u8);
    data
}
pub type Color = [u8; 3];
fn mix(bg: Color, fg: Color, k: u8) -> Color {
    std::array::from_fn(|i| {
        ((bg[i] as u32 * (255 - k as u32) + fg[i] as u32 * k as u32) / 255) as u8
    })
}
pub fn image(out: &mut String, mode: Mode, alpha: &[u8], w: usize, bg: Color, fg: Color) {
    let h = alpha.len() / w;
    if mode == Mode::Kitty {
        let mut pixels = Vec::with_capacity(alpha.len() * 3);
        for &a in alpha {
            pixels.extend_from_slice(&mix(bg, fg, a))
        }
        let encoded = STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(&pixels, 1));
        for (i, chunk) in encoded.as_bytes().chunks(4096).enumerate() {
            out.push_str("\x1b_G");
            if i == 0 {
                write!(out, "a=T,q=2,C=1,f=24,s={w},v={h},o=z,").unwrap()
            }
            write!(
                out,
                "m={};{}\x1b\\",
                usize::from((i + 1) * 4096 < encoded.len()),
                std::str::from_utf8(chunk).unwrap()
            )
            .unwrap()
        }
    } else if mode == Mode::Sixel {
        write!(out, "\x1bP0;1;0q\"1;1;{w};{h}").unwrap();
        for i in 0..=15 {
            let [r, g, b] = mix(bg, fg, i * 17).map(|c| c as u32 * 100 / 255);
            write!(out, "#{};2;{r};{g};{b}", i + 16).unwrap()
        }
        let mut bands = vec![0u8; 16 * w];
        for y in (0..h).step_by(6) {
            bands.fill(0);
            for dy in 0..6.min(h - y) {
                for (x, &a) in alpha[(y + dy) * w..(y + dy + 1) * w].iter().enumerate() {
                    bands[(a as usize + 8) / 17 * w + x] |= 1 << dy
                }
            }
            if y > 0 {
                out.push('-')
            }
            for i in 0..=15 {
                let row = &bands[i * w..(i + 1) * w];
                let Some(end) = row.iter().rposition(|v| *v != 0) else {
                    continue;
                };
                write!(out, "$#{}", i + 16).unwrap();
                let mut x = 0;
                while x <= end {
                    let v = row[x];
                    let start = x;
                    x += 1;
                    while x <= end && row[x] == v {
                        x += 1
                    }
                    let n = x - start;
                    if n > 3 {
                        write!(out, "!{n}{}", (63 + v) as char).unwrap()
                    } else {
                        for _ in 0..n {
                            out.push((63 + v) as char)
                        }
                    }
                }
            }
        }
        out.push_str("\x1b\\")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::*, reference::*};
    #[test]
    fn centered_ink_and_pause_fallback() {
        let fonts = Fonts::new();
        let text = verse((2, 255), 0);
        let mono = fonts.arabic(1, text);
        assert!(std::ptr::eq(mono, fonts.embedded(1)));
        for (_, glyphs) in runs(mono, text, true) {
            assert!(glyphs.glyph_infos().iter().all(|g| g.glyph_id != 0));
            assert!(!glyphs.glyph_infos().is_empty());
        }
        for (s, f, rtl) in [
            ("اللَّهُ", mono, true),
            ("Mercy", fonts.face(3, "Mercy"), false),
        ] {
            let pixels = reading_mask(f, s, rtl, 22, 900, 48);
            let mut columns =
                (0..900).filter(|&x| pixels.as_chunks::<900>().0.iter().any(|row| row[x] > 0));
            let first = columns.next().unwrap();
            let last = columns.next_back().unwrap();
            assert!((first + last).abs_diff(899) <= 2);
        }
    }
    #[test]
    fn scripture_coverage() {
        let fonts = Fonts::new();
        for (i, &count) in COUNTS.iter().enumerate() {
            for a in 1..=count {
                for k in 1..=2 {
                    let text = verse((i + 1, a), k);
                    let latin = fonts.face(3, text);
                    assert!(
                        text.chars().all(|c| latin.glyph_index(c).is_some()),
                        "Missing Latin glyph {}:{a} layer {k}",
                        i + 1
                    );
                }
                let s = verse((i + 1, a), 0);
                assert_eq!(words(s).collect::<Vec<_>>().join(" "), s);
                assert!(lines(s, None, 1, 32, true)
                    .iter()
                    .all(|v| !v.starts_with(PAUSES)));
                let mono = fonts.arabic(1, s);
                for (_, shaped) in runs(mono, s, true) {
                    assert!(
                        shaped.glyph_infos().iter().all(|p| p.glyph_id != 0),
                        "Missing mono glyph {}:{a}",
                        i + 1
                    );
                }
                let f = fonts.face(0, s);
                let g = shape(f, s, true);
                assert!(
                    g.glyph_infos().iter().all(|p| p.glyph_id != 0),
                    "Missing glyph {}:{a}",
                    i + 1
                );
                assert!(g
                    .glyph_infos()
                    .windows(2)
                    .all(|p| p[0].cluster >= p[1].cluster));
            }
        }
        let s = verse((1, 1), 0);
        for i in 0..3 {
            let m = mask(fonts.face(i, s), s, true, 36, 900, 90);
            assert!(m.iter().filter(|v| **v > 0).count() > 500);
            assert!(m[..900].iter().chain(&m[m.len() - 900..]).all(|v| *v == 0));
        }
    }
}
