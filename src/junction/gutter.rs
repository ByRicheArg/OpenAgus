//! Where the rain water crosses the mouth of a street at a corner: a shallow channel of concrete
//! that runs on along the kerb line of the street it follows, from the one corner to the next
//! (in Argentina, the `badén` of a corner). The roadway itself sinks there, so wheels feel it.
//! For the plates of the Roads tool, its joint ones and the street maker's junctions alike.

use super::*;

/// Half its width, and how deep its middle lies (m).
pub(crate) const HALF: f64 = 0.45;
const DEEP: f64 = 0.045;
/// At its ends, where the streets' own roadway begins, it comes up over this far, and it is as
/// narrow as a gutter (m).
const RUN_OUT: f64 = 1.4;
const NARROW: f64 = 0.17;
/// How the depth goes from the middle out: (part of the half width, part of the depth).
const SECTION: [(f64, f64); 4] = [(0.0, 1.0), (0.35, 0.70), (0.70, 0.22), (1.0, 0.0)];
/// The two streets either side of a mouth lie in line within this for the water to run on from
/// one to the other (degrees).
const IN_LINE: f64 = 50.0;
/// Its picture covers this much along it (m).
const PICTURE: f64 = 6.0;
pub(crate) const FILE: &str = "om_cuneta.png";

/// A corner of a surface: where, the way it faces, its picture's place.
pub(crate) type Vert = (DVec3, DVec3, DVec2);

/// Its middle line, and the side of it (1 right, -1 left, as it runs) the kerbs lie on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Channel {
    pts: Vec<DVec2>,
    kerb: f64,
}

/// A street out of the junction as the channels see it: its way out, and where its kerbs (left
/// and right, looking out) end.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    pub out: f64,
    pub left: DVec2,
    pub right: DVec2,
}

/// The streets next to `n` either way round: the one clockwise of it, and the other. None where
/// they do not run on into each other.
pub(crate) fn beside(outs: &[f64], n: usize) -> Option<(usize, usize)> {
    if outs.len() < 3 {
        return None;
    }
    let turn = |i: usize| roads::norm_deg(outs[i] - outs[n]).rem_euclid(360.0);
    let others = || (0..outs.len()).filter(|i| *i != n);
    let cw = others().min_by(|a, b| turn(*a).total_cmp(&turn(*b)))?;
    let ccw = others().max_by(|a, b| turn(*a).total_cmp(&turn(*b)))?;
    (cw != ccw && roads::signed_deg(outs[cw] - outs[ccw] - 180.0).abs() < IN_LINE).then_some((cw, ccw))
}

/// The streets the water crosses at a junction of these: those that come into the widest one that
/// runs on (of two alike, the one nearer to north, so that a town's all run one way).
pub(crate) fn crossed(streets: &[(f64, f64)]) -> Vec<usize> {
    let mut best: Option<(usize, usize, f64, f64)> = None;
    for i in 0..streets.len() {
        for j in i + 1..streets.len() {
            let off = roads::signed_deg(streets[i].0 - streets[j].0 - 180.0).abs();
            if off > 35.0 {
                continue;
            }
            let wide = streets[i].1.min(streets[j].1);
            let north = { let h = roads::norm_deg(streets[i].0).rem_euclid(180.0); h.min(180.0 - h) };
            if best.is_none_or(|b| wide > b.2 + 0.5 || (wide > b.2 - 0.5 && north < b.3 - 1.0)) {
                best = Some((i, j, wide, north));
            }
        }
    }
    let Some((i, j, ..)) = best else { return Vec::new() };
    let outs: Vec<f64> = streets.iter().map(|s| s.0).collect();
    (0..streets.len()).filter(|n| *n != i && *n != j && beside(&outs, *n).is_some()).collect()
}

