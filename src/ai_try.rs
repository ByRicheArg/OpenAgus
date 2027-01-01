//! The AI tried in the view, without opening the game: openOMSI's own traffic (`omsi-sim`)
//! on the lanes of the map as it is now. Cars of the map's AI lists, the buses of its lines
//! and people on the footways; nothing of it is written to the map.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use glam::{DVec2, DVec3};
use omsi_geometry::SplineCurve;
use omsi_scenery::{PathDef, SceneryObject, Spline};
use omsi_sim::ai_traffic::{bus_service, control::Removal, model::BusSetup, setup::RandomTypes, TrafficSim};
use omsi_sim::traffic::{Lane, LaneBuilder, LaneKey, LaneKind, Network, TrafficLightController};
use omsi_sim::{SimClock, VehicleHost, VehicleInstance, VehicleType};

use crate::doc::{tile_origin, Document, TileKey};
use crate::i18n::tr;
use crate::install::Roots;
use crate::place::Pose;

/// How far round the place looked at the lanes are taken (m): at first few, to be soon at it,
/// then more; and how far cars are kept.
pub const REACH: f64 = 1500.0;
pub const FIRST: f64 = 650.0;
const NEAR: f64 = 420.0;
/// Cars do not come up nearer than this to the place looked at (m), but at the start.
const OUT_OF_SIGHT: f64 = 130.0;
/// Standing this long (s) without a light or a stop, a vehicle is stuck.
const STUCK: f32 = 45.0;

/// A line's way one way: the lanes and the stops on them.
struct BusPlan {
    line: String,
    route: Vec<usize>,
    /// Which of the route's lanes, how far along it, the stop's IDCode.
    stops: Vec<(usize, f32, i64)>,
    /// The buses its depots have: file and paint, a tab between them.
    files: Vec<String>,
    /// On a track: trains run it.
    rail: bool,
    /// Until the next one starts (s).
    wait: f32,
}

struct Walker {
    lane: usize,
    s: f32,
    speed: f32,
    seed: u64,
}

/// A vehicle's file and what the game reads of it.
type Loaded = Vec<(String, Arc<VehicleType>, f32, Option<String>)>;
/// A train's cars: file, type, whether it is turned round.
type Cars = Vec<(String, Arc<VehicleType>, bool)>;

pub struct AiTry {
    pub sim: TrafficSim,
    pub speed: f32,
    pub paused: bool,
    pub want: usize,
    pub buses: bool,
    pub people: bool,
    /// The vehicle the camera goes with.
    pub follow: Option<u64>,
    loading: Option<Receiver<(Loaded, Vec<(String, Cars)>)>>,
    /// The cars that drive about (file, type, weight), and the buses' types.
    cars: Vec<(String, Arc<VehicleType>, f32)>,
    fleet: Vec<(String, Arc<VehicleType>, String)>,
    /// The trains, by their `.zug`.
    trains: Vec<(String, Cars)>,
    /// Each vehicle's file, to draw it.
    files: HashMap<u64, String>,
    /// The line of each bus.
    lines: HashMap<u64, String>,
    plans: Vec<BusPlan>,
    walkers: Vec<Walker>,
    walks: Vec<usize>,
    started: bool,
    rng: u64,
    centre: DVec3,
    /// Vehicles named by the map's lists that are not installed.
    pub missing: usize,
    pub lanes: usize,
}

/// What a road's or an object's file says, read once.
#[derive(Default)]
struct Defs {
    roots: Vec<PathBuf>,
    splines: HashMap<String, Option<Arc<Spline>>>,
    objects: HashMap<String, Option<Arc<SceneryObject>>>,
}

impl Defs {
    fn path(&self, rel: &str) -> Option<PathBuf> {
        self.roots.iter().map(|r| omsi_cfg::resolve_path(r, rel)).find(|p| omsi_cfg::vfs::exists(p))
    }
    fn spline(&mut self, rel: &str) -> Option<Arc<Spline>> {
        let key = rel.to_lowercase();
        if !self.splines.contains_key(&key) {
            let s = self.path(rel).and_then(|p| Spline::load(&p).ok()).map(Arc::new);
            self.splines.insert(key.clone(), s);
        }
        self.splines[&key].clone()
    }
    fn object(&mut self, rel: &str) -> Option<Arc<SceneryObject>> {
        let key = rel.to_lowercase();
        if !self.objects.contains_key(&key) {
            let s = self.path(rel).and_then(|p| SceneryObject::load(&p).ok()).map(Arc::new);
            self.objects.insert(key.clone(), s);
        }
        self.objects[&key].clone()
    }
}

