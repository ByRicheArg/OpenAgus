//! Blocks as they are built here: houses, shops and works wall to wall along the footway's
//! line, a corner building with its point cut off, and nothing in the middle of the block.
//!
//! The line is read from the map itself: the edge of all that is paved (roads with their
//! footways, junctions), whatever its shape. It is cut into plots at its corners and between
//! them; what each plot gets (how tall, what for, or nothing at all) follows from the
//! buildings open data has there.

use std::collections::{HashMap, HashSet};

use glam::DVec2;

use super::look::{House, Kind, Side};
use super::plan::{kind_of, storeys, Corners, Found, Ground, Lot, Near, Object, Options, Zone};
use super::shelf::Shelf;
use super::uses::Use;
use super::site::{samples, Site};
use crate::building_gen::poly;

/// The grid the paved ground is looked at on (m), and how finely its edge is then followed.
const GRID: f64 = 1.0;
const STEP: f64 = 0.5;
/// The usual front of a plot: ten varas.
const PLOT: f64 = 8.66;
/// The narrowest front.
const LEAST: f64 = 5.0;
/// How far a building's front may bend within one wall (m).
const BEND: f64 = 0.3;
/// The widest gap in a row that is closed with a wall; wider ones are squares, yards, parks.
const WALLED: f64 = 26.0;

fn chance(seed: u64, salt: u64) -> f64 {
    crate::mapgen::buildings::chance(seed as i64, 0x524f_5753, salt)
}

/// A number that is a place's own.
fn seed_at(p: DVec2, seed: u64) -> u64 {
    let q = |v: f64| (v * 2.0).round() as i64 as u64;
    (q(p.x).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ q(p.y).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)).wrapping_add(seed.wrapping_mul(0x1656_67b1)) >> 1
}

/// The edge of the paved ground, the free ground on its left.
#[derive(Debug, Clone)]
struct Line {
    p: Vec<DVec2>,
    closed: bool,
}

impl Line {
    fn len(&self) -> f64 {
        (self.p.len() - usize::from(!self.closed)) as f64 * STEP
    }

    fn at(&self, s: f64) -> DVec2 {
        let n = self.p.len();
        let s = if self.closed { s.rem_euclid(self.len()) } else { s.clamp(0.0, self.len()) } / STEP;
        let i = s.floor() as usize;
        let (a, b) = if self.closed { (self.p[i % n], self.p[(i + 1) % n]) } else { (self.p[i.min(n - 1)], self.p[(i + 1).min(n - 1)]) };
        a.lerp(b, s - s.floor())
    }

    /// The way it runs at `s`, and the way into the block.
    fn way(&self, s: f64, w: f64) -> DVec2 {
        (self.at(s + w) - self.at(s - w)).normalize_or(DVec2::X)
    }

    fn inward(&self, s: f64) -> DVec2 {
        self.way(s, 1.5).perp()
    }
}

/// How far `a` turns to the left to run as `b` does (degrees).
fn turn(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).atan2(a.dot(b)).to_degrees()
}

/// The edges of the paved ground within a box.
fn edges(site: &Site, lo: DVec2, hi: DVec2) -> Vec<Line> {
    let (nx, ny) = ((((hi.x - lo.x) / GRID).ceil() as usize).max(1) + 1, (((hi.y - lo.y) / GRID).ceil() as usize).max(1) + 1);
    let at = |x: usize, y: usize| lo + DVec2::new(x as f64, y as f64) * GRID;
    let mut free = vec![false; nx * ny];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 12);
    let rows = ny.div_ceil(threads).max(1);
    std::thread::scope(|t| {
        for (k, part) in free.chunks_mut(rows * nx).enumerate() {
            t.spawn(move || for (i, f) in part.iter_mut().enumerate() { *f = !site.covered(at(i % nx, k * rows + i / nx)) });
        }
    });
    // (an edge of the grid by its lower left end and which way it goes)
    type Edge = (usize, usize, bool);
    let cross = |e: Edge| -> DVec2 {
        let (mut a, mut b) = (at(e.0, e.1), if e.2 { at(e.0 + 1, e.1) } else { at(e.0, e.1 + 1) });
        let first = free[e.1 * nx + e.0];
        for _ in 0..9 {
            let m = (a + b) * 0.5;
            if site.covered(m) != first { a = m } else { b = m }
        }
        (a + b) * 0.5
    };
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for y in 0..ny - 1 {
        for x in 0..nx - 1 {
            let c = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(x, y)| free[y * nx + x]);
            let e: [Edge; 4] = [(x, y, true), (x + 1, y, false), (x, y + 1, true), (x, y, false)];
            for i in 0..4 {
                // (out of the free ground here, back into it at the next edge round the cell)
                if c[i] && !c[(i + 1) % 4] {
                    if let Some(j) = (1..4).map(|k| (i + k) % 4).find(|j| !c[*j] && c[(j + 1) % 4]) { next.insert(e[i], e[j]); }
                }
            }
        }
    }
    let ends: HashSet<Edge> = next.values().copied().collect();
    let mut starts: Vec<Edge> = next.keys().filter(|k| !ends.contains(k)).copied().collect();
    starts.sort_unstable();
    let mut all: Vec<Edge> = next.keys().copied().collect();
    all.sort_unstable();
    let mut out = Vec::new();
    for (k, first) in starts.iter().chain(&all).enumerate() {
        let mut chain = vec![*first];
        let mut e = *first;
        while let Some(n) = next.remove(&e) { chain.push(n); e = n }
        if chain.len() < 6 { continue }
        let closed = k >= starts.len() && chain.first() == chain.last();
        let pts: Vec<DVec2> = chain.into_iter().map(cross).collect();
        // (the same points every half metre)
        let len: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let n = (len / STEP).round().max(2.0) as usize;
        let (mut p, mut i, mut gone) = (Vec::with_capacity(n + 1), 0, 0.0);
        for k in 0..if closed { n } else { n + 1 } {
            let s = len * k as f64 / n as f64;
            while i + 2 < pts.len() && gone + pts[i].distance(pts[i + 1]) < s { gone += pts[i].distance(pts[i + 1]); i += 1 }
            p.push(pts[i].lerp(pts[i + 1], ((s - gone) / pts[i].distance(pts[i + 1]).max(1e-9)).clamp(0.0, 1.0)));
        }
        out.push(Line { p, closed });
    }
    out
}

