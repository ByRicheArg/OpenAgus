//! Plots with no building: an empty one behind its wall, its iron sheets or its wire, full of
//! weeds; and one with a block of flats half built, its bare concrete over a hoarding.

use glam::{DVec2, DVec3, Vec2};
use openmapper_mesh::{Face, Material, Mesh, Model, Part};

use super::rich::Maker;
use super::{mix, pick, places as at, House, Kind, SINK};
use crate::building_gen::poly;

/// The weeds and the wire, cut out of their picture.
pub(super) const WEEDS: &str = "barrio_yuyos_v1.dds";
const SHEET: Vec2 = Vec2::new(2048.0, 1024.0);

/// A plant on that sheet: its place, how wide and how tall it is (m).
type Plant = ([f32; 4], f64, f64);
const GREEN: Plant = ([0.0, 0.0, 1024.0, 512.0], 3.2, 0.95);
const DRY: Plant = ([1024.0, 0.0, 1024.0, 512.0], 2.9, 0.95);
const NETTLE: [Plant; 2] = [([20.0, 512.0, 257.0, 512.0], 0.85, 1.7), ([290.0, 560.0, 192.0, 464.0], 0.6, 1.45)];
const BUSH: [Plant; 2] = [([540.0, 512.0, 456.0, 512.0], 1.9, 2.0), ([1024.0, 512.0, 512.0, 512.0], 1.7, 1.75)];
const WIRE: [f32; 4] = [1536.0, 512.0, 512.0, 512.0];

/// How an empty plot is closed to the street.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Fence {
    Wall(at::Place),
    Sheets,
    Wire,
    /// What is left of a wall, or nothing.
    Open,
}

impl House {
    /// Those of one gap are closed alike: the upper part of their numbers is the same.
    fn fence(&self) -> Fence {
        let s = self.seed >> 8;
        let t = mix(s, 201);
        if t < 0.52 {
            Fence::Wall([at::LADRILLO, at::VISTO, at::LADRILLO_VIEJO, at::GRIS, at::PELADA, at::REVOQUE, at::PAREDON, at::LADRILLO, at::PAREDON][pick(s, 202, 9)])
        } else if t < 0.68 {
            Fence::Sheets
        } else if t < 0.93 {
            Fence::Wire
        } else {
            Fence::Open
        }
    }

    pub(super) fn is_plot(&self) -> bool {
        matches!(self.kind, Kind::Empty | Kind::Works)
    }

    pub(super) fn plot(&self) -> Model {
        let mut m = Maker { mesh: Mesh::default() };
        match self.kind {
            Kind::Works => self.works(&mut m),
            _ => self.empty(&mut m),
        }
        let mut mesh = m.mesh;
        mesh.weld(1e-4);
        for f in &mut mesh.faces { f.material -= 1 }
        let mat = |name: &str, t: &str, alpha| Material { name: name.into(), color: [1.0; 4], texture: Some(t.into()), alpha, specular: [0.02; 3], ..Default::default() };
        Model { parts: vec![Part::new("Plot", mesh)], materials: vec![mat("Walls", super::DETAIL, 0), mat("Weeds", WEEDS, 1)] }
    }

    /// Its walls on the street, one after the other.
    fn street(&self) -> Vec<(DVec2, DVec2)> {
        let r = &self.rings[0];
        (0..r.len()).filter(|i| self.sides.get(*i) == Some(&super::Side::Front)).map(|i| (r[i], r[(i + 1) % r.len()])).filter(|(a, b)| a.distance(*b) > 0.05).collect()
    }

