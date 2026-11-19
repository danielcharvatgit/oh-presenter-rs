//! Import and export of songs, designs and services.
//!
//! * own formats: `.ohsvc` service (zip: `service.json` + `media/*`), `.ohdesign`,
//!   `.ohbackup` (zip of the whole library)
//! * OpenLP: OpenLyrics XML songs, `.osz` service files, `songs.sqlite` database
//! * ChordPro and plain-text songs
//! * legacy oh-presenter files: `.ohpres`, `.ohdata`, `.ohcanvas`

use crate::model::*;
use crate::storage::{self, paths, store_media_bytes};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::Path;

pub use crate::song_formats::*;

/// Reads a zip file. With `own_media` (the program's own services, designs and backups) the
/// media entries (`media/<name>`) go into the media store part by part, so big videos never
/// have to fit into memory; every other entry is read whole, after a size check
/// ([`storage::MAX_DOCUMENT`]). OpenLP services keep their files under their original paths
/// (`media/usb/pic.png` too): they are read like the rest.
fn read_zip(path: &Path, own_media: bool) -> Res<Vec<(String, Vec<u8>)>> {
    let file = std::fs::File::open(path).map_err(err)?;
    let mut zip = zip::ZipArchive::new(file).map_err(err)?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(err)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().map_err(err)?.to_string();
        // the media store's names: a content hash and an extension, never a path
        if let Some(m) = name.strip_prefix("media/").filter(|m| own_media && is_media_name(m)) {
            storage::store_media_stream(m, &mut f).map_err(err)?;
            continue;
        }
        out.push((name.clone(), read_entry(&name, f.size(), &mut f)?));
    }
    Ok(out)
}

/// A file name of the media store (no folders, nothing hidden).
fn is_media_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\'])
}

/// An archive entry read whole: refused when it says (`declared`) or turns out to be bigger
/// than [`storage::MAX_DOCUMENT`].
fn read_entry(name: &str, declared: u64, reader: &mut dyn Read) -> Res<Vec<u8>> {
    let max = storage::MAX_DOCUMENT;
    if declared > max {
        return Err(storage::too_big(name, declared, max));
    }
    let mut buf = Vec::new();
    reader.take(max + 1).read_to_end(&mut buf).map_err(err)?;
    if buf.len() as u64 > max {
        return Err(storage::too_big(name, buf.len() as u64, max));
    }
    Ok(buf)
}

/// What goes into a zip file: bytes, or a file on disk (copied part by part).
enum Entry {
    Bytes(String, Vec<u8>),
    File(String, std::path::PathBuf),
}

fn write_zip(path: &Path, entries: &[Entry]) -> Res<()> {
    storage::write_atomic_with(path, true, &mut |file| {
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for entry in entries {
            match entry {
                Entry::Bytes(name, bytes) => {
                    zip.start_file(name.as_str(), opts)?;
                    zip.write_all(bytes)?;
                }
                Entry::File(name, from) => {
                    // media of a service that is not there any more is left out (as before);
                    // a file that is there but cannot be read is an error
                    if !from.exists() {
                        continue;
                    }
                    let mut f = std::fs::File::open(from)?;
                    // big media (videos) may be more than 4 GB, also once compressed (with a margin)
                    zip.start_file(name.as_str(), opts.large_file(f.metadata()?.len() >= (u32::MAX as u64) - (64 << 20)))?;
                    std::io::copy(&mut f, &mut zip)?;
                }
            }
        }
        zip.finish()?;
        Ok(())
    })
    .map_err(err)
}

/// Imports a song file, choosing the format by extension / content.
pub fn import_song_file(path: &Path) -> Res<Vec<Song>> {
    let ext = ext_of(&path.to_string_lossy());
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match ext.as_str() {
        "sqlite" | "db" => import_openlp_songs_db(path),
        "ohdata" => import_ohdata(path),
        _ => {
            let bytes = storage::read_limited(path, storage::MAX_DOCUMENT)?;
            let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
            if text.trim_start().starts_with('<') {
                Ok(vec![song_from_openlyrics(&text)?])
            } else if matches!(ext.as_str(), "cho" | "chordpro" | "chopro" | "crd" | "pro")
                || text.contains("{title")
                || text.contains("{t:")
            {
                Ok(vec![song_from_chordpro(&text, &stem)])
            } else {
                Ok(vec![song_from_text(&text, &stem)])
            }
        }
    }
}

