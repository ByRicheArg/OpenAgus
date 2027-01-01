//! What the game will make of the map's AI: the files of the saved map read as openOMSI reads
//! them, its cars counted as openOMSI counts them and each line's trips put on the lanes by
//! openOMSI's own timetable (`omsi-sim`), so that what drives in the view and not in the game
//! is found, said and, where it can be, put right.

use std::path::{Path, PathBuf};

use glam::DVec2;
use omsi_sim::ai_traffic::{setup::RandomTypes, TrafficSim};
use omsi_sim::timetable_run::{Placed, ScheduleSim, TimetableWorld};
use omsi_sim::traffic::{LaneKind, Network};
use omsi_sim::world_data::ObjectPlaces;
use omsi_sim::SimClock;

use crate::doc::{tile_origin, Document};
use crate::i18n::tr;
use crate::install::Roots;

/// What the program can put right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    Save,
    /// Cars of the game's own maps for a map without any.
    Cars,
    /// A curve over the day for the groups that have none.
    Curves,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub bad: bool,
    pub text: String,
    pub fix: Option<Fix>,
}

/// A line of the timetable: its trips on a working day, and why some do not run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineRun {
    pub name: String,
    pub trips: usize,
    pub run: usize,
    pub why: String,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub notes: Vec<Note>,
    pub lines: Vec<LineRun>,
}

impl Report {
    #[cfg(test)]
    pub fn cars_drive(&self) -> bool {
        !self.notes.iter().any(|n| n.bad)
    }
}

struct World<'a> {
    omsi: &'a Path,
    dir: PathBuf,
    lists: omsi_map::AiLists,
    tiles: Vec<(i32, i32)>,
    places: ObjectPlaces,
}

impl TimetableWorld for World<'_> {
    fn root(&self) -> &Path { self.omsi }
    fn map_dir(&self) -> &Path { &self.dir }
    fn chrono_dirs(&self) -> Vec<PathBuf> { Vec::new() }
    fn ailists(&self) -> &omsi_map::AiLists { &self.lists }
    fn raw_tiles(&self) -> Vec<(i32, i32)> { self.tiles.clone() }
    fn has_tile(&self, key: (i32, i32)) -> bool { self.tiles.contains(&key) }
    fn date(&self) -> i32 { 20260601 }
    fn object_positions(&self) -> &ObjectPlaces { &self.places }
    fn stop_side(&self, _: i64) -> f32 { 0.0 }
}

/// The cars: the saved files, read as the game does.
fn cars(roots: &Roots, dir: &Path, global: &omsi_map::GlobalCfg, notes: &mut Vec<Note>) {
    let t = crate::traffic::Traffic::load(dir);
    let default = omsi_map::AiLists::load(&omsi_cfg::resolve_path(dir, "ailists.cfg")).map(|l| l.default_group).unwrap_or(0);
    let mut bad = |text: &str, fix: Option<Fix>| notes.push(Note { bad: true, text: text.to_string(), fix });
    let there = |f: &str| roots.all().iter().any(|r| omsi_cfg::vfs::is_file(&omsi_cfg::resolve_path(r, f)));
    let about: Vec<&omsi_map::ailists::AiGroup> = t.groups.iter().enumerate().filter(|(i, g)| {
        !g.is_depot && g.hof.is_none() && !g.vehicles.iter().any(|v| v.file.to_lowercase().ends_with(".zug")) && if t.has_veh_groups { t.veh_groups.iter().any(|v| v.0.trim().eq_ignore_ascii_case(g.name.trim())) } else { *i == default }
    }).map(|x| x.1).collect();
    if about.iter().all(|g| g.vehicles.is_empty()) {
        return bad(tr("The map names no cars of its own: those you see here are the game's, and in the game its streets are empty.", "The map names no cars of its own: those you see here are the game's, and in the game its streets are empty."), Some(Fix::Cars));
    }
    let cars: Vec<&str> = about.iter().flat_map(|g| g.vehicles.iter().map(|v| v.file.as_str())).collect();
    let missing = cars.iter().filter(|f| !there(f)).count();
    if missing == cars.len() {
        return bad(tr("None of the cars the map names is installed: in the game its streets are empty.", "None of the cars the map names is installed: in the game its streets are empty."), Some(Fix::Cars));
    }
    if !t.density.is_empty() {
        let runs = |name: &str| t.density.iter().any(|g| g.name.trim().eq_ignore_ascii_case(name.trim()) && g.factor > 0.0 && g.densities.iter().any(|d| d.1.iter().any(|p| p.1 > 0.0)));
        let still: Vec<&str> = about.iter().filter(|g| !g.vehicles.is_empty() && !runs(&g.name)).map(|g| g.name.trim()).collect();
        if !still.is_empty() {
            let text = format!("{} {}", tr("In the game these cars never come out, for want of a curve over the day (unsched_trafficdens.txt):", "In the game these cars never come out, for want of a curve over the day (unsched_trafficdens.txt):"), still.join(", "));
            return bad(&text, Some(Fix::Curves));
        }
    } else if !global.traffic_density_road.is_empty() && global.traffic_density_road.iter().all(|p| p.1 <= 0.0) {
        return bad(tr("The map's road traffic is at zero all day (Traffic and AI)", "The map's road traffic is at zero all day (Traffic and AI)"), None);
    }
    if missing > 0 {
        notes.push(Note { bad: false, text: format!("{} {missing}/{}", tr("Cars of the map that are not installed:", "Cars of the map that are not installed:"), cars.len()), fix: None });
    }
}

