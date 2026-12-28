//! A bus corridor through a junction (see [`crate::busway`]): its lanes lead straight on into
//! those beyond, for buses alone, and no car lane leads into them. The cars beside it do not
//! turn across it - on its side of theirs, left where traffic keeps right - unless the ways
//! are chosen by hand. Where the avenue goes on without a corridor its buses join the cars'
//! inner lane, and those of an avenue where one begins come into it from there.

use super::*;
use omsi_map::MapRule;

/// How far from straight on a bus lane may lead (degrees).
const ON: f64 = 50.0;

/// A way as the junction has it: lane in, lane out, blinker, arm in.
type WayOf<'a> = (&'a LaneEnd, &'a LaneEnd, i32, usize);

/// The cars' lanes of an arm coming in (going out), the one next to the corridor first.
fn inner<'a>(lanes: &'a [LaneEnd], arm: usize, incoming: bool, right: bool) -> Vec<&'a LaneEnd> {
    // (from the right as their traffic goes; the corridor lies left of them where `right`)
    let mut v = lanes_conn::lanes_of(lanes, arm, incoming);
    v.retain(|l| !l.bus);
    if right { v.reverse() }
    v
}

/// The bus lanes of an arm coming in (going out), the one next to the corridor's middle first.
fn buses<'a>(lanes: &'a [LaneEnd], arm: usize, incoming: bool, right: bool) -> Vec<&'a LaneEnd> {
    let mut v = lanes_conn::lanes_of(lanes, arm, incoming);
    v.retain(|l| l.bus);
    if right { v.reverse() }
    v
}

/// Whether the corridor lies left of the cars going its way on this arm (they keep right).
fn keeps_right(lanes: &[LaneEnd], arm: usize) -> Option<bool> {
    let of = |incoming: bool| {
        let v = lanes_conn::lanes_of(lanes, arm, incoming);
        let at = v.iter().position(|l| l.bus)?;
        (v.len() > 1).then_some(at > 0)
    };
    of(true).or_else(|| of(false))
}

/// The ways through a junction with a corridor on some of its arms.
pub(super) fn ways(lanes: &[LaneEnd], arm_count: usize, fork: bool) -> Vec<WayOf<'_>> {
    let arms = lanes.iter().map(|l| l.arm).max().map_or(0, |m| m + 1);
    let cars: Vec<&LaneEnd> = lanes.iter().filter(|l| !l.bus).collect();
    let side: Vec<Option<bool>> = (0..arms).map(|i| keeps_right(lanes, i)).collect();
    let right = side.iter().flatten().next().copied().unwrap_or(true);
    let mut out = cars_ways(&cars, arm_count, fork);
    if arm_count > 2 {
        // (across the corridor beside them)
        out.retain(|w| side[w.3].is_none_or(|r| w.2 != if r { 2 } else { 3 }));
    }
    for i in 0..arms {
        // (the lanes buses come in by, that next to the middle first: a station has two)
        let lanes_in = buses(lanes, i, true, right);
        let bus = !lanes_in.is_empty();
        let from = if bus { lanes_in } else { inner(lanes, i, true, right).into_iter().take(1).collect() };
        let Some(first) = from.first().copied() else { continue };
        let turn = |j: usize| lanes.iter().find(|l| l.arm == j && l.kind == 0 && !l.incoming).map(|l| signed_turn(first.flow, l.flow));
        let mut ahead: Vec<(usize, f64)> = (0..arms).filter(|j| *j != i).filter_map(|j| turn(j).map(|t| (j, t))).filter(|t| arm_count == 2 || t.1.abs() < ON).collect();
        ahead.sort_by(|p, q| p.1.abs().total_cmp(&q.1.abs()));
        // (into the corridor beyond, else beside its middle; no cars into either)
        let to = |j: usize| -> Vec<&LaneEnd> {
            let v = buses(lanes, j, false, right);
            if v.is_empty() && bus { inner(lanes, j, false, right).into_iter().take(1).collect() } else { v }
        };
        let on: Vec<(usize, i32)> = match ahead.first() {
            Some((j, _)) => vec![(*j, 0)],
            // (the avenue ends here: they turn off as the cars do)
            None if bus => (0..arms).filter(|j| *j != i).filter_map(|j| turn(j).filter(|t| t.abs() < 150.0).map(|t| (j, blinker_of(t)))).collect(),
            None => Vec::new(),
        };
        for (j, blinker) in on {
            let to = to(j);
            if to.is_empty() {
                continue;
            }
            for k in 0..from.len().max(to.len()) {
                out.push((from[k.min(from.len() - 1)], to[k.min(to.len() - 1)], blinker, i));
            }
        }
    }
    out
}

