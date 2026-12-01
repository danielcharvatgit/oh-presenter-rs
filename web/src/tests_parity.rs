//! Tests of the web edition's parity with the program's "Large ui improvements" (DoD
//! web-parity, A1–A14): the Settings sections, the Bible tab's filters, browsing and "Add
//! whole Bible", the bible item browser of the Service tab, the blurred picture of a song
//! item and the "Saving …" status. Run outside the browser (`cargo test`).

use crate::app::{ItemRef, Purpose, Tab, WebApp};
use crate::bible_item::type_to_find;
use crate::i18n::{t, tf};
use crate::js::native;
use crate::model::*;
use crate::settings_ui::{FIXED_KEYS, SettingsSection};
use crate::shortcuts::{Action, KeyBinding};
use eframe::egui::{self, Event, Key, Modifiers};
use serde_json::json;

struct H {
    ctx: egui::Context,
    app: WebApp,
    texts: Vec<String>,
    placed: Vec<(String, egui::Rect)>,
    shapes: Vec<egui::Shape>,
    height: f32,
}

fn click_at(pos: egui::Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ]
}

fn key_events(k: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![
        Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers },
        Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers },
    ]
}

impl H {
    fn new() -> Self {
        crate::i18n::set_language("en");
        let ctx = egui::Context::default();
        crate::render::install_fonts(&ctx);
        let app = WebApp::new(&ctx);
        let mut h = Self { ctx, app, texts: Vec::new(), placed: Vec::new(), shapes: Vec::new(), height: 900.0 };
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, self.height))),
            events,
            ..Default::default()
        };
        eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut input);
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        fn flat(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
                s => out.push(s.clone()),
            }
        }
        self.shapes.clear();
        for s in &out.shapes {
            flat(&s.shape, &mut self.shapes);
        }
        self.placed = self
            .shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                _ => None,
            })
            .collect();
        self.texts = self.placed.iter().map(|(t, _)| t.clone()).collect();
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn press(&mut self, k: Key) {
        self.frame(key_events(k, Modifiers::NONE));
    }

    fn cmd(&mut self, name: &str, args: serde_json::Value) -> Result<String, String> {
        let ctx = self.ctx.clone();
        let out = self.app.run_command(name, args.as_object().unwrap(), &ctx);
        self.frame(vec![]);
        out
    }

    /// Some text drawn contains `text`.
    fn has(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.contains(text))
    }

    /// A text drawn exactly as `text` (inside `area`, when given).
    fn rect_of(&self, text: &str, area: Option<egui::Rect>) -> Option<egui::Rect> {
        self.placed.iter().find(|(t, r)| t == text && area.is_none_or(|a| a.contains(r.center()))).map(|(_, r)| *r)
    }

    /// Clicks the text drawn exactly as `text` (inside `area`, when given).
    fn click(&mut self, text: &str, area: Option<egui::Rect>) {
        let r = self.rect_of(text, area).unwrap_or_else(|| panic!("{text:?} not drawn: {:?}", self.texts));
        self.frame(click_at(r.center()));
        self.frame(vec![]);
    }
}

/// Where the Service tab draws its middle column (between the item list and the live panel).
fn middle() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(270.0, 30.0), egui::pos2(1050.0, 5000.0))
}

/// The Settings tab's section buttons (left).
fn sections_area() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, 40.0), egui::pos2(230.0, 5000.0))
}

