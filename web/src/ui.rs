//! What the web edition draws: the top bar with the tabs, the Service, Songs, Bible and
//! Settings tabs, the dialogs and the status bar.

use crate::app::{Dialog, ItemRef, Purpose, TABS, Tab, WebApp};
use crate::i18n::{t, tf};
use crate::model::*;
use crate::render;
use crate::shortcuts::Action;
use eframe::egui::{self, Color32, RichText, Sense, Vec2};

pub const LIVE: Color32 = Color32::from_rgb(220, 60, 60);
/// The ➕ of the buttons that add something (as in the program).
pub const ADD: Color32 = Color32::from_rgb(66, 150, 255);
const THUMB_W: f32 = 176.0;
/// How much of the panel's colour covers a song item's picture (0–255).
const VEIL_ALPHA: u8 = 165;
/// How opaque the text fields over a song item's picture are.
const FIELD_ALPHA: u8 = 215;

fn thumb(ui: &mut egui::Ui, app: &mut WebApp, scene: &Scene, w: f32, selected: bool, live: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, w * CANVAS_H / CANVAS_W), Sense::click());
    if ui.is_rect_visible(rect) {
        render::draw_scene(ui.painter(), rect, scene, &mut app.tex);
        let stroke = if live {
            egui::Stroke::new(3.0, LIVE)
        } else if selected {
            egui::Stroke::new(3.0, ui.visuals().selection.bg_fill)
        } else {
            egui::Stroke::new(1.0, Color32::from_gray(90))
        };
        ui.painter().rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Outside);
    }
    r
}

/// The widget the focus moved to, noticed at the end of the last frame ([`note_focus_move`]).
fn focus_moved_id() -> egui::Id {
    egui::Id::unique("web_focus_moved")
}

/// The focused widget at the end of the last frame.
fn last_focus_id() -> egui::Id {
    egui::Id::unique("web_last_focus")
}

/// An entry of a list, menu or drop-down list that got the keyboard focus (Tab, arrows)
/// scrolls into view (egui leaves it where it is). egui moves the focus with the arrow keys
/// only at the end of a frame, so such an entry never sees `gained_focus`: it is told by
/// [`note_focus_move`] on the next frame.
pub fn follow_focus(resp: &egui::Response) {
    let moved_here = resp.ctx.data(|d| d.get_temp::<egui::Id>(focus_moved_id())) == Some(resp.id);
    if resp.gained_focus() || (moved_here && resp.has_focus()) {
        resp.scroll_to_me(None);
    }
}

/// At the end of a frame: when the focus moved, the next frame's lists scroll to it.
fn note_focus_move(ctx: &egui::Context) {
    let focused = ctx.memory(|m| m.focused());
    let last = ctx.data(|d| d.get_temp::<egui::Id>(last_focus_id()));
    ctx.data_mut(|d| match focused {
        Some(id) => {
            d.insert_temp(last_focus_id(), id);
        }
        None => {
            d.remove::<egui::Id>(last_focus_id());
        }
    });
    match focused.filter(|f| Some(*f) != last) {
        Some(id) => {
            ctx.data_mut(|d| d.insert_temp(focus_moved_id(), id));
            ctx.request_repaint();
        }
        None => ctx.data_mut(|d| d.remove::<egui::Id>(focus_moved_id())),
    }
}

pub fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Rgba) {
    ui.label(label);
    let mut c32 = c.to_color32();
    if ui.color_edit_button_srgba(&mut c32).changed() {
        *c = Rgba::from_color32(c32);
    }
    ui.end_row();
}

