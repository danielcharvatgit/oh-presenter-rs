use super::{App, FollowFocus, ItemRef, LIVE_COLOR, Tab, Then};
use crate::i18n::{t, tf};
use crate::model::*;
use crate::render;
use crate::shortcuts::Action;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};

/// Height of a row in the service item list (room for a small slide preview).
const ITEM_ROW_H: f32 = 44.0;

/// Default widths of the items (left) and live (right) column.
const DEFAULT_WIDTHS: [f32; 2] = [270.0, 380.0];
/// The narrowest a side column gets (egui's smallest panel).
const SIDE_MIN: f32 = 96.0;
/// The slides (middle) column always keeps at least this much.
const MIDDLE_MIN: f32 = 200.0;

/// The three columns of the Service tab (items, slides, live) as last drawn, for moving
/// between them and resizing them with the keyboard ([`App::service_column_keys`]).
pub struct Columns {
    /// Panel ids of the left (items) and right (live) column (their saved sizes).
    panels: Option<(egui::Id, egui::Id)>,
    rects: [egui::Rect; 3],
    /// The first control of each column (gets the focus when moving to the column).
    first: [Option<egui::Id>; 3],
    /// Widths of the left and right column as the operator chose them (border drag or arrow
    /// keys); `None` = the default. Only the operator changes them: neither a long text in a
    /// column nor a small (minimized) window does.
    chosen: [Option<f32>; 2],
    /// The widths the columns got in the last frame (the chosen ones fitted into the window).
    shown: [f32; 2],
    /// Width of the whole Service tab in the last frame.
    total: f32,
}

impl Columns {
    #[cfg(test)]
    pub fn panels(&self) -> Option<(egui::Id, egui::Id)> {
        self.panels
    }
}

impl Default for Columns {
    fn default() -> Self {
        Self { panels: None, rects: [egui::Rect::NOTHING; 3], first: [None; 3], chosen: [None; 2], shown: DEFAULT_WIDTHS, total: 0.0 }
    }
}

/// Id of a panel's resize handle (the border), as egui makes it.
fn border_id(panel: egui::Id) -> egui::Id {
    panel.with("__resize")
}

/// The widths the side columns are shown with: the chosen ones, both made narrower (in the same
/// ratio) when the window has no room for them and [`MIDDLE_MIN`] of the slides column.
fn fit_columns(total: f32, chosen: [f32; 2]) -> [f32; 2] {
    let room = (total - MIDDLE_MIN).max(0.0);
    let sum = chosen[0] + chosen[1];
    if sum > room && sum > 0.0 { chosen.map(|w| w * room / sum) } else { chosen }
}

/// The width egui gives a panel of size `want`, limited to `max_size`, with `available` room.
fn panel_width(want: f32, max_size: f32, available: f32) -> f32 {
    let max = max_size.min(available).max(0.0);
    want.clamp(SIDE_MIN.min(max), max).min(available)
}

/// Shows a column's contents without letting them change the column's width: egui would make
/// the panel as wide as its widest content (a long live title) and keep that as its new size.
/// The contents are clipped to the column instead.
fn fixed_width<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let rect = ui.max_rect();
    // the column is exactly as wide as given, whatever the contents need
    ui.expand_to_include_rect(rect);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()));
    add(&mut child)
}

/// The part of the Service tab that was clicked last (where the video keys apply).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceArea {
    /// The service items (left).
    List,
    /// The slides of the selected item (middle).
    Slides,
    /// The live picture and its controls (right).
    Live,
}

impl App {
    pub fn slide_label(&self, s: &Slide) -> String {
        match &s.tag {
            Some(tag) => {
                let mut name = self.settings.mark_name(tag);
                if tag == "V" || s.number > 1 {
                    name.push_str(&format!(" {}", s.number.max(1)));
                }
                if let Some(i) = s.label.find(" (") {
                    name.push_str(&s.label[i..]);
                }
                name
            }
            None => s.label.clone(),
        }
    }

