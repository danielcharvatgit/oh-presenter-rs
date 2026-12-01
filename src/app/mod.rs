//! The presenter application (control window + output window).

mod alerts;
pub(crate) mod backgrounds;
mod bible_index;
pub(crate) mod bible_item;
mod bible_tab;
mod designer_tab;
mod dialogs;
mod file_ops;
pub(crate) mod files;
pub(crate) mod keynav;
mod legacy;
mod output_window;
mod remote_cmd;
mod service_tab;
mod settings_tab;
pub use settings_tab::SettingsSection;
mod songs_tab;
mod startup;
mod video_ctl;

use crate::bible::{Bible, BibleMeta, Bookmarks, Hit};
use crate::formats;
use crate::i18n::{t, tf};
use crate::model::*;
use crate::net::Server;
use crate::render::{self, TextureCache};
use crate::settings::Settings;
use crate::shortcuts::{self, Action};
use crate::storage::{self, Library};
use eframe::egui::{self, Key, ViewportCommand, ViewportId};
use keynav::{FollowFocus, Following, MarkKeys, mark_target};
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Service,
    Songs,
    Bible,
    Designer,
    Settings,
}

/// The tabs of the top bar in the order shown, with their label and their shortcut. After
/// the File and Output menus they are the 3rd to 7th item of the bar (`Alt+3` … `Alt+7`).
pub const TABS: [(Tab, &str, Action); 5] = [
    (Tab::Service, "tab.service", Action::TabService),
    (Tab::Songs, "tab.songs", Action::TabSongs),
    (Tab::Bible, "tab.bible", Action::TabBible),
    (Tab::Designer, "tab.designer", Action::TabDesigner),
    (Tab::Settings, "tab.settings", Action::TabSettings),
];

/// Which item the presenter cursor is on: a service item, or the quick
/// (not yet added) bible passage.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemRef {
    Service(usize),
    Quick,
}

/// What a file write is for — used by the "file exists" dialog to finish the job.
#[derive(Clone, Debug)]
pub enum WriteKind {
    Service,
    ServiceOsz,
    SongOpenLyrics(Song),
    AllSongsOpenLyrics,
    Design(Design),
    Backup,
    LangTemplate,
    /// A bible (by id) as plain text.
    BibleTxt(String),
}

/// What to do after the user resolved an "unsaved changes" question.
#[derive(Clone, Debug)]
pub enum Then {
    NewService,
    OpenService(Option<PathBuf>),
    Quit,
    NewSong,
    EditSong(Song),
    NewDesign,
    EditDesign(Design),
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Message(String),
    /// Target file exists already.
    FileExists {
        path: PathBuf,
        kind: WriteKind,
    },
    /// The service file was changed on disk after we opened it.
    ChangedOnDisk {
        path: PathBuf,
    },
    UnsavedService {
        then: Then,
    },
    UnsavedSong {
        then: Then,
    },
    UnsavedDesign {
        then: Then,
    },
    UnsavedOnQuit,
    /// Quit with nothing unsaved: still asks, so a stray Ctrl+Q cannot end a service.
    ConfirmQuit,
    SongTitleClash {
        as_new: bool,
    },
    DesignNameClash {
        as_new: bool,
    },
    DeleteSong(String),
    DeleteDesign(String),
    DeleteBible(String),
    /// Remove a song text column that still has text.
    RemoveSongColumn(usize),
    /// First run: old oh-presenter files were found.
    LegacyImport,
    /// The alert window (F7): type a message and send it to the outputs.
    Alert,
    /// First word search in a bible: for which language should the index be made?
    /// (the current bible's language is suggested)
    BibleIndexLanguage(String),
    /// The output is full screen on another screen (the operator does not see it): leave
    /// full screen / close it only when confirmed here.
    LeaveOutput(OutputChange),
    /// Rename a service item (F2); the name is typed into `App::rename_text`.
    RenameItem(usize),
}

/// A change of the output window that is confirmed first while it is full screen on
/// another screen (see [`App::request_output_change`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputChange {
    /// Out of full screen, into a window.
    Windowed,
    /// Close it (it opens full screen again).
    Close,
    /// Its own close button (or Alt+F4): closed, and opens as a window next time.
    CloseButton,
}

/// Color of the "add" (➕) icons.
pub const ADD_COLOR: egui::Color32 = egui::Color32::from_rgb(66, 150, 255);

/// The blue ➕ icon, to put in front of a button label: `ui.button((plus_icon(), label))`.
pub fn plus_icon() -> egui::RichText {
    egui::RichText::new("➕").color(ADD_COLOR)
}

/// What a dialog button does once the dialog is closed.
type DialogAction = Box<dyn FnOnce(&mut App)>;

pub struct BibleUi {
    pub bibles: Vec<BibleMeta>,
    pub current: Option<Bible>,
    pub query: String,
    pub results: Vec<Hit>,
    pub selected: Vec<bool>,
    pub last_clicked: Option<usize>,
    pub info: String,
    pub bookmarks: Bookmarks,
    pub book: usize,
    pub chapter: usize,
    /// Word search index of the current bible (bible id, index).
    pub index: Option<(String, crate::bible::SearchIndex)>,
    /// Indexes being made in the background.
    pub indexing: Option<bible_index::Indexing>,
    /// Check for missing indexes again when the running job ends.
    pub index_again: bool,
    /// Language picked in the "which language" dialog.
    pub index_choice: Option<String>,
    /// Word search is off for this language: offer to turn it on.
    pub offer_index: Option<String>,
    /// The word query is also a book name: offer to open that book.
    pub book_hint: Option<usize>,
    /// Word search only in this testament / book.
    pub filter: crate::bible::SearchFilter,
    /// The last search was a word search (a changed filter runs it again).
    pub word_search: bool,
}

pub struct DesignerState {
    pub design: Design,
    pub in_library: bool,
    pub dirty: bool,
    pub selected: Vec<usize>,
    pub drag: Option<designer_tab::Drag>,
    pub undo: Vec<CanvasDoc>,
    pub redo: Vec<CanvasDoc>,
    pub committed: CanvasDoc,
    pub last_push: Instant,
    pub search: String,
}

pub struct SongEditor {
    pub song: Song,
    pub in_library: bool,
    pub dirty: bool,
    pub search: String,
    /// Name typed for a new text column.
    pub new_column: String,
    /// A part just added: its text field gets the keyboard focus on the next frame.
    pub focus_part: Option<usize>,
}

/// Putting the output window full screen on its screen (or a windowed one onto it), step by
/// step: every step is checked on a later frame of the output window, and tried another way
/// when the window did not get there (see [`crate::screens::fullscreen_step`]).
/// The window is never created full screen: created hidden and full screen at once, Windows
/// left it borderless on the primary screen at its first size (a quarter of the screen).
pub struct Placing {
    fullscreen: bool,
    done: u32,
    next_at: Instant,
}

impl Placing {
    fn new(fullscreen: bool) -> Self {
        // the first look once the new window has been shown
        Self { fullscreen, done: 0, next_at: Instant::now() + std::time::Duration::from_millis(120) }
    }
}

/// State shared with the output window (a deferred viewport, see [`App::show_output`]).
pub struct OutputShared {
    scene: Scene,
    alert: Option<(Alert, Instant)>,
    clock: ClockStyle,
    /// The output window's own texture cache (created on its first frame).
    textures: Option<TextureCache>,
    keys_enabled: bool,
    /// No mouse pointer over the output (with "keep above all other windows").
    hide_cursor: bool,
    /// When the output window was last marked to stay shown during Windows Peek
    /// (again now and then: a closed and reopened output window is a new window).
    peek_marked: Option<Instant>,
    shortcuts: shortcuts::Shortcuts,
    /// The actions the main window acts on now: their keys pressed in the output window are
    /// sent to the main window (as if it had the keyboard).
    enabled: Vec<Action>,
    mark_keys: MarkKeys,
    /// The screen the output goes on (its index for egui and the screen itself).
    target: Option<(usize, crate::screens::Monitor)>,
    /// The screens (to tell which one the output window is on).
    monitors: Vec<crate::screens::Monitor>,
    /// Putting the output window on its screen (see [`Placing`]).
    placing: Option<Placing>,
    // filled by the output window, handled by the main window
    /// The screen the output window is on (its middle), as last seen.
    on_screen: Option<usize>,
    actions: Vec<Action>,
    jump: Option<(String, Option<u32>)>,
    fullscreen: Option<bool>,
    close: bool,
    /// Esc was pressed in the output window.
    escape: bool,
    /// The output must stay full screen (it is on another screen): put it back when the
    /// desktop takes it out ([`keep_output_fullscreen`]).
    guard_fullscreen: bool,
    /// Since when the output window is out of full screen without being asked to.
    lost_since: Option<Instant>,
    /// The output window was put back into full screen (the main window warns).
    lost_fullscreen: bool,
    /// Transparent output: what is behind the window shows through transparent pictures
    /// (setting `output_transparent`, the windows are created transparent at the start).
    transparent: bool,
}