/// The rules that keep the ways from and into bus lanes (`buses`: where such a lane comes in or
/// goes out) for buses, on the paths they are made of.
pub(super) fn rules_at(buses: &[(DVec2, bool)], recs: &[PathRec], rules: &mut Vec<MapRule>) {
    let near = |p: DVec2, incoming: bool| buses.iter().any(|b| b.1 == incoming && (b.0 - p).length() < 0.05);
    let mut i = 0;
    while i < recs.len() {
        let mut n = i;
        while n + 1 < recs.len() && recs[n + 1].kind == 0 && recs[n + 1].from == recs[i].from && (recs[n + 1].seg.start - recs[n].seg.end()).length() < 0.02 {
            n += 1;
        }
        if recs[i].kind == 0 && recs[i].from.is_some() && (near(recs[i].seg.start, true) || near(recs[n].seg.end(), false)) {
            for k in i..=n {
                rules.extend(crate::road_rules::buses_only(k as i32));
            }
        }
        i = n + 1;
    }
}

pub(super) fn rules(lanes: &[LaneEnd], recs: &[PathRec], rules: &mut Vec<MapRule>) {
    let buses: Vec<(DVec2, bool)> = lanes.iter().filter(|l| l.bus).map(|l| (l.pos.truncate(), l.incoming)).collect();
    if !buses.is_empty() {
        rules_at(&buses, recs, rules);
    }
}

/// Where the light of an arm's bus lane stands: on the kerb between it and the cars.
pub(super) fn light_place(lanes: &[LaneEnd], arm: usize, out: f64) -> Option<DVec2> {
    let car = lanes.iter().find(|l| l.arm == arm && l.kind == 0 && !l.bus && l.incoming)?;
    // (that nearest to the cars)
    let bus = lanes.iter().filter(|l| l.arm == arm && l.bus && l.incoming).min_by(|a, b| (a.pos - car.pos).length().total_cmp(&(b.pos - car.pos).length()))?;
    let d = (car.pos - bus.pos).truncate().normalize_or_zero();
    Some(bus.pos.truncate() + d * 1.95 + roads::dir(out) * 0.4)
}

/// A corridor's end at a plate, its places right of the way out: from where to where its lanes
/// lie, their middle, the row of blocks along each side (its middle, half its width).
#[derive(Debug, Clone, Copy)]
pub(super) struct End {
    lo: f64,
    hi: f64,
    mid: f64,
    /// (at `lo`, at `hi`; whether blocks are there on the road as well)
    rows: [Option<(f64, f64, bool)>; 2],
    /// How wide the strip between the lanes and the cars is there (0: no cars).
    wide: [f64; 2],
    two: bool,
    look: crate::busway::Look,
}

