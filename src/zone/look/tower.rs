//! Blocks of flats with 3D balconies, distinct ground floors, blind party walls,
//! occasional overhangs and top-floor setbacks, and a roof with a machine room and tank.

use std::path::Path;

use glam::{DVec2, Vec2};
use openmapper_mesh::{Face, Material, Mesh, Model, Part};
use sha2::{Digest, Sha256};

use super::{
    fill, mix, pick, Blank, House, Maker, Piece, Role, Side, FILES, FRONTS, PAINTER,
    PARAPET, SINK,
};
use crate::editable;
use crate::install::Roots;

const TOWER_VERSION: u32 = 1;
const RAILINGS: &str = "torre_barandas.dds";

/// A block of flats with balconies: `house` is its footprint, storeys, height and number.
#[derive(Debug, Clone)]
pub struct Tower {
    pub house: House,
    /// Shops on its ground floor beside the way in.
    pub shops: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BalconyKind {
    Full,
    Split,
    Middle,
    None,
}

impl Tower {
    /// The name of what it makes: the same for the same building, never a `House`'s.
    pub fn key(&self) -> String {
        let mut h = Sha256::new();
        h.update(b"torre");
        h.update(TOWER_VERSION.to_le_bytes());
        for r in &self.house.rings {
            h.update((r.len() as u32).to_le_bytes());
            for p in r {
                h.update(((p.x * 100.0).round() as i64).to_le_bytes());
                h.update(((p.y * 100.0).round() as i64).to_le_bytes());
            }
        }
        h.update(self.house.sides.iter().map(|s| *s as u8).collect::<Vec<_>>());
        h.update([self.house.kind as u8, self.house.floors as u8, u8::from(self.shops)]);
        h.update(((self.house.height * 100.0).round() as i64).to_le_bytes());
        h.update(self.house.seed.to_le_bytes());
        h.finalize()[..6].iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn build(&self) -> Mesh {
        let h = &self.house;
        let sheet = h.sheet();
        let mut m = Maker { mesh: Mesh::default(), sheet };
        let Some(ring) = h.rings.first() else { return m.mesh };
        let n = h.floors.max(2) as usize;
        let top = h.height;
        let g = ((top + PARAPET) / n as f64 * 1.1).clamp(3.0, 3.8);
        let up = (top - g) / (n - 1) as f64;
        let blind = [Blank::Grey, Blank::White, Blank::Brick, Blank::Grey, Blank::Brick][pick(h.seed, 2, 5)];
        let grey = m.blank(Blank::Grey);
        let white = m.blank(Blank::White);

        let front_edges: Vec<usize> = (0..ring.len()).filter(|i| h.sides.get(*i) == Some(&Side::Front)).collect();
        let single_front = (front_edges.len() == 1).then(|| front_edges[0]);
        let depth = single_front.map_or(0.0, |fi| {
            let (a, b) = (ring[fi], ring[(fi + 1) % ring.len()]);
            let d = (b - a).normalize_or_zero();
            let inw = DVec2::new(-d.y, d.x);
            ring.iter().map(|p| (*p - a).dot(inw)).fold(0.0_f64, f64::max)
        });
        let can_shape = single_front.is_some() && n >= 6 && depth >= 12.0;
        let overhang = can_shape && mix(h.seed, 200) < 0.45;
        let setback = can_shape && mix(h.seed, 201) < 0.40;
        let ext = if overhang { 1.0 } else { 0.0 };
        let z_set = top - up;
        let bal_kind = match mix(h.seed, 202) {
            x if x < 0.55 => BalconyKind::Full,
            x if x < 0.75 => BalconyKind::Split,
            x if x < 0.90 => BalconyKind::Middle,
            _ => BalconyKind::None,
        };
        let rail_row = pick(h.seed, 203, 4);

        let mut top_ring = ring.clone();
        if let Some(fi) = single_front.filter(|_| setback) {
            let next = (fi + 1) % ring.len();
            let d = (ring[next] - ring[fi]).normalize_or_zero();
            let inw = DVec2::new(-d.y, d.x);
            top_ring[fi] = ring[fi] + inw * 2.6;
            top_ring[next] = ring[next] + inw * 2.6;
        }

        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let len = a.distance(b);
            let side = h.sides.get(i).copied().unwrap_or(Side::Back);
            let is_shaped = single_front == Some(i);

            // footing below ground
            m.panel(a, b, (0.0, len), (-SINK, 0.0), grey, (0.0, 1.0), (0.0, 0.45));

            match side {
                // (up against another part of the same building)
                Side::Hidden => {}
                Side::Front if len >= 2.2 => {
                    let salt = 1000 * (i as u64 + 1);
                    let (ground, door_photo) = self.ground_front(len, g, sheet, salt);
                    for (pieces, s_blank) in ground {
                        if let Some(pieces) = pieces {
                            m.show(a, b, &pieces, (0.0, g), (0.0, 1.0));
                        } else if let Some(s) = s_blank {
                            bare_wide(&mut m, a, b, s, (0.0, g), Blank::White);
                        }
                    }

                    let mut list = h.list(Role::Storey, up, sheet);
                    if list.iter().any(|f| Some(FRONTS[*f].photo) == door_photo) && pick(h.seed, 48, 3) > 0 {
                        list.retain(|f| Some(FRONTS[*f].photo) == door_photo);
                    }
                    let row = fill(&list, len, h.seed, salt + 7);

                    let d = (b - a).normalize_or_zero();
                    let out = DVec2::new(d.y, -d.x);
                    let (oa, ob) = if is_shaped && overhang { (a + out * ext, b + out * ext) } else { (a, b) };
                    let upper_main = if is_shaped && setback { n - 2 } else { n - 1 };
                    let z_upper_top = g + up * upper_main as f64;

                    // overhang soffit and side cheeks
                    if is_shaped && overhang {
                        quad_down(&mut m, a, b, oa, ob, g, white);
                        let cheek_top = if setback { z_set } else { top + PARAPET };
                        bare_wide(&mut m, a, oa, (0.0, ext), (g, cheek_top), Blank::White);
                        bare_wide(&mut m, ob, b, (0.0, ext), (g, cheek_top), Blank::White);
                    }

                    for k in 0..upper_main {
                        let z0 = g + up * k as f64;
                        let z1 = g + up * (k + 1) as f64;
                        m.show(oa, ob, &row, (z0, z1), (0.0, 1.0));
                        if len >= 4.0 && bal_kind != BalconyKind::None {
                            let proj = if is_shaped && overhang { 0.6 } else { 1.1 };
                            for span in balcony_spans(len, bal_kind) {
                                add_balcony(&mut m, oa, ob, span, z0, proj, rail_row);
                            }
                        }
                    }

                    if is_shaped && setback {
                        let (sa, sb) = (top_ring[i], top_ring[(i + 1) % ring.len()]);
                        // terrace floor from overhang/front line to setback wall
                        let terrace = m.blank(Blank::Terrace);
                        quad_up(&mut m, sa, sb, oa, ob, z_set, terrace);
                        // terrace front railing
                        add_railing(&mut m, oa, ob, (0.0, len), z_set, 0.0, rail_row);
                        // setback top storey and its parapet
                        m.show(sa, sb, &row, (z_set, top), (0.0, 1.0));
                        m.panel(sa, sb, (0.0, len), (top, top + PARAPET), white, (0.0, 1.0), (0.0, 0.2));
                        m.panel(sb, sa, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                    } else {
                        m.panel(oa, ob, (0.0, len), (z_upper_top, top + PARAPET), white, (0.0, 1.0), (0.0, 0.2));
                        m.panel(ob, oa, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                    }
                }
                Side::Front => {
                    bare_wide(&mut m, a, b, (0.0, len), (0.0, top + PARAPET), Blank::White);
                    m.panel(b, a, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                }
                Side::Back => {
                    build_back(&mut m, a, b, len, n, g, up, top, sheet, blind);
                    m.panel(b, a, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                }
                Side::Party => {
                    if setback {
                        let (ta, tb) = (top_ring[i], top_ring[(i + 1) % ring.len()]);
                        let tlen = ta.distance(tb);
                        if (ta - a).length() > 1e-4 || (tb - b).length() > 1e-4 {
                            bare_wide(&mut m, a, b, (0.0, len), (0.0, z_set), blind);
                            bare_wide(&mut m, ta, tb, (0.0, tlen), (z_set, top + PARAPET), blind);
                            m.panel(tb, ta, (0.0, tlen), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                        } else {
                            bare_wide(&mut m, a, b, (0.0, len), (0.0, top + PARAPET), blind);
                            m.panel(b, a, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                        }
                    } else {
                        bare_wide(&mut m, a, b, (0.0, len), (0.0, top + PARAPET), blind);
                        m.panel(b, a, (0.0, len), (top, top + PARAPET), grey, (0.0, 1.0), (0.6, 0.75));
                    }
                }
            }
        }

        let mut upper = h.clone();
        if setback {
            upper.rings[0] = top_ring;
        }
        // if overhang without setback, roof covers the overhang strip too
        if let Some(fi) = single_front.filter(|_| overhang && !setback) {
            let next = (fi + 1) % ring.len();
            let (a, b) = (ring[fi], ring[next]);
            let d = (b - a).normalize_or_zero();
            let out = DVec2::new(d.y, -d.x);
            let screed = m.blank(Blank::Screed);
            quad_up(&mut m, a, b, a + out * ext, b + out * ext, top, screed);
        }
        upper.roof(&mut m, top);
        roof_structures(&upper, &mut m, top, blind);

        let mut mesh = m.mesh;
        mesh.weld(1e-4);
        mesh
    }

    fn ground_front(&self, len: f64, g: f64, sheet: usize, salt: u64) -> (Vec<(Option<Vec<Piece>>, Option<(f64, f64)>)>, Option<usize>) {
        let h = &self.house;
        let doors = h.list(Role::Entrance, g, sheet);
        if doors.is_empty() {
            return (vec![(None, Some((0.0, len)))], None);
        }
        let door = doors[pick(h.seed, 47, doors.len())];
        let door_photo = Some(FRONTS[door].photo);
        let w = FRONTS[door].w;

        if len < w * 1.6 {
            return (vec![(Some(fill(&[door], len, h.seed, salt)), None)], door_photo);
        }

        let side_list: Vec<usize> = if self.shops {
            let mut shops = h.list(Role::Shop, g, sheet);
            if sheet >= 4 {
                shops.retain(|f| (0.76..1.3).contains(&(g / FRONTS[*f].h)));
                shops.extend(doors.iter().copied().filter(|f| *f != door));
            }
            shops
        } else {
            doors.iter().copied().filter(|f| *f != door).collect()
        };

        if side_list.is_empty() {
            let s0 = ((len - w) * 0.5).max(0.0);
            let s1 = (s0 + w).min(len);
            let mut out = Vec::new();
            if s0 > 0.05 {
                out.push((None, Some((0.0, s0))));
            }
            out.push((Some(vec![Piece { front: door, s: (s0, s1), shown: 1.0, flip: pick(h.seed, 43, 2) == 1 }]), None));
            if len - s1 > 0.05 {
                out.push((None, Some((s1, len))));
            }
            return (out, door_photo);
        }

        let rest = fill(&side_list, len - w, h.seed, salt);
        let before = pick(h.seed, 42 + salt, rest.len() + 1);
        let mut ground = Vec::new();
        let mut s = 0.0;
        for k in 0..=rest.len() {
            if k == before {
                ground.push(Piece { front: door, s: (s, s + w), shown: 1.0, flip: pick(h.seed, 43, 2) == 1 });
                s += w;
            }
            if let Some(p) = rest.get(k) {
                let l = p.s.1 - p.s.0;
                ground.push(Piece { s: (s, s + l), ..*p });
                s += l;
            }
        }
        (vec![(Some(ground), None)], door_photo)
    }
}

/// Bare wall in larger panels (about 8 m × 6.4 m) to stay within the triangle budget.
fn bare_wide(m: &mut Maker, a: DVec2, b: DVec2, s: (f64, f64), z: (f64, f64), what: Blank) {
    let (n, k_n) = (((s.1 - s.0) / 8.0).round().max(1.0) as usize, ((z.1 - z.0) / 6.4).round().max(1.0) as usize);
    let on = m.blank(what);
    for i in 0..n {
        for k in 0..k_n {
            let at = |r: (f64, f64), i: usize, n: usize| (r.0 + (r.1 - r.0) * i as f64 / n as f64, r.0 + (r.1 - r.0) * (i + 1) as f64 / n as f64);
            let zz = at(z, k, k_n);
            m.panel(a, b, at(s, i, n), zz, on, if (i + k) % 2 == 1 { (1.0, 0.0) } else { (0.0, 1.0) }, (0.0, ((zz.1 - zz.0) / 6.4).min(1.0)));
        }
    }
}

fn balcony_spans(len: f64, kind: BalconyKind) -> Vec<(f64, f64)> {
    match kind {
        BalconyKind::Full => vec![(0.3, len - 0.3)],
        BalconyKind::Split => {
            let mid = len * 0.5;
            vec![(0.3, mid - 0.3), (mid + 0.3, len - 0.3)]
        }
        BalconyKind::Middle => vec![((len * 0.25).max(0.3), (len * 0.75).min(len - 0.3))],
        BalconyKind::None => Vec::new(),
    }
}

fn quad_up(m: &mut Maker, p0: DVec2, q0: DVec2, p1: DVec2, q1: DVec2, z: f64, on: ([f32; 2], [f32; 2])) {
    m.face(&[p0.extend(z), p1.extend(z), q1.extend(z), q0.extend(z)], on, &[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]);
}

fn quad_down(m: &mut Maker, p0: DVec2, q0: DVec2, p1: DVec2, q1: DVec2, z: f64, on: ([f32; 2], [f32; 2])) {
    m.face(&[p0.extend(z), q0.extend(z), q1.extend(z), p1.extend(z)], on, &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
}

fn add_balcony(m: &mut Maker, a: DVec2, b: DVec2, s: (f64, f64), z0: f64, proj: f64, rail_row: usize) {
    let d = (b - a).normalize_or_zero();
    let out = DVec2::new(d.y, -d.x);
    let p0 = a + d * s.0;
    let q0 = a + d * s.1;
    let p1 = p0 + out * proj;
    let q1 = q0 + out * proj;
    let z1 = z0 + 0.15;
    let slab = m.blank(Blank::White);

    quad_up(m, p0, q0, p1, q1, z1, slab);
    quad_down(m, p0, q0, p1, q1, z0, slab);
    // slab fascias: front, left, right
    let span = s.1 - s.0;
    m.panel(p1, q1, (0.0, span), (z0, z1), slab, (0.0, 1.0), (0.0, 0.15));
    m.panel(p0, p1, (0.0, proj), (z0, z1), slab, (0.0, 1.0), (0.0, 0.15));
    m.panel(q1, q0, (0.0, proj), (z0, z1), slab, (0.0, 1.0), (0.0, 0.15));

    add_railing(m, a, b, s, z1, proj, rail_row);
}

fn add_railing(m: &mut Maker, a: DVec2, b: DVec2, s: (f64, f64), z0: f64, proj: f64, row: usize) {
    let d = (b - a).normalize_or_zero();
    let out = DVec2::new(d.y, -d.x);
    let z1 = z0 + 1.0;
    let p0 = a + d * s.0;
    let q0 = a + d * s.1;
    let p1 = p0 + out * proj;
    let q1 = q0 + out * proj;

    let v_top = (row as f32 * 128.0 + 1.0) / 512.0;
    let v_bot = ((row + 1) as f32 * 128.0 - 1.0) / 512.0;
    let mut rail_quad = |u0: DVec2, u1: DVec2| {
        let u_max = (u0.distance(u1) / 2.0) as f32;
        let pts = [u0.extend(z0), u1.extend(z0), u1.extend(z1), u0.extend(z1)];
        let uvs = vec![Vec2::new(0.0, v_bot), Vec2::new(u_max, v_bot), Vec2::new(u_max, v_top), Vec2::new(0.0, v_top)];
        let v = pts.iter().map(|p| m.mesh.add_vertex(p.as_vec3())).collect();
        m.mesh.faces.push(Face::new(v, uvs, 1));
    };

    // front: outer and inner (0.03 m inward)
    rail_quad(p1, q1);
    rail_quad(q1 - out * 0.03, p1 - out * 0.03);

    if proj > 0.05 {
        // left side: outer and inner
        rail_quad(p0, p1);
        rail_quad(p1 + d * 0.03 - out * 0.03, p0 + d * 0.03);
        // right side: outer and inner
        rail_quad(q1, q0);
        rail_quad(q0 - d * 0.03, q1 - d * 0.03 - out * 0.03);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_back(m: &mut Maker, a: DVec2, b: DVec2, len: f64, n: usize, g: f64, up: f64, top: f64, sheet: usize, blind: Blank) {
    let Some(rear) = FRONTS.iter().position(|f| f.role == Role::Rear && f.sheet == sheet) else {
        bare_wide(m, a, b, (0.0, len), (0.0, top + PARAPET), blind);
        return;
    };
    let (w, tall) = (FRONTS[rear].w, FRONTS[rear].h);
    let cols = (1..=3).rev().find(|&c| len >= c as f64 * w + (c as f64 - 1.0) * 0.8 + 0.8).unwrap_or(0);
    if cols == 0 {
        bare_wide(m, a, b, (0.0, len), (0.0, top + PARAPET), blind);
        return;
    }

    let gap = (len - cols as f64 * w) / (cols as f64 + 1.0);
    let mut x = 0.0;
    for c in 0..cols {
        let x0 = gap + c as f64 * (w + gap);
        let x1 = x0 + w;
        if x0 - x > 1e-3 {
            bare_wide(m, a, b, (x, x0), (0.0, top + PARAPET), blind);
        }
        let mut from = 0.0;
        for k in 0..n {
            let (z0, z1) = if k == 0 { (0.0, g) } else { (g + up * (k - 1) as f64, g + up * k as f64) };
            let sill = z0 + (z1 - z0 - tall).max(0.1) * 0.6;
            m.panel(a, b, (x0, x1), (from, sill), m.blank(blind), (0.0, 1.0), (0.0, ((sill - from) / 3.2).min(1.0)));
            let one = [Piece { front: rear, s: (x0, x1), shown: 1.0, flip: false }];
            from = (sill + tall).min(z1);
            m.show(a, b, &one, (sill, from), (0.0, 1.0));
        }
        m.panel(a, b, (x0, x1), (from, top + PARAPET), m.blank(blind), (0.0, 1.0), (0.0, ((top + PARAPET - from) / 3.2).min(1.0)));
        x = x1;
    }
    if len - x > 1e-3 {
        bare_wide(m, a, b, (x, len), (0.0, top + PARAPET), blind);
    }
}

fn roof_structures(upper: &House, m: &mut Maker, top: f64, blind: Blank) {
    let to_edge = |p: DVec2| upper.rings.iter().flat_map(|r| (0..r.len()).map(move |i| crate::roads::dist_to_segment(p, r[i], r[(i + 1) % r.len()]))).fold(f64::MAX, f64::min);
    let best = crate::zone::site::samples(&upper.rings, 40).into_iter().map(|p| (to_edge(p), p)).max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, c)) = best.filter(|(room, _)| *room >= 2.2) {
        let (hx, hy, h) = (1.6, 1.5, 2.7);
        let pts = [
            DVec2::new(c.x - hx, c.y - hy),
            DVec2::new(c.x + hx, c.y - hy),
            DVec2::new(c.x + hx, c.y + hy),
            DVec2::new(c.x - hx, c.y + hy),
        ];
        let wall = m.blank(blind);
        for i in 0..4 {
            let (a, b) = (pts[i], pts[(i + 1) % 4]);
            m.panel(a, b, (0.0, a.distance(b)), (top, top + h), wall, (0.0, 1.0), (0.0, 1.0));
        }
        m.face(&pts.map(|p| p.extend(top + h)), m.blank(Blank::Screed), &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        upper.tank(m, top + h);
    } else {
        upper.tank(m, top);
    }
}

/// Four railing styles stacked in 128-px rows (1 m high × 2 m wide each):
/// white bars, black bars, opaque frosted glass with frame, and lattice.
fn railings_picture() -> image::RgbaImage {
    image::RgbaImage::from_fn(512, 512, |x, y| {
        let row = y / 128;
        let ry = y % 128;
        match row {
            // white bars
            0 => {
                let rail = ry < 9 || ry >= 119;
                let bar = (x % 32) < 6;
                if rail || bar { image::Rgba([232, 232, 228, 255]) } else { image::Rgba([0, 0, 0, 0]) }
            }
            // black bars
            1 => {
                let rail = ry < 9 || ry >= 119;
                let bar = (x % 32) < 6;
                if rail || bar { image::Rgba([38, 40, 44, 255]) } else { image::Rgba([0, 0, 0, 0]) }
            }
            // opaque frosted glass with frame
            2 => {
                let frame = ry < 10 || ry >= 118 || (x % 256) < 8 || (x % 256) >= 248;
                if frame { image::Rgba([72, 76, 82, 255]) } else { image::Rgba([195, 208, 214, 255]) }
            }
            // lattice
            _ => {
                let rail = ry < 9 || ry >= 119;
                let diag = ((x + ry) % 32) < 5 || ((x + 512 - ry) % 32) < 5;
                if rail || diag { image::Rgba([62, 66, 70, 255]) } else { image::Rgba([0, 0, 0, 0]) }
            }
        }
    })
}

/// The railings' picture and the fronts' sheets written beside the map's buildings, once.
pub fn write_pictures(roots: &Roots, map: &str) -> anyhow::Result<()> {
    super::write_pictures(roots, map)?;
    let (dir, _) = editable::folder_of(roots, &crate::building_gen::rel_of(map, "x"));
    let tex = dir.join("texture");
    write_railings(&tex)
}

fn write_railings(tex: &Path) -> anyhow::Result<()> {
    let _one = PAINTER.lock().unwrap_or_else(|e| e.into_inner());
    let dst = tex.join(RAILINGS);
    if dst.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(tex)?;
    let bytes = crate::import3d::textures::dds_dxt(&railings_picture(), 1);
    let part = tex.join(format!("{RAILINGS}.part"));
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, dst)?;
    Ok(())
}

fn source(name: &str, t: &Tower) -> editable::Source {
    let (day, night) = FILES[t.house.sheet()];
    let building = Material { name: "Building".into(), color: [1.0; 4], texture: Some(day.into()), night_map: Some(night.into()), specular: [0.03; 3], ..Default::default() };
    let railing = Material { name: "Railing".into(), color: [1.0; 4], texture: Some(RAILINGS.into()), alpha: 1, specular: [0.03; 3], ..Default::default() };
    editable::Source { name: name.into(), model: Model { parts: vec![Part::new("Building", t.build())], materials: vec![building, railing] }, collision: true, ..Default::default() }
}

/// Make the building, unless it is made already; its file as the map names it.
pub fn make(roots: &Roots, map: &str, t: &Tower) -> anyhow::Result<String> {
    let rel = crate::building_gen::rel_of(map, &t.key());
    if editable::is_editable(roots, &rel) && editable::sco_path(roots, &rel).is_some() {
        return Ok(rel);
    }
    editable::save(roots, &rel, &source(&format!("Torre {}", t.key()), t))?;
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zone::look::Kind;

    fn lot(w: f64, d: f64, floors: u32, seed: u64) -> House {
        House {
            rings: vec![vec![DVec2::ZERO, DVec2::new(w, 0.0), DVec2::new(w, d), DVec2::new(0.0, d)]],
            sides: vec![Side::Front, Side::Party, Side::Back, Side::Party],
            kind: Kind::Flats,
            floors,
            height: 3.1 * floors as f64,
            seed,
        }
    }

    #[test]
    fn towers_face_out_and_keep_their_size() {
        for floors in [4, 6, 12, 20] {
            for w in [8.66, 12.0, 17.3] {
                for seed in 0..12 {
                    for shops in [false, true] {
                        let house = lot(w, 20.0, floors, seed);
                        let t = Tower { house: house.clone(), shops };
                        let m = t.build();
                        assert!(m.is_valid(), "invalid mesh for {floors}f {w}m seed={seed} shops={shops}");

                        // key stability and distinctness
                        assert_eq!(t.key(), Tower { house: house.clone(), shops }.key());
                        assert_ne!(t.key(), Tower { house: house.clone(), shops: !shops }.key());
                        assert_ne!(t.key(), house.key());

                        let (lo, hi) = m.bounds().unwrap();
                        assert!(lo.y >= -1.6 - 1e-3, "front exceeds 1.6 m: {}", lo.y);
                        assert!(hi.y <= 20.0 + 1e-3, "back exceeds lot: {}", hi.y);
                        assert!(lo.x >= -1e-3 && hi.x <= w as f32 + 1e-3, "sides exceed lot: {}..{}", lo.x, hi.x);

                        let has_railing = m.faces.iter().any(|f| f.material == 1);
                        let has_building = m.faces.iter().any(|f| f.material == 0);
                        assert!(has_building);
                        if mix(seed, 202) < 0.90 {
                            assert!(has_railing, "expected railings for seed={seed}");
                        }

                        // nothing over the sidewalk below 3.0 m
                        for v in &m.positions {
                            if v.y < -1e-3 {
                                assert!(v.z >= 3.0 - 1e-3, "piece over sidewalk below 3.0 m: {v}");
                            }
                        }

                        // walls face out; roof and top balcony slabs face up
                        let c = glam::Vec3::new(w as f32 * 0.5, 10.0, 0.0);
                        for f in 0..m.faces.len() {
                            let (n, p) = (m.face_normal(f), m.face_center(f));
                            if m.faces[f].material == 0 && n.z.abs() < 0.1 && p.y >= -1e-3 && p.z < house.height as f32 - 0.01 {
                                assert!(n.dot(p - c) > 0.0, "wall at {p} faces {n}");
                            }
                            if (p.z - house.height as f32).abs() < 1e-3 && n.z.abs() > 0.9 {
                                assert!(n.z > 0.9, "roof at {p} faces {n}");
                            }
                        }
                    }
                }
            }
        }

        // triangle budget: <= 1400 for 12 floors, 10 m front, 20 m depth
        for seed in 0..12 {
            let t = Tower { house: lot(10.0, 20.0, 12, seed), shops: true };
            let m = t.build();
            let tris: usize = m.faces.iter().map(|f| f.verts.len() - 2).sum();
            assert!(tris <= 1400, "too many triangles for seed={seed}: {tris}");
        }
    }
}
