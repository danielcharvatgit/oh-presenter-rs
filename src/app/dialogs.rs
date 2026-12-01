//! The program's dialogs (questions, messages, renaming and the like).

use super::*;

impl App {
    // -----------------------------------------------------------------------
    // Dialogs

    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.clone() else { return };
        let mut close = false;
        let mut next: Option<DialogAction> = None;
        egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            let mut btn = |ui: &mut egui::Ui, label: String, f: Option<DialogAction>| {
                if ui.button(label).clicked() {
                    close = true;
                    next = f;
                }
            };
            match &dialog {
                Dialog::Message(m) => {
                    ui.label(m);
                    ui.add_space(8.0);
                    btn(ui, t("ok"), None);
                }
                Dialog::FileExists { path, kind } => {
                    ui.heading(t("dialog.file_exists"));
                    ui.label(tf("dialog.file_exists_text", &[("file", &path.to_string_lossy())]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let unique = storage::unique_path(path);
                        let (k1, k2, p1) = (kind.clone(), kind.clone(), path.clone());
                        btn(
                            ui,
                            tf("dialog.save_as_copy", &[("name", &unique.file_name().unwrap_or_default().to_string_lossy())]),
                            Some(Box::new(move |app| app.write(k1, unique))),
                        );
                        btn(ui, t("dialog.overwrite"), Some(Box::new(move |app| app.write(k2, p1))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::ChangedOnDisk { path } => {
                    ui.heading(t("dialog.changed_on_disk"));
                    ui.label(tf("dialog.changed_on_disk_text", &[("file", &path.to_string_lossy())]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        btn(ui, t("service.save_as"), Some(Box::new(|app| app.save_service_as())));
                        let p = path.clone();
                        btn(ui, t("dialog.overwrite"), Some(Box::new(move |app| app.write(WriteKind::Service, p))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::UnsavedService { then } => {
                    ui.heading(t("dialog.unsaved_service"));
                    ui.label(t("dialog.unsaved_service_text"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let th = then.clone();
                        btn(ui, t("service.save"), Some(Box::new(move |app| app.save_service_then(Some(th)))));
                        let th = then.clone();
                        btn(ui, t("dialog.discard"), Some(Box::new(move |app| app.run(th))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::UnsavedSong { then } => {
                    ui.heading(t("dialog.unsaved_song"));
                    ui.label(tf("dialog.unsaved_song_text", &[("title", &self.songs.song.title)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let th = then.clone();
                        btn(
                            ui,
                            t("songs.save"),
                            Some(Box::new(move |app| {
                                app.save_song(false, true);
                                if !app.songs.dirty {
                                    app.run(th);
                                }
                            })),
                        );
                        let th = then.clone();
                        btn(ui, t("dialog.discard"), Some(Box::new(move |app| app.run(th))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::UnsavedDesign { then } => {
                    ui.heading(t("dialog.unsaved_design"));
                    ui.label(tf("dialog.unsaved_design_text", &[("name", &self.designer.design.name)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let th = then.clone();
                        btn(
                            ui,
                            t("designer.save"),
                            Some(Box::new(move |app| {
                                app.save_design(false, true);
                                if !app.designer.dirty {
                                    app.run(th);
                                }
                            })),
                        );
                        let th = then.clone();
                        btn(ui, t("dialog.discard"), Some(Box::new(move |app| app.run(th))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::UnsavedOnQuit => {
                    ui.heading(t("dialog.unsaved_quit"));
                    if self.service_dirty {
                        ui.label(format!("• {}", t("dialog.unsaved_quit_service")));
                    }
                    if self.songs.dirty {
                        ui.label(format!("• {}", tf("dialog.unsaved_quit_song", &[("title", &self.songs.song.title)])));
                    }
                    if self.designer.dirty {
                        ui.label(format!("• {}", tf("dialog.unsaved_quit_design", &[("name", &self.designer.design.name)])));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        btn(
                            ui,
                            t("dialog.save_all_quit"),
                            Some(Box::new(|app| {
                                if app.songs.dirty {
                                    app.save_song(false, true);
                                }
                                if app.designer.dirty {
                                    app.save_design(false, true);
                                }
                                if app.songs.dirty || app.designer.dirty || app.dialog.is_some() {
                                    return; // a song / design could not be saved: stay
                                }
                                if app.service_dirty {
                                    // quits once the service is saved (a new one asks for a file first)
                                    app.save_service_then(Some(Then::Quit));
                                } else {
                                    app.quit_confirmed = true;
                                }
                            })),
                        );
                        btn(ui, t("dialog.quit_discard"), Some(Box::new(|app| app.quit_confirmed = true)));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::ConfirmQuit => {
                    ui.heading(t("dialog.confirm_quit"));
                    ui.label(t("dialog.confirm_quit_text"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        btn(ui, t("menu.quit"), Some(Box::new(|app| app.quit_confirmed = true)));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::SongTitleClash { as_new } => {
                    ui.heading(t("dialog.title_clash"));
                    ui.label(tf("dialog.title_clash_text", &[("title", &self.songs.song.title)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let a = *as_new;
                        btn(ui, t("dialog.save_anyway"), Some(Box::new(move |app| app.save_song(a, true))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::DesignNameClash { as_new } => {
                    ui.heading(t("dialog.title_clash"));
                    ui.label(tf("dialog.title_clash_text", &[("title", &self.designer.design.name)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let a = *as_new;
                        btn(ui, t("dialog.save_anyway"), Some(Box::new(move |app| app.save_design(a, true))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::DeleteSong(id) => {
                    let title = self.lib.song(id).map(|s| s.title.clone()).unwrap_or_default();
                    ui.label(tf("dialog.delete_song", &[("title", &title)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let id = id.clone();
                        btn(
                            ui,
                            t("delete"),
                            Some(Box::new(move |app| {
                                if let Err(e) = app.lib.delete_song(&id) {
                                    app.error(e.to_string());
                                } else if app.songs.song.id == id {
                                    app.songs.in_library = false;
                                    app.songs.dirty = true;
                                }
                            })),
                        );
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::DeleteDesign(id) => {
                    let name = self.lib.design(id).map(|s| s.name.clone()).unwrap_or_default();
                    ui.label(tf("dialog.delete_design", &[("name", &name)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let id = id.clone();
                        btn(
                            ui,
                            t("delete"),
                            Some(Box::new(move |app| {
                                if let Err(e) = app.lib.delete_design(&id) {
                                    app.error(e.to_string());
                                } else if app.designer.design.id == id {
                                    app.designer.in_library = false;
                                    app.designer.dirty = true;
                                }
                            })),
                        );
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::RemoveSongColumn(c) => {
                    let name = self.songs.song.columns.get(*c).map(|c| c.name.clone()).unwrap_or_default();
                    ui.label(tf("dialog.remove_column", &[("name", &name)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let c = *c;
                        btn(
                            ui,
                            t("delete"),
                            Some(Box::new(move |app| {
                                app.songs.song.remove_column(c);
                                app.songs.dirty = true;
                            })),
                        );
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::LegacyImport => {
                    self.legacy_import_dialog(ui, &mut close);
                }
                Dialog::Alert => {
                    self.alert_dialog(ui, &mut close);
                }
                Dialog::BibleIndexLanguage(suggested) => {
                    self.bible_index_dialog(ui, suggested, &mut close);
                }
                Dialog::LeaveOutput(change) => {
                    let windowed = *change == OutputChange::Windowed;
                    ui.heading(t(if windowed { "dialog.output_leave" } else { "dialog.output_close" }));
                    ui.label(t("dialog.output_other_screen"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let (change, c) = (*change, ctx.clone());
                        let yes = t(if windowed { "dialog.output_leave_yes" } else { "dialog.output_close_yes" });
                        btn(ui, yes, Some(Box::new(move |app| app.apply_output_change(change, &c))));
                        btn(ui, t("cancel"), None);
                    });
                }
                Dialog::RenameItem(i) => {
                    let i = *i;
                    ui.heading(t("service.rename"));
                    let own = self.service.items.get(i).map(|it| it.own_title()).unwrap_or_default();
                    ui.weak(tf("service.rename_hint", &[("title", &own)]));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.rename_text).desired_width(400.0));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|inp| inp.key_pressed(Key::Enter));
                    ui.add_space(8.0);
                    let name = self.rename_text.clone();
                    let rename: DialogAction = Box::new(move |app| {
                        app.rename_item(i, &name);
                    });
                    if enter {
                        close = true;
                        next = Some(rename);
                    } else {
                        ui.horizontal(|ui| {
                            btn(ui, t("ok"), Some(rename));
                            btn(ui, t("cancel"), None);
                        });
                    }
                }
                Dialog::DeleteBible(id) => {
                    let name = self.bible.bibles.iter().find(|b| &b.id == id).map(|b| b.name.clone()).unwrap_or_default();
                    ui.label(tf("dialog.delete_bible", &[("name", &name)]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let id = id.clone();
                        btn(
                            ui,
                            t("delete"),
                            Some(Box::new(move |app| {
                                Bible::delete(&id);
                                app.bible_cache.remove(&id);
                                app.bible.bibles = crate::bible::list_bibles();
                                if app.bible.current.as_ref().map(|b| b.meta.id == id).unwrap_or(false) {
                                    app.bible.current = None;
                                    app.bible.results.clear();
                                    app.bible.index = None;
                                }
                            })),
                        );
                        btn(ui, t("cancel"), None);
                    });
                }
            }
        });
        // Esc = Cancel (or OK for a plain message) in every dialog
        if !close && ctx.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
            next = None;
            match dialog {
                // "Later": ask again on the next start (and not again right away)
                Dialog::LegacyImport => self.legacy = None,
                Dialog::BibleIndexLanguage(_) => self.bible.index_choice = None,
                _ => {}
            }
        }
        if close {
            self.dialog = None;
            if let Some(f) = next {
                f(self);
            }
        }
    }
}
