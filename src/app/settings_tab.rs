use super::keynav::Following;
use super::{App, WriteKind};
use crate::i18n::{t, tf};
use crate::model::{FooterPosition, HAlign, Rgba, VAlign};
use crate::settings::SlideMark;
use crate::shortcuts::{Action, Shortcuts, capture_key};
use crate::storage::paths;
use eframe::egui::{self, Key, RichText};

/// Waiting for a key press to bind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Capture {
    Action(Action),
    Mark(usize),
}

/// The sections of the Settings tab (the buttons on its left, see diagramS.odg page 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    General,
    TextSlides,
    Alerts,
    Bible,
    /// Slide marks and keyboard shortcuts.
    Marks,
    /// Advanced settings, network outputs and the clock on the output.
    Advanced,
}

impl SettingsSection {
    /// In the order of the buttons.
    pub const ALL: [SettingsSection; 6] = [
        SettingsSection::General,
        SettingsSection::TextSlides,
        SettingsSection::Alerts,
        SettingsSection::Bible,
        SettingsSection::Marks,
        SettingsSection::Advanced,
    ];

    /// Translation key of the section's button.
    pub fn label_key(self) -> &'static str {
        match self {
            SettingsSection::General => "settings.general",
            SettingsSection::TextSlides => "settings.text_slides",
            SettingsSection::Alerts => "settings.alerts",
            SettingsSection::Bible => "settings.bible",
            SettingsSection::Marks => "settings.marks_shortcuts",
            SettingsSection::Advanced => "settings.advanced_section",
        }
    }

    /// The section's name in the commands (`show-tab tab=settings section=…`).
    pub fn command_name(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::TextSlides => "text-slides",
            SettingsSection::Alerts => "alerts",
            SettingsSection::Bible => "bible",
            SettingsSection::Marks => "marks",
            SettingsSection::Advanced => "advanced",
        }
    }

    pub fn from_command_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.command_name() == name)
    }
}

/// Keys that cannot be changed, listed under the shortcuts (Settings › Slide marks &
/// keyboard shortcuts): the keys and the translation key of what they do.
pub const FIXED_KEYS: [(&str, &str); 8] = [
    ("Alt + …", "settings.fixed_alt"),
    ("Tab, Shift+Tab", "settings.fixed_tab"),
    ("↑ ↓ PgUp PgDn Home End", "settings.fixed_scroll"),
    ("Enter", "settings.fixed_enter"),
    ("Esc", "settings.fixed_esc"),
    ("1 – 9", "settings.fixed_digits"),
    ("a – z, 0 – 9", "settings.fixed_type_list"),
    ("Ctrl+C, Ctrl+V, Ctrl+X, Ctrl+A", "settings.fixed_text"),
];

fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Rgba) -> bool {
    ui.label(label);
    let mut c32 = c.to_color32();
    let changed = ui.color_edit_button_srgba(&mut c32).changed();
    if changed {
        *c = Rgba::from_color32(c32);
    }
    ui.end_row();
    changed
}

/// Left / center / right.
fn halign_buttons(ui: &mut egui::Ui, a: &mut HAlign) -> bool {
    let mut changed = false;
    for (v, key) in [(HAlign::Left, "settings.left"), (HAlign::Center, "settings.center"), (HAlign::Right, "settings.right")] {
        changed |= ui.selectable_value(a, v, t(key)).changed();
    }
    changed
}

/// A coloured dot like on the encoded clock (drawn, so it does not depend on the font).
fn color_dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    ui.painter().circle(rect.center(), 7.0, color, egui::Stroke::new(1.0, egui::Color32::from_gray(140)));
}

/// Settings › Data: where the program keeps its files.
fn settings_data(ui: &mut egui::Ui) {
    ui.heading(t("settings.data"));
    ui.label(tf("settings.data_dir", &[("dir", &paths().data.to_string_lossy())]));
    ui.label(tf("settings.config_dir", &[("dir", &paths().config.to_string_lossy())]));
    ui.label(tf("settings.backups_dir", &[("dir", &paths().backups().to_string_lossy())]));
}

