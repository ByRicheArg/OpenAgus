//! Buildings for a zone (the bar's own button, Map menu): a rectangle dragged out on the map
//! itself, what open data has there looked up and shown before anything is made, and the
//! houses put down as one undo step. Only inside the rectangle, and never on what the map
//! has already.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::theme::pal;
use crate::ui_area::Area;
use crate::zone::uses::{Use, Uses, CELL};
use crate::zone::plan::{self, Corners, Found, Lot, Options, Progress, Zone};
use crate::zone::shelf::{self, Front, Shelf};
use crate::zone::{self, site::Site};

enum Job {
    /// The map's own models read first, how many are left: then looked up, or put.
    Read(usize, Next),
    Look(Arc<Progress>, Receiver<Result<Found, String>>),
    Make(Arc<Progress>, Vec<Lot>, Receiver<Result<Vec<Option<String>>, String>>),
}

enum Next {
    /// (with the objects of the user's folder, if they are to be the buildings)
    Look(Vec<String>, Vec<String>),
    Put(Vec<Lot>, Vec<Option<String>>),
    LineUp,
}

#[derive(Default)]
pub struct ZoneUi {
    pub open: bool,
    /// Whole blocks were asked for instead (the app opens them in this window's place).
    pub swap: bool,
    pub area: Area,
    /// The map the rectangle is on.
    map: Option<PathBuf>,
    opt: Options,
    /// The user's own folder of objects the buildings are taken from (where it is on the disk) and
    /// how many it has; the side of theirs that goes to the street. The folder is kept.
    pub folder: Option<String>,
    held: Option<(String, usize)>,
    front: Front,
    choose: bool,
    job: Option<Job>,
    found: Option<Found>,
    status: Option<(String, bool)>,
    /// Asked for: look the zone up; make what was found (the app has the assets).
    look: bool,
    make: bool,
    gates: bool,
    /// The buildings there already brought up to their streets.
    line_up: bool,
    /// Along a bus line instead of a rectangle, and how many tiles the map lacks there.
    pub along: crate::ui_area::AlongLine,
    lacks: usize,
    /// What goes where, painted on the map; the brush in the hand (none; what it paints, or
    /// wipes), how broad it is, whether a click takes a whole side of a block, whether its
    /// button is down.
    pub uses: Uses,
    brush: Option<Option<Use>>,
    broad: f64,
    side: bool,
    down: bool,
    /// Where the brush last was in the stroke being made.
    last: Option<DVec2>,
    /// Where a side was clicked (the app has the assets).
    sided: Option<DVec2>,
    /// The filling stations among the installation's objects, and out of how many they were looked for.
    pumps: (usize, Vec<String>),
}

/// The two ways to say where buildings go, at the top of the window: a zone or a line, or whole
/// blocks. Whether the other one was asked for.
pub fn how(ui: &mut egui::Ui, blocks: bool, busy: bool) -> bool {
    let mut other = false;
    ui.add_enabled_ui(!busy, |ui| ui.horizontal(|ui| {
        let zone = ui.selectable_label(!blocks, tr("A zone or a line", "A zone or a line")).on_hover_text(tr("Houses, shops, factories and flats as the neighbourhood has them", "Houses, shops, factories and flats as the neighbourhood has them"));
        let whole = ui.selectable_label(blocks, tr("Whole blocks of flats", "Whole blocks of flats")).on_hover_text(tr("Blocks picked with a click and filled with flats wall to wall, with balconies", "Blocks picked with a click and filled with flats wall to wall, with balconies"));
        other = if blocks { zone.clicked() } else { whole.clicked() };
    }));
    ui.separator();
    other
}

impl ZoneUi {
    /// The user's models of filling stations, looked for once for each catalogue.
    pub fn know(&mut self, lib: &crate::library::Library) {
        if self.open && self.pumps.0 != lib.assets.len() {
            let mut all: Vec<String> = lib.assets.iter().filter(|a| a.category == crate::library::Category::Objects && zone::fuel::is_station(&a.rel)).map(|a| a.rel.clone()).collect();
            all.sort_by_key(|f| (!f.to_lowercase().contains("estacion"), f.len()));
            all.truncate(16);
            self.pumps = (lib.assets.len(), all);
        }
    }