/// Imports all songs from an OpenLP `songs.sqlite` database.
pub fn import_openlp_songs_db(path: &Path) -> Res<Vec<Song>> {
    let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, lyrics, verse_order, copyright, ccli_number FROM songs WHERE \"temporary\" IS NULL OR \"temporary\" = 0",
        )
        .or_else(|_| conn.prepare("SELECT id, title, lyrics, verse_order, copyright, ccli_number FROM songs"))
        .map_err(err)?;
    let rows: Vec<(i64, String, String, String, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                r.get::<_, Option<String>>(5)?.unwrap_or_default(),
            ))
        })
        .map_err(err)?
        .flatten()
        .collect();
    let mut authors_stmt = conn
        .prepare("SELECT a.display_name FROM authors a JOIN authors_songs s ON s.author_id = a.id WHERE s.song_id = ?1")
        .map_err(err)?;
    let mut out = Vec::new();
    for (id, title, lyrics, order, copyright, ccli) in rows {
        let mut song = Song::new();
        song.title = title;
        song.copyright = copyright;
        song.ccli = ccli;
        song.author = authors_stmt
            .query_map([id], |r| r.get::<_, String>(0))
            .map(|it| it.flatten().collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        // <song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[...]]></verse>...
        if let Ok(doc) = roxmltree::Document::parse(&lyrics) {
            for v in doc.descendants().filter(|n| n.tag_name().name() == "verse") {
                let (tag, _) = split_part_name(v.attribute("type").unwrap_or("v"));
                let number = v.attribute("label").and_then(|l| l.parse().ok()).unwrap_or(1);
                let number = if tag != "V" && number == 1 { 0 } else { number };
                let text: String = v.children().filter_map(|c| c.text()).collect::<String>().replace("[---]", "\n---\n");
                song.parts.push(SongPart { tag, number, text: text.trim().to_string(), translations: Vec::new() });
            }
        } else if lyrics.contains("<song") {
            // OpenLyrics stored directly
            if let Ok(s) = song_from_openlyrics(&lyrics) {
                song.parts = s.parts;
            }
        }
        song.order = convert_order(&order, &song.parts);
        out.push(song);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Legacy oh-presenter files

/// `.ohdata`: `[{id, name, data: [{id, name, value}]}]` — each data set becomes a song.
pub fn import_ohdata(path: &Path) -> Res<Vec<Song>> {
    let v: Value = serde_json::from_slice(&storage::read_limited(path, storage::MAX_DOCUMENT)?).map_err(err)?;
    Ok(songs_from_datasets(&v))
}

fn songs_from_datasets(v: &Value) -> Vec<Song> {
    let mut out = Vec::new();
    for set in v.as_array().into_iter().flatten() {
        let mut song = Song::new();
        song.title = set["name"].as_str().unwrap_or("?").to_string();
        for item in set["data"].as_array().into_iter().flatten() {
            let Some(text) = item["value"].as_str() else { continue };
            let name = item["name"].as_str().unwrap_or("");
            let (mut tag, mut number) = split_part_name(name);
            if tag.len() > 1 {
                // free form names like "sloka" or "refrén"
                let f = storage::fold(name);
                tag = if f.starts_with("ref") || f.starts_with("chor") { "C".into() } else { "V".into() };
                number = 0;
            }
            if number == 0 {
                number = song.next_number(&tag);
                if tag != "V" && number == 1 {
                    number = 0;
                }
            }
            song.parts.push(SongPart { tag, number, text: text.to_string(), translations: Vec::new() });
        }
        out.push(song);
    }
    out
}

/// Converts a fabric.js canvas (oh-presenter's `.ohcanvas` / slides) into a design.
/// `image_src` maps an image `src` to a media name.
fn canvas_from_fabric(v: &Value, image_src: &mut dyn FnMut(&str) -> Option<String>) -> CanvasDoc {
    let mut doc = CanvasDoc::default();
    if let Some(bg) = v["background"].as_str().and_then(Rgba::parse) {
        doc.background = bg;
    }
    for o in v["objects"].as_array().into_iter().flatten() {
        let f = |k: &str, d: f64| o[k].as_f64().unwrap_or(d) as f32;
        let (sx, sy) = (f("scaleX", 1.0), f("scaleY", 1.0));
        let mut w = f("width", 100.0) * sx;
        let mut h = f("height", 100.0) * sy;
        let ty = o["type"].as_str().unwrap_or("");
        if ty == "circle" {
            let r = f("radius", 50.0);
            w = r * 2.0 * sx;
            h = r * 2.0 * sy;
        }
        let mut x = f("left", 0.0);
        let mut y = f("top", 0.0);
        if o["originX"].as_str() == Some("center") {
            x -= w / 2.0;
        }
        if o["originY"].as_str() == Some("center") {
            y -= h / 2.0;
        }
        let color = |k: &str| o[k].as_str().and_then(Rgba::parse).unwrap_or(Rgba::TRANSPARENT);
        let stroke_width = if o["stroke"].is_null() { 0.0 } else { f("strokeWidth", 0.0) };
        let kind = match ty {
            "rect" => ObjectKind::Rect { fill: color("fill"), stroke: color("stroke"), stroke_width, corner_radius: f("rx", 0.0) },
            "circle" | "ellipse" => ObjectKind::Ellipse { fill: color("fill"), stroke: color("stroke"), stroke_width },
            "i-text" | "text" | "textbox" => {
                let fill = o["fill"].as_str().and_then(Rgba::parse).unwrap_or(Rgba::BLACK);
                let align = match o["textAlign"].as_str() {
                    Some("center") => HAlign::Center,
                    Some("right") => HAlign::Right,
                    _ => HAlign::Left,
                };
                ObjectKind::Text {
                    text: o["text"].as_str().unwrap_or("").to_string(),
                    font_size: f("fontSize", 40.0) * sy,
                    color: fill,
                    align,
                    font: FontStyle::Proportional,
                }
            }
            "image" | "video" => match o["src"].as_str().and_then(&mut *image_src) {
                Some(media) => ObjectKind::Image { media, opacity: 1.0 },
                None => continue,
            },
            _ => continue,
        };
        doc.objects.push(CanvasObject { id: o["id"].as_str().map(String::from).unwrap_or_else(make_id), x, y, w, h, kind });
    }
    doc
}

/// Images in old canvases point to oh-presenter's local cache web server; map them back to the cache folder.
fn legacy_cache_image(src: &str) -> Option<String> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from)?;
    let name = base_name(src);
    let path = home.join(".oh-presenter/cache/files").join(name);
    let bytes = storage::read_limited(&path, storage::MAX_PICTURE).ok()?;
    // cached files lost their extension ("photo_jpg"), guess it from the name
    let ext = name.rsplit('_').next().unwrap_or("png");
    store_media_bytes(&bytes, ext).ok()
}

