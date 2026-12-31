//! "Delete by kind": buildings, streets, trees or all of it taken away at once, of what is
//! selected, inside a rectangle marked on the map, or everywhere. What would go is counted
//! and shown on the map first, and one undo step brings it back.

use std::collections::{HashMap, HashSet};

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::camera::Camera;
use crate::doc::{tile_origin, Document, Sel};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::library::{Category, Library};
use crate::theme::pal;
use crate::ui_area::Area;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    Buildings,
    Streets,
    Tracks,
    Trees,
    Stops,
    Rest,
    Hidden,
}

impl What {
    pub const ALL: [What; 7] = [What::Buildings, What::Streets, What::Tracks, What::Trees, What::Stops, What::Rest, What::Hidden];

    fn label(self) -> &'static str {
        match self {
            What::Buildings => tr("Buildings", "Здания"),
            What::Streets => tr("Streets and junctions", "Streets and junctions"),
            What::Tracks => tr("Railway tracks", "Railway tracks"),
            What::Trees => tr("Trees and plants", "Trees and plants"),
            What::Stops => tr("Stops and start points", "Остановки и точки старта"),
            What::Rest => tr("Signs, posts, fences and the rest", "Signs, posts, fences and the rest"),
            What::Hidden => tr("What only the game uses (AI paths, helpers)", "What only the game uses (AI paths, helpers)"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            What::Buildings => Icon::Building,
            What::Streets => Icon::Road,
            What::Tracks => Icon::Tram,
            What::Trees => Icon::Tree,
            What::Stops => Icon::Bus,
            What::Rest => Icon::Signpost,
            What::Hidden => Icon::Construction,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    Selected,
    #[default]
    Marked,
    Map,
}

/// What an object of this file is. None: its model is not read yet and nothing else tells.
fn of_object(file: &str, assets: &mut Assets, lib: &Library) -> Option<What> {
    if crate::building_gen::is_generated(file) {
        return Some(What::Buildings);
    }
    if crate::editor::is_own_junction(file) {
        return Some(What::Streets);
    }
    match lib.find(file).map(|a| a.category) {
        Some(Category::Trees) => return Some(What::Trees),
        Some(Category::Stops) => return Some(What::Stops),
        // (a signal head is in Junctions too, and is no street)
        Some(Category::Junctions) if lib.find(file).is_some_and(|a| a.paths > 0) => return Some(What::Streets),
        Some(Category::Junctions) => return Some(What::Rest),
        Some(Category::Technical) => return Some(What::Hidden),
        _ => {}
    }
    let Some(m) = assets.object(file) else {
        return assets.object_failed(file).then_some(What::Rest);
    };
    let size = m.hi - m.lo;
    Some(if m.is_tree {
        What::Trees
    } else if m.technical {
        What::Hidden
    } else if m.surface && m.paths.iter().any(|p| p.kind == 0) {
        What::Streets
    } else if !m.surface && size.z >= 2.6 && size.x.min(size.y) >= 3.0 {
        // (as high as a storey and as wide as a room: not a post, a sign or a fence)
        What::Buildings
    } else {
        What::Rest
    })
}

fn of_spline(file: &str, assets: &mut Assets, lib: &Library) -> Option<What> {
    if let Some(a) = lib.find(file) {
        return Some(match a.category {
            Category::Roads | Category::Paths => What::Streets,
            Category::Tracks => What::Tracks,
            Category::Technical => What::Hidden,
            _ => What::Rest,
        });
    }
    let Some(m) = assets.spline(file) else {
        return assets.spline_failed(file).then_some(What::Rest);
    };
    Some(if m.is_track() {
        What::Tracks
    } else if m.is_ai_path() {
        What::Hidden
    } else if m.def.paths.is_empty() {
        What::Rest
    } else {
        What::Streets
    })
}

/// What is there, by kind.
type Found = HashMap<What, Vec<Sel>>;

/// The things of a map a place holds, by kind; how many are of a model still being read.
fn look(ed: &Editor, assets: &mut Assets, lib: &Library, known: &mut HashMap<String, What>, place: Place, holds: &dyn Fn(DVec2) -> bool) -> (Found, usize) {
    let mut out = Found::new();
    let mut unread = 0;
    let Some(doc) = ed.doc.as_ref() else { return (out, 0) };
    let picked: HashSet<Sel> = if place == Place::Selected { ed.selection().into_iter().collect() } else { HashSet::new() };
    let mut kind = |file: &str, spline: bool| {
        if let Some(w) = known.get(file) {
            return Some(*w);
        }
        let w = if spline { of_spline(file, assets, lib) } else { of_object(file, assets, lib) };
        if let Some(w) = w {
            known.insert(file.to_string(), w);
        }
        w
    };
    let mut put = |w: Option<What>, s: Sel| match w {
        Some(w) => out.entry(w).or_default().push(s),
        None => unread += 1,
    };
    // (what is locked or hidden stays, unless it is selected)
    let inside = |s: &Sel, at: &dyn Fn() -> bool| match place {
        Place::Selected => picked.contains(s),
        Place::Marked => !ed.view_marks.skips(*s) && at(),
        Place::Map => !ed.view_marks.skips(*s),
    };
    for (k, t) in &doc.tiles {
        let org = tile_origin(*k);
        for o in &t.tile.objects {
            let s = Sel::Object(*k, o.id);
            if inside(&s, &|| holds(org + DVec2::new(o.pos[0], o.pos[1]))) {
                put(kind(&o.file, false), s);
            }
        }
        for a in &t.tile.spline_attachments {
            let s = Sel::Attached(*k, a.id);
            if inside(&s, &|| crate::selection::attachment_first(doc, *k, a.id).is_some_and(|f| holds(f.pose.pos.truncate()))) {
                put(kind(&a.file, false), s);
            }
        }
        for sp in t.tile.splines.iter().filter(|s| !s.deleted) {
            let s = Sel::Spline(*k, sp.id);
            // (a piece of road goes when most of it lies there)
            let at = || {
                let c = omsi_geometry::SplineCurve::from_map(sp, org);
                (0..5).filter(|i| holds(c.point_at(sp.length * (*i as f64 + 0.5) / 5.0).truncate())).count() >= 3
            };
            if inside(&s, &at) {
                put(kind(&sp.file, true), s);
            }
        }
    }
    (out, unread)
}

/// These taken off the map, one undo step. How many.
pub fn erase(ed: &mut Editor, roots: &Roots, sels: Vec<Sel>) -> usize {
    let n = sels.len();
    if n == 0 {
        return 0;
    }
    let mark = ed.history.mark();
    // (the entrances before a house's garage go with it)
    let ids: Vec<i64> = sels.iter().filter_map(|s| if let Sel::Object(_, id) = s { Some(*id) } else { None }).collect();
    ed.take_driveways_of(roots, &ids);
    ed.set_selection_unique(sels);
    ed.delete_selected();
    ed.history.merge_since(mark, tr("Delete by kind", "Delete by kind"));
    n
}

#[derive(Default)]
pub struct EraseUi {
    pub open: bool,
    pub area: Area,
    place: Place,
    what: HashSet<What>,
    found: Found,
    unread: usize,
    /// Each file's kind, once known.
    known: HashMap<String, What>,
    looked: Option<std::time::Instant>,
    /// The whole map's button was pressed once: it asks again.
    sure: bool,
    go: bool,
    map: Option<std::path::PathBuf>,
}

impl EraseUi {
    /// Opened or closed; with several things selected it begins with those.
    pub fn toggle(&mut self, ed: &Editor) {
        self.open = !self.open;
        (self.area, self.sure, self.looked) = (Area::default(), false, None);
        if self.open {
            self.place = if ed.selection().len() > 1 { Place::Selected } else { Place::Marked };
            self.area.drawing = self.place == Place::Marked;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.area = Area::default();
    }

    /// Esc: the rectangle being drawn is let go. Whether there was one.
    pub fn cancel(&mut self) -> bool {
        self.open && self.area.cancel()
    }

    pub fn press(&mut self, p: Option<DVec3>, along: DVec2, near: impl Fn(DVec2) -> bool) -> bool {
        self.open && self.place == Place::Marked && self.area.press(p, along, near)
    }

    fn chosen(&self) -> Vec<Sel> {
        What::ALL.iter().filter(|w| self.what.contains(w)).flat_map(|w| self.found.get(w).into_iter().flatten().copied()).collect()
    }

    /// The rectangle, and in red all that would go.
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &Camera, view: egui::Rect) {
        if !self.open {
            return;
        }
        let Some(doc) = ed.doc.as_ref() else { return };
        self.area.paint(ctx, ed, cam, view, |painter, at| {
            let red = Color32::from_rgb(255, 60, 50);
            let mut left = 4000;
            for s in self.chosen() {
                if left == 0 {
                    break;
                }
                match s {
                    Sel::Spline(k, id) => {
                        let Some(sp) = doc.spline(k, id) else { continue };
                        let c = omsi_geometry::SplineCurve::from_map(sp, tile_origin(k));
                        let n = (sp.length / 12.0).ceil().clamp(1.0, 24.0) as usize;
                        let pts: Vec<_> = (0..=n).map(|i| at(c.point_at(sp.length * i as f64 / n as f64).truncate())).collect();
                        for w in pts.windows(2) {
                            if let [Some(p), Some(q)] = w {
                                if view.contains(*p) || view.contains(*q) {
                                    painter.line_segment([*p, *q], Stroke::new(5.0, Color32::from_black_alpha(120)));
                                    painter.line_segment([*p, *q], Stroke::new(3.0, red));
                                }
                            }
                        }
                        left -= 1;
                    }
                    Sel::Object(k, id) => {
                        let Some(o) = doc.object(k, id) else { continue };
                        left -= usize::from(dot(painter, at(tile_origin(k) + DVec2::new(o.pos[0], o.pos[1])), view, red));
                    }
                    Sel::Attached(k, id) => {
                        let Some(f) = crate::selection::attachment_first(doc, k, id) else { continue };
                        left -= usize::from(dot(painter, at(f.pose.pos.truncate()), view, red));
                    }
                }
            }
        });
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &Editor) {
        let map = ed.doc.as_ref().map(|d: &Document| d.dir.clone());
        if map != self.map {
            *self = EraseUi { map, what: std::mem::take(&mut self.what), ..Default::default() };
        }
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new(icons::labelled(Icon::Delete, tr("Delete by kind", "Delete by kind"))).id(egui::Id::new("erase window")).open(&mut open).default_width(340.0).default_height(560.0).resizable(true).vscroll(true).show(ctx, |ui| {
            let was = self.place;
            ui.label(RichText::new(tr("Where", "Where")).strong());
            ui.horizontal_wrapped(|ui| {
                let some = ed.selected.is_some();
                ui.add_enabled_ui(some, |ui| ui.selectable_value(&mut self.place, Place::Selected, tr("What is selected", "What is selected")));
                ui.selectable_value(&mut self.place, Place::Marked, tr("A zone I mark", "A zone I mark"));
                ui.selectable_value(&mut self.place, Place::Map, tr("The whole map", "The whole map"));
                if !some && self.place == Place::Selected {
                    self.place = Place::Marked;
                }
            });
            if was != self.place {
                (self.area, self.sure, self.looked) = (Area { drawing: self.place == Place::Marked, ..Default::default() }, false, None);
                self.found.clear();
            }
            if self.place == Place::Marked {
                if self.area.drawing {
                    ui.label(RichText::new(tr("Drag a rectangle on the map.", "Drag a rectangle on the map.")).color(pal().accent));
                } else if ui.button(icons::labelled(Icon::Polygon, tr("Mark another", "Mark another"))).clicked() {
                    self.area = Area { drawing: true, ..Default::default() };
                    self.found.clear();
                }
            }
            ui.separator();
            ui.label(RichText::new(tr("What", "What")).strong());
            let mut all = What::ALL.iter().all(|w| self.what.contains(w));
            if crate::ui::check(ui, &mut all, RichText::new(tr("Everything", "Everything")).strong()).changed() {
                self.what = if all { What::ALL.into_iter().collect() } else { HashSet::new() };
                self.sure = false;
            }
            for w in What::ALL {
                let mut on = self.what.contains(&w);
                let n = self.found.get(&w).map_or(0, Vec::len);
                ui.horizontal(|ui| {
                    if crate::ui::check(ui, &mut on, icons::labelled(w.icon(), w.label())).changed() {
                        if on { self.what.insert(w); } else { self.what.remove(&w); }
                        self.sure = false;
                    }
                    ui.label(RichText::new(n.to_string()).color(if n > 0 { pal().text } else { pal().text_dim }));
                });
            }
            if self.unread > 0 {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{} {}", tr("Reading the installation's models", "Читаю модели установки"), self.unread));
                });
            }
            ui.separator();
            let n: usize = What::ALL.iter().filter(|w| self.what.contains(w)).map(|w| self.found.get(w).map_or(0, Vec::len)).sum();
            if n > 0 {
                ui.label(RichText::new(tr("What would go is marked in red on the map.", "What would go is marked in red on the map.")).color(pal().text_dim));
            }
            let text = if self.sure { tr("Yes, delete it from the whole map:", "Yes, delete it from the whole map:") } else { tr("Delete:", "Delete:") };
            let mut button = egui::Button::new(icons::labelled(Icon::Delete, &format!("{text} {n}")));
            if n > 0 {
                button = button.fill(Color32::from_rgb(170, 40, 35));
            }
            if ui.add_enabled(n > 0 && self.unread == 0, button).on_hover_text(tr("Undo brings all of it back at once", "Undo brings all of it back at once")).clicked() {
                if self.place == Place::Map && !self.sure {
                    self.sure = true;
                } else {
                    (self.go, self.sure) = (true, false);
                }
            }
        });
        if !open {
            self.close();
        }
    }

