//! "Buses of the AI": the real lines that run through the map put on it, each way with the
//! part of its track that lies on it, its real stops and its real departures, driven by a
//! light copy of a bus that is installed. One step to undo.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec2;

use crate::assets::Assets;
use crate::bus_routes::{known, Way};
use crate::trace::Stop;
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::real_times::{self as real, Runs, Times};
use crate::stop_model::Kind;
use crate::timetable::network::{Files, Network};
use crate::timetable::route::{self, Problem};

/// How the depots of the buses only the AI drives begin.
pub const DEPOT: &str = "IA ";

/// The least of a way that is worth a bus (m).
const LEAST: f64 = 250.0;

/// A way to put, with its stops.
#[derive(Clone)]
pub struct Real {
    pub way: Arc<Way>,
    pub stops: Arc<Vec<Stop>>,
}

impl Real {
    pub fn known(w: &Way) -> Real {
        Real { way: Arc::new(w.clone()), stops: Arc::new(w.stops.iter().map(|i| known().stops[*i as usize].clone()).collect()) }
    }
}

/// What the stops put are.
#[derive(Debug, Clone, PartialEq)]
pub enum StopLook {
    /// One the editor makes.
    Own(Kind),
    /// One of the installation: its file.
    File(String),
}

impl Default for StopLook {
    fn default() -> Self { StopLook::Own(Kind::Pole) }
}

/// The lines of buses only the AI drives that the map has, and how many departures each.
pub fn there(doc: &crate::doc::Document) -> Vec<(String, usize)> {
    doc.timetable.lines.iter().filter(|l| l.tours.iter().any(|t| t.ai_group.starts_with(DEPOT))).map(|l| (l.name.clone(), l.tours.iter().map(|t| t.trips.len()).sum())).collect()
}

/// One of them taken away, and its stops if `stops` (those no other line serves).
pub fn remove(ed: &mut Editor, name: &str, stops: bool) {
    crate::trains::take_away(ed, name, DEPOT, tr("Buses of the AI", "Buses of the AI"), |_| stops)
}

pub struct Ask {
    pub ways: Vec<Real>,
    /// Each line's buses: their files in the AI lists and the paint each goes in there.
    pub bus: BTreeMap<String, Vec<(String, String)>>,
    /// The stops the map lacks are put.
    pub stops: bool,
    pub stop: StopLook,
    /// Every so many minutes, where the real departures are not known.
    pub every: f32,
    /// Between two real departures farther apart than so many minutes, more.
    pub least: Option<f32>,
}

#[derive(Debug, Default)]
pub struct Made {
    pub lines: Vec<String>,
    pub ways: usize,
    pub stops: usize,
    /// Lines the map had already: only their buses are others now.
    pub changed: Vec<String>,
    /// The ways not put, and why.
    pub not: Vec<(String, String)>,
}

/// A line's name on the map: its number and branch.
pub fn name(w: &Way) -> String {
    let b = if w.branch.trim().is_empty() { String::new() } else { format!(" {}", w.branch.trim()) };
    format!("{}{b}", w.line.trim()).chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).collect()
}

/// The longest stretch of `line` on the map: (where it begins along it, its points).
fn on_map(line: &[DVec2], on: &dyn Fn(DVec2) -> bool) -> Option<(f64, Vec<DVec2>)> {
    let (mut best, mut now): (Option<(f64, f64, Vec<DVec2>)>, Option<(f64, f64, Vec<DVec2>)>) = (None, None);
    let mut gone = 0.0;
    let mut keep = |n: &mut Option<(f64, f64, Vec<DVec2>)>| if let Some(n) = n.take() && best.as_ref().is_none_or(|b| n.1 > b.1) { best = Some(n) };
    for w in line.windows(2) {
        let len = (w[1] - w[0]).length();
        let n = (len / 10.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let p = w[0].lerp(w[1], i as f64 / n as f64);
            if on(p) {
                let r = now.get_or_insert_with(|| (gone + len * i as f64 / n as f64, 0.0, Vec::new()));
                r.1 += len / n as f64;
                r.2.push(p);
            } else {
                keep(&mut now);
            }
        }
        gone += len;
    }
    keep(&mut now);
    best.filter(|b| b.1 >= LEAST).map(|b| (b.0, b.2))
}

