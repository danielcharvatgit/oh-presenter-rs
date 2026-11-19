//! The Settings tab, as in the program: a button per section on the left, the chosen
//! section in the middle, the notes about the data below across the whole width.

use crate::app::WebApp;
use crate::i18n::{t, tf};
use crate::model::*;
use crate::shortcuts::{Action, KeyBinding};
use crate::ui::{ADD, color_row, follow_focus};
use eframe::egui::{self, Color32, RichText};

/// The sections of the Settings tab (the buttons on its left).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    General,
    TextSlides,
    Alerts,
    Bible,
    /// Slide marks and keyboard shortcuts.
    Marks,
}

impl SettingsSection {
    /// In the order of the buttons.
    pub const ALL: [SettingsSection; 5] =
        [SettingsSection::General, SettingsSection::TextSlides, SettingsSection::Alerts, SettingsSection::Bible, SettingsSection::Marks];

    /// Translation key of the section's button.
    pub fn label_key(self) -> &'static str {
        match self {
            SettingsSection::General => "settings.general",
            SettingsSection::TextSlides => "settings.text_slides",
            SettingsSection::Alerts => "settings.alerts",
            SettingsSection::Bible => "settings.bible",
            SettingsSection::Marks => "settings.marks_shortcuts",
        }
    }

    /// The section's name in the tools (`show-tab tab=settings section=…`).
    pub fn command_name(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::TextSlides => "text-slides",
            SettingsSection::Alerts => "alerts",
            SettingsSection::Bible => "bible",
            SettingsSection::Marks => "marks",
        }
    }

    pub fn from_command_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.command_name() == name)
    }
}

/// Keys that cannot be changed, listed under the shortcuts (Settings › Slide marks &
/// keyboard shortcuts): the keys and the translation key of what they do.
pub const FIXED_KEYS: [(&str, &str); 6] = [
    ("Tab, Shift+Tab", "settings.fixed_tab"),
    ("Enter", "settings.fixed_enter"),
    ("Esc", "settings.fixed_esc"),
    ("1 – 9", "settings.fixed_digits"),
    ("a – z, 0 – 9", "settings.fixed_type_list"),
    ("Ctrl+C, Ctrl+V, Ctrl+X, Ctrl+A", "settings.fixed_text"),
];