const TB: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Parity Bible">
  <INFORMATION><title>Parity Bible</title><identifier>TB</identifier><language>en</language></INFORMATION>
  <BIBLEBOOK bnumber="1" bname="Genesis">
    <CHAPTER cnumber="1">
      <VERS vnumber="1">In the beginning God created the heaven and the earth.</VERS>
      <VERS vnumber="2">And the earth was without form, and void.</VERS>
      <VERS vnumber="3">And God said, Let there be light: and there was light.</VERS>
      <VERS vnumber="4">And the evening and the morning were the first day.</VERS>
      <VERS vnumber="5">And the dry land appeared.</VERS>
    </CHAPTER>
    <CHAPTER cnumber="2">
      <VERS vnumber="1">Thus the heavens and the earth were finished.</VERS>
      <VERS vnumber="2">And on the seventh day God ended his work.</VERS>
      <VERS vnumber="3">And he rested on the seventh day.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
  <BIBLEBOOK bnumber="2" bname="Exodus">
    <CHAPTER cnumber="1">
      <VERS vnumber="1">Now these are the names of the children of Israel.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
  <BIBLEBOOK bnumber="43" bname="John">
    <CHAPTER cnumber="3">
      <VERS vnumber="16">For God so loved the world, that he gave his only begotten Son.</VERS>
      <VERS vnumber="17">For God sent not his Son into the world to condemn the world.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
</XMLBIBLE>"#;

const CB: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Parita Bible">
  <INFORMATION><title>Parita Bible</title><identifier>CB</identifier><language>cs</language></INFORMATION>
  <BIBLEBOOK bnumber="1" bname="Genesis">
    <CHAPTER cnumber="1">
      <VERS vnumber="1">Na počátku stvořil Bůh nebe a zemi.</VERS>
      <VERS vnumber="2">Země byla pustá a prázdná.</VERS>
      <VERS vnumber="3">I řekl Bůh: Buď světlo!</VERS>
    </CHAPTER>
  </BIBLEBOOK>
  <BIBLEBOOK bnumber="43" bname="Jan">
    <CHAPTER cnumber="3">
      <VERS vnumber="16">Neboť tak Bůh miloval svět.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
</XMLBIBLE>"#;

/// A page with bible TB (current) and the passage Genesis 1:1-2 of it as service item 1.
fn with_passage() -> H {
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.service.items = vec![ServiceItem::new(ItemKind::Bible(p))];
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(0), 0);
    h.frames(3);
    h
}

/// The text shown live (a text slide's main text).
fn live_text(h: &H) -> String {
    match &h.app.live {
        Scene::Text(t) => t.text.clone(),
        other => format!("{other:?}"),
    }
}

fn passage_of(h: &H, i: usize) -> Passage {
    match &h.app.service.items[i].kind {
        ItemKind::Bible(p) => p.clone(),
        k => panic!("{k:?}"),
    }
}

// ---------------------------------------------------------------------------
// A1, A2: the Settings sections

#[test]
fn a1_settings_show_one_section_at_a_time() {
    let mut h = H::new();
    h.height = 5000.0;
    h.app.tab = Tab::Settings;
    h.frames(2);
    assert!(h.rect_of(&t("settings.title"), Some(sections_area())).is_some(), "{:?}", h.texts);
    for s in SettingsSection::ALL {
        assert!(h.rect_of(&t(s.label_key()), Some(sections_area())).is_some(), "{s:?} button: {:?}", h.texts);
    }
    assert_eq!(h.app.settings_section, SettingsSection::General, "General first");
    assert!(h.has(&t("settings.language")));
    assert!(!h.has(&t("action.Blank")) && !h.has(&t("settings.fixed_keys")), "the shortcuts are not in General");
    assert!(h.has(&t("settings.data")));
    // the shortcuts section: every action, the fixed keys
    h.click(&t("settings.marks_shortcuts"), Some(sections_area()));
    assert_eq!(h.app.settings_section, SettingsSection::Marks);
    for a in Action::ALL {
        assert!(h.has(&t(&a.label_key())), "{a:?}");
    }
    assert!(h.has(&t("settings.fixed_keys")));
    for (keys, key) in FIXED_KEYS {
        assert!(h.has(keys) && h.has(&t(key)), "{keys}");
    }
    assert!(!h.has(&t("settings.language")), "General's settings are not shown");
    assert!(h.has(&t("settings.data")));
    // the bible section
    h.click(&t("settings.bible"), Some(sections_area()));
    assert_eq!(h.app.settings_section, SettingsSection::Bible);
    assert!(h.has(&t("settings.bible_import")));
    assert!(!h.has(&t("action.Blank")));
    assert!(h.has(&t("settings.data")));
    // text slides, alerts
    h.click(&t("settings.text_slides"), Some(sections_area()));
    assert!(h.has(&t("settings.show_bible_reference")) && h.has(&t("settings.verses_per_slide")));
    h.click(&t("settings.alerts"), Some(sections_area()));
    assert!(h.has(&t("settings.alert_speed")) && !h.has(&t("settings.verses_per_slide")));
    assert!(h.has(&t("settings.data")));
}