/// Where a line turns the other way, round the end of a street.
fn ends(l: &Line) -> Vec<f64> {
    let n = l.p.len();
    let t: Vec<f64> = (0..n).map(|i| { let s = i as f64 * STEP; if !l.closed && (s < 4.0 || s > l.len() - 4.0) { 0.0 } else { turn(l.way(s - 3.0, 1.0), l.way(s + 3.0, 1.0)) } }).collect();
    let mut by: Vec<usize> = (0..n).filter(|i| t[*i] < -48.0).collect();
    by.sort_by(|a, b| t[*a].total_cmp(&t[*b]).then(a.cmp(b)));
    let mut out: Vec<f64> = Vec::new();
    for i in by {
        let s = i as f64 * STEP;
        if out.iter().all(|m| { let d = (m - s).abs(); (if l.closed { d.min(l.len() - d) } else { d }) > 5.0 }) { out.push(s) }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// A stretch without the ends of streets in it, nor what lies across one.
fn beside_streets(l: &Line, run: (f64, f64), ends: &[f64]) -> Vec<(f64, f64)> {
    let len = l.len();
    let mut at: Vec<f64> = ends.iter().flat_map(|e| if l.closed { vec![*e, *e + len] } else { vec![*e] }).filter(|e| *e > run.0 - 0.5 && *e < run.1 + 0.5).collect();
    at.sort_by(f64::total_cmp);
    let mut out = Vec::new();
    let mut from = (run.0, false);
    for e in at.into_iter().map(Some).chain([None]) {
        let to = e.map_or((run.1, false), |e| (e - 3.2, true));
        // (from one side of a street's end to the other)
        if to.0 - from.0 > 2.5 && !(from.1 && to.1 && to.0 - from.0 < 30.0) { out.push((from.0, to.0)) }
        if let Some(e) = e { from = (e + 3.2, true) }
    }
    out
}

/// The corners of a line: where the bend begins and ends. Only those the block juts out at.
fn corners(l: &Line) -> Vec<(f64, f64)> {
    let n = l.p.len();
    let far = 6.5;
    let t: Vec<f64> = (0..n).map(|i| { let s = i as f64 * STEP; if !l.closed && (s < far + 1.0 || s > l.len() - far - 1.0) { 0.0 } else { turn(l.way(s - far, 1.0), l.way(s + far, 1.0)) } }).collect();
    let mut by: Vec<usize> = (0..n).filter(|i| t[*i] > 42.0).collect();
    by.sort_by(|a, b| t[*b].total_cmp(&t[*a]).then(a.cmp(b)));
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut mids: Vec<f64> = Vec::new();
    for i in by {
        let s = i as f64 * STEP;
        let gap = |a: f64| { let d = (a - s).abs(); if l.closed { d.min(l.len() - d) } else { d } };
        if mids.iter().any(|m| gap(*m) < 11.0) { continue }
        // (the middle of the stretch that turns as much)
        let mut e = i;
        while e + 1 < n && t[e + 1] > t[i] - 0.5 { e += 1 }
        let s = (i + e) as f64 * 0.5 * STEP;
        mids.push(s);
        let (h0, h1) = (l.way(s - far, 1.0), l.way(s + far, 1.0));
        let (mut a, mut b) = (s - far, s + far);
        while a < s && turn(h0, l.way(a, 0.6)).abs() < 7.0 { a += STEP * 0.5 }
        while b > s && turn(l.way(b, 0.6), h1).abs() < 7.0 { b -= STEP * 0.5 }
        out.push((a.min(b), b.max(a)));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// A plot of a row.
#[derive(Debug, Clone)]
struct Plot {
    line: usize,
    s: (f64, f64),
    /// Its front on the line, from the left as one looks out of the block... to the right as
    /// the line runs; then the two ends of its back.
    front: Vec<DVec2>,
    back: Vec<DVec2>,
    /// How long its side walls are.
    sides: (f64, f64),
    corner: bool,
    big: Option<usize>,
    item: Option<usize>,
    garden: f64,
}

impl Plot {
    fn ring(&self) -> Vec<DVec2> {
        self.front.iter().chain(&self.back).copied().collect()
    }
}

/// A polyline with no more points than its bends need, none of its pieces too short for a door.
fn plain(p: &[DVec2], tol: f64) -> Vec<DVec2> {
    fn go(p: &[DVec2], tol: f64, out: &mut Vec<DVec2>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let far = p.iter().enumerate().map(|(i, q)| (crate::roads::dist_to_segment(*q, a, b), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        match far {
            Some((d, i)) if d > tol && i > 0 && i + 1 < p.len() && p[i].distance(a) > 2.4 && p[i].distance(b) > 2.4 => { go(&p[..=i], tol, out); go(&p[i..], tol, out) }
            _ => out.push(b),
        }
    }
    let mut out = vec![p[0]];
    if p.len() > 1 { go(p, tol, &mut out) }
    out
}

struct Town<'a> {
    site: &'a Site,
    opt: &'a Options,
    ground: Vec<Ground>,
    near: Near,
    lines: Vec<Line>,
    plots: Vec<Plot>,
    rings: Vec<Vec<DVec2>>,
    have: Near,
    taken: usize,
}

impl Town<'_> {
    fn between(&self, l: usize, s: (f64, f64)) -> Vec<DVec2> {
        let line = &self.lines[l];
        let n = ((s.1 - s.0) / STEP).ceil().max(1.0) as usize;
        (0..=n).map(|i| line.at(s.0 + (s.1 - s.0) * i as f64 / n as f64)).collect()
    }

    /// Straight fronts drawn back until none of them lies over the footway.
    fn clear(&self, front: &mut [DVec2], into: DVec2) {
        let mut most: f64 = 0.0;
        for w in front.windows(2) {
            let n = (w[1] - w[0]).perp().normalize_or(into);
            let k = (w[0].distance(w[1]) / 0.8).ceil().max(1.0) as usize;
            for i in 0..=k {
                let p = w[0].lerp(w[1], i as f64 / k as f64) + n * 0.03;
                let mut d = 0.0;
                while d < 1.6 && self.site.covered(p + n * d) { d += 0.08 }
                if d < 1.6 { most = most.max(d) }
            }
        }
        if most > 0.0 { for p in front.iter_mut() { *p += into * most } }
    }

    /// How far into the block the ground is free.
    fn room(&self, p: DVec2, into: DVec2, most: f64) -> f64 {
        let mut d = 1.0;
        while d < most && !self.site.covered(p + into * d) { d += 0.5 }
        d
    }

    /// The front, back and side walls of a plot between two places of a line.
    fn shape(&self, l: usize, s: (f64, f64), deep: f64) -> Option<Plot> {
        let line = &self.lines[l];
        let mut front = plain(&self.between(l, s), BEND);
        let (n0, n1) = (line.inward(s.0), line.inward(s.1));
        let into = (front[front.len() - 1] - front[0]).perp().normalize_or(n0);
        self.clear(&mut front, into);
        let (a, b) = (front[0], front[front.len() - 1]);
        let room = self.room((a + b) * 0.5, into, deep * 2.0 + 1.0);
        let mut d = if room < deep * 2.0 { (room * 0.5 - 0.3).min(deep) } else { deep };
        // (a block that bends round: its walls may meet)
        while d > 4.0 && ((b + n1 * d) - (a + n0 * d)).dot(b - a) < 0.35 * (b - a).length_squared() { d -= 0.5 }
        (d >= 4.0).then(|| Plot { line: l, s, front, back: vec![b + n1 * d, a + n0 * d], sides: (d, d), corner: false, big: None, item: None, garden: 0.0 })
    }

    /// The corner building between two places of a line on either side of a bend.
    fn corner(&self, l: usize, s: (f64, f64), c: (f64, f64), square: bool) -> Option<Plot> {
        let line = &self.lines[l];
        let (a, b) = (line.at(s.0), line.at(s.1));
        let (mut c0, mut c1) = c;
        // the point cut off: from where the bend begins to where it ends, about four metres;
        // a wide bend is followed instead
        let mut mid = if square && line.at(c0).distance(line.at(c1)) < 3.2 {
            let (d0, d1) = (line.way(s.0, 1.5), line.way(s.1, 1.5));
            let den = d0.perp_dot(d1);
            let x = a + d0 * ((b - a).perp_dot(d1) / if den.abs() < 0.2 { 1.0 } else { den });
            if self.site.covered(x + (d1 - d0).normalize_or_zero() * 0.05) || den.abs() < 0.2 { Vec::new() } else { vec![x] }
        } else { Vec::new() };
        if mid.is_empty() {
            while line.at(c0).distance(line.at(c1)) < 3.8 && c0 - 0.25 > s.0 + 2.6 && c1 + 0.25 < s.1 - 2.6 { c0 -= 0.25; c1 += 0.25 }
            mid = if line.at(c0).distance(line.at(c1)) <= 7.5 { vec![line.at(c0), line.at(c1)] } else { plain(&self.between(l, (c0, c1)), 0.45) };
        }
        let mut front: Vec<DVec2> = vec![a];
        front.extend(mid);
        front.push(b);
        let (n0, n1) = (line.inward(s.0), line.inward(s.1));
        let into = (n0 + n1).normalize_or(n0);
        self.clear(&mut front, into);
        let (a, b) = (front[0], front[front.len() - 1]);
        // (its two back walls meet at a point; where the streets hardly turn there is none)
        let den = n0.perp_dot(n1);
        let t = (b - a).perp_dot(n1) / if den.abs() < 1e-6 { 1e-6 } else { den };
        let u = (b - a).perp_dot(n0) / if den.abs() < 1e-6 { 1e-6 } else { den };
        let deep = self.opt.deep;
        let (back, sides) = if (3.0..deep * 2.2).contains(&t) && (3.0..deep * 2.2).contains(&u) { (vec![a + n0 * t], (t, u)) } else { (vec![b + n1 * deep, a + n0 * deep], (deep, deep)) };
        let p = Plot { line: l, s, front, back, sides, corner: true, big: None, item: None, garden: 0.0 };
        let r = p.ring();
        (poly::area(&r) > 24.0 && poly::simple(&[r])).then_some(p)
    }

    fn overlap(&self, r: &[DVec2]) -> f64 {
        let s = samples(std::slice::from_ref(&r.to_vec()), 90);
        s.iter().filter(|p| self.have.at(**p).iter().any(|i| poly::inside(&self.rings[*i], **p))).count() as f64 / s.len().max(1) as f64
    }

    /// Put down, less deep where another stands behind. Whether it could be.
    fn add(&mut self, mut p: Plot) -> bool {
        let mut r = p.ring();
        for _ in 0..7 {
            if self.overlap(&r) < 0.025 { break }
            if p.corner || p.item.is_some() { return false }
            let (f, n) = (p.front.clone(), p.front.len());
            let k = 0.84;
            p.back = vec![f[n - 1].lerp(p.back[0], k), f[0].lerp(p.back[1], k)];
            p.sides = (p.sides.0 * k, p.sides.1 * k);
            if p.sides.0 < 4.0 { return false }
            r = p.ring();
        }
        if self.overlap(&r) >= 0.025 || !poly::simple(std::slice::from_ref(&r)) || poly::area(&r) < 12.0 { return false }
        if self.site.mostly_taken(std::slice::from_ref(&r)) { self.taken += 1; return false }
        self.have.add(self.rings.len(), &r);
        self.rings.push(r);
        self.plots.push(p);
        true
    }

    /// The building of the data that has most of a shape's ground, and the share all have of it.
    fn under(&self, r: &[DVec2]) -> (Option<usize>, f64) {
        let s = samples(std::slice::from_ref(&r.to_vec()), 40);
        let mut n: HashMap<usize, usize> = HashMap::new();
        let mut on = 0;
        for p in &s {
            let mut any = false;
            for i in self.near.at(*p) { if poly::inside_shape(&self.ground[*i].rings, *p) { *n.entry(*i).or_default() += 1; any = true } }
            on += usize::from(any);
        }
        (n.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).map(|x| x.0), on as f64 / s.len().max(1) as f64)
    }

    /// Whether the data has any building round a place: without, it is the country.
    fn built(&self, p: DVec2) -> bool {
        (-1..=1).any(|x| (-1..=1).any(|y| !self.near.at(p + DVec2::new(x as f64, y as f64) * 25.0).is_empty()))
    }

    /// The large buildings that stand on a stretch of a line: works, blocks of flats. From
    /// where to where, how deep.
    fn large(&self, l: usize, run: (f64, f64)) -> Vec<(f64, f64, f64, usize)> {
        let line = &self.lines[l];
        let n = ((run.1 - run.0) / 2.0).ceil().max(1.0) as usize;
        let at: Vec<(f64, DVec2, DVec2)> = (0..=n).map(|i| { let s = run.0 + (run.1 - run.0) * i as f64 / n as f64; (s, line.at(s), line.inward(s)) }).collect();
        let mut seen: Vec<usize> = at.iter().flat_map(|a| self.near.at(a.1 + a.2 * 5.0).iter().copied()).collect();
        seen.sort_unstable();
        seen.dedup();
        let mut out = Vec::new();
        for i in seen {
            let g = &self.ground[i];
            let area = poly::area(&g.rings[0]).abs();
            let b = poly::obb(&g.rings[0]);
            let whole = area / (4.0 * b.half_long * b.half_short).max(1.0);
            let floors = g.floors.unwrap_or_else(|| (g.height.or(g.estimate).unwrap_or(3.0) / 3.05).round() as u32);
            let works = matches!(g.class.as_str(), "industrial" | "warehouse" | "factory" | "manufacture" | "supermarket" | "commercial" | "school") || g.subtype == "industrial";
            // (one outline round a whole row of houses is no hall: it is not of one piece)
            if !(floors >= 4 && area > 90.0 || area > 260.0 && (works || whole > 0.84 && b.half_long < 45.0)) { continue }
            let r = &g.rings[0];
            let mut on: Vec<(f64, f64)> = Vec::new();
            for k in 0..r.len() {
                for m in 0..4 {
                    let p = r[k].lerp(r[(k + 1) % r.len()], m as f64 / 4.0);
                    if let Some(a) = at.iter().min_by(|a, b| a.1.distance_squared(p).total_cmp(&b.1.distance_squared(p))) { on.push((a.0, (p - a.1).dot(a.2))) }
                }
            }
            let first = on.iter().map(|o| o.1).fold(f64::MAX, f64::min);
            if first > 8.0 { continue }
            let face = on.iter().filter(|o| o.1 < first + 4.0);
            let (a, b) = face.fold((f64::MAX, f64::MIN), |v, o| (v.0.min(o.0), v.1.max(o.0)));
            let deep = on.iter().map(|o| o.1).fold(0.0, f64::max).clamp(self.opt.deep, if floors >= 4 { 24.0 } else { 38.0 });
            if b - a >= 7.0 { out.push((a, b.min(a + 62.0), deep, i)) }
        }
        // (the larger ones first; what is left of the others)
        out.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)).then(a.3.cmp(&b.3)));
        let mut kept: Vec<(f64, f64, f64, usize)> = Vec::new();
        for mut o in out {
            for k in &kept { if o.0 < k.1 && o.1 > k.0 { if o.0 < k.0 { o.1 = k.0 } else { o.0 = o.0.max(k.1) } } }
            if o.1 - o.0 >= 7.0 { kept.push(o) }
        }
        kept.sort_by(|a, b| a.0.total_cmp(&b.0));
        kept
    }

    /// The user's object that goes best at a place, as wide as it is; none that stood close by.
    fn own(&self, shelf: &Shelf, l: usize, s: f64, room: f64, used: &[(usize, DVec2)], seed: u64) -> Option<usize> {
        let line = &self.lines[l];
        let p = line.at(s);
        let probe = self.shape(l, (s, s + PLOT.min(room)), self.opt.deep)?;
        let real = self.under(&probe.ring()).0.and_then(|i| { let g = &self.ground[i]; g.height.or(g.floors.map(|f| f as f64 * 3.0)).or(g.estimate) });
        let mut best: Option<(f64, usize)> = None;
        for (k, i) in shelf.items.iter().enumerate() {
            let left = room - i.wide;
            if i.wide < 3.5 || i.wide > 34.0 || i.deep > 34.0 || !(left >= LEAST || left.abs() < 0.35) || is_landmark(&i.rel) { continue }
            // (a tall one only where there is one)
            let h = real.unwrap_or(4.6);
            if i.high > 11.0 && h < 9.0 || i.high < h * 0.45 && h > 9.0 { continue }
            let again = used.iter().rev().filter(|u| u.0 == k).map(|u| u.1.distance(p)).fold(f64::MAX, f64::min);
            if again < 45.0 { continue }
            let cost = (i.high / h).ln().abs() * 0.7 + (i.wide / PLOT).ln().abs() * 0.35 + (i.deep - 22.0).max(0.0) * 0.05 + (90.0 / again).min(1.0) * 0.5 + chance(seed, 300 + k as u64) * 0.9;
            if best.is_none_or(|b| cost < b.0) { best = Some((cost, k)) }
        }
        let k = best?.1;
        // (its front is straight: so has the line to be; and it has to have the room behind)
        let i = &shelf.items[k];
        let bow = self.between(l, (s, s + i.wide)).iter().map(|q| crate::roads::dist_to_segment(*q, line.at(s), line.at(s + i.wide))).fold(0.0, f64::max);
        let m = line.at(s + i.wide * 0.5);
        (bow < 0.25 && self.room(m, line.inward(s + i.wide * 0.5), i.deep + 5.0) >= i.deep + 4.0).then_some(k)
    }

    /// What was painted there, if this plot is one of those that follow it.
    fn painted(&self, p: DVec2, seed: u64) -> Option<Use> {
        self.opt.uses.at(p).filter(|_| chance(seed, 21) * 100.0 < self.opt.strict as f64)
    }

    /// The plots of a stretch between corners.
    fn row(&mut self, l: usize, run: (f64, f64), shelf: Option<&Shelf>, used: &mut Vec<(usize, DVec2)>) {
        let mut big = self.large(l, run);
        // (what is too narrow for a house beside one goes to it)
        let mut from = run.0;
        for i in 0..big.len() {
            if big[i].0 - from < LEAST { big[i].0 = from }
            from = big[i].1;
        }
        if let Some(b) = big.last_mut() { if run.1 - b.1 < LEAST { b.1 = run.1 } }
        let mut from = run.0;
        for b in big.iter().map(|b| Some(*b)).chain([None]) {
            let to = b.map_or(run.1, |b| b.0);
            self.houses(l, (from, to), shelf, used);
            if let Some(b) = b {
                if let Some(mut p) = self.shape(l, (b.0, b.1), b.2) { p.big = Some(b.3); self.add(p); }
                from = b.1;
            }
        }
    }

    fn houses(&mut self, l: usize, run: (f64, f64), shelf: Option<&Shelf>, used: &mut Vec<(usize, DVec2)>) {
        let mut s = run.0;
        while run.1 - s > 2.5 {
            let left = run.1 - s;
            let seed = seed_at(self.lines[l].at(s), self.opt.seed);
            if let Some(shelf) = shelf.filter(|_| chance(seed, 1) * 100.0 < self.opt.own as f64) {
                if let Some(k) = self.own(shelf, l, s, left, used, seed) {
                    let i = &shelf.items[k];
                    let to = if left - i.wide < 0.35 { run.1 } else { s + i.wide };
                    let (a, b) = (self.lines[l].at(s), self.lines[l].at(s + i.wide));
                    let into = (b - a).perp().normalize_or(self.lines[l].inward(s));
                    let mut f = [a, b];
                    self.clear(&mut f, into);
                    let g = i.ground((f[0] + f[1]) * 0.5, -into);
                    let p = Plot { line: l, s: (s, to), front: vec![g[2], g[1]], back: vec![g[0], g[3]], sides: (i.deep, i.deep), corner: false, big: None, item: Some(k), garden: 0.0 };
                    // (the way the ring runs is the plot's own)
                    let p = if poly::area(&p.ring()) > 0.0 { p } else { Plot { front: vec![g[1], g[2]], back: vec![g[3], g[0]], ..p } };
                    if self.under(&p.ring()).1 >= 0.12 && self.add(p) {
                        used.push((k, a));
                        s = to;
                        continue;
                    }
                }
            }
            let painted = self.painted(self.lines[l].at(s + 3.0) + self.lines[l].inward(s + 3.0) * 6.0, seed);
            let mut w = PLOT * (0.86 + 0.34 * chance(seed, 2)) * match painted { Some(Use::Works) => 1.9, Some(Use::Flats) => 1.35, _ => 1.0 };
            if left < w + LEAST { w = if left > 12.5 { left * 0.5 } else { left } }
            if let Some(p) = self.shape(l, (s, s + w), self.opt.deep * (0.88 + 0.24 * chance(seed, 3))) { self.add(p); }
            s += w;
        }
    }
}

