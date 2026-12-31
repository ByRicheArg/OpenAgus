//! What is drawn in white over the map while a road is drawn, after the way Cities: Skylines II
//! shows it: the corners a curve is made by with dashed legs between them and how long each is,
//! the angle at every corner and to the roads it starts from or comes to, how long and steep the
//! whole is, the ground it takes, and other roads' lines run on past their ends, which the
//! cursor holds to when it is near.

use crate::render::OverlayPoint;
use super::*;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const SOFT: [f32; 4] = [1.0, 1.0, 1.0, 0.75];
const BLUE: [f32; 4] = [0.12, 0.52, 0.86, 0.55];
const EDGE: [f32; 4] = [0.45, 0.80, 1.0, 0.95];

/// How far off an end of a road its line is still held to (m).
const LINES_REACH: f64 = 220.0;
/// How near the cursor has to come to such a line (a share of how far away the camera is; m).
const HOLD: f64 = 0.008;

/// A road's line run on past its end, or square to it there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Run {
    pub from: DVec2,
    pub dir: DVec2,
    /// Square to the road: it goes to both sides.
    pub square: bool,
}

impl Run {
    /// Where along it a place is, and how far off it.
    fn at(&self, p: DVec2) -> (f64, f64) {
        let d = p - self.from;
        (d.dot(self.dir), d.perp_dot(self.dir).abs())
    }

    fn reaches(&self, along: f64) -> bool {
        (self.square || along > 2.0) && (2.0..LINES_REACH).contains(&along.abs())
    }
}

/// The angle between two ways out of a place (degrees, `sweep` clockwise from `from`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Angle {
    pub at: DVec3,
    pub from: f64,
    pub sweep: f64,
    /// The most room there is for its arc (m).
    pub room: f64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Guides {
    /// The places clicked, or to be: the start, the corners, the end.
    pub dots: Vec<DVec3>,
    /// From one to the next, dashed.
    pub legs: Vec<(DVec3, DVec3)>,
    /// The roads met at the start or the end: from there along each (its way).
    pub met: Vec<(DVec3, f64)>,
    pub angles: Vec<Angle>,
    /// The lines the cursor is held to now: from the road's end to it.
    pub runs: Vec<(DVec2, DVec2)>,
    /// The whole road: its middle, its length, its rise in per cent (None: it follows the ground).
    pub whole: Option<(DVec3, f64, f64)>,
    /// The road along its middle, and half its width.
    pub road: (Vec<DVec3>, f64),
}

/// What a label in the view says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Says {
    Metres(f64),
    Degrees(f64),
    Slope(f64),
}

/// The corners a road is drawn by: where the lines it leaves and comes to meet, bend by bend.
pub(crate) fn corners(segs: &[Seg]) -> Vec<DVec2> {
    let Some(first) = segs.first() else { return Vec::new() };
    let mut out = vec![first.start];
    for s in segs.iter().filter(|s| s.radius != 0.0) {
        // (a bend of more than a third of a turn has its corner far away: taken in parts)
        let turn = (s.length / s.radius).abs();
        let n = (turn / 2.1).ceil().max(1.0);
        let part = turn / n;
        for i in 0..n as usize {
            let at = s.length * i as f64 / n;
            out.push(s.point(at) + roads::dir(s.curve().heading_at(at)) * s.radius.abs() * (part * 0.5).tan());
        }
    }
    out.push(segs[segs.len() - 1].end());
    // (one on the line between its neighbours is no corner)
    let mut i = 1;
    while i + 1 < out.len() {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        let flat = (b - a).length() < 1.0 || (c - b).length() < 1.0 || roads::signed_deg(roads::heading_of(c - b) - roads::heading_of(b - a)).abs() < 1.0;
        if flat { out.remove(i); } else { i += 1 }
    }
    out
}

