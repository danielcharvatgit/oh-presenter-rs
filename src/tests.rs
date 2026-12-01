//! Tests against OpenLP's sample files (skipped when the OpenLP sources are not next to this crate).

use crate::{bible, formats, model::*};
use std::path::PathBuf;

fn openlp(rel: &str) -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../OpenLP-3.1.7/tests/resources").join(rel);
    p.exists().then_some(p)
}

fn test_home() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home");
    // SAFETY: tests only ever set this one variable, always to the same value
    unsafe { std::env::set_var("OH_PRESENTER_HOME", dir) };
}

#[test]
fn bibles_from_openlp_samples() {
    test_home();
    for (file, book, chapter, verse, needle) in [
        ("bibles/zefania-dk1933.xml", "1Mo 1:1", 1, 1, "Begyndelsen"),
        ("bibles/osis-kjv.xml", "Gen 1:1", 1, 1, "In the beginning"),
        ("bibles/opensong-dk1933.xml", "Gen 1:1", 1, 1, "Begyndelsen"),
        ("bibles/osis-web.xml", "Genesis 1:1", 1, 1, "beginning"),
    ] {
        let Some(path) = openlp(file) else { continue };
        let b = bible::import_file(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(b.verse_count() > 0, "{file}: no verses");
        let first = &b.books[0].chapters[0].verses[0];
        assert_eq!((b.books[0].chapters[0].number, first.number), (chapter, verse), "{file}");
        assert!(first.text.contains(needle), "{file}: {:?}", first.text);
        // Zefania files carry their own short names ("1Mo"), the others use the built-in table
        let r = b.parse_reference(book, "en");
        assert!(r.is_some(), "{file}: reference {book}");
        println!("{file}: {} '{}' {} verses", b.meta.name, b.meta.abbrev, b.verse_count());
    }
}

#[test]
fn osis_milestone_verses_do_not_leak_notes() {
    let Some(path) = openlp("bibles/osis-kjv.xml") else { return };
    let b = bible::import_file(&path).unwrap();
    let v = &b.books[0].chapters[0].verses[1];
    assert!(v.text.starts_with("And the earth was without form"), "{:?}", v.text);
}

#[test]
fn openlp_songs_database() {
    test_home();
    let Some(path) = openlp("songs/openlp/songs-2.4.6.sqlite") else { return };
    let songs = formats::import_openlp_songs_db(&path).unwrap();
    assert!(!songs.is_empty());
    let grace = songs.iter().find(|s| s.title == "Amazing Grace").expect("Amazing Grace");
    assert_eq!(grace.parts.len(), 6);
    assert_eq!(grace.order, "V1 V2 V3 V4 V5 V6");
    for s in &songs {
        println!("{} — {} — {} parts, order {:?}", s.title, s.author, s.parts.len(), s.order);
    }
}

#[test]
fn openlp_service_file_roundtrip() {
    test_home();
    let Some(path) = openlp("service/test.osz") else { return };
    let service = formats::import_osz(&path).unwrap();
    assert_eq!(service.items.len(), 3);
    let ItemKind::Song(song) = &service.items[0].kind else { panic!("first item should be a song") };
    assert_eq!(song.title, "A Safe Stronghold Our God is Still");
    assert_eq!(song.author, "Martin Luther");
    assert_eq!(song.parts.len(), 4);
    assert!(matches!(service.items[2].kind, ItemKind::Bible(_)));

    // export again and read our own export back
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/export.osz");
    let skipped = formats::export_osz(&out, &service).unwrap();
    assert!(skipped.is_empty());
    let again = formats::import_osz(&out).unwrap();
    assert_eq!(again.items.len(), 3);
    let ItemKind::Song(s2) = &again.items[0].kind else { panic!() };
    assert_eq!(s2.parts, song.parts);
    let _ = std::fs::remove_file(out);
}

#[test]
fn own_service_format_roundtrip_with_media() {
    test_home();
    let png = {
        let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    };
    let media = crate::storage::store_media_bytes(&png, "png").unwrap();
    let design = formats::full_screen_image("img", media.clone(), &png);
    assert_eq!(design.doc.objects[0].h, CANVAS_H);
    let mut song = Song::new();
    song.title = "Píseň".into();
    song.parts.push(SongPart { tag: "C".into(), number: 0, text: "Refrén".into(), translations: Vec::new() });
    let service =
        Service { items: vec![ServiceItem::new(ItemKind::Design(design)), ServiceItem::new(ItemKind::Song(song))], ..Default::default() };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/service.ohsvc");
    formats::save_service(&path, &service).unwrap();
    // remove the media from the store; loading must bring it back
    std::fs::remove_file(crate::storage::media_path(&media)).unwrap();
    let loaded = formats::load_service(&path).unwrap();
    assert_eq!(loaded, service);
    assert!(crate::storage::media_path(&media).exists());
    let _ = std::fs::remove_file(path);
}

#[test]
fn safe_saving_never_loses_files() {
    test_home();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/save");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.txt");
    std::fs::write(&f, "old").unwrap();
    assert_eq!(crate::storage::unique_path(&f), dir.join("a (2).txt"));
    crate::storage::write_atomic(&f, b"new", true).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "new");
    let backups: Vec<_> = std::fs::read_dir(crate::storage::paths().backups())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with("-a.txt"))
        .collect();
    assert!(!backups.is_empty());
    assert_eq!(std::fs::read_to_string(backups[0].path()).unwrap(), "old");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn translations_cover_every_key() {
    let en = crate::i18n::BUILTIN_EN;
    let cs = crate::i18n::BUILTIN_CS;
    let keys = |s: &str| -> std::collections::BTreeSet<String> {
        s.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter_map(|l| l.split_once('='))
            .map(|(k, _)| k.trim().to_string())
            .collect()
    };
    let (ek, ck) = (keys(en), keys(cs));
    let missing_cs: Vec<_> = ek.difference(&ck).collect();
    let missing_en: Vec<_> = ck.difference(&ek).collect();
    assert!(missing_cs.is_empty(), "missing in cs.lang: {missing_cs:?}");
    assert!(missing_en.is_empty(), "missing in en.lang: {missing_en:?}");
    // every key used in the code must exist
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut used = std::collections::BTreeSet::new();
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            for pat in ["t(\"", "tf(\""] {
                for (i, _) in text.match_indices(pat) {
                    // only the functions t / tf themselves, not e.g. `left("`
                    if i > 0 && text[..i].chars().last().map(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':').unwrap_or(false) {
                        continue;
                    }
                    let rest = &text[i + pat.len()..];
                    if let Some(end) = rest.find('"') {
                        used.insert(rest[..end].to_string());
                    }
                }
            }
        }
    }
    for a in crate::shortcuts::Action::ALL {
        used.insert(a.label_key());
    }
    for m in crate::settings::SlideMark::defaults() {
        used.insert(format!("mark.{}", m.code));
    }
    let missing: Vec<_> = used.iter().filter(|k| !ek.contains(*k)).collect();
    assert!(missing.is_empty(), "keys used in code but missing in en.lang: {missing:?}");
}

// ---------------------------------------------------------------------------
// Headless UI: run real frames of the whole app and press keys.

fn key(k: eframe::egui::Key, modifiers: eframe::egui::Modifiers) -> Vec<eframe::egui::Event> {
    vec![
        eframe::egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers },
        eframe::egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers },
    ]
}

struct Harness {
    ctx: eframe::egui::Context,
    app: crate::app::App,
    /// Every text drawn in the last frame.
    texts: Vec<String>,
    /// Every shape drawn in the last frame (nested lists flattened).
    shapes: Vec<eframe::egui::Shape>,
    /// Texts put on the clipboard in the last frame.
    copied: Vec<String>,
    // UI tests change the global language, so they run one at a time
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Harness {
    fn new() -> Self {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        test_home();
        let ctx = eframe::egui::Context::default();
        let settings = crate::settings::Settings { network_enabled: false, language: "en".into(), ..Default::default() };
        crate::i18n::set_language("en");
        let app = crate::app::App::with_settings(&ctx, settings);
        let mut h = Self { ctx, app, texts: vec![], shapes: vec![], copied: vec![], _lock: lock };
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<eframe::egui::Event>) {
        self.frame_with(eframe::egui::RawInput { events, ..Default::default() });
    }

    fn frame_with(&mut self, mut input: eframe::egui::RawInput) {
        input.screen_rect.get_or_insert(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(1400.0, 900.0)));
        input.viewports.entry(eframe::egui::ViewportId::ROOT).or_default().focused = Some(true);
        input.focused = true;
        let app = &mut self.app;
        // as eframe does before every frame
        eframe::App::raw_input_hook(app, &self.ctx, &mut input);
        let mut out = self.ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        self.texts.clear();
        fn collect(shape: &eframe::egui::Shape, out: &mut Vec<String>) {
            match shape {
                eframe::egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                eframe::egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        for s in &out.shapes {
            collect(&s.shape, &mut self.texts);
        }
        fn flat(shape: &eframe::egui::Shape, out: &mut Vec<eframe::egui::Shape>) {
            match shape {
                eframe::egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
                s => out.push(s.clone()),
            }
        }
        self.shapes.clear();
        for s in &out.shapes {
            flat(&s.shape, &mut self.shapes);
        }
        self.copied = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                eframe::egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
    }

    /// Where text `text` was drawn in the last frame, below the top bar and left of `x`.
    fn text_rect_left_of(&self, text: &str, x: f32) -> Option<eframe::egui::Rect> {
        self.text_shapes()
            .into_iter()
            .map(|t| (t.galley.text(), t.visual_bounding_rect()))
            .find(|(t, r)| *t == text && r.right() < x && r.top() > 40.0)
            .map(|(_, r)| r)
    }

    /// Where text `text` was drawn in the last frame (the first one).
    fn text_rect(&self, text: &str) -> Option<eframe::egui::Rect> {
        self.text_shapes().into_iter().find(|t| t.galley.text() == text).map(|t| t.visual_bounding_rect())
    }

    fn text_shapes(&self) -> Vec<&eframe::egui::epaint::TextShape> {
        self.shapes
            .iter()
            .filter_map(|s| match s {
                eframe::egui::Shape::Text(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    /// The pictures (textured meshes, not text) drawn in the last frame.
    fn pictures(&self) -> Vec<eframe::egui::Rect> {
        self.shapes
            .iter()
            .filter_map(|s| match s {
                eframe::egui::Shape::Mesh(m) if m.texture_id != eframe::egui::TextureId::default() => Some(m.calc_bounds()),
                // egui's Image: a rectangle filled with the texture
                eframe::egui::Shape::Rect(r)
                    if r.brush.as_ref().is_some_and(|b| b.fill_texture_id != eframe::egui::TextureId::default()) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    }

    fn press(&mut self, k: eframe::egui::Key) {
        self.frame(key(k, eframe::egui::Modifiers::NONE));
    }
}

fn sample_song() -> Song {
    let mut s = Song::new();
    s.title = "Test song".into();
    s.parts = vec![
        SongPart { tag: "V".into(), number: 1, text: "verse one".into(), translations: Vec::new() },
        SongPart { tag: "C".into(), number: 0, text: "chorus".into(), translations: Vec::new() },
        SongPart { tag: "V".into(), number: 2, text: "verse two\n---\nverse two b".into(), translations: Vec::new() },
        SongPart { tag: "B".into(), number: 0, text: "bridge".into(), translations: Vec::new() },
    ];
    s.order = "V1 C V2 C B C".into();
    s
}

#[test]
fn ui_presenting_with_keyboard() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "Announcements".into(), text: "one\n---\ntwo".into() }));
    h.app.tab = Tab::Service;
    h.frame(vec![]);

    // Down selects the first slide and (live mode) shows it
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    assert_eq!(h.app.sel_slide, 0);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(0), 0)));
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 1); // C
    // V1 C V2a V2b C B C -> slide 2 is verse two (first page)
    h.press(Key::Num2);
    assert_eq!(h.app.sel_slide, 2);
    // slides: V1 C V2a V2b C B C — B jumps to the bridge, C to the first chorus (plan 0.3.2:
    // a name sung several times is reached at its first time only)
    h.press(Key::B);
    assert_eq!(h.app.sel_slide, 5);
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1);
    h.press(Key::C); // stays on the first chorus
    assert_eq!(h.app.sel_slide, 1);
    // End (the last cell: B, plan round 7), then Down stays in the song (↓ moves between its
    // cells only); Ctrl+Down moves on to the next item
    h.press(Key::End);
    assert_eq!(h.app.sel_slide, 5);
    h.press(Key::ArrowDown);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 5), "↓ never leaves a song");
    h.frame(key(Key::ArrowDown, Modifiers::COMMAND));
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(1)), 0));
    // blank screen toggles
    h.press(Key::Period);
    assert!(h.app.blank);
    h.press(Key::Period);
    assert!(!h.app.blank);
    // live mode off: navigation only previews
    h.press(Key::L);
    assert!(!h.app.settings.live_follows_selection);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 1);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 0)));
    h.press(Key::Enter);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 1)));
    // Ctrl+Up goes to the previous item
    h.frame(key(Key::ArrowUp, Modifiers::COMMAND));
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    // tab switching shortcuts; every tab renders
    for (k, tab) in [
        (Key::Num2, Tab::Songs),
        // 0.3.0: the tabs are Service, Songs, Bible, Slide designer, Settings
        (Key::Num3, Tab::Bible),
        (Key::Num4, Tab::Designer),
        (Key::Num5, Tab::Settings),
        (Key::Num1, Tab::Service),
    ] {
        h.frame(key(k, Modifiers::COMMAND));
        assert_eq!(h.app.tab, tab);
        h.frame(vec![]);
    }
    // output window (embedded when there is no native backend)
    h.press(Key::F5);
    assert!(h.app.output_open);
    h.frame(vec![]);
}

#[test]
fn ui_editors() {
    use crate::app::Tab;
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    // song editor with a song loaded
    h.app.songs.song = sample_song();
    h.app.tab = Tab::Songs;
    h.frame(vec![]);
    h.frame(vec![]);
    // designer: add objects, select all, duplicate, delete, undo
    h.app.tab = Tab::Designer;
    h.frame(vec![]);
    let doc = &mut h.app.designer.design.doc;
    doc.objects.push(CanvasObject {
        id: make_id(),
        x: 10.0,
        y: 10.0,
        w: 100.0,
        h: 50.0,
        kind: ObjectKind::Rect { fill: Rgba::RED, stroke: Rgba::BLACK, stroke_width: 2.0, corner_radius: 4.0 },
    });
    doc.objects.push(CanvasObject {
        id: make_id(),
        x: 100.0,
        y: 100.0,
        w: 400.0,
        h: 100.0,
        kind: ObjectKind::Text {
            text: "Ahoj světe".into(),
            font_size: 50.0,
            color: Rgba::BLACK,
            align: HAlign::Center,
            font: FontStyle::Proportional,
        },
    });
    h.frame(vec![]);
    h.frame(key(Key::A, Modifiers::COMMAND));
    assert_eq!(h.app.designer.selected.len(), 2);
    h.frame(key(Key::D, Modifiers::COMMAND));
    assert_eq!(h.app.designer.design.doc.objects.len(), 4);
    h.press(Key::Delete);
    assert_eq!(h.app.designer.design.doc.objects.len(), 2);
    h.frame(vec![]);
    h.frame(key(Key::Z, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.app.designer.design.doc.objects.len(), 4, "undo restores the deleted copies");
    assert!(h.app.designer.dirty);
    // single selection shows the property panel
    h.app.designer.selected = vec![1];
    h.frame(vec![]);
}

#[test]
fn ui_bible_search_and_quick_live() {
    use crate::app::{ItemRef, Tab};
    let Some(path) = openlp("bibles/osis-kjv.xml") else { return };
    let mut h = Harness::new();
    h.app.bible.current = Some(bible::import_file(&path).unwrap());
    h.app.tab = Tab::Bible;
    h.app.bible.query = "Gen 1:1-3".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 3);
    h.frame(vec![]);
    let p = h.app.bible_selected_passage().unwrap();
    assert_eq!(p.reference, "Genesis 1:1-3");
    // pin + history
    h.app.pin_current_passage();
    assert!(h.app.bible.bookmarks.is_pinned("Genesis 1:1-3", &h.app.bible.current.as_ref().unwrap().meta.id));
    assert_eq!(h.app.bible.bookmarks.history[0].reference, "Genesis 1:1-3");
    // text search
    h.app.bible.query = "light day".into();
    h.app.run_bible_search();
    assert!(!h.app.bible.results.is_empty());
    h.frame(vec![]);
    // quick live through the service tab
    h.app.bible.query = "Gen 1:1-2".into();
    h.app.run_bible_search();
    h.app.quick = Some(ServiceItem::new(ItemKind::Bible(h.app.bible_selected_passage().unwrap())));
    h.app.select(ItemRef::Quick, 0);
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    h.press(eframe::egui::Key::ArrowDown);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Quick), 1));
    let Scene::Text(t) = &h.app.live else { panic!("bible slide should be a text scene") };
    assert!(t.footer.starts_with("Genesis 1:2"), "{}", t.footer);
}

#[test]
fn ui_czech_and_shortcut_capture() {
    use crate::app::Tab;
    use eframe::egui::Key;
    let mut h = Harness::new();
    crate::i18n::set_language("cs");
    assert_eq!(crate::i18n::t("mark.C"), "Refrén");
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    // rebind "blank" to B... capture mode adds the key
    h.app.capture = Some(crate::app::settings_tab_capture(crate::shortcuts::Action::Blank));
    h.press(Key::W);
    assert!(h.app.settings.shortcuts.bindings(crate::shortcuts::Action::Blank).contains(&crate::shortcuts::KeyBinding::plain(Key::W)));
    assert!(h.app.capture.is_none());
    crate::i18n::set_language("en");
}

#[test]
fn network_output_receives_scenes_and_images() {
    test_home();
    use crate::net::{ClientEvent, Server, run_client};
    use std::time::Duration;
    // a free port
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let server = Server::start(port);
    assert!(server.error.is_none(), "{:?}", server.error);
    let rx = run_client(Some(format!("127.0.0.1:{port}")), "test-canvas".into(), eframe::egui::Context::default());
    let wait = |pred: &dyn Fn(&ClientEvent) -> bool| -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200))
                && pred(&ev)
            {
                return true;
            }
        }
        false
    };
    assert!(wait(&|e| matches!(e, ClientEvent::Connected(_))));
    // the current scene (blank) arrives on connect
    assert!(wait(&|e| matches!(e, ClientEvent::Scene(Scene::Blank))));
    std::thread::sleep(Duration::from_millis(200));
    let clients = server.clients();
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].display_name, "test-canvas");

    // a design with an image: the image is sent first, then the scene
    let png = {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    };
    let media = crate::storage::store_media_bytes(&png, "png").unwrap();
    let design = formats::full_screen_image("x", media.clone(), &png);
    server.broadcast(&Scene::Canvas(design.doc.clone()));
    let m = media.clone();
    assert!(wait(&move |e| matches!(e, ClientEvent::Asset(n) if *n == m)));
    assert_eq!(std::fs::read(crate::storage::paths().client_media().join(&media)).unwrap(), png);
    assert!(wait(&|e| matches!(e, ClientEvent::Scene(Scene::Canvas(_)))));

    // alerts: start and stop
    let alert = Alert { text: "Car 1AB 2345".into(), style: AlertStyle::default(), duration: 20.0 };
    server.alert(Some(&alert));
    assert!(wait(&|e| matches!(e, ClientEvent::Alert(Some(a)) if a.text == "Car 1AB 2345")));
    // a client connecting while it runs gets the rest of it
    let rx2 = run_client(Some(format!("127.0.0.1:{port}")), "late".into(), eframe::egui::Context::default());
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut late = None;
    while late.is_none() && std::time::Instant::now() < deadline {
        if let Ok(ClientEvent::Alert(a)) = rx2.recv_timeout(Duration::from_millis(200)) {
            late = a;
        }
    }
    let late = late.expect("the late client gets the running alert");
    assert!(late.duration > 15.0 && late.duration <= 20.0, "{}", late.duration);
    server.alert(None);
    assert!(wait(&|e| matches!(e, ClientEvent::Alert(None))));
}

#[test]
fn network_discovery_answers_broadcast() {
    use std::net::UdpSocket;
    let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let _server = crate::net::Server::start(port);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    sock.send_to(b"OH_PRESENTER_DISCOVER", ("127.0.0.1", port)).unwrap();
    let mut buf = [0u8; 64];
    let (n, _) = sock.recv_from(&mut buf).unwrap();
    assert_eq!(String::from_utf8_lossy(&buf[..n]), format!("OH_PRESENTER_SERVER {port}"));
}

/// No raw translation key (like `tab.songs`) may ever reach the screen, in any
/// language, on any tab or dialog — and switching the language must switch
/// the texts right away.
#[test]
fn ui_shows_no_translation_keys() {
    use crate::app::{Dialog, Tab};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    let looks_like_key = |s: &str| {
        let s = s.trim().trim_end_matches(" •");
        s.contains('.')
            && !s.contains(' ')
            && s.split('.').all(|p| {
                !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c.is_ascii_uppercase())
            })
            && s.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false)
    };
    let mut seen = std::collections::HashMap::new();
    // the clock section with its preview and the output window drawing the clock
    h.app.settings.clock = ClockStyle { show: true, plain: true, ..Default::default() };
    for lang in ["en", "cs"] {
        crate::i18n::set_language(lang);
        let mut all = Vec::new();
        for tab in [Tab::Service, Tab::Songs, Tab::Designer, Tab::Bible, Tab::Settings] {
            h.app.tab = tab;
            h.frame(vec![]);
            h.frame(vec![]);
            all.extend(h.texts.clone());
        }
        for d in [
            Dialog::UnsavedOnQuit,
            Dialog::ConfirmQuit,
            Dialog::ChangedOnDisk { path: "x.ohsvc".into() },
            Dialog::FileExists { path: "x.ohsvc".into(), kind: crate::app::WriteKind::Service },
            Dialog::LeaveOutput(crate::app::OutputChange::Windowed),
            Dialog::LeaveOutput(crate::app::OutputChange::Close),
        ] {
            h.app.dialog = Some(d);
            h.frame(vec![]);
            h.frame(vec![]);
            all.extend(h.texts.clone());
        }
        h.app.dialog = None;
        let keys: Vec<_> = all.iter().filter(|s| looks_like_key(s)).collect();
        assert!(keys.is_empty(), "{lang}: untranslated keys on screen: {keys:?}");
        assert!(all.iter().any(|s| s.contains(&crate::i18n::t("tab.songs"))), "{lang}: tab label missing: {all:?}");
        seen.insert(lang, all);
    }
    assert!(seen["cs"].iter().any(|s| s.contains("Písně")));
    assert!(!seen["en"].iter().any(|s| s.contains("Písně")));
    crate::i18n::set_language("en");
}

/// A system file dialog must not block the UI: frames keep running while it
/// is open, keys are ignored meanwhile, and the answer finishes the job.
#[test]
fn ui_file_dialog_does_not_block() {
    use crate::app::files::{Pending, Purpose};
    use eframe::egui::Key;
    let mut h = Harness::new();
    // the song this test imports, left in the test library by an earlier run
    let old: Vec<String> = h.app.lib.songs.iter().filter(|s| s.title == "Song from the dialog").map(|s| s.id.clone()).collect();
    for id in old {
        h.app.lib.delete_song(&id).unwrap();
    }
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = crate::app::Tab::Service;
    h.frame(vec![]);

    // still open: the UI runs, shows the waiting note and ignores presenting keys
    let (pending, tx) = Pending::answered(Purpose::ImportSongs, None);
    h.app.file_dialog = Some(pending);
    let before = h.app.sel_slide;
    for _ in 0..3 {
        h.press(Key::ArrowDown);
    }
    assert!(h.app.file_dialog.is_some());
    assert_eq!(h.app.sel_slide, before);
    assert!(h.texts.iter().any(|s| s == &crate::i18n::t("file.dialog_open")), "{:?}", h.texts);

    // the user picks a song file: it gets imported
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/dialog");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("dialog-song.cho");
    std::fs::write(&file, "{title: Song from the dialog}\n{start_of_verse}\nline one\n{end_of_verse}\n").unwrap();
    tx.send(vec![file]).unwrap();
    // first the status of what is done with the file is shown (not "a file dialog is open")
    let before = h.app.sel_slide;
    h.press(Key::ArrowDown);
    assert!(h.app.file_dialog.is_none());
    assert_eq!(h.app.sel_slide, before, "keys wait for the file too");
    let status = crate::i18n::tf("file.busy_import", &[("file", "dialog-song.cho")]);
    assert!(h.texts.iter().any(|s| s == &status), "{status}: {:?}", h.texts);
    assert!(!h.texts.iter().any(|s| s == &crate::i18n::t("file.dialog_open")), "{:?}", h.texts);
    assert!(!h.app.lib.songs.iter().any(|s| s.title == "Song from the dialog"), "not imported yet");
    // then the work is done and the status is gone
    h.frame(vec![]);
    assert!(h.app.lib.songs.iter().any(|s| s.title == "Song from the dialog"));
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|s| s == &status), "{:?}", h.texts);

    // cancelling does nothing; keys work again
    let (pending, _tx) = Pending::answered(Purpose::OpenService, Some(vec![]));
    h.app.file_dialog = Some(pending);
    h.frame(vec![]);
    assert!(h.app.file_dialog.is_none());
    assert!(h.app.dialog.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn missing_translation_is_readable() {
    assert_eq!(crate::i18n::t("tab.no_such_key"), "No such key");
}

/// A key as a Czech keyboard reports it: the digit row types `+ ě š č ř ž ý á í é`,
/// so the `1` key arrives as logical `+` with the physical key `1`.
fn czech_key(logical: eframe::egui::Key, physical: eframe::egui::Key, modifiers: eframe::egui::Modifiers) -> Vec<eframe::egui::Event> {
    [true, false]
        .into_iter()
        .map(|pressed| eframe::egui::Event::Key { key: logical, physical_key: Some(physical), pressed, repeat: false, modifiers })
        .collect()
}

#[test]
fn ui_czech_keyboard_digits_and_zoom() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = Tab::Songs;
    h.frame(vec![]);
    // Ctrl + the "1" key (logical "+") switches to the service tab and does not zoom
    h.frame(czech_key(Key::Plus, Key::Num1, Modifiers::COMMAND));
    assert_eq!(h.app.tab, Tab::Service);
    h.frame(vec![]);
    assert_eq!(h.ctx.zoom_factor(), 1.0);
    // the "2" key types "ě": egui already falls back to the digit
    h.frame(czech_key(Key::Num2, Key::Num2, Modifiers::COMMAND));
    assert_eq!(h.app.tab, Tab::Songs);
    h.frame(czech_key(Key::Plus, Key::Num1, Modifiers::COMMAND));
    // plain "1" (logical "+") jumps to verse 1
    h.app.select(ItemRef::Service(0), 3);
    h.frame(czech_key(Key::Plus, Key::Num1, Modifiers::NONE));
    assert_eq!(h.app.sel_slide, 0);

    // a real Ctrl+Plus (numpad, or "+" on an English keyboard) still zooms,
    // and the status bar shows the zoom in percent
    assert!(!h.texts.iter().any(|t| t.contains('%')), "{:?}", h.texts);
    h.frame(czech_key(Key::Plus, Key::Plus, Modifiers::COMMAND));
    h.frame(vec![]);
    assert!((h.ctx.zoom_factor() - 1.1).abs() < 0.001);
    assert!(h.texts.iter().any(|t| t.contains("110 %")), "{:?}", h.texts);
    h.frame(key(Key::Minus, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.ctx.zoom_factor(), 1.0);
    assert!(!h.texts.iter().any(|t| t.contains(" %")), "{:?}", h.texts);
}

#[test]
fn ui_quit_always_asks() {
    use crate::app::Dialog;
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    // nothing unsaved: Ctrl+Q still asks
    h.frame(key(Key::Q, Modifiers::COMMAND));
    assert!(matches!(h.app.dialog, Some(Dialog::ConfirmQuit)), "{:?}", h.app.dialog);
    assert!(!h.app.quit_confirmed);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("dialog.confirm_quit")), "{:?}", h.texts);
    // Esc = Cancel: the dialog closes, the program stays
    h.press(Key::Escape);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none(), "{:?}", h.app.dialog);
    assert!(!h.app.quit_confirmed);

    // closing the window asks too, and Esc cancels that as well
    let mut close = eframe::egui::RawInput::default();
    close.viewports.entry(eframe::egui::ViewportId::ROOT).or_default().events.push(eframe::egui::ViewportEvent::Close);
    h.frame_with(close);
    assert!(matches!(h.app.dialog, Some(Dialog::ConfirmQuit)));
    h.press(Key::Escape);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert!(!h.app.quit_confirmed);

    // unsaved work: the "unsaved changes" question instead; Esc keeps everything
    h.app.service_dirty = true;
    h.frame(key(Key::Q, Modifiers::COMMAND));
    assert!(matches!(h.app.dialog, Some(Dialog::UnsavedOnQuit)));
    assert!(!h.app.quit_confirmed);
    h.frame(vec![]);
    h.press(Key::Escape);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert!(!h.app.quit_confirmed);
    assert!(h.app.service_dirty, "nothing was saved or discarded");
    // "Quit without saving" quits
    h.app.dialog = None;
    h.app.run(crate::app::Then::Quit);
    assert!(h.app.quit_confirmed);
}

#[test]
fn ui_service_list_and_about() {
    use crate::app::{ItemRef, Tab};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "Announcements".into(), text: "one".into() }));
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(1), 0);
    h.frame(vec![]);
    h.frame(vec![]);
    // items are listed (with their slide previews), the separate preview is gone
    assert!(h.texts.iter().any(|t| t.contains("Test song")), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("Announcements")));
    assert!(h.texts.iter().any(|t| t == "verse one"), "the song's thumbnail shows its first slide: {:?}", h.texts);
    assert!(!h.texts.iter().any(|t| t == "Preview"));
    // Settings → About
    // (at the bottom of the page: use a tall window so it is not scrolled away)
    h.app.tab = Tab::Settings;
    let tall = || eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(1400.0, 5000.0))),
        ..Default::default()
    };
    h.frame_with(tall());
    h.frame_with(tall());
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("settings.about")), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains(env!("CARGO_PKG_VERSION"))));
}

#[test]
fn song_columns_slides_and_openlyrics() {
    test_home();
    let mut song = sample_song();
    song.add_column("English".into(), "Čeština".into());
    song.parts[0].column_text_mut(1).push_str("verse one EN\n---\npage two EN");
    *song.parts[1].column_text_mut(1) = "chorus EN".into();
    assert_eq!(song.column_count(), 2);
    // V1 has one Czech page and two English pages: two slides, the second with an empty main text
    let pages = song.parts[0].column_pages(&song.shown_columns());
    assert_eq!(pages, vec![vec!["verse one".to_string(), "verse one EN".into()], vec![String::new(), "page two EN".into()]]);
    // hiding a column shows only the other one
    song.columns[0].show = false;
    assert_eq!(song.parts[1].column_pages(&song.shown_columns()), vec![vec!["chorus EN".to_string()]]);
    song.columns[0].show = true;
    assert!(song.text_matches("chorus en"));

    // OpenLyrics keeps the columns as <verse lang="...">
    let xml = formats::song_to_openlyrics(&song);
    assert!(xml.contains("lang=\"English\""), "{xml}");
    let back = formats::song_from_openlyrics(&xml).unwrap();
    assert_eq!(back.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Čeština", "English"]);
    assert_eq!(back.parts[0].column_text(1), "verse one EN\n---\npage two EN");
    assert_eq!(back.parts[1].column_text(1), "chorus EN");
    assert_eq!(back.parts[0].text, song.parts[0].text);

    // removing the main column makes the translation the main text
    let mut s = back.clone();
    s.remove_column(0);
    assert!(s.columns.is_empty());
    assert_eq!(s.parts[1].text, "chorus EN");

    // older songs without columns still load
    let old: Song = serde_json::from_str(r#"{"id":"x","title":"T","parts":[{"tag":"V","number":1,"text":"a"}]}"#).unwrap();
    assert_eq!(old.column_count(), 1);
    assert_eq!(old.shown_columns(), vec![0]);
}

/// A new empty folder for one test run, removed when dropped. It is outside the project
/// (which may be on a shared or network drive) and unique per process, so files left by
/// another run — possibly of another user — never get in the way.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("oh-presenter-rs-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn legacy_files_are_found_and_imported() {
    test_home();
    let old = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oh-presenter");
    if !old.join("test_old_oh_presenter.ohdata").exists() {
        return;
    }
    let songs = formats::import_ohdata(&old.join("test_old_oh_presenter.ohdata")).unwrap();
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].title, "song");
    assert_eq!(songs[0].parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["song1", "song2"]);
    for f in ["test_old_canvas.ohcanvas", "test_old_canvas2.ohcanvas"] {
        let d = formats::import_design_file(&old.join(f)).unwrap();
        assert!(!d.doc.objects.is_empty(), "{f}");
    }

    // the scan finds them (and skips hidden / node_modules folders)
    let scratch = Scratch::new("legacy-scan");
    let dir = scratch.0.clone();
    std::fs::create_dir_all(dir.join("Documents/songs")).unwrap();
    std::fs::create_dir_all(dir.join("node_modules")).unwrap();
    std::fs::create_dir_all(dir.join(".hidden")).unwrap();
    std::fs::write(dir.join("Documents/songs/a.ohdata"), std::fs::read(old.join("test_old_oh_presenter.ohdata")).unwrap()).unwrap();
    std::fs::write(dir.join("b.ohcanvas"), std::fs::read(old.join("test_old_canvas.ohcanvas")).unwrap()).unwrap();
    std::fs::write(dir.join("node_modules/c.ohdata"), "[]").unwrap();
    std::fs::write(dir.join(".hidden/d.ohdata"), "[]").unwrap();
    std::fs::write(dir.join("e.txt"), "").unwrap();
    let scan = formats::scan_legacy(&dir, 7, 10_000);
    let mut names: Vec<String> = scan.files.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_string()).collect();
    names.sort();
    assert_eq!(names, ["a.ohdata", "b.ohcanvas"]);
    assert!(scan.old_app_dir.is_none());
}

