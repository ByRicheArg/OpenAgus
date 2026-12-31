//! "Parked buses": which buses, how they stand and where, seen on the map before they are put.

use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::camera::Camera;
use crate::editor::{Editor, Tool};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::parked::{self, outline, places, Bus, Order, Place};
use crate::theme::pal;
use crate::traffic::catalogue::Item;
use crate::ui_ambience::{bus_box, fleet, paint_box};
use crate::ui_area::Area;

type Choice = (String, Option<usize>);
type Made = Vec<(Choice, Result<Bus, String>)>;

/// What is done with them once they are made.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Fill,
    Hand,
}

pub struct ParkedUi {
    pub open: bool,
    pub area: Area,
    order: Order,
    buses: Vec<Choice>,
    fleet: Option<Vec<Item>>,
    paints: BTreeMap<String, Vec<String>>,
    find: String,
    ready: BTreeMap<Choice, Bus>,
    making: Option<(Receiver<Made>, Then)>,
    error: Option<String>,
    put: Option<usize>,
    /// Files new to the catalogue, for the application to take.
    pub news: Vec<String>,
}

impl Default for ParkedUi {
    fn default() -> Self {
        ParkedUi { open: false, area: Area::default(), order: Order::default(), buses: vec![(crate::ugarte::REL.into(), Some(5)), (crate::ugarte::REL.into(), Some(4))], fleet: None, paints: BTreeMap::new(), find: String::new(), ready: BTreeMap::new(), making: None, error: None, put: None, news: Vec::new() }
    }
}

/// A bus's width and length, until it is made and known.
const ABOUT: DVec2 = DVec2::new(3.1, 11.2);

