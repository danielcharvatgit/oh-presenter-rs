//! Tests of the web edition, run outside the browser (`cargo test`): the browser's side is
//! memory then (see `js::native`), the UI runs headless.

use crate::app::{ItemRef, Purpose, Tab, WebApp};
use crate::js::native;
use crate::model::*;
use crate::shortcuts::{Action, KeyBinding, Shortcuts};
use eframe::egui::{self, Event, Key, Modifiers};

struct Harness {
    ctx: egui::Context,
    app: WebApp,
    texts: Vec<String>,
    /// Every text with where it was drawn, in the order drawn.
    placed: Vec<(String, egui::Rect)>,
    /// Every shape drawn in the last frame (nested lists flattened).
    shapes: Vec<egui::Shape>,
    /// Texts put on the clipboard in the last frame.
    copied: Vec<String>,
    /// Height of the browser window.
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

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        crate::render::install_fonts(&ctx);
        let app = WebApp::new(&ctx);
        let mut h = Self { ctx, app, texts: Vec::new(), placed: Vec::new(), shapes: Vec::new(), copied: Vec::new(), height: 900.0 };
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
        self.texts.clear();
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        for s in &out.shapes {
            collect(&s.shape, &mut self.texts);
        }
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
        self.copied = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
    }

    /// Where `text` was drawn in the Service tab's middle column.
    fn middle(&self, text: &str) -> Option<egui::Rect> {
        // between the item list (260) and the live panel (340 from the right)
        self.placed.iter().find(|(t, r)| t == text && r.left() > 270.0 && r.right() < 1050.0).map(|(_, r)| *r)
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

    fn has(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.contains(text))
    }
}

fn sample_song() -> Song {
    let mut s = Song::new();
    s.title = "Test song".into();
    s.author = "Someone".into();
    s.parts = vec![
        SongPart { tag: "V".into(), number: 1, text: "verse one".into(), translations: Vec::new() },
        SongPart { tag: "C".into(), number: 0, text: "chorus".into(), translations: Vec::new() },
        SongPart { tag: "V".into(), number: 2, text: "verse two\n---\nverse two b".into(), translations: Vec::new() },
    ];
    s.order = "V1 C V2 C".into();
    s
}

const ZEFANIA: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Test Bible">
  <INFORMATION><title>Test Bible</title><identifier>TB</identifier><language>en</language></INFORMATION>
  <BIBLEBOOK bnumber="1" bname="Genesis">
    <CHAPTER cnumber="1">
      <VERS vnumber="1">In the beginning God created the heaven and the earth.</VERS>
      <VERS vnumber="2">And the earth was without form, and void.</VERS>
      <VERS vnumber="3">And God said, Let there be light: and there was light.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
  <BIBLEBOOK bnumber="43" bname="John">
    <CHAPTER cnumber="3">
      <VERS vnumber="16">For God so loved the world, that he gave his only begotten Son.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
</XMLBIBLE>"#;

#[test]
fn languages_have_the_same_keys_and_cover_the_code() {
    let en = crate::i18n::parse(crate::i18n::source("en"));
    let cs = crate::i18n::parse(crate::i18n::source("cs"));
    let mut missing_cs: Vec<_> = en.keys().filter(|k| !cs.contains_key(*k)).collect();
    let mut missing_en: Vec<_> = cs.keys().filter(|k| !en.contains_key(*k)).collect();
    missing_cs.sort();
    missing_en.sort();
    assert!(missing_cs.is_empty(), "missing in cs.lang: {missing_cs:?}");
    assert!(missing_en.is_empty(), "missing in en.lang: {missing_en:?}");
    // every key the code asks for
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut missing = Vec::new();
    for f in std::fs::read_dir(dir).unwrap() {
        let src = std::fs::read_to_string(f.unwrap().path()).unwrap();
        for part in src.split("t(\"").skip(1).chain(src.split("tf(\"").skip(1)) {
            let key: String = part.chars().take_while(|c| *c != '"').collect();
            if key.contains('.') && !key.contains(' ') && !key.contains('{') && !en.contains_key(&key) {
                missing.push(key);
            }
        }
    }
    for a in Action::ALL {
        if !en.contains_key(&a.label_key()) {
            missing.push(a.label_key());
        }
    }
    for (code, _) in crate::app::MARKS {
        if !en.contains_key(&format!("mark.{code}")) {
            missing.push(format!("mark.{code}"));
        }
    }
    assert!(missing.is_empty(), "keys missing in en.lang: {missing:?}");
}

#[test]
fn shortcuts_avoid_the_browser_and_do_not_clash() {
    let s = Shortcuts::default();
    let mut seen = std::collections::HashMap::new();
    for a in Action::ALL {
        for b in s.bindings(*a) {
            assert!(!b.reserved(), "{a:?}: {b} belongs to the browser");
            if let Some(other) = seen.insert(b, *a) {
                panic!("{b} is used by {other:?} and {a:?}");
            }
            // the keys of song parts are not taken
            assert!(!crate::app::MARKS.iter().any(|(_, k)| b == KeyBinding::plain(*k)), "{a:?}: {b} is a song part key");
        }
    }
    // one key each, mostly single letters
    assert_eq!(s.bindings(Action::ToggleOutput), vec![KeyBinding::plain(Key::W)]);
    assert_eq!(s.bindings(Action::Find), vec![KeyBinding::plain(Key::S)]);
    assert_eq!(s.bindings(Action::AddToService), vec![KeyBinding::plain(Key::A)]);
    assert_eq!(KeyBinding::parse("Shift+N"), Some(KeyBinding::shift(Key::N)));
    assert_eq!(KeyBinding::from_event(Key::S, Modifiers::CTRL), None, "Ctrl+S is the browser's");
    let json = serde_json::to_string(&s).unwrap();
    let back: Shortcuts = serde_json::from_str(&json).unwrap();
    assert_eq!(back.bindings(Action::PrevItem), vec![KeyBinding::shift(Key::N)]);
}

