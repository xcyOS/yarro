// Шрифты: Tiny5 (пиксельный, чёткий на 16/24/32/48…), DotGothic16 (иероглифы), Monocraft
// (моно, тот же, что в терминале). Пиксельные рисуются без сглаживания — покрытие ≥ ½
// становится целым пикселем. Чего нет в пиксельных (эмодзи, редкие знаки) — из системного
// шрифта по fontconfig, уже со сглаживанием.

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use std::collections::HashMap;
use std::process::Command;

#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub enum Kind {
    Px,
    Jp,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq, Debug)]
pub struct Face {
    pub kind: Kind,
    pub px: u16,
}

pub const PX: Face = Face { kind: Kind::Px, px: 16 };
pub const PX24: Face = Face { kind: Kind::Px, px: 24 };

pub fn px(size: u16) -> Face {
    Face { kind: Kind::Px, px: size }
}
pub fn jp(size: u16) -> Face {
    Face { kind: Kind::Jp, px: size }
}

pub struct Glyph {
    pub w: i32,
    pub h: i32,
    pub left: i32,
    pub top: i32,
    pub adv: i32,
    pub cov: Vec<u8>,
}

struct Src {
    font: FontRef<'static>,
    pixel: bool,
    /// множитель кегля: свой (не пиксельный) шрифт подгоняется по высоте прописных к Tiny5,
    /// чтобы вёрстка панелей не поехала
    k: f32,
}

/// пиксельный ли шрифт (по имени): такие рисуются без сглаживания и без подгонки кегля
pub fn is_pixel_family(f: &str) -> bool {
    let f = f.to_lowercase();
    ["pixel", "tiny5", "monocraft", "terminess", "dotgothic", "silkscreen", "press start", "unifont", "bitmap", "tamzen", "cozette"].iter().any(|p| f.contains(p))
}

/// высота прописной H в долях кегля
fn cap(font: &FontRef<'static>) -> Option<f32> {
    let o = font.outline(font.glyph_id('H'))?;
    Some((o.bounds.max.y - o.bounds.min.y).abs() / font.units_per_em()?)
}

/// Tiny5 из самого бинаря (фича tiny5): у модуля, поставленного без шелла, шрифта в системе может не быть
#[cfg(feature = "tiny5")]
fn embedded(srcs: &mut Vec<Src>) -> Option<usize> {
    static TINY5: &[u8] = include_bytes!("../fonts/Tiny5.ttf");
    let font = FontRef::try_from_slice(TINY5).ok()?;
    srcs.push(Src { font, pixel: true, k: 1.0 });
    Some(srcs.len() - 1)
}
#[cfg(not(feature = "tiny5"))]
fn embedded(_: &mut Vec<Src>) -> Option<usize> {
    None
}

/// высота прописной у Tiny5: по ней вёрстана разметка всех панелей. Модуль в чужой системе может
/// жить вовсе без Tiny5, а размеры должны совпасть
const TINY_CAP: f32 = 0.625;

pub struct Fonts {
    srcs: Vec<Src>,
    // индексы в srcs: порядок поиска глифа для каждого вида
    chain_px: Vec<usize>,
    chain_jp: Vec<usize>,
    cache: HashMap<(Face, char), Option<Glyph>>,
    adv_cache: HashMap<(Face, char), i32>,
    pub ellipsis: &'static str,
}

/// найденное fc-match за время жизни процесса: смена шрифта (ползунок «пиксельности» ходит
/// туда-обратно) не запускает его заново по семь раз в нити Wayland. Промахи помнятся недолго (MISSED)
/// запрос (шаблон, нужное семейство) и найденный файл с номером в нём
type Found = (String, Option<String>, (String, u32));
static FOUND: std::sync::Mutex<Vec<Found>> = std::sync::Mutex::new(Vec::new());

