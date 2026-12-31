//! Light vehicles of our own for the AI: a town bus with its wheels, black windows and doors
//! in the colours of a line, its number on the display, and a plain car. One mesh and one
//! picture each: a street full of them costs little. Nothing in them is a real make's.

use std::fmt::Write as _;
use std::path::Path;

use glam::{Vec2, Vec3};
use openmapper_mesh::Material;
use serde::{Deserialize, Serialize};
use tiny_skia::{PathBuilder, Transform};

use crate::pole_model::Build;
use crate::sign_model::Paper;

/// The vehicles' folder, beside the others' in the content folder.
pub const FOLDER: &str = "Vehicles\\OpenAgus_IA";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Size {
    /// 12 m, two doors.
    #[default]
    Long,
    /// 10.5 m, two doors.
    Middle,
    /// 8 m, one door.
    Short,
    Car,
}

impl Size {
    fn length(self) -> f32 {
        match self { Size::Long => 12.0, Size::Middle => 10.5, Size::Short => 8.2, Size::Car => 4.1 }
    }
}

/// How one is made up.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Livery {
    pub size: Size,
    /// The line's number, on its display and sides.
    pub line: String,
    /// Where it goes, on the front.
    pub to: String,
    pub body: [u8; 3],
    pub band: [u8; 3],
    pub stripe: [u8; 3],
}

impl Default for Livery {
    fn default() -> Self {
        Livery { size: Size::Long, line: String::new(), to: String::new(), body: [238, 238, 234], band: [28, 74, 150], stripe: [208, 40, 36] }
    }
}

const PAINT: usize = 0;
const TYRE: usize = 1;
const HUB: usize = 2;
const GLASS: [u8; 3] = [16, 18, 21];
const FRAME: [u8; 3] = [44, 47, 50];
const DARK: [u8; 3] = [30, 31, 33];

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8)
}

/// The picture's rows (m): the right side, the left, then front, back and a plain patch.
struct Sheet {
    long: f32,
    high: f32,
}

impl Sheet {
    fn size(&self) -> Vec2 {
        Vec2::new(self.long, self.high * 3.0)
    }
    fn uv(&self, p: Vec2) -> Vec2 {
        p / self.size()
    }
}

/// The body's half width, how high it reaches, where its floor hangs, its wheels.
struct Shape {
    long: f32,
    half: f32,
    top: f32,
    low: f32,
    axles: [f32; 2],
    wheel: f32,
}

impl Livery {
    fn shape(&self) -> Shape {
        let l = self.size.length();
        match self.size {
            Size::Car => Shape { long: l, half: 0.84, top: 1.46, low: 0.20, axles: [1.25, -1.25], wheel: 0.30 },
            _ => Shape { long: l, half: 1.27, top: 3.12, low: 0.32, axles: [l * 0.5 - 2.65, -l * 0.5 + if l > 11.0 { 3.35 } else { 2.6 }], wheel: 0.48 },
        }
    }

    fn sheet(&self) -> Sheet {
        // (the front and the back stand beside one another in the third row)
        let s = self.shape();
        Sheet { long: s.long.max(s.half * 4.0 + 1.0), high: s.top + 0.1 }
    }

    /// Its picture.
    pub fn picture(&self) -> image::RgbaImage {
        let (sh, s) = (self.sheet(), self.shape());
        let of = sh.size();
        let w = if self.size == Size::Car { 512 } else { 1536 };
        let mut on = Paper::new((w, (w as f32 * of.y / of.x) as u32), of);
        on.slab(Vec2::ZERO, of, 0.0, self.body);
        if self.size == Size::Car { self.car(&mut on, &sh, &s) } else { self.bus(&mut on, &sh, &s) }
        // (and the plain patches the tyres, the hubs and the undercarriage take)
        for (i, c) in [[24, 24, 26], [168, 171, 176]].into_iter().enumerate() {
            let at = Livery::patch(&sh, i);
            on.slab(at - Vec2::splat(0.14), at + Vec2::splat(0.14), 0.0, c);
        }
        on.done()
    }

    /// The middle of a plain patch of the picture (m).
    fn patch(sh: &Sheet, i: usize) -> Vec2 {
        Vec2::new(sh.long - 0.2 - i as f32 * 0.35, sh.high * 3.0 - 0.2)
    }