/// The map as it is saved, looked at the way the game does. `unsaved`: there are changes the
/// game cannot know of. `lines`: the lines' trips too (their buses are read for it).
pub fn check(doc: &Document, roots: &Roots, unsaved: bool, lines: bool) -> Report {
    let mut r = Report::default();
    let dir = doc.dir.clone();
    if unsaved || doc.fresh || !omsi_cfg::vfs::is_file(&omsi_cfg::resolve_path(&dir, "global.cfg")) {
        r.notes.push(Note { bad: true, text: tr("The map has changes that are not saved: the game does not see them.", "The map has changes that are not saved: the game does not see them.").into(), fix: Some(Fix::Save) });
        if !omsi_cfg::vfs::is_file(&omsi_cfg::resolve_path(&dir, "global.cfg")) {
            return r;
        }
    }
    let global = omsi_map::GlobalCfg::load(&omsi_cfg::resolve_path(&dir, "global.cfg")).unwrap_or_default();
    cars(roots, &dir, &global, &mut r.notes);
    if !lines {
        return r;
    }
    // ---- the buses
    let mut places = ObjectPlaces::default();
    places.add_index(doc.tiles.iter().flat_map(|(k, t)| {
        let org = tile_origin(*k);
        t.tile.objects.iter().map(move |o| (o.id, ((org + DVec2::new(o.pos[0], o.pos[1])).extend(o.pos[2]), o.rot)))
    }), []);
    let world = World { omsi: &roots.omsi, dir: dir.clone(), lists: omsi_map::AiLists::load(&omsi_cfg::resolve_path(&dir, "ailists.cfg")).unwrap_or_default(), tiles: doc.order.clone(), places };
    // (a Tuesday in term)
    let clock = SimClock { year: 2026, day_of_year: 153, time: 0.0, ..Default::default() };
    let mut plan = ScheduleSim::new(&roots.omsi, &world, &clock);
    if plan.data.lines.is_empty() {
        return r;
    }
    let (lanes, lights, of) = crate::ai_try::lanes_all(doc, roots);
    let mut net = Network { lanes, left_hand: doc.global.left_hand_traffic, ..Default::default() };
    crate::ai_try::link(&mut net, false);
    if !net.lanes.iter().any(|l| l.kind == LaneKind::Street && !l.no_cars && l.density > 0.0) {
        r.notes.push(Note { bad: true, text: tr("No street of the map lets cars in", "No street of the map lets cars in").into(), fix: None });
    }
    let none = RandomTypes { types: Vec::new(), groups: Vec::new(), group_curves: false, group_uvg: Vec::new(), uvg_defaults: Vec::new() };
    let mut sim = TrafficSim::assemble(&roots.omsi, net, none, lights, of, (Vec::new(), doc.order.clone()), Vec::new(), (1.0, 0), 0);
    let mut lines: Vec<LineRun> = plan.data.lines.iter().map(|l| LineRun { name: l.name.clone(), ..Default::default() }).collect();
    // each trip once: a tour's day is as good as another's
    let mut seen = std::collections::HashMap::new();
    for i in plan.upcoming(0.0, 86400.0 * 1.25) {
        let (trip, group, tour) = (plan.trip_of(i).name.clone(), plan.departure_ai_group(i).to_string(), plan.departure_tour(i).to_string());
        let Some(l) = plan.data.lines.iter().position(|l| l.tours.iter().any(|t| t.number == tour && t.ai_group == group && t.trips.iter().any(|x| x.trip.eq_ignore_ascii_case(&trip)))) else { continue };
        lines[l].trips += 1;
        let why = match seen.get(&(trip.clone(), group.clone())) {
            Some(w) => w,
            None => {
                let w = if group.trim().is_empty() {
                    tr("its tours name no depot: only you drive them", "its tours name no depot: only you drive them").to_string()
                } else if plan.choose(i, &world).is_none() {
                    format!("{} {group}", tr("no bus of its depot can be read:", "no bus of its depot can be read:"))
                } else {
                    match plan.place_departure(i, &world, &mut sim, 0.0, None) {
                        Ok(_) => String::new(),
                        Err(Placed::Wait) => tr("its way begins off the map's tiles", "its way begins off the map's tiles").to_string(),
                        Err(_) => tr("its way is broken: make the trip again", "its way is broken: make the trip again").to_string(),
                    }
                };
                seen.entry((trip, group)).or_insert(w)
            }
        };
        if why.is_empty() { lines[l].run += 1 } else { lines[l].why = why.clone() }
    }
    for l in lines.iter_mut().filter(|l| l.trips == 0) {
        l.why = tr("no departure on a working day", "no departure on a working day").into();
    }
    r.lines = lines;
    r
}