fn fc_find(pattern: &str, want: Option<&str>) -> Option<(String, u32)> {
    if let Some(hit) = FOUND.lock().ok()?.iter().find(|(p, w, _)| (p.as_str(), w.as_deref()) == (pattern, want)).map(|x| x.2.clone()) {
        return Some(hit);
    }
    let key = (pattern.to_string(), want.map(str::to_string));
    if MISSED.lock().ok()?.iter().any(|(k, t)| *k == key && t.elapsed() < MISS_FOR) {
        return None;
    }
    let Some(r) = fc_match(pattern, want) else {
        if let Ok(mut m) = MISSED.lock() {
            m.retain(|(k, _)| *k != key);
            m.push((key, std::time::Instant::now()));
        }
        return None;
    };
    if let Ok(mut f) = FOUND.lock() {
        f.push((key.0, key.1, r.clone()));
    }
    Some(r)
}

/// промахи (Monocraft, Terminess не поставлены): каждая сборка шрифтов запускала fc-match заново,
/// на cx раз в 10 с. Промах помнится 2 минуты: только что поставленный шрифт найдётся после них
const MISS_FOR: std::time::Duration = std::time::Duration::from_secs(120);
static MISSED: std::sync::Mutex<Vec<((String, Option<String>), std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

fn fc_match(pattern: &str, want: Option<&str>) -> Option<(String, u32)> {
    // JUSTIFICATION: pattern is a family name from the shell's own font table, never user input that starts with `-`
    let out = Command::new("fc-match").args(["-f", "%{family}|%{file}|%{index}", pattern]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let mut it = s.split('|');
    let fam = it.next()?.to_lowercase();
    let file = it.next()?.to_string();
    let idx = it.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    if let Some(w) = want {
        if !fam.contains(&w.to_lowercase()) {
            return None;
        }
    }
    Some((file, idx))
}

/// уже отображённые файлы: отображение живёт до конца процесса, поэтому смена шрифта
/// (Fonts::with заново) берёт те же страницы, а не отображает файлы ещё раз
static MAPPED: std::sync::Mutex<Vec<(String, &'static [u8])>> = std::sync::Mutex::new(Vec::new());

/// шрифт отображается в память, а не читается: в RSS попадают только страницы нужных
/// глифов (CJK и эмодзи весят десятки мегабайт, а нужны из них единицы)
fn load(file: &str, idx: u32) -> Option<FontRef<'static>> {
    use std::os::unix::io::AsRawFd;
    let mut maps = MAPPED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, data)) = maps.iter().find(|(f, _)| f == file) {
        return FontRef::try_from_slice_and_index(data, idx).ok();
    }
    let f = std::fs::File::open(file).ok()?;
    let len = f.metadata().ok()?.len() as usize;
    if len == 0 {
        return None;
    }
    let data: &'static [u8] = unsafe {
        let p = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, f.as_raw_fd(), 0);
        if p == libc::MAP_FAILED {
            return None;
        }
        std::slice::from_raw_parts(p as *const u8, len)
    };
    maps.push((file.to_string(), data));
    FontRef::try_from_slice_and_index(data, idx).ok()
}

