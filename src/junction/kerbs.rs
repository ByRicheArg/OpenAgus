//! Kerbs and footways brought down: the ramps at street corners for wheelchairs and prams, and
//! the entrances into a garage or a yard, over a lowered footway or as a mouth of the street's
//! own asphalt. Worked on loose shapes, so that the Roads tool's plates and the street maker's
//! junctions get the same.

use super::gutter::Vert;
use super::*;

pub(crate) const RAMP_FILE: &str = "om_ramp.png";
const SLAB_FILE: &str = "om_entrance.png";
const KERB_FILE: &str = "om_entrance_kerb.png";

/// Half a ramp's width, and each of its slanted sides' (m).
const HALF: f64 = 0.75;
const WING: f64 = 0.6;
/// How far it goes up into the footway, where that is wide enough (m).
const DEEP: f64 = 1.5;
/// A kerb's stone, and what is left of its height (m).
const STONE: f64 = 0.15;
const LEFT: f64 = 0.02;
/// Where a ramp lies on an arm with no zebra crossing: in from the road's end (m).
const IN: f64 = 2.0;

/// What an entrance is like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The kerb and the footway lowered flat, in concrete.
    Flat,
    /// A mouth of the street's own surface between rounded kerbs.
    Road,
    /// Trodden earth, its edges where the wheels left them.
    Earth,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Flat, Kind::Road, Kind::Earth];

    fn word(self) -> &'static str {
        match self { Kind::Flat => "flat", Kind::Road => "road", Kind::Earth => "earth" }
    }
}

/// An entrance cut into a street: a piece of it with the kerb and the footway of one side down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    /// The street's heading there, and the side of it the entrance is on.
    pub out: f64,
    pub right: bool,
    /// Its width at the far side of the footway (m).
    pub wide: f64,
    pub kind: Kind,
    /// How far it goes on past the footway, into the plot (m).
    pub into: f64,
}

impl Entry {
    pub(super) fn words(&self) -> String {
        format!(" entry={:.1},{},{:.1},{},{:.1}", self.out, if self.right { "r" } else { "l" }, self.wide, self.kind.word(), self.into)
    }

    pub(super) fn read(v: &str) -> Option<Entry> {
        let p: Vec<&str> = v.split(',').collect();
        let [out, side, wide, kind, into] = p[..] else { return None };
        Some(Entry { out: out.parse().ok()?, right: side == "r", wide: wide.parse().ok()?, kind: Kind::ALL.into_iter().find(|k| k.word() == kind)?, into: into.parse().ok()? })
    }

    /// How much of the street it takes (m).
    pub fn gap(&self) -> f64 {
        (self.wide + if self.kind == Kind::Road { 2.0 * ROUND + 1.0 } else { 2.6 }).max(crate::crossing_insert::GAP)
    }
}

/// The largest radius of a mouth's rounded kerbs (m).
const ROUND: f64 = 2.5;

/// A place on a kerb line: there, the way along it, the way off the roadway, the roadway's height.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    at: DVec2,
    along: DVec2,
    out: DVec2,
    z: f64,
}

type Road<'a> = &'a dyn Fn(DVec2) -> Option<f64>;

impl Place {
    /// The kerb met going `way` from a place on the roadway, no farther than `reach`.
    pub fn find(road: Road, from: DVec2, way: DVec2, reach: f64) -> Option<Place> {
        let side = DVec2::new(way.y, -way.x);
        let edge = |s: f64| {
            let p = from + side * s;
            let (mut t, mut z) = (0.0, road(p)?);
            loop {
                let Some(h) = road(p + way * (t + 0.05)) else { break };
                (t, z) = (t + 0.05, h);
                if t > reach { return None }
            }
            let (mut lo, mut hi) = (t, t + 0.05);
            for _ in 0..6 {
                let m = (lo + hi) / 2.0;
                if road(p + way * m).is_some() { lo = m } else { hi = m }
            }
            Some((p + way * lo, z))
        };
        let (a, b) = (edge(-0.45)?, edge(0.45)?);
        let d = b.0 - a.0;
        if d.length() > 1.6 { return None }
        let along = d.normalize();
        Some(Place { at: (a.0 + b.0) / 2.0, along, out: DVec2::new(-along.y, along.x), z: (a.1 + b.1) / 2.0 })
    }

    fn of(&self, p: DVec2) -> (f64, f64) {
        ((p - self.at).dot(self.along), (p - self.at).dot(self.out))
    }

    fn to(&self, s: f64, x: f64) -> DVec2 {
        self.at + self.along * s + self.out * x
    }

    /// The roadway's height beside a place on the footway.
    fn road_z(&self, road: Road, p: DVec2) -> f64 {
        let x = self.of(p).1;
        road(p - self.out * (x.max(0.0) + 0.25)).unwrap_or(self.z)
    }