/// Where `p` lies by a line: how far along it, how far to its right.
fn by(line: &[DVec2], p: DVec2) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64, f64)> = None;
    let mut gone = 0.0;
    for w in line.windows(2) {
        let d = w[1] - w[0];
        let len = d.length();
        if len < 1e-6 { continue }
        let t = ((p - w[0]).dot(d) / (len * len)).clamp(0.0, 1.0);
        let q = p - (w[0] + d * t);
        if best.is_none_or(|b| q.length() < b.2) { best = Some((gone + len * t, q.dot(crate::roads::right(crate::roads::heading_of(d))), q.length())) }
        gone += len;
    }
    best.map(|b| (b.0, b.1))
}

/// The line's departures one way, as they are known: of the branch that goes where `w` goes.
fn times(w: &Way, every: f32) -> (real::Way, bool) {
    let all = real::of_line(w.line.trim_end_matches(" GPS"));
    let score = |t: &Times, k: usize| real::alike(&t.ways[k].to, &w.to) as i32 * 2 + real::alike(&t.ways[k].from, &w.from) as i32 * 2 + (!w.branch.is_empty() && t.branch.eq_ignore_ascii_case(&w.branch)) as i32;
    let best = all.iter().flat_map(|t| (0..t.ways.len()).map(move |k| (*t, k))).filter(|(t, k)| t.ways[*k].days.iter().any(|d| !d.is_empty())).max_by_key(|(t, k)| score(t, *k));
    match best {
        Some((t, k)) => (t.ways[k].clone(), true),
        None => (real::even(300.0, 1410.0, every).ways.into_iter().next().unwrap_or_default(), false),
    }
}

/// A depot's buses: forty of them in all, some of each.
fn fleet(buses: &[(String, String)]) -> Vec<omsi_map::ailists::AiTypGroup> {
    let each = 40usize.div_ceil(buses.len().max(1));
    buses.iter().enumerate().map(|(i, (file, paint))| omsi_map::ailists::AiTypGroup { file: file.clone(), entries: (1..=each).map(|n| omsi_map::DepotEntry { number: (i * each + n).to_string(), paint: paint.clone(), ..Default::default() }).collect() }).collect()
}

/// A way with the part of it that lies on the map.
struct Part {
    way: Arc<Way>,
    /// Where that part begins along it, and how long all of it is (m).
    from: f64,
    whole: f64,
    line: Vec<DVec2>,
    stops: Vec<(DVec2, String)>,
}

/// Lines being put on the map, a piece of the work at a time: [`begin`], then [`Work::stops`]
/// until it has no more, then [`Work::job`] beside the window, then [`Work::end`].
pub struct Work {
    parts: Arc<Vec<Part>>,
    bus: BTreeMap<String, Vec<(String, String)>>,
    every: f32,
    least: Option<f32>,
    stop: StopLook,
    stops: bool,
    next: usize,
    mark: u64,
    /// The map it is for.
    dir: std::path::PathBuf,
    made: Made,
}

/// What takes longest of it, with a copy of the map: the ways along the streets.
pub struct Job {
    doc: crate::doc::Document,
    roots: crate::install::Roots,
    parts: Arc<Vec<Part>>,
    bus: BTreeMap<String, Vec<(String, String)>>,
    every: f32,
    least: Option<f32>,
    made: Made,
}

pub struct Done {
    timetable: crate::timetable::Timetable,
    traffic: crate::traffic::Traffic,
    /// How many trips, lines and depots the map had.
    had: (usize, usize, usize),
    made: Made,
}

fn counts(doc: &crate::doc::Document) -> (usize, usize, usize) {
    (doc.timetable.trips.len(), doc.timetable.lines.len(), doc.traffic.groups.len())
}

