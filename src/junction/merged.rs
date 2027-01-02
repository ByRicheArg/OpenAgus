//! A junction of several meetings close together, made whole: a roundabout with streets running
//! in alongside, a road splitting and joining again. Its surface is the roads themselves as
//! they were drawn, run together, their kerbs rounded into each other; its lanes follow them.
//! The roads are kept in its `.sco`, so it can be taken apart and made again when one is added.

use super::*;

const ROAD_TAG: &str = "openMapper road:";
/// The same, for a junction of arms: the roads as they ran through it before it was made.
const DRAWN_TAG: &str = "openMapper drawn:";
/// The mesh's grid (m), and how widely kerbs that meet are rounded (m).
const CELL: f64 = 0.7;
const ROUND: f64 = 5.0;

/// A stretch of road inside the junction.
#[derive(Debug, Clone)]
pub struct Line {
    pub file: String,
    pub mirror: bool,
    pub segs: Vec<Seg>,
    /// Its height at its start and end.
    pub z: (f64, f64),
    /// The roads that go on from its start and end (none: it ends on another of the lines).
    pub arms: [Option<Arm>; 2],
    /// It had one there (as read from the file, where the roads themselves are not known).
    pub open: [bool; 2],
    /// The corners moved by hand at its start and end: the right one and the left one, as seen
    /// looking out from the junction.
    pub pulls: [[Shift; 2]; 2],
    /// Its median runs on through the junction (see [`median`](super::median)).
    pub median: bool,
    /// The junction's street corners cut off (see [`chamfer`](super::chamfer)): alike in all its
    /// roads.
    pub chamfer: f64,
    /// The turning lane before the junction at its start and end (its taper and storage, m): the
    /// line's last stretch there, straight, is the lane's.
    pub turns: [Option<(f64, f64)>; 2],
}

struct Band {
    /// (point, heading, distance along)
    pts: Vec<(DVec2, f64, f64)>,
    len: f64,
    z: (f64, f64),
    left: f64,
    right: f64,
    geo: ArmGeo,
    open: [bool; 2],
    pulls: [[Shift; 2]; 2],
    /// How much wider the road that goes on from its start and end is there (left, right of the
    /// line): another type may have been laid on it since.
    more: [(f64, f64); 2],
    /// Where it ends on another road: a point there, and the way to that road's far side.
    behind: [Option<(DVec2, DVec2)>; 2],
    /// Where it comes apart into others at its start and end: how far on its roadway runs, left
    /// and right of the line, until theirs is as wide.
    on: [[RunOn; 2]; 2],
}

/// How a roadway runs on past the place where it comes apart: so far (m), and how much narrower
/// it is by then.
#[derive(Clone, Copy, Default)]
struct RunOn {
    far: f64,
    less: f64,
}

impl Band {
    /// The nearest place on the line: (distance to the roadway's edge, less inside; along;
    /// past an end that is not open, how far; to the right of the line).
    fn at(&self, p: DVec2) -> (f64, f64, bool) {
        let mut best = (f64::MAX, 0.0, 0.0, 0.0);
        let n = self.pts.len();
        for i in 0..n - 1 {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let d = b.0 - a.0;
            let l2 = d.length_squared().max(1e-12);
            let raw = (p - a.0).dot(d) / l2;
            let t = raw.clamp(0.0, 1.0);
            let q = a.0 + d * t;
            let dist = (p - q).length();
            if dist < best.0 {
                let past = if i == 0 && raw < 0.0 { -raw * l2.sqrt() } else if i == n - 2 && raw > 1.0 { (raw - 1.0) * l2.sqrt() } else { 0.0 };
                let side = d.perp_dot(p - a.0) / l2.sqrt();
                best = (dist, a.2 + (b.2 - a.2) * t, past, -side);
            }
        }
        let (_, s, past, x) = best;
        // (a road ending on another is gone beyond that road's middle: its end's corner would
        // stick out on the far side)
        let fade: f64 = self.behind.iter().flatten().map(|(q, n)| ROUND * ((p - *q).dot(*n) * 0.5).clamp(0.0, 1.0)).sum();
        let edge = fade - self.widened(s, x >= 0.0) + if x >= 0.0 { x - self.right } else { -x - self.left };
        // (an open end is cut off square by the mesh; for the kerbs' shape the road goes on)
        let open = if s < self.len * 0.5 { self.open[0] } else { self.open[1] };
        let on = self.on[usize::from(s >= self.len * 0.5)][usize::from(x >= 0.0)];
        if past > 0.0 && !open && on.far > 0.0 {
            let t = (past / on.far).min(1.0);
            let edge = edge + on.less * t * t * (3.0 - 2.0 * t);
            return (if past > on.far { edge.max(past - on.far) } else { edge }, s, x >= 0.0);
        }
        (if past > 0.0 && (!open || past > 8.0) { edge.max(past) } else { edge }, s, x >= 0.0)
    }

    /// How much wider a corner moved by hand makes it on that side: out to where the corner was
    /// put, and back again.
    fn widened(&self, s: f64, right: bool) -> f64 {
        let part = |d: f64, by: Shift| {
            let l = by.along.max(1.0);
            let t = if d < l { d / l } else { 2.0 - d / l }.clamp(0.0, 1.0);
            by.across * t * t * (3.0 - 2.0 * t)
        };
        // (looking out from its start, the line's right is on the left)
        let ease = |d: f64, by: (f64, f64)| { let t = (1.0 - d / 14.0).clamp(0.0, 1.0); (if right { by.1 } else { by.0 }) * t * t * (3.0 - 2.0 * t) };
        ease(s, self.more[0]) + ease(self.len - s, self.more[1]) + part(s, self.pulls[0][usize::from(right)]) + part(self.len - s, self.pulls[1][usize::from(!right)])
    }

    fn height(&self, s: f64) -> f64 {
        self.z.0 + (self.z.1 - self.z.0) * (s / self.len.max(0.01))
    }
}

pub(super) fn station(segs: &[Seg], s: f64) -> (DVec2, f64) {
    let mut left = s.max(0.0);
    for (i, g) in segs.iter().enumerate() {
        if left <= g.length || i + 1 == segs.len() {
            let t = left.min(g.length);
            return (g.point(t), g.heading_at(t));
        }
        left -= g.length;
    }
    (DVec2::ZERO, 0.0)
}

/// The stretch of a line from `a` to `b` along it (`a` after `b`: driven the other way), `x`
/// metres right of the way driven.
fn stretch(segs: &[Seg], a: f64, b: f64, x: f64) -> Vec<Seg> {
    let (lo, hi) = (a.min(b), a.max(b));
    let mut out = Vec::new();
    let mut at = 0.0;
    for g in segs {
        let (l, h) = ((lo - at).max(0.0), (hi - at).min(g.length));
        if h - l > 0.02 {
            out.push(g.piece(l, h));
        }
        at += g.length;
    }
    if b < a {
        out = out.iter().rev().map(roads::reverse).collect();
    }
    out.iter()
        .map(|g| {
            let start = g.start + roads::right(g.heading) * x;
            let r = g.radius - x;
            if g.radius == 0.0 || r.signum() != g.radius.signum() || r.abs() < 0.5 { Seg { start, ..*g } } else { Seg { start, radius: r, length: g.length * r / g.radius, ..*g } }
        })
        .collect()
}

/// A line `x` metres right of this one, all the way.
pub(super) fn beside(segs: &[Seg], x: f64) -> Vec<Seg> {
    stretch(segs, 0.0, roads::total_length(segs), x)
}

/// A lane of a line: its place right of the line, its height, which way it runs (along: +1).
#[derive(Clone, Copy)]
struct Lane {
    x: f64,
    z: f64,
    way: f64,
    width: f64,
    bus: bool,
}

/// Where two lines meet: the lines and how far along each.
type Meeting = [(usize, f64); 2];

fn meetings(bands: &[Band]) -> Vec<Meeting> {
    let mut out: Vec<Meeting> = Vec::new();
    let poly: Vec<Vec<(DVec2, f64)>> = bands.iter().map(|b| b.pts.iter().map(|p| (p.0, p.2)).collect()).collect();
    let add = |out: &mut Vec<Meeting>, m: Meeting| {
        if !out.iter().any(|o| o[0].0 == m[0].0 && o[1].0 == m[1].0 && (o[0].1 - m[0].1).abs() < 4.0 && (o[1].1 - m[1].1).abs() < 4.0) {
            out.push(m);
        }
    };
    for i in 0..bands.len() {
        for j in i + 1..bands.len() {
            for (_, a, b) in crossings(&poly[i], &poly[j]) {
                add(&mut out, [(i, a), (j, b)]);
            }
            for (k, l) in [(i, j), (j, i)] {
                for e in 0..2 {
                    if bands[k].open[e] {
                        continue;
                    }
                    let s = if e == 0 { 0.0 } else { bands[k].len };
                    let p = if e == 0 { bands[k].pts[0].0 } else { bands[k].pts[bands[k].pts.len() - 1].0 };
                    let near = bands[l].pts.windows(2).map(|w| { let d = w[1].0 - w[0].0; let t = ((p - w[0].0).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0); ((p - w[0].0 - d * t).length(), w[0].2 + (w[1].2 - w[0].2) * t) }).min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((d, t)) = near.filter(|n| n.0 < 3.0) {
                        let _ = d;
                        let m = if k < l { [(k, s), (l, t)] } else { [(l, t), (k, s)] };
                        add(&mut out, m);
                    }
                }
            }
        }
    }
    out
}

