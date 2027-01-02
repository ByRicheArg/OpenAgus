//! What the junctions had when a road was drawn into them - traffic lights, zebra crossings -
//! kept by those made in their place, and what the road types ask for given to every new one.

use super::*;

/// What one of the junctions had before the road was joined to it.
#[derive(Debug, Clone)]
pub(super) struct Had {
    id: i64,
    at: DVec2,
    lights: bool,
    look: crate::signal_kit::Look,
    /// Every street into it had a zebra crossing.
    all: bool,
    /// Where those with one ended, and their way out.
    zebras: Vec<(DVec2, f64)>,
    /// Those the rain water crosses.
    water: Vec<(DVec2, f64)>,
    /// Those with ramps down to them, and whether all had.
    ramps: Vec<(DVec2, f64)>,
    all_ramps: bool,
    arms: Vec<(DVec2, f64)>,
}

/// How far along its street the end of an arm may have moved to be the same arm (m).
const ALONG: f64 = 45.0;

fn same_arm(was: &(DVec2, f64), now: &(DVec2, f64)) -> bool {
    let d = now.0 - was.0;
    roads::signed_deg(was.1 - now.1).abs() < 18.0 && d.dot(roads::right(was.1)).abs() < 3.5 && d.dot(roads::dir(was.1)).abs() < ALONG
}