    fn arches(on: &mut Paper, s: &Shape, row: f32, high: f32, x: &dyn Fn(f32) -> f32) {
        for a in s.axles {
            let mut b = PathBuilder::new();
            b.push_circle(x(a), row + high - s.wheel, s.wheel * 1.17);
            if let Some(p) = b.finish() { on.path(&p, Transform::identity(), [14, 14, 15]) }
        }
    }

    fn bus(&self, on: &mut Paper, sh: &Sheet, s: &Shape) {
        let h = sh.high;
        for right in [true, false] {
            let row = if right { 0.0 } else { h };
            // (seen from outside: the front at the right on the right side, at the left on the
            // other)
            let x = |y: f32| if right { y + s.long * 0.5 } else { s.long * 0.5 - y };
            let mut slab = |y0: f32, y1: f32, z0: f32, z1: f32, r: f32, c: [u8; 3]| { let (a, b) = (x(y0).min(x(y1)), x(y0).max(x(y1))); on.slab(Vec2::new(a, row + h - z1), Vec2::new(b, row + h - z0), r, c) };
            let (f, b) = (s.long * 0.5, -s.long * 0.5);
            slab(b, f, 0.0, 1.02, 0.0, self.band);
            slab(b, f, 1.02, 1.10, 0.0, self.stripe);
            slab(b, f, 0.0, 0.42, 0.0, DARK);
            slab(b, f, 2.80, h, 0.0, mix(self.body, self.band, 0.12));
            // the windows, one black band with its posts
            let (w0, w1) = (1.28, 2.56);
            slab(b + 0.35, f - 0.02, w0, w1, 0.06, GLASS);
            let n = ((s.long - 1.6) / 1.45).round() as i32;
            for i in 1..n { let y = b + 0.35 + (s.long - 1.6) * i as f32 / n as f32; slab(y - 0.022, y + 0.022, w0 + 0.03, w1 - 0.03, 0.0, FRAME) }
            for i in 0..n { let y = b + 0.35 + (s.long - 1.6) * (i as f32 + 0.5) / n as f32; slab(y - 0.58, y + 0.58, w1 - 0.40, w1 - 0.38, 0.0, FRAME) }
            // reflectors along the skirt
            for i in 0..5 { let y = b + 0.7 + (s.long - 1.4) * i as f32 / 4.0; slab(y - 0.05, y + 0.05, 0.62, 0.66, 0.0, [230, 140, 30]) }
            if right {
                // the doors: two leaves of glass each, from the step to over the windows
                let mut doors = vec![(f - 1.62, f - 0.50)];
                if self.size != Size::Short { doors.push((-0.55, 0.75)) }
                for (a, c) in doors {
                    slab(a - 0.05, c + 0.05, 0.36, 2.66, 0.04, FRAME);
                    let m = (a + c) * 0.5;
                    for (p, q) in [(a, m - 0.02), (m + 0.02, c)] {
                        slab(p + 0.03, q - 0.03, 0.44, 2.58, 0.05, GLASS);
                        slab(p + 0.06, q - 0.06, 1.18, 1.22, 0.0, [170, 172, 174]);
                    }
                }
            } else {
                slab(f - 1.35, f - 0.32, 1.12, 2.50, 0.10, GLASS);
            }
            // the hatches of the engine
            slab(b + 0.25, b + 1.45, 0.50, 0.98, 0.03, mix(self.band, [0, 0, 0], 0.35));
            for i in 0..5 { slab(b + 0.32, b + 1.38, 0.56 + i as f32 * 0.08, 0.60 + i as f32 * 0.08, 0.0, mix(self.band, [0, 0, 0], 0.6)) }
            if !self.line.trim().is_empty() {
                let ink = if self.body.iter().map(|c| *c as u32).sum::<u32>() > 380 { self.band } else { [250, 250, 250] };
                let at = Vec2::new(x(b + 2.9), row + h - 2.62);
                on.text(false, self.line.trim(), at, 0.26, 0.5, 1.6, ink);
                on.text(false, self.line.trim(), Vec2::new(x(1.75), row + h - 0.55), 0.36, 0.5, 1.5, [250, 250, 250]);
            }
            Livery::arches(on, s, row, h, &x);
        }
        // the front
        let (row, m) = (h * 2.0, s.half);
        let mut slab = |x0: f32, x1: f32, z0: f32, z1: f32, r: f32, c: [u8; 3]| on.slab(Vec2::new(m + x0, row + h - z1), Vec2::new(m + x1, row + h - z0), r, c);
        slab(-m, m, 0.0, 1.02, 0.0, self.band);
        slab(-m, m, 1.02, 1.10, 0.0, self.stripe);
        slab(-m, m, 0.0, 0.46, 0.0, DARK);
        slab(-m + 0.08, m - 0.08, 1.14, 2.98, 0.14, GLASS);
        slab(-0.01, 0.01, 1.16, 2.58, 0.0, FRAME);
        slab(-m + 0.16, m - 0.16, 2.64, 2.92, 0.03, [8, 8, 9]);
        for k in [-1.0, 1.0f32] {
            let c = k * (m - 0.34);
            slab(c - 0.20, c + 0.20, 0.64, 0.86, 0.09, [60, 62, 64]);
            slab(c - 0.17, c + 0.02 * k, 0.67, 0.83, 0.07, [244, 244, 236]);
            slab(c + 0.05, c + 0.16, 0.69, 0.81, 0.05, [238, 160, 60]);
        }
        slab(-0.26, 0.26, 0.50, 0.62, 0.01, [228, 228, 224]);
        let amber = [255, 168, 44];
        if !self.line.trim().is_empty() {
            let room = if self.to.trim().is_empty() { 1.9 } else { 0.6 };
            on.text(false, self.line.trim(), Vec2::new(m - if self.to.trim().is_empty() { 0.0 } else { 0.72 }, row + h - 2.70), 0.17, 0.5, room, amber);
        }
        if !self.to.trim().is_empty() { on.text(false, &self.to.trim().to_uppercase(), Vec2::new(m + 0.32, row + h - 2.72), 0.12, 0.5, 1.35, amber) }
        // the back
        let c0 = s.half * 3.0 + 0.4;
        let mut slab = |x0: f32, x1: f32, z0: f32, z1: f32, r: f32, c: [u8; 3]| on.slab(Vec2::new(c0 + x0, row + h - z1), Vec2::new(c0 + x1, row + h - z0), r, c);
        slab(-m, m, 0.0, 1.02, 0.0, self.band);
        slab(-m, m, 1.02, 1.10, 0.0, self.stripe);
        slab(-m, m, 0.0, 0.46, 0.0, DARK);
        slab(-m + 0.22, m - 0.22, 1.72, 2.66, 0.12, GLASS);
        slab(-0.75, 0.75, 0.62, 1.40, 0.04, mix(self.band, [0, 0, 0], 0.45));
        for i in 0..7 { slab(-0.68, 0.68, 0.68 + i as f32 * 0.10, 0.72 + i as f32 * 0.10, 0.0, mix(self.band, [0, 0, 0], 0.72)) }
        for k in [-1.0, 1.0f32] {
            let c = k * (m - 0.16);
            slab(c - 0.08, c + 0.08, 0.60, 0.88, 0.03, [190, 22, 20]);
            slab(c - 0.08, c + 0.08, 0.90, 1.02, 0.03, [235, 140, 30]);
            slab(c - 0.08, c + 0.08, 0.50, 0.58, 0.03, [225, 225, 220]);
        }
        slab(-0.26, 0.26, 0.48, 0.60, 0.01, [228, 228, 224]);
        if !self.line.trim().is_empty() { on.text(false, self.line.trim(), Vec2::new(c0, row + h - 2.74), 0.18, 0.5, 1.2, if self.body.iter().map(|c| *c as u32).sum::<u32>() > 380 { self.band } else { [250; 3] }) }
        // plain, for the roof
        on.slab(Vec2::new(sh.long - 0.55, row), Vec2::new(sh.long, row + h), 0.0, mix(self.body, [150, 150, 150], 0.18));
    }