/// How a corridor lies where its road (`file`) meets a plate.
fn end_of(roots: &crate::install::Roots, file: &str, at_end: bool, mirror: bool) -> Option<(Option<End>, crate::busway::Frame, crate::busway::Look)> {
    let m = crate::busway::made(roots, file)?;
    let f = crate::busway::make(roots, &m.of, &m.look, m.left_hand, m.part).ok()?.frame;
    // (a stop in an ordinary road's outer lane: no bus lanes, its island alone)
    if matches!(m.part, crate::busway::Part::Bulge { .. }) { return Some((None, f, crate::busway::Look { edge: crate::busway::Edge::Kerb, ..m.look })) }
    let sg = if at_end != mirror { -1.0 } else { 1.0 };
    let half = m.look.lane.clamp(3.0, 4.5) / 2.0;
    let (first, last) = (f.lanes.first()?.0, f.lanes.last()?.0);
    let (a, b) = (f.left.map_or(first - half, |l| l.1), f.right.map_or(last + half, |r| r.0));
    let two = f.lanes.len() > 1;
    let mid = if two { (first + last) / 2.0 } else { (a + b) / 2.0 };
    // (along an island too, against its kerb)
    let row = |z: Option<(f64, f64)>, inner: f64, out: f64| z.map(|(x0, x1)| match crate::busway::blocks_at(x0, x1) {
        Some((c, w)) => (c * sg, w, true),
        None => ((inner + out * 0.2) * sg, 0.2, false),
    });
    let rows = [row(f.left, a, -1.0), row(f.right, b, 1.0)];
    let wide = [f.left, f.right].map(|z| z.map_or(0.0, |z| z.1 - z.0));
    let e = if sg > 0.0 { End { lo: a, hi: b, mid, rows, wide, two, look: m.look } } else { End { lo: -b, hi: -a, mid: -mid, rows: [rows[1], rows[0]], wide: [wide[1], wide[0]], two, look: m.look } };
    Some((Some(e), f, m.look))
}

/// A corridor's way over a plate, from one of its ends to another: its middle line with the way
/// to its right, how far it reaches left and right of it at both.
pub(super) struct Over {
    line: Vec<(DVec2, DVec2, f64)>,
    left: (f64, f64),
    right: (f64, f64),
    /// The rows of blocks left and right, at both ends.
    rows: [Option<[(f64, f64); 2]>; 2],
    /// The strips between it and the cars, left and right, at both ends.
    strips: [(f64, f64); 2],
}

impl Over {
    /// From end `a` to end `b` along `line` (places with the way to the right of it, the ends'
    /// own roads' middles).
    pub(super) fn new(line: Vec<(DVec2, DVec2)>, a: &End, b: &End) -> Option<Over> {
        let long: f64 = line.windows(2).map(|w| (w[1].0 - w[0].0).length()).sum();
        if long < 0.05 { return None }
        let mut at = 0.0;
        let line: Vec<(DVec2, DVec2, f64)> = (0..line.len()).map(|i| {
            if i > 0 { at += (line[i].0 - line[i - 1].0).length() }
            // (going in at `a` its right is on the left)
            let x = -a.mid + (b.mid + a.mid) * at / long;
            (line[i].0 + line[i].1 * x, line[i].1, at)
        }).collect();
        let row = |p: Option<(f64, f64, bool)>, q: Option<(f64, f64, bool)>| Some([((p?.0 - a.mid).abs(), p?.1), ((q?.0 - b.mid).abs(), q?.1)]);
        Some(Over { line, left: (a.hi - a.mid, b.mid - b.lo), right: (a.mid - a.lo, b.hi - b.mid), rows: [row(a.rows[1], b.rows[0]), row(a.rows[0], b.rows[1])], strips: [(a.wide[1], b.wide[0]), (a.wide[0], b.wide[1])] })
    }

    fn long(&self) -> f64 {
        self.line.last().map_or(0.0, |l| l.2)
    }

