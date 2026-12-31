//! Subdividing a city block into adjoining plots along its streets, with corners,
//! backyard sheds, heights, and wall roles.

use std::f64::consts::FRAC_PI_2;

use glam::DVec2;

use super::block::{Block, Look};
use super::look::{House, Kind, Side};
use super::site::{samples, Site};
use crate::building_gen::poly;
use crate::geo::fetch::fnv;
use crate::mapgen::buildings::chance;

const LONG_EDGE: f64 = 7.0;
const CHAMFER_MAX: f64 = 12.0;
const CORNER_DEG: f64 = 25.0;
const LINE_INSET: f64 = 0.015;
const BLIND_INSET: f64 = 0.001;
const SMALL_BLOCK_AREA: f64 = 700.0;
const MIN_STRETCH: f64 = 5.0;
const MIN_DEPTH: f64 = 6.0;
const MAX_OVERLAP: f64 = 0.02;

const NORMAL_WIDTHS: [f64; 5] = [10.0, 12.0, 14.0, 17.3, 8.66];
const LOW_WIDTHS: [f64; 4] = [8.66, 8.66, 10.0, 7.5];

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The storeys where no height is known: from two fewer to one more than this.
    pub middle: u32,
    /// How many of a hundred ground floors are shops.
    pub shops: u32,
    /// Ask for Google's estimated heights.
    pub heights: bool,
    pub seed: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self { middle: 12, shops: 12, heights: true, seed: 1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Seen,
    Guessed,
    Yard,
}

#[derive(Debug, Clone)]
pub struct Plot {
    /// Where the house's first corner goes on the map; its ring is local to it.
    pub at: DVec2,
    pub house: House,
    /// Four storeys or more: made with balconies.
    pub tower: bool,
    pub shops: bool,
    #[cfg(test)]
    pub from: From,
}