#[test]
fn ui_presenting_with_keys_and_the_output_window() {
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "News".into(), text: "one\n---\ntwo".into() }));
    h.frame(vec![]);
    // ↓ selects the first slide and (live mode) shows it
    h.press(Key::ArrowDown);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 0));
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(0), 0)));
    // slides: V1 C V2a V2b C — C jumps to the chorus, 2 to verse two
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1);
    h.press(Key::Num2);
    assert_eq!(h.app.sel_slide, 2);
    // End: the last cell (V2, its second page; plan round 7)
    h.press(Key::End);
    assert_eq!(h.app.sel_slide, 3);
    h.press(Key::ArrowDown);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 3), "↓ stays in the song");
    h.press(Key::N);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)), "N: next item");
    h.frame(key_events(Key::N, Modifiers::SHIFT));
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)), "Shift+N: previous item");
    h.press(Key::N);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    // blank, freeze
    h.press(Key::Period);
    assert!(h.app.blank && h.app.shown() == Scene::Blank);
    h.press(Key::Period);
    h.press(Key::Comma);
    let frozen = h.app.shown();
    h.press(Key::ArrowDown);
    assert_eq!(h.app.shown(), frozen, "frozen: the output keeps its picture");
    h.press(Key::Comma);
    assert_ne!(h.app.shown(), frozen);
    // live mode off: selecting only previews; Enter shows it
    h.press(Key::L);
    assert!(!h.app.settings.live_follows_selection);
    let live = h.app.live_pos;
    h.press(Key::ArrowUp);
    assert_eq!(h.app.live_pos, live);
    h.press(Key::Enter);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 0)));
    // tabs: Shift+1 … Shift+4 from left to right; the Czech layout's 1 key is "+"
    for (k, tab) in [(Key::Num2, Tab::Songs), (Key::Num3, Tab::Bible), (Key::Num4, Tab::Settings), (Key::Num1, Tab::Service)] {
        h.frame(key_events(k, Modifiers::SHIFT));
        assert_eq!(h.app.tab, tab);
    }
    h.frame(vec![Event::Key { key: Key::Plus, physical_key: Some(Key::Num2), pressed: true, repeat: false, modifiers: Modifiers::SHIFT }]);
    assert_eq!(h.app.tab, Tab::Songs, "by the key's position");
    h.frame(key_events(Key::Num1, Modifiers::SHIFT));
    // the output window: opened with W, gets the live slide; its keys come back
    native::SENT.with(|s| s.borrow_mut().clear());
    h.press(Key::W);
    assert!(crate::js::output_open());
    h.frame(vec![]);
    let sent = native::SENT.with(|s| s.borrow().last().cloned()).expect("the live slide is sent");
    let msg: crate::output::OutputMsg = serde_json::from_str(&sent).unwrap();
    assert_eq!(msg.scene, h.app.shown());
    let n = native::SENT.with(|s| s.borrow().len());
    h.frame(vec![]);
    assert_eq!(native::SENT.with(|s| s.borrow().len()), n, "nothing new: nothing sent");
    native::INBOX.with(|i| i.borrow_mut().push(serde_json::to_string(&crate::output::FromOutput::Hello).unwrap()));
    h.frame(vec![]);
    assert_eq!(native::SENT.with(|s| s.borrow().len()), n + 1, "a new output window gets the slide");
    let before = h.app.sel_slide;
    native::INBOX.with(|i| i.borrow_mut().push(serde_json::to_string(&crate::output::FromOutput::Action(Action::NextSlide)).unwrap()));
    h.frame(vec![]);
    assert_eq!(h.app.sel_slide, before + 1, "a slide key pressed in the output window");
    h.press(Key::W);
    assert!(!crate::js::output_open());
    // keys never fire while typing
    h.app.tab = Tab::Songs;
    h.app.focus_song_search = true;
    h.frame(vec![]);
    h.frame(vec![Event::Text("w".into())]);
    h.press(Key::W);
    assert!(!crate::js::output_open(), "W typed into the search field");
}

#[test]
fn ui_add_to_service_with_a() {
    let mut h = Harness::new();
    // Songs: the open song
    h.app.tab = Tab::Songs;
    h.app.song = sample_song();
    h.frame(vec![]);
    h.press(Key::A);
    assert_eq!(h.app.service.items.len(), 1);
    // Bible: import, search, add
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    assert_eq!(h.app.bibles.len(), 1);
    assert_eq!(h.app.tab, Tab::Bible);
    h.app.bible.query = "Genesis 1:2-3".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 2);
    h.frame(vec![]);
    h.press(Key::A);
    assert_eq!(h.app.service.items.len(), 2);
    assert!(matches!(&h.app.service.items[1].kind, ItemKind::Bible(p) if p.verses.len() == 2));
    // Enter in the Bible tab: the verses live, as a quick passage; A in the Service tab adds it
    h.press(Key::Enter);
    assert_eq!(h.app.sel_item, Some(ItemRef::Quick));
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    assert!(h.has("⚡"));
    h.press(Key::A);
    assert_eq!((h.app.service.items.len(), h.app.quick.is_none()), (3, true));
    h.press(Key::A);
    assert_eq!(h.app.service.items.len(), 3, "no quick passage: nothing");
}

#[test]
fn bible_and_song_references_have_their_own_options() {
    let mut h = Harness::new();
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    h.app.bible.query = "John 3:16".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.service.items = vec![
        ServiceItem::new(ItemKind::Bible(p)),
        ServiceItem::new(ItemKind::Song(sample_song())),
        ServiceItem::new(ItemKind::Text { title: "News".into(), text: "one".into() }),
    ];
    let shown = |h: &Harness| -> Vec<(bool, String)> {
        h.app
            .service
            .items
            .iter()
            .map(|i| match &h.app.item_slides(i)[0].scene {
                Scene::Text(t) => (t.style.show_footer, t.footer.clone()),
                _ => panic!(),
            })
            .collect()
    };
    // songs and texts show no title by default (since 0.3.1 of the program)
    assert_eq!(shown(&h).iter().map(|x| x.0).collect::<Vec<_>>(), vec![true, false, false]);
    h.app.settings.text_style.show_footer = true;
    let s = shown(&h);
    assert_eq!(s.iter().map(|x| x.0).collect::<Vec<_>>(), vec![true, true, true]);
    assert_eq!(s[0].1, "John 3:16 (TB)");
    assert_eq!(s[1].1, "Test song — Someone");
    h.app.settings.show_bible_reference = false;
    assert_eq!(shown(&h).iter().map(|x| x.0).collect::<Vec<_>>(), vec![false, true, true]);
    h.app.settings.show_bible_reference = true;
    h.app.settings.text_style.show_footer = false;
    assert_eq!(shown(&h).iter().map(|x| x.0).collect::<Vec<_>>(), vec![true, false, false]);
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::settings_ui::SettingsSection::TextSlides;
    h.frame(vec![]);
    assert!(h.has("Bible: show the reference") && h.has("Songs and texts: show the title"));
}

