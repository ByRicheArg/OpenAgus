//! "Trains of the AI": which train, along which track of the map and how often (see
//! [`crate::trains`]).

use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::camera::Camera;
use crate::editor::{Editor, Tool};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::theme::pal;
use crate::trains::{self, Ask, Done, Made, Way, Work, KINDS, TRACKS};

pub struct TrainsUi {
    pub open: bool,
    kind: usize,
    cars: usize,
    back: bool,
    every: f32,
    speed: f64,
    hours: [f32; 2],
    stations: Vec<DVec2>,
    adding: bool,
    /// The track to come back on is being chosen; the one clicked last goes the same way as the other.
    pairing: bool,
    same_way: bool,
    ways: Option<Vec<Way>>,
    chosen: usize,
    /// The tracks being looked for, of which map.
    finding: Option<(Receiver<Vec<Way>>, std::path::PathBuf)>,
    map: std::path::PathBuf,
    making: Option<(Receiver<Done>, Work)>,
    made: Option<Result<Made, String>>,
    /// How many sounds were taken, or what kept them.
    sound: Option<Result<usize, String>>,
    /// Splines new to the catalogue, for the application to take.
    pub news: Vec<String>,
}

impl Default for TrainsUi {
    fn default() -> Self {
        TrainsUi { open: false, kind: 0, cars: KINDS[0].cars, back: true, every: 12.0, speed: 45.0, hours: [4.5, 24.0], stations: Vec::new(), adding: false, pairing: false, same_way: false, ways: None, chosen: 0, finding: None, map: Default::default(), making: None, made: None, sound: None, news: Vec::new() }
    }
}

