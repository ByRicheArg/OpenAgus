//! Speed humps, raised crossings, dips and what is bolted down to slow the traffic: a piece of
//! road of its own (as a pedestrian crossing's is, see [`crate::crossing_insert`]) whose roadway
//! rises or sinks across its middle, or bears a rubber bump or rows of studs. The surface itself
//! does, so the wheels of a bus go over it, and the AI's lanes go up and down with it.

use super::*;
use crate::surfaces;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Long and gentle, with white bars over it and a line to stop at.
    Hump,
    /// Short and round, laid in fresh asphalt, white bars over it and a line to stop at.
    Round,
    /// Pieces of rubber, yellow and black, bolted down, with a post at each end.
    Rubber,
    /// Three rows of yellow studs.
    Studs,
    /// Flat on top, with a zebra crossing on it.
    Table,
    /// Sunk, in concrete: the water's way across a street.
    Dip,
    /// Holes broken into the asphalt, down to the stones.
    Holes,
    /// Holes filled up again: patches of newer asphalt, a little proud of the road.
    Patches,
}

impl Shape {
    pub const ALL: [Shape; 8] = [Shape::Hump, Shape::Round, Shape::Rubber, Shape::Studs, Shape::Table, Shape::Dip, Shape::Holes, Shape::Patches];

    fn word(self) -> &'static str {
        match self {
            Shape::Hump => "hump",
            Shape::Round => "round",
            Shape::Rubber => "rubber",
            Shape::Studs => "studs",
            Shape::Table => "table",
            Shape::Dip => "dip",
            Shape::Holes => "holes",
            Shape::Patches => "patches",
        }
    }
}

/// What it is and how high it rises, or how deep it goes (m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hump {
    pub shape: Shape,
    pub high: f64,
    /// Which holes or patches: no two places have the same.
    pub seed: u32,
}

/// A hole or a patch: its middle right of the road's and along it, half its width and half its
/// length, and how it lies.
struct Spot {
    at: DVec2,
    half: DVec2,
    turn: f64,
    seed: u32,
}

impl Spot {
    /// How far from its middle a place is, 1 at its edge.
    fn off(&self, x: f64, s: f64) -> f64 {
        let p = DVec2::from_angle(-self.turn).rotate(DVec2::new(x, s) - self.at) / self.half;
        p.length() / self.edge(p.y.atan2(p.x))
    }

    /// Its edge is broken: how far out it lies that way.
    fn edge(&self, a: f64) -> f64 {
        let k = self.seed as f64;
        1.0 + 0.10 * (a * 3.0 + k).sin() + 0.07 * (a * 5.0 + k * 1.7).sin() + 0.04 * (a * 9.0 + k * 2.3).sin()
    }

    /// A place on it, `out` of the way to its edge.
    fn point(&self, a: f64, out: f64) -> DVec2 {
        self.at + DVec2::from_angle(self.turn).rotate(DVec2::from_angle(a) * self.edge(a) * out * self.half)
    }
}

/// How high or deep they may be (m).
pub const HEIGHTS: std::ops::RangeInclusive<f64> = 0.03..=0.12;

/// The line that says a piece has the look they have now: one of an earlier version has it not.
pub const LOOK: &str = "openMapper hump: look 2\n";

/// How far in from the kerbs a hump is down on the road again, for the water to pass (m).
const GUTTER: f64 = 0.45;
/// What was drawn from is this high (m): the rubber's section and the studs.
const DRAWN: f64 = 0.05;

/// A corner: where, the way it faces, its picture's place.
type Vert = (DVec3, DVec3, DVec2);

impl Hump {
    pub fn new(shape: Shape) -> Hump {
        let high = match shape {
            Shape::Table | Shape::Round => 0.09,
            Shape::Rubber | Shape::Studs => 0.05,
            Shape::Hump | Shape::Dip => 0.07,
            Shape::Holes => 0.06,
            Shape::Patches => 0.015,
        };
        Hump { shape, high, seed: 0 }
    }

    pub(super) fn words(&self) -> String {
        format!(" hump={}:{:.3}{}", self.shape.word(), self.high, if self.seed > 0 { format!(":{}", self.seed) } else { String::new() })
    }

    pub(super) fn read(v: &str) -> Option<Hump> {
        let (s, h) = v.split_once(':')?;
        let (h, n) = h.split_once(':').unwrap_or((h, "0"));
        Some(Hump { shape: Shape::ALL.into_iter().find(|x| x.word() == s)?, high: h.parse().ok()?, seed: n.parse().ok()? })
    }

    /// Half its length along the road (m).
    fn half(&self) -> f64 {
        match self.shape {
            Shape::Hump => 1.85,
            Shape::Round => 1.0,
            Shape::Rubber => 0.175,
            Shape::Studs => 0.65,
            Shape::Table => 2.75,
            Shape::Dip => 1.6,
            Shape::Holes | Shape::Patches => 2.7,
        }
    }

    /// Whether it is holes or patches, here and there on the road.
    pub fn worn(&self) -> bool {
        matches!(self.shape, Shape::Holes | Shape::Patches)
    }