    fn empty(&self, m: &mut Maker) {
        let (seed, fence, street) = (self.seed, self.fence(), self.street());
        let long = |w: &(DVec2, DVec2)| w.0.distance(w.1);
        let gate = matches!(fence, Fence::Wall(_)) && mix(seed, 203) < 0.45;
        let widest = (0..street.len()).max_by(|a, b| long(&street[*a]).total_cmp(&long(&street[*b])));
        for (i, (a, b)) in street.iter().enumerate() {
            let (len, d) = (a.distance(*b), (*b - *a).normalize_or_zero());
            match fence {
                Fence::Wall(what) => {
                    let high = if what == at::PAREDON { 2.75 } else { 2.05 + 0.5 * mix(seed >> 8, 204) };
                    let from = 20.0 * mix(seed, 205);
                    if gate && Some(i) == widest && len > 5.2 {
                        let s = 0.7 + (len - 4.8) * mix(seed, 206);
                        let (p, q) = (*a + d * s, *a + d * (s + 3.4));
                        thick(m, *a, p, high, from, what);
                        thick(m, q, *b, high, from + s + 3.4, what);
                        let (p, q) = (p + d.perp() * 0.08, q + d.perp() * 0.08);
                        let top = high.min(2.6);
                        m.wall(p, q, (0.02, top), 2.9, 0.0, at::PORTON);
                        m.wall(q, p, (0.02, top), 2.9, 0.0, at::PORTON);
                    } else {
                        thick(m, *a, *b, high, if what == at::PAREDON { 8.0 * (from / 8.0).floor() + 0.4 } else { from }, what);
                    }
                }
                Fence::Sheets => {
                    // (each sheet its own height, as they were found)
                    let n = (len / 1.05).round().max(1.0) as usize;
                    for k in 0..n {
                        let at_ = |k: usize| *a + d * (len * k as f64 / n as f64);
                        let h = 1.85 + 0.3 * mix(seed, 210 + k as u64);
                        let lean = d.perp() * (0.05 * mix(seed, 260 + k as u64));
                        let (p, q) = (at_(k) + lean, at_(k + 1) + lean);
                        let from = 0.9 * mix(seed, 310 + k as u64);
                        m.wall(p, q, (-0.05, h), h, from, at::CHAPA);
                        m.wall(q, p, (-0.05, h), h, from, at::CHAPA);
                    }
                    let n = (len / 2.6).ceil().max(1.0) as usize;
                    for k in 0..=n { m.stand(*a + d * (0.06 + (len - 0.12) * k as f64 / n as f64) + d.perp() * 0.13, d, DVec2::splat(0.09), (-0.3, 1.9), at::CEMENTO, at::CEMENTO) }
                }
                Fence::Wire => {
                    wire(m, *a, *b, 1.95);
                    let n = (len / 2.9).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let c = *a + d * (0.08 + (len - 0.16) * k as f64 / n as f64);
                        m.stand(c, d, DVec2::splat(0.11), (-0.4, 2.15), at::CEMENTO, at::CEMENTO);
                    }
                    thick(m, *a, *b, 0.22, 0.0, at::GRIS);
                }
                Fence::Open => {
                    if mix(seed, 207) < 0.6 {
                        thick(m, *a, *a + d * (len * 0.45), 0.35 + 0.5 * mix(seed, 208), 0.0, at::LADRILLO_VIEJO);
                    }
                }
            }
        }
        // the wall at its back, seen over the weeds
        let r = &self.rings[0];
        for i in (0..r.len()).filter(|i| self.sides.get(*i) == Some(&super::Side::Back)) {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let what = [at::LADRILLO, at::GRIS, at::REVOQUE][pick(seed, 209, 3)];
            m.wall(b, a, (-SINK, 2.2), 2.2, 0.0, what);
            m.wall(a, b, (-SINK, 2.2), 2.2, 0.0, what);
        }
        self.weeds(m);
    }

    /// Weeds all over the plot, thickest by its walls; no more than the game bears.
    fn weeds(&self, m: &mut Maker) {
        let (seed, area) = (self.seed, poly::area(&self.rings[0]).abs());
        let n = (area / 3.8).clamp(6.0, 50.0) as usize;
        let to_edge = |p: DVec2| (0..self.rings[0].len()).map(|i| crate::roads::dist_to_segment(p, self.rings[0][i], self.rings[0][(i + 1) % self.rings[0].len()])).fold(f64::MAX, f64::min);
        let along = self.street().first().map_or(DVec2::X, |w| (w.1 - w.0).normalize_or_zero());
        let dry = mix(seed >> 8, 220) < 0.35;
        for (k, p) in super::super::site::samples(&self.rings, n).into_iter().enumerate() {
            let s = 400 + 8 * k as u64;
            let room = to_edge(p);
            if room < 0.5 || mix(seed, s) < 0.12 {
                continue;
            }
            let t = mix(seed, s + 1);
            let what = if t < 0.09 { BUSH[pick(seed, s + 2, 2)] } else if t < 0.2 { NETTLE[pick(seed, s + 2, 2)] } else if (t < 0.4) != dry { DRY } else { GREEN };
            let k = 0.75 + 0.6 * mix(seed, s + 3);
            let half = (what.1 * k * 0.5).min(room);
            let u = DVec2::from_angle((mix(seed, s + 4) - 0.5) * 1.9).rotate(along);
            plant(m, p, u, half, what.2 * k, what.0, mix(seed, s + 5) < 0.5);
            if t < 0.2 { plant(m, p, u.perp(), half, what.2 * k, what.0, false) }
        }
    }

    /// Flats half built: the slabs and pillars, brick walls going up between them, the iron
    /// sticking out at the top, sheets round the foot.
    fn works(&self, m: &mut Maker) {
        let (seed, r) = (self.seed, &self.rings[0]);
        let n = self.floors.clamp(2, 7) as usize;
        let street = self.street();
        let up = 2.85;
        let c = poly::centroid(r);
        // (its slabs stand back a little from the plot's edge)
        let inner: Vec<DVec2> = r.iter().map(|p| { let d = c - *p; *p + d.normalize_or_zero() * 0.7f64.min(d.length() * 0.3) }).collect();
        let sides = inner.len();
        let mut feet: Vec<DVec2> = Vec::new();
        for i in 0..sides {
            let (a, b) = (inner[i], inner[(i + 1) % sides]);
            let k = (a.distance(b) / 4.6).round().max(1.0) as usize;
            let into = (b - a).normalize_or_zero().perp() * 0.45;
            feet.extend((0..k).map(|j| a.lerp(b, j as f64 / k as f64) + into).filter(|p| poly::inside_shape(std::slice::from_ref(&inner), *p)));
        }
        let along = street.first().map_or(DVec2::X, |w| (w.1 - w.0).normalize_or_zero());
        for f in 1..=n {
            let (z0, z1) = (up * f as f64 - 0.22, up * f as f64);
            for i in 0..sides { m.wall(inner[i], inner[(i + 1) % sides], (z0, z1), z1, 0.0, at::GRIS) }
            if let Some(t) = poly::triangulate(std::slice::from_ref(&inner), DVec2::X, &[]) {
                for tri in &t.tris {
                    let p = tri.map(|i| t.points[i]);
                    m.floor(&p.map(|p| p.extend(z1)), along, at::CARPETA);
                    m.floor(&[p[2], p[1], p[0]].map(|p| p.extend(z0)), along, at::GRIS);
                }
            }
            for p in &feet { m.stand(*p, along, DVec2::splat(0.32), (z0 + 0.22 - up, z0), at::GRIS, at::GRIS) }
        }
        let top = up * n as f64;
        for p in &feet {
            m.stand(*p, along, DVec2::splat(0.32), (top, top + 0.5 + 0.8 * mix(seed, 230)), at::GRIS, at::GRIS);
            for (x, y) in [(-0.1, -0.1), (0.1, 0.1)] { m.stand(*p + along * x + along.perp() * y, along, DVec2::splat(0.03), (top + 0.4, top + 1.9), at::METAL, at::METAL) }
        }
        // the brick walls, from below as far as they got
        let brick = [at::LADRILLO, at::VISTO][pick(seed, 231, 2)];
        for i in 0..sides {
            let (a, b) = (inner[i], inner[(i + 1) % sides]);
            let front = self.sides.get(i) == Some(&super::Side::Front);
            let done = if front { pick(seed, 232, n) } else { (n - 1).max(1) };
            let d = (b - a).normalize_or_zero();
            let into = d.perp() * 0.06;
            for f in 0..done {
                let (z0, z1) = (up * f as f64, up * (f + 1) as f64 - 0.22);
                let (p, q) = (a + into, b + into);
                let l = p.distance(q);
                if !front || l < 3.0 {
                    m.wall(p, q, (z0, z1), z1, 3.0 * f as f64, brick);
                    m.wall(q, p, (z0, z1), z1, 1.0, brick);
                    continue;
                }
                // (a hole for each window)
                let k = (l / 3.4).round().max(1.0) as usize;
                for j in 0..k {
                    let s = |t: f64| p + d * (l * (j as f64 + t) / k as f64);
                    for (x0, x1, y0, y1) in [(0.0, 0.25, z0, z1), (0.75, 1.0, z0, z1), (0.25, 0.75, z0, z0 + 0.95), (0.25, 0.75, z1 - 0.3, z1)] {
                        m.wall(s(x0), s(x1), (y0, y1), z1, l * (j as f64 + x0) / k as f64, brick);
                        m.wall(s(x1), s(x0), (y0, y1), z1, 0.0, brick);
                    }
                }
            }
        }
        for (a, b) in &street {
            m.wall(*a, *b, (-0.2, 2.3), 2.3, 0.0, at::VALLADO);
            m.wall(*b, *a, (-0.2, 2.3), 2.3, 0.0, at::VALLADO);
        }
        m.wall_foot(r);
    }
}