/// The street corners between the lines where they meet, cut off with legs of `leg`.
fn corner_cuts(bands: &[Band], leg: f64) -> Vec<super::chamfer::Cut> {
    let mut out: Vec<super::chamfer::Cut> = Vec::new();
    if leg <= 0.0 {
        return out;
    }
    let reach = |v: &[SideProfile]| v.iter().flat_map(|p| p.points.iter()).map(|q| q.0).fold(0.0, f64::max);
    for m in meetings(bands) {
        // (the ways out of the meeting: a point on it, the heading, how far the plots begin to
        // its right and to its left as seen going out)
        let mut arms: Vec<(DVec2, f64, f64, f64)> = Vec::new();
        for (l, s) in m {
            let b = &bands[l];
            let (r, f) = (b.right + reach(&b.geo.right), b.left + reach(&b.geo.left));
            if reach(&b.geo.right).min(reach(&b.geo.left)) < 0.8 {
                continue;
            }
            for (ahead, on) in [(true, b.len - s > 4.0), (false, s > 4.0)] {
                if on {
                    let t = if ahead { (s + 6.0).min(b.len) } else { (s - 6.0).max(0.0) };
                    let i = b.pts.iter().enumerate().min_by(|x, y| (x.1.2 - t).abs().total_cmp(&(y.1.2 - t).abs())).map(|x| x.0).unwrap_or(0);
                    let (p, h, _) = b.pts[i];
                    arms.push(if ahead { (p, h, r, f) } else { (p, h + 180.0, f, r) });
                }
            }
        }
        for i in 0..arms.len() {
            // (the next way out turning left from this one)
            let next = (0..arms.len()).filter(|j| *j != i).map(|j| (j, (arms[i].1 - arms[j].1).rem_euclid(360.0))).min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((j, _)) = next.filter(|n| n.1 < 140.0) else { continue };
            let (a, b) = (arms[i], arms[j]);
            let edge = |x: (DVec2, f64, f64, f64), side: f64| (x.0 + roads::right(x.1) * side, roads::dir(x.1));
            if let Some(k) = super::chamfer::Cut::between(edge(a, -a.3), edge(b, b.2), leg) {
                if !out.iter().any(|o| (o.at - k.at).length() < 1.0) {
                    out.push(k);
                }
            }
        }
    }
    out
}

