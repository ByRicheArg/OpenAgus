//! "Try the AI": the map's cars, buses and people moving in the view (see [`crate::ai_try`]),
//! with a small window over them: how many, how fast, one to go along with, and those stuck.


use egui::RichText;
use glam::DVec3;

use crate::ai_try::{AiTry, REACH};
use crate::camera::Camera;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::render::{FrameExtras, Ghost};
use crate::theme::pal;

#[derive(Default)]
pub struct AiTryUi {
    run: Option<AiTry>,
    error: Option<String>,
    map: Option<std::path::PathBuf>,
    /// The figures of the people, made when first needed.
    people: Vec<String>,
    /// The map as it was when the lanes were taken.
    made_for: u64,
    at: DVec3,
    roots: Option<Roots>,
    stuck: Vec<DVec3>,
    next: usize,
    /// What the game will make of the map as it is saved.
    game: Option<crate::ai_game::Report>,
}

fn stamp(ed: &Editor) -> u64 {
    ed.doc.as_ref().map_or(0, |d| d.tiles.values().map(|t| t.content_rev).fold(d.tiles.len() as u64, |a, r| a.wrapping_mul(31).wrapping_add(r)))
}

impl AiTryUi {
    pub fn toggle(&mut self, ed: &Editor, roots: Option<&Roots>, at: DVec3) {
        if self.run.take().is_some() {
            return;
        }
        self.start(ed, roots, at);
    }