/// The one across the mouth of street `n`.
pub(crate) fn across(sides: &[Side], n: usize) -> Option<Channel> {
    let outs: Vec<f64> = sides.iter().map(|s| s.out).collect();
    let (cw, ccw) = beside(&outs, n)?;
    // (from the one's kerb on this side to the other's; the mouth lies to the left of that way)
    let (a, b) = (&sides[cw], &sides[ccw]);
    let segs = roads::biarc(a.left, roads::norm_deg(a.out + 180.0), b.right, roads::norm_deg(b.out)).or_else(|| roads::straight(a.left, b.right).map(|s| vec![s]))?;
    let mut pts = vec![a.left];
    for s in &segs {
        let n = if s.radius == 0.0 { 1 } else { (s.length / 1.5).ceil().max(1.0) as usize };
        pts.extend((1..=n).map(|i| s.point(s.length * i as f64 / n as f64)));
    }
    let to = sides[n].left.lerp(sides[n].right, 0.5) - a.left.lerp(b.right, 0.5);
    Channel::by_kerb(&pts, if (b.right - a.left).perp_dot(to) > 0.0 { -1.0 } else { 1.0 })
}

impl Channel {
    /// Along a kerb line, which lies to its right (1) or left (-1).
    pub(crate) fn by_kerb(kerb_line: &[DVec2], kerb: f64) -> Option<Channel> {
        let mut line: Vec<DVec2> = Vec::new();
        for p in kerb_line {
            if line.last().is_none_or(|q| (*q - *p).length() > 0.05) {
                line.push(*p);
            }
        }
        if line.len() < 2 {
            return None;
        }
        let way = |i: usize| (line[i + 1] - line[i]).normalize();
        let last = line.len() - 1;
        let pts: Vec<DVec2> = (0..=last)
            .map(|i| {
                let d = if i == 0 { way(0) } else if i == last { way(last - 1) } else { (way(i - 1) + way(i)).normalize_or(way(i)) };
                line[i] + DVec2::new(-d.y, d.x) * (HALF * kerb)
            })
            .collect();
        let c = Channel { pts, kerb };
        (c.length() > 2.0 * RUN_OUT + 0.5).then_some(c)
    }

    fn length(&self) -> f64 {
        self.pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
    }

    /// Its stretches: from, the way along, how long, how far along it begins, and the lines (across
    /// it, as far along) it meets the ones before and after at.
    fn runs(&self) -> Vec<(DVec2, DVec2, f64, f64, DVec2, DVec2)> {
        let ways: Vec<DVec2> = self.pts.windows(2).map(|w| (w[1] - w[0]).normalize()).collect();
        let mut at = 0.0;
        (0..ways.len())
            .map(|i| {
                let l = (self.pts[i + 1] - self.pts[i]).length();
                let from = if i == 0 { ways[0] } else { (ways[i - 1] + ways[i]).normalize() };
                let to = if i + 1 == ways.len() { ways[i] } else { (ways[i] + ways[i + 1]).normalize() };
                let r = (self.pts[i], ways[i], l, at, from, to);
                at += l;
                r
            })
            .collect()
    }

    /// How much of it there is `s` along (0 at its ends, 1 where it is whole).
    fn whole(&self, s: f64) -> f64 {
        let t = (s.min(self.length() - s) / RUN_OUT).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// How deep it is `s` along and `x` from its middle.
    fn deep(&self, s: f64, x: f64) -> f64 {
        let t = (x.abs() / HALF).min(1.0);
        let part = SECTION.windows(2).find(|w| t <= w[1].0).map_or(0.0, |w| w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0));
        DEEP * part * self.whole(s)
    }