#[test]
fn ui_every_command_works() {
    use serde_json::json;
    let mut h = Harness::new();
    let mut song = sample_song();
    song.title = "Command song".into();
    h.app.songs.push(song);
    let mut done = std::collections::BTreeSet::new();
    let mut run = |h: &mut Harness, name: &str, args: serde_json::Value| {
        done.insert(name.to_string());
        h.cmd(name, args)
    };
    run(&mut h, "new-service", json!({})).unwrap();
    run(&mut h, "add-text", json!({"title": "Welcome", "text": "one\n---\ntwo"})).unwrap();
    run(&mut h, "add-song", json!({"title": "command"})).unwrap();
    assert!(run(&mut h, "add-song", json!({"title": "nothing like it"})).is_err());
    assert!(run(&mut h, "add-song", json!({})).is_err(), "a required parameter");
    assert!(run(&mut h, "add-song", json!({"title": 3})).is_err(), "a wrong type");
    assert!(run(&mut h, "list-items", json!({})).unwrap().contains("Command song"));
    // song-item: the rows of the selected song item, as the Service tab shows them
    run(&mut h, "select-item", json!({"item": "Command song"})).unwrap();
    let rows = run(&mut h, "song-item", json!({})).unwrap();
    assert!(rows.contains("1. V1: verse one") && rows.contains("2. C: chorus"), "{rows}");
    run(&mut h, "song-item", json!({"row": 2, "text": "new chorus"})).unwrap();
    let id = match &h.app.service.items[1].kind {
        ItemKind::Song(s) => {
            assert_eq!(s.parts[1].text, "new chorus");
            s.id.clone()
        }
        k => panic!("{k:?}"),
    };
    assert_eq!(h.app.songs.iter().find(|s| s.id == id).unwrap().parts[1].text, "new chorus", "the library song too");
    run(&mut h, "song-item", json!({"add": "B"})).unwrap();
    assert!(run(&mut h, "song-item", json!({})).unwrap().contains("4. B: "));
    assert!(run(&mut h, "song-item", json!({"row": 9, "text": "x"})).is_err());
    assert!(run(&mut h, "song-item", json!({"row": 1, "column": 2, "text": "x"})).is_err(), "one column");
    assert!(run(&mut h, "song-item", json!({"add": "Q"})).is_err());
    run(&mut h, "song-item", json!({"select": true, "row": 2})).unwrap();
    assert_eq!(h.app.service_cell, Some((1, 0)));
    assert!(run(&mut h, "song-item", json!({"copy": true})).unwrap().contains("new chorus"));
    run(&mut h, "song-item", json!({"edit": true})).unwrap();
    assert!(h.app.service_cell_editing);
    h.app.service_cell_editing = false;
    let mut older = h.app.songs.iter().find(|s| s.id == id).unwrap().clone();
    older.parts[0].text = "older".into();
    if let ItemKind::Song(s) = &mut h.app.service.items[1].kind {
        *s = older.clone();
    }
    assert!(run(&mut h, "song-item", json!({"row": 1, "text": "x"})).is_err(), "it differs from the library");
    run(&mut h, "song-item", json!({"update": true})).unwrap();
    assert!(run(&mut h, "song-item", json!({})).unwrap().contains("1. V1: verse one"));
    run(&mut h, "select-item", json!({"item": "1"})).unwrap();
    assert!(run(&mut h, "song-item", json!({})).is_err(), "not a song");
    run(&mut h, "select-item", json!({"item": "1"})).unwrap();
    assert!(run(&mut h, "list-slides", json!({})).unwrap().contains("one"));
    run(&mut h, "select-slide", json!({"slide": 2})).unwrap();
    assert_eq!(h.app.sel_slide, 1);
    assert!(run(&mut h, "select-slide", json!({"slide": 9})).is_err());
    run(&mut h, "first-slide", json!({})).unwrap();
    run(&mut h, "next-slide", json!({})).unwrap();
    run(&mut h, "prev-slide", json!({})).unwrap();
    run(&mut h, "last-slide", json!({})).unwrap();
    run(&mut h, "next-item", json!({})).unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    run(&mut h, "prev-item", json!({})).unwrap();
    run(&mut h, "live-mode", json!({"state": "off"})).unwrap();
    run(&mut h, "go-live", json!({})).unwrap();
    run(&mut h, "rename-item", json!({"name": "Hello"})).unwrap();
    assert_eq!(h.app.service.items[0].title(), "Hello");
    run(&mut h, "move-down", json!({})).unwrap();
    run(&mut h, "move-up", json!({})).unwrap();
    assert_eq!(h.app.service.items[0].title(), "Hello");
    run(&mut h, "blank", json!({"state": "on"})).unwrap();
    assert!(h.app.blank);
    run(&mut h, "freeze", json!({})).unwrap();
    assert!(h.app.frozen.is_some());
    run(&mut h, "freeze", json!({"state": "off"})).unwrap();
    run(&mut h, "output", json!({"state": "open"})).unwrap();
    assert!(crate::js::output_open());
    run(&mut h, "output", json!({"state": "close"})).unwrap();
    run(&mut h, "alert", json!({"text": "Car 1AB"})).unwrap();
    assert!(run(&mut h, "status", json!({})).unwrap().contains("Car 1AB"));
    run(&mut h, "stop-alert", json!({})).unwrap();
    run(&mut h, "show-tab", json!({"tab": "songs"})).unwrap();
    assert_eq!(h.app.tab, Tab::Songs);
    assert!(run(&mut h, "list-songs", json!({"search": "comm"})).unwrap().contains("Command song"));
    assert!(run(&mut h, "list-bibles", json!({})).unwrap().contains("no bibles"));
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    assert!(run(&mut h, "list-bibles", json!({})).unwrap().contains("Test Bible"));
    assert!(run(&mut h, "bible", json!({"action": "search", "query": "light"})).unwrap().contains("Let there be light"));
    run(&mut h, "bible", json!({"action": "show", "query": "Genesis 1:1"})).unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Quick));
    let n = h.app.service.items.len();
    run(&mut h, "bible", json!({"action": "add", "query": "John 3:16"})).unwrap();
    run(&mut h, "add-to-service", json!({"tab": "service"})).unwrap();
    assert_eq!(h.app.service.items.len(), n + 2);
    assert!(run(&mut h, "remove-item", json!({})).is_err(), "the quick passage was selected");
    run(&mut h, "select-item", json!({"item": "Hello"})).unwrap();
    run(&mut h, "remove-item", json!({})).unwrap();
    assert_eq!(h.app.service.items.len(), n + 1);
    run(&mut h, "select-item", json!({"item": "John 3:16"})).unwrap();
    assert!(run(&mut h, "bible-item", json!({})).unwrap().contains("passage: John 3:16"));
    assert!(run(&mut h, "get-settings", json!({})).unwrap().contains("verses_per_slide"));
    run(&mut h, "set-setting", json!({"key": "verses_per_slide", "value": "2"})).unwrap();
    assert_eq!(h.app.settings.verses_per_slide, 2);
    run(&mut h, "set-setting", json!({"key": "show_bible_reference", "value": "false"})).unwrap();
    assert!(!h.app.settings.show_bible_reference);
    run(&mut h, "set-setting", json!({"key": "language", "value": "\"cs\""})).unwrap();
    assert_eq!(crate::i18n::current_language(), "cs");
    run(&mut h, "set-setting", json!({"key": "language", "value": "\"en\""})).unwrap();
    assert!(run(&mut h, "set-setting", json!({"key": "nonsense", "value": "1"})).is_err());
    assert!(run(&mut h, "fly", json!({})).is_err());
    for c in crate::commands::COMMANDS {
        assert!(done.contains(c.name), "{} untested", c.name);
    }
    // the tools as WebMCP gets them; a call through the queue is answered
    let tools: Vec<serde_json::Value> = serde_json::from_str(&crate::commands::tools_json()).unwrap();
    assert_eq!(tools.len(), crate::commands::COMMANDS.len());
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
    assert_eq!(h.app.tools, crate::commands::COMMANDS.len() as u32);
    native::COMMANDS.with(|c| c.borrow_mut().push(r#"{"id": 7, "name": "status", "args": {}}"#.into()));
    native::COMMANDS.with(|c| c.borrow_mut().push(r#"{"id": 8, "name": "select-slide", "args": {"slide": "x"}}"#.into()));
    h.frame(vec![]);
    let answers = native::ANSWERS.with(|a| a.borrow_mut().drain(..).collect::<Vec<_>>());
    assert_eq!(answers.len(), 2);
    assert!(answers[0].0 == 7.0 && answers[0].1 && answers[0].2.contains("live mode"));
    assert!(answers[1].0 == 8.0 && !answers[1].1);
}

#[test]
fn data_is_kept_in_the_browser() {
    let mut h = Harness::new();
    h.app.song = sample_song();
    h.app.save_song();
    h.app.add_to_service(ItemKind::Text { title: "Kept".into(), text: "x".into() });
    h.app.settings.verses_per_slide = 4;
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    h.frame(vec![]);
    // a new page (reload): everything is back, the bible from IndexedDB
    let h2 = Harness::new();
    assert_eq!(h2.app.songs.len(), 1);
    assert_eq!(h2.app.service.items.last().map(|i| i.title()), Some("Kept".into()));
    assert_eq!(h2.app.settings.verses_per_slide, 4);
    assert_eq!(h2.app.bible.current.as_ref().map(|b| b.meta.name.as_str()), Some("Test Bible"));
}

#[test]
fn services_open_and_save_as_ohsvc_with_pictures() {
    let mut h = Harness::new();
    // a picture added to the service
    let mut png = Vec::new();
    let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([10, 200, 30, 255]));
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    h.app.open_file(Purpose::Image, "photo.png", &png);
    h.app.add_to_service(ItemKind::Song(sample_song()));
    assert_eq!(h.app.service.items.len(), 2);
    h.app.service_name = "sunday".into();
    native::SAVED_FILES.with(|f| f.borrow_mut().clear());
    h.app.save_service_file();
    let (name, bytes) = native::SAVED_FILES.with(|f| f.borrow().last().cloned()).unwrap();
    assert_eq!(name, "sunday.ohsvc");
    let (service, media) = crate::service_file::read_service(&bytes).unwrap();
    assert_eq!(service, h.app.service);
    assert_eq!(media.len(), 1, "the picture goes with the service");
    // open it in a new page
    let mut h2 = Harness::new();
    h2.app.open_file(Purpose::Service, "sunday.ohsvc", &bytes);
    assert_eq!(h2.app.service, service);
    assert!(h2.app.tex.media.contains_key(&media[0].0));
    // the picture slide draws
    h2.app.select(ItemRef::Service(0), 0);
    h2.frame(vec![]);
    assert!(matches!(h2.app.live, Scene::Canvas(_)));
    // not a service
    h2.app.open_file(Purpose::Service, "x.ohsvc", b"nope");
    assert!(matches!(h2.app.dialog, Some(crate::app::Dialog::Message(_))));
}

#[test]
fn songs_import_like_the_program() {
    let s = crate::service_file::import_song("amazing.txt", "Verse one line\n\nR: Chorus line\n\n2. Second verse".as_bytes()).unwrap();
    assert_eq!(s.title, "amazing");
    assert_eq!(s.parts.iter().map(|p| p.code()).collect::<Vec<_>>(), vec!["V1", "C", "V2"]);
    let xml = crate::song_formats::song_to_openlyrics(&sample_song());
    let back = crate::service_file::import_song("x.xml", xml.as_bytes()).unwrap();
    assert_eq!(back.title, "Test song");
    assert_eq!(back.parts.len(), 3);
    assert!(crate::service_file::import_song("x.txt", b"  ").is_err());
    assert!(crate::service_file::import_bible("x.sqlite", b"").is_err());
}

#[test]
fn ui_every_tab_draws_in_both_languages() {
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.select(ItemRef::Service(0), 0);
    for lang in ["en", "cs"] {
        crate::i18n::set_language(lang);
        for (tab, key, _) in crate::app::TABS {
            h.app.tab = tab;
            h.frame(vec![]);
            h.frame(vec![]);
            assert!(h.has(&crate::i18n::t(key)), "{lang} {tab:?}");
        }
    }
    crate::i18n::set_language("en");
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    // the tabs from left to right, as their keys Shift+1 … Shift+4
    let at = |name: &str| h.texts.iter().position(|t| t == name).unwrap_or_else(|| panic!("{name}: {:?}", h.texts));
    assert!(at("Service") < at("Songs") && at("Songs") < at("Bible") && at("Bible") < at("Settings"));
    // every action is listed in Settings › Keyboard shortcuts (all of the page in view)
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::settings_ui::SettingsSection::Marks;
    h.height = 5000.0;
    h.frame(vec![]);
    h.frame(vec![]);
    for a in Action::ALL {
        assert!(h.has(&crate::i18n::t(&a.label_key())), "{a:?}");
    }
    // a key can be bound, the browser's cannot
    h.app.capture = Some(Action::Blank);
    h.frame(key_events(Key::K, Modifiers::NONE));
    assert!(h.app.settings.shortcuts.bindings(Action::Blank).contains(&KeyBinding::plain(Key::K)));
    h.app.capture = Some(Action::Blank);
    h.frame(key_events(Key::F5, Modifiers::NONE));
    assert!(!h.app.settings.shortcuts.bindings(Action::Blank).contains(&KeyBinding::plain(Key::F5)));
}

#[test]
fn the_output_window_shows_what_the_main_window_sends() {
    use crate::output::{FromOutput, OutputApp, OutputMsg};
    let ctx = egui::Context::default();
    crate::render::install_fonts(&ctx);
    native::SENT.with(|s| s.borrow_mut().clear());
    let mut out = OutputApp::new(&ctx);
    // it says hello to the main window
    let hello = native::SENT.with(|s| s.borrow_mut().drain(..).collect::<Vec<_>>());
    assert_eq!(hello, vec![serde_json::to_string(&FromOutput::Hello).unwrap()]);
    let frame = |out: &mut OutputApp, events: Vec<Event>| -> Vec<String> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 540.0))),
            events,
            ..Default::default()
        };
        let mut o = ctx.run_ui(input, |ui| out.frame(ui));
        o.textures_delta.clear();
        let mut texts = Vec::new();
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        for s in &o.shapes {
            collect(&s.shape, &mut texts);
        }
        texts
    };
    assert!(frame(&mut out, vec![]).iter().any(|t| t.contains("Waiting")));
    let scene = Scene::Text(TextScene {
        text: "Amazing grace".into(),
        extra: vec![],
        layout: ColumnLayout::default(),
        footer: "Hymn".into(),
        // (the title is off by default since 0.3.1 of the program)
        style: TextStyle { show_footer: true, ..TextStyle::default() },
        background: None,
    });
    let alert = Alert { text: "Car 1AB".into(), style: AlertStyle::default(), duration: 0.0 };
    let msg = OutputMsg {
        scene,
        alert: Some((alert, 0.5)),
        media: vec![],
        fullscreen_keys: vec![KeyBinding::plain(Key::F)],
        language: "en".into(),
    };
    native::INBOX.with(|i| i.borrow_mut().push(serde_json::to_string(&msg).unwrap()));
    let texts = frame(&mut out, vec![]);
    assert!(texts.iter().any(|t| t == "Amazing grace") && texts.iter().any(|t| t == "Hymn"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Car 1AB")), "the alert runs");
    // slide keys go to the main window
    frame(&mut out, key_events(Key::ArrowDown, Modifiers::NONE));
    let sent = native::SENT.with(|s| s.borrow_mut().drain(..).collect::<Vec<_>>());
    assert_eq!(sent, vec![serde_json::to_string(&FromOutput::Action(Action::NextSlide)).unwrap()]);
}

fn two_column_song() -> Song {
    let mut s = sample_song();
    s.title = "Two columns".into();
    s.columns = vec![SongColumn { name: "Čeština".into(), show: true }, SongColumn { name: "English".into(), show: true }];
    s.parts[0].text = "jedna\ndvě\ntři".into();
    s.parts[0].translations = vec!["one".into()];
    s.parts[1].text = "refrén".into();
    s.parts[1].translations = vec!["chorus".into()];
    s
}

#[test]
fn ui_song_items_show_their_cells_in_the_service_tab() {
    let mut h = Harness::new();
    let song = two_column_song();
    h.app.songs.push(song.clone());
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song.clone())));
    h.app.settings.live_follows_selection = false;
    h.app.select(ItemRef::Service(0), 0);
    h.frame(vec![]);
    h.frame(vec![]);
    // rows × columns instead of the slide pictures
    for t in ["Čeština", "English", "jedna\ndvě\ntři", "one", "refrén", "chorus", "V1", "C"] {
        assert!(h.middle(t).is_some(), "{t}: {:?}", h.placed);
    }
    let (cs, en) = (h.middle("Čeština").unwrap(), h.middle("English").unwrap());
    assert!(en.left() > cs.right() && (en.center().y - cs.center().y).abs() < 3.0, "side by side");
    let (one, three) = (h.middle("one").unwrap(), h.middle("jedna\ndvě\ntři").unwrap());
    assert!(one.left() > three.right() && (one.top() - three.top()).abs() < 8.0, "a row's cells side by side");
    assert!(!h.texts.iter().any(|t| t.starts_with("2  C")), "no slide grid: {:?}", h.texts);
    // equal height of a row's cells (as high as its longest text)
    let bg = h.ctx.global_style().visuals.text_edit_bg_color();
    let cell_of = |h: &Harness, r: egui::Rect| {
        h.shapes.iter().find_map(|s| match s {
            egui::Shape::Rect(x) if x.fill == bg && x.rect.contains_rect(r) => Some(x.rect),
            _ => None,
        })
    };
    let (a, b) = (cell_of(&h, three).unwrap(), cell_of(&h, one).unwrap());
    assert!((a.height() - b.height()).abs() < 1.0 && b.height() >= three.height(), "{a:?} {b:?}");
    // a row's code selects its first slide
    let c = h.middle("C").unwrap();
    h.frame(click_at(c.center()));
    h.frame(vec![]);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 1));
    // a click selects a cell; typing changes nothing; presenting keys still work
    let chorus = h.middle("chorus").unwrap();
    h.frame(click_at(chorus.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((1, 1)));
    assert_eq!(h.app.sel_slide, 1, "a cell click leaves the slide");
    let sel = h.ctx.global_style().visuals.selection.stroke.color;
    let chorus = h.middle("chorus").unwrap();
    assert!(
        h.shapes
            .iter()
            .any(|s| matches!(s, egui::Shape::Rect(r) if r.rect.contains_rect(chorus) && r.stroke.width >= 2.0 && r.stroke.color == sel)),
        "the selected cell is framed"
    );
    h.frame(vec![Event::Text("X".into())]);
    let item = |h: &Harness| match &h.app.service.items[0].kind {
        ItemKind::Song(s) => s.clone(),
        k => panic!("{k:?}"),
    };
    assert_eq!(item(&h).parts[1].translations[0], "chorus");
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 2, "the slide keys work while a cell is selected");
    // Shift+C copies the cell (Ctrl+Shift+C too, when the browser lets it through)
    h.frame(key_events(Key::C, Modifiers::SHIFT));
    assert_eq!(h.copied, vec!["chorus".to_string()]);
    let ctrl_shift = Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    h.frame(key_events(Key::C, ctrl_shift));
    assert_eq!(h.copied, vec!["chorus".to_string()]);
    // Shift+E: editing; the text goes to the service, the library and the Songs tab's copy
    h.app.song = song.clone();
    h.frame(key_events(Key::E, Modifiers::SHIFT));
    assert!(h.app.service_cell_editing);
    h.frame(vec![]);
    h.frame(vec![Event::Text("!".into())]);
    assert_eq!(item(&h).parts[1].translations[0], "chorus!");
    assert_eq!(h.app.songs.iter().find(|s| s.id == song.id).unwrap().parts[1].translations[0], "chorus!");
    assert_eq!(h.app.song.parts[1].translations[0], "chorus!", "the Songs tab showed it unchanged");
    h.frame(key_events(Key::Escape, Modifiers::NONE));
    h.frame(vec![]);
    assert!(!h.app.service_cell_editing);
    // Add: buttons add rows (editable songs only)
    let bridge = h.middle(&crate::i18n::t("mark.B")).expect("the Add buttons");
    h.frame(click_at(bridge.center()));
    assert_eq!(item(&h).parts.len(), 4);
    // unsaved in the Songs tab: read-only, the hint says why, the edit key too
    h.app.song.parts[0].text = "unsaved".into();
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::t("service.song_edited_in_songs")), "{:?}", h.texts);
    h.frame(key_events(Key::E, Modifiers::SHIFT));
    assert!(!h.app.service_cell_editing);
    h.frame(click_at(h.middle(&crate::i18n::t("mark.B")).unwrap().center()));
    assert_eq!(item(&h).parts.len(), 4, "no rows added");
    // a service copy older than the library: "Update from the library"
    h.app.song = Song::new();
    let mut newer = h.app.songs.iter().find(|s| s.id == song.id).unwrap().clone();
    newer.parts[0].text = "newer".into();
    if let Some(s) = h.app.songs.iter_mut().find(|s| s.id == song.id) {
        *s = newer.clone();
    }
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::t("service.song_differs")));
    let update = h.placed.iter().find(|(t, _)| t.contains(&crate::i18n::t("service.song_update"))).unwrap().1;
    h.frame(click_at(update.center()));
    h.frame(vec![]);
    assert_eq!(item(&h), newer);
    // not in the library at all
    h.app.songs.retain(|s| s.id != song.id);
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::t("service.song_not_saved")));
    // the keys are listed and safe in the browser
    for a in [Action::EditCell, Action::CopyCell] {
        assert!(!h.app.settings.shortcuts.bindings(a).is_empty());
    }
    assert_eq!(Action::EditCell.defaults(), vec![KeyBinding::shift(Key::E)]);
    assert_eq!(Action::CopyCell.defaults(), vec![KeyBinding::shift(Key::C)]);
    // the buttons
    h.app.songs.push(song.clone());
    h.frame(vec![]);
    for b in [crate::i18n::t("service.edit_cell"), crate::i18n::t("service.copy_cell")] {
        assert!(h.has(&b), "{b}");
    }
}