    /// Each frame: what is there is counted now and then, and what was asked for is done.
    pub fn tick(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>, roots: Option<&Roots>, lib: &Library) {
        if !self.open {
            return;
        }
        let (Some(assets), Some(roots)) = (assets, roots) else { return };
        if std::mem::take(&mut self.go) {
            // (counted anew: the map may have changed since)
            self.look_now(ed, assets, lib);
            let n = erase(ed, roots, self.chosen());
            ed.toast(format!("{} {n}", tr("Deleted (Undo brings it back):", "Deleted (Undo brings it back):")));
            self.looked = None;
            if self.place == Place::Selected {
                (self.place, self.area.drawing) = (Place::Marked, true);
            }
        }
        if self.area.drag.is_none() && self.looked.is_none_or(|t| t.elapsed().as_millis() > 500) {
            self.look_now(ed, assets, lib);
            self.looked = Some(std::time::Instant::now());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(520));
    }

    fn look_now(&mut self, ed: &Editor, assets: &mut Assets, lib: &Library) {
        let zone = self.area.zone.clone();
        if self.place == Place::Marked && zone.is_none() {
            (self.found, self.unread) = (Found::new(), 0);
            return;
        }
        let holds = |p: DVec2| zone.as_ref().is_some_and(|z| z.holds(p));
        (self.found, self.unread) = look(ed, assets, lib, &mut self.known, self.place, &holds);
    }
}

