//! A closed city block found by flood-filling from a click on the map.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::DVec2;

use super::site::{Site, Way};
use crate::building_gen::poly;

/// The largest block (m²), and how far from the click it may reach (m).
pub const LARGEST: f64 = 60_000.0;
pub const REACH: f64 = 300.0;

const MIN_AREA: f64 = 120.0;
const DP_EPS: f64 = 0.2;
const SIDE_PROBES: [f64; 4] = [0.3, 0.6, 1.0, 1.5];

/// What a side of a block looks onto: a street, or a railway or the map's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Street,
    Blind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Its outline on the map (world metres), counter-clockwise, not closed.
    pub ring: Vec<DVec2>,
    /// What each side looks onto, from corner i to the next.
    pub sides: Vec<Look>,
}

impl Block {
    pub fn holds(&self, p: DVec2) -> bool {
        poly::inside(&self.ring, p)
    }

    pub fn area(&self) -> f64 {
        poly::area(&self.ring).abs()
    }

    pub fn bounds(&self) -> (DVec2, DVec2) {
        self.ring
            .iter()
            .fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(a, b), p| (a.min(*p), b.max(*p)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// The click is on a street, a railway or off the map.
    Street,
    /// No streets close it.
    Open,
    /// Smaller than 120 m².
    Small,
}

/// Grid edge key: `(x, y, dir)` where `dir == 0` is horizontal `(x,y)-(x+1,y)` and `dir == 1` is vertical `(x,y)-(x,y+1)`.
type EdgeKey = (i32, i32, u8);

pub fn find(site: &Site, on_map: &dyn Fn(DVec2) -> bool, p: DVec2) -> Result<Block, Miss> {
    let wall = |q: DVec2| site.bound(q).is_some() || !on_map(q);
    if wall(p) {
        return Err(Miss::Street);
    }

    let pos = |ix: i32, iy: i32| p + DVec2::new(ix as f64, iy as f64);
    let mut node_wall: HashMap<(i32, i32), bool> = HashMap::new();
    let mut is_node_wall = |ix: i32, iy: i32| -> bool {
        *node_wall.entry((ix, iy)).or_insert_with(|| {
            let q = pos(ix, iy);
            // Five samples close <1 m gaps between roads and junctions.
            wall(q)
                || wall(q + DVec2::new(0.5, 0.0))
                || wall(q + DVec2::new(-0.5, 0.0))
                || wall(q + DVec2::new(0.0, 0.5))
                || wall(q + DVec2::new(0.0, -0.5))
        })
    };

    let start = if !is_node_wall(0, 0) {
        (0, 0)
    } else {
        let mut best: Option<(i32, (i32, i32))> = None;
        for dx in -2..=2 {
            for dy in -2..=2 {
                let d2 = dx * dx + dy * dy;
                if d2 == 0 || d2 > 4 {
                    continue;
                }
                if !is_node_wall(dx, dy) && best.is_none_or(|b| d2 < b.0) {
                    best = Some((d2, (dx, dy)));
                }
            }
        }
        match best {
            Some((_, n)) => n,
            None => return Err(Miss::Small),
        }
    };

    let reach = REACH as i32;
    let max_cells = LARGEST as usize;
    let mut filled: HashSet<(i32, i32)> = HashSet::new();
    let mut queue = VecDeque::new();
    filled.insert(start);
    queue.push_back(start);

    while let Some((ix, iy)) = queue.pop_front() {
        for (nx, ny) in [(ix + 1, iy), (ix - 1, iy), (ix, iy + 1), (ix, iy - 1)] {
            if filled.contains(&(nx, ny)) {
                continue;
            }
            if is_node_wall(nx, ny) {
                continue;
            }
            if nx.abs() > reach || ny.abs() > reach {
                return Err(Miss::Open);
            }
            filled.insert((nx, ny));
            if filled.len() > max_cells {
                return Err(Miss::Open);
            }
            queue.push_back((nx, ny));
        }
    }

    // Reclaim nodes that are free themselves but were held back by a single ±0.5 m sample,
    // while keeping nodes pinched between walls on opposite sides of an axis (closed gaps).
    let mut extra = Vec::new();
    for &(ix, iy) in &filled {
        for (nx, ny) in [(ix + 1, iy), (ix - 1, iy), (ix, iy + 1), (ix, iy - 1)] {
            if filled.contains(&(nx, ny)) {
                continue;
            }
            let q = pos(nx, ny);
            if wall(q) {
                continue;
            }
            let pinched_x = wall(q + DVec2::new(0.5, 0.0)) && wall(q + DVec2::new(-0.5, 0.0));
            let pinched_y = wall(q + DVec2::new(0.0, 0.5)) && wall(q + DVec2::new(0.0, -0.5));
            if !pinched_x && !pinched_y {
                extra.push((nx, ny));
            }
        }
    }
    filled.extend(extra);

    let rings = marching_squares(&filled, &pos, &wall);
    let Some(mut ring) = rings.into_iter().max_by(|a, b| poly::area(a).abs().total_cmp(&poly::area(b).abs())) else {
        return Err(Miss::Small);
    };
    if ring.len() < 3 {
        return Err(Miss::Small);
    }

    ring = simplify_closed(&ring, DP_EPS);
    if poly::area(&ring) < 0.0 {
        ring.reverse();
    }
    ring = restore_corners(ring, &wall);
    let Some(mut ring) = poly::clean(&ring, 0.3, 1.0) else {
        return Err(Miss::Small);
    };
    if poly::area(&ring) < 0.0 {
        ring.reverse();
    }
    if poly::area(&ring).abs() < MIN_AREA {
        return Err(Miss::Small);
    }

    let sides = classify_sides(&ring, site, on_map);

    Ok(Block { ring, sides })
}

/// Classify each side as Street or Blind by probing several points and short outward distances.
/// Blind requires positive evidence (railway or off-map); gaps inherit from neighbouring sides.
fn classify_sides(ring: &[DVec2], site: &Site, on_map: &dyn Fn(DVec2) -> bool) -> Vec<Look> {
    let n = ring.len();
    let mut raw: Vec<Option<Look>> = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let len = a.distance(b);
            let d = (b - a).normalize_or_zero();
            let out = DVec2::new(d.y, -d.x);
            let ts: &[f64] = if len >= 4.0 {
                &[0.25, 0.5, 0.75]
            } else if len >= 1.5 {
                &[0.35, 0.5, 0.65]
            } else {
                &[0.5]
            };
            for &dist in &SIDE_PROBES {
                let (mut cars, mut blind) = (0usize, 0usize);
                for &t in ts {
                    let q = a.lerp(b, t) + out * dist;
                    if !on_map(q) {
                        blind += 1;
                    } else {
                        match site.bound(q) {
                            Some(Way::Cars) => cars += 1,
                            Some(Way::Track) => blind += 1,
                            Some(Way::Foot) | None => {}
                        }
                    }
                }
                if cars > 0 || blind > 0 {
                    return Some(if cars >= blind { Look::Street } else { Look::Blind });
                }
            }
            None
        })
        .collect();

