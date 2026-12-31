//! The complete tutorial: its lessons on the left; on the right what one has to know, with a
//! small drawing, and what one does, each step ticked by itself when the map shows it was done.

use std::collections::HashSet;

use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, RichText, Stroke};

use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Prefs;
use crate::lessons::{all, Done, Drawing};
use crate::theme::pal;
use crate::ui_guide::{Go, State};

#[derive(Default)]
pub struct LessonsUi {
    pub open: bool,
    /// Which lesson (counted through all blocks).
    at: usize,
    /// What the map had when this lesson was opened, and the changes made since.
    base: Option<State>,
    made: HashSet<String>,
    steps: usize,
}

/// What the application knows and the map does not say.
pub struct Known {
    pub placed: bool,
    pub saved: bool,
    pub checked: bool,
    pub tried: bool,
    pub driven: bool,
}

fn key(id: &str, step: usize) -> String {
    format!("{id}{step}")
}

impl LessonsUi {
    /// `prefs` keeps what was done.
    pub fn window(&mut self, ctx: &egui::Context, ed: &Editor, state: &State, known: &Known, prefs: &mut Prefs) -> Vec<Go> {
        let mut go = Vec::new();
        if !self.open { return go }
        let blocks = all();
        let count: usize = blocks.iter().map(|b| b.lessons.len()).sum();
        let of = |b: usize, l: usize| blocks[..b].iter().map(|b| b.lessons.len()).sum::<usize>() + l;
        let finished = |prefs: &Prefs, l: &crate::lessons::Lesson| (0..l.steps.len()).all(|i| prefs.lessons.contains(&key(l.id, i)));
        // (opened, or the first time: the first lesson that is not done)
        if self.base.is_none() {
            self.base = Some(state.clone());
            self.made.clear();
            self.steps = ed.history.undo_len();
        }
        if let Some(l) = ed.history.undo_label() && ed.history.undo_len() != self.steps {
            self.made.insert(l.to_string());
        }
        let base = self.base.clone().unwrap_or_default();
        let mut open = true;
        let mut to = None;
        let mut changed = false;
        let mut shown = None;
        egui::Window::new(icons::labelled(Icon::School, tr("Tutorial", "Tutorial"))).id(egui::Id::new("lessons window")).open(&mut open).default_width(760.0).default_height(560.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    egui::ScrollArea::vertical().id_salt("lessons list").auto_shrink([false, false]).show(ui, |ui| {
                        for (b, block) in blocks.iter().enumerate() {
                            ui.label(RichText::new(block.title).strong().color(pal().text_strong));
                            for (l, lesson) in block.lessons.iter().enumerate() {
                                let n = of(b, l);
                                let done = finished(prefs, lesson);
                                let icon = if done { Icon::CheckCircle } else { Icon::RadioOff };
                                ui.horizontal(|ui| {
                                    ui.label(icon.text(16.0).color(if done { pal().ok } else { pal().text_dim }));
                                    if ui.selectable_label(n == self.at, lesson.title).clicked() { to = Some(n) }
                                });
                            }
                            ui.add_space(8.0);
                        }
                    });
                });
                ui.separator();
                ui.vertical(|ui| {
                    let mut n = self.at.min(count - 1);
                    let (block, lesson) = 'found: {
                        for b in &blocks {
                            if n < b.lessons.len() { break 'found (b, &b.lessons[n]) }
                            n -= b.lessons.len();
                        }
                        (&blocks[0], &blocks[0].lessons[0])
                    };
                    egui::ScrollArea::vertical().id_salt(("lesson", self.at)).auto_shrink([false, false]).max_height(ui.available_height() - 38.0).show(ui, |ui| {
                        ui.label(RichText::new(block.title).small().color(pal().text_dim));
                        ui.label(RichText::new(lesson.title).size(19.0).strong().color(pal().text_strong));
                        ui.add_space(6.0);
                        if let Some(d) = lesson.drawing {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(470.0), 150.0), egui::Sense::hover());
                            draw(&ui.painter_at(r), r, d);
                            ui.add_space(6.0);
                        }
                        for t in &lesson.theory {
                            ui.label(RichText::new(*t).color(pal().text));
                            ui.add_space(6.0);
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new(tr("Now you", "Now you")).strong().color(pal().text_strong));
                        for (i, s) in lesson.steps.iter().enumerate() {
                            let k = key(lesson.id, i);
                            let mut ok = prefs.lessons.contains(&k);
                            let now = match &s.done {
                                Done::Made(names) => names.iter().any(|f| self.made.contains(f())),
                                Done::More(f, by) => f(state) >= f(&base) + by,
                                Done::Has(f) => f(state),
                                Done::Placed => known.placed,
                                Done::Saved => known.saved,
                                Done::Checked => known.checked,
                                Done::Tried => known.tried,
                                Done::Driven => known.driven,
                                Done::Hand => false,
                            };
                            if now && !ok { prefs.lessons.push(k.clone()); ok = true; changed = true }
                            ui.horizontal_top(|ui| {
                                let wide = ui.available_width();
                                // (one may tick any of them by hand)
                                if crate::ui::check(ui, &mut ok, "").on_hover_text(tr("It is ticked by itself when you do it. You can tick it by hand too.", "It is ticked by itself when you do it. You can tick it by hand too.")).changed() {
                                    if ok { prefs.lessons.push(k.clone()) } else { prefs.lessons.retain(|x| *x != k) }
                                    changed = true;
                                }
                                ui.vertical(|ui| {
                                    ui.set_width(wide - if s.show.is_some() { 150.0 } else { 40.0 });
                                    ui.add(egui::Label::new(RichText::new(s.text).color(if ok { pal().text_dim } else { pal().text_strong })).wrap());
                                });
                                if s.show.is_some() && ui.button(icons::labelled(Icon::Visible, tr("Show me", "Показать"))).clicked() { shown = Some(i) }
                            });
                            ui.add_space(4.0);
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(self.at > 0, egui::Button::new(tr("Previous", "Previous"))).clicked() { to = Some(self.at - 1) }
                        if ui.add_enabled(self.at + 1 < count, egui::Button::new(tr("Next", "Next"))).clicked() { to = Some(self.at + 1) }
                        let done = blocks.iter().flat_map(|b| &b.lessons).filter(|l| finished(prefs, l)).count();
                        ui.label(RichText::new(format!("{done} / {count}")).color(pal().text_dim));
                    });
                });
            });
        });
        if let Some(i) = shown { go.extend(blocks.into_iter().flat_map(|b| b.lessons).nth(self.at).and_then(|l| l.steps.into_iter().nth(i)).and_then(|s| s.show)) }
        self.open = open;
        if !open { self.base = None }
        if let Some(n) = to {
            self.at = n;
            self.base = None;
        }
        if changed { prefs.save() }
        go
    }
}