    fn car(&self, on: &mut Paper, sh: &Sheet, s: &Shape) {
        let h = sh.high;
        for right in [true, false] {
            let row = if right { 0.0 } else { h };
            let x = |y: f32| if right { y + s.long * 0.5 } else { s.long * 0.5 - y };
            let mut slab = |y0: f32, y1: f32, z0: f32, z1: f32, r: f32, c: [u8; 3]| { let (a, b) = (x(y0).min(x(y1)), x(y0).max(x(y1))); on.slab(Vec2::new(a, row + h - z1), Vec2::new(b, row + h - z0), r, c) };
            slab(-2.05, 2.05, 0.0, 0.30, 0.0, DARK);
            slab(-1.45, 0.95, 0.94, 1.38, 0.0, GLASS);
            for y in [-0.30, 0.95, -1.45] { slab(y - 0.03, y + 0.03, 0.92, 1.40, 0.0, mix(self.body, [0, 0, 0], 0.25)) }
            for y in [-1.15, -0.30, 0.80] { slab(y - 0.006, y + 0.006, 0.32, 0.92, 0.0, mix(self.body, [0, 0, 0], 0.5)) }
            slab(1.85, 2.05, 0.62, 0.74, 0.03, [240, 240, 232]);
            slab(-2.05, -1.90, 0.66, 0.82, 0.03, [180, 24, 22]);
            Livery::arches(on, s, row, h, &x);
        }
        let (row, m) = (h * 2.0, s.half);
        for (c, front) in [(m, true), (m * 3.0 + 0.4, false)] {
            let mut slab = |x0: f32, x1: f32, z0: f32, z1: f32, r: f32, q: [u8; 3]| on.slab(Vec2::new(c + x0, row + h - z1), Vec2::new(c + x1, row + h - z0), r, q);
            slab(-m, m, 0.0, 0.32, 0.0, DARK);
            slab(-0.62, 0.62, 0.94, 1.40, 0.06, GLASS);
            for k in [-1.0, 1.0f32] { slab(k * 0.62 - 0.17, k * 0.62 + 0.17, 0.60, 0.76, 0.04, if front { [240, 240, 232] } else { [180, 24, 22] }) }
            if front { slab(-0.38, 0.38, 0.42, 0.60, 0.03, DARK) }
            slab(-0.22, 0.22, 0.34, 0.44, 0.01, [228, 228, 224]);
        }
        on.slab(Vec2::new(sh.long - 0.4, row), Vec2::new(sh.long, row + h), 0.0, self.body);
    }

