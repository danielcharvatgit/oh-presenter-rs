//! The service file, the song / design library and the imports (files chosen in the
//! file dialogs are handled when the dialog closes, see [`files::Job`]).

use super::*;

impl App {
    // -----------------------------------------------------------------------
    // Service file handling

    pub fn new_service(&mut self) {
        self.service = Service::default();
        self.service_path = None;
        self.service_mtime = None;
        self.service_dirty = false;
        self.sel_item = None;
        self.sel_slide = 0;
    }

    pub fn request(&mut self, then: Then) {
        let needs = match &then {
            Then::NewService | Then::OpenService(_) => self.service_dirty.then(|| Dialog::UnsavedService { then: then.clone() }),
            Then::NewSong | Then::EditSong(_) => self.songs.dirty.then(|| Dialog::UnsavedSong { then: then.clone() }),
            Then::NewDesign | Then::EditDesign(_) => self.designer.dirty.then(|| Dialog::UnsavedDesign { then: then.clone() }),
            Then::Quit if self.quit_confirmed => None,
            Then::Quit if self.has_unsaved() => Some(Dialog::UnsavedOnQuit),
            Then::Quit => Some(Dialog::ConfirmQuit),
        };
        match needs {
            Some(d) => self.dialog = Some(d),
            None => self.run(then),
        }
    }

    pub fn has_unsaved(&self) -> bool {
        self.service_dirty || self.songs.dirty || self.designer.dirty
    }

    pub fn run(&mut self, then: Then) {
        match then {
            Then::NewService => self.new_service(),
            Then::OpenService(Some(p)) => self.open_service(p),
            Then::OpenService(None) => self.open_file_dialog(
                files::Spec::new(files::Mode::PickFile, t("service.open"))
                    .filter(t("file.service_filter"), &[formats::SERVICE_EXT, "osz", "oszl", "ohpres"]),
                files::Purpose::OpenService,
            ),
            Then::Quit => {
                self.quit_confirmed = true;
            }
            Then::NewSong => {
                self.songs.song = Self::blank_song();
                self.songs.in_library = false;
                self.songs.dirty = false;
            }
            Then::EditSong(song) => {
                self.songs.in_library = self.lib.song(&song.id).is_some();
                self.songs.song = song;
                self.songs.dirty = false;
                self.tab = Tab::Songs;
            }
            Then::NewDesign => {
                let d = Design { id: make_id(), name: t("designer.untitled"), doc: CanvasDoc::default() };
                self.designer_load(d, false);
            }
            Then::EditDesign(d) => {
                let in_lib = self.lib.design(&d.id).is_some();
                self.designer_load(d, in_lib);
                self.tab = Tab::Designer;
            }
        }
    }

    pub(super) fn designer_load(&mut self, d: Design, in_library: bool) {
        let ds = &mut self.designer;
        ds.committed = d.doc.clone();
        ds.design = d;
        ds.in_library = in_library;
        ds.dirty = false;
        ds.selected.clear();
        ds.undo.clear();
        ds.redo.clear();
    }

    pub fn open_service(&mut self, path: PathBuf) {
        match formats::load_service(&path) {
            Ok(service) => {
                let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                self.new_service();
                self.service = service;
                if ext == formats::SERVICE_EXT {
                    self.service_path = Some(path.clone());
                    self.service_mtime = storage::mtime(&path);
                    self.settings.add_recent(&path.to_string_lossy());
                    self.save_settings();
                } else {
                    // imported from another format: saving must go to a new .ohsvc file,
                    // never back over the original
                    self.service_dirty = true;
                }
                self.notify(tf("service.opened", &[("file", &path.to_string_lossy()), ("n", &self.service.items.len().to_string())]));
                if !self.service.items.is_empty() {
                    self.sel_item = Some(ItemRef::Service(0));
                    self.sel_slide = 0;
                }
            }
            Err(e) => self.error(tf("error.open", &[("file", &path.to_string_lossy()), ("err", &e)])),
        }
    }

    /// "Save service": writes back to the service's own file, unless that file was
    /// changed by someone else in the meantime, then asks.
    pub fn save_service(&mut self) {
        self.save_service_then(None);
    }