#[test]
fn ui_song_columns_and_legacy_import() {
    use crate::app::Tab;
    let mut h = Harness::new();
    // a song with two columns renders the editor and its slides
    let mut song = sample_song();
    song.add_column("English".into(), "Čeština".into());
    *song.parts[0].column_text_mut(1) = "verse one EN".into();
    h.app.songs.song = song.clone();
    h.app.tab = Tab::Songs;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Columns"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("verse one EN")));
    let slides = h.app.item_slides(&ServiceItem::new(ItemKind::Song(song.clone())));
    let Scene::Text(first) = &slides[0].scene else { panic!() };
    assert_eq!((first.text.as_str(), first.extra.clone()), ("verse one", vec!["verse one EN".to_string()]));
    h.app.songs.song.column_layout = ColumnLayout::Stacked;
    h.frame(vec![]);

    // old files: the offer shows a dialog listing them
    let old = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oh-presenter");
    if !old.join("test_old_canvas.ohcanvas").exists() {
        return;
    }
    let scratch = Scratch::new("legacy-import");
    let dir = scratch.0.clone();
    // an .ohpres the way the old app writes it: a plain tar with slides.json and the images
    let canvas: serde_json::Value = serde_json::from_slice(&std::fs::read(old.join("test_old_canvas.ohcanvas")).unwrap()).unwrap();
    let mut canvas_with_image = canvas.clone();
    canvas_with_image["objects"].as_array_mut().unwrap().push(serde_json::json!({
        "type": "image", "left": 10, "top": 10, "width": 100, "height": 50, "scaleX": 2, "scaleY": 2, "src": "presentation://img1"
    }));
    let datasets: serde_json::Value = serde_json::from_slice(&std::fs::read(old.join("test_old_oh_presenter.ohdata")).unwrap()).unwrap();
    let slides = serde_json::json!([
        {"id": "a", "name": "Uvítání", "type": "canvas", "jsonCanvasData": canvas_with_image, "data": null},
        {"id": "b", "name": "Lyrics slide", "type": "lyrics", "jsonCanvasData": null, "data": datasets},
    ]);
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    {
        let mut tar = tar::Builder::new(std::fs::File::create(dir.join("sunday.ohpres")).unwrap());
        for (name, bytes) in [("slides.json", serde_json::to_vec(&slides).unwrap()), ("img1", png)] {
            let mut head = tar::Header::new_gnu();
            head.set_size(bytes.len() as u64);
            head.set_mode(0o644);
            head.set_cksum();
            tar.append_data(&mut head, name, bytes.as_slice()).unwrap();
        }
        tar.finish().unwrap();
    }
    std::fs::write(dir.join("songs.ohdata"), std::fs::read(old.join("test_old_oh_presenter.ohdata")).unwrap()).unwrap();
    std::fs::write(dir.join("title.ohcanvas"), std::fs::read(old.join("test_old_canvas2.ohcanvas")).unwrap()).unwrap();

    let scan = formats::scan_legacy(&dir, 3, 1000);
    assert_eq!(scan.files.len(), 3);
    h.app.offer_legacy(scan, false);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(crate::app::Dialog::LegacyImport)));
    assert!(h.texts.iter().any(|t| t == "Import from the old oh! Presenter"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("Import selected (3)")));

    let files = h.app.legacy.as_ref().unwrap().scan.files.clone();
    clean_legacy_imports(&mut h.app);
    h.app.dialog = None;
    h.app.legacy = None;
    let (songs0, designs0) = (h.app.lib.songs.len(), h.app.lib.designs.len());
    h.app.import_legacy_files(files.clone());
    // songs from the .ohdata (the same sets are in the .ohpres, so they count once) and 2 designs
    assert_eq!(h.app.lib.songs.len(), songs0 + 2, "{:?}", h.app.dialog);
    assert_eq!(h.app.lib.designs.len(), designs0 + 2);
    let svc_path = dir.join("sunday.ohsvc");
    assert!(svc_path.exists(), "the presentation is converted to a service next to it");
    let svc = formats::load_service(&svc_path).unwrap();
    assert_eq!(svc.items.len(), 3);
    let ItemKind::Design(d) = &svc.items[0].kind else { panic!() };
    assert!(d.doc.objects.iter().any(|o| matches!(o.kind, ObjectKind::Image { .. })), "the image came along");
    // importing again adds nothing and does not overwrite the converted service
    h.app.import_legacy_files(files);
    assert_eq!(h.app.lib.songs.len(), songs0 + 2);
    assert_eq!(h.app.lib.designs.len(), designs0 + 2);
    assert!(dir.join("sunday (2).ohsvc").exists(), "a second conversion gets a new name");
    clean_legacy_imports(&mut h.app);
}

/// Removes what the legacy import test put into the shared test library.
fn clean_legacy_imports(app: &mut crate::app::App) {
    for s in app.lib.songs.clone().iter().filter(|s| s.title == "song" || s.title == "bible") {
        app.lib.delete_song(&s.id).unwrap();
    }
    for d in app.lib.designs.clone().iter().filter(|d| d.name == "Uvítání" || d.name == "title") {
        app.lib.delete_design(&d.id).unwrap();
    }
}

/// A small bible with verses in the given language, saved into the test library.
fn test_bible(name: &str, verses: &[&str]) -> crate::bible::Bible {
    use crate::bible::*;
    let chapter = |n: u32| Chapter {
        number: n,
        verses: verses.iter().enumerate().map(|(i, t)| Verse { number: i as u32 + 1, text: t.to_string() }).collect(),
    };
    let b = Bible::new(
        new_meta(name, name, ""),
        vec![
            Book { number: 1, name: String::new(), abbrev: String::new(), chapters: vec![chapter(1), chapter(2)] },
            Book { number: 59, name: String::new(), abbrev: String::new(), chapters: vec![chapter(1)] },
        ],
    );
    b.save().unwrap();
    b
}

#[test]
fn ui_bible_word_search_index_per_language() {
    use crate::app::{Dialog, Tab};
    use crate::bible::SearchIndex;
    let mut h = Harness::new();
    // bibles left over from an earlier failed run
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Test CS" || b.name == "Test EN") {
        crate::bible::Bible::delete(&b.id);
    }
    let cs = test_bible(
        "Test CS",
        &[
            "Na počátku stvořil Bůh nebe a zemi.",
            "Země pak byla nesličná a pustá, a tma byla nad propastí, a Duch Boží vznášel se nad vodami.",
            "I řekl Bůh: Buď světlo! I bylo světlo. Jak je to dobré.",
        ],
    );
    let en = test_bible(
        "Test EN",
        &[
            "In the beginning God created the heaven and the earth.",
            "And the earth was without form, and void; and darkness was upon the face of the deep.",
            "And God said, Let there be light: and there was light.",
        ],
    );
    assert_eq!((cs.meta.language.as_str(), en.meta.language.as_str()), ("cs", "en"));
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(cs.clone());
    h.app.tab = Tab::Bible;
    h.frame(vec![]);
    let wait_for_index = |h: &mut Harness| {
        for _ in 0..500 {
            h.frame(vec![]);
            if h.app.bible.indexing.is_none() {
                return;
            }
        }
        panic!("indexing did not finish");
    };

    // a reference works without any index
    h.app.bible.query = "Gn 1,2".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 1);
    assert!(h.app.dialog.is_none());

    // the first word search asks for the language, suggesting the bible's own
    h.app.bible.query = "světlo".into();
    h.app.run_bible_search();
    assert!(matches!(&h.app.dialog, Some(Dialog::BibleIndexLanguage(l)) if l == "cs"));
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Word search in bibles"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("Čeština — ")), "{:?}", h.texts);
    // choosing Czech (what the "Create index" button does)
    h.app.dialog = None;
    h.app.settings.bible_index_languages.push("cs".into());
    h.app.build_missing_indexes(true);
    wait_for_index(&mut h);
    assert!(SearchIndex::exists(&cs.meta.id));
    assert!(!SearchIndex::exists(&en.meta.id), "only the chosen language gets an index");
    // "světlo" is in verse 3 of each of the three chapters
    assert_eq!(h.app.bible.results.len(), 3, "{}", h.app.bible.info);

    // "jak" is a word here, not James / Jakub chapter 1; opening the book is offered
    h.app.bible.query = "Jak".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 3);
    assert_eq!(h.app.bible.book_hint, Some(1));
    // several words in any order, without diacritics and with punctuation
    h.app.bible.query = "buh, SVETLO".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 3);

    // English is not enabled: no dialog, an offer to enable it instead
    h.app.bible.current = Some(en.clone());
    h.app.load_current_index();
    h.app.bible.query = "light".into();
    h.app.run_bible_search();
    assert!(h.app.dialog.is_none());
    assert_eq!(h.app.bible.offer_index.as_deref(), Some("en"));
    assert!(h.app.bible.results.is_empty());
    h.app.set_index_language("en", true);
    wait_for_index(&mut h);
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 3);

    // Settings → Bible lists the languages; turning one off deletes its indexes
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::TextSlides;
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "keep above all other windows"));
    assert!(!h.texts.iter().any(|t| t.starts_with("index: 1 of 1")), "0.3.1: one section at a time");
    h.app.settings_section = crate::app::SettingsSection::Bible;
    h.frame(vec![]);
    for _ in 0..25 {
        if h.texts.iter().any(|t| t.starts_with("index: 1 of 1")) {
            break;
        }
        h.press(eframe::egui::Key::PageDown);
        h.frame(vec![]);
    }
    assert!(h.texts.iter().any(|t| t.starts_with("index: 1 of 1")), "{:?}", h.texts);
    h.app.set_index_language("cs", false);
    assert!(!SearchIndex::exists(&cs.meta.id));
    assert!(SearchIndex::exists(&en.meta.id));

    // a stale index (the bible changed) is not used
    let mut changed = en.clone();
    changed.books[0].chapters[0].verses.pop();
    assert!(SearchIndex::load(&changed).is_none());

    crate::bible::Bible::delete(&cs.meta.id);
    crate::bible::Bible::delete(&en.meta.id);
    assert!(!SearchIndex::exists(&en.meta.id), "deleting a bible deletes its index");
}

#[test]
fn ui_alt_letters_choose_tabs_and_menus_and_keys_scroll() {
    use crate::app::Tab;
    use eframe::egui::{Event, Key, Modifiers};
    let mut h = Harness::new();
    let mods = |m: Modifiers| Event::ModifiersChanged(m);
    let alt_typing = |h: &mut Harness, text: &str| {
        // hold Alt, type, release Alt
        h.frame(vec![mods(Modifiers::ALT)]);
        for c in text.chars() {
            let key = Key::from_name(&c.to_ascii_uppercase().to_string()).unwrap();
            h.frame(vec![
                Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::ALT },
                Event::Text(c.to_string()),
                Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::ALT },
            ]);
        }
        h.frame(vec![mods(Modifiers::NONE)]);
        h.frame(vec![]);
    };
    h.app.tab = Tab::Bible;
    alt_typing(&mut h, "s");
    assert_eq!(h.app.tab, Tab::Service);
    alt_typing(&mut h, "3s");
    assert_eq!(h.app.tab, Tab::Designer);
    alt_typing(&mut h, "set");
    assert_eq!(h.app.tab, Tab::Settings);
    alt_typing(&mut h, "so");
    assert_eq!(h.app.tab, Tab::Songs);
    alt_typing(&mut h, "sss");
    assert_eq!(h.app.tab, Tab::Designer, "Service › Songs › Slide designer");
    alt_typing(&mut h, "so");
    alt_typing(&mut h, "x");
    assert_eq!(h.app.tab, Tab::Songs, "nothing matches: nothing happens");

    // the list shows while Alt is held after typing
    let alt = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::ALT };
    h.frame(vec![mods(Modifiers::ALT), alt(Key::S)]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Alt + s"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("▶ 1  Service")));
    // typing the letter again moves the marker in the list
    h.frame(vec![alt(Key::S)]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Alt + ss"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t.contains("▶ 2  Songs")), "{:?}", h.texts);
    // Esc cancels
    h.frame(vec![alt(Key::Escape)]);
    h.frame(vec![mods(Modifiers::NONE)]);
    h.frame(vec![]);
    assert_eq!(h.app.tab, Tab::Songs);

    // Alt+f opens the File menu
    alt_typing(&mut h, "f");
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Recent services"), "{:?}", h.texts);
    h.press(Key::Escape);
    h.frame(vec![]);

    // letters typed with Alt never land in a focused text field
    h.app.tab = Tab::Songs;
    h.app.songs.song = sample_song();
    let before = h.app.songs.song.title.clone();
    h.app.focus_search = true;
    h.frame(vec![]);
    alt_typing(&mut h, "b");
    assert_eq!(h.app.tab, Tab::Bible);
    assert_eq!(h.app.songs.search, "");
    assert_eq!(h.app.songs.song.title, before);

    // End / Home scroll the settings page (0.3.1: its section; the section buttons on the
    // left and Data / About below stay where they are)
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::Marks;
    let top = "Slide marks";
    let end = "Slide designer: Delete, Ctrl+A, Ctrl+D and arrow keys are fixed.";
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == top));
    assert!(!h.texts.iter().any(|t| t == end), "the section is longer than the window");
    h.press(Key::End);
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|t| t == top), "scrolled to the end");
    assert!(h.texts.iter().any(|t| t == end), "{:?}", h.texts);
    for fixed in ["General", "Advanced", "About oh! Presenter", "Data"] {
        assert!(h.texts.iter().any(|t| t == fixed), "{fixed} stays: {:?}", h.texts);
    }
    h.press(Key::Home);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == top), "back at the top");
    h.press(Key::PageDown);
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|t| t == top), "a page down");
    h.press(Key::PageUp);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == top), "and back up");
    for _ in 0..8 {
        h.press(Key::ArrowDown);
    }
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|t| t == top), "eight lines down");
    // in the service tab the arrows still present (not scroll)
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    assert!(h.app.key_scroll_is_none());
}

#[test]
fn alert_is_drawn_running_across_and_ends() {
    use crate::render::{alert_pass_secs, alert_run_secs, draw_alert};
    use eframe::egui::{Pos2, Rect, Shape, vec2};
    let ctx = eframe::egui::Context::default();
    crate::render::install_fonts(&ctx, None);
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
    // where the text and strip are drawn at a moment
    let draw = |alert: &Alert, t: f32| -> (bool, Option<Rect>, Option<Pos2>) {
        let mut res = (false, None, None);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            res.0 = draw_alert(ui.painter(), rect, alert, t);
        });
        out.textures_delta.clear();
        for cs in &out.shapes {
            match &cs.shape {
                Shape::Rect(r) if r.rect.width() >= 1279.0 => res.1 = Some(r.rect),
                Shape::Text(tx) => res.2 = Some(tx.pos),
                _ => {}
            }
        }
        res
    };
    let mut alert = Alert { text: "Hello".into(), style: AlertStyle::default(), duration: 1.0 };
    let (mut pass, mut run) = (0.0, None);
    ctx.run_ui(Default::default(), |ui| {
        pass = alert_pass_secs(ui.painter(), &alert);
        run = alert_run_secs(ui.painter(), &alert);
    })
    .textures_delta
    .clear();
    assert!(pass > 1280.0 / alert.style.speed, "{pass}");
    // a short timeout still runs once across
    assert_eq!(run, Some(pass));

    // right to left: starts at the right edge, moves left; strip at the bottom
    let (running, strip, start) = draw(&alert, 0.0);
    assert!(running);
    let strip = strip.unwrap();
    assert!((strip.bottom() - 720.0).abs() < 0.5, "{strip:?}");
    assert!((start.unwrap().x - 1280.0).abs() < 1.0, "{start:?}");
    let (_, _, later) = draw(&alert, 1.0);
    assert!(later.unwrap().x < start.unwrap().x - 100.0);
    // left to right, at the top
    alert.style.direction = AlertDirection::LeftToRight;
    alert.style.valign = VAlign::Top;
    let (_, strip, start) = draw(&alert, 0.0);
    assert!(strip.unwrap().top().abs() < 0.5);
    assert!(start.unwrap().x < 0.0, "starts outside the left edge");
    let (_, _, later) = draw(&alert, 1.0);
    assert!(later.unwrap().x > start.unwrap().x + 100.0);
    // middle
    alert.style.valign = VAlign::Middle;
    let (_, strip, _) = draw(&alert, 0.0);
    assert!((strip.unwrap().center().y - 360.0).abs() < 0.5);
    // after its time it is gone; duration 0 runs until stopped
    assert!(!draw(&alert, pass + 0.1).0);
    alert.duration = 0.0;
    assert!(draw(&alert, 10_000.0).0);
}

#[test]
fn ui_alert_window_send_and_stop() {
    use crate::app::{Dialog, Tab};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.tab = Tab::Service;
    h.app.settings.alert_default_message = "Parking: car 1AB 2345".into();
    h.app.output_open = true;
    // F7 opens the window with the default message (also while typing in a field)
    h.press(Key::F7);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::Alert)));
    assert_eq!(h.app.alert_text, "Parking: car 1AB 2345");
    assert!(h.texts.iter().any(|t| t == "📢 Send message"), "{:?}", h.texts);
    // the text field has the focus; Tab moves on to the buttons and stays there
    let focused = |h: &Harness| h.ctx.memory(|m| m.focused());
    let field = focused(&h);
    assert!(field.is_some(), "the text field is focused when the window opens");
    h.frame(key(Key::Tab, Modifiers::NONE));
    h.frame(vec![]);
    let button = focused(&h);
    assert!(button.is_some() && button != field, "Tab moved the focus away from the text field");
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(focused(&h), button, "and the focus is not pulled back");
    // Shift+Tab goes back to the field, Enter there sends
    h.frame(key(Key::Tab, Modifiers::SHIFT));
    h.frame(vec![]);
    assert_eq!(focused(&h), field);
    // Enter sends
    h.app.alert_text = "Car 9Z9 9999".into();
    h.frame(key(Key::Enter, Modifiers::NONE));
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert_eq!(h.app.alert.as_ref().map(|(a, _)| a.text.as_str()), Some("Car 9Z9 9999"));
    // shown in the status bar and drawn in the output window
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t.starts_with("📢 Alert: Car 9Z9 9999")), "{:?}", h.texts);
    assert!(h.texts.iter().filter(|t| *t == "Car 9Z9 9999").count() >= 1, "{:?}", h.texts);
    // F7 again: the running alert can be edited or stopped
    h.press(Key::F7);
    h.frame(vec![]);
    assert_eq!(h.app.alert_text, "Car 9Z9 9999");
    assert!(h.texts.iter().any(|t| t == "■ Stop alert"));
    h.app.dialog = None;
    h.app.stop_alert();
    h.frame(vec![]);
    assert!(h.app.alert.is_none());
    assert!(!h.texts.iter().any(|t| t.starts_with("📢 Alert:")));
    // it ends by itself after its time
    h.app.send_alert("Short one");
    h.app.alert.as_mut().unwrap().1 = std::time::Instant::now() - std::time::Duration::from_secs(3600);
    h.frame(vec![]);
    assert!(h.app.alert.is_none(), "timed out");
    // timeout 0: until stopped
    h.app.settings.alert_style.timeout = 0.0;
    h.app.send_alert("Forever");
    h.app.alert.as_mut().unwrap().1 = std::time::Instant::now() - std::time::Duration::from_secs(3600);
    h.frame(vec![]);
    assert!(h.app.alert.is_some());
    h.app.stop_alert();
    // empty messages are not sent
    h.app.send_alert("   ");
    assert!(h.app.alert.is_none());
}

#[test]
fn network_outputs_are_off_by_default() {
    assert!(!crate::settings::Settings::default().network_enabled);
}

#[test]
fn video_duration_and_position() {
    assert_eq!(crate::video::parse_duration("  Duration: 00:03:12.48, start: 0.000000, bitrate: 1 kb/s"), Some(192.48));
    assert_eq!(crate::video::parse_duration("no such line"), None);
    assert_eq!(crate::video::format_time(192.48), "3:12");
    assert_eq!(crate::video::format_time(3725.0), "1:02:05");
    assert!(crate::video::is_video_name("abc.MP4") && !crate::video::is_video_name("abc.png"));
    let v = Video { title: "x".into(), media: "a.mp4".into(), poster: None, duration: 10.0, looped: false, muted: false };
    let mut s = VideoScene::new(&v);
    s.position = 4.0;
    assert_eq!(s.position_after(3.0), 7.0);
    assert_eq!(s.position_after(30.0), 10.0);
    assert!(s.ended_after(6.0) && !s.ended_after(5.0));
    s.looped = true;
    assert_eq!(s.position_after(8.0), 2.0);
    s.paused = true;
    assert_eq!(s.position_after(8.0), 4.0);
}

#[test]
fn network_output_receives_videos_in_pieces() {
    test_home();
    use crate::net::{ClientEvent, Server, run_client};
    use std::time::Duration;
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let server = Server::start(port);
    let rx = run_client(Some(format!("127.0.0.1:{port}")), "video-canvas".into(), eframe::egui::Context::default());
    // a "video" larger than one piece (contents do not matter for sending)
    let bytes: Vec<u8> = (0..2_500_000u32).map(|i| (i % 251) as u8).collect();
    let media = crate::storage::store_media_bytes(&bytes, "mp4").unwrap();
    let v = Video { title: "clip".into(), media: media.clone(), poster: None, duration: 5.0, looped: false, muted: false };
    server.broadcast(&Scene::Video(VideoScene::new(&v)));
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let (mut got_asset, mut got_scene) = (false, false);
    while !(got_asset && got_scene) && std::time::Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(ClientEvent::Asset(n)) if n == media => got_asset = true,
            Ok(ClientEvent::Scene(Scene::Video(s))) if s.media == media => got_scene = true,
            _ => {}
        }
    }
    assert!(got_asset && got_scene, "asset {got_asset}, scene {got_scene}");
    assert_eq!(std::fs::read(crate::storage::paths().client_media().join(&media)).unwrap(), bytes);
}

#[test]
fn service_file_carries_videos() {
    test_home();
    let bytes = b"not really a video".to_vec();
    let media = crate::storage::store_media_bytes(&bytes, "webm").unwrap();
    let mut service = Service::default();
    let v = Video { title: "clip".into(), media: media.clone(), poster: None, duration: 1.5, looped: true, muted: true };
    service.items.push(ServiceItem::new(ItemKind::Video(v)));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/video.ohsvc");
    formats::save_service(&path, &service).unwrap();
    std::fs::remove_file(crate::storage::media_path(&media)).unwrap();
    let back = formats::load_service(&path).unwrap();
    assert_eq!(back, service);
    assert_eq!(std::fs::read(crate::storage::media_path(&media)).unwrap(), bytes);
}

#[test]
fn ui_arrows_move_through_an_open_menu_like_tab() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::{Event, Key, Modifiers};
    let mut h = Harness::new();
    h.app.tab = Tab::Service;
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.app.sel_slide = 0;
    h.frame(vec![]);
    let open_menu = |h: &mut Harness, digit: Key| {
        h.frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        h.frame(key(digit, Modifiers::ALT));
        h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        h.frame(vec![]);
        h.frame(vec![]);
    };
    let focused = |h: &Harness| h.ctx.memory(|m| m.focused());
    for (digit, item) in [(Key::Num1, "Recent services"), (Key::Num2, "Alert…")] {
        // Alt+1 = File, Alt+2 = Output
        open_menu(&mut h, digit);
        let shown = |h: &Harness| h.texts.iter().any(|t| t.starts_with(item));
        assert!(shown(&h), "menu not open: {:?}", h.texts);
        h.press(Key::ArrowDown);
        h.frame(vec![]);
        assert!(shown(&h), "↓ closed the menu");
        assert_eq!(h.app.sel_slide, 0, "↓ must not step the slides while a menu is open");
        let first = focused(&h);
        assert!(first.is_some(), "↓ focuses an item like Tab");
        h.press(Key::ArrowDown);
        h.frame(vec![]);
        let second = focused(&h);
        assert_ne!(second, first, "↓ moves to the next item");
        h.press(Key::ArrowUp);
        h.frame(vec![]);
        assert_eq!(focused(&h), first, "↑ moves back like Shift+Tab");
        assert!(shown(&h));
        h.press(Key::Escape);
        h.frame(vec![]);
    }
    // with no menu open ↓ steps the slides again
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 1);
}

#[test]
fn ui_tab_scrolls_the_focused_item_into_view() {
    use crate::app::Tab;
    use eframe::egui::{Key, Order};
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    // the longest section (0.3.1: the Settings show one section at a time)
    h.app.settings_section = crate::app::SettingsSection::Marks;
    h.frame(vec![]);
    let mut hidden_at_first = 0;
    let mut checked = 0;
    for _ in 0..120 {
        h.press(Key::Tab);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let first = h.ctx.read_response(id).unwrap();
        if first.layer_id.order != Order::Background {
            continue;
        }
        if first.interact_rect != first.rect {
            hidden_at_first += 1;
        }
        // the scroll (animated) follows within a few frames
        for _ in 0..40 {
            h.frame(vec![]);
        }
        let r = h.ctx.read_response(id).unwrap();
        let visible = r.interact_rect.expand(0.5).contains_rect(r.rect);
        assert!(visible, "the item focused with Tab stays out of view: {:?} shown {:?}", r.rect, r.interact_rect);
        checked += 1;
    }
    assert!(checked > 20, "Tab went through the Settings ({checked})");
    assert!(hidden_at_first > 0, "the Settings are longer than the window: some item was out of view first");
}

#[test]
fn ui_tab_out_of_an_open_menu_closes_it() {
    use crate::app::Tab;
    use eframe::egui::{Event, Key, Modifiers, Order, Popup};
    let mut h = Harness::new();
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    // Alt+1 = the File menu
    h.frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
    h.frame(key(Key::Num1, Modifiers::ALT));
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(Popup::is_any_open(&h.ctx), "the File menu is open");
    let mut in_menu = 0;
    for _ in 0..40 {
        h.press(Key::Tab);
        h.frame(vec![]);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let order = h.ctx.read_response(id).unwrap().layer_id.order;
        if Popup::is_id_open(&h.ctx, id.with("popup")) {
            // the File button itself (Alt+1 focuses it): the menu stays
            assert_eq!(in_menu, 0);
            continue;
        }
        if order == Order::Foreground {
            assert!(Popup::is_any_open(&h.ctx), "Tab inside the menu keeps it open");
            in_menu += 1;
        } else {
            assert!(!Popup::is_any_open(&h.ctx), "Tab onto the page behind closes the menu");
            assert!(!h.texts.iter().any(|t| t.starts_with("Recent services")), "the menu is not drawn any more");
            assert!(in_menu > 0, "Tab first went through the menu items");
            return;
        }
    }
    panic!("Tab never left the menu");
}

// ---------------------------------------------------------------------------
// Clock on the output

#[test]
fn encoded_clock_starts_all_red_and_goes_round_in_12_hours() {
    use crate::clock::{decode, encode};
    assert_eq!(encode(0), [0, 0, 0]);
    assert_eq!(encode(12 * 3600), [0, 0, 0], "noon looks like midnight");
    assert_eq!(encode(12 * 3600 - 1), [3, 3, 3], "all brown just before 12");
    // 4:30 = 3 h (green) + 90 min (blue) + 0 (red)
    assert_eq!(encode(4 * 3600 + 30 * 60), [1, 2, 0]);
    assert_eq!(encode(16 * 3600 + 30 * 60), [1, 2, 0]);
    // the last dot changes every 11¼ minutes
    assert_eq!(encode(11 * 60 + 14), [0, 0, 0]);
    assert_eq!(encode(11 * 60 + 15), [0, 0, 1]);
    // only one dot (or a run of trailing ones) changes per step, and every state is used once
    let mut seen = std::collections::HashSet::new();
    for step in 0..64u32 {
        let secs = step * 675;
        let dots = encode(secs);
        assert!(seen.insert(dots));
        assert_eq!(decode(dots), secs, "decode is the start of the 11¼ minute window");
        assert_eq!(encode(secs + 674), dots);
    }
    assert_eq!(seen.len(), 64);
}

#[test]
fn clock_colour_order_is_red_green_blue_brown() {
    use crate::clock::{COLOR_KEYS, COLORS};
    assert_eq!(COLOR_KEYS, ["clock.red", "clock.green", "clock.blue", "clock.brown"]);
    let [r, g, b, _] = COLORS;
    assert!(r.r() > r.g() && r.r() > r.b(), "0 is red");
    assert!(g.g() > g.r() && g.g() > g.b(), "1 is green");
    assert!(b.b() > b.r() && b.b() > b.g(), "2 is blue");
}

#[test]
fn clock_texts_and_repaint() {
    use crate::clock::{face_time, plain_time, repaint_in};
    assert_eq!(plain_time(14 * 3600 + 5 * 60 + 59), "14:05");
    assert_eq!(face_time(0), "12:00");
    assert_eq!(face_time(16 * 3600 + 30 * 60), "4:30");
    let mut style = ClockStyle { show: true, ..Default::default() };
    // encoded only: wait for the next dot change (675 s steps)
    assert_eq!(repaint_in(&style, 600).as_secs(), 75);
    style.plain = true;
    assert_eq!(repaint_in(&style, 610).as_secs(), 50);
}

#[test]
fn clock_settings_default_off_and_old_settings_load() {
    let s: crate::settings::Settings = serde_json::from_str("{}").unwrap();
    assert!(!s.clock.show && !s.clock.plain);
    assert_eq!(s.clock.opacity, 100);
    let s: crate::settings::Settings = serde_json::from_str(r#"{"clock":{"show":true,"position":"TopMiddle"}}"#).unwrap();
    assert!(s.clock.show);
    assert_eq!(s.clock.position, ClockPosition::TopMiddle);
    assert_eq!(s.clock.size, ClockSize::Medium);
}

// ---------------------------------------------------------------------------
// Start: screens, loading behind the splash screen, renderer choice, packaging versions

fn monitor(x: i32, y: i32, w: u32, h: u32, primary: bool) -> crate::screens::Monitor {
    crate::screens::Monitor { name: format!("{w}x{h}"), pos: (x, y), size: (w, h), scale: 1.0, primary }
}

#[test]
fn screens_program_on_primary_output_on_second() {
    use crate::screens::{Placement, plan};
    let a = monitor(0, 0, 1920, 1080, true);
    let b = monitor(1920, 0, 1280, 720, false);
    assert_eq!(plan(&[a.clone(), b.clone()], Some(0)), Placement { main: Some(0), output: Some(1) });
    // the primary screen listed second, the window opened on the other one
    assert_eq!(plan(&[b.clone(), a.clone()], Some(0)), Placement { main: Some(1), output: Some(0) });
    // a projector left of the primary screen (negative coordinates)
    let left = monitor(-1024, 0, 1024, 768, false);
    assert_eq!(plan(&[a.clone(), left], None), Placement { main: Some(0), output: Some(1) });
    // three screens: the first other one
    let c = monitor(3200, 0, 800, 600, false);
    assert_eq!(plan(&[a.clone(), b.clone(), c], Some(0)).output, Some(1));
}

#[test]
fn screens_fallbacks() {
    use crate::screens::{Placement, plan};
    let a = monitor(0, 0, 1920, 1080, true);
    // one screen: no output screen
    assert_eq!(plan(std::slice::from_ref(&a), Some(0)), Placement { main: Some(0), output: None });
    // no screens known (detection failed)
    assert_eq!(plan(&[], None), Placement { main: None, output: None });
    // mirrored projector: the same area as the main screen
    let mirror = monitor(0, 0, 1920, 1080, false);
    assert_eq!(plan(&[a.clone(), mirror], Some(0)).output, None);
    // partly overlapping screens are not "another" screen either
    let overlap = monitor(1000, 500, 1920, 1080, false);
    assert_eq!(plan(&[a, overlap], Some(0)).output, None);
    // Wayland: no primary screen; the one the window is on counts as primary
    let w1 = monitor(0, 0, 1920, 1080, false);
    let w2 = monitor(1920, 0, 1920, 1080, false);
    assert_eq!(plan(&[w1.clone(), w2.clone()], Some(1)), Placement { main: Some(1), output: Some(0) });
    // ...and without that, the first one; an out-of-range current index is ignored
    assert_eq!(plan(&[w1.clone(), w2.clone()], None), Placement { main: Some(0), output: Some(1) });
    assert_eq!(plan(&[w1, w2], Some(7)), Placement { main: Some(0), output: Some(1) });
    // touching screens (side by side) do not overlap
    let a = monitor(0, 0, 100, 100, true);
    let b = monitor(100, 0, 100, 100, false);
    assert_eq!(plan(&[a, b], Some(0)).output, Some(1));
}

#[test]
fn screens_centering_and_containment() {
    use crate::screens::{centered_on, contains};
    let m = monitor(1920, 0, 1280, 720, false);
    assert_eq!(centered_on(&m, (640, 360)), (1920 + 320, 180));
    // bigger than the screen: its top-left corner
    assert_eq!(centered_on(&m, (2000, 1000)), (1920, 0));
    assert!(contains(&m, (1920, 0)));
    assert!(contains(&m, (3199, 719)));
    assert!(!contains(&m, (3200, 0)));
    assert!(!contains(&m, (1919, 10)));
}

#[test]
fn startup_loading_reports_progress_and_loads_the_library() {
    test_home();
    let mut song = Song::new();
    song.title = "Startup progress test".into();
    let mut lib = crate::storage::Library::load();
    lib.save_song(&song).unwrap();
    let mut seen = Vec::new();
    let loaded = crate::app::startup_load(&mut |f| seen.push(f));
    assert!(loaded.lib.songs.iter().any(|s| s.id == song.id), "the saved song is loaded");
    assert_eq!(seen.first(), Some(&0.0));
    assert_eq!(seen.last(), Some(&1.0));
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "progress only grows: {seen:?}");
    assert!(seen.iter().all(|f| (0.0..=1.0).contains(f)));
    assert!(seen.len() > 3, "progress per file, not only start and end: {seen:?}");
}

#[test]
fn startup_progress_fraction() {
    use crate::app::startup_fraction as fraction;
    assert_eq!(fraction(0, 0), 1.0);
    assert_eq!(fraction(0, 10), 0.0);
    assert_eq!(fraction(5, 10), 0.5);
    assert_eq!(fraction(15, 10), 1.0);
}

#[test]
fn renderer_order_after_failed_starts() {
    use crate::start_guard::{order, other, parse};
    use eframe::Renderer::{Glow, Wgpu};
    assert_eq!(order(None, None), vec![Wgpu, Glow]);
    // what worked last time goes first
    assert_eq!(order(Some(Glow), None), vec![Glow, Wgpu]);
    assert_eq!(order(Some(Wgpu), None), vec![Wgpu, Glow]);
    // a start that never showed a window puts its renderer last
    assert_eq!(order(None, Some(Wgpu)), vec![Glow, Wgpu]);
    assert_eq!(order(Some(Wgpu), Some(Wgpu)), vec![Glow, Wgpu]);
    assert_eq!(order(Some(Glow), Some(Glow)), vec![Wgpu, Glow]);
    assert_eq!(other(Wgpu), Glow);
    assert_eq!(other(Glow), Wgpu);
    assert_eq!(parse("wgpu\n"), Some(Wgpu));
    assert_eq!(parse(" glow "), Some(Glow));
    assert_eq!(parse("vulkan"), None);
    assert_eq!(parse(""), None);
}

#[test]
fn packaging_versions_match_cargo() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let version = env!("CARGO_PKG_VERSION");
    let iss = std::fs::read_to_string(root.join("packaging/windows/oh-presenter.iss")).unwrap();
    assert!(iss.contains(&format!("#define AppVersion \"{version}\"")), "oh-presenter.iss AppVersion must be {version}");
    let metainfo = std::fs::read_to_string(root.join("packaging/flatpak/cz.oh.Presenter.metainfo.xml")).unwrap();
    assert!(metainfo.contains(&format!("<release version=\"{version}\"")), "the newest metainfo release must be {version}");
}