    // Resolve sides that landed in a <1 m road/junction gap from their nearest classified neighbours.
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if let Some(look) = raw[i] {
            out.push(look);
            continue;
        }
        let mut prev_hit = None;
        let mut next_hit = None;
        for step in 1..n {
            if prev_hit.is_none() {
                if let Some(look) = raw[(i + n - step) % n] {
                    prev_hit = Some((step, look));
                }
            }
            if next_hit.is_none() {
                if let Some(look) = raw[(i + step) % n] {
                    next_hit = Some((step, look));
                }
            }
            if prev_hit.is_some() && next_hit.is_some() {
                break;
            }
        }
        let chosen = match (prev_hit, next_hit) {
            (Some((dp, lp)), Some((dn, ln))) => {
                if lp == ln {
                    lp
                } else if dp < dn {
                    lp
                } else if dn < dp {
                    ln
                } else {
                    Look::Street
                }
            }
            (Some((_, l)), None) | (None, Some((_, l))) => l,
            (None, None) => Look::Blind,
        };
        raw[i] = Some(chosen);
        out.push(chosen);
    }
    out
}

fn marching_squares(
    filled: &HashSet<(i32, i32)>,
    pos: &impl Fn(i32, i32) -> DVec2,
    wall: &impl Fn(DVec2) -> bool,
) -> Vec<Vec<DVec2>> {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(x, y) in filled {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if x0 > x1 {
        return Vec::new();
    }

    let mut next: HashMap<EdgeKey, EdgeKey> = HashMap::new();
    for y in (y0 - 1)..=y1 {
        for x in (x0 - 1)..=x1 {
            let b0 = filled.contains(&(x, y)) as u8;
            let b1 = filled.contains(&(x + 1, y)) as u8;
            let b2 = filled.contains(&(x + 1, y + 1)) as u8;
            let b3 = filled.contains(&(x, y + 1)) as u8;
            let mask = b0 | (b1 << 1) | (b2 << 2) | (b3 << 3);
            if mask == 0 || mask == 15 {
                continue;
            }
            let e = [
                (x, y, 0),     // bottom
                (x + 1, y, 1), // right
                (x, y + 1, 0), // top
                (x, y, 1),     // left
            ];
            let segs: &[(usize, usize)] = match mask {
                1 => &[(0, 3)],
                2 => &[(1, 0)],
                3 => &[(1, 3)],
                4 => &[(2, 1)],
                5 => &[(0, 3), (2, 1)],
                6 => &[(2, 0)],
                7 => &[(2, 3)],
                8 => &[(3, 2)],
                9 => &[(0, 2)],
                10 => &[(1, 0), (3, 2)],
                11 => &[(1, 2)],
                12 => &[(3, 1)],
                13 => &[(0, 1)],
                14 => &[(3, 0)],
                _ => &[],
            };
            for &(from, to) in segs {
                next.insert(e[from], e[to]);
            }
        }
    }

    let edge_point = |k: EdgeKey| -> DVec2 {
        let (x, y, dir) = k;
        let a = (x, y);
        let b = if dir == 0 { (x + 1, y) } else { (x, y + 1) };
        let (inside, outside) = if filled.contains(&a) { (pos(a.0, a.1), pos(b.0, b.1)) } else { (pos(b.0, b.1), pos(a.0, a.1)) };
        if !wall(outside) {
            return inside.lerp(outside, 0.5);
        }
        let (mut lo, mut hi) = (inside, outside);
        for _ in 0..12 {
            let mid = lo.lerp(hi, 0.5);
            if wall(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        lo.lerp(hi, 0.5)
    };

    let mut visited: HashSet<EdgeKey> = HashSet::new();
    let mut rings = Vec::new();
    let mut keys: Vec<EdgeKey> = next.keys().copied().collect();
    keys.sort_unstable();
    for start in keys {
        if !visited.insert(start) {
            continue;
        }
        let mut ring = vec![edge_point(start)];
        let mut cur = start;
        while let Some(&nxt) = next.get(&cur) {
            if nxt == start {
                break;
            }
            if !visited.insert(nxt) {
                break;
            }
            ring.push(edge_point(nxt));
            cur = nxt;
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    rings
}

fn simplify_closed(ring: &[DVec2], eps: f64) -> Vec<DVec2> {
    let n = ring.len();
    if n <= 3 {
        return ring.to_vec();
    }
    // Split at the two farthest vertices so Douglas-Peucker is independent of the seam.
    let (mut i_best, mut j_best, mut d_best) = (0, n / 2, -1.0_f64);
    for i in 0..n {
        for j in (i + 1)..n {
            let d = ring[i].distance_squared(ring[j]);
            if d > d_best {
                d_best = d;
                i_best = i;
                j_best = j;
            }
        }
    }
    let chain1: Vec<DVec2> = (i_best..=j_best).map(|k| ring[k]).collect();
    let chain2: Vec<DVec2> = (j_best..n).chain(0..=i_best).map(|k| ring[k]).collect();
    let mut s1 = dp_open(&chain1, eps);
    let mut s2 = dp_open(&chain2, eps);
    s1.pop();
    s2.pop();
    s1.extend(s2);
    s1
}

fn dp_open(pts: &[DVec2], eps: f64) -> Vec<DVec2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let (a, b) = (pts[0], *pts.last().unwrap());
    let ab = b - a;
    let l2 = ab.length_squared();
    let (mut idx, mut best) = (0, -1.0_f64);
    for (i, &p) in pts.iter().enumerate().skip(1).take(pts.len() - 2) {
        let d = if l2 < 1e-12 {
            p.distance(a)
        } else {
            let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
            p.distance(a + ab * t)
        };
        if d > best {
            best = d;
            idx = i;
        }
    }
    if best > eps {
        let mut left = dp_open(&pts[..=idx], eps);
        let right = dp_open(&pts[idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

/// Replace short (<2 m) marching-squares corner bevels with the intersection of their two
/// longer neighbour edges, when the corner triangle matches the exact wall predicate.
fn restore_corners(mut ring: Vec<DVec2>, wall: &impl Fn(DVec2) -> bool) -> Vec<DVec2> {
    loop {
        let n = ring.len();
        if n < 4 {
            break;
        }
        let mut changed = false;
        for i in 0..n {
            let p = ring[(i + n - 1) % n];
            let a = ring[i];
            let b = ring[(i + 1) % n];
            let q = ring[(i + 2) % n];
            let e = b - a;
            let l = e.length();
            if l >= 2.0 {
                continue;
            }
            let e1 = a - p;
            let e2 = q - b;
            if e1.length() <= l || e2.length() <= l {
                continue;
            }
            let denom = e1.perp_dot(e2);
            if denom.abs() < 1e-9 {
                continue;
            }
            let t = (b - p).perp_dot(e2) / denom;
            let x = p + e1 * t;
            if x.distance(a) > 2.0 || x.distance(b) > 2.0 {
                continue;
            }
            let c = (a + b + x) / 3.0;
            // Ring is counter-clockwise: denom > 0 is convex (triangle must be free),
            // denom < 0 is concave (triangle must be wall).
            let ok = if denom > 0.0 { !wall(c) } else { wall(c) };
            if ok {
                if i + 1 == n {
                    ring[i] = x;
                    ring.remove(0);
                } else {
                    ring[i] = x;
                    ring.remove(i + 1);
                }
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    ring
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: f64 = 6.5;

    fn square_roads() -> Vec<(DVec2, DVec2, f64, Way)> {
        vec![
            (DVec2::new(0.0, 0.0), DVec2::new(113.0, 0.0), HALF, Way::Cars),
            (DVec2::new(113.0, 0.0), DVec2::new(113.0, 113.0), HALF, Way::Cars),
            (DVec2::new(113.0, 113.0), DVec2::new(0.0, 113.0), HALF, Way::Cars),
            (DVec2::new(0.0, 113.0), DVec2::new(0.0, 0.0), HALF, Way::Cars),
        ]
    }

    #[test]
    fn square_block() {
        let site = Site::net(&square_roads(), &[]);
        let b = find(&site, &|_| true, DVec2::new(56.0, 56.0)).unwrap();
        assert_eq!(b.sides.len(), 4);
        assert!(b.sides.iter().all(|&s| s == Look::Street));
        assert!((b.area() - 10_000.0).abs() <= 100.0, "area={}", b.area());
        let expected = [
            DVec2::new(6.5, 6.5),
            DVec2::new(106.5, 6.5),
            DVec2::new(106.5, 106.5),
            DVec2::new(6.5, 106.5),
        ];
        for e in expected {
            let d = b.ring.iter().map(|p| p.distance(e)).fold(f64::MAX, f64::min);
            assert!(d <= 0.3, "corner {e:?} off by {d}");
        }
    }

    #[test]
    fn rotated_block() {
        let rot = DVec2::from_angle(30.0_f64.to_radians());
        let roads: Vec<_> = square_roads()
            .into_iter()
            .map(|(a, b, h, w)| (rot.rotate(a), rot.rotate(b), h, w))
            .collect();
        let site = Site::net(&roads, &[]);
        let b = find(&site, &|_| true, rot.rotate(DVec2::new(56.0, 56.0))).unwrap();
        assert!((b.area() - 10_000.0).abs() <= 100.0, "area={}", b.area());
        let street_dirs = [rot.rotate(DVec2::X), rot.rotate(DVec2::Y)];
        let n = b.ring.len();
        for i in 0..n {
            let d = (b.ring[(i + 1) % n] - b.ring[i]).normalize();
            let best_cos = street_dirs.iter().map(|s| d.dot(*s).abs()).fold(0.0_f64, f64::max);
            let deg = best_cos.clamp(0.0, 1.0).acos().to_degrees();
            assert!(deg <= 1.0, "side {i} off by {deg}°");
        }
    }

    #[test]
    fn triangular_block() {
        let roads = vec![
            (DVec2::new(0.0, 0.0), DVec2::new(120.0, 0.0), HALF, Way::Cars),
            (DVec2::new(120.0, 0.0), DVec2::new(60.0, 110.0), HALF, Way::Cars),
            (DVec2::new(60.0, 110.0), DVec2::new(0.0, 0.0), HALF, Way::Cars),
        ];
        let site = Site::net(&roads, &[]);
        let b = find(&site, &|_| true, DVec2::new(60.0, 35.0)).unwrap();
        let n = b.ring.len();
        let long_streets = (0..n)
            .filter(|&i| b.ring[i].distance(b.ring[(i + 1) % n]) > 20.0 && b.sides[i] == Look::Street)
            .count();
        assert_eq!(long_streets, 3);
    }

    #[test]
    fn l_shaped_block() {
        let roads = vec![
            (DVec2::new(0.0, 0.0), DVec2::new(120.0, 0.0), HALF, Way::Cars),
            (DVec2::new(120.0, 0.0), DVec2::new(120.0, 60.0), HALF, Way::Cars),
            (DVec2::new(120.0, 60.0), DVec2::new(60.0, 60.0), HALF, Way::Cars),
            (DVec2::new(60.0, 60.0), DVec2::new(60.0, 120.0), HALF, Way::Cars),
            (DVec2::new(60.0, 120.0), DVec2::new(0.0, 120.0), HALF, Way::Cars),
            (DVec2::new(0.0, 120.0), DVec2::new(0.0, 0.0), HALF, Way::Cars),
        ];
        let site = Site::net(&roads, &[]);
        let b = find(&site, &|_| true, DVec2::new(30.0, 30.0)).unwrap();
        assert!(b.holds(DVec2::new(90.0, 30.0)), "east arm");
        assert!(b.holds(DVec2::new(30.0, 90.0)), "north arm");
        assert!(!b.holds(DVec2::new(90.0, 90.0)), "notch");
    }

    #[test]
    fn map_edge_closes_blind() {
        let roads = vec![
            (DVec2::new(0.0, 0.0), DVec2::new(113.0, 0.0), HALF, Way::Cars),
            (DVec2::new(0.0, 113.0), DVec2::new(113.0, 113.0), HALF, Way::Cars),
            (DVec2::new(0.0, 0.0), DVec2::new(0.0, 113.0), HALF, Way::Cars),
        ];
        let site = Site::net(&roads, &[]);
        let b = find(&site, &|q| q.x <= 100.0, DVec2::new(50.0, 56.0)).unwrap();
        let n = b.ring.len();
        let east_blind = (0..n).any(|i| {
            let mid = b.ring[i].lerp(b.ring[(i + 1) % n], 0.5);
            (mid.x - 100.0).abs() < 1.0 && b.sides[i] == Look::Blind
        });
        assert!(east_blind, "east edge should be Blind: {:?}", b.sides);
    }

    #[test]
    fn railway_side_is_blind() {
        let mut roads = square_roads();
        roads[1].3 = Way::Track;
        let site = Site::net(&roads, &[]);
        let b = find(&site, &|_| true, DVec2::new(56.0, 56.0)).unwrap();
        let n = b.ring.len();
        let track_blind = (0..n).any(|i| {
            let mid = b.ring[i].lerp(b.ring[(i + 1) % n], 0.5);
            (mid.x - 106.5).abs() < 1.0 && b.sides[i] == Look::Blind
        });
        assert!(track_blind, "railway side should be Blind");
    }

    #[test]
    fn footpath_is_ignored() {
        let base_site = Site::net(&square_roads(), &[]);
        let base = find(&base_site, &|_| true, DVec2::new(56.0, 56.0)).unwrap();
        let mut with_foot = square_roads();
        with_foot.push((DVec2::new(0.0, 56.0), DVec2::new(113.0, 56.0), 1.0, Way::Foot));
        let foot_site = Site::net(&with_foot, &[]);
        let got = find(&foot_site, &|_| true, DVec2::new(56.0, 56.0)).unwrap();
        assert_eq!(got, base);
    }

    #[test]
    fn missing_street_is_open() {
        let mut roads = square_roads();
        roads.remove(2); // remove y=113
        let site = Site::net(&roads, &[]);
        assert_eq!(find(&site, &|_| true, DVec2::new(56.0, 56.0)), Err(Miss::Open));
    }

    #[test]
    fn small_corner_gap_still_closes() {
        let mut roads = square_roads();
        // Leave a 0.6 m gap between the paved edge of y=0 (y=6.5) and x=0 (start at y=7.1).
        roads[3] = (DVec2::new(0.0, 113.0), DVec2::new(0.0, 7.1), HALF, Way::Cars);
        let site = Site::net(&roads, &[]);
        assert!(find(&site, &|_| true, DVec2::new(56.0, 56.0)).is_ok());
    }

    #[test]
    fn click_on_street_misses() {
        let site = Site::net(&square_roads(), &[]);
        assert_eq!(find(&site, &|_| true, DVec2::new(0.0, 56.0)), Err(Miss::Street));
    }

    #[test]
    fn gap_between_road_and_junction_is_still_street() {
        let mut roads = square_roads();
        // Shorten the west street so it meets a junction plate with a 0.7 m gap at y = 13.3..14.0.
        roads[3] = (DVec2::new(0.0, 113.0), DVec2::new(0.0, 14.0), HALF, Way::Cars);
        let plate = vec![
            DVec2::new(-HALF, -HALF),
            DVec2::new(HALF, -HALF),
            DVec2::new(HALF, 13.3),
            DVec2::new(-HALF, 13.3),
        ];
        let site = Site::net(&roads, &[plate]);
        let b = find(&site, &|_| true, DVec2::new(56.0, 56.0)).expect("block closes across gap");
        assert!(b.sides.iter().all(|&s| s == Look::Street), "gap should stay Street: {:?}", b.sides);
    }
}