pub fn import_ohcanvas(path: &Path) -> Res<Design> {
    let v: Value = serde_json::from_slice(&storage::read_limited(path, storage::MAX_DOCUMENT)?).map_err(err)?;
    let doc = canvas_from_fabric(&v, &mut |src| legacy_cache_image(src));
    Ok(Design { id: make_id(), name: path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), doc })
}

/// `.ohpres`: tar with `slides.json` and the images it references as `presentation://<file>`.
pub fn import_ohpres(path: &Path) -> Res<Service> {
    let mut files: std::collections::HashMap<String, Vec<u8>> = Default::default();
    let mut archive = tar::Archive::new(std::fs::File::open(path).map_err(err)?);
    for entry in archive.entries().map_err(err)? {
        let mut e = entry.map_err(err)?;
        let name = e.path().map_err(err)?.to_string_lossy().to_string();
        let declared = e.header().size().unwrap_or(0);
        let buf = read_entry(&name, declared, &mut e)?;
        files.insert(base_name(&name).to_string(), buf);
    }
    let slides: Value = serde_json::from_slice(files.get("slides.json").ok_or("slides.json missing")?).map_err(err)?;
    let mut service = Service::default();
    for s in slides.as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or("Slide").to_string();
        match s["type"].as_str() {
            Some("lyrics") => {
                for song in songs_from_datasets(&s["data"]) {
                    service.items.push(ServiceItem::new(ItemKind::Song(song)));
                }
            }
            _ => {
                let doc = canvas_from_fabric(&s["jsonCanvasData"], &mut |src| {
                    let key = src.trim_start_matches("presentation://");
                    let bytes = files.get(key)?;
                    let ext = image::guess_format(bytes).ok().and_then(|f| f.extensions_str().first().copied()).unwrap_or("png");
                    store_media_bytes(bytes, ext).ok()
                });
                service.items.push(ServiceItem::new(ItemKind::Design(Design { id: make_id(), name, doc })));
            }
        }
    }
    Ok(service)
}