    /// Its concrete: flat shapes with the picture's place at each corner.
    pub(crate) fn bed(&self) -> Vec<Vec<(DVec2, DVec2)>> {
        let mut out = Vec::new();
        for (p, d, l, at, from, to) in self.runs() {
            let r = DVec2::new(d.y, -d.x);
            let len = self.length();
            let mut cuts: Vec<f64> = [0.0, l].into_iter().chain((1..=4).flat_map(|k| { let t = RUN_OUT * k as f64 / 4.0; [t - at, len - t - at] })).filter(|s| (0.0..=l).contains(s)).collect();
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            // (a corner `x` across at an end of the stretch lies on the line it meets the next at)
            let place = |s: f64, x: f64| {
                let slip = |n: DVec2| -x * r.dot(n) / d.dot(n);
                p + r * x + d * if s <= 1e-9 { slip(from) } else if s >= l - 1e-9 { l + slip(to) } else { s }
            };
            for w in cuts.windows(2) {
                // (narrow at its ends, along the kerb)
                let side = |s: f64| { let h = NARROW + (HALF - NARROW) * self.whole(at + s); if self.kerb > 0.0 { (HALF - 2.0 * h, HALF) } else { (-HALF, 2.0 * h - HALF) } };
                let ((a0, a1), (b0, b1)) = (side(w[0]), side(w[1]));
                let v = |s: f64| (at + s) / PICTURE;
                out.push(vec![(place(w[0], a0), DVec2::new(0.0, v(w[0]))), (place(w[0], a1), DVec2::new(1.0, v(w[0]))), (place(w[1], b1), DVec2::new(1.0, v(w[1]))), (place(w[1], b0), DVec2::new(0.0, v(w[1])))]);
            }
        }
        out
    }

    /// Surfaces brought down into it: each cut where the channel bends or folds, what lies on the
    /// roadway (`on`) lowered.
    pub(crate) fn sink<T: Clone>(&self, shapes: Vec<(Vec<Vert>, T)>, on: impl Fn(&Vert) -> bool) -> Vec<(Vec<Vert>, T)> {
        let runs = self.runs();
        let (lo, hi) = self.pts.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let (lo, hi) = (lo - DVec2::splat(HALF), hi + DVec2::splat(HALF));
        let len = self.length();
        let mut out = Vec::new();
        for (shape, tag) in shapes {
            let (a, b) = shape.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), v| (a.min(v.0.truncate()), b.max(v.0.truncate())));
            if a.x > hi.x || a.y > hi.y || b.x < lo.x || b.y < lo.y || !shape.iter().any(&on) {
                out.push((shape, tag));
                continue;
            }
            let mut rest = vec![shape];
            for (p, d, l, at, from, to) in &runs {
                let r = DVec2::new(d.y, -d.x);
                let mut outside = Vec::new();
                for q in rest {
                    let mut q = q;
                    // (what lies before, after and to either side of the stretch stays as it is)
                    for (mid, n, cut) in [(*p, *from, 0.0), (*p + *d * *l, -*to, 0.0), (*p, r, -HALF), (*p, -r, -HALF)] {
                        if q.len() < 3 { break }
                        let away = signals::clip(&q, mid, n, cut, false);
                        if area(&away) > 1e-7 { outside.push(away) }
                        q = signals::clip(&q, mid, n, cut, true);
                    }
                    if q.len() < 3 || area(&q) <= 1e-7 { continue }
                    let folds: Vec<f64> = SECTION.iter().flat_map(|s| [s.0 * HALF, -s.0 * HALF]).filter(|x| x.abs() < HALF - 1e-6).collect();
                    let ends: Vec<f64> = (1..=4).flat_map(|k| { let t = RUN_OUT * k as f64 / 4.0; [t - at, len - t - at] }).filter(|s| *s > 0.0 && *s < *l).collect();
                    let pieces = hump::sliced(&q, *p, r, &sorted(folds)).into_iter().flat_map(|q| hump::sliced(&q, *p, *d, &sorted(ends.clone())));
                    for mut q in pieces.collect::<Vec<_>>() {
                        for v in q.iter_mut() {
                            if !on(v) { continue }
                            let w = v.0.truncate() - *p;
                            let (s, x) = (at + w.dot(*d), w.dot(r));
                            let tilt = (self.deep(s, x + 0.02) - self.deep(s, x - 0.02)) / 0.04;
                            v.0.z -= self.deep(s, x);
                            if v.1.z > 0.7 { v.1 = (v.1 + (r * tilt).extend(0.0)).normalize() }
                        }
                        out.push((q, tag.clone()));
                    }
                }
                rest = outside;
            }
            out.extend(rest.into_iter().map(|q| (q, tag.clone())));
        }
        out
    }
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    v
}