    /// The bar's button: the window, with the rectangle to draw when there is none.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.area.drag = None;
        self.area.drawing = self.open && self.area.zone.is_none();
    }

    /// Esc: the rectangle being drawn is let go. Whether there was one.
    pub fn cancel(&mut self) -> bool {
        if self.open && self.brush.take().is_some() { return true }
        self.open && self.area.cancel()
    }

    /// The left button went down on the map (see [`Area::press`]). Whether the zone takes it.
    pub fn press(&mut self, p: Option<DVec3>, along: DVec2, near: impl Fn(DVec2) -> bool) -> bool {
        if !self.open || self.job.is_some() {
            return false;
        }
        if self.brush.is_some() {
            (self.down, self.last) = (true, None);
            if let Some(p) = p.map(|p| p.truncate()) {
                if self.side { self.sided = Some(p) } else { self.stroke(p) }
            }
            return true;
        }
        if !self.area.press(p, along, near) {
            return false;
        }
        self.found = None;
        self.status = None;
        true
    }

    /// The pointer moved to `p` on the map.
    pub fn moved(&mut self, p: Option<DVec3>) {
        if let (true, false, Some(p)) = (self.down, self.side, p) { self.stroke(p.truncate()) }
        self.area.moved(p);
    }

    /// The button came up. Whether the drag was the zone's.
    pub fn release(&mut self) -> bool {
        if std::mem::take(&mut self.down) {
            self.keep_uses();
            return true;
        }
        self.area.release()
    }

    fn stroke(&mut self, p: DVec2) {
        if let Some(what) = self.brush {
            // (a quick hand leaves no gaps)
            let (r, from) = (self.broad.max(6.0) * 0.5, self.last.replace(p).unwrap_or(p));
            let n = (from.distance(p) / (r * 0.5)).ceil().clamp(1.0, 400.0) as usize;
            for i in 1..=n {
                if self.uses.paint(from.lerp(p, i as f64 / n as f64), r, what) { self.found = None }
            }
        }
    }

    /// A building was changed by hand: those kept are read again.
    pub fn uses_again(&mut self) {
        if let Some(m) = &self.map { self.uses.kept = Uses::load(m).kept }
    }

    fn keep_uses(&mut self) {
        if let Some(m) = &self.map { self.uses.save(m) }
        self.opt.uses = Arc::new(self.uses.clone());
    }

    /// The rectangle over the view, and what was found in it.
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, view: egui::Rect) {
        if !self.open || (self.area.zone.is_none() && self.uses.is_empty()) {
            return;
        }
        self.area.paint(ctx, ed, cam, view, |painter, at| {
            for (p, long, what) in self.uses.rows() {
                let n = (long / 24.0).ceil().max(1.0) as usize;
                let [r, g, b] = what.colour();
                for i in 0..n {
                    let (x0, x1) = (p.x + long * i as f64 / n as f64, p.x + long * (i + 1) as f64 / n as f64);
                    let q: Vec<_> = [(x0, p.y), (x1, p.y), (x1, p.y + CELL), (x0, p.y + CELL)].iter().filter_map(|(x, y)| at(DVec2::new(*x, *y))).collect();
                    if q.len() == 4 && q.iter().any(|p| view.contains(*p)) { painter.add(egui::Shape::convex_polygon(q, Color32::from_rgba_unmultiplied(r, g, b, 95), Stroke::NONE)); }
                }
            }
            if let Some(f) = &self.found {
                for l in f.lots.iter().take(3000) {
                    for r in l.rings() {
                        let pts: Vec<_> = r.iter().filter_map(|p| at(*p)).collect();
                        if pts.len() == r.len() && pts.iter().any(|p| view.contains(*p)) {
                            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, Color32::from_rgb(90, 200, 255))));
                        }
                    }
                }
            }
        });
    }

    /// The window. `place`: where the map lies on the Earth. Whether the place's window is
    /// asked for.
    pub fn window(&mut self, ctx: &egui::Context, ed: &Editor, place: Option<Georef>) -> bool {
        let map = ed.doc.as_ref().map(|d| d.dir.clone());
        if map != self.map {
            self.stop();
            *self = ZoneUi { opt: self.opt.clone(), folder: self.folder.take(), front: self.front, open: self.open, area: Area { drawing: self.open, ..Default::default() }, along: self.along.clone(), broad: 24.0, uses: map.as_deref().map(Uses::load).unwrap_or_default(), map, ..Default::default() };
            self.opt.uses = Arc::new(self.uses.clone());
        }
        if !self.open {
            return false;
        }
        let mut open = true;
        let mut place_window = false;
        egui::Window::new(icons::labelled(Icon::Building, tr("Buildings of a zone…", "Здания участка…").trim_end_matches('…'))).id(egui::Id::new("building zone window")).open(&mut open).default_width(400.0).resizable(true).vscroll(true).show(ctx, |ui| {
            self.swap |= how(ui, false, self.job.is_some());
            if place.is_none() {
                ui.label(tr("The map has no place on the Earth yet. Find it first in the real place window; then the buildings of that place can be put on it.", "У карты ещё нет места на Земле. Сначала найдите его в окне реального места, и тогда на карту можно будет поставить здания этого места."));
                if ui.button(icons::labelled(Icon::Satellite, tr("Real place: satellite, terrain, OSM…", "Реальное место: спутник, рельеф, OSM…"))).clicked() {
                    place_window = true;
                }
                return;
            }
            let busy = self.job.is_some();
            // 1. the rectangle
            ui.horizontal(|ui| {
                let text = tr("Mark a zone", "Выделить участок");
                if ui.add_enabled(!busy, egui::Button::new(icons::labelled(Icon::Polygon, text)).selected(self.area.drawing)).clicked() {
                    self.area.drawing = !self.area.drawing;
                }
                if let Some(z) = self.area.zone.as_ref().filter(|z| z.line.is_none()) {
                    let s = z.size.abs();
                    ui.label(format!("{:.0} × {:.0} m", s.x, s.y));
                }
                let was = self.along.on;
                ui.add_enabled_ui(!busy, |ui| crate::ui::check(ui, &mut self.along.on, tr("Along a bus line", "Along a bus line"))).inner.on_hover_text(tr("The blocks a line runs by, stretch by stretch, instead of a rectangle", "The blocks a line runs by, stretch by stretch, instead of a rectangle"));
                if was != self.along.on {
                    self.found = None;
                    self.brush = None;
                    self.area.zone = if self.along.on { self.along.zone() } else { None };
                    self.area.drawing = !self.along.on;
                }
            });
            if self.along.on && ui.add_enabled_ui(!busy, |ui| self.along.ui(ui, self.lacks)).inner {
                self.found = None;
                self.area.zone = self.along.zone();
            }
            if self.area.drawing {
                ui.label(RichText::new(tr("Drag a rectangle on the map. Buildings appear only inside it; its corners can be moved afterwards.", "Протяните прямоугольник на карте. Здания появятся только внутри него; потом можно подвинуть его углы.")).color(pal().accent));
            }
            if self.opt.rows { ui.add_enabled_ui(!busy, |ui| self.painting(ui)); }
            ui.separator();
            // 2. where they come from, and how they look
            let before = (self.opt.clone(), self.folder.clone(), self.front);
            ui.add_enabled_ui(!busy, |ui| self.sources(ui));
            ui.add_enabled_ui(!busy, |ui| {
                let made = self.folder.is_none();
                let o = &mut self.opt;
                if made {
                ui.add(egui::Slider::new(&mut o.shops, 0..=100).suffix(" %").text(tr("shops with a roller shutter", "магазинов с рольставнями")));
                ui.add(egui::Slider::new(&mut o.two_floors, 0..=100).suffix(" %").text(tr("two-storey houses, where the height is not known", "двухэтажных домов, где высота неизвестна")));
                }
                crate::ui::check(ui, &mut o.heights, tr("Google's estimated heights", "Высоты по оценке Google")).on_hover_text(tr("Heights Google estimated from satellite pictures, good to a metre or two. The first time in a region some ten megabytes are downloaded.", "Высоты, которые Google оценил по спутниковым снимкам, с точностью до метра-двух. В первый раз в регионе скачивается около десяти мегабайт."));
                ui.horizontal(|ui| {
                    ui.label(tr("leave out smaller ones", "меньшие пропустить"));
                    ui.add(egui::DragValue::new(&mut o.smallest).range(5.0..=200.0).speed(0.5).max_decimals(0).suffix(" m²"));
                });
                crate::ui::check(ui, &mut o.rows, tr("Whole blocks, wall to wall along the footway", "Whole blocks, wall to wall along the footway")).on_hover_text(tr("The fronts follow the footway's line on your map, bends and corners included, and the middle of the block stays empty. How tall each one is, what it is for and which plots have nothing on them comes from the real buildings there. Off: each roof of the data where it lies", "The fronts follow the footway's line on your map, bends and corners included, and the middle of the block stays empty. How tall each one is, what it is for and which plots have nothing on them comes from the real buildings there. Off: each roof of the data where it lies"));
                if o.rows {
                    ui.indent("rows", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr("Corners", "Corners"));
                            for (c, n) in [(Corners::Mixed, tr("mixed", "mixed")), (Corners::Cut, tr("cut off", "cut off")), (Corners::Square, tr("square", "square"))] {
                                ui.selectable_value(&mut o.corners, c, n);
                            }
                        });
                        ui.add(egui::Slider::new(&mut o.deep, 6.0..=20.0).fixed_decimals(0).suffix(" m").text(tr("how deep the houses are", "how deep the houses are")));
                        ui.add(egui::Slider::new(&mut o.gardens, 0..=100).suffix(" %").text(tr("houses with a garden before them, away from the centre", "houses with a garden before them, away from the centre")));
                        ui.add(egui::Slider::new(&mut o.vacant, 0..=60).suffix(" %").text(tr("more empty plots, besides the real ones", "more empty plots, besides the real ones"))).on_hover_text(tr("Where the data has a gap in a row there is one already: behind a wall, iron sheets or wire, with weeds, or with flats being built", "Where the data has a gap in a row there is one already: behind a wall, iron sheets or wire, with weeds, or with flats being built"));
                        crate::ui::check(ui, &mut o.tall_behind, tr("Keep the tall buildings behind the row", "Keep the tall buildings behind the row")).on_hover_text(tr("Those of four storeys and more, that are seen over the houses", "Those of four storeys and more, that are seen over the houses"));
                        crate::ui::check(ui, &mut o.stations, tr("Filling stations where they really are", "Filling stations where they really are")).on_hover_text(tr("OpenStreetMap says where each is and its brand; the ones you have installed (YPF, Shell, Axion...) are put there", "OpenStreetMap says where each is and its brand; the ones you have installed (YPF, Shell, Axion...) are put there"));
                        crate::ui::check(ui, &mut o.anew, tr("Make those already made here anew", "Make those already made here anew")).on_hover_text(tr("The buildings Open Agus made in the zone go and new ones come, all in one undo step: for after a street was moved or widened. What you put by hand stays", "The buildings Open Agus made in the zone go and new ones come, all in one undo step: for after a street was moved or widened. What you put by hand stays"));
                    });
                }
                if !o.rows { ui.horizontal(|ui| {
                    crate::ui::check(ui, &mut o.to_street, tr("Up against the street", "Up against the street")).on_hover_text(tr("Each building is turned square to its street, its front put on the footway's line, and those side by side wall to wall. One behind another is only turned", "Each building is turned square to its street, its front put on the footway's line, and those side by side wall to wall. One behind another is only turned"));
                    ui.add_enabled_ui(o.to_street, |ui| {
                        ui.label(tr("up to", "up to"));
                        ui.add(egui::DragValue::new(&mut o.reach).range(2.0..=30.0).speed(0.2).max_decimals(0).suffix(" m")).on_hover_text(tr("One further than this from the street stays where it is, as a school or a factory in its grounds", "One further than this from the street stays where it is, as a school or a factory in its grounds"));
                    });
                }); }
                ui.horizontal(|ui| {
                    ui.label(tr("Variation ", "Вариант "));
                    ui.add(egui::DragValue::new(&mut o.seed));
                });
            });
            if (&self.opt, &self.folder, self.front) != (&before.0, &before.1, before.2) {
                self.found = None;
            }
            ui.separator();
            // 3. look, then make
            match &self.job {
                Some(Job::Look(p, _)) => {
                    let step = p.step.load(Ordering::Relaxed).min(2) + 1;
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} {step}/3", tr("Downloading…", "Скачивание…")));
                    });
                }
                Some(Job::Read(left, _)) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} {left}", tr("Reading the installation's models", "Читаю модели установки")));
                    });
                }
                Some(Job::Make(p, lots, _)) => {
                    let n = p.done.load(Ordering::Relaxed);
                    ui.add(egui::ProgressBar::new(n as f32 / lots.len().max(1) as f32).text(format!("{n} / {}", lots.len())));
                }
                None => {}
            }
            if busy {
                if ui.button(tr("Cancel", "Отмена")).clicked() {
                    self.stop();
                }
                return;
            }
            let area = self.area.zone.as_ref().map(|z| z.area()).unwrap_or(0.0);
            let too_big = area > plan::LARGEST;
            if ui.add_enabled(self.area.zone.is_some() && !too_big && self.found.is_none(), egui::Button::new(icons::labelled(Icon::Search, tr("Look for buildings", "Найти здания")))).clicked() {
                self.look = true;
            }
            if too_big {
                ui.colored_label(pal().error, tr("Too large: mark a zone of up to 1 km².", "Слишком большой: выделите участок до 1 км²."));
            }
            if let Some(f) = &self.found {
                egui::Grid::new("zone found").num_columns(2).show(ui, |ui| {
                    let mut row = |name: &str, n: usize, strong: bool| {
                        let t = RichText::new(name);
                        ui.label(if strong { t.strong() } else { t });
                        ui.label(RichText::new(n.to_string()).strong());
                        ui.end_row();
                    };
                    row(tr("To be put", "Будет поставлено"), f.lots.len(), true);
                    row(tr("Left out: something stands there already", "Пропущено: там уже что-то стоит"), f.taken, false);
                    row(tr("Left out: in a street", "Пропущено: на дороге"), f.road, false);
                    if f.stations > 0 {
                        row(tr("Filling stations", "Filling stations"), f.stations, false);
                    }
                    if f.no_station > 0 {
                        row(tr("Filling stations there is no room for", "Filling stations there is no room for"), f.no_station, false);
                    }
                    if f.vacant > 0 {
                        row(tr("Empty plots", "Empty plots"), f.vacant, false);
                    }
                    if f.works > 0 {
                        row(tr("Flats being built", "Flats being built"), f.works, false);
                    }
                    if f.open > 0 {
                        row(tr("Left open: yards, squares, car parks", "Left open: yards, squares, car parks"), f.open, false);
                    }
                    if let Some(n) = f.shelf.filter(|_| self.opt.rows) {
                        row(tr("Buildings in the folder", "Buildings in the folder"), n, false);
                        row(tr("Of them put", "Of them put"), f.lots.iter().filter(|l| l.object.is_some()).count(), false);
                    } else if let Some(n) = f.shelf {
                        row(tr("Left out: nothing in the folder is of that size", "Left out: nothing in the folder is of that size"), f.empty, false);
                        row(tr("Buildings in the folder", "Buildings in the folder"), n, false);
                    }
                    row(tr("Height measured", "Высота измерена"), f.known, false);
                    row(tr("Google's estimated heights", "Высоты по оценке Google"), f.estimated, false);
                    row(tr("Height guessed", "Высота по догадке"), f.guessed, false);
                });
                if f.shelf == Some(0) {
                    ui.colored_label(pal().error, tr("No object of that folder is a building: they are too small, or they are trees, signs or pieces of street.", "No object of that folder is a building: they are too small, or they are trees, signs or pieces of street."));
                }
                if let Some(e) = &f.no_heights {
                    ui.weak(format!("{} ({e})", tr("Google's heights could not be had: usual heights are used.", "Высоты Google получить не удалось: взяты обычные высоты.")));
                }
                if ui.add_enabled(!f.lots.is_empty(), egui::Button::new(RichText::new(tr("Make the buildings (one undo step)", "Построить здания (один шаг отмены)")).strong())).clicked() {
                    self.make = true;
                }
            }
            if let (Some(z), Some(g)) = (self.area.zone.clone(), place) {
                if ui.button(icons::labelled(Icon::Satellite, tr("See the place in Google Earth", "See the place in Google Earth"))).on_hover_text(tr("Opens in your browser, to compare", "Opens in your browser, to compare")).clicked() {
                    let (lo, hi) = z.bounds();
                    let (la, lo2) = g.lat_lon((lo + hi) * 0.5);
                    ctx.open_url(egui::OpenUrl::new_tab(format!("https://earth.google.com/web/@{la:.6},{lo2:.6},20a,{:.0}d,35y,0h,55t,0r", (hi - lo).max_element().clamp(120.0, 1500.0) * 1.3)));
                }
            }
            if ui.add_enabled(self.area.zone.is_some(), egui::Button::new(icons::labelled(Icon::Building, tr("Bring those already here up to the street", "Bring those already here up to the street")))).on_hover_text(tr("The buildings Open Agus made that stand in the zone: none is added or taken away. Other objects are left alone. One undo step", "The buildings Open Agus made that stand in the zone: none is added or taken away. Other objects are left alone. One undo step")).clicked() {
                self.line_up = true;
            }
            if ui.button(crate::icons::labelled(crate::icons::Icon::Road, tr("Garage entrances before the gates", "Въезды перед гаражными воротами"))).on_hover_text(tr("Before every garage gate of the buildings made here that has a kerb in front, all over the map. Where there is one already none is put", "Перед каждыми гаражными воротами построенных здесь зданий, перед которыми есть бордюр, по всей карте. Где уже есть, не ставится")).clicked() {
                self.gates = true;
            }
            if let Some((s, bad)) = &self.status {
                if *bad {
                    ui.colored_label(pal().error, s);
                } else {
                    ui.label(s);
                }
            }
            ui.separator();
            ui.label(RichText::new(zone::overture::CREDIT).small().color(pal().text_dim));
        });
        if !open {
            self.open = false;
            self.brush = None;
            self.area.drawing = false;
            self.area.drag = None;
            self.stop();
        }
        place_window
    }

    /// What goes where: the brush and what it paints with.
    fn painting(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.label(RichText::new(tr("What goes where", "What goes where")).strong()).on_hover_text(tr("Paint on the map what is to be built there. Where nothing is painted the real data decides. It is kept with the map; the game does not see it", "Paint on the map what is to be built there. Where nothing is painted the real data decides. It is kept with the map; the game does not see it"));
        ui.horizontal_wrapped(|ui| {
            for u in Use::ALL {
                let [r, g, b] = u.colour();
                let on = self.brush == Some(Some(u));
                let text = RichText::new(u.name()).color(Color32::BLACK);
                if ui.add(egui::Button::new(text).fill(Color32::from_rgb(r, g, b)).stroke(Stroke::new(if on { 3.0 } else { 0.0 }, pal().text_strong))).clicked() {
                    self.brush = if on { None } else { Some(Some(u)) };
                    self.area.drawing = false;
                }
            }
            if ui.selectable_label(self.brush == Some(None), icons::labelled(Icon::Delete, tr("Wipe", "Wipe"))).clicked() {
                self.brush = if self.brush == Some(None) { None } else { Some(None) };
                self.area.drawing = false;
            }
        });
        if self.brush.is_some() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.side, false, tr("Brush", "Brush")).on_hover_text(tr("Drag over the map", "Drag over the map"));
                ui.selectable_value(&mut self.side, true, tr("A whole side of a block", "A whole side of a block")).on_hover_text(tr("Click on a footway: that side, from corner to corner", "Click on a footway: that side, from corner to corner"));
                if !self.side { ui.add(egui::Slider::new(&mut self.broad, 8.0..=120.0).fixed_decimals(0).suffix(" m")); }
            });
        }
        if !self.uses.is_empty() {
            ui.horizontal(|ui| {
                if ui.add(egui::Slider::new(&mut self.opt.strict, 40..=100).suffix(" %").text(tr("of the plots follow it", "of the plots follow it"))).on_hover_text(tr("The rest are what the real data says, so that a street of shops has a house here and there", "The rest are what the real data says, so that a street of shops has a house here and there")).changed() { self.found = None }
                if ui.button(tr("Wipe all", "Wipe all")).clicked() {
                    self.uses.wipe();
                    self.keep_uses();
                    self.found = None;
                }
            });
        }
    }

    /// The folders chosen (kept as one text, a bar between them: no path has one).
    fn folders(&self) -> Vec<String> {
        self.folder.iter().flat_map(|f| f.split('|')).filter(|f| !f.is_empty()).map(str::to_string).collect()
    }

    /// The objects of all of them.
    fn files(&self, roots: &Roots) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in self.folders().iter().flat_map(|f| shelf::files(roots, Path::new(f))) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }

    /// Where the buildings come from: made with real fronts, or a folder of the user's objects.
    fn sources(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let r = ui.selectable_label(self.folder.is_none(), icons::labelled(Icon::Building, tr("Real fronts of Buenos Aires", "Real fronts of Buenos Aires")));
            if r.on_hover_text(tr("Made to the size of each building, with fronts from photographs", "Made to the size of each building, with fronts from photographs")).clicked() {
                self.folder = None;
            }
            let r = ui.selectable_label(self.folder.is_some(), icons::labelled(Icon::Open, tr("A folder of my objects…", "A folder of my objects…")));
            if r.on_hover_text(tr("Choose a folder of Sceneryobjects: all the buildings of the zone are taken from it and from the folders in it, and nothing else", "Choose a folder of Sceneryobjects: all the buildings of the zone are taken from it and from the folders in it, and nothing else")).clicked() {
                self.choose = true;
            }
        });
        let Some(f) = &self.folder else { return };
        let n = self.held.as_ref().filter(|h| h.0 == *f).map_or(0, |h| h.1);
        let all: Vec<String> = f.split('|').map(str::to_string).collect();
        let mut off = None;
        for (i, f) in all.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("×").on_hover_text(tr("Take this folder off", "Take this folder off")).clicked() {
                    off = Some(i);
                }
                let short = f.rfind("Sceneryobjects").map_or(f.as_str(), |k| f[k + 14..].trim_start_matches(['\\', '/']));
                ui.label(RichText::new(short).color(pal().text_dim)).on_hover_text(f);
            });
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Add another folder…", "Add another folder…")).clicked() {
                self.choose = true;
            }
            ui.label(RichText::new(format!("{n} .sco")).color(pal().text_dim));
        });
        if self.opt.rows {
            ui.add(egui::Slider::new(&mut self.opt.own, 0..=100).suffix(" %").text(tr("plots with one of my objects", "plots with one of my objects"))).on_hover_text(tr("The rest, and wherever none of yours goes, gets a house made to measure. Banks, schools, stations and other places of their own are left for you to put", "The rest, and wherever none of yours goes, gets a house made to measure. Banks, schools, stations and other places of their own are left for you to put"));
        }
        if let Some(i) = off {
            let left: Vec<String> = all.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).collect();
            self.folder = (!left.is_empty()).then(|| left.join("|"));
            self.found = None;
            return;
        }
        ui.horizontal(|ui| {
            ui.label(tr("Their front", "Their front")).on_hover_text(tr("Found by itself. If they come out with their back to the street, choose the side here and look again", "Found by itself. If they come out with their back to the street, choose the side here and look again"));
            let name = |f: Front| match f {
                Front::Seen => tr("found by itself", "found by itself"),
                Front::Ahead => tr("the object's front (+Y)", "the object's front (+Y)"),
                Front::Behind => tr("the object's back (−Y)", "the object's back (−Y)"),
                Front::Right => tr("the object's right (+X)", "the object's right (+X)"),
                Front::Left => tr("the object's left (−X)", "the object's left (−X)"),
            };
            egui::ComboBox::from_id_salt("shelf front").selected_text(name(self.front)).show_ui(ui, |ui| {
                for f in [Front::Seen, Front::Ahead, Front::Behind, Front::Right, Front::Left] {
                    ui.selectable_value(&mut self.front, f, name(f));
                }
            });
        });
    }

    /// A folder chosen on the disk.
    fn take_folder(&mut self, roots: &Roots, dir: &Path) {
        self.found = None;
        match shelf::named(roots, dir).map(|_| shelf::files(roots, dir)) {
            Some(files) if files.is_empty() => self.status = Some((tr("There are no objects (.sco) in that folder", "There are no objects (.sco) in that folder").into(), true)),
            Some(files) => {
                let _ = files;
                let dir = dir.to_string_lossy().to_string();
                let mut all = self.folders();
                if !all.contains(&dir) {
                    all.push(dir);
                }
                self.folder = Some(all.join("|"));
                self.held = None;
                self.status = None;
            }
            None => self.status = Some((tr("The folder has to be one inside OMSI's Sceneryobjects: the map could not find the objects otherwise", "The folder has to be one inside OMSI's Sceneryobjects: the map could not find the objects otherwise").to_string() + "\n" + &roots.omsi.join("Sceneryobjects").to_string_lossy(), true)),
        }
    }

    fn stop(&mut self) {
        if let Some(Job::Look(p, _) | Job::Make(p, _, _)) = self.job.take() {
            p.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Look the zone up, the map known.
    fn begin(&mut self, ctx: &egui::Context, g: Georef, z: Zone, site: Site, shelf: Option<(plan::Models, Front)>, pumps: plan::Models) {
        let (tx, rx) = channel();
        let p = Arc::new(Progress::default());
        let (o, q, c) = (self.opt.clone(), p.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(plan::work(&g, z, site, &o, shelf, &pumps, &q));
            c.request_repaint();
        });
        self.job = Some(Job::Look(p, rx));
    }

    /// Each frame: what was asked for is begun, what is done taken in.
    pub fn tick(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>, roots: Option<&Roots>, place: Option<Georef>) {
        let (Some(assets), Some(roots)) = (assets, roots) else { return };
        let map = ed.doc.as_ref().and_then(|d| d.dir.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "Shared".into());
        // (0.7.7 kept only its name on a map)
        if let Some(f) = self.folder.as_ref().filter(|f| f.to_lowercase().starts_with("sceneryobjects")) {
            self.folder = shelf::found_again(roots, f).map(|p| p.to_string_lossy().to_string());
        }
        if std::mem::take(&mut self.choose) {
            let start = self.folders().last().and_then(|f| Path::new(f).parent().map(Path::to_path_buf)).filter(|p| p.is_dir()).unwrap_or_else(|| roots.omsi.join("Sceneryobjects"));
            if let Some(d) = rfd::FileDialog::new().set_title(tr("A folder of objects for the buildings", "A folder of objects for the buildings")).set_directory(start).pick_folder() {
                self.take_folder(roots, &d);
            }
        }
        if self.open && self.along.on {
            if std::mem::take(&mut self.along.want_tiles) {
                let n = self.along.add_tiles(ed);
                self.status = Some((format!("{} {n}", tr("Tiles added:", "Tiles added:")), false));
            }
            if self.area.zone.is_none() { self.area.zone = self.along.zone() }
            self.lacks = self.along.missing(ed).len();
        }
        if let (Some(p), Some(what), Some(doc)) = (self.sided.take(), self.brush, ed.doc.as_ref()) {
            let r = DVec2::splat(170.0);
            let site = Site::read(doc, assets, p - r, p + r);
            match zone::rows::side_at(&site, p) {
                Some(ring) => { if self.uses.fill(&ring, what) { self.found = None } self.keep_uses() }
                None => self.status = Some((tr("There is no footway there: click nearer to one", "There is no footway there: click nearer to one").into(), true)),
            }
        }
        if self.folder.is_some() && self.held.as_ref().map(|h| &h.0) != self.folder.as_ref() {
            self.held = self.folder.clone().map(|f| (f, self.files(roots).len()));
        }
        if std::mem::take(&mut self.gates) {
            let n = ed.driveways_at_gates(assets, roots, None);
            self.status = Some((format!("{} {n}", tr("Garage entrances put:", "Поставлено въездов:")), false));
        }
        if std::mem::take(&mut self.line_up) {
            self.status = None;
            self.found = None;
            self.job = Some(Job::Read(0, Next::LineUp));
        }
        if std::mem::take(&mut self.look) {
            self.status = None;
            // (looked at again: more may have been put into it since)
            let files = self.files(roots);
            if let Some(f) = self.folder.clone() {
                self.held = Some((f, files.len()));
            }
            if self.folder.is_some() && files.is_empty() {
                self.status = Some((tr("There are no objects (.sco) in that folder", "There are no objects (.sco) in that folder").into(), true));
            } else {
                self.job = Some(Job::Read(0, Next::Look(files, if self.opt.stations && self.opt.rows { self.pumps.1.clone() } else { Vec::new() })));
            }
        }
        if std::mem::take(&mut self.make) {
            if let Some(f) = self.found.take_if(|f| f.lots.iter().all(|l| l.object.is_some())) {
                // (objects there already: nothing is to be made)
                let files = f.lots.iter().map(|l| l.object.as_ref().map(|o| o.file.clone())).collect();
                self.job = Some(Job::Read(0, Next::Put(f.lots, files)));
            } else if let Some(f) = self.found.take() {
                let (tx, rx) = channel();
                let p = Arc::new(Progress::default());
                let (r, m, q, c, lots) = (roots.clone(), map, p.clone(), ctx.clone(), f.lots.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(zone::make_all(&r, &m, &lots, &q).map_err(|e| e.to_string()));
                    c.request_repaint();
                });
                self.job = Some(Job::Make(p, f.lots, rx));
            }
        }
        match &mut self.job {
            Some(Job::Look(_, rx)) => {
                if let Ok(r) = rx.try_recv() {
                    self.job = None;
                    match r {
                        Ok(f) if f.lots.is_empty() && f.taken + f.road == 0 => self.status = Some((tr("The data has no buildings there.", "В данных там нет зданий.").into(), false)),
                        Ok(f) => self.found = Some(f),
                        Err(e) => self.status = Some((format!("{} {e}", tr("The buildings could not be made:", "Здания не удалось построить:")), true)),
                    }
                }
            }
            Some(Job::Make(_, lots, rx)) => {
                if let Ok(r) = rx.try_recv() {
                    let lots = std::mem::take(lots);
                    self.job = None;
                    match r {
                        Ok(files) => self.job = Some(Job::Read(0, Next::Put(lots, files))),
                        Err(e) => self.status = Some((format!("{} {e}", tr("The buildings could not be made:", "Здания не удалось построить:")), true)),
                    }
                }
            }
            Some(Job::Read(left, next)) => {
                let line_up = matches!(next, Next::LineUp);
                let (Some(z), Some(doc)) = (self.area.zone.clone(), ed.doc.as_ref()) else {
                    self.job = None;
                    return;
                };
                let (lo, hi) = z.bounds();
                assets.poll();
                *left = Site::unread(doc, assets, lo, hi);
                if let Next::Look(files, pumps) = next {
                    *left += Shelf::unread(assets, files) + Shelf::unread(assets, pumps);
                }
                if *left == 0 && line_up {
                    self.job = None;
                    let n = zone::to_streets(ed, assets, roots, &z, self.opt.reach);
                    let text = if n == 0 { tr("No building of the zone had to be moved", "No building of the zone had to be moved").to_string() } else { format!("{} {n}", tr("Buildings brought up to the street:", "Buildings brought up to the street:")) };
                    self.status = Some((text.clone(), false));
                    ed.toast(text);
                } else if *left == 0 {
                    // (blocks built anew: those made here before are as good as gone)
                    let anew = self.opt.rows && self.opt.anew;
                    let mut site = if anew { zone::site_anew(ed, assets, &z).unwrap_or_default() } else { Site::read(doc, assets, lo, hi) };
                    if let Some(Job::Read(_, next)) = self.job.take() {
                        match (next, place) {
                            (Next::Look(files, pumps), Some(g)) => {
                                let shelf = (!files.is_empty()).then(|| (Shelf::models(assets, &files), self.front));
                                let pumps = Shelf::models(assets, &pumps);
                                self.begin(ctx, g, z, site, shelf, pumps);
                            }
                            (Next::Look(..), None) | (Next::LineUp, _) => {}
                            (Next::Put(lots, files), _) => {
                                let mark = ed.history.mark();
                                let gone = if anew { zone::clear(ed, roots, &z) } else { 0 };
                                let n = zone::put(ed, &mut site, &lots, &files);
                                if gone > 0 {
                                    ed.history.merge_since(mark, tr("Buildings of a zone…", "Здания участка…").trim_end_matches('…'));
                                }
                                let text = format!("{} {n}", tr("Buildings put:", "Зданий поставлено:"));
                                self.status = Some((text.clone(), false));
                                ed.toast(text);
                            }
                        }
                    }
                }
            }
            None => {}
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
impl ZoneUi {
    /// The window as it is once a zone was looked up, to look at.
    pub fn sample() -> ZoneUi {
        let found = Found { lots: vec![Lot { at: DVec2::ZERO, house: zone::look::House { rings: vec![vec![DVec2::ZERO, DVec2::X, DVec2::Y]], sides: vec![], kind: zone::look::Kind::House, floors: 1, height: 3.0, seed: 1 }, object: None }; 214], open: 0, taken: 17, road: 3, small: 9, empty: 0, shelf: None, known: 12, estimated: 197, guessed: 5, stations: 0, no_station: 0, vacant: 0, works: 0, no_heights: None };
        ZoneUi { open: true, area: Area { zone: Some(Zone::new(DVec2::ZERO, DVec2::new(312.0, 188.0), DVec2::X)), ..Default::default() }, found: Some(found), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Option<DVec3> {
        Some(DVec3::new(x, y, 0.0))
    }

    #[test]
    fn a_drag_on_the_map_marks_the_zone_and_its_corners_change_it() {
        let mut z = ZoneUi::default();
        assert!(!z.press(p(0.0, 0.0), DVec2::X, |_| false), "closed: the map's own click");
        z.toggle();
        assert!(z.press(p(10.0, 10.0), DVec2::X, |_| false));
        z.moved(p(110.0, 60.0));
        assert!(z.release());
        assert_eq!(z.area.zone.as_ref().unwrap().size, DVec2::new(100.0, 50.0));
        // drawn: a click elsewhere is the map's again, one on a corner drags that corner
        assert!(!z.press(p(50.0, 30.0), DVec2::X, |_| false));
        assert!(!z.release());
        assert!(z.press(p(110.0, 60.0), DVec2::X, |c| c.distance(DVec2::new(110.0, 60.0)) < 1.0));
        z.moved(p(60.0, 90.0));
        z.release();
        assert_eq!(z.area.zone.as_ref().unwrap().size, DVec2::new(50.0, 80.0));
        assert_eq!(z.area.zone.as_ref().unwrap().at, DVec2::new(10.0, 10.0));
    }

    /// What is painted, over the view; and a click that takes the brush's place.
    #[test]
    fn the_brush_paints_and_is_put_away() {
        let mut z = ZoneUi { open: true, broad: 24.0, brush: Some(Some(Use::Shops)), ..Default::default() };
        assert!(z.press(p(50.0, 50.0), DVec2::X, |_| false));
        z.moved(p(90.0, 50.0));
        assert!(z.release() && z.area.zone.is_none());
        assert!((50..=90).all(|x| z.uses.at(DVec2::new(x as f64, 50.0)) == Some(Use::Shops)) && z.opt.uses.at(DVec2::new(50.0, 50.0)) == Some(Use::Shops));
        assert!(z.cancel() && z.brush.is_none(), "Esc puts it away");
        assert!(!z.press(p(50.0, 50.0), DVec2::X, |_| false));
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        for (k, u) in Use::ALL.into_iter().enumerate() { z.uses.fill(&[DVec2::new(20.0 + 40.0 * k as f64, 90.0), DVec2::new(56.0 + 40.0 * k as f64, 90.0), DVec2::new(56.0 + 40.0 * k as f64, 120.0), DVec2::new(20.0 + 40.0 * k as f64, 120.0)], Some(u)); }
        z.area.zone = Some(Zone::along(vec![DVec2::new(0.0, 60.0), DVec2::new(200.0, 60.0), DVec2::new(260.0, 20.0)], 35.0));
        let r = crate::install::Roots { omsi: "/nowhere".into(), content: "/nowhere".into() };
        let mut ed = Editor::default();
        ed.doc = Some(crate::doc::Document::new_map(&r, "Painted", "Painted", 1));
        let mut cam = crate::camera::Camera::default();
        cam.jump_to(DVec3::new(150.0, 80.0, 0.0), 260.0);
        cam.pitch = 55.0;
        crate::editor::look_tests::look_ui(&format!("{out}/zone_painted.png"), 1000, 640, |ctx| z.paint(ctx, &ed, &cam, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 640.0))));
    }

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let (mut z, ed) = (ZoneUi::sample(), Editor::default());
        crate::editor::look_tests::look_ui(&format!("{out}/zone.png"), 460, 620, |ctx| {
            z.window(ctx, &ed, Some(Georef::Local { at: DVec2::ZERO, lat: -34.6, lon: -58.6, rot: 0.0 }));
        });
        z.folder = Some("C:\\Program Files (x86)\\Steam\\steamapps\\common\\OMSI 2\\Sceneryobjects\\Barrio Laferrere\\Casas".into());
        z.held = z.folder.clone().map(|f| (f, 86));
        if let Some(f) = &mut z.found {
            (f.shelf, f.empty) = (Some(71), 6);
        }
        crate::editor::look_tests::look_ui(&format!("{out}/zone_folder.png"), 460, 620, |ctx| {
            z.window(ctx, &ed, Some(Georef::Local { at: DVec2::ZERO, lat: -34.6, lon: -58.6, rot: 0.0 }));
        });
    }

    #[test]
    fn a_mere_click_or_esc_marks_nothing() {
        let mut z = ZoneUi::default();
        z.toggle();
        z.press(p(0.0, 0.0), DVec2::X, |_| false);
        assert!(z.release() && z.area.zone.is_none() && z.area.drawing);
        z.press(p(0.0, 0.0), DVec2::X, |_| false);
        z.moved(p(50.0, 50.0));
        assert!(z.cancel() && z.area.zone.is_none());
        assert!(!z.cancel());
    }
}