    /// Its body: rings round it, one over the other, its corners round.
    fn body(&self, b: &mut Build) {
        let (sh, s) = (self.sheet(), self.shape());
        let (f, r) = (s.long * 0.5, -s.long * 0.5);
        let car = self.size == Size::Car;
        // how high, how far in from the sides, from the front, from the back
        let levels: Vec<(f32, f32, f32, f32)> = if car {
            vec![(s.low, 0.05, 0.06, 0.06), (0.45, 0.0, 0.0, 0.0), (0.80, 0.02, 0.10, 0.03), (0.92, 0.05, 1.05, 0.55), (1.38, 0.20, 1.85, 0.95), (s.top, 0.32, 2.05, 1.15)]
        } else {
            vec![(s.low, 0.02, 0.03, 0.03), (0.60, 0.0, 0.0, 0.0), (1.10, 0.0, 0.01, 0.0), (2.60, 0.03, 0.17, 0.05), (2.92, 0.07, 0.24, 0.10), (3.05, 0.16, 0.36, 0.22), (s.top, 0.42, 0.65, 0.50)]
        };
        let ring = |l: &(f32, f32, f32, f32)| -> Vec<Vec3> {
            let (w, y1, y0) = (s.half - l.1, f - l.2, r + l.3);
            let mut out = Vec::new();
            for (cx, cy, c, from) in [(w, y0, 0.16f32, -90.0f32), (w, y1, 0.34, 0.0), (-w, y1, 0.34, 90.0), (-w, y0, 0.16, 180.0)] {
                let c = c.min(w * 0.5);
                let o = Vec2::new(cx - c * cx.signum(), if cy == y1 { cy - c } else { cy + c });
                for i in 0..=4 { let a = (from + i as f32 * 22.5).to_radians(); out.push(Vec3::new(o.x + c * a.cos(), o.y + c * a.sin(), l.0)) }
            }
            out
        };
        // (which picture a side takes: by the way it looks)
        let uv = |p: Vec3, n: Vec3| -> Vec2 {
            let h = sh.high;
            sh.uv(if n.z > 0.75 || n.z < -0.75 { Vec2::new(sh.long - 0.3 + p.x * 0.05, h * 2.45) } else if n.x > 0.62 { Vec2::new(p.y + s.long * 0.5, h - p.z) } else if n.x < -0.62 { Vec2::new(s.long * 0.5 - p.y, h * 2.0 - p.z) } else if n.y > 0.0 { Vec2::new(s.half - p.x, h * 3.0 - p.z) } else { Vec2::new(s.half * 3.0 + 0.4 + p.x, h * 3.0 - p.z) })
        };
        let rings: Vec<Vec<Vec3>> = levels.iter().map(ring).collect();
        for w in rings.windows(2) {
            let n = w[0].len();
            for i in 0..n {
                let j = (i + 1) % n;
                let q = [w[0][i], w[0][j], w[1][j], w[1][i]];
                let way = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                b.face(PAINT, &q, &q.map(|p| uv(p, way)), way.z < 0.75);
            }
        }
        let top = rings.last().unwrap().clone();
        b.face(PAINT, &top, &top.iter().map(|p| uv(*p, Vec3::Z)).collect::<Vec<_>>(), false);
        let low: Vec<Vec3> = rings[0].iter().rev().copied().collect();
        b.face(TYRE, &low, &vec![Vec2::splat(0.5); low.len()], false);
        if !car {
            // the mirrors, and the air conditioning on the roof
            for k in [-1.0, 1.0f32] { b.block(TYRE, Vec3::new(k * 1.36 - 0.07, f - 0.02, 1.95), Vec3::new(k * 1.36 + 0.07, f + 0.10, 2.35)) }
            if self.size != Size::Short { b.block(HUB, Vec3::new(-0.75, -1.6, s.top - 0.02), Vec3::new(0.75, 0.8, s.top + 0.17)) }
        }
    }