/// A path's lanes with the `[rule]`s the map puts on it, as openOMSI makes them (`omsi-scene`,
/// `lanes.rs`).
#[allow(clippy::too_many_arguments)]
fn push_lanes(out: &mut Vec<Lane>, p: &PathDef, pts: Vec<DVec3>, dir: i32, rules: &[omsi_map::MapRule], key: LaneKey, source: u32, light: Option<(usize, usize)>, name: &str) {
    let on = |kind: &str| rules.iter().filter(|r| r.path_index == key.path as i32 && r.kind.eq_ignore_ascii_case(kind) && !r.kill).map(|r| r.value as f32).last();
    let density = rules.iter().filter(|r| r.path_index == key.path as i32 && r.kind.eq_ignore_ascii_case("trafficdensity") && !r.kill && r.extra <= 0.0).map(|r| (r.value as f32).max(0.0)).last();
    let turn = match p.params.get(11).filter(|_| source == 2).map(|t| *t as i32) { Some(2) => 1, Some(3) => 2, _ => 0 };
    let mut push = |pts: Vec<DVec3>, reversed: bool| {
        let mut l = LaneBuilder::polyline(pts, LaneKind::from_code(p.kind), p.width);
        if let Some(v) = on("priority") { l.priority = v }
        if let Some(v) = on("speedlimit").filter(|v| *v > 0.0) { l.speed_limit_kmh = v }
        l.density = density.unwrap_or(1.0);
        l.no_cars = on("no_cars").is_some();
        l.rule_bus = on("bus").is_some();
        l.rule_trucks = on("trucks").is_some();
        l.no_overtaking = on("overtaking_prohib").is_some();
        l.turn = turn;
        l.source = source;
        l.key = Some(key);
        l.reversed = reversed;
        l.traffic_light = light;
        l.name = name.to_string();
        out.push(l);
    };
    let back = |pts: &[DVec3]| pts.iter().rev().copied().collect::<Vec<_>>();
    match dir {
        1 => push(back(&pts), true),
        2 => {
            let b = back(&pts);
            push(pts, false);
            push(b, true);
        }
        _ => push(pts, false),
    }
}

/// The lanes round `at`, their lights' programs and which object has which.
fn lanes_round(doc: &Document, defs: &mut Defs, at: DVec2, reach: f64) -> (Vec<Lane>, Vec<TrafficLightController>, hashbrown::HashMap<i64, usize>) {
    let mut lanes = Vec::new();
    let mut lights = Vec::new();
    let mut of = hashbrown::HashMap::new();
    let near = |p: DVec2, r: f64| (p - at).length() < reach + r;
    // (a crossing's program runs where a signal hangs on it)
    let parents: HashSet<i64> = doc.tiles.iter().flat_map(|(k, t)| t.display(k.1).objects.iter().filter_map(|o| o.var_parent).collect::<Vec<_>>()).collect();
    for (k, td) in &doc.tiles {
        let org = tile_origin(*k);
        if !near(org + DVec2::splat(crate::doc::tile_size() * 0.5), crate::doc::tile_size()) {
            continue;
        }
        let t = td.display(k.1);
        for s in t.splines.iter().filter(|s| !s.deleted) {
            let c = SplineCurve::from_map(s, org);
            if !near(c.point_at(0.0).truncate(), s.length) {
                continue;
            }
            let Some(def) = defs.spline(&s.file) else { continue };
            let n = (s.length / 3.0).ceil().clamp(1.0, 300.0) as usize;
            let side = if s.mirror { -1.0 } else { 1.0 };
            for (pi, p) in def.paths.iter().enumerate() {
                let pts = (0..=n).map(|i| c.offset_point(s.length * i as f64 / n as f64, side * p.start[0] as f64, p.start[2] as f64)).collect();
                let dir = match (p.direction, s.mirror) { (0, true) => 1, (1, true) => 0, (d, _) => d };
                push_lanes(&mut lanes, p, pts, dir, &s.rules, LaneKey { tile: *k, id: s.id, path: pi as u16 }, 1, None, &s.file);
            }
        }
        for o in &t.objects {
            if !near(org + DVec2::new(o.pos[0], o.pos[1]), 60.0) {
                continue;
            }
            let Some(sco) = defs.object(&o.file) else { continue };
            if sco.paths.is_empty() {
                continue;
            }
            let controller = (!sco.traffic_lights.is_empty() && (parents.contains(&o.id) || sco.is_traffic_light)).then(|| {
                let program = sco.traffic_lights.iter().map(|l| (l.phases.iter().map(|p| (p.state, p.duration)).collect(), l.approach_dist)).collect();
                lights.push(TrafficLightController::from_program(program, sco.traffic_lights_group, &sco.traffic_light_stop, &sco.traffic_light_jump));
                of.insert(o.id, lights.len() - 1);
                lights.len() - 1
            });
            let pose = Pose::of_object(doc.object_world(*k, o, sco.absolute_height()), o.rot);
            let field = defs.path(&o.file).and_then(|p| crate::object_paths::load_field(&sco, &p));
            for (pi, p) in sco.paths.iter().enumerate() {
                let c = crate::lanes::object_path_curve(p);
                if c.length <= 0.05 {
                    continue;
                }
                let n = (c.length / 2.0).ceil().clamp(1.0, 200.0) as usize;
                let pts = (0..=n).map(|i| crate::object_paths::world_point(&c, c.length * i as f64 / n as f64, &pose, field.as_ref())).collect();
                let light = controller.and_then(|c| sco.path_traffic_light.get(pi).copied().filter(|t| *t >= 0).map(|t| (c, t as usize)));
                push_lanes(&mut lanes, p, pts, p.direction, &o.rules, LaneKey { tile: *k, id: o.id, path: pi as u16 }, 2, light, &o.file);
            }
        }
    }
    (lanes, lights, of)
}

