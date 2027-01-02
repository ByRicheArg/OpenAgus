//! A street already laid brought lower or higher with a key, step by step: it keeps the height of
//! the junctions at its ends and eases down (up) between them, and the ground goes with it.

use super::*;

/// The steepest it gets (rise per metre) where there is no more room for it to ease out.
const STEEPEST: f64 = 0.12;

/// How much of the change there is `s` along a street `total` long that eases over `l` metres at
/// the ends that are held, and how fast that changes.
fn part(s: f64, total: f64, l: [f64; 2]) -> (f64, f64) {
    let ease = |x: f64, l: f64| if l <= 0.0 || x >= l { (1.0, 0.0) } else { let t = (x / l).clamp(0.0, 1.0); (t * t * (3.0 - 2.0 * t), 6.0 * t * (1.0 - t) / l) };
    let ((a, da), (b, db)) = (ease(s, l[0]), ease(total - s, l[1]));
    (a * b, da * b - a * db)
}

impl Editor {
    /// A street (not a track, not a path) is among what is selected.
    pub fn street_selected(&self, assets: &mut Assets) -> bool {
        let Some(doc) = self.doc.as_ref() else { return false };
        self.selection().iter().any(|s| matches!(s, Sel::Spline(k, id) if doc.spline(*k, *id).is_some_and(|s| assets.spline(&s.file).is_some_and(|m| m.joinable() && !m.is_track()))))
    }