    /// How deep the footway behind it is (m), and how high over the roadway. None: there is none.
    fn footway<T>(&self, shapes: &[(Vec<Vert>, T)], s: f64) -> Option<(f64, f64)> {
        let (lo, hi) = { let (a, b) = (self.to(s, -0.2), self.to(s, 9.0)); (a.min(b), a.max(b)) };
        let near: Vec<&Vec<Vert>> = shapes.iter().map(|q| &q.0).filter(|q| { let (a, b) = bounds(q); a.x <= hi.x && a.y <= hi.y && b.x >= lo.x && b.y >= lo.y && normal(q).z > 0.7 }).collect();
        let over = |x: f64| { let p = self.to(s, x); near.iter().filter_map(|q| height(q, p)).fold(f64::MIN, f64::max) - self.z };
        let high = |h: &f64| (0.05..0.6).contains(h);
        let top = Some(over(0.4)).filter(high)?;
        let deep = (4..90).map(|i| i as f64 * 0.1).take_while(|x| high(&over(*x))).last()?;
        Some((deep + 0.05, top))
    }

    /// Whether what lies beside the roadway is as high as it, or there is nothing.
    fn level<T>(&self, shapes: &[(Vec<Vert>, T)]) -> bool {
        let p = self.to(0.0, 0.4);
        shapes.iter().filter(|q| normal(&q.0).z > 0.7).filter_map(|q| height(&q.0, p)).all(|h| (h - self.z).abs() < 0.06)
    }
}

fn bounds(q: &[Vert]) -> (DVec2, DVec2) {
    q.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), v| (a.min(v.0.truncate()), b.max(v.0.truncate())))
}

fn normal(q: &[Vert]) -> DVec3 {
    let mut n = DVec3::ZERO;
    for i in 1..q.len().saturating_sub(1) { n += (q[i].0 - q[0].0).cross(q[i + 1].0 - q[0].0) }
    n.normalize_or_zero()
}

/// A flat shape's height at a place, where it lies over it.
fn height(q: &[Vert], p: DVec2) -> Option<f64> {
    for i in 1..q.len().saturating_sub(1) {
        let (a, b, c) = (q[0].0, q[i].0, q[i + 1].0);
        let den = (b - a).truncate().perp_dot((c - a).truncate());
        if den.abs() < 1e-9 { continue }
        let (wb, wc) = ((p - a.truncate()).perp_dot((c - a).truncate()) / den, (b - a).truncate().perp_dot(p - a.truncate()) / den);
        if wb >= -1e-6 && wc >= -1e-6 && wb + wc <= 1.0 + 1e-6 { return Some(a.z + (b.z - a.z) * wb + (c.z - a.z) * wc) }
    }
    None
}

fn middle(q: &[Vert]) -> DVec2 {
    q.iter().map(|v| v.0.truncate()).sum::<DVec2>() / q.len() as f64
}

/// The kerb and the footway behind `k` brought down: all of it over `half` m either way and up
/// to `flat` m in, and back up over `wing` m to the sides and by `end` m in. `paint`: what the
/// footway gets there, from the place along and in, or None to keep its own.
fn lower<T: Clone>(shapes: Vec<(Vec<Vert>, T)>, k: &Place, road: Road, (half, wing): (f64, f64), (flat, end): (f64, f64), paint: &dyn Fn(f64, f64) -> Option<(T, DVec2)>) -> Vec<(Vec<Vert>, T)> {
    let far = half + wing;
    let fall = |s: f64, x: f64| (1.0 - (s.abs() - half) / wing).clamp(0.0, 1.0) * if x <= flat { 1.0 } else { ((end - x) / (end - flat)).clamp(0.0, 1.0) };
    let mut out = Vec::with_capacity(shapes.len() + 64);
    for (q, tag) in shapes {
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for v in &q { let (s, x) = k.of(v.0.truncate()); (lo, hi) = (lo.min(DVec2::new(s, x)), hi.max(DVec2::new(s, x))) }
        let high = |v: &Vert| v.0.z > k.road_z(road, v.0.truncate()) + LEFT + 0.004;
        if hi.x <= -far || lo.x >= far || hi.y <= -0.4 || lo.y >= end || !q.iter().any(high) {
            out.push((q, tag));
            continue;
        }
        let up = normal(&q).z > 0.7;
        for p in hump::sliced(&q, k.at, k.along, &[-far, -half, half, far]).iter().flat_map(|p| hump::sliced(p, k.at, k.out, &[-0.4, STONE, flat.max(STONE), end].into_iter().fold(Vec::new(), |mut v: Vec<f64>, c| { if v.last().is_none_or(|l| c > *l + 1e-3) { v.push(c) } v }))) {
            let (s, x) = k.of(middle(&p));
            if s.abs() >= far || x <= -0.4 || x >= end {
                out.push((p, tag.clone()));
                continue;
            }
            let mut p = p;
            for v in &mut p {
                let (s, x) = k.of(v.0.truncate());
                let over = v.0.z - k.road_z(road, v.0.truncate()) - LEFT;
                if over > 0.0 { v.0.z -= over * fall(s, x) }
            }
            let mut t = tag.clone();
            if up {
                let n = normal(&p);
                let new = if x > STONE && s.abs() < half { paint(s, x) } else { None };
                for v in &mut p {
                    v.1 = n;
                    if new.is_some() { let (s, x) = k.of(v.0.truncate()); if let Some((_, uv)) = paint(s, x) { v.2 = uv } }
                }
                if let Some((w, _)) = new { t = w }
            }
            out.push((p, t));
        }
    }
    out
}