impl TrainsUi {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        (self.made, self.sound, self.adding, self.pairing, self.same_way) = (None, None, false, false, false);
        if self.open && self.making.is_none() { self.ways = None }
    }

    #[cfg(test)]
    pub fn with(ways: Vec<Way>) -> Self {
        TrainsUi { open: true, pairing: true, ways: Some(ways), ..Default::default() }
    }

    #[cfg(test)]
    pub fn now(&self) -> Option<&Way> {
        self.ways.as_ref()?.get(self.chosen)
    }

    /// Esc: no station is being put.
    pub fn cancel(&mut self) -> bool {
        self.open && (std::mem::take(&mut self.adding) | std::mem::take(&mut self.pairing))
    }

    /// The left button on the map at `p`: a track chosen, or a station on it. Whether it was.
    pub fn press(&mut self, p: Option<DVec3>) -> bool {
        let (true, Some(p), Some(ways)) = (self.open && self.making.is_none(), p, self.ways.as_ref()) else { return false };
        let p = p.truncate();
        if self.pairing {
            let Some(own) = ways.get(self.chosen) else { return true };
            let near = |t: &[DVec3]| trains::beside(t, p).1;
            let all = ways.iter().enumerate().flat_map(|(i, w)| [(i != self.chosen).then_some((&w.there, w.both)), w.back.as_ref().map(|b| (b, w.both))]).flatten();
            let Some((other, both)) = all.map(|t| (near(t.0), t)).filter(|t| t.0 < 5.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1) else { return true };
            match trains::pair((&own.there, own.both), (other, both)) {
                Some(w) => {
                    (self.pairing, self.same_way, self.back, self.made) = (false, false, true, None);
                    let n = self.chosen;
                    self.ways.as_mut().unwrap()[n] = w;
                }
                None => self.same_way = true,
            }
            return true;
        }
        if self.adding {
            if ways.get(self.chosen).is_some_and(|w| w.off(p) < 25.0) { self.stations.push(p) }
            return true;
        }
        // (one of them is taken by a click beside it; the chosen one's are the map's own)
        match ways.iter().enumerate().map(|(i, w)| (i, w.off(p))).min_by(|a, b| a.1.total_cmp(&b.1)) {
            Some((i, off)) if off < 5.0 && i != self.chosen => {
                (self.chosen, self.made) = (i, None);
                self.stations.clear();
                true
            }
            _ => false,
        }
    }

    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &Camera, view: egui::Rect) {
        let (true, Some(ways), Some(_)) = (self.open && view.is_positive(), self.ways.as_ref(), ed.doc.as_ref()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("trains tracks"))).with_clip_rect(view);
        let to = |p: DVec3| crate::selection::project(cam, p + DVec3::Z * 0.5, view.width(), view.height()).map(|(x, y)| view.min + egui::vec2(x, y));
        for (i, w) in ways.iter().enumerate() {
            let own = i == self.chosen;
            for (pts, back) in std::iter::once((&w.there, false)).chain(w.back.iter().map(|b| (b, true))) {
                if own && back && !self.back { continue }
                let colour = match (own, back) { (false, _) => Color32::from_rgba_unmultiplied(200, 200, 210, 130), (true, false) => Color32::from_rgb(80, 210, 255), _ => Color32::from_rgb(255, 180, 60) };
                let len = trains::length(pts);
                let step = (cam.distance / 30.0).clamp(4.0, 60.0);
                let n = (len / step).ceil().clamp(1.0, 4000.0) as usize;
                let line: Vec<Option<egui::Pos2>> = (0..=n).map(|k| to(trains::at(pts, len * k as f64 / n as f64).0)).collect();
                for (k, x) in line.windows(2).enumerate() {
                    let [Some(a), Some(b)] = x else { continue };
                    if !view.contains(*a) && !view.contains(*b) { continue }
                    painter.line_segment([*a, *b], Stroke::new(if own { 4.0 } else { 2.0 }, colour));
                    // (which way they go)
                    let d = *b - *a;
                    if own && k % 12 == 6 && d.length() > 1.0 {
                        let (d, n) = (d.normalized() * 11.0, d.normalized().rot90() * 7.0);
                        painter.add(egui::Shape::convex_polygon(vec![*b + d, *b + n, *b - n], colour, Stroke::new(1.0, Color32::BLACK)));
                    }
                }
            }
            if own {
                for (k, s) in self.stations.iter().enumerate() {
                    let (p, _) = trains::at(&w.there, trains::beside(&w.there, *s).0);
                    if let Some(q) = to(p) {
                        painter.circle(q, 10.0, Color32::from_rgb(30, 90, 190), Stroke::new(2.0, Color32::WHITE));
                        painter.text(q, egui::Align2::CENTER_CENTER, k + 1, egui::FontId::proportional(13.0), Color32::WHITE);
                    }
                }
            }
        }
    }

    /// What is worked out beside the window, taken when it is there.
    fn take(&mut self, ctx: &egui::Context, ed: &mut Editor, roots: &Roots) {
        let Some(dir) = ed.doc.as_ref().map(|d| d.dir.clone()) else { (self.ways, self.finding, self.making) = (None, None, None); return };
        if dir != self.map {
            (self.map, self.ways, self.finding, self.made, self.chosen) = (dir.clone(), None, None, None, 0);
            self.stations.clear();
        }
        match self.making.as_ref().map(|m| m.0.try_recv()) {
            Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(std::time::Duration::from_millis(60)),
            Some(got) => {
                let (_, work) = self.making.take().unwrap();
                if work.is_of(ed) { self.made = Some(Ok(work.end(ed, got.ok()))) }
            }
            None => {}
        }
        match self.finding.as_ref().map(|f| f.0.try_recv()) {
            Some(Err(TryRecvError::Empty)) => ctx.request_repaint_after(std::time::Duration::from_millis(60)),
            Some(got) => {
                let w = got.unwrap_or_default();
                // (the one chosen before, if it is still there)
                let was = self.ways.as_ref().and_then(|o| o.get(self.chosen)).and_then(|o| o.there.get(o.there.len() / 2)).map(|p| p.truncate());
                self.chosen = was.and_then(|p| w.iter().position(|x| x.off(p) < 3.0)).unwrap_or(0);
                (self.ways, self.finding) = (Some(w), None);
            }
            None => {}
        }
        if self.open && self.ways.is_none() && self.finding.is_none() && let Some(doc) = ed.doc.as_ref() {
            let (copy, roots) = (doc.to_read(), roots.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            self.finding = Some((rx, dir));
            std::thread::spawn(move || { let _ = tx.send(trains::ways(&copy, &roots)); });
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, roots: Option<&Roots>) {
        let Some(roots) = roots else { return };
        if !self.open && self.making.is_none() { return }
        self.take(ctx, ed, roots);
        if !self.open { return }
        let dim = |t: &str| RichText::new(t).small().color(pal().text_dim);
        let (mut open, mut go, mut gone, mut draw, mut again) = (true, false, None, None, false);
        let there = ed.doc.as_ref().map(trains::lines).unwrap_or_default();
        egui::Window::new(icons::labelled(Icon::Tram, tr("Trains of the AI", "Trains of the AI"))).id(egui::Id::new("trains window")).open(&mut open).default_width(430.0).show(ctx, |ui| {
            ui.label(RichText::new(tr("They run along a track of the map by themselves, each at its time, in the game and in Try the AI.", "They run along a track of the map by themselves, each at its time, in the game and in Try the AI.")).color(pal().text_dim));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("1. Which train", "1. Which train")).strong());
            for (i, k) in KINDS.iter().enumerate() {
                if ui.radio_value(&mut self.kind, i, k.name).changed() { self.cars = k.cars }
            }
            ui.horizontal(|ui| {
                ui.label(tr("Cars", "Cars"));
                for n in [2, 4, 6, 8, 9] { ui.selectable_value(&mut self.cars, n, n.to_string()); }
                ui.label(dim(&format!("{:.0} m", KINDS[self.kind].length * self.cars as f64)));
            });
            ui.horizontal(|ui| {
                if trains::sound(&roots.content) {
                    ui.label(icons::labelled(Icon::Sound, tr("With the sounds you gave them", "With the sounds you gave them")));
                    if ui.button(tr("Take the sounds away", "Take the sounds away")).clicked() { self.sound = Some(trains::set_sound(&roots.content, None).map_err(|e| format!("{e:#}"))) }
                } else if ui.button(icons::labelled(Icon::Sound, tr("Other sounds…", "Other sounds…"))).on_hover_text(tr("They come with horn, doors and brake. For the motors and the wheels too, choose the folder Sound of a train of Open Rails or MSTS you have: those stay on this computer only", "They come with horn, doors and brake. For the motors and the wheels too, choose the folder Sound of a train of Open Rails or MSTS you have: those stay on this computer only")).clicked() && let Some(d) = rfd::FileDialog::new().set_title(tr("The folder with the sounds of a train", "The folder with the sounds of a train")).pick_folder() {
                    self.sound = Some(trains::set_sound(&roots.content, Some(&d)).map_err(|e| format!("{e:#}")));
                }
            });
            match &self.sound {
                Some(Ok(n)) if *n > 0 => { ui.colored_label(pal().ok, format!("{} {n}. {}", tr("Sounds taken:", "Sounds taken:"), tr("They are heard in the game.", "They are heard in the game."))); }
                Some(Err(e)) => { ui.colored_label(pal().error, e); }
                _ => {}
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr("2. Along which track", "2. Along which track")).strong());
            match &self.ways {
                None => { ui.horizontal(|ui| { ui.spinner(); ui.label(tr("Finding the tracks of the map…", "Finding the tracks of the map…")); }); }
                Some(w) if w.is_empty() => { ui.colored_label(pal().warn, tr("The map has no track yet. Draw one with these:", "The map has no track yet. Draw one with these:")); }
                Some(w) => {
                    if let Some(x) = w.get(self.chosen) {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} {:.1} km", tr("Track chosen:", "Track chosen:"), x.length() / 1000.0));
                            if w.len() > 1 { ui.label(dim(tr("Click another one on the map to change it", "Click another one on the map to change it"))); }
                        });
                        crate::ui::check(ui, &mut self.back, if x.back.is_some() { tr("They come back on the track beside it", "They come back on the track beside it") } else { tr("It comes back on the same track", "It comes back on the same track") });
                        if x.back.is_none() && !x.both { ui.colored_label(pal().warn, tr("Trains go only one way on this track: choose the one they come back on", "Trains go only one way on this track: choose the one they come back on")); }
                        if (w.len() > 1 || x.back.is_some()) && ui.selectable_label(self.pairing, icons::labelled(Icon::Swap, tr("Choose the track to come back on", "Choose the track to come back on"))).clicked() { (self.pairing, self.adding, self.same_way) = (!self.pairing, false, false) }
                        if self.pairing { ui.colored_label(pal().accent, tr("Click on the map on the track beside it", "Click on the map on the track beside it")); }
                        if self.same_way { ui.colored_label(pal().error, tr("Trains go the same way on both. Right click on one of them: Reverse direction, and then look for the tracks again", "Trains go the same way on both. Right click on one of them: Reverse direction, and then look for the tracks again")); }
                        ui.horizontal(|ui| {
                            if ui.selectable_label(self.adding, icons::labelled(Icon::Add, tr("Mark the stations", "Mark the stations"))).clicked() { (self.adding, self.pairing) = (!self.adding, false) }
                            if !self.stations.is_empty() {
                                ui.label(self.stations.len().to_string());
                                if ui.button(tr("Clear the stations", "Clear the stations")).clicked() { self.stations.clear() }
                            }
                        });
                        if self.adding { ui.colored_label(pal().accent, tr("Click on the track where the middle of the train stops", "Click on the track where the middle of the train stops")); }
                    }
                }
            }
            egui::CollapsingHeader::new(tr("Draw a track", "Draw a track")).open(self.ways.as_ref().is_some_and(|w| w.is_empty()).then_some(true)).show(ui, |ui| {
                ui.label(dim(tr("With sleepers, ballast and the third rail, as those of these trains. It is drawn like a street.", "With sleepers, ballast and the third rail, as those of these trains. It is drawn like a street.")));
                egui::Grid::new("trains tracks").show(ui, |ui| {
                    for (i, (_, n)) in TRACKS.iter().enumerate() {
                        let (of, many) = n.split_once(", ").unwrap_or((n, "1"));
                        if ui.button(format!("{of}: {}", if many == "2" { tr("double track", "double track") } else { tr("single track", "single track") })).clicked() { draw = Some(i) }
                        if i % 2 == 1 { ui.end_row() }
                    }
                });
                if ui.button(icons::labelled(Icon::Refresh, tr("Look for the tracks again", "Look for the tracks again"))).clicked() { again = true }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(tr("3. How often", "3. How often")).strong());
            egui::Grid::new("trains grid").num_columns(2).show(ui, |ui| {
                ui.label(tr("A train every", "A train every"));
                ui.add(egui::Slider::new(&mut self.every, 3.0..=60.0).step_by(1.0).suffix(" min"));
                ui.end_row();
                ui.label(tr("First and last", "First and last"));
                ui.horizontal(|ui| {
                    let clock = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:02}:{:02}", v as i32, (v.fract() * 60.0).round() as i32);
                    ui.add(egui::DragValue::new(&mut self.hours[0]).range(0.0..=23.5).speed(0.05).custom_formatter(clock));
                    ui.add(egui::DragValue::new(&mut self.hours[1]).range(0.5..=24.0).speed(0.05).custom_formatter(clock));
                });
                ui.end_row();
                ui.label(tr("Speed", "Speed"));
                ui.add(egui::Slider::new(&mut self.speed, 15.0..=90.0).step_by(5.0).suffix(" km/h"));
                ui.end_row();
            });
            ui.add_space(6.0);
            if self.making.is_some() {
                ui.horizontal(|ui| { ui.spinner(); ui.label(tr("Putting the trains on the track…", "Putting the trains on the track…")); });
                return;
            }
            let ready = self.ways.as_ref().is_some_and(|w| self.chosen < w.len()) && self.hours[1] > self.hours[0];
            go = ui.add_enabled(ready, egui::Button::new(icons::labelled(Icon::Tram, tr("Put the trains", "Put the trains")))).clicked();
            match &self.made {
                Some(Ok(Made { not: Some(why), .. })) => { ui.colored_label(pal().error, if why.is_empty() { tr("It could not be done", "It could not be done") } else { why.as_str() }); }
                Some(Ok(m)) => { ui.colored_label(pal().ok, format!("{}: {} {}, {} {}, {:.0} min", m.line, m.trains, tr("trains", "trains"), m.trips, tr("trips a day", "trips a day"), m.minutes.max(1.0))); }
                Some(Err(e)) => { ui.colored_label(pal().error, e); }
                None => {}
            }
            if !there.is_empty() {
                ui.separator();
                for l in &there {
                    ui.horizontal(|ui| {
                        ui.label(l);
                        if ui.button(icons::labelled(Icon::Delete, tr("Take away", "Take away"))).clicked() { gone = Some(l.clone()) }
                    });
                }
            }
        });
        self.open = open;
        if let Some(l) = gone { trains::remove(ed, &l); self.made = None }
        if again { self.ways = None }
        if let Some(i) = draw {
            match trains::track(&roots.content, i) {
                Ok(f) => {
                    self.news.push(f.clone());
                    ed.set_tool(Tool::Roads);
                    ed.road_type = Some(f);
                    (self.open, self.adding) = (false, false);
                }
                Err(e) => self.made = Some(Err(format!("{e:#}"))),
            }
        }
        if go && let Some(way) = self.ways.as_ref().and_then(|w| w.get(self.chosen)).cloned() {
            let ask = Ask { kind: self.kind, cars: self.cars, way, back: self.back, stations: self.stations.clone(), every: self.every, from: self.hours[0] * 60.0, to: self.hours[1] * 60.0, speed: self.speed };
            (self.made, self.adding, self.pairing) = (None, false, false);
            match trains::begin(ed, roots, ask) {
                Ok((work, job)) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.making = Some((rx, work));
                    std::thread::spawn(move || { let _ = tx.send(job.run()); });
                }
                Err(e) => self.made = Some(Err(e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn trains_window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(2));
        let d = std::env::temp_dir().join("oa-trains-window");
        let roots = Roots { omsi: d.join("omsi"), content: d.join("content") };
        let line = vec![DVec3::ZERO, DVec3::new(0.0, 4200.0, 0.0)];
        let mut w = TrainsUi { open: true, ways: Some(vec![Way { there: line.clone(), back: Some(line), both: false }]), map: ed.doc.as_ref().unwrap().dir.clone(), stations: vec![DVec2::ZERO; 3], ..Default::default() };
        w.made = Some(Ok(Made { line: "Tren Sarmiento".into(), trips: 196, trains: 3, minutes: 7.0, not: None }));
        crate::editor::look_tests::look_ui(&format!("{out}/trenes-ventana.png"), 500, 640, |ctx| w.window(ctx, &mut ed, Some(&roots)));
    }
}