impl Editor {
    /// The options a junction of openMapper's has.
    pub(super) fn plate_options(&self, id: i64) -> Option<(TileKey, DVec2, crate::junction::Options)> {
        let (doc, content) = (self.doc.as_ref()?, self.content_dir.as_deref()?);
        let (k, o) = doc.tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.id == id).map(|o| (*k, o)))?;
        Some((k, tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]), crate::junction::Options::read(&omsi_cfg::resolve_path(content, &o.file))))
    }

    /// The streets into it: where each ends and its way out.
    pub(super) fn plate_streets(&self, assets: &mut Assets, id: i64) -> Vec<(DVec2, f64)> {
        let arms = self.arms_of_plate(assets, id);
        let Some(doc) = self.doc.as_ref() else { return Vec::new() };
        arms.iter()
            .filter_map(|a| {
                let s = doc.spline(a.key, a.id)?;
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(a.key));
                let l = if a.at_end { s.length } else { 0.0 };
                Some((c.point_at(l).truncate(), roads::norm_deg(if a.at_end { c.heading_at(l) + 180.0 } else { c.heading_at(l) })))
            })
            .collect()
    }

    /// Before roads are joined: what the junctions have.
    pub(super) fn note_extras(&mut self, assets: &mut Assets) {
        let ids = self.own_plates();
        let mut v = Vec::new();
        for id in ids {
            let Some((_, at, o)) = self.plate_options(id) else { continue };
            // (a crossing in the middle of a street, a hump, the end of a street: a piece of its own)
            let piece = o.mid_crossing || o.hump.is_some() || o.dead_end.is_some();
            let arms = if o.lights || !o.crossings.is_empty() || !o.gutters.is_empty() || !o.ramps.is_empty() { self.plate_streets(assets, id) } else { Vec::new() };
            let zebras: Vec<_> = if piece { Vec::new() } else { arms.iter().filter(|a| o.crossing_at(a.1)).copied().collect() };
            let water: Vec<_> = if piece { Vec::new() } else { arms.iter().filter(|a| o.gutter_at(a.1)).copied().collect() };
            let ramps: Vec<_> = if piece { Vec::new() } else { arms.iter().filter(|a| o.ramp_at(a.1)).copied().collect() };
            v.push(Had { all_ramps: arms.len() >= 3 && ramps.len() == arms.len(), ramps, water, id, at, lights: o.lights && !piece, look: o.look, all: arms.len() >= 3 && zebras.len() == arms.len(), zebras, arms });
        }
        self.extras_were = Some(v);
    }

    /// And after: the new junctions given it. Inside the same history step.
    pub(super) fn give_extras(&mut self, assets: &mut Assets) {
        let Some(were) = self.extras_were.take() else { return };
        // (those that wait to be made again for a new arm first: they are new ones then)
        if !self.pending_rebuild.is_empty() { self.rebuild_pending(assets) }
        let ids = self.own_plates();
        let new: Vec<i64> = ids.iter().copied().filter(|i| !were.iter().any(|w| w.id == *i)).collect();
        let gone: Vec<&Had> = were.iter().filter(|w| !ids.contains(&w.id)).collect();
        let mut again = false;
        for id in new {
            let Some((_, at, was)) = self.plate_options(id) else { continue };
            if was.mid_crossing || was.hump.is_some() || was.dead_end.is_some() { continue }
            let arms = self.plate_streets(assets, id);
            if arms.len() < 3 { continue }
            let mut o = was.clone();
            // (made in the place of these)
            let far = arms.iter().map(|a| (a.0 - at).length()).fold(0.0, f64::max);
            let of: Vec<&&Had> = gone.iter().filter(|h| (h.at - at).length() < far + 5.0 && h.arms.iter().any(|x| arms.iter().any(|y| same_arm(x, y)))).collect();
            if let Some(h) = of.iter().find(|h| h.lights) && !o.lights { (o.lights, o.look) = (true, h.look.clone()) }
            // (as the types of its streets ask: run together with others it was not asked)
            let fresh = of.is_empty();
            let styles: Vec<crate::road_maker::JunctionStyle> = self.arms_of_plate(assets, id).iter().filter_map(|a| self.doc.as_ref()?.spline(a.key, a.id)).map(|s| self.road_styles.get(&s.file)).collect();
            if fresh && !o.lights && styles.iter().any(|s| s.lights) { (o.lights, o.look) = (true, self.medians.look_at(at)) }
            let every = (fresh && styles.iter().any(|s| s.crossings)) || (!fresh && of.iter().all(|h| h.all));
            let every_ramp = !fresh && of.iter().all(|h| h.all_ramps);
            for a in &arms {
                if !o.crossing_at(a.1) && (every || of.iter().any(|h| h.zebras.iter().any(|z| same_arm(z, a)))) { o.crossings.push(a.1) }
                if !o.gutter_at(a.1) && of.iter().any(|h| h.water.iter().any(|z| same_arm(z, a))) { o.gutters.push(a.1) }
                if !o.ramp_at(a.1) && (every_ramp || of.iter().any(|h| h.ramps.iter().any(|z| same_arm(z, a)))) { o.ramps.push(a.1) }
            }
            if o != was {
                self.junction_options.remove(&id);
                self.pending_options.insert(id, o);
                self.pending_rebuild.push(id);
                again = true;
            }
        }
        if again { self.rebuild_pending(assets) }
    }

    /// Whether a junction has traffic lights now, and None where it can have none (a roundabout,
    /// the end of a street, a crossing in the middle of one).
    pub fn lights_of(&self, k: TileKey, id: i64) -> Option<bool> {
        let file = &self.doc.as_ref()?.object(k, id)?.file;
        let sco = omsi_cfg::resolve_path(self.content_dir.as_deref()?, file);
        if crate::cjunction::is_creator_object(file) {
            type Known = std::collections::HashMap<std::path::PathBuf, Option<bool>>;
            thread_local!(static KNOWN: std::cell::RefCell<Known> = Default::default());
            return KNOWN.with(|m| *m.borrow_mut().entry(sco.clone()).or_insert_with(|| crate::cjunction::Junction::read(&sco).filter(|j| j.ring.is_none() && j.arms.len() > 2).map(|j| j.control == crate::cjunction::Control::Lights)));
        }
        if !is_own_junction(file) { return None }
        let o = self.junction_options.get(&id).cloned().unwrap_or_else(|| crate::junction::Options::read(&sco));
        (!o.mid_crossing && o.hump.is_none() && o.dead_end.is_none()).then_some(o.lights)
    }

    /// Traffic lights put up at a junction of whatever kind, or taken away. One undo step.
    pub fn set_lights(&mut self, assets: &mut Assets, k: TileKey, id: i64, on: bool) -> bool {
        if self.lights_of(k, id).is_none_or(|now| now == on) { return false }
        let Some(file) = self.doc.as_ref().and_then(|d| d.object(k, id)).map(|o| o.file.clone()) else { return false };
        let maker = crate::cjunction::is_creator_object(&file);
        let selected = self.selection().contains(&Sel::Object(k, id));
        self.history.begin(tr("Traffic lights", "Светофоры"));
        // (one of the street maker's: made one of the Roads tool's own, whose lights can be set)
        let own = if maker { self.adopt(assets, k, id) } else { Some(id) };
        let Some((own, (ok, _, mut o))) = own.and_then(|i| Some((i, self.plate_options(i)?))) else {
            if let Some(d) = self.doc.as_mut() { self.history.rollback(d) }
            self.error(tr("This junction cannot have traffic lights", "This junction cannot have traffic lights"));
            return false;
        };
        if selected && maker { self.set_selection(vec![Sel::Object(ok, own)]) }
        o.lights = on;
        if on { o.look = self.medians.look.clone() } else { o.plan = None }
        self.junction_options.remove(&own);
        self.pending_options.insert(own, o);
        self.pending_rebuild.push(own);
        self.rebuild_pending(assets);
        self.finish_step();
        self.toast(if on { tr("Traffic lights put up: click again to take them away", "Traffic lights put up: click again to take them away") } else { tr("Traffic lights taken away", "Traffic lights taken away") });
        true
    }

    /// The junction a click at `p` is for: the one it is on, or the nearest a few metres off.
    pub(super) fn lights_spot(&self, assets: &mut Assets, p: DVec2) -> Option<(TileKey, i64, DVec3, f64, bool)> {
        let doc = self.doc.as_ref()?;
        let mut best: Option<(f64, (TileKey, i64, DVec3, f64, bool))> = None;
        for (k, t) in &doc.tiles {
            for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file) || crate::cjunction::is_creator_object(&o.file)) {
                let at = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
                let off = (at - p).length();
                if off > 70.0 || best.is_some_and(|b| b.0 <= off) { continue }
                let Some(on) = self.lights_of(*k, o.id) else { continue };
                let arms = self.plate_streets(assets, o.id);
                if arms.len() < 3 { continue }
                let r = arms.iter().map(|a| (a.0 - at).length()).fold(0.0, f64::max);
                if off > r + 6.0 { continue }
                best = Some((off, (*k, o.id, at.extend(doc.ground(at)), r, on)));
            }
        }
        best.map(|b| b.1)
    }

    pub(super) fn lights_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor else { return };
        match self.lights_spot(assets, c.truncate()) {
            Some((k, id, _, _, on)) => { self.set_lights(assets, k, id, !on); }
            None => self.error(tr("Click on a junction of three streets or more", "Click on a junction of three streets or more")),
        }
    }
}