/// The angles from a new way to the nearest of those there, on either side of it.
pub(crate) fn angles_to(at: DVec3, new: f64, there: &[f64], room: f64) -> Vec<Angle> {
    let near = |side: f64| there.iter().map(|h| roads::norm_deg((h - new) * side)).filter(|a| *a > 0.5 && *a < 359.5).min_by(f64::total_cmp);
    let (cw, ccw) = (near(1.0), near(-1.0));
    let mut out = Vec::new();
    if let Some(a) = cw.filter(|a| *a <= 180.5) { out.push(Angle { at, from: new, sweep: a, room }) }
    // (straight on from one road: the same half turn from both sides)
    if let Some(a) = ccw.filter(|a| *a <= 180.5 && !(*a > 179.0 && cw.is_some_and(|c| c > 179.0))) { out.push(Angle { at, from: roads::norm_deg(new - a), sweep: a, room }) }
    out
}

impl Editor {
    /// The lines of the roads' ends near the cursor (`lines_near`).
    pub(super) fn find_lines(&mut self, assets: &mut Assets) {
        self.lines_near.clear();
        if !self.snap_lines || self.ctrl_held || self.drawing_paths() || !self.joins(assets) || self.drawing_track(assets) || matches!(self.drawing_mode(), RoadMode::Replace) {
            return;
        }
        let (Some(c), Some(doc)) = (self.cursor.map(|c| c.truncate()), self.doc.as_ref()) else { return };
        let mine = self.road_start.and_then(|s| s.0.spline).map(|s| s.1);
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            if !roads::tile_near(org, tile_size(), c, LINES_REACH) { continue }
            for s in t.tile.splines.iter().filter(|s| !s.deleted && (s.prev_id == 0 || s.next_id == 0) && Some(s.id) != mine) {
                if !roads::can_reach(org + DVec2::new(s.pos[0], s.pos[1]), s.length, c, LINES_REACH) { continue }
                if !assets.spline(&s.file).is_some_and(|m| m.joinable()) { continue }
                let curve = omsi_geometry::SplineCurve::from_map(s, org);
                let ends = [(s.prev_id == 0, curve.point_at(0.0).truncate(), roads::norm_deg(s.heading + 180.0)), (s.next_id == 0, curve.end_point().truncate(), curve.heading_at(s.length))];
                for (free, p, h) in ends {
                    if !free { continue }
                    for run in [Run { from: p, dir: roads::dir(h), square: false }, Run { from: p, dir: roads::right(h), square: true }] {
                        let (along, off) = run.at(c);
                        if run.reaches(along) && off < 12.0 { self.lines_near.push(run) }
                    }
                }
            }
        }
        // (the nearest to the cursor first, and of those that lie on one another the one that
        // starts nearest)
        self.lines_near.sort_by(|a, b| ((a.at(c).1 * 4.0).round(), a.at(c).0.abs()).partial_cmp(&((b.at(c).1 * 4.0).round(), b.at(c).0.abs())).unwrap_or(std::cmp::Ordering::Equal));
        self.lines_near.truncate(24);
    }

    fn hold(&self) -> f64 {
        (self.view_distance.get() * HOLD).clamp(0.8, 5.0)
    }

    /// A place held to the lines near it: to one, or to where two cross.
    pub(super) fn on_lines(&self, p: DVec2) -> DVec2 {
        let hold = self.hold();
        let near = |q: DVec2| move |r: &&Run| { let (along, off) = r.at(q); r.reaches(along) && off <= hold };
        let Some(first) = self.lines_near.iter().filter(near(p)).min_by(|a, b| a.at(p).1.total_cmp(&b.at(p).1)) else { return p };
        let on = first.from + first.dir * first.at(p).0;
        for r in self.lines_near.iter().filter(near(p)) {
            let across = first.dir.perp_dot(r.dir);
            if across.abs() < 0.3 { continue }
            let q = first.from + first.dir * ((r.from - first.from).perp_dot(r.dir) / across);
            if (q - p).length() <= hold * 1.8 { return q }
        }
        on
    }

    /// A place along a way that has to be kept (`from`, `dir`): where one of the lines crosses it
    /// near there.
    pub(super) fn on_lines_along(&self, from: DVec2, dir: DVec2, p: DVec2) -> DVec2 {
        let hold = self.hold() * 1.5;
        self.lines_near
            .iter()
            .filter_map(|r| {
                let across = dir.perp_dot(r.dir);
                if across.abs() < 0.3 { return None }
                let t = (r.from - from).perp_dot(r.dir) / across;
                let q = from + dir * t;
                (t > 1.0 && r.reaches(r.at(q).0) && (q - p).length() <= hold).then_some(q)
            })
            .min_by(|a, b| (*a - p).length().total_cmp(&(*b - p).length()))
            .unwrap_or(p)
    }

    /// The ways the roads go that meet where the road being drawn starts or ends.
    fn met_at(&self, assets: &mut Assets, a: Option<&Anchor>, plate: Option<(i64, DVec3, f64)>) -> Vec<f64> {
        if let Some((id, _, _)) = plate {
            let arms = self.arms_of_plate(assets, id);
            let Some(doc) = self.doc.as_ref() else { return Vec::new() };
            return arms.iter().filter_map(|a| {
                let s = doc.spline(a.key, a.id)?;
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(a.key));
                Some(if a.at_end { roads::norm_deg(c.heading_at(s.length) + 180.0) } else { roads::norm_deg(s.heading) })
            }).collect();
        }
        let Some(a) = a else { return Vec::new() };
        if let Some(h) = a.mid.and_then(|m| self.heading_in(m)) {
            return vec![roads::norm_deg(h), roads::norm_deg(h + 180.0)];
        }
        // (its end's way is the one that goes on from it)
        if a.spline.is_some() { vec![roads::norm_deg(a.heading + 180.0)] } else { Vec::new() }
    }

    /// The guides for the road as it is planned now.
    pub(super) fn plan_guides(&mut self, assets: &mut Assets) {
        self.guides = Guides::default();
        let drawing = self.acts_as() == Tool::Roads && self.cursor.is_some();
        let other = self.multi.on || self.bus_pocket || self.fork_tool || self.roundabout || self.insert_crossing.on || self.level.on || self.stops.on || self.busway.on || self.poles.on || self.flows.on || self.boulevard.on || self.street.on;
        if !self.draw_guides || !drawing || other { return }
        let (Some(c), Some(doc)) = (self.cursor, self.doc.as_ref()) else { return };
        let on_ground = |p: DVec2| p.extend(doc.ground(p));
        let mut g = Guides::default();
        let held = |p: DVec2, near: &[Run]| -> Vec<(DVec2, DVec2)> {
            let mut out: Vec<(DVec2, DVec2)> = Vec::new();
            for r in near.iter().filter(|r| { let (along, off) = r.at(p); r.reaches(along) && off < 0.03 }) {
                // (two that lie on one another are one)
                if !out.iter().any(|o| (o.1 - o.0).normalize_or_zero().dot((p - r.from).normalize_or_zero()) > 0.999) && out.len() < 2 { out.push((r.from, p)) }
            }
            out
        };
        // a grid of blocks: its two sides
        if self.drawing_mode() == RoadMode::Grid {
            let at = self.on_lines(self.snap_point(c.truncate()));
            let Some((along, across)) = self.grid_plan() else {
                if self.grid_pts.is_empty() { g.runs = held(at, &self.lines_near) }
                self.guides = g;
                return;
            };
            let a = along[0].start;
            let sides: Vec<DVec2> = [along.first().map(|s| s.end()), across.last().map(|s| s.end()), across.first().map(|s| s.end())].into_iter().flatten().collect();
            g.dots.push(on_ground(a));
            g.dots.extend(sides.iter().map(|p| on_ground(*p)));
            let b = sides[0];
            g.legs.push((on_ground(a), on_ground(b)));
            if let Some(far) = across.first().map(|s| s.end()) {
                g.legs.push((on_ground(a), on_ground(far)));
                let (h, k) = (roads::heading_of(b - a), roads::heading_of(far - a));
                let right = roads::norm_deg(k - h) < 180.0;
                g.angles.push(Angle { at: on_ground(a), from: if right { h } else { k }, sweep: 90.0, room: (b - a).length().min((far - a).length()) });
            }
            self.guides = g;
            return;
        }
        // not begun: the place a click starts at, on a road or on another's line
        let Some((start, _)) = self.road_start else {
            if let Some(a) = self.road_snap {
                g.dots.push(a.pos);
                let met = self.met_at(assets, Some(&a), None);
                g.met.extend(met.into_iter().map(|h| (a.pos, h)));
            } else if self.plate_hint.is_none() {
                let p = self.on_lines(self.snap_point(c.truncate()));
                g.runs = held(p, &self.lines_near);
            }
            self.guides = g;
            return;
        };
        let Some((segs, z0, z1, end)) = self.road_plan.clone() else { self.guides = g; return };
        let total = roads::total_length(&segs);
        if total < 0.5 { return }
        let pts = if self.bends_left() > 0 {
            // (a corner still to be clicked: through those there are, to the cursor)
            let mut p = vec![segs[0].start];
            p.extend(&self.road_bends);
            p.push(segs[segs.len() - 1].end());
            p
        } else {
            corners(&segs)
        };
        // (over the ground: the legs climb with the road)
        let raised = self.raised || (z1 - z0).abs() > 0.01 && self.holds();
        let lengths: Vec<f64> = pts.windows(2).map(|w| (w[1] - w[0]).length()).collect();
        let all: f64 = lengths.iter().sum::<f64>().max(0.1);
        let mut gone = 0.0;
        for (i, p) in pts.iter().enumerate() {
            let z = if raised { z0 + (z1 - z0) * gone / all } else { doc.ground(*p) };
            g.dots.push(p.extend(z));
            gone += lengths.get(i).copied().unwrap_or(0.0);
        }
        for w in g.dots.windows(2) { g.legs.push((w[0], w[1])) }
        for i in 1..g.dots.len().saturating_sub(1) {
            let (back, on) = (roads::heading_of(pts[i - 1] - pts[i]), roads::heading_of(pts[i + 1] - pts[i]));
            let cw = roads::norm_deg(on - back);
            g.angles.push(Angle { at: g.dots[i], from: if cw <= 180.0 { back } else { on }, sweep: cw.min(360.0 - cw), room: lengths[i - 1].min(lengths[i]) });
        }
        let n = 1 + (total / 4.0).ceil() as usize;
        let mut line = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let mut at = total * i as f64 / n as f64;
            let t = at / total;
            let s = segs.iter().find(|s| { let on = at <= s.length + 1e-6; if !on { at -= s.length } on }).unwrap_or(&segs[segs.len() - 1]);
            let p = s.point(at.min(s.length));
            line.push(p.extend(if raised { z0 + (z1 - z0) * t } else { doc.ground(p) }));
        }
        let rise = (line[n].z - line[0].z) / total * 100.0;
        g.whole = Some((line[n / 2], total, rise));
        let last = pts[pts.len() - 1];
        if self.road_snap.is_none() && self.road_plate_end.is_none() { g.runs = held(last, &self.lines_near) }
        // the roads it starts from and comes to
        let (out, back) = (roads::heading_of(pts[1] - pts[0]), roads::heading_of(pts[pts.len() - 2] - last));
        let (at, to) = (g.dots[0], g.dots[g.dots.len() - 1]);
        let met = self.met_at(assets, Some(&start), self.road_plate_start);
        g.angles.extend(angles_to(at, out, &met, lengths[0]));
        g.met.extend(met.into_iter().map(|h| (at, h)));
        let met = self.met_at(assets, end.as_ref().or(self.road_snap.as_ref()), self.road_plate_end);
        g.angles.extend(angles_to(to, back, &met, lengths[lengths.len() - 1]));
        g.met.extend(met.into_iter().map(|h| (to, h)));
        let half = self.road_type.as_deref().and_then(|r| assets.spline(r)).map_or(4.0, |m| m.half_width as f64);
        g.road = (line, half);
        self.guides = g;
    }

    /// Whether the guides mark the places of the road being drawn (the plain marks are left out).
    pub(super) fn guides_shown(&self) -> bool {
        !self.guides.dots.is_empty()
    }

    /// The guides over the map, as large as they are to be seen from where the camera is.
    pub(super) fn guide_shapes(&self, x: &mut FrameExtras, cam: &crate::camera::Camera) {
        let Some(doc) = self.doc.as_ref() else { return };
        let g = &self.guides;
        // (a point of the view, in metres where the camera looks)
        let u = (cam.distance * 0.0013).clamp(0.02, 3.0);
        let lift = |p: DVec2, z: Option<f64>| p.extend(z.unwrap_or_else(|| doc.ground(p)) + 0.35);
        let quad = |out: &mut Vec<OverlayPoint>, a: DVec3, b: DVec3, half: f64, color: [f32; 4]| {
            let d = (b - a).truncate().normalize_or_zero();
            let s = DVec3::new(d.y, -d.x, 0.0) * half;
            let v = |pos: DVec3| OverlayPoint { pos, color };
            out.extend([v(a - s), v(a + s), v(b + s), v(a - s), v(b + s), v(b - s)]);
        };
        // the ground it takes: a band on either side of a road that lies on it, all under one
        // that passes over; its edges lighter
        let (line, half) = &g.road;
        if line.len() > 1 {
            let edge = |i: usize, out: f64| {
                let (a, b) = (line[i.saturating_sub(1)].truncate(), line[(i + 1).min(line.len() - 1)].truncate());
                let d = (b - a).normalize_or_zero();
                let p = line[i].truncate() + DVec2::new(d.y, -d.x) * out;
                p.extend(doc.ground(p) + 0.06)
            };
            for i in 0..line.len() - 1 {
                let v = |pos: DVec3| OverlayPoint { pos, color: BLUE };
                let over = (0..2).any(|k| (line[i + k].z - doc.ground(line[i + k].truncate())).abs() > 0.5);
                let (inner, outer) = (*half - 0.1, *half + 2.2);
                let bands = if over { vec![(-outer, outer)] } else { vec![(-outer, -inner), (inner, outer)] };
                for (l, r) in bands {
                    let (l0, l1, r0, r1) = (edge(i, l), edge(i + 1, l), edge(i, r), edge(i + 1, r));
                    x.underlay.extend([v(l0), v(r0), v(r1), v(l0), v(r1), v(l1)]);
                }
                for out in [-outer, outer] { quad(&mut x.underlay, edge(i, out) + DVec3::Z * 0.05, edge(i + 1, out) + DVec3::Z * 0.05, (u * 0.9).max(0.06), EDGE) }
            }
        }
        let steps = |out: &mut Vec<OverlayPoint>, a: DVec3, b: DVec3, on: f64, off: f64, half: f64, color: [f32; 4], ground: bool| {
            let len = (b - a).truncate().length();
            if len < 0.05 { return }
            let n = ((len / (on + off)).ceil() as usize).min(600);
            for i in 0..n {
                let s = i as f64 * (on + off);
                let e = (s + on).min(len);
                if e <= s { break }
                let at = |s: f64| { let p = a.lerp(b, s / len); lift(p.truncate(), (!ground).then_some(p.z)) };
                quad(out, at(s), at(e), half, color);
            }
        };
        // (a line of another road's, thin; then what is drawn over it)
        for (a, b) in &g.runs {
            let on = (*b - *a).normalize_or_zero() * 60.0 * u;
            steps(&mut x.overlay, a.extend(0.0), (*b + on).extend(0.0), 13.0 * u, 10.0 * u, 1.6 * u, SOFT, true);
        }
        for (p, h) in &g.met {
            let far = (130.0 * u).min(60.0);
            let q = p.truncate() + roads::dir(*h) * far;
            // (along the ground's shape: in short lengths)
            steps(&mut x.overlay, *p, q.extend(doc.ground(q)), 3.0, 0.0, 2.9 * u, WHITE, true);
        }
        for (a, b) in &g.legs {
            // (clear of the circles at its ends)
            let d = (*b - *a).truncate();
            let gap = 17.0 * u;
            if d.length() < gap * 2.5 { continue }
            let k = gap / d.length();
            steps(&mut x.overlay, a.lerp(*b, k), a.lerp(*b, 1.0 - k), 20.0 * u, 11.0 * u, 5.0 * u, WHITE, false);
        }
        for a in &g.angles {
            let r = arc_radius(a, u);
            let c = a.at.truncate();
            let z = |p: DVec2| lift(p, Some(a.at.z + (doc.ground(p) - doc.ground(c)).max(0.0)));
            let way = |h: f64| roads::dir(a.from + h);
            let turns: Vec<DVec2> = if (a.sweep - 90.0).abs() < 0.5 {
                // a right angle: a square corner
                let r = r * 0.62;
                vec![c + way(0.0) * r, c + (way(0.0) + way(90.0)) * r, c + way(90.0) * r]
            } else if a.sweep > 179.0 {
                // straight on: a frame
                let r = r * 0.62;
                vec![c + way(0.0) * r, c + (way(0.0) + way(90.0)) * r, c + (way(180.0) + way(90.0)) * r, c + way(180.0) * r]
            } else {
                let n = (a.sweep / 6.0).ceil().max(2.0) as usize;
                (0..=n).map(|i| c + way(a.sweep * i as f64 / n as f64) * r).collect()
            };
            for w in turns.windows(2) { quad(&mut x.overlay, z(w[0]), z(w[1]), 2.0 * u, WHITE) }
        }
        for p in &g.dots { shapes::disc(&mut x.overlay, cam, *p + DVec3::Z * 0.25, (11.5 * u) as f32, WHITE) }
    }

    /// What is said in the view, and where: the length of each leg, the angles, the whole.
    pub fn guide_notes(&self, cam: &crate::camera::Camera) -> Vec<(DVec3, Vec<Says>)> {
        let mut out = Vec::new();
        if self.acts_as() != Tool::Roads { return out }
        let g = &self.guides;
        let u = (cam.distance * 0.0013).clamp(0.02, 3.0);
        if let Some((at, long, rise)) = g.whole { out.push((at, vec![Says::Metres(long), Says::Slope(rise)])) }
        for a in &g.angles {
            let r = arc_radius(a, u) + 20.0 * u;
            out.push((a.at + (roads::dir(a.from + a.sweep * 0.5) * r).extend(0.0), vec![Says::Degrees(a.sweep)]));
        }
        // (one leg alone is the whole)
        if g.legs.len() > 1 || g.whole.is_none() {
            for (a, b) in &g.legs {
                let long = (*b - *a).truncate().length();
                if long > 40.0 * u { out.push(((*a + *b) * 0.5, vec![Says::Metres(long)])) }
            }
        }
        for (a, b) in &g.runs {
            let mid = (*a + *b) * 0.5;
            let z = self.doc.as_ref().map_or(0.0, |d| d.ground(mid));
            out.push((mid.extend(z), vec![Says::Metres((*b - *a).length())]));
        }
        out
    }

    #[cfg(test)]
    pub(super) fn guides_now(&self) -> &Guides {
        &self.guides
    }
}

fn arc_radius(a: &Angle, u: f64) -> f64 {
    (66.0 * u).min(a.room * 0.45).max(6.0 * u)
}