/// The ramps at the kerbs going `way` from places on the roadway (one that would run into
/// another, or has no footway behind it to go up, left out).
pub(crate) fn ramps<T: Clone>(mut shapes: Vec<(Vec<Vert>, T)>, road: Road, from: &[(DVec2, DVec2)], concrete: &T) -> Vec<(Vec<Vert>, T)> {
    let mut done: Vec<DVec2> = Vec::new();
    for (p, way) in from {
        let Some(k) = Place::find(road, *p, *way, 5.0) else { continue };
        if done.iter().any(|d| (*d - k.at).length() < 2.0 * (HALF + WING)) { continue }
        let Some((deep, _)) = k.footway(&shapes, 0.0).filter(|f| f.0 >= 0.9) else { continue };
        let end = DEEP.min(deep - 0.2);
        shapes = lower(shapes, &k, road, (HALF, WING), (STONE, end), &|s, x| Some((concrete.clone(), DVec2::new((s + HALF) / (2.0 * HALF), ((x - STONE) / (end - STONE)).clamp(0.0, 1.0) * 0.98 + 0.01))));
        done.push(k.at);
    }
    shapes
}

/// What an entrance is made of: the way over it (and its picture's place at a place on the
/// ground), and its kerbs.
pub(crate) struct Look<'a, T> {
    pub way: T,
    pub uv: &'a dyn Fn(DVec2) -> DVec2,
    pub kerb: T,
}

/// An entrance at a kerb; `ground`: the land's height. None: no footway there.
pub(crate) fn entrance<T: Clone>(shapes: Vec<(Vec<Vert>, T)>, road: Road, k: &Place, e: &Entry, look: &Look<T>, ground: &dyn Fn(DVec2) -> f64) -> Result<Vec<(Vec<Vert>, T)>, Vec<(Vec<Vert>, T)>> {
    let half = e.wide / 2.0;
    let Some((deep, top)) = k.footway(&shapes, 0.0) else {
        // (a street with no kerb: laid over its side as it is)
        return if k.level(&shapes) { Ok(spread(shapes, k, e, look, ground)) } else { Err(shapes) };
    };
    let mut out = if e.kind == Kind::Road { mouth(shapes, road, k, half, (deep, top), look) } else {
        lower(shapes, k, road, (half, 1.0), (deep + 0.6, deep + 0.6), &|s, x| Some((look.way.clone(), (look.uv)(k.to(s, x)))))
    };
    // on into the plot, over the land as it lies but no steeper than one in eight
    let rough = e.kind == Kind::Earth;
    let n = (e.into / if rough { 0.7 } else { 1.0 }).ceil().max(0.0) as usize;
    let mut z = k.road_z(road, k.to(0.0, deep)) + LEFT;
    let mut rows = vec![Row { x: deep - 0.13, z: z + 0.003, side: [half; 2] }];
    for i in 1..=n {
        let x = deep + e.into * i as f64 / n as f64;
        let want = [-half, 0.0, half].map(|s| ground(k.to(s, x))).into_iter().fold(f64::MIN, f64::max) + 0.05;
        let step = (x - rows.last().unwrap().x) / 8.0;
        z = want.clamp(z - step, z + step);
        rows.push(Row { x, z, side: if rough { uneven(half, i) } else { [half; 2] } });
    }
    way(&mut out, k, &rows, look);
    Ok(out)
}

/// A line across a way in: how far in, how high, how wide to either side.
struct Row {
    x: f64,
    z: f64,
    side: [f64; 2],
}

/// As wide as the wheels left it, more here and less there.
fn uneven(half: f64, n: usize) -> [f64; 2] {
    [0usize, 1].map(|j| { let h = ((n * 2 + j) as u32).wrapping_mul(2_654_435_761) >> 20; half + (h as f64 / 4096.0 - 0.5) * 0.34 })
}