fn settings_about(ui: &mut egui::Ui) {
    ui.heading(t("settings.about"));
    ui.label(RichText::new("oh! Presenter").size(22.0).strong());
    ui.weak(tf("settings.about_version", &[("version", env!("CARGO_PKG_VERSION"))]));
    ui.add_space(4.0);
    ui.label(t("settings.about_text"));
    ui.label(t("settings.about_formats"));
    ui.weak(t("settings.about_rewrite"));
    ui.weak(t("settings.about_license"));
    ui.add_space(8.0);
}

impl App {
    /// The Settings tab: the section buttons on the left, the chosen section on the right,
    /// the data locations and "About" below, across the whole width (diagramS.odg page 1).
    pub fn settings_tab(&mut self, ui: &mut egui::Ui) {
        self.capture_keys(ui.ctx());
        egui::Panel::bottom("settings_data_about").resizable(true).default_size(150.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("settings_data_about").auto_shrink([false, false]).show(ui, |ui| {
                ui.columns(2, |cols| {
                    settings_data(&mut cols[0]);
                    settings_about(&mut cols[1]);
                });
            });
        });
        egui::Panel::left("settings_sections").resizable(false).default_size(200.0).show(ui, |ui| {
            ui.heading(t("settings.title"));
            ui.add_space(4.0);
            // every button with a visible border (also the ones not chosen)
            let border = egui::Stroke::new(1.0, ui.visuals().widgets.inactive.fg_stroke.color.gamma_multiply(0.45));
            let width = ui.available_width();
            let padding = ui.spacing().button_padding;
            for section in SettingsSection::ALL {
                let label = t(section.label_key());
                // as high as its (wrapped) label needs, with room for the frame growing under
                // the pointer: a label of two lines must not change the button's size
                let text_h = egui::WidgetText::from(label.as_str())
                    .into_galley(ui, Some(egui::TextWrapMode::Wrap), width - 2.0 * padding.x, egui::TextStyle::Button)
                    .size()
                    .y;
                let height = (text_h + 2.0 * padding.y + 6.0).max(28.0);
                let button = egui::Button::new(label).selected(self.settings_section == section).stroke(border);
                let r = ui.add_sized([width, height], button);
                if r.clicked() {
                    self.settings_section = section;
                }
            }
            if self.settings_section == SettingsSection::Advanced {
                ui.add_space(6.0);
                ui.weak(t("settings.advanced_contains"));
            }
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            // every section scrolls on its own (and keeps its place)
            let name = match self.settings_section {
                SettingsSection::General => "settings_general",
                SettingsSection::TextSlides => "settings_text_slides",
                SettingsSection::Alerts => "settings_alerts",
                SettingsSection::Bible => "settings_bible",
                SettingsSection::Marks => "settings_marks",
                SettingsSection::Advanced => "settings_advanced",
            };
            self.key_scroll_area(ui, name, egui::ScrollArea::vertical().auto_shrink([false, false]), |app, ui| {
                ui.set_max_width(900.0);
                let changed = match app.settings_section {
                    SettingsSection::General => app.settings_general(ui),
                    SettingsSection::TextSlides => app.settings_display(ui),
                    SettingsSection::Alerts => app.settings_alerts(ui),
                    SettingsSection::Bible => {
                        app.settings_bible(ui);
                        false
                    }
                    SettingsSection::Marks => {
                        let marks = app.settings_marks(ui);
                        ui.separator();
                        marks | app.settings_shortcuts(ui)
                    }
                    SettingsSection::Advanced => {
                        let mut changed = app.settings_advanced(ui);
                        ui.separator();
                        app.settings_network(ui);
                        ui.separator();
                        changed |= app.settings_clock(ui);
                        changed
                    }
                };
                if changed {
                    app.save_settings();
                }
            });
        });
    }

    fn capture_keys(&mut self, ctx: &egui::Context) {
        let Some(c) = self.capture else { return };
        let Some(b) = capture_key(ctx) else { return };
        ctx.input_mut(|i| i.events.clear());
        if b.key == Key::Escape && !b.ctrl && !b.alt && !b.shift {
            self.capture = None;
            return;
        }
        match c {
            Capture::Action(a) => {
                let list = self.settings.shortcuts.map.entry(a).or_default();
                if !list.contains(&b) {
                    list.push(b);
                }
                let conflicts = self.settings.shortcuts.conflicts(&b, a);
                if !conflicts.is_empty() {
                    let names: Vec<String> = conflicts.iter().map(|c| t(&c.label_key())).collect();
                    self.notify(tf("settings.conflict", &[("key", &b.to_string()), ("actions", &names.join(", "))]));
                }
            }
            Capture::Mark(i) => {
                if let Some(m) = self.settings.marks.get_mut(i) {
                    m.key = Some(b);
                }
            }
        }
        self.capture = None;
        self.save_settings();
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.heading(t("settings.general"));
        egui::Grid::new("general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(t("settings.language"));
            ui.horizontal(|ui| {
                let langs = crate::i18n::languages();
                let current = langs.iter().find(|(c, _)| *c == self.settings.language).map(|(_, n)| n.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("lang").selected_text(current).show_ui(ui, |ui| {
                    for (code, name) in &langs {
                        if ui.selectable_label(*code == self.settings.language, format!("{name} ({code})")).following_focus().clicked() {
                            self.settings.language = code.clone();
                            crate::i18n::set_language(code);
                            changed = true;
                        }
                    }
                });
                if ui
                    .button(t("settings.lang_template"))
                    .on_hover_text(tf("settings.lang_hint", &[("dir", &paths().lang().to_string_lossy())]))
                    .clicked()
                {
                    let path = paths().lang().join("new-language.lang.txt");
                    self.write_new(WriteKind::LangTemplate, path);
                }
            });
            ui.end_row();
            ui.label("");
            ui.weak(tf("settings.lang_hint", &[("dir", &paths().lang().to_string_lossy())]));
            ui.end_row();

            ui.label(t("settings.theme"));
            ui.horizontal(|ui| {
                if ui.selectable_label(self.settings.dark_mode, t("settings.dark")).clicked() {
                    self.settings.dark_mode = true;
                    App::apply_style(ui.ctx(), &self.settings);
                    changed = true;
                }
                if ui.selectable_label(!self.settings.dark_mode, t("settings.light")).clicked() {
                    self.settings.dark_mode = false;
                    App::apply_style(ui.ctx(), &self.settings);
                    changed = true;
                }
            });
            ui.end_row();
            ui.label(t("service.live_mode"));
            changed |= ui.checkbox(&mut self.settings.live_follows_selection, t("service.live_mode_hint")).changed();
            ui.end_row();
            ui.label(t("settings.computer"));
            changed |= ui
                .checkbox(&mut self.settings.prevent_sleep, t("settings.prevent_sleep"))
                .on_hover_text(t("settings.prevent_sleep_hint"))
                .changed();
            ui.end_row();
        });
        changed
    }

    fn settings_display(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.heading(t("settings.display"));
        let second_screen_hint = format!("{}\n\n{}", t("settings.second_screen_hint"), self.screens_text());
        let style = &mut self.settings.text_style;
        egui::Grid::new("display").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            changed |= color_row(ui, &t("settings.text_color"), &mut style.color);
            changed |= color_row(ui, &t("settings.bg_color"), &mut style.background);
            ui.label(t("settings.max_font"));
            changed |=
                ui.add(egui::Slider::new(&mut style.max_font_size, 16.0..=160.0)).on_hover_text(t("settings.max_font_hint")).changed();
            ui.end_row();
            ui.label(t("settings.text_position"));
            ui.horizontal_wrapped(|ui| {
                for (v, key) in [(VAlign::Top, "settings.top"), (VAlign::Middle, "settings.middle"), (VAlign::Bottom, "settings.bottom")] {
                    changed |= ui.selectable_value(&mut style.text_valign, v, t(key)).changed();
                }
                ui.separator();
                changed |= halign_buttons(ui, &mut style.text_halign);
            });
            ui.end_row();
            ui.label(t("settings.margin"));
            changed |= ui.add(egui::Slider::new(&mut style.margin, 0.0..=300.0)).on_hover_text(t("settings.margin_hint")).changed();
            ui.end_row();
            ui.label(t("settings.footer"));
            ui.vertical(|ui| {
                changed |= ui
                    .checkbox(&mut self.settings.show_bible_reference, t("settings.show_bible_reference"))
                    .on_hover_text(t("settings.show_bible_reference_hint"))
                    .changed();
                changed |= ui
                    .checkbox(&mut style.show_footer, t("settings.show_song_footer"))
                    .on_hover_text(t("settings.show_song_footer_hint"))
                    .changed();
            });
            ui.end_row();
            let any_footer = style.show_footer || self.settings.show_bible_reference;
            ui.label(t("settings.footer_size"));
            changed |= ui.add_enabled(any_footer, egui::Slider::new(&mut style.footer_size, 8.0..=96.0)).changed();
            ui.end_row();
            ui.label(t("settings.footer_position"));
            ui.add_enabled_ui(any_footer, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (v, key) in [
                        (FooterPosition::BelowText, "settings.footer_below"),
                        (FooterPosition::Top, "settings.footer_top"),
                        (FooterPosition::Bottom, "settings.footer_bottom"),
                    ] {
                        changed |= ui.selectable_value(&mut style.footer_position, v, t(key)).changed();
                    }
                    ui.separator();
                    changed |= halign_buttons(ui, &mut style.footer_align);
                });
            });
            ui.end_row();
            ui.label(t("settings.bible_reference"));
            ui.add_enabled_ui(self.settings.show_bible_reference, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let r = &mut self.settings.bible_reference;
                    changed |= ui.checkbox(&mut r.book, t("settings.ref_book")).changed();
                    changed |= ui.checkbox(&mut r.chapter, t("settings.ref_chapter")).changed();
                    changed |= ui.checkbox(&mut r.verse, t("settings.ref_verse")).changed();
                    changed |= ui.checkbox(&mut r.translation, t("settings.ref_translation")).changed();
                });
            });
            ui.end_row();
            ui.label(t("settings.shadow"));
            changed |= ui.checkbox(&mut style.shadow, t("settings.show_shadow")).changed();
            ui.end_row();
            ui.label(t("settings.bg_design"));
            let current = self
                .settings
                .text_background_design
                .as_ref()
                .and_then(|id| self.lib.design(id))
                .map(|d| d.name.clone())
                .unwrap_or_else(|| t("settings.none"));
            egui::ComboBox::from_id_salt("bg_design").selected_text(current).show_ui(ui, |ui| {
                if ui.selectable_label(self.settings.text_background_design.is_none(), t("settings.none")).following_focus().clicked() {
                    self.settings.text_background_design = None;
                    changed = true;
                }
                for d in &self.lib.designs {
                    if ui
                        .selectable_label(self.settings.text_background_design.as_ref() == Some(&d.id), &d.name)
                        .following_focus()
                        .clicked()
                    {
                        self.settings.text_background_design = Some(d.id.clone());
                        changed = true;
                    }
                }
            });
            ui.end_row();
            ui.label(t("settings.verses_per_slide"));
            changed |= ui.add(egui::DragValue::new(&mut self.settings.verses_per_slide).range(1..=10)).changed();
            ui.end_row();
            ui.label(t("settings.output_window"));
            changed |= ui
                .checkbox(&mut self.settings.output_always_on_top, t("settings.always_on_top"))
                .on_hover_text(t("settings.always_on_top_hint"))
                .changed();
            ui.end_row();
            ui.label("");
            changed |= ui
                .checkbox(&mut self.settings.output_on_second_screen, t("settings.second_screen"))
                .on_hover_text(&second_screen_hint)
                .changed();
            ui.end_row();
        });
        if changed && matches!(self.live, crate::model::Scene::Text(_)) {
            // the live text slide picks up the new style right away
            let (pos, blank) = (self.live_pos, self.blank);
            self.refresh_live();
            self.live_pos = pos;
            self.blank = blank;
            self.broadcast();
        }
        changed
    }

    /// Settings → Clock on the output.
    fn settings_clock(&mut self, ui: &mut egui::Ui) -> bool {
        use crate::model::{ClockPosition, ClockSize};
        let mut changed = false;
        ui.heading(t("settings.clock"));
        let c = &mut self.settings.clock;
        changed |= ui.checkbox(&mut c.show, t("settings.clock_show")).on_hover_text(t("settings.clock_show_hint")).changed();
        ui.indent("clock_plain", |ui| {
            changed |= ui.add_enabled(c.show, egui::Checkbox::new(&mut c.plain, t("settings.clock_plain"))).changed();
        });
        ui.add_enabled_ui(c.show, |ui| {
            egui::Grid::new("clock").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(t("settings.clock_opacity"));
                ui.horizontal(|ui| {
                    for o in [100u8, 80, 50] {
                        changed |= ui.radio_value(&mut c.opacity, o, format!("{o} %")).changed();
                    }
                });
                ui.end_row();
                ui.label(t("settings.clock_position"));
                ui.horizontal_wrapped(|ui| {
                    for (p, key) in [
                        (ClockPosition::Left, "settings.clock_left"),
                        (ClockPosition::BottomMiddle, "settings.clock_bottom"),
                        (ClockPosition::TopMiddle, "settings.clock_top"),
                        (ClockPosition::Right, "settings.clock_right"),
                    ] {
                        changed |= ui.radio_value(&mut c.position, p, t(key)).changed();
                    }
                });
                ui.end_row();
                ui.label(t("settings.clock_size"));
                ui.horizontal(|ui| {
                    for (s, key) in [
                        (ClockSize::Tiny, "settings.clock_small"),
                        (ClockSize::Small, "settings.clock_medium"),
                        (ClockSize::Medium, "settings.clock_large"),
                    ] {
                        changed |= ui.radio_value(&mut c.size, s, t(key)).changed();
                    }
                });
                ui.end_row();
            });
        });
        let secs = crate::clock::now_secs();
        if c.show {
            // the clock alone (as big as on a slide this wide), at its left / middle / right
            let w = ui.available_width().min(480.0);
            let plate = crate::clock::plate_size(ui.painter(), w, c, secs);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, plate.y * 1.8 + 4.0), egui::Sense::hover());
            crate::clock::draw(&ui.painter_at(rect), rect, w, c, secs);
            ui.ctx().request_repaint_after(crate::clock::repaint_in(c, secs));
        }
        let dots = crate::clock::encode(secs);
        let names: Vec<String> = dots.iter().map(|d| t(crate::clock::COLOR_KEYS[*d])).collect();
        let from = crate::clock::decode(dots);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("settings.clock_now"));
            for d in dots {
                color_dot(ui, crate::clock::COLORS[d]);
            }
            ui.label(tf(
                "settings.clock_now_value",
                &[
                    ("colors", &names.join(", ")),
                    ("from", &crate::clock::face_time(from)),
                    ("to", &crate::clock::face_time(from + 11 * 60)),
                    ("time", &crate::clock::plain_time(secs)),
                ],
            ));
        });
        egui::CollapsingHeader::new(t("settings.clock_howto")).id_salt("clock_howto").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, (color, key)) in crate::clock::COLORS.iter().zip(crate::clock::COLOR_KEYS).enumerate() {
                    color_dot(ui, *color);
                    ui.label(format!("{} = {i}   ", t(key)));
                }
            });
            ui.label(t("settings.clock_howto_text"));
        });
        changed
    }

    fn settings_network(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("settings.network"));
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut self.settings.network_enabled, t("settings.network_enabled")).changed();
            ui.label(t("settings.port"));
            changed |= ui.add(egui::DragValue::new(&mut self.settings.network_port).range(1024..=65535)).changed();
        });
        if changed {
            self.save_settings();
            ui.weak(t("settings.restart"));
        }
        ui.weak(t("settings.network_hint"));
        if ui.button(t("output.start_client")).on_hover_text(t("output.start_client_hint")).clicked() {
            self.start_local_client();
        }
        match &self.server {
            Some(s) if s.error.is_some() => {
                ui.colored_label(super::LIVE_COLOR, tf("net.error", &[("err", s.error.as_deref().unwrap_or(""))]));
            }
            Some(s) => {
                let clients = s.clients();
                egui::Grid::new("clients").striped(true).num_columns(3).show(ui, |ui| {
                    ui.label(RichText::new(t("settings.client_name")).strong());
                    ui.label(RichText::new("id").strong());
                    ui.label(RichText::new(t("settings.client_addr")).strong());
                    ui.end_row();
                    for c in clients {
                        ui.label(&c.display_name);
                        ui.label(&c.id);
                        ui.label(c.addr.to_string());
                        ui.end_row();
                    }
                });
            }
            None => {
                ui.weak(t("settings.network_off"));
            }
        }
    }

    fn settings_marks(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.heading(t("settings.marks"));
        ui.weak(t("settings.marks_hint"));
        changed |= ui.checkbox(&mut self.settings.number_keys_jump_to_verse, t("settings.number_keys")).changed();
        let mut remove = None;
        egui::Grid::new("marks").striped(true).num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new(t("settings.mark_code")).strong());
            ui.label(RichText::new(t("settings.mark_name")).strong());
            ui.label(RichText::new(t("settings.mark_key")).strong());
            ui.label("");
            ui.end_row();
            for (i, m) in self.settings.marks.iter_mut().enumerate() {
                ui.label(&m.code);
                if m.builtin {
                    ui.label(m.display_name());
                } else {
                    changed |= ui.text_edit_singleline(&mut m.name).changed();
                }
                ui.horizontal(|ui| {
                    let waiting = self.capture == Some(Capture::Mark(i));
                    let label =
                        if waiting { t("settings.press_key") } else { m.key.map(|k| k.to_string()).unwrap_or_else(|| "—".into()) };
                    if ui.button(label).on_hover_text(t("settings.click_to_rebind")).clicked() {
                        self.capture = Some(Capture::Mark(i));
                    }
                    if m.key.is_some() && ui.small_button("✖").on_hover_text(t("settings.unbind")).clicked() {
                        m.key = None;
                        changed = true;
                    }
                });
                if !m.builtin && ui.small_button("✖").clicked() {
                    remove = Some(i);
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            self.settings.marks.remove(i);
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.label(t("settings.new_mark"));
            ui.add(egui::TextEdit::singleline(&mut self.new_mark.0).hint_text(t("settings.mark_code")).desired_width(60.0));
            ui.add(egui::TextEdit::singleline(&mut self.new_mark.1).hint_text(t("settings.mark_name")).desired_width(160.0));
            let code: String = self.new_mark.0.trim().to_uppercase().chars().filter(|c| c.is_alphanumeric()).collect();
            let code_ok = !code.is_empty() && !code.chars().any(|c| c.is_ascii_digit()) && self.settings.mark(&code).is_none();
            if ui
                .add_enabled(code_ok && !self.new_mark.1.trim().is_empty(), egui::Button::new((super::plus_icon(), t("settings.add"))))
                .clicked()
            {
                self.settings.marks.push(SlideMark { code, name: self.new_mark.1.trim().to_string(), key: None, builtin: false });
                self.new_mark = Default::default();
                changed = true;
            }
        });
        ui.weak(t("settings.mark_code_hint"));
        changed
    }

    /// Settings › Advanced: the transparent output, the desktop's keys, the MCP server.
    fn settings_advanced(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.heading(t("settings.advanced"));
        egui::Grid::new("advanced").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(t("settings.output_window"));
            let r =
                ui.checkbox(&mut self.settings.output_transparent, t("settings.transparent")).on_hover_text(t("settings.transparent_hint"));
            changed |= r.changed();
            ui.end_row();
            if self.settings.output_transparent != self.transparent_windows {
                ui.label("");
                ui.weak(t("settings.restart"));
                ui.end_row();
            }
            ui.label("");
            changed |= ui
                .checkbox(&mut self.settings.guard_desktop_keys, t("settings.guard_keys"))
                .on_hover_text(t("settings.guard_keys_hint"))
                .changed();
            ui.end_row();
            ui.label(t("settings.mcp"));
            ui.horizontal(|ui| {
                changed |=
                    ui.checkbox(&mut self.settings.mcp_enabled, t("settings.mcp_enabled")).on_hover_text(t("settings.mcp_hint")).changed();
                ui.label(t("settings.port"));
                let r = ui.add(egui::DragValue::new(&mut self.settings.mcp_port).range(1024..=65535));
                if r.changed() {
                    // a new port is tried again
                    self.mcp_error = None;
                    changed = true;
                }
            });
            ui.end_row();
            ui.label("");
            ui.vertical(|ui| {
                match (&self.mcp, &self.mcp_error) {
                    (_, Some(e)) => {
                        ui.colored_label(super::LIVE_COLOR, tf("settings.mcp_error", &[("err", e)]));
                    }
                    (Some(s), None) => {
                        let url = format!("http://127.0.0.1:{}/mcp", s.port);
                        ui.label(tf("settings.mcp_running", &[("url", &url)]));
                        let cmd = format!("claude mcp add --transport http oh-presenter {url}");
                        ui.horizontal(|ui| {
                            ui.code(&cmd);
                            if ui.small_button("📋").on_hover_text(t("settings.copy")).clicked() {
                                ui.ctx().copy_text(cmd.clone());
                            }
                        });
                    }
                    (None, None) => {
                        ui.weak(t("settings.mcp_off"));
                    }
                }
                ui.weak(t("settings.mcp_cli_hint"));
            });
            ui.end_row();
        });
        changed
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.heading(t("settings.shortcuts"));
            if ui.button(t("settings.reset_shortcuts")).clicked() {
                self.settings.shortcuts = Shortcuts::default();
                changed = true;
            }
        });
        ui.weak(t("settings.shortcuts_hint"));
        ui.label(t("settings.slide_keys_in_item"));
        ui.weak(t("settings.shortcuts_output"));
        egui::Grid::new("shortcuts").striped(true).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for a in Action::ALL {
                ui.label(t(&a.label_key()));
                ui.horizontal(|ui| {
                    let list = self.settings.shortcuts.bindings(*a);
                    for (j, b) in list.iter().enumerate() {
                        let conflict = !self.settings.shortcuts.conflicts(b, *a).is_empty();
                        let mut text = RichText::new(format!("{b}  ✖"));
                        if conflict {
                            text = text.color(egui::Color32::from_rgb(230, 120, 60));
                        }
                        if ui
                            .small_button(text)
                            .on_hover_text(if conflict { t("settings.conflict_short") } else { t("settings.unbind") })
                            .clicked()
                        {
                            let mut l = list.clone();
                            l.remove(j);
                            self.settings.shortcuts.map.insert(*a, l);
                            changed = true;
                        }
                    }
                    let waiting = self.capture == Some(Capture::Action(*a));
                    if ui
                        .small_button(if waiting { egui::RichText::new(t("settings.press_key")) } else { super::plus_icon() })
                        .on_hover_text(t("settings.add_binding"))
                        .clicked()
                    {
                        self.capture = Some(Capture::Action(*a));
                    }
                    if self.settings.shortcuts.bindings(*a) != a.defaults()
                        && ui.small_button("↺").on_hover_text(t("settings.reset_one")).clicked()
                    {
                        self.settings.shortcuts.map.insert(*a, a.defaults());
                        changed = true;
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new(t("settings.fixed_keys")).strong());
        egui::Grid::new("fixed_keys").striped(true).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for (keys, key) in FIXED_KEYS {
                ui.label(keys);
                ui.label(t(key));
                ui.end_row();
            }
        });
        ui.weak(t("settings.designer_keys"));
        changed
    }
}
