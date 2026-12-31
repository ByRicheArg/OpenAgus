//! What a building of this look is made of besides its front's photograph: walls to the
//! neighbours and roofs from photographs at their true size, a parapet with its thickness,
//! tiled and iron roofs, and what stands on the roofs about here: the tank, the stairs' hut,
//! a flue, an aerial, air conditioners.

use glam::{DVec2, DVec3, Vec2};
use openmapper_mesh::{Face, Material, Mesh, Model, Part};

use super::{mix, pick, places as at, spot, House, Kind, Piece, Role, Side, FILES, FRONTS, PARAPET, SINK};
use crate::building_gen::poly;

/// The signs and awnings the photographs of the fronts have, to stand out from the wall as
/// they do: where on the front (from its left upper corner, 0..1), how far (m; an awning's,
/// which slopes down from the wall, is negative).
#[rustfmt::skip]
const SIGNS: [(&str, [f64; 4], f64); 49] = [
    ("negocio_panaderia", [0.02, 0.17, 0.81, 0.41], 0.35),
    ("panaderia_a", [0.0, 0.19, 1.0, 0.41], 0.35),
    ("negocio_confiteria", [0.0, 0.07, 1.0, 0.35], 0.25),
    ("confiteria_a", [0.0, 0.07, 1.0, 0.35], 0.25),
    ("confiteria_b", [0.0, 0.07, 1.0, 0.35], 0.25),
    ("negocio_taller", [0.0, 0.0, 1.0, 0.25], 0.1),
    ("taller_a", [0.0, 0.0, 1.0, 0.25], 0.1),
    ("negocio_pasteleria", [0.0, 0.02, 1.0, 0.28], 0.18),
    ("pasteleria_a", [0.0, 0.02, 1.0, 0.28], 0.18),
    ("negocio_azul", [0.0, 0.0, 1.0, 0.28], 0.3),
    ("azul_a", [0.0, 0.0, 1.0, 0.28], 0.3),
    ("toldo_rayado", [0.0, 0.37, 1.0, 0.46], -0.6),
    ("kiosco_naranja", [0.02, 0.18, 0.78, 0.31], 0.1),
    ("quiniela", [0.15, 0.13, 0.88, 0.31], 0.25),
    ("pollajeria", [0.55, 0.62, 0.92, 0.74], 0.15),
    ("panaderia_toldo", [0.35, 0.33, 0.95, 0.52], 0.12),
    ("panaderia_toldo", [0.0, 0.52, 1.0, 0.68], -0.9),
    ("azul_local", [0.0, 0.29, 1.0, 0.49], 0.2),
    ("kiosco_almacen", [0.0, 0.47, 1.0, 0.58], 0.3),
    ("gomeria", [0.05, 0.0, 0.97, 0.16], 0.15),
    ("cortina", [0.13, 0.15, 0.87, 0.36], 0.15),
    ("barberia", [0.0, 0.47, 0.9, 0.62], 0.25),
    ("tienda_verde", [0.41, 0.5, 1.0, 0.66], -0.8),
    ("arcos_ladrillo_dos", [0.46, 0.51, 0.95, 0.67], 0.2),
    ("ladrillo_toldo_verde", [0.27, 0.54, 1.0, 0.65], -0.8),
    ("ladrillo_persianas_verdes", [0.0, 0.56, 1.0, 0.66], -0.7),
    ("gomeria_columnas", [0.0, 0.0, 1.0, 0.21], 0.2),
    ("baterias_dos_colores", [0.0, 0.0, 1.0, 0.46], 0.18),
    ("optica_columnas", [0.15, 0.62, 1.0, 0.75], 0.25),
    ("fabrica_dulces", [0.28, 0.2, 0.8, 0.39], 0.12),
    ("antiguedades", [0.05, 0.4, 1.0, 0.47], -0.5),
    ("pintureria_celeste", [0.0, 0.05, 1.0, 0.36], 0.2),
    ("fabrica_pastas", [0.08, 0.31, 1.0, 0.41], 0.15),
    ("pintureria_verde", [0.0, 0.0, 1.0, 0.26], 0.2),
    ("kiosco_amarillo", [0.0, 0.13, 1.0, 0.46], 0.2),
    ("kiosco_amarillo", [0.0, 0.46, 1.0, 0.6], -0.9),
    ("cerrajeria_azul", [0.0, 0.41, 1.0, 0.57], 0.2),
    ("azul_toldo_liso", [0.0, 0.07, 1.0, 0.46], -0.7),
    ("local_verdoso", [0.0, 0.31, 0.77, 0.47], 0.2),
    ("toldo_a_rayas", [0.0, 0.53, 1.0, 0.66], -0.9),
    ("verduleria_roja", [0.0, 0.1, 1.0, 0.45], -1.0),
    ("toldo_beige", [0.0, 0.32, 0.97, 0.5], -0.9),
    ("local_azul", [0.0, 0.32, 1.0, 0.46], 0.35),
    ("pancheria_roja", [0.0, 0.27, 1.0, 0.49], 0.18),
    ("pancheria_roja", [0.0, 0.5, 1.0, 0.68], -0.9),
    ("centro_neumaticos", [0.0, 0.17, 1.0, 0.43], 0.28),
    ("electricidad_automovil", [0.0, 0.13, 0.94, 0.24], 0.12),
    ("electricidad_automovil", [0.57, 0.23, 1.0, 0.375], 0.2),
    ("vidriera_negra", [0.0, 0.02, 1.0, 0.34], 0.15),
];

