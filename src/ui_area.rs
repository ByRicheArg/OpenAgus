//! A rectangle marked on the map itself: dragged out with the left button, its corners taken
//! and moved afterwards. What is made with it (buildings, streets) stays inside.

use egui::{Color32, Stroke};
use glam::{DVec2, DVec3};

use crate::editor::Editor;
use crate::zone::plan::Zone;

/// How near a corner the pointer takes it (points).
const GRIP: f32 = 13.0;

#[derive(Default, Clone)]
pub struct Area {
    /// The next drag on the map draws the rectangle.
    pub drawing: bool,
    /// The corner that stays while the opposite one is dragged, and the way the sides run.
    pub drag: Option<(DVec2, DVec2)>,
    pub zone: Option<Zone>,
}

impl Area {
    /// Esc: the rectangle being drawn is let go. Whether there was one.
    pub fn cancel(&mut self) -> bool {
        let was = self.drawing || self.drag.is_some();
        if self.drag.take().is_some() {
            self.zone = None;
        }
        self.drawing = false;
        was
    }

    /// The left button went down on the map at `p`; `along`: the view's own right in plan;
    /// `near`: whether a map point is under the pointer. Whether the rectangle takes the drag.
    pub fn press(&mut self, p: Option<DVec3>, along: DVec2, near: impl Fn(DVec2) -> bool) -> bool {
        let Some(p) = p else { return self.drawing };
        if self.drawing {
            self.zone = Some(Zone::new(p.truncate(), p.truncate(), along));
            self.drag = Some((p.truncate(), along));
            return true;
        }
        let Some(z) = self.zone.as_ref().filter(|z| z.line.is_none()) else { return false };
        let c = z.corners();
        let Some(i) = (0..4).find(|i| near(c[*i])) else { return false };
        self.drag = Some((c[(i + 2) % 4], z.along));
        true
    }

    /// The pointer moved to `p` on the map.
    pub fn moved(&mut self, p: Option<DVec3>) {
        if let (Some((from, along)), Some(p)) = (self.drag, p) {
            self.zone = Some(Zone::new(from, p.truncate(), along));
        }
    }

    /// The button came up. Whether the drag was the rectangle's.
    pub fn release(&mut self) -> bool {
        if self.drag.take().is_none() {
            return false;
        }
        // (a click without a drag draws nothing: the next one may)
        if self.zone.as_ref().is_some_and(|z| z.size.x.abs().min(z.size.y.abs()) < 5.0) {
            self.zone = None;
            self.drawing = true;
        } else {
            self.drawing = false;
        }
        true
    }