    /// The holes or patches, mostly where the wheels go. `lanes`: the lanes' middles.
    fn spots(&self, runs: &[(f64, f64, [bool; 2])], lanes: &[f64]) -> Vec<Spot> {
        let mut n = self.seed.wrapping_mul(2654435761).wrapping_add(12345);
        let mut dice = |a: f64, b: f64| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; a + (b - a) * (n % 10007) as f64 / 10007.0 };
        let holes = self.shape == Shape::Holes;
        let mut out: Vec<Spot> = Vec::new();
        for _ in 0..40 {
            if out.len() >= if holes { 3 * lanes.len().clamp(1, 3) } else { 2 * lanes.len().clamp(1, 3) } { break }
            let lane = lanes.get(dice(0.0, lanes.len() as f64 - 0.001) as usize).copied().unwrap_or(0.0);
            let half = if holes { DVec2::new(dice(0.18, 0.42), dice(0.22, 0.62)) } else { DVec2::new(dice(0.35, 0.75), dice(0.45, 1.3)) };
            let at = DVec2::new(lane + if dice(0.0, 1.0) < 0.5 { -0.9 } else { 0.9 } + dice(-0.3, 0.3), dice(-1.9, 1.9));
            let far = half.max_element() * 1.25;
            // (clear of the kerbs, of the piece's ends and of one another)
            if at.y.abs() + half.y * 1.25 > 2.6 || !runs.iter().any(|w| at.x - far > w.0 + 0.3 && at.x + far < w.1 - 0.3) || out.iter().any(|o| (o.at - at).length() < far + o.half.max_element() * 1.25) { continue }
            out.push(Spot { at, half, turn: if holes { dice(-0.6, 0.6) } else { dice(-0.05, 0.05) }, seed: 1 + dice(0.0, 997.0) as u32 });
        }
        out
    }

    /// How far the roadway lies off its height at a place of the worn road.
    fn worn_by(&self, spots: &[Spot], x: f64, s: f64) -> f64 {
        let wave = |t: f64| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        match self.shape {
            Shape::Holes => -self.high * spots.iter().map(|o| wave((1.0 - o.off(x, s)) / 0.38) * (0.7 + 0.3 * (o.seed % 7) as f64 / 6.0)).fold(0.0, f64::max),
            Shape::Patches => self.high * spots.iter().map(|o| { let p = DVec2::from_angle(-o.turn).rotate(DVec2::new(x, s) - o.at); let e = (o.half - p.abs()).min_element(); wave(e / 0.07) * (0.75 + 0.25 * (p.x * 4.0 + o.seed as f64).sin()) }).fold(0.0, f64::max),
            _ => 0.0,
        }
    }

    /// Whether the roadway itself rises or sinks.
    fn bends(&self) -> bool {
        !matches!(self.shape, Shape::Rubber | Shape::Studs)
    }

    /// How far the roadway is off its height `along` m from the middle.
    pub fn rise(&self, along: f64) -> f64 {
        let (a, l) = (along.abs(), self.half());
        if a >= l || !self.bends() {
            return 0.0;
        }
        let wave = |t: f64| 0.5 + 0.5 * (t * std::f64::consts::PI).cos();
        match self.shape {
            Shape::Hump => self.high * wave(a / l),
            // (an arc: its edge is felt)
            Shape::Round => self.high * (1.0 - (a / l).powi(2)),
            // (a ramp of a little over a metre up to the flat top)
            Shape::Table => self.high * if a < 1.6 { 1.0 } else { wave((a - 1.6) / (l - 1.6)) },
            Shape::Dip => -self.high * wave(a / l),
            // (they are here and there: see `worn_by`; the lanes stay level)
            Shape::Rubber | Shape::Studs | Shape::Holes | Shape::Patches => 0.0,
        }
    }

    /// The road's lines taken off where it lies.
    pub(super) fn clear(&self, marks: &mut Vec<Mark>, plate: &PlateFrame) {
        let Some(g) = plate.arms.first() else { return };
        let (d, l) = (roads::dir(g.out), self.half());
        if matches!(self.shape, Shape::Rubber | Shape::Studs | Shape::Holes | Shape::Patches) {
            return;
        }
        for m in std::mem::take(marks) {
            let (sa, sb) = (m.a.dot(d), m.b.dot(d));
            if sa.max(sb) <= -l || sa.min(sb) >= l {
                marks.push(m);
                continue;
            }
            let at = |s: f64| m.a.lerp(m.b, (s - sa) / (sb - sa));
            for (from, to) in [(sa.min(sb), -l), (l, sa.max(sb))] {
                if to - from > 0.05 {
                    marks.push(Mark { a: at(from), b: at(to), ..m });
                }
            }
        }
    }

    /// Paint it, and bend the roadway, its paint and the lanes on it, or lay on it what is bolted
    /// down.
    pub(super) fn shape(&self, mesh: &mut Mesh, recs: &mut Vec<PathRec>, plate: &PlateFrame, median: Option<&median::Median>, tex_dir: &Path) {
        let Some(g) = plate.arms.first() else { return };
        let (d, r) = (roads::dir(g.out), roads::right(g.out));
        // the roadway from kerb to kerb, in two where a boulevard parts it: from, to, and whether
        // a footway lies beyond each
        let runs: Vec<(f64, f64, [bool; 2])> = match median.map(|m| m.beside(DVec2::ZERO)) {
            Some((q, _, half)) => vec![(-g.left_w, q.dot(r) - half, [true, false]), (q.dot(r) + half, g.right_w, [false, true])],
            None => vec![(-g.left_w, g.right_w, [true, true])],
        };
        let runs: Vec<_> = runs.into_iter().filter(|w| w.1 - w.0 > 1.0).collect();
        let l = self.half();
        let spots = if self.worn() {
            let mut xs: Vec<f64> = plate.lanes.iter().filter(|l| l.arm == 0 && l.kind == 0).map(|l| l.pos.truncate().dot(r)).collect();
            xs.sort_by(f64::total_cmp);
            self.spots(&runs, &xs)
        } else { Vec::new() };
        let place = |p: DVec2| r * p.x + d * p.y;
        match self.shape {
            Shape::Holes => {
                let bed = mesh.material(picture(tex_dir, "om_hole_bed.png", bed));
                let wall = mesh.material(picture(tex_dir, "om_hole_side.png", side));
                let rim = mesh.material(picture(tex_dir, "om_hole_rim.png", broken));
                const N: usize = 18;
                for o in &spots {
                    for i in 0..N {
                        let (a, b) = (std::f64::consts::TAU * i as f64 / N as f64, std::f64::consts::TAU * (i + 1) as f64 / N as f64);
                        for (shape, mat) in [(vec![o.at, o.point(a, 0.76), o.point(b, 0.76)], bed), (vec![o.point(a, 0.76), o.point(a, 0.95), o.point(b, 0.95), o.point(b, 0.76)], wall), (vec![o.point(a, 0.95), o.point(a, 1.13), o.point(b, 1.13), o.point(b, 0.95)], rim)] {
                            let from = mesh.verts.len();
                            mesh.paint_poly(&shape.into_iter().map(place).collect::<Vec<_>>(), mat);
                            lay_picture(mesh, from, d, r, 1.2);
                        }
                    }
                }
            }
            Shape::Patches => {
                let new = mesh.material(picture(tex_dir, "om_patch.png", patch));
                let seam = mesh.material(picture(tex_dir, "om_patch_seam.png", seam));
                for o in &spots {
                    let c = |x: f64, s: f64| place(o.at + DVec2::from_angle(o.turn).rotate(DVec2::new(x, s)));
                    let (w, h, e) = (o.half.x, o.half.y, 0.035);
                    for (q, mat) in [([c(-w + e, -h + e), c(w - e, -h + e), c(w - e, h - e), c(-w + e, h - e)], new), ([c(-w, -h), c(w, -h), c(w, -h + e), c(-w, -h + e)], seam), ([c(-w, h - e), c(w, h - e), c(w, h), c(-w, h)], seam), ([c(-w, -h + e), c(-w + e, -h + e), c(-w + e, h - e), c(-w, h - e)], seam), ([c(w - e, -h + e), c(w, -h + e), c(w, h - e), c(w - e, h - e)], seam)] {
                        let from = mesh.verts.len();
                        mesh.paint_poly(&q, mat);
                        lay_picture(mesh, from, d, r, 1.5);
                    }
                }
            }
            Shape::Hump => {
                let white = mesh.material(picture(tex_dir, "om_hump_white.png", white));
                for w in &runs {
                    for (a, b) in bars(w.0 + 0.3, w.1 - 0.3, 0.45, 0.50) {
                        strip(mesh, d, r, (a, b), (-l + 0.12, l - 0.12), white, 2.0);
                    }
                }
                self.stop_lines(mesh, plate, &runs, l + 0.75, white);
            }
            Shape::Round => {
                let white = mesh.material(picture(tex_dir, "om_hump_white.png", white));
                let tar = mesh.material(picture(tex_dir, "om_hump_tar.png", tar));
                for w in &runs {
                    let mut x = w.0 + 0.06;
                    for (a, b) in bars(w.0 + 0.3, w.1 - 0.3, 0.36, 0.40) {
                        strip(mesh, d, r, (x, a), (-l, l), tar, 1.5);
                        strip(mesh, d, r, (a, b), (-l + 0.04, l - 0.04), white, 2.0);
                        x = b;
                    }
                    strip(mesh, d, r, (x, w.1 - 0.06), (-l, l), tar, 1.5);
                }
                self.stop_lines(mesh, plate, &runs, l + 0.95, white);
            }
            Shape::Table => {
                // (the ramps marked with teeth that point up)
                let white = mesh.material(picture(tex_dir, "om_hump_white.png", white));
                for w in &runs {
                    for (a, b) in bars(w.0 + 0.2, w.1 - 0.2, 0.55, 0.35) {
                        for sg in [-1.0, 1.0] {
                            let from = mesh.verts.len();
                            mesh.paint_poly(&[r * a + d * (sg * 2.65), r * b + d * (sg * 2.65), r * ((a + b) / 2.0) + d * (sg * 1.72)], white);
                            lay_picture(mesh, from, d, r, 2.0);
                        }
                    }
                }
            }
            Shape::Dip => {
                let cement = mesh.material(picture(tex_dir, "om_dip_cement.png", || surfaces::paint(512, 512, |u, v| (surfaces::mix(surfaces::concrete_at(u, v, 61), [0.57, 0.56, 0.535], 0.62).map(|c| c * 1.04 + (surfaces::blots(u, v, 200, 200, 62) - 0.5) * 0.07), 1.0))));
                for w in &runs {
                    strip(mesh, d, r, (w.0, w.1), (-l, l), cement, 3.0);
                }
            }
            Shape::Rubber => return self.rubber(mesh, d, r, &runs, tex_dir),
            Shape::Studs => return self.studs(mesh, d, r, &runs, tex_dir),
        }
        // the roadway's height, level or on a slope
        let ends: Vec<(f64, f64)> = plate.arms.iter().map(|g| (g.end.truncate().dot(d), g.end.z + g.road_z)).collect();
        let base = |s: f64| match ends[..] {
            [(a, za), (b, zb), ..] if (b - a).abs() > 0.1 => za + (zb - za) * ((s - a) / (b - a)),
            _ => ends[0].1,
        };
        // (a hump comes down again before the kerbs; a table and a dip go from one to the other)
        let gutter = matches!(self.shape, Shape::Hump | Shape::Round);
        let side = |x: f64| {
            if !gutter {
                return 1.0;
            }
            runs.iter().map(|w| { let t = ((x - w.0).min(w.1 - x) / GUTTER).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }).fold(0.0, f64::max)
        };
        let n = (l * 2.0 / if self.worn() { 0.11 } else { 0.185 }).round() as usize;
        let cuts: Vec<f64> = (0..=n).map(|i| -l + 2.0 * l * i as f64 / n as f64).collect();
        let mut across: Vec<f64> = if gutter { runs.iter().flat_map(|w| (0..=3).flat_map(|k| { let t = GUTTER * k as f64 / 3.0; [w.0 + t, w.1 - t] })).collect() } else { Vec::new() };
        // (the road cut finer where they are)
        for o in &spots {
            let (a, b) = (o.at.x - o.half.max_element() * 1.3, o.at.x + o.half.max_element() * 1.3);
            let k = ((b - a) / 0.10).ceil() as usize;
            across.extend((0..=k).map(|i| a + (b - a) * i as f64 / k as f64));
        }
        across.sort_by(f64::total_cmp);
        across.dedup_by(|a, b| (*a - *b).abs() < 0.04);
        let up = |s: f64, x: f64| if self.worn() { self.worn_by(&spots, x, s) } else { self.rise(s) * side(x) };
        let (along, aside) = (|p: DVec3| p.truncate().dot(d), |p: DVec3| p.truncate().dot(r));
        for (idx, mat) in std::mem::take(&mut mesh.tris) {
            let corners: Vec<Vert> = idx.iter().map(|i| { let v = mesh.verts[*i]; (DVec3::from(v.0), DVec3::from(v.1), DVec2::from(v.2)) }).collect();
            let on = |c: &Vert| c.0.z <= base(along(c.0)) + 0.04;
            let (lo, hi) = corners.iter().fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(along(c.0)), b.max(along(c.0))));
            // (the footways, a boulevard's top, and what lies clear of it, stay as they are)
            if !corners.iter().any(on) || hi <= -l || lo >= l {
                mesh.tris.push((idx, mat));
                continue;
            }
            for piece in sliced(&corners, DVec2::ZERO, d, &cuts).iter().flat_map(|p| sliced(p, DVec2::ZERO, r, &across)) {
                let first = mesh.verts.len();
                for c in &piece {
                    let (s, x) = (along(c.0), aside(c.0));
                    let (mut p, mut nrm) = (c.0, c.1);
                    if on(c) {
                        p.z += up(s, x);
                        if nrm.z > 0.7 {
                            let (ds, dx) = ((up(s + 0.02, x) - up(s - 0.02, x)) / 0.04, (up(s, x + 0.02) - up(s, x - 0.02)) / 0.04);
                            nrm = (nrm - (d * ds + r * dx).extend(0.0)).normalize();
                        }
                    }
                    mesh.verts.push((p.to_array(), nrm.to_array(), c.2.to_array()));
                }
                for n in 1..piece.len() - 1 {
                    mesh.tris.push(([first, first + n, first + n + 1], mat));
                }
            }
        }
        // the lanes over it
        for rec in std::mem::take(recs) {
            let at = |t: f64| rec.seg.point(rec.seg.length * t).dot(d);
            let z = |t: f64| rec.z0 + (rec.z1 - rec.z0) * t;
            let flat = (0..=20).all(|i| { let t = i as f64 / 20.0; self.rise(at(t)).abs() < 1e-9 || z(t) > base(at(t)) + 0.06 });
            if flat {
                recs.push(rec);
                continue;
            }
            let n = (rec.seg.length / 0.4).ceil().max(1.0) as usize;
            for i in 0..n {
                let (a, b) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                recs.push(PathRec { seg: rec.seg.piece(rec.seg.length * a, rec.seg.length * b), z0: z(a) + self.rise(at(a)), z1: z(b) + self.rise(at(b)), ..rec });
            }
        }
    }

    /// Before it, over the lanes that come to it from either side: where one stops.
    fn stop_lines(&self, mesh: &mut Mesh, plate: &PlateFrame, runs: &[(f64, f64, [bool; 2])], off: f64, mat: usize) {
        let Some(first) = plate.arms.first() else { return };
        let (d, r) = (roads::dir(first.out), roads::right(first.out));
        for (n, g) in plate.arms.iter().enumerate().take(2) {
            let xs = |incoming: bool| plate.lanes.iter().filter(|l| l.arm == n && l.kind == 0 && l.incoming == incoming).map(|l| l.pos.truncate().dot(r)).collect::<Vec<f64>>();
            let (ins, outs) = (xs(true), xs(false));
            let s = g.end.truncate().dot(d).signum() * off;
            for w in runs {
                let mine: Vec<f64> = ins.iter().copied().filter(|x| *x > w.0 && *x < w.1).collect();
                if mine.is_empty() {
                    continue;
                }
                let (lo, hi) = mine.iter().fold((f64::MAX, f64::MIN), |e, x| (e.0.min(*x), e.1.max(*x)));
                // (to the kerb, or half way to the lane the other way)
                let a = outs.iter().filter(|x| **x < lo).map(|x| (x + lo) / 2.0 + 0.12).fold(w.0 + 0.3, f64::max);
                let b = outs.iter().filter(|x| **x > hi).map(|x| (x + hi) / 2.0 - 0.12).fold(w.1 - 0.3, f64::min);
                if b - a > 0.5 {
                    strip(mesh, d, r, (a, b), (s - 0.18, s + 0.18), mat, 2.0);
                }
            }
        }
    }

    /// Pieces half a metre long, yellow and black by turns, from kerb to kerb.
    fn rubber(&self, mesh: &mut Mesh, d: DVec2, r: DVec2, runs: &[(f64, f64, [bool; 2])], tex_dir: &Path) {
        let mats = [("om_rubber_black.png", false), ("om_rubber_yellow.png", true)].map(|(n, y)| mesh.material(picture(tex_dir, n, || rubber(y))));
        let post = mesh.material(picture(tex_dir, "om_post_yellow.png", post));
        let k = self.high / DRAWN;
        // its section along the road: from the middle, high, and the way it faces there
        let sect: Vec<(f64, f64)> = [(-0.175, 0.0), (-0.168, 0.011), (-0.125, 0.034), (-0.07, 0.047), (0.0, 0.05), (0.07, 0.047), (0.125, 0.034), (0.168, 0.011), (0.175, 0.0)].map(|(s, z)| (s, z * k)).to_vec();
        let ground = |mesh: &Mesh, x: f64, s: f64| { let q = r * x + d * s; q.extend(mesh.roadway_z(q).unwrap_or(0.0)) };
        for w in runs {
            let (a, b) = (w.0 + if w.2[0] { 0.42 } else { 0.18 }, w.1 - if w.2[1] { 0.42 } else { 0.18 });
            let n = (((b - a) / 0.5).round() as usize).max(2);
            let x = |i: usize| a + (b - a) * i as f64 / n as f64;
            // (across the road, how high of the whole: each end slopes down)
            let mut at: Vec<(f64, f64, f64)> = vec![(a, 0.12, 0.0)];
            for i in 0..n {
                let (p, q) = (x(i), x(i + 1));
                if i == 0 { at.push((p + 0.07, 1.0, 0.14)) }
                if i > 0 { at.push((p, 1.0, i as f64)) }
                if i + 1 == n { at.push((q - 0.07, 1.0, n as f64 - 0.14)); at.push((q, 0.12, n as f64)) }
            }
            for pair in at.windows(2) {
                let ((x0, h0, u0), (x1, h1, u1)) = (pair[0], pair[1]);
                let mat = mats[((u0 + u1) / 2.0) as usize % 2];
                let whole = ((u0 + u1) / 2.0).floor();
                for (j, s) in sect.windows(2).enumerate() {
                    let face = |s0: (f64, f64), s1: (f64, f64)| { let (dy, dz) = (s1.0 - s0.0, s1.1 - s0.1); (d * -dz).extend(dy).normalize() };
                    let own = face(s[0], s[1]);
                    let before = if j > 0 { (own + face(sect[j - 1], s[0])).normalize() } else { own };
                    let after = if j + 2 < sect.len() { (own + face(s[1], sect[j + 2])).normalize() } else { own };
                    let v = |x: f64, h: f64, u: f64, q: (f64, f64), n: DVec3| (ground(mesh, x, q.0) + DVec3::Z * (q.1 * h - 0.002), n, DVec2::new(u - whole, (q.0 + 0.175) / 0.35));
                    let c = [v(x0, h0, u0, s[0], before), v(x1, h1, u1, s[0], before), v(x0, h0, u0, s[1], after), v(x1, h1, u1, s[1], after)];
                    quad(mesh, c, mat);
                }
            }
            // the ends closed
            for (x, h, n) in [(a, 0.12, -r), (b, 0.12, r)] {
                let c = |q: (f64, f64)| ground(mesh, x, q.0) + DVec3::Z * (q.1 * h - 0.002);
                let ring: Vec<DVec3> = sect.iter().map(|q| c(*q)).collect();
                for i in 1..ring.len() - 1 {
                    mesh.tri([ring[0], ring[i], ring[i + 1]], [[0.1, 0.1], [0.12, 0.1], [0.12, 0.12]], n.extend(0.0), mats[0]);
                }
            }
            for x in [w.2[0].then_some(w.0 + 0.2), w.2[1].then_some(w.1 - 0.2)].into_iter().flatten() {
                let foot = ground(mesh, x, 0.0);
                turned(mesh, foot, &[(0.10, 0.0), (0.10, 0.018), (0.058, 0.032), (0.041, 0.07), (0.041, 0.70), (0.034, 0.738), (0.0, 0.745)], 10, post, |_, z, t| [t * 2.0, 1.0 - z / 0.75]);
            }
        }
    }

    /// Three rows of them across, half a metre from one to the next.
    fn studs(&self, mesh: &mut Mesh, d: DVec2, r: DVec2, runs: &[(f64, f64, [bool; 2])], tex_dir: &Path) {
        let mat = mesh.material(picture(tex_dir, "om_stud_yellow.png", stud));
        const R: f64 = 0.125;
        let k = self.high / DRAWN;
        let dome = [(R, 0.0), (R * 0.97, 0.012), (R * 0.80, 0.031), (R * 0.52, 0.045), (R * 0.30, 0.050), (0.0, 0.051)].map(|(r, z)| (r, z * k));
        for w in runs {
            let (a, b) = (w.0 + 0.35, w.1 - 0.35);
            let n = ((b - a) / 0.5).floor().max(1.0) as usize;
            for i in 0..=n {
                for row in [-1.0, 0.0, 1.0] {
                    let q = r * (a + (b - a) * i as f64 / n as f64) + d * (row * 0.52);
                    let foot = q.extend(mesh.roadway_z(q).unwrap_or(0.0));
                    turned(mesh, foot, &dome, 10, mat, |at, _, _| [0.5 + at.dot(r) / (2.0 * R), 0.5 - at.dot(d) / (2.0 * R)]);
                }
            }
        }
    }
}

