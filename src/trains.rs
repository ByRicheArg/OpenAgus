//! Trains of the AI: the Toshiba of the Sarmiento and of the Urquiza, which come with the
//! program, put to run along a track of the map by themselves. The game drives a train only
//! as a trip of its timetable, so each gets a line nobody else drives, a trip each way, and
//! points the trains stop at, which the game does not show.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::Path;

use glam::{DVec2, DVec3};
use omsi_map::MapObject;

use crate::doc::{tile_of, tile_origin, Document, TileKey};
use crate::editor::Editor;
use crate::history::Snapshot;
use crate::i18n::tr;
use crate::install::Roots;
use crate::real_times::{self as real, Runs, Times};
use crate::stops::{StopKind, StopSettings};
use crate::timetable::network::{Files, Lane, Network};
use crate::timetable::route;
use crate::train_sound;

/// A train that comes with the program.
pub struct Kind {
    /// Its file, and that of its first vehicle where they are all the same.
    pub file: &'static str,
    pub name: &'static str,
    pub line: &'static str,
    /// How many cars it ran with.
    pub cars: usize,
    /// A car from one coupler to the other (m).
    pub length: f64,
    made: Consist,
}

/// What a train is made of.
enum Consist {
    /// Every other car turned round, each with its cab.
    Pairs,
    /// A car with a cab at each end, others between them; one in three with the pantograph, if any.
    Unit { ends: &'static str, between: &'static str, wire: Option<&'static str> },
    /// A locomotive and its coaches.
    Hauled { by: &'static str, by_length: f64, coach: &'static str },
}

pub const KINDS: [Kind; 10] = [
    Kind { file: "Toshiba_Sarmiento_TBA", name: "Toshiba Sarmiento (TBA)", line: "Sarmiento", cars: 8, length: 22.29, made: Consist::Pairs },
    Kind { file: "Toshiba_Sarmiento_FA", name: "Toshiba Sarmiento (Ferrocarriles Argentinos)", line: "Sarmiento", cars: 8, length: 22.29, made: Consist::Pairs },
    Kind { file: "Toshiba_Urquiza_FA", name: "Toshiba Urquiza (Ferrocarriles Argentinos)", line: "Urquiza", cars: 6, length: 18.72, made: Consist::Pairs },
    Kind { file: "Toshiba_Urquiza_Amarillo", name: "Toshiba Urquiza (amarillo)", line: "Urquiza", cars: 6, length: 18.72, made: Consist::Pairs },
    Kind { file: "CSR_Mitre", name: "CSR Mitre", line: "Mitre", cars: 6, length: 21.8, made: Consist::Unit { ends: "CSR_Mitre_punta", between: "CSR_Mitre_coche", wire: None } },
    Kind { file: "CSR_Sarmiento", name: "CSR Sarmiento", line: "Sarmiento", cars: 9, length: 21.8, made: Consist::Unit { ends: "CSR_Mitre_punta", between: "CSR_Mitre_coche", wire: None } },
    Kind { file: "CSR_Roca", name: "CSR Roca", line: "Roca", cars: 7, length: 25.0, made: Consist::Unit { ends: "CSR_Roca_punta", between: "CSR_Roca_coche", wire: Some("CSR_Roca_panto") } },
    Kind { file: "LSM_SDD7", name: "San Martín (SDD7)", line: "San Martín", cars: 7, length: 26.091, made: Consist::Hauled { by: "LSM_SDD7", by_length: 20.6, coach: "LSM_Puzhen" } },
    Kind { file: "LSM_GT22", name: "San Martín (GT22 A924)", line: "San Martín", cars: 7, length: 26.091, made: Consist::Hauled { by: "LSM_GT22CW", by_length: 17.37, coach: "LSM_Puzhen" } },
    Kind { file: "FV_Belgrano", name: "Belgrano Norte (Ferrovías, G22)", line: "Belgrano Norte", cars: 6, length: 20.4, made: Consist::Hauled { by: "FV_G22CU", by_length: 15.506, coach: "FV_coche" } },
];

impl Kind {
    /// Its vehicles from the front, and whether each is turned round. (`cars` leaves the
    /// locomotive out.)
    fn vehicles(&self, cars: usize) -> Vec<(&'static str, bool)> {
        let n = cars.clamp(1, 12);
        match &self.made {
            Consist::Pairs => (0..n).map(|i| (self.file, i % 2 == 1)).collect(),
            Consist::Unit { ends, between, wire } => (0..n.max(2)).map(|i| match i {
                0 => (*ends, false),
                i if i + 1 == n.max(2) => (*ends, true),
                i if i % 3 == 2 && wire.is_some() => (wire.unwrap(), false),
                _ => (*between, false),
            }).collect(),
            Consist::Hauled { by, coach, .. } => std::iter::once((*by, false)).chain((0..n).map(|_| (*coach, false))).collect(),
        }
    }