    fn wheel(&self, b: &mut Build, right: bool, wide: f32) {
        let s = self.shape();
        let k = if right { 1.0 } else { -1.0 };
        let x = |v: f32| Vec3::X * k * v;
        b.tube(TYRE, &[(x(-wide), s.wheel), (x(-0.03), s.wheel), (x(0.0), s.wheel * 0.94)], 18, true);
        b.tube(HUB, &[(x(-0.02), s.wheel * 0.60), (x(0.015), s.wheel * 0.56)], 12, true);
        b.tube(TYRE, &[(x(0.0), s.wheel * 0.24), (x(0.05), s.wheel * 0.20)], 8, true);
    }

    /// One as a modder makes them, for the tests of [`crate::light_copy`]: panes one sees
    /// through in the side, and inside it rows of seats of many triangles.
    #[cfg(test)]
    pub fn write_full(&self, content: &Path) -> anyhow::Result<String> {
        let rel = self.write(content)?;
        let path = omsi_cfg::resolve_path(content, &rel);
        let dir = path.parent().unwrap_or(content);
        let stem = self.stem();
        let mut b = Build::of(1);
        for i in 0..11 { for x in [-0.85, -0.4, 0.4, 0.85f32] {
            let y = -4.6 + i as f32 * 0.85;
            for k in 0..6 { b.tube(0, &[(Vec3::new(x - 0.15 + k as f32 * 0.06, y, 0.9), 0.03), (Vec3::new(x - 0.15 + k as f32 * 0.06, y, 1.7), 0.03)], 14, true) }
        } }
        let mat = |f: &str| Material { name: f.into(), color: [1.0; 4], texture: Some(f.into()), ..Default::default() };
        std::fs::write(dir.join("model/asientos.o3d"), openmapper_mesh::export::to_o3d(&b.mesh[0], &[mat("rojo.png")]).0)?;
        image::RgbaImage::from_pixel(16, 16, image::Rgba([230, 10, 10, 255])).save(dir.join("texture/rojo.png"))?;
        // (a pane on each side, a hand's breadth out from the body)
        let mut b = Build::of(1);
        for k in [-1.0, 1.0f32] {
            let x = k * 1.33;
            let q = [Vec3::new(x, -4.0, 1.3), Vec3::new(x, 4.0, 1.3), Vec3::new(x, 4.0, 2.5), Vec3::new(x, -4.0, 2.5)];
            let q = if k > 0.0 { q } else { [q[1], q[0], q[3], q[2]] };
            b.face(0, &q, &[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], false);
        }
        std::fs::write(dir.join("model/vidrio.o3d"), openmapper_mesh::export::to_o3d(&b.mesh[0], &[mat("vidrio.png")]).0)?;
        image::RgbaImage::from_pixel(16, 16, image::Rgba([90, 120, 110, 70])).save(dir.join("texture/vidrio.png"))?;
        let cfg = dir.join("model").join(format!("{stem}.cfg"));
        let t = std::fs::read_to_string(&cfg)?;
        std::fs::write(&cfg, format!("{t}[mesh]\nasientos.o3d\n\n[mesh]\nvidrio.o3d\n\n[matl]\nvidrio.png\n0\n[matl_alpha]\n2\n\n"))?;
        Ok(rel)
    }

