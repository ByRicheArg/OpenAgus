//! Where the bus lines run and where they stop, from the official open data of 2024 (Buenos
//! Aires and its outskirts, La Plata, Junín, Paraná, Bariloche): the lines OpenStreetMap lacks, and the stops along any track (see [`crate::ui_trace`]). The file is
//! made by `tools/horarios/recorridos.py`.

use std::sync::OnceLock;

use crate::route_check::Found;
use crate::trace::{Stop, Trace};

/// A branch of a line, one way.
#[derive(Debug, Clone, Default)]
pub struct Way {
    /// The town whose line it is (none: the nation's or the province's).
    pub city: String,
    pub line: String,
    pub branch: String,
    pub company: String,
    pub from: String,
    pub to: String,
    pub path: Vec<(f64, f64)>,
    /// Its stops, in their order, by their place in [`Known::stops`].
    pub stops: Vec<u32>,
    /// South, west, north, east.
    pub bounds: [f64; 4],
}

#[derive(Debug, Default)]
pub struct Known {
    pub stops: Vec<Stop>,
    pub ways: Vec<Way>,
}

/// An encoded polyline, five decimals.
fn decoded(s: &str) -> Vec<(f64, f64)> {
    let (mut out, mut at, mut k) = (Vec::new(), [0i64; 2], 0);
    let (mut n, mut shift) = (0i64, 0);
    for b in s.bytes() {
        let b = b as i64 - 63;
        n |= (b & 31) << shift;
        shift += 5;
        if b >= 32 && shift < 50 {
            continue;
        }
        at[k] += if n & 1 == 1 { !(n >> 1) } else { n >> 1 };
        (n, shift) = (0, 0);
        k = 1 - k;
        if k == 0 {
            out.push((at[0] as f64 / 1e5, at[1] as f64 / 1e5));
        }
    }
    out
}

pub fn known() -> &'static Known {
    static ALL: OnceLock<Known> = OnceLock::new();
    ALL.get_or_init(|| {
        use std::io::Read;
        let mut text = String::new();
        if let Err(e) = flate2::read::GzDecoder::new(&include_bytes!("bus_routes.tsv.gz")[..]).read_to_string(&mut text) {
            log::warn!("the lines' routes: {e}");
        }
        let mut out = Known::default();
        for row in text.lines() {
            if let Some((name, at)) = row.strip_prefix('@').and_then(|r| r.split_once('\t')) {
                out.stops.push(Stop { name: name.into(), at: decoded(at).first().copied().unwrap_or_default() });
                continue;
            }
            let c: Vec<&str> = row.split('\t').collect();
            let [city, line, branch, company, from, to, path, stops] = c[..] else { continue };
            let path = decoded(path);
            let bounds = path.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
            let stops = stops.split(' ').filter_map(|s| {
                let (a, b) = s.split_once('-').unwrap_or((s, s));
                Some(a.parse::<u32>().ok()?..=b.parse::<u32>().ok()?)
            }).flatten().filter(|i| (*i as usize) < out.stops.len()).collect();
            out.ways.push(Way { city: city.into(), line: line.into(), branch: branch.into(), company: company.into(), from: from.into(), to: to.into(), path, stops, bounds });
        }
        out
    })
}