    /// Each of its vehicles, the first at the front (m).
    pub fn lengths(&self, cars: usize) -> Vec<f64> {
        let coaches = std::iter::repeat_n(self.length, cars.clamp(1, 12));
        match &self.made { Consist::Hauled { by_length, .. } => std::iter::once(*by_length).chain(coaches).collect(), _ => coaches.collect() }
    }

    /// The whole train (m).
    pub fn long(&self, cars: usize) -> f64 {
        self.lengths(cars).iter().sum()
    }

    /// A locomotive pulls it, with an engine to be heard.
    pub fn diesel(&self) -> bool {
        matches!(self.made, Consist::Hauled { .. })
    }
}

/// The tracks that come with it: the file, its name.
pub const TRACKS: [(&str, &str); 8] = [("Via_Sarmiento_doble", "Sarmiento / Mitre, 2"), ("Via_Sarmiento", "Sarmiento / Mitre, 1"), ("Via_Urquiza_doble", "Urquiza, 2"), ("Via_Urquiza", "Urquiza, 1"), ("Via_ancha_doble", "San Martín / Roca, 2"), ("Via_ancha", "San Martín / Roca, 1"), ("Via_metrica_doble", "Belgrano, 2"), ("Via_metrica", "Belgrano, 1")];

const CARS: &str = "Vehicles\\OpenAgus_Toshiba";
const TRAINS: &str = "Trains\\OpenAgus";
const VIAS: &str = "Splines\\OpenAgus\\Vias";
const STOPS: &str = "Sceneryobjects\\OpenAgus\\Trenes";
pub const STOP: &str = "Sceneryobjects\\OpenAgus\\Trenes\\Parada_de_tren.sco";
/// What the groups of these trains' names begin with.
const GROUP: &str = "Tren IA ";

static FILES: [&[u8]; 2] = [include_bytes!("../assets/toshiba/toshiba.zip"), include_bytes!("../assets/trenes/trenes.zip")];

/// The files of the zips' folder `of` written into `to` of the content folder.
fn unpack(content: &Path, of: &str, to: &str) -> anyhow::Result<()> {
    let dir = omsi_cfg::resolve_path(content, to);
    for files in FILES {
        let mut z = zip::ZipArchive::new(Cursor::new(files))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let name = f.name()?.to_string();
            let Some((_, rest)) = name.split_once('/').filter(|n| n.0 == of && !n.1.is_empty()) else { continue };
            let to = omsi_cfg::resolve_path(&dir, rest);
            if std::fs::metadata(&to).is_ok_and(|m| m.len() == f.size()) { continue }
            let mut data = Vec::new();
            f.read_to_end(&mut data)?;
            if let Some(p) = to.parent() { std::fs::create_dir_all(p)? }
            std::fs::write(&to, &data)?;
        }
    }
    Ok(())
}