    fn start(&mut self, ed: &Editor, roots: Option<&Roots>, at: DVec3) {
        let (Some(doc), Some(roots)) = (ed.doc.as_ref(), roots) else { return };
        let was = self.run.take().map(|r| (r.want, r.speed, r.buses, r.people));
        match AiTry::start(doc, roots, at) {
            Ok(mut r) => {
                if let Some(w) = was { (r.want, r.speed, r.buses, r.people) = w }
                self.run = Some(r);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        if self.people.is_empty() {
            self.people = (0..crate::light_people::PEOPLE).filter_map(|i| crate::light_people::person(&roots.content, i).map_err(|e| log::warn!("people: {e}")).ok()).collect();
        }
        self.roots = Some(roots.clone());
        self.map = Some(doc.dir.clone());
        self.made_for = stamp(ed);
        self.at = at;
        self.stuck.clear();
        self.game = Some(crate::ai_game::check(doc, roots, doc.is_dirty(), false));
    }

    /// Esc: the camera leaves the vehicle it goes with.
    pub fn cancel(&mut self) -> bool {
        self.run.as_mut().is_some_and(|r| r.follow.take().is_some())
    }

    /// The seconds the lights' programs are at.
    pub fn clock(&self) -> Option<f32> {
        self.run.as_ref().filter(|r| !r.sim.lights.is_empty()).map(|r| r.sim.day_time as f32)
    }

    pub fn show(&self, cam: &Camera, x: &mut FrameExtras) {
        let Some(r) = &self.run else { return };
        for (_, rel, world, rot) in r.vehicles() {
            x.ghosts.push(Ghost { rel, world, rot, tint: [0.0; 4] });
        }
        if !self.people.is_empty() {
            let near = 260.0f64.max(cam.distance * 1.2);
            for (p, h, seed) in r.people() {
                if (p - cam.target).truncate().length() < near {
                    x.ghosts.push(Ghost { rel: self.people[(seed >> 20) as usize % self.people.len()].clone(), world: p, rot: [h, 0.0, 0.0], tint: [0.0; 4] });
                }
            }
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context, ed: &Editor, dt: f32, cam: &mut Camera) {
        if self.run.is_some() && ed.doc.as_ref().map(|d| &d.dir) != self.map.as_ref() {
            self.run = None;
        }
        let Some(r) = self.run.as_mut() else { return };
        r.tick(dt, cam.target);
        if let Some((p, h, _)) = r.followed() {
            cam.target = p + DVec3::Z * 1.5;
            // (behind it, turning as it turns)
            let turn = crate::roads::signed_deg(h - cam.yaw);
            cam.yaw += turn * (dt as f64 * 1.5).min(1.0);
        }
        self.next += 1;
        if self.next % 30 == 0 {
            self.stuck = r.stuck();
        }
        // (gone far: the lanes there are taken)
        if !r.loading() && (cam.target - self.at).truncate().length() > REACH * 0.6 {
            let roots = self.roots.clone();
            self.start(ed, roots.as_ref(), cam.target);
        }
        ctx.request_repaint();
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, view: egui::Rect, save: &mut bool) {
        if let Some(e) = self.error.clone() {
            let mut open = true;
            egui::Window::new(icons::labelled(Icon::Car, tr("Try the AI", "Try the AI"))).id(egui::Id::new("ai try error")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| ui.label(e));
            if !open { self.error = None }
        }
        if self.run.is_none() {
            return;
        }
        let changed = self.next % 60 == 1 && stamp(ed) != self.made_for;
        let mut open = true;
        let (mut again, mut go) = (false, None);
        let stuck = &self.stuck;
        let game = &self.game;
        let (mut look, mut mend) = (false, None);
        let r = self.run.as_mut().unwrap();
        egui::Window::new(icons::labelled(Icon::Car, tr("Try the AI", "Try the AI"))).id(egui::Id::new("ai try window")).open(&mut open).default_pos(view.left_top() + egui::vec2(12.0, 12.0)).default_width(300.0).resizable(false).show(ctx, |ui| {
            if r.loading() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Reading the vehicles…", "Reading the vehicles…"));
                });
                return;
            }
            let (cars, buses, people) = r.counts();
            ui.label(format!("{} {cars}   {} {buses}   {} {people}", tr("Cars:", "Cars:"), tr("Buses:", "Buses:"), tr("People:", "People:")));
            ui.horizontal(|ui| {
                if ui.button(icons::labelled(if r.paused { Icon::Play } else { Icon::Pause }, if r.paused { tr("Go on", "Go on") } else { tr("Pause", "Pause") })).clicked() { r.paused = !r.paused }
                for v in [1.0f32, 2.0, 4.0] {
                    if ui.selectable_label(r.speed == v, format!("x{v}")).clicked() { r.speed = v }
                }
            });
            ui.add(egui::Slider::new(&mut r.want, 0..=200).text(tr("Cars and people", "Cars and people")));
            ui.horizontal(|ui| {
                crate::ui::check(ui, &mut r.buses, tr("Buses", "Buses"));
                crate::ui::check(ui, &mut r.people, tr("People on foot", "People on foot"));
            });
            if r.buses && (r.lines() == 0 || !r.has_buses()) {
                let why = if r.lines() == 0 { tr("The map has no lines yet: no buses. Put real ones with Transit > Buses of the AI", "The map has no lines yet: no buses. Put real ones with Transit > Buses of the AI") } else { tr("The buses of the map's lines are not installed", "The buses of the map's lines are not installed") };
                ui.label(RichText::new(why).small().color(pal().text_dim));
            }
            ui.horizontal(|ui| {
                if ui.button(icons::labelled(Icon::Focus, tr("Go along with one", "Go along with one"))).clicked() { r.follow_next() }
                if r.follow.is_some() && ui.button(tr("Leave it", "Leave it")).clicked() { r.follow = None }
                if let Some((_, _, l)) = r.followed().filter(|f| !f.2.is_empty()) { ui.label(format!("{} {l}", tr("Line", "Линия"))); }
            });
            ui.separator();
            if let Some(g) = game {
                ui.label(RichText::new(tr("In the game", "In the game")).strong());
                for n in &g.notes {
                    ui.label(RichText::new(&n.text).color(if n.bad { pal().error } else { pal().text_dim }));
                    let what = match n.fix {
                        Some(crate::ai_game::Fix::Save) => tr("Save the map", "Save the map"),
                        Some(crate::ai_game::Fix::Cars) => tr("Put the game's cars on this map", "Put the game's cars on this map"),
                        Some(crate::ai_game::Fix::Curves) => tr("Put it right", "Put it right"),
                        None => continue,
                    };
                    if ui.button(what).clicked() { mend = n.fix }
                }
                if g.notes.iter().all(|n| !n.bad) { ui.label(RichText::new(tr("Its cars drive in the game too.", "Its cars drive in the game too.")).color(pal().ok)); }
                for l in &g.lines {
                    let (c, t) = if l.trips > 0 && l.run == l.trips { (pal().ok, format!("{}: {} {}", l.name, l.trips, tr("departures a day", "departures a day"))) } else { (pal().error, format!("{}: {}/{}. {}", l.name, l.run, l.trips, l.why)) };
                    ui.label(RichText::new(t).color(c));
                }
                if r.lines() > 0 && g.lines.is_empty() { look = ui.button(icons::labelled(Icon::Check, tr("See if the lines run in the game", "See if the lines run in the game"))).on_hover_text(tr("Runs the saved timetable through openOMSI's own: it may take some seconds", "Runs the saved timetable through openOMSI's own: it may take some seconds")).clicked() }
                if !g.lines.is_empty() { ui.label(RichText::new(tr("A bus comes at the hours of its line: in the game choose a day and a time when it runs.", "A bus comes at the hours of its line: in the game choose a day and a time when it runs.")).small().color(pal().text_dim)); }
                ui.separator();
            }
            if stuck.is_empty() {
                ui.label(RichText::new(tr("Nobody is stuck.", "Nobody is stuck.")).color(pal().ok));
            } else {
                ui.horizontal(|ui| {
                    ui.colored_label(pal().error, format!("{} {}", tr("Stuck:", "Stuck:"), stuck.len()));
                    if ui.button(tr("Go to", "Перейти")).clicked() { go = Some(stuck[self.next % stuck.len()]) }
                });
            }
            if r.missing > 0 {
                ui.label(RichText::new(format!("{} {}", tr("Vehicles of the map's lists that are not installed:", "Vehicles of the map's lists that are not installed:"), r.missing)).small().color(pal().text_dim));
            }
            ui.label(RichText::new(tr("Nothing of this is saved in the map. After changing streets, start again.", "Nothing of this is saved in the map. After changing streets, start again.")).small().color(pal().text_dim));
            again = ui.button(icons::labelled(Icon::Refresh, tr("Start again", "Start again"))).clicked();
        });
        if let Some(p) = go {
            self.run.as_mut().unwrap().follow = None;
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("ai try go"), [p.x, p.y, p.z]));
        }
        if let Some(roots) = self.roots.clone() {
            match mend {
                Some(crate::ai_game::Fix::Save) => *save = true,
                Some(f) => { if crate::ai_game::mend(ed, &roots, f) { *save = true } }
                None => {}
            }
            // (looked at again once the map is saved)
            let doc = ed.doc.as_ref().filter(|_| look || self.next % 60 == 2);
            if let Some(doc) = doc {
                let asked = look || self.game.as_ref().is_some_and(|g| !g.lines.is_empty());
                let stale = self.game.as_ref().is_some_and(|g| g.notes.iter().any(|n| n.fix == Some(crate::ai_game::Fix::Save))) != doc.is_dirty();
                if look || stale { self.game = Some(crate::ai_game::check(doc, &roots, doc.is_dirty(), asked && !doc.is_dirty())) }
            }
        }
        if !open {
            self.run = None;
        } else if again || changed && self.run.as_ref().is_some_and(|r| !r.loading()) {
            let (roots, at) = (self.roots.clone(), self.at);
            self.start(ed, roots.as_ref(), at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::tile_origin;
    use glam::DVec2;
    use std::collections::HashSet;

    /// The AI on streets the street maker laid: it drives, waits at the crossings and nobody
    /// ends up stuck or off his lane; people walk. (`LOOK_OUT=dir`: seen too.)
    #[test]
    fn the_ai_drives_about_on_made_streets() {
        let (mut ed, mut a, d, _) = crate::editor::photo_street_tests::built("aitry", &crate::editor::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
        let roots = a.roots();
        let at = DVec3::new(255.0, 150.0, 0.0);
        let mut r = AiTry::start(ed.doc.as_ref().unwrap(), &roots, at).unwrap();
        r.want = 40;
        let t = std::time::Instant::now();
        while r.loading() { r.tick(0.02, at); std::thread::sleep(std::time::Duration::from_millis(5)); }
        println!("AI lanes {} read in {:?}", r.lanes, t.elapsed());
        r.tick(0.05, at);
        let (cars, _, people) = r.counts();
        assert!(cars > 15, "{cars} cars");
        let was: std::collections::HashMap<u64, DVec3> = r.vehicles().iter().map(|v| (v.0, v.2)).collect();
        let t = std::time::Instant::now();
        let (mut far, mut worst) = (HashSet::new(), 0.0f64);
        for _ in 0..1800 {
            r.tick(0.05, at);
            for (id, _, p, _) in r.vehicles() {
                if was.get(&id).is_some_and(|w| (*w - p).length() > 40.0) { far.insert(id); }
                let l = r.sim.net.nearest_lane(p, omsi_sim::traffic::LaneKind::Street).map_or(99.0, |n| n.2);
                worst = worst.max(l);
            }
        }
        println!("AI {cars} cars {people} people, {} drove off, worst {worst:.1} m off a lane, stuck {}, {:.2} ms a frame", far.len(), r.stuck().len(), t.elapsed().as_secs_f64() * 1000.0 / 1800.0);
        assert!(far.len() * 3 > cars * 2, "{} of {cars} drove", far.len());
        assert!(r.stuck().is_empty(), "{:?}", r.stuck());
        assert!(worst < 4.0, "{worst}");
        if let Ok(out) = std::env::var("LOOK_OUT") {
            let game = Some(crate::ai_game::check(ed.doc.as_ref().unwrap(), &roots, false, false));
            let mut ui = AiTryUi { game, run: Some(r), people: (0..crate::light_people::PEOPLE).filter_map(|i| crate::light_people::person(&roots.content, i).ok()).collect(), ..Default::default() };
            crate::editor::look_tests::look_ui(&format!("{out}/ia-ventana.png"), 700, 420, |ctx| { crate::i18n::set(crate::i18n::from_code("es")); ui.window(ctx, &mut ed, ctx.content_rect(), &mut false) });
            let mut x = FrameExtras::default();
            ui.show(&Camera::default(), &mut x);
            // (put on the map as objects, to be drawn)
            for g in x.ghosts {
                let k = crate::doc::tile_of(DVec2::new(g.world.x, g.world.y));
                let p = g.world - tile_origin(k).extend(0.0);
                let doc = ed.doc.as_mut().unwrap();
                let id = doc.new_id();
                if let Some(t) = doc.tiles.get_mut(&k) { t.tile.objects.push(omsi_map::MapObject { file: g.rel, id, pos: [p.x, p.y, p.z], rot: g.rot, ..Default::default() }); t.touch_content(); }
            }
            for (n, at, far, yaw, pitch) in [("ia-1", (255.0, 160.0), 90.0, 25.0, 32.0), ("ia-2", (200.0, 60.0), 40.0, 70.0, 16.0)] {
                crate::editor::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(at.0, at.1, 1.0), far, yaw, pitch, 11.0);
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