impl WebApp {
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.take_loaded();
        self.run_tools(&ctx);
        self.handle_keys(&ctx);
        egui::Panel::top("bar").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| match self.tab {
            Tab::Service => self.service_tab(ui),
            Tab::Songs => self.songs_tab(ui),
            Tab::Bible => self.bible_tab(ui),
            Tab::Settings => self.settings_tab(ui),
        });
        self.dialogs(&ctx);
        self.goto_item_hint(&ctx);
        note_focus_move(&ctx);
        if let Some(text) = self.copy_out.take() {
            ctx.copy_text(text);
        }
        self.sync_output();
        self.save_changes();
        // tool calls and the output window's messages arrive between frames
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }

    /// While an item number is typed after the GoToItem key: the number and its item.
    fn goto_item_hint(&self, ctx: &egui::Context) {
        let Some((typed, _)) = &self.goto_item else { return };
        let n: usize = typed.parse().unwrap_or(0);
        let title = n.checked_sub(1).and_then(|i| self.service.items.get(i)).map(|it| it.title()).unwrap_or_default();
        egui::Area::new(egui::Id::unique("goto_item_hint"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 36.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(tf("service.goto_item", &[("n", &format!("{typed}_"))])).strong());
                    if !title.is_empty() {
                        ui.label(title);
                    }
                    ui.weak(t("service.goto_item_hint"));
                });
            });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.horizontal_wrapped(|ui| {
            ui.strong("oh! Presenter");
            ui.separator();
            for (tab, key, action) in TABS {
                let r = ui.selectable_label(self.tab == tab, t(key)).on_hover_text(sc.describe(action));
                if r.clicked() {
                    self.tab = tab;
                }
            }
            ui.separator();
            let open = crate::js::output_open();
            let label = if open { t("output.close") } else { t("output.open") };
            if ui
                .button(format!("🖵 {label}"))
                .on_hover_text(format!("{}\n{}", t("output.hint_main"), sc.describe(Action::ToggleOutput)))
                .clicked()
            {
                self.toggle_output();
            }
            let blank = RichText::new(t("output.blank"));
            if ui
                .selectable_label(self.blank, if self.blank { blank.color(LIVE) } else { blank })
                .on_hover_text(sc.describe(Action::Blank))
                .clicked()
            {
                self.blank = !self.blank;
            }
            let freeze = RichText::new(t("output.freeze"));
            let frozen = self.frozen.is_some();
            if ui
                .selectable_label(frozen, if frozen { freeze.color(LIVE) } else { freeze })
                .on_hover_text(format!("{}\n{}", t("output.freeze_hint"), sc.describe(Action::Freeze)))
                .clicked()
            {
                self.set_freeze(!frozen);
            }
            if ui.button(t("alert.button")).on_hover_text(sc.describe(Action::Alert)).clicked() {
                self.handle_actions(vec![Action::Alert]);
            }
            ui.checkbox(&mut self.settings.live_follows_selection, t("service.live_mode")).on_hover_text(format!(
                "{}\n{}",
                t("service.live_mode_hint"),
                sc.describe(Action::ToggleLive)
            ));
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(if self.settings.live_follows_selection { t("status.live_on") } else { t("status.live_off") });
            // a chosen file is opened in the next frame: this frame says what happens
            if let Some(status) = self.file_status() {
                ui.separator();
                ui.spinner();
                ui.strong(status);
                // only a pass that is painted counts (egui may discard one and run another)
                let painted = !ui.ctx().will_discard();
                if let Some(job) = &mut self.file_job {
                    job.3 |= painted;
                }
                if let Some(job) = &mut self.save_job {
                    job.1 |= painted;
                }
                ui.ctx().request_repaint();
            }
            if self.blank {
                ui.separator();
                ui.colored_label(LIVE, t("status.blank"));
            }
            if self.frozen.is_some() {
                ui.separator();
                ui.colored_label(LIVE, t("status.frozen"));
            }
            if let Some((a, _)) = &self.alert {
                ui.separator();
                ui.colored_label(LIVE, tf("status.alert", &[("text", &a.text)]));
            }
            ui.separator();
            ui.label(if self.tools > 0 { tf("status.webmcp", &[("n", &self.tools.to_string())]) } else { t("status.no_webmcp") })
                .on_hover_text(t("status.webmcp_hint"));
            if let Some((text, since)) = &self.notice {
                if crate::js::now_ms() - since < 6000.0 {
                    ui.separator();
                    ui.label(text);
                } else {
                    self.notice = None;
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Service

    fn service_tab(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("items").resizable(true).default_size(260.0).show(ui, |ui| self.item_list(ui));
        egui::Panel::right("live").resizable(true).default_size(340.0).show(ui, |ui| self.live_panel(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| {
            // a song: its texts in rows and columns instead of the slide pictures
            // a bible passage whose bible is in this browser: its books, chapters and verses
            if let Some(ItemRef::Service(i)) = self.sel_item
                && matches!(self.service.items.get(i).map(|it| &it.kind), Some(ItemKind::Song(_)))
            {
                self.song_cells(ui, i);
            } else if let Some(r) = self.sel_item.filter(|_| self.bible_item_browsable())
                && self.bible_item_panel(ui, r)
            {
            } else {
                self.slides_grid(ui);
            }
        });
    }

    /// A song item: its parts as rows, a cell per column side by side (as high as the longest
    /// text of the row). Cells are read-only; a click selects one, the edit key lets you type
    /// into it (a song saved in the library, not changed in the Songs tab), the copy key copies
    /// it. A row's code selects the part's first slide (double click: live).
    fn song_cells(&mut self, ui: &mut egui::Ui, i: usize) {
        let item = self.service.items[i].clone();
        let ItemKind::Song(mut song) = item.kind.clone() else { return };
        let r = ItemRef::Service(i);
        ui.heading(item.title());
        let lock = self.song_lock(&song);
        let editable = lock.is_none();
        if self.service_cell_item.as_deref() != Some(item.id.as_str())
            || self.service_cell.is_some_and(|(row, c)| row >= song.parts.len() || c >= song.column_count())
        {
            self.service_cell = None;
            self.service_cell_item = Some(item.id.clone());
        }
        if self.service_cell.is_none() || !editable {
            self.service_cell_editing = false;
        }
        if let Some(key) = lock {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().warn_fg_color, t(key));
                if key == "service.song_differs" && ui.button(format!("⟳ {}", t("service.song_update"))).clicked() {
                    self.update_song_from_library(&song.id);
                }
            });
        }
        let sc = self.settings.shortcuts.clone();
        let cell_hint = tf("service.cell_hint", &[("edit", &sc.describe(Action::EditCell)), ("copy", &sc.describe(Action::CopyCell))]);
        ui.horizontal_wrapped(|ui| {
            let any = self.service_cell.is_some();
            let edit = if self.service_cell_editing { t("service.edit_cell_done") } else { t("service.edit_cell") };
            if ui.add_enabled(any, egui::Button::new(format!("✏ {edit}"))).on_hover_text(sc.describe(Action::EditCell)).clicked() {
                self.toggle_cell_edit();
            }
            if ui
                .add_enabled(any, egui::Button::new(format!("📋 {}", t("service.copy_cell"))))
                .on_hover_text(sc.describe(Action::CopyCell))
                .clicked()
            {
                self.copy_cell();
            }
            if !any {
                ui.weak(&cell_hint);
            }
        });
        // the rows of the selected and the live slide (each row its own, also two rows with
        // the same code)
        let slide_rows = song.slide_rows();
        let sel_row = (self.sel_item == Some(r)).then(|| slide_rows.get(self.sel_slide).copied()).flatten();
        let live_row = match self.live_pos {
            Some((lr, s)) if lr == r => slide_rows.get(s).copied(),
            _ => None,
        };
        // the selected slide changed (the slide keys): its row scrolls into view
        let seen_id = egui::Id::unique("song_cells_selected");
        let scroll_to_selected = sel_row.is_some() && ui.ctx().data(|d| d.get_temp::<(usize, usize)>(seen_id)) != Some((i, self.sel_slide));
        ui.ctx().data_mut(|d| d.insert_temp(seen_id, (i, self.sel_slide)));
        let columns = song.column_count();
        let names: Vec<String> = (0..columns).map(|c| song.columns.get(c).map(|c| c.name.clone()).unwrap_or_default()).collect();
        let (sel_cell, editing) = (self.service_cell, self.service_cell_editing && editable);
        let focus_cell = std::mem::take(&mut self.service_cell_focus);
        let selected_stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        let (mut changed, mut clicked, mut double, mut clicked_cell, mut stop_editing) = (false, None, None, None, false);
        let mut new_row = None;
        let mut picture = None;
        // over the item's own picture the fields are almost opaque (the texts stay readable)
        let field_fill = item.background.as_ref().map(|_| {
            let c = ui.visuals().extreme_bg_color;
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), FIELD_ALPHA)
        });
        egui::ScrollArea::vertical().id_salt("song_cells").auto_shrink([false, false]).show(ui, |ui| {
            // the item's picture goes under the rows and columns (painted once their size is known)
            let picture_at = ui.painter().add(egui::Shape::Noop);
            let rows_top = ui.cursor().top();
            if columns > 1 {
                ui.columns(columns, |cols| {
                    for (c, ui) in cols.iter_mut().enumerate() {
                        ui.strong(&names[c]);
                    }
                });
            }
            for (row, part) in song.parts.iter_mut().enumerate() {
                ui.push_id(("song_row", row), |ui| {
                    let code = part.code();
                    let first = slide_rows.iter().position(|x| *x == row);
                    let mut label = RichText::new(&code).strong();
                    if live_row == Some(row) {
                        label = label.color(LIVE);
                    }
                    let header = ui.add_enabled(first.is_some(), egui::Button::selectable(sel_row == Some(row), label));
                    let header = header.on_hover_text(t("service.song_row_hint"));
                    if header.clicked() {
                        clicked = first;
                    }
                    if header.double_clicked() {
                        double = first;
                    }
                    // a row's cells are as high as its longest text (measured last frame)
                    let height_id = ui.scope_id().with("height");
                    let want = ui.ctx().data(|d| d.get_temp::<f32>(height_id)).unwrap_or(0.0);
                    let mut tallest = 0.0f32;
                    let mut cell = |ui: &mut egui::Ui, c: usize, text: &mut String, hint: &str| {
                        let selected = sel_cell == Some((row, c));
                        let typing = selected && editing;
                        let mut edit = egui::TextEdit::multiline(text);
                        if let Some(fill) = field_fill {
                            edit = edit.background_color(fill);
                        }
                        let out = edit
                            .id_salt(("song_cell", c))
                            .hint_text(hint)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(4, 2))
                            .min_size(Vec2::new(0.0, want))
                            .interactive(typing)
                            .cursor_at_end(true)
                            .show(ui);
                        tallest = tallest.max(out.galley.size().y + 4.0);
                        let rect = out.response.rect;
                        if typing {
                            if focus_cell {
                                out.response.request_focus();
                            } else if out.response.lost_focus() || !out.response.has_focus() {
                                stop_editing = true;
                            }
                        } else if ui.interact(rect, ui.scope_id().with(("cell", c)), Sense::click()).on_hover_text(&cell_hint).clicked() {
                            clicked_cell = Some((row, c));
                        }
                        if selected {
                            ui.painter().rect_stroke(rect, 2.0, selected_stroke, egui::StrokeKind::Outside);
                        }
                        out.response.changed()
                    };
                    if columns == 1 {
                        changed |= cell(ui, 0, &mut part.text, "");
                    } else {
                        ui.columns(columns, |cols| {
                            for (c, ui) in cols.iter_mut().enumerate() {
                                changed |= cell(ui, c, part.column_text_mut(c), &names[c]);
                            }
                        });
                    }
                    if (tallest - want).abs() > 0.5 {
                        ui.ctx().data_mut(|d| d.insert_temp(height_id, tallest));
                        ui.ctx().request_repaint();
                    }
                    if scroll_to_selected && sel_row == Some(row) {
                        ui.scroll_to_rect(ui.min_rect(), None);
                    }
                    ui.add_space(6.0);
                });
            }
            let rows =
                egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), rows_top), egui::pos2(ui.max_rect().right(), ui.cursor().top()));
            picture = Some((rows, picture_at, ui.painter().clone()));
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("songs.add_part"));
                    for (code, _) in crate::app::MARKS {
                        let plus = RichText::new("➕").color(ADD);
                        if ui.button((plus, t(&format!("mark.{code}")))).on_hover_text(t("songs.add_row")).clicked() {
                            song.add_row(code);
                            changed = true;
                            new_row = Some(song.parts.len() - 1);
                        }
                    }
                });
            });
        });
        if let Some((rows, at, painter)) = picture {
            self.item_picture(&painter, &item, rows, at);
        }
        if changed && editable {
            self.service_song_changed(song);
            if let Some(row) = new_row {
                self.edit_new_row(i, row);
            }
        }
        if stop_editing {
            self.service_cell_editing = false;
        }
        if let Some(cell) = clicked_cell {
            self.service_cell = Some(cell);
            self.service_cell_editing = false;
            if self.sel_item == Some(r) {
                self.project_cell_row();
            }
        }
        if let Some(s) = clicked {
            self.select(r, s);
        }
        if let Some(s) = double {
            self.sel_slide = s;
            self.go_live();
        }
    }

    /// The item's own background picture, softly blurred, filling `rect` (cropped to keep its
    /// shape) under a veil of the panel's colour, so the texts on it stay readable. Painted into
    /// the place `at` reserved before the texts.
    fn item_picture(&mut self, painter: &egui::Painter, item: &ServiceItem, rect: egui::Rect, at: egui::layers::ShapeIdx) {
        let Some(pic) = &item.background else { return };
        if rect.height() < 1.0 || rect.width() < 1.0 {
            return;
        }
        let Some(tex) = self.tex.get_blurred(painter.ctx(), &pic.media) else { return };
        let ratio = if pic.width > 0 && pic.height > 0 { pic.width as f32 / pic.height as f32 } else { CANVAS_W / CANVAS_H };
        let uv = render::cover_uv(ratio, rect.width() / rect.height());
        let veil = painter.ctx().global_style().visuals.panel_fill;
        let veil = Color32::from_rgba_unmultiplied(veil.r(), veil.g(), veil.b(), VEIL_ALPHA);
        painter.set(
            at,
            egui::Shape::Vec(vec![egui::Shape::image(tex.id(), rect, uv, Color32::WHITE), egui::Shape::rect_filled(rect, 0.0, veil)]),
        );
    }

    fn item_list(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.horizontal_wrapped(|ui| {
            ui.heading(t("service.title"));
            if !self.service_name.is_empty() {
                ui.weak(&self.service_name);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("service.new")).clicked() {
                self.dialog = Some(Dialog::NewService);
            }
            if ui.button(t("service.open")).on_hover_text(t("service.open_hint")).clicked() {
                self.choose_file(Purpose::Service);
            }
            if ui.button(t("service.save")).on_hover_text(t("service.save_hint")).clicked() {
                self.ask_save_service_file();
                // the status bar (drawn before this) says so in this frame already
                ui.ctx().request_discard("saving the service");
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(format!("➕ {}", t("service.add_song")), |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    if self.songs.is_empty() {
                        ui.weak(t("songs.library_empty"));
                    }
                    let mut add = None;
                    for s in &self.songs {
                        let r = ui.button(&s.title);
                        follow_focus(&r);
                        if r.clicked() {
                            add = Some(s.clone());
                        }
                    }
                    if let Some(s) = add {
                        self.add_to_service(ItemKind::Song(s));
                        ui.close();
                    }
                });
            });
            if ui.button(format!("➕ {}", t("service.add_text"))).clicked() {
                self.dialog = Some(Dialog::AddText { title: String::new(), text: String::new() });
            }
            if ui.button(format!("➕ {}", t("service.add_image"))).clicked() {
                self.choose_file(Purpose::Image);
            }
        });
        ui.separator();
        if let Some(q) = self.quick.clone() {
            ui.horizontal(|ui| {
                let sel = self.sel_item == Some(ItemRef::Quick);
                if ui.selectable_label(sel, format!("⚡ {}", q.title())).on_hover_text(t("service.quick_hint")).clicked() {
                    self.select(ItemRef::Quick, 0);
                }
                let hint = format!("{}\n{}", t("service.add_quick"), sc.describe(Action::AddToService));
                if ui.small_button("➕").on_hover_text(hint).clicked() {
                    let _ = self.add_selected_to_service();
                }
            });
            ui.separator();
        }
        let mut clicked = None;
        let mut menu_action: Option<(usize, &str)> = None;
        self.item_row_ids.clear();
        egui::ScrollArea::vertical().id_salt("item_list").auto_shrink([false, false]).max_height(ui.available_height() - 40.0).show(
            ui,
            |ui| {
                if self.service.items.is_empty() {
                    ui.weak(t("service.empty"));
                }
                // full width, text on the left
                ui.set_width(ui.available_width());
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (i, it) in self.service.items.iter().enumerate() {
                        let sel = self.sel_item == Some(ItemRef::Service(i));
                        let live = matches!(self.live_pos, Some((ItemRef::Service(l), _)) if l == i);
                        let mut text = RichText::new(format!("{} {}", it.icon(), it.title()));
                        if live {
                            text = text.color(LIVE);
                        }
                        let r = ui.selectable_label(sel, text);
                        self.item_row_ids.push(r.id);
                        if self.focus_item_row == Some(i) {
                            // J and the number: the item is shown
                            r.scroll_to_me(None);
                        }
                        if r.clicked() {
                            clicked = Some(i);
                        }
                        // a right click, or the ItemMenu key (Shift+F10, Menu) on this row
                        let by_key = self.item_menu == Some(i);
                        let popup_id = egui::Popup::default_response_id(&r);
                        let mut menu = egui::Popup::context_menu(&r);
                        if by_key {
                            self.item_menu = None;
                            self.item_menu_focus = true;
                            menu = menu.open_memory(egui::SetOpenCommand::Bool(true));
                        }
                        // opened with the keyboard there is no pointer position: under the row
                        if by_key
                            || (egui::Popup::is_id_open(ui.ctx(), popup_id) && egui::Popup::position_of_id(ui.ctx(), popup_id).is_none())
                        {
                            menu = menu.at_position(r.rect.left_bottom() + Vec2::new(16.0, 0.0));
                        }
                        let focus_first = &mut self.item_menu_focus;
                        menu.show(|ui| {
                            for (n, (key, act)) in [
                                ("service.move_up", "up"),
                                ("service.move_down", "down"),
                                ("service.rename", "rename"),
                                ("service.remove", "remove"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let b = ui.button(t(key));
                                if n == 0 && *focus_first && !ui.is_sizing_pass() {
                                    // opened with the keyboard: ↑ ↓ Enter go on from here
                                    b.request_focus();
                                    *focus_first = false;
                                }
                                if b.clicked() {
                                    menu_action = Some((i, act));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            },
        );
        self.focus_item_row = None;
        // a menu opened with the keyboard that closed before its first entry took the focus
        if !egui::Popup::is_any_open(ui.ctx()) {
            self.item_menu_focus = false;
        }
        if let Some(i) = clicked {
            self.select(ItemRef::Service(i), 0);
        }
        if let Some((i, act)) = menu_action {
            // the entries act on the item of the menu, as the buttons below on the selected one
            if self.sel_item != Some(ItemRef::Service(i)) {
                self.select(ItemRef::Service(i), 0);
            }
            match act {
                "up" => self.move_item(true),
                "down" => self.move_item(false),
                "rename" => self.handle_actions(vec![Action::RenameItem]),
                _ => self.remove_item(),
            }
        }
        ui.horizontal_wrapped(|ui| {
            let any = matches!(self.sel_item, Some(ItemRef::Service(_)));
            ui.add_enabled_ui(any, |ui| {
                if ui.small_button("⬆").on_hover_text(t("service.move_up")).clicked() {
                    self.move_item(true);
                }
                if ui.small_button("⬇").on_hover_text(t("service.move_down")).clicked() {
                    self.move_item(false);
                }
                if ui.small_button(t("service.rename")).on_hover_text(sc.describe(Action::RenameItem)).clicked() {
                    self.handle_actions(vec![Action::RenameItem]);
                }
                if ui.small_button(format!("✖ {}", t("service.remove"))).on_hover_text(sc.describe(Action::RemoveItem)).clicked() {
                    self.remove_item();
                }
            });
        });
    }

    fn slides_grid(&mut self, ui: &mut egui::Ui) {
        let Some(r) = self.sel_item else {
            ui.weak(t("service.select_item"));
            return;
        };
        let slides = self.slides_of(r);
        if let Some(item) = self.item(r) {
            ui.heading(item.title());
        }
        let mut select = None;
        let mut live = None;
        egui::ScrollArea::vertical().id_salt("slides").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, s) in slides.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(THUMB_W);
                        let is_live = self.live_pos == Some((r, i));
                        let resp = thumb(ui, self, &s.scene, THUMB_W, i == self.sel_slide, is_live);
                        if resp.clicked() {
                            select = Some(i);
                        }
                        if resp.double_clicked() {
                            live = Some(i);
                        }
                        let label = if s.label == (i + 1).to_string() { s.label.clone() } else { format!("{}  {}", i + 1, s.label) };
                        ui.label(RichText::new(label).small());
                    });
                }
            });
        });
        if let Some(i) = select {
            self.select(r, i);
        }
        if let Some(i) = live {
            self.sel_slide = i;
            self.go_live();
        }
    }

    fn live_panel(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.heading(t("service.live"));
        let w = ui.available_width().min(420.0);
        let shown = self.shown();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * CANVAS_H / CANVAS_W), Sense::hover());
        render::draw_scene(ui.painter(), rect, &shown, &mut self.tex);
        if let Some((alert, since)) = self.alert.clone() {
            let elapsed = ((crate::js::now_ms() - since) / 1000.0) as f32;
            if render::draw_alert(ui.painter(), rect, &alert, elapsed) {
                ui.ctx().request_repaint();
            } else {
                self.alert = None;
            }
        }
        ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(2.0, LIVE), egui::StrokeKind::Outside);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("▶ {}", t("service.go_live"))).on_hover_text(sc.describe(Action::GoLive)).clicked() {
                self.go_live();
            }
            if ui.button("⏮").on_hover_text(sc.describe(Action::PrevSlide)).clicked() {
                self.step_slide(false);
            }
            if ui.button("⏭").on_hover_text(sc.describe(Action::NextSlide)).clicked() {
                self.step_slide(true);
            }
        });
        ui.separator();
        ui.weak(t("service.keys_hint"));
    }

    // -----------------------------------------------------------------------
    // Songs

    fn songs_tab(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("library").resizable(true).default_size(260.0).show(ui, |ui| self.song_library(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| self.song_editor(ui));
    }

    fn song_library(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("songs.library"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("➕ {}", t("songs.new"))).clicked() {
                self.song = Song::new();
            }
            if ui.button(t("songs.import")).on_hover_text(t("songs.import_hint")).clicked() {
                self.choose_file(Purpose::Song);
            }
        });
        let r = ui.add(egui::TextEdit::singleline(&mut self.song_search).hint_text(t("songs.search")).desired_width(f32::INFINITY));
        if self.focus_song_search {
            r.request_focus();
            self.focus_song_search = false;
        }
        let q = crate::storage::fold(&self.song_search);
        let mut open = None;
        let mut add = None;
        egui::ScrollArea::vertical().id_salt("songs").auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                let mut shown = 0;
                for s in &self.songs {
                    if !q.is_empty() && !crate::storage::fold(&s.title).contains(&q) && !s.text_matches(&q) {
                        continue;
                    }
                    shown += 1;
                    let r = ui.selectable_label(s.id == self.song.id, &s.title);
                    follow_focus(&r);
                    if r.clicked() {
                        open = Some(s.clone());
                    }
                    if r.double_clicked() {
                        add = Some(s.clone());
                    }
                    r.on_hover_text(t("songs.double_click_adds"));
                }
                if shown == 0 {
                    ui.weak(if self.songs.is_empty() { t("songs.library_empty") } else { t("songs.nothing_found") });
                }
            });
        });
        if let Some(s) = open {
            self.song = s;
        }
        if let Some(s) = add {
            self.add_to_service(ItemKind::Song(s));
        }
    }

    fn song_editor(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.horizontal_wrapped(|ui| {
            let save = if self.song_changed() { format!("💾 {} *", t("songs.save")) } else { format!("💾 {}", t("songs.save")) };
            if ui.button(save).clicked() {
                self.save_song();
            }
            if ui.button(format!("➕ {}", t("songs.add_to_service"))).on_hover_text(sc.describe(Action::AddToService)).clicked() {
                let r = self.add_selected_to_service();
                if let Err(e) = r {
                    self.notify(e);
                }
            }
            if ui.button(t("songs.export")).on_hover_text(t("songs.export_hint")).clicked() {
                let xml = crate::song_formats::song_to_openlyrics(&self.song);
                let name = format!("{}.xml", if self.song.title.is_empty() { "song" } else { &self.song.title });
                crate::js::save_file(&name, xml.as_bytes(), "application/xml");
            }
            if self.song_in_library() && ui.button(format!("✖ {}", t("songs.delete"))).clicked() {
                self.dialog = Some(Dialog::DeleteSong(self.song.id.clone()));
            }
        });
        ui.weak(if self.song_in_library() { t("songs.in_library") } else { t("songs.not_in_library") });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("song_editor").auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("song_fields").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(t("songs.title"));
                ui.add(egui::TextEdit::singleline(&mut self.song.title).desired_width(400.0));
                ui.end_row();
                ui.label(t("songs.author"));
                ui.add(egui::TextEdit::singleline(&mut self.song.author).desired_width(400.0));
                ui.end_row();
                ui.label(t("songs.copyright"));
                ui.add(egui::TextEdit::singleline(&mut self.song.copyright).desired_width(400.0));
                ui.end_row();
                ui.label(t("songs.order"));
                ui.add(egui::TextEdit::singleline(&mut self.song.order).hint_text("V1 C V2 C B C").desired_width(400.0))
                    .on_hover_text(t("songs.order_hint"));
                ui.end_row();
            });
            ui.separator();
            let mut remove = None;
            let mut swap = None;
            let n = self.song.parts.len();
            let focus_part = self.focus_part.take();
            for (i, part) in self.song.parts.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("tag").selected_text(t(&format!("mark.{}", part.tag))).width(130.0).show_ui(
                            ui,
                            |ui| {
                                for (code, _) in crate::app::MARKS {
                                    let r = ui.selectable_value(&mut part.tag, code.to_string(), t(&format!("mark.{code}")));
                                    follow_focus(&r);
                                }
                            },
                        );
                        ui.add(egui::DragValue::new(&mut part.number).range(0..=99)).on_hover_text(t("songs.part_number"));
                        ui.weak(part.code());
                        if ui.add_enabled(i > 0, egui::Button::new("⬆").small()).clicked() {
                            swap = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < n, egui::Button::new("⬇").small()).clicked() {
                            swap = Some((i, i + 1));
                        }
                        if ui.small_button("✖").on_hover_text(t("songs.remove_part")).clicked() {
                            remove = Some(i);
                        }
                    });
                    let r = ui
                        .add(egui::TextEdit::multiline(&mut part.text).desired_rows(4).desired_width(f32::INFINITY))
                        .on_hover_text(t("songs.part_hint"));
                    if focus_part == Some(i) {
                        // a part just added takes the typing
                        r.request_focus();
                        r.scroll_to_me(None);
                    }
                    ui.add_space(6.0);
                });
            }
            if let Some(i) = remove {
                self.song.parts.remove(i);
            }
            if let Some((a, b)) = swap {
                self.song.parts.swap(a, b);
            }
            ui.horizontal_wrapped(|ui| {
                for (code, _) in crate::app::MARKS {
                    if ui.button(format!("➕ {}", t(&format!("mark.{code}")))).clicked() {
                        self.song.add_row(code);
                        self.focus_part = Some(self.song.parts.len() - 1);
                    }
                }
            });
            ui.separator();
            ui.collapsing(t("songs.paste"), |ui| {
                ui.weak(t("songs.paste_hint"));
                let id = egui::Id::unique("paste_lyrics");
                let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
                ui.add(egui::TextEdit::multiline(&mut text).desired_rows(8).desired_width(f32::INFINITY));
                if ui.button(t("songs.paste_apply")).clicked() && !text.trim().is_empty() {
                    let parsed = crate::song_formats::song_from_text(&text, &self.song.title);
                    self.song.parts = parsed.parts;
                    text.clear();
                }
                ui.data_mut(|d| d.insert_temp(id, text));
            });
        });
    }

    // -----------------------------------------------------------------------
    // Bible

    fn bible_tab(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.horizontal_wrapped(|ui| {
            ui.heading(t("bible.title"));
            let current = self
                .bible
                .current
                .as_ref()
                .map(|b| format!("{} ({})", b.meta.name, b.meta.abbrev))
                .unwrap_or_else(|| if self.bible.loading.is_some() { t("bible.loading") } else { t("bible.none") });
            let mut choose = None;
            egui::ComboBox::from_id_salt("bible_select").selected_text(current).width(260.0).show_ui(ui, |ui| {
                for m in &self.bibles {
                    let r =
                        ui.selectable_label(self.settings.bible.as_deref() == Some(m.id.as_str()), format!("{} ({})", m.name, m.abbrev));
                    follow_focus(&r);
                    if r.clicked() {
                        choose = Some(m.id.clone());
                    }
                }
            });
            if let Some(id) = choose {
                self.load_bible(&id);
            }
            if ui.button(t("bible.import")).on_hover_text(t("bible.import_hint")).clicked() {
                self.choose_file(Purpose::Bible);
            }
            if let Some(id) = self.settings.bible.clone()
                && self.bibles.iter().any(|m| m.id == id)
                && ui.button(format!("✖ {}", t("bible.delete"))).clicked()
            {
                self.dialog = Some(Dialog::DeleteBible(id));
            }
        });
        if self.bibles.is_empty() {
            ui.weak(t("bible.no_bibles"));
        }
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.bible.query).hint_text(t("bible.search_hint")).desired_width(420.0));
            if self.bible.focus_search {
                r.request_focus();
                self.bible.focus_search = false;
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(format!("🔍 {}", t("bible.search"))).clicked() || enter {
                self.run_bible_search();
            }
        });
        self.bible_filters(ui);
        ui.weak(&self.bible.info);
        ui.horizontal_wrapped(|ui| {
            let any = !self.bible.results.is_empty();
            ui.add_enabled_ui(any, |ui| {
                if ui.button(format!("▶ {}", t("bible.show_live"))).on_hover_text(sc.describe(Action::GoLive)).clicked() {
                    self.bible_show_live();
                }
                if ui.button(format!("➕ {}", t("bible.add_to_service"))).on_hover_text(sc.describe(Action::AddToService)).clicked()
                    && let Err(e) = self.add_selected_to_service()
                {
                    self.notify(e);
                }
                if ui.button(t("bible.select_all")).clicked() {
                    self.bible.selected.iter_mut().for_each(|s| *s = true);
                }
                if ui.button(t("bible.select_none")).clicked() {
                    self.bible.selected.iter_mut().for_each(|s| *s = false);
                }
            });
            ui.add_enabled_ui(self.bible.current.is_some(), |ui| {
                let hint = format!("{} ({})", t("bible.add_whole_hint"), sc.describe(Action::AddWholeBible));
                if ui.button((RichText::new("➕").color(ADD), t("bible.add_whole"))).on_hover_text(hint).clicked()
                    && let Err(e) = self.add_whole_bible()
                {
                    self.notify(e);
                }
            });
        });
        ui.separator();
        let lang = crate::i18n::current_language();
        let sep = if lang == "cs" { "," } else { ":" };
        egui::Panel::right("bible_preview").resizable(true).default_size(340.0).show(ui, |ui| {
            ui.heading(t("service.live"));
            let w = ui.available_width().min(420.0);
            let shown = self.shown();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * CANVAS_H / CANVAS_W), Sense::hover());
            render::draw_scene(ui.painter(), rect, &shown, &mut self.tex);
            ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(2.0, LIVE), egui::StrokeKind::Outside);
        });
        egui::ScrollArea::vertical().id_salt("bible_results").auto_shrink([false, false]).show(ui, |ui| {
            let Some(bible) = self.bible.current.as_ref() else { return };
            for (i, h) in self.bible.results.iter().enumerate() {
                let Some((_, c, v)) = bible.verse(h) else { continue };
                ui.horizontal_wrapped(|ui| {
                    if let Some(sel) = self.bible.selected.get_mut(i) {
                        follow_focus(&ui.checkbox(sel, ""));
                    }
                    ui.strong(format!("{} {}{sep}{}", bible.book_name(h.book, &lang), c.number, v.number));
                    ui.label(&v.text);
                });
            }
        });
    }

    /// The Bible tab's word-search filters ("Search in:") and its chapter browsing ("Browse:"),
    /// each in its own frame (the filters tinted like the search), as in the program.
    fn bible_filters(&mut self, ui: &mut egui::Ui) {
        use crate::bible::Testament;
        let Some(bible) = self.bible.current.as_ref() else { return };
        let lang = crate::i18n::current_language();
        let mut refilter = false;
        let f = &mut self.bible.filter;
        let tint = ui.visuals().selection.bg_fill.gamma_multiply(0.25);
        filter_frame(ui, tint).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("🔍 {}", t("bible.filter"))).strong()).on_hover_text(t("bible.filter_hint"));
                for tm in [Testament::All, Testament::Old, Testament::New] {
                    if ui.selectable_label(f.testament == tm, t(tm.label_key())).clicked() && f.testament != tm {
                        f.testament = tm;
                        // a book of the other testament is no longer offered
                        if f.book.is_some_and(|b| !tm.contains(b)) {
                            f.book = None;
                        }
                        refilter = true;
                    }
                }
                let name = |n: u32| {
                    bible.books.iter().position(|b| b.number == n).map(|i| bible.book_name(i, &lang)).unwrap_or_else(|| n.to_string())
                };
                let shown = f.book.map(name).unwrap_or_else(|| t("bible.all_books"));
                egui::ComboBox::from_id_salt("filter_book").selected_text(shown).height(400.0).show_ui(ui, |ui| {
                    let r = ui.selectable_label(f.book.is_none(), t("bible.all_books"));
                    follow_focus(&r);
                    if r.clicked() && f.book.is_some() {
                        f.book = None;
                        refilter = true;
                    }
                    for (i, b) in bible.books.iter().enumerate().filter(|(_, b)| f.testament.contains(b.number)) {
                        let r = ui.selectable_label(f.book == Some(b.number), bible.book_name(i, &lang));
                        follow_focus(&r);
                        if r.clicked() && f.book != Some(b.number) {
                            f.book = Some(b.number);
                            refilter = true;
                        }
                    }
                });
            });
        });
        // browse by book / chapter
        let mut browse = None;
        ui.add_space(2.0);
        filter_frame(ui, Color32::TRANSPARENT).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("📖 {}", t("bible.browse"))).strong()).on_hover_text(t("bible.browse_hint"));
                let book = self.bible.book.min(bible.books.len().saturating_sub(1));
                egui::ComboBox::from_id_salt("browse_book").selected_text(bible.book_name(book, &lang)).height(400.0).show_ui(ui, |ui| {
                    for i in 0..bible.books.len() {
                        let r = ui.selectable_label(i == book, bible.book_name(i, &lang));
                        follow_focus(&r);
                        if r.clicked() {
                            browse = Some((i, 0));
                        }
                    }
                });
                if let Some(b) = bible.books.get(book) {
                    let chapter = self.bible.chapter.min(b.chapters.len().saturating_sub(1));
                    egui::ComboBox::from_id_salt("browse_chapter")
                        .selected_text(b.chapters.get(chapter).map(|c| c.number.to_string()).unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for (i, c) in b.chapters.iter().enumerate() {
                                let r = ui.selectable_label(i == chapter, c.number.to_string());
                                follow_focus(&r);
                                if r.clicked() {
                                    browse = Some((book, i));
                                }
                            }
                        });
                    if ui.small_button("◀").clicked() && chapter > 0 {
                        browse = Some((book, chapter - 1));
                    }
                    if ui.small_button("▶").clicked() && chapter + 1 < b.chapters.len() {
                        browse = Some((book, chapter + 1));
                    }
                }
            });
        });
        if refilter && self.bible.word_search && !self.bible.query.trim().is_empty() {
            self.run_bible_search();
        }
        if let Some((book, chapter)) = browse {
            self.bible_browse(book, chapter);
        }
    }

    // -----------------------------------------------------------------------
    // Dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut close = false;
        egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            match &mut dialog {
                Dialog::Message(text) => {
                    ui.label(text.as_str());
                    if ui.button(t("dialog.ok")).clicked() || enter || escape {
                        close = true;
                    }
                }
                Dialog::Rename(name) => {
                    ui.heading(t("service.rename"));
                    let r = ui.text_edit_singleline(name);
                    r.request_focus();
                    ui.horizontal(|ui| {
                        if ui.button(t("dialog.ok")).clicked() || enter {
                            let n = name.clone();
                            self.rename_item(&n);
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
                Dialog::Alert(text) => {
                    ui.heading(t("alert.title"));
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(460.0).hint_text(t("alert.hint")));
                    r.request_focus();
                    ui.horizontal(|ui| {
                        if ui.button(t("alert.start")).clicked() || (enter && !text.trim().is_empty()) {
                            let txt = text.clone();
                            self.start_alert(&txt);
                            close = true;
                        }
                        if self.alert.is_some() && ui.button(t("alert.stop")).clicked() {
                            self.alert = None;
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
                Dialog::AddText { title, text } => {
                    ui.heading(t("service.add_text"));
                    ui.add(egui::TextEdit::singleline(title).hint_text(t("service.text_title")).desired_width(460.0));
                    ui.add(egui::TextEdit::multiline(text).hint_text(t("service.text_hint")).desired_rows(8).desired_width(460.0));
                    ui.horizontal(|ui| {
                        if ui.button(t("dialog.ok")).clicked() {
                            let title = if title.trim().is_empty() { t("service.new_text_title") } else { title.clone() };
                            self.add_to_service(ItemKind::Text { title, text: text.clone() });
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
                Dialog::NewService => {
                    ui.label(t("service.new_confirm"));
                    ui.horizontal(|ui| {
                        if ui.button(t("service.new")).clicked() || enter {
                            self.new_service();
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
                Dialog::DeleteSong(id) => {
                    ui.label(t("songs.delete_confirm"));
                    ui.horizontal(|ui| {
                        if ui.button(t("songs.delete")).clicked() {
                            let id = id.clone();
                            self.songs.retain(|s| s.id != id);
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
                Dialog::DeleteBible(id) => {
                    ui.label(t("bible.delete_confirm"));
                    ui.horizontal(|ui| {
                        if ui.button(t("bible.delete")).clicked() {
                            let id = id.clone();
                            self.delete_bible(&id);
                            close = true;
                        }
                        if ui.button(t("dialog.cancel")).clicked() || escape {
                            close = true;
                        }
                    });
                }
            }
        });
        if !close && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
}

/// The frame around the Bible tab's "Search in" filters and its "Browse" row.
fn filter_frame(ui: &egui::Ui, fill: Color32) -> egui::Frame {
    egui::Frame::group(ui.style()).fill(fill).inner_margin(egui::Margin::symmetric(8, 4))
}
