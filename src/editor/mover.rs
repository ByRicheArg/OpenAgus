//! "Move streets": any street taken by any of its points and pulled, bending there smoothly;
//! a street's end taken; a whole junction taken by its middle, its streets coming along. What
//! stands along a street that was moved, the houses made by the program among it, goes with
//! it: as far to the side, and turned as the street was.

use super::replan::{lay_line, other_end, walk, Side, Street};
use super::*;
use crate::junction::merged;

/// How far round the pointer the junctions that can be taken are marked (m).
const SHOWN: f64 = 260.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Node {
    Plate(TileKey, i64),
    /// A street: one of its pieces, how far along that, whether it is the street's own end.
    Road(TileKey, i64, f64),
}

/// The lines of the streets there, before one was moved.
type Lines = Vec<(Vec<DVec2>, f64)>;

pub struct Mover {
    pub on: bool,
    /// What stands along the streets goes with them.
    pub along: bool,
    over: Option<(Node, DVec3)>,
    held: Option<Held>,
    /// A junction let go: once its plate is made again what stands along follows.
    after: Option<(Lines, DVec2, u64)>,
}

impl Default for Mover {
    fn default() -> Self {
        Mover { on: false, along: true, over: None, held: None, after: None }
    }
}

struct Held {
    from: DVec2,
    street: Option<Street>,
    /// How far along the street it was taken.
    s: f64,
    /// From and up to where along it it may be laid anew.
    room: (f64, f64),
    to: Option<Bend>,
}

/// How a street will run once it is let go.
#[derive(Clone, Default)]
struct Bend {
    /// From and up to where along it (as it was) it is laid anew.
    lo: f64,
    hi: f64,
    segs: Vec<Seg>,
    /// Its tightest bend (m).
    tight: f64,
}

/// A bend tighter than this is no good for a bus (m).
const TIGHT: f64 = 12.0;

impl Bend {
    /// `st` pulled at `s` to `p`.
    fn of(st: &Street, s: f64, p: DVec2, room: (f64, f64)) -> Option<Bend> {
        let (q, d) = st.at(s);
        let by = (p - q).length();
        let (first, last) = (!st.closed && s < 4.0, !st.closed && st.len - s < 4.0);
        let reach = (by * 3.4).max(28.0);
        // (as far as it needs to bend smoothly, or to where it ends: at a junction as a rule,
        // whose arm keeps its place and way)
        let most = if st.closed { st.len * 0.45 } else { f64::MAX };
        let lo = if st.closed { s - reach.min(most) } else { (s - reach).max(0.0) };
        let hi = if st.closed { s + reach.min(most) } else { (s + reach).min(st.len) };
        // (hardly any road left at the end: all of it)
        let lo = if !st.closed && lo < 1.5 { 0.0 } else { lo };
        let hi = if !st.closed && st.len - hi < 1.5 { st.len } else { hi };
        // (nor into a level crossing, or where the street is of another type)
        let (lo, hi) = (lo.max(room.0), hi.min(room.1));
        let way = |v: DVec2| roads::heading_of(v);
        let mut segs = Vec::new();
        if hi - lo < 2.0 {
            return None;
        }
        if first || last {
            // (its end: on from where the street runs on, straight to the place)
            let far = if first { room.1.min(s + (by * 2.0).max(30.0)) } else { (s - (by * 2.0).max(30.0)).max(room.0) };
            let (f, fd) = st.at(far);
            let (from, dir) = if first { (f, -fd) } else { (f, fd) };
            let out = roads::plan(&Anchor { pos: from.extend(0.0), heading: way(dir), ..Default::default() }, true, p, None)?;
            segs.extend(if first { out.iter().rev().map(roads::reverse).collect::<Vec<_>>() } else { out });
            let (lo, hi) = if first { (0.0, far) } else { (far, st.len) };
            return Some(Bend { lo, hi, tight: tightest(&segs), segs });
        }
        let ((a, da), (b, db)) = (st.at(lo), st.at(hi));
        segs.extend(roads::biarc(a, way(da), p, way(d))?);
        segs.extend(roads::biarc(p, way(d), b, way(db))?);
        segs.retain(|g| g.length > 0.02);
        Some(Bend { lo, hi, tight: tightest(&segs), segs })
    }
}