#[test]
fn plan_default_song_columns_and_footer_are_unchecked() {
    let song = crate::app::App::blank_song();
    assert_eq!(song.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Čeština", "English"]);
    assert!(!crate::model::TextStyle::default().show_footer);
}

#[test]
fn plan_build_outputs_have_versioned_names() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let build = std::fs::read_to_string(root.join("build.sh")).unwrap();
    assert!(build.contains("dist/oh-presenter-rs_v${VERSION}.deb"));
    assert!(build.contains("dist/oh-presenter-rs_v${VERSION}.exe"));
    assert!(build.contains("dist/oh-presenter-rs_v${VERSION}.flatpak"));
    assert!(build.contains("dist/oh-presenter-rs-setup_v${VERSION}.exe"));
    // the .deb is copied by its real name (a glob inside quotes would be taken literally)
    assert!(build.contains("cp \"$CARGO_TARGET_DIR/debian/oh-presenter-rs_${VERSION}-1_amd64.deb\""));
    let iss = std::fs::read_to_string(root.join("packaging/windows/oh-presenter.iss")).unwrap();
    assert!(iss.contains("OutputBaseFilename=oh-presenter-rs-setup_v{#AppVersion}"));
    assert!(build.contains("target/installer/oh-presenter-rs-setup_v$VERSION.exe"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    for name in [
        "oh-presenter-rs_v<version>.deb",
        "oh-presenter-rs_v<version>.exe",
        "oh-presenter-rs_v<version>.flatpak",
        "oh-presenter-rs-setup_v<version>.exe",
    ] {
        assert!(readme.contains(name), "{name}");
    }
}

#[test]
fn installer_upgrades_cleanly() {
    let iss = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("packaging/windows/oh-presenter.iss")).unwrap();
    // the same AppId is what makes a new version replace the old one
    assert!(iss.contains("AppId={{6F1B6C2E-4E0B-4C8E-9B0A-0E5D3B7A9C41}"));
    // every file the installer ships is removed first, so no file of an old version stays
    let install_delete = iss.split("[InstallDelete]").nth(1).expect("[InstallDelete] section").split("\n[").next().unwrap();
    for line in iss.lines().filter(|l| l.starts_with("Source:")) {
        let dest = line
            .split("DestName: \"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or_else(|| line.split('"').nth(1).unwrap().rsplit('\\').next().unwrap());
        let dest = dest.replace("{#AppExe}", "oh-presenter-rs.exe");
        assert!(install_delete.contains(&format!("{{app}}\\{dest}")), "[InstallDelete] misses {dest}");
    }
    // user data is never deleted
    assert!(!iss.contains("[UninstallDelete]"));
    assert!(!iss.to_lowercase().contains("{userappdata}") && !iss.to_lowercase().contains("{localappdata}"));
    // the firewall rule is deleted before it is added, so upgrades do not pile up copies
    let delete = iss.find("advfirewall firewall delete rule").expect("delete before add");
    let add = iss.find("advfirewall firewall add rule").unwrap();
    assert!(delete < add);
}

#[test]
fn screens_wait_for_the_window_on_wayland() {
    use crate::screens::must_wait;
    let w1 = monitor(0, 0, 1920, 1080, false);
    let w2 = monitor(1920, 0, 1920, 1080, false);
    // Wayland before the window is shown: no primary, window's screen unknown -> wait
    assert!(must_wait(&[w1.clone(), w2.clone()], None));
    assert!(must_wait(&[w1.clone(), w2.clone()], Some(5)));
    // known screen, a primary screen, or nothing to choose from -> no need to wait
    assert!(!must_wait(&[w1.clone(), w2.clone()], Some(1)));
    assert!(!must_wait(&[monitor(0, 0, 1920, 1080, true), w2], None));
    assert!(!must_wait(std::slice::from_ref(&w1), None));
    assert!(!must_wait(&[], None));
}

// ---------------------------------------------------------------------------
// Video through VLC (when ffmpeg is missing)

#[test]
fn video_backend_choice() {
    use crate::video::{Backend, choose};
    assert_eq!(choose(None, true, || true), Some(Backend::Ffmpeg), "ffmpeg first");
    assert_eq!(choose(None, false, || true), Some(Backend::Vlc), "VLC without ffmpeg");
    assert_eq!(choose(None, false, || false), None);
    assert_eq!(choose(Some("vlc"), true, || true), Some(Backend::Vlc), "forced");
    assert_eq!(choose(Some("VLC"), true, || false), None, "forced but missing");
    assert_eq!(choose(Some("ffmpeg"), false, || true), None);
    assert_eq!(choose(Some("other"), false, || true), Some(Backend::Vlc));
}

#[test]
fn vlc_pictures_fit_and_letterbox() {
    use crate::vlc::{bgrx_to_rgba, fit, supported_version};
    assert!(supported_version("3.0.20 Vetinari"));
    assert!(!supported_version("4.0.0-dev Otto Chriek"));
    assert!(!supported_version("x"));
    assert_eq!(fit((1920, 1080), (1280, 720)), (1280, 720));
    assert_eq!(fit((640, 480), (1280, 720)), (960, 720), "4:3 gets bars left and right");
    assert_eq!(fit((1000, 200), (640, 4096)), (640, 128), "poster: 640 wide");
    assert_eq!(fit((0, 0), (16, 9)), (16, 9));
    // a 1×1 blue (B G R X) pixel in a 3×1 picture: black, blue, black
    let out = bgrx_to_rgba(&[255, 0, 0, 0], (1, 1), (3, 1));
    assert_eq!(out, vec![0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 0, 255]);
    let same = bgrx_to_rgba(&[1, 2, 3, 0, 4, 5, 6, 0], (2, 1), (2, 1));
    assert_eq!(same, vec![3, 2, 1, 255, 6, 5, 4, 255]);
}

/// Plays a real video through libvlc (only where VLC 3 and the sample video are installed).
#[test]
fn vlc_plays_a_real_video() {
    let sample = std::path::Path::new("/usr/share/help/C/gnome-help/figures/display-dual-monitors.webm");
    if !sample.is_file() || !crate::vlc::available() {
        eprintln!("skipped: no VLC or no sample video");
        return;
    }
    let (duration, poster) = crate::vlc::probe(sample).expect("probe");
    assert!(duration > 1.0, "length {duration}");
    let poster = image::load_from_memory(&poster.expect("a still picture")).expect("PNG");
    assert_eq!(poster.width(), 640);
    // the picture, in real time, letterboxed into 640×360
    let frames = std::sync::Arc::new(crate::vlc::Frames::default());
    let video = crate::vlc::Video::start(sample, 0.0, false, false, (640, 360), frames.clone()).expect("start");
    let begin = std::time::Instant::now();
    while frames.count.load(std::sync::atomic::Ordering::SeqCst) < 10 && begin.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let n = frames.count.load(std::sync::atomic::Ordering::SeqCst);
    assert!(n >= 10, "frames: {n}");
    let (_, size, rgba) = frames.latest.lock().unwrap().take().unwrap();
    assert_eq!(size, (640, 360));
    assert_eq!(rgba.len(), 640 * 360 * 4);
    assert!(rgba.chunks(4).any(|p| p[0] > 40 || p[1] > 40 || p[2] > 40), "not all black");
    // real time, not as fast as possible: 10 frames take a moment
    assert!(begin.elapsed().as_millis() > 150);
    assert!(!video.finished());
    drop(video);
    // paused: one frame, then finished
    let frames = std::sync::Arc::new(crate::vlc::Frames::default());
    let paused = crate::vlc::Video::start(sample, 2.0, false, true, (320, 180), frames.clone()).expect("start");
    let begin = std::time::Instant::now();
    while !paused.finished() && begin.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(paused.finished(), "the paused frame arrived");
    drop(paused);
    // what the output window uses: the chosen player (VLC here when ffmpeg is missing) gives textures
    let ctx = eframe::egui::Context::default();
    let mut player = crate::video::Player::start(sample, 0.0, true, false, (640, 360)).expect("player");
    let begin = std::time::Instant::now();
    let mut texture = None;
    while texture.is_none() && begin.elapsed().as_secs() < 15 {
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        texture = player.texture(&ctx).map(|t| t.size());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(texture, Some([640, 360]));
    ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
    // the sound player starts and stops (no sound track in this sample: nothing is heard)
    drop(crate::video::Audio::start(sample, 0.0, false).expect("sound"));
}

#[test]
fn bible_txt_round_trip_and_loose_text() {
    use crate::bible::import_txt;
    let txt = "# name: Test Bible\n# language: en\nGenesis 1:1 In the beginning.\nGenesis 1:2 And the earth\nwas without form.\n1 Samuel 3:4 Samuel!\n";
    let b = import_txt(txt, "file");
    assert_eq!(b.meta.name, "Test Bible");
    assert_eq!(b.verse_count(), 3);
    assert_eq!(b.books[0].number, 1);
    assert_eq!(b.books[1].number, 9, "1 Samuel found by name");
    assert_eq!(b.books[0].chapters[0].verses[1].text, "And the earth was without form.", "a wrapped line continues the verse");
    // written out and read back: the same verses
    let again = import_txt(&b.to_txt(), "other");
    assert_eq!(again.meta.name, "Test Bible");
    assert_eq!(again.verse_count(), 3);
    assert_eq!(again.books[1].chapters[0].number, 3);
    assert_eq!(again.books[1].chapters[0].verses[0].number, 4);
    // any text: headings, verse numbers, plain lines
    let loose = import_txt("Jan\nKapitola 3\n16 Neboť tak Bůh miloval svět\nNumbers had 1,000 sheep here\nplain line", "loose");
    assert_eq!(loose.meta.name, "loose");
    assert_eq!(loose.books[0].number, 43);
    assert_eq!(loose.books[0].chapters[0].number, 3);
    assert_eq!(loose.books[0].chapters[0].verses[0].number, 16);
    assert!(loose.verse_count() >= 1);
    let prose = import_txt("first\nsecond", "prose");
    assert_eq!(prose.verse_count(), 2, "unnumbered lines become verses");
}

#[test]
fn ui_live_mode_on_shows_the_selected_slide() {
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = crate::app::Tab::Service;
    h.frame(vec![]);
    h.press(Key::L); // off
    assert!(!h.app.settings.live_follows_selection);
    h.press(Key::ArrowDown);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.live_pos, None, "preview mode: nothing went live");
    h.press(Key::L); // on: the selected slide goes live
    assert!(h.app.settings.live_follows_selection);
    assert_eq!(h.app.live_pos, Some((crate::app::ItemRef::Service(0), 1)));
}

#[test]
fn ui_tab_key_starts_at_the_open_tab() {
    use crate::app::Tab;
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.tab = Tab::Bible;
    h.frame(vec![]);
    h.frame(vec![]);
    let id = |h: &Harness, t: Tab| h.app.alt_nav.tab_ids.iter().find(|(x, _)| *x == t).unwrap().1;
    h.frame(key(Key::Tab, Modifiers::NONE));
    // 0.3.0: the tabs are Service, Songs, Bible, Slide designer, Settings
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(id(&h, Tab::Designer)), "Tab from Bible goes to the Slide designer");
    // nothing focused again: Shift+Tab goes back from Bible
    h.ctx.memory_mut(|m| m.surrender_focus(id(&h, Tab::Designer)));
    h.frame(vec![]);
    for _ in 0..2 {
        h.frame(key(Key::Tab, Modifiers::SHIFT));
        h.frame(vec![]);
    }
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(id(&h, Tab::Service)), "2× Shift+Tab from Bible");
}

#[test]
fn ui_service_border_moves_with_arrows() {
    use eframe::egui::{Key, Modifiers, containers::panel::PanelState};
    let mut h = Harness::new();
    h.app.tab = crate::app::Tab::Service;
    h.frame(vec![]);
    h.frame(vec![]);
    let (left, right) = h.app.service_panel_ids().unwrap();
    let width = |h: &Harness, id| PanelState::load(&h.ctx, id).expect("the panel id is egui's").outer_rect.width();
    let (l0, r0) = (width(&h, left), width(&h, right));
    h.ctx.memory_mut(|m| m.request_focus(left.with("__resize")));
    h.frame(vec![]);
    h.frame(key(Key::ArrowRight, Modifiers::NONE));
    h.frame(vec![]);
    assert!((width(&h, left) - (l0 + 10.0)).abs() < 1.5, "{} -> {}", l0, width(&h, left));
    h.frame(key(Key::ArrowLeft, Modifiers::SHIFT));
    h.frame(vec![]);
    assert!((width(&h, left) - (l0 - 40.0)).abs() < 1.5);
    assert_eq!(h.app.sel_item, None, "the arrows did not step slides");
    h.ctx.memory_mut(|m| m.request_focus(right.with("__resize")));
    h.frame(vec![]);
    h.frame(key(Key::ArrowLeft, Modifiers::NONE));
    h.frame(vec![]);
    assert!((width(&h, right) - (r0 + 10.0)).abs() < 1.5, "moving the right border left widens the live column");
    // Ctrl+Shift+→ moves between the columns
    h.ctx.memory_mut(|m| m.surrender_focus(right.with("__resize")));
    h.frame(vec![]);
    h.frame(key(Key::ArrowRight, Modifiers::CTRL | Modifiers::SHIFT));
    h.frame(vec![]);
    let f = h.ctx.memory(|m| m.focused()).and_then(|f| h.ctx.read_response(f)).expect("focused");
    assert!(f.rect.center().x < 400.0, "the items column first");
    for _ in 0..2 {
        h.frame(key(Key::ArrowRight, Modifiers::CTRL | Modifiers::SHIFT));
        h.frame(vec![]);
    }
    let f = h.ctx.memory(|m| m.focused()).and_then(|f| h.ctx.read_response(f)).expect("focused");
    assert!(f.rect.center().x > 1000.0, "the live column (no item selected: the slides column is skipped)");
}

#[test]
fn ui_video_keys_on_the_focused_preview() {
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.tab = crate::app::Tab::Service;
    let v = Video { title: "v".into(), media: "none.mp4".into(), poster: None, duration: 60.0, looped: false, muted: true };
    h.app.set_live(Scene::Video(VideoScene::new(&v)), None);
    h.frame(vec![]);
    h.ctx.memory_mut(|m| m.request_focus(crate::app::App::video_preview_id_for_test()));
    h.frame(vec![]);
    h.frame(key(Key::Space, Modifiers::NONE));
    let Scene::Video(s) = &h.app.live else { panic!() };
    assert!(s.paused, "Space pauses");
    h.frame(key(Key::ArrowRight, Modifiers::NONE));
    h.frame(key(Key::ArrowRight, Modifiers::NONE));
    let Scene::Video(s) = &h.app.live else { panic!() };
    assert!((s.position - 10.0).abs() < 0.5, "{}", s.position);
    h.frame(key(Key::ArrowLeft, Modifiers::NONE));
    let Scene::Video(s) = &h.app.live else { panic!() };
    assert!((s.position - 5.0).abs() < 0.5);
    h.frame(key(Key::Space, Modifiers::NONE));
    let Scene::Video(s) = &h.app.live else { panic!() };
    assert!(!s.paused, "Space plays again");
}

#[test]
fn clock_sizes_and_old_settings() {
    let s: crate::settings::Settings = serde_json::from_str(r#"{"clock":{"show":true,"size":"Large"}}"#).unwrap();
    assert_eq!(s.clock.size, ClockSize::Medium, "the removed largest size becomes the new largest");
    let s: crate::settings::Settings = serde_json::from_str(r#"{"clock":{"size":"Tiny"}}"#).unwrap();
    assert_eq!(s.clock.size, ClockSize::Tiny);
}

#[test]
fn image_opacity_defaults_to_full_and_old_designs_load() {
    let o: ObjectKind = serde_json::from_str(r#"{"Image":{"media":"a.png"}}"#).unwrap();
    assert_eq!(o, ObjectKind::Image { media: "a.png".into(), opacity: 1.0 });
    assert_eq!(serde_json::to_string(&o).unwrap(), r#"{"Image":{"media":"a.png"}}"#, "full opacity is not written");
    let half = ObjectKind::Image { media: "a.png".into(), opacity: 0.5 };
    assert_eq!(serde_json::from_str::<ObjectKind>(&serde_json::to_string(&half).unwrap()).unwrap(), half);
}

#[test]
fn output_goes_on_the_last_used_screen_else_another_one() {
    use crate::screens::{ScreenId, output_screen};
    let primary = monitor(0, 0, 1920, 1080, true);
    let second = monitor(1920, 0, 1280, 720, false);
    let third = monitor(-1920, 0, 1600, 900, false);
    let mirror = monitor(0, 0, 1920, 1080, false);
    let all = vec![primary.clone(), second.clone(), third.clone()];
    assert_eq!(output_screen(&all, Some(0), None), Some(1), "the first other screen");
    assert_eq!(output_screen(&all, Some(0), Some(&ScreenId::of(&third))), Some(2), "the last used one");
    assert_eq!(output_screen(&all, Some(2), Some(&ScreenId::of(&third))), Some(0), "never the program's screen");
    // the program was started on the second screen: still another screen than its own
    assert_eq!(output_screen(&all, Some(1), None), Some(0));
    // a remembered screen found by its name after it moved
    let moved = ScreenId { pos: (5000, 0), ..ScreenId::of(&third) };
    assert_eq!(output_screen(&all, Some(0), Some(&moved)), Some(2));
    // a gone screen is forgotten
    let gone = ScreenId { name: "gone".into(), pos: (9000, 0), size: (800, 600) };
    assert_eq!(output_screen(&all, Some(0), Some(&gone)), Some(1));
    // one screen, or only a mirror of it: none
    assert_eq!(output_screen(std::slice::from_ref(&primary), Some(0), None), None);
    assert_eq!(output_screen(&[primary.clone(), mirror], Some(0), None), None);
    assert_eq!(output_screen(&[], None, None), None);
}

#[test]
fn output_fullscreen_steps_recover_from_the_windows_quarter_screen() {
    use crate::screens::{Seen, Step, fullscreen_ok, fullscreen_step, windowed_step};
    let second = monitor(1920, 0, 1280, 720, false);
    let fine = Seen { outer: Some((1920, 0, 1280, 720)), inner_size: Some((1280, 720)), fullscreen: Some(true) };
    assert!(fullscreen_ok(&second, &fine));
    assert_eq!(fullscreen_step(&second, &fine, 0), None, "already there: nothing to do");
    // a new (windowed) window on the primary screen: first the direct way
    let new = Seen { outer: Some((480, 270, 960, 540)), inner_size: Some((960, 540)), fullscreen: Some(false) };
    assert_eq!(fullscreen_step(&second, &new, 0), Some(Step::SetMonitor));
    // what Windows did: "full screen", but on the primary screen at its first size
    let quarter = Seen { fullscreen: Some(true), ..new };
    assert!(!fullscreen_ok(&second, &quarter));
    assert_eq!(fullscreen_step(&second, &quarter, 1), Some(Step::LeaveFullscreen));
    // windowed again on the wrong screen: moved onto the output's screen, centered
    assert_eq!(fullscreen_step(&second, &new, 2), Some(Step::MoveTo((1920 + 160, 90))));
    // there now: full screen where it is
    let moved = Seen { outer: Some((2080, 90, 960, 540)), ..new };
    assert_eq!(fullscreen_step(&second, &moved, 3), Some(Step::SetMonitor));
    assert_eq!(fullscreen_step(&second, &moved, 4), Some(Step::EnterFullscreen));
    // full screen on the right screen but not filling it (a scaling mistake): out and in again
    let small = Seen { outer: Some((1920, 0, 640, 360)), inner_size: Some((640, 360)), fullscreen: Some(true) };
    assert_eq!(fullscreen_step(&second, &small, 5), Some(Step::LeaveFullscreen));
    // Wayland: no positions; the size tells
    let wayland = Seen { outer: None, inner_size: Some((1280, 720)), fullscreen: Some(true) };
    assert!(fullscreen_ok(&second, &wayland));
    // a windowed output (F5) opens on the output's screen, once; moved by the user it stays
    assert_eq!(windowed_step(Some(&second), &new, 0), Some(Step::MoveTo((1920 + 160, 90))));
    assert_eq!(windowed_step(Some(&second), &new, 2), None);
    assert_eq!(windowed_step(Some(&second), &moved, 0), None);
    assert_eq!(windowed_step(None, &quarter, 0), Some(Step::LeaveFullscreen));
}

#[test]
fn last_output_screen_setting_loads() {
    let s: crate::settings::Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(s.output_screen, None);
    let s: crate::settings::Settings =
        serde_json::from_str(r#"{"output_screen":{"name":"HDMI-1","pos":[1920,0],"size":[1280,720]}}"#).unwrap();
    assert_eq!(s.output_screen.unwrap().name, "HDMI-1");
}

// ---------------------------------------------------------------------------
// plan.txt: output full screen on another screen, freeze, video keys, keys on the Service tab

fn sample_video(duration: f64) -> ServiceItem {
    ServiceItem::new(ItemKind::Video(Video {
        title: "clip".into(),
        media: "none.mp4".into(),
        poster: None,
        duration,
        looped: false,
        muted: false,
    }))
}

fn live_video(app: &crate::app::App) -> VideoScene {
    match &app.live {
        Scene::Video(v) => v.clone(),
        other => panic!("live is not a video: {other:?}"),
    }
}

/// A click (press + release) at `pos`, in points of the 1400 x 900 window.
fn click_at(pos: eframe::egui::Pos2) -> Vec<eframe::egui::Event> {
    use eframe::egui::{Event, Modifiers, PointerButton};
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ]
}

#[test]
fn ui_leaving_full_screen_on_another_screen_asks_first() {
    use crate::app::{Dialog, OutputChange};
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.output_open = true;
    h.app.output_fullscreen = true;
    h.app.set_screens(Some(0), Some(1));
    h.frame(vec![]);
    assert!(h.app.output_on_other_screen());

    // F11 (from either window): only a question, the output stays full screen. (Without a
    // native backend the output window is drawn inside the main one and gets the key first:
    // it is handled on the next frame, as from the real output window.)
    h.press(Key::F11);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::LeaveOutput(OutputChange::Windowed))), "{:?}", h.app.dialog);
    assert!(h.app.output_fullscreen && h.app.output_open);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("dialog.output_leave")), "{:?}", h.texts);
    // cancel: still full screen
    h.app.dialog = None;
    h.frame(vec![]);
    assert!(h.app.output_fullscreen);
    // F5 asks before closing
    h.press(Key::F5);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::LeaveOutput(OutputChange::Close))), "{:?}", h.app.dialog);
    assert!(h.app.output_open);
    h.app.dialog = None;
    // Esc / double click in the output window and its close button ask too
    for (fullscreen, close, change) in
        [(Some(false), false, OutputChange::Windowed), (Some(true), false, OutputChange::Windowed), (None, true, OutputChange::CloseButton)]
    {
        h.app.output_reports(fullscreen, close);
        h.frame(vec![]);
        assert_eq!(h.app.dialog.as_ref().map(|d| format!("{d:?}")), Some(format!("{:?}", Dialog::LeaveOutput(change))));
        assert!(h.app.output_open && h.app.output_fullscreen);
        h.app.dialog = None;
        h.frame(vec![]);
    }
    // confirmed: out of full screen
    h.press(Key::F11);
    h.frame(vec![]);
    let ctx = h.ctx.clone();
    h.app.dialog = None;
    h.app.apply_output_change(OutputChange::Windowed, &ctx);
    assert!(!h.app.output_fullscreen && h.app.output_open);
    // windowed: F11 goes full screen again without a question
    h.press(Key::F11);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert!(h.app.output_fullscreen);

    // one screen: no question
    h.app.set_screens(Some(0), None);
    h.press(Key::F11);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none(), "{:?}", h.app.dialog);
    assert!(!h.app.output_fullscreen);
    h.press(Key::F11);
    h.frame(vec![]);
    assert!(h.app.output_fullscreen);
    h.press(Key::F5);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert!(!h.app.output_open);
    // the close button of a windowed output closes it right away
    h.press(Key::F5);
    h.frame(vec![]);
    h.app.set_screens(Some(0), Some(1));
    h.app.output_fullscreen = false;
    h.app.output_reports(None, true);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none());
    assert!(!h.app.output_open);
}

#[test]
fn ui_pointer_shows_over_a_windowed_output() {
    let mut h = Harness::new();
    h.app.output_open = true;
    h.app.settings.output_always_on_top = true;
    h.app.output_fullscreen = false;
    h.frame(vec![]);
    assert!(!h.app.output_hides_cursor(), "a window shows the pointer");
    h.app.output_fullscreen = true;
    h.frame(vec![]);
    assert!(h.app.output_hides_cursor(), "full screen + always on top hides it");
    h.app.settings.output_always_on_top = false;
    h.frame(vec![]);
    assert!(!h.app.output_hides_cursor());
}

#[test]
fn ui_freeze_keeps_the_output() {
    use crate::app::ItemRef;
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "A".into(), text: "one\n---\ntwo\n---\nthree".into() }));
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(0), 0)));
    let first = h.app.output_scene();
    // "," freezes: the slides go on, the output stays
    h.press(Key::Comma);
    assert!(h.app.frozen.is_some());
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("status.frozen")), "{:?}", h.texts);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(0), 1)));
    assert_eq!(h.app.output_scene(), first);
    assert_ne!(h.app.live, first);
    // blank still blanks a frozen output
    h.press(Key::Period);
    assert_eq!(h.app.output_scene(), Scene::Blank);
    h.press(Key::Period);
    assert_eq!(h.app.output_scene(), first);
    // "," again: the live slide is shown
    h.press(Key::Comma);
    assert!(h.app.frozen.is_none());
    assert_eq!(h.app.output_scene(), h.app.live);
    assert_ne!(h.app.output_scene(), first);
    // a frozen video keeps playing on the output; blanking pauses it; unfreezing sends the live one anew
    h.app.service.items.push(sample_video(100.0));
    h.app.select(ItemRef::Service(1), 0);
    let token = live_video(&h.app).token;
    h.app.toggle_freeze();
    h.app.select(ItemRef::Service(0), 0);
    assert!(matches!(h.app.output_scene(), Scene::Video(v) if v.token == token));
    h.app.toggle_blank();
    assert!(matches!(&h.app.frozen, Some((Scene::Video(v), _)) if v.paused && v.token != token));
    h.app.toggle_blank();
    h.app.select(ItemRef::Service(1), 0);
    let live_token = live_video(&h.app).token;
    h.app.toggle_freeze();
    assert!(matches!(h.app.output_scene(), Scene::Video(v) if v.token != token && v.token != live_token));
}

#[test]
fn ui_video_keys_on_the_service_tab() {
    use crate::app::ItemRef;
    use crate::app::ServiceArea as area;
    use eframe::egui::{Key, pos2};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "A".into(), text: "one\n---\ntwo".into() }));
    h.app.service.items.push(sample_video(100.0));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "B".into(), text: "three".into() }));
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    // no video selected or live: Space does nothing (it is no slide key since 0.2)
    h.press(Key::Space);
    assert_eq!(h.app.sel_item, None);
    assert!(h.app.live_pos.is_none());
    h.app.sel_item = Some(ItemRef::Service(1));
    h.app.sel_slide = 0;
    // a click in the item list (left): the selected video takes Space and the arrows
    h.frame(click_at(pos2(100.0, 450.0)));
    h.frame(vec![]);
    assert_eq!(h.app.service_area, Some(area::List), "click in the item list");
    h.app.sel_item = Some(ItemRef::Service(1));
    h.app.sel_slide = 0;
    // → on a video that is not live does nothing (no jump to the next item)
    h.press(Key::ArrowRight);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    assert!(h.app.live_pos.is_none());
    // Space: the video goes live and plays
    h.press(Key::Space);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 0)));
    assert!(!live_video(&h.app).paused);
    // → / ←: 5 s forward / back, not before the start nor after the end
    h.press(Key::ArrowRight);
    let p = live_video(&h.app).position;
    assert!((5.0..5.5).contains(&p), "{p}");
    h.press(Key::ArrowLeft);
    h.press(Key::ArrowLeft);
    assert_eq!(live_video(&h.app).position, 0.0);
    for _ in 0..30 {
        h.press(Key::ArrowRight);
    }
    assert_eq!(live_video(&h.app).position, 100.0);
    h.press(Key::ArrowLeft);
    assert!((95.0..95.5).contains(&live_video(&h.app).position));
    // Space pauses, Space plays on
    h.press(Key::Space);
    assert!(live_video(&h.app).paused);
    h.press(Key::Space);
    assert!(!live_video(&h.app).paused);
    // the slides panel (middle) works the same
    h.frame(click_at(pos2(700.0, 600.0)));
    assert_eq!(h.app.service_area, Some(area::Slides));
    h.press(Key::Space);
    assert!(live_video(&h.app).paused);
    // the live panel (right): the live video, whatever is selected
    h.frame(click_at(pos2(1300.0, 700.0)));
    assert_eq!(h.app.service_area, Some(area::Live));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.app.sel_slide = 0;
    h.press(Key::Space);
    assert!(!live_video(&h.app).paused);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    // leaving the tab forgets the click (← → are slide keys again)
    h.app.tab = crate::app::Tab::Songs;
    h.frame(vec![]);
    h.app.tab = crate::app::Tab::Service;
    assert_eq!(h.app.service_area, None);
    // a selected text item in the list: → is a slide key again
    h.frame(click_at(pos2(100.0, 450.0)));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.app.sel_slide = 0;
    h.press(Key::ArrowRight);
    assert_eq!(h.app.sel_slide, 1);
    // ...but Space is the live video's, whatever is selected: never the next item
    let paused = live_video(&h.app).paused;
    h.press(Key::Space);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    assert_eq!(h.app.sel_slide, 1);
    assert_eq!(live_video(&h.app).paused, !paused);
    // the video keys are not slide-key conflicts in Settings
    let sc = &h.app.settings.shortcuts;
    let space = crate::shortcuts::KeyBinding::plain(Key::Space);
    assert!(sc.conflicts(&space, crate::shortcuts::Action::VideoPlayPause).is_empty());
    assert!(sc.conflicts(&space, crate::shortcuts::Action::NextSlide).is_empty());
}

#[test]
fn default_shortcuts_have_no_conflicts_and_freeze_is_comma() {
    use crate::shortcuts::{Action, KeyBinding, Shortcuts};
    let sc = Shortcuts::default();
    for a in Action::ALL {
        for b in sc.bindings(*a) {
            assert!(sc.conflicts(&b, *a).is_empty(), "{a:?} {b}: {:?}", sc.conflicts(&b, *a));
        }
    }
    assert_eq!(sc.bindings(Action::Freeze), vec![KeyBinding::plain(eframe::egui::Key::Comma)]);
    assert_eq!(
        KeyBinding::parse(&KeyBinding::plain(eframe::egui::Key::Comma).to_string()),
        Some(KeyBinding::plain(eframe::egui::Key::Comma))
    );
    // a video key on a key that is not a slide key is a real conflict
    let mut v = Shortcuts::default();
    v.map.insert(Action::VideoPlayPause, vec![KeyBinding::plain(eframe::egui::Key::Period)]);
    assert_eq!(v.conflicts(&KeyBinding::plain(eframe::egui::Key::Period), Action::VideoPlayPause), vec![Action::Blank]);
    // a real conflict is still one
    let mut sc = Shortcuts::default();
    sc.map.insert(Action::Freeze, vec![KeyBinding::plain(eframe::egui::Key::Period)]);
    assert_eq!(sc.conflicts(&KeyBinding::plain(eframe::egui::Key::Period), Action::Freeze), vec![Action::Blank]);
}

#[test]
fn ui_service_tab_keys_work_with_a_focused_button() {
    use crate::app::ItemRef;
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "A".into(), text: "one\n---\ntwo".into() }));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.frame(vec![]);
    // Tab focuses a button of the Service tab
    h.press(Key::Tab);
    h.frame(vec![]);
    assert!(h.ctx.memory(|m| m.focused()).is_some(), "a widget has the focus");
    assert!(!h.ctx.text_edit_focused());
    // one-letter shortcuts still work
    h.press(Key::Period);
    assert!(h.app.blank, "Blank with a focused button");
    h.press(Key::Comma);
    assert!(h.app.frozen.is_some(), "Freeze with a focused button");
    h.press(Key::End);
    assert_eq!(h.app.sel_slide, 1, "End with a focused button");
    // ...but not in a text field: the text field gets the keys
    h.app.blank = false;
    h.app.frozen = None;
    let id = eframe::egui::Id::unique("plan_test_text");
    let mut text = String::new();
    let run = |h: &mut Harness, events: Vec<eframe::egui::Event>, text: &mut String| {
        let mut input = eframe::egui::RawInput { events, ..Default::default() };
        input.screen_rect = Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(1400.0, 900.0)));
        input.focused = true;
        let app = &mut h.app;
        let _ = h.ctx.run_ui(input, |ui| {
            app.frame(ui);
            eframe::egui::Area::new(eframe::egui::Id::unique("plan_test_area")).show(ui.ctx(), |ui| {
                let r = ui.add(eframe::egui::TextEdit::singleline(text).id(id));
                r.request_focus();
            });
        });
    };
    run(&mut h, vec![], &mut text);
    run(&mut h, vec![], &mut text);
    assert!(h.ctx.text_edit_focused());
    let mut ev = key(Key::Period, eframe::egui::Modifiers::NONE);
    ev.push(eframe::egui::Event::Text(".".into()));
    run(&mut h, ev, &mut text);
    assert!(!h.app.blank, "typing a '.' is no Blank");
    assert_eq!(text, ".");
    // other tabs: a focused button still takes the plain keys (as before)
    h.app.tab = crate::app::Tab::Bible;
    h.ctx.memory_mut(|m| m.request_focus(eframe::egui::Id::unique("some_button")));
    assert_eq!(crate::shortcuts::KeyFocus::of(&h.ctx, false), crate::shortcuts::KeyFocus::Text);
    assert_eq!(crate::shortcuts::KeyFocus::of(&h.ctx, true), crate::shortcuts::KeyFocus::Widget);
}

// ---------------------------------------------------------------------------
// 0.2.0: overlay pictures, video keys, F2, Esc, desktop guard, CLI, MCP

/// A window tall enough to show the whole Settings tab.
fn tall() -> eframe::egui::RawInput {
    let size = eframe::egui::vec2(1400.0, 12000.0);
    eframe::egui::RawInput { screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, size)), ..Default::default() }
}

fn png_bytes(alpha: u8) -> Vec<u8> {
    let mut img = image::RgbaImage::from_pixel(4, 3, image::Rgba([200, 10, 10, 255]));
    img.put_pixel(0, 0, image::Rgba([0, 0, 0, alpha]));
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

#[test]
fn transparent_pictures_are_overlays() {
    use crate::render::paints_black_behind;
    // a picture with transparent pixels: transparent background, its alpha kept
    let d = formats::full_screen_image("logo", "logo.png".into(), &png_bytes(0));
    assert_eq!(d.doc.background, Rgba::TRANSPARENT);
    assert!(matches!(d.doc.objects[0].kind, ObjectKind::Image { opacity, .. } if opacity == 1.0));
    // half transparent counts too; an opaque picture stays on black
    assert_eq!(formats::full_screen_image("x", "x.png".into(), &png_bytes(128)).doc.background, Rgba::TRANSPARENT);
    assert_eq!(formats::full_screen_image("x", "x.png".into(), &png_bytes(255)).doc.background, Rgba::BLACK);
    // the output paints black behind everything except a see-through slide on a transparent output
    let clear = Scene::Canvas(d.doc.clone());
    assert!(!paints_black_behind(true, &clear));
    assert!(paints_black_behind(false, &clear));
    let black = Scene::Canvas(formats::full_screen_image("x", "x.png".into(), &png_bytes(255)).doc);
    assert!(paints_black_behind(true, &black));
    assert!(paints_black_behind(true, &Scene::Blank));
    // the windows are created transparent only when asked for, also the --cli output
    assert_eq!(crate::main_viewport(false, true).transparent, Some(true));
    assert_eq!(crate::main_viewport(true, true).transparent, Some(true));
    assert_eq!(crate::main_viewport(false, false).transparent, Some(false));
}

#[test]
fn ui_transparent_output_clears_to_nothing() {
    let mut h = Harness::new();
    let visuals = eframe::egui::Visuals::dark();
    assert_eq!(eframe::App::clear_color(&h.app, &visuals)[3], 1.0, "an ordinary program window is opaque");
    assert_eq!(h.app.output_viewport("o").transparent, Some(false));
    let settings =
        crate::settings::Settings { network_enabled: false, language: "en".into(), output_transparent: true, ..Default::default() };
    h.app = crate::app::App::with_settings(&h.ctx, settings);
    assert_eq!(eframe::App::clear_color(&h.app, &visuals), [0.0; 4]);
    assert_eq!(h.app.output_viewport("o").transparent, Some(true), "the output window itself is transparent too");
    h.frame(vec![]);
}

#[test]
fn space_is_no_slide_key_and_missing_actions_get_their_keys() {
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::Key;
    let d = crate::shortcuts::Shortcuts::default();
    assert!(!d.bindings(Action::NextSlide).contains(&KeyBinding::plain(Key::Space)));
    assert_eq!(d.bindings(Action::VideoPlayPause), vec![KeyBinding::plain(Key::Space)]);
    assert_eq!(d.bindings(Action::RenameItem), vec![KeyBinding::plain(Key::F2)]);
    // keys the user chose stay as they are (also ones that were defaults once: no old
    // versions to upgrade from)
    let mut own: crate::settings::Settings = serde_json::from_str(r#"{"shortcuts":{"Freeze":["F8"],"NextSlide":["Space"]}}"#).unwrap();
    own.upgrade_shortcuts();
    assert_eq!(own.shortcuts.bindings(Action::Freeze), vec![KeyBinding::plain(Key::F8)]);
    assert_eq!(own.shortcuts.bindings(Action::NextSlide), vec![KeyBinding::plain(Key::Space)]);
    // new actions get their keys
    assert_eq!(own.shortcuts.bindings(Action::RenameItem), vec![KeyBinding::plain(Key::F2)]);
}

#[test]
fn ui_space_on_a_focused_service_row_plays_the_video() {
    use crate::app::ItemRef;
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "A".into(), text: "one\n---\ntwo".into() }));
    h.app.service.items.push(sample_video(100.0));
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    // a selected video that is not live: Space shows it live, playing (no click needed)
    h.app.sel_item = Some(ItemRef::Service(1));
    h.press(Key::Space);
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 0)));
    assert!(!live_video(&h.app).paused);
    // the keyboard focus on a row of the item list (Tab): Space pauses / plays, the selection stays
    h.app.sel_item = Some(ItemRef::Service(0));
    h.frame(vec![]);
    let row = h.app.service_row_id_for_test(0).expect("row id");
    h.ctx.memory_mut(|m| m.request_focus(row));
    h.frame(vec![]);
    assert!(h.ctx.memory(|m| m.has_focus(row)));
    h.press(Key::Space);
    assert!(live_video(&h.app).paused, "Space on a focused row pauses the live video");
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    assert_eq!(h.app.sel_slide, 0);
    h.press(Key::Space);
    assert!(!live_video(&h.app).paused);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)), "Space never moves to another item");
}

