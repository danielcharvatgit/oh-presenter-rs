//! What the shared modules (`model`, `bible`, `song_formats`) need of the program's
//! `storage`: text folding for searches. The web edition has no files: bibles are kept in
//! IndexedDB by the app, so the bible module's own file functions (`save`, `load`, …) fail
//! here and are not used.

use std::path::PathBuf;

/// Lowercase without diacritics ("Žalm" → "zalm"), for searching. The same as the
/// program's `storage::fold`.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for l in c.to_lowercase() {
            out.push(strip_diacritic(l));
        }
    }
    out
}

fn strip_diacritic(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ą' => 'a',
        'č' | 'ç' | 'ć' => 'c',
        'ď' => 'd',
        'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ē' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ľ' | 'ĺ' | 'ł' => 'l',
        'ň' | 'ñ' | 'ń' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'š' | 'ś' => 's',
        'ť' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        'æ' => 'a',
        _ => c,
    }
}

/// No files in the browser (see the module documentation).
pub struct Paths;

impl Paths {
    pub fn bibles(&self) -> PathBuf {
        PathBuf::from("/nonexistent/bibles")
    }
    pub fn bookmarks_file(&self) -> PathBuf {
        PathBuf::from("/nonexistent/bookmarks.json")
    }
}

pub fn paths() -> Paths {
    Paths
}

pub fn write_atomic(_path: &std::path::Path, _bytes: &[u8], _sync: bool) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no files in the browser"))
}

/// What the shared bible import checks before reading a file (the browser's files are checked
/// in the page instead, see `app::WEB_MAX_FILE`).
pub const MAX_DOCUMENT: u64 = crate::app::WEB_MAX_FILE;

pub fn too_big(name: &str, size: u64, max: u64) -> String {
    crate::i18n::tf("file.too_big", &[("file", name), ("size", &crate::model::human_size(size)), ("max", &crate::model::human_size(max))])
}

pub fn check_size(path: &std::path::Path, max: u64) -> Result<u64, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > max {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Err(too_big(&name, size, max));
    }
    Ok(size)
}