pub struct App {
    pub settings: Settings,
    /// The alert running on the outputs and when it started.
    pub alert: Option<(Alert, Instant)>,
    /// Text in the alert window.
    pub alert_text: String,
    /// Focus the alert window's text field (once, when it opens).
    alert_focus: bool,
    /// Alt + letters chooses a menu or tab (see [`keynav`]).
    pub alt_nav: keynav::AltNav,
    /// Arrow / page keys scroll the current tab (see [`keynav`]).
    key_scroll: Option<keynav::KeyScroll>,
    /// Scroll position and largest position of the tabs' main scroll areas (last frame).
    scroll_pos: std::collections::HashMap<&'static str, (f32, f32)>,
    last_frame: Option<Instant>,
    pub output: std::sync::Arc<std::sync::Mutex<OutputShared>>,
    /// Search for / offer to import files of the old oh-presenter.
    pub legacy: Option<legacy::LegacyState>,
    pub lib: Library,
    pub tab: Tab,

    pub service: Service,
    pub service_path: Option<PathBuf>,
    pub service_mtime: Option<SystemTime>,
    pub service_dirty: bool,
    pub quick: Option<ServiceItem>,
    pub sel_item: Option<ItemRef>,
    pub sel_slide: usize,
    pub live: Scene,
    pub live_pos: Option<(ItemRef, usize)>,
    pub blank: bool,
    /// Freeze: the scene the outputs keep showing (and when its video state was set) while
    /// `live` goes on changing.
    pub frozen: Option<(Scene, Instant)>,
    /// Where in the Service tab was clicked last (for the video keys).
    pub service_area: Option<service_tab::ServiceArea>,
    pub add_search: String,

    pub songs: SongEditor,
    pub designer: DesignerState,
    pub bible: BibleUi,
    /// Bibles loaded for the service's passages (by id).
    pub bible_cache: std::collections::HashMap<String, std::sync::Arc<Bible>>,
    /// The bible controls of the selected service item (see [`bible_item`]).
    pub bible_nav: bible_item::BibleNav,

    pub output_open: bool,
    pub output_fullscreen: bool,
    pub server: Option<Server>,
    pub textures: TextureCache,

    pub dialog: Option<Dialog>,
    pub status: Option<(String, Instant)>,
    pub capture: Option<settings_tab::Capture>,
    /// Songs edited in the Service tab whose file was backed up already (once per run).
    pub service_song_backed_up: std::collections::HashSet<String>,
    /// The section the Settings tab shows.
    pub settings_section: settings_tab::SettingsSection,
    pub focus_search: bool,
    pub scroll_pending: bool,
    pub quit_confirmed: bool,
    pub new_mark: (String, String),
    /// A system file dialog that is open right now (runs on its own thread).
    pub file_dialog: Option<files::Pending>,
    /// Files chosen in a file dialog, handled in the next frame (see [`files::Job`]).
    pub file_job: Option<files::Job>,
    /// A bible being imported in the background.
    pub bible_import: Option<file_ops::BibleImport>,
    /// The selected cell (row, column) of the song item in the Service tab's middle column,
    /// of the item with id `service_cell_item`.
    pub service_cell: Option<(usize, usize)>,
    pub service_cell_item: Option<String>,
    /// The selected cell takes typing (after the edit key, while the song can be edited).
    pub service_cell_editing: bool,
    /// The cell to edit gets the keyboard in the next frame.
    pub service_cell_focus: bool,
    /// When the live video's state (`VideoScene::position`) was set.
    pub video_since: Instant,
    /// The live video's sound (ffplay) and the playback token it belongs to.
    video_audio: Option<(u64, crate::video::Audio)>,
    /// Videos being copied into the library and probed in the background.
    video_import: Option<std::sync::mpsc::Receiver<Result<ItemKind, String>>>,
    /// The library being loaded at the start (the splash screen shows meanwhile).
    loading: Option<startup::Loading>,
    /// The screen (index of winit's monitors) the output window goes full screen on.
    pub output_monitor: Option<usize>,
    /// Names of the screens found at the start.
    screen_names: Vec<String>,
    /// The screens as last looked at (see [`App::refresh_output_monitor`]).
    monitors: Vec<crate::screens::Monitor>,
    /// The screen (index into `monitors`) the main window is on.
    main_monitor: Option<usize>,
    /// Where to move the main window on its first frame (onto the primary screen).
    pending_main_position: Option<egui::Pos2>,
    /// The main window (for its screens); `None` in tests.
    root_window: Option<std::sync::Arc<winit::window::Window>>,
    /// Frames left to wait for the screen the main window is on (Wayland knows it only
    /// once the window is shown); 0 = the windows are placed.
    placement_tries: u32,
    /// The output window was open on the last frame (to notice it opening).
    output_was_open: bool,
    /// The Service tab's columns on the last frame (for the keyboard, see service_tab).
    service_cols: service_tab::Columns,
    /// Ids of the rows of the service item list (last frame): Space there is the video key.
    service_row_ids: Vec<egui::Id>,
    /// The item number typed after the GoToItem key (J), and when the last key came.
    pub goto_item: Option<(String, Instant)>,
    /// A row of the service item list that gets the keyboard focus on the next frame.
    pub focus_item_row: Option<usize>,
    /// The item whose context menu the ItemMenu key (Shift+F10, Menu) opens on the next frame.
    pub item_menu: Option<usize>,
    /// The context menu just opened with the keyboard: its first entry takes the focus.
    item_menu_focus: bool,
    /// The name typed in the rename dialog (F2).
    pub rename_text: String,
    /// `--cli`: no program window, the root window is the output (see [`crate::cli`]).
    pub cli: bool,
    /// Commands from the command line and the MCP server (see [`crate::remote`]).
    remote_rx: std::sync::mpsc::Receiver<crate::remote::Request>,
    remote_tx: std::sync::mpsc::Sender<crate::remote::Request>,
    /// The MCP server while it is on (Settings › Advanced), and why it could not start.
    mcp: Option<crate::remote::mcp::Server>,
    pub mcp_error: Option<String>,
    /// The MCP server is on whatever the settings say (`--mcp` on the command line).
    pub mcp_forced: bool,
    /// Keeps the desktop's keys off the projector while presenting (created when needed).
    desktop_guard: Option<crate::desktop_guard::Guard>,
    /// Keeps the computer from sleeping / locking (setting `prevent_sleep`).
    awake: Option<crate::awake::Inhibitor>,
    /// The windows were created transparent (setting `output_transparent` at the start).
    transparent_windows: bool,
    /// For the threads that send commands (they wake the UI up).
    remote_ctx: Option<egui::Context>,
    /// Commands of the command line's options, run once the library is loaded.
    pub startup_commands: Vec<(String, serde_json::Map<String, serde_json::Value>)>,
}

impl App {
    /// The program as the command line asks for it (see [`crate::cli`]).
    pub fn with_options(cc: &eframe::CreationContext, options: crate::cli::Options) -> Self {
        let mut app = Self::new_inner(cc, options.cli, !options.windowed);
        app.mcp_forced = options.mcp;
        if let Some(port) = options.mcp_port {
            app.settings.mcp_port = port;
        }
        app.startup_commands = options.startup_commands();
        if options.cli {
            // commands typed on the command line
            let sender = app.remote_sender(&cc.egui_ctx);
            std::thread::spawn(move || crate::remote::stdin_loop(sender));
            println!("oh! Presenter {} — type help for the commands, quit to end", env!("CARGO_PKG_VERSION"));
        }
        app
    }

    fn new_inner(cc: &eframe::CreationContext, cli: bool, fullscreen: bool) -> Self {
        let settings = Settings::load();
        crate::i18n::load_dir(&storage::paths().lang());
        crate::i18n::set_language(&settings.language);
        // the window appears right away with the splash screen; the library loads meanwhile
        let loading = startup::Loading::start(&cc.egui_ctx, settings.bible.clone());
        let mut app = Self::with_loaded(&cc.egui_ctx, settings, startup::Loaded::empty());
        app.loading = Some(loading);
        if cli {
            app.cli = true;
            app.output_open = true;
            app.output_fullscreen = fullscreen;
        }
        if let Some(window) = cc.winit_window() {
            app.place_windows(window);
        }
        app
    }

