//! Buses standing in a garage, a terminal or at the end of a line: how many go into a
//! rectangle, in rows one against the other or slanted, and put there as objects. They are
//! light copies ([`crate::light_copy`]) and do nothing, so that many may stand together.

use glam::DVec2;

use crate::assets::Assets;
use crate::doc::{tile_of, tile_origin};
use crate::ed_surface::lowest_surface;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::roads;
use crate::zone::plan::Zone;

/// A bus as an object: its file and the box it takes, from its own middle.
#[derive(Debug, Clone, PartialEq)]
pub struct Bus {
    pub file: String,
    pub lo: DVec2,
    pub hi: DVec2,
}

impl Bus {
    fn size(&self) -> DVec2 { self.hi - self.lo }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Order {
    /// How they stand to their row: 90 side by side, 0 one behind the other (degrees).
    pub slant: f64,
    /// The rows run the short way of the rectangle.
    pub across: bool,
    /// They look the other way.
    pub turned: bool,
    /// Between one and the next, and between one row and the next (m).
    pub gap: f64,
    pub aisle: f64,
    /// Of a hundred places, how many have a bus.
    pub full: u32,
    /// Which places are empty and which bus is where.
    pub seed: u64,
}

impl Default for Order {
    fn default() -> Self {
        Order { slant: 90.0, across: false, turned: false, gap: 0.7, aisle: 1.0, full: 100, seed: 1 }
    }
}

/// A place: its middle, the heading, and which of the buses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub at: DVec2,
    pub heading: f64,
    pub bus: usize,
}

fn dice(seed: u64, n: u64) -> u64 {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ n.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 29)
}

/// The places in a rectangle for buses of these sizes (width, length).
pub fn places(z: &Zone, sizes: &[DVec2], o: &Order) -> Vec<Place> {
    let Some(size) = sizes.iter().copied().reduce(DVec2::max) else { return Vec::new() };
    let c = z.corners();
    let (mut u, mut v) = (c[1] - c[0], c[3] - c[0]);
    if u.length() < 1.0 || v.length() < 1.0 { return Vec::new() }
    if (v.length() > u.length()) != o.across { (u, v) = (v, u) }
    let (wide, deep) = (u.length(), v.length());
    let (u, v) = (u / wide, v / deep);
    let a = o.slant.to_radians();
    let (sin, cos) = (a.sin().abs(), a.cos().abs());
    // (how much of the row one takes, how far the next is, how deep the row is)
    let one = size.y * cos + size.x * sin;
    let step = if o.slant < 15.0 { size.y + o.gap.max(0.4) } else { ((size.x + o.gap) / sin).min(size.y + o.gap) };
    let row = size.y * sin + size.x * cos;
    if one > wide || row > deep { return Vec::new() }
    let n = ((wide - one) / step + 1e-6).floor() as usize + 1;
    let rows = ((deep - row) / (row + o.aisle) + 1e-6).floor() as usize + 1;
    let (x0, y0) = ((wide - one - step * (n - 1) as f64) * 0.5 + one * 0.5, (deep - row - (row + o.aisle) * (rows - 1) as f64) * 0.5 + row * 0.5);
    let way = u * a.cos() + v * a.sin();
    let heading = roads::heading_of(if o.turned { -way } else { way });
    let mut out = Vec::new();
    for r in 0..rows.min(200) {
        for i in 0..n.min(400) {
            let k = (r * 1000 + i) as u64;
            if dice(o.seed, k) % 100 >= o.full as u64 { continue }
            // (nobody parks to the centimetre)
            let off = |s: u64, by: f64| (dice(o.seed ^ s, k) % 1000) as f64 / 500.0 * by - by;
            let at = c[0] + u * (x0 + step * i as f64) + v * (y0 + (row + o.aisle) * r as f64) + way * off(7, (o.aisle * 0.2).min(0.25)) + way.perp() * off(11, o.gap * 0.12);
            out.push(Place { at, heading: roads::norm_deg(heading + off(13, 0.35)), bus: (dice(o.seed ^ 5, k) >> 8) as usize % sizes.len() });
        }
    }
    out
}

/// Put them there, on the ground or the floor over it: one step to undo. How many were put.
pub fn put(ed: &mut Editor, assets: &mut Assets, places: &[Place], buses: &[Bus]) -> usize {
    if places.is_empty() || buses.is_empty() || ed.doc.is_none() { return 0 }
    let (lo, hi) = places.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(a, b), p| (a.min(p.at), b.max(p.at)));
    let cover = ed.surface_cover(assets, (lo + hi) * 0.5, (hi - lo).length() * 0.5 + 10.0);
    let Some(doc) = ed.doc.as_mut() else { return 0 };
    ed.history.begin(tr("Parked buses", "Parked buses"));
    let mut n = 0;
    for p in places {
        let b = &buses[p.bus % buses.len()];
        let on = roads::dir(p.heading);
        // (its model's own middle need not be that of its box)
        let mid = (b.lo + b.hi) * 0.5;
        let at = p.at - on * mid.y - roads::right(p.heading) * mid.x;
        let k = tile_of(at);
        if !doc.tiles.contains_key(&k) { continue }
        ed.history.touch_tile(doc, k);
        ed.history.touch_global(doc);
        let ground = doc.ground(at);
        // the floor under each end of it: it leans with it
        let under = |q: DVec2| { let g = doc.ground(q); lowest_surface(&cover, q, g, 0.0).filter(|z| *z > g - 0.05 && *z < g + 1.0).unwrap_or(g) };
        let reach = b.size().y * 0.3;
        let (front, back) = (under(p.at + on * reach), under(p.at - on * reach));
        let pitch = ((front - back) / (reach * 2.0)).atan().to_degrees();
        let up = (front + back) * 0.5 - ground;
        let id = doc.new_id();
        let org = tile_origin(k);
        let Some(t) = doc.tiles.get_mut(&k) else { continue };
        t.tile.objects.push(omsi_map::MapObject { file: b.file.clone(), id, pos: [at.x - org.x, at.y - org.y, if up.abs() > 0.02 { up } else { 0.0 }], rot: [p.heading, if pitch.abs() > 0.1 { pitch } else { 0.0 }, 0.0], ..Default::default() });
        t.touch_content();
        n += 1;
    }
    if n > 0 { ed.history.commit() } else { ed.history.cancel() }
    n
}