impl WebApp {
    pub fn settings_tab(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("settings_data").resizable(true).default_size(110.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("settings_data").auto_shrink([false, false]).show(ui, |ui| {
                ui.heading(t("settings.data"));
                ui.label(t("settings.data_hint"));
                ui.label(t("settings.webmcp_hint"));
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
                // as high as its (wrapped) label needs
                let text_h = egui::WidgetText::from(label.as_str())
                    .into_galley(ui, Some(egui::TextWrapMode::Wrap), width - 2.0 * padding.x, egui::TextStyle::Button)
                    .size()
                    .y;
                let height = (text_h + 2.0 * padding.y + 6.0).max(28.0);
                let button = egui::Button::new(label).selected(self.settings_section == section).stroke(border);
                if ui.add_sized([width, height], button).clicked() {
                    self.settings_section = section;
                }
            }
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            // every section scrolls on its own (and keeps its place)
            let id = format!("settings_{}", self.settings_section.command_name());
            egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(900.0);
                match self.settings_section {
                    SettingsSection::General => self.settings_general(ui),
                    SettingsSection::TextSlides => self.settings_text_slides(ui),
                    SettingsSection::Alerts => self.settings_alerts(ui),
                    SettingsSection::Bible => self.settings_bible(ui),
                    SettingsSection::Marks => self.settings_shortcuts(ui),
                }
            });
        });
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut s = self.settings.clone();
        ui.heading(t("settings.general"));
        egui::Grid::new("general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(t("settings.language"));
            let shown = crate::i18n::LANGUAGES
                .iter()
                .find(|(c, _)| *c == s.language)
                .map(|(_, n)| n.to_string())
                .unwrap_or_else(|| t("settings.browser_language"));
            egui::ComboBox::from_id_salt("lang").selected_text(shown).show_ui(ui, |ui| {
                follow_focus(&ui.selectable_value(&mut s.language, String::new(), t("settings.browser_language")));
                for (code, name) in crate::i18n::LANGUAGES {
                    follow_focus(&ui.selectable_value(&mut s.language, code.to_string(), *name));
                }
            });
            ui.end_row();
            ui.label(t("settings.theme"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.dark_mode, true, t("settings.dark"));
                ui.selectable_value(&mut s.dark_mode, false, t("settings.light"));
            });
            ui.end_row();
            ui.label(t("service.live_mode"));
            ui.checkbox(&mut s.live_follows_selection, t("service.live_mode_hint"));
            ui.end_row();
            ui.label(t("settings.number_keys"));
            ui.checkbox(&mut s.number_keys_jump_to_verse, t("settings.number_keys_hint"));
            ui.end_row();
        });
        self.apply_settings(s, &ctx);
    }

    fn settings_text_slides(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut s = self.settings.clone();
        ui.heading(t("settings.text_slides"));
        egui::Grid::new("display").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            let st = &mut s.text_style;
            color_row(ui, &t("settings.text_color"), &mut st.color);
            color_row(ui, &t("settings.bg_color"), &mut st.background);
            ui.label(t("settings.max_font"));
            ui.add(egui::Slider::new(&mut st.max_font_size, 16.0..=160.0));
            ui.end_row();
            ui.label(t("settings.text_position"));
            ui.horizontal_wrapped(|ui| {
                for (v, key) in [(VAlign::Top, "settings.top"), (VAlign::Middle, "settings.middle"), (VAlign::Bottom, "settings.bottom")] {
                    ui.selectable_value(&mut st.text_valign, v, t(key));
                }
                ui.separator();
                for (v, key) in [(HAlign::Left, "settings.left"), (HAlign::Center, "settings.center"), (HAlign::Right, "settings.right")] {
                    ui.selectable_value(&mut st.text_halign, v, t(key));
                }
            });
            ui.end_row();
            ui.label(t("settings.margin"));
            ui.add(egui::Slider::new(&mut st.margin, 0.0..=300.0));
            ui.end_row();
            ui.label(t("settings.footer"));
            ui.vertical(|ui| {
                ui.checkbox(&mut s.show_bible_reference, t("settings.show_bible_reference"))
                    .on_hover_text(t("settings.show_bible_reference_hint"));
                ui.checkbox(&mut s.text_style.show_footer, t("settings.show_song_footer"))
                    .on_hover_text(t("settings.show_song_footer_hint"));
            });
            ui.end_row();
            let any = s.show_bible_reference || s.text_style.show_footer;
            let st = &mut s.text_style;
            ui.label(t("settings.footer_size"));
            ui.add_enabled(any, egui::Slider::new(&mut st.footer_size, 8.0..=96.0));
            ui.end_row();
            ui.label(t("settings.footer_position"));
            ui.add_enabled_ui(any, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (v, key) in [
                        (FooterPosition::BelowText, "settings.footer_below"),
                        (FooterPosition::Top, "settings.footer_top"),
                        (FooterPosition::Bottom, "settings.footer_bottom"),
                    ] {
                        ui.selectable_value(&mut st.footer_position, v, t(key));
                    }
                });
            });
            ui.end_row();
            ui.label(t("settings.bible_reference"));
            ui.add_enabled_ui(s.show_bible_reference, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let r = &mut s.bible_reference;
                    ui.checkbox(&mut r.book, t("settings.ref_book"));
                    ui.checkbox(&mut r.chapter, t("settings.ref_chapter"));
                    ui.checkbox(&mut r.verse, t("settings.ref_verse"));
                    ui.checkbox(&mut r.translation, t("settings.ref_translation"));
                });
            });
            ui.end_row();
            ui.label(t("settings.shadow"));
            ui.checkbox(&mut s.text_style.shadow, t("settings.show_shadow"));
            ui.end_row();
            ui.label(t("settings.verses_per_slide"));
            ui.add(egui::DragValue::new(&mut s.verses_per_slide).range(1..=10));
            ui.end_row();
        });
        self.apply_settings(s, &ctx);
    }

    fn settings_alerts(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut s = self.settings.clone();
        ui.heading(t("settings.alerts"));
        egui::Grid::new("alerts").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            let a = &mut s.alert_style;
            ui.label(t("settings.alert_size"));
            ui.add(egui::Slider::new(&mut a.font_size, 16.0..=120.0));
            ui.end_row();
            ui.label(t("settings.alert_speed"));
            ui.add(egui::Slider::new(&mut a.speed, 40.0..=800.0));
            ui.end_row();
            ui.label(t("settings.alert_timeout"));
            ui.add(egui::Slider::new(&mut a.timeout, 0.0..=120.0)).on_hover_text(t("settings.alert_timeout_hint"));
            ui.end_row();
            color_row(ui, &t("settings.alert_color"), &mut a.color);
            color_row(ui, &t("settings.alert_background"), &mut a.background);
        });
        self.apply_settings(s, &ctx);
    }

    /// Settings › Bible: the import (as in the Bible tab) and the bibles of this browser.
    fn settings_bible(&mut self, ui: &mut egui::Ui) {
        ui.heading(t("settings.bible"));
        if ui.button((RichText::new("➕").color(ADD), t("settings.bible_import"))).on_hover_text(t("bible.import_hint")).clicked() {
            self.choose_file(crate::app::Purpose::Bible);
        }
        if self.bibles.is_empty() {
            ui.weak(t("bible.no_bibles"));
        }
        for m in &self.bibles {
            ui.label(format!("{} ({})", m.name, m.abbrev));
        }
    }

    /// Settings › Slide marks & keyboard shortcuts: the keys of the actions (they can be
    /// changed), the marks of song parts and the fixed keys.
    fn settings_shortcuts(&mut self, ui: &mut egui::Ui) {
        if let Some(a) = self.capture {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.capture = None;
            } else if let Some(b) = crate::shortcuts::capture_key(ui.ctx()) {
                if b.reserved() {
                    self.notify(tf("settings.reserved_key", &[("key", &b.to_string())]));
                } else {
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
                self.capture = None;
                ui.ctx().input_mut(|i| i.events.clear());
            }
        }
        ui.horizontal(|ui| {
            ui.heading(t("settings.shortcuts"));
            if ui.button(t("settings.reset_shortcuts")).clicked() {
                self.settings.shortcuts = Default::default();
            }
        });
        ui.weak(t("settings.shortcuts_hint"));
        ui.label(t("settings.slide_keys_in_item"));
        egui::Grid::new("shortcuts").striped(true).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            for a in Action::ALL {
                ui.label(t(&a.label_key()));
                ui.horizontal(|ui| {
                    let list = self.settings.shortcuts.bindings(*a);
                    for (j, b) in list.iter().enumerate() {
                        let conflict = !self.settings.shortcuts.conflicts(b, *a).is_empty();
                        let mut text = RichText::new(format!("{b}  ✖"));
                        if conflict {
                            text = text.color(Color32::from_rgb(230, 120, 60));
                        }
                        if ui
                            .small_button(text)
                            .on_hover_text(if conflict { t("settings.conflict_short") } else { t("settings.unbind") })
                            .clicked()
                        {
                            let mut l = list.clone();
                            l.remove(j);
                            self.settings.shortcuts.map.insert(*a, l);
                        }
                    }
                    let waiting = self.capture == Some(*a);
                    if ui
                        .small_button(if waiting { t("settings.press_key") } else { "➕".into() })
                        .on_hover_text(t("settings.add_binding"))
                        .clicked()
                    {
                        self.capture = Some(*a);
                    }
                    if self.settings.shortcuts.bindings(*a) != a.defaults()
                        && ui.small_button("↺").on_hover_text(t("settings.reset_one")).clicked()
                    {
                        self.settings.shortcuts.map.insert(*a, a.defaults());
                    }
                });
                ui.end_row();
            }
            // the fixed keys of the slides
            ui.label(t("settings.mark_keys"));
            let marks: Vec<String> =
                crate::app::MARKS.iter().map(|(c, k)| format!("{} {}", KeyBinding::plain(*k), t(&format!("mark.{c}")))).collect();
            ui.label(format!("{} · 1–9 {}", marks.join(" · "), t("settings.verse_numbers")));
            ui.end_row();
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
    }
}