/// How thick a parapet is (m).
const THICK: f64 = 0.15;

pub(super) struct Maker {
    pub(super) mesh: Mesh,
}

impl Maker {
    /// A flat face of the sheet of walls and roofs; `uv`: texels of each corner.
    fn face(&mut self, pts: &[DVec3], uv: &[DVec2]) {
        let v = pts.iter().map(|p| self.mesh.add_vertex(p.as_vec3())).collect();
        self.mesh.faces.push(Face::new(v, uv.iter().map(|t| (*t / at::SIDE as f64).as_vec2()).collect(), 1));
    }

    /// A flat polygon laid with a photograph at its true size, over and over (every other
    /// one mirrored where a seam would show): `on` gives a corner's place on it (m).
    pub(super) fn laid(&mut self, pts: &[DVec3], on: &[DVec2], (r, wide): at::Place) {
        let size = DVec2::new(wide, wide * (r[3] / r[2]) as f64);
        // (most of the pictures run on into themselves)
        let turned = [at::BLANCA, at::PAREDON, at::PORTON, at::VALLADO, at::VISTO, at::CLARO, at::CEMENTO, at::NEGRO, at::METAL].iter().any(|p| p.0 == r);
        let (lo, hi) = on.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(a, b), p| (a.min(*p), b.max(*p)));
        let (i0, i1) = (((lo + 1e-6) / size).floor(), ((hi - 1e-6) / size).floor());
        let all: Vec<(DVec3, DVec2)> = pts.iter().copied().zip(on.iter().copied()).collect();
        for i in i0.x as i64..=(i1.x as i64).min(i0.x as i64 + 60) {
            for k in i0.y as i64..=(i1.y as i64).min(i0.y as i64 + 60) {
                let c = DVec2::new(i as f64, k as f64) * size;
                let mut part = all.clone();
                for (axis, edge, over) in [(0, c.x, true), (0, c.x + size.x, false), (1, c.y, true), (1, c.y + size.y, false)] {
                    part = cut(&part, |p| if over { p[axis] - edge } else { edge - p[axis] });
                }
                if part.len() < 3 {
                    continue;
                }
                let (o, s) = (DVec2::new(r[0] as f64 + 1.0, r[1] as f64 + 1.0), DVec2::new(r[2] as f64 - 2.0, r[3] as f64 - 2.0));
                let uv: Vec<DVec2> = part.iter().map(|(_, p)| {
                    let mut t = ((*p - c) / size).clamp(DVec2::ZERO, DVec2::ONE);
                    if turned && i.rem_euclid(2) == 1 { t.x = 1.0 - t.x }
                    if turned && k.rem_euclid(2) == 1 { t.y = 1.0 - t.y }
                    o + t * s
                }).collect();
                let p: Vec<DVec3> = part.iter().map(|p| p.0).collect();
                self.face(&p, &uv);
            }
        }
    }

    /// An upright wall a → b from `z.0` to `z.1`, its photograph hung from `top`.
    pub(super) fn wall(&mut self, a: DVec2, b: DVec2, z: (f64, f64), top: f64, from: f64, what: at::Place) {
        let l = a.distance(b);
        if l < 1e-3 || z.1 - z.0 < 1e-3 {
            return;
        }
        self.laid(&[a.extend(z.0), b.extend(z.0), b.extend(z.1), a.extend(z.1)], &[DVec2::new(from, top - z.0), DVec2::new(from + l, top - z.0), DVec2::new(from + l, top - z.1), DVec2::new(from, top - z.1)], what);
    }

    /// What of a plot's walls is under the ground, on a slope.
    pub(super) fn wall_foot(&mut self, r: &[DVec2]) {
        for i in 0..r.len() { self.wall(r[i], r[(i + 1) % r.len()], (-SINK, 0.0), 0.0, 0.0, at::GRIS) }
    }

    /// A flat polygon facing up (counter-clockwise from above), laid along `u`.
    pub(super) fn floor(&mut self, pts: &[DVec3], u: DVec2, what: at::Place) {
        self.laid(pts, &pts.iter().map(|p| DVec2::new(p.truncate().dot(u) + 400.0, p.truncate().dot(u.perp()) + 400.0)).collect::<Vec<_>>(), what);
    }

    /// A box standing at `c` turned to `u`; its sides and its top.
    pub(super) fn stand(&mut self, c: DVec2, u: DVec2, size: DVec2, z: (f64, f64), side: at::Place, top: at::Place) {
        let r = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| c + u * (x * size.x) + u.perp() * (y * size.y));
        for i in 0..4 {
            self.wall(r[i], r[(i + 1) % 4], z, z.1, i as f64 * 1.3, side);
        }
        self.floor(&r.map(|p| p.extend(z.1)), u, top);
    }

    fn round(&mut self, c: DVec2, r: (f64, f64), z: (f64, f64), n: usize, what: at::Place) {
        let ring = |r: f64| -> Vec<DVec2> { (0..n).map(|i| c + DVec2::from_angle(i as f64 * std::f64::consts::TAU / n as f64) * r).collect() };
        let (lo, hi) = (ring(r.0), ring(r.1));
        let turn = std::f64::consts::TAU * r.0 / n as f64;
        for i in 0..n {
            let k = (i + 1) % n;
            let s = i as f64 * turn;
            self.laid(&[lo[i].extend(z.0), lo[k].extend(z.0), hi[k].extend(z.1), hi[i].extend(z.1)], &[DVec2::new(s, z.1 - z.0), DVec2::new(s + turn, z.1 - z.0), DVec2::new(s + turn, 0.0), DVec2::new(s, 0.0)], what);
        }
        self.floor(&hi.iter().map(|p| p.extend(z.1)).collect::<Vec<_>>(), DVec2::X, what);
    }

    /// An air conditioner's outer half on a wall: `p` its middle there, `out` away from it.
    fn cooler(&mut self, p: DVec3, out: DVec2) {
        let (r, w) = at::AIRE;
        let (h, d) = (w * 0.75, 0.3);
        let u = -out.perp() * -1.0;
        let q = p.truncate() + out * 0.06;
        let (a, b) = (q - u * w * 0.5 + out * d, q + u * w * 0.5 + out * d);
        let (c, e) = (b - out * d, a - out * d);
        let (z0, z1) = (p.z - h * 0.5, p.z + h * 0.5);
        let t = |x: f32, y: f32| DVec2::new((r[0] + 1.0 + x * (r[2] - 2.0)) as f64, (r[1] + 1.0 + y * (r[3] - 2.0)) as f64);
        self.face(&[a.extend(z0), b.extend(z0), b.extend(z1), a.extend(z1)], &[t(0.0, 1.0), t(1.0, 1.0), t(1.0, 0.0), t(0.0, 0.0)]);
        self.wall(b, c, (z0, z1), z1, 0.0, at::CLARO);
        self.wall(e, a, (z0, z1), z1, 0.0, at::CLARO);
        self.floor(&[a.extend(z1), b.extend(z1), c.extend(z1), e.extend(z1)], u, at::CLARO);
        self.floor(&[e.extend(z0), c.extend(z0), b.extend(z0), a.extend(z0)], u, at::NEGRO);
    }

    /// Fronts side by side on a wall, as they are on their own sheet.
    fn show(&mut self, a: DVec2, b: DVec2, pieces: &[Piece], z: (f64, f64), v: (f64, f64)) {
        let d = (b - a).normalize_or_zero();
        for p in pieces {
            let f = &FRONTS[p.front];
            let up = if f.role == Role::Works { v.0 + (v.1 - v.0) * ((z.1 - z.0) / (f.h * 0.88)).min(1.0) } else { v.1 };
            let u = if p.flip { (1.0, 1.0 - p.shown) } else { (0.0, p.shown) };
            let (o, s) = spot(f.sheet, f.at);
            let (l, r) = (a + d * p.s.0, a + d * p.s.1);
            let at = |u: f64, v: f64| Vec2::new(o[0] + s[0] * u as f32, o[1] + s[1] * (1.0 - v) as f32);
            let q = [l.extend(z.0), r.extend(z.0), r.extend(z.1), l.extend(z.1)].map(|p| self.mesh.add_vertex(p.as_vec3()));
            self.mesh.faces.push(Face::new(q.to_vec(), vec![at(u.0, v.0), at(u.1, v.0), at(u.1, up), at(u.0, up)], 0));
            if v.0 > 0.0 || matches!(f.role, Role::Upper | Role::Rear) {
                continue;
            }
            for (_, [x0, y0, x1, y1], deep) in SIGNS.iter().filter(|s| s.0 == f.name) {
                self.sign((a, d), (p.s.0, p.s.1, p.shown, p.flip), z, up, [*x0, 1.0 - *y1, *x1, 1.0 - *y0], *deep, &at);
            }
        }
    }

    /// A sign or an awning out of the front's own photograph: `r` its place there, from
    /// below upwards.
    #[allow(clippy::too_many_arguments)]
    fn sign(&mut self, (a, d): (DVec2, DVec2), (s0, s1, shown, flip): (f64, f64, f64, bool), z: (f64, f64), up: f64, r: [f64; 4], deep: f64, at: &dyn Fn(f64, f64) -> Vec2) {
        let on = |u: f64| s0 + (s1 - s0) * (if flip { 1.0 - u } else { u } / shown).clamp(0.0, 1.0);
        let (u0, u1) = if flip { (r[2], r[0]) } else { (r[0], r[2]) };
        let (l, h) = (on(u0), on(u1));
        let high = |v: f64| z.0 + (z.1 - z.0) * v / up;
        let (z0, z1) = (high(r[1]), high(r[3].min(up)));
        if h - l < 0.4 || r[3] > up + 0.02 || z1 - z0 < 0.1 {
            return;
        }
        let out = -d.perp() * deep.abs();
        let (p, q) = (a + d * (l + 0.01), a + d * (h - 0.01));
        // (its ends and its edges in the colours it has there)
        let e = 0.012;
        let mut face = |pts: [DVec3; 4], uv: [Vec2; 4]| {
            let v = pts.map(|p| self.mesh.add_vertex(p.as_vec3()));
            self.mesh.faces.push(Face::new(v.to_vec(), uv.to_vec(), 0));
        };
        let (c0, c1) = (u0 + (u1 - u0) * e, u1 - (u1 - u0) * e);
        let (b, t) = (r[1], r[3].min(up));
        let edge = |u: f64, v: f64| [at(u, v), at(u, v + 0.004), at(u, v + 0.004), at(u, v)];
        let (p1, q1) = (p + out, q + out);
        if deep > 0.0 {
            face([p1.extend(z0), q1.extend(z0), q1.extend(z1), p1.extend(z1)], [at(u0, b), at(u1, b), at(u1, t), at(u0, t)]);
            face([p1.extend(z1), q1.extend(z1), q.extend(z1), p.extend(z1)], [at(c0, t - 0.01), at(c1, t - 0.01), at(c1, t - 0.004), at(c0, t - 0.004)]);
            face([p.extend(z0), q.extend(z0), q1.extend(z0), p1.extend(z0)], [at(c0, b + 0.004), at(c1, b + 0.004), at(c1, b + 0.01), at(c0, b + 0.01)]);
            face([p.extend(z0), p1.extend(z0), p1.extend(z1), p.extend(z1)], [at(c0, b), at(c0, b), at(c0, t), at(c0, t)]);
            face([q1.extend(z0), q.extend(z0), q.extend(z1), q1.extend(z1)], [at(c1, b), at(c1, b), at(c1, t), at(c1, t)]);
        } else {
            face([p1.extend(z0), q1.extend(z0), q.extend(z1), p.extend(z1)], [at(u0, b), at(u1, b), at(u1, t), at(u0, t)]);
            face([p.extend(z1 - 0.03), q.extend(z1 - 0.03), q1.extend(z0 - 0.02), p1.extend(z0 - 0.02)], [at(c0, t), at(c1, t), at(c1, b + 0.01), at(c0, b + 0.01)]);
            let v = [p.extend(z0), p1.extend(z0), p.extend(z1)].map(|p| self.mesh.add_vertex(p.as_vec3()));
            self.mesh.faces.push(Face::new(v.to_vec(), edge(c0, b)[..3].to_vec(), 0));
            let v = [q1.extend(z0), q.extend(z0), q.extend(z1)].map(|p| self.mesh.add_vertex(p.as_vec3()));
            self.mesh.faces.push(Face::new(v.to_vec(), edge(c1, b)[..3].to_vec(), 0));
        }
    }
}