/// The corners of a place, to be drawn on the map: the first two are its front.
pub fn outline(p: &Place, size: DVec2) -> [DVec2; 4] {
    let (f, r) = (roads::dir(p.heading) * size.y * 0.5, roads::right(p.heading) * size.x * 0.5);
    [p.at + f - r, p.at + f + r, p.at - f + r, p.at - f - r]
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUS: DVec2 = DVec2::new(2.6, 11.0);

    fn apart(a: &Place, b: &Place, size: DVec2) -> bool {
        // (two boxes: one of their four ways lies between them)
        let (ca, cb) = (outline(a, size), outline(b, size));
        [a.heading, b.heading].iter().flat_map(|h| [roads::dir(*h), roads::right(*h)]).any(|n| {
            let r = |c: &[DVec2; 4]| c.iter().map(|p| p.dot(n)).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
            let (x, y) = (r(&ca), r(&cb));
            x.1 <= y.0 + 0.02 || y.1 <= x.0 + 0.02
        })
    }

    /// However they stand, none stands in another and all are inside the rectangle; the more
    /// tightly they stand the more there are; the same choices give the same buses.
    #[test]
    fn they_fill_the_rectangle_and_none_touches_another() {
        let z = Zone::new(DVec2::new(10.0, 20.0), DVec2::new(60.0, 60.0), DVec2::new(0.96, 0.28).normalize());
        for slant in [90.0, 60.0, 45.0, 0.0] {
            for across in [false, true] {
                for turned in [false, true] {
                    let o = Order { slant, across, turned, ..Default::default() };
                    let p = places(&z, &[BUS], &o);
                    assert!(p.len() > 5, "{o:?}: {}", p.len());
                    for (i, a) in p.iter().enumerate() {
                        assert!(outline(a, BUS - 0.8).iter().all(|q| z.holds(*q)), "{o:?} outside");
                        for b in &p[i + 1..] { assert!(apart(a, b, BUS), "{o:?}: {a:?} {b:?}") }
                    }
                    assert_eq!(p, places(&z, &[BUS], &o));
                }
            }
        }
        let n = |gap, full| places(&z, &[BUS], &Order { gap, full, ..Default::default() }).len();
        assert!(n(0.4, 100) > n(2.0, 100) && n(0.7, 50) < n(0.7, 100) && n(0.7, 50) > 3);
        assert!(places(&Zone::new(DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::X), &[BUS], &Order::default()).is_empty());
    }

    /// A garage filled with the buses that come with the program, and taken back at once.
    #[test]
    fn a_garage_is_filled_and_undone() {
        let (mut ed, mut a, d) = crate::editor::rehearse_tests::troubled("parked");
        let content = a.roots().content;
        let buses: Vec<Bus> = [Some(5), Some(4), None].into_iter().map(|p| crate::ugarte::object(&content, p).unwrap()).collect();
        for b in &buses { assert!((b.size().y - 11.0).abs() < 0.4 && b.size().x < 3.4, "{b:?}"); assert!(a.object_wait(&b.file, 10_000).is_some(), "{}", b.file) }
        let z = Zone::new(DVec2::new(170.0, 60.0), DVec2::new(215.0, 100.0), DVec2::X);
        let was: usize = ed.doc.as_ref().unwrap().tiles.values().map(|t| t.tile.objects.len()).sum();
        let sizes: Vec<DVec2> = buses.iter().map(|b| b.size()).collect();
        let p = places(&z, &sizes, &Order::default());
        let n = put(&mut ed, &mut a, &p, &buses);
        let count = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().map(|t| t.tile.objects.len()).sum::<usize>();
        assert!(n > 20 && count(&ed) == was + n, "{n}");
        if let Ok(out) = std::env::var("LOOK_OUT") {
            ed.set_tool(crate::editor::Tool::Select);
            ed.select(None);
            for (n, yaw, pitch, far) in [("a", 215.0, 22.0, 52.0), ("b", 160.0, 9.0, 34.0)] {
                crate::editor::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/estacionados-{n}.png"), glam::DVec3::new(192.0, 80.0, 1.0), far, yaw, pitch, 11.0);
            }
        }
        ed.undo();
        assert_eq!(count(&ed), was, "one undo");
        let _ = std::fs::remove_dir_all(d);
    }
}