#[test]
fn a2_show_tab_opens_a_settings_section() {
    let mut h = H::new();
    h.cmd("show-tab", json!({"tab": "settings", "section": "marks"})).unwrap();
    assert_eq!((h.app.tab, h.app.settings_section), (Tab::Settings, SettingsSection::Marks));
    h.cmd("show-tab", json!({"tab": "settings", "section": "bible"})).unwrap();
    assert_eq!(h.app.settings_section, SettingsSection::Bible);
    assert!(h.cmd("show-tab", json!({"tab": "settings", "section": "nope"})).is_err());
    assert!(h.cmd("show-tab", json!({"tab": "songs", "section": "marks"})).is_err());
    assert_eq!(h.app.tab, Tab::Settings, "a refused call changes nothing");
    h.cmd("show-tab", json!({"tab": "settings", "section": "text-slides"})).unwrap();
    assert_eq!(h.app.settings_section, SettingsSection::TextSlides);
}

// ---------------------------------------------------------------------------
// A3–A6: the Bible tab

#[test]
fn a3_search_filters_and_browsing_are_in_frames_of_their_own() {
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.tab = Tab::Bible;
    h.frames(2);
    let search = h.rect_of(&format!("🔍 {}", t("bible.filter")), None).unwrap_or_else(|| panic!("{:?}", h.texts));
    let browse = h.rect_of(&format!("📖 {}", t("bible.browse")), None).unwrap_or_else(|| panic!("{:?}", h.texts));
    let frames: Vec<egui::epaint::RectShape> = h
        .shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    let own = |a: egui::Rect, b: egui::Rect| {
        frames.iter().find(|f| f.rect.contains(a.center()) && !f.rect.contains(b.center()) && f.stroke.width > 0.0).cloned()
    };
    let s = own(search, browse).expect("a frame around Search in: only");
    let b = own(browse, search).expect("a frame around Browse: only");
    assert_ne!(s.fill, b.fill, "the two frames are filled differently");
}

/// The books of the verses found (canonical numbers).
fn found_books(h: &H) -> Vec<u32> {
    let bible = h.app.bible.current.as_ref().unwrap();
    h.app.bible.results.iter().map(|x| bible.books[x.book].number).collect()
}

#[test]
fn a4_the_word_search_keeps_to_the_testament_and_book_chosen() {
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.tab = Tab::Bible;
    h.cmd("bible", json!({"action": "search", "query": "God"})).unwrap();
    let all = found_books(&h);
    assert!(all.contains(&1) && all.contains(&43), "{all:?}");
    let out = h.cmd("bible", json!({"action": "search", "testament": "new"})).unwrap();
    assert!(out.contains("John 3:16") && !out.contains("Genesis"), "a changed filter runs the word search again: {out}");
    assert!(found_books(&h).iter().all(|b| *b == 43) && !found_books(&h).is_empty());
    h.cmd("bible", json!({"action": "search", "query": "God", "testament": "old"})).unwrap();
    assert!(found_books(&h).iter().all(|b| *b == 1) && !found_books(&h).is_empty());
    h.cmd("bible", json!({"action": "search", "query": "God", "testament": "all", "book": "Genesis"})).unwrap();
    assert!(found_books(&h).iter().all(|b| *b == 1) && found_books(&h).len() == 3, "{:?}", found_books(&h));
    assert!(h.cmd("bible", json!({"action": "search", "testament": "middle"})).is_err());
    assert!(h.cmd("bible", json!({"action": "search", "book": "Hezekiah"})).is_err());
    // the filters in the tab: a click on New Testament runs the last word search again
    h.cmd("bible", json!({"action": "search", "query": "God", "book": "all"})).unwrap();
    h.frames(2);
    assert!(found_books(&h).contains(&1));
    h.click(&t("bible.testament_new"), None);
    assert_eq!(h.app.bible.filter.testament, crate::bible::Testament::New);
    assert!(found_books(&h).iter().all(|b| *b == 43) && !found_books(&h).is_empty());
    // a reference is always found
    h.cmd("bible", json!({"action": "search", "query": "Genesis 1:1"})).unwrap();
    assert_eq!(found_books(&h), vec![1]);
}