    /// Saves the service, then (once it really is saved) does `then`. A new
    /// service first asks for a file name, so `then` may run a few frames later.
    pub fn save_service_then(&mut self, then: Option<Then>) {
        match self.service_path.clone() {
            None => self.save_service_as_then(then),
            Some(path) => {
                if path.exists() && storage::mtime(&path) != self.service_mtime {
                    self.dialog = Some(Dialog::ChangedOnDisk { path });
                } else {
                    self.write(WriteKind::Service, path);
                    self.after_service_saved(then);
                }
            }
        }
    }

    pub(super) fn after_service_saved(&mut self, then: Option<Then>) {
        if let Some(th) = then
            && !self.service_dirty
            && self.dialog.is_none()
        {
            self.run(th);
        }
    }

    pub fn save_service_as(&mut self) {
        self.save_service_as_then(None);
    }

    pub(super) fn save_service_as_then(&mut self, then: Option<Then>) {
        let name = self
            .service_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}.{}", t("service.default_name"), formats::SERVICE_EXT));
        self.open_file_dialog(
            files::Spec::new(files::Mode::SaveFile, t("service.save_as"))
                .filter(t("file.service_filter"), &[formats::SERVICE_EXT])
                .file_name(name),
            files::Purpose::SaveServiceAs { then },
        );
    }

    /// Opens a system file dialog without blocking the UI; the answer is
    /// handled in [`Self::poll_file_dialog`]. Only one dialog at a time.
    pub fn open_file_dialog(&mut self, spec: files::Spec, purpose: files::Purpose) {
        if !self.file_busy() {
            self.file_dialog = Some(files::Pending::open(spec, purpose));
        }
    }

    /// A file dialog is open, or the files chosen in it are still waiting to be handled: the
    /// main window takes no keys meanwhile.
    pub fn file_busy(&self) -> bool {
        self.file_dialog.is_some() || self.file_job.is_some()
    }

    /// Called every frame: a closed dialog's files become a job; the frame drawn then says
    /// what is done with them, and the next frame does it.
    pub(super) fn poll_file_dialog(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.file_job.take_if(|j| j.shown) {
            self.file_chosen(job.purpose, job.files);
            return;
        }
        let Some(pending) = &self.file_dialog else { return };
        let Some(chosen) = pending.poll() else {
            // keep polling while the dialog is open
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        let purpose = self.file_dialog.take().unwrap().purpose;
        if chosen.is_empty() {
            return; // cancelled
        }
        self.file_job = Some(files::Job { purpose, files: chosen, shown: false });
        ctx.request_repaint();
    }

    /// Does what the dialog was opened for with the chosen files.
    pub(super) fn file_chosen(&mut self, purpose: files::Purpose, chosen: Vec<PathBuf>) {
        let Some(first) = chosen.first().cloned() else { return };
        match purpose {
            files::Purpose::OpenService => self.open_service(first),
            files::Purpose::SaveServiceAs { then } => {
                self.write_new(WriteKind::Service, storage::with_extension(first, formats::SERVICE_EXT));
                self.after_service_saved(then);
            }
            files::Purpose::Export { kind, ext } => self.write_new(kind, storage::with_extension(first, &ext)),
            files::Purpose::ExportAllSongs => self.write(WriteKind::AllSongsOpenLyrics, first),
            files::Purpose::ImportSongs => self.import_song_files(chosen),
            files::Purpose::ImportDesigns => self.import_design_files(chosen),
            files::Purpose::ImportImages => self.import_image_files(chosen),
            files::Purpose::ImportVideos => self.import_video_files(chosen),
            files::Purpose::ImportBackup => self.import_backup_file(first),
            files::Purpose::ImportBible => self.import_bible_files(chosen),
            files::Purpose::ImportLegacy => self.import_legacy_files(chosen),
            files::Purpose::Background(target) => self.background_file_chosen(target, &first),
            files::Purpose::DesignerAddImage => {
                if let Some(media) = self.store_image(&first) {
                    self.designer_add(ObjectKind::Image { media, opacity: 1.0 });
                }
            }
            files::Purpose::DesignerReplaceImage(id) => {
                if let Some(m) = self.store_image(&first)
                    && let Some(ObjectKind::Image { media, .. }) =
                        self.designer.design.doc.objects.iter_mut().find(|o| o.id == id).map(|o| &mut o.kind)
                {
                    *media = m;
                }
            }
        }
    }

    /// A small modal while a system file dialog is open, so nothing is changed
    /// underneath it (the output window keeps running).
    /// Then, while the chosen files are handled, what is being done with them.
    pub(super) fn show_file_dialog_wait(&mut self, ctx: &egui::Context) {
        let text = match (&self.file_dialog, &mut self.file_job) {
            (_, Some(job)) => {
                // only a pass that is painted counts (egui may discard one and run another)
                job.shown |= !ctx.will_discard();
                ctx.request_repaint();
                job.status()
            }
            (Some(_), None) => t("file.dialog_open"),
            (None, None) => return,
        };
        egui::Modal::new(egui::Id::unique("file_dialog_wait")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(text);
            });
        });
    }

    /// Writes to a newly chosen path: asks before replacing an existing file.
    pub fn write_new(&mut self, kind: WriteKind, path: PathBuf) {
        let is_own_service = matches!(kind, WriteKind::Service) && self.service_path.as_ref() == Some(&path);
        if path.exists() && !is_own_service {
            self.dialog = Some(Dialog::FileExists { path, kind });
        } else {
            self.write(kind, path);
        }
    }

    /// Picks a file to export to, then writes it (with overwrite protection).
    pub fn export_to(&mut self, kind: WriteKind, default_name: &str, filter: &str, ext: &str) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::SaveFile, t("menu.export")).filter(filter, &[ext]).file_name(default_name),
            files::Purpose::Export { kind, ext: ext.to_string() },
        );
    }

    pub fn write(&mut self, kind: WriteKind, path: PathBuf) {
        let file = path.to_string_lossy().to_string();
        let result: Result<String, String> = match &kind {
            WriteKind::Service => formats::save_service(&path, &self.service).map(|_| {
                self.service_path = Some(path.clone());
                self.service_mtime = storage::mtime(&path);
                self.service_dirty = false;
                self.settings.add_recent(&file);
                let _ = self.settings.save();
                tf("service.saved", &[("file", &file)])
            }),
            WriteKind::ServiceOsz => formats::export_osz(&path, &self.service).map(|skipped| {
                if skipped.is_empty() {
                    tf("export.done", &[("file", &file)])
                } else {
                    tf("export.osz_skipped", &[("file", &file), ("items", &skipped.join(", "))])
                }
            }),
            WriteKind::SongOpenLyrics(song) => storage::write_atomic(&path, formats::song_to_openlyrics(song).as_bytes(), true)
                .map(|_| tf("export.done", &[("file", &file)]))
                .map_err(|e| e.to_string()),
            WriteKind::AllSongsOpenLyrics => self.export_all_songs(&path),
            WriteKind::Design(d) => formats::export_design(&path, d).map(|_| tf("export.done", &[("file", &file)])),
            WriteKind::Backup => formats::export_backup(&path).map(|n| tf("export.backup_done", &[("file", &file), ("n", &n.to_string())])),
            WriteKind::LangTemplate => storage::write_atomic(&path, crate::i18n::BUILTIN_EN.as_bytes(), true)
                .map(|_| tf("export.done", &[("file", &file)]))
                .map_err(|e| e.to_string()),
            WriteKind::BibleTxt(id) => match Bible::load(id) {
                Some(b) => storage::write_atomic(&path, b.to_txt().as_bytes(), true)
                    .map(|_| tf("export.done", &[("file", &file)]))
                    .map_err(|e| e.to_string()),
                None => Err(t("bible.none")),
            },
        };
        match result {
            Ok(msg) => self.notify(msg),
            Err(e) => self.error(tf("error.save", &[("file", &file), ("err", &e)])),
        }
    }

    /// Exports every song into a folder (chosen as `dir`), one OpenLyrics file each.
    /// Existing files are never replaced: clashing names get a number.
    pub(super) fn export_all_songs(&mut self, dir: &std::path::Path) -> Result<String, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for song in &self.lib.songs {
            let path = storage::unique_path(&dir.join(format!("{}.xml", storage::safe_file_name(&song.title))));
            storage::write_atomic(&path, formats::song_to_openlyrics(song).as_bytes(), false).map_err(|e| e.to_string())?;
        }
        Ok(tf("export.songs_done", &[("n", &self.lib.songs.len().to_string()), ("file", &dir.to_string_lossy())]))
    }

    // -----------------------------------------------------------------------
    // Songs / designs in the library

    pub fn save_song(&mut self, as_new: bool, confirmed: bool) {
        let mut song = self.songs.song.clone();
        song.title = song.title.trim().to_string();
        if song.title.is_empty() {
            return self.error(t("songs.need_title"));
        }
        if as_new {
            song.id = make_id();
            if self.lib.title_clash(&song) || self.lib.songs.iter().any(|s| s.title == song.title) {
                song.title = self.unique_song_title(&song.title);
            }
        } else if !confirmed && self.lib.title_clash(&song) {
            self.dialog = Some(Dialog::SongTitleClash { as_new });
            return;
        }
        match self.lib.save_song(&song) {
            Ok(()) => {
                // refresh copies of this song in the service
                let mut updated = 0;
                for item in &mut self.service.items {
                    if let ItemKind::Song(s) = &mut item.kind
                        && s.id == song.id
                        && *s != song
                    {
                        *s = song.clone();
                        updated += 1;
                    }
                }
                if updated > 0 {
                    self.service_dirty = true;
                }
                self.notify(if updated > 0 {
                    tf("songs.saved_and_updated", &[("title", &song.title), ("n", &updated.to_string())])
                } else {
                    tf("songs.saved", &[("title", &song.title)])
                });
                self.songs.song = song;
                self.songs.in_library = true;
                self.songs.dirty = false;
            }
            Err(e) => self.error(tf("error.save", &[("file", &song.title), ("err", &e.to_string())])),
        }
    }

    pub(super) fn unique_song_title(&self, title: &str) -> String {
        (2..).map(|n| format!("{title} ({n})")).find(|t| !self.lib.songs.iter().any(|s| &s.title == t)).unwrap()
    }

    pub fn save_design(&mut self, as_new: bool, confirmed: bool) {
        let mut d = self.designer.design.clone();
        d.name = d.name.trim().to_string();
        if d.name.is_empty() {
            return self.error(t("designer.need_name"));
        }
        if as_new {
            d.id = make_id();
            if self.lib.designs.iter().any(|x| x.name == d.name) {
                d.name = (2..).map(|n| format!("{} ({n})", d.name)).find(|t| !self.lib.designs.iter().any(|x| &x.name == t)).unwrap();
            }
        } else if !confirmed && self.lib.design_name_clash(&d) {
            self.dialog = Some(Dialog::DesignNameClash { as_new });
            return;
        }
        match self.lib.save_design(&d) {
            Ok(()) => {
                self.notify(tf("designer.saved", &[("name", &d.name)]));
                self.designer.design = d;
                self.designer.in_library = true;
                self.designer.dirty = false;
            }
            Err(e) => self.error(tf("error.save", &[("file", &d.name), ("err", &e.to_string())])),
        }
    }

    pub fn add_to_service(&mut self, kind: ItemKind) {
        let pos = match self.sel_item {
            Some(ItemRef::Service(i)) => i + 1,
            _ => self.service.items.len(),
        };
        let title = ServiceItem::new(kind.clone()).title();
        self.service.items.insert(pos, ServiceItem::new(kind));
        self.service_dirty = true;
        // keep the live position pointing at the same item
        if let Some((ItemRef::Service(i), s)) = self.live_pos
            && i >= pos
        {
            self.live_pos = Some((ItemRef::Service(i + 1), s));
        }
        self.notify(tf("service.added", &[("title", &title)]));
    }

    /// "Add to service" of the open tab (its button, [`Action::AddToService`], the
    /// `add-to-service` command): Songs the open song, Bible the selected verses (all found
    /// when none is selected), Slide designer the open design, Service the quick passage.
    /// Returns the added item's title.
    pub fn add_selected_to_service(&mut self) -> Result<String, String> {
        let kind = match self.tab {
            Tab::Songs => ItemKind::Song(self.songs.song.clone()),
            Tab::Designer => ItemKind::Design(self.designer.design.clone()),
            Tab::Bible => ItemKind::Bible(self.bible_selected_passage().ok_or("nothing found to add (search the bible first)")?),
            Tab::Service => return self.add_quick_to_service().ok_or_else(|| "no quick passage to add (Bible tab › Show live)".into()),
            Tab::Settings => return Err("nothing to add in the Settings tab".into()),
        };
        let title = ServiceItem::new(kind.clone()).title();
        self.add_to_service(kind);
        Ok(title)
    }

    /// Adds the quick passage (shown live from the Bible tab) to the service; it is no
    /// longer a quick passage then. Returns its title.
    pub fn add_quick_to_service(&mut self) -> Option<String> {
        let q = self.quick.take()?;
        let title = q.title();
        self.add_to_service(q.kind);
        if self.sel_item == Some(ItemRef::Quick) {
            self.sel_item = None;
        }
        Some(title)
    }

    // -----------------------------------------------------------------------
    // Imports

    pub fn import_songs(&mut self) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::PickFiles, t("import.songs"))
                .filter(t("file.song_filter"), &["xml", "cho", "chordpro", "chopro", "pro", "txt", "ohdata", "sqlite"]),
            files::Purpose::ImportSongs,
        );
    }

    pub(super) fn import_song_files(&mut self, files: Vec<PathBuf>) {
        let (mut added, mut same, mut errors) = (0, 0, Vec::new());
        for f in files {
            match formats::import_song_file(&f) {
                Ok(songs) => {
                    for s in songs {
                        match self.lib.import_song(s) {
                            Ok(true) => added += 1,
                            Ok(false) => same += 1,
                            Err(e) => errors.push(e.to_string()),
                        }
                    }
                }
                Err(e) => errors.push(format!("{}: {e}", f.display())),
            }
        }
        let msg = tf("import.songs_done", &[("n", &added.to_string()), ("same", &same.to_string())]);
        if errors.is_empty() {
            self.notify(msg);
        } else {
            self.error(format!("{msg}\n\n{}", errors.join("\n")));
        }
    }

    pub fn import_designs(&mut self) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::PickFiles, t("import.designs"))
                .filter(t("file.design_filter"), &[formats::DESIGN_EXT, "ohcanvas"]),
            files::Purpose::ImportDesigns,
        );
    }

    pub(super) fn import_design_files(&mut self, files: Vec<PathBuf>) {
        let mut errors = Vec::new();
        let mut n = 0;
        for f in files {
            match formats::import_design_file(&f).and_then(|d| self.lib.import_design(d).map_err(|e| e.to_string())) {
                Ok(true) => n += 1,
                Ok(false) => {}
                Err(e) => errors.push(format!("{}: {e}", f.display())),
            }
        }
        let msg = tf("import.designs_done", &[("n", &n.to_string())]);
        if errors.is_empty() { self.notify(msg) } else { self.error(format!("{msg}\n\n{}", errors.join("\n"))) }
    }

    pub fn import_image_slides(&mut self) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::PickFiles, t("import.images")).filter(t("file.image_filter"), IMAGE_EXTS),
            files::Purpose::ImportImages,
        );
    }

    pub(super) fn import_image_files(&mut self, files: Vec<PathBuf>) {
        for f in files {
            match formats::read_image_file(&f)
                .and_then(|(b, ext)| storage::store_media_bytes(&b, &ext).map(|m| (m, b)).map_err(|e| e.to_string()))
            {
                Ok((media, bytes)) => {
                    let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    self.add_to_service(ItemKind::Design(formats::full_screen_image(&name, media, &bytes)));
                }
                Err(e) => self.error(tf("error.open", &[("file", &f.to_string_lossy()), ("err", &e)])),
            }
        }
    }

    pub fn import_backup(&mut self) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::PickFile, t("import.backup")).filter(t("file.backup_filter"), &[formats::BACKUP_EXT]),
            files::Purpose::ImportBackup,
        );
    }

    pub(super) fn import_backup_file(&mut self, f: PathBuf) {
        match formats::import_backup(&f, &mut self.lib) {
            Ok(r) => {
                self.bible.bibles = crate::bible::list_bibles();
                self.bible.bookmarks = Bookmarks::load();
                self.notify(tf(
                    "import.backup_done",
                    &[
                        ("songs", &r.songs.to_string()),
                        ("designs", &r.designs.to_string()),
                        ("bibles", &r.bibles.to_string()),
                        ("skipped", &r.skipped.to_string()),
                    ],
                ));
            }
            Err(e) => self.error(tf("error.open", &[("file", &f.to_string_lossy()), ("err", &e)])),
        }
    }

    pub fn import_bible(&mut self) {
        self.open_file_dialog(
            files::Spec::new(files::Mode::PickFiles, t("import.bible"))
                .filter(t("file.bible_filter"), &["xml", "osis", "zef", "sqlite", "txt"]),
            files::Purpose::ImportBible,
        );
    }

    /// Exports the current bible as plain text (it can be imported again).
    pub fn export_bible_txt(&mut self) {
        let Some(b) = &self.bible.current else {
            return self.notify(t("bible.no_bible"));
        };
        let name = format!("{}.txt", storage::safe_file_name(&b.meta.name));
        self.export_to(WriteKind::BibleTxt(b.meta.id.clone()), &name, &t("file.text_filter"), "txt");
    }

    /// Imports bible files one after the other in the background (see [`BibleImport`]).
    pub(crate) fn import_bible_files(&mut self, files: Vec<PathBuf>) {
        match &mut self.bible_import {
            Some(running) => running.queue.extend(files),
            None => self.bible_import = BibleImport::start(files),
        }
    }

    /// What the running bible import has done (the status bar).
    pub fn bible_import_status(&self) -> Option<String> {
        let job = self.bible_import.as_ref()?;
        let percent = (job.read * 100).checked_div(job.total).unwrap_or(0).min(100);
        Some(tf("bible.import_progress", &[("file", &job.name), ("percent", &percent.to_string())]))
    }

    /// Called every frame (and while the window is hidden): a finished bible is added.
    pub(super) fn poll_bible_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.bible_import else { return };
        let mut done = None;
        loop {
            match job.rx.try_recv() {
                Ok(ImportMsg::Progress(read, total)) => (job.read, job.total) = (read, total),
                Ok(ImportMsg::Done(result)) => {
                    done = Some(result);
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    done = Some(Err("the import stopped".to_string()));
                    break;
                }
            }
        }
        let Some(result) = done else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        let file = job.path.clone();
        let queue = std::mem::take(&mut job.queue);
        self.bible_import = BibleImport::start(queue);
        match result {
            Ok(bible) if bible.verse_count() == 0 => self.error(tf("bible.import_empty", &[("file", &file.to_string_lossy())])),
            Ok(bible) => {
                // listed now, together with being chosen here
                if let Err(e) = crate::bible::Bible::publish(&bible.meta.id) {
                    self.error(tf("error.open", &[("file", &file.to_string_lossy()), ("err", &e.to_string())]));
                    ctx.request_repaint();
                    return;
                }
                self.notify(tf("bible.imported", &[("name", &bible.meta.name), ("n", &bible.verse_count().to_string())]));
                self.settings.bible = Some(bible.meta.id.clone());
                self.bible.current = Some(bible);
                self.bible.bibles = crate::bible::list_bibles();
                // a bible imported again under its id: its new text
                self.bible_cache.clear();
                self.bible.index = None;
                self.bible.offer_index = None;
                self.save_settings();
                // a bible in a language with word search gets its index right away
                self.build_missing_indexes(false);
            }
            Err(e) => self.error(tf("error.open", &[("file", &file.to_string_lossy()), ("err", &e)])),
        }
        ctx.request_repaint();
    }
}