/// The ways through: from every road coming in to every road going out, along the lines.
fn ways_along(lines: &[Line], bands: &[Band], lanes: &[Vec<Lane>], ends: &[(usize, usize)], base: f64, medians: &[Option<super::median::Median>], turning: &[Option<&super::turn_lane::Approach>], light: &dyn Fn(usize, usize) -> Option<usize>) -> (Vec<PathRec>, Vec<super::lanes_conn::Way>) {
    let meets = meetings(bands);
    #[cfg(test)]
    if std::env::var_os("OA_WAYS").is_some() { println!("      MEETS {:?} drives {:?}", meets.iter().map(|m| m.map(|x| (x.0, (x.1 * 10.0).round() / 10.0))).collect::<Vec<_>>(), lanes.iter().map(|l| l.iter().map(|q| (q.way, q.x, q.bus)).collect::<Vec<_>>()).collect::<Vec<_>>()) }
    let drives = |l: usize, way: f64| lanes[l].iter().any(|q| q.way == way);
    // (a road whose median runs on is met from its own side only, and left to it, and no road
    // goes on past it)
    let past = |l: usize, s: f64, w: f64| meets.iter().flat_map(|m| [(m[0], m[1]), (m[1], m[0])]).filter(|(me, other)| me.0 == l && medians[other.0].is_some() && (me.1 - s) * w > 0.5).map(|(me, _)| (me.1 - s) * w).fold(f64::MAX, f64::min);
    // (the side the lanes driven that way lie on, right of the line, and whether `d` points there)
    let own_side = |l: usize, s: f64, w: f64, d: DVec2, leaving: bool| {
        if medians[l].is_none() {
            // (nor off a road across its bus corridor)
            let (cars, bus) = (lanes[l].iter().filter(|q| q.way == w && !q.bus).map(|q| q.x).next(), lanes[l].iter().filter(|q| q.way == w && q.bus).map(|q| q.x).next());
            let (true, Some(cars), Some(bus)) = (leaving, cars, bus) else { return true };
            let to = d.dot(roads::right(station(&lines[l].segs, s).1));
            return to.abs() < 0.35 || to * (cars - bus) > 0.0;
        }
        let of = |w: f64| { let v: Vec<f64> = lanes[l].iter().filter(|q| q.way == w).map(|q| q.x).collect(); v.iter().sum::<f64>() / v.len().max(1) as f64 };
        let to = d.dot(roads::right(station(&lines[l].segs, s).1));
        to.abs() < 0.1 || to * (of(w) - of(-w)) > 0.0
    };
    let (mut out, mut ways) = (Vec::new(), Vec::new());
    // (the lanes going out that are come to; and the ways there would be to each lane of a
    // street of one way: to, its lane, how good it is, the way)
    let mut fed: std::collections::HashSet<(usize, usize)> = Default::default();
    let mut more: Vec<(usize, usize, f64, Vec<PathRec>)> = Vec::new();
    for (arm, &(l0, e0)) in ends.iter().enumerate() {
        let w0 = if e0 == 0 { 1.0 } else { -1.0 };
        if !drives(l0, w0) {
            continue;
        }
        // (the shortest way to every place: a place is a line, a point on it and the way driven)
        type Leg = (usize, f64, f64, f64);
        let s0 = if e0 == 0 { 0.0 } else { bands[l0].len };
        let mut open: Vec<(f64, usize, f64, f64, Vec<Leg>, bool)> = vec![(0.0, l0, s0, w0, Vec::new(), false)];
        let mut done: std::collections::HashSet<(usize, i64, bool)> = Default::default();
        let mut reached: std::collections::HashSet<usize> = Default::default();
        let (mut led, mut spare): (std::collections::HashSet<usize>, Vec<(usize, usize, f64, Vec<PathRec>, usize)>) = Default::default();
        let mut tried: std::collections::HashMap<usize, usize> = Default::default();
        while !open.is_empty() {
            let i = (0..open.len()).min_by(|a, b| open[*a].0.total_cmp(&open[*b].0)).unwrap();
            let (cost, l, s, w, legs, out_of_it) = open.swap_remove(i);
            if !out_of_it && (!done.insert((l, (s * 10.0).round() as i64, w > 0.0)) || legs.len() > 12) {
                continue;
            }
            let past = past(l, s, w);
            // (the way out at its end comes after any shorter one, the run to it counted too)
            if !out_of_it { open.push((cost + if w > 0.0 { bands[l].len - s } else { s }, l, s, w, legs.clone(), true)) }
            // on along this line to its next meeting, and off it there
            for m in meets.iter().filter(|_| !out_of_it) {
                for (me, other) in [(m[0], m[1]), (m[1], m[0])] {
                    if me.0 != l || (me.1 - s) * w < -0.01 || (me.1 - s) * w > past + 0.5 {
                        continue;
                    }
                    let run = (me.1 - s).abs();
                    let here = station(&lines[l].segs, me.1).1 + if w > 0.0 { 0.0 } else { 180.0 };
                    for w2 in [1.0, -1.0] {
                        let room = if w2 > 0.0 { bands[other.0].len - other.1 } else { other.1 };
                        let there = station(&lines[other.0].segs, other.1).1 + if w2 > 0.0 { 0.0 } else { 180.0 };
                        if room < 1.0 || !drives(other.0, w2) || roads::signed_deg(there - here).abs() > 150.0 || (run < 0.5 && !legs.is_empty()) || !own_side(l, me.1, w, roads::dir(there), true) || !own_side(other.0, other.1, w2, -roads::dir(here), false) {
                            continue;
                        }
                        let mut legs = legs.clone();
                        legs.push((l, s, me.1, w));
                        open.push((cost + run + 2.0, other.0, other.1, w2, legs, false));
                    }
                }
            }
            if !out_of_it { continue }
            // or to its end, where a road goes on
            let e = if w > 0.0 { 1 } else { 0 };
            let Some(to) = ends.iter().position(|x| *x == (l, e)) else { continue };
            if past < f64::MAX {
                continue;
            }
            // (a road reached only round corners too sharp is tried by the next way there is)
            let tries = tried.entry(to).or_default();
            if to == arm || reached.contains(&to) || *tries > 3 {
                continue;
            }
            *tries += 1;
            let mut legs = legs.clone();
            legs.push((l, s, if w > 0.0 { bands[l].len } else { 0.0 }, w));
            // each lane coming in, in its order from the kerb
            let pick = |l: usize, w: f64| { let mut v: Vec<Lane> = lanes[l].iter().copied().filter(|q| q.way == w).collect(); v.sort_by(|a, b| a.bus.cmp(&b.bus).then((b.x * w).total_cmp(&(a.x * w)))); v };
            let (first, w1) = (pick(l0, w0), legs.last().unwrap());
            let cars = first.iter().filter(|q| !q.bus).count();
            let along = |l: usize, s: f64, w: f64| station(&lines[l].segs, s).1 + if w > 0.0 { 0.0 } else { 180.0 };
            let turn = roads::signed_deg(along(w1.0, w1.2, w1.3) - along(l0, s0, w0));
            // (where there is a lane for that turn it alone leads there, and nowhere else)
            let own_lane = turning[arm].filter(|a| turn * a.turns() < -40.0);
            // (the lanes going out there, each of which is to be come to where it is of one way)
            let (lo, _, _, wo) = *w1;
            let leaving = pick(lo, wo);
            let each = if own_lane.is_none() && turning[to].is_none() && !drives(lo, -wo) && leaving.iter().filter(|q| !q.bus).count() > 1 { leaving.iter().filter(|q| !q.bus).count() } else { 0 };
            let which = if own_lane.is_some() { cars.max(1) - 1..cars } else { 0..first.len() };
            for (n, onto) in which.flat_map(|n| std::iter::once((n, None)).chain((0..each).map(move |q| (n, Some(q))))) {
                if onto.is_some() && first[n].bus { continue }
                let (bus, own) = (first[n].bus, cars);
                // (a turn to the right keeps by the kerb, one to the left by the middle; a lane
                // with none there waits: it takes it only when it has no other way)
                let lane = |v: &[Lane]| -> (Lane, bool) {
                    // (the corridor's lane goes on in the corridor, else beside the middle: straight on only)
                    let drive = v.iter().filter(|q| !q.bus).count();
                    if bus {
                        return (v.iter().find(|q| q.bus).copied().unwrap_or(v[drive.max(1) - 1]), turn.abs() < 40.0);
                    }
                    let v = if drive > 0 { &v[..drive] } else { v };
                    let i = if turn < -40.0 { (v.len() + n).checked_sub(own) } else { Some(n) };
                    let fits = turn.abs() < 40.0 || i.is_some_and(|i| i < v.len());
                    (v[i.unwrap_or(0).min(v.len() - 1)], fits)
                };
                let mut at: Vec<(Lane, bool)> = legs.iter().map(|(l, _, _, w)| lane(&pick(*l, *w))).collect();
                if let (Some(q), Some(last)) = (onto, at.last_mut()) { *last = (leaving[q], true) }
                let ends_on = at.last().and_then(|a| leaving.iter().position(|q| q.x == a.0.x && q.bus == a.0.bus)).unwrap_or(0);
                if let Some(a) = own_lane {
                    let (x, width, z) = a.lane();
                    at[0] = (Lane { x: x * w0, z, way: w0, width, bus: false }, true);
                }
                // (the lanes going out beside such a lane lie where it leaves them room)
                if let (Some(a), Some(q)) = (turning[to], at.last_mut()) {
                    // (right of the way in: the line's own right, or its left, by the end it is)
                    let s = if e == 0 { 1.0 } else { -1.0 };
                    q.0.x = a.at_mouth(q.0.x * s) * s;
                }
                // (where the lanes of one leg and the next meet: how far short of the lines'
                // meeting, and past it)
                let corners: Vec<(f64, f64)> = legs.windows(2).zip(at.windows(2)).map(|(l, q)| {
                    let (h1, h2) = (along(l[0].0, l[0].2, l[0].3), along(l[1].0, l[1].1, l[1].3));
                    let (d1, d2) = (roads::dir(h1), roads::dir(h2));
                    let cross = d1.perp_dot(d2);
                    if cross.abs() < 0.25 {
                        return (0.0, 0.0);
                    }
                    let apart = roads::right(h2) * (q[1].0.x * l[1].3) - roads::right(h1) * (q[0].0.x * l[0].3);
                    (-apart.perp_dot(d2) / cross, apart.perp_dot(d1) / cross)
                }).collect();
                // (the length of each leg between its corners, and the room a bend takes of it)
                let free = |i: usize| {
                    let whole = (legs[i].2 - legs[i].1).abs();
                    let (a, b) = (if i > 0 { corners[i - 1].1 } else { 0.0 }, corners.get(i).map_or(0.0, |c| c.0));
                    (whole - a - b) * if i > 0 && i + 1 < legs.len() { 0.5 } else { 0.9 }
                };
                let bend = |i: usize| {
                    let to = roads::signed_deg(along(legs[i + 1].0, legs[i + 1].1, legs[i + 1].3) - along(legs[i].0, legs[i].2, legs[i].3));
                    if to > 40.0 { 7.0f64 } else { 9.0 }.min(free(i)).min(free(i + 1)).max(0.0)
                };
                let mut segs: Vec<Seg> = Vec::new();
                let mut zs = (0.0, 0.0);
                let mut width: f64 = 2.5;
                let mut fine = true;
                // (where the piece of each leg begins and ends among them, and what is cut off it)
                let mut parts: Vec<(usize, usize, f64, f64)> = vec![(0, 0, 0.0, 0.0); legs.len()];
                for (i, (l, a, b, w)) in legs.iter().enumerate() {
                    let q = at[i].0;
                    let leg = (b - a).abs();
                    // (where lines run into one another at a slant their lanes may meet before the
                    // road's own end: a way still starts at it, and one going out ends at it)
                    let keep = 0.5f64.min(leg);
                    let c0 = if i > 0 { (bend(i - 1) + corners[i - 1].1).clamp(0.0, if i + 1 == legs.len() { leg - keep } else { leg }) } else { 0.0 };
                    let c1 = if i + 1 < legs.len() { (bend(i) + corners[i].0).clamp(0.0, if i == 0 { leg - keep } else { leg - c0 }) } else { 0.0 };
                    let part = rounded(stretch(&lines[*l].segs, a + w * c0, b - w * c1, q.x * w));
                    if i == 0 {
                        zs.0 = bands[*l].height(*a) + q.z;
                        width = width.max(q.width);
                    }
                    zs.1 = bands[*l].height(*b) + q.z;
                    let Some(first) = part.first().copied() else { continue };
                    if let Some(prev) = segs.last().copied() {
                        if (prev.end() - first.start).length() > 0.05 {
                            match roads::biarc(prev.end(), roads::norm_deg(prev.end_heading()), first.start, first.heading).or_else(|| roads::straight(prev.end(), first.start).map(|s| vec![s])) {
                                Some(j) => segs.extend(j),
                                None => fine = false,
                            }
                        }
                    }
                    parts[i].0 = segs.len();
                    segs.extend(part);
                    parts[i] = (parts[i].0, segs.len(), c0, c1);
                }
                // (meetings too close for a bend of its own at each: one curve from the lane come
                // in by to the one gone out by)
                if fine && legs.len() > 1 && kink(&segs) > 12.0 {
                    let lane = |i: usize| { let (l, a, b, w) = legs[i]; stretch(&lines[l].segs, a, b, at[i].0.x * w) };
                    if let Some(better) = eased(bands, &lane(0), &lane(legs.len() - 1), &segs) {
                        segs = better;
                    }
                }
                // (a short piece of a road between two meetings, as at the foot of a diagonal across a
                // square: no bend has room on it, so one curve leads over it)
                let mut short: Vec<usize> = (1..legs.len().saturating_sub(1)).filter(|i| (legs[*i].2 - legs[*i].1).abs() < 22.0).collect();
                short.sort_by(|a, b| (legs[*a].2 - legs[*a].1).abs().total_cmp(&(legs[*b].2 - legs[*b].1).abs()));
                for i in short {
                    let now = kink(&segs);
                    if !fine || now <= 12.0 || parts[i - 1].1 == 0 || parts[i + 1].1 == 0 { break }
                    let lane = |i: usize, c0: f64, c1: f64| { let (l, a, b, w) = legs[i]; rounded(stretch(&lines[l].segs, a + w * c0, b - w * c1, at[i].0.x * w)) };
                    let (from, to) = (lane(i - 1, parts[i - 1].2, 0.0), lane(i + 1, 0.0, parts[i + 1].3));
                    let (a, b) = (parts[i - 1].0, parts[i + 1].1);
                    if let Some(better) = eased(bands, &from, &to, &segs[a..b]) {
                        let new: Vec<Seg> = segs[..a].iter().chain(&better).chain(&segs[b..]).copied().collect();
                        if kink(&new) < now { segs = new; break }
                    }
                }
                let segs = longer(segs);
                // (round a corner too sharp for a car: taken only by a lane with no other way)
                let sharp = kink(&segs);
                let easy = sharp < 25.0;
                #[cfg(test)]
                if std::env::var_os("OA_WAYS").is_some() { println!("      WAY {arm}->{to} lane {n} fine {fine} kink {sharp:.1} {} pieces, legs {:?}", segs.len(), legs.iter().map(|l| (l.0, l.1.round(), l.2.round())).collect::<Vec<_>>()) }
                if !fine || segs.is_empty() || medians.iter().flatten().any(|m| m.crossed(&segs)) {
                    continue;
                }
                let turn: f64 = roads::signed_deg(segs.last().unwrap().end_heading() - segs[0].heading);
                let total: f64 = segs.iter().map(|s| s.length).sum::<f64>().max(0.01);
                let mut acc = 0.0;
                let mut lit = light(arm, to);
                let recs = segs.into_iter().map(|s| {
                    let z0 = zs.0 + (zs.1 - zs.0) * acc / total - base;
                    acc += s.length;
                    PathRec { seg: s, z0, z1: zs.0 + (zs.1 - zs.0) * acc / total - base, kind: 0, width, direction: 0, blinker: blinker_of(turn), light: lit.take(), from: Some(arm) }
                }).collect::<Vec<_>>();
                if let Some(q) = onto {
                    more.push((to, q, sharp + turn.abs() * 0.2 + n.abs_diff(q) as f64, if sharp < 40.0 { recs } else { Vec::new() }));
                } else if own_lane.is_some() {
                    reached.insert(to);
                    fed.insert((to, ends_on));
                    ways.push((arm, if turning[arm].is_some_and(|a| a.turns() > 0.0) { cars } else { 0 }, to, 0));
                    out.extend(recs);
                } else if easy && at.iter().all(|q| q.1) {
                    ways.push((arm, n + usize::from(turning[arm].is_some_and(|a| a.turns() < 0.0)), to, 0));
                    led.insert(n);
                    reached.insert(to);
                    fed.insert((to, ends_on));
                    out.extend(recs);
                } else {
                    spare.push((n, to, sharp, recs, ends_on));
                }
            }
        }
        // (the best of each lane to each road, for a lane with no other way and a road no other leads to)
        spare.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut got: std::collections::HashSet<(usize, usize)> = Default::default();
        for (n, to, sharp, recs, ends_on) in spare {
            if (!led.contains(&n) || (!reached.contains(&to) && sharp < 40.0)) && got.insert((n, to)) {
                fed.insert((to, ends_on));
                out.extend(recs);
            }
        }
    }
    // (an avenue of one way that begins here: every lane of it is driven onto)
    more.sort_by(|a, b| a.2.total_cmp(&b.2));
    for (to, q, _, recs) in more {
        if !recs.is_empty() && fed.insert((to, q)) { out.extend(recs) }
    }
    (out, ways)
}

