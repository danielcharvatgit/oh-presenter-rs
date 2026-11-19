//! A bible passage in the service (Service tab, middle column), as in the program: the
//! translations and languages shown on the output, the item's own search, the verse shown now,
//! the books of the bible, the chapters of the chosen book and the chapter's text in one
//! language.
//!
//! A verse clicked here is shown live right away (live mode off: it is chosen, the live key
//! shows it). A verse of the passage selects its slide; any other verse of the bible is shown
//! without changing the service item, and the slide keys then go through the book's verses.
//!
//! Bibles are read from IndexedDB without waiting: a bible the item needs and that is not
//! loaded yet is asked for and used from the next frame on (see [`WebApp::cached_bible`]).

use crate::app::{ItemRef, Loaded, Tab, WebApp};
use crate::bible::{Bible, BibleMeta};
use crate::i18n::{current_language, t, tf};
use crate::model::*;
use crate::storage::fold;
use eframe::egui::{self, Event, Key, RichText};
use std::rc::Rc;

/// The lists of a bible item: typing goes to the one used last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BibleList {
    Books,
    Chapters,
    Verses,
}

/// What the bible controls of the selected service item show.
#[derive(Clone, Debug, Default)]
pub struct BibleNav {
    /// The service item (its id) this is for; another item starts over.
    pub item_id: String,
    /// The language whose translations are offered and whose text the verse list shows
    /// (`None` = the passage's main translation's language).
    pub focus_lang: Option<String>,
    /// The book the lists show (`None` = the book of the selected slide).
    pub book: Option<u32>,
    /// The chapter the lists show (`None` = the chapter of the selected slide).
    pub chapter: Option<u32>,
    /// A verse outside the passage that is live now: (book number, chapter, verse).
    pub outside: Option<(u32, u32, u32)>,
    /// The search above the verse shown now (a reference or words).
    pub search: String,
    /// What the last search found: a reference, the number of verses, nothing.
    pub search_info: String,
    /// Verses the last word search found (book number, chapter, verse), with their text.
    pub hits: Vec<((u32, u32, u32), String)>,
    /// The verse the last search went to (highlighted in the chapter's text).
    pub found: Option<(u32, u32, u32)>,
    /// A verse outside the passage clicked with live mode off: shown as "now", not live yet
    /// (the live key shows it).
    pub chosen: Option<(u32, u32, u32)>,
    /// The list clicked (or focused) last: letters typed go to a book, digits to a chapter /
    /// verse. A click elsewhere, Esc or another item ends it.
    pub list: Option<BibleList>,
    /// What was typed into the list (letters of a book, digits of a number) and when (ms).
    pub typed: String,
    pub typed_at: Option<f64>,
    /// The list whose chosen entry gets the keyboard focus on the next frame.
    pub focus_list: Option<BibleList>,
}

/// How many verses a word search of a bible item lists.
pub const SEARCH_LIMIT: usize = 100;

/// Letters / digits typed with a longer pause (ms) start a new name or number.
pub const TYPING_PAUSE_MS: f64 = 1000.0;

/// A verse of a bible by canonical book number, chapter and verse number.
pub fn find_verse(bible: &Bible, book: u32, chapter: u32, verse: u32) -> Option<&crate::bible::Verse> {
    let b = bible.books.iter().find(|b| b.number == book)?;
    let c = b.chapters.iter().find(|c| c.number == chapter)?;
    c.verses.iter().find(|v| v.number == verse)
}

/// Type-to-find in a list of names (the books of a bible item): the entry for what was typed,
/// from `current` (the entry chosen now).
///
/// * one letter: the next name starting with it after `current` (wrapping around), or the
///   first one when `current` does not start with it — so `g`, `g`, … cycles through Genesis,
///   Galatians;
/// * one letter repeated (`ggg`) where no name starts with that: the same as one letter;
/// * more letters: the name starting with them (`gal`; `current` when it does);
/// * names are matched from their start (case and diacritics ignored), else from the start
///   of any of their words (`sam` = 1 Samuel).
pub fn type_to_find(typed: &str, names: &[String], current: Option<usize>) -> Option<usize> {
    let prefix = fold(typed);
    let first = prefix.chars().next()?;
    let find = |p: &str| -> Vec<usize> {
        let start: Vec<usize> = (0..names.len()).filter(|&i| fold(&names[i]).starts_with(p)).collect();
        if !start.is_empty() {
            return start;
        }
        (0..names.len()).filter(|&i| fold(&names[i]).split(|c: char| c.is_whitespace() || c == '.').any(|w| w.starts_with(p))).collect()
    };
    let found = find(&prefix);
    let one_letter = prefix.chars().count() == 1 || (found.is_empty() && prefix.chars().all(|c| c == first));
    if one_letter {
        let same = find(&first.to_string());
        let at = current.and_then(|c| same.iter().position(|&i| i == c));
        return match at {
            Some(k) => same.get((k + 1) % same.len()).copied(),
            None => same.first().copied(),
        };
    }
    if current.is_some_and(|c| found.contains(&c)) {
        return current;
    }
    found.first().copied()
}

/// The letter or digit of a key (lower case), if it is one.
fn typed_char(key: Key) -> Option<char> {
    let name = key.name();
    let mut chars = name.chars();
    let c = chars.next()?;
    (chars.next().is_none() && c.is_ascii_alphanumeric()).then(|| c.to_ascii_lowercase())
}

/// The reference separator of the UI language (`John 3:16`, `Jan 3,16`).
fn sep(lang: &str) -> &'static str {
    if lang == "cs" { "," } else { ":" }
}