/// The bottom of a hole: the stones the asphalt lay on, and the earth between them.
fn bed() -> image::RgbaImage {
    surfaces::paint(512, 512, |u, v| {
        let (stone, size) = (surfaces::blots(u, v, 84, 84, 71), surfaces::blots(u, v, 170, 170, 72));
        let damp = surfaces::cloud(u, v, 4, 4, 74);
        let earth = [0.235, 0.215, 0.19].map(|c| c * (0.7 + 0.5 * damp));
        let k = 0.21 + 0.17 * size + (surfaces::cloud(u, v, 5, 4, 73) - 0.5) * 0.12;
        let t = ((stone - 0.50) * 5.0).clamp(0.0, 1.0);
        (surfaces::mix(earth, [k * 1.01, k * 0.99, k * 0.95], t * 0.8), 1.0)
    })
}

/// Its side: the asphalt's thickness, in the shade.
fn side() -> image::RgbaImage {
    surfaces::paint(256, 256, |u, v| { let k = 0.085 + surfaces::blots(u, v, 60, 60, 85) * 0.075; ([k * 1.03, k, k * 0.95], 1.0) })
}

/// Its edge: old asphalt broken off, its stones bare.
fn broken() -> image::RgbaImage {
    surfaces::paint(512, 512, |u, v| {
        let (a, b) = (surfaces::blots(u, v, 90, 90, 81), surfaces::blots(u, v, 190, 190, 82));
        let crack = (surfaces::cloud(u, v, 9, 4, 83) - 0.5).abs() < 0.018;
        let k = if crack { 0.12 } else { 0.225 + (a - 0.5) * 0.10 + if b > 0.88 { 0.10 } else { 0.0 } };
        ([k * 1.02, k, k * 0.96], 1.0)
    })
}