/// A lane beside a line that has a corner in it: its pieces lie apart there, or over one another.
/// Each is cut back a little and a bend laid between them.
fn rounded(segs: Vec<Seg>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for (i, g) in segs.iter().enumerate() {
        let mut g = *g;
        if let Some(prev) = out.last().copied() {
            if roads::signed_deg(g.heading - prev.end_heading()).abs() > 2.0 || (prev.end() - g.start).length() > 0.05 {
                let room = |l: f64, last: bool| 8.0f64.min(l * if last { 0.9 } else { 0.45 });
                let (a, b) = (room(prev.length, out.len() == 1), room(g.length, i + 1 == segs.len()));
                let (cut, on) = (prev.piece(0.0, prev.length - a), g.piece(b, g.length));
                if let Some(bend) = roads::biarc(cut.end(), roads::norm_deg(cut.end_heading()), on.start, roads::norm_deg(on.heading)) {
                    out.pop();
                    out.push(cut);
                    out.extend(bend);
                    g = on;
                }
            }
        }
        out.push(g);
    }
    out
}

/// A way without pieces shorter than a link of the game's network spans: where several ways run
/// over the same short piece each was taken for a jump over the others, and none went on.
fn longer(mut segs: Vec<Seg>) -> Vec<Seg> {
    const LEAST: f64 = 3.2;
    let mut from = 0;
    while let Some(i) = (from..segs.len()).find(|i| segs[*i].length < LEAST).filter(|_| segs.len() > 1) {
        // (one arc for it and the piece before or after it, whichever it fits better)
        let with = |a: usize| -> Option<(f64, usize, Seg)> {
            let (x, y) = (segs.get(a)?, segs.get(a + 1)?);
            let one = roads::arc_to_any(x.start, x.heading, y.end())?;
            let off = roads::signed_deg(one.end_heading() - y.end_heading()).abs();
            let mid = (one.point(x.length.min(one.length)) - x.end()).length();
            (off < 8.0 && mid < 0.25).then_some((off + mid * 10.0, a, one))
        };
        let best = [i.checked_sub(1).and_then(with), with(i)].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, a, one)) => { segs[a] = one; segs.remove(a + 1); from = from.min(a) }
            None => from = i + 1,
        }
    }
    segs
}

/// The sharpest corner between the pieces of a way (degrees).
fn kink(segs: &[Seg]) -> f64 {
    segs.windows(2).map(|w| roads::signed_deg(w[1].heading - w[0].end_heading()).abs()).fold(0.0, f64::max)
}

/// One smooth curve from the lane `from` to the lane `to` in place of `was`, which has corners in
/// it: as wide as the room allows, on the roadway. None where there is no better one.
fn eased(bands: &[Band], from: &[Seg], to: &[Seg], was: &[Seg]) -> Option<Vec<Seg>> {
    let (lf, lt) = (roads::total_length(from), roads::total_length(to));
    // (how much of it runs over a kerb, or nearer to one than a car's side)
    let over = |segs: &[Seg]| -> f64 {
        segs.iter().map(|g| { let n = (g.length / 0.5).ceil().max(1.0) as usize; (0..n).filter(|i| { let p = g.point(g.length * (*i as f64 + 0.5) / n as f64); bands.iter().map(|b| b.at(p).0).fold(f64::MAX, f64::min) > -0.9 }).count() as f64 * g.length / n as f64 }).sum()
    };
    const STEPS: usize = 12;
    let mut best: Option<(f64, Vec<Seg>)> = None;
    for i in 0..=STEPS {
        let a = lf * i as f64 / STEPS as f64;
        let (p, hp) = station(from, a);
        for j in 0..=STEPS {
            let b = lt * j as f64 / STEPS as f64;
            let (q, hq) = station(to, b);
            let Some(curve) = roads::biarc(p, roads::norm_deg(hp), q, roads::norm_deg(hq)) else { continue };
            // (no loops, and nothing tighter than a car turns)
            if curve.iter().any(|g| g.radius != 0.0 && (g.radius.abs() < 3.5 || g.length / g.radius.abs() > 3.0)) {
                continue;
            }
            let tight = curve.iter().filter(|g| g.radius != 0.0).map(|g| 6.0 / g.radius.abs()).fold(0.0, f64::max);
            let cost = over(&curve) * 1.5 + tight + roads::total_length(&curve) * 0.02;
            if best.as_ref().is_none_or(|x| cost < x.0) {
                let mut all = stretch(from, 0.0, a, 0.0);
                all.extend(curve);
                all.extend(stretch(to, b, lt, 0.0));
                best = Some((cost, all));
            }
        }
    }
    best.map(|b| b.1).filter(|b| kink(b) < 5.0 && over(b) < over(was) + 3.0)
}

/// A convex polygon cut by a value given at its corners: the part where it is no more than
/// `most` (`over`: no less).
fn cut(poly: &[(DVec2, f64)], most: f64, over: bool) -> Vec<(DVec2, f64)> {
    let inside = |v: f64| if over { v >= most } else { v <= most };
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if inside(a.1) {
            out.push(a);
        }
        if inside(a.1) != inside(b.1) {
            let t = (most - a.1) / (b.1 - a.1);
            out.push((a.0 + (b.0 - a.0) * t, most));
        }
    }
    out
}