/// The lanes of the whole map, as the game has them, to put trips on and not to drive: who
/// crosses whom at the junctions, which takes by far the longest, is left out (it is worked
/// out for the lanes of objects, which these do not say they are).
pub fn lanes_all(doc: &Document, roots: &Roots) -> (Vec<Lane>, Vec<TrafficLightController>, hashbrown::HashMap<i64, usize>) {
    let mut defs = Defs { roots: vec![roots.content.clone(), roots.omsi.clone()], ..Default::default() };
    let mut all = lanes_round(doc, &mut defs, DVec2::ZERO, 1e9);
    all.0.iter_mut().filter(|l| l.source == 2).for_each(|l| l.source = 3);
    all
}

/// `Network::link` without the search for a roundabout from every lane of the map, which on a
/// town takes longer than all the rest: only from the lanes that bend the way a roundabout
/// does (`rings`), or from none. (The search passes over a lane that turns the other way: the
/// others are given a turn round on the spot for as long as it lasts.)
pub fn link(net: &mut Network, rings: bool) {
    let side = if net.left_hand { -1.0 } else { 1.0 };
    let mut kept: Vec<(usize, usize)> = Vec::new();
    for (i, l) in net.lanes.iter_mut().enumerate() {
        let turn: f32 = l.headings.windows(2).map(|w| (w[1] - w[0] + 540.0).rem_euclid(360.0) - 180.0).sum();
        if rings && turn * side < -8.0 { continue }
        let Some(end) = l.headings.last().copied() else { continue };
        kept.push((i, l.headings.len()));
        l.headings.extend([end + side * 120.0, end + side * 240.0, end]);
    }
    net.link(1.5);
    for (i, n) in kept { net.lanes[i].headings.truncate(n) }
}

/// The ways of the map's trips on the traffic's lanes.
fn plans(doc: &Document, net: &Network, roots: &Roots) -> Vec<BusPlan> {
    if doc.timetable.trips.is_empty() {
        return Vec::new();
    }
    let mut files = crate::timetable::network::Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
    let own = crate::timetable::network::Network::build(doc, &mut files);
    let place: HashMap<i64, DVec3> = own.stops.iter().map(|(_, id, p)| (*id, *p)).collect();
    let order: Vec<TileKey> = doc.timetable.order.clone();
    let left = doc.global.left_hand_traffic;
    let mut out: Vec<BusPlan> = Vec::new();
    for t in &doc.timetable.trips {
        let at: Vec<Option<DVec3>> = t.stations.iter().map(|id| place.get(id).copied()).collect();
        let r = crate::timetable::way::saved(&own, &doc.timetable, &t.name, &order, &at, left);
        if r.lanes.is_empty() || r.stops.len() < 2 {
            continue;
        }
        // (its lanes by name among the traffic's: as far as those are taken)
        let of = |l: usize| {
            let l = &own.lanes[l];
            let key = LaneKey { tile: l.key.tile, id: l.key.id, path: l.key.path as u16 };
            [Some(false), Some(true)].into_iter().filter_map(|r| net.find(key, r)).find(|i| (net.lanes[*i].start().truncate() - l.pts[0].truncate()).length() < 0.5)
        };
        let all: Vec<Option<usize>> = r.lanes.iter().map(|l| of(*l)).collect();
        // the longest run of them that is there
        let (mut best, mut from) = ((0, 0), None);
        for i in 0..=all.len() {
            match (all.get(i).copied().flatten(), from) {
                (Some(_), None) => from = Some(i),
                (None, Some(a)) => {
                    if i - a > best.1 - best.0 { best = (a, i) }
                    from = None;
                }
                _ => {}
            }
        }
        let route: Vec<usize> = all[best.0..best.1].iter().flatten().copied().collect();
        let stops: Vec<(usize, f32, i64)> = r.stops.iter().zip(&t.stations).filter(|((i, _), _)| (best.0..best.1).contains(i)).map(|((i, on), id)| (i - best.0, on.along as f32, *id)).collect();
        let rail = r.lanes.first().is_some_and(|l| own.lanes[*l].rail);
        if route.len() < if rail { 1 } else { 2 } {
            continue;
        }
        let line = doc.timetable.lines.iter().find(|l| l.tours.iter().any(|x| x.trips.iter().any(|y| y.trip.eq_ignore_ascii_case(&t.name))));
        let groups: HashSet<String> = line.into_iter().flat_map(|l| l.tours.iter().map(|x| x.ai_group.trim().to_lowercase())).collect();
        let files = doc.traffic.groups.iter().filter(|g| groups.contains(&g.name.trim().to_lowercase())).flat_map(|g| g.typgroups.iter().map(|x| format!("{}\t{}", x.file, x.entries.first().map_or("", |e| e.paint.trim()))).chain(g.vehicles.iter().map(|v| v.file.clone()))).collect();
        out.push(BusPlan { line: line.map(|l| l.name.clone()).unwrap_or_else(|| t.line.clone()), route, stops, files, rail, wait: 0.0 });
    }
    out
}