/// The way over these lines, with its sides down into the land.
fn way<T: Clone>(out: &mut Vec<(Vec<Vert>, T)>, k: &Place, rows: &[Row], look: &Look<T>) {
    let v = |s: f64, x: f64, z: f64, n: DVec3, uv: DVec2| (k.to(s, x).extend(z), n, uv);
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let c = [(-a.side[0], a.x, a.z), (a.side[1], a.x, a.z), (b.side[1], b.x, b.z), (-b.side[0], b.x, b.z)];
        out.push((c.map(|(s, x, z)| v(s, x, z, DVec3::Z, (look.uv)(k.to(s, x)))).to_vec(), look.way.clone()));
        for (j, sg) in [(0, -1.0), (1, 1.0)] {
            let n = (k.along * sg).extend(0.0);
            let (s0, s1) = (a.side[j] * sg, b.side[j] * sg);
            let mut q = vec![v(s0, a.x, a.z, n, DVec2::new(a.x / 2.0, 0.3)), v(s0, a.x, a.z - 0.5, n, DVec2::new(a.x / 2.0, 0.9)), v(s1, b.x, b.z - 0.5, n, DVec2::new(b.x / 2.0, 0.9)), v(s1, b.x, b.z, n, DVec2::new(b.x / 2.0, 0.3))];
            facing(&mut q, n);
            out.push((q, look.kerb.clone()));
        }
    }
}

/// An entrance on a street without kerbs: from the roadway's edge over its side, wider where
/// the wheels turn, and on into the plot.
fn spread<T: Clone>(shapes: Vec<(Vec<Vert>, T)>, k: &Place, e: &Entry, look: &Look<T>, ground: &dyn Fn(DVec2) -> f64) -> Vec<(Vec<Vert>, T)> {
    let half = e.wide / 2.0;
    let near: Vec<&Vec<Vert>> = shapes.iter().map(|q| &q.0).filter(|q| normal(q).z > 0.7).collect();
    let top = |s: f64, x: f64| { let p = k.to(s, x); near.iter().filter_map(|q| height(q, p)).fold(f64::MIN, f64::max) };
    let deep = (1..90).map(|i| i as f64 * 0.1).take_while(|x| top(0.0, *x) > f64::MIN).last().unwrap_or(0.0);
    let (r, rough) = (if e.kind == Kind::Road { ROUND } else { 1.3 }, e.kind == Kind::Earth);
    let (from, to) = (-0.12, deep + e.into.max(0.3));
    let n = ((to - from) / 0.5).ceil() as usize;
    let mut rows: Vec<Row> = Vec::new();
    for i in 0..=n {
        let x = from + (to - from) * i as f64 / n as f64;
        let t = (1.0 - x.max(0.0) / r).max(0.0);
        let more = r * (1.0 - (1.0 - t * t).max(0.0).sqrt());
        let side = if rough && i > 0 { uneven(half + more, i) } else { [half + more; 2] };
        let lies = [-side[0], 0.0, side[1]].map(|s| { let h = top(s, x); if h > f64::MIN { h + 0.012 } else { ground(k.to(s, x)) + 0.05 } }).into_iter().fold(f64::MIN, f64::max);
        let z = rows.last().map_or(lies, |l| { let step = (x - l.x) / 8.0; lies.clamp(l.z - step, l.z + step) });
        rows.push(Row { x, z, side });
    }
    let mut out = shapes;
    way(&mut out, k, &rows, look);
    out
}

/// Turned round where it faces away from `want`.
fn facing(q: &mut [Vert], want: DVec3) {
    if normal(q).dot(want) < 0.0 { q.reverse() }
}