/// Newer asphalt, darker than the road.
fn patch() -> image::RgbaImage {
    surfaces::paint(512, 512, |u, v| {
        let g = surfaces::blots(u, v, 200, 200, 91);
        let k = 0.205 + (surfaces::cloud(u, v, 4, 4, 92) - 0.5) * 0.08 + (g - 0.5) * 0.07 + if g > 0.92 { 0.05 } else { 0.0 };
        ([k, k, k * 1.02], 1.0)
    })
}

/// The tar its edge is shut with.
fn seam() -> image::RgbaImage {
    surfaces::paint(128, 128, |u, v| { let k = 0.115 + surfaces::cloud(u, v, 6, 3, 95) * 0.06; ([k, k, k * 1.04], 1.0) })
}

/// Where bars `wide` with `gap` between go from `a` to `b`, as many as there is room for.
fn bars(a: f64, b: f64, wide: f64, gap: f64) -> Vec<(f64, f64)> {
    let n = ((b - a + gap) / (wide + gap)).floor().max(1.0);
    let from = (a + b) / 2.0 - (n * (wide + gap) - gap) / 2.0;
    (0..n as usize).map(|i| from + i as f64 * (wide + gap)).map(|x| (x, x + wide)).collect()
}

/// A stretch of the roadway painted, `x` across and `s` along it, its picture `per` m to a side.
fn strip(mesh: &mut Mesh, d: DVec2, r: DVec2, x: (f64, f64), s: (f64, f64), mat: usize, per: f64) {
    if x.1 - x.0 < 0.01 {
        return;
    }
    let from = mesh.verts.len();
    mesh.paint_poly(&[r * x.0 + d * s.0, r * x.1 + d * s.0, r * x.1 + d * s.1, r * x.0 + d * s.1], mat);
    lay_picture(mesh, from, d, r, per);
}

