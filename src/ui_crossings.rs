//! "Look over the junctions": the whole map gone through for roads that cross without being
//! joined, junctions with a side gone, lanes that stop short. Each is shown, and can be put
//! right by itself or all at once. And two junctions close together: the ways to lay them,
//! each shown on the map before it is chosen.

use std::collections::VecDeque;

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::camera::Camera;
use crate::doc::{tile_origin, tile_size, TileKey};
use crate::editor::{Editor, Fault, Found, Lay, Rehearsal};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::pal;

/// How far round the place two junctions are laid anew (m).
const REACH: f64 = 40.0;

fn label(f: Fault) -> &'static str {
    match f {
        Fault::Missing => tr("Roads cross and are not joined", "Roads cross and are not joined"),
        Fault::Loose => tr("A road ends on a junction without joining it", "A road ends on a junction without joining it"),
        Fault::Empty => tr("A side of the junction has no road", "A side of the junction has no road"),
        Fault::Lane => tr("A lane stops inside the junction", "A lane stops inside the junction"),
        Fault::Step => tr("A step where the road meets the junction", "A step where the road meets the junction"),
        Fault::Close => tr("Two junctions very close together", "Two junctions very close together"),
    }
}

fn colour(f: Fault) -> Color32 {
    if f == Fault::Close { Color32::from_rgb(255, 200, 60) } else { Color32::from_rgb(255, 60, 50) }
}

struct Choice {
    at: DVec2,
    ways: Option<Vec<(Lay, Rehearsal)>>,
    pick: usize,
    go: bool,
}

#[derive(Default)]
pub struct CrossingsUi {
    pub open: bool,
    list: Vec<Found>,
    /// Tiles still to be looked at, and how many there were.
    todo: VecDeque<TileKey>,
    all: usize,
    seen: bool,
    /// Places to be put right, and what came of those done.
    mend: VecDeque<DVec2>,
    done: (usize, usize),
    choice: Option<Choice>,
    pub go_to: Option<DVec3>,
    map: Option<std::path::PathBuf>,
}

impl CrossingsUi {
    pub fn toggle(&mut self, ed: &Editor) {
        self.open = !self.open;
        if self.open && !self.seen {
            self.start(ed);
        }
        if !self.open {
            self.todo.clear();
            self.mend.clear();
        }
    }

    fn start(&mut self, ed: &Editor) {
        self.list.clear();
        self.done = (0, 0);
        self.todo = ed.doc.iter().flat_map(|d| d.tiles.keys().copied()).collect();
        (self.all, self.seen) = (self.todo.len(), true);
    }

    /// The window for two junctions close together, for those at `at`.
    pub fn choose(&mut self, at: DVec2) {
        self.choice = Some(Choice { at, ways: None, pick: 0, go: false });
    }