/// A train of `cars` cars written into the content folder: its file. There is a cab at both
/// ends, as they ran, but for those a locomotive pulls.
pub fn write(content: &Path, kind: &Kind, cars: usize) -> anyhow::Result<String> {
    let all = kind.vehicles(cars);
    let cars = cars.clamp(1, 12);
    let rel = format!("{TRAINS}\\{}_{cars}.zug", kind.file);
    // (only the one at the head has the horn, and the engine)
    let dir = omsi_cfg::resolve_path(content, CARS);
    unpack(content, "sonido", &format!("{CARS}\\{}", train_sound::OWN))?;
    if kind.diesel() { unpack(content, "sonido_rf", &format!("{CARS}\\{}", train_sound::OWN_DIESEL))? }
    let folder = train_sound::folder(&dir, kind.diesel());
    for file in all.iter().map(|v| v.0).collect::<std::collections::BTreeSet<_>>() {
        unpack(content, file, CARS)?;
        if file.starts_with("Toshiba") { unpack(content, "comun", CARS)? }
        let own = dir.join(format!("{file}.ovh"));
        let plain = std::fs::read(&own)?;
        for (head, to) in [(false, dir.join(format!("{file}_c.ovh"))), (true, own)] {
            let mut b = plain.clone();
            b.extend(b"\r\n");
            b.extend(train_sound::block(folder, head).as_bytes());
            std::fs::write(to, b)?;
        }
    }
    let text: String = all.iter().enumerate().map(|(i, (file, turned))| format!("{CARS}\\{file}{}.ovh\r\n{}\r\n\r\n", if i > 0 { "_c" } else { "" }, *turned as i32)).collect();
    let to = omsi_cfg::resolve_path(content, &rel);
    if let Some(p) = to.parent() { std::fs::create_dir_all(p)? }
    if std::fs::read_to_string(&to).ok().as_deref() != Some(text.as_str()) { std::fs::write(&to, text)? }
    Ok(rel)
}

/// Whether they have sounds taken from another train (else those of the program).
pub fn sound(content: &Path) -> bool {
    train_sound::there(&omsi_cfg::resolve_path(content, CARS))
}

/// Sounds given to them, from a train of Open Rails in folder `from`, or (None) taken away:
/// how many. Every train written before gets them too.
pub fn set_sound(content: &Path, from: Option<&Path>) -> anyhow::Result<usize> {
    let dir = omsi_cfg::resolve_path(content, CARS);
    let n = match from { Some(f) => train_sound::take(f, &dir)?, None => { train_sound::remove(&dir)?; 0 } };
    for e in std::fs::read_dir(omsi_cfg::resolve_path(content, TRAINS)).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some((file, cars)) = name.strip_suffix(".zug").and_then(|n| n.rsplit_once('_')) else { continue };
        if let (Some(k), Ok(cars)) = (KINDS.iter().find(|k| k.file == file), cars.parse()) { write(content, k, cars)?; }
    }
    Ok(n)
}

/// Track `i` of [`TRACKS`] written into the content folder: its file.
pub fn track(content: &Path, i: usize) -> anyhow::Result<String> {
    unpack(content, "via", VIAS)?;
    Ok(format!("{VIAS}\\{}.sli", TRACKS[i.min(TRACKS.len() - 1)].0))
}

/// A track of the map from one of its ends to the other, and the one beside it that goes back.
#[derive(Debug, Clone, Default)]
pub struct Way {
    pub there: Vec<DVec3>,
    pub back: Option<Vec<DVec3>>,
    /// Trains may go either way on it (on both, where there are two).
    pub both: bool,
}

