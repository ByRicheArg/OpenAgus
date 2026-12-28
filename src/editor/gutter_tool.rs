//! The tool for the channels the rain water crosses the streets in at a corner (see
//! [`crate::junction::gutter`]): a click by a junction puts one across the mouth of the street
//! it is nearest, or takes it away; and those of the whole map at once, along the main street of
//! each junction.

use super::zebra_tool::{paved, Spot};
use super::*;
use crate::junction::gutter;

impl Editor {
    /// The arms of a junction: their way out, where they end and how wide their roadway is.
    fn gutter_arms(&self, assets: &mut Assets, key: TileKey, id: i64, file: &str) -> Vec<(f64, DVec3, f64)> {
        let (Some(doc), Some(content)) = (self.doc.as_ref(), self.content_dir.as_deref()) else { return Vec::new() };
        let Some((abs, helpers)) = plate_helpers(content, assets, file) else { return Vec::new() };
        let arms = selection::arms_of(doc, &selection::helper_points(doc, key, id, abs, &helpers));
        arms.iter().map(|a| (a.out, a.pos, self.zebra_half(assets, a.pos.truncate()).unwrap_or(3.5) * 2.0)).collect()
    }

    /// Whether the arm has one now.
    fn has_gutter(&self, id: i64, file: &str, out: f64) -> bool {
        if crate::cjunction::is_creator_object(file) {
            let Some(content) = self.content_dir.as_deref() else { return false };
            return crate::cjunction::Junction::read(&omsi_cfg::resolve_path(content, file)).is_some_and(|j| j.arms.iter().any(|a| a.gutter && roads::signed_deg(a.heading - out).abs() < 10.0));
        }
        self.zebra_options(id, file).gutter_at(out)
    }

    /// The arm of a junction a click at `p` is for, and the line of the channel over its mouth.
    pub(super) fn gutter_spot(&self, assets: &mut Assets, p: DVec2) -> Option<(Spot, Option<(DVec3, DVec3)>)> {
        let mut s = self.zebra_spot(assets, p)?;
        let file = self.doc.as_ref()?.object(s.key, s.id)?.file.clone();
        let arms = self.gutter_arms(assets, s.key, s.id, &file);
        let n = (0..arms.len()).min_by(|a, b| roads::signed_deg(arms[*a].0 - s.out).abs().total_cmp(&roads::signed_deg(arms[*b].0 - s.out).abs()))?;
        s.on = self.has_gutter(s.id, &file, s.out);
        let outs: Vec<f64> = arms.iter().map(|a| a.0).collect();
        let line = gutter::beside(&outs, n).map(|(cw, ccw)| {
            let at = |i: usize, sg: f64| arms[i].1 + (roads::right(arms[i].0) * (sg * (arms[i].2 / 2.0 - gutter::HALF))).extend(0.0);
            (at(cw, -1.0), at(ccw, 1.0))
        });
        Some((s, line))
    }