impl WebApp {
    /// A bible by id, read once (the service's passages use several translations). One not
    /// loaded yet is asked for (IndexedDB): `None` now, ready from a later frame.
    pub fn cached_bible(&mut self, id: &str) -> Option<Rc<Bible>> {
        if id.is_empty() {
            return None;
        }
        if let Some(b) = self.bible_cache.get(id) {
            return Some(b.clone());
        }
        if let Some(cur) = self.bible.current.as_ref().filter(|b| b.meta.id == id) {
            let b = Rc::new(cur.clone());
            self.bible_cache.insert(id.to_string(), b.clone());
            return Some(b);
        }
        if self.bibles.iter().any(|m| m.id == id)
            && !self.bible_cache_failed.contains(id)
            && self.bible_cache_loading.insert(id.to_string())
        {
            let (inbox, id) = (self.inbox.clone(), id.to_string());
            crate::js::spawn(async move {
                let r = match crate::js::db_get(&format!("bible:{id}")).await {
                    Ok(Some(text)) => serde_json::from_str::<Bible>(&text).map_err(|e| e.to_string()),
                    Ok(None) => Err(t("bible.missing")),
                    Err(e) => Err(e),
                };
                inbox.borrow_mut().push(Loaded::Cached(id, r));
            });
        }
        None
    }

    /// A bible read for the cache (see [`Self::cached_bible`]).
    pub fn bible_cached(&mut self, id: String, r: Result<Bible, String>) {
        self.bible_cache_loading.remove(&id);
        match r {
            Ok(b) => {
                self.bible_cache.insert(id, Rc::new(b));
            }
            Err(e) => {
                // told once; the item shows its slides then
                self.bible_cache_failed.insert(id);
                self.notify(tf("bible.load_failed", &[("error", &e)]));
            }
        }
    }

    /// The bibles of this browser by language (languages sorted by their names).
    pub fn bible_languages(&self) -> Vec<(String, Vec<BibleMeta>)> {
        let mut out: Vec<(String, Vec<BibleMeta>)> = Vec::new();
        for b in &self.bibles {
            match out.iter_mut().find(|(l, _)| *l == b.language) {
                Some((_, list)) => list.push(b.clone()),
                None => out.push((b.language.clone(), vec![b.clone()])),
            }
        }
        out.sort_by_key(|(l, _)| crate::bible::language_name(l));
        out
    }

    /// The bible of this browser a passage is from: its id, or (older files) the bible with
    /// its abbreviation.
    pub fn passage_bible_id(&self, p: &Passage) -> Option<String> {
        if !p.bible.is_empty() && self.bibles.iter().any(|b| b.id == p.bible) {
            return Some(p.bible.clone());
        }
        self.bibles.iter().find(|b| !p.version.is_empty() && b.abbrev == p.version).map(|b| b.id.clone())
    }

    fn passage_of(&self, r: ItemRef) -> Option<Passage> {
        match &self.item(r)?.kind {
            ItemKind::Bible(p) => Some(p.clone()),
            _ => None,
        }
    }

    pub fn item_id(&self, r: ItemRef) -> String {
        match r {
            ItemRef::Service(i) => self.service.items.get(i).map(|it| it.id.clone()).unwrap_or_default(),
            ItemRef::Quick => "quick".into(),
        }
    }

    /// The bible controls' state for item `r` (a new one for another item).
    pub fn nav_for(&mut self, r: ItemRef) -> &mut BibleNav {
        let id = self.item_id(r);
        if self.bible_nav.item_id != id {
            self.bible_nav = BibleNav { item_id: id, ..Default::default() };
        }
        &mut self.bible_nav
    }

    /// The book number of a passage's verse (older files: found by the book's name).
    fn verse_book(&self, bible: &Bible, v: &PassageVerse) -> Option<u32> {
        if v.book_number > 0 {
            return Some(v.book_number);
        }
        bible.find_book(&v.book, &current_language()).map(|i| bible.books[i].number)
    }

    /// The (book, chapter, verse) shown as "now" for item `r`: the verse chosen / live outside
    /// the passage, else the first verse of the selected slide.
    pub fn bible_now(&mut self, r: ItemRef) -> Option<(u32, u32, u32)> {
        let p = self.passage_of(r)?;
        let bible = self.cached_bible(&self.passage_bible_id(&p)?)?;
        let nav = self.nav_for(r);
        if let Some(o) = nav.chosen.or(nav.outside) {
            return Some(o);
        }
        let per = self.settings.verses_per_slide.max(1);
        let slide = if self.sel_item == Some(r) { self.sel_slide } else { 0 };
        let v = p.verses.get(slide * per).or(p.verses.first())?;
        Some((self.verse_book(&bible, v)?, v.chapter, v.verse))
    }

    /// The verse (book, chapter, verse) in every translation passage `p` shows, ready for a slide.
    fn passage_verse(&mut self, p: &Passage, book: u32, chapter: u32, verse: u32) -> Option<PassageVerse> {
        let main = self.cached_bible(&self.passage_bible_id(p)?)?;
        let text = find_verse(&main, book, chapter, verse)?.text.clone();
        let book_index = main.books.iter().position(|b| b.number == book)?;
        let extra = p
            .extra_bibles
            .iter()
            .map(|id| self.cached_bible(id).and_then(|b| find_verse(&b, book, chapter, verse).map(|v| v.text.clone())).unwrap_or_default())
            .collect();
        Some(PassageVerse { book: main.book_name(book_index, &current_language()), chapter, verse, text, book_number: book, extra })
    }