/// Put right what can be, as one step.
pub fn mend(ed: &mut crate::editor::Editor, roots: &Roots, fix: Fix) -> bool {
    let Some(doc) = ed.doc.as_mut() else { return false };
    let before = crate::history::Snapshot { traffic: Some(doc.traffic.clone()), ..Default::default() };
    let n = match fix {
        Fix::Save => 0,
        Fix::Cars => doc.traffic.give_cars(roots),
        Fix::Curves => doc.traffic.mend_density(),
    };
    if n > 0 {
        ed.history.push_snapshot(tr("Cars in the game", "Cars in the game"), before);
    }
    n > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cars of a map saved with a group the game gives no traffic are found out, and
    /// come out again once it is put right.
    #[test]
    fn cars_that_only_drive_in_the_editor_are_found() {
        let (mut ed, a, d) = crate::editor::rehearse_tests::troubled("aigame");
        let roots = a.roots();
        let see = |ed: &crate::editor::Editor, unsaved: bool| check(ed.doc.as_ref().unwrap(), &roots, unsaved, false);
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        println!("GAME as saved {:?}", see(&ed, false).notes);
        assert!(see(&ed, true).notes.iter().any(|n| n.fix == Some(Fix::Save)));
        // no cars of its own
        ed.doc.as_mut().unwrap().traffic.groups.retain(|g| g.is_depot);
        ed.doc.as_mut().unwrap().traffic.touch(crate::traffic::File::AiLists);
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        assert!(see(&ed, false).notes.iter().any(|n| n.fix == Some(Fix::Cars)));
        // (another map here has some)
        let other = roots.content.join("maps").join("Otro");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::create_dir_all(roots.content.join("Vehicles/Autos")).unwrap();
        std::fs::write(roots.content.join("Vehicles/Autos/uno.ovh"), "").unwrap();
        std::fs::write(other.join("ailists.cfg"), crate::traffic::ailists_text(&[omsi_map::ailists::AiGroup { name: "Autos".into(), vehicles: vec![omsi_map::ailists::AiVehicleEntry { file: "Vehicles\\Autos\\uno.ovh".into(), weight: 1.0, ..Default::default() }], ..Default::default() }])).unwrap();
        assert!(mend(&mut ed, &roots, Fix::Cars));
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        assert!(see(&ed, false).cars_drive(), "{:?}", see(&ed, false).notes);
        // as an earlier version wrote a group put on the streets
        let t = &mut ed.doc.as_mut().unwrap().traffic;
        let name = t.groups.iter().find(|g| !g.is_depot).unwrap().name.clone();
        (t.has_veh_groups, t.veh_groups) = (true, vec![(name.clone(), 1)]);
        t.density = vec![omsi_map::ailists::UnschedGroup { name, factor: 1.0, densities: Vec::new() }];
        t.touch(crate::traffic::File::VehGroups);
        t.touch(crate::traffic::File::Density);
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        println!("GAME without a curve {:?}", see(&ed, false).notes);
        assert!(see(&ed, false).notes.iter().any(|n| n.fix == Some(Fix::Curves)));
        assert!(mend(&mut ed, &roots, Fix::Curves));
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        assert!(see(&ed, false).cars_drive(), "{:?}", see(&ed, false).notes);
        let _ = std::fs::remove_dir_all(d);
    }
}
