//! A rehearsal: what a tool would make, made for real on a copy of the piece of map round it.
//! The map is left alone. The junctions a road being drawn will make are shown so before the
//! click, ways to lay two junctions close together are compared, and those already on the map
//! are looked over for faults.

use super::*;

/// What is wrong at a junction, or where one is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fault {
    /// Roads cross or meet with no junction there.
    Missing,
    /// A road ends on a junction, or right beside it, without being joined to it.
    Loose,
    /// A junction has a side where its road is gone.
    Empty,
    /// A lane through it stops short: cars cannot go on.
    Lane,
    /// A road meets it at another height.
    Step,
    /// Two junctions with hardly any road between them.
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub what: Fault,
    pub at: DVec3,
}

/// What a rehearsal made.
#[derive(Debug, Clone, Default)]
pub struct Rehearsal {
    /// The junctions as they would be: file, place and turn.
    pub plates: Vec<(String, DVec3, [f64; 3])>,
    /// What would be wrong there that is not now.
    pub faults: Vec<Found>,
}

/// How junctions close together are laid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Spread {
    /// One where there is no room for two.
    #[default]
    Auto,
    /// One big one.
    One,
    /// Each by itself, wherever that is possible at all.
    Apart,
}

/// A way to lay junctions that stand close together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lay {
    /// As the program does by itself.
    Usual,
    /// One big one.
    One,
    /// Two, with the short piece of road there is between them.
    Apart,
    /// Two, one of them moved along until a car fits between.
    Moved,
}

impl Fault {
    /// How bad it is: two junctions close together are no fault of their own.
    fn weight(self) -> u32 {
        match self {
            Fault::Close => 0,
            Fault::Lane | Fault::Step => 1,
            Fault::Empty => 2,
            Fault::Missing | Fault::Loose => 3,
        }
    }
}

impl Rehearsal {
    /// What is wrong in it, by weight; close junctions last of all.
    pub fn badness(&self) -> u32 {
        self.faults.iter().map(|f| f.what.weight() * 10 + 1).sum()
    }
}

/// Two junctions with less road than this between them are "close" (m).
pub const CLOSE: f64 = 9.0;

impl Editor {
    /// A copy of the map within `reach` of the places, with this editor's ways of making
    /// junctions: what is done to it is done to nothing else.
    pub(super) fn scratch(&self, places: &[DVec2], reach: f64) -> Option<Editor> {
        let doc = self.doc.as_ref()?;
        let half = tile_size() * 0.5;
        // (a road's pieces lie on the tiles they start on)
        let doc = doc.piece(|k| { let c = tile_origin(k) + DVec2::splat(half); places.iter().any(|p| (c - *p).abs().max_element() < half + reach) });
        Some(Editor {
            doc: Some(doc),
            tool: Tool::Roads,
            known_helpers: self.known_helpers.clone(),
            known_half: self.known_half.clone(),
            content_dir: self.content_dir.clone(),
            asphalt: self.asphalt.clone(),
            road_styles: self.road_styles.clone(),
            medians: self.medians.clone(),
            follow_ground: self.follow_ground,
            keep_ground_under_roads: self.keep_ground_under_roads,
            auto_junctions: self.auto_junctions,
            auto_adapt: self.auto_adapt,
            auto_terrain: self.auto_terrain,
            snap_roads: self.snap_roads,
            spread: self.spread,
            draw_guides: false,
            ..Default::default()
        })
    }