    pub fn service_tab(&mut self, ui: &mut egui::Ui) {
        // the ids egui gives these panels (it keeps their sizes under them)
        let left_id = ui.scope_id().with_salt(egui::IdSalt::new("service_items"));
        let right_id = ui.scope_id().with_salt(egui::IdSalt::new("service_live"));
        self.service_cols.first = [None; 3];
        // egui keeps a panel's width in its PanelState and changes it by itself (to the width of
        // the contents, or of a small window); the columns get the widths chosen here instead
        let ctx = ui.ctx().clone();
        let area = ui.available_rect_before_wrap();
        let total = area.width();
        let chosen = [0, 1].map(|i| self.service_cols.chosen[i].unwrap_or(DEFAULT_WIDTHS[i]));
        let shown = fit_columns(total, chosen);
        for (id, w) in [(left_id, shown[0]), (right_id, shown[1])] {
            let outer_rect = egui::Rect::from_min_size(area.min, Vec2::new(w, area.height()));
            ctx.data_mut(|d| d.insert_persisted(id, egui::containers::panel::PanelState { outer_rect }));
        }
        let left_max = (total - shown[1] - MIDDLE_MIN).max(SIDE_MIN);
        let left_expect = panel_width(shown[0], left_max, total);
        let l = egui::Panel::left("service_items")
            .resizable(true)
            .default_size(DEFAULT_WIDTHS[0])
            .max_size(left_max)
            .show(ui, |ui| fixed_width(ui, |ui| self.service_list(ui)));
        let rest = (total - l.response.rect.width()).max(0.0);
        let right_max = (rest - MIDDLE_MIN).max(SIDE_MIN);
        let right_expect = panel_width(shown[1], right_max, rest);
        let r = egui::Panel::right("service_live")
            .resizable(true)
            .default_size(DEFAULT_WIDTHS[1])
            .max_size(right_max)
            .show(ui, |ui| fixed_width(ui, |ui| self.live_panel(ui)));
        let c = egui::CentralPanel::default_margins().show(ui, |ui| self.slides_panel(ui));
        // a stored width other than the one given = the operator moved the border (a mouse drag
        // or an accessibility tool): that becomes the chosen width
        for (i, id, expect) in [(0, left_id, left_expect), (1, right_id, right_expect)] {
            if let Some(state) = egui::containers::panel::PanelState::load(&ctx, id) {
                let w = state.outer_rect.width();
                if (w - expect).abs() > 0.5 {
                    self.service_cols.chosen[i] = Some(w.max(SIDE_MIN));
                }
            }
        }
        self.service_cols.shown = [l.response.rect.width(), r.response.rect.width()];
        self.service_cols.total = total;
        self.service_cols.panels = Some((left_id, right_id));
        self.service_cols.rects = [l.response.rect, c.response.rect, r.response.rect];
        // a focused border keeps ← → (egui would move the focus with them)
        for id in [border_id(left_id), border_id(right_id)] {
            if ui.memory(|m| m.has_focus(id)) {
                ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            }
        }
        // where a mouse button went down this frame (also when it went up again in the same frame)
        let press = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PointerButton { pos, pressed: true, .. } => Some(*pos),
                _ => None,
            })
        });
        if let Some(p) = press {
            let area = [(l.response.rect, ServiceArea::List), (r.response.rect, ServiceArea::Live), (c.response.rect, ServiceArea::Slides)]
                .into_iter()
                .find(|(r, _)| r.contains(p))
                .map(|(_, a)| a);
            if area.is_some() {
                self.service_area = area;
            }
        }
    }

    /// Service tab keys (before the shortcuts, which step slides with ← →):
    /// * with the keyboard focus on a border between columns (reached with Tab):
    ///   ← → move it (Shift+← → in bigger steps);
    /// * Ctrl+Shift+← → go to the previous / next column.
    pub fn service_column_keys(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Service || self.dialog.is_some() || self.file_busy() || self.capture.is_some() {
            return;
        }
        let Some((left_id, right_id)) = self.service_cols.panels else { return };
        let focused = ctx.memory(|m| m.focused());
        let border = focused.and_then(|f| {
            if f == border_id(left_id) {
                Some(left_id)
            } else if f == border_id(right_id) {
                Some(right_id)
            } else {
                None
            }
        });
        if let Some(panel) = border {
            let moved = ctx.input_mut(|i| {
                let (s, n) = (egui::Modifiers::SHIFT, egui::Modifiers::NONE);
                let (l, r) = (egui::Key::ArrowLeft, egui::Key::ArrowRight);
                [(s, l, -50.0), (s, r, 50.0), (n, l, -10.0), (n, r, 10.0)]
                    .into_iter()
                    .map(|(m, k, d)| if i.consume_key(m, k) { d } else { 0.0 })
                    .sum::<f32>()
            });
            if moved != 0.0 {
                // the border moves: the left column gets wider to the right, the right one narrower
                let cols = &mut self.service_cols;
                let (i, delta) = if panel == left_id { (0, moved) } else { (1, -moved) };
                let max = (cols.total - cols.shown[1 - i] - MIDDLE_MIN).max(SIDE_MIN);
                cols.chosen[i] = Some((cols.shown[i] + delta).clamp(SIDE_MIN, max));
                ctx.request_repaint();
            }
            return;
        }
        if ctx.text_edit_focused() {
            return; // Ctrl+Shift+← → select words in a text field
        }
        let cs = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        let (prev, next) = ctx.input_mut(|i| (i.consume_key(cs, egui::Key::ArrowLeft), i.consume_key(cs, egui::Key::ArrowRight)));
        if !prev && !next {
            return;
        }
        let cols = &self.service_cols;
        let current = focused.and_then(|f| ctx.read_response(f)).and_then(|r| cols.rects.iter().position(|c| c.contains(r.rect.center())));
        let target = match (current, next) {
            (None, true) => 0,
            (None, false) => 2,
            (Some(c), true) => (c + 1).min(2),
            (Some(c), false) => c.saturating_sub(1),
        };
        // the column may have nothing to focus (no item selected): the next one that has
        let order: Vec<usize> = if next { (target..3).collect() } else { (0..=target).rev().collect() };
        if let Some((c, id)) = order.into_iter().find_map(|c| cols.first[c].map(|id| (c, id))) {
            ctx.memory_mut(|m| m.request_focus(id));
            self.alt_nav.keyboard_focus = true;
            // the video keys follow, as after a click in that column
            self.service_area = Some([ServiceArea::List, ServiceArea::Slides, ServiceArea::Live][c]);
        }
    }

    fn service_list(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        ui.heading(t("service.title"));
        ui.horizontal_wrapped(|ui| {
            let r = ui.button(t("service.new")).on_hover_text(sc.describe(Action::NewService));
            self.service_cols.first[0] = Some(r.id);
            if r.clicked() {
                self.request(Then::NewService);
            }
            if ui.button(t("service.open")).on_hover_text(sc.describe(Action::OpenService)).clicked() {
                self.request(Then::OpenService(None));
            }
            let save = if self.service_dirty { format!("💾 {} *", t("service.save")) } else { format!("💾 {}", t("service.save")) };
            if ui.button(save).on_hover_text(format!("{}\n{}", t("service.save_hint"), sc.describe(Action::Save))).clicked() {
                self.save_service();
            }
            if ui.button(t("service.save_as")).on_hover_text(sc.describe(Action::SaveAs)).clicked() {
                self.save_service_as();
            }
        });
        ui.separator();
        self.add_menu(ui);
        self.service_background_options(ui);
        ui.separator();

        if let Some(q) = self.quick.clone() {
            ui.horizontal(|ui| {
                let sel = self.sel_item == Some(ItemRef::Quick);
                if ui.selectable_label(sel, format!("⚡ {}", q.title())).on_hover_text(t("service.quick_hint")).clicked() {
                    self.select(ItemRef::Quick, 0);
                }
                let hint = format!("{}\n{}", t("service.add_quick"), self.settings.shortcuts.describe(Action::AddToService));
                if ui.small_button(super::plus_icon()).on_hover_text(hint.trim_end()).clicked() {
                    self.add_quick_to_service();
                }
            });
            ui.separator();
        }

        let mut action: Option<(usize, &str)> = None;
        // the selected item shows its selected slide, the others their first one
        let thumbs: Vec<Option<Scene>> = (0..self.service.items.len())
            .map(|i| {
                let slide = if self.sel_item == Some(ItemRef::Service(i)) { self.sel_slide } else { 0 };
                self.slides_of(ItemRef::Service(i)).into_iter().nth(slide).map(|s| s.scene)
            })
            .collect();
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.available_height() - 40.0).show_following_focus(ui, |ui| {
            if self.service.items.is_empty() {
                ui.weak(t("service.empty"));
            }
            self.service_row_ids.clear();
            for (i, item) in self.service.items.iter().enumerate() {
                let sel = self.sel_item == Some(ItemRef::Service(i));
                let live = matches!(self.live_pos, Some((ItemRef::Service(l), _)) if l == i);
                let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ITEM_ROW_H), Sense::click());
                self.service_row_ids.push(r.id);
                let visuals = ui.style().interact_selectable(&r, sel);
                let painter = ui.painter_at(rect);
                if sel || r.hovered() {
                    painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
                }
                let thumb_h = ITEM_ROW_H - 6.0;
                let thumb = egui::Rect::from_min_size(rect.min + Vec2::new(3.0, 3.0), Vec2::new(thumb_h * CANVAS_W / CANVAS_H, thumb_h));
                match &thumbs[i] {
                    Some(scene) => render::draw_scene(&painter, thumb, scene, &mut self.textures),
                    None => {
                        painter.rect_filled(thumb, 0.0, Color32::from_gray(30));
                    }
                }
                let border = if live { Stroke::new(2.0, LIVE_COLOR) } else { Stroke::new(1.0, ui.visuals().weak_text_color()) };
                painter.rect_stroke(thumb, 0.0, border, StrokeKind::Outside);
                let text =
                    RichText::new(format!("{} {}", item.icon(), item.title())).color(if live { LIVE_COLOR } else { visuals.text_color() });
                let text_rect = egui::Rect::from_min_max(egui::pos2(thumb.right() + 8.0, rect.top()), rect.right_bottom());
                let galley = egui::WidgetText::from(text).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    text_rect.width().max(1.0),
                    egui::TextStyle::Button,
                );
                painter.galley(egui::pos2(text_rect.left(), text_rect.center().y - galley.size().y / 2.0), galley, visuals.text_color());
                let r = r.on_hover_text(item.title());
                if self.focus_item_row == Some(i) {
                    // the GoToItem key (J and the number)
                    r.request_focus();
                    r.scroll_to_me(None);
                    self.focus_item_row = None;
                }
                if r.clicked() {
                    self.sel_item = Some(ItemRef::Service(i));
                    self.sel_slide = 0;
                }
                if r.double_clicked() {
                    action = Some((i, "live"));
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
                // opened with the keyboard there is no pointer position: next to the row
                if by_key || (egui::Popup::is_id_open(ui.ctx(), popup_id) && egui::Popup::position_of_id(ui.ctx(), popup_id).is_none()) {
                    menu = menu.at_position(egui::pos2(thumb.right() + 8.0, rect.bottom()));
                }
                let focus_first = &mut self.item_menu_focus;
                menu.show(|ui| {
                    for (n, (key, act)) in [
                        ("service.move_up", "up"),
                        ("service.move_down", "down"),
                        ("service.edit", "edit"),
                        ("service.rename", "rename"),
                        ("service.duplicate", "dup"),
                        ("background.item_menu", "background"),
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
                        let b = if act == "rename" { b.on_hover_text(sc.describe(Action::RenameItem)) } else { b };
                        if b.clicked() {
                            action = Some((i, act));
                            ui.close();
                        }
                    }
                });
            }
        });
        // a menu opened with the keyboard that closed before its first entry took the focus
        if !egui::Popup::is_any_open(ui.ctx()) {
            self.item_menu_focus = false;
        }
        ui.separator();
        ui.horizontal(|ui| {
            let sel = match self.sel_item {
                Some(ItemRef::Service(i)) => Some(i),
                _ => None,
            };
            ui.add_enabled_ui(sel.is_some(), |ui| {
                let i = sel.unwrap_or(0);
                if ui.button("⬆").on_hover_text(t("service.move_up")).clicked() {
                    action = Some((i, "up"));
                }
                if ui.button("⬇").on_hover_text(t("service.move_down")).clicked() {
                    action = Some((i, "down"));
                }
                if ui.button("✏").on_hover_text(t("service.edit")).clicked() {
                    action = Some((i, "edit"));
                }
                if ui.button("🏷").on_hover_text(format!("{} ({})", t("service.rename"), sc.describe(Action::RenameItem))).clicked() {
                    action = Some((i, "rename"));
                }
                if ui.button("✖").on_hover_text(t("service.remove")).clicked() {
                    action = Some((i, "remove"));
                }
            });
        });
        if let Some((i, act)) = action {
            self.item_action(i, act);
        }
    }

    pub(super) fn item_action(&mut self, i: usize, act: &str) {
        let n = self.service.items.len();
        if i >= n {
            return;
        }
        let fix_live = |app: &mut App, from: usize, to: usize| {
            if let Some((ItemRef::Service(l), s)) = app.live_pos {
                if l == from {
                    app.live_pos = Some((ItemRef::Service(to), s));
                } else if l == to {
                    app.live_pos = Some((ItemRef::Service(from), s));
                }
            }
        };
        match act {
            "up" if i > 0 => {
                self.service.items.swap(i, i - 1);
                fix_live(self, i, i - 1);
                self.sel_item = Some(ItemRef::Service(i - 1));
                self.service_dirty = true;
            }
            "down" if i + 1 < n => {
                self.service.items.swap(i, i + 1);
                fix_live(self, i, i + 1);
                self.sel_item = Some(ItemRef::Service(i + 1));
                self.service_dirty = true;
            }
            "dup" => {
                let mut copy = self.service.items[i].clone();
                copy.id = make_id();
                self.service.items.insert(i + 1, copy);
                self.service_dirty = true;
            }
            "remove" => {
                self.service.items.remove(i);
                self.service_dirty = true;
                if let Some((ItemRef::Service(l), s)) = self.live_pos {
                    self.live_pos = match l.cmp(&i) {
                        std::cmp::Ordering::Equal => None,
                        std::cmp::Ordering::Greater => Some((ItemRef::Service(l - 1), s)),
                        std::cmp::Ordering::Less => Some((ItemRef::Service(l), s)),
                    };
                }
                self.sel_item =
                    if self.service.items.is_empty() { None } else { Some(ItemRef::Service(i.min(self.service.items.len() - 1))) };
                self.sel_slide = 0;
            }
            "edit" => match self.service.items[i].kind.clone() {
                ItemKind::Song(s) => {
                    // edit the library version when there is one, so saving updates both
                    let song = self.lib.song(&s.id).cloned().unwrap_or(s);
                    self.request(Then::EditSong(song));
                }
                ItemKind::Design(d) => self.request(Then::EditDesign(d)),
                _ => {
                    self.sel_item = Some(ItemRef::Service(i));
                }
            },
            "live" => {
                self.sel_item = Some(ItemRef::Service(i));
                self.sel_slide = 0;
                self.go_live();
            }
            "rename" => {
                self.sel_item = Some(ItemRef::Service(i));
                self.open_rename_dialog();
            }
            "background" => {
                let id = self.service.items[i].id.clone();
                self.choose_background(super::backgrounds::BackgroundTarget::Item(id));
            }
            _ => {}
        }
    }

    /// F2: asks for a new name of the selected service item.
    pub fn open_rename_dialog(&mut self) {
        let Some(ItemRef::Service(i)) = self.sel_item else { return };
        let Some(item) = self.service.items.get(i) else { return };
        if self.dialog.is_some() {
            return;
        }
        self.rename_text = item.title();
        self.dialog = Some(super::Dialog::RenameItem(i));
    }

    /// Gives service item `i` the name shown in the service; an empty name (or the item's
    /// own title) shows its own title again.
    pub fn rename_item(&mut self, i: usize, name: &str) -> bool {
        let Some(item) = self.service.items.get_mut(i) else { return false };
        let name = name.trim();
        let name = if name == item.own_title() { "" } else { name };
        if item.name != name {
            item.name = name.to_string();
            self.service_dirty = true;
        }
        true
    }

    fn add_menu(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button((super::plus_icon(), t("service.add_song")), |ui| {
                ui.set_min_width(280.0);
                let r = ui.add(egui::TextEdit::singleline(&mut self.add_search).hint_text(t("search")));
                r.request_focus();
                let q = crate::storage::fold(&self.add_search);
                let mut add = None;
                egui::ScrollArea::vertical().max_height(320.0).show_following_focus(ui, |ui| {
                    for s in &self.lib.songs {
                        if !q.is_empty() && !crate::storage::fold(&s.title).contains(&q) {
                            continue;
                        }
                        let r = ui.button(&s.title);
                        super::keynav::follow_focus(&r);
                        if r.clicked() {
                            add = Some(s.clone());
                        }
                    }
                    if self.lib.songs.is_empty() {
                        ui.weak(t("songs.library_empty"));
                    }
                });
                if let Some(s) = add {
                    self.add_to_service(ItemKind::Song(s));
                    ui.close();
                }
            });
            ui.menu_button((super::plus_icon(), t("service.add_design")), |ui| {
                ui.set_min_width(240.0);
                let mut add = None;
                egui::ScrollArea::vertical().max_height(320.0).show_following_focus(ui, |ui| {
                    for d in &self.lib.designs {
                        let r = ui.button(&d.name);
                        super::keynav::follow_focus(&r);
                        if r.clicked() {
                            add = Some(d.clone());
                        }
                    }
                    if self.lib.designs.is_empty() {
                        ui.weak(t("designer.library_empty"));
                    }
                });
                if let Some(d) = add {
                    self.add_to_service(ItemKind::Design(d));
                    ui.close();
                }
            });
            if ui.button((super::plus_icon(), t("service.add_text"))).clicked() {
                self.add_to_service(ItemKind::Text { title: t("service.new_text_title"), text: String::new() });
                if let Some(ItemRef::Service(i)) = self.sel_item {
                    self.sel_item = Some(ItemRef::Service(i + 1));
                } else {
                    self.sel_item = Some(ItemRef::Service(self.service.items.len() - 1));
                }
                self.sel_slide = 0;
            }
            if ui.button((super::plus_icon(), t("service.add_image"))).clicked() {
                self.import_image_slides();
            }
            if ui.button((super::plus_icon(), t("service.add_video"))).on_hover_text(t("video.add_hint")).clicked() {
                self.import_videos();
            }
        });
    }

    /// Why the song of a service item cannot be edited in the Service tab (a translation
    /// key), or `None` when it can: it must be saved in the library (Songs tab), and the Songs
    /// tab must not have it open with unsaved changes.
    /// The service's copy must also be the library's song: an older copy (the song was
    /// changed in the Songs tab after the service was saved) would overwrite the newer song.
    pub fn service_song_lock(&self, song: &Song) -> Option<&'static str> {
        match self.lib.songs.iter().find(|s| s.id == song.id) {
            None => Some("service.song_not_saved"),
            Some(_) if self.songs.song.id == song.id && self.songs.dirty => Some("service.song_edited_in_songs"),
            Some(lib) if lib != song => Some("service.song_differs"),
            Some(_) => None,
        }
    }

    /// Replaces the service's copies of a song with the library's song (when they differ).
    pub fn update_song_from_library(&mut self, song_id: &str) -> bool {
        let Some(lib) = self.lib.songs.iter().find(|s| s.id == song_id).cloned() else { return false };
        let mut updated = false;
        for it in &mut self.service.items {
            if let ItemKind::Song(s) = &mut it.kind
                && s.id == lib.id
                && *s != lib
            {
                *s = lib.clone();
                updated = true;
            }
        }
        if updated {
            self.service_dirty = true;
            self.refresh_live();
        }
        updated
    }

    /// A song edited in the Service tab: every copy in the service, the library (saved) and
    /// the Songs tab (when it shows the song unchanged) get it.
    pub fn service_song_changed(&mut self, song: Song) {
        for it in &mut self.service.items {
            if let ItemKind::Song(s) = &mut it.kind
                && s.id == song.id
            {
                *s = song.clone();
            }
        }
        self.service_dirty = true;
        if self.songs.song.id == song.id && !self.songs.dirty {
            self.songs.song = song.clone();
        }
        // the song file's backup is made once, at the first change here (not on every key)
        let backup = self.service_song_backed_up.insert(song.id.clone());
        if let Err(e) = self.lib.save_song_with_backup(&song, backup) {
            self.error(tf("error.save", &[("file", &song.title), ("err", &e.to_string())]));
        }
    }

    /// The selected service item when it is a song: its index and song.
    pub fn selected_song_item(&self) -> Option<(usize, &Song)> {
        let Some(ItemRef::Service(i)) = self.sel_item else { return None };
        match &self.service.items.get(i)?.kind {
            ItemKind::Song(s) => Some((i, s)),
            _ => None,
        }
    }

    /// Selects a cell of the selected song item (as a click on it does).
    pub fn select_cell(&mut self, row: usize, column: usize) -> Result<(), String> {
        let (i, song) = self.selected_song_item().ok_or("the selected item is not a song")?;
        let (rows, columns) = (song.parts.len(), song.column_count());
        if row >= rows || column >= columns {
            return Err(format!("row {}, column {}: the song has rows 1–{rows} and columns 1–{columns}", row + 1, column + 1));
        }
        self.service_cell = Some((row, column));
        self.service_cell_item = Some(self.service.items[i].id.clone());
        self.service_cell_editing = false;
        Ok(())
    }

    /// A click on a cell (and `song-item select`): selects it; in live mode its row is
    /// projected too (unless the live slide is already one of that row's).
    pub fn click_cell(&mut self, row: usize, column: usize) -> Result<(), String> {
        self.select_cell(row, column)?;
        self.project_cell_row();
        Ok(())
    }

    /// Live mode: the first slide of the selected cell's row goes live, unless the live slide
    /// already belongs to that row (a part with several slides keeps its page).
    fn project_cell_row(&mut self) {
        if !self.settings.live_follows_selection {
            return;
        }
        let Some((i, song)) = self.selected_song_item() else { return };
        let Some((row, _)) = self.service_cell else { return };
        let r = ItemRef::Service(i);
        let slides = self.slides_of(r);
        let live_row = match self.live_pos {
            Some((lr, s)) if lr == r => slide_row(song, s),
            _ => None,
        };
        if live_row == Some(row) {
            return;
        }
        // a part sung several times (a chorus): its next time after the slide shown now,
        // else its first
        let from = match self.live_pos {
            Some((lr, s)) if lr == r => s,
            _ if self.sel_item == Some(r) => self.sel_slide,
            _ => 0,
        };
        let of_row: Vec<usize> = (0..slides.len()).filter(|&k| slide_row(song, k) == Some(row)).collect();
        if let Some(&k) = of_row.iter().find(|&&k| k > from).or(of_row.first()) {
            self.select(r, k);
        }
    }

    /// Live mode: the selected cell moves to the row of the live slide of a song item (its
    /// column kept), so the cell and the projection stay together. Called when something
    /// goes live; a cell being typed into stays.
    pub(super) fn sync_cell_to_live(&mut self) {
        if !self.settings.live_follows_selection || self.service_cell_editing {
            return;
        }
        let Some((ItemRef::Service(i), s)) = self.live_pos else { return };
        let Some(item) = self.service.items.get(i) else { return };
        let ItemKind::Song(song) = &item.kind else { return };
        let Some(row) = slide_row(song, s) else { return };
        let own = self.service_cell_item.as_deref() == Some(item.id.as_str());
        let column = if own { self.service_cell.map(|(_, c)| c).unwrap_or(0) } else { 0 };
        let column = column.min(song.column_count().saturating_sub(1));
        self.service_cell_item = Some(item.id.clone());
        self.service_cell = Some((row, column));
    }

    /// The ItemMenu key (Shift+F10, Menu): the context menu of the item row focused with the
    /// keyboard, else of the selected item (as a right click on it).
    pub(super) fn open_item_menu(&mut self, ctx: &egui::Context) {
        // not while typing (as in the web edition): the field keeps the keyboard
        if ctx.text_edit_focused() {
            return;
        }
        let focused = ctx.memory(|m| m.focused());
        let row = focused.and_then(|f| self.service_row_ids.iter().position(|id| *id == f)).or(match self.sel_item {
            Some(ItemRef::Service(i)) => Some(i),
            _ => None,
        });
        if let Some(i) = row.filter(|i| *i < self.service.items.len()) {
            self.item_menu = Some(i);
            self.alt_nav.keyboard_focus = true;
            ctx.request_repaint();
        }
    }

    /// The song of item `item`, when it is a song.
    pub(super) fn song_of(&self, item: ItemRef) -> Option<crate::model::Song> {
        match &self.item(item)?.kind {
            ItemKind::Song(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// A row just added to the song of service item `i` (the Add buttons, `song-item add=`):
    /// its first cell is selected and takes the typing at once.
    pub fn edit_new_row(&mut self, i: usize, row: usize) {
        let Some(item) = self.service.items.get(i) else { return };
        self.service_cell_item = Some(item.id.clone());
        self.service_cell = Some((row, 0));
        self.service_cell_editing = true;
        self.service_cell_focus = true;
    }

    /// The text of the selected cell of the selected song item.
    pub fn cell_text(&self) -> Option<String> {
        let (i, song) = self.selected_song_item()?;
        if self.service_cell_item.as_deref() != Some(self.service.items[i].id.as_str()) {
            return None;
        }
        let (row, column) = self.service_cell?;
        Some(song.parts.get(row)?.column_text(column).to_string())
    }

    /// The edit key (and button): the selected cell takes typing, or stops taking it. A song
    /// that cannot be edited says why.
    pub fn toggle_cell_edit(&mut self) {
        if self.service_cell_editing {
            self.service_cell_editing = false;
            return;
        }
        if self.cell_text().is_none() {
            self.notify(t("service.no_cell"));
            return;
        }
        let lock = self.selected_song_item().and_then(|(_, song)| self.service_song_lock(song));
        if let Some(key) = lock {
            self.notify(t(key));
            return;
        }
        self.service_cell_editing = true;
        self.service_cell_focus = true;
    }

    /// The copy key (and button): the selected cell's text to the clipboard.
    pub fn copy_cell(&mut self, ctx: &egui::Context) {
        match self.cell_text() {
            Some(text) => {
                let short: String = text.replace('\n', " / ").chars().take(60).collect();
                ctx.copy_text(text);
                self.notify(tf("service.cell_copied", &[("text", &short)]));
            }
            None => self.notify(t("service.no_cell")),
        }
    }

    /// A song item in the middle column (diagramS.odg page 2): its parts as rows, one text
    /// field per column side by side (as high as the longest text of the row), the Songs
    /// tab's buttons for adding rows under them. Its title, order and columns are edited in
    /// the Songs tab only. A row's code selects the part's first slide (double click: live).
    fn service_song_editor(&mut self, ui: &mut egui::Ui, item_ref: ItemRef, item: &ServiceItem) {
        let ItemKind::Song(song) = &item.kind else { return };
        let mut song = song.clone();
        let lock = self.service_song_lock(&song);
        let editable = lock.is_none() && matches!(item_ref, ItemRef::Service(_));
        // a cell selected in another item (or a row that is gone) is not this item's
        if self.service_cell_item.as_deref() != Some(item.id.as_str())
            || self.service_cell.is_some_and(|(r, c)| r >= song.parts.len() || c >= song.column_count())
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
        // the selected cell: edit it (then type), copy its text — also by their keys
        let sc = self.settings.shortcuts.clone();
        let cell_hint = tf("service.cell_hint", &[("edit", &sc.describe(Action::EditCell)), ("copy", &sc.describe(Action::CopyCell))]);
        ui.horizontal_wrapped(|ui| {
            let any = self.service_cell.is_some();
            let edit = if self.service_cell_editing { t("service.edit_cell_done") } else { t("service.edit_cell") };
            let hint = format!("{} ({})", t("action.EditCell"), sc.describe(Action::EditCell));
            if ui.add_enabled(any, egui::Button::new(format!("✏ {edit}"))).on_hover_text(hint).clicked() {
                self.toggle_cell_edit();
            }
            let hint = format!("{} ({})", t("action.CopyCell"), sc.describe(Action::CopyCell));
            if ui.add_enabled(any, egui::Button::new(format!("📋 {}", t("service.copy_cell")))).on_hover_text(hint).clicked() {
                self.copy_cell(ui.ctx());
            }
            if !any {
                ui.weak(&cell_hint);
            }
        });
        // the rows of the selected and the live slide (each row its own, also two rows with
        // the same code)
        let slide_rows = song.slide_rows();
        let sel_row = (self.sel_item == Some(item_ref)).then(|| slide_rows.get(self.sel_slide).copied()).flatten();
        let live_row = match self.live_pos {
            Some((r, s)) if r == item_ref => slide_rows.get(s).copied(),
            _ => None,
        };
        let scroll_to_selected = std::mem::take(&mut self.scroll_pending) && sel_row.is_some();
        let columns = song.column_count();
        let names: Vec<String> = (0..columns).map(|c| song.columns.get(c).map(|c| c.name.clone()).unwrap_or_default()).collect();
        let marks = self.settings.marks.clone();
        let mut changed = false;
        let mut new_row = None;
        let mut clicked = None;
        let mut double = None;
        let sel_cell = self.service_cell;
        let editing = self.service_cell_editing && editable;
        let focus_cell = std::mem::take(&mut self.service_cell_focus);
        let mut clicked_cell = None;
        let mut stop_editing = false;
        let selected_stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        // the item's picture goes under the rows and columns (painted once their size is known)
        let picture_at = ui.painter().add(egui::Shape::Noop);
        let rows_top = ui.cursor().top();
        let field_fill = item.background.as_ref().map(|_| {
            let c = ui.visuals().extreme_bg_color;
            egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), FIELD_ALPHA)
        });
        if columns > 1 {
            ui.columns(columns, |cols| {
                for (c, ui) in cols.iter_mut().enumerate() {
                    ui.strong(&names[c]);
                }
            });
        }
        for (row, part) in song.parts.iter_mut().enumerate() {
            ui.push_id(("service_song_row", row), |ui| {
                let code = part.code();
                let first = slide_rows.iter().position(|r| *r == row);
                let mut label = RichText::new(&code).strong();
                if live_row == Some(row) {
                    label = label.color(LIVE_COLOR);
                }
                let header = ui.add_enabled(first.is_some(), egui::Button::selectable(sel_row == Some(row), label));
                let header = header.on_hover_text(t("service.song_row_hint"));

                if row == 0 {
                    self.service_cols.first[1] = Some(header.id);
                }
                if header.clicked() {
                    clicked = first;
                }
                if header.double_clicked() {
                    double = first;
                }
                // the fields of a row are as high as the longest text in it (measured last frame)
                let height_id = ui.scope_id().with("height");
                let want = ui.ctx().data(|d| d.get_temp::<f32>(height_id)).unwrap_or(0.0);
                let mut tallest = 0.0f32;
                // a cell is read-only: a click selects it; only the selected one, after the edit
                // key, takes typing
                let mut field = |ui: &mut egui::Ui, c: usize, text: &mut String, hint: &str| {
                    let selected = sel_cell == Some((row, c));
                    let typing = selected && editing;
                    let mut edit = egui::TextEdit::multiline(text);
                    if let Some(fill) = field_fill {
                        edit = edit.background_color(fill);
                    }
                    let out = edit
                        .id_salt(("service_song_cell", c))
                        .hint_text(hint)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(4, 2))
                        .min_size(Vec2::new(0.0, want))
                        .interactive(typing)
                        .cursor_at_end(true)
                        .show(ui);
                    // the text's own height and the field's margins (not the field: it may be
                    // stretched to `want`, which would never let it shrink again)
                    tallest = tallest.max(out.galley.size().y + 4.0);
                    let rect = out.response.rect;
                    if typing {
                        if focus_cell {
                            out.response.request_focus();
                        } else if out.response.lost_focus() || !out.response.has_focus() {
                            // Esc, a click elsewhere
                            stop_editing = true;
                        }
                    } else if ui.interact(rect, ui.scope_id().with(("cell", c)), egui::Sense::click()).on_hover_text(&cell_hint).clicked() {
                        clicked_cell = Some((row, c));
                    }
                    if selected {
                        ui.painter().rect_stroke(rect, 2.0, selected_stroke, egui::StrokeKind::Outside);
                    }
                    out.response.changed()
                };
                if columns == 1 {
                    changed |= field(ui, 0, &mut part.text, "");
                } else {
                    ui.columns(columns, |cols| {
                        for (c, ui) in cols.iter_mut().enumerate() {
                            changed |= field(ui, c, part.column_text_mut(c), &names[c]);
                        }
                    });
                }
                if (tallest - want).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(height_id, tallest));
                    ui.ctx().request_repaint();
                }
                // the slide keys moved to this row: it scrolls into view
                if scroll_to_selected && sel_row == Some(row) {
                    ui.scroll_to_rect(ui.min_rect(), None);
                }
                ui.add_space(6.0);
            });
        }
        let rows =
            egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), rows_top), egui::pos2(ui.max_rect().right(), ui.cursor().top()));
        self.item_picture(ui, item, rows, picture_at);
        if song.parts.is_empty() {
            ui.weak(t("service.no_slides"));
        }
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("songs.add_part"));
                for m in &marks {
                    if ui.button((super::plus_icon(), m.display_name())).on_hover_text(t("songs.add_row")).clicked() {
                        song.add_row(&m.code);
                        changed = true;
                        new_row = Some(song.parts.len() - 1);
                    }
                }
            });
        });
        if changed && editable {
            self.service_song_changed(song);
            if let (Some(row), ItemRef::Service(i)) = (new_row, item_ref) {
                self.edit_new_row(i, row);
            }
        }
        if stop_editing {
            self.service_cell_editing = false;
        }
        if let Some(cell) = clicked_cell {
            self.service_cell = Some(cell);
            self.service_cell_editing = false;
            if matches!(item_ref, ItemRef::Service(_)) && self.sel_item == Some(item_ref) {
                self.project_cell_row();
            }
        }
        if let Some(i) = clicked {
            self.select(item_ref, i);
        }
        if let Some(i) = double {
            self.sel_item = Some(item_ref);
            self.sel_slide = i;
            self.go_live();
        }
    }

    /// The item's own background picture, softly blurred, filling `rect` (cropped to keep its
    /// shape) under a veil of the panel's colour, so the texts on it stay readable. Painted
    /// into the place `at` reserved before the texts.
    fn item_picture(&mut self, ui: &egui::Ui, item: &ServiceItem, rect: egui::Rect, at: egui::layers::ShapeIdx) {
        let Some(pic) = &item.background else { return };
        if rect.height() < 1.0 || rect.width() < 1.0 {
            return;
        }
        let Some(tex) = self.textures.get_blurred(ui.ctx(), &pic.media) else { return };
        let ratio = if pic.width > 0 && pic.height > 0 { pic.width as f32 / pic.height as f32 } else { CANVAS_W / CANVAS_H };
        let uv = cover_uv(ratio, rect.width() / rect.height());
        let veil = ui.visuals().panel_fill;
        let veil = egui::Color32::from_rgba_unmultiplied(veil.r(), veil.g(), veil.b(), VEIL_ALPHA);
        ui.painter().set(
            at,
            egui::Shape::Vec(vec![egui::Shape::image(tex.id(), rect, uv, egui::Color32::WHITE), egui::Shape::rect_filled(rect, 0.0, veil)]),
        );
    }

    fn slides_panel(&mut self, ui: &mut egui::Ui) {
        let Some(item_ref) = self.sel_item else {
            ui.centered_and_justified(|ui| ui.weak(t("service.select_item")));
            return;
        };
        let Some(item) = self.item(item_ref).cloned() else {
            self.sel_item = None;
            return;
        };
        ui.horizontal(|ui| {
            ui.heading(format!("{} {}", item.icon(), item.title()));
        });

        // a song: its texts instead of the slide pictures (diagramS.odg page 2)
        if matches!(item.kind, ItemKind::Song(_)) {
            egui::ScrollArea::vertical().id_salt("service_song").auto_shrink([false, false]).show_following_focus(ui, |ui| {
                self.service_song_editor(ui, item_ref, &item);
                ui.separator();
                self.background_options(ui, item_ref);
                self.item_notes(ui, item_ref);
            });
            return;
        }

        // text items are edited right here
        if let (ItemKind::Text { .. }, ItemRef::Service(i)) = (&item.kind, item_ref) {
            let mut changed = false;
            if let ItemKind::Text { title, text } = &mut self.service.items[i].kind {
                ui.horizontal(|ui| {
                    ui.label(t("service.text_title"));
                    changed |= ui.text_edit_singleline(title).changed();
                });
                ui.label(t("service.text_hint"));
                changed |= ui.add(egui::TextEdit::multiline(text).desired_rows(5).desired_width(f32::INFINITY)).changed();
            }
            if changed {
                self.service_dirty = true;
            }
            ui.separator();
        }

        if matches!(item.kind, ItemKind::Video(_)) {
            self.video_item_options(ui, item_ref);
        }
        self.background_options(ui, item_ref);

        // a bible passage: translations, languages, chapters and verses of the whole book
        if matches!(item.kind, ItemKind::Bible(_)) && self.bible_item_panel(ui, item_ref) {
            self.item_notes(ui, item_ref);
            return;
        }

        let slides = self.item_slides(&item);
        // jump buttons for marked parts
        let mut marks: Vec<(String, u32)> = Vec::new();
        for s in &slides {
            if let Some(tag) = &s.tag
                && !marks.contains(&(tag.clone(), s.number))
            {
                marks.push((tag.clone(), s.number));
            }
        }
        if !marks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("service.jump"));
                for (tag, number) in &marks {
                    let key = self.settings.mark(tag).and_then(|m| m.key).map(|k| k.to_string()).unwrap_or_default();
                    let code = SongPart { tag: tag.clone(), number: *number, text: String::new(), translations: Vec::new() }.code();
                    let hint = if tag == "V" && self.settings.number_keys_jump_to_verse && (1..=9).contains(number) {
                        format!("{} — {}", self.settings.mark_name(tag), number)
                    } else {
                        format!("{} — {}", self.settings.mark_name(tag), key)
                    };
                    if ui.button(code).on_hover_text(hint).clicked() {
                        self.jump_to_mark(tag, Some((*number).max(1)));
                    }
                }
            });
            ui.separator();
        }

        let card_w = 230.0;
        let thumb = Vec2::new(card_w, card_w * CANVAS_H / CANVAS_W);
        let live_slide = match self.live_pos {
            Some((r, s)) if r == item_ref => Some(s),
            _ => None,
        };
        let mut clicked = None;
        let mut double = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_following_focus(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                for (i, s) in slides.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(thumb + Vec2::new(0.0, 22.0), Sense::click());
                    if i == 0 || (i == self.sel_slide && self.sel_item == Some(item_ref)) {
                        // moving to this column focuses the selected slide
                        self.service_cols.first[1] = Some(resp.id);
                    }
                    let painter = ui.painter_at(rect.expand(3.0));
                    let thumb_rect = egui::Rect::from_min_size(rect.min + Vec2::new(0.0, 22.0), thumb);
                    render::draw_scene(&painter, thumb_rect, &s.scene, &mut self.textures);
                    let label = format!("{}  {}", i + 1, self.slide_label(s));
                    painter.text(
                        rect.min + Vec2::new(2.0, 2.0),
                        egui::Align2::LEFT_TOP,
                        label,
                        egui::FontId::proportional(14.0),
                        ui.visuals().text_color(),
                    );
                    let selected = i == self.sel_slide && self.sel_item == Some(item_ref);
                    if Some(i) == live_slide {
                        painter.rect_stroke(thumb_rect.expand(1.5), 2.0, Stroke::new(3.0, LIVE_COLOR), StrokeKind::Outside);
                    } else if selected {
                        painter.rect_stroke(
                            thumb_rect.expand(1.5),
                            2.0,
                            Stroke::new(3.0, ui.visuals().selection.bg_fill),
                            StrokeKind::Outside,
                        );
                    } else if resp.hovered() {
                        painter.rect_stroke(thumb_rect, 2.0, Stroke::new(1.0, ui.visuals().text_color()), StrokeKind::Outside);
                    }
                    if selected && self.scroll_pending {
                        resp.scroll_to_me(None);
                        self.scroll_pending = false;
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    if resp.double_clicked() {
                        double = Some(i);
                    }
                }
            });
            if slides.is_empty() {
                ui.weak(t("service.no_slides"));
            }
        });
        if let Some(i) = clicked {
            self.select(item_ref, i);
        }
        if let Some(i) = double {
            self.sel_item = Some(item_ref);
            self.sel_slide = i;
            self.go_live();
        }

        self.item_notes(ui, item_ref);
    }

    /// The notes of a service item (only for the operator).
    fn item_notes(&mut self, ui: &mut egui::Ui, item_ref: ItemRef) {
        if let ItemRef::Service(i) = item_ref {
            ui.separator();
            ui.collapsing(t("service.notes"), |ui| {
                if ui
                    .add(egui::TextEdit::multiline(&mut self.service.items[i].notes).desired_rows(2).desired_width(f32::INFINITY))
                    .changed()
                {
                    self.service_dirty = true;
                }
            });
        }
    }

    fn live_panel(&mut self, ui: &mut egui::Ui) {
        let sc = self.settings.shortcuts.clone();
        let w = ui.available_width();
        let size = Vec2::new(w, w * CANVAS_H / CANVAS_W);

        ui.horizontal(|ui| {
            ui.label(RichText::new(t("service.live")).strong().color(LIVE_COLOR));
            if let Some((item, slide)) = self.live_pos
                && let Some(it) = self.item(item)
            {
                // a long title is cut (whole on hover), it does not widen the column
                let title = format!("{} — {}", it.title(), slide + 1);
                ui.add(egui::Label::new(RichText::new(&title).weak()).truncate()).on_hover_text(title);
            }
        });
        if self.frozen.is_some() {
            ui.colored_label(LIVE_COLOR, format!("❄ {}", t("output.frozen_hint")));
        }
        let rect = if matches!(self.live, Scene::Video(_)) {
            // a live video can be controlled with the keyboard once its preview has the focus
            let id = Self::video_preview_id();
            let rect = ui.allocate_space(size).1;
            let r = ui.interact(rect, id, Sense::click()).on_hover_text(t("video.keys_hint"));
            // moving to the live column focuses the video (its keys work right away)
            self.service_cols.first[2] = Some(id);
            if r.clicked() {
                r.request_focus();
            }
            if r.has_focus() {
                // ← → stay here (egui would move the focus with them)
                ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
                ui.painter().rect_stroke(rect.expand(2.0), 2.0, Stroke::new(2.0, ui.visuals().selection.stroke.color), StrokeKind::Outside);
            }
            rect
        } else {
            ui.allocate_exact_size(size, Sense::hover()).0
        };
        let scene = if self.blank { Scene::Blank } else { self.live.clone() };
        render::draw_scene_live(ui.painter(), rect, &scene, &mut self.textures);
        self.video_controls(ui);
        ui.horizontal_wrapped(|ui| {
            let r = ui.button(format!("▶ {}", t("service.go_live"))).on_hover_text(sc.describe(Action::GoLive));
            if self.service_cols.first[2].is_none() {
                self.service_cols.first[2] = Some(r.id);
            }
            if r.clicked() {
                self.go_live();
            }
            let mut live = self.settings.live_follows_selection;
            if ui
                .checkbox(&mut live, t("service.live_mode"))
                .on_hover_text(format!("{}\n{}", t("service.live_mode_hint"), sc.describe(Action::ToggleLive)))
                .changed()
            {
                self.set_live_mode(live);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("⏮").on_hover_text(format!("{} ({})", t("action.PrevSlide"), sc.describe(Action::PrevSlide))).clicked() {
                self.step_slide(false);
            }
            if ui.button("⏭").on_hover_text(format!("{} ({})", t("action.NextSlide"), sc.describe(Action::NextSlide))).clicked() {
                self.step_slide(true);
            }
            if ui.selectable_label(self.blank, format!("⬛ {}", t("output.blank"))).on_hover_text(sc.describe(Action::Blank)).clicked() {
                self.toggle_blank();
            }
            if ui
                .selectable_label(self.frozen.is_some(), format!("❄ {}", t("output.freeze")))
                .on_hover_text(format!("{}\n{}", t("output.freeze_hint"), sc.describe(Action::Freeze)))
                .clicked()
            {
                self.toggle_freeze();
            }
            if ui
                .selectable_label(self.output_open, format!("🖵 {}", t("output.window")))
                .on_hover_text(sc.describe(Action::ToggleOutput))
                .clicked()
            {
                self.handle_actions(vec![Action::ToggleOutput], &ui.ctx().clone());
            }
            if ui.button(format!("⛶ {}", t("output.fullscreen"))).on_hover_text(sc.describe(Action::OutputFullscreen)).clicked() {
                self.handle_actions(vec![Action::OutputFullscreen], &ui.ctx().clone());
            }
        });
        if let Some(s) = &self.server {
            ui.add_space(8.0);
            let clients = s.clients();
            ui.label(tf("status.clients", &[("n", &clients.len().to_string())]));
            for c in clients {
                ui.weak(format!("• {} ({})", c.display_name, c.addr));
            }
        }
    }
}