    /// The rectangle over the view, lying on the ground, and over it whatever `more` draws
    /// with where a place on the map lies on the screen.
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, view: egui::Rect, more: impl FnOnce(&egui::Painter, &dyn Fn(DVec2) -> Option<egui::Pos2>)) {
        let (Some(doc), true) = (ed.doc.as_ref(), view.is_positive()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("building zone"))).with_clip_rect(view);
        let at = |p: DVec2| crate::selection::project(cam, p.extend(doc.ground(p) + 0.3), view.width(), view.height()).map(|(x, y)| view.min + egui::vec2(x, y));
        let colour = Color32::from_rgb(255, 170, 40);
        if let Some(l) = self.zone.as_ref().and_then(|z| z.line.as_ref()) {
            // (its two edges, and the line itself)
            let mut side: [Vec<Option<egui::Pos2>>; 3] = Default::default();
            for (j, w) in l.pts.windows(2).enumerate() {
                let near = &l.pts[j.saturating_sub(60)..(j + 62).min(l.pts.len())];
                let d = (w[1] - w[0]).normalize_or_zero();
                let n = (w[0].distance(w[1]) / 25.0).ceil().clamp(1.0, 40.0) as usize;
                for i in 0..=n {
                    let p = w[0].lerp(w[1], i as f64 / n as f64);
                    for (k, off) in [0.0, l.reach, -l.reach].into_iter().enumerate() {
                        // (an edge within the strip, where the line turns, is no edge)
                        let q = p + d.perp() * off;
                        let inner = k > 0 && near.windows(2).any(|s| crate::roads::dist_to_segment(q, s[0], s[1]) < l.reach - 0.5);
                        if !inner { side[k].push(at(q)) }
                    }
                }
            }
            for (k, s) in side.iter().enumerate() {
                for w in s.windows(2) {
                    if let [Some(p), Some(q)] = w {
                        if !view.contains(*p) && !view.contains(*q) { continue }
                        if k == 0 {
                            painter.line_segment([*p, *q], Stroke::new(3.0, Color32::from_rgb(230, 60, 200)));
                        } else {
                            painter.line_segment([*p, *q], Stroke::new(4.0, Color32::from_black_alpha(110)));
                            painter.line_segment([*p, *q], Stroke::new(2.0, colour));
                        }
                    }
                }
            }
            more(&painter, &at);
            return;
        }
        let c = self.zone.as_ref().map(|z| z.corners());
        for i in 0..if c.is_some() { 4 } else { 0 } {
            let c = c.unwrap();
            let (a, b) = (c[i], c[(i + 1) % 4]);
            let n = (a.distance(b) / 10.0).ceil().clamp(1.0, 60.0) as usize;
            let line: Vec<_> = (0..=n).map(|k| at(a.lerp(b, k as f64 / n as f64))).collect();
            for w in line.windows(2) {
                if let [Some(p), Some(q)] = w {
                    painter.line_segment([*p, *q], Stroke::new(4.0, Color32::from_black_alpha(110)));
                    painter.line_segment([*p, *q], Stroke::new(2.0, colour));
                }
            }
        }
        more(&painter, &at);
        let (Some(z), Some(c)) = (self.zone.as_ref(), c) else { return };
        for p in c.iter().filter_map(|p| at(*p)) {
            painter.circle(p, 6.0, colour, Stroke::new(1.5, Color32::BLACK));
        }
        let s = z.size.abs();
        if let Some(p) = at(c.iter().copied().sum::<DVec2>() * 0.25).filter(|_| self.drag.is_some()) {
            let g = painter.layout_no_wrap(format!("{:.0} × {:.0} m", s.x, s.y), egui::FontId::proportional(14.0), Color32::BLACK);
            let r = egui::Rect::from_center_size(p, g.size() + egui::vec2(12.0, 6.0));
            painter.rect_filled(r, 3.0, colour);
            painter.galley(r.min + egui::vec2(6.0, 3.0), g, Color32::BLACK);
        }
    }

    pub fn near_corner(cam: &crate::camera::Camera, view: egui::Rect, mouse: (f32, f32), ground: impl Fn(DVec2) -> f64, p: DVec2) -> bool {
        crate::selection::project(cam, p.extend(ground(p) + 0.3), view.width(), view.height()).is_some_and(|(x, y)| (view.min + egui::vec2(x, y)).distance(egui::pos2(mouse.0, mouse.1)) < GRIP)
    }
}

/// A zone along a bus line: which of the tracks loaded, the stretch of it, how far to its sides.
#[derive(Clone)]
pub struct AlongLine {
    pub on: bool,
    /// The tracks there are, by name (from the window of GPS tracks), in map metres.
    pub tracks: Vec<(String, Vec<DVec2>)>,
    pick: String,
    from: f64,
    long: f64,
    reach: f64,
    /// Asked for: the window where a line is looked for; the tiles the stretch lacks.
    pub want_tracks: bool,
    pub want_tiles: bool,
}

impl Default for AlongLine {
    fn default() -> Self {
        AlongLine { on: false, tracks: Vec::new(), pick: String::new(), from: 0.0, long: 1000.0, reach: 110.0, want_tracks: false, want_tiles: false }
    }
}

/// How far round a line's way: the streets it runs on with their corners, or blocks beside it.
const REACHES: [f64; 4] = [35.0, 110.0, 210.0, 320.0];

fn length(l: &[DVec2]) -> f64 {
    l.windows(2).map(|w| w[0].distance(w[1])).sum()
}

impl AlongLine {
    fn track(&self) -> Option<&Vec<DVec2>> {
        self.tracks.iter().find(|t| t.0 == self.pick).or(self.tracks.first()).map(|t| &t.1).filter(|t| t.len() > 1)
    }

    /// The zone the choices make.
    pub fn zone(&self) -> Option<Zone> {
        let t = self.track()?;
        let pts = crate::zone::plan::stretch(t, self.from, (self.from + self.long).min(length(t)));
        (pts.len() > 1).then(|| Zone::along(pts, self.reach))
    }

    /// The tiles under it that the map lacks.
    pub fn missing(&self, ed: &Editor) -> Vec<crate::doc::TileKey> {
        let (Some(z), Some(doc)) = (self.zone(), ed.doc.as_ref()) else { return Vec::new() };
        let Some(l) = z.line.as_ref() else { return Vec::new() };
        let mut out: Vec<crate::doc::TileKey> = Vec::new();
        let r = l.reach.min(120.0);
        for w in l.pts.windows(2) {
            let n = (w[0].distance(w[1]) / 40.0).ceil().max(1.0) as usize;
            for i in 0..=n {
                let p = w[0].lerp(w[1], i as f64 / n as f64);
                for d in [DVec2::ZERO, DVec2::X * r, DVec2::X * -r, DVec2::Y * r, DVec2::Y * -r] {
                    let k = crate::doc::tile_of(p + d);
                    if !doc.tiles.contains_key(&k) && !out.contains(&k) { out.push(k) }
                }
            }
        }
        out
    }