fn dot(painter: &egui::Painter, p: Option<egui::Pos2>, view: egui::Rect, c: Color32) -> bool {
    let Some(p) = p.filter(|p| view.contains(*p)) else { return false };
    painter.circle(p, 5.0, c, Stroke::new(1.5, Color32::BLACK));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zone::plan::Zone;

    /// A street with a house, a tree and a sign beside it, and a second house far off.
    fn town(tag: &str) -> (Editor, Assets, std::path::PathBuf, Roots) {
        let (mut ed, mut a, d, _) = crate::editor::photo_street_tests::built(tag, &crate::editor::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
        let roots = a.roots();
        for (name, w, h) in [("Casa", 8.0, 5.0), ("Cartel", 0.2, 3.0)] {
            let dir = d.join("content/Sceneryobjects/Prueba/model");
            std::fs::create_dir_all(&dir).unwrap();
            // (a box standing on the ground)
            let (r, h) = (w as f32 / 2.0, h as f32);
            let positions = [0.0, h].into_iter().flat_map(|z| [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(x, y)| glam::Vec3::new(x, y, z))).collect();
            let faces = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]].map(|v: [u32; 4]| openmapper_mesh::Face { verts: v.to_vec(), uvs: vec![glam::Vec2::ZERO; 4], ..Default::default() }).to_vec();
            let (bytes, _) = openmapper_mesh::export::to_o3d(&openmapper_mesh::Mesh { positions, faces, ..Default::default() }, &[Default::default()]);
            std::fs::write(dir.join(format!("{name}.o3d")), bytes).unwrap();
            std::fs::write(dir.with_file_name(format!("{name}.sco")), format!("[friendlyname]\n{name}\n\n[mesh]\n{name}.o3d\n")).unwrap();
        }
        for (file, x, y) in [("Casa", 250.0, 80.0), ("Cartel", 240.0, 72.0), ("Casa", 520.0, 220.0)] {
            let at = DVec2::new(x, y);
            let k = crate::doc::tile_of(at);
            let doc = ed.doc.as_mut().unwrap();
            let id = doc.new_id();
            let p = at - tile_origin(k);
            doc.tiles.get_mut(&k).unwrap().tile.objects.push(omsi_map::MapObject { file: format!("Sceneryobjects\\Prueba\\{file}.sco"), id, pos: [p.x, p.y, 0.0], ..Default::default() });
        }
        for f in ["Casa", "Cartel"] { assert!(a.object_wait(&format!("Sceneryobjects\\Prueba\\{f}.sco"), 5000).is_some()) }
        (ed, a, d, roots)
    }

    #[test]
    fn only_the_kinds_asked_for_go_and_undo_brings_them_back() {
        let (mut ed, mut a, d, roots) = town("erase");
        let lib = Library::default();
        let count = |ed: &Editor| { let t = &ed.doc.as_ref().unwrap().tiles; (t.values().map(|t| t.tile.objects.len()).sum::<usize>(), t.values().map(|t| t.tile.splines.iter().filter(|s| !s.deleted).count()).sum::<usize>()) };
        for t in ed.doc.as_ref().unwrap().tiles.values() { for s in &t.tile.splines { a.spline_wait(&s.file, 5000); } for o in &t.tile.objects { a.object_wait(&o.file, 5000); } }
        let before = count(&ed);
        let mut z = EraseUi { open: true, place: Place::Marked, ..Default::default() };
        z.area.zone = Some(Zone::new(DVec2::new(205.0, 65.0), DVec2::new(305.0, 155.0), DVec2::X));
        z.look_now(&ed, &mut a, &lib);
        let n = |z: &EraseUi, w| z.found.get(&w).map_or(0, Vec::len);
        assert_eq!((n(&z, What::Buildings), n(&z, What::Rest), n(&z, What::Streets), z.unread), (1, 1, 0, 0));
        // the house of the rectangle, alone
        z.what.insert(What::Buildings);
        assert_eq!(erase(&mut ed, &roots, z.chosen()), 1);
        assert_eq!(count(&ed), (before.0 - 1, before.1));
        ed.undo();
        assert_eq!(count(&ed), before);
        // every street with its junctions, off the whole map: what stands beside them stays
        (z.place, z.what) = (Place::Map, [What::Streets].into());
        z.look_now(&ed, &mut a, &lib);
        assert_eq!(n(&z, What::Buildings), 2);
        assert!(n(&z, What::Streets) > 12);
        erase(&mut ed, &roots, z.chosen());
        assert_eq!(count(&ed).1, 0);
        z.look_now(&ed, &mut a, &lib);
        assert_eq!((n(&z, What::Buildings), n(&z, What::Rest) > 0, n(&z, What::Streets)), (2, true, 0));
        ed.undo();
        assert_eq!(count(&ed), before, "one undo");
        // of what is selected, only that
        ed.select_all();
        (z.place, z.what) = (Place::Selected, What::ALL.into_iter().collect());
        z.look_now(&ed, &mut a, &lib);
        erase(&mut ed, &roots, z.chosen());
        assert_eq!(count(&ed), (0, 0));
        ed.undo();
        assert_eq!(count(&ed), before, "all of it, one undo");
        let _ = std::fs::remove_dir_all(d);
    }

    /// The window and what it marks, to look at (`LOOK_OUT=dir`).
    #[test]
    fn window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let (ed, mut a, d, _) = town("eraselook");
        let mut z = EraseUi { open: true, place: Place::Marked, what: [What::Buildings, What::Rest].into(), map: ed.doc.as_ref().map(|d| d.dir.clone()), ..Default::default() };
        z.area.zone = Some(Zone::new(DVec2::new(205.0, 65.0), DVec2::new(305.0, 155.0), DVec2::X));
        z.look_now(&ed, &mut a, &Library::default());
        let mut cam = Camera::default();
        cam.jump_to(DVec3::new(255.0, 110.0, 0.0), 160.0);
        let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 560.0));
        crate::editor::look_tests::look_ui(&format!("{out}/borrar.png"), 900, 560, |ctx| {
            z.paint(ctx, &ed, &cam, view);
            z.window(ctx, &ed);
        });
        let _ = std::fs::remove_dir_all(d);
    }
}
