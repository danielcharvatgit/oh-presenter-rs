//! The output window (the projector): showing it, placing it on a screen, full screen.

use super::*;

impl App {
    // -----------------------------------------------------------------------
    // Output window

    /// Shows the output window. Presenting keys pressed while it has focus work there too.
    /// The output (projector) window. It is a *deferred* viewport: it is repainted only
    /// when its slide changes or it gets input itself, not on every frame of the main
    /// window. (As an immediate viewport it was painted inside every main frame, and
    /// each paint waited for that window's vsync, so with two windows — on two screens
    /// — every frame waited twice and the whole program crawled.)
    pub(super) fn show_output(&mut self, ctx: &egui::Context) {
        let opening = self.output_open && !self.output_was_open;
        self.output_was_open = self.output_open;
        if !self.output_open {
            return;
        }
        if opening {
            // a projector may have been plugged in or out since the screens were looked at;
            // also a windowed output (F5) opens on the output's screen
            self.refresh_output_monitor();
        }
        let scene = self.output_scene();
        let enabled: Vec<Action> = Action::ALL.iter().copied().filter(|a| self.output_action_enabled(*a)).collect();
        let mut save = false;
        let mut lost = false;
        let escape;
        let (actions, jump, fullscreen, close) = {
            let mut o = self.output.lock().unwrap_or_else(|e| e.into_inner());
            if opening {
                // a new window: mark it for Peek on its first frame
                o.peek_marked = None;
                o.placing = Some(Placing::new(self.output_fullscreen));
                o.on_screen = None;
            }
            o.target = self.output_monitor.and_then(|i| self.monitors.get(i).cloned().map(|m| (i, m)));
            o.monitors.clone_from(&self.monitors);
            if o.scene != scene {
                o.scene = scene;
                ctx.request_repaint_of(output_id());
            }
            let alert = self.alert.as_ref().map(|(a, _)| a);
            if o.alert.as_ref().map(|(a, _)| a) != alert {
                o.alert = alert.map(|a| (a.clone(), Instant::now()));
                ctx.request_repaint_of(output_id());
            }
            if o.clock != self.settings.clock {
                o.clock = self.settings.clock;
                ctx.request_repaint_of(output_id());
            }
            o.keys_enabled = self.capture.is_none() && self.dialog.is_none() && !self.file_busy();
            o.guard_fullscreen = self.output_on_other_screen();
            // a window (not full screen) shows the pointer, so it can be moved and resized
            o.hide_cursor = self.settings.output_always_on_top && self.output_fullscreen;
            o.shortcuts = self.settings.shortcuts.clone();
            o.enabled = enabled;
            o.mark_keys = self.mark_keys();
            // remember the screen the output was shown on (it opens there next time)
            if let Some(i) = o.on_screen
                && Some(i) != self.main_monitor
                && let Some(m) = self.monitors.get(i)
                && self.settings.output_screen.as_ref() != Some(&crate::screens::ScreenId::of(m))
            {
                self.settings.output_screen = Some(crate::screens::ScreenId::of(m));
                // saved below, once the output's state is let go
                save = true;
            }
            if std::mem::take(&mut o.lost_fullscreen) {
                lost = true;
            }
            escape = std::mem::take(&mut o.escape);
            (std::mem::take(&mut o.actions), o.jump.take(), o.fullscreen.take(), std::mem::take(&mut o.close))
        };
        if lost {
            self.warn_desktop_took_output(ctx);
        }
        if save {
            self.save_settings();
        }
        let shared = self.output.clone();
        let title = t("output.title");
        let builder = self.output_viewport(&title);
        // `--cli`: the program's own window is the output, drawn by `frame`
        if !self.cli {
            ctx.show_viewport_deferred(output_id(), builder, move |ui, _class| {
                let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                output_frame(ui, &mut guard, &title, false);
            });
        }
        self.handle_actions(actions, ctx);
        if let Some((code, n)) = jump {
            self.jump_to_mark(&code, n);
        }
        match fullscreen {
            // double click on a window: full screen
            Some(true) if !self.output_fullscreen => {
                self.output_fullscreen = true;
                self.send_output_fullscreen(ctx);
            }
            // double click or Esc on the full screen output: out of it (asked first when
            // it is on another screen)
            Some(_) if self.output_fullscreen => self.request_output_change(OutputChange::Windowed, ctx),
            _ => {}
        }
        if escape {
            match self.dialog {
                // Esc in the output window answers the question about it: Cancel (the output
                // window often keeps the keyboard: Wayland does not let the main window take it)
                Some(Dialog::LeaveOutput(_)) => {
                    self.dialog = None;
                    ctx.request_repaint();
                }
                // Esc on the full screen output: out of it (asked first on another screen)
                None if self.output_fullscreen => self.request_output_change(OutputChange::Windowed, ctx),
                _ => {}
            }
        }
        if close {
            // a child window stays open as long as it is shown: not closing = cancelled
            self.request_output_change(OutputChange::CloseButton, ctx);
        }
    }

    /// The desktop took the output out of full screen (it was put back): tells the operator.
    pub(super) fn warn_desktop_took_output(&mut self, ctx: &egui::Context) {
        self.notify(t("output.fullscreen_restored"));
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    /// The output window: created as an ordinary window, then put on its screen (see
    /// [`Placing`]); transparent when the program's windows are (eframe's wgpu renderer does
    /// not make child windows like the first one by itself).
    pub fn output_viewport(&self, title: &str) -> egui::ViewportBuilder {
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([960.0, 540.0])
            .with_transparent(self.transparent_windows)
            .with_window_level(if self.settings.output_always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal })
    }

    /// The output window is full screen on another screen than the program's, where the
    /// operator does not see it.
    pub fn output_on_other_screen(&self) -> bool {
        self.output_open && self.output_fullscreen && self.output_monitor.is_some() && self.output_monitor != self.main_monitor
    }

    /// Leaves full screen / closes the output window; while it is full screen on another
    /// screen, a dialog in the main window asks first (a stray key on the projector window
    /// must not show the desktop to everybody).
    pub fn request_output_change(&mut self, change: OutputChange, ctx: &egui::Context) {
        if !self.output_on_other_screen() {
            return self.apply_output_change(change, ctx);
        }
        if self.dialog.is_none() {
            self.dialog = Some(Dialog::LeaveOutput(change));
            // the question is in the main window: bring it to the front
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }

    pub fn apply_output_change(&mut self, change: OutputChange, ctx: &egui::Context) {
        match change {
            OutputChange::Windowed => {
                self.output_fullscreen = false;
                self.send_output_fullscreen(ctx);
            }
            OutputChange::Close => self.output_open = false,
            OutputChange::CloseButton => {
                self.output_open = false;
                self.output_fullscreen = false;
            }
        }
    }

    /// Applies `output_fullscreen` to the output window: full screen on the output's screen
    /// when there is one, else on the screen the window is on (done step by step by the
    /// output window itself, see [`Placing`]).
    pub(super) fn send_output_fullscreen(&mut self, ctx: &egui::Context) {
        if self.output_fullscreen {
            // a projector may have been plugged in or out since the start
            self.refresh_output_monitor();
        }
        let mut o = self.output.lock().unwrap_or_else(|e| e.into_inner());
        o.target = self.output_monitor.and_then(|i| self.monitors.get(i).cloned().map(|m| (i, m)));
        o.monitors.clone_from(&self.monitors);
        o.placing = Some(Placing { next_at: Instant::now(), ..Placing::new(self.output_fullscreen) });
        drop(o);
        ctx.request_repaint_of(output_id());
    }
}