enum ImportMsg {
    /// Bytes read of all.
    Progress(u64, u64),
    /// The bible read and saved (an empty one is not saved), or why not.
    Done(Result<crate::bible::Bible, String>),
}

/// A bible being imported on its own thread: the file is read part by part (with
/// progress), parsed and saved there, so the program keeps running (and answering the
/// command line / MCP) meanwhile.
pub struct BibleImport {
    path: PathBuf,
    /// The file's name (the status bar).
    name: String,
    read: u64,
    total: u64,
    rx: std::sync::mpsc::Receiver<ImportMsg>,
    /// Files chosen meanwhile: imported next.
    queue: Vec<PathBuf>,
}

impl BibleImport {
    /// Starts importing the first of `files`; the others wait in its queue.
    fn start(mut files: Vec<PathBuf>) -> Option<Self> {
        if files.is_empty() {
            return None;
        }
        let path = files.remove(0);
        let (tx, rx) = std::sync::mpsc::channel();
        let from = path.clone();
        let spawned = std::thread::Builder::new().name("bible-import".into()).spawn(move || {
            // tell only whole percents (a big file is read in thousands of parts)
            let last = std::cell::Cell::new(u64::MAX);
            let progress = |read: u64, total: u64| {
                let percent = (read * 100).checked_div(total).unwrap_or(100);
                if percent != last.replace(percent) || read == total {
                    let _ = tx.send(ImportMsg::Progress(read, total));
                }
            };
            let result = crate::bible::import_file_with_progress(&from, &progress)
                .and_then(|b| if b.verse_count() == 0 { Ok(b) } else { b.save_unlisted().map(|()| b).map_err(|e| e.to_string()) });
            let _ = tx.send(ImportMsg::Done(result));
        });
        // a thread that could not start drops its sender: the import ends with an error
        drop(spawned);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Some(Self { path, name, read: 0, total: 0, rx, queue: files })
    }
}