/// The footway cut away for a mouth of asphalt, its kerbs carried round into it.
fn mouth<T: Clone>(shapes: Vec<(Vec<Vert>, T)>, road: Road, k: &Place, half: f64, (deep, top): (f64, f64), look: &Look<T>) -> Vec<(Vec<Vert>, T)> {
    let r = (deep * 0.85).clamp(0.3, ROUND);
    const N: usize = 7;
    // (its outline: how wide to either side, how far in)
    let mut line: Vec<(f64, f64)> = (0..=N).map(|i| { let a = std::f64::consts::FRAC_PI_2 * i as f64 / N as f64; (half + r * (1.0 - a.sin()), r * (1.0 - a.cos())) }).collect();
    line.push((half, deep));
    let cuts: Vec<f64> = line[1..line.len() - 1].iter().map(|p| p.1).collect();
    let far = half + r;
    let high: Vec<[f64; 2]> = line.iter().map(|(s, x)| [-1.0, 1.0].map(|sg| {
        let p = k.to(sg * (s + 0.12), x.clamp(0.3, deep - 0.05));
        let z = shapes.iter().filter(|q| { let (a, b) = bounds(&q.0); a.x <= p.x && a.y <= p.y && b.x >= p.x && b.y >= p.y && normal(&q.0).z > 0.7 }).filter_map(|q| height(&q.0, p)).fold(f64::MIN, f64::max);
        if z > k.z - 1.0 { z } else { k.z + top }
    })).collect();
    let level = |p: DVec2| { let x = k.of(p).1; k.road_z(road, p) + LEFT * (x / deep).clamp(0.0, 1.0) };
    let mut out = Vec::with_capacity(shapes.len() + 64);
    for (q, tag) in shapes {
        let (mut lo, mut hi) = (DVec2::MAX, DVec2::MIN);
        for v in &q { let (s, x) = k.of(v.0.truncate()); (lo, hi) = (lo.min(DVec2::new(s, x)), hi.max(DVec2::new(s, x))) }
        let stands = |v: &Vert| v.0.z > k.road_z(road, v.0.truncate()) + 0.012;
        if hi.x <= -far || lo.x >= far || hi.y <= -0.4 || lo.y >= deep + 0.6 || !q.iter().any(stands) {
            out.push((q, tag));
            continue;
        }
        let up = normal(&q).z > 0.7;
        for p in hump::sliced(&q, k.at, k.out, &cuts) {
            let x = k.of(middle(&p)).1;
            let i = line.windows(2).position(|w| x < w[1].1).unwrap_or(line.len() - 2);
            let ((s0, x0), (s1, x1)) = (line[i], line[i + 1]);
            let slant = (s1 - s0) / (x1 - x0).max(1e-9);
            let mut p = p;
            for sg in [-1.0, 1.0] {
                if p.len() < 3 { break }
                let (n, cut) = (k.along * sg - k.out * slant, s0 - slant * x0);
                let away = signals::clip(&p, k.at, n, cut, true);
                if away.len() > 2 && area(&away) > 1e-7 { out.push((away, tag.clone())) }
                p = signals::clip(&p, k.at, n, cut, false);
            }
            if p.len() < 3 || area(&p) <= 1e-7 { continue }
            if !up {
                // (the old kerb's face goes; the far edge of the footway comes down)
                if x < 0.3 { continue }
                for v in &mut p { v.0.z = v.0.z.min(level(v.0.truncate())) }
                out.push((p, tag.clone()));
                continue;
            }
            for v in &mut p {
                let g = v.0.truncate();
                *v = (g.extend(level(g)), DVec3::Z, (look.uv)(g));
            }
            out.push((p, look.way.clone()));
        }
    }
    // the kerb round each side: its face, and its stone's top on the footway
    for (j, sg) in [(0, -1.0), (1, 1.0)] {
        let mut run = 0.0;
        for (i, w) in line.windows(2).enumerate() {
            let (a, b) = (k.to(w[0].0 * sg, w[0].1), k.to(w[1].0 * sg, w[1].1));
            let (z0, z1) = (high[i][j], high[i + 1][j]);
            let long = (b - a).length();
            let d = (b - a) / long.max(1e-9);
            let inward = { let n = DVec2::new(d.y, -d.x); if n.dot(k.along * sg) > 0.0 { -n } else { n } };
            let (u0, u1) = (run / 2.0, (run + long) / 2.0);
            run += long;
            let mut face = vec![(a.extend(level(a) - 0.02), inward.extend(0.0), DVec2::new(u0, 0.98)), (b.extend(level(b) - 0.02), inward.extend(0.0), DVec2::new(u1, 0.98)), (b.extend(z1 + 0.004), inward.extend(0.0), DVec2::new(u1, 0.52)), (a.extend(z0 + 0.004), inward.extend(0.0), DVec2::new(u0, 0.52))];
            facing(&mut face, inward.extend(0.0));
            out.push((face, look.kerb.clone()));
            // (the stones of two stretches meet on the line between them)
            let side = |n: usize| { let t = |i: usize| { let (p, q) = (line[i], line[i + 1]); let d = (DVec2::new(q.0, q.1) - DVec2::new(p.0, p.1)).normalize(); DVec2::new(d.y, -d.x) }; let m = if n == 0 { t(0) } else if n + 1 == line.len() { t(n - 1) } else { (t(n - 1) + t(n)).normalize() }; let m = if m.x < 0.0 { -m } else { m }; (line[n].0 + m.x * STONE, (line[n].1 + m.y * STONE).max(0.0)) };
            let (oa, ob) = (side(i), side(i + 1));
            let (oa, ob) = (k.to(oa.0 * sg, oa.1), k.to(ob.0 * sg, ob.1));
            let mut stone = vec![(a.extend(z0 + 0.004), DVec3::Z, DVec2::new(u0, 0.48)), (b.extend(z1 + 0.004), DVec3::Z, DVec2::new(u1, 0.48)), (ob.extend(z1 + 0.004), DVec3::Z, DVec2::new(u1, 0.02)), (oa.extend(z0 + 0.004), DVec3::Z, DVec2::new(u0, 0.02))];
            facing(&mut stone, DVec3::Z);
            if area(&stone) > 1e-6 { out.push((stone, look.kerb.clone())) }
        }
    }
    out
}