/// The corners made since `from` given their picture as it lies on the road.
fn lay_picture(mesh: &mut Mesh, from: usize, d: DVec2, r: DVec2, per: f64) {
    for v in &mut mesh.verts[from..] {
        let p = DVec2::new(v.0[0], v.0[1]);
        v.2 = [p.dot(r) / per, p.dot(d) / per];
    }
}

/// A flat shape cut in pieces at `cuts` from `from` along `dir`.
pub(super) fn sliced(poly: &[Vert], from: DVec2, dir: DVec2, cuts: &[f64]) -> Vec<Vec<Vert>> {
    if cuts.is_empty() {
        return vec![poly.to_vec()];
    }
    let at = |p: DVec3| (p.truncate() - from).dot(dir);
    let (lo, hi) = poly.iter().fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(at(c.0)), b.max(at(c.0))));
    // (one that stands along the cuts, a kerb's face, is in one piece)
    if hi - lo < 1e-3 {
        return vec![poly.to_vec()];
    }
    let slab = |s: f64| cuts.iter().filter(|c| s > **c + 1e-9).count();
    (slab(lo + 1e-7)..=slab((hi - 1e-7).max(lo + 1e-7)))
        .filter_map(|k| {
            let mut p = poly.to_vec();
            if k > 0 {
                p = signals::clip(&p, from, dir, cuts[k - 1], true);
            }
            if k < cuts.len() && p.len() >= 3 {
                p = signals::clip(&p, from, dir, cuts[k], false);
            }
            (p.len() >= 3).then_some(p)
        })
        .collect()
}

