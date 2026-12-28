//! The planted strip where a bus corridor's lanes shift to make room for a platform (as on Juan
//! B. Justo): the wedge left between them and the cars, a low border of concrete round it, long
//! strap-leaved plants close together, and a guard of yellow timber on the cars' side.

use super::*;

/// The pictures it is made of; the leaves' is cut out.
pub(super) const LEAVES: &str = "om_agapantos.png";
const EARTH: &str = "om_cantero_tierra.png";
const GUARD: &str = "om_defensa_madera.png";

/// Narrower than this there is none (m).
pub(super) const LEAST: f64 = 0.85;
/// The borders' thickness and height, how high the earth lies in them, and the guard's depth
/// and height (m).
const BORDER: f64 = 0.15;
const HIGH: f64 = 0.27;
const EARTH_AT: f64 = 0.20;
const GUARD_DEEP: f64 = 0.13;
const GUARD_HIGH: f64 = 0.24;
/// How much of the guard its picture shows along it (m).
const GUARD_LONG: f64 = 3.0;

/// A place along it: how far along, its edge at the bus lane on the roadway, the way across to
/// the cars, and how wide it is there.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rib {
    pub at: f64,
    pub edge: DVec3,
    pub out: DVec2,
    pub wide: f64,
}

pub(super) fn lay(mesh: &mut Mesh, ribs: &[Rib], tex_dir: &Path) {
    if ribs.len() < 2 || ribs[ribs.len() - 1].at - ribs[0].at < 1.0 { return }
    let mut mat = |name: &str, make: &dyn Fn() -> image::RgbaImage| { let _ = crate::surfaces::keep(tex_dir, name, make); mesh.material(Some(tex_dir.join(name))) };
    let kerb = mat("om_kerb.png", &|| crate::surfaces::kerbstone(12));
    let (earth, guard, leaves) = (mat(EARTH, &earth_picture), mat(GUARD, &guard_picture), mat(LEAVES, &leaves_picture));
    let place = |r: &Rib, d: f64, z: f64| r.edge + (r.out * d).extend(z);
    // (across it: from (in from the bus lane, or `true` back from the cars; up) to, its picture)
    type At = (bool, f64, f64);
    let back = GUARD_DEEP;
    let faces: [(At, At, usize, (f64, f64), f64); 9] = [
        ((false, 0.0, -0.02), (false, 0.0, HIGH), kerb, (0.0, 0.55), 1.0),
        ((false, 0.0, HIGH), (false, BORDER, HIGH), kerb, (0.0, 0.3), 1.0),
        ((false, BORDER, HIGH), (false, BORDER, EARTH_AT - 0.03), kerb, (0.0, 0.2), 1.0),
        ((false, BORDER, EARTH_AT), (true, back + BORDER, EARTH_AT), earth, (0.0, 1.0), 2.0),
        ((true, back + BORDER, EARTH_AT - 0.03), (true, back + BORDER, HIGH), kerb, (0.0, 0.2), 1.0),
        ((true, back + BORDER, HIGH), (true, back, HIGH), kerb, (0.0, 0.3), 1.0),
        ((true, back, HIGH), (true, back, GUARD_HIGH - 0.01), kerb, (0.0, 0.1), 1.0),
        ((true, back, GUARD_HIGH), (true, 0.0, GUARD_HIGH), guard, (0.0, 0.34), GUARD_LONG),
        ((true, 0.0, GUARD_HIGH), (true, 0.0, -0.02), guard, (0.34, 1.0), GUARD_LONG),
    ];
    let x = |r: &Rib, a: At| if a.0 { r.wide - a.1 } else { a.1 };
    for w in ribs.windows(2) {
        let (p, q) = (&w[0], &w[1]);
        let along = (q.edge - p.edge).normalize_or_zero();
        for (a, b, m, (u0, u1), long) in &faces {
            let c = [place(p, x(p, *a), a.2), place(q, x(q, *a), a.2), place(q, x(q, *b), b.2), place(p, x(p, *b), b.2)];
            // (out of it: up, or to the side it faces)
            let d = c[3] - c[0];
            let mut n = d.cross(along).normalize_or(DVec3::Z);
            let up = (a.2 - b.2).abs() < 1e-6;
            let outward = p.out.extend(0.0) * match (a.0, b.2 > a.2) { (false, true) => -1.0, (false, false) => 1.0, (true, true) => -1.0, (true, false) => 1.0 };
            if n.dot(if up { DVec3::Z } else { outward }) < 0.0 { n = -n }
            let uv = [[*u0, p.at / long], [*u0, q.at / long], [*u1, q.at / long], [*u1, p.at / long]];
            // (the earth's picture as large across as along)
            let uv = if *m == earth { let e = |r: &Rib| (r.wide - back - 2.0 * BORDER) / 2.0; [uv[0], uv[1], [e(q), uv[2][1]], [e(p), uv[3][1]]] } else { uv };
            mesh.tri([c[0], c[1], c[2]], [uv[0], uv[1], uv[2]], n, *m);
            mesh.tri([c[0], c[2], c[3]], [uv[0], uv[2], uv[3]], n, *m);
        }
    }
    // its two ends
    for (r, other) in [(&ribs[0], &ribs[1]), (&ribs[ribs.len() - 1], &ribs[ribs.len() - 2])] {
        let n = (r.edge - other.edge).normalize_or(DVec3::X);
        for (d0, d1, z, m, u) in [(0.0, r.wide - back, HIGH, kerb, 1.5), (r.wide - back, r.wide, GUARD_HIGH, guard, 0.2)] {
            let c = [place(r, d0, -0.02), place(r, d1, -0.02), place(r, d1, z), place(r, d0, z)];
            let uv = [[0.0, 0.0], [0.0, u], [0.5, u], [0.5, 0.0]];
            mesh.tri([c[0], c[1], c[2]], [uv[0], uv[1], uv[2]], n, m);
            mesh.tri([c[0], c[2], c[3]], [uv[0], uv[2], uv[3]], n, m);
        }
    }
    // the plants, close together, each its own way round
    let (from, to) = (ribs[0].at + 0.35, ribs[ribs.len() - 1].at - 0.35);
    let chance = |i: usize, k: u32| crate::surfaces::blots(0.5 / 97.0 + (i % 97) as f32 / 97.0, 0.5 / 89.0 + (i / 97 % 89) as f32 / 89.0, 97, 89, 700 + k) as f64;
    let mut i = 0;
    let mut s = from;
    while s <= to {
        let Some(w) = ribs.windows(2).find(|w| s <= w[1].at + 1e-9) else { break };
        let t = ((s - w[0].at) / (w[1].at - w[0].at).max(1e-9)).clamp(0.0, 1.0);
        let r = Rib { at: s, edge: w[0].edge.lerp(w[1].edge, t), out: w[0].out.lerp(w[1].out, t).normalize_or(w[0].out), wide: w[0].wide + (w[1].wide - w[0].wide) * t };
        let (lo, hi) = (BORDER + 0.10, r.wide - back - BORDER - 0.10);
        let rows = (((hi - lo) / 0.38).floor() as usize + 1).max(1);
        for k in 0..rows {
            let d = if rows == 1 { (lo + hi) / 2.0 } else { lo + (hi - lo) * k as f64 / (rows - 1) as f64 };
            let c = place(&r, d + (chance(i, 0) - 0.5) * 0.12, EARTH_AT - 0.03) + DVec3::new(chance(i, 1) - 0.5, chance(i, 2) - 0.5, 0.0) * 0.14;
            let (size, turn) = (0.82 + 0.42 * chance(i, 3), chance(i, 4) * 180.0);
            for f in 0..3 {
                let a = (turn + 60.0 * f as f64).to_radians();
                let d = DVec3::new(a.cos(), a.sin(), 0.0) * 0.52 * size;
                let up = DVec3::Z * 0.62 * size;
                // (one side or the other of the picture first)
                let (l, r) = if (i + f) % 2 == 0 { (0.0, 1.0) } else { (1.0, 0.0) };
                let c = [c - d, c + d, c + d + up, c - d + up];
                let uv = [[l, 0.995], [r, 0.995], [r, 0.005], [l, 0.005]];
                // (lit as the ground is: the leaves lie every way)
                let n = (DVec3::Z + DVec3::new(-a.sin(), a.cos(), 0.0) * 0.25).normalize();
                mesh.tri([c[0], c[1], c[2]], [uv[0], uv[1], uv[2]], n, leaves);
                mesh.tri([c[0], c[2], c[3]], [uv[0], uv[2], uv[3]], n, leaves);
            }
            i += 1;
        }
        s += 0.40;
    }
}