/// What of a polygon is where `d` is not negative.
fn cut(poly: &[(DVec3, DVec2)], d: impl Fn(DVec2) -> f64) -> Vec<(DVec3, DVec2)> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (a, b) = (d(p.1), d(q.1));
        if a >= -1e-9 {
            out.push(p);
        }
        if (a > 1e-9 && b < -1e-9) || (a < -1e-9 && b > 1e-9) {
            let t = a / (a - b);
            out.push((p.0.lerp(q.0, t), p.1.lerp(q.1, t)));
        }
    }
    out
}

impl House {
    /// How much higher its front reaches than its other walls: the low ones have a false
    /// front more often than not.
    fn crest(&self) -> f64 {
        if self.floors > 2 || self.kind == Kind::Flats || self.pitched().is_some() || mix(self.seed, 101) > 0.62 { 0.0 } else { 0.25 + 0.75 * mix(self.seed, 102) }
    }

    /// Under a roof of tiles: how far back from its front the ridge is. A detail of houses
    /// between neighbours, not of corners.
    fn pitched(&self) -> Option<f64> {
        let r = self.rings.first()?;
        let plain = self.rings.len() == 1 && r.len() == 4 && self.sides[0] == Side::Front && self.sides[1..].iter().all(|s| *s != Side::Front);
        if !plain || self.kind != Kind::House || self.floors > 2 || mix(self.seed, 103) > 0.3 {
            return None;
        }
        let deep = r[1].distance(r[2]).min(r[0].distance(r[3]));
        (deep > 6.0 && r[0].distance(r[1]) > 4.5).then(|| (deep * 0.5).min(4.6))
    }