impl ParkedUi {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.area.drawing = self.open && self.area.zone.is_none();
        self.put = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.area.cancel();
    }

    pub fn cancel(&mut self) -> bool {
        self.open && self.area.cancel()
    }

    pub fn press(&mut self, p: Option<DVec3>, along: DVec2, near: impl Fn(DVec2) -> bool) -> bool {
        self.open && self.area.press(p, along, near)
    }

    fn sizes(&self) -> Vec<DVec2> {
        self.buses.iter().map(|b| self.ready.get(b).map_or(ABOUT, |b| b.hi - b.lo)).collect()
    }

    fn places(&self) -> Vec<Place> {
        self.area.zone.as_ref().map(|z| places(z, &self.sizes(), &self.order)).unwrap_or_default()
    }

    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &Camera, view: egui::Rect) {
        if !self.open { return }
        let (all, sizes) = (self.places(), self.sizes());
        self.area.paint(ctx, ed, cam, view, |painter, at| {
            if self.put.is_some() { return }
            for p in all.iter().take(1500) {
                let c = outline(p, sizes[p.bus]).map(at);
                if let [Some(a), Some(b), Some(c), Some(d)] = c {
                    painter.add(egui::Shape::convex_polygon(vec![a, b, c, d], Color32::from_rgba_unmultiplied(230, 120, 50, 70), Stroke::new(1.5, Color32::from_rgb(240, 150, 70))));
                    painter.line_segment([a, b], Stroke::new(4.0, Color32::from_rgb(120, 230, 160)));
                }
            }
        });
    }

    pub fn window(&mut self, ctx: &egui::Context, roots: Option<&Roots>) {
        if !self.open { return }
        let mut open = true;
        let mut then = None;
        let all = self.places();
        egui::Window::new(icons::labelled(Icon::Bus, tr("Parked buses", "Parked buses"))).id(egui::Id::new("parked window")).open(&mut open).default_width(430.0).show(ctx, |ui| {
            let Some(roots) = roots else { return };
            ui.label(RichText::new(tr("For garages, terminals and the ends of the lines. They stand still, are light, and look as the ones that drive.", "For garages, terminals and the ends of the lines. They stand still, are light, and look as the ones that drive.")).color(pal().text_dim));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("1. Which buses", "1. Which buses")).strong());
            let list = self.fleet.get_or_insert_with(|| fleet(roots));
            let mut gone = None;
            let more = self.buses.len() > 1;
            for (i, b) in self.buses.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if let Some(Some(f)) = bus_box(ui, ("parked bus", i), list, &mut self.find, Some(b), tr("Choose a bus", "Choose a bus")) { *b = (f, None) }
                    let paints = self.paints.entry(b.0.clone()).or_insert_with(|| crate::light_copy::paints(roots, &b.0));
                    paint_box(ui, ("parked paint", i), paints, b);
                    if more && ui.button(Icon::Close.text(14.0)).on_hover_text(tr("Take it off the list", "Take it off the list")).clicked() { gone = Some(i) }
                });
            }
            if let Some(i) = gone { self.buses.remove(i); }
            if self.buses.len() < 12 && ui.button(icons::labelled(Icon::Add, tr("Another one, mixed in", "Another one, mixed in"))).clicked() {
                // (the next paint of the last one)
                let (f, p) = self.buses.last().cloned().unwrap_or((crate::ugarte::REL.into(), None));
                let n = self.paints.get(&f).map_or(0, Vec::len);
                self.buses.push((f, p.map(|p| (p + 1) % n.max(1)).or((n > 0).then_some(0))));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr("2. How they stand", "2. How they stand")).strong());
            let o = &mut self.order;
            ui.horizontal(|ui| {
                for (s, n) in [(90.0, tr("Side by side", "Side by side")), (60.0, "60°"), (45.0, "45°"), (0.0, tr("In a line", "In a line"))] { ui.selectable_value(&mut o.slant, s, n); }
            });
            ui.horizontal(|ui| {
                crate::ui::check(ui, &mut o.across, tr("Rows the other way", "Rows the other way"));
                crate::ui::check(ui, &mut o.turned, tr("Facing the other way", "Facing the other way"));
            });
            egui::Grid::new("parked grid").num_columns(2).show(ui, |ui| {
                ui.label(tr("Between buses", "Between buses"));
                ui.add(egui::Slider::new(&mut o.gap, 0.3..=5.0).suffix(" m").max_decimals(1));
                ui.end_row();
                ui.label(tr("Between rows", "Between rows"));
                ui.add(egui::Slider::new(&mut o.aisle, 0.3..=20.0).suffix(" m").max_decimals(1));
                ui.end_row();
                ui.label(tr("How full", "How full"));
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut o.full, 5..=100).suffix(" %"));
                    if ui.button(tr("Shuffle", "Shuffle")).clicked() { o.seed = o.seed.wrapping_add(1) }
                });
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("3. Where", "3. Where")).strong());
            if self.area.drawing {
                ui.colored_label(pal().accent, tr("Drag a rectangle on the map. Its corners can be moved afterwards.", "Drag a rectangle on the map. Its corners can be moved afterwards."));
            } else if ui.button(tr("Mark another place", "Mark another place")).clicked() {
                (self.area.drawing, self.put) = (true, None);
            }
            if self.area.zone.is_some() {
                if all.is_empty() { ui.colored_label(pal().warn, tr("No bus fits in there", "No bus fits in there")); } else { ui.label(format!("{} {}", tr("Buses that fit:", "Buses that fit:"), all.len())); }
            }
            ui.add_space(4.0);
            if self.making.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Making the light copies of the buses…", "Making the light copies of the buses…"));
                });
            } else {
                ui.horizontal(|ui| {
                    if ui.add_enabled(!all.is_empty() && self.put.is_none(), egui::Button::new(icons::labelled(Icon::Bus, tr("Put them there", "Put them there")))).clicked() { then = Some(Then::Fill) }
                    if ui.button(tr("One by one, by hand", "One by one, by hand")).on_hover_text(tr("The first bus of the list, placed with a click like any other object", "The first bus of the list, placed with a click like any other object")).clicked() { then = Some(Then::Hand) }
                });
            }
            if let Some(e) = &self.error { ui.colored_label(pal().error, e); }
            if let Some(n) = self.put { ui.colored_label(pal().ok, format!("{} {n}", tr("Buses put:", "Buses put:"))); }
        });
        self.open = open;
        if !open { self.area.cancel(); }
        if let (Some(t), Some(roots)) = (then, roots.cloned()) {
            let want: Vec<Choice> = self.buses.iter().filter(|b| !self.ready.contains_key(b)).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            let (tx, rx) = std::sync::mpsc::channel();
            (self.making, self.error) = (Some((rx, t)), None);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(want.into_iter().map(|b| { let r = crate::light_copy::object(&roots, &b.0, b.1); (b, r) }).collect());
                ctx.request_repaint();
            });
        }
    }

    pub fn tick(&mut self, ed: &mut Editor, assets: Option<&mut Assets>) {
        let Some((made, then)) = self.making.as_ref().and_then(|(rx, t)| rx.try_recv().ok().map(|m| (m, *t))) else { return };
        self.making = None;
        for (c, r) in made {
            match r {
                Ok(b) => { self.news.push(b.file.clone()); self.ready.insert(c, b); }
                Err(e) => self.error = Some(e),
            }
        }
        let buses: Vec<Bus> = self.buses.iter().filter_map(|b| self.ready.get(b).cloned()).collect();
        if buses.len() < self.buses.len() { return }
        match then {
            // (their sizes are known now)
            Then::Fill => if let Some(a) = assets {
                let all = self.places();
                self.put = Some(parked::put(ed, a, &all, &buses));
            },
            Then::Hand => {
                self.area.cancel();
                ed.set_tool(Tool::Objects);
                ed.object_type = Some(buses[0].file.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn parked_window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let d = std::env::temp_dir().join("oa-parked-none");
        let roots = Roots { omsi: d.clone(), content: d };
        let mut w = ParkedUi { open: true, ..Default::default() };
        w.area.zone = Some(crate::zone::plan::Zone::new(DVec2::ZERO, DVec2::new(45.0, 40.0), DVec2::X));
        crate::editor::look_tests::look_ui(&format!("{out}/estacionados-ventana.png"), 520, 520, |ctx| w.window(ctx, Some(&roots)));
    }
}