/// How opaque the veil over a song item's picture is (0–255): the picture shows, the texts
/// on it stay readable.
const VEIL_ALPHA: u8 = 165;
/// How opaque the text fields over a song item's picture are.
const FIELD_ALPHA: u8 = 215;

/// The row (part) of `song` that its slide number `slide` shows (two rows with the same code
/// are told apart).
pub fn slide_row(song: &Song, slide: usize) -> Option<usize> {
    song.slide_rows().get(slide).copied()
}

/// The part of a picture with aspect ratio `picture` (width / height) that fills a rect of
/// aspect ratio `rect` without stretching (the middle; the rest is cut off).
pub fn cover_uv(picture: f32, rect: f32) -> egui::Rect {
    if !(picture > 0.0 && rect > 0.0) {
        return egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    if picture > rect {
        let w = rect / picture;
        egui::Rect::from_min_max(egui::pos2((1.0 - w) / 2.0, 0.0), egui::pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = picture / rect;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - h) / 2.0), egui::pos2(1.0, (1.0 + h) / 2.0))
    }
}

#[cfg(test)]
mod column_tests {
    use super::{cover_uv, fit_columns, panel_width};

    #[test]
    fn a_picture_fills_the_rows_cut_not_stretched() {
        // a 4:3 picture on a wide area: its middle band, full width
        let uv = cover_uv(4.0 / 3.0, 4.0);
        assert!(close(uv.min.x, 0.0) && close(uv.max.x, 1.0), "{uv:?}");
        assert!(close(uv.height(), 1.0 / 3.0) && close(uv.center().y, 0.5), "{uv:?}");
        // a wide picture on a narrow area: its middle part, full height
        let uv = cover_uv(4.0, 1.0);
        assert!(close(uv.min.y, 0.0) && close(uv.max.y, 1.0), "{uv:?}");
        assert!(close(uv.width(), 0.25) && close(uv.center().x, 0.5), "{uv:?}");
        // never outside the picture
        for (p, r) in [(0.5, 3.0), (3.0, 0.5), (1.0, 1.0), (0.0, 1.0), (1.0, 0.0)] {
            let uv = cover_uv(p, r);
            assert!(uv.min.x >= 0.0 && uv.min.y >= 0.0 && uv.max.x <= 1.0 && uv.max.y <= 1.0, "{p} {r}: {uv:?}");
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn chosen_widths_are_kept_when_they_fit() {
        assert_eq!(fit_columns(1384.0, [270.0, 380.0]), [270.0, 380.0]);
        // exactly enough room for both and the slides column
        assert_eq!(fit_columns(850.0, [270.0, 380.0]), [270.0, 380.0]);
    }

    #[test]
    fn a_narrow_window_shrinks_both_side_columns_in_the_same_ratio() {
        // 784 wide: 584 for the side columns (200 stay for the slides), 650 wanted
        let [l, r] = fit_columns(784.0, [270.0, 380.0]);
        assert!(close(l, 270.0 * 584.0 / 650.0), "{l}");
        assert!(close(r, 380.0 * 584.0 / 650.0), "{r}");
        assert!(close(l + r, 584.0));
        assert!(close(l / r, 270.0 / 380.0));
        // no room at all (minimized): nothing, never negative
        assert_eq!(fit_columns(100.0, [270.0, 380.0]), [0.0, 0.0]);
        assert_eq!(fit_columns(0.0, [270.0, 380.0]), [0.0, 0.0]);
    }

    #[test]
    fn panel_width_is_what_egui_makes_of_it() {
        assert_eq!(panel_width(300.0, 804.0, 1384.0), 300.0);
        assert_eq!(panel_width(50.0, 804.0, 1384.0), 96.0, "egui's smallest panel");
        assert_eq!(panel_width(2000.0, 804.0, 1384.0), 804.0, "the max size");
        assert_eq!(panel_width(300.0, 96.0, 1384.0), 96.0);
        assert_eq!(panel_width(300.0, 804.0, 50.0), 50.0, "never wider than the room");
        assert_eq!(panel_width(30.0, 804.0, 50.0), 50.0);
        assert_eq!(panel_width(300.0, 804.0, 0.0), 0.0);
    }
}