/// The lines looked for on the map; those put before get their other buses.
pub fn begin(ed: &mut Editor, g: &Georef, ask: &Ask) -> Option<Work> {
    let mut made = Made::default();
    ed.doc.as_ref()?;
    let mark = ed.history.mark();
    // the lines put before keep their track and their times: other buses for them
    let had: BTreeMap<String, String> = ask.bus.keys().map(|n| (n.clone(), format!("{DEPOT}{n}"))).filter(|(_, d)| ed.doc.as_ref().is_some_and(|doc| doc.traffic.groups.iter().any(|g| g.is_depot && g.name.eq_ignore_ascii_case(d)))).collect();
    if !had.is_empty() && let Some(doc) = ed.doc.as_mut() {
        let before = crate::history::Snapshot { traffic: Some(doc.traffic.clone()), timetable: ask.least.map(|_| doc.timetable.clone()), ..Default::default() };
        for (n, d) in &had {
            if let Some(g) = doc.traffic.groups.iter_mut().find(|g| g.name.eq_ignore_ascii_case(d)) { g.typgroups = fleet(&ask.bus[n]) }
            if let Some(m) = ask.least {
                if let Some(l) = doc.timetable.lines.iter_mut().find(|l| l.name.eq_ignore_ascii_case(n)) { l.tours = real::more_often(real::one_run_each(std::mem::take(&mut l.tours)), m) }
                doc.timetable.touch_line(n);
            }
            made.changed.push(n.clone());
        }
        doc.traffic.touch(crate::traffic::File::AiLists);
        ed.history.push_snapshot(tr("Buses of the AI", "Buses of the AI"), before);
    }
    // the part of each on the map, and its stops there
    let mut parts: Vec<Part> = Vec::new();
    for Real { way, stops } in &ask.ways {
        if had.contains_key(&name(way)) { continue }
        let doc = ed.doc.as_ref().unwrap();
        let line: Vec<DVec2> = way.path.iter().map(|p| g.world(p.0, p.1)).collect();
        let whole: f64 = line.windows(2).map(|x| (x[1] - x[0]).length()).sum();
        let on = |p: DVec2| doc.tiles.contains_key(&crate::doc::tile_of(p));
        let Some((from, line)) = on_map(&line, &on) else {
            made.not.push((way.name(), tr("hardly any of it is on the map", "hardly any of it is on the map").into()));
            continue;
        };
        let stops = stops.iter().map(|s| (g.world(s.at.0, s.at.1), s.name.clone())).filter(|(p, _)| on(*p) && by(&line, *p).is_some() && line.iter().any(|q| (*q - *p).length() < 45.0)).collect();
        parts.push(Part { way: way.clone(), from, whole, line, stops });
    }
    Some(Work { parts: Arc::new(parts), bus: ask.bus.clone(), every: ask.every, least: ask.least, stop: ask.stop.clone(), stops: ask.stops, next: 0, mark, dir: ed.doc.as_ref()?.dir.clone(), made })
}

impl Work {
    /// How much of it is done, of how much.
    pub fn at(&self) -> (usize, usize) {
        (self.next.min(self.parts.len()), self.parts.len())
    }

    /// Whether the map it is for is still the one that is open.
    pub fn is_of(&self, ed: &Editor) -> bool {
        ed.doc.as_ref().is_some_and(|d| d.dir == self.dir)
    }

    /// The stops of the next way put. False: there are no more.
    pub fn stops(&mut self, ed: &mut Editor, assets: &mut Assets) -> bool {
        let Some(p) = self.parts.get(self.next).filter(|_| self.stops) else { return false };
        let (kind, file) = match &self.stop { StopLook::Own(k) => (*k, None), StopLook::File(f) => (Kind::Pole, Some(f.as_str())) };
        let n = ed.place_line_stops(assets, &p.stops, &p.line, kind, file);
        self.made.stops += n.by_road + n.loose;
        self.next += 1;
        true
    }

    /// What is left to do away from the window (None: nothing).
    pub fn job(&mut self, ed: &Editor, roots: &crate::install::Roots) -> Option<Job> {
        let doc = ed.doc.as_ref().filter(|_| !self.parts.is_empty())?;
        Some(Job { doc: doc.to_read(), roots: roots.clone(), parts: self.parts.clone(), bus: self.bus.clone(), every: self.every, least: self.least, made: std::mem::take(&mut self.made) })
    }