#[test]
fn ui_f2_renames_the_selected_item() {
    use crate::app::{Dialog, ItemRef};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "Announcements".into(), text: "x".into() }));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.frame(vec![]);
    h.press(Key::F2);
    assert!(matches!(h.app.dialog, Some(Dialog::RenameItem(0))), "{:?}", h.app.dialog);
    assert_eq!(h.app.rename_text, "Announcements");
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("service.rename")), "{:?}", h.texts);
    // Esc cancels
    h.press(Key::Escape);
    assert!(h.app.dialog.is_none());
    assert_eq!(h.app.service.items[0].title(), "Announcements");
    assert!(!h.app.service_dirty);
    // typed name + Enter
    h.press(Key::F2);
    h.frame(vec![]);
    h.frame(key(Key::A, Modifiers::COMMAND));
    let mut ev = vec![eframe::egui::Event::Text("Notices".into())];
    ev.extend(key(Key::Enter, Modifiers::NONE));
    h.frame(ev);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none(), "{:?}", h.app.dialog);
    assert_eq!(h.app.service.items[0].title(), "Notices");
    assert_eq!(h.app.service.items[0].own_title(), "Announcements");
    assert!(h.app.service_dirty);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t.contains("Notices")), "the list shows the new name");
    // the name is kept in the service file; old files without it load
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/renamed.ohsvc");
    formats::save_service(&path, &h.app.service).unwrap();
    assert_eq!(formats::load_service(&path).unwrap().items[0].title(), "Notices");
    let _ = std::fs::remove_file(&path);
    let old: ServiceItem = serde_json::from_str(r#"{"id":"x","kind":{"Text":{"title":"T","text":""}}}"#).unwrap();
    assert_eq!(old.title(), "T");
    // an empty name is the own title again
    assert!(h.app.rename_item(0, "  "));
    assert_eq!(h.app.service.items[0].title(), "Announcements");
    assert!(h.app.service.items[0].name.is_empty());
    // F2 without a selected item does nothing; the key is listed in Settings
    h.app.sel_item = None;
    h.press(Key::F2);
    assert!(h.app.dialog.is_none());
    h.app.tab = crate::app::Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::Marks;
    h.frame_with(tall());
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("action.RenameItem")));
    assert!(h.texts.iter().any(|t| t.starts_with("F2")), "{:?}", h.texts.iter().filter(|t| t.contains('F')).collect::<Vec<_>>());
}

#[test]
fn ui_shift_tab_moves_the_focus_back() {
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "A".into(), text: "one".into() }));
    h.frame(vec![]);
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.press(Key::Tab);
        h.frame(vec![]);
        seen.push(h.ctx.memory(|m| m.focused()).expect("focused"));
    }
    assert!(seen.windows(2).all(|w| w[0] != w[1]), "Tab moves on: {seen:?}");
    h.frame(key(Key::Tab, Modifiers::SHIFT));
    h.frame(vec![]);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(seen[2]), "Shift+Tab goes back to the widget before");
    h.frame(key(Key::Tab, Modifiers::SHIFT));
    h.frame(vec![]);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(seen[1]));
}

#[test]
fn ui_esc_in_the_output_cancels_the_question_and_lost_fullscreen_comes_back() {
    use crate::app::{Dialog, OutputChange};
    let mut h = Harness::new();
    h.app.output_open = true;
    h.app.output_fullscreen = true;
    h.app.set_screens(Some(0), Some(1));
    h.frame(vec![]);
    // the Esc key itself (the output window is drawn inside the main one without a native
    // backend; the main window alone does nothing with Esc without a dialog): it asks first
    h.press(eframe::egui::Key::Escape);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::LeaveOutput(OutputChange::Windowed))), "{:?}", h.app.dialog);
    h.app.dialog = None;
    h.frame(vec![]);
    // Esc in the output asks first...
    h.app.output_reports(Some(false), false);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::LeaveOutput(OutputChange::Windowed))));
    // ...and Esc in the output again (it still has the keyboard) is Cancel
    h.app.output_reports(Some(false), false);
    h.frame(vec![]);
    assert!(h.app.dialog.is_none(), "{:?}", h.app.dialog);
    assert!(h.app.output_fullscreen && h.app.output_open);
    // an other dialog is not answered by it
    h.app.dialog = Some(Dialog::Message("x".into()));
    h.app.output_reports(Some(false), false);
    h.frame(vec![]);
    assert!(matches!(h.app.dialog, Some(Dialog::Message(_))));
    h.app.dialog = None;
    h.frame(vec![]);

    // the desktop takes the output out of full screen: it is put back, with a warning
    h.app.output_placing_done();
    let lost = |h: &mut Harness| {
        let mut input = eframe::egui::RawInput::default();
        let v = input.viewports.entry(eframe::egui::ViewportId::ROOT).or_default();
        v.fullscreen = Some(false);
        h.frame_with(input);
    };
    lost(&mut h);
    assert!(!h.app.output_placing(), "not at once (a short state while it is being placed)");
    std::thread::sleep(std::time::Duration::from_millis(450));
    lost(&mut h);
    assert!(h.app.output_placing(), "put back into full screen");
    h.frame(vec![]);
    let status = h.app.status.as_ref().map(|(s, _)| s.clone()).unwrap_or_default();
    assert_eq!(status, crate::i18n::t("output.fullscreen_restored"));
    // a windowed output (or one on the program's screen) is left alone
    h.app.output_placing_done();
    h.app.set_screens(Some(0), Some(0));
    h.frame(vec![]);
    lost(&mut h);
    std::thread::sleep(std::time::Duration::from_millis(450));
    lost(&mut h);
    assert!(!h.app.output_placing());
}

// the desktop guard's commands, recorded instead of run
static GUARD_LOG: std::sync::Mutex<Vec<Vec<String>>> = std::sync::Mutex::new(Vec::new());
static GUARD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn guard_run(cmd: &[String]) -> Option<String> {
    GUARD_LOG.lock().unwrap().push(cmd.to_vec());
    match cmd.get(1).map(String::as_str) {
        Some("get") => Some("'Super_L'".into()),
        _ if cmd[0] == "kreadconfig6" => Some(String::new()),
        _ => Some(String::new()),
    }
}

/// The desktop's value, as a desktop that turns the key off but then fails to put it back
/// (dbus gone at logout, …).
static GUARD_VALUE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn guard_fail_write(cmd: &[String]) -> Option<String> {
    GUARD_LOG.lock().unwrap().push(cmd.to_vec());
    let mut v = GUARD_VALUE.lock().unwrap();
    match cmd.get(1).map(String::as_str) {
        Some("get") => Some(v.clone()),
        Some("set") if cmd.last().map(String::as_str) == Some("''") => {
            *v = "''".into();
            Some(String::new())
        }
        _ => None,
    }
}

fn guard_fail_read(cmd: &[String]) -> Option<String> {
    GUARD_LOG.lock().unwrap().push(cmd.to_vec());
    None
}

#[test]
fn desktop_guard_turns_keys_off_and_back_on() {
    use crate::desktop_guard::{Desktop, Guard, settings_for};
    let _l = GUARD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    test_home();
    assert_eq!(Desktop::from_xdg("ubuntu:GNOME"), Desktop::Gnome);
    assert_eq!(Desktop::from_xdg("GNOME"), Desktop::Gnome);
    assert_eq!(Desktop::from_xdg("X-Cinnamon"), Desktop::Cinnamon);
    assert_eq!(Desktop::from_xdg("KDE"), Desktop::Plasma);
    assert_eq!(Desktop::from_xdg("Hyprland"), Desktop::Hyprland);
    assert_eq!(Desktop::from_xdg("XFCE"), Desktop::Other);
    assert_eq!(Desktop::from_xdg(""), Desktop::Other);
    assert!(settings_for(Desktop::Hyprland).is_empty() && settings_for(Desktop::Other).is_empty());
    assert_eq!(settings_for(Desktop::Cinnamon)[0].write_cmd("''"), ["gsettings", "set", "org.cinnamon.muffin", "overlay-key", "''"]);

    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/guard-test.json");
    let _ = std::fs::remove_file(&file);
    GUARD_LOG.lock().unwrap().clear();
    // GNOME: saved, turned off, put back
    let mut g = Guard::new(Desktop::Gnome, guard_run, file.clone());
    g.set(true);
    assert!(g.engaged() && file.exists());
    assert_eq!(
        GUARD_LOG.lock().unwrap().clone(),
        vec![
            vec!["gsettings".to_string(), "get".into(), "org.gnome.mutter".into(), "overlay-key".into()],
            vec!["gsettings".to_string(), "set".into(), "org.gnome.mutter".into(), "overlay-key".into(), "''".into()],
        ]
    );
    GUARD_LOG.lock().unwrap().clear();
    g.set(true);
    assert!(GUARD_LOG.lock().unwrap().is_empty(), "engaged once");
    g.set(false);
    assert_eq!(
        GUARD_LOG.lock().unwrap().clone(),
        vec![vec!["gsettings".to_string(), "set".into(), "org.gnome.mutter".into(), "overlay-key".into(), "'Super_L'".into()]]
    );
    assert!(!file.exists());
    // a crash while engaged: the next start puts it back
    g.set(true);
    std::mem::forget(g);
    GUARD_LOG.lock().unwrap().clear();
    let g2 = Guard::new(Desktop::Gnome, guard_run, file.clone());
    assert_eq!(GUARD_LOG.lock().unwrap().last().unwrap().last().unwrap(), "'Super_L'");
    assert!(!file.exists() && !g2.engaged());
    drop(g2);
    // Plasma: not set before -> removed again, kwin reloads
    GUARD_LOG.lock().unwrap().clear();
    let mut p = Guard::new(Desktop::Plasma, guard_run, file.clone());
    p.set(true);
    p.set(false);
    let log = GUARD_LOG.lock().unwrap().clone();
    assert_eq!(log[0][0], "kreadconfig6");
    assert_eq!(log[1].last().unwrap(), "", "Meta set to nothing");
    assert!(log[2].iter().any(|a| a == "org.kde.KWin.reconfigure"));
    assert!(log[3].iter().any(|a| a == "--delete"), "{log:?}");
    assert!(log[4].iter().any(|a| a == "org.kde.KWin.reconfigure"));
    drop(p);
    // a setting that cannot be read is never changed (it could not be put back)
    GUARD_LOG.lock().unwrap().clear();
    let mut f = Guard::new(Desktop::Gnome, guard_fail_read, file.clone());
    f.set(true);
    assert_eq!(GUARD_LOG.lock().unwrap().len(), 1, "only the read");
    assert!(!file.exists());
    f.set(false);
    // putting back fails: the saved value is kept and put back by the next try, and a new
    // engage never saves over it
    *GUARD_VALUE.lock().unwrap() = "'Super_L'".into();
    let mut w = Guard::new(Desktop::Gnome, guard_fail_write, file.clone());
    w.set(true);
    w.set(false);
    assert!(file.exists(), "kept while not put back");
    w.set(true);
    w.set(false);
    std::mem::forget(w);
    let saved: crate::desktop_guard::Saved = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.values, vec![Some("'Super_L'".to_string())], "the user's value, not ours");
    GUARD_LOG.lock().unwrap().clear();
    let ok = Guard::new(Desktop::Gnome, guard_run, file.clone());
    assert!(!file.exists());
    assert_eq!(GUARD_LOG.lock().unwrap().last().unwrap().last().unwrap(), "'Super_L'");
    drop(ok);
    // Hyprland: nothing is run
    GUARD_LOG.lock().unwrap().clear();
    let mut h = Guard::new(Desktop::Hyprland, guard_run, file.clone());
    h.set(true);
    h.set(false);
    assert!(GUARD_LOG.lock().unwrap().is_empty());
}

#[test]
fn ui_desktop_guard_follows_the_output() {
    // a crashed run left the desktop's keys off: the start puts them back
    test_home();
    let file = crate::storage::paths().config.join("desktop-guard.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"desktop":"Gnome","values":["'Super_L'"],"changed":[true]}"#).unwrap();
    let mut h = Harness::new();
    assert!(!file.exists(), "put back at the start");
    h.app.output_open = true;
    h.app.output_fullscreen = true;
    h.app.set_screens(Some(0), Some(1));
    h.frame(vec![]);
    assert!(h.app.desktop_guard_engaged(), "full screen on another screen");
    let ctx = h.ctx.clone();
    h.app.apply_output_change(crate::app::OutputChange::Windowed, &ctx);
    h.frame(vec![]);
    assert!(!h.app.desktop_guard_engaged());
    h.app.output_fullscreen = true;
    h.app.settings.guard_desktop_keys = false;
    h.frame(vec![]);
    assert!(!h.app.desktop_guard_engaged(), "off in the settings");
}

#[test]
fn cli_options_and_help() {
    use crate::cli::{Options, Parsed, parse};
    let a = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let Ok(Parsed::Run(o)) = parse(&a("--cli --service servicefile --service-item video.mp4 --playback-control=play-loop")) else {
        panic!()
    };
    assert_eq!(
        o,
        Options {
            cli: true,
            service: Some("servicefile".into()),
            service_item: Some("video.mp4".into()),
            playback_control: Some("play-loop".into()),
            ..Default::default()
        }
    );
    let names: Vec<String> = o.startup_commands().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["open-service", "select-item", "go-live", "playback-control"]);
    assert_eq!(parse(&a("--help")), Ok(Parsed::Help));
    assert_eq!(parse(&a("-h")), Ok(Parsed::Help));
    assert_eq!(parse(&a("--version")), Ok(Parsed::Version));
    assert_eq!(parse(&[]), Ok(Parsed::Run(Options::default())));
    assert!(parse(&a("--bogus")).is_err());
    let Ok(Parsed::Run(o)) = parse(&a("sunday.ohsvc")) else { panic!() };
    assert_eq!(o.service, Some("sunday.ohsvc".into()));
    assert!(parse(&a("a.ohsvc b.ohsvc")).is_err(), "one service at a time");
    assert!(parse(&a("--playback-control dance")).is_err());
    assert!(parse(&a("--service")).is_err());
    assert!(parse(&a("--slide 2")).is_err(), "needs --service-item");
    assert!(parse(&a("--command nonsense")).is_err());
    let Ok(Parsed::Run(o)) = parse(&a("--windowed --mcp-port 4000 --live-mode off --service-item 2 --slide 3")) else { panic!() };
    assert!(o.windowed && o.mcp && o.mcp_port == Some(4000) && o.live_mode == Some(false) && o.slide == Some(3));
    assert!(parse(&a("--mcp-port 0")).is_err());
    let help = crate::cli::help();
    assert!(help.contains("0.3.1"));
    for opt in [
        "--cli",
        "--service",
        "--service-item",
        "--slide",
        "--playback-control",
        "--live-mode",
        "--windowed",
        "--command",
        "--mcp",
        "--mcp-port",
        "--help",
        "--version",
    ] {
        assert!(help.contains(opt), "{opt}");
    }
    for c in crate::remote::COMMANDS {
        assert!(help.contains(c.name), "{}", c.name);
    }
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.3.1");
    let readme = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    assert!(readme.contains("Current version: **0.3.1**"));
}

#[test]
fn command_lines_are_parsed() {
    use crate::remote::parse_line;
    use serde_json::json;
    let (n, a) = parse_line("select-item 3").unwrap();
    assert_eq!((n.as_str(), a.get("item")), ("select-item", Some(&json!("3"))));
    let (_, a) = parse_line("alert The owner of car 1AB 2345").unwrap();
    assert_eq!(a["text"], json!("The owner of car 1AB 2345"));
    let (_, a) = parse_line(r#"add-text "Good morning" Welcome everybody"#).unwrap();
    assert_eq!((a["title"].clone(), a["text"].clone()), (json!("Good morning"), json!("Welcome everybody")));
    let (_, a) = parse_line("playback-control seek seconds=90").unwrap();
    assert_eq!(a["seconds"], json!(90.0));
    let (_, a) = parse_line("playback-control seek 30.5").unwrap();
    assert_eq!(a["seconds"], json!(30.5));
    let (_, a) = parse_line("bible search John 3:16").unwrap();
    assert_eq!(a["query"], json!("John 3:16"));
    let (_, a) = parse_line("bible search bible=KJV John 3:16").unwrap();
    assert_eq!((a["bible"].clone(), a["query"].clone()), (json!("KJV"), json!("John 3:16")));
    let (_, a) = parse_line("open-service 'my file.ohsvc' true").unwrap();
    assert_eq!((a["file"].clone(), a["discard"].clone()), (json!("my file.ohsvc"), json!(true)));
    assert!(parse_line("select-slide two").is_err());
    assert!(parse_line("blank maybe").is_err());
    assert!(parse_line("select-item").is_err(), "a required argument");
    assert!(parse_line("next-slide 1").is_err(), "too many");
    assert!(parse_line("fly").is_err());
    assert!(parse_line("alert \"open").is_err());
    // the designer is not controlled from outside
    assert!(crate::remote::COMMANDS.iter().all(|c| !c.name.contains("design") || c.name == "add-design" || c.name == "list-designs"));
}

/// Runs `line` as the command line / MCP would.
fn cmd(h: &mut Harness, line: &str) -> Result<String, String> {
    let (name, args) = crate::remote::parse_line(line)?;
    let ctx = h.ctx.clone();
    let out = h.app.run_command(&name, &args, &ctx);
    h.frame(vec![]);
    out
}

#[test]
fn ui_every_command_works() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/commands");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // song-item below saves the song in the library: one left by an earlier run goes first
    let old: Vec<String> = h.app.lib.songs.iter().filter(|s| s.title == "Command song").map(|s| s.id.clone()).collect();
    for id in old {
        h.app.lib.delete_song(&id).unwrap();
    }
    let mut song = sample_song();
    song.title = "Command song".into();
    h.app.lib.songs.push(song);
    h.app.lib.designs.push(formats::full_screen_image("Command design", "x.png".into(), &png_bytes(255)));
    let mut done = std::collections::BTreeSet::new();
    let mut run = |h: &mut Harness, line: &str| -> Result<String, String> {
        done.insert(line.split_whitespace().next().unwrap().to_string());
        cmd(h, line)
    };
    run(&mut h, "live-mode off").unwrap();
    assert!(!h.app.settings.live_follows_selection);
    run(&mut h, "new-service").unwrap();
    run(&mut h, "add-text Welcome \"one\n---\ntwo\"").unwrap();
    run(&mut h, "add-song command").unwrap();
    assert!(run(&mut h, "add-song nothing-like-this").is_err());
    run(&mut h, "add-design \"Command design\"").unwrap();
    assert!(run(&mut h, "add-design nope").is_err());
    let img = dir.join("over.png");
    std::fs::write(&img, png_bytes(0)).unwrap();
    run(&mut h, &format!("add-image '{}'", img.display())).unwrap();
    assert!(run(&mut h, "add-image /no/such/picture.png").is_err());
    assert!(run(&mut h, "add-video /no/such/video.mp4").is_err());
    assert_eq!(h.app.service.items.len(), 4);
    assert!(run(&mut h, "new-service").is_err(), "unsaved changes");
    let list = run(&mut h, "list-items").unwrap();
    assert!(list.contains("Welcome") && list.contains("Command song"), "{list}");
    // song-item: the song's rows as in the Service tab (0.3.1)
    assert!(run(&mut h, "song-item").is_err(), "the selected item (Welcome) is no song");
    run(&mut h, "select-item \"Command song\"").unwrap();
    let rows = run(&mut h, "song-item").unwrap();
    assert!(rows.contains("1. V1: verse one") && rows.contains("4. B: bridge"), "{rows}");
    run(&mut h, "song-item row=2 new chorus text").unwrap();
    let song_id = match &h.app.service.items[1].kind {
        ItemKind::Song(s) => {
            assert_eq!(s.parts[1].text, "new chorus text");
            s.id.clone()
        }
        k => panic!("{k:?}"),
    };
    let lib_song = h.app.lib.songs.iter().find(|s| s.id == song_id).unwrap();
    assert_eq!(lib_song.parts[1].text, "new chorus text", "the library song changes too");
    run(&mut h, "song-item add=C").unwrap();
    let ItemKind::Song(s) = &h.app.service.items[1].kind else { panic!() };
    assert_eq!((s.parts.len(), s.parts[4].code()), (5, "C2".to_string()));
    assert!(run(&mut h, "song-item row=9 x").is_err());
    assert!(run(&mut h, "song-item row=1 column=2 x").is_err(), "one column: no second one");
    assert!(run(&mut h, "song-item add=Q").is_err());
    assert!(run(&mut h, "song-item some text").is_err(), "text needs a row");
    // select a cell as a click does, copy its text, start editing it
    run(&mut h, "song-item select=true row=2 column=1").unwrap();
    assert_eq!(h.app.service_cell, Some((1, 0)));
    assert!(run(&mut h, "song-item copy=true").unwrap().contains("new chorus text"));
    assert!(run(&mut h, "song-item copy=true row=1").unwrap().contains("verse one"));
    run(&mut h, "song-item edit=true").unwrap();
    assert!(h.app.service_cell_editing);
    assert!(run(&mut h, "song-item select=true row=9").is_err());
    for p in ["select", "copy", "edit"] {
        assert!(crate::remote::spec("song-item").unwrap().params.iter().any(|x| x.name == p), "{p}");
    }
    // open in the Songs tab with unsaved changes: read-only here
    h.app.songs.song = h.app.lib.songs.iter().find(|s| s.id == song_id).unwrap().clone();
    h.app.songs.dirty = true;
    let err = run(&mut h, "song-item row=1 changed").unwrap_err();
    assert!(err.contains("unsaved changes in the Songs tab"), "{err}");
    assert!(run(&mut h, "song-item").unwrap().contains("read-only"));
    h.app.songs.dirty = false;
    run(&mut h, "song-item row=1 changed").unwrap();
    assert_eq!(h.app.songs.song.parts[0].text, "changed", "the Songs tab shows it unchanged: it follows");
    // a song that is not in the library is read-only too
    let saved = h.app.lib.songs.clone();
    h.app.lib.songs.retain(|s| s.id != song_id);
    let err = run(&mut h, "song-item add=V").unwrap_err();
    assert!(err.contains("not saved in the library"), "{err}");
    h.app.lib.songs = saved;
    run(&mut h, "select-item Welcome").unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)));
    run(&mut h, "select-item 2").unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    assert!(run(&mut h, "select-item 99").is_err());
    let slides = run(&mut h, "list-slides").unwrap();
    assert!(slides.lines().count() >= 6, "{slides}");
    run(&mut h, "select-slide 2").unwrap();
    assert_eq!(h.app.sel_slide, 1);
    assert!(run(&mut h, "select-slide 99").is_err());
    run(&mut h, "go-live").unwrap();
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 1)));
    run(&mut h, "next-slide").unwrap();
    assert_eq!(h.app.sel_slide, 2);
    run(&mut h, "prev-slide").unwrap();
    assert_eq!(h.app.sel_slide, 1);
    run(&mut h, "last-slide").unwrap();
    run(&mut h, "first-slide").unwrap();
    assert_eq!(h.app.sel_slide, 0);
    run(&mut h, "next-item").unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(2)));
    run(&mut h, "prev-item").unwrap();
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    run(&mut h, "rename-item Opening song").unwrap();
    assert_eq!(h.app.service.items[1].title(), "Opening song");
    run(&mut h, "select-item opening").unwrap();
    run(&mut h, "move-up").unwrap();
    assert_eq!(h.app.service.items[0].title(), "Opening song");
    run(&mut h, "move-down").unwrap();
    // edit-item: the selected song opens in the Songs tab
    run(&mut h, "edit-item").unwrap();
    assert_eq!(h.app.tab, crate::app::Tab::Songs);
    run(&mut h, "show-tab service").unwrap();
    run(&mut h, "duplicate-item").unwrap();
    assert_eq!(h.app.service.items.len(), 5);
    run(&mut h, "remove-item").unwrap();
    assert_eq!(h.app.service.items.len(), 4);
    run(&mut h, "blank on").unwrap();
    assert!(h.app.blank);
    run(&mut h, "blank on").unwrap();
    assert!(h.app.blank, "on stays on");
    run(&mut h, "blank").unwrap();
    assert!(!h.app.blank, "toggle");
    run(&mut h, "freeze on").unwrap();
    assert!(h.app.frozen.is_some());
    run(&mut h, "freeze off").unwrap();
    assert!(h.app.frozen.is_none());
    assert!(run(&mut h, "playback-control play").is_err(), "no video");
    run(&mut h, "output open").unwrap();
    assert!(h.app.output_open);
    run(&mut h, "output fullscreen").unwrap();
    assert!(h.app.output_fullscreen);
    run(&mut h, "output windowed").unwrap();
    assert!(!h.app.output_fullscreen && h.app.output_open);
    run(&mut h, "output close").unwrap();
    assert!(!h.app.output_open);
    run(&mut h, "alert Hello there").unwrap();
    assert_eq!(h.app.alert.as_ref().map(|(a, _)| a.text.as_str()), Some("Hello there"));
    run(&mut h, "stop-alert").unwrap();
    assert!(h.app.alert.is_none());
    run(&mut h, "show-tab songs").unwrap();
    assert_eq!(h.app.tab, crate::app::Tab::Songs);
    run(&mut h, "show-tab service").unwrap();
    assert!(run(&mut h, "list-songs comm").unwrap().contains("Command song"));
    assert!(run(&mut h, "list-designs").unwrap().contains("Command design"));
    run(&mut h, "list-bibles").unwrap();
    // import-bible: a file that is not there (the import itself: its own test)
    assert!(run(&mut h, "import-bible /no/such/bible.xml").is_err());
    // a bible
    let b = test_bible("CmdBible", &["In the beginning God created the heaven and the earth.", "And the earth was without form."]);
    let bid = b.meta.id.clone();
    h.app.bible.bibles.push(b.meta.clone());
    h.app.bible.current = Some(b);
    let found = run(&mut h, "bible search Genesis 1:1").unwrap();
    assert!(found.contains("In the beginning"), "{found}");
    run(&mut h, "bible show").unwrap();
    assert_eq!(h.app.live_pos.map(|(r, _)| r), Some(ItemRef::Quick));
    let n = h.app.service.items.len();
    run(&mut h, &format!("bible add bible={bid} Genesis 1:2")).unwrap();
    assert_eq!(h.app.service.items.len(), n + 1);
    // add-whole: the whole bible (removed again, the counts below stay)
    assert!(run(&mut h, "bible add-whole").unwrap().contains(&crate::i18n::t("bible.whole_bible")));
    assert!(matches!(&h.app.service.items[n + 1].kind, ItemKind::Bible(p) if p.whole));
    h.app.service.items.truncate(n + 1);
    // add-to-service: the open tab's "Add to service" (Ctrl+Enter)
    assert!(run(&mut h, "add-to-service tab=bible").unwrap().contains("Genesis"));
    assert_eq!((h.app.tab, h.app.service.items.len()), (crate::app::Tab::Bible, n + 2));
    assert!(h.app.quick.is_some(), "the quick passage of bible show");
    run(&mut h, "add-to-service tab=service").unwrap();
    assert_eq!((h.app.service.items.len(), h.app.quick.is_none()), (n + 3, true), "the quick passage is added");
    assert!(run(&mut h, "add-to-service").is_err(), "no quick passage any more");
    h.app.tab = crate::app::Tab::Settings;
    assert!(run(&mut h, "add-to-service").is_err(), "nothing to add in Settings");
    assert!(run(&mut h, "add-to-service tab=settings").is_err(), "not a tab with Add to service");
    h.app.service.items.truncate(n + 1);
    assert!(run(&mut h, "bible search bible=nosuchbible x").is_err());
    assert!(run(&mut h, "list-bible-books").unwrap().contains("Genesis"));
    run(&mut h, "set-background service clear=true").unwrap();
    let status = run(&mut h, "status").unwrap();
    assert!(status.contains("live:") && status.contains("output window: closed"), "{status}");
    let settings = run(&mut h, "get-settings").unwrap();
    assert!(settings.contains("\"mcp_port\""));
    run(&mut h, "set-setting verses_per_slide 3").unwrap();
    assert_eq!(h.app.settings.verses_per_slide, 3);
    run(&mut h, "set-setting clock.show true").unwrap();
    assert!(h.app.settings.clock.show);
    run(&mut h, "set-setting language '\"cs\"'").unwrap();
    assert_eq!(crate::i18n::current_language(), "cs");
    run(&mut h, "set-setting language '\"en\"'").unwrap();
    assert!(run(&mut h, "set-setting nonsense 1").is_err());
    assert!(run(&mut h, "set-setting verses_per_slide '\"many\"'").is_err());
    assert_eq!(h.app.settings.verses_per_slide, 3, "a bad value changes nothing");
    // save, open again
    let file = dir.join("cmd.ohsvc");
    assert!(run(&mut h, "save-service").is_err(), "a new service needs a file name");
    run(&mut h, &format!("save-service-as '{}'", file.display())).unwrap();
    assert!(file.exists() && !h.app.service_dirty);
    assert!(run(&mut h, &format!("save-service-as '{}'", file.display())).is_ok(), "its own file");
    run(&mut h, "add-text Extra").unwrap();
    run(&mut h, "save-service").unwrap();
    assert!(!h.app.service_dirty);
    run(&mut h, "new-service").unwrap();
    assert!(h.app.service.items.is_empty());
    run(&mut h, &format!("open-service '{}'", file.display())).unwrap();
    assert_eq!(h.app.service.items.len(), 6);
    assert!(run(&mut h, "open-service /no/such.ohsvc").is_err());
    run(&mut h, "add-text More").unwrap();
    assert!(run(&mut h, &format!("open-service '{}'", file.display())).is_err(), "unsaved");
    run(&mut h, &format!("open-service '{}' discard=true", file.display())).unwrap();
    run(&mut h, "new-service discard=true").unwrap();
    run(&mut h, &format!("save-service-as '{}'", dir.join("over.png").display())).unwrap();
    assert!(dir.join("over.ohsvc").exists(), "saved as .ohsvc");
    // every command was run here, or in the video test below
    for c in crate::remote::COMMANDS {
        // (bible-item: in bible_item_controls, with bibles of two languages)
        assert!(done.contains(c.name) || ["playback-control", "add-video", "bible-item"].contains(&c.name), "{} untested", c.name);
    }
    assert!(h.app.run_command("fly", &Default::default(), &h.ctx.clone()).is_err());
    // a question open for the operator: commands that change things wait for it; an error
    // message the operator has open is not taken for a command's error
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "Q".into(), text: String::new() }));
    h.app.sel_item = Some(ItemRef::Service(0));
    h.app.open_rename_dialog();
    assert!(cmd(&mut h, "remove-item").unwrap_err().contains("dialog"));
    assert_eq!(h.app.service.items.len(), 1);
    assert!(cmd(&mut h, "status").is_ok());
    h.app.dialog = Some(crate::app::Dialog::Message("the operator's".into()));
    assert!(cmd(&mut h, "list-items").is_ok());
    assert!(matches!(h.app.dialog, Some(crate::app::Dialog::Message(_))));
    h.app.dialog = None;
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ui_cli_plan_plays_the_video_looped() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/cli-plan");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("service.ohsvc");
    let mut video = sample_video(120.0);
    if let ItemKind::Video(v) = &mut video.kind {
        v.title = "video".into();
        v.media = "video.mp4".into();
    }
    let service = Service {
        items: vec![ServiceItem::new(ItemKind::Text { title: "Welcome".into(), text: "hi".into() }), video],
        ..Default::default()
    };
    formats::save_service(&file, &service).unwrap();
    let args: Vec<String> = ["--cli", "--service", &file.to_string_lossy(), "--service-item", "video.mp4", "--playback-control=play-loop"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let Ok(crate::cli::Parsed::Run(o)) = crate::cli::parse(&args) else { panic!() };
    h.app.cli = true;
    h.app.output_open = true;
    h.app.startup_commands = o.startup_commands();
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.startup_commands.is_empty());
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    assert_eq!(h.app.live_pos, Some((ItemRef::Service(1), 0)));
    let v = live_video(&h.app);
    assert!(v.looped && !v.paused, "{v:?}");
    // the item's Loop switch follows
    assert!(matches!(&h.app.service.items[1].kind, ItemKind::Video(v) if v.looped));
    // --cli shows only the output: no menus, no tabs
    assert!(!h.texts.iter().any(|t| t == &crate::i18n::t("menu.file") || t == &crate::i18n::t("tab.service")), "{:?}", h.texts);
    // the other playback controls
    for (line, check) in [
        ("playback-control pause", (|v: &VideoScene| v.paused) as fn(&VideoScene) -> bool),
        ("playback-control play-pause", |v| !v.paused),
        ("playback-control seek seconds=60", |v| (60.0..61.0).contains(&v.position)),
        ("playback-control forward", |v| (65.0..66.0).contains(&v.position)),
        ("playback-control back", |v| (60.0..61.0).contains(&v.position)),
        ("playback-control restart", |v| v.position < 1.0),
        ("playback-control mute", |v| v.muted),
        ("playback-control unmute", |v| !v.muted),
        ("playback-control play-once", |v| !v.looped && !v.paused),
        ("playback-control seek seconds=9999", |v| v.position == 120.0),
        ("playback-control play", |v| v.position < 1.0 && !v.paused),
    ] {
        cmd(&mut h, line).unwrap();
        let v = live_video(&h.app);
        assert!(check(&v), "{line}: {v:?}");
    }
    assert!(cmd(&mut h, "playback-control seek").is_err(), "seek needs seconds");
    // closing the --cli window ends the program, without asking
    let mut input = eframe::egui::RawInput::default();
    input.viewports.entry(eframe::egui::ViewportId::ROOT).or_default().events.push(eframe::egui::ViewportEvent::Close);
    h.frame_with(input);
    assert!(h.app.quit_confirmed);
    assert!(h.app.dialog.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ui_commands_from_another_thread() {
    let mut h = Harness::new();
    let sender = h.app.remote_sender(&h.ctx);
    let t = std::thread::spawn(move || {
        let a = sender.call(
            "add-text",
            serde_json::json!({"title": "From afar"}).as_object().unwrap().clone(),
            std::time::Duration::from_secs(10),
        );
        let b =
            sender.call("select-item", serde_json::json!({"item": 42}).as_object().unwrap().clone(), std::time::Duration::from_secs(10));
        (a, b)
    });
    while !t.is_finished() {
        h.frame(vec![]);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (a, b) = t.join().unwrap();
    assert!(a.is_ok(), "{a:?}");
    assert!(b.unwrap_err().contains("wrong value"), "a number where a text is expected");
    assert_eq!(h.app.service.items[0].title(), "From afar");
    // nobody waits for it any more: it is not done late
    let late = h.app.remote_sender(&h.ctx).call(
        "add-text",
        serde_json::json!({"title": "Too late"}).as_object().unwrap().clone(),
        std::time::Duration::from_millis(1),
    );
    assert!(late.is_err());
    h.frame(vec![]);
    assert_eq!(h.app.service.items.len(), 1);
}

/// One HTTP request to the MCP server; (status, body).
fn http(port: u16, method: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    let mut req = format!(
        "{method} /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = out.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (status, body)
}

#[test]
fn mcp_requests_from_other_sites_are_refused() {
    use crate::remote::mcp::{HttpRequest, allowed};
    let req = |headers: &[(&str, &str)]| HttpRequest {
        method: "POST".into(),
        path: "/mcp".into(),
        headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        body: Vec::new(),
    };
    assert!(allowed(&req(&[("Host", "127.0.0.1:7779")])));
    assert!(allowed(&req(&[("Host", "localhost:7779"), ("Origin", "http://localhost:3000")])));
    assert!(allowed(&req(&[("Host", "[::1]:7779")])));
    assert!(allowed(&req(&[])));
    assert!(!allowed(&req(&[("Host", "127.0.0.1:7779"), ("Origin", "https://evil.example")])));
    assert!(!allowed(&req(&[("Host", "127.0.0.1:7779"), ("Origin", "http://localhost.evil.example")])));
    assert!(!allowed(&req(&[("Host", "rebind.evil.example:7779")])));
    assert!(!allowed(&req(&[("Origin", "null")])));
    // the tools: every command, with a schema, none of the designer
    let tools = crate::remote::mcp::tools();
    assert_eq!(tools.len(), crate::remote::COMMANDS.len());
    for t in &tools {
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
    }
}

#[test]
fn ui_mcp_server_answers_like_the_buttons() {
    let mut h = Harness::new();
    let port = 47791;
    h.app.settings.mcp_port = port;
    h.app.settings.mcp_enabled = true;
    h.frame(vec![]);
    assert_eq!(h.app.mcp_port(), Some(port), "{:?}", h.app.mcp_error);
    // the agent's requests, while the UI runs
    let t = std::thread::spawn(move || {
        let init = http(
            port,
            "POST",
            &[],
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        let note = http(port, "POST", &[], r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        let list = http(port, "POST", &[], r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        let call = http(
            port,
            "POST",
            &[],
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add-text","arguments":{"title":"Agent text","text":"a\n---\nb"}}}"#,
        );
        let bad = http(
            port,
            "POST",
            &[],
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"select-slide","arguments":{"slide":"x"}}}"#,
        );
        let unknown =
            http(port, "POST", &[], r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"designer-move","arguments":{}}}"#);
        let method = http(port, "POST", &[], r#"{"jsonrpc":"2.0","id":6,"method":"resources/list"}"#);
        let ping = http(port, "POST", &[], r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
        let evil = http(port, "POST", &[("Origin", "https://evil.example")], r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#);
        let get = http(port, "GET", &[], "");
        let junk = http(port, "POST", &[], "{not json");
        let status = http(port, "POST", &[], r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"status","arguments":{}}}"#);
        [init, note, list, call, bad, unknown, method, ping, evil, get, junk, status]
    });
    while !t.is_finished() {
        h.frame(vec![]);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let [init, note, list, call, bad, unknown, method, ping, evil, get, junk, status] = t.join().unwrap();
    let json = |b: &str| serde_json::from_str::<serde_json::Value>(b).unwrap();
    assert_eq!(init.0, 200);
    let init = json(&init.1);
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["version"], "0.3.1");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert_eq!(note.0, 202);
    let list = json(&list.1);
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), crate::remote::COMMANDS.len());
    let call = json(&call.1);
    assert_eq!(call["result"]["isError"], false, "{call}");
    assert_eq!(h.app.service.items.last().map(|i| i.title()), Some("Agent text".into()));
    let bad = json(&bad.1);
    assert_eq!(bad["result"]["isError"], true);
    assert_eq!(json(&unknown.1)["error"]["code"], -32602);
    assert_eq!(json(&method.1)["error"]["code"], -32601);
    assert_eq!(json(&ping.1)["result"], serde_json::json!({}));
    assert_eq!(evil.0, 403);
    assert_eq!(get.0, 405);
    assert_eq!(junk.0, 400);
    assert!(json(&status.1)["result"]["content"][0]["text"].as_str().unwrap().contains("1 items"));
    // a port below 1024 is refused, not retried on every frame
    h.app.settings.mcp_port = 0;
    h.frame(vec![]);
    assert_eq!(h.app.mcp_port(), None);
    assert!(h.app.mcp_error.as_deref().unwrap_or_default().contains("1024"));
    h.app.settings.mcp_port = port;
    h.app.mcp_error = None;
    h.frame(vec![]);
    assert_eq!(h.app.mcp_port(), Some(port));
    // off: the port is free again
    h.app.settings.mcp_enabled = false;
    h.frame(vec![]);
    assert_eq!(h.app.mcp_port(), None);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok(), "the server is stopped");
    // the Advanced section shows the MCP switch (show-tab opens it, as its button does)
    let ctx = h.ctx.clone();
    let args = crate::remote::parse_line("show-tab settings section=advanced").unwrap().1;
    h.app.run_command("show-tab", &args, &ctx).unwrap();
    assert_eq!((h.app.tab, h.app.settings_section), (crate::app::Tab::Settings, crate::app::SettingsSection::Advanced));
    h.frame_with(tall());
    h.frame_with(tall());
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("settings.mcp_enabled")));
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("settings.advanced")));
}