    /// The search of bible item `r` (Service tab, above the verse shown now; the tool's
    /// `search=`): a reference with a chapter number ("John 3:16", "J 3,16") opens its chapter
    /// in the lists and marks the verse; other text is searched for as words in the item's
    /// shown translations (the verses found are listed). Nothing goes live, and the Bible
    /// tab's search stays as it is. Returns what was found.
    pub fn bible_item_search(&mut self, r: ItemRef, query: &str) -> Result<String, String> {
        let p = self.passage_of(r).ok_or("the item is not a bible passage")?;
        let main_id = self.passage_bible_id(&p).ok_or("the passage's bible is not in this browser")?;
        let mut ids = p.shown_bibles();
        ids[0] = main_id;
        ids.dedup();
        let bibles: Vec<Rc<Bible>> = ids.iter().filter_map(|id| self.cached_bible(id)).collect();
        if bibles.len() < ids.len() {
            return Err(t("bible_item.loading"));
        }
        let lang = current_language();
        let query = query.trim().to_string();
        let nav = self.nav_for(r);
        nav.search = query.clone();
        nav.hits.clear();
        nav.found = None;
        if query.is_empty() {
            nav.search_info.clear();
            return Ok(String::new());
        }
        // a reference needs a chapter number ("Jan" alone is a word, as in the Bible tab)
        if query.chars().any(|c| c.is_ascii_digit()) {
            for b in &bibles {
                let Some(ranges) = b.parse_reference(&query, &lang) else { continue };
                let Some(h) = ranges.iter().flat_map(|range| b.verses_in(range)).next() else { continue };
                let Some((book, chapter, verse)) = b.verse(&h) else { continue };
                let at = (book.number, chapter.number, verse.number);
                let found = format!("{} {}{}{}", b.book_name(h.book, &lang), chapter.number, sep(&lang), verse.number);
                let nav = self.nav_for(r);
                nav.book = Some(at.0);
                nav.chapter = Some(at.1);
                nav.found = Some(at);
                nav.search_info = found.clone();
                self.scroll_pending = true;
                return Ok(found);
            }
        }
        // words: verses containing every word (also inside longer words), in any shown translation
        let want: Vec<String> = crate::bible::words(&query).collect();
        let mut hits: Vec<((u32, u32, u32), String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if !want.is_empty() {
            // stops one past the limit (to say there are more): a short word does not scan on
            'bibles: for b in &bibles {
                for h in b.all_hits() {
                    if hits.len() > SEARCH_LIMIT {
                        break 'bibles;
                    }
                    let Some((book, chapter, verse)) = b.verse(&h) else { continue };
                    let at = (book.number, chapter.number, verse.number);
                    if seen.contains(&at) {
                        continue;
                    }
                    let have: Vec<String> = crate::bible::words(&verse.text).collect();
                    if want.iter().all(|w| have.iter().any(|x| x.contains(w.as_str()))) {
                        seen.insert(at);
                        hits.push((
                            at,
                            format!("{} {}{}{}  {}", b.book_name(h.book, &lang), chapter.number, sep(&lang), verse.number, verse.text),
                        ));
                    }
                }
            }
        }
        // in bible order (the translations may have added verses at their ends)
        hits.sort_by_key(|(at, _)| *at);
        let more = hits.len() > SEARCH_LIMIT;
        hits.truncate(SEARCH_LIMIT);
        let info = if hits.is_empty() {
            t("bible_item.nothing_found")
        } else if more {
            tf("bible_item.found_many", &[("n", &SEARCH_LIMIT.to_string())])
        } else {
            tf("bible_item.found", &[("n", &hits.len().to_string())])
        };
        let list: Vec<String> = hits.iter().map(|(_, s)| s.clone()).collect();
        let nav = self.nav_for(r);
        nav.hits = hits;
        nav.search_info = info.clone();
        Ok(if list.is_empty() { info } else { format!("{info}\n{}", list.join("\n")) })
    }

    /// Opens a verse found by the search of item `r` in the lists (not live).
    fn bible_item_open_found(&mut self, r: ItemRef, at: (u32, u32, u32)) {
        let nav = self.nav_for(r);
        nav.book = Some(at.0);
        nav.chapter = Some(at.1);
        nav.found = Some(at);
        self.scroll_pending = true;
    }

    /// Shows verse (book, chapter, verse) of the bible item `r` live: a verse of the passage
    /// selects its slide, another verse is shown without changing the item.
    pub fn bible_item_show_verse(&mut self, r: ItemRef, book: u32, chapter: u32, verse: u32) -> bool {
        let Some(p) = self.passage_of(r) else { return false };
        let Some(bible) = self.passage_bible_id(&p).and_then(|id| self.cached_bible(&id)) else { return false };
        let per = self.settings.verses_per_slide.max(1);
        let inside = p.verses.iter().position(|v| v.chapter == chapter && v.verse == verse && self.verse_book(&bible, v) == Some(book));
        let nav = self.nav_for(r);
        nav.found = None;
        nav.chosen = None;
        if let Some(i) = inside {
            self.sel_item = Some(r);
            self.sel_slide = i / per;
            self.scroll_pending = true;
            self.bible_nav.outside = None;
            self.bible_nav.book = None;
            self.bible_nav.chapter = None;
            self.go_live();
            return true;
        }
        let Some(pv) = self.passage_verse(&p, book, chapter, verse) else { return false };
        // the slide of that verse, made as the item's slides are (background, reference)
        let Some(item) = self.item(r).cloned() else { return false };
        let one = ServiceItem { kind: ItemKind::Bible(Passage { verses: vec![pv], ..p }), ..item };
        let Some(scene) = self.item_slides(&one).into_iter().next().map(|s| s.scene) else { return false };
        self.sel_item = Some(r);
        self.set_live(scene, None);
        let nav = self.nav_for(r);
        nav.outside = Some((book, chapter, verse));
        nav.book = Some(book);
        nav.chapter = Some(chapter);
        true
    }

    /// The live verse outside the passage of the selected bible item, if one is live.
    pub fn bible_outside_live(&self) -> Option<(ItemRef, (u32, u32, u32))> {
        let r = self.sel_item?;
        let o = self.bible_nav.outside?;
        (self.live_pos.is_none() && self.bible_nav.item_id == self.item_id(r)).then_some((r, o))
    }

    /// A verse clicked in the chapter's text (also the tool's `chapter=` / `verse=`): live mode
    /// on — shown live ([`Self::bible_item_show_verse`]); off — only chosen: a verse of the
    /// passage selects its slide, another verse becomes the verse shown now; the live key
    /// shows it.
    pub fn bible_item_click_verse(&mut self, r: ItemRef, book: u32, chapter: u32, verse: u32) -> bool {
        if self.settings.live_follows_selection {
            return self.bible_item_show_verse(r, book, chapter, verse);
        }
        let Some(p) = self.passage_of(r) else { return false };
        let Some(bible) = self.passage_bible_id(&p).and_then(|id| self.cached_bible(&id)) else { return false };
        if find_verse(&bible, book, chapter, verse).is_none() {
            return false;
        }
        let per = self.settings.verses_per_slide.max(1);
        let inside = p.verses.iter().position(|v| v.chapter == chapter && v.verse == verse && self.verse_book(&bible, v) == Some(book));
        if let Some(i) = inside {
            // (live mode is off: nothing goes live)
            self.select(r, i / per);
            return true;
        }
        self.sel_item = Some(r);
        let nav = self.nav_for(r);
        nav.chosen = Some((book, chapter, verse));
        nav.book = Some(book);
        nav.chapter = Some(chapter);
        nav.found = None;
        true
    }