/// где лежат шрифты набора: $YARRO_FONTS (проверка и CI берут их прямо из репозитория), иначе папка установки в
/// доме, иначе системная из пакета (xbps на xcyOS и Void кладёт их в /usr/share/fonts/yarro)
fn bundled_dir() -> std::path::PathBuf {
    if let Some(d) = crate::paths::env_os("YARRO_FONTS").filter(|d| !d.is_empty()) {
        return d.into();
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    font_dirs(&crate::paths::home(), &data_dirs).into_iter().find(|d| d.join("Tiny5.ttf").is_file()).unwrap_or_else(|| crate::paths::home().join(".local/share/fonts/yarro"))
}

/// where the bundled fonts may be, in order: the home install, then each `$XDG_DATA_DIRS` entry (default
/// /usr/local/share:/usr/share), where a distribution package puts them
pub fn font_dirs(home: &std::path::Path, xdg_data_dirs: &str) -> Vec<std::path::PathBuf> {
    let mut v = vec![home.join(".local/share/fonts/yarro")];
    let dirs: Vec<&str> = xdg_data_dirs.split(':').filter(|d| d.starts_with('/')).collect();
    let dirs = if dirs.is_empty() { vec!["/usr/local/share", "/usr/share"] } else { dirs };
    v.extend(dirs.into_iter().map(|d| std::path::Path::new(d).join("fonts/yarro")));
    v
}

/// Noto Sans из набора; None — файла нет, берётся системный
fn bundled_sans(srcs: &mut Vec<Src>) -> Option<usize> {
    bundled_file("NotoSans-Regular.ttf", srcs)
}

/// файл из набора; None — его нет
fn bundled_file(name: &str, srcs: &mut Vec<Src>) -> Option<usize> {
    let file = bundled_dir().join(name);
    let font = load(file.to_str()?, 0)?;
    srcs.push(Src { font, pixel: false, k: 1.0 });
    Some(srcs.len() - 1)
}

impl Fonts {
    /// Tiny5 и запасные
    #[allow(clippy::new_without_default)] // шрифты ищутся по системе: «по умолчанию» тут не бывает
    pub fn new() -> Fonts {
        Fonts::with("")
    }

    /// свой основной шрифт (семейство fontconfig); "" или Tiny5 — пиксельный по умолчанию
    pub fn with(family: &str) -> Fonts {
        let family = family.trim();
        let mut srcs: Vec<Src> = vec![];
        let add = |pat: &str, want: Option<&str>, pixel: bool, srcs: &mut Vec<Src>| -> Option<usize> {
            let (f, i) = fc_find(pat, want)?;
            let font = load(&f, i)?;
            srcs.push(Src { font, pixel, k: 1.0 });
            Some(srcs.len() - 1)
        };
        // общее семейство (sans, serif) — что fontconfig даст; имя найденного может быть любым
        let generic = matches!(family.to_lowercase().as_str(), "sans" | "sans-serif" | "serif" | "monospace");
        // «sans» без уточнений — наш Noto Sans: одинаковый у всех. Любое другое имя — что скажет fontconfig
        let plain_sans = matches!(family.to_lowercase().as_str(), "sans" | "sans-serif");
        let custom = if plain_sans { bundled_sans(&mut srcs).or_else(|| add(family, None, false, &mut srcs)) } else if family.is_empty() || family.eq_ignore_ascii_case("tiny5") { None } else { add(family, (!generic).then_some(family), !generic && is_pixel_family(family), &mut srcs) };
        let tiny = add("Tiny5", Some("tiny5"), true, &mut srcs).or_else(|| embedded(&mut srcs));
        if let Some(c) = custom {
            if !srcs[c].pixel {
                let a = tiny.and_then(|t| cap(&srcs[t].font)).unwrap_or(TINY_CAP);
                if let Some(b) = cap(&srcs[c].font) {
                    srcs[c].k = (a / b).clamp(0.5, 1.5);
                }
            }
        }
        let dot = add("DotGothic16", Some("dotgothic"), true, &mut srcs);
        let mono = add("Monocraft", Some("monocraft"), true, &mut srcs)
            .or_else(|| add("Terminess Nerd Font Mono", Some("terminess"), true, &mut srcs));
        // основной не-пиксельный: Noto Sans из набора yarro (одинаковый у всех, на нём проверяется вёрстка),
        // а если его нет (модуль в чужой системе) — что fontconfig даст как sans-serif
        let arabic = bundled_file("NotoSansArabic.ttf", &mut srcs);
        // чёрно-белые эмодзи и знаки: движок рисует контуры, а цветной шрифт эмодзи (bitmap/COLR) он не умеет
        let emoji_mono = bundled_file("NotoEmoji.ttf", &mut srcs).or_else(|| add("Noto Emoji", Some("noto emoji"), false, &mut srcs));
        let sans = bundled_sans(&mut srcs).or_else(|| add("sans-serif:lang=ru", None, false, &mut srcs));
        let cjk = add("sans-serif:lang=ja", None, false, &mut srcs);
        let emoji = add("emoji", None, false, &mut srcs);
        let chain = |xs: &[Option<usize>]| -> Vec<usize> {
            let mut v: Vec<usize> = vec![];
            for x in xs.iter().flatten() {
                if !v.contains(x) {
                    v.push(*x);
                }
            }
            v
        };
        let chain_px = chain(&[custom, tiny, mono, dot, sans, arabic, emoji_mono, cjk, emoji]);
        // свой гладкий шрифт виджета ведёт и японскую цепочку: иероглифы тем же гладким начертанием, а не клетками DotGothic
        let smooth_custom = custom.filter(|c| !srcs[*c].pixel);
        let chain_jp = chain(&[smooth_custom, dot, tiny, cjk, sans]);
        let mut f = Fonts {
            srcs,
            chain_px,
            chain_jp,
            cache: HashMap::new(),
            adv_cache: HashMap::new(),
            ellipsis: "…",
        };
        if let Some(&first) = f.chain_px.first() {
            if f.srcs[first].font.glyph_id('…').0 == 0 {
                f.ellipsis = "..";
            }
        }
        f
    }

    /// шрифты из файлов папки, без fontconfig: Tiny5.ttf и DotGothic16-Regular.ttf. Для экрана
    /// входа: семь запусков fc-match — доли секунды старта, а шрифтов из домашней папки у его
    /// пользователя нет. Нет Tiny5 — как Fonts::new()
    pub fn bundled(dir: &std::path::Path) -> Fonts {
        let file = |n: &str| load(&dir.join(n).to_string_lossy(), 0);
        let Some(tiny) = file("Tiny5.ttf") else { return Fonts::new() };
        let mut srcs = vec![Src { font: tiny, pixel: true, k: 1.0 }];
        if let Some(d) = file("DotGothic16-Regular.ttf") {
            srcs.push(Src { font: d, pixel: true, k: 1.0 });
        }
        let chain_px: Vec<usize> = (0..srcs.len()).collect();
        let chain_jp: Vec<usize> = chain_px.iter().rev().copied().collect();
        let ellipsis = if srcs[0].font.glyph_id('…').0 == 0 { ".." } else { "…" };
        Fonts { srcs, chain_px, chain_jp, cache: HashMap::new(), adv_cache: HashMap::new(), ellipsis }
    }

    fn chain(&self, k: Kind) -> &[usize] {
        match k {
            Kind::Px => &self.chain_px,
            Kind::Jp => &self.chain_jp,
        }
    }

    fn scale(font: &FontRef<'static>, em: f32) -> PxScale {
        let upem = font.units_per_em().unwrap_or(1000.0);
        PxScale::from(em * font.height_unscaled() / upem)
    }

    /// размер кегля для вида: Monocraft чёток, когда его пиксель — целый
    fn em(&self, face: Face) -> f32 {
        face.px as f32
    }

    fn primary(&self, face: Face) -> Option<&Src> {
        self.chain(face.kind).first().map(|&i| &self.srcs[i])
    }

    pub fn ascent(&self, face: Face) -> i32 {
        match self.primary(face) {
            Some(src) => src.font.as_scaled(Self::scale(&src.font, self.em(face) * src.k)).ascent().round() as i32,
            None => face.px as i32,
        }
    }
    pub fn line(&self, face: Face) -> i32 {
        match self.primary(face) {
            Some(src) => {
                let s = src.font.as_scaled(Self::scale(&src.font, self.em(face) * src.k));
                (s.ascent() - s.descent()).round() as i32
            }
            None => face.px as i32 + 4,
        }
    }

    fn pick(&self, face: Face, ch: char) -> Option<(usize, GlyphId)> {
        for &i in self.chain(face.kind) {
            let g = self.srcs[i].font.glyph_id(ch);
            if g.0 != 0 {
                return Some((i, g));
            }
        }
        None
    }

    /// есть ли знак хоть в одном из шрифтов цепочки (иначе на его месте пустота)
    pub fn has_glyph(&mut self, face: Face, ch: char) -> bool {
        ch.is_whitespace() || ch.is_control() || self.pick(face, ch).is_some()
    }

    pub fn advance(&mut self, face: Face, ch: char) -> i32 {
        if let Some(a) = self.adv_cache.get(&(face, ch)) {
            return *a;
        }
        let a = match self.pick(face, ch) {
            Some((i, g)) => {
                let src = &self.srcs[i];
                src.font.as_scaled(Self::scale(&src.font, self.em(face) * src.k)).h_advance(g).round() as i32
            }
            None => (face.px / 2) as i32,
        };
        self.adv_cache.insert((face, ch), a);
        a
    }

    pub fn glyph(&mut self, face: Face, ch: char) -> Option<&Glyph> {
        if !self.cache.contains_key(&(face, ch)) {
            let g = self.raster(face, ch);
            self.cache.insert((face, ch), g);
            if self.cache.len() > 6000 {
                // редкие знаки не копим бесконечно
                self.cache.retain(|k, _| (k.1 as u32) < 0x500);
            }
        }
        self.cache.get(&(face, ch)).and_then(|g| g.as_ref())
    }

    fn raster(&mut self, face: Face, ch: char) -> Option<Glyph> {
        let adv = self.advance(face, ch);
        let (i, gid) = match self.pick(face, ch) {
            Some(x) => x,
            None => {
                // нет нигде — пустой квадратик нужной ширины
                return Some(Glyph { w: 0, h: 0, left: 0, top: 0, adv, cov: vec![] });
            }
        };
        let src = &self.srcs[i];
        let scale = Self::scale(&src.font, self.em(face) * src.k);
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
        let Some(og) = src.font.outline_glyph(glyph) else {
            return Some(Glyph { w: 0, h: 0, left: 0, top: 0, adv, cov: vec![] });
        };
        let b = og.px_bounds();
        let w = b.width().ceil() as i32;
        let h = b.height().ceil() as i32;
        let mut cov = vec![0u8; (w * h).max(0) as usize];
        let pixel = src.pixel;
        og.draw(|x, y, c| {
            let idx = (y as i32 * w + x as i32) as usize;
            if idx < cov.len() {
                cov[idx] = if pixel {
                    if c >= 0.5 { 255 } else { 0 }
                } else {
                    (c.clamp(0.0, 1.0) * 255.0) as u8
                };
            }
        });
        Some(Glyph { w, h, left: b.min.x.round() as i32, top: b.min.y.round() as i32, adv, cov })
    }

    pub fn width(&mut self, face: Face, s: &str) -> i32 {
        crate::rtl::visual(s).chars().filter(|c| *c != '\n').map(|c| self.advance(face, c)).sum()
    }

    /// строка, урезанная до max px с многоточием; влезает — как есть
    pub fn elide(&mut self, face: Face, s: &str, max: i32) -> String {
        if self.width(face, s) <= max {
            return s.to_string();
        }
        let e = self.ellipsis;
        let ew = self.width(face, e);
        if crate::rtl::has_rtl(s) {
            // буквы меняют ширину от соседей: режем по ширине собранной строки, а не по сумме букв
            let cs: Vec<char> = s.chars().collect();
            let mut n = cs.len();
            while n > 0 {
                n -= 1;
                let cand: String = cs[..n].iter().collect();
                if self.width(face, &cand) + ew <= max {
                    return cand + e;
                }
            }
            return e.to_string();
        }
        let mut w = 0;
        let mut out = String::new();
        for ch in s.chars() {
            let a = self.advance(face, ch);
            if w + a + ew > max {
                break;
            }
            w += a;
            out.push(ch);
        }
        out.push_str(e);
        out
    }

    pub fn wrap(&mut self, face: Face, s: &str, max: i32, max_lines: usize) -> Vec<String> {
        let mut lines: Vec<String> = vec![];
        let space = self.advance(face, ' ');
        'outer: for para in s.split('\n') {
            let mut cur = String::new();
            let mut cw = 0;
            for word in para.split(' ') {
                let ww = self.width(face, word);
                if cw > 0 && cw + space + ww > max {
                    lines.push(std::mem::take(&mut cur));
                    cw = 0;
                    if lines.len() >= max_lines {
                        break 'outer;
                    }
                }
                if ww > max {
                    // длинное слово режем: по возможности после / - _ . : (путь и имя файла не рвутся посреди числа), иначе по буквам
                    let word_off = cur.len();
                    for ch in word.chars() {
                        let a = self.advance(face, ch);
                        if cw + a > max && cw > 0 {
                            let tail = cur[word_off.min(cur.len())..].rfind(['/', '-', '_', '.', ':']).map(|p| word_off.min(cur.len()) + p + 1).filter(|cut| *cut < cur.len()).map(|cut| cur.split_off(cut));
                            lines.push(std::mem::take(&mut cur));
                            cw = 0;
                            if let Some(t) = tail {
                                cw = self.width(face, &t);
                                cur = t;
                            }
                            if lines.len() >= max_lines {
                                break 'outer;
                            }
                        }
                        cur.push(ch);
                        cw += a;
                    }
                    continue;
                }
                if cw > 0 {
                    cur.push(' ');
                    cw += space;
                }
                cur.push_str(word);
                cw += ww;
            }
            lines.push(cur);
            if lines.len() >= max_lines {
                break;
            }
        }
        if lines.len() >= max_lines {
            // последняя строка — с многоточием, если текст не влез
            let total: usize = lines.iter().map(|l| l.chars().count()).sum();
            if total + lines.len() < s.chars().count() {
                let last = lines.pop().unwrap_or_default();
                let el = self.elide(face, &(last + " "), max);
                lines.push(el);
            }
        }
        lines
    }

    pub fn wrap_height(&mut self, face: Face, s: &str, max: i32, max_lines: usize) -> i32 {
        self.wrap(face, s, max, max_lines).len() as i32 * (self.line(face) + 2)
    }
}