/// The side of a block a place on the map is nearest to: a ring round its plots, from corner to
/// corner, as deep as a house. None: there is no footway about.
pub fn side_at(site: &Site, p: DVec2) -> Option<Vec<DVec2>> {
    let r = DVec2::splat(165.0);
    let lines = edges(site, p - r, p + r);
    let mut best: Option<(f64, usize, f64)> = None;
    for (i, l) in lines.iter().enumerate() {
        let n = (l.len() / 1.5).ceil() as usize;
        for k in 0..=n {
            let s = l.len() * k as f64 / n.max(1) as f64;
            let d = l.at(s).distance(p);
            if d < 24.0 && best.is_none_or(|b| d < b.0) { best = Some((d, i, s)) }
        }
    }
    let (_, i, s) = best?;
    let l = &lines[i];
    let c = corners(l);
    let mid = |c: &(f64, f64)| (c.0 + c.1) * 0.5;
    let before = c.iter().map(mid).filter(|m| *m <= s).fold(None, |a: Option<f64>, m| Some(a.map_or(m, |a| a.max(m)))).unwrap_or_else(|| if l.closed { c.last().map_or(0.0, |c| mid(c) - l.len()) } else { 0.0 });
    let after = c.iter().map(mid).filter(|m| *m > s).fold(None, |a: Option<f64>, m| Some(a.map_or(m, |a| a.min(m)))).unwrap_or_else(|| if l.closed { c.first().map_or(l.len(), |c| mid(c) + l.len()) } else { l.len() });
    if after - before < 6.0 { return None }
    let n = ((after - before) / 4.0).ceil() as usize;
    let at = |k: usize| before + (after - before) * k as f64 / n as f64;
    let front: Vec<DVec2> = (0..=n).map(|k| l.at(at(k)) - l.inward(at(k)) * 1.0).collect();
    let back: Vec<DVec2> = (0..=n).rev().map(|k| l.at(at(k)) + l.inward(at(k)) * 13.0).collect();
    Some(front.into_iter().chain(back).collect())
}

