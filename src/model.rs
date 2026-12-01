//! Core data model: songs, canvas designs, service items and the scene sent to outputs.

use serde::{Deserialize, Serialize};

/// Logical size of every canvas / output scene. Outputs scale it to fit.
pub const CANVAS_W: f32 = 1280.0;
pub const CANVAS_H: f32 = 720.0;

pub fn make_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut x = id_seed() ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    // xorshift has a fixed point at 0
    if x == 0 {
        x = 0x2545_F491_4F6C_DD1D;
    }
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut s = String::with_capacity(16);
    for _ in 0..16 {
        // xorshift
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push(CHARS[(x % CHARS.len() as u64) as usize] as char);
    }
    s
}

/// Time and process id: differ between runs of the program.
#[cfg(not(target_arch = "wasm32"))]
fn id_seed() -> u64 {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    nanos ^ (std::process::id() as u64) << 32
}

/// In the browser (the web edition) there is no system clock or process id in `std`: the
/// page's clock and random numbers.
#[cfg(target_arch = "wasm32")]
fn id_seed() -> u64 {
    let now = js_sys::Date::now() as u64;
    let r = (js_sys::Math::random() * u32::MAX as f64) as u64;
    now ^ r << 32
}

/// RGBA color, not premultiplied.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const WHITE: Rgba = Rgba([255, 255, 255, 255]);
    pub const BLACK: Rgba = Rgba([0, 0, 0, 255]);
    pub const RED: Rgba = Rgba([255, 0, 0, 255]);
    pub const TRANSPARENT: Rgba = Rgba([0, 0, 0, 0]);

    pub fn to_color32(self) -> eframe::egui::Color32 {
        let [r, g, b, a] = self.0;
        eframe::egui::Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    pub fn from_color32(c: eframe::egui::Color32) -> Self {
        Rgba(c.to_srgba_unmultiplied())
    }

    /// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(..)`, `rgba(..)` and a few color names.
    pub fn parse(s: &str) -> Option<Rgba> {
        let s = s.trim().to_ascii_lowercase();
        if s.is_empty() || s == "transparent" || s == "none" {
            return Some(Rgba::TRANSPARENT);
        }
        if let Some(hex) = s.strip_prefix('#') {
            let v: Vec<u8> = hex.bytes().filter_map(|b| (b as char).to_digit(16).map(|d| d as u8)).collect();
            return match v.len() {
                3 => Some(Rgba([v[0] * 17, v[1] * 17, v[2] * 17, 255])),
                6 => Some(Rgba([v[0] * 16 + v[1], v[2] * 16 + v[3], v[4] * 16 + v[5], 255])),
                8 => Some(Rgba([v[0] * 16 + v[1], v[2] * 16 + v[3], v[4] * 16 + v[5], v[6] * 16 + v[7]])),
                _ => None,
            };
        }
        if let Some(inner) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")) {
            let parts: Vec<f32> = inner.trim_end_matches(')').split(',').filter_map(|p| p.trim().parse().ok()).collect();
            if parts.len() >= 3 {
                let a = parts.get(3).map(|a| (a * 255.0).round() as u8).unwrap_or(255);
                return Some(Rgba([parts[0] as u8, parts[1] as u8, parts[2] as u8, a]));
            }
            return None;
        }
        Some(match s.as_str() {
            "white" => Rgba::WHITE,
            "black" => Rgba::BLACK,
            "red" => Rgba::RED,
            "green" => Rgba([0, 128, 0, 255]),
            "lime" => Rgba([0, 255, 0, 255]),
            "blue" => Rgba([0, 0, 255, 255]),
            "yellow" => Rgba([255, 255, 0, 255]),
            "orange" => Rgba([255, 165, 0, 255]),
            "gray" | "grey" => Rgba([128, 128, 128, 255]),
            "purple" => Rgba([128, 0, 128, 255]),
            _ => return None,
        })
    }
}

