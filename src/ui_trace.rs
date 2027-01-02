//! The window of Streets and buildings > GPS tracks to trace: files of tracks loaded, each line shown in the
//! view or not, and built into a road of the Roads tool's type (see `trace`).

use egui::RichText;
use glam::DVec2;

use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::library::Library;
use crate::route_check::Found;
use crate::stop_model::Kind;
use crate::bus_routes::Whose;
use crate::trace::{Stop, Trace};
use crate::theme::pal;

#[derive(Default)]
pub struct TraceWindow {
    pub open: bool,
    traces: Vec<Trace>,
    /// The same in world metres, and their length.
    worlds: Vec<(Vec<DVec2>, f64)>,
    /// In a long list, the one whose buttons are shown.
    unfolded: Option<usize>,
    /// Every bus line of Buenos Aires, to choose from.
    lines: crate::ui_bus_lines::BusLines,
    /// The map as boxes on the Earth, and the placement and map they are of.
    boxes: ((u64, usize, u64), Vec<[f64; 4]>),
    error: Option<String>,
    /// A line to build into a road (world points), taken by the app after the interface.
    pub build: Option<(Vec<Vec<DVec2>>, String)>,
    /// The first line to build into a road of this type once the map is placed.
    build_first: Option<String>,
    /// What the view was last given (the placement and which lines).
    shown_key: Option<(u64, Vec<bool>, usize)>,
    /// A bus line looked for on OpenStreetMap: its number, and the answer to come.
    number: String,
    asked: Option<std::sync::mpsc::Receiver<Result<Vec<(String, Found)>, String>>>,
    /// Lines that do not run through the map: their number, what there is of them further off.
    off: Vec<(String, Option<(Vec<Trace>, f64)>)>,
    /// The tracks looked over against the map's roads, by their place in the list.
    reports: Vec<Option<crate::route_check::Report>>,
    /// Whether the bus stops along the tracks are shown, and those found, by their track's place.
    stops_on: bool,
    /// The model they are put with (none chosen: a pole), and what came of it for which track.
    stop_kind: Option<Kind>,
    placed: Option<(String, String)>,
    stops: Vec<Option<(Whose, Vec<Stop>)>>,
    /// What tells each track apart in a session, made when the list changes.
    keys: Vec<u64>,
    /// In a session: the list is everybody's.
    shared: bool,
}

impl TraceWindow {
    /// The tracks here and those of the others of a session made one list. Who put one up since.
    pub fn share(&mut self, c: &mut crate::collab::Collab, ed: &mut Editor) {
        use crate::collab::tracks::{key, News};
        self.shared = c.live().is_some();
        if !self.shared { self.keys.clear(); return }
        if self.keys.len() != self.traces.len() { self.keys = self.traces.iter().map(key).collect() }
        let mine: Vec<(u64, &Trace)> = self.keys.iter().copied().zip(&self.traces).collect();
        let dir = ed.doc.as_ref().map(|d| d.dir.clone());
        let news = c.tracks(&mine, || dir.map(|d| crate::collab::geo_text(&d)).unwrap_or_default());
        if news.is_empty() { return }
        for n in news {
            match n {
                News::Put(t, who) => {
                    ed.toast(format!("{}: {}", tr("{who} put up a GPS track", "{who} put up a GPS track").replace("{who}", &who), t.name));
                    self.add(vec![*t]);
                }
                News::Gone(k) => if let Some(i) = self.keys.iter().position(|q| *q == k) { self.forget(i) },
            }
            self.keys = self.traces.iter().map(key).collect();
        }
    }

    fn forget(&mut self, i: usize) {
        self.unfolded = None;
        self.traces.remove(i);
        self.worlds.truncate(self.traces.len());
        if i < self.keys.len() { self.keys.remove(i); }
        if i < self.stops.len() { self.stops.remove(i); }
        if i < self.reports.len() { self.reports.remove(i); }
        self.shown_key = None;
    }