fn area(p: &[Vert]) -> f64 {
    (1..p.len().saturating_sub(1)).map(|i| (p[i].0 - p[0].0).cross(p[i + 1].0 - p[0].0).length() * 0.5).sum()
}

/// Laid on a plate: their concrete put on the roadway, and all of it sunk.
pub(super) fn lay(mesh: &mut Mesh, channels: &[Channel], tex_dir: &Path) {
    if channels.is_empty() || keep(tex_dir).is_err() {
        return;
    }
    let mat = mesh.material(Some(tex_dir.join(FILE)));
    for c in channels {
        for shape in c.bed() {
            let from = mesh.verts.len();
            mesh.paint_poly(&shape.iter().map(|v| v.0).collect::<Vec<_>>(), mat);
            // (under the paint on it; its picture as the shape has it)
            let (a, b, t) = (shape[0], shape[3], shape[1]);
            let long = (b.0 - a.0).length().max(1e-6);
            let d = (b.0 - a.0) / long;
            for v in &mut mesh.verts[from..] {
                let p = DVec2::new(v.0[0], v.0[1]);
                let along = ((p - a.0).dot(d) / long).clamp(0.0, 1.0);
                let (l, r) = (shape[0].0.lerp(shape[3].0, along), shape[1].0.lerp(shape[2].0, along));
                let across = ((p - l).dot(r - l) / (r - l).length_squared().max(1e-9)).clamp(0.0, 1.0);
                v.2 = [across * t.1.x, a.1.y + (b.1.y - a.1.y) * along];
                v.0[2] -= 0.004;
            }
        }
    }
    let mut shapes: Vec<(Vec<Vert>, usize)> = std::mem::take(&mut mesh.tris).into_iter().map(|(t, m)| (t.map(|i| { let v = mesh.verts[i]; (DVec3::from(v.0), DVec3::from(v.1), DVec2::from(v.2)) }).to_vec(), m)).collect();
    let road = |v: &Vert| mesh.roadway_z(v.0.truncate()).is_some_and(|z| v.0.z <= z + 0.04);
    for c in channels {
        shapes = c.sink(shapes, road);
    }
    let mut verts = Vec::new();
    for (q, m) in shapes {
        let first = verts.len();
        verts.extend(q.iter().map(|v| (v.0.to_array(), v.1.to_array(), v.2.to_array())));
        for n in 1..q.len() - 1 {
            mesh.tris.push(([first, first + n, first + n + 1], m));
        }
    }
    mesh.verts = verts;
}

/// Its picture put into `dir`.
pub(crate) fn keep(dir: &Path) -> anyhow::Result<()> {
    crate::surfaces::keep(dir, FILE, picture)
}