// ---------------------------------------------------------------------------
// Canvas designs

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontStyle {
    #[default]
    Proportional,
    Monospace,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ObjectKind {
    Text {
        text: String,
        font_size: f32,
        color: Rgba,
        align: HAlign,
        font: FontStyle,
    },
    Rect {
        fill: Rgba,
        stroke: Rgba,
        stroke_width: f32,
        corner_radius: f32,
    },
    Ellipse {
        fill: Rgba,
        stroke: Rgba,
        stroke_width: f32,
    },
    /// `media` is a file name inside the media store.
    Image {
        media: String,
        /// 0.0 (invisible) – 1.0 (as the picture is; its own transparency always counts).
        #[serde(default = "full_opacity", skip_serializing_if = "is_full_opacity")]
        opacity: f32,
    },
}

fn full_opacity() -> f32 {
    1.0
}

fn is_full_opacity(o: &f32) -> bool {
    *o >= 1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasObject {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: ObjectKind,
}

impl CanvasObject {
    pub fn rect(&self) -> eframe::egui::Rect {
        eframe::egui::Rect::from_min_size(eframe::egui::pos2(self.x, self.y), eframe::egui::vec2(self.w, self.h))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasDoc {
    pub background: Rgba,
    pub objects: Vec<CanvasObject>,
}

impl Default for CanvasDoc {
    fn default() -> Self {
        Self { background: Rgba::WHITE, objects: Vec::new() }
    }
}

impl CanvasDoc {
    pub fn media(&self) -> impl Iterator<Item = &str> {
        self.objects.iter().filter_map(|o| match &o.kind {
            ObjectKind::Image { media, .. } => Some(media.as_str()),
            _ => None,
        })
    }
}

/// A saved slide design in the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub id: String,
    pub name: String,
    pub doc: CanvasDoc,
}

// ---------------------------------------------------------------------------
// Songs

/// One part of a song (verse, chorus, ...). `tag` is a slide mark code (see
/// [`crate::settings::SlideMark`]) such as `V`, `C`, `B` or a custom code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SongPart {
    pub tag: String,
    #[serde(default)]
    pub number: u32,
    pub text: String,
    /// Texts of the song's extra columns (see [`Song::columns`]): index 0 is column 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub translations: Vec<String>,
}

/// Splits a text into slides on lines containing only `---` or `[---]`.
pub fn split_pages(text: &str) -> Vec<String> {
    let mut pages = vec![String::new()];
    for line in text.lines() {
        let l = line.trim();
        if l == "---" || l == "[---]" {
            pages.push(String::new());
        } else {
            let p = pages.last_mut().unwrap();
            if !p.is_empty() {
                p.push('\n');
            }
            p.push_str(line);
        }
    }
    pages.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

impl SongPart {
    /// Short id used in verse orders and on slide badges, e.g. `V1`, `C`, `C2`.
    pub fn code(&self) -> String {
        if self.number == 0 || (self.number == 1 && self.tag != "V") { self.tag.clone() } else { format!("{}{}", self.tag, self.number) }
    }

    /// Text split into slides on lines containing only `---` or `[---]`.
    pub fn pages(&self) -> Vec<String> {
        split_pages(&self.text)
    }

    /// Text of a column: 0 is the main text, 1.. the translations.
    pub fn column_text(&self, column: usize) -> &str {
        if column == 0 { &self.text } else { self.translations.get(column - 1).map(String::as_str).unwrap_or("") }
    }

    pub fn column_text_mut(&mut self, column: usize) -> &mut String {
        if column == 0 {
            return &mut self.text;
        }
        if self.translations.len() < column {
            self.translations.resize(column, String::new());
        }
        &mut self.translations[column - 1]
    }

    /// Slides of this part with the texts of the given columns side by side:
    /// slide `i` holds page `i` of every column (empty where a column has fewer pages).
    pub fn column_pages(&self, columns: &[usize]) -> Vec<Vec<String>> {
        let per: Vec<Vec<String>> = columns.iter().map(|&c| split_pages(self.column_text(c))).collect();
        let n = per.iter().map(Vec::len).max().unwrap_or(0);
        (0..n).map(|i| per.iter().map(|p| p.get(i).cloned().unwrap_or_default()).collect()).collect()
    }
}

/// A text column of a song, e.g. one language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SongColumn {
    pub name: String,
    /// Shown on the slides.
    #[serde(default = "yes")]
    pub show: bool,
}

fn yes() -> bool {
    true
}

/// How several shown columns are placed on a slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnLayout {
    SideBySide,
    /// One below the other, an empty line between them (the default since 0.3.0).
    #[default]
    Stacked,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub copyright: String,
    #[serde(default)]
    pub ccli: String,
    pub parts: Vec<SongPart>,
    /// Space separated part codes, e.g. `V1 C V2 C B C`. Empty = parts in order.
    #[serde(default)]
    pub order: String,
    /// Text columns (e.g. languages). Empty = one unnamed column. Column 0 is
    /// [`SongPart::text`], column `k` is `SongPart::translations[k - 1]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<SongColumn>,
    #[serde(default)]
    pub column_layout: ColumnLayout,
}

impl Song {
    pub fn new() -> Self {
        Self { id: make_id(), ..Default::default() }
    }

    /// Parts in presentation order.
    pub fn ordered_parts(&self) -> Vec<&SongPart> {
        let codes: Vec<&str> = self.order.split_whitespace().collect();
        if codes.is_empty() {
            return self.parts.iter().collect();
        }
        let ordered: Vec<&SongPart> = codes.iter().filter_map(|c| self.parts.iter().find(|p| p.code().eq_ignore_ascii_case(c))).collect();
        if ordered.is_empty() { self.parts.iter().collect() } else { ordered }
    }

    /// The song's slides (as made from [`Self::ordered_parts`], each part's pages in turn) in
    /// the order of its rows (cells), as the editors list them: each part that is sung once, at
    /// the first time it is sung, its pages in turn. A part not sung has no slide; a part sung
    /// again adds nothing. The slide keys step through this (cell to cell one by one).
    pub fn cell_walk(&self) -> Vec<usize> {
        let shown = self.shown_columns();
        // where each sung part starts among the slides, and its number of pages
        let mut runs: Vec<(&SongPart, usize, usize)> = Vec::new();
        let mut at = 0;
        for part in self.ordered_parts() {
            let n = part.column_pages(&shown).len();
            runs.push((part, at, n));
            at += n;
        }
        let mut walk = Vec::new();
        for part in &self.parts {
            if let Some((_, start, n)) = runs.iter().find(|(p, _, _)| std::ptr::eq(*p, part)) {
                walk.extend(*start..*start + *n);
            }
        }
        walk
    }

    /// The slide the slide keys go to from slide `current` (see [`Self::cell_walk`]): the next /
    /// previous cell, `None` at the last / first one. A slide of a part sung again counts as
    /// the same page of its first time.
    pub fn cell_step(&self, current: usize, forward: bool) -> Option<usize> {
        let walk = self.cell_walk();
        let shown = self.shown_columns();
        // the part and page of `current`, then the same page the first time that part is sung
        let mut at = 0;
        let mut same = None;
        let mut first_start: Vec<(&SongPart, usize)> = Vec::new();
        for part in self.ordered_parts() {
            let n = part.column_pages(&shown).len();
            let start = match first_start.iter().find(|(p, _)| std::ptr::eq(*p, part)) {
                Some((_, s)) => *s,
                None => {
                    first_start.push((part, at));
                    at
                }
            };
            if (at..at + n).contains(&current) {
                same = Some(start + (current - at));
                break;
            }
            at += n;
        }
        let pos = same.and_then(|s| walk.iter().position(|&w| w == s));
        match pos {
            Some(k) if forward => walk.get(k + 1).copied(),
            Some(k) => k.checked_sub(1).and_then(|k| walk.get(k).copied()),
            None => walk.first().copied(),
        }
    }

    /// The row (index into [`Self::parts`]) each of the song's slides (as made from
    /// [`Self::ordered_parts`], each part's pages in turn) shows. Two rows with the same code
    /// (e.g. two `V1` rows) each have their own slides.
    pub fn slide_rows(&self) -> Vec<usize> {
        let shown = self.shown_columns();
        let mut rows = Vec::new();
        for part in self.ordered_parts() {
            let row = self.parts.iter().position(|p| std::ptr::eq(p, part)).unwrap_or(0);
            rows.extend(std::iter::repeat_n(row, part.column_pages(&shown).len()));
        }
        rows
    }

    pub fn footer(&self) -> String {
        let mut f = self.title.clone();
        if !self.author.is_empty() {
            f.push_str(" — ");
            f.push_str(&self.author);
        }
        if !self.copyright.is_empty() {
            f.push_str(" © ");
            f.push_str(&self.copyright);
        }
        f
    }

    pub fn column_count(&self) -> usize {
        self.columns.len().max(1)
    }

    /// Columns shown on slides; with no column selected the first one is shown.
    pub fn shown_columns(&self) -> Vec<usize> {
        let v: Vec<usize> = self.columns.iter().enumerate().filter(|(_, c)| c.show).map(|(i, _)| i).collect();
        if v.is_empty() { vec![0] } else { v }
    }

    /// Adds a text column; the first added column also names the existing text.
    pub fn add_column(&mut self, name: String, first_name: String) {
        if self.columns.is_empty() {
            self.columns.push(SongColumn { name: first_name, show: true });
        }
        self.columns.push(SongColumn { name, show: true });
    }

    /// Removes a column and its texts. Removing column 0 makes column 1 the main text.
    pub fn remove_column(&mut self, column: usize) {
        if column >= self.column_count() {
            return;
        }
        for p in &mut self.parts {
            if column == 0 {
                p.text = if p.translations.is_empty() { String::new() } else { p.translations.remove(0) };
            } else if column - 1 < p.translations.len() {
                p.translations.remove(column - 1);
            }
        }
        if column < self.columns.len() {
            self.columns.remove(column);
        }
        if self.columns.len() == 1 {
            self.columns.clear();
        }
    }

    /// True if any part's text in any column contains `folded` (see [`crate::storage::fold`]).
    pub fn text_matches(&self, folded: &str) -> bool {
        self.parts.iter().any(|p| {
            crate::storage::fold(&p.text).contains(folded) || p.translations.iter().any(|t| crate::storage::fold(t).contains(folded))
        })
    }

    /// Next free number for a part with the given tag.
    pub fn next_number(&self, tag: &str) -> u32 {
        self.parts.iter().filter(|p| p.tag == tag).map(|p| p.number.max(1)).max().map(|n| n + 1).unwrap_or(1)
    }

    /// Adds an empty row (part) with the mark `tag`, numbered as the Songs tab does: verses
    /// from 1, the first of another mark without a number (C, then C2, …).
    pub fn add_row(&mut self, tag: &str) {
        let number = self.next_number(tag);
        let number = if tag != "V" && number == 1 { 0 } else { number };
        self.parts.push(SongPart { tag: tag.to_string(), number, text: String::new(), translations: Vec::new() });
    }

    /// The rows as the `song-item` command lists them: `n. CODE: column 1 | column 2`, a line
    /// break in a text shown as ` / `.
    pub fn rows_listing(&self) -> String {
        let columns = self.column_count();
        self.parts
            .iter()
            .enumerate()
            .map(|(n, part)| {
                let texts: Vec<String> = (0..columns).map(|c| part.column_text(c).replace('\n', " / ")).collect();
                format!("{}. {}: {}", n + 1, part.code(), texts.join(" | "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A file size for people: `1.5 kB`, `315 MB` (powers of 1000).
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "kB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

// ---------------------------------------------------------------------------
// Bible passage attached to a service

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PassageVerse {
    pub book: String,
    pub chapter: u32,
    pub verse: u32,
    pub text: String,
    /// Canonical book number (1 = Genesis … 66 = Revelation); 0 = unknown (older files).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub book_number: u32,
    /// The verse in the further shown translations ([`Passage::extra_bibles`]), in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub reference: String,
    pub version: String,
    pub verses: Vec<PassageVerse>,
    /// Id of the bible the verses are from; empty = older files (found by `version` then).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bible: String,
    /// Further translations shown below the main one (bible ids, one per language).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_bibles: Vec<String>,
    /// Their abbreviations (for the reference under the text).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_versions: Vec<String>,
    /// The whole bible (Bible tab › Add whole Bible): its verses are only the chapter it
    /// opens at; any verse of the bible is shown from its lists. Its title stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

impl Passage {
    /// All shown translations' bible ids: the main one first.
    pub fn shown_bibles(&self) -> Vec<String> {
        std::iter::once(self.bible.clone()).chain(self.extra_bibles.iter().cloned()).collect()
    }
}

/// The reference of verses `from` – `to` ((chapter, verse) pairs) of `book` with the parts
/// chosen in the settings, e.g. `John 3:16-18`, `3:16`, `John` (`sep` = `:` or `,`).
pub fn verse_reference(book: &str, from: (u32, u32), to: (u32, u32), parts: &ReferenceParts, sep: &str) -> String {
    let mut out = String::new();
    if parts.book && !book.is_empty() {
        out.push_str(book);
    }
    let place = match (parts.chapter, parts.verse) {
        (true, true) if from == to => format!("{}{sep}{}", from.0, from.1),
        (true, true) if from.0 == to.0 => format!("{}{sep}{}-{}", from.0, from.1, to.1),
        (true, true) => format!("{}{sep}{}-{}{sep}{}", from.0, from.1, to.0, to.1),
        (true, false) if from.0 == to.0 => from.0.to_string(),
        (true, false) => format!("{}-{}", from.0, to.0),
        (false, true) if from == to => from.1.to_string(),
        (false, true) => format!("{}-{}", from.1, to.1),
        (false, false) => String::new(),
    };
    if !place.is_empty() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&place);
    }
    out
}

/// A picture behind the slides of a service or of one service item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackgroundPicture {
    /// Name in the media store.
    pub media: String,
    /// Size of the picture in pixels (to cover the slide without stretching it).
    pub width: u32,
    pub height: u32,
}

impl BackgroundPicture {
    /// The picture as a canvas object covering the whole slide (centered; what sticks out is cut).
    pub fn object(&self) -> CanvasObject {
        let (w, h) = (self.width.max(1) as f32, self.height.max(1) as f32);
        let s = (CANVAS_W / w).max(CANVAS_H / h);
        let (w, h) = (w * s, h * s);
        CanvasObject {
            id: format!("background-{}", self.media),
            x: (CANVAS_W - w) / 2.0,
            y: (CANVAS_H - h) / 2.0,
            w,
            h,
            kind: ObjectKind::Image { media: self.media.clone(), opacity: 1.0 },
        }
    }
}

// ---------------------------------------------------------------------------
// Service (the whole presentation for an event)

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ItemKind {
    Song(Song),
    Design(Design),
    Bible(Passage),
    /// Free text slides, split like song parts.
    Text {
        title: String,
        text: String,
    },
    /// A video file played on the outputs.
    Video(Video),
}

/// A video in the service. `media` and `poster` are names in the media store.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Video {
    pub title: String,
    pub media: String,
    /// A still picture of the video (PNG), shown in previews and before playing.
    #[serde(default)]
    pub poster: Option<String>,
    /// Length in seconds (0 = unknown).
    #[serde(default)]
    pub duration: f64,
    /// Start again at the end.
    #[serde(default)]
    pub looped: bool,
    /// Play without sound.
    #[serde(default)]
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub id: String,
    pub kind: ItemKind,
    #[serde(default)]
    pub notes: String,
    /// The name shown for this item in the service (F2 / Rename); empty = its own title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A picture under this item's text slides and its designs with a transparent background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<BackgroundPicture>,
}

impl ServiceItem {
    pub fn new(kind: ItemKind) -> Self {
        Self { id: make_id(), kind, notes: String::new(), name: String::new(), background: None }
    }

    /// The title shown in the service: the name it was renamed to, else its own title.
    pub fn title(&self) -> String {
        if self.name.trim().is_empty() { self.own_title() } else { self.name.clone() }
    }

    /// The title of what the item holds (song title, design name, ...).
    pub fn own_title(&self) -> String {
        match &self.kind {
            ItemKind::Song(s) => s.title.clone(),
            ItemKind::Design(d) => d.name.clone(),
            ItemKind::Bible(p) => format!("{} ({})", p.reference, p.version),
            ItemKind::Text { title, .. } => title.clone(),
            ItemKind::Video(v) => v.title.clone(),
        }
    }

    pub fn icon(&self) -> &'static str {
        match &self.kind {
            ItemKind::Song(_) => "♪",
            ItemKind::Design(_) => "▣",
            ItemKind::Bible(_) => "✝",
            ItemKind::Text { .. } => "¶",
            ItemKind::Video(_) => "🎞",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Service {
    pub items: Vec<ServiceItem>,
    /// A picture under every text slide of the service (not under pictures with transparency).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<BackgroundPicture>,
}

/// Everything needed to show one slide; shown in previews, the output window and
/// sent over the network to canvas clients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Scene {
    Blank,
    Canvas(CanvasDoc),
    Text(TextScene),
    Video(VideoScene),
}

/// A video on the outputs, with its playback state at the moment it was sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoScene {
    pub media: String,
    #[serde(default)]
    pub poster: Option<String>,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub looped: bool,
    #[serde(default)]
    pub muted: bool,
    /// Where playback starts (seconds), or where it stands while paused.
    #[serde(default)]
    pub position: f64,
    #[serde(default)]
    pub paused: bool,
    /// Changes whenever playback is (re)started, paused or moved, so every output
    /// starts its player again from `position`.
    #[serde(default)]
    pub token: u64,
}

impl VideoScene {
    pub fn new(v: &Video) -> Self {
        Self {
            media: v.media.clone(),
            poster: v.poster.clone(),
            duration: v.duration,
            looped: v.looped,
            muted: v.muted,
            position: 0.0,
            paused: false,
            token: 0,
        }
    }

    /// The position `elapsed` seconds after this state was sent.
    pub fn position_after(&self, elapsed: f64) -> f64 {
        let pos = if self.paused { self.position } else { self.position + elapsed };
        if self.duration > 0.0 { if self.looped { pos % self.duration } else { pos.min(self.duration) } } else { pos }
    }

    /// Playing and past the end (not looped).
    pub fn ended_after(&self, elapsed: f64) -> bool {
        !self.paused && !self.looped && self.duration > 0.0 && self.position + elapsed >= self.duration
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextScene {
    pub text: String,
    /// Texts of further columns (other languages), drawn next to / below `text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
    #[serde(default)]
    pub layout: ColumnLayout,
    pub footer: String,
    pub style: TextStyle,
    /// Optional design drawn behind the text.
    pub background: Option<CanvasDoc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub background: Rgba,
    pub color: Rgba,
    pub max_font_size: f32,
    /// Size of the additional info (bible reference, song title / author).
    pub footer_size: f32,
    /// Whether the additional info is shown.
    pub show_footer: bool,
    pub shadow: bool,
    /// Where the text goes up and down on the slide.
    #[serde(default = "middle")]
    pub text_valign: VAlign,
    /// Alignment of the text's lines.
    #[serde(default)]
    pub text_halign: HAlign,
    /// Free space around the text, in canvas points (of 1920 × 1080).
    #[serde(default = "default_margin")]
    pub margin: f32,
    /// Where the additional info goes.
    #[serde(default)]
    pub footer_position: FooterPosition,
    #[serde(default)]
    pub footer_align: HAlign,
}

fn middle() -> VAlign {
    VAlign::Middle
}

fn default_margin() -> f32 {
    40.0
}

/// Where the additional info (reference, song title) of a text slide goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FooterPosition {
    /// Right below the text (a line of space between).
    #[default]
    BelowText,
    /// At the top edge of the slide.
    Top,
    /// At the bottom edge of the slide.
    Bottom,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            background: Rgba::BLACK,
            color: Rgba::WHITE,
            max_font_size: 64.0,
            footer_size: 32.0,
            show_footer: false,
            shadow: true,
            text_valign: VAlign::Middle,
            text_halign: HAlign::Center,
            margin: default_margin(),
            footer_position: FooterPosition::BelowText,
            footer_align: HAlign::Center,
        }
    }
}

/// Which parts of a bible verse's reference are shown with it (Settings › Display).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceParts {
    pub book: bool,
    pub chapter: bool,
    pub verse: bool,
    /// The translation's abbreviation, e.g. (KJV).
    pub translation: bool,
}

impl Default for ReferenceParts {
    fn default() -> Self {
        Self { book: true, chapter: true, verse: true, translation: true }
    }
}

impl Scene {
    pub fn media(&self) -> Vec<String> {
        match self {
            Scene::Blank => vec![],
            Scene::Canvas(doc) => doc.media().map(String::from).collect(),
            Scene::Text(t) => t.background.iter().flat_map(|d| d.media().map(String::from)).collect(),
            // the poster first: it is shown while the (large) video is still on its way
            Scene::Video(v) => v.poster.iter().cloned().chain(std::iter::once(v.media.clone())).collect(),
        }
    }
}

/// A slide of a service item, ready to display.
#[derive(Clone, Debug)]
pub struct Slide {
    /// Part code for songs (`V1`, `C`...), verse reference for bibles.
    pub label: String,
    /// Slide mark tag (songs only), used for jump shortcuts.
    pub tag: Option<String>,
    pub number: u32,
    pub scene: Scene,
}

// ---------------------------------------------------------------------------
// Alerts (a message running across the output over whatever is shown)

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertDirection {
    /// Enters on the right, runs to the left.
    #[default]
    RightToLeft,
    LeftToRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertFont {
    #[default]
    Sans,
    Serif,
    Monospace,
}

/// Look of alerts (Settings → Alerts).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertStyle {
    /// Font size in canvas points (the canvas is 1280×720).
    pub font_size: f32,
    pub color: Rgba,
    pub font: AlertFont,
    /// The strip under the text (may be transparent).
    pub background: Rgba,
    pub valign: VAlign,
    pub direction: AlertDirection,
    /// Canvas points per second.
    pub speed: f32,
    /// Seconds the alert runs; 0 = until stopped. It always runs at least once across.
    pub timeout: f32,
}

impl Default for AlertStyle {
    fn default() -> Self {
        Self {
            font_size: 44.0,
            color: Rgba::WHITE,
            font: AlertFont::Sans,
            background: Rgba([160, 0, 0, 220]),
            valign: VAlign::Bottom,
            direction: AlertDirection::RightToLeft,
            speed: 220.0,
            timeout: 15.0,
        }
    }
}

/// An alert as sent to the outputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub text: String,
    pub style: AlertStyle,
    /// How long it runs, in seconds from when an output receives it; 0 = until stopped.
    pub duration: f32,
}

/// Where the clock sits on the output: always at an edge of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockPosition {
    /// Bottom left corner.
    Left,
    #[default]
    BottomMiddle,
    TopMiddle,
    /// Bottom right corner.
    Right,
}

/// Size of the clock's dots. The names are kept from the saved settings; shown as
/// small (`Tiny`), medium (`Small`) and large (`Medium`). The old `Large` became `Medium`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockSize {
    /// The smallest dots: a third of `Small`, without an outline.
    Tiny,
    Small,
    #[default]
    #[serde(alias = "Large")]
    Medium,
}

/// The clock on the output (Settings → Clock on the output). See [`crate::clock`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockStyle {
    /// Show the encoded clock (three coloured dots).
    pub show: bool,
    /// Also show the time as plain digits (only together with `show`).
    pub plain: bool,
    /// Opacity in percent: 100, 80 or 50.
    pub opacity: u8,
    pub position: ClockPosition,
    pub size: ClockSize,
}

impl Default for ClockStyle {
    fn default() -> Self {
        Self { show: false, plain: false, opacity: 100, position: ClockPosition::default(), size: ClockSize::default() }
    }
}