/// A junction of openMapper's: the Roads tool's or the street maker's.
fn junction(file: &str) -> bool {
    is_own_junction(file) || crate::cjunction::is_creator_object(file)
}

fn tightest(segs: &[Seg]) -> f64 {
    segs.iter().filter(|g| g.radius != 0.0 && g.length > 1.0).map(|g| g.radius.abs()).fold(f64::MAX, f64::min)
}

impl Editor {
    pub fn set_mover(&mut self, on: bool) {
        if on {
            self.set_tool(Tool::Select);
            self.select(None);
        }
        self.mover = Mover { on, along: self.mover.along, ..Default::default() };
    }

    /// Esc: the street held is let go as it was; with none held, moving streets is over.
    /// Whether there was anything of the kind.
    pub fn leave_mover(&mut self) -> bool {
        match self.mover.held.take() {
            // (a junction in hand: the Select tool's move calls itself off)
            Some(h) if h.street.is_none() => { self.mover.after = None; false }
            Some(_) => true,
            None => std::mem::take(&mut self.mover.on),
        }
    }

    /// What a press at `p` would take.
    fn mover_node(&self, assets: &mut Assets, p: DVec2) -> Option<(Node, DVec3)> {
        let doc = self.doc.as_ref()?;
        let plate = doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| junction(&o.file)).map(move |o| (*k, o))).filter_map(|(k, o)| {
            let at = tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]);
            ((at - p).length() < 7.0).then(|| (Node::Plate(k, o.id), doc.object_world(k, o, true), (at - p).length()))
        }).min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((n, at, _)) = plate {
            return Some((n, at));
        }
        let (k, id, at) = self.road_at(p)?;
        let s = doc.spline(k, id)?;
        if assets.spline(&s.file).is_none_or(|m| m.is_track() || m.is_ai_path()) {
            return None;
        }
        Some((Node::Road(k, id, at), omsi_geometry::SplineCurve::from_map(s, tile_origin(k)).point_at(at)))
    }

    /// A press while streets are being moved. Whether it took something.
    pub(super) fn mover_press(&mut self, assets: &mut Assets) -> bool {
        let Some(c) = self.cursor.filter(|_| self.mover.on) else { return false };
        let Some((node, _)) = self.mover_node(assets, c.truncate()) else { return false };
        let from = c.truncate();
        match node {
            Node::Plate(k, id) => return self.take_plate(assets, k, id, from),
            Node::Road(k, id, at) => {
                let Some(st) = self.street_of(assets, k, id) else { return false };
                let mut s = 0.0;
                for p in &st.pieces {
                    let len = self.doc.as_ref().and_then(|d| d.spline(p.0, p.1)).map_or(0.0, |s| s.length);
                    if p.1 == id {
                        s += if p.2 { at } else { len - at };
                        break;
                    }
                    s += len;
                }
                // (right by the junction it ends at: that is what is taken)
                let end = if st.closed { None } else if s < 6.0 { Some(st.at(0.0).0) } else if st.len - s < 6.0 { Some(st.at(st.len).0) } else { None };
                if let Some((k, id)) = end.and_then(|e| self.plate_ending_at(assets, e)) {
                    return self.take_plate(assets, k, id, from);
                }
                let Some(room) = self.mover_room(&st, s) else {
                    self.error(tr("A level crossing's street stays where it is", "A level crossing's street stays where it is"));
                    return true;
                };
                self.mover.held = Some(Held { from, street: Some(st), s, room, to: None });
            }
        }
        true
    }

    /// A junction taken: moved as the Select tool moves it, its streets coming along.
    fn take_plate(&mut self, assets: &mut Assets, k: TileKey, id: i64, from: DVec2) -> bool {
        self.learn(assets);
        self.select(Some(Sel::Object(k, id)));
        let Some(o) = self.doc.as_ref().and_then(|d| selection::origin_of(d, Sel::Object(k, id))) else { return false };
        self.move_from = vec![o];
        self.move_delta = DVec2::ZERO;
        self.drag = Drag::Move { grab: from, started: false };
        self.mover.after = Some((self.street_lines(assets, from), from, self.history.mark()));
        self.mover.held = Some(Held { from, street: None, s: 0.0, room: (0.0, 0.0), to: None });
        true
    }

    /// The junction, of either kind, whose arm ends at `p`.
    fn plate_ending_at(&self, assets: &mut Assets, p: DVec2) -> Option<(TileKey, i64)> {
        let (doc, content) = (self.doc.as_ref()?, self.content_dir.as_deref()?);
        doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (*k, o))).filter(|(k, o)| junction(&o.file) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]) - p).length() < 80.0).find(|(k, o)| {
            plate_helpers(content, assets, &o.file).is_some_and(|(abs, h)| selection::helper_points(doc, *k, o.id, abs, &h).iter().any(|(q, _)| (q.truncate() - p).length() < 0.6))
        }).map(|(k, o)| (k, o.id))
    }

    /// From and up to where round `s` a street is of one type and no level crossing is on it.
    fn mover_room(&self, st: &Street, s: f64) -> Option<(f64, f64)> {
        let doc = self.doc.as_ref()?;
        let runs: Vec<(f64, f64, &str)> = st.pieces.iter().filter_map(|p| doc.spline(p.0, p.1)).scan(0.0, |at, x| { let a = *at; *at += x.length; Some((a, *at, x.file.as_str())) }).collect();
        let i = runs.iter().position(|r| s <= r.1 + 0.01)?;
        if crate::level_crossing::inside(runs[i].2) {
            return None;
        }
        let same = |r: &(f64, f64, &str)| r.2.eq_ignore_ascii_case(runs[i].2);
        if st.closed && runs.iter().all(same) {
            return Some((f64::MIN, f64::MAX));
        }
        let a = (0..=i).rev().take_while(|j| same(&runs[*j])).last().unwrap_or(i);
        let b = (i..runs.len()).take_while(|j| same(&runs[*j])).last().unwrap_or(i);
        Some((runs[a].0, if b + 1 == runs.len() { st.len } else { runs[b].1 }))
    }

    /// Each frame while the button is held, and when it is let go.
    pub(super) fn mover_tick(&mut self, assets: &mut Assets, held: bool) {
        if !self.mover.on {
            return;
        }
        if !held && self.mover.held.is_none() {
            // (a junction's plate is made: what stands along the streets that came follows)
            if self.drag == Drag::None && self.pending_rebuild.is_empty() && !self.history.is_open() && let Some((lines, at, mark)) = self.mover.after.take() {
                self.things_follow(assets, &lines, at);
                self.history.merge_since(mark, tr("Move streets", "Move streets"));
            }
            self.mover.over = self.cursor.filter(|_| self.cursor_in_view).and_then(|c| self.mover_node(assets, c.truncate()));
            return;
        }
        let Some(mut h) = self.mover.held.take() else { return };
        let Some(st) = &h.street else {
            // (a junction: moved as the Select tool moves it)
            if held { self.mover.held = Some(h) }
            return;
        };
        if held {
            if let Some(c) = self.cursor {
                let by = c.truncate() - h.from;
                let mut to = st.at(h.s).0 + by;
                // (its end brought to another street: to the middle of that)
                if !st.closed && (h.s < 4.0 || st.len - h.s < 4.0) && let (Some((k, id, at)), Some(doc)) = (self.road_at(to), self.doc.as_ref()) && !st.pieces.iter().any(|p| p.1 == id) && let Some(o) = doc.spline(k, id) {
                    to = omsi_geometry::SplineCurve::from_map(o, tile_origin(k)).point_at(at).truncate();
                }
                h.to = (by.length() > MOVE_THRESHOLD).then(|| Bend::of(st, h.s, to, h.room)).flatten();
            }
            self.mover.held = Some(h);
            return;
        }
        let Some(b) = h.to else { return };
        let mark = self.history.mark();
        let lines = self.street_lines(assets, h.from);
        if !self.bend_street(assets, st, &b, h.s) {
            self.error(tr("The street cannot be bent like that", "The street cannot be bent like that"));
            return;
        }
        self.things_follow(assets, &lines, h.from);
        self.history.merge_since(mark, tr("Move streets", "Move streets"));
        if b.tight < TIGHT {
            self.toast(format!("{} {:.0} m", tr("That bend is tight for a bus: its radius is", "That bend is tight for a bus: its radius is"), b.tight));
        }
    }

    /// The stretch of a street laid anew as `b`.
    fn bend_street(&mut self, assets: &mut Assets, st: &Street, b: &Bend, s: f64) -> bool {
        let first = (st.pieces[0].0, st.pieces[0].1, !st.pieces[0].2);
        self.history.begin(tr("Move streets", "Move streets"));
        let pts: Vec<DVec2> = b.segs.iter().flat_map(|g| [g.start, g.end()]).chain([st.at(b.lo).0, st.at(b.hi).0]).collect();
        self.touch_around(&pts, st.half + 40.0);
        let doc = self.doc.as_mut().unwrap();
        for p in &st.pieces {
            self.history.touch_tile(doc, p.0);
        }
        self.history.touch_global(doc);
        // (rows of lamps or trees hang on its pieces: those are bent as they are, and keep them)
        let mut at = 0.0;
        let rows = st.pieces.iter().any(|p| {
            let len = doc.spline(p.0, p.1).map_or(0.0, |s| s.length);
            at += len;
            at > b.lo && at - len < b.hi && doc.tiles.get(&p.0).is_some_and(|t| t.tile.splines.iter().position(|s| s.id == p.1).is_some_and(|i| t.tile.spline_attachments.iter().any(|a| a.spline_index == i as i32)))
        });
        let Some((k, id, along, back)) = walk(doc, first, s.rem_euclid(st.len.max(0.01))) else { self.history.cancel(); return false };
        let Some(of) = doc.spline(k, id).cloned() else { self.history.cancel(); return false };
        let laid: Vec<(TileKey, i64)>;
        if rows {
            let peak = if s < 4.0 && !st.closed { b.segs[0].start } else if st.len - s < 4.0 && !st.closed { b.segs.last().unwrap().end() } else { peak_of(b, st, s) };
            let at_end = if along < 0.6 { false } else { if along < of.length - 0.6 { doc.split_spline(k, id, along); } true };
            let ground = |q: DVec2| doc.ground(q);
            let Ok(plan) = reshape::drag_end(doc, k, id, at_end, peak, &ground, &|_| false) else { self.history.cancel(); return false };
            self.apply_plan(&plan);
            laid = Vec::new();
        } else {
            let z = (st.height(b.lo.max(0.0)), st.height(b.hi.min(st.len)));
            let turn = |(back, (a, b)): (bool, (Option<Side>, Option<Side>))| if back { (b, a) } else { (a, b) };
            let mut cut = |s: f64| walk(doc, first, s.rem_euclid(st.len.max(0.01))).map(|w| turn((w.3, doc.cut_at(w.0, w.1, w.2))));
            let after = if b.hi < st.len - 0.3 || st.closed { cut(b.hi).and_then(|t| t.1) } else { None };
            let (before, mid) = if b.lo > 0.3 || st.closed { cut(b.lo).unwrap_or((None, None)) } else { (None, Some(first)) };
            let mut cur = mid;
            while let Some(c) = cur {
                cur = other_end(doc, c);
                doc.delete_spline(c.0, c.1);
            }
            let mut line = merged::Line { file: of.file.clone(), mirror: of.mirror, segs: b.segs.clone(), z, open: [false; 2], arms: [None; 2], pulls: Default::default(), median: false, chamfer: 0.0, turns: [None; 2] };
            let mut on = [before, after];
            // (laid the way the road runs: one-way streets keep theirs)
            if back {
                line.segs = line.segs.iter().rev().map(roads::reverse).collect();
                line.z = (z.1, z.0);
                on.swap(0, 1);
            }
            let old: std::collections::HashSet<i64> = doc.tiles.values().flat_map(|t| t.tile.splines.iter().map(|s| s.id)).collect();
            lay_line(doc, &line, on);
            laid = doc.tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !old.contains(&s.id)).map(|s| (*k, s.id))).collect();
        }
        let half = st.half;
        self.ground_to(&laid, &|_| half);
        // (an end that moved off a junction, or onto another street: that is seen to)
        let near: Vec<i64> = self.junctions_at_ends(&laid.iter().map(|l| Sel::Spline(l.0, l.1)).collect::<Vec<_>>());
        self.pending_rebuild.extend(near);
        self.rebuild_pending(assets);
        // (it now runs over another street, or its end came to one)
        if self.auto_junctions && !laid.is_empty() {
            self.fold_now = true;
            self.make_junctions(assets, &laid, half, None, None);
            self.fold_now = false;
        }
        self.history.commit();
        true
    }

    /// The middles of the streets round `at`, to tell later how each was moved.
    fn street_lines(&self, assets: &mut Assets, at: DVec2) -> Lines {
        let mut out: Lines = self.streets_near(assets, &[at], 350.0).into_iter().map(|s| (dense(&s.pts), s.half)).collect();
        // (through the junctions too: what stands at a corner is by the street that runs there)
        if let (Some(doc), Some(content)) = (self.doc.as_ref(), self.content_dir.as_deref()) {
            for (k, o) in doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (*k, o))).filter(|(_, o)| junction(&o.file)) {
                let c = tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]);
                if (c - at).length() > 350.0 { continue }
                let Some((abs, h)) = plate_helpers(content, assets, &o.file) else { continue };
                for (e, _) in selection::helper_points(doc, k, o.id, abs, &h) {
                    let e = e.truncate();
                    let wide = out.iter().find(|l| l.0.first().into_iter().chain(l.0.last()).any(|q| (*q - e).length() < 0.6)).map_or(5.0, |l| l.1);
                    out.push((dense(&[(c, 0.0), (e, (e - c).length())]), wide));
                }
            }
        }
        out
    }

    /// What stands along streets that were moved goes with them. Inside no history step.
    fn things_follow(&mut self, assets: &mut Assets, was: &Lines, at: DVec2) {
        if !self.mover.along {
            return;
        }
        let now = self.street_lines(assets, at);
        // (how the street at `p`, running `d`, was moved: to its left, and turned by)
        let moved = |p: DVec2, d: DVec2| -> Option<(f64, f64)> {
            let n = d.perp();
            now.iter().filter_map(|l| {
                l.0.windows(2).enumerate().filter_map(|(i, v)| {
                    let e = v[1] - v[0];
                    let den = e.dot(d);
                    if den.abs() < 1e-6 { return None }
                    let t = (p - v[0]).dot(d) / den;
                    if !(-1e-6..=1.0 + 1e-6).contains(&t) { return None }
                    // (its way there over a few metres: the line is made of short chords)
                    let (a, b) = (l.0[i.saturating_sub(1)].lerp(l.0[i], t), v[1].lerp(l.0[(i + 2).min(l.0.len() - 1)], t));
                    let turn = roads::signed_deg(roads::heading_of(b - a) - roads::heading_of(d));
                    let turn = if turn.abs() > 90.0 { roads::signed_deg(turn + 180.0) } else { turn };
                    (turn.abs() < 50.0).then(|| ((v[0] + e * t - p).dot(n), turn))
                }).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
            }).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        };
        // (only the streets that did move are kept clear of: the rest have the houses they had)
        let but = |a: &Lines, b: &Lines| -> Lines { a.iter().filter(|l| !b.iter().any(|m| m.0.len() == l.0.len() && m.0.iter().zip(&l.0).all(|(p, q)| (*p - *q).length() < 0.02))).cloned().collect() };
        let (old, new) = (but(was, &now), but(&now, was));
        let Some(doc) = self.doc.as_ref() else { return };
        let mut go: Vec<(Origin, DVec2, f64, DVec2)> = Vec::new();
        for (k, t) in &doc.tiles {
            for o in &t.tile.objects {
                let q = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
                if (q - at).length() > 330.0 || junction(&o.file) || o.parent_id.is_some() || crate::level_crossing::is_crossing(&o.file) {
                    continue;
                }
                let reach = if crate::building_gen::is_generated(&o.file) { 60.0 } else { 9.0 };
                // (a house by the middle of its front: the side nearest a street; its corner is
                // where the file has it, and would swing the rest of it onto the road)
                let foot = assets.object(&o.file).filter(|m| (m.hi - m.lo).truncate().max_element() > 2.0).map(|m| {
                    let turn = object_matrix(DVec3::ZERO, o.rot);
                    [(m.lo.x, m.lo.y), (m.hi.x, m.lo.y), (m.hi.x, m.hi.y), (m.lo.x, m.hi.y)].map(|c| { let v = turn.transform_point3(Vec3::new(c.0, c.1, 0.0)); q + DVec2::new(v.x as f64, v.y as f64) })
                });
                let sides: Vec<DVec2> = foot.map_or(vec![q], |f| (0..4).map(|i| (f[i] + f[(i + 1) % 4]) * 0.5).collect());
                // (the place on the street it stands by, as that was)
                let near = sides.iter().filter_map(|q| nearest(was, *q)).min_by(|a, b| (a.0 - a.3).total_cmp(&(b.0 - b.3)));
                let Some((_, p, d, _)) = near.filter(|n| n.0 <= n.3 + reach) else { continue };
                let (off, turn) = moved(p, d).filter(|m| m.0.abs() < 80.0).unwrap_or_default();
                // (one at a corner may be by the other street, which stayed)
                let (off, turn) = if off.abs() < 0.05 && turn.abs() < 0.1 { (0.0, 0.0) } else { (off, turn) };
                let mut by = d.perp() * off;
                if let Some(f) = foot {
                    // (never nearer a street than it was: where the bend swells towards it, it is
                    // put back that much)
                    let round = |f: [DVec2; 4]| -> Vec<DVec2> { (0..4).flat_map(|i| (0..6).map(move |j| f[i].lerp(f[(i + 1) % 4], j as f64 / 6.0))).collect() };
                    let close = |lines: &Lines, f: [DVec2; 4]| round(f).into_iter().filter_map(|c| nearest(lines, c).map(|n| (n.0 - n.3, (c - n.1).normalize_or_zero()))).min_by(|a, b| a.0.total_cmp(&b.0));
                    let had = close(&old, f).map_or(0.0, |c| c.0);
                    let there = |by: DVec2| f.map(|c| selection::turn_point(c, p, turn) + by);
                    let centre = |f: [DVec2; 4]| (f[0] + f[2]) * 0.5;
                    for _ in 0..6 {
                        let Some((has, _)) = close(&new, there(by)) else { break };
                        let lack = had.min(3.0) - has;
                        if lack < 0.05 { break }
                        // (away from the street, the way the house stands off it)
                        let Some(n) = nearest(&new, centre(there(by))) else { break };
                        by += (centre(there(by)) - n.1).normalize_or_zero() * lack;
                    }
                }
                if by.length() < 0.02 && turn == 0.0 {
                    continue;
                }
                if let Some(from) = selection::origin_of(doc, Sel::Object(*k, o.id)) {
                    go.push((from, p, turn, by));
                }
            }
        }
        if go.is_empty() {
            return;
        }
        self.history.begin(tr("Move streets", "Move streets"));
        let Some(doc) = self.doc.as_mut() else { return };
        for (from, pivot, deg, by) in go {
            selection::transform(doc, &mut self.history, &[from], pivot, deg, by);
        }
        self.history.commit();
    }

    /// What can be taken, and how a street will run, drawn over the map.
    pub(super) fn mover_marks(&self, out: &mut Vec<OverlayPoint>, cam: &crate::camera::Camera, w: f32) {
        let (Some(doc), true) = (self.doc.as_ref(), self.mover.on) else { return };
        let c = self.cursor.map(|c| c.truncate()).unwrap_or(cam.target.truncate());
        let up = DVec3::Z * 0.5;
        for (k, t) in &doc.tiles {
            for o in t.tile.objects.iter().filter(|o| junction(&o.file) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]) - c).length() < SHOWN) {
                disc(out, cam, doc.object_world(*k, o, true) + up, 2.2f32.max(w * 5.0), [1.0, 0.6, 0.15, 0.75]);
            }
        }
        if let Some((n, at)) = self.mover.over.filter(|_| self.mover.held.is_none()) {
            disc(out, cam, at + up * 1.2, 1.6f32.max(w * 4.0), if matches!(n, Node::Plate(..)) { [1.0, 0.85, 0.3, 1.0] } else { [1.0, 1.0, 1.0, 0.95] });
        }
        if let Some((h, b)) = self.mover.held.as_ref().and_then(|h| h.to.as_ref().map(|b| (h, b))) {
            let colour = if b.tight < TIGHT { [1.0, 0.3, 0.2, 0.95] } else { [0.35, 0.95, 0.5, 0.95] };
            let half = h.street.as_ref().map_or(4.0, |s| s.half);
            for g in &b.segs {
                let n = (g.length / 2.0).ceil().max(1.0) as usize;
                let on = |i: usize, off: f64| { let s = g.length * i as f64 / n as f64; let q = g.point(s) + roads::right(g.heading_at(s)) * off; q.extend(doc.ground(q)) + up };
                for i in 0..n {
                    for off in [-half, 0.0, half] {
                        line(out, cam, on(i, off), on(i + 1, off), if off == 0.0 { w } else { w * 1.6 }, colour);
                    }
                }
            }
        }
    }

    /// The street taken now, or under the pointer: made straight between the junctions or ends
    /// it runs between.
    pub fn straighten_street(&mut self, assets: &mut Assets, k: TileKey, id: i64) -> bool {
        let Some(st) = self.street_of(assets, k, id).filter(|s| !s.closed && s.len > 5.0) else { return false };
        let ((a, da), (b, db)) = (st.at(0.0), st.at(st.len));
        let Some(straight) = roads::straight(a, b) else { return false };
        // (at a junction its arm keeps its way: a few metres to bend in)
        let mut held = |p: DVec2| self.helper_anchors(assets, p, 1.0).iter().any(|j| (j.truncate() - p).length() < 0.6);
        let (ha, hb) = (held(a), held(b));
        let ease = (st.len * 0.25).min(18.0);
        let mut segs = Vec::new();
        let (p, q) = (if ha { straight.point(ease) } else { a }, if hb { straight.point(straight.length - ease) } else { b });
        if ha { segs.extend(roads::biarc(a, roads::heading_of(da), p, straight.heading).unwrap_or_default()) }
        segs.extend(roads::straight(p, q));
        if hb { segs.extend(roads::biarc(q, straight.heading, b, roads::heading_of(db)).unwrap_or_default()) }
        segs.retain(|g| g.length > 0.02);
        let mark = self.history.mark();
        let at = (a + b) * 0.5;
        let lines = self.street_lines(assets, at);
        let done = self.bend_street(assets, &st, &Bend { lo: 0.0, hi: st.len, tight: tightest(&segs), segs }, st.len * 0.5);
        if done {
            let along = std::mem::replace(&mut self.mover.along, true);
            self.things_follow(assets, &lines, at);
            self.mover.along = along;
            self.history.merge_since(mark, tr("Straighten a street", "Straighten a street"));
        }
        done
    }
}

