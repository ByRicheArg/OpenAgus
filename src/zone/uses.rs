//! What goes where, painted on the map: low houses here, shops along that side, a works there.
//! The generator of blocks asks it before the data; where nothing is painted the data decides.
//! Kept with the map (`openMapper/usos.json`), for the editor alone: the game never reads it.
//! And the buildings changed by hand, which are not made anew with the rest.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use super::look::{House, Kind};

/// How large a painted square is (m).
pub const CELL: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Use {
    Low,
    High,
    Shops,
    Works,
    Flats,
    Vacant,
    Nothing,
}

impl Use {
    pub const ALL: [Use; 7] = [Use::Low, Use::High, Use::Shops, Use::Works, Use::Flats, Use::Vacant, Use::Nothing];

    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Use::Low => tr("Low houses", "Low houses"),
            Use::High => tr("Two-storey houses", "Two-storey houses"),
            Use::Shops => tr("Shops", "Shops"),
            Use::Works => tr("Factories and warehouses", "Factories and warehouses"),
            Use::Flats => tr("Blocks of flats", "Blocks of flats"),
            Use::Vacant => tr("Empty plots", "Empty plots"),
            Use::Nothing => tr("Nothing at all", "Nothing at all"),
        }
    }

    pub fn colour(self) -> [u8; 3] {
        match self {
            Use::Low => [250, 214, 90],
            Use::High => [240, 150, 50],
            Use::Shops => [70, 150, 255],
            Use::Works => [170, 95, 210],
            Use::Flats => [230, 70, 80],
            Use::Vacant => [90, 190, 90],
            Use::Nothing => [150, 150, 150],
        }
    }

    /// What it makes of a building of `floors` storeys, `high` up to its roof, on a front
    /// `wide`; `t`: chance (0..1). None: no building.
    pub fn shape(self, floors: u32, high: f64, wide: f64, t: f64) -> Option<(Kind, u32, f64)> {
        let at = |n: u32| n as f64 * 2.95 + 0.1 + 0.9 * t;
        Some(match self {
            Use::Low => (Kind::House, 1, if floors == 1 { high.min(4.4) } else { at(1) }),
            Use::High => (Kind::House, 2, if floors == 2 { high } else { at(2) }),
            Use::Shops if wide < 3.0 => (Kind::House, 1, at(1)),
            Use::Shops => { let n = floors.clamp(1, 3); (Kind::Shop, n, if n == floors { high } else { at(n) }) }
            Use::Works => (Kind::Shed, 1, if high > 5.4 && high < 12.0 { high } else { 5.6 + 2.2 * t }),
            Use::Flats => { let n = if floors >= 4 { floors } else { 4 + (t * 5.0) as u32 }; (Kind::Flats, n, if floors >= 4 { high } else { n as f64 * 2.85 + 0.3 }) }
            Use::Vacant | Use::Nothing => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Uses {
    cells: BTreeMap<(i32, i32), Use>,
    /// Buildings changed by hand (their ids on the map): left as they are.
    pub kept: BTreeSet<i64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    /// Rows of squares: which row, from which one, how many, what.
    rows: Vec<(i32, i32, i32, Use)>,
    kept: Vec<i64>,
}

fn cell(p: DVec2) -> (i32, i32) {
    ((p.y / CELL).floor() as i32, (p.x / CELL).floor() as i32)
}

impl Uses {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn at(&self, p: DVec2) -> Option<Use> {
        self.cells.get(&cell(p)).copied()
    }

    /// Painted in a circle (None: wiped). Whether anything changed.
    pub fn paint(&mut self, c: DVec2, r: f64, what: Option<Use>) -> bool {
        let n = (r / CELL).ceil() as i32;
        let (y, x) = cell(c);
        let mut any = false;
        for i in -n..=n {
            for j in -n..=n {
                let k = (y + i, x + j);
                let m = DVec2::new(k.1 as f64 + 0.5, k.0 as f64 + 0.5) * CELL;
                if m.distance(c) <= r.max(CELL * 0.71) { any |= self.set(k, what) }
            }
        }
        any
    }

    /// The same inside a ring.
    pub fn fill(&mut self, ring: &[DVec2], what: Option<Use>) -> bool {
        let (lo, hi) = ring.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |e, p| (e.0.min(*p), e.1.max(*p)));
        let (a, b) = (cell(lo), cell(hi));
        let mut any = false;
        for y in a.0..=b.0 {
            for x in a.1..=b.1 {
                let m = DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL;
                if crate::building_gen::poly::inside_shape(std::slice::from_ref(&ring.to_vec()), m) { any |= self.set((y, x), what) }
            }
        }
        any
    }

    fn set(&mut self, k: (i32, i32), what: Option<Use>) -> bool {
        match what { Some(u) => self.cells.insert(k, u) != Some(u), None => self.cells.remove(&k).is_some() }
    }

    pub fn wipe(&mut self) {
        self.cells.clear();
    }

    /// As few rectangles as its rows are: their corner, how long, what.
    pub fn rows(&self) -> Vec<(DVec2, f64, Use)> {
        self.runs().into_iter().map(|(y, x, n, u)| (DVec2::new(x as f64, y as f64) * CELL, n as f64 * CELL, u)).collect()
    }

    fn runs(&self) -> Vec<(i32, i32, i32, Use)> {
        let mut out: Vec<(i32, i32, i32, Use)> = Vec::new();
        for ((y, x), u) in &self.cells {
            match out.last_mut() {
                Some(r) if r.0 == *y && r.1 + r.2 == *x && r.3 == *u => r.2 += 1,
                _ => out.push((*y, *x, 1, *u)),
            }
        }
        out
    }

    fn path(map: &Path) -> PathBuf {
        crate::geo::dir_of(map).join("usos.json")
    }

    pub fn load(map: &Path) -> Uses {
        let f: File = std::fs::read(Self::path(map)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Uses { cells: f.rows.iter().flat_map(|(y, x, n, u)| (0..*n.min(&100_000)).map(move |i| ((*y, x + i), *u))).collect(), kept: f.kept.into_iter().collect() }
    }

    pub fn save(&self, map: &Path) {
        let p = Self::path(map);
        if self.cells.is_empty() && self.kept.is_empty() && !p.exists() {
            return;
        }
        let f = File { rows: self.runs(), kept: self.kept.iter().copied().collect() };
        let done = std::fs::create_dir_all(p.parent().unwrap_or(map)).and_then(|()| crate::doc::safe::write_atomic(&p, &serde_json::to_vec(&f).unwrap_or_default()).map_err(std::io::Error::other));
        if let Err(e) = done { log::warn!("{}: {e}", p.display()) }
    }
}

/// What a building made here is changed into by hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Another one of the same kind and size.
    Alike,
    Into(Use),
}

impl Change {
    /// The building it becomes; None: it goes.
    pub fn of(self, h: &House, n: u64) -> Option<House> {
        let seed = (h.seed ^ 0x5bd1_e995).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(n) >> 1;
        let mut out = House { seed, ..h.clone() };
        match self {
            Change::Alike => {}
            Change::Into(Use::Nothing) => return None,
            Change::Into(Use::Vacant) => (out.kind, out.floors, out.height) = (Kind::Empty, 1, 2.2),
            Change::Into(u) => {
                let r = &h.rings[0];
                let wide = (0..r.len()).filter(|i| h.sides.get(*i) == Some(&super::look::Side::Front)).map(|i| r[i].distance(r[(i + 1) % r.len()])).fold(0.0, f64::max);
                let was = if matches!(h.kind, Kind::Empty | Kind::Works) { (1, 3.3) } else { (h.floors, h.height) };
                (out.kind, out.floors, out.height) = u.shape(was.0, was.1, wide, (seed % 1000) as f64 / 1000.0)?;
                // (what the neighbour hid may be seen now)
                for s in out.sides.iter_mut().filter(|s| **s == super::look::Side::Hidden) { *s = super::look::Side::Party }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_painted_is_kept_with_the_map() {
        let d = std::env::temp_dir().join(format!("om-usos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut u = Uses::load(&d);
        assert!(u.is_empty());
        u.save(&d);
        assert!(!d.exists(), "nothing painted, nothing written");
        assert!(u.paint(DVec2::new(-30.0, 55.0), 14.0, Some(Use::Shops)) && !u.paint(DVec2::new(-30.0, 55.0), 10.0, Some(Use::Shops)));
        assert!(u.fill(&[DVec2::new(100.0, 100.0), DVec2::new(140.0, 100.0), DVec2::new(140.0, 130.0), DVec2::new(100.0, 130.0)], Some(Use::Works)));
        assert_eq!((u.at(DVec2::new(-30.0, 55.0)), u.at(DVec2::new(120.0, 110.0)), u.at(DVec2::new(60.0, 60.0))), (Some(Use::Shops), Some(Use::Works), None));
        u.paint(DVec2::new(120.0, 110.0), 6.0, None);
        assert_eq!(u.at(DVec2::new(120.0, 110.0)), None);
        u.kept.insert(77);
        u.save(&d);
        assert_eq!(Uses::load(&d), u);
        assert!(u.rows().len() < 40);
        let _ = std::fs::remove_dir_all(d);
    }
}