#[test]
fn a5_browse_goes_chapter_by_chapter() {
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.tab = Tab::Bible;
    h.frames(2);
    h.click("▶", None);
    let chapters = |h: &H| {
        let bible = h.app.bible.current.as_ref().unwrap();
        h.app.bible.results.iter().map(|x| (x.book, bible.books[x.book].chapters[x.chapter].number)).collect::<Vec<_>>()
    };
    assert_eq!(chapters(&h), vec![(0, 2); 3], "all verses of Genesis 2");
    assert!(h.app.bible.selected.iter().all(|s| !s), "none selected");
    h.click("◀", None);
    assert_eq!(chapters(&h), vec![(0, 1); 5], "all verses of Genesis 1");
}

#[test]
fn a6_add_whole_bible_by_button_key_and_tool() {
    let mut fresh = H::new();
    assert!(fresh.cmd("bible", json!({"action": "add-whole"})).is_err(), "no bible");
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.tab = Tab::Bible;
    h.frames(2);
    // browsed: Genesis 2
    h.click("▶", None);
    let check = |h: &H, title: &str| {
        let item = h.app.service.items.last().unwrap();
        assert_eq!(item.title(), title);
        let p = match &item.kind {
            ItemKind::Bible(p) => p.clone(),
            k => panic!("{k:?}"),
        };
        assert!(p.whole);
        assert_eq!(p.verses.iter().map(|v| (v.book_number, v.chapter, v.verse)).collect::<Vec<_>>(), vec![(1, 2, 1), (1, 2, 2), (1, 2, 3)]);
    };
    h.click(&t("bible.add_whole"), None);
    assert_eq!(h.app.service.items.len(), 1);
    check(&h, "Whole Bible (TB)");
    h.frame(key_events(Key::A, Modifiers::SHIFT));
    assert_eq!(h.app.service.items.len(), 2);
    check(&h, "Whole Bible (TB)");
    h.cmd("bible", json!({"action": "add-whole"})).unwrap();
    assert_eq!(h.app.service.items.len(), 3);
    check(&h, "Whole Bible (TB)");
    crate::i18n::set_language("cs");
    h.cmd("bible", json!({"action": "add-whole"})).unwrap();
    check(&h, "Celá Bible (TB)");
    crate::i18n::set_language("en");
    // the key works in the Bible tab only
    h.app.tab = Tab::Service;
    h.frame(key_events(Key::A, Modifiers::SHIFT));
    assert_eq!(h.app.service.items.len(), 4);
    // Settings lists it with its key
    assert_eq!(h.app.settings.shortcuts.bindings(Action::AddWholeBible), vec![KeyBinding::shift(Key::A)]);
    h.cmd("show-tab", json!({"tab": "settings", "section": "marks"})).unwrap();
    h.height = 5000.0;
    h.frames(2);
    assert!(h.has(&t("action.AddWholeBible")) && h.has("Shift+A"));
}

// ---------------------------------------------------------------------------
// A7–A12: the bible item browser