/// A wall 15 cm thick, its foot under the ground.
fn thick(m: &mut Maker, a: DVec2, b: DVec2, high: f64, from: f64, what: at::Place) {
    let l = a.distance(b);
    if l < 0.05 {
        return;
    }
    let d = (b - a) / l;
    let n = d.perp() * 0.15;
    // (the photograph's foot at the ground)
    let foot = if what == at::PAREDON { 2.9 } else { high };
    m.wall(a, b, (0.0, high), foot, from, what);
    m.wall(b + n, a + n, (0.0, high), foot, from, what);
    m.wall(b, b + n, (0.0, high), high, 0.0, at::CEMENTO);
    m.wall(a + n, a, (0.0, high), high, 0.0, at::CEMENTO);
    m.floor(&[a.extend(high), b.extend(high), (b + n).extend(high), (a + n).extend(high)], d, at::CEMENTO);
    m.wall(a, b, (-SINK, 0.0), 0.0, 0.0, at::GRIS);
}

/// A flat cut-out piece, seen from both its sides.
fn both(m: &mut Maker, p: [DVec3; 4], uv: [Vec2; 4]) {
    let v = p.map(|p| m.mesh.add_vertex(p.as_vec3()));
    m.mesh.faces.push(Face::new(v.to_vec(), uv.to_vec(), 2));
    let v = p.map(|p| m.mesh.add_vertex(p.as_vec3()));
    m.mesh.faces.push(Face::new(v.iter().rev().copied().collect(), uv.iter().rev().copied().collect(), 2));
}