impl Plot {
    pub fn ring(&self) -> Vec<DVec2> {
        self.house.rings.first().map(|r| r.iter().map(|&p| p + self.at).collect()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Laid {
    pub plots: Vec<Plot>,
    pub seen: usize,
    pub guessed: usize,
    pub yards: usize,
    /// The share of the block where a height is seen; None without heights.
    pub built: Option<f64>,
}

struct Front {
    /// Block edge indices belonging to this front, in CCW order.
    edges: Vec<usize>,
    /// Original vertices along the block line (`edges.len() + 1`).
    pts: Vec<DVec2>,
    /// Inset vertices (0.015 m inside street lines, `edges.len() + 1`).
    inset: Vec<DVec2>,
    /// Cumulative arc length along `pts`.
    cum: Vec<f64>,
    length: f64,
}

impl Front {
    fn from_edges(block: &Block, inset_ring: &[DVec2], edges: Vec<usize>) -> Self {
        let n = block.ring.len();
        let mut pts = Vec::with_capacity(edges.len() + 1);
        let mut inset = Vec::with_capacity(edges.len() + 1);
        let mut cum = Vec::with_capacity(edges.len() + 1);
        let mut acc = 0.0;
        for (k, &e) in edges.iter().enumerate() {
            if k == 0 {
                pts.push(block.ring[e]);
                inset.push(inset_ring[e]);
                cum.push(0.0);
            }
            let nxt = (e + 1) % n;
            acc += block.ring[e].distance(block.ring[nxt]);
            pts.push(block.ring[nxt]);
            inset.push(inset_ring[nxt]);
            cum.push(acc);
        }
        Self { edges, pts, inset, cum, length: acc }
    }

    fn seg_at(&self, s: f64) -> (usize, f64) {
        let s = s.clamp(0.0, self.length);
        let k = self.edges.len();
        for i in 0..k {
            if s <= self.cum[i + 1] || i + 1 == k {
                let seg_len = (self.cum[i + 1] - self.cum[i]).max(1e-9);
                return (i, ((s - self.cum[i]) / seg_len).clamp(0.0, 1.0));
            }
        }
        (k.saturating_sub(1), 1.0)
    }

    fn point_at(&self, s: f64) -> DVec2 {
        let (i, t) = self.seg_at(s);
        self.pts[i].lerp(self.pts[i + 1], t)
    }

    fn inset_point_at(&self, s: f64) -> DVec2 {
        let (i, t) = self.seg_at(s);
        self.inset[i].lerp(self.inset[i + 1], t)
    }

    fn seg_inward(&self, i: usize) -> DVec2 {
        let d = (self.pts[i + 1] - self.pts[i]).normalize_or_zero();
        DVec2::new(-d.y, d.x)
    }

    /// Inward normal at arc-length `s`; averages both normals right at an interior bend.
    fn inward_at(&self, s: f64) -> DVec2 {
        let k = self.edges.len();
        let s = s.clamp(0.0, self.length);
        for v in 1..k {
            if (s - self.cum[v]).abs() <= 0.05 {
                let n1 = self.seg_inward(v - 1);
                let n2 = self.seg_inward(v);
                return (n1 + n2).normalize_or(n1);
            }
        }
        let (i, _) = self.seg_at(s);
        self.seg_inward(i)
    }

    fn inset_sub_polyline(&self, s0: f64, s1: f64) -> Vec<DVec2> {
        let mut out = vec![self.inset_point_at(s0)];
        for v in 1..self.edges.len() {
            if self.cum[v] > s0 + 1e-4 && self.cum[v] < s1 - 1e-4 {
                push_unique(&mut out, self.inset[v]);
            }
        }
        push_unique(&mut out, self.inset_point_at(s1));
        out
    }
}

struct Corner {
    front_a: usize,
    front_b: usize,
    /// Block edge indices between `front_a` and `front_b` (empty for a sharp vertex).
    edges: Vec<usize>,
    convex: bool,
}

#[derive(Clone, Copy)]
enum Role {
    Corner,
    Front { left: (DVec2, DVec2), right: (DVec2, DVec2) },
    Yard { left: (DVec2, DVec2), right: (DVec2, DVec2) },
    Whole,
}

struct Placed {
    ring: Vec<DVec2>,
    samples: Vec<DVec2>,
    lo: DVec2,
    hi: DVec2,
    area: f64,
    from: From,
    role: Role,
    kind: Kind,
    floors: u32,
    height: f64,
    seed: u64,
    tower: bool,
    shops: bool,
}

impl Placed {
    #[allow(clippy::too_many_arguments)]
    fn new(
        ring: Vec<DVec2>,
        from: From,
        role: Role,
        kind: Kind,
        floors: u32,
        height: f64,
        seed: u64,
        tower: bool,
        shops: bool,
    ) -> Self {
        let (lo, hi) = aabb(&ring);
        let area = poly::area(&ring).abs();
        let pts = samples(std::slice::from_ref(&ring), 120);
        Self { ring, samples: pts, lo, hi, area, from, role, kind, floors, height, seed, tower, shops }
    }
}

/// Lay out a city block into adjoining plots.
pub fn lay_out(block: &Block, site: &Site, height: Option<&dyn Fn(DVec2) -> Option<f64>>, o: &Options) -> Laid {
    let height = if o.heights { height } else { None };
    let built = height.map(|hf| built_share(block, hf));

    if block.ring.len() < 3 || block.ring.len() != block.sides.len() || block.area() < 1.0 {
        return Laid { built, ..Default::default() };
    }

    let inset_ring = inset_block(block);

    if block.area() <= SMALL_BLOCK_AREA {
        return lay_out_small(block, &inset_ring, site, height, o, built);
    }

    let (fronts, corners) = extract_fronts_and_corners(block, &inset_ring);
    if fronts.is_empty() {
        return Laid { built, ..Default::default() };
    }

    // Step 2: convex corner buildings (with short-front remainder split when both corners fit).
    let (trim_start, trim_end, mut placed) = place_corners(block, &inset_ring, &fronts, &corners, site, height, o);

    // Step 5: process fronts from longest to shortest, after all corners.
    let mut order: Vec<usize> = (0..fronts.len()).collect();
    order.sort_by(|&a, &b| fronts[b].length.total_cmp(&fronts[a].length).then(a.cmp(&b)));

    // Keep track of front lots that may receive backyard sheds.
    struct YardCandidate {
        p_a: DVec2,
        n_a: DVec2,
        p_b: DVec2,
        n_b: DVec2,
        lot_depth: f64,
        block_depth: f64,
        lot_seed: u64,
    }
    let mut yard_cands: Vec<YardCandidate> = Vec::new();

    for fi in order {
        let f = &fronts[fi];
        let s_start = trim_start[fi];
        let s_end = f.length - trim_end[fi];
        if s_end - s_start < MIN_STRETCH {
            continue;
        }

        // Step 3: skip stretches occupied by manual objects.
        let stretches = free_stretches(f, s_start, s_end, site);
        for (st0, st1) in stretches {
            // Step 4: cut positions along this stretch.
            let cuts = cut_stretch(f, st0, st1, height, o);
            for w in cuts.windows(2) {
                let (sa, sb) = (st0 + w[0], st0 + w[1]);
                if sb - sa < 2.0 {
                    continue;
                }
                let front_chain = f.inset_sub_polyline(sa, sb);
                if front_chain.len() < 2 {
                    continue;
                }
                let p_a = front_chain[0];
                let p_b = *front_chain.last().unwrap();
                let n_a = f.inward_at(sa);
                let n_b = f.inward_at(sb);
                let mid_s = 0.5 * (sa + sb);
                let mid_p = f.inset_point_at(mid_s);
                let mid_n = f.inward_at(mid_s);
                let Some((d_block, hit_look)) = ray_to_block_hit(mid_p, mid_n, block) else { continue };

                if let Some((lot, final_depth, traversing)) = build_front_lot(
                    block,
                    site,
                    &placed,
                    height,
                    o,
                    &front_chain,
                    p_a,
                    n_a,
                    p_b,
                    n_b,
                    d_block,
                    hit_look,
                ) {
                    let lot_seed = lot.seed;
                    placed.push(lot);
                    if !traversing {
                        yard_cands.push(YardCandidate {
                            p_a,
                            n_a,
                            p_b,
                            n_b,
                            lot_depth: final_depth,
                            block_depth: d_block,
                            lot_seed,
                        });
                    }
                }
            }
        }
    }

    // Step 8: backyard sheds behind non-corner lots.
    for yc in yard_cands {
        let max_end = yc.block_depth * 0.5 - 2.0;
        let avail = max_end - yc.lot_depth;
        if avail < 5.0 {
            continue;
        }
        if rng(yc.lot_seed, o.seed, 30) >= 0.82 {
            continue;
        }
        let target = (6.0 + 6.0 * rng(yc.lot_seed, o.seed, 31)).min(avail);
        let min_d = MIN_DEPTH.min(avail);
        let mut d = target;
        let mut chosen = None;
        loop {
            let f_a = yc.p_a + yc.n_a * yc.lot_depth;
            let f_b = yc.p_b + yc.n_b * yc.lot_depth;
            let b_b = yc.p_b + yc.n_b * (yc.lot_depth + d);
            let b_a = yc.p_a + yc.n_a * (yc.lot_depth + d);
            let raw = vec![f_a, f_b, b_b, b_a];
            if let Some(cand) = clip_blind(&raw, block, None) {
                if valid_contour(&cand, block, site, &placed) {
                    chosen = Some(cand);
                    break;
                }
            }
            if d <= min_d + 1e-6 {
                break;
            }
            d = (d - 2.0).max(min_d);
        }
        let Some(ring) = chosen else { continue };
        let y_seed = point_seed(poly::centroid(&ring), o.seed);
        let floors = if rng(y_seed, o.seed, 32) < 0.70 { 1 } else { 2 };
        let h = floors as f64 * 2.95 + 0.1 + 0.35 * rng(y_seed, o.seed, 33);
        placed.push(Placed::new(
            ring,
            From::Yard,
            Role::Yard { left: (yc.p_a, yc.n_a), right: (yc.p_b, yc.n_b) },
            Kind::House,
            floors,
            h,
            y_seed,
            false,
            false,
        ));
    }

    finalize_laid(block, placed, built)
}

fn built_share(block: &Block, hf: &dyn Fn(DVec2) -> Option<f64>) -> f64 {
    let pts = samples(&[block.ring.clone()], 2000);
    let hits = pts.iter().filter(|&&p| hf(p).is_some()).count();
    hits as f64 / pts.len().max(1) as f64
}

fn lay_out_small(
    block: &Block,
    inset_ring: &[DVec2],
    site: &Site,
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
    built: Option<f64>,
) -> Laid {
    let mut ring = inset_ring.to_vec();
    if poly::area(&ring) < 0.0 {
        ring.reverse();
    }
    if ring.len() < 3 || !poly::simple(&[ring.clone()]) {
        return Laid { built, ..Default::default() };
    }
    let pts = samples(&[ring.clone()], 120);
    let on_site = pts.iter().filter(|&&p| site.taken(p)).count() as f64 / pts.len().max(1) as f64;
    if on_site > MAX_OVERLAP {
        return Laid { built, ..Default::default() };
    }
    let area = poly::area(&ring).abs();
    let lot_seed = point_seed(poly::centroid(&ring), o.seed);
    let (floors, h, kind, tower, shops, from) = measure_building(&ring, area, lot_seed, height, o);
    let placed = vec![Placed::new(ring, from, Role::Whole, kind, floors, h, lot_seed, tower, shops)];
    finalize_laid(block, placed, built)
}

/// Offset each block edge inward (0.015 m for streets, 0.001 m for blind sides) and intersect consecutive lines.
fn inset_block(block: &Block) -> Vec<DVec2> {
    let n = block.ring.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let a = block.ring[prev];
        let v = block.ring[i];
        let b = block.ring[(i + 1) % n];
        let d1 = (v - a).normalize_or_zero();
        let d2 = (b - v).normalize_or_zero();
        let n1 = DVec2::new(-d1.y, d1.x);
        let n2 = DVec2::new(-d2.y, d2.x);
        let off1 = if block.sides[prev] == Look::Street { LINE_INSET } else { BLIND_INSET };
        let off2 = if block.sides[i] == Look::Street { LINE_INSET } else { BLIND_INSET };
        let det = n1.perp_dot(n2);
        if det.abs() > 1e-4 {
            // Solve n1·x = off1, n2·x = off2 where x = v_inset - v.
            let dx = DVec2::new(off1 * n2.y - off2 * n1.y, n1.x * off2 - n2.x * off1) / det;
            let max_shift = off1.max(off2) * 4.0;
            let clamped = if dx.length() > max_shift { dx.normalize() * max_shift } else { dx };
            out.push(v + clamped);
        } else {
            let n_avg = (n1 + n2).normalize_or(n1);
            out.push(v + n_avg * off1.max(off2));
        }
    }
    out
}

/// Step 1: group street edges into fronts and corners.
fn extract_fronts_and_corners(block: &Block, inset_ring: &[DVec2]) -> (Vec<Front>, Vec<Corner>) {
    let n = block.ring.len();
    let corner_rad = CORNER_DEG.to_radians();

    let dirs: Vec<DVec2> = (0..n)
        .map(|i| (block.ring[(i + 1) % n] - block.ring[i]).normalize_or_zero())
        .collect();
    let lens: Vec<f64> = (0..n)
        .map(|i| block.ring[i].distance(block.ring[(i + 1) % n]))
        .collect();

    let mut is_long: Vec<bool> = (0..n)
        .map(|i| block.sides[i] == Look::Street && lens[i] >= LONG_EDGE)
        .collect();

    // An edge of 7..12 m with convex turns >= 25 deg at both ends is a corner (chamfer or narrow end).
    for i in 0..n {
        if !is_long[i] || lens[i] > CHAMFER_MAX {
            continue;
        }
        let prev = (i + n - 1) % n;
        let next = (i + 1) % n;
        if block.sides[prev] == Look::Street && block.sides[next] == Look::Street {
            let t1 = signed_turn(dirs[prev], dirs[i]);
            let t2 = signed_turn(dirs[i], dirs[next]);
            if t1 >= corner_rad && t2 >= corner_rad {
                is_long[i] = false;
            }
        }
    }

    let long_idx: Vec<usize> = (0..n).filter(|&i| is_long[i]).collect();
    if long_idx.is_empty() {
        // Fallback: contiguous runs of street edges totaling >= 7 m.
        let mut fronts = Vec::new();
        let mut cur = Vec::new();
        let mut acc = 0.0;
        for i in 0..n {
            if block.sides[i] == Look::Street {
                cur.push(i);
                acc += lens[i];
            } else {
                if acc >= LONG_EDGE {
                    fronts.push(Front::from_edges(block, inset_ring, std::mem::take(&mut cur)));
                } else {
                    cur.clear();
                }
                acc = 0.0;
            }
        }
        if acc >= LONG_EDGE {
            fronts.push(Front::from_edges(block, inset_ring, cur));
        }
        return (fronts, Vec::new());
    }

    let m = long_idx.len();
    enum Gap {
        SameFront(Vec<usize>),
        Corner { edges: Vec<usize>, convex: bool },
        Blind { trail: Vec<usize>, lead: Vec<usize> },
    }

    let mut gaps = Vec::with_capacity(m);
    for k in 0..m {
        let a = long_idx[k];
        let b = long_idx[(k + 1) % m];
        let mut between = Vec::new();
        let mut cur = (a + 1) % n;
        while cur != b {
            between.push(cur);
            cur = (cur + 1) % n;
        }
        let has_blind = between.iter().any(|&e| block.sides[e] == Look::Blind);
        if has_blind {
            let mut trail = Vec::new();
            for &e in &between {
                if block.sides[e] == Look::Blind {
                    break;
                }
                trail.push(e);
            }
            let mut lead = Vec::new();
            for &e in between.iter().rev() {
                if block.sides[e] == Look::Blind {
                    break;
                }
                lead.push(e);
            }
            lead.reverse();
            gaps.push(Gap::Blind { trail, lead });
        } else {
            let mut total_turn = 0.0;
            let mut prev_e = a;
            for &e in &between {
                total_turn += signed_turn(dirs[prev_e], dirs[e]);
                prev_e = e;
            }
            total_turn += signed_turn(dirs[prev_e], dirs[b]);

            if total_turn.abs() < corner_rad {
                gaps.push(Gap::SameFront(between));
            } else {
                gaps.push(Gap::Corner { edges: between, convex: total_turn >= corner_rad });
            }
        }
    }

    // Find a break between fronts so we don't split a front across the wrap-around.
    let break_pos = gaps.iter().position(|g| !matches!(g, Gap::SameFront(_)));
    let Some(start_gap) = break_pos else {
        // One closed front with no corners.
        let mut edges = Vec::new();
        for k in 0..m {
            edges.push(long_idx[k]);
            if let Gap::SameFront(ref mid) = gaps[k] {
                edges.extend(mid.iter().copied());
            }
        }
        return (vec![Front::from_edges(block, inset_ring, edges)], Vec::new());
    };

    let mut fronts: Vec<Front> = Vec::new();
    let mut corner_links: Vec<(usize, Vec<usize>, bool)> = Vec::new();

    let mut cur_edges: Vec<usize> = Vec::new();
    if let Gap::Blind { ref lead, .. } = gaps[start_gap] {
        cur_edges.extend(lead.iter().copied());
    }

    for step in 0..m {
        let k = (start_gap + 1 + step) % m;
        cur_edges.push(long_idx[k]);
        match &gaps[k] {
            Gap::SameFront(mid) => {
                cur_edges.extend(mid.iter().copied());
            }
            Gap::Corner { edges, convex } => {
                let fa = fronts.len();
                fronts.push(Front::from_edges(block, inset_ring, std::mem::take(&mut cur_edges)));
                corner_links.push((fa, edges.clone(), *convex));
            }
            Gap::Blind { trail, lead } => {
                cur_edges.extend(trail.iter().copied());
                fronts.push(Front::from_edges(block, inset_ring, std::mem::take(&mut cur_edges)));
                if step + 1 < m {
                    cur_edges.extend(lead.iter().copied());
                }
            }
        }
    }

    let nf = fronts.len();
    let corners = corner_links
        .into_iter()
        .map(|(fa, edges, convex)| Corner { front_a: fa, front_b: (fa + 1) % nf, edges, convex })
        .collect();

    (fronts, corners)
}

/// Step 2: decide corner arms (splitting <5 m short-front gaps) and build all valid convex corners.
fn place_corners(
    block: &Block,
    inset_ring: &[DVec2],
    fronts: &[Front],
    corners: &[Corner],
    site: &Site,
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
) -> (Vec<f64>, Vec<f64>, Vec<Placed>) {
    let nc = corners.len();
    let mut base_a = vec![0.0_f64; nc];
    let mut base_b = vec![0.0_f64; nc];
    let mut active = vec![false; nc];

    for (ci, c) in corners.iter().enumerate() {
        if !c.convex || c.front_a == c.front_b {
            continue;
        }
        let fa = &fronts[c.front_a];
        let fb = &fronts[c.front_b];
        let corner_mid = 0.5 * (*fa.pts.last().unwrap() + fb.pts[0]);
        let c_seed = point_seed(corner_mid, o.seed);
        let aa = (12.0 + 4.0 * rng(c_seed, o.seed, 1)).min(0.45 * fa.length);
        let ab = (12.0 + 4.0 * rng(c_seed, o.seed, 2)).min(0.45 * fb.length);
        if aa >= 3.0 && ab >= 3.0 {
            base_a[ci] = aa;
            base_b[ci] = ab;
            active[ci] = true;
        }
    }

    // Recompute arms if any corner is rejected so its neighbour on a short front is never left stretched.
    loop {
        let mut arm_a = base_a.clone();
        let mut arm_b = base_b.clone();

        for fi in 0..fronts.len() {
            let c_start = (0..nc).find(|&ci| active[ci] && corners[ci].front_b == fi);
            let c_end = (0..nc).find(|&ci| active[ci] && corners[ci].front_a == fi);
            if let (Some(cs), Some(ce)) = (c_start, c_end) {
                if cs != ce {
                    let rem = fronts[fi].length - (arm_b[cs] + arm_a[ce]);
                    if rem < MIN_STRETCH {
                        let mid = arm_b[cs] + rem * 0.5;
                        arm_b[cs] = mid;
                        arm_a[ce] = fronts[fi].length - mid;
                    }
                }
            }
        }

        let mut placed = Vec::new();
        let mut rejected = None;
        for ci in 0..nc {
            if !active[ci] {
                continue;
            }
            match build_corner(block, inset_ring, fronts, &corners[ci], arm_a[ci], arm_b[ci], site, &placed, height, o) {
                Some(p) => placed.push(p),
                None => {
                    rejected = Some(ci);
                    break;
                }
            }
        }

        if let Some(ci) = rejected {
            active[ci] = false;
            continue;
        }

        let mut trim_start = vec![0.0_f64; fronts.len()];
        let mut trim_end = vec![0.0_f64; fronts.len()];
        for ci in 0..nc {
            if active[ci] {
                trim_end[corners[ci].front_a] = arm_a[ci];
                trim_start[corners[ci].front_b] = arm_b[ci];
            }
        }
        return (trim_start, trim_end, placed);
    }
}

/// Build a single convex corner building with given arm lengths along `front_a` and `front_b`.
#[allow(clippy::too_many_arguments)]
fn build_corner(
    block: &Block,
    inset_ring: &[DVec2],
    fronts: &[Front],
    c: &Corner,
    arm_a: f64,
    arm_b: f64,
    site: &Site,
    placed: &[Placed],
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
) -> Option<Placed> {
    let fa = &fronts[c.front_a];
    let fb = &fronts[c.front_b];

    let s_a = fa.length - arm_a;
    let s_b = arm_b;
    let p_a = fa.inset_point_at(s_a);
    let p_b = fb.inset_point_at(s_b);
    let n_a = fa.inward_at(s_a);
    let n_b = fb.inward_at(s_b);

    let mut street_chain = fa.inset_sub_polyline(s_a, fa.length);
    let n = block.ring.len();
    for &e in &c.edges {
        push_unique(&mut street_chain, inset_ring[e]);
        push_unique(&mut street_chain, inset_ring[(e + 1) % n]);
    }
    for p in fb.inset_sub_polyline(0.0, s_b) {
        push_unique(&mut street_chain, p);
    }

    let ring = corner_contour(&street_chain, p_a, n_a, p_b, n_b, block)?;
    if site.mostly_taken(&[ring.clone()]) || !valid_contour(&ring, block, site, placed) {
        return None;
    }

    let area = poly::area(&ring).abs();
    let lot_seed = point_seed(poly::centroid(&ring), o.seed);
    let (floors, h, kind, tower, shops, from) = measure_building(&ring, area, lot_seed, height, o);

    Some(Placed::new(ring, from, Role::Corner, kind, floors, h, lot_seed, tower, shops))
}

fn corner_contour(
    street_chain: &[DVec2],
    p_a: DVec2,
    n_a: DVec2,
    p_b: DVec2,
    n_b: DVec2,
    block: &Block,
) -> Option<Vec<DVec2>> {
    // Try single inner intersection of both perpendiculars.
    let denom = n_a.perp_dot(n_b);
    if denom.abs() > 1e-6 {
        let t_a = (p_b - p_a).perp_dot(n_b) / denom;
        let t_b = (p_b - p_a).perp_dot(n_a) / denom;
        if t_a > 0.0 && t_b > 0.0 {
            let p_in = p_a + n_a * t_a;
            let da = p_in.distance(p_a);
            let db = p_in.distance(p_b);
            if block.holds(p_in) && (5.0..=28.0).contains(&da) && (5.0..=28.0).contains(&db) {
                let mut cand = street_chain.to_vec();
                push_unique(&mut cand, p_in);
                if cand.len() >= 3 && poly::area(&cand) > 10.0 && poly::simple(&[cand.clone()]) {
                    return Some(cand);
                }
            }
        }
    }

    // Fallback 1: two inner points at 18 m depth along each perpendicular.
    let q_b = p_b + n_b * 18.0;
    let q_a = p_a + n_a * 18.0;
    if block.holds(q_b) && block.holds(q_a) {
        let mut cand = street_chain.to_vec();
        push_unique(&mut cand, q_b);
        push_unique(&mut cand, q_a);
        if cand.len() >= 3
            && poly::area(&cand) > 10.0
            && poly::simple(&[cand.clone()])
            && inside_block_ok(&cand, block)
        {
            return Some(cand);
        }
    }

    // Fallback 2: close straight between the two street points.
    let cand = street_chain.to_vec();
    if cand.len() >= 3
        && poly::area(&cand) > 10.0
        && poly::simple(&[cand.clone()])
        && inside_block_ok(&cand, block)
    {
        return Some(cand);
    }

    None
}

/// Step 3: sample `site.taken` every 0.5 m along `[s_start, s_end]` at 1, 5 and 9 m depth.
fn free_stretches(f: &Front, s_start: f64, s_end: f64, site: &Site) -> Vec<(f64, f64)> {
    let len = s_end - s_start;
    let steps = (len / 0.5).ceil().max(1.0) as usize;
    let mut out = Vec::new();
    let mut run_start: Option<f64> = None;

    for i in 0..=steps {
        let s = (s_start + i as f64 * 0.5).min(s_end);
        let p = f.point_at(s);
        let n = f.inward_at(s);
        let busy = site.taken(p + n * 1.0) || site.taken(p + n * 5.0) || site.taken(p + n * 9.0);
        if !busy {
            if run_start.is_none() {
                run_start = Some(s);
            }
        } else if let Some(rs) = run_start.take() {
            let re = (s - 0.5).max(rs);
            if re - rs >= MIN_STRETCH {
                out.push((rs, re));
            }
        }
    }
    if let Some(rs) = run_start {
        if s_end - rs >= MIN_STRETCH {
            out.push((rs, s_end));
        }
    }
    out
}

/// Step 4: partition a free stretch `[s0, s1]` into lot intervals relative to `s0`.
fn cut_stretch(
    f: &Front,
    s0: f64,
    s1: f64,
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
) -> Vec<f64> {
    let len = s1 - s0;
    if len < 8.0 {
        return vec![0.0, len];
    }

    let profile: Vec<Option<f64>> = if let Some(hf) = height {
        let count = len.floor() as usize + 1;
        (0..count)
            .map(|k| {
                let s = (s0 + k as f64).min(s1);
                let p = f.point_at(s);
                let n = f.inward_at(s);
                let mut vals = Vec::with_capacity(3);
                for depth in [5.0, 8.0, 11.0] {
                    if let Some(h) = hf(p + n * depth) {
                        vals.push(h);
                    }
                }
                median(&mut vals)
            })
            .collect()
    } else {
        Vec::new()
    };

    // Precompute jump positions (> 4 m change between adjacent 1 m samples).
    let mut jumps = Vec::new();
    for k in 1..profile.len() {
        if let (Some(a), Some(b)) = (profile[k - 1], profile[k]) {
            if (b - a).abs() > 4.0 {
                jumps.push(k as f64 - 0.5);
            }
        }
    }

    let mut cuts = vec![0.0];
    let mut cur = 0.0;

    while len - cur > 1e-6 {
        let rem = len - cur;
        if rem < 8.0 {
            if cuts.len() >= 2 {
                let prev = cuts[cuts.len() - 2];
                if len - prev <= 24.0 {
                    *cuts.last_mut().unwrap() = len;
                } else {
                    *cuts.last_mut().unwrap() = 0.5 * (prev + len);
                    cuts.push(len);
                }
            } else {
                cuts.push(len);
            }
            break;
        }

        // First height jump between 8 and 18 m from `cur`.
        let hi_search = (cur + 18.0).min(len);
        if let Some(&j) = jumps.iter().find(|&&j| j >= cur + 8.0 && j <= hi_search) {
            cur = j;
            cuts.push(cur);
            continue;
        }

        let probe_k = ((cur + 4.0).min(len)).round() as usize;
        let low_here = profile.get(probe_k).and_then(|&v| v).is_some_and(|h| h < 10.0);
        let probe_p = f.point_at((s0 + cur + 4.0).min(s1));
        let w_seed = point_seed(probe_p, o.seed);
        let mut w = if low_here {
            let idx = ((rng(w_seed, o.seed, 10) * LOW_WIDTHS.len() as f64) as usize).min(LOW_WIDTHS.len() - 1);
            LOW_WIDTHS[idx]
        } else {
            let idx = ((rng(w_seed, o.seed, 10) * NORMAL_WIDTHS.len() as f64) as usize).min(NORMAL_WIDTHS.len() - 1);
            NORMAL_WIDTHS[idx]
        };

        // Avoid straddling a jump that sits just past 18 m by splitting cleanly before it.
        if let Some(&j) = jumps.iter().find(|&&j| j > cur + 18.0 && j < cur + w + 8.0) {
            w = 0.5 * (j - cur);
        }

        if cur + w >= len {
            if rem <= 24.0 {
                cuts.push(len);
            } else {
                cuts.push(cur + rem * 0.5);
                cuts.push(len);
            }
            break;
        }

        cur += w;
        cuts.push(cur);
    }

    cuts
}

/// Steps 5, 6, 7, 9 for a regular front lot.
#[allow(clippy::too_many_arguments)]
fn build_front_lot(
    block: &Block,
    site: &Site,
    placed: &[Placed],
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
    front_chain: &[DVec2],
    p_a: DVec2,
    n_a: DVec2,
    p_b: DVec2,
    n_b: DVec2,
    d_block: f64,
    hit_look: Look,
) -> Option<(Placed, f64, bool)> {
    // Only traverse when the ray reaches an opposite street; a tilted Blind side is clipped instead.
    let traversing = hit_look == Look::Street && d_block < 12.0;
    let role = Role::Front { left: (p_a, n_a), right: (p_b, n_b) };

    if traversing {
        let ta = ray_to_block_inset(p_a, n_a, block).unwrap_or(d_block).min(d_block * 1.5);
        let tb = ray_to_block_inset(p_b, n_b, block).unwrap_or(d_block).min(d_block * 1.5);
        let mut raw = front_chain.to_vec();
        push_unique(&mut raw, p_b + n_b * tb);
        push_unique(&mut raw, p_a + n_a * ta);
        let ring = clip_blind(&raw, block, Some(front_chain))?;
        if valid_contour(&ring, block, site, placed) {
            let area = poly::area(&ring).abs();
            let lot_seed = point_seed(poly::centroid(&ring), o.seed);
            let (floors, h, kind, tower, shops, from) = measure_building(&ring, area, lot_seed, height, o);
            return Some((
                Placed::new(ring, from, role, kind, floors, h, lot_seed, tower, shops),
                0.5 * (ta + tb),
                true,
            ));
        }
        return None;
    }

    // No opposite front stands on a Blind side, so don't halve D against it; clip_blind bounds the lot.
    let cap = if hit_look == Look::Blind {
        f64::MAX
    } else if d_block >= 20.0 {
        d_block * 0.5 - 1.5
    } else {
        d_block * 0.5
    };
    let probe_depth = 16.0_f64.min(cap).max(MIN_DEPTH);
    let mut probe_raw = front_chain.to_vec();
    push_unique(&mut probe_raw, p_b + n_b * probe_depth);
    push_unique(&mut probe_raw, p_a + n_a * probe_depth);
    let probe_ring = clip_blind(&probe_raw, block, Some(front_chain)).unwrap_or(probe_raw);
    let probe_area = poly::area(&probe_ring).abs();
    let probe_seed = point_seed(poly::centroid(&probe_ring), o.seed);
    let (probe_floors, _, _, _, _, _) = measure_building(&probe_ring, probe_area, probe_seed, height, o);

    let desired = if probe_floors >= 4 {
        18.0 + 4.0 * rng(probe_seed, o.seed, 20)
    } else {
        14.0 + 4.0 * rng(probe_seed, o.seed, 20)
    };
    let mut depth = desired.min(cap);

    let mut chosen = None;
    loop {
        let mut raw = front_chain.to_vec();
        push_unique(&mut raw, p_b + n_b * depth);
        push_unique(&mut raw, p_a + n_a * depth);
        if let Some(cand) = clip_blind(&raw, block, Some(front_chain)) {
            if valid_contour(&cand, block, site, placed) {
                chosen = Some((cand, depth));
                break;
            }
        }
        if depth <= MIN_DEPTH + 1e-6 {
            break;
        }
        depth = (depth - 2.0).max(MIN_DEPTH);
    }

    let (ring, final_depth) = chosen?;
    let area = poly::area(&ring).abs();
    let lot_seed = point_seed(poly::centroid(&ring), o.seed);
    let (floors, h, kind, tower, shops, from) = measure_building(&ring, area, lot_seed, height, o);

    Some((
        Placed::new(ring, from, role, kind, floors, h, lot_seed, tower, shops),
        final_depth,
        false,
    ))
}

/// Clip a convex candidate polygon against any `Blind` block edge it actually crosses,
/// 0.001 m inside the block, preserving the street front as the starting edge when given.
fn clip_blind(ring: &[DVec2], block: &Block, front_chain: Option<&[DVec2]>) -> Option<Vec<DVec2>> {
    let mut cur = ring.to_vec();
    let n = block.ring.len();
    for i in 0..n {
        if block.sides[i] != Look::Blind {
            continue;
        }
        let a = block.ring[i];
        let b = block.ring[(i + 1) % n];
        let e = b - a;
        let len = e.length();
        if len < 1e-6 {
            continue;
        }
        let d = e / len;
        let n_in = DVec2::new(-d.y, d.x);
        let n_out = -n_in;
        let c = n_out.dot(a) - BLIND_INSET;

        if !cur.iter().any(|&v| n_out.dot(v) > c + 1e-6) {
            continue;
        }
        let a_in = a + n_in * BLIND_INSET;
        let b_in = b + n_in * BLIND_INSET;
        let crosses = (0..cur.len()).any(|k| {
            let p = cur[k];
            let q = cur[(k + 1) % cur.len()];
            seg_intersects_tol(p, q, a_in, b_in, 0.05)
        });
        if !crosses {
            continue;
        }

        cur = poly::clip_half(&cur, n_out, c);
        cur = dedup_ring(&cur, 0.02);
        if cur.len() < 3 || poly::area(&cur) <= 1.0 {
            return None;
        }
    }

    if let Some(fc) = front_chain {
        let front_idx = (0..cur.len()).position(|k| {
            let p = cur[k];
            let q = cur[(k + 1) % cur.len()];
            let mid = p.lerp(q, 0.5);
            fc.windows(2).any(|w| point_seg_dist(mid, w[0], w[1]) <= 0.15)
        })?;
        if front_idx != 0 {
            cur.rotate_left(front_idx);
        }
    }

    Some(cur)
}

/// Step 6: simple, >= 98% inside the block (and vertices inside), <= 2% overlap with site and placed plots.
fn valid_contour(ring: &[DVec2], block: &Block, site: &Site, placed: &[Placed]) -> bool {
    if ring.len() < 3 || poly::area(ring) <= 1.0 {
        return false;
    }
    if !poly::simple(&[ring.to_vec()]) {
        return false;
    }
    if !ring.iter().all(|&p| block.holds(p)) {
        return false;
    }
    let pts = samples(&[ring.to_vec()], 120);
    let total = pts.len().max(1) as f64;

    let outside = pts.iter().filter(|&&p| !block.holds(p)).count() as f64 / total;
    if outside > MAX_OVERLAP {
        return false;
    }

    let on_site = pts.iter().filter(|&&p| site.taken(p)).count() as f64 / total;
    if on_site > MAX_OVERLAP {
        return false;
    }

    let (lo, hi) = aabb(ring);
    let cand_area = poly::area(ring).abs();
    let mut hit_mask = vec![false; pts.len()];
    let mut total_inter = 0.0;

    for other in placed {
        if other.hi.x < lo.x || other.lo.x > hi.x || other.hi.y < lo.y || other.lo.y > hi.y {
            continue;
        }
        // Check samples in both directions so thin wedges cannot slip between grid points.
        let mut hits_cand = 0usize;
        for (i, &p) in pts.iter().enumerate() {
            if poly::inside(&other.ring, p) {
                hits_cand += 1;
                hit_mask[i] = true;
            }
        }
        if hits_cand as f64 / total > MAX_OVERLAP {
            return false;
        }

        let hits_other = other.samples.iter().filter(|&&p| poly::inside(ring, p)).count();
        if hits_other as f64 / other.samples.len().max(1) as f64 > MAX_OVERLAP {
            return false;
        }

        // Exact intersection area against the smaller of the two contours.
        let inter = intersection_area(ring, &other.ring);
        if inter > 1e-4 {
            if inter / cand_area.min(other.area).max(1.0) > MAX_OVERLAP {
                return false;
            }
            total_inter += inter;
        }
    }

    let overlap_any = hit_mask.iter().filter(|&&h| h).count();
    (overlap_any as f64 / total) <= MAX_OVERLAP && (total_inter / cand_area.max(1.0)) <= MAX_OVERLAP
}

/// Exact overlap area of two counter-clockwise simple polygons (convex fast path, triangulated fallback).
fn intersection_area(a: &[DVec2], b: &[DVec2]) -> f64 {
    if poly::is_convex(a) && poly::is_convex(b) {
        return convex_intersection_area(a, b);
    }
    let tris_of = |r: &[DVec2]| -> Vec<[DVec2; 3]> {
        if poly::is_convex(r) {
            return (1..r.len().saturating_sub(1)).map(|i| [r[0], r[i], r[i + 1]]).collect();
        }
        let Some(t) = poly::triangulate(&[r.to_vec()], DVec2::X, &[]) else {
            return Vec::new();
        };
        t.tris.into_iter().map(|idx| [t.points[idx[0]], t.points[idx[1]], t.points[idx[2]]]).collect()
    };
    let ta = tris_of(a);
    let tb = tris_of(b);
    let mut sum = 0.0;
    for pa in &ta {
        let (alo, ahi) = aabb(pa);
        for pb in &tb {
            let (blo, bhi) = aabb(pb);
            if bhi.x < alo.x || blo.x > ahi.x || bhi.y < alo.y || blo.y > ahi.y {
                continue;
            }
            sum += convex_intersection_area(pa, pb);
        }
    }
    sum
}

/// Exact intersection area of two counter-clockwise convex polygons via half-plane clipping.
fn convex_intersection_area(a: &[DVec2], b: &[DVec2]) -> f64 {
    let mut cur = a.to_vec();
    let m = b.len();
    for i in 0..m {
        let p = b[i];
        let q = b[(i + 1) % m];
        let d = (q - p).normalize_or_zero();
        if d == DVec2::ZERO {
            continue;
        }
        let n_out = DVec2::new(d.y, -d.x);
        cur = poly::clip_half(&cur, n_out, n_out.dot(p));
        if cur.len() < 3 {
            return 0.0;
        }
    }
    poly::area(&cur).abs()
}

fn inside_block_ok(ring: &[DVec2], block: &Block) -> bool {
    if !ring.iter().all(|&p| block.holds(p)) {
        return false;
    }
    let pts = samples(&[ring.to_vec()], 80);
    let outside = pts.iter().filter(|&&p| !block.holds(p)).count() as f64 / pts.len().max(1) as f64;
    outside <= MAX_OVERLAP
}

/// Step 9: heights, storeys, kind, tower and shops.
fn measure_building(
    ring: &[DVec2],
    area: f64,
    lot_seed: u64,
    height: Option<&dyn Fn(DVec2) -> Option<f64>>,
    o: &Options,
) -> (u32, f64, Kind, bool, bool, From) {
    let (floors, from) = if let Some(hf) = height {
        let pts = samples(&[ring.to_vec()], 50);
        let mut vals: Vec<f64> = pts.iter().filter_map(|&p| hf(p)).collect();
        if !vals.is_empty() && vals.len() * 3 >= pts.len() {
            vals.sort_by(|a, b| a.total_cmp(b));
            let idx = ((vals.len() - 1) as f64 * 0.75).round() as usize;
            let h = vals[idx];
            let mut n = if h < 5.2 { 1 } else { (h / 3.05).round().clamp(2.0, 40.0) as u32 };
            if area < 45.0 {
                n = n.min(2);
            }
            (n, From::Seen)
        } else {
            (guessed_floors(lot_seed, o), From::Guessed)
        }
    } else {
        (guessed_floors(lot_seed, o), From::Guessed)
    };

    let roof_h = floors as f64 * 2.95 + 0.1 + 0.35 * rng(lot_seed, o.seed, 41);
    let shops = rng(lot_seed, o.seed, 42) * 100.0 < o.shops as f64;
    let (kind, tower) = if floors >= 4 {
        (Kind::Flats, true)
    } else {
        (if shops { Kind::Shop } else { Kind::House }, false)
    };

    (floors, roof_h, kind, tower, shops, from)
}

fn guessed_floors(lot_seed: u64, o: &Options) -> u32 {
    let lo = o.middle.saturating_sub(2).max(1);
    let hi = (o.middle + 1).max(lo);
    let span = (hi - lo + 1) as f64;
    lo + ((rng(lot_seed, o.seed, 40) * span) as u32).min(hi - lo)
}

/// Step 10: classify each wall of every placed plot and assemble `Laid`.
fn finalize_laid(block: &Block, placed: Vec<Placed>, built: Option<f64>) -> Laid {
    let mut plots = Vec::with_capacity(placed.len());
    let (mut seen, mut guessed, mut yards) = (0, 0, 0);

    for (idx, p) in placed.iter().enumerate() {
        let m = p.ring.len();
        let mut sides = Vec::with_capacity(m);
        for e in 0..m {
            let a = p.ring[e];
            let b = p.ring[(e + 1) % m];
            let side = classify_wall(idx, e, m, a, b, p.role, block, &placed);
            sides.push(side);
        }

        let at = p.ring[0];
        let local: Vec<DVec2> = p.ring.iter().map(|&q| q - at).collect();
        match p.from {
            From::Seen => seen += 1,
            From::Guessed => guessed += 1,
            From::Yard => yards += 1,
        }
        plots.push(Plot {
            at,
            house: House {
                rings: vec![local],
                sides,
                kind: p.kind,
                floors: p.floors,
                height: p.height,
                seed: p.seed,
            },
            tower: p.tower,
            shops: p.shops,
            #[cfg(test)]
            from: p.from,
        });
    }

    Laid { plots, seen, guessed, yards, built }
}

#[allow(clippy::too_many_arguments)]
fn classify_wall(
    idx: usize,
    e: usize,
    m: usize,
    a: DVec2,
    b: DVec2,
    role: Role,
    block: &Block,
    placed: &[Placed],
) -> Side {
    let dir = (b - a).normalize_or_zero();
    let mid = a.lerp(b, 0.5);

    // 1. On a block boundary edge: Front for Street, Party for Blind.
    if let Some(look) = block_edge_look(block, mid, dir) {
        return match look {
            Look::Street => Side::Front,
            Look::Blind => Side::Party,
        };
    }

    // 2. Known lateral edges (matched geometrically so clipping does not break them).
    match role {
        Role::Front { left, right } | Role::Yard { left, right } => {
            if on_lateral(a, b, dir, left, right) {
                return Side::Party;
            }
        }
        Role::Corner | Role::Whole => {}
    }

    // 3. Against a non-yard neighbour.
    let out = DVec2::new(dir.y, -dir.x);
    let probe = mid + out * 0.25;
    for (j, other) in placed.iter().enumerate() {
        if j == idx || other.from == From::Yard {
            continue;
        }
        if probe.x < other.lo.x - 0.1
            || probe.x > other.hi.x + 0.1
            || probe.y < other.lo.y - 0.1
            || probe.y > other.hi.y + 0.1
        {
            continue;
        }
        if poly::inside(&other.ring, probe) {
            return Side::Party;
        }
    }

    // Lateral edges of a corner building (first and last non-street edges) are party walls.
    if matches!(role, Role::Corner) {
        let prev = (e + m - 1) % m;
        let next = (e + 1) % m;
        let prev_street = block_edge_look(
            block,
            placed[idx].ring[prev].lerp(a, 0.5),
            (a - placed[idx].ring[prev]).normalize_or_zero(),
        ) == Some(Look::Street);
        let next_street = block_edge_look(
            block,
            b.lerp(placed[idx].ring[(next + 1) % m], 0.5),
            (placed[idx].ring[(next + 1) % m] - b).normalize_or_zero(),
        ) == Some(Look::Street);
        if prev_street || next_street {
            return Side::Party;
        }
    }

    Side::Back
}

fn block_edge_look(block: &Block, mid: DVec2, dir: DVec2) -> Option<Look> {
    let n = block.ring.len();
    let mut best: Option<(f64, Look)> = None;
    for i in 0..n {
        let p = block.ring[i];
        let q = block.ring[(i + 1) % n];
        let e = q - p;
        let l = e.length();
        if l < 1e-6 {
            continue;
        }
        let ed = e / l;
        if dir.dot(ed) < 0.9 {
            continue;
        }
        let t = (mid - p).dot(ed);
        if t < -0.2 || t > l + 0.2 {
            continue;
        }
        let dist = (mid - (p + ed * t.clamp(0.0, l))).length();
        if dist <= 0.15 && best.is_none_or(|b| dist < b.0) {
            best = Some((dist, block.sides[i]));
        }
    }
    best.map(|b| b.1)
}

fn on_lateral(a: DVec2, b: DVec2, dir: DVec2, left: (DVec2, DVec2), right: (DVec2, DVec2)) -> bool {
    let on_line = |p: DVec2, q: DVec2, org: DVec2, n: DVec2| {
        (p - org).perp_dot(n).abs() < 0.05 && (q - org).perp_dot(n).abs() < 0.05
    };
    (dir.dot(-left.1) > 0.9 && on_line(a, b, left.0, left.1))
        || (dir.dot(right.1) > 0.9 && on_line(a, b, right.0, right.1))
}

fn seg_intersects_tol(p1: DVec2, p2: DVec2, q1: DVec2, q2: DVec2, tol: f64) -> bool {
    let e1 = p2 - p1;
    let e2 = q2 - q1;
    let denom = e1.perp_dot(e2);
    if denom.abs() < 1e-9 {
        return false;
    }
    let t = (q1 - p1).perp_dot(e2) / denom;
    let u = (q1 - p1).perp_dot(e1) / denom;
    let u_pad = tol / e2.length().max(1e-6);
    (-1e-4..=1.0 + 1e-4).contains(&t) && (-u_pad..=1.0 + u_pad).contains(&u)
}

fn point_seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 < 1e-12 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn dedup_ring(pts: &[DVec2], eps: f64) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(pts.len());
    for &p in pts {
        if out.last().is_none_or(|q| q.distance(p) >= eps) {
            out.push(p);
        }
    }
    while out.len() > 1 && out[0].distance(*out.last().unwrap()) < eps {
        out.pop();
    }
    out
}

fn ray_to_block_hit(origin: DVec2, dir: DVec2, block: &Block) -> Option<(f64, Look)> {
    let n = block.ring.len();
    let mut best: Option<(f64, Look)> = None;
    for i in 0..n {
        let a = block.ring[i];
        let b = block.ring[(i + 1) % n];
        let e = b - a;
        let denom = dir.perp_dot(e);
        if denom.abs() < 1e-9 {
            continue;
        }
        let t = (a - origin).perp_dot(e) / denom;
        let u = (a - origin).perp_dot(dir) / denom;
        if t > 0.05 && (-1e-5..=1.0 + 1e-5).contains(&u) && best.is_none_or(|b| t < b.0) {
            best = Some((t, block.sides[i]));
        }
    }
    best
}

fn ray_to_block_inset(origin: DVec2, dir: DVec2, block: &Block) -> Option<f64> {
    let n = block.ring.len();
    let mut best: Option<(f64, usize)> = None;
    for i in 0..n {
        let a = block.ring[i];
        let b = block.ring[(i + 1) % n];
        let e = b - a;
        let denom = dir.perp_dot(e);
        if denom.abs() < 1e-9 {
            continue;
        }
        let t = (a - origin).perp_dot(e) / denom;
        let u = (a - origin).perp_dot(dir) / denom;
        if t > 0.05 && (-1e-5..=1.0 + 1e-5).contains(&u) && best.is_none_or(|b| t < b.0) {
            best = Some((t, i));
        }
    }
    let (t, i) = best?;
    let inset = if block.sides[i] == Look::Street { LINE_INSET } else { BLIND_INSET };
    let e = (block.ring[(i + 1) % n] - block.ring[i]).normalize_or_zero();
    let sin_a = dir.perp_dot(e).abs().max(0.25);
    Some((t - inset / sin_a).max(0.5))
}

fn signed_turn(d1: DVec2, d2: DVec2) -> f64 {
    let a = d1.perp_dot(d2).atan2(d1.dot(d2));
    if a.abs() > std::f64::consts::PI - 1e-9 {
        FRAC_PI_2 * 2.0
    } else {
        a
    }
}

fn point_seed(p: DVec2, seed: u64) -> u64 {
    let x = (p.x * 100.0).round() as i64;
    let y = (p.y * 100.0).round() as i64;
    let mut b = [0u8; 24];
    b[0..8].copy_from_slice(&x.to_le_bytes());
    b[8..16].copy_from_slice(&y.to_le_bytes());
    b[16..24].copy_from_slice(&seed.to_le_bytes());
    fnv(&b)
}

fn rng(lot_seed: u64, opt_seed: u64, salt: u64) -> f64 {
    chance(lot_seed as i64, opt_seed, salt)
}

fn push_unique(v: &mut Vec<DVec2>, p: DVec2) {
    if v.last().is_none_or(|q| q.distance(p) > 1e-4) {
        v.push(p);
    }
}

fn aabb(ring: &[DVec2]) -> (DVec2, DVec2) {
    ring.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(a, b), &p| (a.min(p), b.max(p)))
}