#[cfg(test)]
mod font_dir_tests {
    use std::path::PathBuf;

    // a package install (xbps: /usr/share/fonts/yarro) has no home copy: the system one must be found
    #[test]
    fn the_package_fonts_are_looked_for_after_the_home_ones() {
        let h = std::path::Path::new("/home/u");
        assert_eq!(
            super::font_dirs(h, ""),
            vec![PathBuf::from("/home/u/.local/share/fonts/yarro"), PathBuf::from("/usr/local/share/fonts/yarro"), PathBuf::from("/usr/share/fonts/yarro")]
        );
        assert_eq!(super::font_dirs(h, "/opt/share:rel")[1], PathBuf::from("/opt/share/fonts/yarro"));
    }
}

#[cfg(test)]
mod wrap_tests {
    use super::*;

    #[test]
    fn a_long_path_breaks_at_a_separator_not_in_the_middle_of_a_number() {
        let mut f = Fonts::new();
        let s = "~/Pictures/Screenshots/shot-1200.png";
        let max = f.width(px(16), "~/Pictures/Screenshots/shot-") + 4;
        let lines = f.wrap(px(16), s, max, 4);
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines.concat(), s, "nothing lost");
        for l in &lines[..lines.len() - 1] {
            assert!(l.ends_with(['/', '-', '_', '.', ':']), "a line ends inside a word: {l:?} of {lines:?}");
        }
    }

    #[test]
    fn a_long_word_with_no_separator_still_breaks_by_letters() {
        let mut f = Fonts::new();
        let lines = f.wrap(px(16), "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz", 90, 6);
        assert!(lines.len() >= 2 && lines.concat() == "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz", "{lines:?}");
    }
}

#[cfg(test)]
mod digit_tests {
    use super::*;

    /// Y5: часы и счётчики не дёргаются: у цифр одна ширина (табличные) в шрифтах интерфейса
    #[test]
    fn digits_have_one_width() {
        let mut f = Fonts::new();
        for face in [PX, px(16), px(24), px(48)] {
            let w: Vec<i32> = "0123456789".chars().map(|c| f.width(face, &c.to_string())).collect();
            assert!(w.iter().all(|&x| x == w[0]), "{face:?}: digit widths differ {w:?}");
        }
    }

    /// промах fc-match помнится: вторая сборка шрифтов с тем же неустановленным семейством не запускает fc-match
    #[test]
    fn a_missing_family_is_not_asked_again() {
        let pat = "yarro-no-such-family-7f3a";
        assert_eq!(super::fc_find(pat, Some(pat)), None);
        let before = super::MISSED.lock().unwrap().iter().filter(|((p, _), _)| p == pat).count();
        assert_eq!(before, 1);
        assert_eq!(super::fc_find(pat, Some(pat)), None);
        assert_eq!(super::MISSED.lock().unwrap().iter().filter(|((p, _), _)| p == pat).count(), 1, "the second miss is answered from memory");
    }
}