#[test]
fn a7_a_bible_item_shows_its_books_chapters_and_verses() {
    let mut h = with_passage();
    let m = Some(middle());
    for key in ["bible_item.translation", "bible_item.languages", "bible_item.book", "bible_item.chapter"] {
        assert!(h.rect_of(&t(key), m).is_some(), "{key}: {:?}", h.texts);
    }
    for book in ["Genesis", "Exodus", "John"] {
        assert!(h.rect_of(book, m).is_some(), "{book}: {:?}", h.texts);
    }
    assert!(h.has("3  And God said, Let there be light"), "the chapter's text: {:?}", h.texts);
    assert!(!h.has("1  1:1"), "no slide pictures");
    // a passage of a bible not in this browser: its slides
    let mut p = passage_of(&h, 0);
    p.bible = "elsewhere".into();
    p.version = "XX".into();
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(p)));
    h.app.select(ItemRef::Service(1), 0);
    h.frames(2);
    assert!(h.has("1  1:1"), "{:?}", h.texts);
    assert!(h.rect_of(&t("bible_item.book"), m).is_none());
}

#[test]
fn a8_a_verse_clicked_goes_live_and_the_slide_keys_go_on_from_it() {
    let mut h = with_passage();
    let before = passage_of(&h, 0);
    let m = Some(middle());
    // live mode on: a verse outside the passage
    h.click("3  And God said, Let there be light: and there was light.", m);
    assert_eq!(live_text(&h), "And God said, Let there be light: and there was light.");
    assert_eq!(passage_of(&h, 0), before, "the item stays as it is");
    h.press(Key::ArrowDown);
    assert_eq!(live_text(&h), "And the evening and the morning were the first day.");
    // the last verse of the book: stays
    h.cmd("bible-item", json!({"chapter": 2, "verse": 3})).unwrap();
    assert_eq!(live_text(&h), "And he rested on the seventh day.");
    h.press(Key::ArrowDown);
    assert_eq!(live_text(&h), "And he rested on the seventh day.");
    h.press(Key::ArrowUp);
    assert_eq!(live_text(&h), "And on the seventh day God ended his work.");
    // a verse of the passage: its slide
    h.cmd("bible-item", json!({"chapter": 1})).unwrap();
    h.frames(2);
    h.click("1  In the beginning God created the heaven and the earth.", m);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 0));
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(0), 0)));
    // live mode off: chosen only, the live key shows it
    h.app.settings.live_follows_selection = false;
    let live = h.app.live.clone();
    h.click("4  And the evening and the morning were the first day.", m);
    assert_eq!(h.app.live, live, "nothing new is live");
    h.press(Key::Enter);
    assert_eq!(live_text(&h), "And the evening and the morning were the first day.");
}

#[test]
fn a9_letters_and_digits_typed_into_a_list() {
    let mut h = with_passage();
    let m = Some(middle());
    // a click into the Book list, then j: John
    h.click("Genesis", m);
    h.press(Key::J);
    assert_eq!(h.app.bible_nav.book, Some(43), "{:?}", h.app.bible_nav);
    assert!(h.app.goto_item.is_none(), "J went to the list, not to Go to item");
    h.frames(2);
    assert!(h.has("John 3"), "the lists show John: {:?}", h.texts);
    // Esc ends it: the next letter is a key again (G = go live)
    h.press(Key::Escape);
    assert_eq!(h.app.bible_nav.list, None);
    // a click into the Chapter list of Genesis, then 2
    h.cmd("bible-item", json!({"book": "Genesis"})).unwrap();
    h.frames(2);
    let chapters = egui::Rect::from_min_max(egui::pos2(270.0, 30.0), egui::pos2(560.0, 5000.0));
    h.click("1", Some(chapters));
    assert_eq!(h.app.bible_nav.list, Some(crate::bible_item::BibleList::Chapters));
    h.press(Key::Num2);
    assert_eq!((h.app.bible_nav.book, h.app.bible_nav.chapter), (Some(1), Some(2)));
    h.frames(2);
    assert!(h.has("Genesis 2"), "{:?}", h.texts);
    assert_eq!(h.app.sel_slide, 0, "2 went to the list, not to a verse key");
}