/// Six metres of it: worn concrete, darker towards the middle where earth and leaves lie, and a
/// thread of water with a little of the sky in it.
fn picture() -> image::RgbaImage {
    use crate::surfaces::{blots, cloud, concrete_at, mix, paint};
    let soft = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    paint(320, 2048, |u, v| {
        // (as large along it as across: its grain is not drawn out)
        let fine = |n: i32, seed: u32| blots(u, v, n, n * 6, seed);
        let grain = fine(120, 72) - 0.5;
        let mut c = mix(concrete_at(u, (v * 6.0).fract(), 73), [0.56, 0.55, 0.525], 0.5).map(|k| k * 1.04);
        let stain = (fine(2, 71) * 0.6 + fine(5, 70) * 0.4 - 0.45) * 1.5;
        c = mix(c, [0.42, 0.41, 0.395], stain * 0.55);
        // (its edges run out into the asphalt)
        let edge = u.min(1.0 - u) + (fine(6, 74) - 0.5) * 0.06;
        c = mix(c, [0.27, 0.27, 0.272], soft((0.10 - edge) * 12.0));
        // where two pours meet
        let joint = [0.0f32, 0.5].iter().map(|j| { let t = (v - j + 0.5).rem_euclid(1.0) - 0.5; (1.0 - t.abs() / 0.0016).max(0.0) }).fold(0.0, f32::max);
        c = mix(c, [0.17, 0.165, 0.16], joint);
        // the bed, a little to one side and the other
        let bed = 0.5 + (blots(0.5, v, 1, 5, 75) - 0.5) * 0.12;
        let off = (u - bed).abs();
        let mud = 0.30 + (fine(3, 77) - 0.5) * 0.16;
        c = mix(c, [0.335, 0.305, 0.265], soft((mud - off) * 4.2) * (0.62 + (cloud(u, v, 6, 3, 80) - 0.5) * 0.5));
        let wide = 0.10 + (blots(0.5, v, 1, 13, 78) - 0.5) * 0.07;
        let wet = soft((wide - off) * 13.0);
        let sky = soft((blots(0.5, v, 1, 9, 79) - 0.30) * 1.5) * soft((wide * 0.62 - off) * 22.0);
        c = mix(c, mix([0.215, 0.21, 0.205], [0.50, 0.55, 0.59], sky), wet * 0.92);
        (c.map(|k| k + grain * 0.055 * (1.0 - wet * 0.8)), 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LOOK_OUT=dir`: its picture.
    #[test]
    #[ignore]
    fn picture_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        picture().save(format!("{out}/cuneta.png")).unwrap();
    }

    #[test]
    fn the_water_crosses_the_streets_that_come_in() {
        assert_eq!(crossed(&[(0.0, 9.0), (90.0, 7.0), (180.0, 9.0), (270.0, 7.0)]), vec![1, 3]);
        assert_eq!(crossed(&[(0.0, 7.0), (90.0, 12.0), (180.0, 7.0), (270.0, 12.0)]), vec![0, 2]);
        assert_eq!(crossed(&[(40.0, 7.0), (130.0, 7.0), (220.0, 7.0)]), vec![1]);
        assert_eq!(crossed(&[(0.0, 7.0), (120.0, 7.0), (240.0, 7.0)]), Vec::<usize>::new());
    }

    #[test]
    fn it_sinks_between_its_sides_and_comes_up_at_its_ends() {
        let c = Channel::by_kerb(&[DVec2::new(-10.0, 3.5), DVec2::new(10.0, 3.5)], -1.0).unwrap();
        // (the kerbs to the left as it runs east: it lies south of them)
        assert!((c.pts[0].y - 3.05).abs() < 1e-9);
        let up = |x: f64, y: f64| (DVec3::new(x, y, 0.1), DVec3::Z, DVec2::ZERO);
        let road = vec![(vec![up(-10.0, -3.5), up(10.0, -3.5), up(10.0, 3.5), up(-10.0, 3.5)], 0u8)];
        let out = c.sink(road, |_| true);
        let whole: f64 = out.iter().map(|q| { let flat: Vec<Vert> = q.0.iter().map(|v| (v.0.truncate().extend(0.0), v.1, v.2)).collect(); area(&flat) }).sum();
        assert!((whole - 140.0).abs() < 1e-6, "nothing lost, nothing twice: {whole}");
        let at = |x: f64, y: f64| out.iter().flat_map(|q| &q.0).filter(|v| (v.0.truncate() - DVec2::new(x, y)).length() < 0.02).map(|v| v.0.z).fold(f64::MAX, f64::min);
        let low = out.iter().flat_map(|q| &q.0).map(|v| v.0.z).fold(f64::MAX, f64::min);
        assert!((low - (0.1 - DEEP)).abs() < 1e-6, "{low}");
        assert!(at(-10.0, 3.05) > 0.099 && at(10.0, 3.05) > 0.099);
        assert!(out.iter().flat_map(|q| &q.0).filter(|v| v.0.y < 2.59).all(|v| v.0.z == 0.1));
    }
}