    /// The lanes' concrete laid on the plate, under the paint on it.
    fn lay(&self, mesh: &mut Mesh, mat: usize) {
        let long = self.long();
        for w in self.line.windows(2) {
            let ((p, r0, s0), (q, r1, s1)) = (w[0], w[1]);
            let l = s1 - s0;
            if l < 1e-4 { continue }
            let at = |s: f64, e: (f64, f64)| e.0 + (e.1 - e.0) * s / long;
            let (l0, l1, k0, k1) = (at(s0, self.left), at(s1, self.left), at(s0, self.right), at(s1, self.right));
            let from = mesh.verts.len();
            mesh.paint_poly(&[p - r0 * l0, q - r1 * l1, q + r1 * k1, p + r0 * k0], mat);
            let d = (q - p) / (q - p).length().max(1e-9);
            for v in &mut mesh.verts[from..] {
                let at = DVec2::new(v.0[0], v.0[1]);
                let t = ((at - p).dot(d) / l).clamp(0.0, 1.0);
                let (c, r) = (p.lerp(q, t), r0.lerp(r1, t).normalize_or(r0));
                let x = (at - c).dot(r);
                let u = if x < 0.0 { 0.5 + 0.5 * x / (l0 + (l1 - l0) * t) } else { 0.5 + 0.5 * x / (k0 + (k1 - k0) * t) };
                v.2 = [u, (s0 + l * t) / 8.0];
                v.0[2] -= 0.006;
            }
        }
    }

    /// From where to where along it the strip beside it (0 left, 1 right) is wide enough to be
    /// planted.
    fn planted(&self, side: usize) -> Option<(f64, f64)> {
        let ((a, b), long, least) = (self.strips[side], self.long(), planter::LEAST);
        if a.max(b) < least + 0.3 || a.min(b) <= 0.0 { return None }
        let at = if (b - a).abs() < 1e-6 { 0.0 } else { ((least - a) / (b - a)).clamp(0.0, 1.0) * long };
        let r = if a.min(b) >= least { (0.0, long) } else if b > a { (at, long) } else { (0.0, at) };
        (r.1 - r.0 > 3.0).then_some(r)
    }

    fn plant(&self, mesh: &mut Mesh, side: usize, tex_dir: &Path) {
        let (Some((from, to)), long) = (self.planted(side), self.long()) else { return };
        let mut stops: Vec<f64> = self.line.iter().map(|l| l.2).filter(|s| *s > from && *s < to).chain([from, to]).collect();
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        let sg = if side == 0 { -1.0 } else { 1.0 };
        let (e, w) = (if side == 0 { self.left } else { self.right }, self.strips[side]);
        let ribs: Vec<planter::Rib> = stops.into_iter().filter_map(|s| {
            let i = self.line.windows(2).position(|w| s <= w[1].2 + 1e-9)?;
            let (a, b) = (self.line[i], self.line[i + 1]);
            let t = ((s - a.2) / (b.2 - a.2).max(1e-9)).clamp(0.0, 1.0);
            let (k, out) = (s / long, a.1.lerp(b.1, t).normalize_or(a.1) * sg);
            let p = a.0.lerp(b.0, t) + out * (e.0 + (e.1 - e.0) * k);
            Some(planter::Rib { at: s, edge: p.extend(mesh.roadway_z(p)?), out, wide: w.0 + (w.1 - w.0) * k })
        }).collect();
        planter::lay(mesh, &ribs, tex_dir);
    }