    /// The building with all its parts: its fronts' sheet first, the walls' and roofs' next.
    pub(crate) fn model(&self) -> Model {
        if self.is_plot() { return self.plot() }
        let (day, night) = FILES[self.sheet()];
        let mat = |name: &str, t: &str, n: Option<&str>| Material { name: name.into(), color: [1.0; 4], texture: Some(t.into()), night_map: n.map(Into::into), specular: [0.03; 3], ..Default::default() };
        Model { parts: vec![Part::new("Building", self.whole())], materials: vec![mat("Building", day, Some(night)), mat("Walls", super::DETAIL, None)] }
    }

    fn whole(&self) -> Mesh {
        let mut m = Maker { mesh: Mesh::default() };
        let (top, seed) = (self.top(), self.seed);
        let r = &self.rings[0];
        let round: f64 = (0..r.len()).map(|i| r[i].distance(r[(i + 1) % r.len()])).sum();
        // (a garden's or a plot's wall: no roof, no parapet)
        let thin = self.rings.len() == 1 && 2.0 * poly::area(r).abs() / round.max(0.1) < 0.4;
        let blind = if self.kind == Kind::Shed && !thin && pick(seed, 3, 2) == 1 { at::CHAPA } else { [at::GRIS, at::BLANCA, at::LADRILLO, at::REVOQUE, at::LADRILLO_VIEJO, at::GRIS, at::BLANCA, at::PELADA][pick(seed, 2, 8)] };
        let u = (r[1] - r[0]).normalize_or_zero();
        if thin {
            let high = top + PARAPET;
            for i in 0..r.len() {
                m.wall(r[i], r[(i + 1) % r.len()], (-SINK, high), high, 7.0 * mix(seed, 104), blind);
            }
            m.floor(&r.iter().map(|p| p.extend(high)).collect::<Vec<_>>(), u, at::CEMENTO);
            return self.done(m);
        }
        let ridge = self.pitched();
        let crest = self.crest();
        for (ri, ring) in self.rings.iter().enumerate() {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                let len = a.distance(b);
                if len < 1e-3 {
                    continue;
                }
                let d = (b - a) / len;
                let side = if ri == 0 { self.sides.get(i).copied().unwrap_or(Side::Back) } else { Side::Back };
                let high = top + PARAPET + if side == Side::Front { crest } else { 0.0 };
                // (its inner face and its top, thick as a wall is)
                let n = d.perp() * THICK;
                let front = side == Side::Front && len >= 2.2;
                if !(ridge.is_some() && ri == 0 && i == 0) {
                    let out = if front && self.kind != Kind::Shed && mix(seed, 105) < 0.6 { -d.perp() * (0.06 + 0.07 * mix(seed, 106)) } else { DVec2::ZERO };
                    m.wall(b + n, a + n, (top, high), high, 0.0, at::GRIS);
                    m.floor(&[(a + out).extend(high), (b + out).extend(high), (b + n).extend(high), (a + n).extend(high)], d, at::CEMENTO);
                    if out != DVec2::ZERO {
                        // a coping that stands out, in the colour the wall's photograph has at its top
                        let z0 = high - 0.13;
                        let rows = self.front(i, len);
                        if let Some((pieces, _, _)) = rows.last() {
                            m.show(a + out, b + out, pieces, (z0, high), (0.955, 0.985));
                        }
                        m.floor(&[a.extend(z0), b.extend(z0), (b + out).extend(z0), (a + out).extend(z0)].map(|p| p), d, at::NEGRO);
                        m.wall(b + out, b, (z0, high), high, 0.0, at::CLARO);
                        m.wall(a, a + out, (z0, high), high, 0.0, at::CLARO);
                    }
                    if side == Side::Front && crest > 0.0 {
                        m.wall(b, b + n, (top + PARAPET, high), high, 0.0, blind);
                        m.wall(a + n, a, (top + PARAPET, high), high, 0.0, blind);
                    }
                }
                if side == Side::Hidden {
                    continue;
                }
                m.wall(a, b, (-SINK, 0.0), 0.0, 0.0, at::GRIS);
                let from = 40.0 * mix(seed, 107 + i as u64);
                match side {
                    Side::Front if front => {
                        let by = high / (top + PARAPET);
                        for (pieces, z, v) in self.front(i, len) {
                            m.show(a, b, &pieces, (z.0 * by, z.1 * by), v);
                        }
                        if self.floors >= 2 && self.floors <= 3 && self.kind != Kind::Shed && mix(seed, 108 + i as u64) < 0.3 {
                            m.cooler((a + d * (len * (0.2 + 0.6 * mix(seed, 109)))).extend(high - 0.95), -d.perp());
                        }
                    }
                    Side::Front => m.wall(a, b, (0.0, high), high, from, at::BLANCA),
                    Side::Back if self.kind == Kind::Flats && len >= 4.0 && self.floors > 1 => {
                        // (the storeys' own windows all round, down to the ground)
                        let rows = self.front(i, len);
                        for (k, (pieces, z, v)) in rows.iter().enumerate() {
                            if k == 0 { m.show(a, b, &rows[1].0, *z, rows[1].2) } else { m.show(a, b, pieces, *z, *v) }
                        }
                    }
                    Side::Back if len >= 3.4 && self.kind != Kind::Shed => self.rear(&mut m, (a, b), i, high, from, blind),
                    _ => m.wall(a, b, (0.0, high), high, from, blind),
                }
            }
        }
        let used = match ridge {
            Some(back) => self.tiles(&mut m, back, blind),
            None => Vec::new(),
        };
        let iron = self.kind == Kind::Shed && self.iron(&mut m, u, blind);
        self.flat(&mut m, u);
        if !iron {
            self.things(&mut m, u, used, blind);
        }
        self.done(m)
    }

    fn done(&self, m: Maker) -> Mesh {
        let mut mesh = m.mesh;
        mesh.weld(1e-4);
        mesh
    }

    /// A wall to the yard: a window to each storey, an air conditioner by some.
    fn rear(&self, m: &mut Maker, (a, b): (DVec2, DVec2), i: usize, high: f64, from: f64, blind: at::Place) {
        let (sheet, len, d) = (self.sheet(), a.distance(b), (b - a).normalize_or_zero());
        let rear = FRONTS.iter().position(|f| f.role == Role::Rear && f.sheet == sheet).unwrap_or(0);
        let (w, tall) = (FRONTS[rear].w, FRONTS[rear].h);
        let n = self.floors.max(1) as usize;
        let s0 = 0.4 + (len - w - 0.8) * mix(self.seed, 80 + i as u64);
        let up = self.top() / n as f64;
        let bit = |m: &mut Maker, s: (f64, f64), z: (f64, f64)| m.wall(a + d * s.0, a + d * s.1, z, high, from + s.0, blind);
        bit(m, (0.0, s0), (0.0, high));
        bit(m, (s0 + w, len), (0.0, high));
        let mut z = 0.0;
        for k in 0..n {
            let sill = up * k as f64 + (up - tall).max(0.1) * 0.6;
            bit(m, (s0, s0 + w), (z, sill));
            z = (sill + tall).min(self.top());
            m.show(a, b, &[Piece { front: rear, s: (s0, s0 + w), shown: 1.0, flip: false }], (sill, z), (0.0, 1.0));
            if mix(self.seed, 120 + k as u64) < 0.3 && len - s0 - w > 1.2 {
                m.cooler((a + d * (s0 + w + 0.6)).extend(sill + 0.5), -d.perp());
            }
        }
        bit(m, (s0, s0 + w), (z, high));
    }

    /// The flat roof, in photographs laid along the front.
    fn flat(&self, m: &mut Maker, u: DVec2) {
        let what = match self.kind {
            Kind::Shed => at::CHAPA,
            Kind::Flats => at::CARPETA,
            _ => [at::MEMBRANA, at::BALDOSON, at::CARPETA, at::MEMBRANA, at::CARPETA][pick(self.seed, 6, 5)],
        };
        let z = self.top();
        let Some(t) = poly::triangulate(&self.rings, DVec2::X, &[]) else { return };
        if self.rings.len() == 1 && self.rings[0].len() == 4 && t.tris.len() == 2 {
            return m.floor(&self.rings[0].iter().map(|p| p.extend(z)).collect::<Vec<_>>(), u, what);
        }
        for tri in &t.tris {
            m.floor(&tri.map(|i| t.points[i].extend(z)), u, what);
        }
    }

    /// Tiles over the front rooms: two slopes with the ridge along the street, gables on the
    /// party walls. What of the roof they take (a middle and how far round it).
    fn tiles(&self, m: &mut Maker, back: f64, blind: at::Place) -> Vec<(DVec2, f64)> {
        let r = &self.rings[0];
        let (a, b) = (r[0], r[1]);
        let (l, k) = ((r[3] - a).normalize_or_zero(), (r[2] - b).normalize_or_zero());
        let z = self.top() + PARAPET;
        let up = 0.5;
        let peak = z + back * up;
        let at_ = |f: f64| (a + l * f, b + k * f);
        let lay = |m: &mut Maker, p: [DVec3; 4], run: (f64, f64)| {
            let w = a.distance(b);
            let s = (1.0 + up * up as f64).sqrt();
            m.laid(&p, &[DVec2::new(0.0, run.0 * s), DVec2::new(w, run.0 * s), DVec2::new(w, run.1 * s), DVec2::new(0.0, run.1 * s)], at::TEJA);
        };
        // the eaves stand out over the footway a little
        let e = 0.38;
        let ((ea, eb), (ra, rb), (ba, bb)) = (at_(-e), at_(back), at_(back * 2.0));
        let low = z - e * up;
        lay(m, [ea.extend(low), eb.extend(low), rb.extend(peak), ra.extend(peak)], (back + e, 0.0));
        lay(m, [bb.extend(z), ba.extend(z), ra.extend(peak), rb.extend(peak)], (back, 0.0));
        m.wall(ea, eb, (low - 0.12, low), low, 0.0, at::CLARO);
        m.floor(&[a.extend(low - 0.12), b.extend(low - 0.12), eb.extend(low - 0.12), ea.extend(low - 0.12)], l, at::CLARO);
        for (p, q, t, f) in [(ba, a, ra, ea), (b, bb, rb, eb)] {
            // (the gable; the eave's end beside it)
            let len = p.distance(q);
            m.laid(&[p.extend(z), q.extend(z), t.extend(peak)], &[DVec2::new(0.0, back), DVec2::new(len, back), DVec2::new(len * 0.5, back - (peak - z))], blind);
            let (s, w) = if p == b { (f, b) } else { (a, f) };
            m.laid(&[s.extend(low - 0.12), w.extend(low - 0.12), if p == b { w.extend(z) } else { w.extend(low) }, if p == b { s.extend(low) } else { s.extend(z) }], &[DVec2::ZERO, DVec2::new(e, 0.0), DVec2::new(e, 0.3), DVec2::new(0.0, 0.3)], at::CLARO);
        }
        m.wall(bb, ba, (self.top(), z), z, 0.0, at::CLARO);
        let c = (at_(back).0 + at_(back).1) * 0.5;
        vec![(c, back.max(a.distance(b) * 0.5) * 1.05)]
    }

    /// A shed's iron: two slopes behind the parapet, falling to the sides.
    fn iron(&self, m: &mut Maker, u: DVec2, blind: at::Place) -> bool {
        let r = &self.rings[0];
        if self.rings.len() != 1 || r.len() != 4 {
            return false;
        }
        let w = r[0].distance(r[1]);
        // (many spans side by side over a broad one)
        let n = (w / 16.0).ceil().max(1.0) as usize;
        let z = self.top() + 0.02;
        let peak = z + w / n as f64 * 0.5 * 0.24;
        for i in 0..n {
            // (its gables stand behind the parapets, not in the photograph's own plane)
            let on = |t: f64| {
                let (f, k) = (r[0].lerp(r[1], (i as f64 + t) / n as f64), r[3].lerp(r[2], (i as f64 + t) / n as f64));
                let d = (k - f).normalize_or_zero() * (THICK + 0.05).min(f.distance(k) * 0.2);
                (f + d, k - d)
            };
            let ((a, d), (p, q), (b, c)) = (on(0.0), on(0.5), on(1.0));
            let lay = |m: &mut Maker, pts: [DVec3; 4]| m.laid(&pts, &pts.map(|p| DVec2::new(p.truncate().dot(u.perp()) + 400.0, p.truncate().dot(u) + 400.0)), at::CHAPA);
            lay(m, [a.extend(z), p.extend(peak), q.extend(peak), d.extend(z)]);
            lay(m, [p.extend(peak), b.extend(z), c.extend(z), q.extend(peak)]);
            let l = a.distance(b);
            m.laid(&[a.extend(z), b.extend(z), p.extend(peak)], &[DVec2::new(0.0, 3.0), DVec2::new(l, 3.0), DVec2::new(l * 0.5, 3.0 - (peak - z))], blind);
            m.laid(&[c.extend(z), d.extend(z), q.extend(peak)], &[DVec2::new(0.0, 3.0), DVec2::new(l, 3.0), DVec2::new(l * 0.5, 3.0 - (peak - z))], blind);
        }
        true
    }

    /// What stands on the roof, each where there is room for it.
    fn things(&self, m: &mut Maker, u: DVec2, mut used: Vec<(DVec2, f64)>, blind: at::Place) {
        let (z, seed) = (self.top(), self.seed);
        let to_edge = |p: DVec2| self.rings.iter().flat_map(|r| (0..r.len()).map(move |i| crate::roads::dist_to_segment(p, r[i], r[(i + 1) % r.len()]))).fold(f64::MAX, f64::min);
        let spots: Vec<(f64, DVec2)> = super::super::site::samples(&self.rings, 90).into_iter().map(|p| (to_edge(p) - THICK, p)).collect();
        let mut place = |r: f64, salt: u64| -> Option<DVec2> {
            let ok: Vec<DVec2> = spots.iter().filter(|(e, p)| *e > r + 0.1 && used.iter().all(|(q, s)| q.distance(*p) > r + s + 0.2)).map(|s| s.1).collect();
            let p = (!ok.is_empty()).then(|| ok[pick(seed, salt, ok.len())])?;
            used.push((p, r));
            Some(p)
        };
        let tank = |m: &mut Maker, c: DVec2, z: f64| {
            let (r, h) = ([0.48, 0.55, 0.62][pick(seed, 130, 3)], 1.0 + 0.4 * mix(seed, 131));
            let what = [at::NEGRO, at::CLARO, at::CEMENTO, at::NEGRO][pick(seed, 132, 4)];
            m.round(c, (r, r), (z, z + h), 10, what);
            m.round(c, (r, r * 0.35), (z + h, z + h + 0.22), 10, what);
        };
        if self.kind == Kind::Flats && self.floors >= 4 {
            // the lift's room, the building's own tank on it
            if let Some(c) = place(2.0, 133) {
                m.stand(c, u, DVec2::new(3.2, 2.8), (z, z + 2.7), at::GRIS, at::CARPETA);
                m.stand(c, u, DVec2::new(2.3, 1.9), (z + 2.7, z + 4.4), at::BLANCA, at::CEMENTO);
            }
            for k in 0..3 {
                if mix(seed, 134 + k) < 0.6 {
                    if let Some(c) = place(0.55, 137 + k) {
                        m.stand(c, u, DVec2::new(0.85, 0.35), (z, z + 0.7), at::CLARO, at::CLARO);
                    }
                }
            }
        } else {
            let hut = mix(seed, 140) < 0.28;
            let mut on = None;
            if hut {
                // the stairs come up in a hut of their own
                if let Some(c) = place(1.55, 141) {
                    m.stand(c, u, DVec2::new(2.1, 2.5), (z, z + 2.3), blind, at::CARPETA);
                    let (w, q) = (0.4, c + u * 1.06);
                    m.wall(q - u.perp() * w, q + u.perp() * w, (z + 0.02, z + 1.98), z + 2.0, 0.0, at::NEGRO);
                    on = Some(c);
                }
            }
            if mix(seed, 9) < 0.72 {
                if let Some(c) = on.filter(|_| pick(seed, 142, 3) > 0) {
                    tank(m, c, z + 2.3);
                } else if let Some(c) = place(0.75, 143) {
                    let foot = 0.35 + 0.9 * mix(seed, 10);
                    m.stand(c, u, DVec2::new(1.25, 1.25), (z, z + foot), [at::LADRILLO, at::GRIS][pick(seed, 144, 2)], at::CEMENTO);
                    tank(m, c, z + foot);
                }
            }
            if mix(seed, 145) < 0.5 {
                if let Some(c) = place(0.3, 146) {
                    let h = 0.7 + 0.6 * mix(seed, 147);
                    m.stand(c, u, DVec2::splat(0.38), (z, z + h), [at::LADRILLO, at::CEMENTO][pick(seed, 148, 2)], at::NEGRO);
                    m.stand(c, u, DVec2::splat(0.5), (z + h + 0.12, z + h + 0.2), at::CEMENTO, at::CEMENTO);
                }
            }
            if mix(seed, 149) < 0.3 {
                if let Some(c) = place(0.5, 150) {
                    m.stand(c, u, DVec2::new(0.82, 0.32), (z + 0.1, z + 0.68), at::CLARO, at::CLARO);
                }
            }
        }
        if mix(seed, 151) < 0.4 {
            if let Some(c) = place(0.1, 152) {
                // an aerial: a mast and its rods
                let h = 2.6 + 1.6 * mix(seed, 153);
                let v = DVec2::from_angle(0.6 + 0.5 * mix(seed, 154));
                m.stand(c, v, DVec2::splat(0.045), (z, z + h), at::METAL, at::METAL);
                m.stand(c, v, DVec2::new(1.3, 0.035), (z + h - 0.1, z + h - 0.06), at::METAL, at::METAL);
                for k in 0..4 {
                    m.stand(c + v * (0.4 * k as f64 - 0.6), v, DVec2::new(0.025, 0.75 - 0.1 * k as f64), (z + h - 0.09, z + h - 0.065), at::METAL, at::METAL);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::old::tests::some;
    use super::*;

    /// Whole and closed to the street, each front face on the photographs' sheet, nothing
    /// looking at a picture's outside; and what it costs the game.
    #[test]
    fn a_whole_building_is_sound() {
        let (mut most, mut sum, mut n, mut pitched) = (0, 0, 0, 0);
        for h in some() {
            for seed in 0..80 {
                let h = House { seed, ..h.clone() };
                let m = h.whole();
                assert!(m.is_valid());
                let tris: usize = m.faces.iter().map(|f| f.verts.len() - 2).sum();
                most = most.max(tris);
                sum += tris;
                n += 1;
                pitched += usize::from(h.pitched().is_some());
                assert!(m.faces.iter().all(|f| f.uvs.iter().all(|u| u.min_element() > 0.0 && u.max_element() < 1.0)));
                let (a, b) = (h.rings[0][0], h.rings[0][1]);
                let high = h.top() + PARAPET + h.crest();
                let street: f32 = (0..m.faces.len()).filter(|f| m.faces[*f].material == 0 && m.face_normal(*f).y < -0.99 && m.face_center(*f).y.abs() < 1e-3).map(|f| m.face_area(f)).sum();
                assert!((street as f64 - a.distance(b) * high).abs() < 0.05 * high, "{:?} {seed}: {street}", h.kind);
                let area = poly::area(&h.rings[0]).abs() - h.rings.get(1).map_or(0.0, |r| poly::area(r).abs());
                let up: f32 = (0..m.faces.len()).filter(|f| m.face_normal(*f).z > 0.99 && (m.face_center(*f).z - h.top() as f32).abs() < 1e-3).map(|f| m.face_area(f)).sum();
                assert!((up as f64 - area).abs() < 0.2, "{:?} {seed}: the roof {up} of {area}", h.kind);
            }
        }
        println!("SHOW triangles: {} on average, {most} at most; {pitched} of {n} with tiles", sum / n);
        assert!(sum / n < 560);
    }
}