    /// The map takes what was found; all of it one step to undo.
    pub fn end(mut self, ed: &mut Editor, done: Option<Done>) -> Made {
        if let (Some(d), Some(doc)) = (done, ed.doc.as_mut()) {
            self.made = d.made;
            if counts(doc) != d.had {
                // (lines made or taken away meanwhile: they are not to be lost)
                self.made.ways = 0;
                self.made.lines.clear();
                self.made.not.push((String::new(), tr("the map's lines were changed meanwhile: do it again", "the map's lines were changed meanwhile: do it again").into()));
            } else if self.made.ways > 0 {
                let before = crate::history::Snapshot { timetable: Some(std::mem::replace(&mut doc.timetable, d.timetable)), traffic: Some(std::mem::replace(&mut doc.traffic, d.traffic)), ..Default::default() };
                ed.history.push_snapshot(tr("Buses of the AI", "Buses of the AI"), before);
            }
        }
        ed.history.merge_since(self.mark, tr("Buses of the AI", "Buses of the AI"));
        self.made
    }
}

/// Put them on the map, all at once.
#[cfg(test)]
pub fn put(ed: &mut Editor, assets: &mut Assets, g: &Georef, ask: &Ask) -> Made {
    let Some(mut w) = begin(ed, g, ask) else { return Made::default() };
    while w.stops(ed, assets) {}
    let job = w.job(ed, &assets.roots());
    w.end(ed, job.map(Job::run))
}