/// Four corners (two by two) with a facing each.
fn quad(mesh: &mut Mesh, c: [Vert; 4], mat: usize) {
    let base = mesh.verts.len();
    mesh.verts.extend(c.iter().map(|v| (v.0.to_array(), v.1.to_array(), v.2.to_array())));
    for t in [[0, 1, 2], [1, 3, 2]] {
        let face = (c[t[1]].0 - c[t[0]].0).cross(c[t[2]].0 - c[t[0]].0);
        if face.length() < 1e-10 {
            continue;
        }
        let t = if face.dot(c[t[0]].1 + c[t[1]].1 + c[t[2]].1) >= 0.0 { t } else { [t[0], t[2], t[1]] };
        mesh.tris.push((t.map(|i| base + i), mat));
    }
}

/// A body turned round an upright line at `foot`: `rings` its radius and height from below up.
fn turned(mesh: &mut Mesh, foot: DVec3, rings: &[(f64, f64)], sides: usize, mat: usize, uv: impl Fn(DVec2, f64, f64) -> [f64; 2]) {
    let slope = |i: usize| {
        let of = |a: (f64, f64), b: (f64, f64)| DVec2::new(b.1 - a.1, a.0 - b.0).normalize_or_zero();
        let mut n = DVec2::ZERO;
        if i > 0 { n += of(rings[i - 1], rings[i]) }
        if i + 1 < rings.len() { n += of(rings[i], rings[i + 1]) }
        n.normalize_or(DVec2::Y)
    };
    let at = |i: usize, j: usize| -> Vert {
        let t = j as f64 / sides as f64;
        let way = roads::dir(t * 360.0);
        let n = slope(i);
        (foot + (way * rings[i].0).extend(rings[i].1), (way * n.x).extend(n.y), DVec2::from(uv(way * rings[i].0, rings[i].1, t)))
    };
    for i in 0..rings.len() - 1 {
        for j in 0..sides {
            quad(mesh, [at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j + 1)], mat);
        }
    }
}