    /// The selected streets, each whole from junction to junction, `dz` metres higher (lower).
    /// One step to undo.
    pub fn step_streets(&mut self, assets: &mut Assets, dz: f64) -> bool {
        let picked: Vec<(TileKey, i64)> = self.selection().into_iter().filter_map(|s| if let Sel::Spline(k, id) = s { Some((k, id)) } else { None }).collect();
        let grade = (self.bridges.steep / 100.0).max(0.01);
        // each street once: its pieces, how long it is, where it eases, how far off it lies then
        let mut streets: Vec<((TileKey, i64), f64, [f64; 2], f64)> = Vec::new();
        let mut seen: std::collections::HashSet<i64> = Default::default();
        for (k, id) in &picked {
            let Some(doc) = self.doc.as_ref() else { return false };
            if seen.contains(id) || !doc.spline(*k, *id).is_some_and(|s| assets.spline(&s.file).is_some_and(|m| m.joinable() && !m.is_track())) { continue }
            let chain = crate::pocket::chain_of(doc, *k, *id);
            seen.extend(chain.iter().map(|c| c.1));
            let curve = |c: &(TileKey, i64, f64)| doc.spline(c.0, c.1).map(|s| (omsi_geometry::SplineCurve::from_map(s, tile_origin(c.0)), s.length));
            let (Some((first, _)), Some((last, ll))) = (chain.first().and_then(&curve), chain.last().and_then(&curve)) else { continue };
            let total = chain.last().map_or(0.0, |c| c.2) + ll;
            let (a, b) = (first.point_at(0.0), last.point_at(ll));
            let held = [self.known_joint(a.truncate()), self.known_joint(b.truncate())];
            let Some(mid) = chain.iter().rev().find(|c| c.2 <= total / 2.0).and_then(|c| curve(c).map(|x| x.0.point_at(total / 2.0 - c.2))) else { continue };
            let off = if held == [false; 2] { dz } else { mid.z - (a.z + b.z) / 2.0 + dz };
            let room = if held == [true; 2] { total / 2.0 } else { total };
            let ease = (off.abs().max(dz.abs()) * 1.5 / grade).max(12.0).min(room);
            if held.contains(&true) && off.abs() * 1.5 / ease.max(0.1) > STEEPEST && off.abs() > (off - dz).abs() {
                self.error(tr("This street is too short to go any further: it would be too steep at its junctions", "This street is too short to go any further: it would be too steep at its junctions"));
                continue;
            }
            streets.push(((*k, *id), total, held.map(|h| if h { ease } else { 0.0 }), off));
        }
        if streets.is_empty() { return false }
        self.history.begin(tr("Height of a road", "Высота дороги"));
        let mut ids: std::collections::HashSet<i64> = Default::default();
        let Some(doc) = self.doc.as_mut() else { return false };
        for k in doc.tiles.keys().copied().collect::<Vec<_>>() { self.history.touch_tile(doc, k) }
        self.history.touch_global(doc);
        for ((k, id), total, ease, _) in &streets {
            // cut where it stops easing, or taken to end there where it is cut nearby already
            let mut ease = *ease;
            for n in [1, 0] {
                if ease[n] <= 0.0 { continue }
                let at = if n == 0 { ease[0] } else { total - ease[1] };
                let chain = crate::pocket::chain_of(doc, *k, *id);
                let near = chain.iter().map(|c| c.2).filter(|s| *s > 4.0 && total - s > 4.0).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).filter(|s| (s - at).abs() < 7.0);
                let at = match near {
                    Some(s) => s,
                    None => {
                        if let Some((k, id, s0)) = chain.iter().rev().find(|c| c.2 <= at) { doc.split_spline(*k, *id, at - s0); }
                        at
                    }
                };
                ease[n] = if n == 0 { at } else { total - at };
            }
            for (k, id, at) in crate::pocket::chain_of(doc, *k, *id) {
                let Some(t) = doc.tiles.get_mut(&k) else { continue };
                let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == id) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(k));
                let of = |x: f64| { let (f, d) = part(at + x, *total, ease); (c.point_at(x).z + dz * f, c.slope_at(x) + dz * d) };
                let ((z0, m0), (z1, m1)) = (of(0.0), of(s.length));
                s.pos[2] = z0;
                (s.is_h, s.delta_h, s.grad_start, s.grad_end) = (true, Some(z1 - z0), m0 * 100.0, m1 * 100.0);
                t.touch_content();
                ids.insert(id);
            }
        }
        // (near the ground earth alone: no walls beside a street a little lower than it was)
        let was = self.bridges.build;
        if streets.iter().all(|s| s.3.abs() < self.bridges.from) && was == bridges::Build::Auto { self.bridges.build = bridges::Build::Embankment }
        self.dress(assets, &ids);
        self.bridges.build = was;
        self.finish_step();
        self.set_selection(picked.into_iter().filter(|p| self.doc.as_ref().is_some_and(|d| d.spline(p.0, p.1).is_some())).map(|p| Sel::Spline(p.0, p.1)).collect());
        let off = streets[0].3;
        self.toast(format!("{} {off:+.2} m", tr("Height of the street in its middle:", "Height of the street in its middle:")));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_eases_at_the_ends_that_are_held() {
        assert_eq!(part(0.0, 100.0, [20.0, 30.0]).0, 0.0);
        assert_eq!(part(50.0, 100.0, [20.0, 30.0]), (1.0, 0.0));
        assert_eq!(part(100.0, 100.0, [20.0, 30.0]).0, 0.0);
        assert_eq!(part(0.0, 100.0, [0.0, 30.0]).0, 1.0);
        assert!(part(80.0, 100.0, [20.0, 30.0]).1 < 0.0);
    }

    #[test]
    fn a_street_goes_down_between_its_junctions() {
        let (mut ed, mut a, d) = super::super::median_tests::drawn("streetdown", 2.0, true, &[(false, [(40., 150.), (270., 150.)]), (false, [(90., 260.), (90., 40.)]), (false, [(220., 260.), (220., 40.)])], false);
        let z = |ed: &Editor, x: f64| { let (k, id, at) = ed.road_at(DVec2::new(x, 150.)).unwrap(); omsi_geometry::SplineCurve::from_map(ed.doc.as_ref().unwrap().spline(k, id).unwrap(), tile_origin(k)).point_at(at).z };
        let (k, id, _) = ed.road_at(DVec2::new(155., 150.)).unwrap();
        let was = [z(&ed, 101.), z(&ed, 155.), z(&ed, 209.)];
        ed.set_tool(Tool::Select);
        ed.set_selection(vec![Sel::Spline(k, id)]);
        assert!(ed.street_selected(&mut a));
        for _ in 0..4 {
            assert!(ed.step_streets(&mut a, -0.25), "{:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
            for _ in 0..3 { super::super::median_tests::settle(&mut ed, &mut a) }
        }
        let now = [z(&ed, 101.), z(&ed, 155.), z(&ed, 209.)];
        assert!((now[1] - was[1] + 1.0).abs() < 0.03, "{was:?} {now:?}");
        assert!((now[0] - was[0]).abs() < 0.12 && (now[2] - was[2]).abs() < 0.12, "{was:?} {now:?}");
        // the ground went with it, and it is driven as before
        let doc = ed.doc.as_ref().unwrap();
        for x in [130., 155., 180.] { assert!(doc.ground(DVec2::new(x, 150.)) < z(&ed, x), "{x}: {} {}", doc.ground(DVec2::new(x, 150.)), z(&ed, x)) }
        let (far, bad) = super::super::tour_tests::drive(&ed, &mut a, &d.join("content"));
        assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
        super::super::gutter_tests::look(&mut ed, &mut a, &d, "calle_baja", (155., 150.), 70., 20., 24.);
        // no deeper than it can ease out of
        ed.set_selection(vec![Sel::Spline(k, id)]);
        for _ in 0..40 { ed.step_streets(&mut a, -0.25); }
        let deep = was[1] - z(&ed, 155.);
        assert!((2.0..6.0).contains(&deep), "{deep}");
        for _ in 0..5 { ed.undo(); }
        assert!(z(&ed, 155.) > was[1] - deep + 0.9);
        let _ = std::fs::remove_dir_all(d);
    }
}