    pub fn add_file(&mut self, path: &std::path::Path) {
        match crate::trace::load(path) {
            Ok(t) => {
                self.traces.extend(t);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
        }
    }

    /// The first line built into a road of `road` once the map is placed (checks without a
    /// person at the screen).
    pub fn build_first(&mut self, road: String) {
        self.build_first = Some(road);
    }

    /// Open, with these tracks and their stops shown.
    #[cfg(test)]
    pub fn show_with_stops(&mut self, tracks: Vec<Trace>) {
        (self.open, self.stops_on) = (true, true);
        self.add(tracks);
    }

    /// Tracks added, but for those that are there already.
    fn add(&mut self, more: Vec<Trace>) {
        for t in more {
            if !self.traces.iter().any(|h| h.name == t.name && h.points == t.points) {
                self.traces.push(t);
            }
        }
    }

    /// The map as a few boxes on the Earth, found again when it or its placement changes.
    fn map_boxes(&mut self, ed: &Editor, georef: Option<Georef>) -> Vec<[f64; 4]> {
        let (Some(doc), Some(g)) = (ed.doc.as_ref(), georef) else { return Vec::new() };
        // (in whatever order they come)
        let sum = doc.tiles.keys().fold(0u64, |h, k| h.wrapping_add((((k.0 as u32 as u64) << 32) | k.1 as u32 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
        let key = (g.stamp(), doc.tiles.len(), sum);
        if self.boxes.0 != key {
            let tiles: Vec<_> = doc.tiles.keys().copied().collect();
            let size = crate::doc::tile_size();
            let on_earth = |b: &[i32; 4]| {
                let (lo, hi) = (crate::doc::tile_origin((b[0], b[1])), crate::doc::tile_origin((b[2], b[3])) + DVec2::splat(size));
                [lo, hi, DVec2::new(lo.x, hi.y), DVec2::new(hi.x, lo.y)].iter().map(|c| g.lat_lon(*c)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (la, lo)| [b[0].min(la), b[1].min(lo), b[2].max(la), b[3].max(lo)])
            };
            self.boxes = (key, crate::bus_lines::boxes(&tiles, 10).iter().map(on_earth).collect());
        }
        self.boxes.1.clone()
    }

    /// The tracks shown, by name, in map metres.
    /// The tracks as they were loaded.
    pub fn loaded(&self) -> &[Trace] {
        &self.traces
    }

    pub fn on_map(&self) -> Vec<(String, Vec<DVec2>)> {
        self.traces.iter().zip(&self.worlds).filter(|(t, w)| t.shown && w.0.len() > 1).map(|(t, w)| (t.name.clone(), w.0.clone())).collect()
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, lib: &Library, georef: Option<Georef>, assets: Option<&mut crate::assets::Assets>) {
        let map = self.map_boxes(ed, georef);
        let more = self.lines.window(ctx, &map);
        self.add(more);
        self.reports.resize(self.traces.len(), None);
        self.stops.resize(self.traces.len(), None);
        if self.stops_on {
            for (t, s) in self.traces.iter().zip(&mut self.stops).filter(|(t, _)| t.shown) {
                s.get_or_insert_with(|| crate::bus_routes::along(t));
            }
        }
        // the lines shown go to the view in world metres (again only when they change)
        let key = (georef.map(|g| g.stamp()).unwrap_or(0), self.traces.iter().map(|t| t.shown).collect::<Vec<_>>(), self.traces.len());
        if self.shown_key.as_ref() != Some(&key) {
            self.worlds = self.traces.iter().map(|t| {
                let w: Vec<DVec2> = georef.map(|g| t.points.iter().map(|(la, lo)| g.world(*la, *lo)).collect()).unwrap_or_default();
                let len = w.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                (w, len)
            }).collect();
            ed.trace_lines = crate::trace::once_each(self.traces.iter().zip(&self.reports).zip(&self.worlds).filter(|((t, r), _)| t.shown && r.is_none()).map(|(_, (w, _))| w.clone()).collect());
            ed.route_reports = self.traces.iter().zip(&self.reports).filter(|(t, _)| t.shown).filter_map(|(_, r)| r.clone()).collect();
            self.shown_key = Some(key);
        }
        if let (Some(g), Some(t), Some(road)) = (georef, self.traces.first(), self.build_first.clone()) {
            self.build = Some((vec![t.points.iter().map(|(la, lo)| g.world(*la, *lo)).collect()], road));
            self.build_first = None;
        }
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new(icons::labelled(Icon::Gps, tr("GPS tracks to trace", "GPS-треки для обводки"))).id(egui::Id::new("trace window")).open(&mut open).default_pos([360.0, 120.0]).default_width(340.0).resizable(true).show(ctx, |ui| {
            ui.label(RichText::new(tr("A route recorded on a phone or drawn elsewhere (GPX, KML, GeoJSON), shown in the view in magenta to draw roads along, or built into a road at once", "Маршрут, записанный телефоном или нарисованный в другой программе (GPX, KML, GeoJSON): показан в окне малиновым, чтобы рисовать дороги по нему, или сразу строится дорогой")).small().color(pal().text_dim));
            if georef.is_none() {
                ui.colored_label(pal().warn, tr("Place the map on the Earth first (Map > Real place)", "Сначала поместите карту на Землю (Карта > Реальное место)"));
            }
            if ui.button(icons::labelled(Icon::Open, tr("Load a file…", "Загрузить файл…"))).clicked() {
                if let Some(files) = rfd::FileDialog::new().add_filter("GPX, KML, GeoJSON", &["gpx", "kml", "geojson", "json"]).set_title(tr("GPS tracks to trace", "GPS-треки для обводки")).pick_files() {
                    for f in files {
                        self.add_file(&f);
                    }
                }
            }
            if ui.button(icons::labelled(Icon::Bus, tr("All the bus lines of Buenos Aires…", "All the bus lines of Buenos Aires…"))).on_hover_text(tr("The whole list, to look through by number, company or place, and which of them run through this map", "The whole list, to look through by number, company or place, and which of them run through this map")).clicked() {
                self.lines.show(ctx);
            }
            // a bus line's own routes, by its number
            if let Some(rx) = &self.asked {
                match rx.try_recv() {
                    Ok(Ok(found)) => {
                        self.error = None;
                        self.asked = None;
                        self.off.clear();
                        for (n, f) in found {
                            match f {
                                Found::Here(t) => self.add(t),
                                Found::Off(t, km) => self.off.push((n, Some((t, km)))),
                                Found::Nowhere => self.off.push((n, None)),
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        self.error = Some(e);
                        self.asked = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => self.asked = None,
                    Err(_) => {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label(tr("Bus line", "Автобусная линия"));
                let typed = ui.add(egui::TextEdit::singleline(&mut self.number).desired_width(90.0)).on_hover_text(tr("One or several: 257, 580, 582", "One or several: 257, 580, 582"));
                let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let place = georef.and_then(|g| crate::ui_osm::bbox(ed, &g));
                let lines = crate::route_check::numbers(&self.number);
                let ready = !lines.is_empty() && place.is_some() && self.asked.is_none();
                if (ui.add_enabled(ready, egui::Button::new(icons::labelled(Icon::Search, tr("Find its route", "Найти маршрут")))).on_hover_text(tr("Its routes on OpenStreetMap that run through this map, each way", "Её маршруты в OpenStreetMap, проходящие через эту карту, в обе стороны")).clicked() || enter && ready)
                    && let Some(b) = place
                {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(lines.into_iter().map(|n| {
                            let osm = crate::route_check::look_for(&n, b, |q| crate::geo::fetch::overpass(q));
                            crate::bus_routes::or_official(&n, b, osm).map(|f| (n, f))
                        }).collect());
                        ctx.request_repaint();
                    });
                    self.asked = Some(rx);
                }
                if self.asked.is_some() {
                    ui.spinner();
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(pal().error, e);
            }
            let mut bring = None;
            for (i, (n, off)) in self.off.iter().enumerate() {
                match off {
                    None => { ui.colored_label(pal().warn, format!("{n}: {}", tr("No route of that line is known, not through this map nor round it", "No route of that line is known, not through this map nor round it"))); }
                    Some((t, km)) => {
                        ui.colored_label(pal().warn, format!("{n}: {} {km:.0} km", tr("does not run through this map. The nearest it comes to its middle:", "does not run through this map. The nearest it comes to its middle:")));
                        for t in t.iter().take(4) { ui.label(RichText::new(&t.name).small().color(pal().text_dim)); }
                        if ui.small_button(icons::labelled(Icon::Gps, tr("Bring its routes all the same", "Bring its routes all the same"))).clicked() { bring = Some(i) }
                    }
                }
            }
            if let Some((_, Some((t, _)))) = bring.map(|i| self.off.remove(i)) {
                self.add(t);
            }
            ui.separator();
            if self.shared {
                ui.label(RichText::new(tr("Everybody in the session sees these. Each shows or hides them for themselves; one forgotten goes for all.", "Everybody in the session sees these. Each shows or hides them for themselves; one forgotten goes for all.")).small().color(pal().accent));
            }
            if self.traces.is_empty() {
                ui.label(RichText::new(tr("None loaded", "Ничего не загружено")).italics().color(pal().text_dim));
            }
            crate::ui::check(ui, &mut self.stops_on, tr("Show the bus stops along them", "Show the bus stops along them")).on_hover_text(tr("The line's own stops with their names; of a track without a line, those of every line on its streets. From the official open data of 2024", "The line's own stops with their names; of a track without a line, those of every line on its streets. From the official open data of 2024"));
            let road = ed.road_type.clone();
            let road_name = road.as_deref().map(|r| lib.find(r).map(|a| a.name.clone()).unwrap_or_else(|| r.to_string()));
            // (a long list: a row each, the buttons of one of them, and all of them at once)
            let many = self.traces.len() > 6;
            if many {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} {}", tr("Tracks:", "Tracks:"), self.traces.len())).color(pal().text_dim));
                    for (name, on) in [(tr("Show all", "Show all"), true), (tr("Hide all", "Hide all"), false)] {
                        if ui.small_button(name).clicked() {
                            self.traces.iter_mut().for_each(|t| t.shown = on);
                        }
                    }
                    if ui.small_button(tr("Forget all", "Forget all")).clicked() {
                        self.traces.clear();
                        self.keys.clear();
                        self.reports.clear();
                        self.stops.clear();
                        self.worlds.clear();
                        self.unfolded = None;
                        self.shown_key = None;
                    }
                });
            }
            let mut unfold = None;
            let mut remove = None;
            let mut look = None;
            let mut compare: Option<(usize, Vec<DVec2>)> = None;
            let mut put: Option<(usize, Vec<(DVec2, String)>)> = None;
            let nothing = (Vec::new(), 0.0);
            egui::ScrollArea::vertical().id_salt("tracks").max_height(420.0).show(ui, |ui| for (i, t) in self.traces.iter_mut().enumerate() {
                // (those that came in this frame are measured in the next)
                let (world, len) = self.worlds.get(i).unwrap_or(&nothing);
                ui.horizontal(|ui| {
                    crate::ui::check(ui, &mut t.shown, "");
                    if many {
                        if ui.selectable_label(self.unfolded == Some(i), RichText::new(&t.name).strong()).clicked() {
                            unfold = Some(i);
                        }
                    } else {
                        ui.label(RichText::new(&t.name).strong());
                    }
                    ui.label(RichText::new(format!("{:.2} km", len / 1000.0)).small().color(pal().text_dim));
                    if !world.is_empty() && icons::small(ui, Icon::Focus, tr("Go there", "Перейти туда")).clicked() {
                        look = Some(world[world.len() / 2]);
                    }
                    if icons::small(ui, Icon::Delete, tr("Forget it", "Убрать")).clicked() {
                        remove = Some(i);
                    }
                });
                if !world.is_empty() && (!many || self.unfolded == Some(i)) {
                    let label = match &road_name {
                        Some(n) => format!("{} «{n}»", tr("Build a road along it:", "Построить дорогу по нему:")),
                        None => tr("Choose a road type in the Roads tool to build it", "Выберите тип дороги в инструменте «Дороги», чтобы построить").to_string(),
                    };
                    if ui.add_enabled(road.is_some(), egui::Button::new(icons::labelled(Icon::Road, &label)).small()).on_hover_text(tr("Built as if drawn: corners rounded into arcs, junctions where it meets roads, cut at the map's edge; one undo step", "Строится как нарисованная: углы скругляются дугами, перекрёстки там, где она встречает дороги, обрезается по краю карты; один шаг отмены")).clicked() {
                        if let Some(r) = &road {
                            self.build = Some((vec![world.clone()], r.clone()));
                        }
                    }
                    if ui.add(egui::Button::new(icons::labelled(Icon::Check, tr("Compare it with the map's roads", "Сравнить с дорогами карты"))).small()).on_hover_text(tr("Green: a bus can drive it. Red: no road. Orange: only a road the other way. A pink cross: the lanes do not join there", "Зелёный: автобус проедет. Красный: дороги нет. Оранжевый: дорога только в обратную сторону. Розовый крест: полосы там не соединены")).clicked() {
                        compare = Some((i, world.clone()));
                    }
                    if let (true, Some(g), Some((whose, stops))) = (self.stops_on && t.shown, georef, self.stops.get(i).and_then(|s| s.as_ref())) {
                        stop_rows(ui, ed, &g, i, *whose, stops, &mut look, &mut put, &mut self.stop_kind);
                        if let Some((_, said)) = self.placed.as_ref().filter(|p| p.0 == t.name) {
                            ui.label(said);
                        }
                    }
                    if let Some(r) = self.reports.get(i).and_then(|r| r.as_ref()) {
                        report_rows(ui, r, &mut look);
                        let missing = r.missing();
                        if !missing.is_empty() && ui.add_enabled(road.is_some(), egui::Button::new(icons::labelled(Icon::Road, tr("Build the missing roads", "Построить недостающие дороги"))).small()).on_hover_text(match &road_name {
                            Some(n) => format!("{} «{n}»", tr("Of this type:", "Этого типа:")),
                            None => tr("Choose a road type in the Roads tool to build it", "Выберите тип дороги в инструменте «Дороги», чтобы построить").to_string(),
                        }).clicked() && let Some(r) = &road {
                            self.build = Some((missing, r.clone()));
                        }
                    }
                }
            });
            if let Some(i) = unfold {
                self.unfolded = (self.unfolded != Some(i)).then_some(i);
            }
            if let Some(i) = remove { self.forget(i) }
            let mut assets = assets;
            if let (Some((i, stops)), Some(a)) = (put, assets.as_deref_mut()) {
                let got = ed.place_line_stops(a, &stops, &self.worlds[i].0, self.stop_kind.unwrap_or(Kind::Pole), None);
                let mut said = format!("{} {} / {}", tr("Bus stops placed:", "Bus stops placed:"), got.by_road + got.loose, stops.len());
                for (n, what) in [(got.loose, tr("where there is no road yet, beside the track:", "where there is no road yet, beside the track:")), (got.there, tr("there already:", "there already:"))] {
                    if n > 0 { said += &format!(" · {what} {n}") }
                }
                if let Some(e) = &got.why { said += &format!(" · {e}") }
                log::info!("track stops: {said}");
                ed.toast(said.clone());
                self.placed = Some((self.traces[i].name.clone(), said));
            }
            if let (Some((i, world)), Some(a), Some(doc)) = (compare, assets, ed.doc.as_ref()) {
                self.reports[i] = Some(crate::route_check::check(doc, a, &world));
                self.shown_key = None;
            }
            if let Some(p) = look {
                ed.look_request = Some(p);
            }
        });
        self.open = open;
    }

    /// The stops over the view: a dot each, and the names of those near by.
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, georef: Option<Georef>, cam: &crate::camera::Camera, view: egui::Rect) {
        let (Some(doc), Some(g), true) = (ed.doc.as_ref(), georef, self.stops_on && view.is_positive()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("track stops"))).with_clip_rect(view);
        let eye = cam.eye();
        let mut seen: Vec<(f64, egui::Pos2, &str)> = Vec::new();
        for (_, s) in self.traces.iter().zip(&self.stops).filter(|(t, _)| t.shown).filter_map(|(_, s)| s.as_ref()) {
            for s in s {
                let p = g.world(s.at.0, s.at.1);
                if !doc.tiles.contains_key(&crate::doc::tile_of(p)) {
                    continue;
                }
                let p = p.extend(doc.ground(p) + 0.4);
                let away = (p - eye).length();
                if let Some((x, y)) = (away < 6000.0).then(|| crate::selection::project(cam, p, view.width(), view.height())).flatten() {
                    let at = view.min + egui::vec2(x, y);
                    if view.contains(at) && !seen.iter().any(|q| q.1.distance(at) < 1.0) {
                        seen.push((away, at, &s.name));
                    }
                }
            }
        }
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (away, at, _) in seen.iter().rev() {
            painter.circle(*at, if *away < 800.0 { 6.0 } else { 4.0 }, egui::Color32::from_rgb(30, 110, 230), egui::Stroke::new(1.5, egui::Color32::WHITE));
        }
        // (the nearest first; one that would lie over another's is left out)
        let mut taken: Vec<egui::Rect> = Vec::new();
        for (_, at, name) in seen.iter().filter(|s| s.0 < 900.0 && !s.2.is_empty()) {
            let text = painter.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.0), egui::Color32::WHITE);
            let r = egui::Rect::from_min_size(*at + egui::vec2(10.0, -text.size().y / 2.0 - 2.0), text.size() + egui::vec2(8.0, 4.0));
            if taken.len() < 40 && !taken.iter().any(|t| t.intersects(r)) {
                painter.rect_filled(r, 3.0, egui::Color32::from_black_alpha(170));
                painter.galley(r.min + egui::vec2(4.0, 2.0), text, egui::Color32::WHITE);
                taken.push(r);
            }
        }
    }
}

/// A track's stops: how many of them the map has room for, each to go to, and all put there.
fn stop_rows(ui: &mut egui::Ui, ed: &Editor, g: &Georef, i: usize, whose: Whose, stops: &[Stop], look: &mut Option<DVec2>, put: &mut Option<(usize, Vec<(DVec2, String)>)>, kind: &mut Option<Kind>) {
    let here: Vec<(DVec2, &Stop)> = stops.iter().map(|s| (g.world(s.at.0, s.at.1), s)).filter(|(p, _)| ed.doc.as_ref().is_some_and(|d| d.tiles.contains_key(&crate::doc::tile_of(*p)))).collect();
    let whose = match whose {
        Whose::Line => tr("the line's own", "the line's own"),
        Whose::Street => tr("of every line on its streets", "of every line on its streets"),
    };
    ui.label(format!("{} {} ({whose}). {} {}", tr("Bus stops:", "Bus stops:"), stops.len(), tr("On this map:", "On this map:"), here.len()));
    if here.is_empty() {
        return;
    }
    let now = kind.unwrap_or(Kind::Pole);
    egui::ComboBox::from_id_salt(("stop model", i)).selected_text(now.name()).show_ui(ui, |ui| {
        for k in Kind::ALL {
            if ui.selectable_label(now == k, k.name()).clicked() {
                *kind = Some(k);
            }
        }
    });
    if ui.add(egui::Button::new(icons::labelled(Icon::Bus, tr("Put these stops on the map", "Put these stops on the map"))).small()).on_hover_text(tr("Each with its name, on the side its buses go. Where the map has no road yet, a pole on the ground beside the track; one step to undo", "Each with its name, on the side its buses go. Where the map has no road yet, a pole on the ground beside the track; one step to undo")).clicked() {
        *put = Some((i, here.iter().map(|(p, s)| (*p, s.name.clone())).collect()));
    }
    egui::CollapsingHeader::new(tr("Go to each", "Перейти к каждому")).id_salt(("track stops", i)).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(("stops of", i)).max_height(180.0).show(ui, |ui| {
            for (k, (p, s)) in here.iter().enumerate() {
                let name = if s.name.is_empty() { tr("Stop", "Остановка") } else { &s.name };
                if ui.link(format!("{}. {name}", k + 1)).clicked() {
                    *look = Some(*p);
                }
            }
        });
    });
}