fn picture(dir: &Path, name: &str, make: impl FnOnce() -> image::RgbaImage) -> Option<PathBuf> {
    surfaces::keep(dir, name, make).ok().map(|_| dir.join(name))
}

/// White road paint some years old: rubbed thin where the wheels go, the asphalt's grain in it.
fn white() -> image::RgbaImage {
    surfaces::paint(512, 512, |u, v| {
        let k = 0.80 + (surfaces::cloud(u, v, 4, 4, 11) - 0.5) * 0.16 + (surfaces::blots(u, v, 170, 170, 12) - 0.5) * 0.10;
        let worn = surfaces::cloud(u, v, 9, 4, 13) * 0.62 + surfaces::blots(u, v, 200, 200, 14) * 0.38;
        (surfaces::mix([k, k, k * 0.965], [0.27, 0.27, 0.275], (worn - 0.655) * 9.0), 1.0)
    })
}

/// Asphalt laid not long ago: near black, coarse.
fn tar() -> image::RgbaImage {
    surfaces::paint(512, 512, |u, v| {
        let grain = surfaces::blots(u, v, 210, 210, 21);
        let k = 0.155 + (surfaces::cloud(u, v, 4, 4, 22) - 0.5) * 0.07 + (grain - 0.5) * 0.10 + if grain > 0.9 { 0.07 } else { 0.0 };
        ([k, k, k * 1.03], 1.0)
    })
}

