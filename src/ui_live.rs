//! File > Connect with Claude: the switch, what may be done, and how to tell Claude's
//! application (see [`crate::live`]).

use egui::RichText;

use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::live::{setup, Live};
use crate::theme::pal;

impl Live {
    /// The window; `edits`: whether changes are allowed. What the person switched is told
    /// back: on or off, and the changes.
    pub fn window(&mut self, ctx: &egui::Context, edits: bool) -> Option<(bool, bool)> {
        if !self.open {
            self.setup = None;
            return None;
        }
        let exe = setup::exe();
        let found = *self.setup.get_or_insert_with(|| setup::look(&setup::folders(), &exe));
        let (mut open, mut on, mut may) = (true, self.on(), edits);
        egui::Window::new(icons::labelled(Icon::Link, tr("Connect with Claude", "Connect with Claude"))).id(egui::Id::new("live")).open(&mut open).default_width(400.0).resizable(true).show(ctx, |ui| {
            let small = |ui: &mut egui::Ui, t: &str| { ui.label(RichText::new(t).small().color(pal().text_dim)); };
            small(ui, tr("Your own Claude looks at the map you have open and helps you as you work: what you did, the errors that came up, your OpenAgus window. It only looks when you ask it something. It needs Claude's application for the computer, with your own account", "Your own Claude looks at the map you have open and helps you as you work: what you did, the errors that came up, your OpenAgus window. It only looks when you ask it something. It needs Claude's application for the computer, with your own account"));
            ui.add_space(6.0);
            crate::ui::check(ui, &mut on, tr("Let Claude see this map while OpenAgus is open", "Let Claude see this map while OpenAgus is open"));
            ui.add_enabled_ui(on, |ui| {
                crate::ui::check(ui, &mut may, tr("Let it make changes too", "Let it make changes too")).on_hover_text(tr("Each change is a step of yours to undo with Ctrl+Z. It cannot save, open other maps or delete files", "Each change is a step of yours to undo with Ctrl+Z. It cannot save, open other maps or delete files"));
            });
            if let Some(e) = &self.error {
                ui.colored_label(pal().error, e);
            }
            ui.separator();
            ui.label(RichText::new(tr("Tell Claude's application (once)", "Tell Claude's application (once)")).strong());
            match found {
                setup::Found::NoClaude => {
                    ui.label(tr("Claude's application was not found on this computer. Install it, open it once and come back here", "Claude's application was not found on this computer. Install it, open it once and come back here"));
                    if ui.button(tr("Look again", "Look again")).clicked() {
                        self.setup = None;
                    }
                }
                setup::Found::Ready => {
                    ui.horizontal(|ui| {
                        ui.label(icons::labelled(Icon::Check, tr("Claude knows this OpenAgus", "Claude knows this OpenAgus")));
                        if ui.small_button(tr("Take it away", "Take it away")).clicked() {
                            self.note = Some(setup::remove(&setup::folders()).map(|_| tr("Done. Close Claude completely and open it again", "Done. Close Claude completely and open it again").to_string()));
                            self.setup = None;
                        }
                    });
                }
                setup::Found::Unknown | setup::Found::Elsewhere => {
                    if found == setup::Found::Elsewhere {
                        ui.label(tr("Claude knows an OpenAgus in another folder", "Claude knows an OpenAgus in another folder"));
                    }
                    small(ui, tr("Close Claude completely first. A copy of its settings is kept", "Close Claude completely first. A copy of its settings is kept"));
                    if ui.button(icons::labelled(Icon::Link, tr("Add OpenAgus to Claude", "Add OpenAgus to Claude"))).clicked() {
                        self.note = Some(setup::add(&setup::folders(), &exe).map(|_| tr("Done. Open Claude and ask it: \"look at my OpenAgus map\"", "Done. Open Claude and ask it: \"look at my OpenAgus map\"").to_string()));
                        self.setup = None;
                    }
                }
            }
            match &self.note {
                Some(Ok(t)) => { ui.label(RichText::new(t).color(pal().text_strong)); }
                Some(Err(e)) => { ui.colored_label(pal().error, e); }
                None => {}
            }
            if ui.link(tr("I use Claude Code: copy its command", "I use Claude Code: copy its command")).clicked() {
                ui.ctx().copy_text(setup::for_code(&exe));
                self.note = Some(Ok(tr("Copied: paste it in a terminal", "Copied: paste it in a terminal").into()));
            }
            ui.separator();
            if let Some((at, name, _)) = self.done.front() {
                ui.label(format!("{} {name} ({} s)", tr("Last thing Claude asked for:", "Last thing Claude asked for:"), at.elapsed().as_secs()));
                egui::CollapsingHeader::new(tr("All it asked for", "All it asked for")).show(ui, |ui| {
                    for (at, name, ok) in &self.done {
                        ui.label(RichText::new(format!("{} {name} · {} s", if *ok { "✔" } else { "✖" }, at.elapsed().as_secs())).small());
                    }
                });
            } else if self.on() {
                small(ui, tr("On: waiting for Claude", "On: waiting for Claude"));
            }
            small(ui, tr("What it looks at (the map's data, the picture of this window, the log with the names of your folders) goes to Claude with your message. Only programs of this computer can connect", "What it looks at (the map's data, the picture of this window, the log with the names of your folders) goes to Claude with your message. Only programs of this computer can connect"));
        });
        self.open = open;
        ((on, may) != (self.on(), edits)).then_some((on, may && on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window, to look at (LOOK_OUT).
    #[test]
    #[ignore]
    fn live_window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut w = Live::default();
        w.open = true;
        for n in ["render", "screen", "now"] {
            w.finished(n, true);
        }
        crate::editor::look_tests::look_ui(&format!("{out}/live.png"), 760, 640, |ctx| {
            w.setup = Some(setup::Found::Unknown);
            w.window(ctx, false);
        });
    }
}