#[test]
fn a_chosen_file_shows_what_is_done_with_it() {
    let mut h = Harness::new();
    h.app.inbox.borrow_mut().push(crate::app::Loaded::File(Purpose::Bible, "big.xml".into(), ZEFANIA.as_bytes().to_vec()));
    h.frame(vec![]);
    let status = crate::i18n::tf("file.busy_bible", &[("file", "big.xml")]);
    assert!(h.has(&status), "{status}: {:?}", h.texts);
    assert!(h.app.bibles.is_empty(), "not imported yet");
    h.frame(vec![]);
    assert_eq!(h.app.bibles.len(), 1);
    h.frame(vec![]);
    assert!(!h.has(&status));
    h.app.inbox.borrow_mut().push(crate::app::Loaded::File(Purpose::Service, "sunday.ohsvc".into(), b"nope".to_vec()));
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::tf("file.busy_open", &[("file", "sunday.ohsvc")])));
    h.frame(vec![]);
    h.app.inbox.borrow_mut().push(crate::app::Loaded::File(Purpose::Song, "a.cho".into(), b"{title: A}".to_vec()));
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::tf("file.busy_import", &[("file", "a.cho")])));
}

#[test]
fn files_too_big_for_the_browser_are_refused() {
    use crate::app::{WEB_MAX_FILE, check_file_size};
    assert_eq!(WEB_MAX_FILE, 256 << 20);
    assert_eq!(check_file_size("kjv.xml", 5 << 20), Ok(()));
    assert_eq!(check_file_size("kjv.xml", WEB_MAX_FILE), Ok(()));
    let err = check_file_size("huge.xml", 300 << 20).unwrap_err();
    assert_eq!(err, crate::i18n::tf("file.too_big", &[("file", "huge.xml"), ("size", "315 MB"), ("max", "268 MB")]));
    // the page is told the size first: a file too big is never read
    let mut h = Harness::new();
    h.app.file_too_big("huge.xml", 300 << 20);
    h.frame(vec![]);
    assert!(h.has("huge.xml"), "{:?}", h.texts);
}