    /// The look of the whole program: dark or light, and scroll bars that are always shown
    /// (narrow ones; egui's default hides them until the pointer is over the area).
    /// The program's own choice wins over the system's theme (which egui would otherwise
    /// follow, switching to its default style, with hiding scroll bars, on a light desktop).
    pub fn apply_style(ctx: &egui::Context, settings: &Settings) {
        ctx.set_theme(if settings.dark_mode { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.set_visuals(if settings.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() });
        ctx.all_styles_mut(|s| s.spacing.scroll = egui::style::ScrollStyle::thin());
    }

    /// The app with everything loaded right away (tests).
    #[cfg(test)]
    pub fn with_settings(ctx: &egui::Context, settings: Settings) -> Self {
        let loaded = startup::Loaded::load(settings.bible.clone(), &mut |_| {});
        Self::with_loaded(ctx, settings, loaded)
    }

    fn with_loaded(ctx: &egui::Context, settings: Settings, loaded: startup::Loaded) -> Self {
        let (remote_tx, remote_rx) = std::sync::mpsc::channel();
        render::install_fonts(ctx, None);
        // Ctrl+Q goes through our own (customisable) Quit action, which asks first
        ctx.options_mut(|o| o.quit_shortcuts.clear());
        Self::apply_style(ctx, &settings);
        let server = settings.network_enabled.then(|| Server::start(settings.network_port));
        let bible = BibleUi {
            bibles: loaded.bibles,
            current: loaded.bible,
            query: String::new(),
            results: vec![],
            selected: vec![],
            last_clicked: None,
            info: String::new(),
            bookmarks: loaded.bookmarks,
            book: 0,
            chapter: 0,
            index: None,
            indexing: None,
            index_again: false,
            index_choice: None,
            offer_index: None,
            book_hint: None,
            filter: Default::default(),
            word_search: false,
        };
        let design = Design { id: make_id(), name: t("designer.untitled"), doc: CanvasDoc::default() };
        let mut app = Self {
            lib: loaded.lib,
            tab: Tab::Service,
            service: Service::default(),
            service_path: None,
            service_mtime: None,
            service_dirty: false,
            quick: None,
            sel_item: None,
            sel_slide: 0,
            live: Scene::Blank,
            live_pos: None,
            blank: false,
            frozen: None,
            service_area: None,
            add_search: String::new(),
            songs: SongEditor {
                song: Self::blank_song(),
                in_library: false,
                dirty: false,
                search: String::new(),
                new_column: String::new(),
                focus_part: None,
            },
            designer: DesignerState {
                committed: design.doc.clone(),
                design,
                in_library: false,
                dirty: false,
                selected: vec![],
                drag: None,
                undo: vec![],
                redo: vec![],
                last_push: Instant::now(),
                search: String::new(),
            },
            bible,
            bible_cache: Default::default(),
            bible_nav: Default::default(),
            output_open: false,
            output_fullscreen: false,
            server,
            textures: TextureCache::new(storage::paths().media()),
            dialog: None,
            status: None,
            capture: None,
            service_song_backed_up: Default::default(),
            settings_section: Default::default(),
            focus_search: false,
            scroll_pending: false,
            quit_confirmed: false,
            new_mark: (String::new(), String::new()),
            file_dialog: None,
            file_job: None,
            bible_import: None,
            service_cell: None,
            service_cell_item: None,
            service_cell_editing: false,
            service_cell_focus: false,
            video_since: Instant::now(),
            video_audio: None,
            video_import: None,
            loading: None,
            output_monitor: None,
            screen_names: Vec::new(),
            monitors: Vec::new(),
            main_monitor: None,
            pending_main_position: None,
            root_window: None,
            placement_tries: 0,
            output_was_open: false,
            service_cols: Default::default(),
            service_row_ids: Vec::new(),
            goto_item: None,
            focus_item_row: None,
            item_menu: None,
            item_menu_focus: false,
            rename_text: String::new(),
            cli: false,
            remote_rx,
            remote_tx,
            mcp: None,
            mcp_error: None,
            mcp_forced: false,
            // made at the start: it puts back desktop settings a crashed run left changed
            desktop_guard: Some(crate::desktop_guard::Guard::for_this_computer()),
            awake: None,
            transparent_windows: settings.output_transparent,
            remote_ctx: Some(ctx.clone()),
            startup_commands: Vec::new(),
            legacy: None,
            alert: None,
            alert_text: String::new(),
            alert_focus: false,
            alt_nav: Default::default(),
            key_scroll: None,
            scroll_pos: Default::default(),
            last_frame: None,
            output: std::sync::Arc::new(std::sync::Mutex::new(OutputShared {
                scene: Scene::Blank,
                alert: None,
                clock: settings.clock,
                textures: None,
                keys_enabled: true,
                hide_cursor: false,
                peek_marked: None,
                shortcuts: settings.shortcuts.clone(),
                enabled: Vec::new(),
                mark_keys: MarkKeys::default(),
                actions: Vec::new(),
                jump: None,
                fullscreen: None,
                close: false,
                target: None,
                monitors: Vec::new(),
                placing: None,
                on_screen: None,
                escape: false,
                guard_fullscreen: false,
                lost_since: None,
                lost_fullscreen: false,
                transparent: settings.output_transparent,
            })),
            settings,
        };
        if let Some(err) = app.server.as_ref().and_then(|s| s.error.clone()) {
            app.notify(tf("net.error", &[("err", &err)]));
        }
        app
    }

    /// Presenting runs without vsync (see `main.rs`), so a continuous repaint (an animation)
    /// would run as fast as the GPU allows: cap it at ~120 frames per second.
    fn limit_frame_rate(&mut self) {
        const MIN_FRAME: std::time::Duration = std::time::Duration::from_micros(8_333);
        let now = Instant::now();
        if let Some(last) = self.last_frame {
            let since = now.duration_since(last);
            if since < MIN_FRAME {
                std::thread::sleep(MIN_FRAME - since);
            }
        }
        self.last_frame = Some(Instant::now());
    }

    pub fn blank_song() -> Song {
        let mut s = Song::new();
        s.columns = vec![
            crate::model::SongColumn { name: "Čeština".into(), show: true },
            crate::model::SongColumn { name: "English".into(), show: true },
        ];
        s.parts.push(SongPart { tag: "V".into(), number: 1, text: String::new(), translations: Vec::new() });
        s
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    pub fn error(&mut self, msg: impl Into<String>) {
        self.dialog = Some(Dialog::Message(msg.into()));
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.notify(tf("error.save_settings", &[("err", &e.to_string())]));
        }
    }

    // -----------------------------------------------------------------------
    // Slides and output

    pub fn item(&self, r: ItemRef) -> Option<&ServiceItem> {
        match r {
            ItemRef::Service(i) => self.service.items.get(i),
            ItemRef::Quick => self.quick.as_ref(),
        }
    }

    fn text_background(&self) -> Option<CanvasDoc> {
        self.settings.text_background_design.as_ref().and_then(|id| self.lib.design(id)).map(|d| d.doc.clone())
    }

    /// What is drawn behind the text slides of `item`: its own picture, else the service's
    /// picture, else the design chosen in the settings.
    pub(crate) fn text_background_of(&self, item: &ServiceItem) -> Option<CanvasDoc> {
        match item.background.as_ref().or(self.service.background.as_ref()) {
            Some(pic) => Some(CanvasDoc { background: self.settings.text_style.background, objects: vec![pic.object()] }),
            None => self.text_background(),
        }
    }

    /// The text slide of bible verses (one slide's worth) of passage `p`: the main
    /// translation's text, the further translations one below it, the reference under them.
    pub fn bible_scene(&self, p: &Passage, chunk: &[PassageVerse], background: Option<CanvasDoc>) -> Scene {
        let text_of = |get: &dyn Fn(&PassageVerse) -> Option<String>| -> String {
            if chunk.len() == 1 {
                get(&chunk[0]).unwrap_or_default()
            } else {
                chunk
                    .iter()
                    .filter_map(|v| get(v).map(|t| if v.verse > 0 { format!("{} {}", v.verse, t) } else { t }))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        };
        let text = text_of(&|v: &PassageVerse| Some(v.text.clone()));
        let extra: Vec<String> = (0..p.extra_bibles.len()).map(|k| text_of(&|v: &PassageVerse| v.extra.get(k).cloned())).collect();
        // the reference has its own option (songs and texts: text_style.show_footer)
        let style = TextStyle { show_footer: self.settings.show_bible_reference, ..self.settings.text_style.clone() };
        Scene::Text(TextScene { text, extra, layout: ColumnLayout::Stacked, footer: self.bible_footer(p, chunk), style, background })
    }

    /// The reference under bible verses, with the parts chosen in the settings.
    pub fn bible_footer(&self, p: &Passage, chunk: &[PassageVerse]) -> String {
        let parts = self.settings.bible_reference;
        let (Some(first), Some(last)) = (chunk.first(), chunk.last()) else { return String::new() };
        let lang = crate::i18n::current_language();
        let sep = if lang == "cs" { "," } else { ":" };
        let reference = if first.verse == 0 {
            // older files and OpenLP services: no verse numbers, the passage's own reference
            if parts.book || parts.chapter || parts.verse { p.reference.clone() } else { String::new() }
        } else {
            verse_reference(&first.book, (first.chapter, first.verse), (last.chapter, last.verse), &parts, sep)
        };
        let versions: Vec<&str> =
            std::iter::once(p.version.as_str()).chain(p.extra_versions.iter().map(String::as_str)).filter(|v| !v.is_empty()).collect();
        match (parts.translation && !versions.is_empty(), reference.is_empty()) {
            (true, true) => versions.join(" / "),
            (true, false) => format!("{reference} ({})", versions.join(" / ")),
            (false, _) => reference,
        }
    }

    pub fn item_slides(&self, item: &ServiceItem) -> Vec<Slide> {
        let style = self.settings.text_style.clone();
        let background = self.text_background_of(item);
        let columns_scene = |mut texts: Vec<String>, footer: String, layout: ColumnLayout| {
            let text = if texts.is_empty() { String::new() } else { texts.remove(0) };
            Scene::Text(TextScene { text, extra: texts, layout, footer, style: style.clone(), background: background.clone() })
        };
        let text_scene = |text: String, footer: String| columns_scene(vec![text], footer, ColumnLayout::default());
        match &item.kind {
            ItemKind::Song(song) => {
                let mut out = Vec::new();
                let shown = song.shown_columns();
                for part in song.ordered_parts() {
                    let pages = part.column_pages(&shown);
                    let n = pages.len();
                    for (i, page) in pages.into_iter().enumerate() {
                        let label = if n > 1 { format!("{} ({}/{})", part.code(), i + 1, n) } else { part.code() };
                        out.push(Slide {
                            label,
                            tag: Some(part.tag.clone()),
                            number: part.number,
                            scene: columns_scene(page, song.footer(), song.column_layout),
                        });
                    }
                }
                out
            }
            ItemKind::Design(d) => {
                let mut doc = d.doc.clone();
                // a picture with transparent parts: the item's background picture shows through
                // (the service's picture does not: such a picture is an overlay)
                if let Some(pic) = &item.background
                    && doc.background.0[3] == 0
                {
                    doc.objects.insert(0, pic.object());
                }
                vec![Slide { label: d.name.clone(), tag: None, number: 0, scene: Scene::Canvas(doc) }]
            }
            ItemKind::Bible(p) => {
                let per = self.settings.verses_per_slide.max(1);
                let lang = crate::i18n::current_language();
                let sep = if lang == "cs" { "," } else { ":" };
                p.verses
                    .chunks(per)
                    .map(|chunk| {
                        let first = &chunk[0];
                        Slide {
                            label: if first.verse > 0 { format!("{}{}{}", first.chapter, sep, first.verse) } else { String::new() },
                            tag: None,
                            number: first.verse,
                            scene: self.bible_scene(p, chunk, background.clone()),
                        }
                    })
                    .collect()
            }
            ItemKind::Video(v) => {
                vec![Slide { label: v.title.clone(), tag: None, number: 0, scene: Scene::Video(VideoScene::new(v)) }]
            }
            ItemKind::Text { title, text } => {
                let part = SongPart { tag: "O".into(), number: 0, text: text.clone(), translations: Vec::new() };
                part.pages()
                    .into_iter()
                    .enumerate()
                    .map(|(i, page)| Slide {
                        label: (i + 1).to_string(),
                        tag: None,
                        number: i as u32 + 1,
                        scene: text_scene(page, title.clone()),
                    })
                    .collect()
            }
        }
    }

    pub fn slides_of(&self, r: ItemRef) -> Vec<Slide> {
        self.item(r).map(|i| self.item_slides(i)).unwrap_or_default()
    }

    pub fn set_live(&mut self, mut scene: Scene, pos: Option<(ItemRef, usize)>) {
        if let Scene::Video(v) = &mut scene {
            // a new playback from the start
            v.token = crate::video::next_token();
            self.video_since = Instant::now();
        }
        self.live = scene;
        self.live_pos = pos;
        // live mode: the selected cell of a song item follows the projection
        self.sync_cell_to_live();
        // a bible verse outside its passage is no longer live (bible_item_show_verse marks
        // it again right after this)
        self.bible_nav.outside = None;
        self.blank = false;
        self.broadcast();
    }

    /// What the outputs show: black while blanked, the frozen scene while frozen, else live.
    pub fn output_scene(&self) -> Scene {
        if self.blank {
            Scene::Blank
        } else if let Some((scene, _)) = &self.frozen {
            scene.clone()
        } else {
            self.live.clone()
        }
    }

    pub fn broadcast(&self) {
        if let Some(server) = &self.server {
            server.broadcast(&self.output_scene());
        }
    }

    /// Freeze on: the outputs keep the current picture while slides are changed. Off: they
    /// show the live slide again (a live video from where it is now).
    pub fn toggle_freeze(&mut self) {
        if self.frozen.take().is_none() {
            self.frozen = Some((self.live.clone(), self.video_since));
            self.notify(t("output.frozen_on"));
            return;
        }
        self.notify(t("output.frozen_off"));
        if matches!(self.live, Scene::Video(_)) {
            // new playback state from the current position, sent to every output
            self.video_update(|_| {});
        } else {
            self.broadcast();
        }
    }

    /// Live mode on / off. Turned on, the selected slide goes live right away (so what is
    /// selected is what is shown, as live mode promises).
    pub fn set_live_mode(&mut self, on: bool) {
        self.settings.live_follows_selection = on;
        self.save_settings();
        let selected = self.sel_item.map(|i| (i, self.sel_slide));
        if on && selected.is_some() && selected != self.live_pos {
            self.go_live();
        }
        self.notify(if on { t("status.live_on") } else { t("status.live_off") });
    }

    /// Selects a slide; with live mode on it also goes live.
    pub fn select(&mut self, item: ItemRef, slide: usize) {
        // the bible controls follow the selected slide again
        self.bible_nav.outside = None;
        self.bible_nav.chosen = None;
        self.bible_nav.book = None;
        self.bible_nav.chapter = None;
        self.sel_item = Some(item);
        self.sel_slide = slide;
        self.scroll_pending = true;
        if self.settings.live_follows_selection {
            self.go_live();
        }
    }

    pub fn go_live(&mut self) {
        // a verse chosen outside a bible item's passage (live mode off)
        if self.bible_go_live_chosen() {
            return;
        }
        let Some(item) = self.sel_item else { return };
        let slides = self.slides_of(item);
        if let Some(s) = slides.get(self.sel_slide) {
            self.set_live(s.scene.clone(), Some((item, self.sel_slide)));
        }
    }

    pub fn toggle_blank(&mut self) {
        if !self.blank {
            // a blanked video pauses (and its sound stops); it goes on with ▶
            self.video_update(|v| v.paused = true);
            // ...also the one frozen on the output
            if let Some((Scene::Video(v), since)) = &mut self.frozen {
                v.position = v.position_after(since.elapsed().as_secs_f64());
                v.paused = true;
                v.token = crate::video::next_token();
                *since = Instant::now();
            }
        }
        self.blank = !self.blank;
        self.broadcast();
    }

    fn service_len(&self) -> usize {
        self.service.items.len()
    }

    pub fn step_slide(&mut self, forward: bool) {
        // a verse of the book outside the passage is live: the next / previous verse
        if self.bible_step_outside(forward) {
            return;
        }
        let Some(item) = self.sel_item.or_else(|| (self.service_len() > 0).then_some(ItemRef::Service(0))) else { return };
        let n = self.slides_of(item).len();
        if self.sel_item.is_none() {
            return self.select(item, 0);
        }
        // a song: from cell to cell one by one, in the order its rows are shown
        if let Some(song) = self.song_of(item) {
            if let Some(i) = song.cell_step(self.sel_slide, forward) {
                self.select(item, i);
            }
            return;
        }
        // the slide keys move between the cells of a song and the verses of a bible item
        // only; Ctrl+↑ ↓ (NextItem / PrevItem) go to another item
        let stays = self.item(item).is_some_and(|it| matches!(it.kind, ItemKind::Song(_) | ItemKind::Bible(_)));
        if forward {
            if self.sel_slide + 1 < n {
                return self.select(item, self.sel_slide + 1);
            }
            if stays {
                return;
            }
            if let ItemRef::Service(i) = item
                && i + 1 < self.service_len()
            {
                self.select(ItemRef::Service(i + 1), 0)
            }
        } else {
            if self.sel_slide > 0 {
                return self.select(item, self.sel_slide - 1);
            }
            if stays {
                return;
            }
            if let ItemRef::Service(i) = item
                && i > 0
            {
                let last = self.slides_of(ItemRef::Service(i - 1)).len().saturating_sub(1);
                self.select(ItemRef::Service(i - 1), last)
            }
        }
    }

    pub fn step_item(&mut self, forward: bool) {
        let next = match self.sel_item {
            None if self.service_len() > 0 => Some(0),
            Some(ItemRef::Service(i)) if forward && i + 1 < self.service_len() => Some(i + 1),
            Some(ItemRef::Service(i)) if !forward && i > 0 => Some(i - 1),
            Some(ItemRef::Quick) if self.service_len() > 0 => Some(0),
            _ => None,
        };
        if let Some(i) = next {
            self.select(ItemRef::Service(i), 0);
        }
    }

    /// Jumps to a slide marked `tag` (and `number`, if given) in the current item, see
    /// [`mark_target`].
    pub fn jump_to_mark(&mut self, tag: &str, number: Option<u32>) {
        let Some(item) = self.sel_item else { return };
        let slides = self.slides_of(item);
        match mark_target(&slides, self.sel_slide, tag, number) {
            Some(i) => self.select(item, i),
            None => self.notify(tf("service.no_mark", &[("mark", &self.settings.mark_name(tag))])),
        }
    }

    // -----------------------------------------------------------------------
    // Keyboard

    fn handle_actions(&mut self, actions: Vec<Action>, ctx: &egui::Context) {
        for a in actions {
            match a {
                Action::NewService => self.request(Then::NewService),
                Action::OpenService => self.request(Then::OpenService(None)),
                Action::Save => match self.tab {
                    Tab::Songs => self.save_song(false, false),
                    Tab::Designer => self.save_design(false, false),
                    _ => self.save_service(),
                },
                Action::SaveAs => match self.tab {
                    Tab::Songs => self.save_song(true, false),
                    Tab::Designer => self.save_design(true, false),
                    _ => self.save_service_as(),
                },
                Action::NextSlide => self.step_slide(true),
                Action::PrevSlide => self.step_slide(false),
                Action::FirstSlide => {
                    if let Some(i) = self.sel_item {
                        // a song: its first cell
                        let first = self.song_of(i).and_then(|s| s.cell_walk().first().copied()).unwrap_or(0);
                        self.select(i, first)
                    }
                }
                Action::LastSlide => {
                    if let Some(i) = self.sel_item {
                        // a song: its last cell (not the chorus sung again at its end)
                        let n = self.slides_of(i).len();
                        let last = self.song_of(i).and_then(|s| s.cell_walk().last().copied()).unwrap_or(n.saturating_sub(1));
                        self.select(i, last)
                    }
                }
                Action::NextItem => self.step_item(true),
                Action::PrevItem => self.step_item(false),
                Action::GoToItem => self.goto_item = Some((String::new(), Instant::now())),
                Action::GoLive => self.go_live(),
                Action::ToggleLive => self.set_live_mode(!self.settings.live_follows_selection),
                Action::Blank => self.toggle_blank(),
                Action::Freeze => self.toggle_freeze(),
                Action::RenameItem => self.open_rename_dialog(),
                Action::ItemMenu => self.open_item_menu(ctx),
                Action::EditCell => self.toggle_cell_edit(),
                Action::CopyCell => self.copy_cell(ctx),
                Action::AddToService => {
                    if let Err(e) = self.add_selected_to_service() {
                        self.notify(e);
                    }
                }
                Action::AddWholeBible => {
                    if let Err(e) = self.add_whole_bible() {
                        self.notify(e);
                    }
                }
                Action::VideoPlayPause => {
                    if let Some(target) = self.play_pause_target() {
                        self.video_play_pause(target);
                    }
                }
                Action::VideoForward | Action::VideoBack => {
                    // a video that is not live has no position: the key does nothing
                    if self.video_key_target() == Some(video_ctl::VideoTarget::Live) {
                        let step = if a == Action::VideoForward { video_ctl::VIDEO_SEEK_STEP } else { -video_ctl::VIDEO_SEEK_STEP };
                        self.video_seek(step);
                    }
                }
                Action::ToggleOutput => {
                    if self.output_open {
                        self.request_output_change(OutputChange::Close, ctx);
                    } else {
                        self.output_open = true;
                    }
                }
                Action::Alert => self.open_alert_dialog(),
                Action::OutputFullscreen => {
                    if self.output_open && self.output_fullscreen {
                        self.request_output_change(OutputChange::Windowed, ctx);
                    } else {
                        self.output_open = true;
                        self.output_fullscreen = !self.output_fullscreen;
                        self.send_output_fullscreen(ctx);
                    }
                }
                Action::Find => {
                    // a bible item in the Service tab has its own search (above the verse
                    // shown now); elsewhere in the Service and Settings tabs: the songs
                    // (only where its controls are shown: its bible is installed)
                    let bible_item = self.sel_item.and_then(|r| self.item(r)).is_some_and(|it| match &it.kind {
                        ItemKind::Bible(p) => self.passage_bible_id(p).is_some(),
                        _ => false,
                    });
                    if (self.tab == Tab::Service && !bible_item) || self.tab == Tab::Settings {
                        self.tab = Tab::Songs;
                    }
                    self.focus_search = true;
                }
                Action::TabService => self.tab = Tab::Service,
                Action::TabSongs => self.tab = Tab::Songs,
                Action::TabDesigner => self.tab = Tab::Designer,
                Action::TabBible => self.tab = Tab::Bible,
                Action::TabSettings => self.tab = Tab::Settings,
                Action::PinPassage => match self.selected_bible_item().filter(|_| self.tab == Tab::Service) {
                    Some(r) => {
                        self.pin_bible_item(r);
                    }
                    None => self.pin_current_passage(),
                },
                Action::Undo => self.designer_undo(),
                Action::Redo => self.designer_redo(),
                Action::Quit => self.request(Then::Quit),
            }
        }
    }

    /// Whether slide navigation keys are active (where slides are being presented).
    fn presenting(&self) -> bool {
        matches!(self.tab, Tab::Service | Tab::Bible)
    }

    fn action_enabled(&self, a: Action) -> bool {
        match a {
            // the Service tab: the passage of a selected bible item
            Action::PinPassage => self.tab == Tab::Bible || (self.tab == Tab::Service && self.selected_bible_item().is_some()),
            Action::GoToItem | Action::ItemMenu => self.tab == Tab::Service && !self.service.items.is_empty(),
            Action::Undo | Action::Redo => self.tab == Tab::Designer,
            Action::RenameItem => self.tab == Tab::Service && matches!(self.sel_item, Some(ItemRef::Service(_))),
            Action::EditCell | Action::CopyCell => self.tab == Tab::Service && self.selected_song_item().is_some(),
            Action::AddWholeBible => self.tab == Tab::Bible && self.bible.current.is_some(),
            Action::AddToService => match self.tab {
                Tab::Service => self.quick.is_some(),
                Tab::Settings => false,
                _ => true,
            },
            Action::VideoPlayPause => self.play_pause_target().is_some(),
            Action::VideoForward | Action::VideoBack => self.video_key_target().is_some(),
            // arrow keys move objects in the designer
            a if a.is_navigation() => self.presenting(),
            _ => true,
        }
    }

    /// Whether a key of `a` pressed in the output window is sent to the main window: the
    /// slide keys always, the others when the main window would act on them. Not the keys
    /// that work in a field of the main window (search, rename, the designer's undo).
    pub(crate) fn output_action_enabled(&self, a: Action) -> bool {
        match a {
            Action::Find | Action::RenameItem | Action::Undo | Action::Redo | Action::EditCell | Action::CopyCell => false,
            Action::ToggleOutput | Action::OutputFullscreen => true,
            a if a.is_navigation() => true,
            // the main window takes no keys while a dialog or key capture is open
            _ if self.capture.is_some() || self.dialog.is_some() || self.file_busy() => false,
            a => self.action_enabled(a),
        }
    }

    /// Keys pressed in the main window.
    fn handle_keys(&mut self, ctx: &egui::Context) {
        if self.capture.is_some() || self.dialog.is_some() || self.file_busy() {
            return;
        }
        let shortcuts = self.settings.shortcuts.clone();
        // in the Service tab a focused button, list row… keeps only the keys it uses itself
        let focus = shortcuts::KeyFocus::of(ctx, self.tab == Tab::Service);
        // the number after the GoToItem key, letters / digits typed into a bible item's lists:
        // before the shortcuts and the mark keys
        if focus != shortcuts::KeyFocus::Text {
            self.goto_item_keys(ctx);
            self.bible_item_typing(ctx);
        } else {
            self.goto_item = None;
        }
        let actions = shortcuts.triggered(ctx, focus, |a| self.action_enabled(a));
        if !actions.is_empty() {
            // a shortcut (Ctrl+1, F5, …) closes an open menu, as in other programs
            egui::Popup::close_all(ctx);
        }
        self.handle_actions(actions, ctx);
        if self.presenting()
            && let Some((code, n)) = self.mark_keys().consume(ctx, focus)
        {
            egui::Popup::close_all(ctx);
            self.jump_to_mark(&code, n);
        }
    }

    fn mark_keys(&self) -> MarkKeys {
        MarkKeys {
            marks: self.settings.marks.iter().filter_map(|m| m.key.map(|k| (m.code.clone(), k))).collect(),
            numbers: self.settings.number_keys_jump_to_verse,
        }
    }

    // -----------------------------------------------------------------------
    // Bible helpers used by shortcuts

    pub fn pin_current_passage(&mut self) {
        if let Some(p) = self.bible_selected_passage() {
            let bible = self.bible.current.as_ref().map(|b| b.meta.id.clone()).unwrap_or_default();
            self.bible.bookmarks.toggle_pin(crate::bible::Bookmark {
                reference: p.reference.clone(),
                bible: bible.clone(),
                note: String::new(),
            });
            let key = if self.bible.bookmarks.is_pinned(&p.reference, &bible) { "bible.pinned" } else { "bible.unpinned" };
            self.notify(tf(key, &[("ref", &p.reference)]));
        }
    }

    // -----------------------------------------------------------------------
    // Menu and chrome

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            let sc = self.settings.shortcuts.clone();
            let item = |ui: &mut egui::Ui, label: String, action: Option<Action>| {
                let mut b = egui::Button::new(label);
                if let Some(a) = action {
                    b = b.shortcut_text(sc.describe(a));
                }
                ui.add(b).following_focus().clicked()
            };
            let open_menu = self.alt_nav.open_menu.take();
            let file_menu = ui.menu_button(t("menu.file"), |ui| {
                if item(ui, t("service.new"), Some(Action::NewService)) {
                    self.request(Then::NewService);
                }
                if item(ui, t("service.open"), Some(Action::OpenService)) {
                    self.request(Then::OpenService(None));
                }
                ui.menu_button(t("menu.recent"), |ui| {
                    if self.settings.recent_services.is_empty() {
                        ui.weak(t("menu.no_recent"));
                    }
                    for r in self.settings.recent_services.clone() {
                        if ui.button(&r).following_focus().clicked() {
                            self.request(Then::OpenService(Some(PathBuf::from(r))));
                        }
                    }
                });
                ui.separator();
                if item(ui, t("service.save"), None) {
                    self.save_service();
                }
                if item(ui, t("service.save_as"), None) {
                    self.save_service_as();
                }
                ui.separator();
                ui.menu_button(t("menu.import"), |ui| {
                    if ui.button(t("import.service")).on_hover_text(t("import.service_hint")).clicked() {
                        self.request(Then::OpenService(None));
                    }
                    if ui.button(t("import.songs")).on_hover_text(t("import.songs_hint")).clicked() {
                        self.import_songs();
                    }
                    if ui.button(t("import.designs")).clicked() {
                        self.import_designs();
                    }
                    if ui.button(t("import.images")).clicked() {
                        self.import_image_slides();
                    }
                    if ui.button(t("import.videos")).on_hover_text(t("video.add_hint")).clicked() {
                        self.import_videos();
                    }
                    if ui.button(t("import.bible")).on_hover_text(t("import.bible_hint")).clicked() {
                        self.import_bible();
                    }
                    ui.separator();
                    if ui.button(t("import.backup")).clicked() {
                        self.import_backup();
                    }
                    if ui.button(t("legacy.menu")).on_hover_text(t("legacy.menu_hint")).clicked() {
                        self.start_legacy_scan(true);
                    }
                });
                ui.menu_button(t("menu.export"), |ui| {
                    if ui.button(t("export.osz")).on_hover_text(t("export.osz_hint")).clicked() {
                        self.export_to(WriteKind::ServiceOsz, &format!("{}.osz", t("service.default_name")), "OpenLP", "osz");
                    }
                    if ui.button(t("export.all_songs")).clicked() {
                        self.open_file_dialog(
                            files::Spec::new(files::Mode::PickFolder, t("export.all_songs")),
                            files::Purpose::ExportAllSongs,
                        );
                    }
                    if ui
                        .add_enabled(self.bible.current.is_some(), egui::Button::new(t("export.bible")))
                        .on_hover_text(t("export.bible_hint"))
                        .clicked()
                    {
                        self.export_bible_txt();
                    }
                    ui.separator();
                    if ui.button(t("export.backup")).on_hover_text(t("export.backup_hint")).clicked() {
                        self.export_to(
                            WriteKind::Backup,
                            &format!("oh-presenter.{}", formats::BACKUP_EXT),
                            &t("file.backup_filter"),
                            formats::BACKUP_EXT,
                        );
                    }
                });
                ui.separator();
                if item(ui, t("menu.quit"), Some(Action::Quit)) {
                    self.request(Then::Quit);
                }
            });
            let output_menu = ui.menu_button(t("menu.output"), |ui| {
                if item(ui, t("alert.menu"), Some(Action::Alert)) {
                    self.open_alert_dialog();
                }
                if item(ui, t("output.toggle"), Some(Action::ToggleOutput)) {
                    self.handle_actions(vec![Action::ToggleOutput], &ui.ctx().clone());
                }
                if item(ui, t("output.fullscreen"), Some(Action::OutputFullscreen)) {
                    self.handle_actions(vec![Action::OutputFullscreen], &ui.ctx().clone());
                }
                if item(ui, t("output.blank"), Some(Action::Blank)) {
                    self.toggle_blank();
                }
                let freeze = if self.frozen.is_some() { format!("✔ {}", t("output.freeze")) } else { t("output.freeze") };
                if item(ui, freeze, Some(Action::Freeze)) {
                    self.toggle_freeze();
                }
                ui.separator();
                if ui.button(t("output.start_client")).on_hover_text(t("output.start_client_hint")).clicked() {
                    self.start_local_client();
                }
            });
            // Alt+1 / Alt+2 open the menus (see keynav: a number alone picks the n-th item)
            self.alt_nav.menu_button_ids = vec![file_menu.response.id, output_menu.response.id];
            for (n, m) in [&file_menu, &output_menu].into_iter().enumerate() {
                m.response.clone().on_hover_text(tf("menu.shortcut_hint", &[("key", &format!("Alt+{}", n + 1))]));
            }
            self.alt_nav.menu_ids = [
                Some(egui::Popup::default_response_id(&file_menu.response)),
                Some(egui::Popup::default_response_id(&output_menu.response)),
            ];
            // Alt + letters asked for a menu (see keynav)
            if let Some(m) = open_menu {
                let r = if m == 0 { &file_menu.response } else { &output_menu.response };
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(r));
                // Tab (or ↓) then goes on to the menu's first item
                r.request_focus();
            }
            ui.separator();
            self.alt_nav.tab_ids.clear();
            for (n, (tab, key, action)) in TABS.into_iter().enumerate() {
                let mut label = t(key);
                if (tab == Tab::Service && self.service_dirty)
                    || (tab == Tab::Songs && self.songs.dirty)
                    || (tab == Tab::Designer && self.designer.dirty)
                {
                    label.push_str(" •");
                }
                // Alt+3 … Alt+7: after the two menus (see keynav::bar_items)
                let keys = format!("{}\nAlt+{}", sc.describe(action), n + 3);
                let r = ui.selectable_label(self.tab == tab, label).on_hover_text(keys.trim_start());
                self.alt_nav.tab_ids.push((tab, r.id));
                if r.clicked() {
                    self.tab = tab;
                }
            }
        });
    }

    pub fn start_local_client(&mut self) {
        match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("canvas").arg("127.0.0.1").spawn()) {
            Ok(_) => self.notify(t("output.client_started")),
            Err(e) => self.error(e.to_string()),
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let live = if self.settings.live_follows_selection { t("status.live_on") } else { t("status.live_off") };
            ui.label(live);
            ui.separator();
            // also here: a modal is not drawn in the frame it first appears in (egui sizes it
            // then), and the work starts in the next frame
            if let Some(job) = &self.file_job {
                ui.spinner();
                ui.strong(job.status());
                ui.separator();
            }
            if let Some(status) = self.bible_import_status() {
                ui.spinner();
                ui.strong(status);
                ui.separator();
            }
            if self.blank {
                ui.colored_label(LIVE_COLOR, t("status.blank"));
                ui.separator();
            }
            if self.frozen.is_some() {
                ui.colored_label(LIVE_COLOR, t("status.frozen")).on_hover_text(t("output.freeze_hint"));
                ui.separator();
            }
            self.alert_status(ui);
            if let Some(s) = &self.server {
                let n = s.clients().len();
                ui.label(tf("status.clients", &[("n", &n.to_string())]));
                ui.separator();
            }
            let zoom = ui.ctx().zoom_factor();
            if (zoom - 1.0).abs() > 0.001 {
                let r = ui.add(egui::Button::new(format!("🔍 {:.0} %", zoom * 100.0)).small()).on_hover_text(t("status.zoom_reset"));
                if r.clicked() {
                    ui.ctx().set_zoom_factor(1.0);
                }
                ui.separator();
            }
            let file = self.service_path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| t("service.unsaved_new"));
            ui.label(format!("{}{}", file, if self.service_dirty { " *" } else { "" }));
            if let Some((msg, at)) = &self.status
                && at.elapsed().as_secs() < 8
            {
                ui.separator();
                ui.label(msg);
            }
        });
    }
}