/// The surface: the roadways run together, the kerbs where they end, the footways beyond.
fn surface(bands: &[Band], arms: &[ArmGeo], core: Option<PathBuf>, period: f64, along: f64, cuts: &[super::chamfer::Cut]) -> Mesh {
    let mut mesh = Mesh::default();
    let mat = mesh.material(core);
    let (fwd, side) = (roads::dir(along), roads::right(along));
    let reach = |v: &[SideProfile]| v.iter().flat_map(|p| p.points.iter()).map(|q| q.0).fold(0.0, f64::max);
    let most = bands.iter().map(|b| reach(&b.geo.left).max(reach(&b.geo.right))).fold(0.0, f64::max);
    let out = bands.iter().flat_map(|b| b.pulls.iter().flatten()).map(|p| p.across).fold(0.0, f64::max);
    let wide = bands.iter().map(|b| b.left.max(b.right) + b.more.iter().map(|m| m.0.max(m.1)).fold(0.0, f64::max)).fold(0.0, f64::max) + most + out + 1.0;
    let (mut lo, mut hi) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
    for p in bands.iter().flat_map(|b| &b.pts) {
        lo = lo.min(p.0 - DVec2::splat(wide));
        hi = hi.max(p.0 + DVec2::splat(wide));
    }
    // (towards a road's end its corners have run out: a bulge behind one past the end would be cut
    // off there in teeth)
    let mouths: Vec<(DVec2, DVec2, f64)> = arms.iter().map(|a| (a.end.truncate(), roads::dir(a.out), a.left_w.max(a.right_w) + most + 5.0)).collect();
    let bulge = |p: DVec2| mouths.iter().map(|(e, out, w)| { let v = p - *e; let t = (-v.dot(*out) / 4.0).clamp(0.0, 1.0); if v.dot(*out) > 12.0 || v.perp_dot(*out).abs() > *w { 1.0 } else { t * t * (3.0 - 2.0 * t) } }).fold(1.0, f64::min);
    // (distance to the roadway's edge, the nearest line and side, the height)
    #[derive(Clone, Copy)]
    struct Spot { d: f64, line: usize, right: bool, s: f64, z: f64 }
    let walk = |i: usize, right: bool| reach(if right { &bands[i].geo.right } else { &bands[i].geo.left });
    let look = |p: DVec2| -> Spot {
        let mut best = Spot { d: f64::MAX, line: 0, right: true, s: 0.0, z: 0.0 };
        let (mut zs, mut ws) = (0.0, 0.0);
        let mut d = f64::MAX;
        let round = bulge(p);
        let mut paved = (f64::MAX, best);
        for (i, b) in bands.iter().enumerate() {
            let (e, s, right) = b.at(p);
            if e < best.d {
                best = Spot { d: e, line: i, right, s, z: 0.0 };
            }
            let past = e - walk(i, right);
            if past < paved.0 {
                paved = (past, Spot { d: e, line: i, right, s, z: 0.0 });
            }
            // (kerbs that meet run into each other round a curve)
            d = if d == f64::MAX { e } else { let h = (ROUND - (d - e).abs()).max(0.0) / ROUND; let least = d.min(e); let k = 1.0 - (1.0 - round) * (least - 1.3).clamp(0.0, 1.0); least - h * h * ROUND * 0.25 * k };
            let w = 1.0 / ((e + b.left.max(b.right)).max(0.0) + 0.3).powi(4);
            zs += (b.height(s) + b.geo.road_z) * w;
            ws += w;
        }
        // (past the footway of the road nearest, on that of another with a wider one)
        let best = if best.d > walk(best.line, best.right) - 0.01 && paved.0 < 0.0 { paved.1 } else { best };
        Spot { d, z: zs / ws, ..best }
    };
    let (nx, ny) = (((hi.x - lo.x) / CELL).ceil() as usize + 1, ((hi.y - lo.y) / CELL).ceil() as usize + 1);
    let at = |i: usize, j: usize| lo + DVec2::new(i as f64, j as f64) * CELL;
    let grid: Vec<Spot> = (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| look(at(i, j))).collect();
    let spot = |i: usize, j: usize| grid[j * nx + i];
    let uv = |p: DVec2| [(p.x * side.x + p.y * side.y) / period, -(p.x * fwd.x + p.y * fwd.y) / period];
    // (the open ends, where the roads go on: cut off square)
    let ends: Vec<(DVec2, DVec2, f64)> = arms.iter().map(|a| (a.end.truncate(), roads::dir(a.out), a.left_w.max(a.right_w) + most + 0.8 + ROUND * 0.25)).collect();
    let trim = |mut poly: Vec<(DVec2, f64)>| -> Vec<(DVec2, f64)> {
        for (e, out, w) in &ends {
            let mid = poly.iter().map(|p| p.0).sum::<DVec2>() / poly.len().max(1) as f64 - *e;
            if mid.dot(*out) < -2.0 || mid.dot(*out) > 9.5 || mid.perp_dot(*out).abs() > *w {
                continue;
            }
            let by: Vec<(DVec2, f64, f64)> = poly.iter().map(|p| (p.0, p.1, (p.0 - *e).dot(*out))).collect();
            if by.iter().all(|p| p.2 <= 1e-9) {
                continue;
            }
            let mut next = Vec::new();
            for i in 0..by.len() {
                let (a, b) = (by[i], by[(i + 1) % by.len()]);
                if a.2 <= 1e-9 {
                    next.push((a.0, a.1));
                }
                if (a.2 <= 1e-9) != (b.2 <= 1e-9) {
                    let t = a.2 / (a.2 - b.2);
                    next.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
            }
            poly = next;
            if poly.len() < 3 {
                return Vec::new();
            }
        }
        poly
    };
    for j in 0..ny - 1 {
        let mut i = 0;
        while i < nx - 1 {
            let c = [spot(i, j), spot(i + 1, j), spot(i + 1, j + 1), spot(i, j + 1)];
            let least = c.iter().map(|s| s.d).fold(f64::MAX, f64::min);
            let mid = at(i, j) + DVec2::splat(CELL * 0.5);
            let cut_here = cuts.iter().find(|k| { let (a, b) = k.along(mid); let r = CELL * 1.5; a > -r && b > -r && a + b < k.leg + r });
            if least > most + 0.01 && cut_here.is_none() {
                i += 1;
                continue;
            }
            let near_end = |p: DVec2| ends.iter().any(|(e, out, w)| { let q = p - *e; q.dot(*out) > -2.0 && q.dot(*out) < 9.5 && q.perp_dot(*out).abs() < *w + 1.0 });
            // (all roadway: cells in a row made one, up to six)
            let whole = |i: usize| i < nx - 1 && [spot(i, j), spot(i + 1, j), spot(i + 1, j + 1), spot(i, j + 1)].iter().all(|s| s.d < -0.01) && !near_end(at(i, j) + DVec2::splat(CELL * 0.5));
            let mut n = 0;
            while n < 6 && whole(i + n) {
                n += 1;
            }
            let quad = |i0: usize, i1: usize| [(at(i0, j), spot(i0, j)), (at(i1, j), spot(i1, j)), (at(i1, j + 1), spot(i1, j + 1)), (at(i0, j + 1), spot(i0, j + 1))];
            if n > 0 {
                let q = quad(i, i + n);
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let p = t.map(|k| q[k].0.extend(q[k].1.z));
                    mesh.tri(p, t.map(|k| uv(q[k].0)), DVec3::Z, mat);
                    mesh.roadway.push(p);
                }
                i += n;
                continue;
            }
            let q = quad(i, i + 1);
            let zed = |p: DVec2| { let (u, v) = (((p.x - q[0].0.x) / CELL).clamp(0.0, 1.0), ((p.y - q[0].0.y) / CELL).clamp(0.0, 1.0)); (q[0].1.z * (1.0 - u) + q[1].1.z * u) * (1.0 - v) + (q[3].1.z * (1.0 - u) + q[2].1.z * u) * v };
            // (the footway of the line nearest, the whole cell alike)
            let own = c.iter().min_by(|a, b| a.d.abs().total_cmp(&b.d.abs())).unwrap();
            let own = if c.iter().any(|s| s.d < walk(s.line, s.right) && s.d > walk(own.line, own.right)) { c.iter().max_by(|a, b| walk(a.line, a.right).total_cmp(&walk(b.line, b.right))).unwrap() } else { own };
            let (line, right) = (own.line, own.right);
            let band = &bands[line];
            // (`geo` looks out from the line's start: its right is the line's right)
            let sides = if right { &band.geo.right } else { &band.geo.left };
            for t in [[0, 1, 2], [0, 2, 3]] {
                // the corner cut off: the paving on out to the cut, past its own edge
                // (and past the road's end, beside the road that goes on there)
                if let Some(k) = cut_here && let Some((prof, end)) = sides.iter().filter_map(|p| p.points.iter().enumerate().max_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|e| (p, e.0))).max_by(|a, b| a.0.points[a.1].0.total_cmp(&b.0.points[b.1].0)) && prof.points.len() > 1 {
                    let (x, z, u, vs) = prof.points[end];
                    let (x2, _, u2, _) = prof.points[if end == 0 { 1 } else { end - 1 }];
                    let mut out: Vec<DVec2> = cut(&t.map(|n| (q[n].0, if ends.iter().any(|(e, out, w)| { let v = q[n].0 - *e; v.dot(*out) > -0.01 && v.dot(*out) < k.leg + 2.0 && v.perp_dot(*out).abs() < w + k.leg }) { x + 1.0 } else { q[n].1.d })), x, true).iter().map(|p| p.0).collect();
                    for side in 0..3 {
                        let f = |p: DVec2| { let (a, b) = k.along(p); match side { 0 => a, 1 => b, _ => k.leg - a - b } };
                        let v: Vec<(DVec2, f64)> = out.iter().map(|p| (*p, f(*p))).collect();
                        out = cut(&v, 0.0, true).iter().map(|p| p.0).collect();
                    }
                    let m = mesh.material(prof.texture.clone());
                    let h = roads::dir(station_heading(band, own.s));
                    let far = |p: DVec2| { let d = { let (u, v) = (((p.x - q[0].0.x) / CELL).clamp(0.0, 1.0), ((p.y - q[0].0.y) / CELL).clamp(0.0, 1.0)); (q[0].1.d * (1.0 - u) + q[1].1.d * u) * (1.0 - v) + (q[3].1.d * (1.0 - u) + q[2].1.d * u) * v }; ((d - x) / (x - x2).abs().max(0.1)).clamp(0.0, 1.0) };
                    for n in 1..out.len().max(2) - 1 {
                        let g = [out[0], out[n], out[n + 1]];
                        mesh.tri(g.map(|p| p.extend(zed(p) - band.geo.road_z + z)), g.map(|p| [u + (u2 - u) * far(p), band.geo.v0 + band.geo.vdir * vs * (own.s + (p - q[0].0).dot(h))]), DVec3::Z, m);
                    }
                }
                let poly = trim(t.map(|k| (q[k].0, q[k].1.d)).to_vec());
                if poly.len() < 3 {
                    continue;
                }
                let road = cut(&poly, 0.0, false);
                for k in 1..road.len().max(2) - 1 {
                    let p = [road[0].0, road[k].0, road[k + 1].0];
                    let v = p.map(|p| p.extend(zed(p)));
                    mesh.tri(v, p.map(uv), DVec3::Z, mat);
                    mesh.roadway.push(v);
                }
                for prof in sides {
                    let m = mesh.material(prof.texture.clone());
                    let v_at = |vs: f64| band.geo.v0 + band.geo.vdir * vs * own.s;
                    for w in prof.points.windows(2) {
                        let ((x0, z0, u0, vs), (x1, z1, u1, _)) = (w[0], w[1]);
                        if x1 - x0 > 0.02 {
                            let strip = cut(&cut(&poly, x0, true), x1, false);
                            for k in 1..strip.len().max(2) - 1 {
                                let g = [strip[0], strip[k], strip[k + 1]];
                                let f = g.map(|p| ((p.1 - x0) / (x1 - x0)).clamp(0.0, 1.0));
                                let v = [0, 1, 2].map(|n| g[n].0.extend(zed(g[n].0) - band.geo.road_z + z0 + (z1 - z0) * f[n]));
                                let h = roads::dir(station_heading(band, own.s));
                                let run = [0, 1, 2].map(|n| (g[n].0 - q[0].0).dot(h));
                                mesh.tri(v, [0, 1, 2].map(|n| [u0 + (u1 - u0) * f[n], v_at(vs) + band.geo.vdir * vs * run[n]]), DVec3::Z, m);
                            }
                        } else if (z1 - z0).abs() > 0.005 {
                            // a kerb's face: upright along the edge
                            let edge: Vec<DVec2> = (0..poly.len()).filter_map(|n| { let (a, b) = (poly[n], poly[(n + 1) % poly.len()]); ((a.1 < x0) != (b.1 < x0)).then(|| a.0 + (b.0 - a.0) * ((x0 - a.1) / (b.1 - a.1))) }).collect();
                            if let [a, b] = edge[..] {
                                let (za, zb) = (zed(a) - band.geo.road_z, zed(b) - band.geo.road_z);
                                let (p0, p1, p2, p3) = (a.extend(za + z0), b.extend(zb + z0), b.extend(zb + z1), a.extend(za + z1));
                                // (facing the roadway)
                                let low = poly.iter().min_by(|p, q| p.1.total_cmp(&q.1)).unwrap().0;
                                let mut nrm = DVec2::new(-(b - a).y, (b - a).x);
                                if nrm.dot(low - a) < 0.0 {
                                    nrm = -nrm;
                                }
                                let nrm = nrm.extend(0.0) * (z1 - z0).signum();
                                let l = (b - a).length() * vs;
                                mesh.tri([p0, p1, p2], [[u0, 0.0], [u0, l], [u1, l]], nrm, m);
                                mesh.tri([p0, p2, p3], [[u0, 0.0], [u1, l], [u1, 0.0]], nrm, m);
                            }
                        }
                    }
                }
            }
            i += 1;
        }
    }
    mesh
}