/// One of the user's that is a place of its own: put by hand where it is, not by chance.
fn is_landmark(rel: &str) -> bool {
    let f = rel.to_lowercase();
    let f = f.rsplit('\\').next().unwrap_or(&f);
    ["banco", "mcdonal", "burger", "estacion", "iglesia", "capilla", "catedral", "colegio", "escuela", "coto", "municipal", "hospital", "ypf", "shell", "petrobras", "museo", "biblioteca", "puente", "shopping", "silo", "torre de agua", "water", "cartel", "servicio", "correo"].iter().any(|w| f.contains(w))
}

/// The zone's blocks built along their footways.
pub fn lay_out(ground: Vec<Ground>, zone: &Zone, site: &Site, opt: &Options, shelf: Option<&Shelf>) -> Found {
    let (lo, hi) = zone.bounds();
    let pad = DVec2::splat(12.0);
    let mut near = Near::default();
    ground.iter().enumerate().for_each(|(i, g)| near.add(i, &g.rings[0]));
    let mut t = Town { site, opt, ground, near, lines: edges(site, lo - pad, hi + pad), plots: Vec::new(), rings: Vec::new(), have: Near::default(), taken: 0 };
    let mut runs: Vec<(usize, (f64, f64))> = Vec::new();
    // the corners first, everything else between them
    for l in 0..t.lines.len() {
        let (len, closed, c) = (t.lines[l].len(), t.lines[l].closed, corners(&t.lines[l]));
        if len < 12.0 { continue }
        if c.is_empty() { runs.push((l, (0.0, len))); continue }
        let n = c.len();
        let mut done: Vec<(f64, f64)> = Vec::new();
        for i in 0..n {
            let (c0, c1) = c[i];
            let before = if i > 0 { c0 - c[i - 1].1 } else if closed { c0 + len - c[n - 1].1 } else { c0 * 2.0 };
            let after = if i + 1 < n { c[i + 1].0 - c1 } else if closed { c[0].0 + len - c1 } else { (len - c1) * 2.0 };
            let seed = seed_at(t.lines[l].at(c0), opt.seed);
            // (as wide on each street as the houses beside it are deep: none stands in another)
            let cut = t.lines[l].at(c0).distance(t.lines[l].at(c1)) * 0.7;
            let w = |k: u64, room: f64| (opt.deep - cut + 1.6 * chance(seed, k)).max(4.5).min(room * 0.5);
            let s = (c0 - w(5, before), c1 + w(6, after));
            let square = match opt.corners { Corners::Mixed => chance(seed, 7) < 0.2, Corners::Cut => false, Corners::Square => true };
            if s.1 - s.0 > 6.0 { if let Some(p) = t.corner(l, s, (c0, c1), square) { t.add(p); } }
            done.push(s);
        }
        for i in 0..n {
            if i + 1 < n { runs.push((l, (done[i].1, done[i + 1].0))) } else if closed { runs.push((l, (done[i].1, done[0].0 + len))) }
        }
        if !closed { runs.push((l, (0.0, done[0].0))); runs.push((l, (done[n - 1].1, len))) }
    }
    let mut used = Vec::new();
    let stops: Vec<Vec<f64>> = t.lines.iter().map(ends).collect();
    for (l, r) in runs { for r in beside_streets(&t.lines[l].clone(), r, &stops[l]) { t.row(l, r, shelf, &mut used) } }
    finish(t, zone, shelf)
}