#[test]
fn a9_type_to_find_names() {
    let books: Vec<String> = ["Genesis", "Exodus", "1 Samuel", "Žalmy", "Galatians", "John"].iter().map(|s| s.to_string()).collect();
    assert_eq!(type_to_find("g", &books, None), Some(0));
    assert_eq!(type_to_find("g", &books, Some(0)), Some(4), "the same letter again: the next one");
    assert_eq!(type_to_find("g", &books, Some(4)), Some(0), "wraps around");
    assert_eq!(type_to_find("gal", &books, None), Some(4));
    assert_eq!(type_to_find("sam", &books, None), Some(2), "the start of a word");
    assert_eq!(type_to_find("zal", &books, None), Some(3), "diacritics ignored");
    assert_eq!(type_to_find("JO", &books, None), Some(5), "case ignored");
    assert_eq!(type_to_find("ggg", &books, Some(0)), Some(4), "a repeated letter is one letter");
    assert_eq!(type_to_find("q", &books, None), None);
}

#[test]
fn a10_the_items_own_search() {
    let mut h = with_passage();
    let live = h.app.live.clone();
    let out = h.cmd("bible-item", json!({"search": "John 3:16"})).unwrap();
    assert!(out.contains("John 3:16"), "{out}");
    assert_eq!((h.app.bible_nav.book, h.app.bible_nav.chapter, h.app.bible_nav.found), (Some(43), Some(3), Some((43, 3, 16))));
    assert_eq!(h.app.live, live, "nothing goes live");
    let out = h.cmd("bible-item", json!({"search": "light"})).unwrap();
    assert!(out.contains("Genesis 1:3"), "{out}");
    let out = h.cmd("bible-item", json!({"search": "zzzz"})).unwrap();
    assert!(out.contains(&t("bible_item.nothing_found")), "{out}");
    // the Find key: the item's search field, the Service tab stays
    h.press(Key::S);
    h.frames(2);
    assert_eq!(h.app.tab, Tab::Service);
    assert!(h.ctx.text_edit_focused(), "the item's search field has the keyboard");
}

#[test]
fn a11_translations_and_languages_of_a_bible_item() {
    let mut h = H::new();
    h.app.open_file(Purpose::Bible, "tb.xml", TB.as_bytes());
    h.app.tab = Tab::Bible;
    h.cmd("bible", json!({"action": "add-whole"})).unwrap();
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(p)));
    // a Czech bible (now the Bible tab's)
    h.app.open_file(Purpose::Bible, "cb.xml", CB.as_bytes());
    let cb = h.app.bibles.iter().find(|b| b.abbrev == "CB").unwrap().id.clone();
    h.cmd("select-item", json!({"item": "2"})).unwrap();
    // TB is not loaded now: asked for, the next call works
    let first = h.cmd("bible-item", json!({"translation": "CB"}));
    if let Err(e) = &first {
        assert!(e.contains(&t("bible_item.loading")), "{e}");
        h.frames(2);
        h.cmd("bible-item", json!({"translation": "CB"})).unwrap();
    }
    let p = passage_of(&h, 1);
    assert_eq!(p.extra_bibles, vec![cb.clone()]);
    assert_eq!(p.verses[0].extra, vec!["Na počátku stvořil Bůh nebe a zemi.".to_string()]);
    assert_eq!(p.verses[1].extra, vec!["Země byla pustá a prázdná.".to_string()]);
    h.cmd("bible-item", json!({"language": "cs", "show": "off"})).unwrap();
    assert!(passage_of(&h, 1).extra_bibles.is_empty());
    assert!(h.cmd("bible-item", json!({"language": "en", "show": "off"})).is_err(), "the only language");
    // the whole bible keeps its title
    h.cmd("select-item", json!({"item": "1"})).unwrap();
    let r = h.cmd("bible-item", json!({"translation": "CB"}));
    if r.is_err() {
        h.frames(2);
        h.cmd("bible-item", json!({"translation": "CB"})).unwrap();
    }
    assert_eq!(passage_of(&h, 0).extra_bibles, vec![cb]);
    assert_eq!(h.app.service.items[0].title(), "Whole Bible (TB)");
}