fn station_heading(b: &Band, s: f64) -> f64 {
    b.pts.iter().min_by(|p, q| (p.2 - s).abs().total_cmp(&(q.2 - s).abs())).map(|p| p.1).unwrap_or(0.0)
}

fn band(assets: &mut Assets, l: &Line) -> Option<(Band, Vec<Lane>)> {
    let model = assets.spline(&l.file)?;
    let (p, h) = station(&l.segs, 0.0);
    let geo = arm_geo_of(&model, l.mirror, false, p.extend(l.z.0), h, 0.0);
    let mut pts = Vec::new();
    let mut at = 0.0;
    for g in &l.segs {
        let n = if g.radius == 0.0 { 1 } else { (g.length / 1.0).ceil().max(1.0) as usize };
        for i in usize::from(!pts.is_empty())..=n {
            let t = g.length * i as f64 / n as f64;
            pts.push((g.point(t), g.heading_at(t), at + t));
        }
        at += g.length;
    }
    let mirror = if l.mirror { -1.0 } else { 1.0 };
    let mut lanes = Vec::new();
    let buses = crate::busway::bus_lanes(&l.file);
    for (n, q) in model.def.paths.iter().enumerate().filter(|q| q.1.kind == 0) {
        let lane = Lane { bus: buses.contains(&n), x: q.start[0] as f64 * mirror, z: q.start[2] as f64, way: 1.0, width: q.width as f64 };
        let dir = if l.mirror { match q.direction { 0 => 1, 1 => 0, d => d } } else { q.direction };
        if dir != 1 {
            lanes.push(lane);
        }
        if dir != 0 {
            lanes.push(Lane { way: -1.0, ..lane });
        }
    }
    (pts.len() >= 2).then(|| (Band { pts, len: at, z: l.z, left: geo.left_w, right: geo.right_w, geo, open: l.open, pulls: l.pulls, more: [(0.0, 0.0); 2], behind: [None; 2], on: Default::default() }, lanes))
}

/// The roads a junction's file was made of, about its own middle; asked for at every move of the
/// mouse. A file is named after what is in it, so what was read once holds.
fn own_roads(path: &Path) -> std::sync::Arc<Vec<Line>> {
    type Known = std::collections::HashMap<PathBuf, std::sync::Arc<Vec<Line>>>;
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    if let Some(l) = KNOWN.lock().ok().and_then(|k| k.as_ref()?.get(path).cloned()) {
        return l;
    }
    let lines = std::sync::Arc::new(read_tagged(path, DVec3::ZERO, 0.0, ROAD_TAG));
    if path.is_file() {
        if let Ok(mut k) = KNOWN.lock() {
            k.get_or_insert_with(Default::default).insert(path.to_path_buf(), lines.clone());
        }
    }
    lines
}

/// Whether a junction's file is one of these.
pub fn is_merged(path: &Path) -> bool {
    !own_roads(path).is_empty()
}

/// The roads a junction of this kind was made of, on the map (`at`: where it stands, `turn`:
/// how it is turned). Empty: another kind.
pub fn read(path: &Path, at: DVec3, turn: f64) -> Vec<Line> {
    own_roads(path)
        .iter()
        .map(|l| Line { segs: l.segs.iter().map(|s| Seg { start: at.truncate() + roads::turn_cw(s.start, turn), heading: roads::norm_deg(s.heading + turn), ..*s }).collect(), z: (l.z.0 + at.z, l.z.1 + at.z), ..l.clone() })
        .collect()
}

/// The roads as they ran through a junction of arms before it was made, where it knows them.
pub fn drawn(path: &Path, at: DVec3, turn: f64) -> Vec<Line> {
    read_tagged(path, at, turn, DRAWN_TAG)
}

/// Have a junction's file keep the roads it was made of.
pub fn remember(path: &Path, at: DVec3, turn: f64, lines: &[Line]) {
    let Ok(b) = std::fs::read(path) else { return };
    let text = omsi_cfg::decode_text(&b);
    let mut out: Vec<&str> = text.lines().filter(|l| !l.starts_with(DRAWN_TAG)).collect();
    let own: Vec<String> = lines
        .iter()
        .map(|l| {
            let back = Line { segs: l.segs.iter().map(|s| Seg { start: roads::turn_cw(s.start - at.truncate(), -turn), heading: roads::norm_deg(s.heading - turn), ..*s }).collect(), z: (l.z.0 - at.z, l.z.1 - at.z), ..l.clone() };
            written(&back, DRAWN_TAG)
        })
        .collect();
    // (after its first line, which says what it is)
    let head = out.len().min(1);
    out.splice(head..head, own.iter().map(|s| s.as_str()));
    let _ = std::fs::write(path, omsi_cfg::encode_text(&(out.join("\r\n") + "\r\n")));
}

fn written(l: &Line, tag: &str) -> String {
    let segs: Vec<String> = l.segs.iter().map(|s| format!("{:.4},{:.4},{:.5},{:.4},{:.4}", s.start.x, s.start.y, s.heading, s.length, s.radius)).collect();
    // (only a road with a corner moved says so)
    let more = format!("{}{}", if l.median { "|median" } else { "" }, if l.chamfer > 0.0 { format!("|chamfer={:.1}", l.chamfer) } else { String::new() });
    let more = l.turns.iter().enumerate().filter_map(|(e, t)| t.map(|t| format!("|turn{e}={:.2},{:.2}", t.0, t.1))).fold(more, |a, b| a + &b);
    let p: Vec<String> = l.pulls.iter().flatten().map(|p| format!("{:.3},{:.3}", p.along, p.across)).collect();
    let pulls = if l.pulls.iter().flatten().all(|p| p.is_none()) { if more.is_empty() { String::new() } else { "|".into() } } else { format!("|{}", p.join(",")) };
    format!("{tag} {}|{},{},{}|{:.4},{:.4}|{}{pulls}", l.file, l.mirror as i32, l.open[0] as i32, l.open[1] as i32, l.z.0, l.z.1, segs.join(";")) + &more
}

fn read_tagged(path: &Path, at: DVec3, turn: f64, tag: &str) -> Vec<Line> {
    let Ok(b) = std::fs::read(path) else { return Vec::new() };
    let text = omsi_cfg::decode_text(&b);
    let mut out = Vec::new();
    for l in text.lines().filter_map(|l| l.trim().strip_prefix(tag)) {
        let f: Vec<&str> = l.trim().split('|').collect();
        let (Some([file, flags, z, segs]), pulled) = (f.get(..4).and_then(|f| <[&str; 4]>::try_from(f).ok()), f.get(4)) else { continue };
        let num = |s: &str| -> Vec<f64> { s.split(',').filter_map(|v| v.parse().ok()).collect() };
        let (flags, z) = (num(flags), num(z));
        let segs: Vec<Seg> = segs
            .split(';')
            .filter_map(|s| match num(s)[..] {
                [x, y, h, len, r] => Some(Seg { start: at.truncate() + roads::turn_cw(DVec2::new(x, y), turn), heading: roads::norm_deg(h + turn), length: len, radius: r }),
                _ => None,
            })
            .collect();
        let mut pulls = [[Shift::default(); 2]; 2];
        for (i, v) in pulled.map(|p| num(p)).unwrap_or_default().chunks(2).take(4).enumerate() {
            if let [along, across] = *v {
                pulls[i / 2][i % 2] = Shift { along, across };
            }
        }
        if flags.len() == 3 && z.len() == 2 && !segs.is_empty() {
            out.push(Line { file: file.to_string(), mirror: flags[0] == 1.0, segs, z: (z[0] + at.z, z[1] + at.z), arms: [None; 2], open: [flags[1] == 1.0, flags[2] == 1.0], pulls, median: f.iter().skip(5).any(|w| *w == "median"), chamfer: f.iter().skip(5).find_map(|w| w.strip_prefix("chamfer=")).and_then(|v| v.parse().ok()).unwrap_or(0.0), turns: ["turn0=", "turn1="].map(|t| f.iter().skip(5).find_map(|w| w.strip_prefix(t)).and_then(|v| <[f64; 2]>::try_from(num(v)).ok()).map(|v| (v[0], v[1]))) });
        }
    }
    out
}