    fn stem(&self) -> String {
        let h = serde_json::to_string(self).unwrap_or_default().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
        let line: String = self.line.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
        format!("{}_{}{:08x}", if self.size == Size::Car { "auto" } else { "colectivo" }, if line.is_empty() { String::new() } else { format!("{line}_") }, h as u32)
    }

    /// Written into the content folder, unless it is there: its file as the AI lists name it.
    pub fn write(&self, content: &Path) -> anyhow::Result<String> {
        let stem = self.stem();
        let rel = format!("{FOLDER}\\{stem}.{}", if self.size == Size::Car { "ovh" } else { "bus" });
        let path = omsi_cfg::resolve_path(content, &rel);
        if path.is_file() {
            return Ok(rel);
        }
        let dir = path.parent().unwrap_or(content);
        std::fs::create_dir_all(dir.join("model"))?;
        std::fs::create_dir_all(dir.join("texture"))?;
        let tex = dir.join("texture");
        self.picture().save(tex.join(format!("{stem}.png")))?;
        let mat = |name: &str, file: String, color: [f32; 4], shine: f32| Material { name: name.into(), color, texture: Some(file), specular: [shine; 3], power: 40.0, ..Default::default() };
        let materials = [mat("Paint", format!("{stem}.png"), [1.0; 4], 0.35)];
        let sheet = self.sheet();
        let mut cfg = String::from("[LOD]\n0.05\n\n");
        let put = |name: String, b: Build| -> anyhow::Result<String> {
            let mut all = openmapper_mesh::Mesh::default();
            for (i, mut m) in b.mesh.into_iter().enumerate() {
                if i != PAINT {
                    let at = sheet.uv(Livery::patch(&sheet, i - 1));
                    m.faces.iter_mut().for_each(|f| { f.material = 0; f.uvs.iter_mut().for_each(|u| *u = at) });
                }
                all.append(&m, 0);
            }
            let (bytes, _) = openmapper_mesh::export::to_o3d(&all, &materials);
            std::fs::write(dir.join("model").join(&name), bytes)?;
            Ok(format!("[mesh]\n{name}\n\n"))
        };
        let mut b = Build::of(3);
        self.body(&mut b);
        cfg += &put(format!("{stem}.o3d"), b)?;
        let s = self.shape();
        for (i, y) in s.axles.iter().enumerate() {
            for (right, side) in [(true, "R"), (false, "L")] {
                let at = Vec3::new(if right { 1.0 } else { -1.0 } * (s.half - 0.015), *y, s.wheel);
                let mut b = Build::of(3);
                self.wheel(&mut b, right, if self.size == Size::Car { 0.18 } else if i == 0 { 0.28 } else { 0.55 });
                for m in &mut b.mesh { for p in &mut m.positions { *p += at } }
                cfg += &put(format!("{stem}_{i}{side}.o3d"), b)?;
                let _ = write!(cfg, "[newanim]\norigin_trans\n{}\n{}\n{}\nanim_rot\nWheel_Rotation_{i}_{side}\n57.3\n\n", at.x, at.y, at.z);
            }
        }
        std::fs::write(dir.join("model").join(format!("{stem}.cfg")), cfg)?;
        let car = self.size == Size::Car;
        let mass = if car { 1.1 } else { 9.0 + (s.long - 8.0) * 0.6 };
        let mut t = String::new();
        let name = if car { "Auto".to_string() } else { format!("Colectivo {}", self.line.trim()).trim().to_string() };
        let plain: String = name.chars().filter(char::is_ascii).collect();
        let _ = write!(t, "[friendlyname]\nOpen Agus\n{plain}\nIA\n\n[description]\nVehiculo liviano para el transito de la IA, hecho por Open Agus.\n[end]\n\n");
        if car { t.push_str("[type]\n0\n\n") }
        let _ = write!(t, "[model]\nmodel\\{stem}.cfg\n\n[boundingbox]\n{}\n{}\n{}\n0\n0\n{}\n\n[mass]\n{mass}\n\n[momentofintertia]\n{}\n{}\n{}\n\n[schwerpunkt]\n{}\n\n[rollwiderstand]\n0.08\n\n[rot_pnt_long]\n{}\n\n[inv_min_turnradius]\n{}\n\n", s.half * 2.0, s.long, s.top - s.low, (s.top + s.low) * 0.5, mass * s.long * s.long / 12.0, mass * s.half, mass * s.long * s.long / 12.0, if car { 0.5 } else { 1.0 }, s.axles[1], if car { 0.2 } else { 0.11 });
        for (i, y) in s.axles.iter().enumerate() {
            let load = mass * 9.81 * 0.5;
            let _ = write!(t, "[newachse]\nachse_long\n{y}\nachse_maxwidth\n{}\nachse_minwidth\n{}\nachse_raddurchmesser\n{}\nachse_feder\n{}\nachse_maxforce\n{}\nachse_daempfer\n{}\nachse_antrieb\n{}\n\n", s.half * 2.0 - 0.05, s.half * 2.0 - 0.6, s.wheel * 2.0, load * 5.0, load * 1.5, load * 0.5, i);
        }
        std::fs::write(&path, t)?;
        Ok(rel)
    }
}