    /// The missing tiles added, one undo step. How many.
    pub fn add_tiles(&self, ed: &mut Editor) -> usize {
        let need = self.missing(ed);
        if need.is_empty() { return 0 }
        let mark = ed.history.mark();
        let mut n = 0;
        // (each has to lie beside one there is: from the nearest outwards)
        let mut left = need;
        loop {
            let before = left.len();
            left.retain(|k| {
                let done = ed.add_tile_at(crate::doc::tile_origin(*k) + DVec2::splat(crate::doc::tile_size() * 0.5)).is_ok();
                n += usize::from(done);
                !done
            });
            if left.is_empty() || left.len() == before { break }
        }
        ed.history.merge_since(mark, crate::i18n::tr("Tiles under a bus line", "Tiles under a bus line"));
        n
    }

    /// The choices. Whether the zone is another one now.
    pub fn ui(&mut self, ui: &mut egui::Ui, missing: usize) -> bool {
        use crate::i18n::tr;
        let mut changed = false;
        if self.track().is_none() {
            ui.label(egui::RichText::new(tr("No line is loaded yet: find yours by its number, or open a GPS file of your own.", "No line is loaded yet: find yours by its number, or open a GPS file of your own.")).color(crate::theme::pal().text_dim));
            if ui.button(tr("Find a line…", "Find a line…")).clicked() { self.want_tracks = true }
            return false;
        }
        if !self.tracks.iter().any(|t| t.0 == self.pick) { self.pick = self.tracks[0].0.clone(); changed = true }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("line of the strip").width(230.0).selected_text(crate::ui::short(&self.pick, 40)).show_ui(ui, |ui| {
                for t in &self.tracks {
                    if ui.selectable_label(t.0 == self.pick, &t.0).clicked() { (self.pick, self.from, changed) = (t.0.clone(), 0.0, true) }
                }
            });
            if ui.button(tr("Another line…", "Another line…")).clicked() { self.want_tracks = true }
        });
        let all = self.track().map_or(0.0, |t| length(t));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("from km", "from km"));
            let mut km = self.from / 1000.0;
            changed |= ui.add(egui::DragValue::new(&mut km).range(0.0..=(all / 1000.0 - 0.1).max(0.0)).speed(0.02).max_decimals(2)).changed();
            self.from = km * 1000.0;
            ui.label(tr("a stretch of", "a stretch of"));
            changed |= ui.add(egui::DragValue::new(&mut self.long).range(200.0..=4000.0).speed(10.0).max_decimals(0).suffix(" m")).changed();
            if ui.add_enabled(self.from > 0.0, egui::Button::new("◀")).on_hover_text(tr("The stretch before", "The stretch before")).clicked() { self.from = (self.from - self.long).max(0.0); changed = true }
            if ui.add_enabled(self.from + self.long < all, egui::Button::new("▶")).on_hover_text(tr("The next stretch", "The next stretch")).clicked() { self.from += self.long; changed = true }
            ui.label(egui::RichText::new(format!("{:.1} km", all / 1000.0)).color(crate::theme::pal().text_dim));
        });
        ui.horizontal_wrapped(|ui| {
            for (r, n) in REACHES.into_iter().zip([tr("Its streets and their corners", "Its streets and their corners"), tr("1 block to each side", "1 block to each side"), tr("2 blocks", "2 blocks"), tr("3 blocks", "3 blocks")]) {
                if ui.selectable_label(self.reach == r, n).clicked() { self.reach = r; changed = true }
            }
        });
        if missing > 0 {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{} {missing}", tr("Tiles the map lacks there:", "Tiles the map lacks there:"))).color(crate::theme::pal().warn));
                if ui.button(tr("Add them", "Add them")).clicked() { self.want_tiles = true }
            });
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_along_a_line_holds_what_lies_by_it() {
        let mut a = AlongLine { on: true, tracks: vec![("236".into(), vec![DVec2::ZERO, DVec2::new(1500.0, 0.0), DVec2::new(1500.0, 1500.0)])], ..Default::default() };
        let z = a.zone().unwrap();
        assert!(z.holds(DVec2::new(500.0, 100.0)) && !z.holds(DVec2::new(500.0, 130.0)) && !z.holds(DVec2::new(1200.0, 0.0)));
        assert!((z.area() - 220_000.0).abs() < 1.0);
        a.from = 1000.0;
        let z = a.zone().unwrap();
        assert!(z.holds(DVec2::new(1590.0, 400.0)) && !z.holds(DVec2::new(1200.0, 400.0)), "round the corner, not across it");
        let (lo, hi) = z.bounds();
        assert!(lo.x < 1000.0 && hi.y > 500.0 && hi.y < 700.0);
    }
}