fn area(p: &[Vert]) -> f64 {
    (1..p.len().saturating_sub(1)).map(|i| (p[i].0 - p[0].0).cross(p[i + 1].0 - p[0].0).length() * 0.5).sum()
}

/// A plate's triangles taken as loose shapes, and put back.
fn reshaped(mesh: &mut Mesh, by: impl FnOnce(&Mesh, Vec<(Vec<Vert>, usize)>) -> Vec<(Vec<Vert>, usize)>) {
    let shapes: Vec<(Vec<Vert>, usize)> = std::mem::take(&mut mesh.tris).into_iter().map(|(t, m)| (t.map(|i| { let v = mesh.verts[i]; (DVec3::from(v.0), DVec3::from(v.1), DVec2::from(v.2)) }).to_vec(), m)).collect();
    let shapes = by(mesh, shapes);
    mesh.verts.clear();
    for (q, m) in shapes {
        let first = mesh.verts.len();
        mesh.verts.extend(q.iter().map(|v| (v.0.to_array(), v.1.to_array(), v.2.to_array())));
        for n in 1..q.len().saturating_sub(1) { mesh.tris.push(([first, first + n, first + n + 1], m)) }
    }
}

/// The ramps either side of the arms of a plate that `opts` has them on, where the zebra
/// crossing is or would be.
pub(super) fn lay_ramps(mesh: &mut Mesh, arms: &[ArmGeo], opts: &Options, tex_dir: &Path) {
    let from: Vec<(DVec2, DVec2)> = arms.iter().filter(|g| opts.ramp_at(g.out)).flat_map(|g| {
        let (mid, r) = (g.end.truncate() - roads::dir(g.out) * IN, roads::right(g.out));
        [(mid + r * (g.right_w - 0.7), r), (mid - r * (g.left_w - 0.7), -r)]
    }).collect();
    if from.is_empty() || keep(tex_dir).is_err() { return }
    let mat = mesh.material(Some(tex_dir.join(RAMP_FILE)));
    reshaped(mesh, |m, s| ramps(s, &|p| m.roadway_z(p), &from, &mat));
}

/// The entrance of a piece of street, `asphalt_uv` the place of the roadway's picture.
pub(super) fn lay_entrance(mesh: &mut Mesh, arms: &[ArmGeo], e: &Entry, asphalt_uv: &dyn Fn(DVec2) -> DVec2, ground: &dyn Fn(DVec2) -> f64, tex_dir: &Path) -> anyhow::Result<()> {
    crate::surfaces::keep(tex_dir, KERB_FILE, kerb_picture)?;
    let way = roads::right(e.out) * if e.right { 1.0 } else { -1.0 };
    let wide = arms.iter().map(|g| if roads::right(g.out).dot(way) > 0.0 { g.right_w } else { g.left_w }).fold(f64::MAX, f64::min);
    let place = Place::find(&|p| mesh.roadway_z(p), way * (wide - 0.7), way, 5.0).ok_or_else(|| anyhow::anyhow!("no kerb there"))?;
    let kerb = mesh.material(Some(tex_dir.join(KERB_FILE)));
    if e.kind == Kind::Earth {
        let earth = crate::street_photo::plain(tex_dir, crate::street_photo::Road::Dirt).ok_or_else(|| anyhow::anyhow!("the earth's picture could not be written"))?;
        let mat = mesh.material(Some(earth));
        let uv = |p: DVec2| p / crate::street_photo::PLAIN_M;
        let mut fine = true;
        reshaped(mesh, |m, s| entrance(s, &|p| m.roadway_z(p), &place, e, &Look { way: mat, uv: &uv, kerb: mat }, ground).unwrap_or_else(|s| { fine = false; s }));
        anyhow::ensure!(fine, "no footway there");
        return Ok(());
    }
    let (mat, slab) = if e.kind == Kind::Road { (0, None) } else {
        crate::surfaces::keep(tex_dir, SLAB_FILE, slab_picture)?;
        (mesh.material(Some(tex_dir.join(SLAB_FILE))), Some(|p: DVec2| { let (s, x) = place.of(p); DVec2::new(s / 3.0 + 0.5, x / 3.0) }))
    };
    let uv: &dyn Fn(DVec2) -> DVec2 = match &slab { Some(f) => f, None => asphalt_uv };
    let mut fine = true;
    reshaped(mesh, |m, s| entrance(s, &|p| m.roadway_z(p), &place, e, &Look { way: mat, uv, kerb }, ground).unwrap_or_else(|s| { fine = false; s }));
    anyhow::ensure!(fine, "no footway there");
    Ok(())
}

/// The ramps' picture put into `dir`.
pub(crate) fn keep(dir: &Path) -> anyhow::Result<()> {
    crate::surfaces::keep(dir, RAMP_FILE, ramp_picture)
}