/// How many different people there are.
pub const PEOPLE: usize = 8;

/// Somebody on foot, seen from a street away: written as an object, its file.
pub fn person(content: &Path, n: usize) -> anyhow::Result<String> {
    let rel = format!("Sceneryobjects\\openMapper\\IA\\persona_{}.sco", n % PEOPLE);
    let path = omsi_cfg::resolve_path(content, &rel);
    if path.is_file() {
        return Ok(rel);
    }
    let shirts = [[0.70, 0.16, 0.15], [0.16, 0.30, 0.56], [0.88, 0.88, 0.86], [0.20, 0.42, 0.26], [0.82, 0.62, 0.20], [0.42, 0.42, 0.46], [0.13, 0.14, 0.18], [0.60, 0.34, 0.52f32]];
    let trousers = [[0.16, 0.20, 0.32], [0.10, 0.10, 0.12], [0.34, 0.31, 0.26], [0.22, 0.28, 0.42f32]];
    let skins = [[0.80, 0.60, 0.48], [0.64, 0.45, 0.34], [0.88, 0.70, 0.58f32]];
    let hairs = [[0.10, 0.07, 0.05], [0.26, 0.17, 0.10], [0.55, 0.52, 0.50f32]];
    let mut b = Build::of(5);
    let k = 0.94 + (n % 5) as f32 * 0.03;
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * k;
    for side in [-1.0, 1.0f32] {
        // (a step: one leg ahead, the arm of the other side with it)
        let step = side * 0.17;
        b.tube(1, &[(p(side * 0.09, 0.0, 0.88), 0.085), (p(side * 0.09, step * 0.6, 0.48), 0.065), (p(side * 0.09, step - 0.02, 0.09), 0.048)], 7, true);
        b.block(4, p(side * 0.09 - 0.045, step - 0.08, 0.0), p(side * 0.09 + 0.045, step + 0.17, 0.09));
        b.tube(0, &[(p(side * 0.20, 0.0, 1.40), 0.055), (p(side * 0.23, -step * 0.5, 1.12), 0.045)], 6, true);
        b.tube(2, &[(p(side * 0.23, -step * 0.5, 1.12), 0.036), (p(side * 0.23, -step * 0.9 + 0.05, 0.86), 0.032)], 6, true);
    }
    b.tube(0, &[(p(0.0, 0.0, 0.84), 0.13), (p(0.0, 0.0, 1.02), 0.135), (p(0.0, 0.0, 1.30), 0.155), (p(0.0, 0.0, 1.42), 0.13), (p(0.0, 0.0, 1.47), 0.06)], 9, true);
    b.tube(2, &[(p(0.0, 0.0, 1.44), 0.05), (p(0.0, 0.01, 1.52), 0.055), (p(0.0, 0.02, 1.58), 0.088), (p(0.0, 0.02, 1.66), 0.095), (p(0.0, 0.01, 1.72), 0.075)], 9, true);
    b.tube(3, &[(p(0.0, -0.025, 1.60), 0.092), (p(0.0, -0.015, 1.68), 0.102), (p(0.0, 0.0, 1.745), 0.07), (p(0.0, 0.0, 1.76), 0.03)], 9, true);
    let colours = [shirts[n % 8], trousers[n % 4], skins[n % 3], hairs[(n / 2) % 3], [0.09, 0.08, 0.08]];
    let file = format!("persona_{}.png", n % PEOPLE);
    let picture = || image::RgbaImage::from_fn(80, 16, |x, _| { let c = colours[(x / 16) as usize].map(|v| (v.powf(1.0 / 1.4) * 255.0) as u8); image::Rgba([c[0], c[1], c[2], 255]) });
    let mut all = openmapper_mesh::Mesh::default();
    for (i, mut m) in b.mesh.into_iter().enumerate() {
        m.faces.iter_mut().for_each(|f| { f.material = 0; f.uvs.iter_mut().for_each(|u| *u = Vec2::new((i as f32 + 0.5) / 5.0, 0.5)) });
        all.append(&m, 0);
    }
    let materials = vec![Material { name: "Persona".into(), color: [1.0; 4], texture: Some(file.clone()), specular: [0.03; 3], power: 8.0, ..Default::default() }];
    let parts = vec![openmapper_mesh::Part::new("Persona", all)];
    crate::surfaces::keep(&path.parent().unwrap_or(content).join("texture"), &file, picture)?;
    let roots = crate::install::Roots { omsi: content.to_path_buf(), content: content.to_path_buf() };
    crate::editable::save(&roots, &rel, &crate::editable::Source { name: "Persona".into(), model: openmapper_mesh::Model { parts, materials }, ..Default::default() })?;
    Ok(rel)
}

