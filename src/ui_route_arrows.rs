//! "Arrows of the route": for which lines, arrows over the road or signs beside it, and put
//! or taken away all at once (see [`crate::route_arrows`]).

use std::collections::BTreeSet;

use egui::RichText;

use crate::assets::Assets;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::route_arrows::{self as arrows, Ask, Made};
use crate::theme::pal;
use crate::ui::check;

#[derive(Default)]
pub struct RouteArrowsUi {
    pub open: bool,
    off: BTreeSet<String>,
    /// Those of the AI's lines asked for (they are off by themselves).
    on: BTreeSet<String>,
    no_arrows: bool,
    signs: bool,
    straight: bool,
    made: Option<Result<Made, String>>,
    gone: Option<usize>,
    /// The turns being looked for, and what for.
    finding: Option<(std::sync::mpsc::Receiver<Vec<arrows::Turn>>, Ask, std::path::PathBuf)>,
    pub news: Vec<String>,
}

impl RouteArrowsUi {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        (self.made, self.gone) = (None, None);
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, mut assets: Option<&mut Assets>) {
        use std::sync::mpsc::TryRecvError;
        // (another map was opened)
        if self.finding.as_ref().is_some_and(|f| ed.doc.as_ref().is_none_or(|d| d.dir != f.2)) { self.finding = None }
        match self.finding.as_ref().map(|f| f.0.try_recv()) {
            Some(Ok(found)) if let Some(a) = assets.as_mut() => {
                let (_, ask, _) = self.finding.take().unwrap();
                let r = arrows::place(ed, a, &ask, found);
                if let Ok(m) = &r { self.news = m.files.clone() }
                // (else they would be there unseen)
                ed.show_technical |= ask.arrows;
                (self.made, self.gone) = (Some(r.map_err(|e| format!("{e:#}"))), None);
            }
            Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(std::time::Duration::from_millis(60)),
            Some(_) => self.finding = None,
            None => {}
        }
        if !self.open { return }
        let mut open = true;
        let (mut go, mut clear) = (false, false);
        // (a line that is driven, and those only the AI drives)
        let lines: Vec<(String, bool)> = ed.doc.as_ref().map(|d| d.timetable.lines.iter().map(|l| (l.name.clone(), l.user_allowed)).collect()).unwrap_or_default();
        let chosen: BTreeSet<String> = lines.iter().filter(|(n, yours)| if *yours { !self.off.contains(n) } else { self.on.contains(n) }).map(|l| l.0.clone()).collect();
        let there = ed.doc.as_ref().map_or(0, |d| arrows::there(d).len());
        egui::Window::new(icons::labelled(Icon::Signpost, tr("Arrows of the route", "Arrows of the route"))).id(egui::Id::new("route arrows window")).open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label(RichText::new(tr("They show the way at every turn of the line, with its number. They are found from its trips.", "They show the way at every turn of the line, with its number. They are found from its trips.")).color(pal().text_dim));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("1. Which lines", "1. Which lines")).strong());
            if lines.is_empty() {
                ui.colored_label(pal().warn, tr("The map has no lines yet: make one in Transit > Lines and timetable", "The map has no lines yet: make one in Transit > Lines and timetable"));
            }
            egui::ScrollArea::vertical().max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
                for (n, yours) in &lines {
                    let mut on = chosen.contains(n);
                    ui.horizontal(|ui| {
                        if check(ui, &mut on, n.as_str()).changed() {
                            let (set, add) = if *yours { (&mut self.off, !on) } else { (&mut self.on, on) };
                            if add { set.insert(n.clone()); } else { set.remove(n); }
                        }
                        if !yours { ui.label(RichText::new(tr("only the AI drives it", "only the AI drives it")).small().color(pal().text_dim)); }
                    });
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("2. What is put", "2. What is put")).strong());
            let mut a = !self.no_arrows;
            if check(ui, &mut a, tr("Yellow arrows over the road", "Yellow arrows over the road")).changed() { self.no_arrows = !a }
            ui.label(RichText::new(tr("In openOMSI they are seen with Options > Map-placed route arrows on. In OMSI 2, with its arrows on.", "In openOMSI they are seen with Options > Map-placed route arrows on. In OMSI 2, with its arrows on.")).small().color(pal().text_dim));
            check(ui, &mut self.signs, tr("Green signs beside the road, before each turn", "Green signs beside the road, before each turn"));
            ui.label(RichText::new(tr("They are always seen, by everybody. Their words can be changed like any other sign's.", "They are always seen, by everybody. Their words can be changed like any other sign's.")).small().color(pal().text_dim));
            check(ui, &mut self.straight, tr("Also where it goes straight on", "Also where it goes straight on"));
            ui.add_space(6.0);
            if self.finding.is_some() {
                ui.horizontal(|ui| { ui.spinner(); ui.label(tr("Finding the turns of the lines…", "Finding the turns of the lines…")); });
                return;
            }
            ui.horizontal(|ui| {
                go = ui.add_enabled(!chosen.is_empty() && (a || self.signs) && assets.is_some(), egui::Button::new(icons::labelled(Icon::Signpost, if there > 0 { tr("Put them again", "Put them again") } else { tr("Put them on the map", "Put them on the map") }))).clicked();
                clear = ui.add_enabled(there > 0, egui::Button::new(icons::labelled(Icon::Delete, tr("Take them away", "Take them away")))).clicked();
            });
            if there > 0 { ui.label(RichText::new(tr("If you change the streets or the trips, put them again: the ones there are replaced.", "If you change the streets or the trips, put them again: the ones there are replaced.")).small().color(pal().text_dim)); }
            match &self.made {
                Some(Ok(m)) if m.turns == 0 => { ui.colored_label(pal().warn, tr("These lines have no turn: do their trips have a way along the streets?", "These lines have no turn: do their trips have a way along the streets?")); }
                Some(Ok(m)) => { ui.colored_label(pal().ok, format!("{} {}   {} {}", tr("Arrows:", "Arrows:"), m.arrows, tr("Signs:", "Signs:"), m.signs)); }
                Some(Err(e)) => { ui.colored_label(pal().error, e); }
                None => {}
            }
            if let Some(n) = self.gone { ui.colored_label(pal().ok, format!("{} {n}", tr("Taken away:", "Taken away:"))); }
        });
        self.open = open;
        if go && let (Some(a), Some(doc)) = (assets, ed.doc.as_ref()) {
            let ask = Ask { lines: chosen, arrows: !self.no_arrows, signs: self.signs, straight: self.straight };
            let (copy, roots, lines) = (doc.to_read(), a.roots(), ask.lines.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            (self.finding, self.made, self.gone) = (Some((rx, ask, doc.dir.clone())), None, None);
            std::thread::spawn(move || { let _ = tx.send(arrows::turns(&copy, &roots, &lines)); });
        } else if clear {
            (self.made, self.gone) = (None, Some(arrows::clear(ed)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn route_arrows_window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(2));
        for n in ["236", "166"] { ed.doc.as_mut().unwrap().timetable.add_line(n); }
        let mut w = RouteArrowsUi { open: true, signs: true, ..Default::default() };
        crate::editor::look_tests::look_ui(&format!("{out}/flechas-ventana.png"), 500, 440, |ctx| w.window(ctx, &mut ed, None));
    }
}