// ---------------------------------------------------------------------------
// 0.3.0: tab order, bible filter and item controls, backgrounds, text layout, keys in the
// output window, keep awake

#[test]
fn tabs_bible_before_designer_and_old_keys_migrate() {
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::Key;
    assert_eq!(Action::TabBible.defaults(), vec![KeyBinding::ctrl(Key::Num3)]);
    assert_eq!(Action::TabDesigner.defaults(), vec![KeyBinding::ctrl(Key::Num4)]);
    let all = Action::ALL;
    let pos = |a| all.iter().position(|x| *x == a).unwrap();
    assert!(pos(Action::TabBible) < pos(Action::TabDesigner), "Settings › Keyboard shortcuts lists them in the tabs' order");
    // keys the user chose stay
    let mut s = crate::settings::Settings::default();
    s.shortcuts.map.insert(Action::TabBible, vec![KeyBinding::ctrl(Key::B)]);
    s.upgrade_shortcuts();
    assert_eq!(s.shortcuts.bindings(Action::TabBible), vec![KeyBinding::ctrl(Key::B)]);
    // the tab bar shows Bible before the Slide designer
    let h = Harness::new();
    let at = |name: &str| h.texts.iter().position(|t| t.starts_with(name)).unwrap_or_else(|| panic!("{name}: {:?}", h.texts));
    assert!(at("Songs") < at("Bible") && at("Bible") < at("Slide designer") && at("Slide designer") < at("Settings"));
}

#[test]
fn new_defaults() {
    let s = crate::settings::Settings::default();
    assert!(s.output_always_on_top, "keep above all other windows: on by default");
    assert!(s.prevent_sleep);
    assert_eq!(s.bible_reference, ReferenceParts { book: true, chapter: true, verse: true, translation: true });
    assert_eq!(Song::new().column_layout, ColumnLayout::Stacked);
    assert_eq!(App::blank_song_layout(), ColumnLayout::Stacked);
    let st = TextStyle::default();
    assert_eq!(
        (st.text_valign, st.text_halign, st.footer_position, st.footer_align),
        (VAlign::Middle, HAlign::Center, FooterPosition::BelowText, HAlign::Center)
    );
    assert!(st.footer_size < st.max_font_size, "the reference is smaller than the text");
    // settings saved by 0.2.0 (no new fields) load, keeping what they had
    let old = r#"{"text_style":{"background":[0,0,0,255],"color":[255,255,255,255],"max_font_size":50.0,"footer_size":20.0,"show_footer":false,"shadow":true},"verses_per_slide":2}"#;
    let s: crate::settings::Settings = serde_json::from_str(old).unwrap();
    assert_eq!(
        (s.text_style.max_font_size, s.text_style.footer_size, s.text_style.show_footer, s.verses_per_slide),
        (50.0, 20.0, false, 2)
    );
    assert_eq!(s.text_style.text_valign, VAlign::Middle);
    assert_eq!(s.text_style.margin, 40.0);
    assert!(s.prevent_sleep && s.bible_reference.book);
    // the alert's background is "Text background" now
    let en = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lang/en.lang")).unwrap();
    let cs = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lang/cs.lang")).unwrap();
    assert!(en.contains("settings.alert_background = Text background") && !en.contains("Strip under the text"));
    assert!(cs.contains("settings.alert_background = Pozadí textu"));
}

use crate::app::App;

impl App {
    fn blank_song_layout() -> ColumnLayout {
        App::blank_song().column_layout
    }
}

#[test]
fn verse_references_with_chosen_parts() {
    let all = ReferenceParts::default();
    assert_eq!(verse_reference("John", (3, 16), (3, 16), &all, ":"), "John 3:16");
    assert_eq!(verse_reference("John", (3, 16), (3, 18), &all, ":"), "John 3:16-18");
    assert_eq!(verse_reference("Jan", (3, 36), (4, 2), &all, ","), "Jan 3,36-4,2");
    let no_book = ReferenceParts { book: false, ..all };
    assert_eq!(verse_reference("John", (3, 16), (3, 16), &no_book, ":"), "3:16");
    let book_only = ReferenceParts { chapter: false, verse: false, ..all };
    assert_eq!(verse_reference("John", (3, 16), (3, 17), &book_only, ":"), "John");
    let chapter = ReferenceParts { verse: false, ..all };
    assert_eq!(verse_reference("John", (3, 16), (3, 17), &chapter, ":"), "John 3");
    let verse = ReferenceParts { book: false, chapter: false, ..all };
    assert_eq!(verse_reference("John", (3, 16), (3, 17), &verse, ":"), "16-17");
}

/// Text shapes (with their position and size) and whether a line was drawn, for a text slide.
fn draw_text_slide(scene: &TextScene) -> (Vec<(String, eframe::egui::Rect)>, bool) {
    use eframe::egui;
    let ctx = egui::Context::default();
    crate::render::install_fonts(&ctx, None);
    let mut texts = Vec::new();
    let mut lines = false;
    for _ in 0..2 {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0))),
                ..Default::default()
            },
            |ui| {
                let painter = ui.painter().clone();
                let mut tex = crate::render::TextureCache::new(PathBuf::from("/nonexistent"));
                crate::render::draw_text_scene(
                    &painter,
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0)),
                    scene,
                    &mut tex,
                );
            },
        );
        out.textures_delta.clear();
        texts.clear();
        lines = false;
        fn walk(s: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>, lines: &mut bool) {
            match s {
                // the text's rows (with their line spacing), not only the ink
                egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
                egui::Shape::LineSegment { .. } => *lines = true,
                egui::Shape::Vec(v) => v.iter().for_each(|x| walk(x, texts, lines)),
                _ => {}
            }
        }
        for s in &out.shapes {
            walk(&s.shape, &mut texts, &mut lines);
        }
    }
    (texts, lines)
}

#[test]
fn stacked_columns_have_one_empty_line_between_and_the_reference_below() {
    let style = TextStyle { shadow: false, show_footer: true, ..Default::default() };
    let scene = TextScene {
        text: "verse from column one".into(),
        extra: vec!["verse from column two".into()],
        layout: ColumnLayout::Stacked,
        footer: "John 3:16".into(),
        style: style.clone(),
        background: None,
    };
    let (texts, lines) = draw_text_slide(&scene);
    assert!(!lines, "no divider between stacked columns");
    let get = |name: &str| texts.iter().find(|(t, _)| t == name).unwrap_or_else(|| panic!("{name}: {texts:?}")).1;
    let (one, two, reference) = (get("verse from column one"), get("verse from column two"), get("John 3:16"));
    // the second column one empty line below the first (a line is about the text's height)
    let gap = two.top() - one.bottom();
    assert!(gap > one.height() * 0.85 && gap < one.height() * 1.15, "gap {gap}, line {}", one.height());
    // the reference below them, an empty line between, centered, smaller
    let gap2 = reference.top() - two.bottom();
    assert!(gap2 > one.height() * 0.85 && gap2 < one.height() * 1.15, "gap {gap2}");
    assert!((reference.center().x - 960.0).abs() < 4.0 && (one.center().x - 960.0).abs() < 4.0);
    assert!(reference.height() < one.height());
    // the whole block in the middle of the slide
    let middle = (one.top() + reference.bottom()) / 2.0;
    assert!((middle - 540.0).abs() < 30.0, "{middle}");
    // side by side: a divider; top position: the text starts at the margin
    let side = TextScene { layout: ColumnLayout::SideBySide, ..scene.clone() };
    assert!(draw_text_slide(&side).1);
    let top = TextScene { style: TextStyle { text_valign: VAlign::Top, text_halign: HAlign::Left, ..style.clone() }, ..scene.clone() };
    let (texts, _) = draw_text_slide(&top);
    let one = texts.iter().find(|(t, _)| t == "verse from column one").unwrap().1;
    // the margin: 40 points of the 1280 wide canvas = 60 px here
    assert!((one.top() - 60.0).abs() < 4.0 && (one.left() - 60.0).abs() < 4.0, "{one:?}");
    // the reference at the bottom edge
    let bottom = TextScene { style: TextStyle { footer_position: FooterPosition::Bottom, ..style }, ..scene };
    let (texts, _) = draw_text_slide(&bottom);
    let r = texts.iter().find(|(t, _)| t == "John 3:16").unwrap().1;
    assert!((r.bottom() - (1080.0 - 60.0)).abs() < 4.0, "{r:?}");
}

/// Two small bibles in English and Czech (and a second English one), saved into the test library.
fn bible_pair(h: &mut Harness) -> (crate::bible::Bible, crate::bible::Bible, crate::bible::Bible) {
    for b in crate::bible::list_bibles().iter().filter(|b| b.name.starts_with("Pair ")) {
        crate::bible::Bible::delete(&b.id);
    }
    let en = test_bible(
        "Pair EN",
        &[
            "In the beginning God created the heaven and the earth.",
            "And the earth was without form, and void; and darkness was upon the face of the deep.",
            "And God said, Let there be light: and there was light.",
        ],
    );
    let en2 = test_bible(
        "Pair EN Two",
        &[
            "At the start God made the sky and the land and the light.",
            "The earth was empty and the darkness was over the deep water and the light.",
            "God said, let there be light, and the light was there and it was good.",
        ],
    );
    let cs = test_bible(
        "Pair CS",
        &[
            "Na počátku stvořil Bůh nebe a zemi.",
            "Země pak byla nesličná a pustá, a tma byla nad propastí, a Duch Boží vznášel se nad vodami.",
            "I řekl Bůh: Buď světlo! I bylo světlo. Jak je to dobré.",
        ],
    );
    assert_eq!((en.meta.language.as_str(), en2.meta.language.as_str(), cs.meta.language.as_str()), ("en", "en", "cs"));
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(en.clone());
    h.app.bible_cache.clear();
    (en, en2, cs)
}

#[test]
fn bible_word_search_filter_by_testament_and_book() {
    use crate::bible::{SearchFilter, SearchIndex, Testament};
    let mut h = Harness::new();
    let (en, ..) = bible_pair(&mut h);
    let idx = SearchIndex::build(&en);
    let number = |hit: &crate::bible::Hit| en.books[hit.book].number;
    let search = |f: SearchFilter, limit: usize| idx.search_where("light", limit, |x| f.accepts(number(x)));
    // "light": verse 3 of Genesis 1, Genesis 2 and James 1 (book 59)
    assert_eq!(search(SearchFilter::default(), 500).len(), 3);
    let old = search(SearchFilter { testament: Testament::Old, book: None }, 500);
    assert!(old.len() == 2 && old.iter().all(|x| number(x) <= 39), "{old:?}");
    let new = search(SearchFilter { testament: Testament::New, book: None }, 500);
    assert!(new.len() == 1 && new.iter().all(|x| number(x) >= 40), "{new:?}");
    // the filter comes before the cap: one NT verse although two OT verses come first
    assert_eq!(search(SearchFilter { testament: Testament::New, book: None }, 1).len(), 1);
    let book = search(SearchFilter { testament: Testament::All, book: Some(1) }, 500);
    assert!(book.len() == 2 && book.iter().all(|x| number(x) == 1));
    assert_eq!(Testament::parse("NT"), Some(Testament::New));
    assert_eq!(Testament::parse("x"), None);
    assert!(Testament::Old.contains(70), "deuterocanonical books count as the Old Testament");

    // the Bible tab and the commands
    h.app.settings.bible_index_languages = vec!["en".into(), "cs".into()];
    h.app.build_missing_indexes(true);
    for _ in 0..500 {
        h.frame(vec![]);
        if h.app.bible.indexing.is_none() {
            break;
        }
    }
    h.app.tab = crate::app::Tab::Bible;
    h.app.bible.query = "light".into();
    h.app.run_bible_search();
    assert_eq!(h.app.bible.results.len(), 3, "{}", h.app.bible.info);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Old Testament") && h.texts.iter().any(|t| t == "All books"), "{:?}", h.texts);
    let found = cmd(&mut h, "bible search testament=new light").unwrap();
    assert_eq!(found.lines().count(), 1, "{found}");
    assert!(found.starts_with("James 1:3"), "{found}");
    assert_eq!(h.app.bible.filter.testament, Testament::New, "stays set, as in the tab");
    let found = cmd(&mut h, "bible search testament=all book=Genesis limit=1 light").unwrap();
    assert!(found.starts_with("Genesis 1:3") && found.contains("2 verses found, 1 listed"), "{found}");
    assert!(cmd(&mut h, "bible search book=Nosuchbook light").is_err());
    let found = cmd(&mut h, "bible search book=all John 3:16").unwrap();
    assert!(h.app.bible.filter.book.is_none());
    let _ = found;
    let books = cmd(&mut h, "list-bible-books testament=new").unwrap();
    assert!(books.contains("James") && !books.contains("Genesis"), "{books}");
    // the help says what the options take
    let help = crate::remote::help_text();
    assert!(help.contains("[testament=all|old|new]") && help.contains("[book]") && help.contains("[limit]"), "{help}");
}

#[test]
fn command_lines_with_optional_options_before_the_text() {
    use crate::remote::parse_line;
    let (n, a) = parse_line("bible search John 3:16").unwrap();
    assert_eq!((n.as_str(), a["action"].as_str(), a["query"].as_str()), ("bible", Some("search"), Some("John 3:16")));
    let (_, a) = parse_line("bible search testament=new love one another").unwrap();
    assert_eq!((a["testament"].as_str(), a["query"].as_str()), (Some("new"), Some("love one another")));
    let (_, a) = parse_line("bible search old man").unwrap();
    assert_eq!(a["query"].as_str(), Some("old man"), "a word is never taken for an option without its name");
    let (_, a) = parse_line("bible-item 3 16").unwrap();
    assert_eq!((a["chapter"].as_i64(), a["verse"].as_i64()), (Some(3), Some(16)));
    let (_, a) = parse_line("set-background item /tmp/a b.png").unwrap();
    assert_eq!(a["file"].as_str(), Some("/tmp/a b.png"));
    let (_, a) = parse_line("set-background service clear=true").unwrap();
    assert_eq!(a["clear"].as_bool(), Some(true));
}

#[test]
fn bible_item_controls() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.tab = crate::app::Tab::Service;
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    assert_eq!((p.bible.as_str(), p.verses[0].book_number), (en.meta.id.as_str(), 1));
    h.app.add_to_service(ItemKind::Bible(p));
    let r = ItemRef::Service(0);
    h.app.service_dirty = false;
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    // the controls of diagram.odg
    for label in ["Bible translation", "Languages", "Book", "Chapter", "English", "Čeština"] {
        assert!(h.texts.iter().any(|t| t == label), "{label}: {:?}", h.texts);
    }
    // the chapter's text in one language (English, the item's): its three verses
    assert!(h.texts.iter().any(|t| t.contains("Let there be light")), "{:?}", h.texts);
    assert!(!h.texts.iter().any(|t| t.contains("Buď světlo")), "only one language in the verse list");
    // Czech on: the item gets the Czech texts, shown one below the English
    assert!(h.app.bible_item_language(r, "cs", true));
    assert!(h.app.service_dirty);
    let ItemKind::Bible(p) = &h.app.service.items[0].kind else { panic!() };
    assert_eq!(p.extra_bibles, vec![cs.meta.id.clone()]);
    assert_eq!(p.verses[0].extra, vec!["Na počátku stvořil Bůh nebe a zemi.".to_string()]);
    let Scene::Text(live) = &h.app.live else { panic!("{:?}", h.app.live) };
    assert_eq!(live.text, "In the beginning God created the heaven and the earth.");
    assert_eq!(live.extra, vec!["Na počátku stvořil Bůh nebe a zemi.".to_string()]);
    assert_eq!(live.layout, ColumnLayout::Stacked);
    assert!(live.footer.starts_with("Genesis 1:1"), "{}", live.footer);
    // focusing Czech shows the Czech verse list
    h.app.bible_nav.focus_lang = Some("cs".into());
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t.contains("Buď světlo")), "{:?}", h.texts);
    assert!(!h.texts.iter().any(|t| t.contains("Let there be light")));
    // another English translation replaces the English one
    assert!(h.app.bible_item_translation(r, &en2.meta.id));
    let ItemKind::Bible(p) = &h.app.service.items[0].kind else { panic!() };
    assert_eq!(p.shown_bibles(), vec![en2.meta.id.clone(), cs.meta.id.clone()]);
    assert!(p.verses[0].text.starts_with("At the start"));
    assert!(h.app.bible_item_translation(r, &en.meta.id));

    // a verse outside the passage goes live, the item stays as it is
    let before = h.app.service.items[0].clone();
    h.app.service_dirty = false;
    assert!(h.app.bible_item_show_verse(r, 1, 2, 1));
    assert_eq!(h.app.service.items[0], before);
    assert!(!h.app.service_dirty);
    assert_eq!(h.app.live_pos, None);
    let Scene::Text(live) = &h.app.live else { panic!() };
    assert_eq!(
        (live.text.as_str(), live.extra[0].as_str()),
        ("In the beginning God created the heaven and the earth.", "Na počátku stvořil Bůh nebe a zemi.")
    );
    assert!(live.footer.starts_with("Genesis 2:1"), "{}", live.footer);
    // the slide keys go on through the book
    h.press(eframe::egui::Key::ArrowDown);
    let Scene::Text(live) = &h.app.live else { panic!() };
    assert!(live.footer.starts_with("Genesis 2:2"), "{}", live.footer);
    h.press(eframe::egui::Key::ArrowUp);
    h.press(eframe::egui::Key::ArrowUp);
    let Scene::Text(live) = &h.app.live else { panic!() };
    assert!(live.footer.starts_with("Genesis 1:3"), "{}", live.footer);
    // a verse of the passage selects its slide
    assert!(h.app.bible_item_show_verse(r, 1, 1, 2));
    assert_eq!((h.app.sel_slide, h.app.live_pos), (1, Some((r, 1))));
    assert_eq!(h.app.service.items[0], before);
    // without its translation on, the reference shows no "(…)"
    h.app.settings.bible_reference.translation = false;
    let slides = h.app.slides_of(r);
    let Scene::Text(t) = &slides[0].scene else { panic!() };
    assert_eq!(t.footer, "Genesis 1:1");
    h.app.settings.bible_reference.translation = true;
    let Scene::Text(t) = &h.app.slides_of(r)[0].scene else { panic!() };
    assert_eq!(t.footer, format!("Genesis 1:1 ({} / {})", en.meta.abbrev, cs.meta.abbrev));

    // the same over the command line / MCP
    let out = cmd(&mut h, "bible-item").unwrap();
    assert!(out.contains("shown:") && out.contains(&en.meta.abbrev), "{out}");
    cmd(&mut h, "bible-item 2 3").unwrap();
    let Scene::Text(live) = &h.app.live else { panic!() };
    assert!(live.footer.starts_with("Genesis 2:3"));
    cmd(&mut h, "bible-item language=cs show=off").unwrap();
    let ItemKind::Bible(p) = &h.app.service.items[0].kind else { panic!() };
    assert!(p.extra_bibles.is_empty() && p.verses[0].extra.is_empty());
    assert!(cmd(&mut h, "bible-item language=en show=off").is_err(), "the only language stays");
    cmd(&mut h, &format!("bible-item translation='{}'", cs.meta.name)).unwrap();
    let ItemKind::Bible(p) = &h.app.service.items[0].kind else { panic!() };
    assert_eq!(p.extra_bibles, vec![cs.meta.id.clone()]);
    assert!(cmd(&mut h, "bible-item 9 9").is_err());

    // saved and opened again: the translations are in the file
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/bible-item.ohsvc");
    formats::save_service(&file, &h.app.service).unwrap();
    let back = formats::load_service(&file).unwrap();
    assert_eq!(back.items[0].kind, h.app.service.items[0].kind);

    // an item of an older file: no bible id, no book numbers, found by abbreviation and book name
    let old = Passage {
        reference: "Genesis 1:3".into(),
        version: en.meta.abbrev.clone(),
        verses: vec![PassageVerse { book: "Genesis".into(), chapter: 1, verse: 3, text: "old text".into(), ..Default::default() }],
        ..Default::default()
    };
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("extra") && !json.contains("book_number"), "{json}");
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(old)));
    let r2 = ItemRef::Service(1);
    h.app.select(r2, 0);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Bible translation"), "the controls work for it too");
    assert!(h.app.bible_item_show_verse(r2, 1, 2, 2));
    // a passage whose bible is not installed shows its slides as before
    let gone = Passage {
        reference: "X 1:1".into(),
        version: "NOPE".into(),
        verses: vec![PassageVerse { book: "X".into(), chapter: 1, verse: 1, text: "kept text".into(), ..Default::default() }],
        ..Default::default()
    };
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(gone)));
    h.app.select(ItemRef::Service(2), 0);
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|t| t == "Bible translation"));
    let Scene::Text(t) = &h.app.live else { panic!() };
    assert_eq!(t.text, "kept text");
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn background_pictures_of_service_and_items() {
    use crate::app::backgrounds::BackgroundTarget;
    let mut h = Harness::new();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/backgrounds");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, w: u32, h: u32, shade: u8| {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([shade, 0, 0, 255]));
        let p = dir.join(name);
        img.save(&p).unwrap();
        p
    };
    let service_pic = App::background_picture(&write("service.png", 32, 18, 10)).unwrap();
    let item_pic = App::background_picture(&write("item.png", 10, 20, 200)).unwrap();
    assert_eq!((item_pic.width, item_pic.height), (10, 20));
    // a tall picture covers the slide: as wide as the slide, cut at the top and bottom
    let o = item_pic.object();
    assert!((o.w - CANVAS_W).abs() < 0.5 && o.h > CANVAS_H && o.y < 0.0, "{o:?}");

    let text = |t: &str| ServiceItem::new(ItemKind::Text { title: t.into(), text: "x".into() });
    let overlay = ServiceItem::new(ItemKind::Design(formats::full_screen_image("overlay", "o.png".into(), &png_bytes(0))));
    let opaque = ServiceItem::new(ItemKind::Design(formats::full_screen_image("photo", "p.png".into(), &png_bytes(255))));
    h.app.service.items = vec![text("a"), text("b"), overlay, opaque];
    let ids: Vec<String> = h.app.service.items.iter().map(|i| i.id.clone()).collect();
    h.app.set_background(&BackgroundTarget::Service, Some(service_pic.clone())).unwrap();
    h.app.set_background(&BackgroundTarget::Item(ids[1].clone()), Some(item_pic.clone())).unwrap();
    h.app.set_background(&BackgroundTarget::Item(ids[2].clone()), Some(item_pic.clone())).unwrap();
    h.app.set_background(&BackgroundTarget::Item(ids[3].clone()), Some(item_pic.clone())).unwrap();
    assert!(h.app.service_dirty);
    let bg_media = |app: &App, r: usize| -> Vec<String> {
        match &app.slides_of(crate::app::ItemRef::Service(r))[0].scene {
            Scene::Text(t) => t.background.iter().flat_map(|d| d.media().map(String::from)).collect(),
            Scene::Canvas(d) => d.media().map(String::from).collect(),
            _ => vec![],
        }
    };
    assert_eq!(bg_media(&h.app, 0), vec![service_pic.media.clone()], "the service's picture under a text");
    assert_eq!(bg_media(&h.app, 1), vec![item_pic.media.clone()], "the item's own picture instead");
    assert_eq!(
        bg_media(&h.app, 2),
        vec![item_pic.media.clone(), "o.png".to_string()],
        "under a transparent picture: the item's picture first"
    );
    assert_eq!(bg_media(&h.app, 3), vec!["p.png".to_string()], "an opaque picture covers everything: nothing added");
    h.app.set_background(&BackgroundTarget::Item(ids[2].clone()), None).unwrap();
    assert_eq!(bg_media(&h.app, 2), vec!["o.png".to_string()], "the service's picture never goes under a transparent picture");
    // the live slide shows a new picture right away
    h.app.select(crate::app::ItemRef::Service(0), 0);
    h.app.go_live();
    h.app.set_background(&BackgroundTarget::Service, None).unwrap();
    let Scene::Text(t) = &h.app.live else { panic!() };
    assert!(t.background.as_ref().is_none_or(|d| d.media().next().is_none()));
    h.app.set_background(&BackgroundTarget::Service, Some(service_pic.clone())).unwrap();
    // saved with the service: the pictures go into the file and come back
    let file = dir.join("bg.ohsvc");
    formats::save_service(&file, &h.app.service).unwrap();
    let zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok()).map(String::from).collect();
    assert!(names.contains(&format!("media/{}", service_pic.media)) && names.contains(&format!("media/{}", item_pic.media)), "{names:?}");
    let back = formats::load_service(&file).unwrap();
    assert_eq!(back.background, Some(service_pic.clone()));
    assert_eq!(back.items[1].background, Some(item_pic.clone()));
    // older service files (no pictures) load
    let old: Service = serde_json::from_str(r#"{"items":[]}"#).unwrap();
    assert!(old.background.is_none());
    // the Service tab offers it; the commands do the same
    h.app.tab = crate::app::Tab::Service;
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Service background:") && h.texts.iter().any(|t| t == "Item background:"), "{:?}", h.texts);
    let pic = dir.join("item.png");
    cmd(&mut h, &format!("set-background item '{}'", pic.display())).unwrap();
    assert!(h.app.service.items[0].background.is_some());
    cmd(&mut h, "set-background item clear=true").unwrap();
    assert!(h.app.service.items[0].background.is_none());
    cmd(&mut h, "set-background service clear=true").unwrap();
    assert!(h.app.service.background.is_none());
    assert!(cmd(&mut h, "set-background service /no/such.png").is_err());
    assert!(cmd(&mut h, "set-background service").is_err());
}

#[test]
fn keys_pressed_in_the_output_window_work_as_in_the_main_window() {
    use crate::app::Tab;
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    // --cli: the root window is the output window, so these keys reach only the output
    h.app.cli = true;
    h.app.output_open = true;
    h.frame(vec![]);
    h.frame(key(Key::Num3, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.app.tab, Tab::Bible, "Ctrl+3 in the output switches the main window's tab");
    h.frame(key(Key::Num4, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.app.tab, Tab::Designer);
    // the keys of a text field (search) stay with the main window
    h.frame(key(Key::F, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.app.tab, Tab::Designer);
    // the slide keys work from any tab, as before
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "t".into(), text: "one\n---\ntwo".into() }));
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(crate::app::ItemRef::Service(0)));
    h.frame(key(Key::Period, Modifiers::NONE));
    h.frame(vec![]);
    assert!(h.app.blank);
}

#[test]
fn keep_awake_is_off_in_tests_but_the_setting_exists() {
    // the inhibitor talks to the desktop: never started by tests; the setting is offered
    let mut h = Harness::new();
    h.app.tab = crate::app::Tab::Settings;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Keep the computer awake while the program runs"), "{:?}", h.texts);
    assert_eq!(crate::awake::PORTAL_FLAGS, 12, "idle + suspend");
    // the text layout options (0.3.1: in the Text slides section)
    h.app.settings_section = crate::app::SettingsSection::TextSlides;
    h.frame(vec![]);
    h.frame(vec![]);
    for label in ["Text position", "Additional info position", "Below the text", "Bible reference shows"] {
        assert!(h.texts.iter().any(|t| t == label), "{label}");
    }
}

#[test]
fn slide_keys_after_something_else_went_live_do_not_bring_back_a_bible_verse() {
    // a verse outside the passage was live; then a design goes live (Slide designer, Show
    // live): ↓ is about what is live now, not the verse shown before it
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.tab = crate::app::Tab::Service;
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    let r = ItemRef::Service(0);
    h.app.select(r, 0);
    h.frame(vec![]);
    assert!(h.app.bible_item_show_verse(r, 1, 2, 1));
    assert!(h.app.bible_outside_live().is_some());
    h.app.set_live(Scene::Canvas(CanvasDoc::default()), None);
    assert!(h.app.bible_outside_live().is_none(), "the verse is no longer live");
    h.press(eframe::egui::Key::ArrowDown);
    if let Scene::Text(live) = &h.app.live {
        assert!(!live.footer.starts_with("Genesis 2:2"), "the old verse's neighbour came back: {}", live.footer);
    }
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn a_bible_verse_that_was_live_and_is_replaced_is_not_stepped_from() {
    // as slide_keys_after_something_else…, but the check does not depend on the scene kind
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.tab = crate::app::Tab::Service;
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    let r = ItemRef::Service(0);
    h.app.select(r, 0);
    h.frame(vec![]);
    assert!(h.app.bible_item_show_verse(r, 1, 2, 1));
    h.app.set_live(Scene::Canvas(CanvasDoc::default()), None);
    h.press(eframe::egui::Key::ArrowDown);
    match &h.app.live {
        Scene::Text(live) => assert!(!live.footer.starts_with("Genesis 2:"), "{}", live.footer),
        other => panic!("↓ goes on in the selected item (a text slide), not {other:?}"),
    }
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn a_new_background_picture_keeps_blank_and_the_playing_video() {
    use crate::app::backgrounds::BackgroundTarget;
    let mut h = Harness::new();
    let pic = BackgroundPicture { media: "none.png".into(), width: 10, height: 10 };
    // a text slide live, the output blanked: a picture changes it, the output stays black
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "t".into(), text: "one".into() }));
    h.app.select(crate::app::ItemRef::Service(0), 0);
    h.app.go_live();
    h.app.blank = true;
    h.app.set_background(&BackgroundTarget::Service, Some(pic.clone())).unwrap();
    assert!(h.app.blank, "blank stays on");
    assert_eq!(h.app.output_scene(), Scene::Blank);
    let Scene::Text(t) = &h.app.live else { panic!() };
    assert!(t.background.is_some(), "the live slide has the picture (shown when blank is off)");
    // a playing video is not started again
    h.app.blank = false;
    let v = Video { title: "v".into(), media: "none.mp4".into(), poster: None, duration: 60.0, looped: false, muted: true };
    h.app.set_live(Scene::Video(VideoScene::new(&v)), None);
    let before = h.app.live.clone();
    h.app.set_background(&BackgroundTarget::Service, None).unwrap();
    assert_eq!(h.app.live, before, "the video goes on");
}

#[test]
fn a_shown_language_changed_while_blanked_stays_blanked() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.tab = crate::app::Tab::Service;
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    let r = ItemRef::Service(0);
    h.app.select(r, 0);
    h.app.go_live();
    h.app.blank = true;
    assert!(h.app.bible_item_language(r, "cs", true));
    assert!(h.app.blank, "blank stays on");
    let Scene::Text(live) = &h.app.live else { panic!() };
    assert_eq!(live.extra.len(), 1, "the live slide has the new language");
    // the same with a verse outside the passage live
    h.app.blank = false;
    assert!(h.app.bible_item_show_verse(r, 1, 2, 1));
    h.app.blank = true;
    assert!(h.app.bible_item_language(r, "cs", false));
    assert!(h.app.blank, "blank stays on (outside verse)");
    assert!(h.app.bible_outside_live().is_some(), "the outside verse is still the live one");
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn bible_command_filter_without_a_query_filters_the_last_word_search() {
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.settings.bible_index_languages = vec!["en".into(), "cs".into()];
    h.app.build_missing_indexes(true);
    for _ in 0..500 {
        h.frame(vec![]);
        if h.app.bible.indexing.is_none() {
            break;
        }
    }
    // "light": verse 3 of Genesis 1, Genesis 2 and James 1
    let all = cmd(&mut h, "bible search light").unwrap();
    assert!(all.contains("James 1:3") && all.contains("Genesis"), "{all}");
    let new = cmd(&mut h, "bible search testament=new").unwrap();
    assert!(!new.contains("Genesis"), "the filter applies to the last search: {new}");
    assert!(!new.trim().is_empty());
    cmd(&mut h, "bible search testament=all").unwrap();
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn output_window_keys_wait_while_the_main_window_has_a_dialog_open() {
    // (--cli drops every dialog at once, so this checks which keys the output window passes on)
    use crate::app::Dialog;
    use crate::shortcuts::Action;
    let mut h = Harness::new();
    assert!(h.app.output_action_enabled(Action::TabSongs));
    assert!(h.app.output_action_enabled(Action::Alert));
    h.app.dialog = Some(Dialog::Message("hello".into()));
    assert!(!h.app.output_action_enabled(Action::TabSongs), "Ctrl+2 waits as in the main window");
    assert!(!h.app.output_action_enabled(Action::Alert), "F7 waits too");
    assert!(h.app.output_action_enabled(Action::NextSlide), "the slide keys still work, as before");
    assert!(h.app.output_action_enabled(Action::ToggleOutput));
    h.app.dialog = None;
    assert!(h.app.output_action_enabled(Action::TabSongs));
}

// ---------------------------------------------------------------------------
// Service tab: the columns keep the widths the operator chose (0.3.0 fix of the live column
// that took the whole right side or closed by itself).

/// Widths (left, right) of the Service tab's columns as egui stores them.
fn service_widths(h: &Harness) -> (f32, f32) {
    use eframe::egui::containers::panel::PanelState;
    let (left, right) = h.app.service_panel_ids().expect("the Service tab was drawn");
    let w = |id| PanelState::load(&h.ctx, id).expect("the panel id is egui's").outer_rect.width();
    (w(left), w(right))
}

fn sized_frame(h: &mut Harness, w: f32, ht: f32, events: Vec<eframe::egui::Event>) {
    let rect = eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(w, ht));
    h.frame_with(eframe::egui::RawInput { events, screen_rect: Some(rect), ..Default::default() });
}