/// Make one of the lines given and put it on the map. Gives back its IDCode.
pub fn make(doc: &mut Document, assets: &mut Assets, content: &Path, asphalt: Option<&Path>, lines: &[Line], opts: &Options) -> anyhow::Result<i64> {
    let open: Vec<(usize, usize)> = (0..lines.len()).flat_map(|i| [(i, 0), (i, 1)]).filter(|(i, e)| lines[*i].arms[*e].is_some()).collect();
    anyhow::ensure!(open.len() >= 2, "no roads go on from it");
    let arms: Vec<Arm> = open.iter().map(|(i, e)| lines[*i].arms[*e].unwrap()).collect();
    let mut geo: Vec<ArmGeo> = arms.iter().map(|a| arm_geometry(doc, assets, a)).collect::<Option<_>>().ok_or_else(|| anyhow::anyhow!("a road of the junction is not loaded"))?;
    let mut centre = geo.iter().map(|g| g.end).sum::<DVec3>() / geo.len() as f64;
    (centre.x, centre.y) = ((centre.x * 100.0).round() / 100.0, (centre.y * 100.0).round() / 100.0);
    let c2 = centre.truncate();
    for g in &mut geo {
        g.end -= centre;
    }
    let local: Vec<Line> = lines.iter().map(|l| Line { segs: l.segs.iter().map(|s| Seg { start: s.start - c2, ..*s }).collect(), z: (l.z.0 - centre.z, l.z.1 - centre.z), open: [l.arms[0].is_some(), l.arms[1].is_some()], ..l.clone() }).collect();
    // (turning lanes: the roads run through it from their mouths, the stretch before is the lane's)
    let mut run = local.clone();
    let mut ends = arm_ends(doc, assets, &arms).map(|e| e.1).unwrap_or_default();
    ends.iter_mut().for_each(|l| l.pos -= centre);
    let mut plate = PlateFrame { order: (0..arms.len()).collect(), turn: 0.0, arms: geo.clone(), lanes: ends };
    let mut approaches: Vec<super::turn_lane::Approach> = Vec::new();
    for (n, (i, e)) in open.iter().enumerate() {
        let Some((taper, storage)) = local[*i].turns[*e] else { continue };
        let t = TurnLane { out: geo[n].out, taper, storage };
        let l = &mut run[*i];
        let total: f64 = roads::total_length(&l.segs).max(0.01);
        let at = (t.length() / total).min(1.0);
        let z = if *e == 0 { l.z.0 + (l.z.1 - l.z.0) * at } else { l.z.1 + (l.z.0 - l.z.1) * at };
        let Some(ap) = super::turn_lane::before_joint(doc, assets, &arms[n], &mut plate, n, t, z) else { continue };
        l.segs = short_of(&l.segs, *e, ap.length, ap.mouth().truncate(), geo[n].out).ok_or_else(|| anyhow::anyhow!("no room for the turning lane"))?;
        if *e == 0 { l.z.0 = z } else { l.z.1 = z }
        approaches.push(ap);
    }
    let (mut bands, lanes): (Vec<Band>, Vec<Vec<Lane>>) = run.iter().map(|l| band(assets, l)).collect::<Option<Vec<_>>>().ok_or_else(|| anyhow::anyhow!("a road type is not loaded"))?.into_iter().unzip();
    for (n, (i, e)) in open.iter().enumerate() {
        if local[*i].turns[*e].is_some() {
            continue;
        }
        // (looking out from its start, the line's right is on the left)
        let (g, b) = (&geo[n], &mut bands[*i]);
        let (l, r) = if *e == 0 { (g.right_w, g.left_w) } else { (g.left_w, g.right_w) };
        let (l, r) = (l - b.left, r - b.right);
        if l.abs().max(r.abs()) > 0.02 && l.abs().max(r.abs()) < 9.0 {
            b.more[*e] = (l, r);
        }
    }
    for i in 0..bands.len() {
        for e in (0..2).filter(|e| !local[i].open[*e]) {
            match comes_apart(&bands, i, e) {
                Some(on) => bands[i].on[e] = on,
                None => bands[i].behind[e] = far_side(&bands, i, e),
            }
        }
    }
    let id = doc.new_id();
    let folder = folder_name(doc);
    let sco_root = std::fs::read_dir(content)?.flatten().map(|e| e.path()).find(|p| p.is_dir() && p.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case("sceneryobjects"))).unwrap_or_else(|| content.join("Sceneryobjects"));
    let dir = sco_root.join("openMapper").join(&folder);
    let tex_dir = dir.join("texture");
    std::fs::create_dir_all(dir.join("model"))?;
    std::fs::create_dir_all(&tex_dir)?;
    let (core, period, along) = roadway_texture(&geo, Some(&tex_dir), asphalt);
    let mut mesh = surface(&bands, &plate.arms, core, period, along, &corner_cuts(&bands, lines.iter().map(|l| l.chamfer).fold(0.0, f64::max)));
    // (only a road that goes on at both ends has one to carry through)
    let medians: Vec<Option<super::median::Median>> = run.iter().map(|l| {
        let s = super::median::strip(&*assets.spline(&l.file).filter(|_| l.median && l.open == [true; 2] && l.turns == [None; 2])?, l.mirror)?;
        super::median::Median::along(&l.segs, &s, l.z)
    }).collect();
    let over = |i: usize, e: usize| open.iter().position(|o| *o == (i, e)).is_some_and(|n| opts.crossing_at(geo[n].out));
    for (i, m) in medians.iter().enumerate().filter_map(|(i, m)| Some((i, m.as_ref()?))) {
        m.lay(&mut mesh, &m.gaps_at([over(i, 0), over(i, 1)]));
    }
    close_under(&mut mesh, content, &lines.iter().map(|l| l.file.clone()).collect::<Vec<_>>());
    // (a bus corridor's lanes over it, and its ends)
    if run.iter().any(|l| crate::busway::is_busway(&l.file)) {
        let ends: Vec<(&ArmGeo, &str, bool, bool)> = arms.iter().zip(&geo).filter_map(|(a, g)| doc.spline(a.key, a.id).map(|s| (g, s.file.as_str(), a.at_end, s.mirror))).collect();
        if ends.len() == arms.len() {
            let led = (0..run.len()).filter_map(|i| {
                let n = |e: usize| open.iter().position(|o| *o == (i, e));
                let pts = bands[i].pts.iter().map(|p| (p.0, roads::right(p.1))).collect();
                Some((n(0)?, n(1)?, pts))
            }).collect();
            super::corridor::furnish(&mut mesh, &assets.roots(), &tex_dir, &ends, Some(led), false, false);
        }
    }
    let plan = super::signals::plan_of(opts, &plate, &None, doc.global.left_hand_traffic);
    let turning: Vec<Option<&super::turn_lane::Approach>> = (0..open.len()).map(|n| approaches.iter().find(|a| a.arm == n)).collect();
    let (mut recs, ways_led) = ways_along(&run, &bands, &lanes, &open, 0.0, &medians, &turning, &|a, b| plan.as_ref().and_then(|p| p.light_of(a, b)));
    let mut rounded = false;
    for (n, (i, e)) in open.iter().enumerate() {
        let Some(s) = doc.spline(arms[n].key, arms[n].id) else { continue };
        let Some(end) = assets.spline(&s.file).and_then(|m| super::median::end(&m, s.mirror, arms[n].at_end)) else { continue };
        rounded = true;
        if medians[*i].is_none() && run[*i].turns[*e].is_none() {
            super::median::lay_end(&mut mesh, &plate.arms[n], &end, over(*i, *e), s, arms[n].at_end, &recs, f64::MAX);
        }
    }
    for a in &approaches {
        recs.extend(super::turn_lane::paths(a));
        super::turn_lane::add_mesh(&mut mesh, a, period, along);
        let rgb = doc.spline(arms[a.arm].key, arms[a.arm].id).map(|s| s.file.clone()).and_then(|f| assets.spline(&f)).and_then(|m| arm_paint(&road_paint(&m), geo[a.arm].vdir)).map(|p| p.rgb);
        super::turn_lane::add_marks(&mut mesh, a, &plate.lanes, &ways_led, rgb, &tex_dir);
    }
    let zebras = super::zebra::walks(&plate.arms, &plate.lanes, opts, plan.as_ref(), &mut recs);
    super::zebra::paint(&mut mesh, &zebras, &medians.iter().flatten().collect::<Vec<_>>(), &tex_dir);
    let water: Vec<super::gutter::Channel> = open.iter().enumerate().filter(|(n, _)| opts.gutter_at(geo[*n].out)).filter_map(|(n, (i, _))| water_across(&run, &bands, *i, geo[n].end.truncate())).collect();
    super::gutter::lay(&mut mesh, &water, &tex_dir);
    super::kerbs::lay_ramps(&mut mesh, &plate.arms, opts, &tex_dir);
    let mut names = Vec::new();
    for t in &mesh.textures {
        let Some(p) = t else {
            names.push(String::new());
            continue;
        };
        let name = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        names.push(if p.parent() != Some(tex_dir.as_path()) { place_texture(p, &tex_dir).unwrap_or(name) } else { name });
    }
    let x_text = mesh_x(&mesh, &names);
    let mut head = format!("{}\n", Options { lights: opts.lights, crossings: opts.crossings.clone(), gutters: opts.gutters.clone(), ramps: opts.ramps.clone(), plan: opts.plan.clone(), look: opts.look.clone(), delay: opts.delay, main_green: opts.main_green, side_green: opts.side_green, ..Options::default() }.line());
    if rounded {
        head.push_str(super::ROUND_ENDS);
    }
    for l in &local {
        let _ = writeln!(head, "{}", written(l, ROAD_TAG));
    }
    let mut body = String::new();
    if let Some(p) = &plan {
        body.push_str(&crate::green_wave::later(&p.program_text(), if p.hold.is_none() { opts.delay } else { 0.0 }));
    }
    for (g, (i, _)) in geo.iter().zip(&open) {
        let _ = write!(body, "[splinehelper]\n{}\n{}\n{}\n{}\n{}\n0.1\n0\n\n", local[*i].file, num(g.end.x), num(g.end.z), num(g.end.y), num(roads::norm_deg(g.out + 180.0)));
    }
    for p in &recs {
        let s = &p.seg;
        let grad = if s.length > 0.01 { (p.z1 - p.z0) / s.length } else { 0.0 };
        let _ = write!(body, "[path]\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n\n", num(s.start.x), num(s.start.y), num(p.z0), num(s.heading), num(s.radius), num(s.length), num(grad), num(grad), p.kind, num(p.width), p.direction, p.blinker);
        if let Some(l) = p.light {
            let _ = write!(body, "[use_traffic_light]\n{l}\n\n");
        }
    }
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&x_text, &body, &head).hash(&mut h);
        h.finish()
    };
    let name = format!("junction_{hash:016x}");
    std::fs::write(dir.join("model").join(format!("{name}.x")), &x_text)?;
    let sco = format!("{head}\n[friendlyname]\nJunction {}\n\n[groups]\n1\nopenMapper\n\n[surface]\n\n[absheight]\n\n[mesh]\n{name}.x\n\n{body}", &format!("{hash:016x}")[..6]);
    std::fs::write(dir.join(format!("{name}.sco")), omsi_cfg::encode_text(&sco.replace('\n', "\r\n")))?;
    crate::hot::own_change();
    let k = tile_of(c2);
    let k = if doc.tiles.contains_key(&k) { k } else { arms[0].key };
    let org = tile_origin(k);
    let outs: Vec<f64> = geo.iter().map(|g| g.out).collect();
    let signs = crate::traffic_rules::arm_signs(&main_through(&geo), &outs, &[], plan.is_some());
    let ways: Vec<(i32, Option<usize>, i32)> = recs.iter().map(|p| (p.kind, p.from, p.blinker)).collect();
    let mut rules = crate::traffic_rules::junction_rules(&ways, &signs, doc.global.left_hand_traffic);
    let buses: Vec<(DVec2, bool)> = open.iter().flat_map(|(i, e)| {
        let (p, h) = station(&run[*i].segs, if *e == 0 { 0.0 } else { bands[*i].len });
        lanes[*i].iter().filter(|q| q.bus).map(move |q| (p + roads::right(h) * q.x, (q.way > 0.0) == (*e == 0))).collect::<Vec<_>>()
    }).collect();
    super::corridor::rules_at(&buses, &recs, &mut rules);
    let t = doc.tiles.get_mut(&k).ok_or_else(|| anyhow::anyhow!("no tile"))?;
    t.tile.objects.push(MapObject { file: format!("Sceneryobjects\\openMapper\\{folder}\\{name}.sco"), id, pos: [centre.x - org.x, centre.y - org.y, centre.z], rot: [0.0; 3], rules, ..Default::default() });
    t.touch_content();
    if let Some(p) = &plan {
        super::signals::stand(doc, content, id, &opts.look, &super::signals::mouths_of(&plate, p), &plate.arms, &plate.lanes, &super::signals::walks_of(&plate, p, &zebras), &|q| c2 + q, 0.0, doc.global.left_hand_traffic);
    }
    Ok(id)
}