/// What an object's file says of the pictures that are cut out (after its mesh).
pub(super) fn cut_out(names: &[String]) -> String {
    if names.iter().any(|n| n == LEAVES) { format!("[matl]\n{LEAVES}\n0\n\n[matl_alpha]\n1\n\n") } else { String::new() }
}

/// Two metres of dark earth with dead leaves and a little green on it.
fn earth_picture() -> image::RgbaImage {
    use crate::surfaces::{blots, cloud, mix, paint};
    paint(512, 512, |u, v| {
        let c = mix([0.17, 0.13, 0.095], [0.29, 0.225, 0.16], cloud(u, v, 5, 5, 31));
        let c = mix(c, [0.36, 0.28, 0.16], ((blots(u, v, 46, 60, 33) - 0.80) * 6.0).clamp(0.0, 0.7));
        (mix(c, [0.20, 0.27, 0.11], ((cloud(u, v, 7, 3, 35) - 0.55) * 4.0).clamp(0.0, 0.6)), 1.0)
    })
}

/// Three metres of the guard: its top of weathered boards (u to 0.34), its face of two yellow
/// ones with a gap between and bolts, new boards every metre and a half.
fn guard_picture() -> image::RgbaImage {
    use crate::surfaces::{blots, mix, paint};
    paint(256, 1024, |u, v| {
        let y = v * GUARD_LONG as f32;
        let end = { let a = y.rem_euclid(1.5); a.min(1.5 - a) };
        let grain = blots(u, v, 90, 14, 41) * 0.6 + blots(u, v, 180, 30, 42) * 0.4;
        let mut c;
        if u < 0.34 {
            // (seen from above: grey with age, a little of the paint left)
            let t = u / 0.34;
            c = mix([0.40, 0.36, 0.30], [0.60, 0.55, 0.47], grain);
            c = mix(c, [0.78, 0.58, 0.16], ((blots(u, v, 5, 22, 43) - 0.62) * 3.0).clamp(0.0, 0.5));
            c = mix(c, [0.10, 0.08, 0.06], ((0.035 - (t - 0.5).abs()) * 40.0).clamp(0.0, 0.9));
        } else {
            let t = (u - 0.34) / 0.66;
            c = mix([0.74, 0.50, 0.09], [0.93, 0.68, 0.17], grain);
            c = mix(c, [0.45, 0.36, 0.25], ((blots(u, v, 6, 30, 45) - 0.66) * 3.4).clamp(0.0, 0.7));
            // the gap between the boards, dirt from the road at the foot
            c = mix(c, [0.07, 0.055, 0.045], ((0.045 - (t - 0.50).abs()) * 40.0).clamp(0.0, 0.95));
            c = mix(c, [0.22, 0.19, 0.16], ((t - 0.80) * 3.0).clamp(0.0, 0.6));
            let bolt = [0.25f32, 0.75].iter().map(|b| ((t - b) * 0.24).hypot((end - 0.10).abs())).fold(f32::MAX, f32::min);
            c = mix(c, [0.12, 0.11, 0.10], ((0.014 - bolt) * 200.0).clamp(0.0, 0.9));
        }
        (mix(c, [0.08, 0.06, 0.05], ((0.010 - end) * 120.0).clamp(0.0, 0.9)), 1.0)
    })
}