fn service_with_long_title() -> Harness {
    use crate::app::Tab;
    let mut h = Harness::new();
    let spaced = "Very long title of the item ".repeat(22);
    let solid = "X".repeat(600);
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: spaced[..600].to_string(), text: "one\n---\ntwo".into() }));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: solid, text: "three".into() }));
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    h.frame(vec![]);
    h
}

#[test]
fn ui_service_long_live_title_keeps_column_widths() {
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.tab = crate::app::Tab::Service;
    h.frame(vec![]);
    h.frame(vec![]);
    let (l0, r0) = service_widths(&h);
    drop(h); // one harness at a time (they share a lock)
    let mut h = service_with_long_title();
    assert_eq!(service_widths(&h), (l0, r0), "a fresh service has the default widths");
    // live mode: Down selects and shows the first item (spaced title), later the second (one word)
    h.press(Key::ArrowDown);
    assert!(matches!(h.app.live_pos, Some((crate::app::ItemRef::Service(0), _))), "the long title is live");
    for i in 0..40 {
        if i == 20 {
            h.press(Key::ArrowDown);
            h.press(Key::ArrowDown);
            assert!(matches!(h.app.live_pos, Some((crate::app::ItemRef::Service(1), _))), "the one-word title is live");
        }
        h.frame(vec![]);
        let (l, r) = service_widths(&h);
        assert!((l - l0).abs() < 1.5, "frame {i}: the items column changed {l0} -> {l}");
        assert!((r - r0).abs() < 1.5, "frame {i}: the live column changed {r0} -> {r}");
        assert!(1400.0 - l - r >= 200.0, "frame {i}: the slides column keeps >= 200 px ({})", 1400.0 - l - r);
    }
}

#[test]
fn ui_service_columns_come_back_after_a_small_window() {
    let mut h = service_with_long_title();
    h.press(eframe::egui::Key::ArrowDown);
    h.frame(vec![]);
    let (l0, r0) = service_widths(&h);
    for _ in 0..5 {
        sized_frame(&mut h, 300.0, 900.0, vec![]);
    }
    for _ in 0..3 {
        sized_frame(&mut h, 0.0, 0.0, vec![]);
    }
    for _ in 0..3 {
        sized_frame(&mut h, 1400.0, 900.0, vec![]);
    }
    let (l, r) = service_widths(&h);
    assert!((l - l0).abs() < 1.5, "items column {l0} -> {l}");
    assert!((r - r0).abs() < 1.5, "live column {r0} -> {r}");
}

#[test]
fn ui_service_narrow_window_shows_all_three_columns() {
    let mut h = service_with_long_title();
    h.press(eframe::egui::Key::ArrowDown);
    for _ in 0..5 {
        sized_frame(&mut h, 800.0, 600.0, vec![]);
        let (l, r) = service_widths(&h);
        assert!(l >= 96.0 && r >= 96.0, "both side columns visible: {l} / {r}");
        assert!(800.0 - l - r >= 199.0, "the slides column keeps >= 200 px: {}", 800.0 - l - r);
    }
}

#[test]
fn ui_service_live_border_drags_with_the_mouse() {
    use eframe::egui::{Event, Modifiers, PointerButton, pos2};
    let mut h = service_with_long_title();
    h.press(eframe::egui::Key::ArrowDown);
    h.frame(vec![]);
    let (_, r0) = service_widths(&h);
    // on the border itself (the tab has a margin, so it is not at 1400 - r0)
    let (_, right) = h.app.service_panel_ids().unwrap();
    let x = h.ctx.read_response(right.with("__resize")).expect("the border of the live column").rect.center().x;
    let y = 450.0;
    let button =
        |x: f32, pressed| Event::PointerButton { pos: pos2(x, y), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![Event::PointerMoved(pos2(x, y))]);
    h.frame(vec![button(x, true)]);
    for step in 1..=10 {
        h.frame(vec![Event::PointerMoved(pos2(x - 10.0 * step as f32, y))]);
    }
    h.frame(vec![button(x - 100.0, false)]);
    h.frame(vec![Event::PointerGone]);
    let (_, r) = service_widths(&h);
    assert!((r - (r0 + 100.0)).abs() < 3.0, "dragged {r0} -> {r}");
    for _ in 0..10 {
        h.frame(vec![]);
    }
    let (_, r2) = service_widths(&h);
    assert!((r2 - r).abs() < 1.5, "the dragged width stays: {r} -> {r2}");
}

#[test]
fn ui_alt_numbers_follow_the_bar_from_left_to_right() {
    use crate::app::Tab;
    use crate::app::keynav::{BarItem, bar_items, chosen};
    use eframe::egui::{Event, Key, Modifiers};
    let items = bar_items();
    let expected = [
        BarItem::Menu(0),
        BarItem::Menu(1),
        BarItem::Tab(Tab::Service),
        BarItem::Tab(Tab::Songs),
        BarItem::Tab(Tab::Bible),
        BarItem::Tab(Tab::Designer),
        BarItem::Tab(Tab::Settings),
    ];
    for (n, want) in expected.iter().enumerate() {
        assert_eq!(chosen(&(n + 1).to_string(), &items), Some(*want), "Alt+{}", n + 1);
    }
    assert_eq!(chosen("8", &items), None);
    // in the bar, the labels come in the same order
    let h = Harness::new();
    let at = |name: &str| h.texts.iter().position(|t| t.starts_with(name)).unwrap_or_else(|| panic!("{name}: {:?}", h.texts));
    let order: Vec<usize> = items.iter().map(|(label, _)| at(label)).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // (one harness at a time: it holds the tests' lock)
    drop(h);
    // Alt+5 in the program: the 5th item from the left, the Bible tab; Alt+6 the designer
    let mut h = Harness::new();
    for (k, tab) in [(Key::Num5, Tab::Bible), (Key::Num6, Tab::Designer), (Key::Num7, Tab::Settings), (Key::Num3, Tab::Service)] {
        h.frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        h.frame(key(k, Modifiers::ALT));
        h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        h.frame(vec![]);
        assert_eq!(h.app.tab, tab, "{k:?}");
    }
}

#[test]
fn ui_ctrl_enter_adds_to_service() {
    use crate::app::{ItemRef, Tab};
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::{Key, Modifiers};
    let d = crate::shortcuts::Shortcuts::default();
    assert_eq!(d.bindings(Action::AddToService), vec![KeyBinding::ctrl(Key::Enter)]);
    assert!(d.conflicts(&KeyBinding::ctrl(Key::Enter), Action::AddToService).is_empty(), "no other action has Ctrl+Enter");
    let mut h = Harness::new();
    // Songs: the open song
    h.app.tab = Tab::Songs;
    h.app.songs.song = sample_song();
    h.frame(vec![]);
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!(h.app.service.items.len(), 1);
    assert!(matches!(&h.app.service.items[0].kind, ItemKind::Song(s) if s.title == "Test song"));
    // Bible: the found verses
    let b = test_bible("CtrlEnterBible", &["In the beginning God created the heaven and the earth.", "And the earth was without form."]);
    h.app.bible.bibles.push(b.meta.clone());
    h.app.bible.current = Some(b);
    h.app.tab = Tab::Bible;
    h.app.bible.query = "Genesis 1:2".into();
    h.app.run_bible_search();
    h.frame(vec![]);
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!(h.app.service.items.len(), 2);
    assert!(matches!(&h.app.service.items[1].kind, ItemKind::Bible(p) if p.reference.contains('2')));
    // Service: the quick passage; without one Ctrl+Enter does nothing
    cmd(&mut h, "bible show").unwrap();
    assert!(h.app.quick.is_some());
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!((h.app.service.items.len(), h.app.quick.is_none()), (3, true));
    assert_ne!(h.app.sel_item, Some(ItemRef::Quick));
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!(h.app.service.items.len(), 3);
    // Slide designer: the open design
    h.app.tab = Tab::Designer;
    h.frame(vec![]);
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!(h.app.service.items.len(), 4);
    assert!(h.app.service.items.iter().any(|i| matches!(i.kind, ItemKind::Design(_))));
    // Settings: nothing
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    h.frame(key(Key::Enter, Modifiers::COMMAND));
    assert_eq!(h.app.service.items.len(), 4);
    // listed in Settings › Keyboard shortcuts (its grid shows every action of Action::ALL,
    // named in both languages)
    assert!(Action::ALL.contains(&Action::AddToService));
    assert!(crate::i18n::t(&Action::AddToService.label_key()).starts_with("Add to service ("));
    crate::i18n::set_language("cs");
    assert!(crate::i18n::t(&Action::AddToService.label_key()).starts_with("Přidat do shromáždění ("));
    crate::i18n::set_language("en");
}

#[test]
fn bible_and_song_references_have_their_own_options() {
    use crate::settings::Settings;
    let s = Settings::default();
    assert!(s.show_bible_reference && !s.text_style.show_footer);
    // saved settings are read as they are (no conversion of older versions' settings)
    let saved = br#"{"text_style":{"background":[0,0,0,255],"color":[255,255,255,255],"max_font_size":50.0,"footer_size":20.0,"show_footer":true,"shadow":true},"show_bible_reference":false}"#;
    let s: Settings = serde_json::from_slice(saved).unwrap();
    assert!(!s.show_bible_reference && s.text_style.show_footer);
    let without: Settings = serde_json::from_slice(br#"{"text_style":{"show_footer":false}}"#).unwrap();
    assert!(without.show_bible_reference, "a missing option has its default");

    let mut h = Harness::new();
    let b = test_bible("RefBible", &["In the beginning God created the heaven and the earth."]);
    h.app.bible.current = Some(b);
    h.app.bible.query = "Genesis 1:1".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(p)));
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "News".into(), text: "one".into() }));
    let shown = |h: &Harness| -> Vec<bool> {
        h.app
            .service
            .items
            .iter()
            .map(|i| match &h.app.item_slides(i)[0].scene {
                Scene::Text(t) => t.style.show_footer,
                _ => panic!(),
            })
            .collect()
    };
    // 0.3.1: songs and texts show no title by default
    assert_eq!(shown(&h), vec![true, false, false]);
    h.app.settings.text_style.show_footer = true;
    assert_eq!(shown(&h), vec![true, true, true]);
    h.app.settings.show_bible_reference = false;
    assert_eq!(shown(&h), vec![false, true, true], "only the bible's reference is gone");
    h.app.settings.show_bible_reference = true;
    h.app.settings.text_style.show_footer = false;
    assert_eq!(shown(&h), vec![true, false, false], "songs and texts lose their title, the bible keeps its reference");
    // the settings page (Text slides) has both options, and set-setting changes the bible's
    h.app.tab = crate::app::Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::TextSlides;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Bible: show the reference"), "{:?}", h.texts);
    assert!(h.texts.iter().any(|t| t == "Songs and texts: show the title"));
    let ctx = h.ctx.clone();
    let args = crate::remote::parse_line("set-setting show_bible_reference false").unwrap().1;
    h.app.run_command("set-setting", &args, &ctx).unwrap();
    assert!(!h.app.settings.show_bible_reference);
}

// ---------------------------------------------------------------------------
// 0.3.1 (plan.txt): the Settings sections, songs edited in the Service tab, the bible
// item's search, picture previews, blue add icons, defaults

#[test]
fn settings_sections_on_the_left_data_and_about_below() {
    use crate::app::{SettingsSection, Tab};
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.settings_section, SettingsSection::General);
    // the buttons of diagramS.odg page 1, one below the other, in this order
    let labels = ["General", "Text slides", "Alerts", "Bible", "Slide marks & keyboard shortcuts", "Advanced"];
    let buttons: Vec<eframe::egui::Rect> =
        labels.iter().map(|l| h.text_rect_left_of(l, 250.0).unwrap_or_else(|| panic!("{l}: {:?}", h.texts))).collect();
    for w in buttons.windows(2) {
        assert!(w[0].center().y + 10.0 < w[1].center().y, "{buttons:?}");
        assert!((w[0].center().x - w[1].center().x).abs() < 3.0, "one column: {buttons:?}");
    }
    // the chosen section on the right of them
    let language = h.text_rect("Language").expect("General shows the language");
    assert!(language.left() > buttons[4].right(), "{language:?} {buttons:?}");
    // Data and About below everything, from the window's left edge
    let data = h.text_rect("Data").unwrap();
    let about = h.text_rect("About oh! Presenter").unwrap();
    assert!(data.top() > buttons[5].bottom() && data.top() > language.bottom());
    assert!(data.left() < buttons[0].left() && data.left() < 40.0, "{data:?}");
    assert!(about.left() > data.right() && (about.bottom() - data.bottom()).abs() < 3.0, "Data | About: {data:?} {about:?}");
    // one section at a time: a click on Alerts shows the alert settings only
    h.frame(click_at(buttons[2].center()));
    h.frame(vec![]);
    assert_eq!(h.app.settings_section, SettingsSection::Alerts);
    assert!(h.texts.iter().any(|t| t == "Default message"), "{:?}", h.texts);
    assert!(!h.texts.iter().any(|t| t == "Language"));
    assert!(h.texts.iter().any(|t| t == "About oh! Presenter"), "About stays");
    // Advanced: the advanced settings, the network outputs and the clock
    h.frame(click_at(buttons[5].center()));
    h.frame(vec![]);
    assert_eq!(h.app.settings_section, SettingsSection::Advanced);
    for t in ["Advanced settings", "Network outputs", "Clock on the output"] {
        assert!(h.texts.iter().any(|x| x == t), "{t}: {:?}", h.texts);
    }
    assert!(!h.texts.iter().any(|t| t == "Default message"));
    // Text slides › Additional info: "Songs and texts: show the title" is off by default
    h.frame(click_at(buttons[1].center()));
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Additional info"));
    assert!(h.texts.iter().any(|t| t == "Songs and texts: show the title"));
    assert!(!h.app.settings.text_style.show_footer);
    // Slide marks & keyboard shortcuts: the marks, the shortcuts and the fixed keys
    h.app.settings_section = SettingsSection::Marks;
    h.frame_with(tall());
    h.frame_with(tall());
    for t in ["Slide marks", "Keyboard shortcuts", "Fixed keys", "Tab, Shift+Tab", "Alt + …"] {
        assert!(h.texts.iter().any(|x| x == t), "{t}: {:?}", h.texts);
    }
    assert!(h.texts.iter().any(|t| t.starts_with("Search (songs; the bible tab; the selected bible item")), "Find says where it searches");
    // every section has a command name for show-tab, and back
    for s in SettingsSection::ALL {
        assert_eq!(SettingsSection::from_command_name(s.command_name()), Some(s));
    }
    crate::i18n::set_language("cs");
    assert_eq!(crate::i18n::t("settings.marks_shortcuts"), "Značky snímků a klávesové zkratky");
    assert_eq!(crate::i18n::t("settings.advanced_section"), "Pokročilé");
    crate::i18n::set_language("en");
}

/// A song with two columns, saved in the library, as the only item of the service.
fn two_column_song_in_service(h: &mut Harness) -> Song {
    let old: Vec<String> = h.app.lib.songs.iter().filter(|s| s.title == "Two columns").map(|s| s.id.clone()).collect();
    for id in old {
        h.app.lib.delete_song(&id).unwrap();
    }
    let mut song = crate::app::App::blank_song();
    song.title = "Two columns".into();
    song.parts[0].text = "jedna\ndvě\ntři\nčtyři\npět".into();
    *song.parts[0].column_text_mut(1) = "one".into();
    song.parts.push(SongPart { tag: "C".into(), number: 0, text: "refrén".into(), translations: vec!["chorus".into()] });
    h.app.lib.save_song(&song).unwrap();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song.clone())));
    h.app.settings.live_follows_selection = false;
    h.app.tab = crate::app::Tab::Service;
    h.app.select(crate::app::ItemRef::Service(0), 0);
    for _ in 0..4 {
        h.frame(vec![]);
    }
    song
}

fn item_song(h: &Harness) -> Song {
    match &h.app.service.items[0].kind {
        ItemKind::Song(s) => s.clone(),
        k => panic!("{k:?}"),
    }
}

#[test]
fn service_song_items_are_edited_in_the_middle_column() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let song = two_column_song_in_service(&mut h);
    // the texts in fields under their column names, instead of the slide pictures
    for t in ["Čeština", "English", "jedna\ndvě\ntři\nčtyři\npět", "one", "refrén", "chorus", "V1", "C"] {
        assert!(h.texts.iter().any(|x| x == t), "{t}: {:?}", h.texts);
    }
    assert!(!h.texts.iter().any(|t| t.starts_with("1  V1") || t.starts_with("2  C")), "no slide pictures: {:?}", h.texts);
    let (cs, en) = (h.text_rect("Čeština").unwrap(), h.text_rect("English").unwrap());
    assert!(en.left() > cs.right() && (en.bottom() - cs.bottom()).abs() < 3.0, "columns side by side: {cs:?} {en:?}");
    // nothing to change the columns, the title or the order
    for t in ["Add column", "on slides", "Title", "Order"] {
        assert!(!h.texts.iter().any(|x| x == t), "{t} is for the Songs tab");
    }
    // the fields of one row are equally high, as high as its longest text
    let bg = h.ctx.global_style().visuals.text_edit_bg_color();
    let mut fields: Vec<eframe::egui::Rect> = h
        .shapes
        .iter()
        .filter_map(|s| match s {
            eframe::egui::Shape::Rect(r) if r.fill == bg && r.rect.top() > cs.bottom() && r.rect.left() >= cs.left() - 10.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    fields.sort_by(|a, b| a.top().total_cmp(&b.top()).then(a.left().total_cmp(&b.left())));
    assert!(fields.len() >= 4, "{fields:?}");
    let (row1, row2) = ((fields[0], fields[1]), (fields[2], fields[3]));
    assert!((row1.0.top() - row1.1.top()).abs() < 1.0 && (row1.0.height() - row1.1.height()).abs() < 1.0, "{row1:?}");
    assert!((row2.0.height() - row2.1.height()).abs() < 1.0, "{row2:?}");
    assert!(row1.1.left() > row1.0.right(), "side by side");
    let five_lines = h.text_rect("jedna\ndvě\ntři\nčtyři\npět").unwrap();
    assert!(row1.1.height() >= five_lines.height(), "the one-line field is as high as the five lines beside it");
    assert!(row1.0.height() > row2.0.height() + 20.0, "a row with more text is higher: {row1:?} {row2:?}");
    // the Songs tab's buttons add rows: one per slide mark
    let marks: Vec<String> = h.app.settings.marks.iter().map(|m| m.display_name()).collect();
    for m in &marks {
        assert!(h.texts.iter().any(|t| t == m), "{m}: {:?}", h.texts);
    }
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    assert!(bridge.top() > row2.0.bottom(), "under the rows");
    h.frame(click_at(bridge.center()));
    let s = item_song(&h);
    assert_eq!(s.parts.len(), 3);
    assert_eq!((s.parts[2].code(), s.column_count()), ("B".to_string(), 2), "a row, never a column");
    let lib = h.app.lib.songs.iter().find(|x| x.id == song.id).unwrap();
    assert_eq!(lib.parts.len(), 3, "the library song gets the row too");
    assert!(h.app.service_dirty);
    // typing into a field (selected, then the edit key) changes the song here and in the library
    h.frame(vec![]);
    let chorus = middle_text(&h, "chorus").unwrap().1;
    h.frame(click_at(chorus.right_center() + eframe::egui::vec2(-1.0, 0.0)));
    h.frame(key(eframe::egui::Key::E, eframe::egui::Modifiers::CTRL));
    h.frame(vec![eframe::egui::Event::Text("!".into())]);
    assert_eq!(item_song(&h).parts[1].translations[0], "chorus!");
    assert_eq!(h.app.lib.songs.iter().find(|x| x.id == song.id).unwrap().parts[1].translations[0], "chorus!");
    let on_disk = crate::storage::Library::load().songs.into_iter().find(|x| x.id == song.id).unwrap();
    assert_eq!(on_disk.parts[1].translations[0], "chorus!", "saved");
    // a click on a row's code selects the part's first slide
    h.frame(vec![eframe::egui::Event::Key {
        key: eframe::egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }]);
    h.frame(vec![]);
    let c = h.text_rect("C").unwrap();
    h.frame(click_at(c.center()));
    h.frame(vec![]);
    assert_eq!((h.app.sel_item, h.app.sel_slide), (Some(ItemRef::Service(0)), 1));
    // its row is marked as selected, the other one not; the live part's code is red
    let selection = h.ctx.global_style().visuals.selection.bg_fill;
    let marked = |h: &Harness, code: &str| {
        let r = h.text_rect(code).unwrap();
        h.shapes.iter().any(|s| matches!(s, eframe::egui::Shape::Rect(x) if x.fill == selection && x.rect.contains(r.center())))
    };
    assert!(marked(&h, "C") && !marked(&h, "V1"));
    let color = |h: &Harness, code: &str| {
        let t = h.text_shapes().into_iter().find(|t| t.galley.text() == code).unwrap();
        let c = t.galley.job.sections[0].format.color;
        if c == eframe::egui::Color32::PLACEHOLDER { t.fallback_color } else { c }
    };
    assert_ne!(color(&h, "C"), crate::app::LIVE_COLOR, "not live yet");
    h.app.go_live();
    h.frame(vec![]);
    assert_eq!(color(&h, "C"), crate::app::LIVE_COLOR);
    assert_ne!(color(&h, "V1"), crate::app::LIVE_COLOR);
    // the Songs tab has the song open with unsaved changes: read-only here, and it says why
    h.app.songs.song = h.app.lib.songs.iter().find(|x| x.id == song.id).unwrap().clone();
    h.app.songs.dirty = true;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("service.song_edited_in_songs")), "{:?}", h.texts);
    let refren = h.text_rect("refrén").unwrap();
    h.frame(click_at(refren.center()));
    h.frame(vec![eframe::egui::Event::Text("X".into())]);
    assert_eq!(item_song(&h).parts[1].text, "refrén", "locked");
    let parts = item_song(&h).parts.len();
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    h.frame(click_at(bridge.center()));
    assert_eq!(item_song(&h).parts.len(), parts, "no rows added while locked");
    // saved there: editable again, and the Songs tab follows an edit made here
    h.app.songs.dirty = false;
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|t| t == &crate::i18n::t("service.song_edited_in_songs")));
    h.frame(vec![]);
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    h.frame(click_at(bridge.center()));
    assert_eq!(item_song(&h).parts.len(), parts + 1);
    assert_eq!(h.app.songs.song.parts.len(), parts + 1);
    // not in the library: read-only
    h.app.lib.delete_song(&song.id).unwrap();
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("service.song_not_saved")), "{:?}", h.texts);
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    h.frame(click_at(bridge.center()));
    assert_eq!(item_song(&h).parts.len(), parts + 1);
}

#[test]
fn a_song_items_picture_is_under_the_middle_column_and_previews_on_its_button() {
    let mut h = Harness::new();
    two_column_song_in_service(&mut h);
    let no_picture = h.pictures().len();
    assert!(h.texts.iter().any(|t| t == "🖼 Choose picture…"), "{:?}", h.texts);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("item-picture.png");
    std::fs::write(&file, png_bytes(255)).unwrap();
    let pic = crate::app::App::background_picture(&file).unwrap();
    let id = h.app.service.items[0].id.clone();
    h.app.set_background(&crate::app::backgrounds::BackgroundTarget::Item(id), Some(pic)).unwrap();
    for _ in 0..3 {
        h.frame(vec![]);
    }
    let pictures = h.pictures();
    // the preview on the button, the picture (and the item list's slide preview)
    assert!(pictures.len() >= no_picture + 2, "{pictures:?}");
    // the button shows a small preview instead of the icon
    let change = h.text_rect("Change picture…").expect("the button");
    assert!(!h.texts.iter().any(|t| t == "🖼 Change picture…"));
    let preview = pictures.iter().find(|r| (r.height() - crate::app::backgrounds::PREVIEW_H).abs() < 0.5).expect("a preview");
    assert!(preview.right() <= change.left() + 1.0 && (preview.center().y - change.center().y).abs() < 6.0, "{preview:?} {change:?}");
    // the picture, slightly blurred, under the rows and columns of the song's text
    let textured = textured_shapes(&h);
    let preview_tex = textured.iter().find(|(_, r, _)| (r.height() - crate::app::backgrounds::PREVIEW_H).abs() < 0.5).unwrap().2;
    let (big_at, big, big_tex) = *textured.iter().max_by(|a, b| a.1.width().total_cmp(&b.1.width())).unwrap();
    assert_ne!(big_tex, preview_tex, "a blurred copy, not the sharp picture of the button");
    let english = h.text_rect("English").unwrap();
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    for t in ["Čeština", "English", "refrén", "chorus", "one"] {
        // in the middle column (the item list on the left shows the slide texts too)
        let (text_at, r) = middle_text(&h, t).unwrap_or_else(|| panic!("{t}"));
        assert!(big.expand(1.0).contains_rect(r), "{t}: {r:?} not on the picture {big:?}");
        assert!(big_at < text_at, "{t}: the picture is painted under the text");
    }
    assert!(big.width() > 300.0 && big.right() >= english.right() - 1.0, "{big:?}");
    assert!(big.bottom() <= bridge.top() + 1.0, "not under the Add buttons: {big:?} {bridge:?}");
    assert_eq!(textured.iter().filter(|(_, r, _)| r.width() > 100.0).count(), 1, "no second picture below the rows");
    // a veil between the picture and the texts keeps them readable
    let first_text = h.shapes.iter().position(|s| matches!(s, eframe::egui::Shape::Text(x) if x.galley.text() == "Čeština")).unwrap();
    let veil = h.shapes[big_at + 1..first_text]
        .iter()
        .any(|s| matches!(s, eframe::egui::Shape::Rect(x) if x.rect.expand(1.0).contains_rect(big) && (100..=235).contains(&x.fill.a())));
    assert!(veil, "a semi-transparent veil over the picture");
    // each text field keeps its own background (rows and columns stay recognisable)
    for t in ["refrén", "chorus", "one"] {
        let r = middle_text(&h, t).unwrap().1;
        let field = h.shapes[big_at + 1..].iter().any(
            |s| matches!(s, eframe::egui::Shape::Rect(x) if x.rect.contains_rect(r) && x.rect.width() < big.width() && x.fill.a() > 0),
        );
        assert!(field, "{t}: a field background over the picture");
    }
    // the service's own picture: a preview on its button too
    let pic = crate::app::App::background_picture(&file).unwrap();
    h.app.set_background(&crate::app::backgrounds::BackgroundTarget::Service, Some(pic)).unwrap();
    for _ in 0..3 {
        h.frame(vec![]);
    }
    let previews = h.pictures().iter().filter(|r| (r.height() - crate::app::backgrounds::PREVIEW_H).abs() < 0.5).count();
    assert_eq!(previews, 2, "service and item buttons");
}

#[test]
fn add_icons_are_blue() {
    let mut h = Harness::new();
    two_column_song_in_service(&mut h);
    let plus: Vec<_> = h.text_shapes().into_iter().filter(|t| t.galley.text() == "➕").collect();
    // Song, Design, Text, Image, Video and the 7 row buttons
    assert!(plus.len() >= 12, "{}", plus.len());
    for t in plus {
        let color = t.override_text_color.unwrap_or_else(|| {
            let c = t.galley.job.sections[0].format.color;
            if c == eframe::egui::Color32::PLACEHOLDER { t.fallback_color } else { c }
        });
        assert_eq!(color, crate::app::ADD_COLOR, "{t:?}");
    }
    assert_eq!(crate::app::ADD_COLOR, eframe::egui::Color32::from_rgb(66, 150, 255), "blue");
    // the Add to service buttons of the other tabs
    for tab in [crate::app::Tab::Songs, crate::app::Tab::Designer] {
        h.app.tab = tab;
        h.frame(vec![]);
        h.frame(vec![]);
        let add = h.text_shapes().into_iter().filter(|t| t.galley.text() == "➕").count();
        assert!(add > 0, "{tab:?}");
    }
}

#[test]
fn a_new_song_has_a_czech_and_an_english_column() {
    let mut h = Harness::new();
    h.app.tab = crate::app::Tab::Songs;
    h.app.songs.dirty = false;
    h.app.request(crate::app::Then::NewSong);
    h.frame(vec![]);
    let names: Vec<&str> = h.app.songs.song.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Čeština", "English"]);
    assert!(h.app.songs.song.columns.iter().all(|c| c.show));
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == "Čeština") && h.texts.iter().any(|t| t == "English"), "{:?}", h.texts);
}

#[test]
fn the_bible_items_search_is_above_the_verse_shown_now() {
    use crate::app::ItemRef;
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    let (en, en2, cs) = bible_pair(&mut h);
    h.app.bible.query = "Genesis 1:1-2".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    h.app.tab = crate::app::Tab::Service;
    h.app.settings.live_follows_selection = false;
    let r = ItemRef::Service(0);
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    let (query, results) = (h.app.bible.query.clone(), h.app.bible.results.clone());
    // the field in the upper right part, straight above the verse shown now
    let hint = crate::i18n::t("bible.search_hint");
    let field = h.text_rect(&hint).unwrap_or_else(|| panic!("{:?}", h.texts));
    let now = h.text_rect("Genesis 1:1").unwrap();
    let translations = h.text_rect("Bible translation").unwrap();
    assert!(field.left() > translations.right(), "right of the translations");
    assert!(field.bottom() < now.top() && now.top() - field.bottom() < 60.0, "above the verse shown now: {field:?} {now:?}");
    assert!(h.text_rect("🔍 Search").is_some());
    // a reference opens its chapter and marks the verse; nothing goes live
    let live = h.app.live.clone();
    assert_eq!(h.app.bible_item_search(r, "Genesis 1:3").unwrap(), "Genesis 1:3");
    assert_eq!(h.app.bible_nav.found, Some((1, 1, 3)));
    assert_eq!((h.app.bible_nav.book, h.app.bible_nav.chapter), (Some(1), Some(1)));
    assert_eq!(h.app.live, live);
    // words: the verses found, in the item's translations
    let found = h.app.bible_item_search(r, "light").unwrap();
    assert!(found.contains("Genesis 1:3") && found.contains("Let there be light"), "{found}");
    // (the test bible has these verses in Genesis 1, Genesis 2 and James 1)
    assert_eq!(h.app.bible_nav.hits.len(), 3, "{found:?}");
    assert_eq!(h.app.bible_nav.hits[0].0, (1, 1, 3));
    assert!(h.app.bible_item_search(r, "nosuchwordanywhere").unwrap().contains("Nothing found"));
    // the Bible tab's search is not touched
    assert_eq!((h.app.bible.query.as_str(), h.app.bible.results.len()), (query.as_str(), results.len()));
    // typed: Ctrl+F focuses it (the tab stays), Enter searches
    h.frame(key(Key::F, Modifiers::COMMAND));
    h.frame(vec![]);
    assert_eq!(h.app.tab, crate::app::Tab::Service);
    h.app.bible_nav.search.clear();
    h.frame(vec![eframe::egui::Event::Text("Gen 1:2".into())]);
    assert_eq!(h.app.bible_nav.search, "Gen 1:2");
    h.frame(key(Key::Enter, Modifiers::NONE));
    h.frame(vec![]);
    assert_eq!(h.app.bible_nav.found, Some((1, 1, 2)));
    assert!(h.texts.iter().any(|t| t == "Genesis 1:2"), "{:?}", h.texts);
    // a found verse in the list opens it
    h.app.bible_item_search(r, "light").unwrap();
    h.frame(vec![]);
    let hit = h.text_shapes().into_iter().find(|t| t.galley.text().starts_with("Genesis 1:3  ")).map(|t| t.visual_bounding_rect()).unwrap();
    h.frame(click_at(hit.center()));
    h.frame(vec![]);
    assert_eq!(h.app.bible_nav.found, Some((1, 1, 3)));
    // the command does the same
    let ctx = h.ctx.clone();
    let args = crate::remote::parse_line("bible-item search=\"Genesis 1:2\"").unwrap().1;
    assert_eq!(h.app.run_command("bible-item", &args, &ctx).unwrap(), "Genesis 1:2");
    assert_eq!(h.app.bible_nav.found, Some((1, 1, 2)));
    // elsewhere in the Service tab Ctrl+F still goes to the songs
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "T".into(), text: "t".into() }));
    h.app.select(ItemRef::Service(1), 0);
    h.frame(vec![]);
    h.frame(key(Key::F, Modifiers::COMMAND));
    assert_eq!(h.app.tab, crate::app::Tab::Songs);
    for b in [en, en2, cs] {
        crate::bible::Bible::delete(&b.meta.id);
    }
}

#[test]
fn an_old_copy_of_a_song_in_the_service_never_overwrites_the_library_song() {
    // the service was saved; then the song got a new verse in the Songs tab (the service was
    // not open, so its copy stayed old)
    let mut h = Harness::new();
    let old = two_column_song_in_service(&mut h);
    let mut newer = old.clone();
    newer.parts.push(SongPart { tag: "V".into(), number: 2, text: "new verse".into(), translations: vec!["new".into()] });
    h.app.lib.save_song(&newer).unwrap();
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t == &crate::i18n::t("service.song_differs")), "{:?}", h.texts);
    // typing and the Add buttons do nothing to it
    let refren = h.text_rect("refrén").unwrap();
    h.frame(click_at(refren.center()));
    h.frame(vec![eframe::egui::Event::Text("X".into())]);
    let bridge = h.text_rect(&crate::i18n::t("mark.B")).unwrap();
    h.frame(click_at(bridge.center()));
    assert_eq!(item_song(&h), old);
    assert_eq!(h.app.lib.songs.iter().find(|s| s.id == old.id).unwrap(), &newer, "the library keeps the newer song");
    // the command refuses it too, until update=true
    let ctx = h.ctx.clone();
    h.app.sel_item = Some(crate::app::ItemRef::Service(0));
    let args = crate::remote::parse_line("song-item row=1 x").unwrap().1;
    assert!(h.app.run_command("song-item", &args, &ctx).unwrap_err().contains("differs"));
    // "Update from the library": the newer song, editable again
    let update = h.text_rect(&format!("⟳ {}", crate::i18n::t("service.song_update"))).unwrap();
    h.frame(click_at(update.center()));
    h.frame(vec![]);
    assert_eq!(item_song(&h), newer);
    assert!(h.texts.iter().any(|t| t == "new verse"));
    assert!(!h.texts.iter().any(|t| t == &crate::i18n::t("service.song_differs")));
    let args = crate::remote::parse_line("song-item row=3 column=2 changed").unwrap().1;
    h.app.run_command("song-item", &args, &ctx).unwrap();
    let lib = h.app.lib.songs.iter().find(|s| s.id == old.id).unwrap();
    assert_eq!((lib.parts.len(), lib.parts[2].text.as_str(), lib.parts[2].translations[0].as_str()), (3, "new verse", "changed"));
    // the same through the command's update=true
    h.app.lib.save_song(&old).unwrap();
    let args = crate::remote::parse_line("song-item update=true").unwrap().1;
    h.app.run_command("song-item", &args, &ctx).unwrap();
    assert_eq!(item_song(&h), old);
}