    /// The junctions the click that ends the road being drawn would make. None: none, or the
    /// road is not one they are made for.
    pub(super) fn rehearse_road(&mut self, assets: &mut Assets, lib: &Library) -> Option<Rehearsal> {
        let plan = self.road_plan.clone()?;
        if self.road_start.is_none() || self.bends_left() > 0 || !self.auto_junctions || self.drawing_paths() || self.raised || self.drawing_track(assets) || self.parallel_on() || !self.joins(assets) || roads::total_length(&plan.0) < 3.0 {
            return None;
        }
        let total = roads::total_length(&plan.0);
        let n = (total / 60.0).ceil().max(1.0) as usize;
        let places: Vec<DVec2> = (0..=n).map(|i| point_along(&plan.0, total * i as f64 / n as f64)).collect();
        // (nothing to meet: nothing to show)
        if self.junctions_ahead(assets).is_empty() {
            return None;
        }
        let mut s = self.scratch(&places, 160.0)?;
        let before = s.faults_near(assets, &places, 60.0);
        s.road_type = self.road_type.clone();
        s.road_start = self.road_start;
        s.road_plan = Some(plan);
        s.road_bends = self.road_bends.clone();
        s.road_mode = self.road_mode;
        s.road_plate_start = self.road_plate_start;
        s.road_plate_end = self.road_plate_end;
        s.plate_beside = self.plate_beside;
        s.road_snap = self.road_snap;
        s.cursor = self.cursor;
        s.road_click(assets, lib);
        s.rebuild_pending(assets);
        Some(s.rehearsed(assets, self, &before, &places, 60.0))
    }