/// plan: ↑ ↓ (the slide keys, ⏮ ⏭, next-slide / prev-slide) stay inside a song or a bible item;
/// N / Shift+N (the program: Ctrl+↓ / Ctrl+↑) move between items. Other items go on as before.
#[test]
fn ui_slide_keys_stay_inside_song_and_bible_items() {
    let mut h = Harness::new();
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    h.app.bible.query = "Genesis 1:2-3".into();
    h.app.run_bible_search();
    let passage = h.app.bible_selected_passage().unwrap();
    h.app.service.items = vec![
        ServiceItem::new(ItemKind::Text { title: "Before".into(), text: "a\n---\nb".into() }),
        ServiceItem::new(ItemKind::Song(sample_song())),
        ServiceItem::new(ItemKind::Bible(passage)),
        ServiceItem::new(ItemKind::Text { title: "After".into(), text: "c\n---\nd".into() }),
    ];
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    let at = |h: &Harness| (h.app.sel_item, h.app.sel_slide);
    // the last cell of the song: V2, its second page (slide 4, the chorus again, is no cell of
    // its own: plan round 7)
    let song_last = 3;
    let bible_last = h.app.slides_of(ItemRef::Service(2)).len() - 1;
    assert!(bible_last >= 1);
    for (r, last) in [(ItemRef::Service(1), song_last), (ItemRef::Service(2), bible_last)] {
        h.app.select(r, last);
        for k in [Key::ArrowDown, Key::ArrowRight, Key::PageDown] {
            h.press(k);
            assert_eq!(at(&h), (Some(r), last), "{k:?} at the end of {r:?}");
        }
        h.cmd("next-slide", serde_json::json!({})).unwrap();
        assert_eq!(at(&h), (Some(r), last), "next-slide at the end of {r:?}");
        h.app.select(r, 0);
        for k in [Key::ArrowUp, Key::ArrowLeft, Key::PageUp] {
            h.press(k);
            assert_eq!(at(&h), (Some(r), 0), "{k:?} at the start of {r:?}");
        }
        h.cmd("prev-slide", serde_json::json!({})).unwrap();
        assert_eq!(at(&h), (Some(r), 0), "prev-slide at the start of {r:?}");
        h.press(Key::ArrowDown);
        assert_eq!(at(&h), (Some(r), 1), "inside the item ↓ steps");
    }
    h.press(Key::N);
    assert_eq!(at(&h), (Some(ItemRef::Service(3)), 0));
    h.frame(key_events(Key::N, Modifiers::SHIFT));
    assert_eq!(at(&h), (Some(ItemRef::Service(2)), 0));
    // text items still go on
    h.app.select(ItemRef::Service(0), 1);
    h.press(Key::ArrowDown);
    assert_eq!(at(&h), (Some(ItemRef::Service(1)), 0));
    h.app.select(ItemRef::Service(3), 0);
    h.press(Key::ArrowUp);
    assert_eq!(at(&h), (Some(ItemRef::Service(2)), bible_last));
    // Settings › keyboard shortcuts says so
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::settings_ui::SettingsSection::Marks;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::t("settings.slide_keys_in_item")), "{:?}", h.texts);
    assert!(crate::i18n::t("action.NextSlide").contains("cell"));
}