impl Job {
    /// Each way's stops of the map, its way along the streets, its departures and its depot.
    pub fn run(self) -> Done {
        let Job { mut doc, roots, parts, bus, every, least, mut made } = self;
        let doc = &mut doc;
        let had = counts(doc);
        let all = crate::stops::all(doc);
        let ids: Vec<_> = all.iter().filter_map(|f| crate::selection::object_by_id(doc, f.id).map(|(k, _)| (k, f.id))).collect();
        let entries = crate::timetable::stop_entries(doc, &ids);
        doc.timetable.sync_stops(entries);
        let mut files = Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
        let net = Network::build(doc, &mut files);
        let left = doc.global.left_hand_traffic;
        let mut lines: BTreeMap<String, String> = BTreeMap::new();
        for Part { way: w, from, whole, line: part, stops } in parts.iter() {
            let w: &Way = w;
            let title = name(w);
            // the map's stops by its side of the way, in the order it passes them
            let mut there: Vec<(f64, i64)> = Vec::new();
            for (p, _) in stops {
                let near = all.iter().filter_map(|s| { let d = (s.at - *p).length(); let (along, side) = by(part, s.at)?; (d < 40.0 && (if left { -side } else { side }) > -1.0 && side.abs() < 30.0).then_some((d, along, s.id)) }).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, along, id)) = near && there.iter().all(|t| t.1 != id) { there.push((along, id)) }
            }
            there.sort_by(|a, b| a.0.total_cmp(&b.0));
            // the longest run of them the roads join
            let mut ids: Vec<i64> = there.iter().map(|t| t.1).collect();
            let mut why = tr("the map has not two of its stops", "the map has not two of its stops").to_string();
            let mut length = None;
            for _ in 0..6 {
                if ids.len() < 2 { break }
                let at: Vec<_> = ids.iter().map(|id| crate::timetable::stop_world(doc, &mut files, *id)).collect();
                let r = route::find(&net, &at, left, None);
                if r.ok() {
                    length = Some(r.length());
                    break;
                }
                why = tr("its streets are not joined, or not all of them are on the map", "its streets are not joined, or not all of them are on the map").to_string();
                let (mut cut, mut bad): (Vec<usize>, Vec<usize>) = (vec![0], Vec::new());
                for p in &r.problems { match p { Problem::NoWay(i) | Problem::OffWay(i) => cut.push(i + 1), Problem::NoObject(i) | Problem::NoRoad(i) => { bad.push(*i); cut.push(*i); cut.push(i + 1) } } }
                cut.push(ids.len());
                cut.sort();
                cut.dedup();
                let best = cut.windows(2).filter(|c| !bad.contains(&c[0])).max_by_key(|c| c[1].min(ids.len()).saturating_sub(c[0])).map(|c| (c[0], c[1].min(ids.len())));
                match best { Some((a, b)) if b - a < ids.len() => ids = ids[a..b].to_vec(), _ => break }
            }
            let Some(length) = length else {
                made.not.push((w.name(), why));
                continue;
            };
            let line = lines.entry(title.clone()).or_insert_with(|| {
                let l = doc.timetable.add_line(&title);
                if let Some(l) = doc.timetable.lines.iter_mut().find(|x| x.name == l) { l.user_allowed = false }
                l
            }).clone();
            let label = |id: i64| all.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default();
            let safe = |s: String| s.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).take(40).collect::<String>().trim().to_string();
            let (trip, ok) = route::add_trip(doc, &mut files, &net, &line, &format!("{line}_{}-{}", safe(label(ids[0])), safe(label(ids[ids.len() - 1]))), &ids);
            if ok.is_err() { continue }
            let (t, _) = times(w, every);
            // (its share of the whole way's time; else at the pace of a town bus)
            let pace = t.minutes.map(|m| m as f64 / whole.max(1.0)).filter(|p| (0.0015..0.0060).contains(p)).unwrap_or(1.0 / 283.0);
            let minutes = ((length * pace).ceil() as f32).max(2.0);
            let start = there.iter().find(|x| x.1 == ids[0]).map_or(0.0, |x| x.0);
            let after = ((from + start) * pace).round() as f32;
            if let Some(x) = doc.timetable.trip_mut(&trip) {
                x.terminus = w.to.clone();
                if let Some(p) = x.profiles.first_mut() { p.factor = minutes }
            }
            doc.timetable.touch_trip(&trip);
            let runs = Runs { trip: trip.clone(), minutes, after };
            let depot = format!("{DEPOT}{line}");
            let one = Times { ways: vec![t], ..Default::default() };
            let tours = real::one_run_each(real::tours(&one, [Some(&runs), None], 4.0, &depot));
            let tours = match least { Some(m) => real::more_often(tours, m), None => tours };
            if let Some(l) = doc.timetable.lines.iter_mut().find(|l| l.name == line) {
                for mut t in tours { t.number = (l.tours.len() + 1).to_string(); l.tours.push(t) }
            }
            doc.timetable.touch_line(&line);
            made.ways += 1;
            if !made.lines.contains(&line) { made.lines.push(line.clone()) }
            // the depot its buses come from
            if !doc.traffic.groups.iter().any(|x| x.name.eq_ignore_ascii_case(&depot)) && let Some(buses) = bus.get(&title) {
                let hof = doc.traffic.depots().find_map(|d| d.hof.clone()).unwrap_or_else(|| "Grundorf".into());
                let mut d = crate::traffic::depot(&depot, &hof, "");
                d.typgroups = fleet(buses);
                doc.traffic.groups.push(d);
                doc.traffic.touch(crate::traffic::File::AiLists);
            }
        }
        Done { timetable: std::mem::take(&mut doc.timetable), traffic: std::mem::take(&mut doc.traffic), had, made }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line that runs along a street of the map gets its stops, its trips and its buses, and
    /// they drive it when the AI is tried; one undo takes all of it away.
    #[test]
    fn a_real_line_runs_on_the_map() {
        let (mut ed, mut a, d) = crate::editor::rehearse_tests::troubled("ambience");
        let _ = &mut ed;
        // (the way: from the west to the east along the street at y 150, its stops made here)
        let all = known();
        let w = all.ways.iter().find(|w| w.line == "236" && w.stops.len() > 8).expect("the 236");
        let mid = w.path[w.path.len() / 2];
        println!("AMB {} stops {} times {:?}", w.name(), w.stops.len(), times(w, 12.0).0.days.iter().map(|d| d.len()).collect::<Vec<_>>());
        let g = Georef::Local { at: DVec2::new(150.0, 150.0), lat: mid.0, lon: mid.1, rot: 0.0 };
        let line: Vec<DVec2> = w.path.iter().map(|p| g.world(p.0, p.1)).collect();
        let on = |p: DVec2| ed.doc.as_ref().unwrap().tiles.contains_key(&crate::doc::tile_of(p));
        let (_, part) = on_map(&line, &on).expect("on the map");
        // the street it drives, laid along it
        let mut pts: Vec<DVec2> = Vec::new();
        for p in &part { if pts.last().is_none_or(|q: &DVec2| (*q - *p).length() > 45.0) { pts.push(*p) } }
        crate::editor::line236_tests::draw(&mut ed, &mut a, &pts);
        for _ in 0..200 { ed.tick(&mut a, 0.0, false); a.poll(); }
        let was = (ed.doc.as_ref().unwrap().timetable.lines.len(), crate::stops::all(ed.doc.as_ref().unwrap()).len());
        // (the bus that comes with the program, in the line's own paint)
        let bus = crate::ugarte::write(&a.roots().content, Some(5)).unwrap();
        let made = put(&mut ed, &mut a, &g, &Ask { ways: vec![Real::known(w)], bus: [(name(w), vec![(bus, String::new())])].into(), stops: true, stop: Default::default(), every: 12.0, least: None });
        println!("AMB {made:?}");
        assert_eq!(made.ways, 1, "{made:?}");
        let doc = ed.doc.as_ref().unwrap();
        let l = doc.timetable.lines.iter().find(|l| made.lines.contains(&l.name)).unwrap();
        assert!(!l.user_allowed && !l.tours.is_empty() && l.tours.iter().all(|t| t.ai_group.starts_with("IA ") && t.trips.len() == 1), "each leaves at the end of its run");
        assert!(doc.traffic.groups.iter().any(|g| g.is_depot && g.name.starts_with("IA ")));
        // (asked for again with two buses: its depot has both, and the line is not doubled)
        let two: Vec<(String, String)> = [Some(5), Some(4)].map(|p| (crate::ugarte::write(&a.roots().content, p).unwrap(), String::new())).to_vec();
        let n = doc.timetable.lines.len();
        let again = put(&mut ed, &mut a, &g, &Ask { ways: vec![Real::known(w)], bus: [(name(w), two)].into(), stops: true, stop: Default::default(), every: 12.0, least: None });
        assert_eq!((again.ways, again.changed.len()), (0, 1), "{again:?}");
        let doc = ed.doc.as_ref().unwrap();
        let own = doc.traffic.groups.iter().find(|g| g.name.starts_with("IA ")).unwrap();
        assert_eq!((doc.timetable.lines.len(), own.typgroups.len(), own.typgroups.iter().map(|t| t.entries.len()).sum::<usize>()), (n, 2, 40));
        // (asked for more often: the line that is there has more departures)
        let few = there(doc)[0].1;
        let pair = [Some(5), Some(4)].map(|p| (crate::ugarte::write(&a.roots().content, p).unwrap(), String::new())).to_vec();
        put(&mut ed, &mut a, &g, &Ask { ways: vec![Real::known(w)], bus: [(name(w), pair)].into(), stops: true, stop: Default::default(), every: 12.0, least: Some(5.0) });
        let doc = ed.doc.as_ref().unwrap();
        assert!(there(doc)[0].1 > few, "{few} {:?}", there(doc));
        // (openOMSI's own timetable runs it from the saved map)
        let roots = a.roots();
        crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
        // (the game finds the content folder's vehicles beside its own: here they are put there)
        for p in [Some(5), Some(4)] { crate::ugarte::write(&roots.omsi, p).unwrap(); }
        let game = crate::ai_game::check(ed.doc.as_ref().unwrap(), &roots, false, true);
        println!("GAME {:?}", game);
        let own = game.lines.iter().find(|l| made.lines.contains(&l.name)).expect("the line, in the game");
        assert!(own.trips > 20 && own.run == own.trips, "{own:?}");
        let doc = ed.doc.as_ref().unwrap();
        // (it is driven)
        let at = DVec2::new(150.0, 150.0).extend(0.0);
        let mut r = crate::ai_try::AiTry::start(doc, &roots, at, crate::ai_try::REACH).unwrap();
        r.want = 0;
        while r.loading() { r.tick(0.02, at); std::thread::sleep(std::time::Duration::from_millis(5)); }
        let mut most = 0;
        let mut far = 0.0f64;
        let mut first: BTreeMap<u64, glam::DVec3> = BTreeMap::new();
        for _ in 0..1200 {
            r.tick(0.05, at);
            most = most.max(r.counts().1);
            for (id, _, p, _) in r.vehicles() { far = far.max((*first.entry(id).or_insert(p) - p).length()) }
        }
        println!("AMB buses {most}, the furthest went {far:.0} m");
        assert!(most > 0 && far > 80.0);
        assert!(r.vehicles().iter().all(|v| v.1.contains("UgarteIV_236") || v.1.contains("UgarteIV_166")), "{:?}", r.vehicles());
        if let Ok(out) = std::env::var("LOOK_OUT") {
            r.want = 14;
            for _ in 0..600 { r.tick(0.05, at); }
            let mut to = None;
            for (_, file, p, rot) in r.vehicles() {
                if file.contains("UgarteIV") && to.is_none_or(|t: (glam::DVec3, f64)| (p - at).length() < (t.0 - at).length()) { to = Some((p, rot[0])) }
                let k = crate::doc::tile_of(p.truncate());
                let q = p - crate::doc::tile_origin(k).extend(0.0);
                let doc = ed.doc.as_mut().unwrap();
                let id = doc.new_id();
                if let Some(t) = doc.tiles.get_mut(&k) { t.tile.objects.push(omsi_map::MapObject { file, id, pos: [q.x, q.y, q.z], rot, ..Default::default() }); t.touch_content(); }
            }
            let (p, h) = to.expect("a bus");
            ed.set_tool(crate::editor::Tool::Select);
            ed.select(None);
            for (n, turn, far, pitch) in [("a", 150.0, 17.0, 12.0), ("b", 215.0, 17.0, 12.0), ("c", 20.0, 22.0, 18.0)] {
                crate::editor::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/linea-{n}.png"), p + glam::DVec3::Z * 1.4, far, h + turn, pitch, 11.0);
            }
        }
        while ed.doc.as_ref().unwrap().timetable.lines.len() > was.0 { ed.undo() }
        assert_eq!(crate::stops::all(ed.doc.as_ref().unwrap()).len(), was.1, "one undo");
        // (with the invisible stop of OMSI in place of a pole; then taken away with its stops)
        const PLAIN: &str = "Sceneryobjects\\Generic\\bus_stop.sco";
        let f = omsi_cfg::resolve_path(&roots.omsi, PLAIN);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "[friendlyname]\nBus stop\n\n[busstop]\n").unwrap();
        let bus = crate::ugarte::write(&a.roots().content, Some(5)).unwrap();
        let ask = Ask { ways: vec![Real::known(w)], bus: [(name(w), vec![(bus, String::new())])].into(), stops: true, stop: StopLook::File(PLAIN.into()), every: 12.0, least: None };
        let made = put(&mut ed, &mut a, &g, &ask);
        assert!(made.ways == 1 && made.stops >= 2, "{made:?}");
        let plain = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).filter(|o| o.file == PLAIN).count();
        assert_eq!(plain(&ed), made.stops);
        assert_eq!(crate::stops::all(ed.doc.as_ref().unwrap()).len(), was.1 + made.stops);
        let line = made.lines[0].clone();
        remove(&mut ed, &line, false);
        let doc = ed.doc.as_ref().unwrap();
        assert!(there(doc).is_empty() && !doc.traffic.groups.iter().any(|g| g.name.starts_with(DEPOT)) && doc.timetable.trips.is_empty());
        assert_eq!(plain(&ed), made.stops, "its stops stay");
        ed.undo();
        assert_eq!(there(ed.doc.as_ref().unwrap()).len(), 1, "one undo brings it back");
        remove(&mut ed, &line, true);
        assert!(there(ed.doc.as_ref().unwrap()).is_empty() && plain(&ed) < made.stops, "with the stops it served");
        let _ = std::fs::remove_dir_all(d);
    }
}