#[test]
fn a12_the_bible_item_tool() {
    let mut h = H::new();
    assert!(h.cmd("bible-item", json!({})).is_err(), "nothing selected");
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "T".into(), text: "x".into() }));
    h.cmd("select-item", json!({"item": "1"})).unwrap();
    assert!(h.cmd("bible-item", json!({})).is_err(), "not a bible item");
    let mut h = with_passage();
    let out = h.cmd("bible-item", json!({})).unwrap();
    assert!(out.contains("passage: Genesis 1:1-2") && out.contains("shown: TB") && out.contains("now: Genesis 1:1"), "{out}");
    h.cmd("bible-item", json!({"book": "John", "chapter": 3, "verse": 16})).unwrap();
    assert_eq!(live_text(&h), "For God so loved the world, that he gave his only begotten Son.");
    assert!(h.cmd("bible-item", json!({"book": "Hezekiah"})).is_err());
    assert!(h.cmd("bible-item", json!({"chapter": 9, "verse": 9})).is_err());
}

// ---------------------------------------------------------------------------
// A13, A14: the song item's picture, saving

#[test]
fn a13_a_song_items_picture_is_blurred_behind_its_rows() {
    let mut h = H::new();
    let mut png = Vec::new();
    let img = image::RgbaImage::from_fn(64, 36, |x, _| if x < 32 { image::Rgba([250, 0, 0, 255]) } else { image::Rgba([0, 0, 250, 255]) });
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    h.app.tex.add_media("bg.png", png);
    let mut song = Song::new();
    song.title = "Pictured".into();
    song.parts = vec![SongPart { tag: "V".into(), number: 1, text: "first row".into(), translations: Vec::new() }];
    let mut with = ServiceItem::new(ItemKind::Song(song.clone()));
    with.background = Some(BackgroundPicture { media: "bg.png".into(), width: 64, height: 36 });
    h.app.service.items = vec![with, ServiceItem::new(ItemKind::Song(song))];
    h.app.settings.live_follows_selection = false;
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(0), 0);
    h.frames(2);
    let ctx = h.ctx.clone();
    let blurred = h.app.tex.get_blurred(&ctx, "bg.png").unwrap().id();
    let sharp = h.app.tex.get(&ctx, "bg.png").unwrap().id();
    assert_ne!(blurred, sharp);
    let row = h.rect_of("V1", Some(middle())).unwrap_or_else(|| panic!("{:?}", h.texts));
    let images = |h: &H, id: egui::TextureId| -> Vec<egui::Rect> {
        h.shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Mesh(m) if m.texture_id == id => Some(m.calc_bounds()),
                _ => None,
            })
            .collect()
    };
    assert!(images(&h, blurred).iter().any(|r| r.contains(row.center())), "the blurred picture behind the first row");
    assert!(!images(&h, sharp).iter().any(|r| middle().contains(r.center())), "not the sharp one");
    // a song item without a picture
    h.app.select(ItemRef::Service(1), 0);
    h.frames(2);
    assert!(images(&h, blurred).is_empty());
}

#[test]
fn a14_saving_says_so_before_the_file_is_written() {
    let mut h = H::new();
    h.app.add_to_service(ItemKind::Text { title: "Kept".into(), text: "x".into() });
    h.app.service_name = "sunday".into();
    h.app.tab = Tab::Service;
    h.frames(2);
    native::SAVED_FILES.with(|f| f.borrow_mut().clear());
    let saving = tf("file.busy_save", &[("file", "sunday.ohsvc")]);
    let r = h.rect_of(&t("service.save"), None).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(r.center()));
    assert!(h.has(&saving), "{saving}: {:?}", h.texts);
    assert!(native::SAVED_FILES.with(|f| f.borrow().is_empty()), "not written yet");
    h.frame(vec![]);
    let saved = native::SAVED_FILES.with(|f| f.borrow().last().cloned());
    assert_eq!(saved.map(|(n, _)| n).as_deref(), Some("sunday.ohsvc"));
    h.frame(vec![]);
    assert!(!h.has(&saving), "done");
}