impl AiTry {
    /// The traffic of the map `reach` metres round `at`. Its vehicles are read beside it.
    /// (It takes its time on a big map: not for the window's thread.)
    pub fn start(doc: &Document, roots: &Roots, at: DVec3, reach: f64) -> Result<AiTry, String> {
        let mut defs = Defs { roots: vec![roots.content.clone(), roots.omsi.clone()], ..Default::default() };
        let (lanes, lights, of) = lanes_round(doc, &mut defs, at.truncate(), reach);
        if !lanes.iter().any(|l| l.kind == LaneKind::Street) {
            return Err(tr("There are no streets with lanes here: go to the part of the map you want to try", "There are no streets with lanes here: go to the part of the map you want to try").into());
        }
        let mut net = Network { lanes, left_hand: doc.global.left_hand_traffic, ..Default::default() };
        link(&mut net, true);
        let plans = plans(doc, &net, roots);
        let none = RandomTypes { types: Vec::new(), groups: Vec::new(), group_curves: false, group_uvg: Vec::new(), uvg_defaults: Vec::new() };
        let walks: Vec<usize> = net.lanes.iter().enumerate().filter(|(_, l)| l.kind == LaneKind::Sidewalk && l.length() > 2.0).map(|(i, _)| i).collect();
        let n = net.lanes.len();
        let mut sim = TrafficSim::assemble(&roots.omsi, net, none, lights, of, (Vec::new(), Vec::new()), Vec::new(), (1.0, 0), 0);
        sim.day_time = 12.0 * 3600.0;
        sim.scripts_due = false;
        // the vehicles the map's lists name: the groups that drive about, and the lines' own
        let names: Vec<String> = doc.traffic.veh_groups.iter().filter(|g| g.1 > 0).map(|g| g.0.trim().to_lowercase()).collect();
        let mut want: Vec<(String, f32, bool)> = Vec::new();
        for (i, g) in doc.traffic.groups.iter().enumerate().filter(|(_, g)| !g.is_depot && g.hof.is_none()) {
            if if doc.traffic.has_veh_groups { names.contains(&g.name.trim().to_lowercase()) } else { i == 0 } {
                want.extend(g.vehicles.iter().filter(|v| !v.file.to_lowercase().ends_with(".zug")).map(|v| (v.file.clone(), v.weight.max(0.0), false)));
            }
        }
        let mut seen = HashSet::new();
        want.extend(plans.iter().flat_map(|p| p.files.iter()).filter(|f| seen.insert(f.to_lowercase())).map(|f| (f.clone(), 1.0, true)));
        let (tx, rx) = std::sync::mpsc::channel();
        let roots2 = roots.clone();
        #[cfg(test)]
        let content = roots.content.clone();
        #[cfg(test)]
        let lines: Vec<String> = plans.iter().map(|p| p.line.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let (omsi, folders) = (roots.omsi.clone(), defs.roots.clone());
        let asked = want.len();
        std::thread::spawn(move || {
            let mut out: Loaded = Vec::new();
            let mut trains: Vec<(String, Cars)> = Vec::new();
            for (key, w, bus) in want {
                if key.to_lowercase().ends_with(".zug") {
                    let mut known: HashMap<String, Arc<VehicleType>> = HashMap::new();
                    let cars: Cars = crate::trains::cars_of(&folders, &key).into_iter().filter_map(|(f, turned)| {
                        let t = match known.get(&f) {
                            Some(t) => t.clone(),
                            None => Arc::new(folders.iter().map(|r| omsi_cfg::resolve_path(r, &f)).find(|p| omsi_cfg::vfs::exists(p)).and_then(|p| VehicleType::load_ai(&omsi, &p).ok())?),
                        };
                        known.insert(f.clone(), t.clone());
                        Some((f, t, turned))
                    }).collect();
                    if !cars.is_empty() { trains.push((key, cars)) }
                    continue;
                }
                let (f, paint) = key.split_once('\t').map_or((key.clone(), ""), |(f, p)| (f.to_string(), p));
                let Some(p) = folders.iter().map(|r| omsi_cfg::resolve_path(r, &f)).find(|p| omsi_cfg::vfs::exists(p)) else { continue };
                // (a bus made to be driven is drawn by its light copy)
                let (f, p) = if bus && !f.to_lowercase().starts_with(&crate::light_copy::FOLDER.to_lowercase()) {
                    match crate::light_copy::vehicle(&roots2, &f, Some(paint).filter(|p| !p.is_empty()).and_then(|p| crate::light_copy::paints(&roots2, &f).iter().position(|n| n.eq_ignore_ascii_case(p)))) { Ok((g, _)) => { let p = omsi_cfg::resolve_path(&roots2.content, &g); (g, p) } Err(e) => { log::warn!("trying the AI: {e}"); (f, p) } }
                } else { (f, p) };
                match VehicleType::load_ai(&omsi, &p) {
                    Ok(t) if !t.def.is_rail() => out.push((f, Arc::new(t), w, bus.then_some(key))),
                    Ok(_) => {}
                    Err(e) => log::warn!("trying the AI: {f}: {e}"),
                }
            }
            // (none of the map's cars installed: those of the game's own maps)
            if !out.iter().any(|v| v.3.is_none()) && let Some(g) = crate::traffic::stock_groups(&omsi).into_iter().find(|g| !g.is_depot && g.vehicles.len() > 2) {
                for v in g.vehicles.iter().take(14) {
                    if let Some(t) = folders.iter().map(|r| omsi_cfg::resolve_path(r, &v.file)).find(|p| omsi_cfg::vfs::exists(p)).and_then(|p| VehicleType::load_ai(&omsi, &p).ok()).filter(|t| !t.def.is_rail()) {
                        out.push((v.file.clone(), Arc::new(t), v.weight.max(0.1), None));
                    }
                }
            }
            #[cfg(test)]
            tests_own(&content, &omsi, &lines, &mut out);
            log::info!("trying the AI: {} vehicles read: {}", out.len() + trains.len(), out.iter().map(|o| o.0.as_str()).chain(trains.iter().map(|t| t.0.as_str())).take(60).collect::<Vec<_>>().join(" | "));
            let _ = tx.send((out, trains));
        });
        Ok(AiTry { sim, speed: 1.0, paused: false, want: 60, buses: true, people: true, follow: None, loading: Some(rx), cars: Vec::new(), fleet: Vec::new(), trains: Vec::new(), files: HashMap::new(), lines: HashMap::new(), plans, walkers: Vec::new(), walks, started: false, rng: 0x2545_F491_4F6C_DD1D, centre: at, missing: asked, lanes: n })
    }

    pub fn has_buses(&self) -> bool {
        !self.fleet.is_empty() || !self.trains.is_empty()
    }

    /// The vehicles are still being read.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// The vehicles taken once they are read. Whether they are.
    pub fn ready(&mut self) -> bool {
        let Some(rx) = &self.loading else { return true };
        match rx.try_recv() {
            Ok((got, trains)) => {
                self.missing = self.missing.saturating_sub(got.len() + trains.len());
                self.trains = trains;
                for (f, t, w, bus) in got {
                    if let Some(key) = bus { self.fleet.push((f, t, key)) } else { self.cars.push((f, t, w)) }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            Err(_) => return false,
        }
        self.loading = None;
        true
    }

    /// Go on from another that drove on the lanes as they were: everybody where he was, as
    /// far as there is still a lane, and the one followed.
    pub fn go_on_from(&mut self, old: &AiTry) {
        (self.want, self.speed, self.buses, self.people, self.paused) = (old.want, old.speed, old.buses, old.people, old.paused);
        self.sim.day_time = old.sim.day_time;
        if !old.started || !self.ready() { return }
        let here = |net: &Network, lane: usize| { let l = old.sim.net.lanes.get(lane)?; net.find(l.key?, Some(l.reversed)).filter(|n| net.lanes[*n].reversed == l.reversed && (net.lanes[*n].start() - l.start()).length() < 1.0) };
        for c in &old.sim.cars {
            let (Some(file), Some(lane)) = (old.files.get(&c.id), here(&self.sim.net, c.state.lane)) else { continue };
            let s = c.state.s.clamp(0.1, (self.sim.net.lanes[lane].length() - 0.1).max(0.1));
            let id = if c.is_bus() {
                let Some(line) = old.lines.get(&c.id) else { continue };
                let Some((i, k)) = self.plans.iter().enumerate().filter(|(_, p)| p.line == *line).find_map(|(i, p)| p.route.iter().position(|l| *l == lane).map(|k| (i, k))) else { continue };
                self.bus(i, k, Some((s, file)))
            } else {
                let Some((f, t, _)) = self.cars.iter().find(|x| x.0 == *file).cloned() else { continue };
                self.put(f, t, lane, s, None, &[])
            };
            if old.follow == Some(c.id) { self.follow = id }
        }
        for p in &mut self.plans { p.wait = old.plans.iter().find(|o| o.line == p.line).map_or(20.0, |o| o.wait.max(5.0)) }
        self.walkers = old.walkers.iter().filter_map(|w| Some(Walker { lane: here(&self.sim.net, w.lane)?, s: w.s, speed: w.speed, seed: w.seed })).collect();
        self.started = true;
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let b = self.sim.cars.iter().filter(|c| c.is_bus()).count();
        (self.sim.cars.len() - b, b, self.walkers.len())
    }

    pub fn lines(&self) -> usize {
        self.plans.iter().map(|p| p.line.as_str()).collect::<HashSet<_>>().len()
    }

    /// Vehicles that stand for long with nothing to wait for, and where.
    pub fn stuck(&self) -> Vec<DVec3> {
        self.sim.cars.iter().filter(|c| c.stopped > STUCK && !c.light_hold && !c.at_stop()).map(|c| c.vehicle.position).collect()
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn unit(&mut self) -> f64 {
        (self.rand() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A frame of `dt` seconds, `at` being looked at.
    pub fn tick(&mut self, dt: f32, at: DVec3) {
        if !self.ready() { return }
        self.centre = at;
        if self.paused {
            return;
        }
        let dt = (dt.min(0.1) * self.speed).min(0.4);
        self.fill(dt);
        // (its steps are of a fiftieth of a second, a few a frame at most: the rest in turn)
        let mut left = dt;
        while left > 1e-4 {
            let d = left.min(0.06);
            self.sim.advance(d, None);
            left -= d;
        }
        self.walk(dt);
        let kept: HashSet<u64> = self.sim.cars.iter().map(|c| c.id).collect();
        self.files.retain(|id, _| kept.contains(id));
        self.lines.retain(|id, _| kept.contains(id));
        if self.follow.is_some_and(|f| !kept.contains(&f)) {
            self.follow = None;
        }
        self.started = true;
    }

    fn put(&mut self, file: String, ty: Arc<VehicleType>, lane: usize, s: f32, bus: Option<BusSetup>, behind: &[(String, Arc<VehicleType>, bool)]) -> Option<u64> {
        let (p, h) = self.sim.net.lanes[lane].at(s);
        if !self.sim.spawn_gap(p) || !self.sim.spawn_clear(&ty, p, h as f64) {
            return None;
        }
        let seed = self.rand();
        let scheme = if ty.paint_schemes.is_empty() { None } else { self.sim.ai_scheme(&ty, seed >> 8) };
        let mut vehicle = VehicleInstance::new(ty.clone(), VehicleHost::new(SimClock::default()));
        for (_, t, turned) in behind { vehicle.attach_trailer_ex(t.clone(), *turned) }
        let kind = self.sim.net.lanes[lane].kind;
        let id = self.sim.place_car(vehicle, kind, lane, s, ty, seed, scheme, None, None, bus);
        self.files.insert(id, file);
        Some(id)
    }

    fn fill(&mut self, dt: f32) {
        // those far off go, and what has stopped at the end of its run
        let far: Vec<u64> = self.sim.cars.iter().filter(|c| c.gone || c.trip_done() || !c.is_bus() && (c.vehicle.position - self.centre).truncate().length() > NEAR * 1.35).map(|c| c.id).collect();
        for id in far {
            self.sim.take_off_id(id, Removal::Finished);
        }
        let cars = self.sim.cars.iter().filter(|c| !c.is_bus()).count();
        if cars < self.want && !self.cars.is_empty() {
            let near: Vec<(usize, f32)> = self.sim.net.lanes_starting_near(self.centre, NEAR).into_iter().filter(|i| {
                let l = &self.sim.net.lanes[*i];
                l.kind == LaneKind::Street && !l.no_cars && l.density > 0.0 && l.length() > 8.0
            }).map(|i| (i, self.sim.net.lanes[i].length() * self.sim.net.lanes[i].density.clamp(0.05, 4.0))).collect();
            let total: f32 = near.iter().map(|n| n.1).sum();
            let weight: f32 = self.cars.iter().map(|c| c.2.max(0.01)).sum();
            let tries = if self.started { 4 } else { self.want * 8 };
            let mut lack = self.want - cars;
            for _ in 0..tries {
                if lack == 0 || total <= 0.0 { break }
                let mut x = self.unit() as f32 * total;
                let Some(lane) = near.iter().find(|n| { x -= n.1; x <= 0.0 }).map(|n| n.0) else { continue };
                let s = 3.0 + self.unit() as f32 * (self.sim.net.lanes[lane].length() - 6.0);
                if self.started && (self.sim.net.lanes[lane].at(s).0 - self.centre).truncate().length() < OUT_OF_SIGHT { continue }
                let mut y = self.unit() as f32 * weight;
                let Some((f, t, _)) = self.cars.iter().find(|c| { y -= c.2.max(0.01); y <= 0.0 }).cloned() else { continue };
                if self.put(f, t, lane, s, None, &[]).is_some() { lack -= 1 }
            }
        }
        // the lines' buses: some along the way at the start, then one after another
        if !self.buses {
            let gone: Vec<u64> = self.sim.cars.iter().filter(|c| c.is_bus()).map(|c| c.id).collect();
            for id in gone { self.sim.take_off_id(id, Removal::Finished); }
            return;
        }
        if !self.has_buses() {
            return;
        }
        for i in 0..self.plans.len() {
            self.plans[i].wait -= dt;
            if self.plans[i].wait > 0.0 || self.sim.cars.iter().filter(|c| c.is_bus()).count() > 60 { continue }
            self.plans[i].wait = 150.0;
            let mut starts = vec![0];
            if !self.started {
                let mut far = 0.0;
                for (k, l) in self.plans[i].route.iter().enumerate() {
                    far += self.sim.net.lanes[*l].length();
                    if far > 900.0 && k + 2 < self.plans[i].route.len() { starts.push(k + 1); far = 0.0 }
                }
            }
            for k in starts {
                // (one train at a time: another is not to come up on it from behind)
                if self.plans[i].rail && (k > 0 || self.train_on(i)) { continue }
                if self.bus(i, k, None).is_none() && k == 0 { self.plans[i].wait = 5.0 }
            }
        }
    }

    /// Whether there is a train on plan `i`'s track, whichever way it goes.
    fn train_on(&self, i: usize) -> bool {
        let key = |l: usize| self.sim.net.lanes.get(l).and_then(|l| l.key);
        let own: Vec<LaneKey> = self.plans[i].route.iter().filter_map(|l| key(*l)).collect();
        self.sim.cars.iter().filter(|c| c.is_bus()).filter_map(|c| key(c.state.lane)).any(|k| own.iter().any(|o| (o.tile, o.id, o.path) == (k.tile, k.id, k.path)))
    }

    /// A bus of plan `i` put on its way from the way's lane `k` on, at its first stop or (`there`)
    /// so far along that lane, the vehicle of that file.
    fn bus(&mut self, i: usize, k: usize, there: Option<(f32, &str)>) -> Option<u64> {
        let pick = self.rand() as usize;
        let p = &self.plans[i];
        let fit: Vec<(String, Arc<VehicleType>, String)> = self.fleet.iter().filter(|f| p.files.iter().any(|x| x.eq_ignore_ascii_case(&f.2))).cloned().collect();
        let (route, line) = (p.route[k..].to_vec(), p.line.clone());
        let from = there.map_or(f32::MIN, |t| t.0);
        let first = p.stops.iter().find(|s| s.0 == 0 && k == 0).map(|s| s.1);
        let day = self.sim.day_time;
        let stops: Vec<bus_service::Stop> = p.stops.iter().filter(|s| s.0 > k || s.0 == k && s.1 > from).map(|s| bus_service::Stop { ri: s.0 - k, s: s.1, bay: 0.0, depart: day - 600.0, id: s.2, side: 0.0 }).collect();
        let named = stops.iter().map(|s| (s.id, String::new(), s.depart as f32, s.depart as f32)).collect();
        // (a train: its `.zug` is its file)
        if p.rail {
            let (zug, cars) = self.trains.iter().filter(|t| p.files.iter().any(|f| f.eq_ignore_ascii_case(&t.0))).nth(0)?.clone();
            let lane = *route.first()?;
            let s = there.map(|t| t.0).or(first).unwrap_or(1.0).min(self.sim.net.lanes[lane].length() - 0.5).max(0.1);
            let setup = BusSetup { route, stops, number: None, hof: None, timetable: bus_service::AiTimetable { line: line.clone(), terminus: String::new(), stops: named } };
            let id = self.put(zug, cars[0].1.clone(), lane, s, Some(setup), &cars[1..])?;
            self.lines.insert(id, line);
            return Some(id);
        }
        let of = if fit.is_empty() { &self.fleet } else { &fit };
        let (f, t, _) = there.and_then(|t| of.iter().find(|x| x.0 == t.1)).or(of.get(pick % of.len().max(1)))?.clone();
        let lane = *route.first()?;
        let s = there.map(|t| t.0).or(first).unwrap_or(1.0).min(self.sim.net.lanes[lane].length() - 0.5).max(0.1);
        let setup = BusSetup { route, stops, number: None, hof: None, timetable: bus_service::AiTimetable { line: line.clone(), terminus: String::new(), stops: named } };
        let id = self.put(f, t, lane, s, Some(setup), &[])?;
        self.lines.insert(id, line);
        Some(id)
    }

    /// The people: along the footways, on over the crossings, back at an end.
    fn walk(&mut self, dt: f32) {
        if !self.people || self.walks.is_empty() {
            self.walkers.clear();
            self.sim.walkers.clear();
            return;
        }
        let centre = self.centre;
        let net = &self.sim.net;
        self.walkers.retain(|w| (net.lanes[w.lane].at(w.s).0 - centre).truncate().length() < NEAR * 0.7);
        let near: Vec<usize> = if self.walkers.len() < self.want { self.walks.iter().copied().filter(|l| (self.sim.net.lanes[*l].start() - centre).truncate().length() < NEAR * 0.6).collect() } else { Vec::new() };
        let more = if self.started { 1 } else { self.want };
        for _ in 0..more {
            if near.is_empty() || self.walkers.len() >= self.want { break }
            let lane = near[self.rand() as usize % near.len()];
            let s = self.unit() as f32 * self.sim.net.lanes[lane].length();
            if self.started && (self.sim.net.lanes[lane].at(s).0 - centre).truncate().length() < OUT_OF_SIGHT * 0.5 { continue }
            let seed = self.rand();
            self.walkers.push(Walker { lane, s, speed: 1.1 + (seed % 50) as f32 * 0.01, seed });
        }
        for w in &mut self.walkers {
            let net = &self.sim.net;
            w.s += w.speed * dt;
            let len = net.lanes[w.lane].length();
            if w.s < len { continue }
            w.seed = w.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let on: Vec<usize> = net.lanes[w.lane].next.iter().copied().filter(|n| net.lanes[*n].kind == LaneKind::Sidewalk).collect();
            if on.is_empty() {
                // (back the way he came, where the path is walked both ways)
                let l = &net.lanes[w.lane];
                match l.key.and_then(|k| net.find(k, Some(!l.reversed))).filter(|b| net.lanes[*b].reversed != l.reversed) {
                    Some(b) => (w.lane, w.s) = (b, 0.0),
                    None => w.s = 0.0,
                }
            } else {
                (w.lane, w.s) = (on[(w.seed >> 33) as usize % on.len()], w.s - len);
            }
        }
        self.sim.walkers = self.walkers.iter().map(|w| (w.lane, w.s)).collect();
    }

    /// Every vehicle: its file, where it stands, how it is turned (heading, pitch, bank).
    pub fn vehicles(&self) -> Vec<(u64, String, DVec3, [f64; 3])> {
        let mut out = Vec::new();
        for c in &self.sim.cars {
            let v = &c.vehicle;
            if let Some(f) = self.files.get(&c.id) {
                // (a train: each of its cars)
                if let Some((_, cars)) = self.trains.iter().find(|t| t.0 == *f) {
                    out.push((c.id, cars[0].0.clone(), v.position, [v.body_heading(), -v.pitch as f64, -v.bank as f64]));
                    for (t, (f, _, _)) in v.trailers.iter().zip(&cars[1..]) {
                        let up = t.world_transform().transform_vector3(glam::Vec3::Y).normalize_or_zero().z as f64;
                        out.push((c.id, f.clone(), t.position, [t.body_heading(), -up.asin().to_degrees(), 0.0]));
                    }
                    continue;
                }
                out.push((c.id, f.clone(), v.position, [v.heading, -v.pitch as f64, -v.bank as f64]));
            }
        }
        out
    }

    /// Everybody on foot: where, which way, his looks.
    pub fn people(&self) -> Vec<(DVec3, f64, u64)> {
        self.walkers.iter().map(|w| { let (p, h) = self.sim.net.lanes[w.lane].at(w.s); (p, h as f64, w.seed) }).collect()
    }

    /// Where the vehicle followed is.
    pub fn followed(&self) -> Option<(DVec3, f64, String)> {
        let c = self.sim.cars.iter().find(|c| Some(c.id) == self.follow)?;
        Some((c.vehicle.position, c.vehicle.heading, self.lines.get(&c.id).cloned().unwrap_or_default()))
    }

    /// The next vehicle to follow, the buses first.
    pub fn follow_next(&mut self) {
        let mut ids: Vec<(bool, u64)> = self.sim.cars.iter().map(|c| (!c.is_bus(), c.id)).collect();
        ids.sort();
        let i = ids.iter().position(|x| Some(x.1) == self.follow).map_or(0, |i| i + 1);
        self.follow = ids.get(i).or(ids.first()).map(|x| x.1);
    }
}

/// Vehicles for the tests, where none is installed.
#[cfg(test)]
fn tests_own(content: &std::path::Path, omsi: &std::path::Path, lines: &[String], out: &mut Loaded) {
    use crate::light_bus::{cars, Livery};
    let own = |l: &Livery, bus: bool| -> Option<(String, Arc<VehicleType>, f32, Option<String>)> {
        let f = l.write(content).ok()?;
        Some((f.clone(), Arc::new(VehicleType::load_ai(omsi, &omsi_cfg::resolve_path(content, &f)).ok()?), 1.0, bus.then(String::new)))
    };
    if !out.iter().any(|v| v.3.is_none()) {
        let mut seen = HashSet::new();
        out.extend(cars().iter().filter_map(|l| own(l, false)).filter(|v| seen.insert(v.0.clone())));
    }
    if !out.iter().any(|v| v.3.is_some()) {
        let names: Vec<String> = crate::ugarte::SKINS.iter().map(|s| s.1.to_string()).collect();
        out.extend(lines.iter().filter_map(|l| { let f = crate::ugarte::write(content, crate::light_copy::paint_of(&names, l)).ok()?; Some((f.clone(), Arc::new(VehicleType::load_ai(omsi, &omsi_cfg::resolve_path(content, &f)).ok()?), 1.0, Some(String::new()))) }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The roundabouts are found as the game finds them, and nothing else of the lanes changes.
    #[test]
    fn rings_are_found_from_few_lanes() {
        let made = |left_hand: bool| {
            let side = if left_hand { -1.0 } else { 1.0 };
            let (r, at) = (16.0, |a: f64| DVec3::new(16.0 * a.cos(), 16.0 * side * a.sin(), 0.0));
            let mut lanes = Vec::new();
            let mut add = |pts: Vec<DVec3>, id: i64| {
                let mut l = LaneBuilder::polyline(pts, LaneKind::from_code(0), 3.0);
                (l.source, l.key) = (2, Some(LaneKey { tile: (0, 0), id, path: lanes.len() as u16 }));
                lanes.push(l);
            };
            for q in 0..4 {
                let a = q as f64 * std::f64::consts::FRAC_PI_2;
                add((0..=12).map(|i| at(a + i as f64 / 12.0 * std::f64::consts::FRAC_PI_2)).collect(), 1);
                // (a street in and one out, and a block of streets round it)
                let (p, d) = (at(a), at(a) / r);
                let t = DVec3::new(-d.y, d.x, 0.0) * side;
                add(vec![p + d * 40.0 - t * 12.0, p + d * 12.0 - t * 8.0, p - t * 1.0, p], 2);
                add(vec![p, p + t * 1.0 + d * 0.3, p + d * 12.0 + t * 8.0, p + d * 40.0 + t * 12.0], 3);
            }
            Network { lanes, left_hand, ..Default::default() }
        };
        for left in [false, true] {
            let (mut a, mut b, mut c) = (made(left), made(left), made(left));
            a.link(1.5);
            link(&mut b, true);
            link(&mut c, false);
            let rings = |n: &Network| n.lanes.iter().map(|l| l.ring).collect::<Vec<_>>();
            assert_eq!(rings(&a).iter().filter(|r| **r).count(), 4, "the roundabout's four lanes");
            assert_eq!(rings(&a), rings(&b));
            for n in [&b, &c] {
                assert!(a.lanes.iter().zip(&n.lanes).all(|(x, y)| x.next == y.next && x.headings == y.headings));
                assert_eq!(a.conflicts, n.conflicts);
            }
        }
    }
}