    /// The verse chosen outside the passage of the selected bible item (live mode off), if any.
    pub fn bible_chosen(&self) -> Option<(ItemRef, (u32, u32, u32))> {
        let r = self.sel_item?;
        let c = self.bible_nav.chosen?;
        (self.bible_nav.item_id == self.item_id(r)).then_some((r, c))
    }

    /// The live key on a bible item with a verse chosen outside its passage: shows that verse.
    pub fn bible_go_live_chosen(&mut self) -> bool {
        let Some((r, (b, c, v))) = self.bible_chosen() else { return false };
        self.bible_item_show_verse(r, b, c, v)
    }

    /// The selected service item when it is a bible passage.
    pub fn selected_bible_item(&self) -> Option<ItemRef> {
        let r = self.sel_item?;
        matches!(self.item(r)?.kind, ItemKind::Bible(_)).then_some(r)
    }

    /// The selected item is a bible passage whose bible is in this browser (its controls are
    /// shown instead of the slide pictures).
    pub fn bible_item_browsable(&self) -> bool {
        self.selected_bible_item()
            .and_then(|r| self.passage_of(r))
            .and_then(|p| self.passage_bible_id(&p))
            .is_some_and(|id| !self.bible_cache_failed.contains(&id))
    }

    /// The book and chapter the lists of bible item `r` show.
    fn bible_lists_at(&mut self, r: ItemRef, main: &Bible) -> Option<(u32, u32)> {
        let (now_book, now_chapter, _) = self.bible_now(r)?;
        let nav = self.nav_for(r);
        let (b, c) = match nav.book {
            Some(b) if b != now_book => (b, nav.chapter.unwrap_or(1)),
            _ => (now_book, nav.chapter.unwrap_or(now_chapter)),
        };
        let book = main.books.iter().find(|x| x.number == b).or_else(|| main.books.iter().find(|x| x.number == now_book))?;
        let c = if book.number == b { c } else { now_chapter };
        Some((book.number, c))
    }