    /// The blocks on along it, but for the walk across its middle (`gap`, half its width) and
    /// where it is `planted`.
    fn blocks(&self, mesh: &mut Mesh, mat: usize, gap: Option<f64>, planted: bool) {
        use crate::busway::{BLOCK, BLOCKS};
        let long = self.long();
        for (n, (side, row)) in [(-1.0, self.rows[0]), (1.0, self.rows[1])].into_iter().enumerate() {
            let Some(row) = row else { continue };
            let green = self.planted(n).filter(|_| planted && gap.is_none());
            let at = |s: f64| -> Option<(DVec3, DVec2, f64)> {
                let i = self.line.windows(2).position(|w| s <= w[1].2 + 1e-9)?;
                let (a, b) = (self.line[i], self.line[i + 1]);
                let t = ((s - a.2) / (b.2 - a.2).max(1e-9)).clamp(0.0, 1.0);
                let r = a.1.lerp(b.1, t).normalize_or(a.1);
                let k = s / long;
                let p = a.0.lerp(b.0, t) + r * side * (row[0].0 + (row[1].0 - row[0].0) * k);
                Some((p.extend(mesh.roadway_z(p)?), r, row[0].1 + (row[1].1 - row[0].1) * k))
            };
            let mut stops: Vec<f64> = self.line.iter().map(|l| l.2).collect();
            let half = gap.unwrap_or(0.0);
            if gap.is_some() { stops.extend([long / 2.0 - half, long / 2.0 + half].into_iter().filter(|s| *s > 0.0 && *s < long)) }
            stops.extend(green.iter().flat_map(|g| [g.0, g.1]).filter(|s| *s > 0.0 && *s < long));
            stops.sort_by(f64::total_cmp);
            stops.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            let rings: Vec<(f64, Option<(DVec3, DVec2, f64)>)> = stops.iter().map(|s| (*s, at(*s))).collect();
            for w in rings.windows(2) {
                let ((s0, Some((p, r0, w0))), (s1, Some((q, r1, w1)))) = (w[0], w[1]) else { continue };
                if gap.is_some() && ((s0 + s1) / 2.0 - long / 2.0).abs() < half || green.is_some_and(|g| (g.0..=g.1).contains(&((s0 + s1) / 2.0))) { continue }
                let place = |c: DVec3, r: DVec2, w: f64, k: usize| c + (r * BLOCK[k].0 * w).extend(BLOCK[k].1);
                for k in 0..BLOCK.len() - 1 {
                    let c = [place(p, r0, w0, k), place(q, r1, w1, k), place(q, r1, w1, k + 1), place(p, r0, w0, k + 1)];
                    let u = |k: usize| k as f64 / (BLOCK.len() - 1) as f64;
                    let uv = [[u(k), s0 / BLOCKS], [u(k), s1 / BLOCKS], [u(k + 1), s1 / BLOCKS], [u(k + 1), s0 / BLOCKS]];
                    let m = (BLOCK[k].0 + BLOCK[k + 1].0) / 2.0;
                    let n = (r0 * m).extend(0.35).normalize();
                    mesh.tri([c[0], c[1], c[2]], [uv[0], uv[1], uv[2]], n, mat);
                    mesh.tri([c[0], c[2], c[3]], [uv[0], uv[2], uv[3]], n, mat);
                }
                for (s, o) in [(s0, w[0].1), (s1, w[1].1)] {
                    if gap.is_some() && ((s - long / 2.0).abs() - half).abs() < 1e-3 && let Some((c, r, w)) = o {
                        let back = if s < long / 2.0 { 1.0 } else { -1.0 };
                        nose(mesh, c, r, w, DVec2::new(-r.y, r.x) * back, mat);
                    }
                }
            }
        }
    }
}

/// The end of a row of blocks at `c`, `r` across it, facing `n`.
fn nose(mesh: &mut Mesh, c: DVec3, r: DVec2, w: f64, n: DVec2, mat: usize) {
    use crate::busway::BLOCK;
    let p = |k: usize| c + (r * BLOCK[k].0 * w).extend(BLOCK[k].1);
    let uv = |k: usize| [0.3 + 0.4 * k as f64 / 6.0, 0.05 + BLOCK[k].1 / 6.0];
    for k in 1..BLOCK.len() - 1 {
        mesh.tri([p(0), p(k), p(k + 1)], [uv(0), uv(k), uv(k + 1)], n.extend(0.0), mat);
    }
}