/// A piece half a metre long and 35 cm across: grooves crossing, four bolts, slots for the
/// reflectors.
fn rubber(yellow: bool) -> image::RgbaImage {
    surfaces::paint(512, 358, |u, v| {
        let (x, y) = (u * 0.5, v * 0.35);
        let dirt = surfaces::cloud(u, v, 5, 4, 31);
        let mut c = if yellow { surfaces::mix([0.93, 0.70, 0.07], [0.62, 0.47, 0.13], (dirt - 0.5) * 1.5) } else { [0.115 + (dirt - 0.5) * 0.08; 3] };
        let line = |t: f32| (1.0 - ((t.rem_euclid(1.0) - 0.5).abs() - 0.42).max(0.0) * 12.0).clamp(0.0, 1.0);
        let groove = line((x + y) / 0.045).min(line((x - y) / 0.045));
        c = c.map(|k| k * (0.72 + 0.28 * groove));
        for (bx, by) in [(0.10, 0.10), (0.40, 0.10), (0.10, 0.25), (0.40, 0.25)] {
            let r = ((x - bx).powi(2) + (y - by).powi(2)).sqrt();
            if r < 0.017 { c = if r < 0.009 { [0.34, 0.33, 0.32] } else { [0.05; 3] } }
        }
        for (sx, sy) in [(0.18, 0.055), (0.32, 0.055), (0.18, 0.295), (0.32, 0.295)] {
            let (a, b) = ((x - sx).abs(), (y - sy).abs());
            if a < 0.030 && b < 0.010 { c = if a < 0.024 && b < 0.006 { [0.80, 0.78, 0.72] } else { [0.05; 3] } }
        }
        let grit = surfaces::blots(u, v, 150, 110, 33) - 0.5;
        (c.map(|k| k + grit * 0.05), 1.0)
    })
}

/// A stud from above: yellow paint scraped by the tyres, and a reflector on each of its sides.
fn stud() -> image::RgbaImage {
    surfaces::paint(256, 256, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let r = (x * x + y * y).sqrt();
        let worn = surfaces::cloud(u, v, 7, 4, 41);
        let mut c = surfaces::mix([0.95, 0.76, 0.05], [0.60, 0.50, 0.28], (worn - 0.56) * 5.0);
        if r > 0.93 { c = c.map(|k| k * 0.55) }
        for (a, b) in [(x, y), (x, -y), (y, x), (y, -x)] {
            if b > 0.56 && b < 0.84 && a.abs() < 0.13 + (b - 0.56) * 0.25 {
                c = if b > 0.62 && b < 0.78 && a.abs() < 0.11 { [0.50, 0.40, 0.30] } else { [0.09, 0.08, 0.07] };
            }
        }
        (c, 1.0)
    })
}

/// A plastic post, its foot below: ribs at the bottom, three white bands above.
fn post() -> image::RgbaImage {
    surfaces::paint(64, 512, |u, v| {
        let z = 1.0 - v;
        let dirt = surfaces::cloud(u, v, 3, 4, 51);
        let mut c = surfaces::mix([0.96, 0.72, 0.04], [0.66, 0.50, 0.12], (dirt - 0.58) * 3.0);
        if [(0.50, 0.59), (0.65, 0.74), (0.80, 0.89)].iter().any(|b| z > b.0 && z < b.1) { c = [0.88 - (dirt - 0.5) * 0.2; 3] }
        if z > 0.12 && z < 0.42 && ((z - 0.12) / 0.035).fract() < 0.3 { c = c.map(|k| k * 0.62) }
        (c, 1.0)
    })
}