/// Worn concrete with grooves across the way up, and the yellow tiles with studs at its foot.
fn ramp_picture() -> image::RgbaImage {
    use crate::surfaces::{blots, concrete_at, mix, paint};
    paint(512, 512, |u, v| {
        let grain = blots(u, v, 150, 150, 92) - 0.5;
        let mut c = mix(concrete_at(u, v, 93), [0.60, 0.59, 0.565], 0.45);
        // (its edge, smoothed by the trowel; grooves 6 cm apart)
        let edge = u.min(1.0 - u);
        if edge > 0.05 && v > 0.42 && v < 0.95 {
            let g = (v * 22.0).fract();
            c = c.map(|k| k + if g < 0.16 { -0.13 } else if g < 0.28 { 0.035 } else { 0.0 });
        }
        if (0.045..0.955).contains(&u) && (0.03..0.37).contains(&v) {
            // three rows of tiles 23 cm a side, five studs each way
            let (tu, tv) = ((u - 0.045) / 0.91 * 6.0, (v - 0.03) / 0.34 * 2.0);
            let (a, b) = (tu.fract(), tv.fract());
            let worn = (blots(u, v, 9, 9, 94) - 0.5) * 0.10 + (blots(tu.floor() / 6.0, tv.floor() / 2.0, 7, 7, 95) - 0.5) * 0.06;
            c = [0.80 + worn, 0.62 + worn, 0.13 + worn * 0.5];
            if a.min(1.0 - a).min(b.min(1.0 - b)) < 0.018 { c = [0.36, 0.33, 0.27] } else {
                let (x, y) = ((a * 5.0).fract() - 0.5, (b * 5.0).fract() - 0.5);
                let d = (x * x + y * y).sqrt();
                if d < 0.30 { let l = (-(x + y) * 0.5).clamp(-0.2, 0.2); c = c.map(|k| k + 0.05 + l * 0.5) } else if d < 0.37 { c = c.map(|k| k * 0.78) }
            }
        }
        (c.map(|k| k + grain * 0.05), 1.0)
    })
}

/// Three metres of smoothed concrete in slabs, with the tracks of tyres.
fn slab_picture() -> image::RgbaImage {
    use crate::surfaces::{blots, concrete_at, mix, paint};
    paint(1024, 1024, |u, v| {
        let mut c = mix(concrete_at(u, v, 96), [0.57, 0.56, 0.535], 0.5);
        for t in [0.24f32, 0.76] { let d = ((u - t).abs() / 0.10).min(1.0); c = c.map(|k| k - (1.0 - d) * (0.035 + (blots(u, v, 6, 14, 97) - 0.5) * 0.05)) }
        let joint = [u, v].into_iter().map(|t| { let f = (t * 2.0).fract(); f.min(1.0 - f) }).fold(1.0, f32::min);
        if joint < 0.007 { c = c.map(|k| k - 0.19) }
        (c.map(|k| k + (blots(u, v, 260, 260, 98) - 0.5) * 0.05), 1.0)
    })
}