#[test]
fn a_short_word_in_the_bible_items_search_stops_at_the_limit() {
    use crate::app::ItemRef;
    let mut h = Harness::new();
    let words: Vec<String> = (1..=150).map(|i| format!("and verse {i}")).collect();
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let b = test_bible("Many verses", &refs);
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(b.clone());
    h.app.bible.query = "Genesis 1:1".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    let found = h.app.bible_item_search(ItemRef::Service(0), "a").unwrap();
    assert_eq!(h.app.bible_nav.hits.len(), crate::app::bible_item::SEARCH_LIMIT);
    assert!(found.starts_with("Found more than 100 verses"), "{}", found.lines().next().unwrap());
    crate::bible::Bible::delete(&b.meta.id);
}

/// Where text `t` was drawn right of the Service tab's item list: its place in the paint order
/// and its rect.
fn middle_text(h: &Harness, t: &str) -> Option<(usize, eframe::egui::Rect)> {
    h.shapes.iter().enumerate().find_map(|(i, s)| match s {
        eframe::egui::Shape::Text(x) if x.galley.text() == t && x.visual_bounding_rect().left() > 250.0 => {
            Some((i, x.visual_bounding_rect()))
        }
        _ => None,
    })
}

/// Pictures drawn in the last frame: their place in the paint order, their rect and texture.
fn textured_shapes(h: &Harness) -> Vec<(usize, eframe::egui::Rect, eframe::egui::TextureId)> {
    use eframe::egui::{Shape, TextureId};
    h.shapes
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match s {
            Shape::Mesh(m) if m.texture_id != TextureId::default() => Some((i, m.calc_bounds(), m.texture_id)),
            Shape::Rect(r) => {
                r.brush.as_ref().filter(|b| b.fill_texture_id != TextureId::default()).map(|b| (i, r.rect, b.fill_texture_id))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_background_picture_is_blurred() {
    let mut img = image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 255]));
    for y in 0..64 {
        for x in 32..64 {
            img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        }
    }
    let out = crate::render::blurred(&image::DynamicImage::ImageRgba8(img));
    assert!(out.width() > 4 && out.height() > 4);
    let y = out.height() / 2;
    let mids = (0..out.width()).filter(|&x| (40..=215).contains(&out.get_pixel(x, y)[0])).count();
    assert!(mids >= 2, "a sharp edge becomes a soft gradient: {:?}", (0..out.width()).map(|x| out.get_pixel(x, y)[0]).collect::<Vec<_>>());
    assert!(out.get_pixel(0, y)[0] < 40 && out.get_pixel(out.width() - 1, y)[0] > 215, "the colours stay");
    assert!(out.pixels().all(|p| p[3] == 255), "opaque stays opaque");
}

#[test]
fn settings_section_buttons_have_borders() {
    use crate::app::Tab;
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    h.frame(vec![]);
    for l in ["General", "Text slides", "Alerts", "Bible", "Slide marks & keyboard shortcuts", "Advanced"] {
        let label = h.text_rect_left_of(l, 250.0).unwrap_or_else(|| panic!("{l}"));
        let framed = h.shapes.iter().any(|s| {
            matches!(s, eframe::egui::Shape::Rect(r)
                if r.rect.contains_rect(label) && r.rect.width() < 260.0 && r.rect.height() < 60.0
                    && r.stroke.width >= 1.0 && r.stroke.color.a() > 0)
        });
        assert!(framed, "{l}: a visible border");
    }
}

#[test]
fn scroll_bars_are_always_shown() {
    use crate::app::{SettingsSection, Tab};
    let mut h = Harness::new();
    let scroll = h.ctx.global_style().spacing.scroll;
    assert!(scroll.dormant_handle_opacity > 0.0 && scroll.dormant_background_opacity > 0.0, "{scroll:?}");
    assert!(scroll.allocated_width() > 0.0 || scroll.floating_width >= 2.0, "at least narrow: {scroll:?}");
    // a long settings section shows its scroll bar without the pointer over it
    h.app.tab = Tab::Settings;
    h.app.settings_section = SettingsSection::Marks;
    h.frame(vec![]);
    h.frame(vec![]);
    let bar = h.shapes.iter().any(|s| {
        matches!(s, eframe::egui::Shape::Rect(r)
            if r.rect.width() >= 1.0 && r.rect.width() <= 12.0 && r.rect.height() >= 20.0 && r.rect.right() > 1300.0 && r.fill.a() > 0)
    });
    assert!(bar, "a scroll handle is drawn");
    // the dark / light switch keeps them
    h.app.settings.dark_mode = false;
    crate::app::App::apply_style(&h.ctx, &h.app.settings);
    assert!(h.ctx.global_style().spacing.scroll.dormant_handle_opacity > 0.0);
}

#[test]
fn the_bible_reference_is_shown_by_default() {
    use crate::app::{SettingsSection, Tab};
    assert!(crate::settings::Settings::default().show_bible_reference);
    let mut h = Harness::new();
    assert!(h.app.settings.show_bible_reference);
    h.app.tab = Tab::Settings;
    h.app.settings_section = SettingsSection::TextSlides;
    h.frame(vec![]);
    h.frame(vec![]);
    let check = h.text_rect("Bible: show the reference").expect("the checkbox");
    h.frame(click_at(check.center()));
    h.frame(vec![]);
    assert!(!h.app.settings.show_bible_reference, "it was checked: a click unchecks it");
    h.frame(click_at(check.center()));
    h.frame(vec![]);
    assert!(h.app.settings.show_bible_reference);
}

#[test]
fn a_chosen_bible_shows_that_it_is_being_imported() {
    use crate::app::files::{Pending, Purpose};
    let mut h = Harness::new();
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Dialog Bible") {
        crate::bible::Bible::delete(&b.id);
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/dialog-bible");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("dialog-bible.xml");
    std::fs::write(
        &file,
        r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Dialog Bible"><INFORMATION><title>Dialog Bible</title><identifier>DLG</identifier><language>en</language></INFORMATION>
<BIBLEBOOK bnumber="1"><CHAPTER cnumber="1"><VERS vnumber="1">In the beginning.</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#,
    )
    .unwrap();
    let (pending, _tx) = Pending::answered(Purpose::ImportBible, Some(vec![file.clone()]));
    h.app.file_dialog = Some(pending);
    h.frame(vec![]);
    let status = crate::i18n::tf("file.busy_bible", &[("file", "dialog-bible.xml")]);
    assert!(h.texts.iter().any(|s| s == &status), "{status}: {:?}", h.texts);
    assert!(!h.texts.iter().any(|s| s == &crate::i18n::t("file.dialog_open")));
    assert!(!crate::bible::list_bibles().iter().any(|b| b.name == "Dialog Bible"), "not imported yet");
    // then it is imported in the background (the window keeps drawing)
    wait_for(&mut h, |_h| crate::bible::list_bibles().iter().any(|b| b.name == "Dialog Bible"));
    assert!(h.app.bible.current.as_ref().is_some_and(|b| b.meta.name == "Dialog Bible"), "the imported bible is chosen");
    h.frame(vec![]);
    assert!(!h.texts.iter().any(|s| s == &status));
    // several files: the first one and how many more; a cancelled dialog shows nothing
    let other = dir.join("b.cho");
    std::fs::write(&other, "{title: B}").unwrap();
    let (pending, _tx) = Pending::answered(Purpose::ImportSongs, Some(vec![other.clone(), other.clone(), other]));
    h.app.file_dialog = Some(pending);
    h.frame(vec![]);
    let more = crate::i18n::tf("file.busy_more", &[("file", "b.cho"), ("n", "2")]);
    let status = crate::i18n::tf("file.busy_import", &[("file", &more)]);
    assert!(h.texts.iter().any(|s| s == &status), "{status}: {:?}", h.texts);
    h.frame(vec![]);
    let (pending, _tx) = Pending::answered(Purpose::OpenService, Some(vec![]));
    h.app.file_dialog = Some(pending);
    h.frame(vec![]);
    assert!(h.app.file_dialog.is_none());
    assert!(!h.texts.iter().any(|s| s.ends_with('…') && s.contains("b.cho")), "{:?}", h.texts);
    // the other kinds of work say what they do
    for (key, text) in [("file.busy_open", "Opening"), ("file.busy_save", "Saving"), ("file.busy_picture", "picture")] {
        assert!(crate::i18n::tf(key, &[("file", "x")]).contains(text), "{key}");
    }
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Dialog Bible") {
        crate::bible::Bible::delete(&b.id);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn settings_section_buttons_stay_put_under_the_pointer() {
    use crate::app::Tab;
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    h.frame(vec![]);
    h.frame(vec![]);
    let labels = ["General", "Text slides", "Alerts", "Bible", "Slide marks & keyboard shortcuts", "Advanced"];
    let layout = |h: &Harness| -> Vec<(eframe::egui::Rect, eframe::egui::Rect)> {
        labels
            .iter()
            .map(|l| {
                let label = h.text_rect_left_of(l, 250.0).unwrap_or_else(|| panic!("{l}"));
                let frame = h
                    .shapes
                    .iter()
                    .find_map(|s| match s {
                        eframe::egui::Shape::Rect(r)
                            if r.rect.contains_rect(label) && r.rect.width() < 260.0 && r.rect.height() < 80.0 && r.stroke.width >= 1.0 =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{l}: its frame"));
                (label, frame)
            })
            .collect()
    };
    let still = layout(&h);
    for (i, (label, _)) in still.iter().enumerate() {
        h.frame(vec![eframe::egui::Event::PointerMoved(label.center())]);
        h.frame(vec![]);
        h.frame(vec![]);
        let now = layout(&h);
        for (j, ((a, fa), (b, fb))) in still.iter().zip(&now).enumerate() {
            let same = |x: &eframe::egui::Rect, y: &eframe::egui::Rect| (x.min - y.min).length() < 0.01 && (x.max - y.max).length() < 0.01;
            assert!(same(a, b) && same(fa, fb), "pointer over {}: {} moved {a:?}/{fa:?} -> {b:?}/{fb:?}", labels[i], labels[j]);
        }
    }
}

#[test]
fn service_song_cells_are_selected_then_edited_with_the_edit_key() {
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::{Event, Key, Modifiers};
    let mut h = Harness::new();
    let song = two_column_song_in_service(&mut h);
    let ctrl_shift = Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    assert_eq!(Action::EditCell.defaults(), vec![KeyBinding::ctrl(Key::E)]);
    assert_eq!(Action::CopyCell.defaults(), vec![KeyBinding::ctrl_shift(Key::C)]);
    let sc = crate::shortcuts::Shortcuts::default();
    for a in [Action::EditCell, Action::CopyCell] {
        for b in sc.bindings(a) {
            assert!(sc.conflicts(&b, a).is_empty(), "{a:?} {b}");
        }
    }
    // the buttons do what the keys do
    for b in [crate::i18n::t("service.edit_cell"), crate::i18n::t("service.copy_cell")] {
        assert!(h.texts.iter().any(|t| t.contains(&b)), "{b}: {:?}", h.texts);
    }
    // nothing selected: the keys only say so
    assert_eq!(h.app.service_cell, None);
    h.frame(key(Key::E, Modifiers::CTRL));
    assert!(!h.app.service_cell_editing);
    assert_eq!(h.app.status.as_ref().map(|s| s.0.clone()), Some(crate::i18n::t("service.no_cell")));
    h.frame(key(Key::C, ctrl_shift));
    assert!(h.copied.is_empty());
    // a click selects a cell (framed); typing changes nothing
    let chorus = middle_text(&h, "chorus").unwrap().1;
    h.frame(click_at(chorus.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((1, 1)));
    let sel = h.ctx.global_style().visuals.selection.stroke.color;
    let framed = h.shapes.iter().any(
        |s| matches!(s, eframe::egui::Shape::Rect(r) if r.rect.contains_rect(chorus) && r.stroke.width >= 2.0 && r.stroke.color == sel),
    );
    assert!(framed, "the selected cell has a frame");
    let (sel_item, sel_slide, live) = (h.app.sel_item, h.app.sel_slide, h.app.live_pos);
    h.frame(vec![Event::Text("X".into())]);
    assert_eq!(item_song(&h).parts[1].translations[0], "chorus", "read-only until the edit key");
    assert_eq!((h.app.sel_item, h.app.sel_slide, h.app.live_pos), (sel_item, sel_slide, live), "a cell click leaves the slides alone");
    // Ctrl+Shift+C copies its text
    h.frame(key(Key::C, ctrl_shift));
    assert_eq!(h.copied, vec!["chorus".to_string()]);
    assert!(h.app.status.as_ref().is_some_and(|s| s.0.contains("chorus")));
    // the edit key: typing goes into the cell (at its end), and through to the library
    h.frame(key(Key::E, Modifiers::CTRL));
    assert!(h.app.service_cell_editing);
    h.frame(vec![]);
    h.frame(vec![Event::Text("!".into())]);
    assert_eq!(item_song(&h).parts[1].translations[0], "chorus!");
    let on_disk = crate::storage::Library::load().songs.into_iter().find(|x| x.id == song.id).unwrap();
    assert_eq!(on_disk.parts[1].translations[0], "chorus!");
    // Esc ends editing
    h.frame(key(Key::Escape, Modifiers::NONE));
    h.frame(vec![]);
    assert!(!h.app.service_cell_editing);
    h.frame(vec![Event::Text("?".into())]);
    assert_eq!(item_song(&h).parts[1].translations[0], "chorus!");
    // the edit key again turns it on and off
    h.frame(key(Key::E, Modifiers::CTRL));
    assert!(h.app.service_cell_editing);
    h.frame(key(Key::E, Modifiers::CTRL));
    h.frame(vec![]);
    assert!(!h.app.service_cell_editing);
    // the copy works in another cell, also the five lines of the first one
    let jedna = middle_text(&h, "jedna\ndvě\ntři\nčtyři\npět").unwrap().1;
    h.frame(click_at(jedna.center()));
    h.frame(key(Key::C, ctrl_shift));
    assert_eq!((h.app.service_cell, h.copied.clone()), (Some((0, 0)), vec!["jedna\ndvě\ntři\nčtyři\npět".to_string()]));
    // locked (the library has a newer song): the edit key tells why, nothing becomes editable
    let mut newer = item_song(&h);
    newer.parts[0].text = "newer".into();
    h.app.lib.save_song(&newer).unwrap();
    h.frame(vec![]);
    h.frame(key(Key::E, Modifiers::CTRL));
    assert!(!h.app.service_cell_editing);
    assert_eq!(h.app.status.as_ref().map(|s| s.0.clone()), Some(crate::i18n::t("service.song_differs")));
    h.frame(key(Key::C, ctrl_shift));
    assert_eq!(h.copied, vec!["jedna\ndvě\ntři\nčtyři\npět".to_string()], "copying works on a locked song");
    // listed in Settings › Slide marks & keyboard shortcuts; old settings get the keys
    h.app.tab = crate::app::Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::Marks;
    h.frame_with(tall());
    h.frame_with(tall());
    for a in [Action::EditCell, Action::CopyCell] {
        assert!(h.texts.iter().any(|t| t == &crate::i18n::t(&a.label_key())), "{a:?}");
    }
    let mut old = crate::settings::Settings::default();
    old.shortcuts.map.remove(&Action::EditCell);
    old.shortcuts.map.remove(&Action::CopyCell);
    old.upgrade_shortcuts();
    assert_eq!(old.shortcuts.bindings(Action::EditCell), Action::EditCell.defaults());
    assert!(old.shortcuts.map.contains_key(&Action::CopyCell));
}

/// Draws frames until `done` (a background job), at most 20 s.
fn wait_for(h: &mut Harness, done: impl Fn(&Harness) -> bool) {
    let start = std::time::Instant::now();
    while !done(h) {
        assert!(start.elapsed() < std::time::Duration::from_secs(20), "timed out");
        h.frame(vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn commands_are_answered_without_drawing_the_window() {
    let h = Harness::new();
    let sender = h.app.remote_sender(&h.ctx);
    let call = std::thread::spawn(move || sender.call("status", serde_json::Map::new(), std::time::Duration::from_secs(10)));
    let mut h = h;
    let start = std::time::Instant::now();
    while !call.is_finished() {
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "no answer without a frame");
        // what eframe runs while the window is minimized: no ui pass
        h.app.logic_tick(&h.ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let answer = call.join().unwrap().unwrap();
    assert!(answer.contains("live"), "{answer}");
}

/// A file of `size` bytes that takes no room on the disk (sparse).
fn sparse_file(name: &str, size: u64) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/big-files");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let f = std::fs::File::create(&path).unwrap();
    f.set_len(size).unwrap();
    path
}

#[test]
fn files_too_big_are_refused_before_they_are_read() {
    test_home();
    use crate::storage::{MAX_DOCUMENT, MAX_PICTURE, human_size};
    assert_eq!((MAX_DOCUMENT, MAX_PICTURE), (256 << 20, 64 << 20));
    let too_big = |name: &str, size: u64, max: u64| {
        crate::i18n::tf("file.too_big", &[("file", name), ("size", &human_size(size)), ("max", &human_size(max))])
    };
    let start = std::time::Instant::now();
    let bible = sparse_file("big.xml", 300 << 20);
    assert_eq!(crate::bible::import_file(&bible).unwrap_err(), too_big("big.xml", 300 << 20, MAX_DOCUMENT));
    assert_eq!(crate::bible::import_file_with_progress(&bible, &|_, _| {}).unwrap_err(), too_big("big.xml", 300 << 20, MAX_DOCUMENT));
    let song = sparse_file("big.cho", 300 << 20);
    assert_eq!(formats::import_song_file(&song).unwrap_err(), too_big("big.cho", 300 << 20, MAX_DOCUMENT));
    let picture = sparse_file("big.png", 100 << 20);
    assert_eq!(formats::read_image_file(&picture).unwrap_err(), too_big("big.png", 100 << 20, MAX_PICTURE));
    assert_eq!(crate::storage::read_limited(&song, MAX_DOCUMENT).unwrap_err(), too_big("big.cho", 300 << 20, MAX_DOCUMENT));
    assert!(start.elapsed() < std::time::Duration::from_secs(2), "refused without reading: {:?}", start.elapsed());
    // a small one is read
    let small = sparse_file("small.txt", 10);
    assert_eq!(crate::storage::read_limited(&small, MAX_DOCUMENT).unwrap(), vec![0u8; 10]);
    assert_eq!(human_size(300 << 20), "315 MB");
    assert_eq!(human_size(1500), "1.5 kB");
    let _ = std::fs::remove_dir_all(bible.parent().unwrap());
}

#[test]
fn services_with_big_media_open_and_save_part_by_part() {
    test_home();
    // a service whose media is bigger than a picture may be: copied, not refused
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/big-media");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let media: Vec<u8> = (0..(crate::storage::MAX_PICTURE as usize + 4096)).map(|i| (i % 251) as u8).collect();
    let name = crate::storage::store_media_bytes(&media, "mp4").unwrap();
    let mut service = Service::default();
    service.items.push(ServiceItem::new(ItemKind::Video(Video {
        title: "Big".into(),
        media: name.clone(),
        poster: None,
        duration: 0.0,
        looped: false,
        muted: false,
    })));
    let file = dir.join("big.ohsvc");
    formats::save_service(&file, &service).unwrap();
    std::fs::remove_file(crate::storage::media_path(&name)).unwrap();
    let back = formats::load_service(&file).unwrap();
    assert_eq!(back.items.len(), 1);
    assert_eq!(std::fs::read(crate::storage::media_path(&name)).unwrap(), media, "the media came back whole");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bibles_are_read_part_by_part_with_progress() {
    test_home();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/progress");
    std::fs::create_dir_all(&dir).unwrap();
    let verses: String = (1..=3000).map(|v| format!("<VERS vnumber=\"{v}\">Verse number {v} of the progress test bible.</VERS>")).collect();
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><XMLBIBLE biblename="Progress"><INFORMATION><title>Progress</title><language>en</language></INFORMATION><BIBLEBOOK bnumber="1"><CHAPTER cnumber="1">{verses}</CHAPTER></BIBLEBOOK></XMLBIBLE>"#
    );
    let file = dir.join("progress.xml");
    std::fs::write(&file, &xml).unwrap();
    let calls = std::cell::RefCell::new(Vec::new());
    let b = crate::bible::import_file_with_progress(&file, &|read, total| calls.borrow_mut().push((read, total))).unwrap();
    assert_eq!(b.verse_count(), 3000);
    let calls = calls.into_inner();
    assert!(calls.len() >= 3, "part by part: {}", calls.len());
    assert!(calls.windows(2).all(|w| w[0].0 <= w[1].0), "never backwards");
    assert_eq!(calls.last().copied(), Some((xml.len() as u64, xml.len() as u64)));
    assert_eq!(crate::i18n::tf("bible.import_progress", &[("file", "kjv.xml"), ("percent", "45")]), "Importing the bible kjv.xml… 45 %");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn import_bible_command_imports_in_the_background() {
    let mut h = Harness::new();
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Command Bible") {
        crate::bible::Bible::delete(&b.id);
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-home/import-bible");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("command.xml");
    std::fs::write(
        &file,
        r#"<?xml version="1.0"?><XMLBIBLE biblename="Command Bible"><INFORMATION><title>Command Bible</title><language>en</language></INFORMATION><BIBLEBOOK bnumber="1"><CHAPTER cnumber="1"><VERS vnumber="1">In the beginning.</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#,
    )
    .unwrap();
    let out = cmd(&mut h, &format!("import-bible '{}'", file.display())).unwrap();
    assert!(out.contains("command.xml"), "{out}");
    wait_for(&mut h, |h| h.app.bible.bibles.iter().any(|b| b.name == "Command Bible"));
    assert!(cmd(&mut h, "list-bibles").unwrap().contains("Command Bible"));
    assert!(cmd(&mut h, "import-bible /no/such/bible.xml").is_err());
    let big = sparse_file("huge.xml", 300 << 20);
    assert!(cmd(&mut h, &format!("import-bible '{}'", big.display())).unwrap_err().contains("huge.xml"));
    assert!(crate::remote::spec("import-bible").is_some_and(|s| s.params.iter().any(|p| p.name == "file" && p.required)));
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Command Bible") {
        crate::bible::Bible::delete(&b.id);
    }
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(big.parent().unwrap());
}

#[test]
fn the_code_is_split_by_topic_and_has_no_compatibility_code() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lines = std::fs::read_to_string(root.join("src/app/mod.rs")).unwrap().lines().count();
    assert!(lines < 2000, "src/app/mod.rs has {lines} lines");
    for f in ["src/app/file_ops.rs", "src/app/dialogs.rs", "src/app/output_window.rs"] {
        assert!(root.join(f).is_file(), "{f}");
    }
    let mut sources = Vec::new();
    for dir in ["src", "src/app", "src/remote", "web/src"] {
        for e in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("tests.rs") {
                sources.push((p.clone(), std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    for gone in ["old_defaults", "fill_missing_languages", "languages_filled", "fn from_json", "KEY_V1", "import_v1", "fn add_song_row"] {
        for (p, src) in &sources {
            assert!(!src.contains(gone), "{gone} in {}", p.display());
        }
    }
    // the song rows are one piece of code for both editions
    let mut s = Song::new();
    s.add_row("V");
    s.add_row("C");
    s.add_row("V");
    s.add_row("C");
    assert_eq!(s.parts.iter().map(|p| p.code()).collect::<Vec<_>>(), ["V1", "C", "V2", "C2"]);
    s.parts[0].text = "one\ntwo".into();
    assert_eq!(s.rows_listing(), "1. V1: one / two\n2. C: \n3. V2: \n4. C2: ");
}

/// plan: ↑ ↓ (and the other slide keys, the ⏮ ⏭ buttons, next-slide / prev-slide) move between
/// the cells of a song and the verses of a bible item only; Ctrl+↑ ↓ move between items. Other
/// items (text, pictures, videos) still go on to the next / previous item.
#[test]
fn ui_slide_keys_stay_inside_song_and_bible_items() {
    use crate::app::{ItemRef, Tab};
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    assert!(Action::NextItem.defaults().contains(&KeyBinding::ctrl(Key::ArrowDown)));
    assert!(Action::PrevItem.defaults().contains(&KeyBinding::ctrl(Key::ArrowUp)));
    let bible = Passage {
        reference: "X 1:1-2".into(),
        version: "NOPE".into(),
        verses: vec![
            PassageVerse { book: "X".into(), chapter: 1, verse: 1, text: "first verse".into(), ..Default::default() },
            PassageVerse { book: "X".into(), chapter: 1, verse: 2, text: "second verse".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "Before".into(), text: "a\n---\nb".into() }));
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.service.items.push(ServiceItem::new(ItemKind::Bible(bible)));
    h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: "After".into(), text: "c\n---\nd".into() }));
    h.app.tab = Tab::Service;
    h.frame(vec![]);
    // the last cell of the song: B (slide 6, the chorus sung again, is no cell of its own:
    // plan round 7)
    let song_last = 5;
    let bible_last = h.app.slides_of(ItemRef::Service(2)).len() - 1;
    assert!(bible_last >= 1, "two verses, two slides");
    let at = |h: &Harness| (h.app.sel_item, h.app.sel_slide);
    for (r, last) in [(ItemRef::Service(1), song_last), (ItemRef::Service(2), bible_last)] {
        // the keys
        h.app.select(r, last);
        for k in [Key::ArrowDown, Key::ArrowRight, Key::PageDown] {
            h.press(k);
            assert_eq!(at(&h), (Some(r), last), "{k:?} at the end of {r:?}");
        }
        h.app.select(r, 0);
        for k in [Key::ArrowUp, Key::ArrowLeft, Key::PageUp] {
            h.press(k);
            assert_eq!(at(&h), (Some(r), 0), "{k:?} at the start of {r:?}");
        }
        // inside the item they still step
        h.press(Key::ArrowDown);
        assert_eq!(at(&h), (Some(r), 1));
        h.press(Key::ArrowUp);
        assert_eq!(at(&h), (Some(r), 0));
        // the buttons and the commands do the same
        h.app.step_slide(false);
        assert_eq!(at(&h), (Some(r), 0), "⏮ at the start of {r:?}");
        cmd(&mut h, "prev-slide").unwrap();
        assert_eq!(at(&h), (Some(r), 0), "prev-slide at the start of {r:?}");
        h.app.select(r, last);
        h.app.step_slide(true);
        assert_eq!(at(&h), (Some(r), last), "⏭ at the end of {r:?}");
        cmd(&mut h, "next-slide").unwrap();
        assert_eq!(at(&h), (Some(r), last), "next-slide at the end of {r:?}");
    }
    // Ctrl+↓ / Ctrl+↑ (and next-item / prev-item) move between the items
    h.app.select(ItemRef::Service(1), 2);
    h.frame(key(Key::ArrowDown, Modifiers::COMMAND));
    assert_eq!(at(&h), (Some(ItemRef::Service(2)), 0));
    h.frame(key(Key::ArrowUp, Modifiers::COMMAND));
    assert_eq!(at(&h), (Some(ItemRef::Service(1)), 0));
    cmd(&mut h, "next-item").unwrap();
    assert_eq!(at(&h), (Some(ItemRef::Service(2)), 0));
    cmd(&mut h, "prev-item").unwrap();
    assert_eq!(at(&h), (Some(ItemRef::Service(1)), 0));
    // other items still go on to the next / previous one
    h.app.select(ItemRef::Service(0), 1);
    h.press(Key::ArrowDown);
    assert_eq!(at(&h), (Some(ItemRef::Service(1)), 0), "a text item goes on to the next item");
    h.app.select(ItemRef::Service(3), 0);
    h.press(Key::ArrowUp);
    assert_eq!(at(&h), (Some(ItemRef::Service(2)), bible_last), "a text item goes back to the previous item");
    // Settings › keyboard shortcuts says so, in both languages
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::Marks;
    h.frame_with(tall());
    h.frame_with(tall());
    for k in ["action.NextSlide", "action.NextItem", "settings.slide_keys_in_item"] {
        let text = crate::i18n::t(k);
        assert!(h.texts.iter().any(|t| t == &text), "{k}: {text}: {:?}", h.texts);
    }
    assert!(crate::i18n::t("action.NextSlide").contains("cell"), "{}", crate::i18n::t("action.NextSlide"));
}

/// plan: in live mode the selected cell of a song item follows the projected slide, and a
/// click on a cell projects its row (also `song-item select`). Live mode off: as before.
#[test]
fn ui_song_cell_follows_the_projection_in_live_mode() {
    use crate::app::ItemRef;
    use eframe::egui::Key;
    let mut h = Harness::new();
    let _song = two_column_song_in_service(&mut h);
    let r = ItemRef::Service(0);
    // rows: V1 (jedna… / one), C (refrén / chorus); slides: V1, C
    let row_of = |h: &Harness, slide: usize| -> usize {
        let slides = h.app.slides_of(r);
        let tag = slides[slide].tag.clone().unwrap();
        item_song(h).parts.iter().position(|p| p.tag == tag).unwrap()
    };
    // live mode off: the keys leave the cell where it is
    h.app.select_cell(0, 1).unwrap();
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.sel_slide, 1);
    assert_eq!(h.app.service_cell, Some((0, 1)), "no sync without live mode");
    // live mode on: the cell moves to the projected row, keeping its column
    h.app.set_live_mode(true);
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 0)));
    assert_eq!(h.app.service_cell, Some((row_of(&h, 0), 1)));
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 1)));
    assert_eq!(h.app.service_cell, Some((row_of(&h, 1), 1)), "↓: the cell follows");
    h.press(Key::Home);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((row_of(&h, 0), 1)), "Home: the cell follows");
    // no cell selected yet: the first column
    h.app.service_cell = None;
    cmd(&mut h, "select-slide 2").unwrap();
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((row_of(&h, 1), 0)), "select-slide: the cell follows (column 1)");
    // a click on a cell projects its row
    h.frame(vec![]);
    let one = middle_text(&h, "one").unwrap().1;
    h.frame(click_at(one.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((0, 1)));
    assert_eq!(h.app.live_pos, Some((r, 0)), "the clicked row is projected");
    assert_eq!(row_of(&h, 0), 0);
    let Scene::Text(t) = &h.app.live else { panic!("{:?}", h.app.live) };
    assert!(t.text.contains("jedna"), "{}", t.text);
    // the same from MCP / the command line
    cmd(&mut h, "song-item select=true row=2 column=2").unwrap();
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((1, 1)));
    assert_eq!(h.app.live_pos, Some((r, 1)), "song-item select projects the row in live mode");
    // copying another cell does not change what is projected
    cmd(&mut h, "song-item copy=true row=1 column=1").unwrap();
    assert_eq!(h.app.live_pos, Some((r, 1)));
    // editing a cell is not disturbed by the sync
    h.app.select_cell(1, 1).unwrap();
    h.app.toggle_cell_edit();
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.service_cell_editing);
    assert_eq!(h.app.service_cell, Some((1, 1)));
    h.app.toggle_cell_edit();
    // live mode off again: a click selects only the cell
    h.app.set_live_mode(false);
    h.frame(vec![]);
    let jedna = middle_text(&h, "jedna\ndvě\ntři\nčtyři\npět").unwrap().1;
    h.frame(click_at(jedna.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((0, 0)));
    assert_eq!(h.app.live_pos, Some((r, 1)), "live mode off: a click projects nothing");
}

/// plan: Settings › Bible offers the bible import (also with no bible installed).
#[test]
fn settings_bible_section_imports_bibles() {
    use crate::app::Tab;
    let mut h = Harness::new();
    h.app.tab = Tab::Settings;
    h.app.settings_section = crate::app::SettingsSection::Bible;
    let saved = std::mem::take(&mut h.app.bible.bibles);
    h.frame(vec![]);
    h.frame(vec![]);
    let label = crate::i18n::t("settings.bible_import");
    assert!(h.texts.iter().any(|t| t.contains(&label)), "{label}: {:?}", h.texts);
    h.app.bible.bibles = saved;
    h.frame(vec![]);
    assert!(h.texts.iter().any(|t| t.contains(&label)), "{label}: {:?}", h.texts);
    // the command of the button
    assert!(crate::remote::COMMANDS.iter().any(|c| c.name == "import-bible"));
}

// ---------------------------------------------------------------------------
// plan 0.3.2 round 6

/// plan: a mark key goes to the first slide of a name that is there several times (C, C, C:
/// always the first chorus); differently named slides (V1, V2, …) are cycled through, each at
/// its first slide (never the second page of V2). `song-item mark=` does the same.
#[test]
fn ui_mark_keys_go_to_the_first_of_a_name_and_cycle_between_names() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = Tab::Service;
    // slides: V1 C V2a V2b C B C
    h.app.select(ItemRef::Service(0), 5);
    h.frame(vec![]);
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "from B: the first chorus");
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "the same name again: stays on the first");
    h.app.select(ItemRef::Service(0), 6);
    h.frame(vec![]);
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "from the last chorus: the first one");
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 0, "V1");
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 2, "V2 at its first page");
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 0, "back to V1, never V2's second page");
    h.app.select(ItemRef::Service(0), 3);
    h.frame(vec![]);
    h.press(Key::V);
    assert_eq!(h.app.sel_slide, 0, "from V2's second page: on to V1");
    // the command does the same as the key
    let ctx = h.ctx.clone();
    h.app.select(ItemRef::Service(0), 6);
    let args = crate::remote::parse_line("song-item mark=C").unwrap().1;
    h.app.run_command("song-item", &args, &ctx).unwrap();
    assert_eq!(h.app.sel_slide, 1);
    let args = crate::remote::parse_line("song-item mark=V").unwrap().1;
    h.app.run_command("song-item", &args, &ctx).unwrap();
    assert_eq!(h.app.sel_slide, 0);
    h.app.run_command("song-item", &args, &ctx).unwrap();
    assert_eq!(h.app.sel_slide, 2);
}

/// A bible for typing in the bible item's lists: Genesis (12 chapters of 12 verses), Exodus,
/// Galatians and Titus, made the current bible. Returns it and the service item with
/// Genesis 1:1-3.
fn typing_bible(h: &mut Harness) -> (crate::bible::Bible, crate::app::ItemRef) {
    use crate::bible::*;
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Typing EN") {
        crate::bible::Bible::delete(&b.id);
    }
    let chapter = |book: u32, n: u32, verses: u32| Chapter {
        number: n,
        verses: (1..=verses)
            .map(|v| Verse { number: v, text: format!("And the word {book} {n} {v} was with them in the beginning.") })
            .collect(),
    };
    let book = |number: u32, chapters: u32, verses: u32| Book {
        number,
        name: String::new(),
        abbrev: String::new(),
        chapters: (1..=chapters).map(|c| chapter(number, c, verses)).collect(),
    };
    let mut meta = new_meta("Typing EN", "TYP", "");
    meta.language = "en".into();
    let b = Bible::new(meta, vec![book(1, 12, 12), book(2, 2, 3), book(48, 2, 3), book(56, 1, 3)]);
    b.save().unwrap();
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(b.clone());
    h.app.bible_cache.clear();
    h.app.bible.query = "Genesis 1:1-3".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    h.app.settings.verses_per_slide = 1;
    h.app.tab = crate::app::Tab::Service;
    let r = crate::app::ItemRef::Service(h.app.service.items.len() - 1);
    h.app.select(r, 0);
    for _ in 0..3 {
        h.frame(vec![]);
    }
    (b, r)
}

/// The bible item's book list entry `name` (the left column of its lists).
fn book_entry(h: &Harness, name: &str) -> Option<eframe::egui::Rect> {
    h.text_shapes()
        .into_iter()
        .filter(|t| t.galley.text() == name)
        .map(|t| t.visual_bounding_rect())
        .max_by(|a, b| a.top().total_cmp(&b.top()))
}

/// The bible item's chapter list entry `n` (right of the book list starting at `books_left`).
fn chapter_entry(h: &Harness, books_left: f32, n: u32) -> Option<eframe::egui::Rect> {
    h.text_shapes()
        .into_iter()
        .map(|t| (t.galley.text(), t.visual_bounding_rect()))
        .find(|(t, r)| *t == n.to_string() && r.left() > books_left + 100.0 && r.left() < books_left + 240.0)
        .map(|(_, r)| r)
}