    /// What this copy has that `was` has not.
    fn rehearsed(&mut self, assets: &mut Assets, was: &Editor, before: &[Found], places: &[DVec2], reach: f64) -> Rehearsal {
        let old: std::collections::HashMap<i64, &str> = was.doc.iter().flat_map(|d| d.tiles.values()).flat_map(|t| &t.tile.objects).filter(|o| is_own_junction(&o.file)).map(|o| (o.id, o.file.as_str())).collect();
        let faults = self.faults_near(assets, places, reach).into_iter().filter(|f| !before.iter().any(|b| b.what == f.what && (b.at - f.at).length() < 3.0)).collect();
        let mut plates = Vec::new();
        if let Some(doc) = self.doc.as_ref() {
            for (k, t) in &doc.tiles {
                for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file) && old.get(&o.id) != Some(&o.file.as_str())) {
                    let abs = self.content_dir.as_deref().and_then(|c| plate_helpers(c, assets, &o.file)).is_none_or(|h| h.0);
                    plates.push((o.file.clone(), doc.object_world(*k, o, abs), o.rot));
                }
            }
        }
        Rehearsal { plates, faults }
    }

    /// The junctions within `reach` of `at` laid this way: what would come of it.
    pub fn rehearse_lay(&self, assets: &mut Assets, at: DVec2, reach: f64, lay: Lay) -> Option<Rehearsal> {
        let mut s = self.scratch(&[at], 220.0)?;
        s.lay_junctions(assets, at, reach, lay);
        s.rebuild_pending(assets);
        Some(s.rehearsed(assets, self, &[], &[at], reach + 25.0))
    }

    /// The junctions within `reach` of `at` made again this way. One undo step.
    pub fn lay_junctions(&mut self, assets: &mut Assets, at: DVec2, reach: f64, lay: Lay) {
        let mark = self.history.mark();
        let was = std::mem::replace(&mut self.spread, match lay { Lay::Usual => Spread::Auto, Lay::One => Spread::One, Lay::Apart | Lay::Moved => Spread::Apart });
        self.move_first = (lay == Lay::Moved).then_some((at, reach));
        self.remake_junctions(assets, at, reach);
        self.move_first = None;
        self.settle_plates(assets);
        self.spread = was;
        self.history.merge_since(mark, tr("Junctions laid another way", "Junctions laid another way"));
    }

    /// The plates still to be made again made now, and the step closed.
    fn settle_plates(&mut self, assets: &mut Assets) {
        self.rebuild_pending(assets);
        if self.history.is_open() {
            self.history.commit();
        }
    }

    /// The ways there are to lay the junctions round `at`, each tried out, the best first.
    pub fn ways_to_lay(&self, assets: &mut Assets, at: DVec2, reach: f64) -> Vec<(Lay, Rehearsal)> {
        let mut out: Vec<(Lay, Rehearsal)> = Vec::new();
        for lay in [Lay::One, Lay::Apart, Lay::Moved] {
            let Some(r) = self.rehearse_lay(assets, at, reach, lay) else { continue };
            if r.plates.is_empty() {
                continue;
            }
            // (two that come to the same are one)
            let shape = |r: &Rehearsal| { let mut v: Vec<(i64, i64)> = r.plates.iter().map(|p| ((p.1.x * 2.0).round() as i64, (p.1.y * 2.0).round() as i64)).collect(); v.sort(); v };
            if !out.iter().any(|o| shape(&o.1) == shape(&r)) {
                out.push((lay, r));
            }
        }
        // (two with room between them, where they fit as they are; else one; the last moves a street)
        out.sort_by_key(|o| (o.1.badness(), match o.0 { Lay::Apart => 0, Lay::Moved => 2, _ => 1 }));
        out
    }

    /// The junctions round `at` put right: of the ways to make them again the first that leaves
    /// nothing wrong, or the one that leaves least. Whether it got better.
    pub fn mend_junctions(&mut self, assets: &mut Assets, at: DVec2) -> bool {
        let count = |f: &[Found]| f.iter().map(|f| f.what.weight()).sum::<u32>();
        let was = count(&self.faults_near(assets, &[at], 85.0));
        if was == 0 {
            return false;
        }
        let mut best: Option<(u32, f64, Lay)> = None;
        for (reach, lay) in [(22.0, Lay::Usual), (40.0, Lay::Usual), (40.0, Lay::One), (60.0, Lay::Usual), (40.0, Lay::Apart)] {
            let Some(mut s) = self.scratch(&[at], 240.0) else { return false };
            s.lay_junctions(assets, at, reach, lay);
            let n = count(&s.faults_near(assets, &[at], 85.0));
            if best.is_none_or(|b| n < b.0) {
                best = Some((n, reach, lay));
            }
            if n == 0 {
                break;
            }
        }
        let Some((n, reach, lay)) = best.filter(|b| b.0 < was) else { return false };
        log::info!("junctions at ({:.0}, {:.0}): {was} wrong, {n} once made again {lay:?} within {reach} m", at.x, at.y);
        self.lay_junctions(assets, at, reach, lay);
        true
    }

    /// The road being drawn has rested where it is: the junctions it would make are made ready
    /// to be shown.
    pub(super) fn look_ahead(&mut self, assets: &mut Assets) {
        let key = self.road_plan.as_ref().filter(|_| self.show_ahead && self.acts_as() == Tool::Roads && self.road_start.is_some()).map(|p| {
            let q = |v: f64| (v * 5.0).round() as i64;
            (p.0.iter().map(|s| [q(s.start.x), q(s.start.y), q(s.heading), q(s.length), q(s.radius)]).collect::<Vec<_>>(), self.road_type.clone())
        });
        if key != self.ahead.key {
            self.ahead = Ahead { key, since: Some(Instant::now()), cost: self.ahead.cost, made: None };
            return;
        }
        if self.ahead.key.is_none() || self.ahead.made.is_some() {
            return;
        }
        // (a machine it takes long on is asked less often)
        let rest = std::time::Duration::from_millis(120).max(self.ahead.cost * 2);
        if self.ahead.since.is_some_and(|t| t.elapsed() >= rest) {
            let t = Instant::now();
            let made = self.rehearse_road(assets, &Library::default()).unwrap_or_default();
            self.ahead.cost = t.elapsed();
            log::debug!("the road's junctions tried out in {} ms: {} made, {:?}", self.ahead.cost.as_millis(), made.plates.len(), made.faults);
            self.ahead.made = Some(made);
        }
    }

    /// What the road being drawn would make, once tried out.
    pub fn road_ahead(&self) -> Option<&Rehearsal> {
        self.ahead.made.as_ref().filter(|_| self.road_plan.is_some())
    }
}