/// A kerb's stones a metre long: their top above, their face below.
fn kerb_picture() -> image::RgbaImage {
    use crate::surfaces::{blots, concrete_at, mix, paint};
    paint(512, 128, |u, v| {
        let mut c = mix(concrete_at(u, v * 0.25, 99), [0.66, 0.65, 0.62], 0.4);
        if (u * 2.0).fract().min(1.0 - (u * 2.0).fract()) < 0.008 { c = c.map(|k| k - 0.24) }
        if v > 0.5 { let d = (v - 0.5) * 2.0; c = c.map(|k| k - 0.05 - d * d * 0.16) }
        (c.map(|k| k + (blots(u, v, 120, 30, 91) - 0.5) * 0.06), 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight street along x: roadway 8 m, a kerb 15 cm high and 3 m of footway to the north.
    fn street() -> Vec<(Vec<Vert>, u8)> {
        let q = |p: [[f64; 3]; 4], n: DVec3, t: u8| (p.map(|p| (DVec3::from(p), n, DVec2::ZERO)).to_vec(), t);
        vec![
            q([[-10.0, -4.0, 0.1], [10.0, -4.0, 0.1], [10.0, 4.0, 0.1], [-10.0, 4.0, 0.1]], DVec3::Z, 0),
            q([[-10.0, 4.0, 0.1], [10.0, 4.0, 0.1], [10.0, 4.0, 0.25], [-10.0, 4.0, 0.25]], DVec3::NEG_Y, 1),
            q([[-10.0, 4.0, 0.25], [10.0, 4.0, 0.25], [10.0, 7.0, 0.25], [-10.0, 7.0, 0.25]], DVec3::Z, 2),
        ]
    }

    fn road(p: DVec2) -> Option<f64> {
        (p.y.abs() <= 4.0 && p.x.abs() <= 10.0).then_some(0.1)
    }

    fn top(s: &[(Vec<Vert>, u8)], x: f64, y: f64) -> f64 {
        s.iter().filter(|q| normal(&q.0).z > 0.3).filter_map(|q| height(&q.0, DVec2::new(x, y))).fold(f64::MIN, f64::max)
    }

    fn flat(s: &[(Vec<Vert>, u8)]) -> f64 {
        s.iter().map(|q| area(&q.0.iter().map(|v| (v.0.truncate().extend(0.0), v.1, v.2)).collect::<Vec<_>>())).sum()
    }

    #[test]
    fn a_ramp_goes_up_from_the_roadway() {
        let s = ramps(street(), &road, &[(DVec2::new(1.0, 3.0), DVec2::Y), (DVec2::new(1.5, 3.0), DVec2::Y)], &9);
        assert!((flat(&s) - flat(&street())).abs() < 1e-6, "nothing lost, nothing twice");
        assert!((top(&s, 1.0, 4.1) - 0.12).abs() < 1e-6 && (top(&s, 1.0, 5.51) - 0.25).abs() < 1e-6);
        let half = top(&s, 1.0, 4.825);
        assert!((half - 0.185).abs() < 1e-3, "{half}");
        assert!((top(&s, 2.05, 4.1) - 0.185).abs() < 1e-3, "its side: {}", top(&s, 2.05, 4.1));
        assert!((top(&s, 2.4, 4.1) - 0.25).abs() < 1e-6 && (top(&s, -0.4, 4.1) - 0.25).abs() < 1e-6, "one of the two");
        assert!(s.iter().filter(|q| q.1 == 9).all(|q| q.0.iter().all(|v| (0.0..=1.0).contains(&v.2.x) && (0.0..=1.0).contains(&v.2.y))));
        assert!(s.iter().any(|q| q.1 == 9));
    }

    #[test]
    fn entrances_lower_the_footway_or_cut_it() {
        let k = Place::find(&road, DVec2::new(0.0, 3.3), DVec2::Y, 5.0).unwrap();
        let uv = |p: DVec2| p / 6.0;
        let look = Look { way: 7u8, uv: &uv, kerb: 8 };
        let e = Entry { out: 90.0, right: false, wide: 4.0, kind: Kind::Flat, into: 3.0 };
        let s = entrance(street(), &road, &k, &e, &look, &|_| 0.0).ok().unwrap();
        for y in [4.1, 5.5, 6.9] { assert!((top(&s, 1.9, y) - 0.12).abs() < 1e-6, "{y}: {}", top(&s, 1.9, y)) }
        assert!((top(&s, 3.05, 5.0) - 0.25).abs() < 1e-6);
        assert!((top(&s, 0.0, 9.9) - 0.05).abs() < 0.01, "down to the land: {}", top(&s, 0.0, 9.9));
        let s = entrance(street(), &road, &k, &Entry { kind: Kind::Road, ..e }, &look, &|_| 0.1).ok().unwrap();
        assert!((top(&s, 3.9, 4.05) - 0.1).abs() < 0.02, "wide at the kerb: {}", top(&s, 3.9, 4.05));
        assert!((top(&s, 3.9, 5.5) - 0.25).abs() < 0.01 && (top(&s, 1.9, 6.9) - 0.12).abs() < 0.01, "narrow beyond");
        assert!((top(&s, 2.07, 6.8) - 0.254).abs() < 1e-3, "its kerb");
        // (the old kerb does not stand across it)
        assert!(!s.iter().any(|q| q.1 == 1 && q.0.iter().map(|v| v.0.x).fold(f64::MAX, f64::min) < 3.0 && q.0.iter().map(|v| v.0.x).fold(f64::MIN, f64::max) > -3.0));
        assert!(s.iter().filter(|q| q.1 == 7).all(|q| normal(&q.0).z > 0.9), "faces up");
        // a street with no kerb and no footway: laid on, wider at the roadway, down to the land
        let s = entrance(vec![street().remove(0)], &road, &k, &Entry { kind: Kind::Earth, ..e }, &look, &|_| 0.0).ok().unwrap();
        assert!((top(&s, 0.0, 3.95) - 0.112).abs() < 0.02 && top(&s, 2.8, 4.02) > 0.0 && top(&s, 2.8, 5.9) < 0.0 && (top(&s, 0.0, 6.9) - 0.05).abs() < 0.02, "{}", top(&s, 0.0, 6.9));
        assert_eq!(Entry::read(e.words().trim().strip_prefix("entry=").unwrap()), Some(e));
    }

    /// `LOOK_OUT=dir`: the pictures.
    #[test]
    #[ignore]
    fn pictures_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        ramp_picture().save(format!("{out}/ramp.png")).unwrap();
        slab_picture().save(format!("{out}/slab.png")).unwrap();
        kerb_picture().save(format!("{out}/kerb.png")).unwrap();
    }
}