/// The bible item's verse `n` in the chapter's text (right of the chapter list).
fn verse_entry(h: &Harness, books_left: f32, n: u32) -> Option<eframe::egui::Rect> {
    h.text_shapes()
        .into_iter()
        .map(|t| (t.galley.text(), t.visual_bounding_rect()))
        .find(|(t, r)| t.starts_with(&format!("{n}  And the word")) && r.left() > books_left + 180.0)
        .map(|(_, r)| r)
}

/// plan: in a bible item (Service tab) typing a book's first letters goes to it (the same
/// letter again: the next book with it), digits typed quickly go to a chapter / verse.
#[test]
fn ui_typing_in_the_bible_items_lists_goes_to_books_chapters_and_verses() {
    use eframe::egui::Key;
    let mut h = Harness::new();
    let (bible, _r) = typing_bible(&mut h);
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    let genesis = book_entry(&h, "Genesis").unwrap_or_else(|| panic!("{:?}", h.texts));
    let left = genesis.left();
    // the book list is used: a click on its entry
    h.frame(click_at(genesis.center()));
    h.frame(vec![]);
    let (live, live_pos, slide) = (h.app.live.clone(), h.app.live_pos, h.app.sel_slide);
    let book = |h: &Harness| h.app.bible_nav.book;
    h.press(Key::G);
    h.frame(vec![]);
    assert_eq!(book(&h), Some(48), "g from Genesis: Galatians");
    h.press(Key::G);
    h.frame(vec![]);
    assert_eq!(book(&h), Some(1), "g again: back to Genesis");
    h.press(Key::T);
    h.frame(vec![]);
    assert_eq!(book(&h), Some(56), "t: Titus");
    // E is a mark key and L is live mode elsewhere: here they are letters of books
    h.press(Key::E);
    h.frame(vec![]);
    assert_eq!(book(&h), Some(2), "e: Exodus");
    h.press(Key::G);
    h.frame(vec![]);
    assert_eq!(book(&h), Some(1), "g from Exodus: Genesis first");
    h.press(Key::L);
    h.frame(vec![]);
    assert!(!h.app.settings.live_follows_selection, "L typed into the book list is not live mode");
    // the chapter list: 1, 2 typed quickly = chapter 12
    let one = chapter_entry(&h, left, 1).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(one.center()));
    h.frame(vec![]);
    h.press(Key::Num1);
    h.press(Key::Num2);
    h.frame(vec![]);
    assert_eq!((h.app.bible_nav.book, h.app.bible_nav.chapter), (Some(1), Some(12)), "chapter 12");
    // the verses: a click (live mode off: nothing goes live), then 1, 1 = verse 11
    let three = verse_entry(&h, left, 3).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(three.center()));
    h.frame(vec![]);
    h.press(Key::Num1);
    h.press(Key::Num1);
    h.frame(vec![]);
    assert_eq!(h.app.bible_nav.found, Some((1, 12, 11)), "verse 11 is marked");
    assert_eq!((h.app.live.clone(), h.app.live_pos, h.app.sel_slide), (live, live_pos, slide), "nothing went live");
    // the command chooses a book as well
    let ctx = h.ctx.clone();
    let args = crate::remote::parse_line("bible-item book=Gal").unwrap().1;
    h.app.run_command("bible-item", &args, &ctx).unwrap();
    assert_eq!(h.app.bible_nav.book, Some(48));
    crate::bible::Bible::delete(&bible.meta.id);
}

/// plan: Ctrl+D pins the bible item's passage in the Service tab too; with live mode off a
/// clicked verse is only selected (Enter shows it), with live mode on it goes live at once.
#[test]
fn ui_bible_item_click_without_live_mode_and_ctrl_d() {
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    let (bible, r) = typing_bible(&mut h);
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    let left = book_entry(&h, "Genesis").unwrap().left();
    let before = (h.app.live.clone(), h.app.live_pos);
    // a verse of the passage: selected, not live
    let two = verse_entry(&h, left, 2).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(two.center()));
    h.frame(vec![]);
    assert_eq!(h.app.bible_now(r), Some((1, 1, 2)));
    assert_eq!((h.app.live.clone(), h.app.live_pos), before.clone(), "live mode off: a click shows nothing live");
    h.press(Key::Enter);
    assert_eq!(h.app.live_pos, Some((r, 1)), "Enter shows it");
    // a verse outside the passage: chosen, not live; Enter shows it
    let before = (h.app.live.clone(), h.app.live_pos);
    let ch2 = chapter_entry(&h, left, 2).unwrap();
    h.frame(click_at(ch2.center()));
    h.frame(vec![]);
    let three = verse_entry(&h, left, 3).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(three.center()));
    h.frame(vec![]);
    assert_eq!(h.app.bible_now(r), Some((1, 2, 3)));
    assert_eq!((h.app.live.clone(), h.app.live_pos), before, "outside the passage: not live either");
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(h.app.bible_outside_live(), Some((r, (1, 2, 3))), "Enter shows the chosen verse");
    // live mode on: a click goes live at once
    h.app.settings.live_follows_selection = true;
    h.frame(vec![]);
    let one = verse_entry(&h, left, 1).unwrap();
    h.frame(click_at(one.center()));
    h.frame(vec![]);
    assert_eq!(h.app.bible_outside_live(), Some((r, (1, 2, 1))));
    // Ctrl+D pins the passage (the command pin=true toggles it back)
    h.app.select(r, 0);
    h.frame(vec![]);
    let reference = match &h.app.service.items[0].kind {
        ItemKind::Bible(p) => p.reference.clone(),
        k => panic!("{k:?}"),
    };
    h.app.bible.bookmarks.pins.retain(|p| p.bible != bible.meta.id);
    h.frame(key(Key::D, Modifiers::COMMAND));
    assert!(h.app.bible.bookmarks.is_pinned(&reference, &bible.meta.id), "Ctrl+D in the Service tab");
    let ctx = h.ctx.clone();
    let args = crate::remote::parse_line("bible-item pin=true").unwrap().1;
    h.app.run_command("bible-item", &args, &ctx).unwrap();
    assert!(!h.app.bible.bookmarks.is_pinned(&reference, &bible.meta.id), "pin=true toggles it");
    // the command follows live mode as a click does
    h.app.settings.live_follows_selection = false;
    let before = (h.app.live.clone(), h.app.live_pos);
    let args = crate::remote::parse_line("bible-item chapter=3 verse=4").unwrap().1;
    h.app.run_command("bible-item", &args, &ctx).unwrap();
    assert_eq!(h.app.bible_now(r), Some((1, 3, 4)));
    assert_eq!((h.app.live.clone(), h.app.live_pos), before, "live mode off: the command shows nothing live");
    crate::bible::Bible::delete(&bible.meta.id);
}

/// plan: a new song row gets the focus at once — the Service tab: its first cell, being edited
/// (also with `song-item add=`); the Songs tab: its text field.
#[test]
fn ui_a_new_song_row_gets_the_focus() {
    use eframe::egui::Event;
    let mut h = Harness::new();
    two_column_song_in_service(&mut h);
    let verse = book_entry(&h, &crate::i18n::t("mark.V")).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(verse.center()));
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell, Some((2, 0)), "the new row's first cell is selected");
    assert!(h.app.service_cell_editing, "…and being edited");
    h.frame(vec![Event::Text("new words".into())]);
    h.frame(vec![]);
    assert_eq!(item_song(&h).parts[2].text, "new words");
    // the command does the same
    let ctx = h.ctx.clone();
    h.app.service_cell_editing = false;
    let args = crate::remote::parse_line("song-item add=C").unwrap().1;
    h.app.run_command("song-item", &args, &ctx).unwrap();
    assert_eq!(h.app.service_cell, Some((3, 0)));
    assert!(h.app.service_cell_editing);
    // the Songs tab: the new part's text field takes the typing
    h.app.service_cell_editing = false;
    h.app.tab = crate::app::Tab::Songs;
    h.app.songs.song = sample_song();
    h.frame(vec![]);
    h.frame(vec![]);
    let n = h.app.songs.song.parts.len();
    let verse = book_entry(&h, &crate::i18n::t("mark.V")).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(verse.center()));
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.songs.song.parts.len(), n + 1);
    h.frame(vec![Event::Text("typed".into())]);
    h.frame(vec![]);
    assert_eq!(h.app.songs.song.parts[n].text, "typed", "the new part's field has the focus");
}

/// plan: a key for going to item number N of the service (J, then one or two digits).
#[test]
fn ui_j_and_a_number_go_to_that_item() {
    use crate::app::{ItemRef, Tab};
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::Key;
    let mut h = Harness::new();
    for i in 1..=12 {
        h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: format!("Item {i}"), text: format!("text {i}") }));
    }
    h.app.tab = Tab::Service;
    h.app.settings.live_follows_selection = false;
    h.frame(vec![]);
    h.press(Key::J);
    h.press(Key::Num1);
    h.press(Key::Num2);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(11)), "J 1 2: item 12");
    assert!(h.ctx.memory(|m| m.focused()).is_some(), "the item has the keyboard focus");
    h.press(Key::J);
    h.press(Key::Num3);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(2)), "J 3: item 3 at once (there is no item 30)");
    h.press(Key::J);
    h.press(Key::Num1);
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(0)), "J 1 Enter: item 1");
    h.press(Key::J);
    h.press(Key::Num9);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(8)), "J 9: item 9");
    // no such item: nothing changes
    h.app.service.items.truncate(3);
    h.app.select(ItemRef::Service(1), 0);
    h.frame(vec![]);
    h.press(Key::J);
    h.press(Key::Num7);
    h.frame(vec![]);
    assert_eq!(h.app.sel_item, Some(ItemRef::Service(1)));
    // a shortcut of its own, listed in the Settings
    assert_eq!(Action::GoToItem.defaults(), vec![KeyBinding::plain(Key::J)]);
    assert!(Action::ALL.contains(&Action::GoToItem));
    assert_ne!(crate::i18n::t("action.GoToItem"), "action.GoToItem");
    let s = crate::shortcuts::Shortcuts::default();
    assert!(s.conflicts(&KeyBinding::plain(Key::J), Action::GoToItem).is_empty());
    assert!(!h.app.settings.marks.iter().any(|m| m.key == Some(KeyBinding::plain(Key::J))));
}

/// plan: a list / menu scrolls to the option focused with the keyboard (the Bible tab's
/// "Browse:" book list).
#[test]
fn ui_the_browse_book_list_scrolls_to_the_focused_book() {
    use crate::app::Tab;
    use eframe::egui::{Key, Order};
    let mut h = Harness::new();
    use crate::bible::*;
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Browse EN") {
        crate::bible::Bible::delete(&b.id);
    }
    let books = (1..=66)
        .map(|n| Book {
            number: n,
            name: String::new(),
            abbrev: String::new(),
            chapters: vec![Chapter { number: 1, verses: vec![Verse { number: 1, text: format!("In the beginning was book {n}.") }] }],
        })
        .collect();
    let mut meta = new_meta("Browse EN", "BRW", "");
    meta.language = "en".into();
    let bible = Bible::new(meta, books);
    bible.save().unwrap();
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(bible.clone());
    h.app.tab = Tab::Bible;
    h.frame(vec![]);
    h.frame(vec![]);
    // Tab to the book list's button, Space opens it, Tab goes through its books
    let mut opened = false;
    for _ in 0..80 {
        h.press(Key::Tab);
        h.frame(vec![]);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let r = h.ctx.read_response(id).unwrap();
        let genesis = h.text_rect("Genesis");
        if genesis.is_some_and(|g| r.rect.contains_rect(g)) {
            h.press(Key::Space);
            h.frame(vec![]);
            opened = true;
            break;
        }
    }
    assert!(opened, "the book list's button is reached with Tab");
    let mut hidden_at_first = 0;
    let mut checked = 0;
    for _ in 0..40 {
        h.press(Key::Tab);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let first = h.ctx.read_response(id).unwrap();
        if first.layer_id.order == Order::Background {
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
            "the focused book stays out of view: {:?} shown {:?}",
            r.rect,
            r.interact_rect
        );
        checked += 1;
    }
    assert!(checked > 25, "Tab went through the books ({checked})");
    assert!(hidden_at_first > 0, "the list is longer than its view");
    crate::bible::Bible::delete(&bible.meta.id);
}

// ---------------------------------------------------------------------------
// plan round 7

/// The titles of the service items, in order.
fn item_titles(h: &Harness) -> Vec<String> {
    h.app.service.items.iter().map(|i| i.title()).collect()
}

/// plan: Shift+F10 and the Menu ("right click") key open the context menu of a service item
/// (the focused row, else the selected item), its first entry focused; `edit-item` is the
/// command of its Edit entry.
#[test]
fn ui_shift_f10_and_the_menu_key_open_an_items_context_menu() {
    use crate::app::{ItemRef, Tab};
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    for title in ["Alpha", "Beta", "Gamma"] {
        h.app.service.items.push(ServiceItem::new(ItemKind::Text { title: title.into(), text: "text".into() }));
    }
    h.app.tab = Tab::Service;
    h.app.sel_item = Some(ItemRef::Service(1));
    h.frame(vec![]);
    h.frame(vec![]);
    let dup = crate::i18n::t("service.duplicate");
    let up = crate::i18n::t("service.move_up");
    assert!(!h.texts.contains(&dup), "no menu yet");
    h.frame(key(Key::F10, Modifiers::SHIFT));
    h.frame(vec![]);
    assert!(h.texts.contains(&dup), "Shift+F10 opens the menu: {:?}", h.texts);
    let focused = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).expect("an entry of the menu is focused");
    let up_rect = h.text_rect(&up).unwrap_or_else(|| panic!("{:?}", h.texts));
    assert!(focused.rect.contains(up_rect.center()), "the first entry (Move up) has the focus");
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(item_titles(&h), ["Beta", "Alpha", "Gamma"], "Enter: Beta moved up");
    assert!(!h.texts.contains(&dup), "the menu closed");
    // the Menu key on the row focused with the keyboard (J 3)
    h.press(Key::J);
    h.press(Key::Num3);
    h.frame(vec![]);
    h.frame(vec![]);
    h.press(Key::Menu);
    h.frame(vec![]);
    assert!(h.texts.contains(&dup), "the Menu key opens the menu: {:?}", h.texts);
    let gamma = h.text_shapes().into_iter().find(|t| t.galley.text().ends_with("Gamma")).map(|t| t.visual_bounding_rect()).unwrap();
    let dup_rect = h.text_rect(&dup).unwrap();
    assert!((dup_rect.top() - gamma.top()).abs() < 200.0, "the menu is at item 3's row: {gamma:?} {dup_rect:?}");
    h.press(Key::Enter);
    h.frame(vec![]);
    assert_eq!(item_titles(&h), ["Beta", "Gamma", "Alpha"], "Enter: item 3 (Gamma) moved up");
    // the key: customizable, both defaults, no clash
    assert_eq!(
        Action::ItemMenu.defaults(),
        vec![KeyBinding { key: Key::F10, ctrl: false, shift: true, alt: false }, KeyBinding::plain(Key::Menu)]
    );
    assert!(Action::ALL.contains(&Action::ItemMenu));
    assert_ne!(crate::i18n::t("action.ItemMenu"), "action.ItemMenu");
    let s = crate::shortcuts::Shortcuts::default();
    for b in Action::ItemMenu.defaults() {
        assert!(s.conflicts(&b, Action::ItemMenu).is_empty(), "{b} clashes");
    }
    // the Edit entry's command
    assert!(crate::remote::COMMANDS.iter().any(|c| c.name == "edit-item"));
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.sel_item = Some(ItemRef::Service(3));
    let ctx = h.ctx.clone();
    h.app.run_command("edit-item", &Default::default(), &ctx).unwrap();
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!((h.app.tab, h.app.songs.song.title.as_str()), (Tab::Songs, "Test song"), "edit-item opens the song in the Songs tab");
}

/// plan: in a song item the slide keys go from cell to cell one by one, in the order the rows
/// are shown (each part once, its pages in turn) — whatever the mark letters did before.
#[test]
fn ui_slide_keys_go_through_a_songs_cells_one_by_one() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(sample_song())));
    h.app.tab = Tab::Service;
    let r = ItemRef::Service(0);
    // rows V1 C V2 B; slides V1 C V2a V2b C B C
    h.app.select(r, 0);
    h.frame(vec![]);
    let mut seen = Vec::new();
    for _ in 0..5 {
        h.press(Key::ArrowDown);
        seen.push(h.app.sel_slide);
    }
    assert_eq!(seen, [1, 2, 3, 5, 5], "↓: cell after cell, the last one stays");
    seen.clear();
    for _ in 0..5 {
        h.press(Key::ArrowUp);
        seen.push(h.app.sel_slide);
    }
    assert_eq!(seen, [3, 2, 1, 0, 0], "↑: back cell after cell");
    h.app.select(r, 6);
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 2, "from the chorus sung again: the row after the chorus");
    h.app.select(r, 4);
    h.frame(vec![]);
    h.press(Key::ArrowUp);
    assert_eq!(h.app.sel_slide, 0, "from the chorus sung again: the row before it");
    h.app.select(r, 5);
    h.frame(vec![]);
    h.press(Key::C);
    assert_eq!(h.app.sel_slide, 1, "the mark key: the first chorus");
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 2, "then ↓: the next cell");
    h.press(Key::ArrowRight);
    assert_eq!(h.app.sel_slide, 3);
    h.press(Key::PageDown);
    assert_eq!(h.app.sel_slide, 5);
    h.press(Key::Home);
    assert_eq!(h.app.sel_slide, 0, "Home: the first cell");
    h.press(Key::End);
    assert_eq!(h.app.sel_slide, 5, "End: the last cell");
    // the commands go the same way
    let ctx = h.ctx.clone();
    let cmd = |h: &mut Harness, name: &str| {
        h.app.run_command(name, &Default::default(), &ctx).unwrap();
        h.app.sel_slide
    };
    h.app.select(r, 6);
    assert_eq!(cmd(&mut h, "next-slide"), 2);
    assert_eq!(cmd(&mut h, "last-slide"), 5);
    assert_eq!(cmd(&mut h, "prev-slide"), 3);
    assert_eq!(cmd(&mut h, "first-slide"), 0);
    // rows V1 C, sung C V1: the rows' order counts
    let mut song = sample_song();
    song.parts.truncate(2);
    song.order = "C V1".into();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(song)));
    let r2 = ItemRef::Service(1);
    h.app.select(r2, 1);
    h.frame(vec![]);
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 0, "V1 (slide 2), ↓: C (slide 1)");
    h.press(Key::ArrowDown);
    assert_eq!(h.app.sel_slide, 0, "C is the last row");
    h.press(Key::ArrowUp);
    assert_eq!(h.app.sel_slide, 1);
}

/// plan: every drop-down list scrolls to the option focused with the keyboard — the Bible tab's
/// filter "All books", walked with ↓.
#[test]
fn ui_the_all_books_filter_list_scrolls_to_the_focused_book() {
    use crate::app::Tab;
    use eframe::egui::{Key, Order};
    let mut h = Harness::new();
    use crate::bible::*;
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Filter EN") {
        crate::bible::Bible::delete(&b.id);
    }
    let books = (1..=66)
        .map(|n| Book {
            number: n,
            name: String::new(),
            abbrev: String::new(),
            chapters: vec![Chapter { number: 1, verses: vec![Verse { number: 1, text: format!("In the beginning was book {n}.") }] }],
        })
        .collect();
    let mut meta = new_meta("Filter EN", "FLT", "");
    meta.language = "en".into();
    let bible = Bible::new(meta, books);
    bible.save().unwrap();
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(bible.clone());
    h.app.tab = Tab::Bible;
    h.frame(vec![]);
    h.frame(vec![]);
    let all = crate::i18n::t("bible.all_books");
    // Tab to the filter list's button, Space opens it
    let mut opened = false;
    for _ in 0..80 {
        h.press(Key::Tab);
        h.frame(vec![]);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let r = h.ctx.read_response(id).unwrap();
        if h.text_rect(&all).is_some_and(|a| r.rect.contains_rect(a)) {
            h.press(Key::Space);
            h.frame(vec![]);
            opened = true;
            break;
        }
    }
    assert!(opened, "the filter list's button is reached with Tab");
    // the list is longer than its view: before walking its last book is out of view (egui
    // draws only the options in view)
    let lang = crate::i18n::current_language();
    let drawn = (0..66).filter(|&i| h.texts.contains(&bible.book_name(i, &lang))).count();
    assert!(h.texts.contains(&all) && drawn < 60, "the list shows only some books ({drawn})");
    assert!(!h.texts.contains(&bible.book_name(65, &lang)), "the last book is out of view");
    let mut checked = 0;
    let mut last = None;
    for _ in 0..50 {
        h.press(Key::ArrowDown);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let first = h.ctx.read_response(id).unwrap();
        if first.layer_id.order == Order::Background || last == Some(id) {
            continue;
        }
        last = Some(id);
        for _ in 0..40 {
            h.frame(vec![]);
        }
        let r = h.ctx.read_response(id).unwrap();
        assert!(
            r.interact_rect.expand(0.5).contains_rect(r.rect),
            "the focused book stays out of view: {:?} shown {:?}",
            r.rect,
            r.interact_rect
        );
        checked += 1;
    }
    assert!(checked > 30, "↓ went through the books ({checked})");
    crate::bible::Bible::delete(&bible.meta.id);
}

/// A song whose rows share a name (as imports make them): V1, C, V1 — no order.
fn twin_rows_song() -> Song {
    let mut s = Song::new();
    s.title = "Twin rows".into();
    s.parts = vec![
        SongPart { tag: "V".into(), number: 1, text: "first verse one".into(), translations: Vec::new() },
        SongPart { tag: "C".into(), number: 0, text: "the chorus".into(), translations: Vec::new() },
        SongPart { tag: "V".into(), number: 1, text: "second verse one".into(), translations: Vec::new() },
    ];
    s
}

/// plan (round 8): each slide of a song belongs to its own row, also when two rows have the
/// same name; an order code still means the first part with that code.
#[test]
fn slide_rows_tell_rows_with_the_same_name_apart() {
    let mut s = twin_rows_song();
    assert_eq!(s.slide_rows(), vec![0, 1, 2]);
    assert_eq!(s.cell_walk(), vec![0, 1, 2]);
    s.order = "V1 C V1".into();
    assert_eq!(s.slide_rows(), vec![0, 1, 0]);
    // pages: a row with two pages has two slides of that row
    let mut s = twin_rows_song();
    s.parts[2].text = "a\n---\nb".into();
    assert_eq!(s.slide_rows(), vec![0, 1, 2, 2]);
    assert_eq!(s.cell_walk(), vec![0, 1, 2, 3]);
}

/// The texts `text` drawn right of the service item list, top to bottom.
fn middle_texts(h: &Harness, text: &str) -> Vec<eframe::egui::epaint::TextShape> {
    let mut v: Vec<_> = h.text_shapes().into_iter().filter(|t| t.galley.text() == text && t.pos.x > 285.0).cloned().collect();
    v.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    v
}

/// Whether text shape `t` is drawn in colour `c`.
fn drawn_in(t: &eframe::egui::epaint::TextShape, c: eframe::egui::Color32) -> bool {
    t.override_text_color == Some(c) || t.galley.job.sections.iter().any(|s| s.format.color == c)
}

/// plan (round 8): walking a song with the arrows, the highlight goes to the second (third…)
/// row of rows with the same name too: the selected cell (live mode) and the live colour of
/// the row's name are on the very row shown.
#[test]
fn ui_the_highlight_follows_to_a_second_row_with_the_same_name() {
    use crate::app::{ItemRef, LIVE_COLOR, Tab};
    use eframe::egui::Key;
    let mut h = Harness::new();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(twin_rows_song())));
    h.app.tab = Tab::Service;
    let r = ItemRef::Service(0);
    h.app.set_live_mode(true);
    h.app.select(r, 0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell.map(|c| c.0), Some(0));
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    assert_eq!(h.app.service_cell.map(|c| c.0), Some(1), "the chorus");
    h.press(Key::ArrowDown);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 2)), "the second V1 is live");
    assert_eq!(h.app.service_cell.map(|c| c.0), Some(2), "the selected cell is on the second V1 row");
    let names = middle_texts(&h, "V1");
    assert_eq!(names.len(), 2, "two V1 rows: {:?}", h.texts);
    assert!(!drawn_in(&names[0], LIVE_COLOR), "the first V1 is not live");
    assert!(drawn_in(&names[1], LIVE_COLOR), "the second V1 is drawn as live");
    // ↑ back: the first one again
    h.press(Key::ArrowUp);
    h.press(Key::ArrowUp);
    h.frame(vec![]);
    let names = middle_texts(&h, "V1");
    assert_eq!(h.app.service_cell.map(|c| c.0), Some(0));
    assert!(drawn_in(&names[0], LIVE_COLOR) && !drawn_in(&names[1], LIVE_COLOR));
    // a click on the second V1's text projects that row (not the first)
    let second = h.text_shapes().into_iter().find(|t| t.galley.text() == "second verse one").map(|t| t.visual_bounding_rect()).unwrap();
    h.frame(click_at(second.center()));
    h.frame(vec![]);
    assert_eq!(h.app.live_pos, Some((r, 2)), "a click on the second V1 row projects it");
}

/// plan (round 8): walking a long song with the arrows, the selected row scrolls into view.
#[test]
fn ui_walking_a_long_song_scrolls_to_the_selected_row() {
    use crate::app::{ItemRef, Tab};
    use eframe::egui::Key;
    let mut h = Harness::new();
    let mut s = Song::new();
    s.title = "Long song".into();
    s.parts =
        (1..=30).map(|n| SongPart { tag: "V".into(), number: n, text: format!("line {n}\nline two"), translations: Vec::new() }).collect();
    h.app.service.items.push(ServiceItem::new(ItemKind::Song(s)));
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(0), 0);
    for _ in 0..3 {
        h.frame(vec![]);
    }
    // egui draws only the rows in view
    let last = middle_texts(&h, "V30").first().map(|t| t.visual_bounding_rect());
    assert!(!middle_texts(&h, "V1").is_empty() && last.is_none_or(|r| r.top() > 900.0), "the last row is out of view at first");
    for n in 2..=30 {
        h.press(Key::ArrowDown);
        // (a scroll is animated)
        for _ in 0..20 {
            h.frame(vec![]);
        }
        let name = format!("V{n}");
        let row = middle_texts(&h, &name)
            .first()
            .map(|t| t.visual_bounding_rect())
            .unwrap_or_else(|| panic!("{name} sel {} {:?}", h.app.sel_slide, h.texts));
        assert!(row.top() > 40.0 && row.bottom() < 880.0, "{name} is in view: {row:?}");
    }
    assert_eq!(h.app.sel_slide, 29);
}

/// A bible of one chapter with 60 verses, added as a bible item (selected, Service tab).
fn long_chapter_bible(h: &mut Harness) -> crate::bible::Bible {
    use crate::bible::*;
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Long EN") {
        crate::bible::Bible::delete(&b.id);
    }
    let chapter = Chapter { number: 1, verses: (1..=60).map(|v| Verse { number: v, text: format!("Long verse {v} is here.") }).collect() };
    let mut meta = new_meta("Long EN", "LNG", "");
    meta.language = "en".into();
    let b = Bible::new(meta, vec![Book { number: 1, name: String::new(), abbrev: String::new(), chapters: vec![chapter] }]);
    b.save().unwrap();
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible.current = Some(b.clone());
    h.app.bible_cache.clear();
    h.app.bible.query = "Genesis 1:1-60".into();
    h.app.run_bible_search();
    let p = h.app.bible_selected_passage().unwrap();
    h.app.add_to_service(ItemKind::Bible(p));
    h.app.settings.verses_per_slide = 1;
    h.app.tab = crate::app::Tab::Service;
    let r = crate::app::ItemRef::Service(h.app.service.items.len() - 1);
    h.app.select(r, 0);
    for _ in 0..3 {
        h.frame(vec![]);
    }
    b
}

/// plan (round 8): in a bible item (Service tab) a verse reached with the arrows (after Tab
/// focused one) scrolls into view, as with Tab.
#[test]
fn ui_a_bible_items_verse_reached_with_the_arrows_scrolls_into_view() {
    use eframe::egui::Key;
    let mut h = Harness::new();
    let bible = long_chapter_bible(&mut h);
    let verse = |h: &Harness, n: u32| {
        h.text_shapes()
            .into_iter()
            .find(|t| t.galley.text().starts_with(&format!("{n}  Long verse {n} ")))
            .map(|t| t.visual_bounding_rect())
    };
    assert!(verse(&h, 1).is_some(), "the first verse is drawn");
    assert!(verse(&h, 60).is_none_or(|v| v.top() > 900.0), "the last verse is out of view at first");
    // Tab to the first verse of the chapter's text
    let mut found = false;
    for _ in 0..120 {
        h.press(Key::Tab);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        let r = h.ctx.read_response(id).unwrap();
        if verse(&h, 1).is_some_and(|v| r.rect.contains(v.center())) {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches the first verse");
    let mut moved = 0;
    let mut last = None;
    for _ in 0..40 {
        h.press(Key::ArrowDown);
        // (a scroll is animated)
        for _ in 0..20 {
            h.frame(vec![]);
        }
        let id = h.ctx.memory(|m| m.focused()).expect("a verse keeps the focus");
        let r = h.ctx.read_response(id).unwrap();
        assert!(
            r.interact_rect.expand(0.5).contains_rect(r.rect) && r.rect.bottom() < 900.0,
            "the focused verse is in view: {:?} shown {:?}",
            r.rect,
            r.interact_rect
        );
        if last != Some(id) {
            moved += 1;
            last = Some(id);
        }
    }
    assert!(moved >= 30, "↓ went through the verses ({moved})");
    assert_eq!(h.app.sel_slide, 0, "the arrows moved the focus, not the slide");
    crate::bible::Bible::delete(&bible.meta.id);
}

/// plan (round 8): the Bible tab's word search filters ("Search in:") and its browsing
/// ("Browse:") are each in their own frame, drawn differently.
#[test]
fn ui_the_bible_tabs_search_filters_and_browsing_are_told_apart() {
    use crate::i18n::t;
    let mut h = Harness::new();
    let bible = long_chapter_bible(&mut h);
    h.app.tab = crate::app::Tab::Bible;
    h.frame(vec![]);
    h.frame(vec![]);
    let search = h.text_rect(&format!("🔍 {}", t("bible.filter"))).unwrap_or_else(|| panic!("{:?}", h.texts));
    let browse = h.text_rect(&format!("📖 {}", t("bible.browse"))).unwrap_or_else(|| panic!("{:?}", h.texts));
    let frames: Vec<eframe::egui::epaint::RectShape> = h
        .shapes
        .iter()
        .filter_map(|s| match s {
            eframe::egui::Shape::Rect(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    let own = |a: eframe::egui::Rect, b: eframe::egui::Rect| {
        frames.iter().find(|f| f.rect.contains(a.center()) && !f.rect.contains(b.center()) && f.stroke.width > 0.0).cloned()
    };
    let s = own(search, browse).expect("a frame around Search in: only");
    let b = own(browse, search).expect("a frame around Browse: only");
    assert_ne!(s.fill, b.fill, "the two frames are filled differently");
    assert!(s.rect.bottom() <= b.rect.top(), "Search in: comes first");
    crate::bible::Bible::delete(&bible.meta.id);
}

/// plan (round 8): "Add whole Bible" (button, Ctrl+Shift+Enter, `bible action=add-whole`)
/// adds an item that opens at the chapter browsed now, keeps its title, and shows any verse
/// of the bible from its lists.
#[test]
fn ui_add_whole_bible_adds_a_bible_item_that_shows_any_verse() {
    use crate::app::{ItemRef, Tab};
    use crate::i18n::t;
    use crate::shortcuts::{Action, KeyBinding};
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    let (bible, _r) = typing_bible(&mut h);
    // a second translation of the same language
    for b in crate::bible::list_bibles().iter().filter(|b| b.name == "Typing EN 2") {
        crate::bible::Bible::delete(&b.id);
    }
    let mut meta = crate::bible::new_meta("Typing EN 2", "TY2", "");
    meta.language = "en".into();
    let other = crate::bible::Bible::new(meta, bible.books.clone());
    other.save().unwrap();
    h.app.bible.bibles = crate::bible::list_bibles();
    h.app.bible_cache.clear();
    h.app.service.items.clear();
    h.app.sel_item = None;
    // browsing Exodus 2
    h.app.tab = Tab::Bible;
    h.app.bible.book = 1;
    h.app.bible.chapter = 1;
    h.frame(vec![]);
    h.frame(vec![]);
    let button = h.text_rect(&t("bible.add_whole")).unwrap_or_else(|| panic!("{:?}", h.texts));
    h.frame(click_at(button.center()));
    h.frame(vec![]);
    assert_eq!(h.app.service.items.len(), 1, "the button adds an item");
    let item = h.app.service.items[0].clone();
    let ItemKind::Bible(p) = &item.kind else { panic!("{:?}", item.kind) };
    assert!(p.whole);
    assert_eq!(item.title(), format!("{} (TYP)", t("bible.whole_bible")));
    assert_eq!(p.verses.iter().map(|v| (v.book_number, v.chapter, v.verse)).collect::<Vec<_>>(), vec![(2, 2, 1), (2, 2, 2), (2, 2, 3)]);
    // Ctrl+Shift+Enter in the Bible tab, and the command
    h.frame(key(Key::Enter, Modifiers::COMMAND | Modifiers::SHIFT));
    h.frame(vec![]);
    assert_eq!(h.app.service.items.len(), 2, "Ctrl+Shift+Enter adds it");
    assert!(matches!(&h.app.service.items[1].kind, ItemKind::Bible(p) if p.whole));
    let out = cmd(&mut h, "bible add-whole").unwrap();
    assert!(out.contains(&t("bible.whole_bible")), "{out}");
    assert_eq!(h.app.service.items.len(), 3);
    // in the Service tab: another translation keeps the title
    h.app.tab = Tab::Service;
    h.app.select(ItemRef::Service(0), 0);
    h.frame(vec![]);
    cmd(&mut h, "bible-item translation=TY2").unwrap();
    assert_eq!(h.app.service.items[0].title(), format!("{} (TY2)", t("bible.whole_bible")), "the title stays");
    // any verse of the bible is shown from it: Titus 1:2 goes live
    h.app.set_live_mode(true);
    cmd(&mut h, "bible-item book=Titus chapter=1 verse=2").unwrap();
    h.frame(vec![]);
    let live = format!("{:?}", h.app.live);
    assert!(live.contains("And the word 56 1 2"), "{live}");
    // the shortcut is listed in Settings, in both languages
    assert!(crate::shortcuts::Action::ALL.contains(&Action::AddWholeBible));
    assert_eq!(h.app.settings.shortcuts.bindings(Action::AddWholeBible), vec![KeyBinding::ctrl_shift(Key::Enter)]);
    cmd(&mut h, "show-tab settings section=marks").unwrap();
    h.frame(vec![]);
    // the list of shortcuts is scrolled through (only what is in view is drawn)
    let mut seen = Vec::new();
    for _ in 0..40 {
        h.press(Key::PageDown);
        h.frame(vec![]);
        seen.extend(h.texts.iter().cloned());
    }
    let at = seen.iter().position(|x| x == &t("action.AddWholeBible")).unwrap_or_else(|| panic!("{seen:?}"));
    assert!(seen[at + 1..].iter().take(3).any(|x| x.starts_with("Ctrl+Shift+Enter")), "{:?}", &seen[at..at + 4]);
    for lang in ["en", "cs"] {
        crate::i18n::set_language(lang);
        for k in ["action.AddWholeBible", "bible.add_whole", "bible.add_whole_hint", "bible.whole_bible", "bible.browse_hint"] {
            assert_ne!(t(k), k, "{lang}: {k}");
        }
    }
    crate::i18n::set_language("en");
    assert_eq!(crate::i18n::t("bible.whole_bible"), "Whole Bible");
    crate::bible::Bible::delete(&other.meta.id);
    crate::bible::Bible::delete(&bible.meta.id);
}