fn meets(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Metres east and north, near `la`.
fn flat(p: (f64, f64), la: f64) -> (f64, f64) {
    (p.1 * 111_320.0 * la.to_radians().cos(), p.0 * 110_570.0)
}

impl Way {
    /// `Línea 580 (Quilmes) - Ramal A: La Guarda 1400 → Casares 4899`, as the others' are.
    pub fn name(&self) -> String {
        let city = if self.city.is_empty() { String::new() } else { format!(" ({})", self.city) };
        let branch = if self.branch.is_empty() { String::new() } else { format!(" - Ramal {}", self.branch) };
        format!("Línea {}{city}{branch}: {} → {}", self.line, self.from, self.to)
    }

    /// A track of the person's own as a line's way, with the stops known along it.
    pub fn of_track(t: &Trace) -> Option<(Way, Vec<Stop>)> {
        if t.points.len() < 2 { return None }
        let stops = along(t).1;
        let number = crate::bus_lines::number(&t.name, "");
        let line = if number.is_empty() { t.name.trim().chars().take(24).collect() } else { number };
        let end = |s: Option<&Stop>| s.map(|s| s.name.clone()).unwrap_or_default();
        let b = t.points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        Some((Way { line, from: end(stops.first()), to: end(stops.last()), path: t.points.clone(), bounds: b, ..Default::default() }, stops))
    }

    pub fn trace(&self) -> Trace {
        let all = &known().stops;
        Trace { name: self.name(), points: self.path.clone(), shown: true, stops: self.stops.iter().map(|i| all[*i as usize].clone()).collect() }
    }

    /// Whether it runs through one of these boxes.
    pub fn through(&self, boxes: &[[f64; 4]]) -> bool {
        boxes.iter().filter(|b| meets(b, &self.bounds)).any(|b| {
            self.path.windows(2).any(|w| {
                let (p, q) = (w[0], w[1]);
                let n = (((q.0 - p.0).abs() + (q.1 - p.1).abs()) / 0.0005).ceil().max(1.0) as usize;
                (0..=n).map(|i| i as f64 / n as f64).map(|t| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)).any(|(la, lo)| (b[0]..=b[2]).contains(&la) && (b[1]..=b[3]).contains(&lo))
            })
        })
    }
}

/// What the official data has of a line, as [`crate::route_check::look_for`] tells it.
/// `typed`: its number, and its branch if one is wanted.
pub fn look_for(typed: &str, b: [f64; 4]) -> Found {
    let typed = crate::bus_lines::plain(typed);
    let mut words = typed.split_whitespace().filter(|w| *w != "linea" && *w != "ramal");
    let Some(line) = words.next() else { return Found::Nowhere };
    let more: Vec<&str> = words.collect();
    let of: Vec<&Way> = known().ways.iter().filter(|w| crate::bus_lines::plain(&w.line) == line).filter(|w| {
        let own = crate::bus_lines::plain(&format!("{} {}", w.branch, w.city));
        more.iter().all(|m| own.split_whitespace().any(|o| o == *m))
    }).collect();
    let here: Vec<Trace> = of.iter().filter(|w| w.through(&[b])).map(|w| w.trace()).collect();
    if !here.is_empty() {
        return Found::Here(here);
    }
    let (la, lo) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let m = flat((la, lo), la);
    let km = |w: &Way| w.path.iter().map(|p| { let p = flat(*p, la); (p.0 - m.0).hypot(p.1 - m.1) / 1000.0 }).fold(f64::MAX, f64::min);
    // (no further than OpenStreetMap is looked through: a 501 of another end of the country is no answer)
    let off: Vec<(&Way, f64)> = of.into_iter().map(|w| (w, km(w))).filter(|(_, k)| *k < 75.0).collect();
    let near = off.iter().map(|(_, k)| *k).fold(f64::MAX, f64::min);
    if off.is_empty() { Found::Nowhere } else { Found::Off(off.iter().map(|(w, _)| w.trace()).collect(), near) }
}

/// OpenStreetMap's answer, or the official data's where it has nothing through the map.
pub fn or_official(line: &str, b: [f64; 4], osm: Result<Found, String>) -> Result<Found, String> {
    match osm {
        Ok(Found::Here(t)) => Ok(Found::Here(t)),
        osm => match (look_for(line, b), osm) {
            (Found::Here(t), _) => Ok(Found::Here(t)),
            (_, Ok(Found::Off(t, km))) => Ok(Found::Off(t, km)),
            (Found::Nowhere, osm) => osm,
            (off, _) => Ok(off),
        },
    }
}

/// Whose the stops along a track are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// The line's own.
    Line,
    /// Of any line, along the same streets and on the side its buses go.
    Street,
}

/// Where a stop lies by a track: how far off, on which side (right: positive), how far along;
/// the nearest, and the nearest where it lies on the right.
struct By {
    off: f64,
    along: f64,
    right: Option<(f64, f64)>,
}