/// File extensions written by the old oh-presenter.
pub const LEGACY_EXTS: &[&str] = &["ohdata", "ohcanvas", "ohpres"];

/// What was found of an old oh-presenter installation.
#[derive(Debug, Default)]
pub struct LegacyScan {
    /// `~/.oh-presenter` (the old app's cache), if it exists.
    pub old_app_dir: Option<std::path::PathBuf>,
    /// Old files, newest first.
    pub files: Vec<std::path::PathBuf>,
}

/// Looks for files of the old oh-presenter below `home`. The old app kept no library of its
/// own, only the files the user saved, so they have to be searched for. Skips hidden and
/// build folders, does not follow symbolic links and stops after `budget` folder entries.
pub fn scan_legacy(home: &Path, max_depth: usize, budget: usize) -> LegacyScan {
    const SKIP: &[&str] = &["node_modules", "target", "AppData", "Library", "snap", "venv", "__pycache__"];
    let old = home.join(".oh-presenter");
    let mut scan = LegacyScan { old_app_dir: old.is_dir().then_some(old), files: Vec::new() };
    let mut seen = 0usize;
    let mut queue = std::collections::VecDeque::from([(home.to_path_buf(), 0usize)]);
    'walk: while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            seen += 1;
            if seen > budget {
                break 'walk;
            }
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            if ft.is_dir() {
                if depth < max_depth && !name.starts_with('.') && !SKIP.contains(&name.as_str()) {
                    queue.push_back((e.path(), depth + 1));
                }
            } else if ft.is_file() && LEGACY_EXTS.contains(&ext_of(&name).as_str()) {
                scan.files.push(e.path());
            }
        }
    }
    let mtime = |p: &std::path::PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    scan.files.sort_by_key(|p| std::cmp::Reverse(mtime(p)));
    scan
}

// ---------------------------------------------------------------------------
// Own formats

pub const SERVICE_EXT: &str = "ohsvc";
pub const DESIGN_EXT: &str = "ohdesign";
pub const BACKUP_EXT: &str = "ohbackup";

fn service_media(service: &Service) -> Vec<String> {
    let mut media: Vec<String> = service
        .items
        .iter()
        .flat_map(|i| {
            let mut m: Vec<String> = match &i.kind {
                ItemKind::Design(d) => d.doc.media().map(String::from).collect(),
                ItemKind::Video(v) => v.poster.iter().cloned().chain(std::iter::once(v.media.clone())).collect(),
                _ => vec![],
            };
            m.extend(i.background.iter().map(|b| b.media.clone()));
            m
        })
        .chain(service.background.iter().map(|b| b.media.clone()))
        .collect();
    media.sort();
    media.dedup();
    media
}

pub fn save_service(path: &Path, service: &Service) -> Res<()> {
    let mut entries = vec![Entry::Bytes("service.json".to_string(), serde_json::to_vec_pretty(service).map_err(err)?)];
    entries.extend(service_media(service).into_iter().map(|m| Entry::File(format!("media/{m}"), storage::media_path(&m))));
    write_zip(path, &entries)
}

/// Loads a service file of any supported kind (`.ohsvc`, OpenLP `.osz`, legacy `.ohpres`).
pub fn load_service(path: &Path) -> Res<Service> {
    match ext_of(&path.to_string_lossy()).as_str() {
        "osz" | "oszl" => import_osz(path),
        "ohpres" => import_ohpres(path),
        _ => {
            // the media went into the media store while reading
            let entries = read_zip(path, true)?;
            let (_, json) = entries.iter().find(|(name, _)| name == "service.json").ok_or("service.json missing")?;
            serde_json::from_slice::<Service>(json).map_err(err)
        }
    }
}

pub fn export_design(path: &Path, design: &Design) -> Res<()> {
    let mut entries = vec![Entry::Bytes("design.json".to_string(), serde_json::to_vec_pretty(design).map_err(err)?)];
    entries.extend(design.doc.media().map(|m| Entry::File(format!("media/{m}"), storage::media_path(m))));
    write_zip(path, &entries)
}

pub fn import_design_file(path: &Path) -> Res<Design> {
    if ext_of(&path.to_string_lossy()) == "ohcanvas" {
        return import_ohcanvas(path);
    }
    // the media went into the media store while reading
    let entries = read_zip(path, true)?;
    let (_, json) = entries.iter().find(|(name, _)| name == "design.json").ok_or("design.json missing")?;
    serde_json::from_slice::<Design>(json).map_err(err)
}