    /// Esc: the choice is left as it is. Whether there was one.
    pub fn cancel(&mut self, ed: &mut Editor) -> bool {
        ed.shown_junctions = None;
        self.choice.take().is_some() || ed.leave_mover()
    }

    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &Camera, view: egui::Rect) {
        if !self.open || ed.doc.is_none() || !view.is_positive() {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("crossing faults"))).with_clip_rect(view);
        for f in &self.list {
            let Some(p) = crate::selection::project(cam, f.at, view.width(), view.height()).map(|(x, y)| view.min + egui::vec2(x, y)).filter(|p| view.contains(*p)) else { continue };
            painter.circle_stroke(p, 13.0, Stroke::new(5.0, Color32::from_black_alpha(140)));
            painter.circle_stroke(p, 13.0, Stroke::new(3.0, colour(f.what)));
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, view: egui::Rect) {
        mover_bar(ctx, ed, view);
        let map = ed.doc.as_ref().map(|d| d.dir.clone());
        if map != self.map {
            *self = CrossingsUi { map, open: self.open, ..Default::default() };
        }
        if let Some(at) = ed.close_offer.take() {
            self.choose(at);
        }
        self.choice_window(ctx, ed);
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new(icons::labelled(Icon::Junction, tr("Look over the junctions", "Look over the junctions"))).id(egui::Id::new("crossings window")).open(&mut open).default_width(400.0).default_height(460.0).resizable(true).show(ctx, |ui| {
            if !self.todo.is_empty() {
                let n = self.all - self.todo.len();
                ui.add(egui::ProgressBar::new(n as f32 / self.all.max(1) as f32).text(format!("{n} / {}", self.all)));
            } else if !self.mend.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{} {}", tr("Still to be put right:", "Still to be put right:"), self.mend.len()));
                    if ui.button(tr("Cancel", "Отмена")).clicked() { self.mend.clear() }
                });
            } else {
                ui.horizontal(|ui| {
                    if ui.button(icons::labelled(Icon::Search, tr("Look again", "Look again"))).clicked() { self.start(ed) }
                    let bad: Vec<DVec2> = self.list.iter().filter(|f| f.what != Fault::Close).map(|f| f.at.truncate()).collect();
                    if ui.add_enabled(!bad.is_empty(), egui::Button::new(icons::labelled(Icon::Build, tr("Put all of them right", "Put all of them right")))).on_hover_text(tr("Each is made again as it comes out best. Each is an undo step of its own.", "Each is made again as it comes out best. Each is an undo step of its own.")).clicked() {
                        self.mend = bad.into();
                        self.done = (0, 0);
                    }
                });
            }
            if self.done.0 + self.done.1 > 0 && self.mend.is_empty() {
                ui.label(format!("{} {}   {} {}", tr("Put right:", "Put right:"), self.done.0, tr("As they were:", "As they were:"), self.done.1));
            }
            ui.separator();
            if self.list.is_empty() && self.todo.is_empty() {
                ui.label(RichText::new(tr("Nothing wrong with the junctions of this map.", "Nothing wrong with the junctions of this map.")).color(pal().text_dim));
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for w in [Fault::Missing, Fault::Loose, Fault::Empty, Fault::Lane, Fault::Step, Fault::Close] {
                    let n = self.list.iter().filter(|f| f.what == w).count();
                    if n == 0 {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.colored_label(colour(w), "●");
                        ui.label(RichText::new(label(w)).strong());
                        ui.label(RichText::new(n.to_string()).color(pal().text_dim));
                    });
                    for f in self.list.iter().filter(|f| f.what == w).take(200) {
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            if ui.button(icons::labelled(Icon::Focus, tr("Go to", "Перейти"))).clicked() { self.go_to = Some(f.at) }
                            if w == Fault::Close {
                                if ui.button(tr("Choose how…", "Choose how…")).clicked() {
                                    self.choice = Some(Choice { at: f.at.truncate(), ways: None, pick: 0, go: false });
                                    self.go_to = Some(f.at);
                                }
                            } else if ui.add_enabled(self.todo.is_empty(), egui::Button::new(tr("Put right", "Put right"))).clicked() {
                                self.mend.push_back(f.at.truncate());
                                self.done = (0, 0);
                            }
                            ui.label(RichText::new(format!("{:.0}, {:.0}", f.at.x, f.at.y)).color(pal().text_dim));
                        });
                    }
                }
            });
        });
        if !open {
            self.open = false;
            self.todo.clear();
            self.mend.clear();
        }
    }

    fn choice_window(&mut self, ctx: &egui::Context, ed: &mut Editor) {
        let Some(c) = self.choice.as_mut() else { return };
        let mut open = true;
        let mut leave = false;
        egui::Window::new(icons::labelled(Icon::Junction, tr("Two junctions very close together", "Two junctions very close together"))).id(egui::Id::new("close junctions window")).open(&mut open).default_width(380.0).resizable(false).collapsible(false).show(ctx, |ui| {
            match &c.ways {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Trying them out…", "Trying them out…"));
                    });
                }
                Some(w) if w.is_empty() => {
                    ui.label(tr("They can only be laid as they are now.", "They can only be laid as they are now."));
                }
                Some(w) => {
                    ui.label(RichText::new(tr("Pick one to see it on the map.", "Pick one to see it on the map.")).color(pal().text_dim));
                    for (i, (lay, r)) in w.iter().enumerate() {
                        let (name, more) = match lay {
                            Lay::One | Lay::Usual => (tr("One big junction", "One big junction"), tr("The two are made one. Cars have it to themselves until they are through.", "The two are made one. Cars have it to themselves until they are through.")),
                            Lay::Apart => (tr("Two, with the short piece between them", "Two, with the short piece between them"), tr("Each by itself, the streets where they are now.", "Each by itself, the streets where they are now.")),
                            Lay::Moved => (tr("Two, one of them moved a little", "Two, one of them moved a little"), tr("The smaller street is bent so that a car fits between them.", "The smaller street is bent so that a car fits between them.")),
                        };
                        ui.horizontal(|ui| {
                            if ui.radio(c.pick == i, RichText::new(name).strong()).clicked() { c.pick = i }
                            if i == 0 { ui.colored_label(pal().ok, tr("recommended", "recommended")); }
                            if r.faults.iter().any(|f| f.what != Fault::Close) { ui.colored_label(pal().error, tr("does not come out right", "does not come out right")); }
                        });
                        ui.indent(i, |ui| ui.label(RichText::new(more).small().color(pal().text_dim)));
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(c.ways.as_ref().is_some_and(|w| !w.is_empty()), egui::Button::new(RichText::new(tr("Make it so", "Make it so")).strong())).clicked() { c.go = true }
                if ui.button(tr("Leave it as it is", "Leave it as it is")).clicked() { leave = true }
            });
            crate::ui::check(ui, &mut ed.offer_close, tr("Ask me when I draw one close to another", "Ask me when I draw one close to another"));
        });
        ed.shown_junctions = c.ways.as_ref().and_then(|w| w.get(c.pick)).map(|w| w.1.clone());
        if !open || leave {
            self.choice = None;
            ed.shown_junctions = None;
        }
    }

    /// Each frame: some tiles looked at, a place put right, the ways to lay two tried out.
    pub fn tick(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>) {
        let Some(assets) = assets else { return };
        if let Some(c) = self.choice.as_mut() {
            if c.ways.is_none() {
                c.ways = Some(ed.ways_to_lay(assets, c.at, REACH));
                ctx.request_repaint();
            } else if c.go {
                if let Some((lay, _)) = c.ways.as_ref().and_then(|w| w.get(c.pick)) {
                    ed.lay_junctions(assets, c.at, REACH, *lay);
                }
                let at = c.at;
                self.choice = None;
                ed.shown_junctions = None;
                self.look_again(ed, assets, at);
            }
        }
        if !self.open {
            return;
        }
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < 25 {
            let Some(k) = self.todo.front().copied() else { break };
            let Some(found) = look_at(ed, assets, k) else { break };
            self.todo.pop_front();
            self.take_in(found);
        }
        if self.todo.is_empty() && let Some(p) = self.mend.pop_front() {
            // (it may have gone with one put right before it)
            if self.list.iter().any(|f| f.what != Fault::Close && (f.at.truncate() - p).length() < 1.0) {
                if ed.mend_junctions(assets, p) { self.done.0 += 1 } else { self.done.1 += 1 }
                self.look_again(ed, assets, p);
            }
        }
        if !self.todo.is_empty() || !self.mend.is_empty() {
            ctx.request_repaint();
        }
    }

    fn take_in(&mut self, found: Vec<Found>) {
        for f in found {
            // (seen from two tiles)
            if !self.list.iter().any(|g| g.what == f.what && (g.at - f.at).length() < 3.0) {
                self.list.push(f);
            }
        }
    }

    /// What the list says round a place, brought up to date.
    fn look_again(&mut self, ed: &Editor, assets: &mut Assets, at: DVec2) {
        if self.seen {
            self.list.retain(|f| (f.at.truncate() - at).length() > 100.0);
            let found = ed.faults_near(assets, &[at], 100.0);
            self.take_in(found.into_iter().filter(|f| (f.at.truncate() - at).length() <= 100.0).collect());
        }
    }
}