    /// The tool's click.
    pub(super) fn gutter_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor else { return };
        let Some((s, line)) = self.gutter_spot(assets, c.truncate()) else { return self.error(tr("Click at a junction, on the street the water crosses", "Click at a junction, on the street the water crosses")) };
        if line.is_none() && !s.on {
            return self.error(tr("The water does not cross this street here: click on the street that comes in from the side", "The water does not cross this street here: click on the street that comes in from the side"));
        }
        let Some(file) = self.doc.as_ref().and_then(|d| d.object(s.key, s.id)).map(|o| o.file.clone()) else { return };
        if crate::cjunction::is_creator_object(&file) {
            self.history.begin(tr("Water channels at corners", "Water channels at corners"));
            let done = self.maker_gutter(assets, s.key, s.id, |a| if roads::signed_deg(a.heading - s.out).abs() < 10.0 { !s.on } else { a.gutter });
            self.finish_step();
            if done != Some(true) { return self.error(tr("This junction cannot be made again with it", "This junction cannot be made again with it")) }
        } else {
            let mut o = self.zebra_options(s.id, &file);
            o.gutters.retain(|h| roads::signed_deg(h - s.out).abs() >= 20.0);
            if !s.on { o.gutters.push(s.out) }
            self.set_junction_options(s.id, o);
        }
        self.insert_crossing.water_spot = None;
        self.toast(if s.on { tr("Water channel taken away", "Water channel taken away") } else { tr("Water channel put in: click it again to take it away", "Water channel put in: click it again to take it away") });
    }

    /// The channels of one of the street maker's junctions as `of` says of each arm. Inside an open
    /// history step. Whether it could be; None when nothing changes.
    pub(super) fn maker_gutter(&mut self, assets: &mut Assets, k: TileKey, id: i64, of: impl Fn(&crate::cjunction::Arm) -> bool) -> Option<bool> {
        let roots = assets.roots();
        let mut d = crate::cjunction::map::Draft::open(self.doc.as_ref()?, &roots, k, id)?;
        let was = d.junction.plan();
        let mut other = false;
        for a in &mut d.junction.arms {
            let on = of(a);
            if a.gutter != on { (a.gutter, other) = (on, true) }
        }
        if !other { return None }
        for (a, p) in d.junction.arms.iter_mut().zip(&was.arms) { a.length = a.length.or(Some(p.reach)) }
        Some(self.maker_put(assets, d, &was))
    }

    /// Every junction of the map with a paved main street given them along it, or all taken away.
    /// How many changed. One step.
    pub fn gutters_everywhere(&mut self, assets: &mut Assets, on: bool) -> usize {
        self.history.begin(tr("Water channels at corners", "Water channels at corners"));
        let mut done = 0;
        for (k, id, file, _) in self.zebra_plates() {
            let maker = crate::cjunction::is_creator_object(&file);
            let arms = self.gutter_arms(assets, k, id, &file);
            if arms.len() < 3 { continue }
            let mut want: Vec<f64> = Vec::new();
            if on {
                let streets: Vec<(f64, f64)> = arms.iter().map(|a| (a.0, a.2)).collect();
                let over = gutter::crossed(&streets);
                // (the street it runs along is paved)
                let along = (0..arms.len()).find(|i| !over.contains(i)).and_then(|i| { let doc = self.doc.as_ref()?; let (k, s, _) = selection::free_end_at(doc, arms[i].1.truncate())?; doc.spline(k, s).map(|s| s.file.clone()) });
                if over.is_empty() || along.is_some_and(|f| !paved(assets, &f)) { continue }
                want = over.iter().map(|i| arms[*i].0).collect();
            }
            let near = |h: f64| want.iter().any(|w| roads::signed_deg(w - h).abs() < 10.0);
            if maker {
                if self.maker_gutter(assets, k, id, |a| near(a.heading)) == Some(true) { done += 1 }
                continue;
            }
            let mut o = self.zebra_options(id, &file);
            if o.fork || o.mid_crossing || o.hump.is_some() || o.dead_end.is_some() { continue }
            if o.gutters.len() == want.len() && o.gutters.iter().all(|h| near(*h)) { continue }
            o.gutters = want;
            self.junction_options.insert(id, o.clone());
            self.pending_options.insert(id, o);
            self.pending_rebuild.push(id);
            done += 1;
        }
        self.rebuild_pending(assets);
        self.finish_step();
        self.toast(format!("{} {done}", tr("Junctions changed:", "Изменено перекрёстков:")));
        done
    }

    /// Where a click would put one.
    pub(super) fn gutter_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, w: f32) {
        let Some((s, line)) = self.insert_crossing.water_spot else { return };
        let color = if s.on { [1.0, 0.4, 0.4, 0.95] } else { [0.40, 0.75, 1.0, 0.95] };
        let r = (roads::right(s.out) * self.insert_crossing.half).extend(0.0);
        let (a, b) = line.unwrap_or((s.end - r, s.end + r));
        let up = DVec3::Z * 0.25;
        if line.is_some() || s.on {
            shapes::line(&mut x.overlay, cam, a + up, b + up, w * 4.0, color);
        } else {
            // (the water does not cross here)
            shapes::line(&mut x.overlay, cam, a + up, b + up, w * 1.2, [0.7, 0.7, 0.7, 0.8]);
        }
    }
}