/// What stands on each plot, and what its walls look onto.
fn finish(mut t: Town, zone: &Zone, shelf: Option<&Shelf>) -> Found {
    let mut out = Found { taken: t.taken, ..Default::default() };
    let opt = t.opt;
    // (tall buildings about: the centre, where no house has a garden)
    let tall: Vec<DVec2> = t.ground.iter().filter(|g| g.floors.is_some_and(|f| f >= 4) || g.height.or(g.estimate).is_some_and(|h| h > 11.0)).map(|g| poly::centroid(&g.rings[0])).collect();
    let mut houses: Vec<Option<House>> = Vec::with_capacity(t.plots.len());
    let mut empty: Vec<usize> = Vec::new();
    let mut forced: std::collections::HashSet<usize> = Default::default();
    for i in 0..t.plots.len() {
        let r = t.rings[i].clone();
        let mid = (t.plots[i].front[0] + t.plots[i].front[t.plots[i].front.len() - 1]) * 0.5;
        if !zone.holds(mid) { houses.push(None); continue }
        let (g, share) = t.under(&r);
        let painted = t.painted(mid + (poly::centroid(&r) - mid).normalize_or_zero() * 6.0, seed_at(mid, opt.seed));
        if painted == Some(Use::Nothing) { houses.push(None); continue }
        if painted == Some(Use::Vacant) { forced.insert(i); empty.push(i); houses.push(None); continue }
        if share < 0.12 && painted.is_none() {
            if t.built(mid) { empty.push(i) }
            houses.push(None);
            continue;
        }
        let g = t.plots[i].big.or(g);
        let area = poly::area(&r).abs();
        let seed = seed_at(mid, opt.seed);
        let of = g.map(|g| &t.ground[g]);
        let plot = Ground { rings: vec![r.clone()], seed, height: of.and_then(|g| g.height), estimate: of.and_then(|g| g.estimate), floors: of.and_then(|g| g.floors), class: of.map(|g| g.class.clone()).unwrap_or_default(), subtype: of.map(|g| g.subtype.clone()).unwrap_or_default() };
        match (plot.height.or(plot.floors.map(f64::from)), plot.estimate) { (Some(_), _) => out.known += 1, (None, Some(_)) => out.estimated += 1, _ => out.guessed += 1 }
        let (floors, height) = storeys(&plot, area, true, chance(seed, 11) * 100.0 < opt.two_floors as f64, chance(seed, 12));
        // (nobody measured it: no two in a row are as tall)
        let height = if plot.height.is_none() && floors <= 2 { height + 0.95 * chance(seed, 17) } else { height };
        let p = &t.plots[i];
        let front: f64 = p.front.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut kind = kind_of(&plot, area, floors, front, chance(seed, 13) * 100.0 < opt.shops as f64 * if p.corner { 3.5 } else { 1.0 });
        if p.big.is_some() && floors < 4 && area > 240.0 && kind == Kind::House { kind = Kind::Shed }
        let (mut floors, mut height) = (floors, height);
        if let Some(as_painted) = painted.and_then(|u| u.shape(floors, height, front, chance(seed, 18))) { (kind, floors, height) = as_painted }
        if kind == Kind::House && painted.is_none() && !p.corner && p.item.is_none() && chance(seed, 22) * 100.0 < opt.vacant as f64 {
            forced.insert(i);
            empty.push(i);
            houses.push(None);
            continue;
        }
        // a garden before a house of the quiet streets, never at a corner
        let quiet = !tall.iter().any(|q| q.distance(mid) < 110.0);
        if kind == Kind::House && floors <= 2 && !p.corner && p.big.is_none() && p.item.is_none() && p.front.len() == 2 && p.sides.0 > 9.0 && quiet && chance(seed, 14) * 100.0 < opt.gardens as f64 {
            t.plots[i].garden = 2.4 + 1.2 * chance(seed, 15);
        }
        let p = &t.plots[i];
        let mut ring = r;
        if p.garden > 0.0 {
            let n = p.front.len();
            let (b0, b1) = ((p.back[1] - p.front[0]).normalize_or_zero(), (p.back[0] - p.front[n - 1]).normalize_or_zero());
            ring[0] += b0 * p.garden;
            ring[n - 1] += b1 * p.garden;
        }
        houses.push(Some(House { sides: vec![Side::Back; ring.len()], rings: vec![ring], kind, floors, height, seed }));
    }
    // who stands beside whom along each line
    let mut by: Vec<usize> = (0..t.plots.len()).filter(|i| houses[*i].is_some()).collect();
    by.sort_by(|a, b| (t.plots[*a].line, t.plots[*a].s.0).partial_cmp(&(t.plots[*b].line, t.plots[*b].s.0)).unwrap_or(std::cmp::Ordering::Equal));
    let mut beside: HashMap<usize, (Option<usize>, Option<usize>)> = HashMap::new();
    for (k, &i) in by.iter().enumerate() {
        let p = &t.plots[i];
        let len = t.lines[p.line].len();
        let meets = |a: &Plot, b: &Plot| a.line == b.line && { let d = (b.s.0 - a.s.1).abs(); d < 0.06 || (t.lines[p.line].closed && (d - len).abs() < 0.06) };
        let next = by.get(k + 1).copied().filter(|j| meets(p, &t.plots[*j])).or_else(|| by.iter().copied().find(|j| *j != i && meets(p, &t.plots[*j])));
        if let Some(j) = next {
            beside.entry(i).or_default().1 = Some(j);
            beside.entry(j).or_default().0 = Some(i);
        }
    }
    for &i in &by {
        let p = &t.plots[i];
        let (n, m) = (p.front.len(), p.front.len() + p.back.len());
        let mine = houses[i].as_ref().map(|h| h.top()).unwrap_or(0.0);
        // (hidden: the neighbour is ours, as tall, as long and as far forward)
        let wall = |j: Option<usize>, long: f64, left: bool| match j {
            None => Side::Party,
            Some(j) => {
                let q = &t.plots[j];
                let its = if left { q.sides.1 } else { q.sides.0 };
                if q.item.is_none() && houses[j].as_ref().is_some_and(|h| h.top() >= mine - 0.02) && its >= long - 0.15 && q.garden <= p.garden + 0.01 { Side::Hidden } else { Side::Party }
            }
        };
        let (l, r) = beside.get(&i).copied().unwrap_or_default();
        let mut sides = vec![Side::Back; m];
        for s in sides.iter_mut().take(n - 1) { *s = Side::Front }
        sides[n - 1] = wall(r, p.sides.1, false);
        sides[m - 1] = wall(l, p.sides.0, true);
        if let Some(h) = houses[i].as_mut() { h.sides = sides }
    }
    let lot = |ring: Vec<DVec2>, sides: Vec<Side>, kind, floors, height, seed| { let at = ring[0]; Lot { at, house: House { rings: vec![ring.iter().map(|p| *p - at).collect()], sides, kind, floors, height, seed }, object: None } };
    let wall = |a: DVec2, b: DVec2, into: DVec2, high: f64, seed: u64| lot(vec![a, b, b + into * 0.2, a + into * 0.2], vec![Side::Party; 4], Kind::Shed, 1, high - 0.45, seed);
    for (i, h) in houses.into_iter().enumerate() {
        let Some(h) = h else { continue };
        let p = &t.plots[i];
        if let Some(item) = p.item.and_then(|k| Some(&shelf?.items[k])) {
            let (a, b) = (p.front[0], p.front[1]);
            let into = (b - a).perp().normalize_or_zero();
            let (at, turn) = item.stand((a + b) * 0.5, -into);
            let rings = vec![h.rings[0].iter().map(|q| *q - at).collect()];
            out.lots.push(Lot { at, house: House { rings, ..h }, object: Some(Object { file: item.rel.clone(), turn }) });
            continue;
        }
        if p.garden > 0.0 {
            // (a low wall on the footway's line, open at one end: the way in)
            let (a, b) = (p.front[0], p.front[1]);
            let d = (b - a).normalize_or_zero();
            let (a, b) = if chance(h.seed, 16) < 0.5 { (a + d * 1.4, b) } else { (a, b - d * 1.4) };
            out.lots.push(wall(a, b, d.perp(), 0.95, h.seed ^ 77));
        }
        out.lots.push(lot(h.rings[0].clone(), h.sides, h.kind, h.floors, h.height, h.seed));
    }
    // plots with nothing on them: a wall closes the row, a wide gap stays open
    empty.sort_by(|a, b| (t.plots[*a].line, t.plots[*a].s.0).partial_cmp(&(t.plots[*b].line, t.plots[*b].s.0)).unwrap_or(std::cmp::Ordering::Equal));
    let mut k = 0;
    while k < empty.len() {
        let mut e = k;
        while e + 1 < empty.len() && t.plots[empty[e]].line == t.plots[empty[e + 1]].line && (t.plots[empty[e + 1]].s.0 - t.plots[empty[e]].s.1).abs() < 0.06 { e += 1 }
        let wide = t.plots[empty[e]].s.1 - t.plots[empty[k]].s.0;
        // (those of one gap are closed alike)
        let run = seed_at(t.plots[empty[k]].front[0], opt.seed) & !0xff;
        let mut open = false;
        for i in &empty[k..=e] {
            if wide > WALLED && !forced.contains(i) { open = true; continue }
            let p = &t.plots[*i];
            let front: f64 = p.front.windows(2).map(|w| w[0].distance(w[1])).sum();
            let seed = run | (seed_at(p.front[0], opt.seed) >> 9 & 0xff);
            let mut sides = vec![Side::Party; p.front.len() + p.back.len()];
            for s in sides.iter_mut().take(p.front.len() - 1) { *s = Side::Front }
            sides[p.front.len()] = Side::Back;
            // (here and there one with flats going up)
            let works = front > 7.4 && chance(seed, 23) < 0.12;
            let (kind, floors, height) = if works { (Kind::Works, 3 + (chance(seed, 24) * 4.0) as u32, 9.0) } else { (Kind::Empty, 1, 2.2) };
            if works { out.works += 1 } else { out.vacant += 1 }
            out.lots.push(lot(p.ring(), sides, kind, floors, height, seed));
        }
        out.open += usize::from(open);
        k = e + 1;
    }
    // blocks of flats behind the row, that are seen over it
    if opt.tall_behind {
        for g in &t.ground {
            let area = poly::area(&g.rings[0]).abs();
            let (floors, height) = storeys(g, area, false, false, 0.5);
            if floors < 4 || area < 70.0 || !zone.holds(poly::centroid(&g.rings[0])) || t.overlap(&g.rings[0]) > 0.08 { continue }
            let Ok(rings) = t.site.fit(&g.rings) else { continue };
            let at = rings[0][0];
            out.known += usize::from(g.height.is_some() || g.floors.is_some());
            out.estimated += usize::from(g.height.is_none() && g.floors.is_none());
            out.lots.push(Lot { at, house: House { sides: vec![Side::Back; rings[0].len()], rings: rings.iter().map(|r| r.iter().map(|p| *p - at).collect()).collect(), kind: Kind::Flats, floors, height, seed: g.seed ^ opt.seed }, object: None });
        }
    }
    out
}