/// plan: in live mode the selected cell of a song item follows the projected slide; a click
/// on a cell (and `song-item select`) projects its row. Live mode off: as before.
#[test]
fn ui_song_cell_follows_the_projection_in_live_mode() {
    let mut h = Harness::new();
    let song = two_column_song();
    h.app.songs.push(song.clone());
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song.clone())));
    h.app.tab = Tab::Service;
    let r = ItemRef::Service(0);
    // slides: V1 C V2a V2b C; rows: V1 C V2
    h.app.settings.live_follows_selection = false;
    h.app.select(r, 0);
    h.frame(vec![]);
    h.app.select_cell(0, 1).unwrap();
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((0, 1)), "no sync without live mode");
    h.app.settings.live_follows_selection = true;
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((0, 1)));
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 1)));
    assert_eq!(h.app.service_cell, Some((1, 1)), "↓: the cell follows the projection");
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((2, 1)), "verse two");
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((2, 1)), "verse two, its second slide");
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((2, 1)), "the last cell: ↓ stays (plan round 7)");
    // no cell selected: the first column
    h.app.service_cell = None;
    h.cmd("select-slide", serde_json::json!({"slide": 1})).unwrap();
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((0, 0)));
    // a click on a cell projects its row
    let chorus = h.middle("chorus").unwrap();
    h.frame(click_at(chorus.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((1, 1)));
    assert_eq!(h.app.live_pos, Some((r, 1)), "the clicked row is projected");
    // song-item select does the same; copy does not project
    h.cmd("song-item", serde_json::json!({"select": true, "row": 1, "column": 2})).unwrap();
    h.frame(vec![]);
    assert_eq!((h.app.service_cell, h.app.live_pos), (Some((0, 1)), Some((r, 0))));
    h.cmd("song-item", serde_json::json!({"copy": true, "row": 2, "column": 1})).unwrap();
    assert_eq!(h.app.live_pos, Some((r, 0)), "copy projects nothing");
    // live mode off: a click selects only the cell
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    let refren = h.middle("refrén").unwrap();
    h.frame(click_at(refren.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((1, 0)));
    assert_eq!(h.app.live_pos, Some((r, 0)));
}

/// plan: Settings › Bible offers the bible import and lists the bibles.
#[test]
fn settings_bible_section_imports_bibles() {
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::settings_ui::SettingsSection::Bible;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.has(&crate::i18n::t("settings.bible_import")), "{:?}", h.texts);
    h.app.open_file(Purpose::Bible, "test.xml", ZEFANIA.as_bytes());
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    let name = h.app.bibles[0].name.clone();
    assert!(h.has(&name), "{name}: {:?}", h.texts);
    assert!(h.has(&crate::i18n::t("settings.bible_import")));
}