/// Zip of the whole library: songs, designs, media, bibles and bookmarks.
pub fn export_backup(path: &Path) -> Res<usize> {
    let p = paths();
    let mut entries = Vec::new();
    for (dir, prefix) in [(p.songs(), "songs"), (p.designs(), "designs"), (p.media(), "media"), (p.bibles(), "bibles")] {
        for e in std::fs::read_dir(&dir).map_err(err)?.flatten() {
            // not files still being written (.tmp, .part)
            let unfinished = e.path().extension().is_some_and(|x| x == "tmp" || x == "part");
            if e.path().is_file() && !unfinished {
                entries.push(Entry::File(format!("{prefix}/{}", e.file_name().to_string_lossy()), e.path()));
            }
        }
    }
    if p.bookmarks_file().is_file() {
        entries.push(Entry::File("bible_bookmarks.json".into(), p.bookmarks_file()));
    }
    let n = entries.len();
    write_zip(path, &entries)?;
    Ok(n)
}

#[derive(Default, Debug)]
pub struct BackupReport {
    pub songs: usize,
    pub designs: usize,
    pub bibles: usize,
    pub skipped: usize,
}

/// Merges a backup into the library. Nothing existing is replaced: entries that
/// differ from a local one with the same id are added as copies.
pub fn import_backup(path: &Path, lib: &mut storage::Library) -> Res<BackupReport> {
    let mut report = BackupReport::default();
    let bibles = crate::bible::list_bibles();
    for (name, bytes) in read_zip(path, true)? {
        if let Some(_f) = name.strip_prefix("songs/") {
            match serde_json::from_slice::<Song>(&bytes).map(|s| lib.import_song(s)) {
                Ok(Ok(true)) => report.songs += 1,
                Ok(Err(e)) => return Err(e.to_string()),
                _ => report.skipped += 1,
            }
        } else if name.starts_with("designs/") {
            match serde_json::from_slice::<Design>(&bytes).map(|d| lib.import_design(d)) {
                Ok(Ok(true)) => report.designs += 1,
                Ok(Err(e)) => return Err(e.to_string()),
                _ => report.skipped += 1,
            }
        } else if let Some(f) = name.strip_prefix("bibles/") {
            let id = f.trim_end_matches(".json").trim_end_matches(".meta");
            if bibles.iter().any(|b| b.id == id) {
                if f.ends_with(".json") {
                    report.skipped += 1;
                }
                continue;
            }
            storage::write_atomic(&paths().bibles().join(f), &bytes, false).map_err(err)?;
            if f.ends_with(".json") {
                report.bibles += 1;
            }
        } else if name == "bible_bookmarks.json"
            && let Ok(imported) = serde_json::from_slice::<crate::bible::Bookmarks>(&bytes)
        {
            let mut local = crate::bible::Bookmarks::load();
            for p in imported.pins {
                if !local.is_pinned(&p.reference, &p.bible) {
                    local.pins.push(p);
                }
            }
            local.save();
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// OpenLP service files (.osz)

pub fn import_osz(path: &Path) -> Res<Service> {
    let entries = read_zip(path, false)?;
    let (_, osj) = entries.iter().find(|(n, _)| n.ends_with(".osj")).ok_or("no .osj in service file")?;
    let items: Value = serde_json::from_slice(osj).map_err(err)?;
    let mut service = Service::default();
    let mut version = 2;
    for item in items.as_array().into_iter().flatten() {
        if let Some(core) = item.get("openlp_core") {
            version = core["openlp-servicefile-version"].as_i64().unwrap_or(2);
            continue;
        }
        let Some(si) = item.get("serviceitem") else { continue };
        let header = &si["header"];
        let data = &si["data"];
        let title = header["title"].as_str().unwrap_or("").to_string();
        let slides: Vec<(String, String)> = data
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| Some((s["raw_slide"].as_str()?.to_string(), s["verseTag"].as_str().unwrap_or("").to_string())))
            .collect();
        match header["name"].as_str().unwrap_or("") {
            "songs" => {
                let song = header["xml_version"]
                    .as_str()
                    .and_then(|x| song_from_openlyrics(x).ok().filter(|s| !s.parts.is_empty()))
                    .unwrap_or_else(|| {
                        let mut s = Song::new();
                        s.title = title.clone();
                        for (text, tag) in &slides {
                            let (tag, number) = split_part_name(tag);
                            let number = if tag != "V" && number == 1 { 0 } else { number };
                            s.parts.push(SongPart { tag, number, text: text.clone(), translations: Vec::new() });
                        }
                        s.order = s.parts.iter().map(|p| p.code()).collect::<Vec<_>>().join(" ");
                        s
                    });
                service.items.push(ServiceItem::new(ItemKind::Song(song)));
            }
            "bibles" => {
                let verses = slides.iter().map(|(text, _)| PassageVerse { text: strip_tags(text), ..Default::default() }).collect();
                let footer = header["footer"].as_array().and_then(|f| f.get(1)).and_then(|v| v.as_str()).unwrap_or("");
                let version_name = footer.split(',').next().unwrap_or("").trim().to_string();
                let reference = title.split(" (").next().unwrap_or(&title).to_string();
                service.items.push(ServiceItem::new(ItemKind::Bible(Passage {
                    reference,
                    version: version_name,
                    verses,
                    ..Default::default()
                })));
            }
            "images" => {
                for img in data.as_array().into_iter().flatten() {
                    let (file_title, file_name) = if version >= 3 {
                        let t = img["title"].as_str().unwrap_or("");
                        (
                            t.to_string(),
                            format!(
                                "{}{}",
                                img["file_hash"].as_str().unwrap_or(""),
                                Path::new(t).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()
                            ),
                        )
                    } else {
                        let t = img.as_str().unwrap_or("").to_string();
                        (t.clone(), t)
                    };
                    let Some((_, bytes)) = entries.iter().find(|(n, _)| base_name(n) == base_name(&file_name)) else { continue };
                    let media = store_media_bytes(bytes, &ext_of(&file_name)).map_err(err)?;
                    service.items.push(ServiceItem::new(ItemKind::Design(full_screen_image(&file_title, media, bytes))));
                }
            }
            _ => {
                // custom slides and anything else with text
                if !slides.is_empty() {
                    let text = slides.iter().map(|(t, _)| strip_tags(t)).collect::<Vec<_>>().join("\n---\n");
                    service.items.push(ServiceItem::new(ItemKind::Text { title, text }));
                }
            }
        }
        if let Some(last) = service.items.last_mut()
            && last.notes.is_empty()
        {
            last.notes = header["notes"].as_str().unwrap_or("").to_string();
        }
    }
    Ok(service)
}

/// A design showing an image scaled to fit the screen.
/// Pictures the built-in decoders cannot read; they are converted to PNG with ffmpeg.
pub const CONVERTED_IMAGE_EXTS: &[&str] = &["heic", "heif", "hif", "avif"];

/// Reads a picture to put into the media store: its bytes and file extension. Formats
/// the program cannot show itself (HEIC / HEIF from phones, AVIF) are converted to PNG.
pub fn read_image_file(path: &Path) -> Res<(Vec<u8>, String)> {
    let bytes = storage::read_limited(path, storage::MAX_PICTURE)?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let decodable = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .is_some_and(|r| r.format().is_some() && r.into_dimensions().is_ok());
    if decodable {
        return Ok((bytes, ext));
    }
    if CONVERTED_IMAGE_EXTS.contains(&ext.as_str()) || crate::video::ffmpeg_available() {
        return crate::video::image_to_png(path).map(|png| (png, "png".to_string()));
    }
    Err(crate::i18n::t("image.unsupported"))
}

pub fn full_screen_image(name: &str, media: String, bytes: &[u8]) -> Design {
    let img = image::load_from_memory(bytes).ok();
    let (w, h) = img.as_ref().map(|i| (i.width() as f32, i.height() as f32)).unwrap_or((CANVAS_W, CANVAS_H));
    // a picture with transparent parts gets a transparent background: shown as an overlay
    // (over what is behind a transparent output window), else on black
    let see_through = img.as_ref().is_some_and(|i| i.color().has_alpha() && i.to_rgba8().pixels().any(|p| p.0[3] < 255));
    let s = (CANVAS_W / w).min(CANVAS_H / h);
    let (w, h) = (w * s, h * s);
    Design {
        id: make_id(),
        name: name.to_string(),
        doc: CanvasDoc {
            background: if see_through { Rgba::TRANSPARENT } else { Rgba::BLACK },
            objects: vec![CanvasObject {
                id: make_id(),
                x: (CANVAS_W - w) / 2.0,
                y: (CANVAS_H - h) / 2.0,
                w,
                h,
                kind: ObjectKind::Image { media, opacity: 1.0 },
            }],
        },
    }
}

/// Removes OpenLP formatting tags like `{su}` / `{/su}` and HTML.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek().map(|n| n.is_ascii_alphabetic() || *n == '/').unwrap_or(false) => depth += 1,
            '}' if depth > 0 => depth -= 1,
            '<' => {
                for n in chars.by_ref() {
                    if n == '>' {
                        break;
                    }
                }
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// Exports text items (songs, bible passages, text) as an OpenLP 3 service file.
/// Returns the titles of items that cannot be represented (designs).
pub fn export_osz(path: &Path, service: &Service) -> Res<Vec<String>> {
    let mut skipped = Vec::new();
    let mut items = vec![json!({"openlp_core": {"lite-service": false, "service-theme": null, "openlp-servicefile-version": 3}})];
    for item in &service.items {
        // (plugin name, footer, OpenLyrics xml, header data, slides as (text, verse tag))
        type OszItem<'a> = (&'a str, Vec<String>, Option<String>, Value, Vec<(String, String)>);
        let (name, footer, xml, data, slides): OszItem = match &item.kind {
            ItemKind::Song(song) => {
                let slides = song
                    .ordered_parts()
                    .iter()
                    .flat_map(|p| {
                        let tag = format!("{}{}", p.tag.chars().next().unwrap_or('O').to_ascii_uppercase(), p.number.max(1));
                        p.pages().into_iter().map(move |page| (page, tag.clone()))
                    })
                    .collect();
                (
                    "songs",
                    vec![song.title.clone(), song.author.clone(), song.copyright.clone()],
                    Some(song_to_openlyrics(song)),
                    json!({"title": format!("{}@", song.title.to_lowercase()), "authors": song.author}),
                    slides,
                )
            }
            ItemKind::Bible(p) => {
                let slides = p
                    .verses
                    .iter()
                    .map(|v| {
                        let text = if v.verse > 0 { format!("{{su}}{}{{/su}} {}", v.verse, v.text) } else { v.text.clone() };
                        (text, format!("{}:{}", v.chapter, v.verse))
                    })
                    .collect();
                ("bibles", vec![p.reference.clone(), p.version.clone()], None, json!(""), slides)
            }
            ItemKind::Text { title, text } => {
                let part = SongPart { tag: "O".into(), number: 1, text: text.clone(), translations: Vec::new() };
                let slides = part.pages().into_iter().enumerate().map(|(i, p)| (p, (i + 1).to_string())).collect();
                ("custom", vec![title.clone()], None, json!(""), slides)
            }
            ItemKind::Design(d) => {
                skipped.push(d.name.clone());
                continue;
            }
            ItemKind::Video(v) => {
                skipped.push(v.title.clone());
                continue;
            }
        };
        let data_slides: Vec<Value> = slides
            .iter()
            .map(|(text, tag)| json!({"raw_slide": text, "verseTag": tag, "title": text.lines().next().unwrap_or("").chars().take(30).collect::<String>()}))
            .collect();
        items.push(json!({"serviceitem": {
            "header": {
                "name": name, "plugin": name, "theme": null, "title": item.title(), "footer": footer,
                "type": 1, "audit": "", "notes": item.notes, "from_plugin": false,
                "capabilities": if name == "songs" { json!([2, 1, 5, 8, 9, 13]) } else { json!([1, 5, 14]) },
                "search": "", "data": data, "xml_version": xml,
                "auto_play_slides_once": false, "auto_play_slides_loop": false, "timed_slide_interval": 0,
                "start_time": 0, "end_time": 0, "media_length": 0, "background_audio": [],
                "theme_overwritten": false, "will_auto_start": false, "processor": null, "metadata": [],
                "sha256_file_hash": null, "stored_filename": null
            },
            "data": data_slides
        }}));
    }
    let osj = serde_json::to_vec(&items).map_err(err)?;
    write_zip(path, &[Entry::Bytes("service_data.osj".into(), osj)])?;
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openlyrics_roundtrip() {
        let mut s = Song::new();
        s.title = "Píseň & <test>".into();
        s.author = "A, B".into();
        s.parts = vec![
            SongPart { tag: "V".into(), number: 1, text: "line one\nline two\n---\npage two".into(), translations: Vec::new() },
            SongPart { tag: "C".into(), number: 0, text: "refrén".into(), translations: Vec::new() },
            SongPart { tag: "TAG".into(), number: 0, text: "custom".into(), translations: Vec::new() },
        ];
        s.order = "V1 C V1 C TAG".into();
        let xml = song_to_openlyrics(&s);
        let back = song_from_openlyrics(&xml).unwrap();
        assert_eq!(back.title, s.title);
        assert_eq!(back.author, "A, B");
        assert_eq!(back.parts[0].text, s.parts[0].text);
        assert_eq!(back.parts[1].code(), "C");
        assert_eq!(back.parts[2].tag, "TAG");
        assert_eq!(back.order, "V1 C V1 C TAG");
    }

    #[test]
    fn openlyrics_07_lines() {
        let xml = r#"<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.7"><properties><titles><title>T</title></titles><verseOrder>v1 c1</verseOrder></properties>
        <lyrics><verse name="v1"><lines><line>a</line><line>b</line></lines></verse><verse name="c1"><lines><line>c</line></lines></verse></lyrics></song>"#;
        let s = song_from_openlyrics(xml).unwrap();
        assert_eq!(s.parts[0].text, "a\nb");
        assert_eq!(s.order, "V1 C");
    }

    #[test]
    fn chordpro() {
        let s = song_from_chordpro("{title: Song}\n{artist: Me}\n[C]Hello [G]world\nline\n\n{soc}\nChorus [Am]here\n{eoc}\n", "x");
        assert_eq!(s.title, "Song");
        assert_eq!(s.parts[0].text, "Hello world\nline");
        assert_eq!(s.parts[1].tag, "C");
    }

    #[test]
    fn plain_text() {
        let s = song_from_text("1. První sloka\nřádek\n\nR: Refrén\nřádek\n\n2. Druhá\n", "Název");
        assert_eq!(s.parts.len(), 3);
        assert_eq!(s.parts[0].code(), "V1");
        assert_eq!(s.parts[0].text, "První sloka\nřádek");
        assert_eq!(s.parts[1].code(), "C");
        assert_eq!(s.parts[2].code(), "V2");
    }

    #[test]
    fn fabric_canvas() {
        let v: Value = serde_json::from_str(r##"{"background":"#ff0000","objects":[{"type":"rect","left":10,"top":20,"width":50,"height":50,"scaleX":2,"scaleY":2,"fill":"#00ff00","stroke":"red","strokeWidth":3},{"type":"circle","left":100,"top":100,"radius":50,"fill":""},{"type":"i-text","left":5,"top":5,"text":"hi","fontSize":30,"fill":"#FF0000"}]}"##).unwrap();
        let doc = canvas_from_fabric(&v, &mut |_| None);
        assert_eq!(doc.background, Rgba([255, 0, 0, 255]));
        assert_eq!(doc.objects.len(), 3);
        assert_eq!(doc.objects[0].w, 100.0);
        assert_eq!(doc.objects[1].w, 100.0);
    }
}

#[cfg(test)]
mod zip_tests {
    use super::*;

    fn zip_with(entries: &[(&str, &[u8])]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("oh-presenter-zip-test-{}-{}.zip", std::process::id(), entries.len()));
        let entries: Vec<Entry> = entries.iter().map(|(n, b)| Entry::Bytes(n.to_string(), b.to_vec())).collect();
        let mut file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(&mut file);
        for e in &entries {
            if let Entry::Bytes(name, bytes) = e {
                zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn openlp_files_under_media_folders_are_read_not_streamed() {
        // OpenLP keeps a picture under its original path: /media/usb/pic.png → media/usb/pic.png
        let path = zip_with(&[("service_data.osj", b"[]"), ("media/usb/pic.png", b"picture")]);
        for own in [false, true] {
            let entries = read_zip(&path, own).unwrap();
            assert!(entries.iter().any(|(n, b)| n == "media/usb/pic.png" && b == b"picture"), "own={own}: {entries:?}");
        }
        assert!(import_osz(&path).is_ok());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn media_names_are_plain_file_names() {
        assert!(is_media_name("0123456789abcdef.png"));
        for bad in ["", "usb/pic.png", "..", ".hidden", "a\\b.png"] {
            assert!(!is_media_name(bad), "{bad}");
        }
    }
}