fn plant(m: &mut Maker, c: DVec2, u: DVec2, half: f64, high: f64, r: [f32; 4], flip: bool) {
    let (a, b) = (c - u * half, c + u * half);
    let (x0, x1) = (r[0] + 2.0, r[0] + r[2] - 2.0);
    let (x0, x1) = if flip { (x1, x0) } else { (x0, x1) };
    let (y0, y1) = (r[1] + 2.0, r[1] + r[3] - 3.0);
    let foot = -0.12;
    both(m, [a.extend(foot), b.extend(foot), b.extend(high), a.extend(high)], [Vec2::new(x0, y1), Vec2::new(x1, y1), Vec2::new(x1, y0), Vec2::new(x0, y0)].map(|t| t / SHEET));
}

/// Wire mesh between posts, its links at their size.
fn wire(m: &mut Maker, a: DVec2, b: DVec2, high: f64) {
    let l = a.distance(b);
    let n = l.ceil().max(1.0) as usize;
    let k = 2usize;
    for i in 0..n {
        let (s0, s1) = (l * i as f64 / n as f64, l * (i + 1) as f64 / n as f64);
        for j in 0..k {
            let (z0, z1) = (0.2 + (high - 0.2) * j as f64 / k as f64, 0.2 + (high - 0.2) * (j + 1) as f64 / k as f64);
            let (p, q) = (a.lerp(b, s0 / l), a.lerp(b, s1 / l));
            let (w, h) = (((s1 - s0) as f32).min(1.0) * 510.0, ((z1 - z0) as f32).min(1.0) * 510.0);
            let (x, y) = (WIRE[0] + 1.0, WIRE[1] + 1.0);
            both(m, [p.extend(z0), q.extend(z0), q.extend(z1), p.extend(z1)], [Vec2::new(x, y + h), Vec2::new(x + w, y + h), Vec2::new(x + w, y), Vec2::new(x, y)].map(|t| t / SHEET));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Side;
    use super::*;

    /// Every kind of plot is made whole, stays within its ground and costs little.
    #[test]
    fn empty_plots_and_works_are_sound() {
        let (mut most, mut sum, mut n) = (0, 0, 0);
        let mut fences = std::collections::HashSet::new();
        for (w, d) in [(5.2, 14.0), (8.66, 18.0), (17.0, 25.0)] {
            for kind in [Kind::Empty, Kind::Works] {
                for s in 0..60u64 {
                    let h = House { rings: vec![vec![DVec2::ZERO, DVec2::new(w, 0.0), DVec2::new(w, d), DVec2::new(0.0, d)]], sides: vec![Side::Front, Side::Party, Side::Back, Side::Party], kind, floors: 4, height: 11.0, seed: s << 8 | s };
                    let m = h.model();
                    let mesh = &m.parts[0].mesh;
                    assert!(mesh.is_valid() && m.materials.len() == 2 && mesh.faces.iter().all(|f| (f.material as usize) < 2 && f.uvs.iter().all(|u| u.min_element() >= 0.0 && u.max_element() <= 1.0)));
                    let (lo, hi) = mesh.bounds().unwrap();
                    assert!(lo.x > -0.3 && lo.y > -0.3 && hi.x < w as f32 + 0.3 && hi.y < d as f32 + 0.3, "{kind:?} {s}: {lo} {hi}");
                    assert!(hi.z > if kind == Kind::Works { 11.0 } else { 0.6 });
                    let t: usize = mesh.faces.iter().map(|f| f.verts.len() - 2).sum();
                    (most, sum, n) = (most.max(t), sum + t, n + 1);
                    if kind == Kind::Empty { fences.insert(std::mem::discriminant(&h.fence())); }
                }
            }
        }
        println!("SHOW plots: {} triangles on average, {most} at most", sum / n);
        assert!(fences.len() == 4 && sum / n < 1000);
    }
}