// ---------------------------------------------------------------------------
// plan 0.3.2 round 6 (as the program)

/// plan: a mark key goes to the first slide of a name that is there several times; differently
/// named slides are cycled through at their first slides. `song-item mark=` does the same.
#[test]
fn ui_mark_keys_go_to_the_first_of_a_name_and_cycle_between_names() {
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    // slides: V1 C V2a V2b C
    h.app.select(ItemRef::Service(0), 4);
    h.frame(vec![]);
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "from the last chorus: the first one");
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "the same name again: stays");
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 0);
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 2, "V2 at its first page");
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 0, "never V2's second page");
    h.app.select(ItemRef::Service(0), 4);
    h.cmd("song-item", serde_json::json!({"mark": "C"})).unwrap();
    assert_eq!(h.app.sel_slide, 1);
    h.cmd("song-item", serde_json::json!({"mark": "V"})).unwrap();
    h.cmd("song-item", serde_json::json!({"mark": "V"})).unwrap();
    assert_eq!(h.app.sel_slide, 2);
}

/// plan: a new song row gets the focus at once (Service tab: its first cell, being edited;
/// also `song-item add=`; Songs tab: its text field).
#[test]
fn ui_a_new_song_row_gets_the_focus() {
    let mut h = Harness::new();
    let song = two_column_song();
    h.app.songs.push(song.clone());
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song.clone())));
    h.app.settings.live_follows_selection = false;
    h.app.select(ItemRef::Service(0), 0);
    h.frame(vec![]);
    h.frame(vec![]);
    let verse = crate::i18n::t("mark.V");
    let add = h.placed.iter().filter(|(t, r)| *t == verse && r.left() > 270.0 && r.right() < 1050.0).map(|(_, r)| *r).next_back();
    let add = add.unwrap_or_else(|| panic!("{:?}", h.placed));
    h.frame(click_at(add.center()));
    h.frame(vec![]);
    h.frame(vec![]);
    let n = song.parts.len();
    assert_eq!(h.app.service_cell, Some((n, 0)), "the new row's first cell");
    assert!(h.app.service_cell_editing, "…being edited");
    h.frame(vec![Event::Text("new words".into())]);
    h.frame(vec![]);
    match &h.app.service.items[0].kind {
        ItemKind::Song(s) => assert_eq!(s.parts[n].text, "new words"),
        k => panic!("{k:?}"),
    }
    h.app.service_cell_editing = false;
    h.cmd("song-item", serde_json::json!({"add": "C"})).unwrap();
    assert_eq!(h.app.service_cell, Some((n + 1, 0)));
    assert!(h.app.service_cell_editing);
    // the Songs tab
    h.app.service_cell_editing = false;
    h.app.tab = Tab::Songs;
    h.app.song = sample_song();
    h.frame(vec![]);
    h.frame(vec![]);
    let m = h.app.song.parts.len();
    let label = format!("➕ {verse}");
    let add = h.placed.iter().find(|(t, _)| *t == label).map(|(_, r)| *r).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(add.center()));
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.song.parts.len(), m + 1);
    h.frame(vec![Event::Text("typed".into())]);
    h.frame(vec![]);
    assert_eq!(h.app.song.parts[m].text, "typed", "the new part's field has the focus");
}

/// plan: J and a number (one or two digits) go to that item of the service.
#[test]
fn ui_j_and_a_number_go_to_that_item() {
    let mut h = Harness::new();
    for i in 1..=12 {
        h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: format!("Item {i}"), text: format!("text {i}") }));
    }
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    h.press(Key::J);
    h.press(Key::Num1);
    h.press(Key::Num2);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(11)), "J 1 2: item 12");
    h.press(Key::J);
    h.press(Key::Num3);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(2)), "J 3: item 3 at once");
    h.press(Key::J);
    h.press(Key::Num1);
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)), "J 1 Enter: item 1");
    h.app.service.items.truncate(3);
    h.app.select(ItemRef::Service(1), 0);
    h.press(Key::J);
    h.press(Key::Num7);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)), "no item 7: nothing changes");
    assert_eq!(Action::GoToItem.defaults(), vec![KeyBinding::plain(Key::J)]);
    assert!(Action::ALL.contains(&Action::GoToItem));
    assert_ne!(crate::i18n::t("action.GoToItem"), "action.GoToItem");
}

/// plan: an open menu scrolls to the option focused with the keyboard (Add song).
#[test]
fn ui_the_add_song_menu_scrolls_to_the_focused_song() {
    let mut h = Harness::new();
    for i in 1..=60 {
        let mut s = sample_song();
        s.title = format!("Song {i:02}");
        h.app.songs.push(s);
    }
    h.frame(vec![]);
    let label = format!("➕ {}", crate::i18n::t("service.add_song"));
    let button = h.placed.iter().find(|(t, _)| *t == label).map(|(_, r)| *r).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(button.center()));
    h.frame(vec![]);
    assert!(h.has("Song 01"), "the menu is open");
    let mut hidden_at_first = 0;
    let mut checked = 0;
    for _ in 0..120 {
        h.press(Key::Tab);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let first = h.ctx.read_response(id).unwrap();
        if first.layer_id.order == egui::Order::Background {
            continue;
        }
        if first.interact_rect != first.rect {
            hidden_at_first += 1;
        }
        for _ in 0..40 {
            h.frame(vec![]);
        }
        let r = h.ctx.read_response(id).unwrap();
        assert!(
            r.interact_rect.expand(0.5).contains_rect(r.rect),
            "the focused song stays out of view: {:?} shown {:?}",
            r.rect,
            r.interact_rect
        );
        checked += 1;
    }
    assert!(checked > 30, "Tab went through the songs ({checked})");
    assert!(hidden_at_first > 0, "the menu is longer than its view");
}

// ---------------------------------------------------------------------------
// plan round 7