/// Over the view while streets are being moved: how, and what goes with them.
pub fn mover_bar(ctx: &egui::Context, ed: &mut Editor, view: egui::Rect) {
    if !ed.mover.on || !view.is_positive() {
        return;
    }
    let mut off = false;
    egui::Area::new(egui::Id::new("move streets bar")).pivot(egui::Align2::CENTER_TOP).fixed_pos(view.center_top() + egui::vec2(0.0, 12.0)).order(egui::Order::Middle).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_max_width((view.width() - 40.0).min(560.0));
            ui.horizontal(|ui| {
                ui.label(icons::labelled(Icon::Move, tr("Move streets", "Move streets")));
                crate::ui::check(ui, &mut ed.mover.along, tr("Houses and what stands along it go with it", "Houses and what stands along it go with it"));
                off = ui.button(tr("Done", "Готово")).clicked();
            });
            ui.label(RichText::new(tr("Hold the button on a street and pull: it bends there. On an orange disc: the whole junction. In red: too tight for a bus.", "Hold the button on a street and pull: it bends there. On an orange disc: the whole junction. In red: too tight for a bus.")).small().color(pal().text_dim));
        });
    });
    if off { ed.set_mover(false) }
}

/// What is wrong on one tile. None: the models of its roads are still being read.
fn look_at(ed: &Editor, assets: &mut Assets, k: TileKey) -> Option<Vec<Found>> {
    let t = ed.doc.as_ref()?.tiles.get(&k);
    let Some(t) = t else { return Some(Vec::new()) };
    if t.tile.splines.iter().all(|s| s.deleted) {
        return Some(Vec::new());
    }
    assets.poll();
    if t.tile.splines.iter().any(|s| !s.deleted && assets.spline(&s.file).is_none() && !assets.spline_failed(&s.file)) {
        return None;
    }
    let n = (tile_size() / 60.0).ceil() as usize;
    let step = tile_size() / n as f64;
    let places: Vec<DVec2> = (0..n).flat_map(|i| (0..n).map(move |j| tile_origin(k) + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * step)).collect();
    Some(ed.look_over(assets, &places, step * 0.75))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Tool;

    /// The windows, over a map with roads that cross and are not joined and two junctions close
    /// together (`LOOK_OUT=dir`); and that the list finds them and puts them right.
    #[test]
    fn the_list_finds_what_is_wrong_and_puts_it_right() {
        let look = std::env::var("LOOK_OUT").ok();
        if look.is_some() { crate::i18n::set(crate::i18n::from_code("es")) }
        let (mut ed, mut a, d) = crate::editor::rehearse_tests::troubled("crossingslist");
        let (ctx, mut ui) = (egui::Context::default(), CrossingsUi { map: ed.doc.as_ref().map(|d| d.dir.clone()), ..Default::default() });
        ui.toggle(&ed);
        for _ in 0..500 {
            ui.tick(&ctx, &mut ed, Some(&mut a));
            if ui.todo.is_empty() { break }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let n = |ui: &CrossingsUi, f: Fault| ui.list.iter().filter(|x| x.what == f).count();
        assert_eq!((n(&ui, Fault::Missing), n(&ui, Fault::Close)), (2, 1), "{:?}", ui.list);
        let mut cam = Camera::default();
        cam.jump_to(DVec3::new(150.0, 150.0, 0.0), 190.0);
        let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 620.0));
        if let Some(out) = &look {
            crate::editor::look_tests::look_ui(&format!("{out}/revisar.png"), 1100, 620, |ctx| { ui.paint(ctx, &ed, &cam, view); ui.window(ctx, &mut ed, view) });
        }
        ui.choose(ui.list.iter().find(|f| f.what == Fault::Close).unwrap().at.truncate());
        ui.open = false;
        ui.tick(&ctx, &mut ed, Some(&mut a));
        assert!(ui.choice.as_ref().unwrap().ways.as_ref().unwrap().len() > 1);
        if let Some(out) = &look {
            crate::editor::look_tests::look_ui(&format!("{out}/muy-juntos.png"), 1100, 620, |ctx| ui.window(ctx, &mut ed, view));
        }
        ui.cancel(&mut ed);
        ui.open = true;
        ui.mend = ui.list.iter().filter(|f| f.what == Fault::Missing).map(|f| f.at.truncate()).collect();
        for _ in 0..10 { ui.tick(&ctx, &mut ed, Some(&mut a)) }
        assert_eq!((ui.done, n(&ui, Fault::Missing)), ((2, 0), 0), "{:?}", ui.list);
        if let Some(out) = &look {
            ui.open = false;
            ed.set_tool(Tool::Select);
            ed.set_mover(true);
            crate::editor::look_tests::look_ui(&format!("{out}/mover-barra.png"), 1100, 200, |ctx| ui.window(ctx, &mut ed, view));
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