/// The lessons' small drawings.
fn draw(p: &Painter, r: Rect, d: Drawing) {
    let (road, foot, line, grass, warm) = (Color32::from_rgb(72, 74, 78), Color32::from_rgb(158, 156, 150), Color32::from_rgb(235, 235, 230), Color32::from_rgb(74, 98, 60), Color32::from_rgb(196, 122, 74));
    let red = Color32::from_rgb(190, 40, 40);
    let at = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    let area = |a: (f32, f32), b: (f32, f32), c: Color32| { p.rect_filled(Rect::from_two_pos(at(a.0, a.1), at(b.0, b.1)), 0.0, c); };
    let say = |x: f32, y: f32, t: &str, c: Color32| { p.text(at(x, y), Align2::CENTER_CENTER, t, FontId::proportional(12.0), c); };
    let dashes = |y: f32, x0: f32, x1: f32| { let mut x = x0; while x < x1 { area((x, y - 0.008), ((x + 0.035).min(x1), y + 0.008), line); x += 0.07 } };
    let arrow = |a: (f32, f32), b: (f32, f32), c: Color32| p.arrow(at(a.0, a.1), at(b.0, b.1) - at(a.0, a.1), Stroke::new(2.0, c));
    p.rect_filled(r, 4.0, grass);
    let street = |y0: f32, y1: f32| {
        area((0.0, y0 - 0.11), (1.0, y1 + 0.11), foot);
        area((0.0, y0), (1.0, y1), road);
    };
    match d {
        Drawing::Street => {
            street(0.30, 0.74);
            dashes(0.52, 0.02, 1.0);
            arrow((0.62, 0.41), (0.42, 0.41), line);
            arrow((0.42, 0.63), (0.62, 0.63), line);
            say(0.5, 0.245, tr("The footway", "The footway"), Color32::BLACK);
            say(0.2, 0.41, tr("Lane", "Lane"), line);
            say(0.2, 0.63, tr("Lane", "Lane"), line);
            say(0.85, 0.41, tr("Carriageway", "Carriageway"), line);
            p.line_segment([at(0.0, 0.74), at(1.0, 0.74)], Stroke::new(3.0, Color32::from_rgb(210, 208, 200)));
            say(0.5, 0.795, tr("Kerb", "Kerb"), Color32::BLACK);
        }
        Drawing::Junction => {
            street(0.38, 0.66);
            area((0.42, 0.0), (0.45, 1.0), foot);
            area((0.55, 0.0), (0.58, 1.0), foot);
            area((0.45, 0.0), (0.55, 1.0), road);
            area((0.0, 0.38), (1.0, 0.66), road);
            dashes(0.52, 0.0, 0.41);
            dashes(0.52, 0.60, 1.0);
            // (the lanes that join them, unseen in the game)
            let mint = Color32::from_rgb(120, 220, 160);
            p.line_segment([at(0.38, 0.59), at(0.62, 0.59)], Stroke::new(2.0, mint));
            let curve: Vec<_> = (0..=12).map(|i| { let a = i as f32 / 12.0 * std::f32::consts::FRAC_PI_2; at(0.38 + 0.095 * a.sin(), 0.78 - 0.19 * a.cos()) }).collect();
            p.add(egui::Shape::line(curve, Stroke::new(2.0, mint)));
            arrow((0.475, 0.78), (0.475, 0.92), mint);
            arrow((0.58, 0.59), (0.66, 0.59), mint);
            say(0.8, 0.86, tr("Lanes that join them", "Lanes that join them"), mint);
        }
        Drawing::Block => {
            street(0.78, 1.2);
            let colours = [[214, 196, 164], [186, 120, 92], [226, 222, 210], [150, 160, 150], [200, 168, 120], [222, 208, 190], [170, 96, 80]];
            let mut x = 0.06;
            for (i, w) in [0.14, 0.10, 0.13, 0.12, 0.10, 0.15, 0.12].into_iter().enumerate() {
                let [a, b, c] = colours[i];
                let h = [0.42, 0.34, 0.50, 0.38, 0.30, 0.46, 0.40][i];
                area((x, 0.67 - h), (x + w, 0.67), Color32::from_rgb(a, b, c));
                area((x + w * 0.62, 0.47), (x + w * 0.82, 0.67), Color32::from_rgb(70, 50, 40));
                area((x + w * 0.15, 0.50), (x + w * 0.48, 0.59), Color32::from_rgb(40, 48, 56));
                x += w;
            }
            p.line_segment([at(0.0, 0.67), at(1.0, 0.67)], Stroke::new(2.0, warm));
            say(0.5, 0.725, tr("The line where the footway ends: all the fronts stand on it", "The line where the footway ends: all the fronts stand on it"), Color32::BLACK);
        }
        Drawing::Stop => {
            street(0.26, 0.66);
            dashes(0.46, 0.0, 1.0);
            p.rect_filled(Rect::from_two_pos(at(0.34, 0.50), at(0.62, 0.63)), 3.0, red);
            arrow((0.64, 0.565), (0.74, 0.565), line);
            p.circle_filled(at(0.60, 0.71), 5.0, Color32::from_rgb(40, 90, 190));
            say(0.60, 0.86, tr("Stop: at the kerb, on the side of the doors", "Stop: at the kerb, on the side of the doors"), line);
            p.rect_filled(Rect::from_two_pos(at(0.20, 0.29), at(0.48, 0.42)), 3.0, Color32::from_rgb(90, 96, 104));
            arrow((0.18, 0.355), (0.08, 0.355), line);
            p.circle_filled(at(0.22, 0.21), 5.0, Color32::from_rgb(40, 90, 190));
            say(0.40, 0.07, tr("The other direction has its own", "The other direction has its own"), line);
        }
        Drawing::Line => {
            p.rect_filled(r, 4.0, Color32::from_rgb(38, 42, 48));
            let boxes = [(0.13, tr("Line", "Line"), "236"), (0.38, tr("Trip", "Trip"), "Morón → Laferrere"), (0.63, tr("Tour", "Tour"), "05:10, 06:50…"), (0.88, tr("Depot", "Depot"), "40")];
            for (i, (x, name, what)) in boxes.into_iter().enumerate() {
                p.rect_filled(Rect::from_two_pos(at(x - 0.105, 0.32), at(x + 0.105, 0.68)), 4.0, if i == 0 { red } else { Color32::from_rgb(62, 70, 80) });
                say(x, 0.43, name, line);
                p.text(at(x, 0.57), Align2::CENTER_CENTER, what, FontId::proportional(9.5), Color32::from_rgb(200, 205, 210));
                if i < 3 { arrow((x + 0.107, 0.5), (x + 0.143, 0.5), line) }
            }
        }
        Drawing::Light => {
            p.rect_filled(r, 4.0, Color32::from_rgb(38, 42, 48));
            for (x, light) in [(0.26, false), (0.74, true)] {
                p.rect_filled(Rect::from_two_pos(at(x - 0.19, 0.22), at(x + 0.19, 0.66)), 5.0, red);
                for i in 0..5 {
                    let a = x - 0.165 + i as f32 * 0.068;
                    area((a, 0.28), (a + 0.056, 0.46), if light { Color32::from_rgb(16, 17, 20) } else { Color32::from_rgb(150, 186, 206) });
                    if !light { p.rect_filled(Rect::from_two_pos(at(a + 0.012, 0.36), at(a + 0.040, 0.46)), 2.0, Color32::from_rgb(60, 70, 130)); }
                }
                for w in [-0.11, 0.11] {
                    p.circle_filled(at(x + w, 0.66), 11.0, Color32::from_rgb(20, 20, 22));
                    p.circle_filled(at(x + w, 0.66), 5.0, Color32::from_rgb(150, 150, 150));
                }
            }
            say(0.26, 0.87, tr("The one you drive: whole", "The one you drive: whole"), line);
            say(0.74, 0.87, tr("The AI's: light", "The AI's: light"), line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window with some of its lessons, to look at (`LOOK_OUT=dir`).
    #[test]
    fn lessons_window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(4));
        for n in [1, 2, 5, 8, 10, 12] {
            let mut prefs = Prefs { lessons: (0..3).map(|i| key("place", i)).chain([key("street", 0)]).collect(), ..Default::default() };
            let mut w = LessonsUi { open: true, at: n, ..Default::default() };
            let known = Known { placed: false, saved: false, checked: false, tried: false, driven: false };
            crate::editor::look_tests::look_ui(&format!("{out}/tutorial-{n}.png"), 880, 660, |ctx| { let _ = w.window(ctx, &ed, &State::default(), &known, &mut prefs); });
        }
    }
}