/// plan: Shift+F10 and the Menu ("right click") key open a context menu of the selected service
/// item (also on right click), its first entry focused.
#[test]
fn ui_shift_f10_and_the_menu_key_open_an_items_context_menu() {
    let mut h = Harness::new();
    for title in ["Alpha", "Beta", "Gamma"] {
        h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: title.into(), text: "text".into() }));
    }
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(1), 0);
    h.frame(vec![]);
    let up = crate::i18n::t("service.move_up");
    let titles = |h: &Harness| h.app.service.items.iter().map(|i| i.title()).collect::<Vec<_>>();
    assert!(!h.texts.contains(&up), "no menu yet");
    h.frame(key_events(Key::F10, Modifiers::SHIFT));
    h.frame(vec![]);
    assert!(h.texts.contains(&up), "Shift+F10 opens the menu: {:?}", h.texts);
    for key in ["service.move_down", "service.rename", "service.remove"] {
        assert!(h.texts.iter().any(|t| t.contains(&crate::i18n::t(key))), "{key} in the menu");
    }
    let focused = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).expect("an entry of the menu is focused");
    let up_rect = h.placed.iter().find(|(t, _)| *t == up).map(|(_, r)| *r).unwrap();
    assert!(focused.rect.contains(up_rect.center()), "the first entry (Move up) has the focus");
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(titles(&h), ["Beta", "Alpha", "Gamma"], "Enter: Beta moved up");
    assert!(!h.texts.contains(&up), "the menu closed");
    h.press(Key::Menu);
    h.frame(vec![]);
    assert!(h.texts.contains(&up), "the Menu key opens it too");
    h.press(Key::Escape);
    h.frame(vec![]);
    // a right click on a row opens it as well
    let gamma = h.placed.iter().find(|(t, _)| t.ends_with("Gamma")).map(|(_, r)| *r).unwrap();
    h.frame(vec![
        Event::PointerMoved(gamma.center()),
        Event::PointerButton { pos: gamma.center(), button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos: gamma.center(), button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE },
    ]);
    h.frame(vec![]);
    assert!(h.texts.contains(&up), "right click opens the menu");
    // the key: both defaults, no browser key (the clash test checks the rest)
    assert_eq!(Action::ItemMenu.defaults(), vec![KeyBinding::shift(Key::F10), KeyBinding::plain(Key::Menu)]);
    assert!(Action::ALL.contains(&Action::ItemMenu));
    assert_ne!(crate::i18n::t("action.ItemMenu"), "action.ItemMenu");
}

/// plan: in a song item the slide keys go from cell to cell one by one, in the order the rows
/// are shown (each part once, its pages in turn).
#[test]
fn ui_slide_keys_go_through_a_songs_cells_one_by_one() {
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = Tab::Service;
    let r = ItemRef::Service(0);
    // rows V1 C V2; slides V1 C V2a V2b C
    h.app.select(r, 0);
    h.frame(vec![]);
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.press(Key::ArrowDown);
        seen.push(h.app.sel_slide);
    }
    assert_eq!(seen, [1, 2, 3, 3], "↓: cell after cell, the last one stays");
    h.app.select(r, 4);
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 2, "from the chorus sung again: the row after the chorus");
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 2, "after the mark key: the next cell");
    h.press(Key::End);
    assert_eq!(h.app.sel_slide, 3);
    h.press(Key::Home);
    assert_eq!(h.app.sel_slide, 0);
    h.app.select(r, 4);
    h.cmd("next-slide", serde_json::json!({})).unwrap();
    assert_eq!(h.app.sel_slide, 2);
    h.cmd("last-slide", serde_json::json!({})).unwrap();
    assert_eq!(h.app.sel_slide, 3);
}

/// plan (round 8): a song whose rows share a name (V1, C, V1): walking it in live mode the
/// selected cell goes to the very row shown — the second V1 too.
#[test]
fn ui_the_cell_follows_to_a_second_row_with_the_same_name() {
    let mut h = Harness::new();
    let mut song = Song::new();
    song.title = "Twin rows".into();
    song.parts = vec![
        SongPart { tag: "V".into(), number: 1, text: "first verse one".into(), translations: Vec::new() },
        SongPart { tag: "C".into(), number: 0, text: "the chorus".into(), translations: Vec::new() },
        SongPart { tag: "V".into(), number: 1, text: "second verse one".into(), translations: Vec::new() },
    ];
    assert_eq!(song.slide_rows(), vec![0, 1, 2]);
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song)));
    h.app.tab = Tab::Service;
    let r = ItemRef::Service(0);
    h.app.settings.live_follows_selection = true;
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 2)));
    assert_eq!(h.app.service_cell.map(|c| c.0), Some(2), "the cell is on the second V1 row");
    // its row name is the live one, not the first V1's
    let mut v1: Vec<egui::epaint::TextShape> = h
        .shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "V1" && t.pos.x > 270.0 && t.pos.x < 1050.0 => Some(t.clone()),
            _ => None,
        })
        .collect();
    v1.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    assert_eq!(v1.len(), 2, "{:?}", h.texts);
    let live = |t: &egui::epaint::TextShape| t.galley.job.sections.iter().any(|s| s.format.color == egui::Color32::from_rgb(220, 60, 60));
    assert!(!live(&v1[0]) && live(&v1[1]), "the second V1 is drawn as live");
}

/// plan (round 8): an entry of a list reached with the arrows (after Tab) scrolls into view,
/// as with Tab: the Songs tab's library list with many songs.
#[test]
fn ui_a_list_entry_reached_with_the_arrows_scrolls_into_view() {
    let mut h = Harness::new();
    for n in 1..=80 {
        let mut s = Song::new();
        s.title = format!("Arrow song {n:02}");
        h.app.songs.push(s);
    }
    h.app.tab = Tab::Songs;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.has("Arrow song 01") && !h.has("Arrow song 80"), "the last song is out of view at first");
    // Tab to the first song of the list
    let mut found = false;
    for _ in 0..80 {
        h.press(Key::Tab);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let r = h.ctx.read_response(id).unwrap();
        if h.placed.iter().any(|(t, p)| t == "Arrow song 01" && r.rect.contains(p.center())) {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches the first song: {:?}", h.texts);
    let mut moved = 0;
    let mut last = None;
    let mut seen_last = false;
    for _ in 0..79 {
        h.press(Key::ArrowDown);
        // (a scroll is animated)
        for _ in 0..20 {
            h.frame(vec![]);
        }
        let Some(id) = h.ctx.memory(|m| m.focused()) else { panic!("the focus is kept") };
        let r = h.ctx.read_response(id).unwrap();
        assert!(
            r.interact_rect.expand(0.5).contains_rect(r.rect) && r.rect.bottom() <= h.height,
            "the focused song is in view: {:?} shown {:?}",
            r.rect,
            r.interact_rect
        );
        if last != Some(id) {
            moved += 1;
            last = Some(id);
        }
        seen_last |= h.has("Arrow song 80");
    }
    assert!(moved >= 70, "↓ went through the songs ({moved})");
    assert!(seen_last, "the last song came into view");
}