/// The stops along a track: its line's own where they are known, else those of every line on
/// its streets.
pub fn along(t: &Trace) -> (Whose, Vec<Stop>) {
    if t.points.len() < 2 {
        return (Whose::Street, Vec::new());
    }
    let all = known();
    let la = t.points[t.points.len() / 2].0;
    let pts: Vec<(f64, f64)> = t.points.iter().map(|p| flat(*p, la)).collect();
    let b = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let mut gone = vec![0.0];
    for w in pts.windows(2) {
        gone.push(gone[gone.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    const NEAR: f64 = 45.0;
    let by = |at: (f64, f64)| -> Option<By> {
        let p = flat(at, la);
        if p.0 < b[0] - NEAR || p.0 > b[2] + NEAR || p.1 < b[1] - NEAR || p.1 > b[3] + NEAR {
            return None;
        }
        let mut out = By { off: NEAR, along: -1.0, right: None };
        for (i, w) in pts.windows(2).enumerate() {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let l = dx * dx + dy * dy;
            if l < 0.01 {
                continue;
            }
            let (x, y) = (p.0 - w[0].0, p.1 - w[0].1);
            let k = ((x * dx + y * dy) / l).clamp(0.0, 1.0);
            let off = (x - dx * k).hypot(y - dy * k);
            let s = gone[i] + l.sqrt() * k;
            if off < out.off {
                (out.off, out.along) = (off, s);
            }
            // (a hair to the left: tracks lie down the middle of the street, not to the metre)
            if (y * dx - x * dy) / l.sqrt() < 2.0 && off < out.right.map_or(NEAR, |r| r.0) {
                out.right = Some((off, s));
            }
        }
        (out.along >= 0.0).then_some(out)
    };
    if t.stops.iter().any(|s| !s.name.is_empty()) {
        return (Whose::Line, t.stops.clone());
    }
    // the line's own: the branch most of whose stops the track passes, in their order
    let passed = |stops: Vec<&Stop>| -> Option<(usize, Vec<Stop>)> {
        let mine: Vec<(f64, &Stop)> = stops.iter().filter_map(|s| by(s.at).map(|b| (b.along, *s))).collect();
        let on = mine.windows(2).filter(|w| w[1].0 > w[0].0).count();
        (mine.len() >= 3 && on * 10 >= (mine.len() - 1) * 7).then(|| (on, mine.into_iter().map(|m| m.1.clone()).collect()))
    };
    let line = crate::bus_lines::plain(&crate::bus_lines::number(&t.name, ""));
    let own = all.ways.iter().filter(|w| !line.is_empty() && crate::bus_lines::plain(&w.line) == line);
    let best = own.filter_map(|w| passed(w.stops.iter().map(|i| &all.stops[*i as usize]).collect())).max_by_key(|b| b.0);
    if let Some((_, s)) = best.or_else(|| passed(t.stops.iter().collect())) {
        return (Whose::Line, s);
    }
    let mut near: Vec<(f64, &Stop)> = all.stops.iter().filter_map(|s| by(s.at)?.right.filter(|r| r.0 < 22.0).map(|r| (r.1, s))).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut last = f64::MIN;
    near.retain(|(s, _)| if s - last > 40.0 { last = *s; true } else { false });
    (Whose::Street, near.into_iter().map(|n| n.1.clone()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORON: [f64; 4] = [-34.72, -58.66, -34.62, -58.56];
    const BURZACO: [f64; 4] = [-34.90, -58.45, -34.70, -58.20];

    #[test]
    fn every_line_has_where_it_runs_and_stops() {
        let k = known();
        assert!(k.ways.len() > 2100 && k.stops.len() > 40_000, "{} {}", k.ways.len(), k.stops.len());
        assert!(k.stops.iter().all(|s| (-42.0..-31.0).contains(&s.at.0) && (-72.0..-57.0).contains(&s.at.1) && !s.name.is_empty()));
        let mut far = 0;
        for w in &k.ways {
            assert!(w.path.len() >= 2 && !w.stops.is_empty() && !w.line.is_empty(), "{}", w.name());
            // (its stops lie by its way)
            let (_, s) = along(&Trace { name: "x".into(), ..w.trace() });
            assert_eq!(s.len(), w.stops.len());
            let near = w.stops.iter().step_by(7).filter(|i| { let p = k.stops[**i as usize].at; p.0 > w.bounds[0] - 0.003 && p.0 < w.bounds[2] + 0.003 && p.1 > w.bounds[1] - 0.003 && p.1 < w.bounds[3] + 0.003 }).count();
            far += (near < w.stops.iter().step_by(7).count()) as usize;
        }
        assert!(far * 50 < k.ways.len(), "{far}");
    }

    #[test]
    fn the_lines_openstreetmap_lacks_are_found() {
        for (line, company) in [("257", "Villa Nueva"), ("354", "Este"), ("580", "Villa Nueva")] {
            let Found::Here(t) = look_for(line, BURZACO) else { panic!("{line}") };
            assert!(!t.is_empty() && t.iter().all(|t| t.name.starts_with(&format!("Línea {line}")) && t.stops.len() > 10), "{line}");
            assert!(known().ways.iter().any(|w| w.line == line && w.company.contains(company)));
        }
        let Found::Off(_, km) = look_for("354", MORON) else { panic!() };
        assert!((10.0..45.0).contains(&km), "{km}");
        assert!(matches!(look_for("9999", MORON), Found::Nowhere));
        let Found::Here(b) = look_for("257 B", BURZACO) else { panic!() };
        assert!(b.iter().all(|t| t.name.contains("Ramal B")));
        // OpenStreetMap's own first; a server that is busy is no reason to go without
        let osm = Trace { name: "Línea 354".into(), points: vec![(0.0, 0.0); 2], shown: true, ..Default::default() };
        assert!(matches!(or_official("354", BURZACO, Ok(Found::Here(vec![osm]))), Ok(Found::Here(t)) if t.len() == 1 && t[0].stops.is_empty()));
        assert!(matches!(or_official("354", BURZACO, Err("busy".into())), Ok(Found::Here(t)) if t.len() >= 2));
        assert!(matches!(or_official("9999", BURZACO, Err("busy".into())), Err(_)));
        assert!(matches!(or_official("9999", BURZACO, Ok(Found::Nowhere)), Ok(Found::Nowhere)));
    }

    #[test]
    fn a_track_has_the_stops_of_its_line_or_of_its_streets() {
        let Found::Here(t) = look_for("236", MORON) else { panic!() };
        let whole = &t[0];
        // drawn elsewhere, its number in its name: its own, named
        let track = Trace { stops: Vec::new(), ..whole.clone() };
        let (whose, s) = along(&track);
        assert_eq!(whose, Whose::Line);
        assert!(s.len() * 10 >= whole.stops.len() * 8 && s.iter().all(|s| !s.name.is_empty()), "{} of {}", s.len(), whole.stops.len());
        // the way back has the others, over the street
        let mut back = track.clone();
        back.points.reverse();
        let (_, b) = along(&back);
        assert!(b.len() > 10 && b.iter().filter(|x| s.contains(x)).count() * 2 < b.len(), "{} {}", b.len(), b.iter().filter(|x| s.contains(x)).count());
        // recorded on a phone, with no line to it: those of its streets
        let (whose, any) = along(&Trace { name: "grabado".into(), ..track });
        assert_eq!(whose, Whose::Street);
        let same = s.iter().filter(|x| any.iter().any(|y| { let (p, q) = (flat(x.at, x.at.0), flat(y.at, x.at.0)); (p.0 - q.0).hypot(p.1 - q.1) < 60.0 })).count();
        println!("STOPS own {} street {} same {same}", s.len(), any.len());
        assert!(same * 10 >= s.len() * 7);
        // nowhere known: none
        assert!(along(&Trace { name: "x".into(), points: vec![(10.0, 10.0), (10.1, 10.0)], ..Default::default() }).1.is_empty());
    }
}