/// One frame of the output window (or of the program's window in `--cli` mode, `root`):
/// the live picture, the alert and clock, its keys, and putting it on its screen.
fn output_frame(ui: &mut egui::Ui, o: &mut OutputShared, title: &str, root: bool) {
    let vctx = ui.ctx().clone();
    vctx.input_mut(|i| shortcuts::digits_by_position(&mut i.events));
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    if render::paints_black_behind(o.transparent, &o.scene) {
        painter.rect_filled(rect, 0.0, egui::Color32::BLACK);
    }
    let textures = o.textures.get_or_insert_with(|| TextureCache::new(storage::paths().media()));
    let slide = render::fit_16_9(rect);
    render::draw_scene_live(&painter, slide, &o.scene, textures);
    if let Some((alert, since)) = &o.alert
        && render::draw_alert(&painter, slide, alert, since.elapsed().as_secs_f32())
    {
        // ~60 frames per second while it runs
        vctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    if o.clock.show {
        let secs = crate::clock::now_secs();
        crate::clock::draw(&painter, rect, slide.width(), &o.clock, secs);
        vctx.request_repaint_after(crate::clock::repaint_in(&o.clock, secs));
    }
    let mut wake_main = false;
    // double click toggles fullscreen, Esc leaves it (or cancels the question about it)
    let resp = ui.interact(rect, egui::Id::unique("output_area"), egui::Sense::click());
    if resp.double_clicked() {
        o.fullscreen = Some(true);
        wake_main = true;
    }
    if vctx.input(|i| i.key_pressed(Key::Escape)) {
        o.escape = true;
        wake_main = true;
    }
    if !root && vctx.input(|i| i.viewport().close_requested()) {
        o.close = true;
        wake_main = true;
    }
    if o.keys_enabled && vctx.input(|i| i.focused) {
        let focus = shortcuts::KeyFocus::of(&vctx, false);
        // the keys work as in the main window (the operator often clicks the output); an
        // output drawn inside the main window (embedded viewports) leaves them to the main
        // window, except the slide and output keys
        let embedded = !root && vctx.embed_viewports();
        let actions = o.shortcuts.triggered(&vctx, focus, |a| {
            if embedded {
                a.is_navigation() || matches!(a, Action::ToggleOutput | Action::OutputFullscreen | Action::VideoPlayPause)
            } else {
                o.enabled.contains(&a)
            }
        });
        if let Some(j) = o.mark_keys.consume(&vctx, shortcuts::KeyFocus::None) {
            o.jump = Some(j);
            wake_main = true;
        }
        if !actions.is_empty() {
            o.actions.extend(actions);
            wake_main = true;
        }
    }
    // Windows Peek (the taskbar previews) must not hide the projected picture
    if o.peek_marked.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(2)) {
        o.peek_marked = crate::peek::keep_shown(title).then(Instant::now);
        if o.peek_marked.is_none() {
            vctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    keep_output_fullscreen(o, &vctx);
    place_output_window(o, &vctx);
    if o.hide_cursor {
        // the pointer would show on the projector when moved over to it
        vctx.set_cursor_icon(egui::CursorIcon::None);
    }
    if wake_main && !root {
        // the main window does the work (and sends the new slide back here)
        vctx.request_repaint_of(ViewportId::ROOT);
    } else if wake_main {
        vctx.request_repaint();
    }
}

/// How long the output window has to be out of full screen (or minimized) without the
/// program asking for it before it is put back.
const LOST_FULLSCREEN_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

/// The output should be full screen on another screen, but the desktop took it out of full
/// screen or minimized it (a key of the window manager: Super+↓ on GNOME, a Hyprland bind,
/// Win+D on Windows, …): it is put back, and the main window shows a warning.
fn keep_output_fullscreen(o: &mut OutputShared, vctx: &egui::Context) {
    if !o.guard_fullscreen || o.placing.is_some() {
        o.lost_since = None;
        return;
    }
    let (fullscreen, minimized) = vctx.input(|i| (i.viewport().fullscreen, i.viewport().minimized));
    let lost = fullscreen == Some(false) || minimized == Some(true);
    if !lost {
        o.lost_since = None;
        return;
    }
    let since = *o.lost_since.get_or_insert_with(Instant::now);
    if since.elapsed() < LOST_FULLSCREEN_AFTER {
        vctx.request_repaint_after(LOST_FULLSCREEN_AFTER);
        return;
    }
    crate::log_info(&format!("output window left full screen by itself (fullscreen {fullscreen:?}, minimized {minimized:?}): put back"));
    o.lost_since = None;
    if minimized == Some(true) {
        vctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    }
    o.placing = Some(Placing { next_at: Instant::now(), ..Placing::new(true) });
    o.lost_fullscreen = true;
    vctx.request_repaint_of(ViewportId::ROOT);
}

/// Runs in the output window (each of its frames): the next step of putting it on its
/// screen, once the last step had time to take effect. Every step is written to start.log.
fn place_output_window(o: &mut OutputShared, vctx: &egui::Context) {
    use crate::screens::{self, Seen, Step};
    let ppp = vctx.pixels_per_point();
    let phys = |v: f32| (v * ppp).round();
    let seen = vctx.input(|i| {
        let v = i.viewport();
        Seen {
            outer: v.outer_rect.map(|r| (phys(r.min.x) as i32, phys(r.min.y) as i32, phys(r.width()) as u32, phys(r.height()) as u32)),
            inner_size: v.inner_rect.map(|r| (phys(r.width()) as u32, phys(r.height()) as u32)),
            fullscreen: v.fullscreen,
        }
    });
    // which screen it is on (to remember it)
    if let Some((x, y, w, h)) = seen.outer {
        o.on_screen = o.monitors.iter().position(|m| screens::contains(m, (x + w as i32 / 2, y + h as i32 / 2)));
    }
    let Some(p) = &mut o.placing else { return };
    let now = Instant::now();
    if now < p.next_at {
        vctx.request_repaint_after(p.next_at - now);
        return;
    }
    let target = o.target.as_ref();
    let step = match (target, p.fullscreen) {
        (Some((_, m)), true) => screens::fullscreen_step(m, &seen, p.done),
        // one screen: full screen where it is
        (None, true) => (seen.fullscreen != Some(true) && p.done < 3).then_some(Step::EnterFullscreen),
        (m, false) => screens::windowed_step(m.map(|(_, m)| m), &seen, p.done),
    };
    let what = format!("output window: {seen:?}, target {:?}", target.map(|(i, m)| (i, &m.name, m.pos, m.size)));
    let Some(step) = step else {
        crate::log_info(&format!("{what}: placed after {} steps", p.done));
        o.placing = None;
        return;
    };
    if p.done >= screens::MAX_STEPS {
        crate::log_info(&format!("{what}: not placed after {} steps, giving up", p.done));
        o.placing = None;
        return;
    }
    crate::log_info(&format!("{what}: step {} {step:?}", p.done + 1));
    let cmd = match step {
        Step::SetMonitor => match target {
            Some((i, _)) => ViewportCommand::SetMonitor(*i),
            None => ViewportCommand::Fullscreen(true),
        },
        Step::LeaveFullscreen => ViewportCommand::Fullscreen(false),
        // egui takes points of this window (its own scale) and makes physical pixels of them
        Step::MoveTo((x, y)) => ViewportCommand::OuterPosition(egui::pos2(x as f32 / ppp, y as f32 / ppp)),
        Step::EnterFullscreen => ViewportCommand::Fullscreen(true),
    };
    vctx.send_viewport_cmd(cmd);
    p.done += 1;
    // a move to a screen with another scale, or a full screen switch, takes a moment
    p.next_at = now + std::time::Duration::from_millis(250);
    vctx.request_repaint_after(std::time::Duration::from_millis(260));
}

/// Red of everything that is live (and of warnings).
pub const LIVE_COLOR: egui::Color32 = egui::Color32::from_rgb(230, 80, 80);

/// Picture formats that can be imported.
pub const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "tif", "tiff", "ico", "tga", "pbm", "pgm", "ppm", "pnm", "pam", "qoi", "dds",
    "hdr", "exr", "ff", "heic", "heif", "hif", "avif",
];

pub fn output_id() -> ViewportId {
    ViewportId::from_hash_of("oh-presenter-output")
}

impl App {
    /// Sends commands to this program (the command line, the MCP server).
    pub fn remote_sender(&self, ctx: &egui::Context) -> crate::remote::Sender {
        crate::remote::Sender::new(self.remote_tx.clone(), ctx.clone())
    }

    /// What runs whether or not the window is drawn: the commands of the command line / MCP
    /// and the background work they wait for (after the start's loading).
    pub fn logic_tick(&mut self, ctx: &egui::Context) {
        if self.loading.is_some() {
            return;
        }
        self.poll_remote(ctx);
        self.poll_bible_import(ctx);
    }

    /// Runs the commands that came from the command line / the MCP server.
    fn poll_remote(&mut self, ctx: &egui::Context) {
        while let Ok(req) = self.remote_rx.try_recv() {
            if std::time::Instant::now() > req.deadline {
                // its sender stopped waiting: it is not done later behind its back
                continue;
            }
            let out = self.run_command(&req.name, &req.args, ctx);
            let _ = req.reply.send(out);
        }
    }

    /// Starts / stops the MCP server as the settings say.
    fn sync_mcp(&mut self) {
        let want = (self.settings.mcp_enabled || self.mcp_forced).then_some(self.settings.mcp_port);
        if self.mcp.as_ref().map(|s| s.port) == want {
            return;
        }
        if want.is_none() {
            self.mcp = None;
            self.mcp_error = None;
            return;
        }
        // a port that failed is not tried again on every frame (only after a change)
        if self.mcp_error.as_ref().is_some_and(|e| e.starts_with(&format!("127.0.0.1:{}:", self.settings.mcp_port))) {
            return;
        }
        self.mcp = None;
        if self.settings.mcp_port < 1024 {
            self.mcp_error = Some(format!("127.0.0.1:{}: the port must be 1024–65535", self.settings.mcp_port));
            return;
        }
        let ctx = self.remote_ctx.clone();
        match ctx.map(|c| crate::remote::mcp::Server::start(self.settings.mcp_port, self.remote_sender(&c))) {
            Some(Ok(s)) => {
                self.mcp = Some(s);
                self.mcp_error = None;
            }
            Some(Err(e)) => {
                crate::log_error(&format!("MCP server: {e}"));
                self.mcp_error = Some(e);
            }
            None => {}
        }
    }

    /// Asks the system to stay awake while `prevent_sleep` is on (not in tests).
    fn sync_awake(&mut self) {
        let want = self.settings.prevent_sleep && !cfg!(test);
        if want != self.awake.is_some() {
            self.awake = want.then(crate::awake::Inhibitor::start);
        }
    }

    /// The desktop's keys are off while the output is full screen on another screen.
    fn sync_desktop_guard(&mut self) {
        let want = self.settings.guard_desktop_keys && self.output_on_other_screen();
        if let Some(g) = &mut self.desktop_guard {
            g.set(want);
        }
    }

    #[cfg(test)]
    pub fn desktop_guard_engaged(&self) -> bool {
        self.desktop_guard.as_ref().is_some_and(|g| g.engaged())
    }

    #[cfg(test)]
    pub fn mcp_port(&self) -> Option<u16> {
        self.mcp.as_ref().map(|s| s.port)
    }
}

impl eframe::App for App {
    /// Runs before every frame and also while the window is minimized or covered (no frame
    /// is drawn then): the command line and MCP get their answers anyway.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.root_window.is_none() {
            self.root_window = frame.winit_window().cloned();
        }
        self.frame(ui);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.transparent_windows {
            // the output window lets what is behind it show (the main window paints its own
            // background, see `frame`)
            [0.0; 4]
        } else {
            visuals.panel_fill.to_normalized_gamma_f32()
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(g) = &mut self.desktop_guard {
            g.set(false);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.menu_arrows_as_tab(ctx, raw_input);
        self.tab_from_current_tab(ctx, raw_input);
    }
}

impl App {
    /// One frame of the whole UI.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.limit_frame_rate();
        if !crate::start_guard::frame() {
            // the start is confirmed a few frames in (see start_guard)
            ctx.request_repaint();
        }
        if self.transparent_windows && !self.cli {
            // the window is transparent (for the output's sake): the program is not
            let fill = ctx.global_style().visuals.panel_fill;
            ctx.layer_painter(egui::LayerId::background()).rect_filled(ui.max_rect(), 0.0, fill);
        }
        self.retry_placement(&ctx);
        if let Some(pos) = self.pending_main_position.take() {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        if self.poll_loading() {
            // the projector goes black right away; the program shows after loading
            self.show_output(&ctx);
            if self.cli {
                // `--cli`: this window is the projector, which stays black meanwhile
                ui.painter().rect_filled(ui.max_rect(), 0.0, egui::Color32::BLACK);
            } else if let Some(loading) = &mut self.loading {
                loading.show(ui);
            }
            return;
        }

        ctx.input_mut(|i| shortcuts::digits_by_position(&mut i.events));

        if !self.startup_commands.is_empty() {
            // the command line's options, now that the library is there
            for (name, args) in std::mem::take(&mut self.startup_commands) {
                match self.run_command(&name, &args, &ctx) {
                    Ok(out) if self.cli => println!("{name}: {}", out.lines().next().unwrap_or_default()),
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("oh-presenter-rs: {name}: {e}");
                        if !self.cli {
                            self.error(format!("{name}: {e}"));
                        }
                    }
                }
            }
        }
        if self.cli {
            // no program window to ask in: closing the output ends the program, and messages
            // go to the command line
            if ctx.input(|i| i.viewport().close_requested()) {
                self.quit_confirmed = true;
            }
            if let Some(d) = self.dialog.take() {
                match d {
                    Dialog::Message(m) => eprintln!("{m}"),
                    other => crate::log_info(&format!("--cli: dialog {other:?} dropped")),
                }
            }
        }
        // closing the main window always asks first (and offers to save unsaved work)
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_confirmed {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() {
                self.request(Then::Quit);
            }
        }
        if self.quit_confirmed {
            // the desktop's keys come back before the program ends
            if let Some(g) = &mut self.desktop_guard {
                g.set(false);
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.poll_remote(&ctx);
        self.sync_mcp();

        self.poll_file_dialog(&ctx);
        self.poll_legacy_scan(&ctx);
        self.poll_indexing(&ctx);
        self.poll_bible_import(&ctx);
        self.poll_alert(&ctx);
        if let Some(server) = &self.server {
            server.clock(&self.settings.clock);
        }
        self.poll_video_import(&ctx);
        self.sync_video_audio();
        if self.tab != Tab::Service {
            // the video keys follow a click in the Service tab, made again after coming back
            self.service_area = None;
        }
        if self.tab != Tab::Settings {
            // a key capture started in Settings must not keep swallowing keys elsewhere
            self.capture = None;
        }
        self.show_output(&ctx);
        self.sync_desktop_guard();
        self.sync_awake();
        if self.cli {
            // `--cli`: this window is the output; nothing else is shown
            let shared = self.output.clone();
            let mut o = shared.lock().unwrap_or_else(|e| e.into_inner());
            egui::CentralPanel::no_frame().show(ui, |ui| output_frame(ui, &mut o, &t("output.title"), true));
            return;
        }
        if ctx.input(|i| i.focused) {
            self.video_keys(&ctx);
            self.service_column_keys(&ctx);
            self.handle_keys(&ctx);
        }
        // after the shortcuts (an Alt shortcut someone set up still works), before the UI
        // (so the letters typed with Alt never reach a text field)
        self.alt_navigation(&ctx);
        self.keyboard_scroll(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| match self.tab {
            Tab::Service => self.service_tab(ui),
            Tab::Songs => self.songs_tab(ui),
            Tab::Designer => self.designer_tab(ui),
            Tab::Bible => self.bible_tab(ui),
            Tab::Settings => self.settings_tab(ui),
        });
        self.show_dialog(&ctx);
        self.show_file_dialog_wait(&ctx);
        self.alt_navigation_hint(&ctx);
        self.goto_item_hint(&ctx);
        self.keyboard_focus_frame(&ctx);
        if self.tab == Tab::Designer {
            self.designer_commit(&ctx);
        }
        if self.tab != Tab::Service {
            // the live preview (with its video decoder) is only on the Service tab
            self.textures.stop_video();
        }
        if self.server.is_some() {
            // keeps the client counter fresh
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        }
    }
}

#[cfg(test)]
impl App {
    /// Panel ids of the Service tab's left and right column.
    pub fn service_panel_ids(&self) -> Option<(egui::Id, egui::Id)> {
        self.service_cols.panels()
    }
    /// The id of the live video's preview (it takes Space / ← →).
    pub fn video_preview_id_for_test() -> egui::Id {
        Self::video_preview_id()
    }

    /// As if the output window reported a double click (`Some(true)`), Esc (`Some(false)`)
    /// or its close button; handled on the next frame.
    pub fn output_reports(&self, fullscreen: Option<bool>, close: bool) {
        let mut o = self.output.lock().unwrap_or_else(|e| e.into_inner());
        match fullscreen {
            Some(false) => o.escape = true,
            f => o.fullscreen = f,
        }
        o.close = close;
    }

    /// The id of row `i` of the service item list (last frame).
    pub fn service_row_id_for_test(&self, i: usize) -> Option<egui::Id> {
        self.service_row_ids.get(i).copied()
    }

    /// The output window is where it should be (no placing steps left).
    pub fn output_placing_done(&self) {
        self.output.lock().unwrap_or_else(|e| e.into_inner()).placing = None;
    }

    /// Whether the output window is being put (back) on its screen.
    pub fn output_placing(&self) -> bool {
        self.output.lock().unwrap_or_else(|e| e.into_inner()).placing.is_some()
    }

    /// Whether the output window hides the mouse pointer (as set on the last frame).
    pub fn output_hides_cursor(&self) -> bool {
        self.output.lock().unwrap_or_else(|e| e.into_inner()).hide_cursor
    }

    /// The screens: output full screen on `output`, the program on `main`.
    pub fn set_screens(&mut self, main: Option<usize>, output: Option<usize>) {
        self.main_monitor = main;
        self.output_monitor = output;
    }
}

#[cfg(test)]
pub fn settings_tab_capture(a: Action) -> settings_tab::Capture {
    settings_tab::Capture::Action(a)
}

#[cfg(test)]
pub fn startup_load(progress: &mut dyn FnMut(f32)) -> startup::Loaded {
    startup::load_for_test(progress)
}

#[cfg(test)]
pub use startup::fraction as startup_fraction;

#[cfg(test)]
pub use service_tab::ServiceArea;

#[cfg(test)]
mod style_tests {
    use super::*;

    /// One pass as eframe makes it, with the desktop's theme `system`.
    fn pass(ctx: &egui::Context, system: Option<egui::Theme>) {
        let input = egui::RawInput { system_theme: system, ..Default::default() };
        ctx.run_ui(input, |_| {}).textures_delta.clear();
    }

    #[test]
    fn the_style_holds_whatever_theme_the_desktop_has() {
        for dark in [true, false] {
            for system in [None, Some(egui::Theme::Dark), Some(egui::Theme::Light)] {
                let ctx = egui::Context::default();
                App::apply_style(&ctx, &Settings { dark_mode: dark, ..Default::default() });
                pass(&ctx, system);
                pass(&ctx, system.map(|t| if t == egui::Theme::Dark { egui::Theme::Light } else { egui::Theme::Dark }));
                let style = ctx.global_style();
                assert_eq!(style.visuals.dark_mode, dark, "dark {dark}, desktop {system:?}");
                assert!(style.spacing.scroll.dormant_handle_opacity > 0.0, "dark {dark}, desktop {system:?}");
                assert!(style.spacing.scroll.floating_allocated_width > 0.0, "dark {dark}, desktop {system:?}");
            }
        }
    }
}
