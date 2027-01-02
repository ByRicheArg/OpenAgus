//! The zebra crossing tool: a click by a junction puts one over the street it is nearest, on
//! whatever kind of junction, or takes away the one that is there; a click further along a
//! street cuts one into it (see [`crate::crossing_insert`]). And all of a map's at once.

use super::*;

/// How near the end of a junction's arm a click is taken to mean the junction (m): nearer than
/// that no piece can be cut into the street.
const BESIDE: f64 = 6.0;

/// The arm of a junction a click is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub key: TileKey,
    pub id: i64,
    /// Its way out of the junction (degrees), and where its street ends.
    pub out: f64,
    pub end: DVec3,
    /// It has one now.
    pub on: bool,
    /// A piece cut into a street, all of which is the crossing.
    pub(super) piece: bool,
}

/// Which junctions of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Those with traffic lights.
    Lights,
    All,
}

impl Editor {
    pub(super) fn zebra_plates(&self) -> Vec<(TileKey, i64, String, DVec2)> {
        let Some(doc) = self.doc.as_ref() else { return Vec::new() };
        doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file) || crate::cjunction::is_creator_object(&o.file)).map(move |o| (*k, o.id, o.file.clone(), tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])))).collect()
    }

    pub(super) fn zebra_options(&self, id: i64, file: &str) -> crate::junction::Options {
        let read = || self.content_dir.as_ref().map(|c| crate::junction::Options::read(&omsi_cfg::resolve_path(c, file))).unwrap_or_default();
        self.junction_options.get(&id).cloned().unwrap_or_else(read)
    }

    /// Half the roadway of the street that ends at `e` (m).
    pub(super) fn zebra_half(&self, assets: &mut Assets, e: DVec2) -> Option<f64> {
        let doc = self.doc.as_ref()?;
        let (k, id, _) = selection::free_end_at(doc, e)?;
        Some(crate::crossing_insert::carriageway(&*assets.spline_wait(&doc.spline(k, id)?.file, 2000)?) / 2.0)
    }

    /// The junction's arm a click at `p` is for.
    pub(super) fn zebra_spot(&self, assets: &mut Assets, p: DVec2) -> Option<Spot> {
        let (doc, content) = (self.doc.as_ref()?, self.content_dir.as_deref()?);
        let mut best: Option<(f64, Spot)> = None;
        for (key, id, file, at) in self.zebra_plates() {
            if (at - p).length() > 90.0 { continue }
            let Some((abs, helpers)) = plate_helpers(content, assets, &file) else { continue };
            let arms = selection::arms_of(doc, &selection::helper_points(doc, key, id, abs, &helpers));
            let maker = crate::cjunction::is_creator_object(&file);
            let opts = if maker { Default::default() } else { self.zebra_options(id, &file) };
            if opts.entry.is_some() || opts.hump.is_some() || opts.dead_end.is_some() || arms.len() < 2 || (arms.len() == 2 && !opts.mid_crossing) { continue }
            let middle = arms.iter().map(|a| a.pos.truncate()).sum::<DVec2>() / arms.len() as f64;
            for a in &arms {
                let e = a.pos.truncate();
                // (on the arm: between the junction's middle and its street's end, or a little
                // past it)
                let half = self.zebra_half(assets, e).unwrap_or(5.0) + 1.0;
                let off = roads::dist_to_segment(p, middle, e);
                let past = (p - e).dot(roads::dir(a.out));
                if !(off < half || (past.abs() < BESIDE && (p - e).dot(roads::right(a.out)).abs() < half)) { continue }
                let d = (p - e).length();
                if best.is_none_or(|b| d < b.0) {
                    let on = if maker { self.maker_zebras(key, id).is_some_and(|z| z.iter().any(|z| z.1 && roads::signed_deg(z.0 - a.out).abs() < 10.0)) } else { opts.mid_crossing || opts.crossing_at(a.out) };
                    best = Some((d, Spot { key, id, out: a.out, end: a.pos, on, piece: opts.mid_crossing }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The tool's click.
    pub fn zebra_click(&mut self, assets: &mut Assets) {
        if self.insert_crossing.water { return self.gutter_click(assets) }
        if self.insert_crossing.ramps { return self.ramp_click(assets) }
        if self.insert_crossing.lamps { return self.lights_click(assets) }
        let Some(c) = self.cursor else { return };
        let Some(s) = self.zebra_spot(assets, c.truncate()) else { return self.insert_crossing_click(assets) };
        self.zebra_at(assets, s);
        self.insert_crossing.spot = None;
    }

    /// One put on the arm, or taken away from it. One undo step.
    pub(super) fn zebra_at(&mut self, assets: &mut Assets, s: Spot) -> bool {
        let Some(file) = self.doc.as_ref().and_then(|d| d.object(s.key, s.id)).map(|o| o.file.clone()) else { return false };
        let near = |h: f64| roads::signed_deg(h - s.out).abs() < 10.0;
        if crate::cjunction::is_creator_object(&file) {
            self.history.begin(tr("Zebra crossings", "Пешеходные переходы"));
            let done = self.maker_zebra(assets, s.key, s.id, !s.on, |a| near(a.heading));
            if done != Some(true) {
                // (no room for it as it is laid out: made a junction of the Roads tool's own, whose
                // streets give way to it)
                let new = if s.on { None } else { self.adopt(assets, s.key, s.id) };
                let Some(new) = new else {
                    if let Some(d) = self.doc.as_mut() { self.history.rollback(d) }
                    self.error(tr("There is no room for a crossing here: too near the road's end or a junction", "Здесь нет места для перехода: слишком близко к концу дороги или перекрёстку"));
                    return false;
                };
                let file = self.doc.as_ref().and_then(|d| d.tiles.values().flat_map(|t| &t.tile.objects).find(|o| o.id == new)).map(|o| o.file.clone()).unwrap_or_default();
                let mut o = self.zebra_options(new, &file);
                o.crossings.push(s.out);
                self.pending_options.insert(new, o);
                self.pending_rebuild.push(new);
                self.rebuild_pending(assets);
            }
            self.finish_step();
        } else if s.piece {
            // (the piece goes, and the street is joined again)
            self.select(None);
            self.set_junction_options(s.id, Default::default());
        } else {
            let mut o = self.zebra_options(s.id, &file);
            o.crossings.retain(|h| roads::signed_deg(h - s.out).abs() >= 20.0);
            if !s.on { o.crossings.push(s.out) }
            self.set_junction_options(s.id, o);
        }
        self.toast(if s.on { tr("Zebra crossing taken away", "Zebra crossing taken away") } else { tr("Zebra crossing put in: click it again to take it away", "Zebra crossing put in: click it again to take it away") });
        true
    }

    /// What a panel asked for.
    pub(super) fn zebra_tick(&mut self, assets: &mut Assets) {
        use crate::crossing_insert::Ask;
        match self.insert_crossing.ask.take() {
            Some(Ask::Arm(k, id, out, on)) => self.set_maker_zebra(assets, k, id, out, on),
            Some(Ask::Map(which, on)) => { self.zebras_everywhere(assets, which, on); }
            Some(Ask::Lights(k, id, on)) => { self.set_lights(assets, k, id, on); }
            Some(Ask::Water(on)) => { self.gutters_everywhere(assets, on); }
            Some(Ask::Ramps(on)) => { self.ramps_everywhere(assets, on); }
            None => {}
        }
    }

    /// The arm of one of the street maker's junctions, from its properties.
    fn set_maker_zebra(&mut self, assets: &mut Assets, k: TileKey, id: i64, out: Option<f64>, on: bool) {
        match out {
            Some(h) => {
                let spot = Spot { key: k, id, out: h, end: DVec3::ZERO, on: !on, piece: false };
                self.zebra_at(assets, spot);
            }
            None => {
                self.history.begin(tr("Zebra crossings", "Пешеходные переходы"));
                if self.maker_zebra(assets, k, id, on, |_| true) == Some(false) {
                    self.error(tr("There is no room for a crossing here: too near the road's end or a junction", "Здесь нет места для перехода: слишком близко к концу дороги или перекрёстку"));
                }
                self.finish_step();
            }
        }
    }

    /// Every street into the junctions of the map given its zebra crossing, or all taken away;
    /// streets of earth get none. How many junctions changed, and how many had no room. One step.
    pub fn zebras_everywhere(&mut self, assets: &mut Assets, which: Which, on: bool) -> (usize, usize) {
        let Some(content) = self.content_dir.clone() else { return (0, 0) };
        let (mut done, mut left) = (0, 0);
        self.history.begin(tr("Zebra crossings", "Пешеходные переходы"));
        for (k, id, file, _) in self.zebra_plates() {
            if crate::cjunction::is_creator_object(&file) {
                let Some(j) = crate::cjunction::Junction::read(&omsi_cfg::resolve_path(&content, &file)) else { continue };
                if which == Which::Lights && j.control != crate::cjunction::Control::Lights { continue }
                let bare: Vec<bool> = j.arms.iter().map(|a| on && !paved(assets, &a.road)).collect();
                let outs: Vec<f64> = j.arms.iter().map(|a| a.heading).collect();
                match self.maker_zebra(assets, k, id, on, |a| outs.iter().zip(&bare).any(|(h, b)| !b && roads::signed_deg(h - a.heading).abs() < 0.5)) {
                    Some(true) => done += 1,
                    Some(false) => left += 1,
                    None => {}
                }
                continue;
            }
            let mut o = self.zebra_options(id, &file);
            if o.fork || o.mid_crossing || o.hump.is_some() || o.dead_end.is_some() || (which == Which::Lights && !o.lights) { continue }
            let arms = self.arms_of_plate(assets, id);
            if arms.len() < 3 { continue }
            let was = o.crossings.clone();
            o.crossings.clear();
            for a in arms.iter().filter(|_| on) {
                let Some(s) = self.doc.as_ref().and_then(|d| d.spline(a.key, a.id)) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(a.key));
                let out = roads::norm_deg(if a.at_end { c.heading_at(s.length) + 180.0 } else { c.heading_at(0.0) });
                if paved(assets, &s.file) { o.crossings.push(out) }
            }
            if was.len() == o.crossings.len() && o.crossings.iter().all(|h| was.iter().any(|w| roads::signed_deg(w - h).abs() < 1.0)) { continue }
            self.junction_options.insert(id, o.clone());
            self.pending_options.insert(id, o);
            self.pending_rebuild.push(id);
            done += 1;
        }
        self.rebuild_pending(assets);
        self.finish_step();
        let text = format!("{} {done}{}", tr("Junctions changed:", "Изменено перекрёстков:"), if left > 0 { format!(" · {} {left}", tr("no room for:", "не нашлось места для:")) } else { String::new() });
        if done > 0 || left == 0 { self.toast(text) } else { self.error(text) }
        (done, left)
    }

    /// Where a click would put one, or what it would take away.
    pub(super) fn plan_zebra(&mut self, assets: &mut Assets) {
        self.insert_crossing.water_spot = if self.insert_crossing.water { self.cursor.and_then(|c| self.gutter_spot(assets, c.truncate())) } else { None };
        if self.insert_crossing.water {
            (self.insert_crossing.spot, self.insert_crossing.street, self.insert_crossing.lamp_spot) = (None, None, None);
            self.insert_crossing.half = self.insert_crossing.water_spot.and_then(|s| self.zebra_half(assets, s.0.end.truncate())).unwrap_or(3.0);
            return;
        }
        if self.insert_crossing.ramps {
            (self.insert_crossing.street, self.insert_crossing.lamp_spot) = (None, None);
            self.insert_crossing.spot = self.cursor.and_then(|c| self.ramp_spot(assets, c.truncate()));
            self.insert_crossing.half = self.insert_crossing.spot.and_then(|s| self.zebra_half(assets, s.end.truncate())).unwrap_or(3.0);
            return;
        }
        self.insert_crossing.lamp_spot = if self.insert_crossing.lamps { self.cursor.and_then(|c| self.lights_spot(assets, c.truncate())) } else { None };
        if self.insert_crossing.lamps {
            (self.insert_crossing.spot, self.insert_crossing.street) = (None, None);
            return;
        }
        self.insert_crossing.spot = self.cursor.and_then(|c| self.zebra_spot(assets, c.truncate()));
        self.insert_crossing.half = self.insert_crossing.spot.and_then(|s| self.zebra_half(assets, s.end.truncate())).unwrap_or(3.0);
        self.insert_crossing.street = if self.insert_crossing.spot.is_some() { None } else {
            self.cursor.and_then(|c| self.road_at(c.truncate())).and_then(|(k, id, at)| {
                let s = self.doc.as_ref()?.spline(k, id)?;
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(k));
                if let Some(m) = assets.spline(&s.file) { self.insert_crossing.half = crate::crossing_insert::carriageway(&m) / 2.0 }
                Some((c.point_at(at), c.heading_at(at)))
            })
        };
    }

    pub(super) fn zebra_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, w: f32) {
        if self.insert_crossing.water { return self.gutter_extras(x, cam, w) }
        if self.insert_crossing.ramps { return self.ramp_extras(x, cam, w) }
        if let Some((_, _, at, r, on)) = self.insert_crossing.lamp_spot.filter(|_| self.insert_crossing.lamps) {
            let color = if on { [1.0, 0.4, 0.4, 0.95] } else { [0.45, 0.95, 0.5, 0.95] };
            let p = |i: usize| at + (roads::dir(i as f64 * 7.5) * r).extend(0.3);
            for i in 0..48 { shapes::line(&mut x.overlay, cam, p(i), p(i + 1), w * 1.6, color) }
            return;
        }
        let (at, out, on) = match (&self.insert_crossing.spot, self.insert_crossing.street) {
            (Some(s), _) => (s.end - if s.piece { DVec3::ZERO } else { (roads::dir(s.out) * 2.0).extend(0.0) }, s.out, s.on),
            (None, Some((p, h))) => (p, h, false),
            _ => return,
        };
        let color = if on { [1.0, 0.4, 0.4, 0.95] } else { [0.95, 0.95, 0.95, 0.95] };
        let (d, r) = (roads::dir(out).extend(0.0), roads::right(out).extend(0.0));
        let half = self.insert_crossing.half.max(2.0);
        let mut q = -half + 0.25;
        while q < half {
            let c = at + r * q + DVec3::Z * 0.25;
            shapes::line(&mut x.overlay, cam, c - d * 1.5, c + d * 1.5, w * 1.6, color);
            q += 1.0;
        }
    }
}

/// Whether a street is paved: nobody paints a crossing on earth.
pub(super) fn paved(assets: &mut Assets, file: &str) -> bool {
    let words = ["dirt", "tierra", "gravel", "erde", "sandweg", "dreck", "earth"];
    let bare = |t: &str| { let t = t.to_lowercase(); words.iter().any(|w| t.contains(w)) };
    if bare(file.rsplit(['\\', '/']).next().unwrap_or(file)) { return false }
    // (by the picture under its lanes)
    let Some(m) = assets.spline_wait(file, 3000) else { return true };
    let Some(lane) = m.def.paths.iter().find(|p| p.kind == 0) else { return true };
    let under = m.def.profiles.iter().find(|p| p.points.windows(2).any(|w| w[0].x <= lane.start[0] && w[1].x >= lane.start[0]));
    !under.and_then(|p| m.def.textures.get(p.texture as usize)).is_some_and(|t| bare(&t.file))
}