/// See [`Editor::look_ahead`].
#[derive(Default)]
pub(super) struct Ahead {
    key: Option<(Vec<[i64; 5]>, Option<String>)>,
    since: Option<Instant>,
    pub(super) cost: std::time::Duration,
    made: Option<Rehearsal>,
}

impl Editor {
    /// The same, of a piece of a big map (the rest of it is not gone through for each).
    pub fn look_over(&self, assets: &mut Assets, places: &[DVec2], reach: f64) -> Vec<Found> {
        self.scratch(places, reach + 80.0).map(|s| s.faults_near(assets, places, reach)).unwrap_or_default()
    }

    /// The place where the road about to be laid makes one junction out of several, or one
    /// hard by another: there are other ways to lay them.
    pub(super) fn close_ahead(&self, assets: &mut Assets) -> Option<DVec2> {
        let r = self.ahead.made.as_ref().filter(|_| self.offer_close)?;
        let content = self.content_dir.as_deref()?;
        r.faults.iter().find(|f| f.what == Fault::Close).map(|f| f.at.truncate()).or_else(|| {
            r.plates.iter().find(|p| crate::junction::merged::is_merged(&omsi_cfg::resolve_path(content, &p.0)) && plate_helpers(content, assets, &p.0).is_some_and(|h| h.1.len() > 4)).map(|p| p.1.truncate())
        })
    }