/// A yellow post on its foot at `at`.
fn post(mesh: &mut Mesh, at: DVec3, mat: usize) {
    const RINGS: [(f64, f64, f64); 5] = [(0.105, 0.0, 1.0), (0.095, 0.03, 0.96), (0.045, 0.06, 0.92), (0.040, 0.75, 0.0), (0.0, 0.76, 0.0)];
    let n = 8;
    for w in RINGS.windows(2) {
        for k in 0..n {
            let a = |k: usize| (k as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
            let p = |k: usize, r: (f64, f64, f64)| { let (s, c) = a(k); at + DVec3::new(c * r.0, s * r.0, r.1) };
            let u = |k: usize| k as f64 / n as f64;
            let (s, c) = ((k as f64 + 0.5) / n as f64 * std::f64::consts::TAU).sin_cos();
            let out = DVec3::new(c, s, if w[1].0 < 0.01 { 9.0 } else { 0.2 }).normalize();
            let q = [p(k, w[0]), p(k + 1, w[0]), p(k + 1, w[1]), p(k, w[1])];
            let uv = [[u(k), w[0].2], [u(k + 1), w[0].2], [u(k + 1), w[1].2], [u(k), w[1].2]];
            mesh.tri([q[0], q[1], q[2]], [uv[0], uv[1], uv[2]], out, mat);
            mesh.tri([q[0], q[2], q[3]], [uv[0], uv[2], uv[3]], out, mat);
        }
    }
}

/// A place over the plate from arm `a` to arm `b`: its middle line, the way to its right.
fn between(a: &ArmGeo, b: &ArmGeo) -> Option<Vec<(DVec2, DVec2)>> {
    let (p, q) = (a.end.truncate(), b.end.truncate());
    let segs = roads::biarc(p, roads::norm_deg(a.out + 180.0), q, roads::norm_deg(b.out)).or_else(|| roads::straight(p, q).map(|s| vec![s]))?;
    let mut line = vec![(p, -roads::right(a.out))];
    for s in &segs {
        let n = (s.length / 1.5).ceil().max(1.0) as usize;
        line.extend((1..=n).map(|i| { let t = s.length * i as f64 / n as f64; (s.point(t), roads::right(s.heading_at(t))) }));
    }
    Some(line)
}

/// What a corridor has on a plate: its lanes over it, the ends of its kerbs, blocks and islands
/// closed where the roads meet it, its posts (`arms`: the roads they are, whether each ends there
/// or begins; `led`: the lines two of them are joined along, where they are known; `walk`: a
/// crossing piece has a walk across its middle, `bare`: nothing stands on it).
pub(super) fn furnish(mesh: &mut Mesh, roots: &crate::install::Roots, tex_dir: &Path, arms: &[(&ArmGeo, &str, bool, bool)], led: Option<Vec<(usize, usize, Vec<(DVec2, DVec2)>)>>, walk: bool, bare: bool) {
    use crate::busway::{self, Edge};
    use crate::surfaces::keep;
    let ends: Vec<Option<(Option<End>, busway::Frame, busway::Look)>> = arms.iter().map(|(_, file, at_end, mirror)| end_of(roots, file, *at_end, *mirror)).collect();
    if ends.iter().all(|e| e.is_none()) || keep(tex_dir, "om_kerb.png", || crate::surfaces::kerbstone(12)).is_err() {
        return;
    }
    let lanes: Vec<Option<End>> = ends.iter().map(|e| e.as_ref()?.0).collect();
    let mat = |mesh: &mut Mesh, name: &str, make: &dyn Fn() -> image::RgbaImage| { let _ = keep(tex_dir, name, make); mesh.material(Some(tex_dir.join(name))) };
    let joint = arms.len() == 2;
    // the lanes over it
    let led = led.unwrap_or_else(|| {
        let mut out: Vec<(usize, usize, Vec<(DVec2, DVec2)>)> = Vec::new();
        for i in 0..arms.len() {
            let on = |j: usize| roads::signed_deg(arms[i].0.out - arms[j].0.out - 180.0).abs();
            let Some(j) = (0..arms.len()).filter(|j| *j != i && lanes[i].is_some() && lanes[*j].is_some() && on(*j) < ON).min_by(|a, b| on(*a).total_cmp(&on(*b))) else { continue };
            if i < j && !out.iter().any(|o| o.0 == i || o.1 == i || o.0 == j || o.1 == j) && let Some(l) = between(arms[i].0, arms[j].0) { out.push((i, j, l)) }
        }
        out
    });
    let mut through = vec![false; arms.len()];
    for (i, j, line) in led {
        let (Some(a), Some(b)) = (&lanes[i], &lanes[j]) else { continue };
        if !(a.look.across && b.look.across) { continue }
        let Some(over) = Over::new(line, a, b) else { continue };
        let two = a.two && b.two;
        let name = match (two, joint) { (true, false) => "om_busway_cruce.png", (false, false) => "om_busway_cruce1.png", (true, true) => "om_busway_sigue.png", (false, true) => "om_busway_sigue1.png" };
        let m = mat(mesh, name, &|| busway::crossing_picture(two, joint));
        over.lay(mesh, m);
        if joint && !bare && a.look.edge == Edge::Blocks && b.look.edge == Edge::Blocks {
            let m = mat(mesh, "om_busway_blocks.png", &busway::yellow_blocks);
            let plants = a.look.plants && b.look.plants && !walk;
            over.blocks(mesh, m, walk.then_some(2.3), plants);
            if plants { (0..2).for_each(|n| over.plant(mesh, n, tex_dir)) }
            (through[i], through[j]) = (true, true);
        }
    }
    // what ends at it
    for (n, (g, ..)) in arms.iter().enumerate() {
        let Some((_, f, look)) = &ends[n] else { continue };
        let (at_end, mirror) = (arms[n].2, arms[n].3);
        let kerb = mat(mesh, "om_kerb.png", &|| crate::surfaces::kerbstone(12));
        let sg = if at_end != mirror { -1.0 } else { 1.0 };
        let (r, d) = (roads::right(g.out), roads::dir(g.out));
        // (where the buses stop: a white line across their lane)
        if !joint && look.across && let Some(e) = &lanes[n] {
            let white = mat(mesh, "om_zebra_white.png", &|| image::RgbaImage::from_pixel(8, 8, image::Rgba([235, 235, 230, 255])));
            let half = look.lane.clamp(3.0, 4.5) / 2.0;
            for (x, dir) in &f.lanes {
                if ((*dir == 0) != mirror) != at_end { continue }
                let x = x * sg;
                // (its own lane beside a platform too)
                let (a, b) = if x > e.mid { (x - half, e.hi.max(x + half)) } else { (e.lo.min(x - half), x + half) };
                let c = g.end.truncate() - d * 0.22;
                mesh.paint_strip(c + r * (a + 0.02), c + r * (b - 0.02), 0.3, white);
            }
        }
        for (zone, outer) in [(f.left, true), (f.middle, false), (f.right, true)] {
            let Some((a, b)) = zone else { continue };
            let p = |x: f64, z: f64| (g.end.truncate() + r * (x * sg)).extend(g.end.z + f.road + z);
            if let (true, Edge::Blocks, Some((c, w))) = (outer, look.edge, busway::blocks_at(a, b)) {
                let m = mat(mesh, "om_busway_blocks.png", &busway::yellow_blocks);
                nose(mesh, p(c, 0.0), r, w, -d, m);
                if look.posts && !through[n] {
                    let m = mat(mesh, "om_hito.png", &busway::post_picture);
                    post(mesh, p(c, 0.115) + (d * 0.35).extend(0.0), m);
                }
                continue;
            }
            let (lo, hi) = (-0.05, busway::KERB_HIGH);
            let n = -d.extend(0.0);
            let u = (b - a) / 2.0;
            mesh.tri([p(a, lo), p(b, lo), p(b, hi)], [[0.0, 0.0], [0.0, u], [0.4, u]], n, kerb);
            mesh.tri([p(a, lo), p(b, hi), p(a, hi)], [[0.0, 0.0], [0.4, u], [0.4, 0.0]], n, kerb);
        }
    }
}
