//! The tool for the ramps at street corners (see [`crate::junction::kerbs`]): a click by a
//! junction brings down both kerbs of the street it is nearest, where its zebra crossing is or
//! would be, or puts them back; and those of the whole map at once.

use super::zebra_tool::Spot;
use super::*;

impl Editor {
    fn has_ramps(&self, id: i64, file: &str, out: f64) -> bool {
        if crate::cjunction::is_creator_object(file) {
            let Some(content) = self.content_dir.as_deref() else { return false };
            return crate::cjunction::Junction::read(&omsi_cfg::resolve_path(content, file)).is_some_and(|j| j.arms.iter().any(|a| a.ramp && roads::signed_deg(a.heading - out).abs() < 10.0));
        }
        self.zebra_options(id, file).ramp_at(out)
    }

    /// The arm of a junction a click at `p` is for.
    pub(super) fn ramp_spot(&self, assets: &mut Assets, p: DVec2) -> Option<Spot> {
        let mut s = self.zebra_spot(assets, p).filter(|s| !s.piece)?;
        let file = self.doc.as_ref()?.object(s.key, s.id)?.file.clone();
        s.on = self.has_ramps(s.id, &file, s.out);
        Some(s)
    }

    pub(super) fn ramp_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor else { return };
        let Some(s) = self.ramp_spot(assets, c.truncate()) else { return self.error(tr("Click at a junction, on the street the ramps lead over", "Click at a junction, on the street the ramps lead over")) };
        let Some(file) = self.doc.as_ref().and_then(|d| d.object(s.key, s.id)).map(|o| o.file.clone()) else { return };
        if crate::cjunction::is_creator_object(&file) {
            self.history.begin(name());
            let done = self.maker_ramps(assets, s.key, s.id, |a| if roads::signed_deg(a.heading - s.out).abs() < 10.0 { !s.on } else { a.ramp });
            self.finish_step();
            if done != Some(true) { return self.error(tr("This junction cannot be made again with it", "This junction cannot be made again with it")) }
        } else {
            let mut o = self.zebra_options(s.id, &file);
            o.ramps.retain(|h| roads::signed_deg(h - s.out).abs() >= 20.0);
            if !s.on { o.ramps.push(s.out) }
            self.set_junction_options(s.id, o);
        }
        self.insert_crossing.spot = None;
        self.toast(if s.on { tr("Ramps taken away", "Ramps taken away") } else { tr("Ramps put at both kerbs: click again to take them away", "Ramps put at both kerbs: click again to take them away") });
    }

    /// The ramps of one of the street maker's junctions as `of` says of each arm. Inside an open
    /// history step. Whether it could be; None when nothing changes.
    fn maker_ramps(&mut self, assets: &mut Assets, k: TileKey, id: i64, of: impl Fn(&crate::cjunction::Arm) -> bool) -> Option<bool> {
        let roots = assets.roots();
        let mut d = crate::cjunction::map::Draft::open(self.doc.as_ref()?, &roots, k, id)?;
        let was = d.junction.plan();
        let mut other = false;
        for a in &mut d.junction.arms {
            let on = of(a);
            if a.ramp != on { (a.ramp, other) = (on, true) }
        }
        if !other { return None }
        for (a, p) in d.junction.arms.iter_mut().zip(&was.arms) { a.length = a.length.or(Some(p.reach)) }
        Some(self.maker_put(assets, d, &was))
    }

    /// Every street into the junctions of the map given its ramps, or all taken away. How many
    /// junctions changed. One step.
    pub fn ramps_everywhere(&mut self, assets: &mut Assets, on: bool) -> usize {
        self.history.begin(name());
        let mut done = 0;
        for (k, id, file, _) in self.zebra_plates() {
            if crate::cjunction::is_creator_object(&file) {
                if self.maker_ramps(assets, k, id, |_| on) == Some(true) { done += 1 }
                continue;
            }
            let mut o = self.zebra_options(id, &file);
            if o.fork || o.is_piece() { continue }
            let outs: Vec<f64> = self.plate_streets(assets, id).iter().map(|a| a.1).collect();
            if outs.len() < 3 { continue }
            let want = if on { outs } else { Vec::new() };
            if o.ramps.len() == want.len() && want.iter().all(|h| o.ramp_at(*h)) { continue }
            o.ramps = want;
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

    /// Where a click would put them.
    pub(super) fn ramp_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, w: f32) {
        let Some(s) = self.insert_crossing.spot else { return };
        let color = if s.on { [1.0, 0.4, 0.4, 0.95] } else { [1.0, 0.82, 0.25, 0.95] };
        let (r, d, up) = (roads::right(s.out).extend(0.0), roads::dir(s.out).extend(0.0), DVec3::Z * 0.3);
        for sg in [-1.0, 1.0] {
            let at = s.end - d * 2.0 + r * (sg * self.insert_crossing.half) + up;
            shapes::line(&mut x.overlay, cam, at - d * 0.9, at + d * 0.9, w * 4.0, color);
            shapes::line(&mut x.overlay, cam, at, at + r * (sg * 1.4), w * 2.0, color);
        }
    }
}

fn name() -> &'static str {
    tr("Ramps at corners", "Ramps at corners")
}