fn median(vals: &mut [f64]) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    Some(if n % 2 == 1 { vals[n / 2] } else { 0.5 * (vals[n / 2 - 1] + vals[n / 2]) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::time::Instant;

    fn rect_block(w: f64, h: f64) -> Block {
        Block {
            ring: vec![DVec2::new(0.0, 0.0), DVec2::new(w, 0.0), DVec2::new(w, h), DVec2::new(0.0, h)],
            sides: vec![Look::Street; 4],
        }
    }

    fn overlap_share(a: &[DVec2], b: &[DVec2]) -> f64 {
        let sa = samples(&[a.to_vec()], 120);
        let hits_a = sa.iter().filter(|&&p| poly::inside(b, p)).count() as f64 / sa.len().max(1) as f64;
        let sb = samples(&[b.to_vec()], 120);
        let hits_b = sb.iter().filter(|&&p| poly::inside(a, p)).count() as f64 / sb.len().max(1) as f64;
        hits_a.max(hits_b)
    }

    fn dist_to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
        let ab = b - a;
        let l2 = ab.length_squared();
        if l2 < 1e-12 {
            return p.distance(a);
        }
        let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
        p.distance(a + ab * t)
    }

    #[test]
    fn square_100_covers_every_street() {
        let block = rect_block(100.0, 100.0);
        let site = Site::default();
        let o = Options { heights: false, ..Default::default() };
        let t0 = Instant::now();
        let laid = lay_out(&block, &site, None, &o);
        println!("100x100 lay_out took {:?}", t0.elapsed());

        let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();
        let n = block.ring.len();
        for i in 0..n {
            let a = block.ring[i];
            let b = block.ring[(i + 1) % n];
            let d = (b - a).normalize();
            let inward = DVec2::new(-d.y, d.x);
            let len = a.distance(b);
            let mut s = 1.0;
            while s <= len - 1.0 {
                let p = a + d * s + inward * 0.5;
                let hit = rings.iter().any(|r| poly::inside(r, p));
                assert!(hit, "gap on street {i} at s={s} ({p:?})");
                s += 0.7;
            }
        }
    }

    #[test]
    fn square_100_no_overlaps() {
        let block = rect_block(100.0, 100.0);
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();
        for i in 0..rings.len() {
            for j in (i + 1)..rings.len() {
                let ov = overlap_share(&rings[i], &rings[j]);
                assert!(ov <= 0.02 + 1e-6, "plots {i} and {j} overlap by {ov:.3}");
            }
        }
    }

    #[test]
    fn rotated_square_fronts_align() {
        let rot = DVec2::from_angle(30.0_f64.to_radians());
        let base = rect_block(100.0, 100.0);
        let block = Block {
            ring: base.ring.into_iter().map(|p| rot.rotate(p)).collect(),
            sides: base.sides,
        };
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        let bn = block.ring.len();
        let mut front_count = 0;

        for plot in &laid.plots {
            let r = plot.ring();
            let m = r.len();
            for e in 0..m {
                if plot.house.sides[e] != Side::Front {
                    continue;
                }
                front_count += 1;
                let a = r[e];
                let b = r[(e + 1) % m];
                let mid = a.lerp(b, 0.5);
                let dir = (b - a).normalize();
                let mut best_dist = f64::MAX;
                let mut best_deg = f64::MAX;
                for k in 0..bn {
                    let ba = block.ring[k];
                    let bb = block.ring[(k + 1) % bn];
                    let d = dist_to_segment(mid, ba, bb);
                    if d < best_dist {
                        best_dist = d;
                        let bd = (bb - ba).normalize();
                        best_deg = dir.dot(bd).abs().clamp(0.0, 1.0).acos().to_degrees();
                    }
                }
                assert!(best_dist <= 0.03, "Front edge at dist {best_dist}");
                assert!(best_deg <= 1.0, "Front edge off by {best_deg} deg");
            }
        }
        assert!(front_count >= 20, "expected front edges, got {front_count}");
    }

    #[test]
    fn corners_sharp_chamfer_and_arc() {
        let o = Options { heights: false, ..Default::default() };

        // Sharp corners: 4 plots with 2 Front walls.
        let sq = rect_block(100.0, 100.0);
        let laid = lay_out(&sq, &Site::default(), None, &o);
        let two_fronts = laid
            .plots
            .iter()
            .filter(|p| p.house.sides.iter().filter(|&&s| s == Side::Front).count() == 2)
            .count();
        assert_eq!(two_fronts, 4, "sharp corners");

        // Chamfered corners: 4 m cut off each corner -> corner plots have 3 Front walls (2 streets + chamfer).
        let c = 4.0;
        let chamfer = Block {
            ring: vec![
                DVec2::new(c, 0.0),
                DVec2::new(100.0 - c, 0.0),
                DVec2::new(100.0, c),
                DVec2::new(100.0, 100.0 - c),
                DVec2::new(100.0 - c, 100.0),
                DVec2::new(c, 100.0),
                DVec2::new(0.0, 100.0 - c),
                DVec2::new(0.0, c),
            ],
            sides: vec![Look::Street; 8],
        };
        let laid_c = lay_out(&chamfer, &Site::default(), None, &o);
        let chamfer_corners = laid_c
            .plots
            .iter()
            .filter(|p| p.house.sides.iter().filter(|&&s| s == Side::Front).count() == 3)
            .count();
        assert_eq!(chamfer_corners, 4, "chamfer corners");

        // Rounded (arc) corners: radius 8 m, 4 segments per corner -> corner plots have 6 Front walls.
        let r = 8.0;
        let mut ring = Vec::new();
        let centers = [
            (DVec2::new(100.0 - r, r), -FRAC_PI_2, 0.0),
            (DVec2::new(100.0 - r, 100.0 - r), 0.0, FRAC_PI_2),
            (DVec2::new(r, 100.0 - r), FRAC_PI_2, std::f64::consts::PI),
            (DVec2::new(r, r), std::f64::consts::PI, 3.0 * FRAC_PI_2),
        ];
        for (ctr, a0, a1) in centers {
            for k in 0..=4 {
                let ang = a0 + (a1 - a0) * (k as f64 / 4.0);
                ring.push(ctr + DVec2::from_angle(ang) * r);
            }
        }
        let arc = Block { sides: vec![Look::Street; ring.len()], ring };
        let laid_a = lay_out(&arc, &Site::default(), None, &o);
        let arc_corners = laid_a
            .plots
            .iter()
            .filter(|p| p.house.sides.iter().filter(|&&s| s == Side::Front).count() >= 5)
            .count();
        assert_eq!(arc_corners, 4, "arc corners");
    }

    #[test]
    fn guessed_floors_around_middle() {
        let block = rect_block(100.0, 100.0);
        let o = Options { middle: 12, heights: false, ..Default::default() };
        let laid = lay_out(&block, &Site::default(), None, &o);
        assert!(laid.guessed > 0 && laid.seen == 0 && laid.built.is_none());
        let mut distinct = HashSet::new();
        for p in laid.plots.iter().filter(|p| p.from == From::Guessed) {
            assert!((10..=13).contains(&p.house.floors), "floors={}", p.house.floors);
            distinct.insert(p.house.floors);
        }
        assert!(distinct.len() > 1, "expected multiple floor counts: {distinct:?}");
    }

    #[test]
    fn constant_height_30_gives_10_floors() {
        let block = rect_block(100.0, 100.0);
        let h = |_: DVec2| Some(30.0);
        let laid = lay_out(&block, &Site::default(), Some(&h), &Options::default());
        assert_eq!(laid.guessed, 0);
        assert!(laid.seen > 0);
        for p in laid.plots.iter().filter(|p| p.from != From::Yard) {
            assert_eq!(p.from, From::Seen);
            assert_eq!(p.house.floors, 10);
        }
    }

    #[test]
    fn height_jump_splits_houses_and_towers() {
        let block = rect_block(100.0, 100.0);
        let h = |p: DVec2| Some(if p.x < 50.0 { 4.0 } else { 36.0 });
        let laid = lay_out(&block, &Site::default(), Some(&h), &Options::default());

        // Bottom front plots (y close to 0, excluding corners that touch x=0 or x=100).
        let mut bottom_xs = Vec::new();
        for p in laid.plots.iter().filter(|p| p.from != From::Yard) {
            let r = p.ring();
            let c = poly::centroid(&r);
            let on_bottom = r.iter().any(|q| q.y < 0.2);
            if !on_bottom {
                continue;
            }
            for q in &r {
                if q.y < 0.2 {
                    bottom_xs.push(q.x);
                }
            }
            if c.x < 48.0 {
                assert!(!p.tower, "expected house on low side, got tower at x={}", c.x);
            } else if c.x > 52.0 {
                assert!(p.tower, "expected tower on high side, got house at x={}", c.x);
            }
        }
        let near_jump = bottom_xs.iter().any(|&x| (x - 50.0).abs() <= 2.0);
        assert!(near_jump, "no cut within 2 m of x=50: {bottom_xs:?}");
    }

    #[test]
    fn built_share_quarter() {
        let block = rect_block(100.0, 100.0);
        let h = |p: DVec2| (p.x < 50.0 && p.y < 50.0).then_some(20.0);
        let laid = lay_out(&block, &Site::default(), Some(&h), &Options::default());
        let b = laid.built.expect("built share");
        assert!((0.2..=0.3).contains(&b), "built={b}");
    }

    #[test]
    fn manual_building_is_respected() {
        let block = rect_block(100.0, 100.0);
        let mut site = Site::default();
        let manual = vec![vec![
            DVec2::new(40.0, 0.0),
            DVec2::new(55.0, 0.0),
            DVec2::new(55.0, 15.0),
            DVec2::new(40.0, 15.0),
        ]];
        site.add_building(&manual);
        let laid = lay_out(&block, &site, None, &Options { heights: false, ..Default::default() });
        let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();

        for (i, r) in rings.iter().enumerate() {
            let ov = overlap_share(r, &manual[0]);
            assert!(ov <= 0.02 + 1e-6, "plot {i} overlaps manual building by {ov:.3}");
        }

        // Rest of the bottom front (outside x in 39..56) is covered.
        let mut s = 1.0;
        while s <= 99.0 {
            if !(39.0..=56.0).contains(&s) {
                let p = DVec2::new(s, 0.5);
                assert!(rings.iter().any(|r| poly::inside(r, p)), "gap at x={s}");
            }
            s += 1.0;
        }
    }

    #[test]
    fn courtyard_free_and_yards_off_street() {
        let block = rect_block(100.0, 100.0);
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        assert!(laid.yards > 0, "expected backyard sheds");
        let center = DVec2::new(50.0, 50.0);
        for p in &laid.plots {
            let r = p.ring();
            assert!(!poly::inside(&r, center), "center covered by {:?}", p.from);
            if p.from == From::Yard {
                assert!(!p.house.sides.contains(&Side::Front), "yard has Front side");
                for q in &r {
                    assert!(q.x > 5.0 && q.x < 95.0 && q.y > 5.0 && q.y < 95.0, "yard touches street: {q:?}");
                }
            }
        }
    }

    #[test]
    fn narrow_block_traverses() {
        let block = rect_block(100.0, 10.0);
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        assert!(!laid.plots.is_empty());
        let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();
        let traversing = laid
            .plots
            .iter()
            .filter(|p| p.house.sides.iter().filter(|&&s| s == Side::Front).count() >= 2)
            .count();
        assert!(traversing >= 4, "expected traversing buildings, got {traversing}");
        for i in 0..rings.len() {
            for j in (i + 1)..rings.len() {
                let ov = overlap_share(&rings[i], &rings[j]);
                assert!(ov <= 0.02 + 1e-6, "narrow plots {i} and {j} overlap by {ov:.3}");
            }
        }
    }

    #[test]
    fn triangular_block_clean() {
        let h = 80.0 * 3.0_f64.sqrt() * 0.5;
        let block = Block {
            ring: vec![DVec2::new(0.0, 0.0), DVec2::new(80.0, 0.0), DVec2::new(40.0, h)],
            sides: vec![Look::Street; 3],
        };
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        assert!(laid.plots.len() >= 6);
        let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();
        for (i, r) in rings.iter().enumerate() {
            for &q in r {
                assert!(block.holds(q), "triangle plot {i} vertex {q:?} outside block");
            }
        }
        for i in 0..rings.len() {
            for j in (i + 1)..rings.len() {
                let ov = overlap_share(&rings[i], &rings[j]);
                assert!(ov <= 0.02 + 1e-6, "triangle plots {i} and {j} overlap by {ov:.3}");
            }
        }
    }

    #[test]
    fn blind_side_has_no_front() {
        let mut block = rect_block(100.0, 100.0);
        block.sides[1] = Look::Blind; // east side x=100
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        for p in &laid.plots {
            let r = p.ring();
            let m = r.len();
            for e in 0..m {
                let mid = r[e].lerp(r[(e + 1) % m], 0.5);
                if (mid.x - 100.0).abs() < 0.2 {
                    assert_ne!(p.house.sides[e], Side::Front, "Front wall on Blind side");
                }
            }
        }
    }

    #[test]
    fn small_block_single_building() {
        let block = rect_block(20.0, 25.0);
        let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
        assert_eq!(laid.plots.len(), 1);
        assert_eq!(laid.plots[0].house.sides, vec![Side::Front; 4]);
    }

    #[test]
    fn deterministic_and_seed_varies() {
        let block = rect_block(100.0, 100.0);
        let o1 = Options { heights: false, seed: 1, ..Default::default() };
        let o2 = Options { heights: false, seed: 2, ..Default::default() };
        let a = lay_out(&block, &Site::default(), None, &o1);
        let b = lay_out(&block, &Site::default(), None, &o1);
        let c = lay_out(&block, &Site::default(), None, &o2);

        assert_eq!(a.plots.len(), b.plots.len());
        for (pa, pb) in a.plots.iter().zip(&b.plots) {
            assert_eq!(pa.at, pb.at);
            assert_eq!(pa.house.rings, pb.house.rings);
            assert_eq!(pa.house.floors, pb.house.floors);
            assert_eq!(pa.house.seed, pb.house.seed);
        }

        let same = a.plots.len() == c.plots.len()
            && a.plots.iter().zip(&c.plots).all(|(pa, pc)| pa.at == pc.at && pa.house.floors == pc.house.floors);
        assert!(!same, "different seed produced identical layout");
    }

    #[test]
    fn tilted_blind_sides_clipped_cleanly() {
        for deg in [89.0_f64, 75.0, 60.0] {
            let h = 100.0;
            let top_x = 100.0 - h / deg.to_radians().tan();
            let block = Block {
                ring: vec![
                    DVec2::new(0.0, 0.0),
                    DVec2::new(100.0, 0.0),
                    DVec2::new(top_x, h),
                    DVec2::new(0.0, h),
                ],
                sides: vec![Look::Street, Look::Blind, Look::Street, Look::Street],
            };
            let laid = lay_out(&block, &Site::default(), None, &Options { heights: false, ..Default::default() });
            let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();

            // Street at y=0 covered at 0.5 m depth all the way to 1 m from the Blind edge.
            let blind_a = block.ring[1];
            let blind_b = block.ring[2];
            let mut x = 1.0;
            while x <= 99.0 {
                let p = DVec2::new(x, 0.5);
                if dist_to_segment(p, blind_a, blind_b) >= 1.0 {
                    assert!(
                        rings.iter().any(|r| poly::inside(r, p)),
                        "angle {deg}: gap on bottom street at x={x}"
                    );
                }
                x += 0.7;
            }

            // Every vertex inside the block, no overlaps, and walls on the Blind side are Party.
            let mut blind_party = 0;
            for (i, p) in laid.plots.iter().enumerate() {
                let r = &rings[i];
                for &q in r {
                    assert!(block.holds(q), "angle {deg}: plot {i} vertex {q:?} outside block");
                }
                let m = r.len();
                for e in 0..m {
                    let mid = r[e].lerp(r[(e + 1) % m], 0.5);
                    if dist_to_segment(mid, blind_a, blind_b) < 0.15 {
                        assert_eq!(p.house.sides[e], Side::Party, "angle {deg}: wall on Blind is not Party");
                        blind_party += 1;
                    }
                }
            }
            assert!(blind_party > 0, "angle {deg}: expected at least one Party wall on Blind side");

            for i in 0..rings.len() {
                for j in (i + 1)..rings.len() {
                    let ov = overlap_share(&rings[i], &rings[j]);
                    assert!(ov <= 0.02 + 1e-6, "angle {deg}: plots {i} and {j} overlap by {ov:.3}");
                }
            }
        }
    }

    #[test]
    fn short_fronts_between_corners_have_no_gaps() {
        for short in [20.0_f64, 28.0, 30.0, 33.0, 36.0] {
            let block = rect_block(100.0, short);
            for seed in 1..=5 {
                let o = Options { heights: false, seed, ..Default::default() };
                let laid = lay_out(&block, &Site::default(), None, &o);
                let rings: Vec<Vec<DVec2>> = laid.plots.iter().map(Plot::ring).collect();

                // Both short fronts (east x=100, west x=0) covered at 0.5 m depth.
                for &x in &[99.5, 0.5] {
                    let mut y = 1.0;
                    while y <= short - 1.0 {
                        let p = DVec2::new(x, y);
                        assert!(
                            rings.iter().any(|r| poly::inside(r, p)),
                            "short={short} seed={seed}: gap at ({x}, {y})"
                        );
                        y += 0.7;
                    }
                }

                for i in 0..rings.len() {
                    for j in (i + 1)..rings.len() {
                        let ov = overlap_share(&rings[i], &rings[j]);
                        assert!(
                            ov <= 0.02 + 1e-6,
                            "short={short} seed={seed}: plots {i} and {j} overlap by {ov:.3}"
                        );
                    }
                }
            }
        }
    }
}