/// Where the point pulled went.
fn peak_of(b: &Bend, st: &Street, s: f64) -> DVec2 {
    let q = st.at(s).0;
    b.segs.iter().map(|g| g.end()).chain(b.segs.iter().map(|g| g.start)).max_by(|x, y| (*x - q).length().min((*x - st.at(b.lo).0).length()).min((*x - st.at(b.hi).0).length()).total_cmp(&(*y - q).length().min((*y - st.at(b.lo).0).length()).min((*y - st.at(b.hi).0).length()))).unwrap_or(q)
}

/// The place on these lines nearest to `q`: how far, where, the way there, half the street.
fn nearest(lines: &Lines, q: DVec2) -> Option<(f64, DVec2, DVec2, f64)> {
    lines.iter().flat_map(|(pts, half)| pts.windows(2).map(move |w| {
        let e = w[1] - w[0];
        let p = w[0] + e * ((q - w[0]).dot(e) / e.length_squared().max(1e-9)).clamp(0.0, 1.0);
        ((p - q).length(), p, e.normalize_or_zero(), *half)
    })).min_by(|a, b| (a.0 - a.3).total_cmp(&(b.0 - b.3)))
}

fn dense(pts: &[(DVec2, f64)]) -> Vec<DVec2> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let n = (w[0].0.distance(w[1].0) / 2.0).ceil().max(1.0) as usize;
        out.extend((0..n).map(|i| w[0].0.lerp(w[1].0, i as f64 / n as f64)));
    }
    out.extend(pts.last().map(|p| p.0));
    out
}