/// What came of looking a route over: how much of each, and each place to see to.
fn report_rows(ui: &mut egui::Ui, r: &crate::route_check::Report, look: &mut Option<DVec2>) {
    use crate::route_check::State;
    let km = |m: f64| if m >= 1000.0 { format!("{:.2} km", m / 1000.0) } else { format!("{m:.0} m") };
    ui.indent("route report", |ui| {
        for (s, name, color) in [(State::Fine, tr("With a road", "С дорогой"), pal().ok), (State::Missing, tr("No road", "Нет дороги"), pal().error), (State::OneWay, tr("Against a one-way road", "Против одностороннего движения"), pal().warn), (State::Outside, tr("Outside the map", "За пределами карты"), pal().text_dim)] {
            let l = r.length(s);
            if l > 1.0 {
                ui.colored_label(color, format!("{name}: {}", km(l)));
            }
        }
        if !r.cuts.is_empty() {
            ui.colored_label(pal().error, format!("{} {}", tr("Places where the lanes do not join:", "Мест, где полосы не соединены:"), r.cuts.len()));
        }
        // (one after another: a click goes there)
        let todo: Vec<(String, DVec2)> = r.parts.iter().filter(|p| matches!(p.state, State::Missing | State::OneWay)).map(|p| (format!("{} · {}", if p.state == State::Missing { tr("No road", "Нет дороги") } else { tr("Against a one-way road", "Против одностороннего движения") }, km(p.length())), p.line[p.line.len() / 2])).chain(r.cuts.iter().map(|c| (tr("The lanes do not join", "Полосы не соединены").to_string(), *c))).collect();
        if !todo.is_empty() {
            egui::CollapsingHeader::new(tr("Go to each", "Перейти к каждому")).id_salt("route places").default_open(todo.len() <= 6).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for (name, p) in todo {
                        if ui.link(name).clicked() {
                            *look = Some(p);
                        }
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(n: usize) -> Trace {
        Trace { name: format!("Línea {n}: Morón → Laferrere"), points: (0..40).map(|i| (-34.64 - i as f64 * 0.003, -58.62 + n as f64 * 0.001)).collect(), shown: true, ..Default::default() }
    }

    fn frame(ctx: &egui::Context, w: &mut TraceWindow, ed: &mut Editor) {
        let lib = Library::default();
        let g = Georef::Local { at: DVec2::ZERO, lat: -34.64, lon: -58.62, rot: 0.0 };
        w.window(ctx, ed, &lib, Some(g), None);
    }

    /// A track one loads is in the other's list, and who forgets it takes it from both.
    #[test]
    fn a_track_is_everybodys_in_a_session() {
        use crate::collab::together::{joined, Friend};
        let _map = crate::doc::one_map();
        let (ra, rb) = (crate::doc::tests::scratch("tracks-a"), crate::doc::tests::scratch("tracks-b"));
        let mut ed = Editor::default();
        ed.open(crate::doc::tests::sample_map(&ra));
        let moron = crate::geo::Anchor { tile: [0, 0], lat: -34.65, lon: -58.62, rotation: 0.0, scale: 1.0 };
        let dir = ed.doc.as_ref().unwrap().dir.clone();
        std::fs::create_dir_all(&dir).unwrap();
        let mut ana = Friend::new("Ana", ed, ra.clone());
        let (mut wa, mut wb) = (TraceWindow::default(), TraceWindow::default());
        wa.add(vec![track(1)]);
        ana.c.host(&mut ana.ed, Some(&ra));
        ana.c.leave(&mut ana.ed);
        let (mut ana, mut bruno) = joined(ana, rb.clone());
        // (placed on the Earth once they are together)
        crate::geo::GeoFile { anchor: Some(moron), ..Default::default() }.save(&dir).unwrap();
        let mut go = |wa: &mut TraceWindow, wb: &mut TraceWindow| for _ in 0..60 {
            ana.frame();
            bruno.frame();
            wa.share(&mut ana.c, &mut ana.ed);
            wb.share(&mut bruno.c, &mut bruno.ed);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let names = |w: &TraceWindow| { let mut n: Vec<_> = w.traces.iter().map(|t| t.name.clone()).collect(); n.sort(); n };
        go(&mut wa, &mut wb);
        assert_eq!(names(&wb), names(&wa));
        assert!(wb.traces.len() == 1 && wb.traces[0].points.len() == 40 && wb.traces[0].shown);
        wb.add(vec![track(2), track(3)]);
        go(&mut wa, &mut wb);
        assert!(names(&wa) == names(&wb) && wa.traces.len() == 3);
        // (hidden by one: shown for the other still)
        wa.traces.iter_mut().for_each(|t| t.shown = false);
        go(&mut wa, &mut wb);
        assert!(wb.traces.iter().all(|t| t.shown) && wa.traces.iter().all(|t| !t.shown));
        let i = wa.traces.iter().position(|t| t.name == track(2).name).unwrap();
        wa.forget(i);
        go(&mut wa, &mut wb);
        assert!(names(&wa) == names(&wb) && wb.traces.len() == 2, "{:?}", names(&wb));
        drop(go);
        assert_eq!(serde_json::from_str::<crate::geo::GeoFile>(&bruno.c.take_geo().unwrap()).unwrap().anchor, Some(moron));
        // the session over, each keeps them
        bruno.c.cancel_join();
        ana.c.leave(&mut ana.ed);
        wa.share(&mut ana.c, &mut ana.ed);
        assert_eq!(wa.traces.len(), 2);
        for r in [&ra, &rb] { let _ = std::fs::remove_dir_all(&r.content); }
    }

    /// Tracks that come are drawn in the view, those there already do not come twice, and a
    /// long list still shows them all.
    #[test]
    fn a_long_list_of_tracks() {
        let ctx = egui::Context::default();
        ctx.set_fonts(icons::fonts());
        let mut w = TraceWindow { open: true, ..Default::default() };
        let mut ed = Editor::default();
        w.add((0..30).map(track).collect());
        w.add((0..30).map(track).collect());
        assert_eq!(w.traces.len(), 30);
        for _ in 0..3 {
            let _ = ctx.run_ui(Default::default(), |ui| frame(&ui.ctx().clone(), &mut w, &mut ed));
        }
        assert_eq!((ed.trace_lines.len(), w.worlds.len()), (30, 30));
        assert!((12_000.0..14_000.0).contains(&w.worlds[3].1), "{}", w.worlds[3].1);
        // the same way there and back is drawn once
        let mut back = track(3);
        back.points.reverse();
        w.add(vec![back]);
        let _ = ctx.run_ui(Default::default(), |ui| frame(&ui.ctx().clone(), &mut w, &mut ed));
        assert_eq!((w.traces.len(), ed.trace_lines.len()), (31, 30));
    }

    #[test]
    fn the_stops_stay_with_their_tracks() {
        let ctx = egui::Context::default();
        ctx.set_fonts(icons::fonts());
        let crate::route_check::Found::Here(t) = crate::bus_routes::look_for("354", [-34.90, -58.45, -34.60, -58.20]) else { panic!() };
        let mut w = TraceWindow { open: true, ..Default::default() };
        let mut ed = Editor::default();
        w.add(t.clone());
        w.add(vec![track(1)]);
        let _ = ctx.run_ui(Default::default(), |ui| frame(&ui.ctx().clone(), &mut w, &mut ed));
        assert!(w.stops.iter().all(|s| s.is_none()), "not looked for unasked");
        w.stops_on = true;
        w.traces[1].shown = false;
        let _ = ctx.run_ui(Default::default(), |ui| frame(&ui.ctx().clone(), &mut w, &mut ed));
        assert_eq!(w.stops.len(), w.traces.len());
        assert!(w.stops[1].is_none());
        assert_eq!(w.stops[0], Some((Whose::Line, t[0].stops.clone())));
        assert_eq!(w.stops.last().unwrap().as_ref().unwrap().0, Whose::Street);
    }

    /// The two windows, to look at (`LOOK_OUT=dir`).
    #[test]
    fn windows_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut w = TraceWindow { open: true, ..Default::default() };
        w.lines = crate::ui_bus_lines::tests::example();
        w.add((0..9).map(track).collect());
        w.unfolded = Some(1);
        let mut ed = Editor::default();
        let mut first = true;
        crate::editor::look_tests::look_ui(&format!("{out}/bus_lines.png"), 1400, 720, |ctx| {
            if std::mem::take(&mut first) {
                w.lines.show(ctx);
            }
            frame(ctx, &mut w, &mut ed);
        });
        let mut w = TraceWindow { lines: crate::ui_bus_lines::tests::official_ones("257, 354"), ..Default::default() };
        let mut first = true;
        crate::editor::look_tests::look_ui(&format!("{out}/bus_lines_missing.png"), 1400, 720, |ctx| {
            if std::mem::take(&mut first) {
                w.lines.show(ctx);
            }
            frame(ctx, &mut w, &mut ed);
        });
    }
}