    /// Letters and digits typed while a list of the selected bible item is used (Service tab):
    /// letters go to a book (the same letter again: the next book with it), digits typed
    /// quickly to a chapter / verse. They are taken before the shortcuts and the mark keys.
    pub fn bible_item_typing(&mut self, ctx: &egui::Context) {
        // another tab or item: the list is no longer used, a verse chosen outside the
        // passage is forgotten
        let r = self.selected_bible_item().filter(|r| self.tab == Tab::Service && self.bible_nav.item_id == self.item_id(*r));
        let Some(r) = r else {
            self.bible_nav.list = None;
            if self.selected_bible_item().is_none() {
                self.bible_nav.chosen = None;
            }
            return;
        };
        let Some(list) = self.bible_nav.list else { return };
        let books = list == BibleList::Books;
        let mut typed: Vec<char> = Vec::new();
        let mut escape = false;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Key { key, pressed, modifiers, .. } if !modifiers.ctrl && !modifiers.alt && !modifiers.command => {
                    if *key == Key::Escape {
                        escape |= *pressed;
                        return true;
                    }
                    match typed_char(*key) {
                        Some(c) if c.is_ascii_alphabetic() == books => {
                            if *pressed {
                                typed.push(c);
                            }
                            false
                        }
                        _ => true,
                    }
                }
                // letters without a key of their own (č, ž, …) come as text only
                Event::Text(text) if books => {
                    let mut chars = text.chars();
                    if let (Some(c), None) = (chars.next(), chars.next())
                        && c.is_alphabetic()
                        && !c.is_ascii()
                    {
                        typed.push(c);
                    }
                    false
                }
                _ => true,
            })
        });
        if escape {
            self.bible_nav.list = None;
            return;
        }
        for c in typed {
            self.bible_item_type(r, list, c);
        }
    }

    /// One letter / digit typed into list `list` of bible item `r`.
    fn bible_item_type(&mut self, r: ItemRef, list: BibleList, c: char) {
        let Some(p) = self.passage_of(r) else { return };
        let Some(main) = self.passage_bible_id(&p).and_then(|id| self.cached_bible(&id)) else { return };
        let Some((book, chapter)) = self.bible_lists_at(r, &main) else { return };
        let now = crate::js::now_ms();
        let nav = self.nav_for(r);
        if nav.typed_at.is_none_or(|at| now - at > TYPING_PAUSE_MS) {
            nav.typed.clear();
        }
        nav.typed_at = Some(now);
        nav.typed.push(c);
        let typed = nav.typed.clone();
        // what was typed, else (nothing has it) the last key alone
        let find = |f: &dyn Fn(&str) -> Option<u32>| f(&typed).or_else(|| if typed.chars().count() > 1 { f(&c.to_string()) } else { None });
        let mut retyped = false;
        let found = match list {
            BibleList::Books => {
                let lang = current_language();
                let names: Vec<String> = (0..main.books.len()).map(|i| main.book_name(i, &lang)).collect();
                let current = main.books.iter().position(|b| b.number == book);
                let at = match type_to_find(&typed, &names, current) {
                    Some(at) => Some(at),
                    None if typed.chars().count() > 1 => {
                        retyped = true;
                        type_to_find(&c.to_string(), &names, current)
                    }
                    None => None,
                };
                at.map(|i| main.books[i].number)
            }
            BibleList::Chapters => {
                let Some(b) = main.books.iter().find(|b| b.number == book) else { return };
                let has = |s: &str| s.parse::<u32>().ok().filter(|n| b.chapters.iter().any(|c| c.number == *n));
                retyped = has(&typed).is_none();
                find(&has)
            }
            BibleList::Verses => {
                let verses: Vec<u32> = main
                    .books
                    .iter()
                    .find(|b| b.number == book)
                    .and_then(|b| b.chapters.iter().find(|x| x.number == chapter))
                    .map(|x| x.verses.iter().map(|v| v.number).collect())
                    .unwrap_or_default();
                let has = |s: &str| s.parse::<u32>().ok().filter(|n| verses.contains(n));
                retyped = has(&typed).is_none();
                find(&has)
            }
        };
        let nav = self.nav_for(r);
        if retyped {
            nav.typed = c.to_string();
        }
        let Some(n) = found else { return };
        match list {
            BibleList::Books => {
                if n != book {
                    nav.book = Some(n);
                    nav.chapter = main.books.iter().find(|b| b.number == n).and_then(|b| b.chapters.first()).map(|c| c.number);
                }
            }
            BibleList::Chapters => {
                nav.book = Some(book);
                nav.chapter = Some(n);
            }
            BibleList::Verses => {
                nav.book = Some(book);
                nav.chapter = Some(chapter);
                nav.found = Some((book, chapter, n));
            }
        }
        nav.focus_list = Some(list);
        self.scroll_pending = true;
    }

    /// Next / previous verse of the book after a verse outside the passage (the slide keys):
    /// the verse chosen (live mode off) or the one live.
    pub fn bible_step_outside(&mut self, forward: bool) -> bool {
        let Some((r, (book, chapter, verse))) = self.bible_chosen().or_else(|| self.bible_outside_live()) else { return false };
        let Some(p) = self.passage_of(r) else { return false };
        let Some(bible) = self.passage_bible_id(&p).and_then(|id| self.cached_bible(&id)) else { return false };
        let Some(b) = bible.books.iter().find(|b| b.number == book) else { return false };
        // every verse of the book in order
        let all: Vec<(u32, u32)> = b.chapters.iter().flat_map(|c| c.verses.iter().map(move |v| (c.number, v.number))).collect();
        let Some(at) = all.iter().position(|x| *x == (chapter, verse)) else { return false };
        let next = if forward { all.get(at + 1) } else { at.checked_sub(1).and_then(|i| all.get(i)) };
        match next {
            Some(&(c, v)) => self.bible_item_click_verse(r, book, c, v),
            // the end of the book: stays
            None => true,
        }
    }

    /// Sets the translations shown by bible item `r` (bible ids, the main one first): every
    /// verse of the passage gets their texts. `Err` when a bible is not loaded yet (it is asked
    /// for), `Ok(false)` when nothing could be set.
    pub fn bible_item_set_shown(&mut self, r: ItemRef, shown: Vec<String>) -> Result<bool, String> {
        let Some(mut p) = self.passage_of(r) else { return Ok(false) };
        let mut shown: Vec<String> = shown.into_iter().filter(|id| self.bibles.iter().any(|b| &b.id == id)).collect();
        shown.dedup();
        if shown.is_empty() || shown == p.shown_bibles() {
            return Ok(false);
        }
        let Some(old_main_id) = self.passage_bible_id(&p) else { return Ok(false) };
        // every bible needed (asked for together, so they arrive together)
        let old_main = self.cached_bible(&old_main_id);
        let all: Vec<Option<Rc<Bible>>> = shown.iter().map(|id| self.cached_bible(id)).collect();
        let (Some(old_main), Some(all)) = (old_main, all.into_iter().collect::<Option<Vec<_>>>()) else {
            return Err(t("bible_item.loading"));
        };
        let main = all[0].clone();
        let extras = &all[1..];
        let lang = current_language();
        let mut hits = Vec::new();
        for v in &mut p.verses {
            let Some(book) = self.verse_book(&old_main, v) else { continue };
            v.book_number = book;
            if v.verse == 0 {
                continue;
            }
            if let Some(bi) = main.books.iter().position(|b| b.number == book) {
                let b = &main.books[bi];
                if let Some(ci) = b.chapters.iter().position(|c| c.number == v.chapter)
                    && let Some(vi) = b.chapters[ci].verses.iter().position(|x| x.number == v.verse)
                {
                    v.text = b.chapters[ci].verses[vi].text.clone();
                    hits.push(crate::bible::Hit { book: bi, chapter: ci, verse: vi });
                }
                v.book = main.book_name(bi, &lang);
            }
            v.extra = extras.iter().map(|b| find_verse(b, book, v.chapter, v.verse).map(|x| x.text.clone()).unwrap_or_default()).collect();
        }
        // the whole bible keeps its title
        if hits.len() == p.verses.len() && !hits.is_empty() && !p.whole {
            p.reference = main.format_reference(&hits, &lang);
        }
        p.bible = main.meta.id.clone();
        p.version = main.meta.abbrev.clone();
        p.extra_versions = extras.iter().map(|b| b.meta.abbrev.clone()).collect();
        p.extra_bibles = shown[1..].to_vec();
        match r {
            ItemRef::Service(i) => {
                if let Some(it) = self.service.items.get_mut(i) {
                    it.kind = ItemKind::Bible(p);
                }
            }
            ItemRef::Quick => {
                if let Some(q) = &mut self.quick {
                    q.kind = ItemKind::Bible(p);
                }
            }
        }
        // what is live of this item shows the new translations right away
        if let Some((o_book, o_ch, o_v)) = self.bible_outside_live().filter(|(x, _)| *x == r).map(|(_, o)| o) {
            self.bible_item_show_verse(r, o_book, o_ch, o_v);
        } else if let Some((lr, ls)) = self.live_pos
            && lr == r
            && let Some(s) = self.slides_of(r).get(ls)
        {
            self.set_live(s.scene.clone(), Some((lr, ls)));
        }
        Ok(true)
    }

    /// The language of a bible (by id).
    fn bible_language(&self, id: &str) -> Option<String> {
        self.bibles.iter().find(|b| b.id == id).map(|b| b.language.clone())
    }

    /// The bibles item `r` shows, the main one first (its id also for older files).
    fn shown_of(&self, p: &Passage) -> Option<Vec<String>> {
        let mut shown = p.shown_bibles();
        if shown.first().is_none_or(String::is_empty) {
            let main = self.passage_bible_id(p)?;
            if shown.is_empty() {
                shown.push(main);
            } else {
                shown[0] = main;
            }
        }
        Some(shown)
    }

    /// Turns language `lang` on (its first translation is added) or off for item `r`.
    pub fn bible_item_language(&mut self, r: ItemRef, lang: &str, on: bool) -> Result<bool, String> {
        let Some(p) = self.passage_of(r) else { return Ok(false) };
        let Some(mut shown) = self.shown_of(&p) else { return Ok(false) };
        let has = shown.iter().position(|id| self.bible_language(id).as_deref() == Some(lang));
        match (on, has) {
            (true, None) => {
                let Some(b) = self.bibles.iter().find(|b| b.language == lang) else { return Ok(false) };
                shown.push(b.id.clone());
            }
            (false, Some(i)) if shown.len() > 1 => {
                shown.remove(i);
            }
            _ => return Ok(false),
        }
        self.bible_item_set_shown(r, shown)
    }

    /// Shows translation `id` in item `r`: it replaces the translation of its language, or is
    /// added when its language is not shown yet.
    pub fn bible_item_translation(&mut self, r: ItemRef, id: &str) -> Result<bool, String> {
        let Some(p) = self.passage_of(r) else { return Ok(false) };
        let Some(lang) = self.bible_language(id) else { return Ok(false) };
        let Some(mut shown) = self.shown_of(&p) else { return Ok(false) };
        match shown.iter().position(|s| self.bible_language(s).as_deref() == Some(lang.as_str())) {
            Some(i) => shown[i] = id.to_string(),
            None => shown.push(id.to_string()),
        }
        self.nav_for(r).focus_lang = Some(lang);
        self.bible_item_set_shown(r, shown)
    }

    /// The `bible-item` tool: what the controls of the selected bible item do.
    pub fn bible_item_command(&mut self, args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
        use serde_json::Value;
        let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let r = self.sel_item.ok_or("no item is selected (select-item first)")?;
        let Some(p) = self.passage_of(r) else { return Err("the selected item is not a bible passage".into()) };
        let main_id =
            self.passage_bible_id(&p).ok_or_else(|| format!("the passage's bible ({}) is not in this browser (list-bibles)", p.version))?;
        let main = self.cached_bible(&main_id).ok_or_else(|| t("bible_item.loading"))?;
        let translation = text("translation");
        if !translation.is_empty() {
            let id = self.find_bible(&translation).ok_or_else(|| format!("no bible {translation:?} (list-bibles)"))?;
            self.bible_item_translation(r, &id)?;
        }
        let language = text("language");
        if !language.is_empty() {
            let code = crate::bible::normalize_language(&language);
            if !self.bibles.iter().any(|b| b.language == code) {
                return Err(format!("no bible in language {language:?} (list-bibles)"));
            }
            let on = args.get("show").and_then(Value::as_str).is_none_or(|s| s == "on");
            let p = self.passage_of(r).ok_or("the item is gone")?;
            let shown_langs: Vec<String> = self.shown_of(&p).unwrap_or_default().iter().filter_map(|id| self.bible_language(id)).collect();
            if !on && shown_langs.len() <= 1 && shown_langs.contains(&code) {
                return Err("the only shown language cannot be turned off".into());
            }
            self.bible_item_language(r, &code, on)?;
        }
        if args.contains_key("search") {
            let found = self.bible_item_search(r, &text("search"))?;
            return Ok(if found.is_empty() { "nothing to search for".into() } else { found });
        }
        // a book of the lists (as typing its first letters there)
        let book_arg = text("book");
        let mut book_number = None;
        if !book_arg.is_empty() {
            let lang = current_language();
            let names: Vec<String> = (0..main.books.len()).map(|i| main.book_name(i, &lang)).collect();
            let i = main
                .find_book(&book_arg, &lang)
                .or_else(|| type_to_find(&book_arg, &names, None))
                .ok_or_else(|| format!("no book {book_arg:?} in this bible"))?;
            let b = &main.books[i];
            book_number = Some(b.number);
            let first = b.chapters.first().map(|c| c.number);
            let nav = self.nav_for(r);
            nav.book = Some(b.number);
            nav.chapter = first;
            self.scroll_pending = true;
        }
        let chapter = args.get("chapter").and_then(Value::as_u64).map(|n| n as u32);
        let verse = args.get("verse").and_then(Value::as_u64).map(|n| n as u32);
        if chapter.is_some() || verse.is_some() {
            let (now_book, now_chapter, _) = self.bible_now(r).ok_or("the passage has no verse numbers")?;
            let book = book_number.unwrap_or(now_book);
            let chapter = chapter.unwrap_or(if book_number.is_some() { 1 } else { now_chapter });
            let verse = verse.unwrap_or(1);
            // as a click on the verse: live mode off — chosen only (go-live shows it)
            if !self.bible_item_click_verse(r, book, chapter, verse) {
                return Err(format!("no verse {chapter}:{verse} in this book"));
            }
        }
        // what it shows now
        let p = self.passage_of(r).ok_or("the item is gone")?;
        let shown: Vec<String> = self
            .shown_of(&p)
            .unwrap_or_default()
            .iter()
            .filter_map(|id| self.bibles.iter().find(|b| &b.id == id))
            .map(|b| format!("{} ({}, {})", b.abbrev, b.name, b.language))
            .collect();
        let now = match self.bible_now(r) {
            Some((b, c, v)) => {
                let lang = current_language();
                let name = main.books.iter().position(|x| x.number == b).map(|i| main.book_name(i, &lang)).unwrap_or_default();
                let text = find_verse(&main, b, c, v).map(|x| x.text.clone()).unwrap_or_default();
                format!("{name} {c}:{v}  {text}")
            }
            None => "-".into(),
        };
        Ok(format!("passage: {}\nshown: {}\nnow: {now}\n{}", p.reference, shown.join(", "), self.status_text()))
    }

    /// The bible controls in the middle column (instead of the slide pictures). Returns false
    /// when they cannot be shown (the passage's bible is not in this browser: the slides are
    /// shown then); while its bible is being read it says so.
    pub fn bible_item_panel(&mut self, ui: &mut egui::Ui, r: ItemRef) -> bool {
        let Some(p) = self.passage_of(r) else { return false };
        let Some(main_id) = self.passage_bible_id(&p) else { return false };
        let Some(main) = self.cached_bible(&main_id) else {
            ui.heading(self.item(r).map(|it| it.title()).unwrap_or_default());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(t("bible_item.loading"));
            });
            ui.ctx().request_repaint();
            return true;
        };
        let Some(now) = self.bible_now(r) else { return false };
        let lang = current_language();
        let live_color = crate::ui::LIVE;
        let languages: Vec<(String, Vec<BibleMeta>)> = self.bible_languages();
        let shown = self.shown_of(&p).unwrap_or_else(|| vec![main_id.clone()]);
        let shown_langs: Vec<String> = shown.iter().filter_map(|id| self.bible_language(id)).collect();
        let main_lang = shown_langs.first().cloned().unwrap_or_default();
        let focus = self.nav_for(r).focus_lang.clone().filter(|l| languages.iter().any(|(x, _)| x == l)).unwrap_or(main_lang);
        // the translation of the focused language: the shown one, else its first
        let focus_bible = shown
            .iter()
            .find(|id| self.bible_language(id).as_deref() == Some(focus.as_str()))
            .cloned()
            .or_else(|| languages.iter().find(|(l, _)| *l == focus).and_then(|(_, list)| list.first()).map(|b| b.id.clone()));
        let list_bible = focus_bible.as_deref().and_then(|id| self.cached_bible(id)).unwrap_or_else(|| main.clone());

        let mut set_translation = None;
        let mut set_language: Option<(String, bool)> = None;
        let mut set_focus = None;
        let mut set_book = None;
        let mut set_chapter = None;
        let mut show_verse = None;
        let mut search: Option<String> = None;
        let mut open_found = None;
        let found = self.nav_for(r).found;
        let (now_book, now_chapter, now_verse) = now;
        // the book and chapter the lists show
        let Some((sel_book, chapter)) = self.bible_lists_at(r, &main) else { return false };
        // typing went to an entry: it gets the keyboard focus
        let focus_list = self.nav_for(r).focus_list.take();
        let mut used_list = None;
        let mut list_rects = Vec::new();
        let outside = self.bible_outside_live().map(|(_, o)| o);
        let live_verse = match (outside, self.live_pos) {
            (Some(o), _) => Some(o),
            (None, Some((lr, ls))) if lr == r => {
                let per = self.settings.verses_per_slide.max(1);
                p.verses.get(ls * per).and_then(|v| Some((self.verse_book(&main, v)?, v.chapter, v.verse)))
            }
            _ => None,
        };
        let in_passage = |book: u32, c: u32, v: u32| {
            p.verses.iter().any(|x| x.chapter == c && x.verse == v && (x.book_number == 0 || x.book_number == book))
        };

        ui.heading(self.item(r).map(|it| it.title()).unwrap_or_default());
        // top: translations (left), languages, the search and the verse shown now (right)
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.label(RichText::new(t("bible_item.translation")).strong()).on_hover_text(t("bible_item.translation_hint"));
                if let Some((_, list)) = languages.iter().find(|(l, _)| *l == focus) {
                    // many translations of a language scroll (the lists below stay in view)
                    egui::ScrollArea::vertical().id_salt("bi_translations").max_height(150.0).show(ui, |ui| {
                        for b in list {
                            let on = shown.contains(&b.id);
                            let r = ui.selectable_label(on, format!("{} ({})", b.abbrev, b.name)).on_hover_text(&b.name);
                            crate::ui::follow_focus(&r);
                            if r.clicked() && !on {
                                set_translation = Some(b.id.clone());
                            }
                        }
                    });
                }
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(t("bible_item.languages")).strong()).on_hover_text(t("bible_item.languages_hint"));
                ui.horizontal_wrapped(|ui| {
                    for (l, _) in &languages {
                        let mut on = shown_langs.contains(l);
                        let was = on;
                        if ui.checkbox(&mut on, "").on_hover_text(t("bible_item.show_language")).changed() && on != was {
                            set_language = Some((l.clone(), on));
                        }
                        if ui.selectable_label(*l == focus, crate::bible::language_name(l)).clicked() {
                            set_focus = Some(l.clone());
                        }
                        ui.add_space(8.0);
                    }
                });
                ui.add_space(4.0);
                // the search, right above the verse shown now
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut self.bible_nav.search)
                        .hint_text(t("bible.search_hint"))
                        .desired_width((ui.available_width() - 110.0).max(120.0));
                    let resp = ui.add(edit).on_hover_text(t("bible_item.search_hint"));
                    if self.focus_item_search {
                        resp.request_focus();
                        self.focus_item_search = false;
                    }
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button(format!("🔍 {}", t("bible.search"))).on_hover_text(t("bible_item.search_hint")).clicked() || enter {
                        search = Some(self.bible_nav.search.clone());
                    }
                });
                if !self.bible_nav.search_info.is_empty() {
                    ui.weak(&self.bible_nav.search_info);
                }
                if !self.bible_nav.hits.is_empty() {
                    egui::ScrollArea::vertical().id_salt("bi_hits").max_height(110.0).show(ui, |ui| {
                        for (at, label) in &self.bible_nav.hits {
                            let r = ui.add(egui::Button::selectable(self.bible_nav.found == Some(*at), label.as_str()).truncate());
                            crate::ui::follow_focus(&r);
                            if r.clicked() {
                                open_found = Some(*at);
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                // the verse shown now
                let book_index = main.books.iter().position(|b| b.number == now_book);
                let name = book_index.map(|i| main.book_name(i, &lang)).unwrap_or_default();
                let text = find_verse(&list_bible, now_book, now_chapter, now_verse).map(|v| v.text.clone()).unwrap_or_default();
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let is_live = live_verse == Some(now);
                    let head = RichText::new(format!("{name} {now_chapter}{}{now_verse}", sep(&lang))).strong();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(if is_live { head.color(live_color) } else { head }).on_hover_text(t("bible_item.now_hint"));
                        ui.label(text);
                    });
                });
            });
        });
        ui.separator();

        // bottom: books, chapters of the chosen book, the chapter's text in the focused language
        let Some(book) = main.books.iter().find(|b| b.number == sel_book).or_else(|| main.books.iter().find(|b| b.number == now_book))
        else {
            return true;
        };
        let sel_book = book.number;
        let height = (ui.available_height() - 8.0).max(120.0);
        let scroll_pending = self.scroll_pending;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(130.0);
                ui.label(RichText::new(t("bible_item.book")).strong()).on_hover_text(t("bible_item.type_book"));
                let out =
                    egui::ScrollArea::vertical().id_salt("bi_books").max_height(height - 24.0).auto_shrink([false, false]).show(ui, |ui| {
                        for (i, b) in main.books.iter().enumerate() {
                            let mut label = RichText::new(main.book_name(i, &lang));
                            if b.number == now_book {
                                label = label.strong();
                            }
                            let resp = ui.selectable_label(b.number == sel_book, label);
                            crate::ui::follow_focus(&resp);
                            if b.number == sel_book && scroll_pending {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            if b.number == sel_book && focus_list == Some(BibleList::Books) {
                                resp.request_focus();
                            }
                            if resp.clicked() || resp.has_focus() {
                                used_list = Some(BibleList::Books);
                            }
                            if resp.clicked() && b.number != sel_book {
                                set_book = Some((b.number, b.chapters.first().map(|c| c.number).unwrap_or(1)));
                            }
                        }
                    });
                list_rects.push((BibleList::Books, out.inner_rect));
            });
            ui.vertical(|ui| {
                ui.set_width(64.0);
                ui.label(RichText::new(t("bible_item.chapter")).strong()).on_hover_text(t("bible_item.type_number"));
                let out = egui::ScrollArea::vertical().id_salt("bi_chapters").max_height(height - 24.0).auto_shrink([false, false]).show(
                    ui,
                    |ui| {
                        for c in &book.chapters {
                            let mut label = RichText::new(c.number.to_string());
                            if sel_book == now_book && c.number == now_chapter {
                                label = label.strong();
                            }
                            let resp = ui.selectable_label(c.number == chapter, label);
                            crate::ui::follow_focus(&resp);
                            if c.number == chapter && scroll_pending {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            if c.number == chapter && focus_list == Some(BibleList::Chapters) {
                                resp.request_focus();
                            }
                            if resp.clicked() || resp.has_focus() {
                                used_list = Some(BibleList::Chapters);
                            }
                            if resp.clicked() {
                                set_chapter = Some(c.number);
                            }
                        }
                    },
                );
                list_rects.push((BibleList::Chapters, out.inner_rect));
            });
            ui.separator();
            ui.vertical(|ui| {
                let focus_name = focus_bible.as_deref().and_then(|id| self.bibles.iter().find(|b| b.id == id)).map(|b| b.abbrev.clone());
                ui.label(
                    RichText::new(format!(
                        "{} {}{}",
                        main.book_name(main.books.iter().position(|b| b.number == sel_book).unwrap_or(0), &lang),
                        chapter,
                        focus_name.map(|n| format!("  ({n})")).unwrap_or_default()
                    ))
                    .strong(),
                );
                let out =
                    egui::ScrollArea::vertical().id_salt("bi_text").max_height(height - 24.0).auto_shrink([false, false]).show(ui, |ui| {
                        let verses = list_bible
                            .books
                            .iter()
                            .find(|b| b.number == sel_book)
                            .and_then(|b| b.chapters.iter().find(|c| c.number == chapter))
                            .map(|c| c.verses.clone())
                            .unwrap_or_default();
                        for v in &verses {
                            let here = (sel_book, chapter, v.number);
                            let mut job = egui::text::LayoutJob::default();
                            let num_color = if live_verse == Some(here) {
                                live_color
                            } else if in_passage(sel_book, chapter, v.number) {
                                ui.visuals().strong_text_color()
                            } else {
                                ui.visuals().weak_text_color()
                            };
                            job.append(&format!("{}  ", v.number), 0.0, egui::TextFormat { color: num_color, ..Default::default() });
                            job.append(&v.text, 0.0, egui::TextFormat { color: ui.visuals().text_color(), ..Default::default() });
                            job.wrap.max_width = ui.available_width() - 10.0;
                            let marked = now == here || found == Some(here);
                            let resp = ui.add(egui::Button::selectable(marked, job).wrap()).on_hover_text(t("bible_item.verse_hint"));
                            crate::ui::follow_focus(&resp);
                            let scroll_here = if found.is_some() { found == Some(here) } else { now == here };
                            if scroll_here && scroll_pending {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            if scroll_here && focus_list == Some(BibleList::Verses) {
                                resp.request_focus();
                            }
                            if resp.clicked() || resp.has_focus() {
                                used_list = Some(BibleList::Verses);
                            }
                            if resp.clicked() {
                                show_verse = Some(here);
                            }
                        }
                    });
                list_rects.push((BibleList::Verses, out.inner_rect));
            });
        });
        self.scroll_pending = false;
        // the list used: a click into it (or its focused entry); a click elsewhere ends it
        let pressed_at = ui.input(|i| if i.pointer.any_pressed() { i.pointer.press_origin() } else { None });
        if let Some(pos) = pressed_at {
            self.bible_nav.list = list_rects.iter().find(|(_, rect)| rect.contains(pos)).map(|(l, _)| *l);
        }
        if let Some(l) = used_list {
            self.bible_nav.list = Some(l);
        }

        if let Some(l) = set_focus {
            self.nav_for(r).focus_lang = Some(l);
        }
        if let Some((b, c)) = set_book {
            let nav = self.nav_for(r);
            nav.book = Some(b);
            nav.chapter = Some(c);
            self.scroll_pending = true;
        }
        if let Some(c) = set_chapter {
            let nav = self.nav_for(r);
            nav.book = Some(sel_book);
            nav.chapter = Some(c);
        }
        if let Some(id) = set_translation
            && let Err(e) = self.bible_item_translation(r, &id)
        {
            // asked for: the next click works
            self.notify(e);
        }
        if let Some((l, on)) = set_language {
            if on {
                self.nav_for(r).focus_lang = Some(l.clone());
            }
            if let Err(e) = self.bible_item_language(r, &l, on) {
                self.notify(e);
            }
        }
        if let Some(q) = search {
            // what it found is shown in the panel (the answer text is for the tool)
            if let Err(e) = self.bible_item_search(r, &q) {
                self.notify(e);
            }
        }
        if let Some(at) = open_found {
            self.bible_item_open_found(r, at);
        }
        if let Some((b, c, v)) = show_verse {
            // live mode off: only chosen (the live key shows it)
            self.bible_item_click_verse(r, b, c, v);
        }
        true
    }
}