pub fn length(pts: &[DVec3]) -> f64 {
    pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// The point nearest `p` on a way: how far along it, how far off, on its right.
pub fn beside(pts: &[DVec3], p: DVec2) -> (f64, f64, bool) {
    let (mut best, mut along) = ((0.0, f64::MAX, true), 0.0);
    for w in pts.windows(2) {
        let (a, b) = (w[0].truncate(), w[1].truncate());
        let len = (b - a).length();
        if len < 1e-6 { continue }
        let t = ((p - a).dot(b - a) / (len * len)).clamp(0.0, 1.0);
        let d = (p - a.lerp(b, t)).length();
        if d < best.1 { best = (along + len * t, d, (b - a).perp_dot(p - a) < 0.0) }
        along += len;
    }
    best
}

/// Where a way is after `s` metres, and its heading.
pub fn at(pts: &[DVec3], s: f64) -> (DVec3, f64) {
    let mut left = s.max(0.0);
    for (i, w) in pts.windows(2).enumerate() {
        let len = (w[1].truncate() - w[0].truncate()).length();
        if left <= len && len > 1e-6 || i + 2 == pts.len() {
            let d = w[1] - w[0];
            return (w[0] + d * (left / len.max(1e-6)).min(1.0), d.x.atan2(d.y).to_degrees());
        }
        left -= len;
    }
    (pts.first().copied().unwrap_or_default(), 0.0)
}

impl Way {
    pub fn length(&self) -> f64 {
        length(&self.there)
    }

    /// How far `p` is from it.
    pub fn off(&self, p: DVec2) -> f64 {
        std::iter::once(&self.there).chain(&self.back).map(|w| beside(w, p).1).fold(f64::MAX, f64::min)
    }
}

/// The piece of `a` that `b` runs beside.
fn shared(a: &[DVec3], b: &[DVec3]) -> Option<(f64, f64)> {
    let (la, lb) = (length(a), length(b));
    let n = (la / 2.0).ceil().clamp(2.0, 20000.0) as usize;
    let on: Vec<f64> = (0..=n).map(|k| la * k as f64 / n as f64).filter(|s| { let (at_b, off, _) = beside(b, at(a, *s).0.truncate()); off < 60.0 && at_b > 0.01 && at_b < lb - 0.01 }).collect();
    Some((*on.first()?, *on.last()?)).filter(|r| r.1 - r.0 > 60.0)
}

fn piece(a: &[DVec3], (from, to): (f64, f64)) -> Vec<DVec3> {
    if from < 3.0 && to > length(a) - 3.0 { return a.to_vec() }
    let (mut out, mut along) = (vec![at(a, from).0], 0.0);
    for w in a.windows(2) {
        along += (w[1] - w[0]).truncate().length();
        if along > from + 0.05 && along < to - 0.05 { out.push(w[1]) }
    }
    out.push(at(a, to).0);
    out
}

/// Two tracks side by side as the way there and the way back (`both`: trains may go either way on
/// it), as far as the two go together. None if trains go the same way on both, and only that way.
pub fn pair(a: (&[DVec3], bool), b: (&[DVec3], bool)) -> Option<Way> {
    let (mut there, mut back) = (a.0.to_vec(), b.0.to_vec());
    if let (Some(x), Some(y)) = (shared(&there, &back), shared(&back, &there)) { (there, back) = (piece(&there, x), piece(&back, y)) }
    let len = length(&there);
    let (mut same, mut right) = (0, 0);
    for k in 1..20 {
        let (p, h) = at(&there, len * k as f64 / 20.0);
        let (q, g) = at(&back, beside(&back, p.truncate()).0);
        let d = DVec2::new(h.to_radians().sin(), h.to_radians().cos());
        same += ((h - g).to_radians().cos() > 0.0) as usize;
        right += (d.perp_dot((q - p).truncate()) < 0.0) as usize;
    }
    let (same, right) = (same > 9, right > 9);
    match (a.1, b.1) {
        // (trains keep to the left in Argentina: the other one is on the right)
        (true, true) => { if !right { there.reverse() } if same == right { back.reverse() } }
        _ if !same => {}
        (_, true) => back.reverse(),
        (true, _) => there.reverse(),
        _ => return None,
    }
    Some(Way { there, back: Some(back), both: a.1 && b.1 })
}

/// Every track of the map, the longest first. (It takes its time on a big map.)
pub fn ways(doc: &Document, roots: &Roots) -> Vec<Way> {
    let mut files = Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
    let net = Network::build(doc, &mut files);
    let rails: Vec<usize> = (0..net.lanes.len()).filter(|i| net.lanes[*i].rail).collect();
    let mut before: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in &rails { for &n in &net.lanes[i].next { before.entry(n).or_default().push(i) } }
    let end = |l: &Lane| { let n = l.pts.len(); (l.pts[n - 1] - l.pts[n - 2]).truncate().normalize_or_zero() };
    let start = |l: &Lane| (l.pts[1] - l.pts[0]).truncate().normalize_or_zero();
    // (the straightest way on, the way trains go if it can be)
    let on = |of: &[usize], from: usize, fwd: bool, used: &HashSet<(TileKey, i64, usize)>| {
        let bend = |n: usize| { let (a, b) = (&net.lanes[from], &net.lanes[n]); if fwd { end(a).dot(start(b)) } else { end(b).dot(start(a)) } };
        of.iter().copied().filter(|n| { let k = net.lanes[*n].key; !used.contains(&(k.tile, k.id, k.path)) }).max_by(|a, b| (!net.lanes[*a].against, bend(*a)).partial_cmp(&(!net.lanes[*b].against, bend(*b))).unwrap_or(std::cmp::Ordering::Equal))
    };
    let mut used: HashSet<(TileKey, i64, usize)> = HashSet::new();
    let two: HashMap<_, usize> = rails.iter().filter(|i| !net.lanes[**i].against).fold(HashMap::new(), |mut m, i| { *m.entry(net.lanes[*i].key).or_insert(0) += 1; m });
    let mut runs: Vec<(Vec<DVec3>, bool)> = Vec::new();
    let mut seeds = rails.clone();
    seeds.sort_by(|a, b| net.lanes[*a].against.cmp(&net.lanes[*b].against).then(net.lanes[*b].length().total_cmp(&net.lanes[*a].length())));
    for s in seeds {
        let key = |i: usize| { let k = net.lanes[i].key; (k.tile, k.id, k.path) };
        if !used.insert(key(s)) { continue }
        let mut run = std::collections::VecDeque::from([s]);
        while let Some(n) = on(&net.lanes[*run.back().unwrap()].next, *run.back().unwrap(), true, &used) { used.insert(key(n)); run.push_back(n) }
        while let Some(n) = before.get(&run[0]).and_then(|b| on(b, run[0], false, &used)) { used.insert(key(n)); run.push_front(n) }
        let mut pts: Vec<DVec3> = Vec::new();
        for i in &run { for p in &net.lanes[*i].pts { if pts.last().is_none_or(|q| (*q - *p).length() > 0.05) { pts.push(*p) } } }
        if length(&pts) > 60.0 { runs.push((pts, run.iter().all(|i| two.get(&net.lanes[*i].key) == Some(&2)))) }
    }
    runs.sort_by(|a, b| length(&b.0).total_cmp(&length(&a.0)));
    // the track beside each, for the way back
    let mut out: Vec<Way> = Vec::new();
    let mut gone = vec![false; runs.len()];
    for i in 0..runs.len() {
        if gone[i] { continue }
        gone[i] = true;
        let (a, free) = runs[i].clone();
        let len = length(&a);
        let n = (len / 40.0).ceil().clamp(4.0, 400.0) as usize;
        let mut best: Option<(usize, f64)> = None;
        for (j, (b, other)) in runs.iter().enumerate().skip(i + 1).filter(|(j, _)| !gone[*j]) {
            let (mut near, mut same) = (0, 0);
            for k in 0..=n {
                let (p, h) = at(&a, len * k as f64 / n as f64);
                let (s, off, _) = beside(b, p.truncate());
                if !(2.0..12.0).contains(&off) { continue }
                near += 1;
                same += ((h - at(b, s).1).to_radians().cos() > 0.0) as usize;
            }
            let (part, same) = (near as f64 / (n + 1) as f64, same * 2 > near);
            // (one that only goes the same way is no way back)
            if part > 0.5 && (!same || *other || free) && best.is_none_or(|x| part > x.1) { best = Some((j, part)) }
        }
        let way = best.and_then(|(j, ..)| { let w = pair((&a, free), (&runs[j].0, runs[j].1))?; gone[j] = true; Some(w) }).unwrap_or(Way { there: a, both: free, ..Default::default() });
        out.push(way);
    }
    out
}

pub struct Ask {
    pub kind: usize,
    pub cars: usize,
    pub way: Way,
    /// Come back: on the other track, or on the same.
    pub back: bool,
    /// Where they stop, on the way or beside it.
    pub stations: Vec<DVec2>,
    pub every: f32,
    pub from: f32,
    pub to: f32,
    pub speed: f64,
}

/// What came of it.
#[derive(Debug, Clone, Default)]
pub struct Made {
    pub line: String,
    pub trips: usize,
    pub trains: usize,
    pub minutes: f32,
    /// What keeps them from it.
    pub not: Option<String>,
}

/// Trains being put: [`begin`], then [`Job::run`] beside the window, then [`Work::end`].
pub struct Work {
    mark: u64,
    dir: std::path::PathBuf,
}

pub struct Job {
    doc: Document,
    roots: Roots,
    ask: Ask,
    /// The stops of each way, in order, and where they are along it.
    ids: Vec<Vec<(i64, f64)>>,
}

pub struct Done {
    timetable: crate::timetable::Timetable,
    traffic: crate::traffic::Traffic,
    had: (usize, usize, usize),
    pub made: Made,
}

fn counts(doc: &Document) -> (usize, usize, usize) {
    (doc.timetable.trips.len(), doc.timetable.lines.len(), doc.traffic.groups.len())
}

/// The lines of these trains the map has.
pub fn lines(doc: &Document) -> Vec<String> {
    doc.timetable.lines.iter().filter(|l| l.tours.iter().any(|t| t.ai_group.starts_with(GROUP))).map(|l| l.name.clone()).collect()
}

/// The stops of the trips of line `name`.
fn stops_of(doc: &Document, name: &str) -> HashSet<i64> {
    let trips: HashSet<String> = doc.timetable.lines.iter().filter(|l| l.name == name).flat_map(|l| l.tours.iter().flat_map(|t| t.trips.iter().map(|x| x.trip.to_lowercase()))).collect();
    doc.timetable.trips.iter().filter(|t| trips.contains(&t.name.to_lowercase())).flat_map(|t| t.stations.iter().copied()).collect()
}

/// A line of trains taken away, with its stops.
pub fn remove(ed: &mut Editor, name: &str) {
    take_away(ed, name, GROUP, tr("Trains of the AI", "Trains of the AI"), |f| f.eq_ignore_ascii_case(STOP))
}

/// A line of the AI taken away with its trips and the group (`own`: how its name begins) its
/// vehicles come from, and those of its stops that `stop` takes by their file and no other line
/// serves. One step.
pub fn take_away(ed: &mut Editor, name: &str, own: &str, label: &str, stop: impl Fn(&str) -> bool) {
    let Some(doc) = ed.doc.as_mut() else { return };
    let mark = ed.history.mark();
    let mut ids = stops_of(doc, name);
    let before = Snapshot { timetable: Some(doc.timetable.clone()), traffic: Some(doc.traffic.clone()), ..Default::default() };
    let (mut trips, mut groups) = (HashSet::new(), HashSet::new());
    for l in doc.timetable.lines.iter().filter(|l| l.name == name) { for t in &l.tours { groups.insert(t.ai_group.clone()); trips.extend(t.trips.iter().map(|x| x.trip.clone())) } }
    doc.timetable.delete_line(name);
    trips.retain(|t| !doc.timetable.lines.iter().any(|l| l.tours.iter().any(|x| x.trips.iter().any(|x| x.trip.eq_ignore_ascii_case(t)))));
    for t in trips { doc.timetable.delete_trip(&t) }
    for t in &doc.timetable.trips { for s in &t.stations { ids.remove(s); } }
    groups.retain(|g| g.starts_with(own) && !doc.timetable.lines.iter().any(|l| l.tours.iter().any(|t| t.ai_group == *g)));
    doc.traffic.groups.retain(|g| !groups.contains(&g.name));
    doc.traffic.touch(crate::traffic::File::AiLists);
    ed.history.push_snapshot(label, before);
    let goes = |o: &omsi_map::MapObject| ids.contains(&o.id) && stop(&o.file);
    let keys: Vec<TileKey> = doc.tiles.iter().filter(|(_, t)| t.tile.objects.iter().any(goes)).map(|(k, _)| *k).collect();
    ed.history.begin(label);
    for k in keys {
        ed.history.touch_tile(doc, k);
        if let Some(t) = doc.tiles.get_mut(&k) { t.tile.objects.retain(|o| !goes(o)); t.touch_content(); }
    }
    ed.history.merge_since(mark, label);
}

/// The stops put along the track; trains put there before go.
pub fn begin(ed: &mut Editor, roots: &Roots, ask: Ask) -> Result<(Work, Job), String> {
    let doc = ed.doc.as_ref().ok_or("")?;
    unpack(&roots.content, "parada", STOPS).map_err(|e| format!("{e:#}"))?;
    write(&roots.content, &KINDS[ask.kind], ask.cars).map_err(|e| format!("{e:#}"))?;
    let (mark, dir) = (ed.history.mark(), doc.dir.clone());
    let old: Vec<String> = lines(doc).into_iter().filter(|l| { let ids = stops_of(doc, l); crate::stops::all(doc).iter().any(|s| ids.contains(&s.id) && ask.way.off(s.at) < 1.5) }).collect();
    for l in old { remove(ed, &l) }
    let train = KINDS[ask.kind].long(ask.cars);
    let mut ways = vec![ask.way.there.clone()];
    if ask.back { ways.push(ask.way.back.clone().unwrap_or_else(|| ask.way.there.iter().rev().copied().collect())) }
    let doc = ed.doc.as_mut().unwrap();
    ed.history.begin(tr("Trains of the AI", "Trains of the AI"));
    ed.history.touch_global(doc);
    let (mut ids, mut n) = (Vec::new(), 0);
    for pts in &ways {
        let len = length(pts);
        // (the first stands whole on the track, where there is room; the last one's front at its end)
        let (from, to) = (if len > train * 2.5 { train + 6.0 } else { (len * 0.1).min(8.0) }, len - 8.0);
        let mut along: Vec<f64> = ask.stations.iter().map(|p| beside(pts, *p)).filter(|b| b.1 < 25.0).map(|b| b.0 + train * 0.5).filter(|s| *s > from + 15.0 && *s < to - 15.0).collect();
        along.extend([from, to]);
        along.sort_by(f64::total_cmp);
        along.dedup_by(|a, b| (*a - *b).abs() < 30.0);
        let mut those = Vec::new();
        for s in along {
            let (p, h) = at(pts, s);
            // (a hand to the right of the rails' middle: so it is known which way it serves)
            let r = h.to_radians();
            let p = p + DVec3::new(r.cos(), -r.sin(), 0.0) * 0.3;
            let k = tile_of(p.truncate());
            ed.history.touch_tile(doc, k);
            n += 1;
            let given = format!("Tren {n}");
            let name = crate::stops::unique_name(&crate::stops::all(doc), None, &given, p.truncate());
            let mut set = StopSettings::new(&name, StopKind::Regular);
            (set.enter_max, set.enter_min, set.exit, set.length) = (0, 0, 0, 12.0);
            let mut extra = StopSettings::new_strings(&name, StopKind::Regular);
            set.write(&mut extra);
            let id = doc.new_id();
            let org = tile_origin(k);
            let Some(t) = doc.tiles.get_mut(&k) else { continue };
            t.tile.objects.push(MapObject { file: STOP.into(), id, pos: [p.x - org.x, p.y - org.y, p.z], rot: [h, 0.0, 0.0], extra, flag: 7, ..Default::default() });
            t.touch_content();
            those.push((id, s));
        }
        ids.push(those);
    }
    ed.history.commit();
    Ok((Work { mark, dir }, Job { doc: ed.doc.as_ref().unwrap().to_read(), roots: roots.clone(), ask, ids }))
}

impl Job {
    /// The ways along the tracks, the departures and the group its trains come from.
    pub fn run(self) -> Done {
        let Job { mut doc, roots, ask, ids } = self;
        let doc = &mut doc;
        let had = counts(doc);
        let kind = &KINDS[ask.kind];
        let all: Vec<(TileKey, i64)> = crate::stops::all(doc).iter().filter_map(|f| crate::selection::object_by_id(doc, f.id).map(|(k, _)| (k, f.id))).collect();
        let entries = crate::timetable::stop_entries(doc, &all);
        doc.timetable.sync_stops(entries);
        let mut files = Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
        let net = Network::build(doc, &mut files);
        let line = doc.timetable.add_line(&format!("Tren {}", kind.line));
        if let Some(l) = doc.timetable.lines.iter_mut().find(|l| l.name == line) { l.user_allowed = false }
        let mut made = Made { line: line.clone(), ..Default::default() };
        let mut runs: Vec<Runs> = Vec::new();
        for (i, those) in ids.iter().enumerate() {
            let stops: Vec<i64> = those.iter().map(|s| s.0).collect();
            let (trip, ok) = route::add_trip(doc, &mut files, &net, &line, &format!("{line} {}", if i == 0 { "ida" } else { "vuelta" }), &stops);
            let far = those.last().map_or(0.0, |s| s.1) - those.first().map_or(0.0, |s| s.1);
            if stops.len() < 2 || !ok.is_ok_and(|l| (l - far).abs() < 30.0 + far * 0.05) {
                made.not = Some(tr("The track is not joined all along: see where it is cut with Check the map", "The track is not joined all along: see where it is cut with Check the map").into());
                return Done { timetable: Default::default(), traffic: Default::default(), had, made };
            }
            // (a minute's rest, near enough, at each station)
            let minutes = ((far / (ask.speed.max(10.0) * 1000.0 / 60.0) + 0.7 * (stops.len() - 2) as f64) as f32).max(0.5);
            let minutes = (minutes * 2.0).ceil() / 2.0;
            if let Some(x) = doc.timetable.trip_mut(&trip) && let Some(p) = x.profiles.first_mut() { p.factor = minutes }
            doc.timetable.touch_trip(&trip);
            made.minutes = made.minutes.max(minutes);
            runs.push(Runs { trip, minutes, after: 0.0 });
        }
        // the one that comes back on the same track waits for the one that went
        let rest = 3.0;
        let alone = ask.back && ask.way.back.is_none();
        let every = if alone { ask.every.max((2.0 * (made.minutes + rest)).ceil()) } else { ask.every };
        let mut times: Times = real::even(ask.from, ask.to, every);
        if alone { times.ways[1].days[0] = times.ways[0].days[0].iter().map(|t| t + made.minutes + rest).collect() }
        let group = format!("{GROUP}{}", line.trim_start_matches("Tren "));
        let tours = real::tours(&times, [runs.first(), runs.get(1)], rest - 1.0, &group);
        made.trains = tours.len();
        made.trips = tours.iter().map(|t| t.trips.len()).sum();
        let tours = real::one_run_each(tours);
        if let Some(l) = doc.timetable.lines.iter_mut().find(|l| l.name == line) { l.tours = tours }
        doc.timetable.touch_line(&line);
        let zug = format!("{TRAINS}\\{}_{}.zug", kind.file, ask.cars.clamp(1, 12));
        doc.traffic.groups.push(omsi_map::ailists::AiGroup { name: group, vehicles: vec![omsi_map::ailists::AiVehicleEntry { file: zug, weight: 1.0, ..Default::default() }], ..Default::default() });
        doc.traffic.touch(crate::traffic::File::AiLists);
        Done { timetable: std::mem::take(&mut doc.timetable), traffic: std::mem::take(&mut doc.traffic), had, made }
    }
}

/// The trains a map has had since before, and its lines of buses only the AI drives, leave at the
/// end of each run ([`real::one_run_each`]). How many lines were changed.
pub fn let_them_go(doc: &mut Document) -> usize {
    let old: Vec<String> = doc.timetable.lines.iter().filter(|l| l.tours.iter().any(|t| (t.ai_group.starts_with(GROUP) || !l.user_allowed && t.ai_group.starts_with(crate::ambience::DEPOT)) && t.trips.len() > 1)).map(|l| l.name.clone()).collect();
    for name in &old {
        if let Some(l) = doc.timetable.lines.iter_mut().find(|l| l.name == *name) { l.tours = real::one_run_each(std::mem::take(&mut l.tours)) }
        doc.timetable.touch_line(name);
    }
    old.len()
}

impl Work {
    pub fn is_of(&self, ed: &Editor) -> bool {
        ed.doc.as_ref().is_some_and(|d| d.dir == self.dir)
    }

    /// The map takes them; all of it one step to undo.
    pub fn end(self, ed: &mut Editor, done: Option<Done>) -> Made {
        let label = tr("Trains of the AI", "Trains of the AI");
        let mut made = Made { not: Some(String::new()), ..Default::default() };
        if let (Some(d), Some(doc)) = (done, ed.doc.as_mut()) {
            made = d.made;
            if counts(doc) != d.had {
                made.not = Some(tr("the map's lines were changed meanwhile: do it again", "the map's lines were changed meanwhile: do it again").into());
            } else if made.not.is_none() {
                let before = Snapshot { timetable: Some(std::mem::replace(&mut doc.timetable, d.timetable)), traffic: Some(std::mem::replace(&mut doc.traffic, d.traffic)), ..Default::default() };
                ed.history.push_snapshot(label, before);
            }
        }
        ed.history.merge_since(self.mark, label);
        // (the stops of trains that do not run are of no use)
        if made.not.is_some() { ed.undo(); }
        made
    }
}

/// The trains of a file, for who tries the AI in the editor: each car's file and whether it
/// is turned round.
pub fn cars_of(folders: &[std::path::PathBuf], zug: &str) -> Vec<(String, bool)> {
    folders.iter().map(|r| omsi_cfg::resolve_path(r, zug)).find(|p| omsi_cfg::vfs::exists(p)).and_then(|p| omsi_vehicle::vehicle::Train::load(&p).ok()).map(|t| t.cars).unwrap_or_default()
}


#[cfg(test)]
mod tests;