/// A clump of long arching leaves, cut out: from the middle of its foot up and out to both sides.
fn leaves_picture() -> image::RgbaImage {
    use crate::surfaces::blots;
    let (w, h) = (512u32, 320u32);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([52, 74, 34, 0]));
    let chance = |i: usize, k: u32| blots((i as f32 + 0.5) / 64.0, 0.5, 64, 1, 900 + k);
    const N: usize = 46;
    for i in 0..N {
        // (the ones behind first, darker)
        let near = i as f32 / N as f32;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let reach = side * (0.05 + 0.44 * chance(i, 1));
        let foot = 0.5 + (chance(i, 2) - 0.5) * 0.24 + reach * 0.12;
        let tall = 0.55 + 0.42 * chance(i, 3) - reach.abs() * 0.35;
        // (it leans over: its tip lower than its bend)
        let (p0, p1, p2) = ((foot, 0.0), (foot + reach * 0.42, tall * 1.25), (foot + reach * 1.05, tall * (0.55 + 0.40 * chance(i, 4))));
        let wide = 0.011 + 0.007 * chance(i, 5);
        let green = [0.20 + 0.22 * near + 0.08 * chance(i, 6), 0.33 + 0.27 * near + 0.09 * chance(i, 7), 0.12 + 0.10 * near];
        let steps = 420;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let at = |a: f32, b: f32, c: f32| a * (1.0 - t) * (1.0 - t) + b * 2.0 * t * (1.0 - t) + c * t * t;
            let (x, y) = (at(p0.0, p1.0, p2.0), at(p0.1, p1.1, p2.1));
            let d = (2.0 * (1.0 - t) * (p1.0 - p0.0) + 2.0 * t * (p2.0 - p1.0), (2.0 * (1.0 - t) * (p1.1 - p0.1) + 2.0 * t * (p2.1 - p1.1)) * h as f32 / w as f32);
            let l = d.0.hypot(d.1).max(1e-6);
            let half = wide * (1.0 - t.powi(3)).max(0.0) * (0.75 + 0.5 * (1.0 - t)) * w as f32;
            let m = (half * 2.0).ceil() as i32;
            for k in -m..=m {
                let off = k as f32 * 0.5;
                if off.abs() > half { continue }
                let px = x * w as f32 - d.1 / l * off;
                let py = h as f32 - 1.0 - y * h as f32 + -(d.0 / l * off);
                if px < 0.0 || py < 0.0 || px >= w as f32 || py >= h as f32 { continue }
                // (a fold down its middle, light on its upper side and towards the bend)
                let c = off / half.max(0.5);
                let k = 0.72 + 0.34 * t * (1.6 - t) + 0.16 * c * side - if c.abs() < 0.14 { 0.10 } else { 0.0 };
                let v = green.map(|g| ((g * k).clamp(0.0, 1.0) * 255.0) as u8);
                img.put_pixel(px as u32, py as u32, image::Rgba([v[0], v[1], v[2], 255]));
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    /// `LOOK_OUT=dir`: its pictures.
    #[test]
    #[ignore]
    fn planter_pictures_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        for (n, p) in [("hojas", super::leaves_picture()), ("tierra", super::earth_picture()), ("defensa", super::guard_picture())] { p.save(format!("{out}/tex_{n}.png")).unwrap() }
    }
}