/// The colours cars go about in, the usual ones more often.
pub fn cars() -> Vec<Livery> {
    [[236, 236, 234], [236, 236, 234], [178, 180, 184], [178, 180, 184], [92, 96, 102], [34, 35, 38], [150, 26, 30], [34, 62, 120]].into_iter().map(|body| Livery { size: Size::Car, body, ..Default::default() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They are written, the game's own reader takes them, and (`LOOK_OUT=dir`) they are drawn.
    #[test]
    fn light_vehicles_are_read_by_the_game() {
        let d = std::env::temp_dir().join(format!("oa-light-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for l in [Livery { line: "236".into(), to: "Morón".into(), ..Default::default() }, Livery { size: Size::Short, line: "1".into(), ..Default::default() }, cars()[6].clone()] {
            let rel = l.write(&d).unwrap();
            let t = omsi_sim::VehicleType::load_ai(&d, &omsi_cfg::resolve_path(&d, &rel)).unwrap();
            let (lo, hi) = t.model_box().unwrap();
            assert!((hi.y - lo.y - l.size.length()).abs() < 0.2, "{lo} {hi}");
            assert!(lo.z.abs() < 0.02, "it stands on its wheels: {lo}");
            assert_eq!(t.def.axles.len(), 2);
            assert!(t.def.bounding_box.is_some());
            if let Ok(out) = std::env::var("LOOK_OUT") { l.picture().save(format!("{out}/{}.png", l.stem())).unwrap() }
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
