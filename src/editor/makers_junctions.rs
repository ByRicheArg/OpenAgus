//! The street maker's junctions (see `crate::cjunction`) where something is done to their
//! streets by hand: made again of the same shape when a street of theirs is another type now (a
//! boulevard laid, a lane more), and turned into plates of the Roads tool's own kind, which
//! streets run into and lanes for turning are cut into, when that is asked of them.

use super::*;
use crate::cjunction::{self, map::{Draft, Link}, Control, Junction, Profile};

impl Editor {
    /// The street maker's junctions on the map that are of roads meeting in the open (a
    /// roundabout keeps its ring).
    pub(super) fn maker_plates(&self) -> Vec<(TileKey, i64)> {
        let (Some(doc), Some(content)) = (self.doc.as_ref(), self.content_dir.as_deref()) else { return Vec::new() };
        doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| cjunction::is_creator_object(&o.file)).map(move |o| (*k, o))).filter(|(_, o)| self.maker_open(content, &o.file)).map(|(k, o)| (k, o.id)).collect()
    }

    fn maker_open(&self, content: &std::path::Path, file: &str) -> bool {
        // (asked for at every move of the mouse; a file is named after what is in it)
        thread_local!(static KNOWN: std::cell::RefCell<std::collections::HashMap<String, bool>> = Default::default());
        KNOWN.with(|k| *k.borrow_mut().entry(format!("{}|{file}", content.display())).or_insert_with(|| Junction::read(&omsi_cfg::resolve_path(content, file)).is_some_and(|j| j.ring.is_none() && j.arms.len() >= 3)))
    }

    /// Such a junction a point lies on, as `plate_at` tells of the others.
    pub(super) fn maker_plate_at(&self, assets: &mut Assets, p: DVec2) -> Option<(i64, DVec3, f64)> {
        let (doc, content) = (self.doc.as_ref()?, self.content_dir.as_deref()?);
        for (k, t) in &doc.tiles {
            for o in t.tile.objects.iter().filter(|o| cjunction::is_creator_object(&o.file)) {
                let at = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
                if (at - p).length() > 60.0 || !self.maker_open(content, &o.file) { continue }
                let Some((abs, h)) = plate_helpers(content, assets, &o.file) else { continue };
                let r = h.iter().map(|h| DVec2::new(h[0] as f64, h[1] as f64).length()).fold(0.0, f64::max);
                if r > 0.0 && (at - p).length() < r * 0.85 { return Some((o.id, doc.object_world(*k, o, abs), r)) }
            }
        }
        None
    }

    /// The junction plate a road being drawn is aimed at, of either kind.
    pub(super) fn plate_aimed(&self, assets: &mut Assets, p: DVec2) -> Option<(i64, DVec3, f64)> {
        self.plate_at(assets, p).or_else(|| self.maker_plate_at(assets, p))
    }

    /// One of them made again for the types its streets have now, of the same shape. Inside an
    /// open history step. Whether it was.
    pub(super) fn maker_again(&mut self, assets: &mut Assets, k: TileKey, id: i64) -> bool {
        let roots = assets.roots();
        let Some(doc) = self.doc.as_ref() else { return false };
        let Some(mut d) = Draft::open(doc, &roots, k, id) else { return false };
        let was = d.junction.plan();
        let mut other = false;
        for (i, l) in d.links.clone().into_iter().enumerate() {
            let Some(Link::End { key, id, at_end }) = l else { continue };
            let Some((file, mirror)) = doc.spline(key, id).map(|s| (s.file.clone(), s.mirror)) else { continue };
            let Some(m) = assets.spline_wait(&file, 5000) else { continue };
            let p = Profile::read(&m, at_end, mirror);
            let a = &mut d.junction.arms[i];
            // (a number read back from its file may differ in its last digit)
            let same = p.median.is_some() == a.profile.median.is_some() && p.lanes.len() == a.profile.lanes.len() && (p.left - a.profile.left).abs() < 0.01 && (p.right - a.profile.right).abs() < 0.01 && p.lanes.iter().zip(&a.profile.lanes).all(|(x, y)| (x.x - y.x).abs() < 0.01 && x.way == y.way) && file.eq_ignore_ascii_case(&a.road);
            if same { continue }
            other = true;
            (a.road, a.profile) = (file, p);
            // (laid out for the lanes it had)
            a.lanes.clear();
            (a.hold, a.taper) = (None, None);
            a.length = a.length.or(was.arms.get(i).map(|x| x.reach));
        }
        if !other { return false }
        let ok = self.maker_put(assets, d, &was);
        ok || self.adopt(assets, k, id).is_some()
    }

    /// One of them, changed, put on the map in its place, of the shape it `was` where that still
    /// holds what it has now. Inside an open history step; when it cannot be, the map is as before.
    pub(super) fn maker_put(&mut self, assets: &mut Assets, mut d: Draft, was: &cjunction::geom::Plan) -> bool {
        let roots = assets.roots();
        let asphalt = self.asphalt.clone();
        let Some(doc) = self.doc.as_mut() else { return false };
        let Some(&(k, id)) = d.replaces.first() else { return false };
        let d_key = Some(k);
        let good = |j: &Junction| { let p = j.plan(); (p.problems.is_empty() && cjunction::geom::triangulate(&p.roadway).is_some()).then_some(p) };
        let plan = good(&d.junction).or_else(|| {
            // (wider now than it has room for: as long as it asks)
            d.junction.arms.iter_mut().for_each(|a| a.length = None);
            good(&d.junction)
        });
        let Some(plan) = plan else { return false };
        // (where nothing of it changes size, its streets keep their ends)
        let r = 60.0 + was.arms.iter().chain(&plan.arms).map(|a| a.reach).fold(0.0, f64::max);
        let (lo, hi) = (tile_of(d.centre - DVec2::splat(r)), tile_of(d.centre + DVec2::splat(r)));
        let near: Vec<TileKey> = doc.tiles.keys().copied().filter(|k| k.0 >= lo.0 && k.0 <= hi.0 && k.1 >= lo.1 && k.1 <= hi.1).collect();
        for t in doc.tiles.keys().copied().collect::<Vec<_>>() { self.history.touch_tile(doc, t) }
        self.history.touch_global(doc);
        let before: Vec<_> = near.iter().filter_map(|k| Some((*k, doc.tiles.get(k)?.clone()))).collect();
        let kids = crate::junction::children(doc, id);
        match cjunction::map::put(doc, &roots, &mut d, &plan, asphalt.as_deref(), false) {
            Ok((nk, new)) => {
                // (its signals' heads are the new one's)
                for (k, c) in kids {
                    if let Some(t) = doc.tiles.get_mut(&k) {
                        t.tile.objects.iter_mut().filter(|o| o.id == c).for_each(|o| o.var_parent = Some(new));
                        t.touch_content();
                    }
                }
                if let Some(k) = d_key && self.selection().contains(&Sel::Object(k, id)) {
                    let v = self.selection().into_iter().map(|s| if s == Sel::Object(k, id) { Sel::Object(nk, new) } else { s }).collect();
                    self.set_selection(v);
                }
                crate::hot::own_change();
                true
            }
            Err(e) => {
                log::warn!("junction: {e}");
                for (k, t) in before {
                    doc.tiles.insert(k, t);
                    if let Some(t) = doc.tiles.get_mut(&k) { t.touch_content() }
                }
                false
            }
        }
    }

    /// The arms of one of the street maker's junctions, by their way out, and whether each has a
    /// zebra crossing (a roundabout's too).
    pub fn maker_zebras(&self, k: TileKey, id: i64) -> Option<Vec<(f64, bool)>> {
        let content = self.content_dir.as_deref()?;
        let file = &self.doc.as_ref()?.object(k, id).filter(|o| cjunction::is_creator_object(&o.file))?.file;
        // (asked for on every frame; a file is named after what is in it)
        type Known = std::collections::HashMap<String, Option<Vec<(f64, bool)>>>;
        thread_local!(static KNOWN: std::cell::RefCell<Known> = Default::default());
        KNOWN.with(|m| m.borrow_mut().entry(format!("{}|{file}", content.display())).or_insert_with(|| Junction::read(&omsi_cfg::resolve_path(content, file)).map(|j| j.arms.iter().map(|a| (a.heading, a.crosswalk)).collect())).clone())
    }

    /// The zebra crossings of one of them put on (or taken off) the arms whose way out `of` picks.
    /// Inside an open history step. Whether it could be; None when nothing changes.
    pub(super) fn maker_zebra(&mut self, assets: &mut Assets, k: TileKey, id: i64, on: bool, of: impl Fn(&cjunction::Arm) -> bool) -> Option<bool> {
        let roots = assets.roots();
        let mut d = Draft::open(self.doc.as_ref()?, &roots, k, id)?;
        let was = d.junction.plan();
        let mut other = false;
        for a in d.junction.arms.iter_mut().filter(|a| a.crosswalk != on && of(a)) {
            (a.crosswalk, other) = (on, true);
            if on { a.crosswalk_at = None }
            // (its turns were shaped for where its cars stopped before)
            d.junction.bends.retain(|(b, _)| b.from.0 != a.id && b.to.0 != a.id);
        }
        if !other { return None }
        // (as long as it was, or longer where the crossing asks for it)
        for (a, p) in d.junction.arms.iter_mut().zip(&was.arms) { a.length = a.length.or(Some(p.reach)) }
        Some(self.maker_put(assets, d, &was))
    }

    /// One of them turned into a plate of the Roads tool's own, of the same roads, with its
    /// lights and crossings. Inside an open history step. The new one's IDCode.
    pub(super) fn adopt(&mut self, assets: &mut Assets, k: TileKey, id: i64) -> Option<i64> {
        let roots = assets.roots();
        let content = self.content_dir.clone()?;
        let d = Draft::open(self.doc.as_ref()?, &roots, k, id)?;
        if d.junction.ring.is_some() { return None }
        let arms: Vec<crate::junction::Arm> = d.links.iter().filter_map(|l| if let Some(Link::End { key, id, at_end }) = l { Some(crate::junction::Arm { key: *key, id: *id, at_end: *at_end }) } else { None }).collect();
        if arms.len() < 3 || arms.len() != d.junction.arms.len() { return None }
        let asphalt = d.junction.asphalt.as_ref().map(|f| if std::path::Path::new(f).is_absolute() { std::path::PathBuf::from(f) } else { roots.resolve(f) }).or_else(|| self.asphalt.clone());
        let opts = crate::junction::Options { lights: d.junction.control == Control::Lights, crossings: d.junction.arms.iter().filter(|a| a.crosswalk).map(|a| a.heading).collect(), gutters: d.junction.arms.iter().filter(|a| a.gutter).map(|a| a.heading).collect(), ramps: d.junction.arms.iter().filter(|a| a.ramp).map(|a| a.heading).collect(), look: self.medians.look.clone(), ..Default::default() };
        let up = d.junction.arms.first().map_or(0.1, |a| a.profile.road_z);
        let doc = self.doc.as_mut()?;
        for t in doc.tiles.keys().copied().collect::<Vec<_>>() { self.history.touch_tile(doc, t) }
        self.history.touch_global(doc);
        let new = crate::junction::make_with(doc, assets, &content, asphalt.as_deref(), d.centre.extend(d.z - up), &arms, &opts).map_err(|e| log::warn!("junction: {e}")).ok()?;
        for (k, c) in crate::junction::children(doc, id) { doc.delete_object(k, c) }
        doc.delete_object(k, id);
        crate::hot::own_change();
        Some(new)
    }

    /// Before a road just laid (`made`) is joined to what it meets: those of the street maker's
    /// junctions it runs into or across made plates it can join.
    pub(super) fn adopt_beside(&mut self, assets: &mut Assets, made: &[(TileKey, i64)]) {
        let plates = self.maker_plates();
        if plates.is_empty() { return }
        let Some(doc) = self.doc.as_ref() else { return };
        let line: Vec<DVec2> = made.iter().filter_map(|m| doc.spline(m.0, m.1).map(|s| { let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(m.0)); let n = (s.length / 2.0).ceil().max(1.0) as usize; (0..=n).map(|i| c.point_at(s.length * i as f64 / n as f64).truncate()).collect::<Vec<_>>() })).flatten().collect();
        let mine: Vec<i64> = made.iter().map(|m| m.1).collect();
        for (k, id) in plates {
            let hit = line.iter().any(|p| self.maker_plate_at(assets, *p).is_some_and(|h| h.0 == id));
            // (one it goes on from an arm of is not run into)
            if !hit || self.arms_of_plate(assets, id).iter().any(|a| mine.contains(&a.id)) { continue }
            let Some(new) = self.adopt(assets, k, id) else { continue };
            for p in [&mut self.road_plate_start, &mut self.road_plate_end].into_iter().flatten() {
                if p.0 == id { p.0 = new }
            }
            for b in &mut self.plate_beside {
                if *b == Some(id) { *b = Some(new) }
            }
        }
    }

    /// A map just opened: those whose streets were given another type since are made again for
    /// it, in one undo step. How many.
    pub fn makers_again(&mut self, assets: &mut Assets) -> usize {
        let plates = self.maker_plates();
        if plates.is_empty() { return 0 }
        self.history.begin(tr("Junctions made again for their streets", "Junctions made again for their streets"));
        let n = plates.into_iter().filter(|(k, id)| self.maker_again(assets, *k, *id)).count();
        self.finish_step();
        if n > 0 {
            self.toast(tr("Junctions brought up to date with their streets: {}", "Junctions brought up to date with their streets: {}").replace("{}", &n.to_string()));
        }
        n
    }
}