/// Where the water crosses road `i` of a joint junction on the side its end `end` is on: along the
/// kerb of the road it meets first from there.
fn water_across(run: &[Line], bands: &[Band], i: usize, end: DVec2) -> Option<super::gutter::Channel> {
    // (from the road's end in along it, to the first road that runs through)
    let mine: Vec<DVec2> = { let v: Vec<DVec2> = bands[i].pts.iter().map(|p| p.0).collect(); if (v[0] - end).length() <= (v[v.len() - 1] - end).length() { v } else { v.into_iter().rev().collect() } };
    let mut best: Option<(f64, usize, f64)> = None;
    for (m, b) in bands.iter().enumerate().filter(|(m, _)| *m != i && run[*m].open == [true; 2]) {
        for w in b.pts.windows(2) {
            let long = (w[1].0 - w[0].0).length();
            let mut gone = 0.0;
            for q in mine.windows(2) {
                // (a road that ends on it may stop a little short of its middle)
                let (d, l) = ((q[1] - q[0]).normalize_or_zero(), (q[1] - q[0]).length());
                let (a, c) = (w[1].0 - w[0].0, d * (l + 3.0));
                let den = a.perp_dot(c);
                if den.abs() > 1e-9 {
                    let (s, t) = ((q[0] - w[0].0).perp_dot(c) / den, (q[0] - w[0].0).perp_dot(a) / den);
                    if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) && best.is_none_or(|x| gone + t * (l + 3.0) < x.0) {
                        best = Some((gone + t * (l + 3.0), m, w[0].2 + s * long));
                    }
                }
                gone += l;
            }
        }
    }
    let (_, m, s) = best?;
    let b = &bands[m];
    let (p, h) = station(&run[m].segs, s);
    let side = if (end - p).dot(roads::right(h)) > 0.0 { 1.0 } else { -1.0 };
    let edge = if side > 0.0 { b.right } else { -b.left };
    let reach = (bands[i].right + bands[i].left) * 0.5 + 6.5;
    let (from, to) = ((s - reach).max(0.0), (s + reach).min(b.len));
    let n = ((to - from) / 1.5).ceil().max(1.0) as usize;
    let kerb: Vec<DVec2> = (0..=n).map(|k| { let (p, h) = station(&run[m].segs, from + (to - from) * k as f64 / n as f64); p + roads::right(h) * edge }).collect();
    super::gutter::Channel::by_kerb(&kerb, side)
}

/// A line without the last `off` metres at its end `e`, where a turning lane lies: up to the
/// lane's mouth at `to`, its road's heading out there `out`.
fn short_of(segs: &[Seg], e: usize, off: f64, to: DVec2, out: f64) -> Option<Vec<Seg>> {
    let turned = |v: &[Seg]| if e == 0 { v.iter().rev().map(roads::reverse).collect::<Vec<_>>() } else { v.to_vec() };
    let first = |v: &[Seg], mut left: f64| v.iter().filter_map(|s| { let t = left.min(s.length); left -= t; (t > 0.02).then(|| s.piece(0.0, t)) }).collect::<Vec<Seg>>();
    let whole = turned(segs);
    let long = roads::total_length(&whole) - off;
    let v = first(&whole, long);
    let end = v.last()?;
    if (end.end() - to).length() < 0.05 && roads::signed_deg(end.end_heading() - out).abs() < 0.5 {
        return Some(turned(&v));
    }
    // (the road bends there: the line brought to the lane's mouth)
    let mut v = first(&v, (long - ((end.end() - to).length() * 4.0 + 6.0)).max(1.0));
    let end = v.last()?;
    v.extend(roads::biarc(end.end(), roads::norm_deg(end.end_heading()), to, roads::norm_deg(out)).or_else(|| roads::straight(end.end(), to).map(|s| vec![s]))?);
    Some(turned(&v))
}

/// Where a line ends and others go on from the same place, none of them running past it: how far
/// its own roadway runs on there (left and right of the line). None: it ends on another.
fn comes_apart(bands: &[Band], i: usize, e: usize) -> Option<[RunOn; 2]> {
    let b = &bands[i];
    let (p, h) = if e == 0 { (b.pts[0].0, b.pts[0].1 + 180.0) } else { (b.pts[b.pts.len() - 1].0, b.pts[b.pts.len() - 1].1) };
    // (the others there: how far they turn off, right of it positive, and how wide they are)
    let mut others: Vec<(f64, f64, f64)> = Vec::new();
    for (_, o) in bands.iter().enumerate().filter(|(j, _)| *j != i) {
        let Some((d, s)) = o.pts.windows(2).map(|w| { let v = w[1].0 - w[0].0; let t = ((p - w[0].0).dot(v) / v.length_squared().max(1e-12)).clamp(0.0, 1.0); ((p - w[0].0 - v * t).length(), w[0].2 + (w[1].2 - w[0].2) * t) }).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
        if d > 3.0 {
            continue;
        }
        let start = s < 3.0;
        if !start && s < o.len - 3.0 {
            return None;
        }
        let turn = roads::signed_deg(if start { o.pts[0].1 } else { o.pts[o.pts.len() - 1].1 + 180.0 } - h);
        // (seen along its way off: what is on its right)
        let (l, r) = if start { (o.left, o.right) } else { (o.right, o.left) };
        if turn.abs() < 75.0 {
            others.push((turn, l, r));
        }
    }
    let to = |right: bool| -> Option<RunOn> {
        // (the one farthest out on that side)
        let sign = if right { 1.0 } else { -1.0 };
        let (turn, l, r) = others.iter().copied().max_by(|a, b| (a.0 * sign).total_cmp(&(b.0 * sign)))?;
        let (turn, half) = ((turn * sign).to_radians(), if right { r } else { l });
        // (looking along the way on; the line's own right is the other one at its start)
        let mine = if right == (e == 1) { b.right } else { b.left };
        let more = mine - half / turn.cos();
        Some(if more < 0.1 { RunOn::default() } else if turn > 0.07 { RunOn { far: (more / turn.tan()).min(20.0), less: 0.0 } } else { RunOn { far: 14.0, less: more } })
    };
    let (l, r) = (to(false)?, to(true)?);
    Some(if e == 1 { [l, r] } else { [r, l] })
}

/// A road ending on another of them: the point there, and the way across to the other's far side.
fn far_side(bands: &[Band], i: usize, e: usize) -> Option<(DVec2, DVec2)> {
    let pts = &bands[i].pts;
    let (p, h) = if e == 0 { (pts[0].0, pts[0].1) } else { (pts[pts.len() - 1].0, pts[pts.len() - 1].1 + 180.0) };
    let (d, way) = bands
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .flat_map(|(_, b)| b.pts.windows(2))
        .map(|w| (roads::dist_to_segment(p, w[0].0, w[1].0), (w[1].0 - w[0].0).normalize_or_zero()))
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let n = way.perp();
    let off = roads::dir(h).dot(n);
    (d < 3.0 && off.abs() > 0.05).then(|| (p, n * -off.signum()))
}

/// How far in from an open end of a line the next meeting of roads lies (m).
pub fn free_run(assets: &mut Assets, lines: &[Line], line: usize, end: usize) -> Option<f64> {
    let bands: Vec<Band> = lines.iter().map(|l| band(assets, l).map(|b| b.0)).collect::<Option<_>>()?;
    let len = bands.get(line)?.len;
    let d = |s: f64| if end == 0 { s } else { len - s };
    Some(meetings(&bands).iter().flatten().filter(|m| m.0 == line).map(|m| d(m.1)).fold(len, f64::min))
}