    /// What is wrong with the junctions and the meetings of roads within `reach` of the places.
    pub fn faults_near(&self, assets: &mut Assets, places: &[DVec2], reach: f64) -> Vec<Found> {
        let mut out: Vec<Found> = Vec::new();
        let (Some(doc), Some(content)) = (self.doc.as_ref(), self.content_dir.as_deref()) else { return out };
        let near = |p: DVec2, more: f64| places.iter().any(|q| (*q - p).length() < reach + more);
        // the junctions there: their places for roads (point, way out), how far they reach
        struct Plate { id: i64, at: DVec3, arms: Vec<(DVec3, f64)>, wide: f64 }
        let mut plates: Vec<Plate> = Vec::new();
        for (k, t) in &doc.tiles {
            for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file) && near(tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]), 60.0)) {
                let Some((abs, h)) = plate_helpers(content, assets, &o.file) else { continue };
                let arms = selection::helper_points(doc, *k, o.id, abs, &h);
                let at = doc.object_world(*k, o, abs);
                let wide = arms.iter().map(|a| (a.0 - at).truncate().length()).fold(0.0, f64::max);
                plates.push(Plate { id: o.id, at, arms, wide });
            }
        }
        // roads that meet without one (over an author's junction: that one is theirs)
        let streets = self.streets_near(assets, places, reach + 40.0);
        for (p, z) in self.unjoined(assets, &streets, places, reach) {
            out.push(Found { what: Fault::Missing, at: p.extend(z) });
        }
        // the ends of the roads there
        let mut ends: Vec<(DVec3, f64, f64)> = Vec::new();
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 0.05 && (s.prev_id == 0 || s.next_id == 0)) {
                let start = org + DVec2::new(s.pos[0], s.pos[1]);
                if !near(start, 60.0 + s.length) {
                    continue;
                }
                let Some(half) = assets.spline(&s.file).filter(|m| m.joinable() && !m.is_track()).map(|m| m.half_width as f64) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, org);
                if s.prev_id == 0 {
                    ends.push((c.point_at(0.0), roads::norm_deg(c.heading_at(0.0) + 180.0), half));
                }
                if s.next_id == 0 {
                    ends.push((c.end_point(), c.heading_at(s.length), half));
                }
            }
        }
        for (e, way, _) in ends.iter().filter(|e| near(e.0.truncate(), 0.0)) {
            // (its arm of a junction: there, facing it)
            let arm = plates.iter().flat_map(|p| &p.arms).find(|a| (a.0 - *e).truncate().length() < 0.6);
            if let Some(a) = arm {
                if (a.0.z - e.z).abs() > 0.06 {
                    out.push(Found { what: Fault::Step, at: *e });
                }
                continue;
            }
            // (within a junction, or its next metres would run into it)
            let on = [0.0, 3.0].iter().any(|d| {
                let q = e.truncate() + roads::dir(*way) * *d;
                plates.iter().any(|p| (p.at.z - e.z).abs() < 2.5 && (q - p.at.truncate()).length() < p.wide * 0.8 && inside_arms(q, p.at.truncate(), &p.arms))
            });
            if on {
                out.push(Found { what: Fault::Loose, at: *e });
            }
        }
        for p in plates.iter().filter(|p| near(p.at.truncate(), 0.0)) {
            for a in &p.arms {
                if !ends.iter().any(|e| (e.0 - a.0).truncate().length() < 0.6) && !out.iter().any(|f| f.what == Fault::Empty && (f.at - a.0).length() < 0.6) {
                    out.push(Found { what: Fault::Empty, at: a.0 });
                }
            }
        }
        // two of them with hardly any road between
        for (i, a) in plates.iter().enumerate() {
            for b in plates.iter().skip(i + 1).filter(|b| near((a.at.truncate() + b.at.truncate()) * 0.5, 0.0) && b.id != a.id) {
                let gap = a.arms.iter().flat_map(|p| b.arms.iter().map(move |q| (p, q))).filter(|(p, q)| roads::signed_deg(p.1 - q.1 + 180.0).abs() < 30.0).map(|(p, q)| ((p.0 - q.0).length(), (p.0 + q.0) * 0.5)).min_by(|x, y| x.0.total_cmp(&y.0));
                if let Some((d, at)) = gap.filter(|g| g.0 < CLOSE) {
                    log::debug!("junctions {} and {} are {d:.1} m apart", a.id, b.id);
                    out.push(Found { what: Fault::Close, at });
                }
            }
        }
        // lanes that stop within a junction
        for p in plates.iter().filter(|p| near(p.at.truncate(), 0.0)) {
            let (lanes, all) = crate::lanes::near(doc, assets, p.at.truncate(), p.wide + 4.0);
            for l in lanes.iter().filter(|l| l.kind == 0 && l.object.is_some_and(|o| o.1 == p.id)) {
                for e in l.ends() {
                    let linked = all.iter().any(|x| x.linked && x.kind == 0 && (x.pos - e.pos).length() < 0.05);
                    // (at an arm whose road has no lane of that way, or none at all: not a lane's fault)
                    let at_arm = p.arms.iter().any(|a| (a.0 - e.pos).truncate().dot(roads::dir(a.1)).abs() < 0.6 && (a.0 - e.pos).truncate().length() < 16.0);
                    if !linked && !at_arm && !out.iter().any(|f| f.what == Fault::Lane && (f.at - e.pos).length() < 4.0) {
                        out.push(Found { what: Fault::Lane, at: e.pos });
                    }
                }
            }
        }
        out
    }
}

fn point_along(segs: &[Seg], mut s: f64) -> DVec2 {
    for g in segs {
        if s <= g.length {
            return g.point(s);
        }
        s -= g.length;
    }
    segs.last().map(|g| g.end()).unwrap_or_default()
}

/// Whether a point lies within the ends of a junction's roads.
fn inside_arms(q: DVec2, middle: DVec2, arms: &[(DVec3, f64)]) -> bool {
    // (no further out along any road's way than where that road begins, on its side)
    arms.iter().all(|a| {
        let out = roads::dir(a.1);
        let d = (q - a.0.truncate()).dot(out);
        d < -0.5 || (q - middle).dot(out) < 0.0
    })
}
