//! A pedestrian crossing put into a road between junctions, in one click: the road is cut
//! where it is clicked (as the knife cuts it), a few metres of it are taken out, and the gap is
//! filled by a plate of its own of the same road - a junction of two arms, see
//! [`crate::junction::Options::mid_crossing`] - with zebra bars across its middle, its kerbs
//! lowered there and a footpath across the carriageway joined to the footways on both sides.
//!
//! The plate is a scenery object, not a spline: openOMSI makes its cars give way to people
//! only where a footpath crosses a roadway's path *of the same object* (a person on it stops
//! the cars coming), so the lanes through the crossing and the footpath across them must be
//! one object's. The plate's spline helpers are where the road's two ends meet it, and its
//! lanes start and end where the road's lanes do, so the game links them as it links any
//! junction's. Optionally it gets lights that turn red for the cars only when somebody asks
//! ([`crate::signal_plan::Template::OnRequest`]), with their heads.
//!
//! It is one of openMapper's junctions: it is made again, given lights or taken out (made
//! again with no crossing: the road is joined across) in its properties as any is.

use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::doc::{tile_of, tile_origin, Sel, TileKey};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::roads;
use crate::signal_plan::{Layout, Template};

/// What the crossing tool lays.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Params {
    /// The tool is on: a click on a road puts a crossing in there.
    pub on: bool,
    /// With lights that turn red for the vehicles when somebody asks.
    pub lights: bool,
    /// Another of the Roads tool's tools was on the last frame (ticking one turns this off).
    pub others_were: bool,
    /// The tool puts up traffic lights instead, a click a junction.
    pub lamps: bool,
    /// The tool puts the rain water's channels across the streets at corners instead.
    pub water: bool,
    /// The tool puts ramps at the corners, either side of a street, instead.
    pub ramps: bool,
    pub(crate) water_spot: Option<(crate::editor::zebra_tool::Spot, Option<(DVec3, DVec3)>)>,
    pub(crate) lamp_spot: Option<(TileKey, i64, DVec3, f64, bool)>,
    /// Under the mouse: a junction's arm, or a place in a street; and half its roadway (m).
    pub(crate) spot: Option<crate::editor::zebra_tool::Spot>,
    pub(crate) street: Option<(DVec3, f64)>,
    pub(crate) half: f64,
    /// Asked for from a panel, done at the next tick.
    pub ask: Option<Ask>,
}

/// What a panel asks for: an arm (None: all of them) of one of the street maker's junctions, or
/// the junctions of the whole map; put on, or taken away.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    Arm(TileKey, i64, Option<f64>, bool),
    Map(crate::editor::zebra_tool::Which, bool),
    /// Traffic lights at one junction.
    Lights(TileKey, i64, bool),
    /// Water channels at all the map's corners, or none.
    Water(bool),
    /// Ramps at all the map's corners, or none.
    Ramps(bool),
}

/// How long the piece cut into the road is (m): the crossing in its middle, three metres
/// along, and room for the kerb to come down and back up either side.
pub const GAP: f64 = 6.0;

/// The options a crossing piece is made with: a crossing on the arm running out along `out`,
/// and the lights on request when wanted (their times as the assistant proposes them, the
/// crossing `width` m long).
pub fn piece_options(out: f64, other: f64, width: f64, lights: bool, left_hand: bool) -> crate::junction::Options {
    let layout = Layout { outs: vec![out, other], ways: None, walks: vec![(0, width)], left_hand };
    let plan = lights.then(|| crate::signal_plan::propose(&layout)).flatten().map(|mut c| {
        c.template = Template::OnRequest;
        c
    });
    crate::junction::Options { crossings: vec![out], mid_crossing: true, lights: plan.is_some(), plan, ..Default::default() }
}

/// How wide a road type's carriageway is (m), from its street lanes: the crossing's length.
pub(crate) fn carriageway(model: &crate::assets::SplineModel) -> f64 {
    let lanes: Vec<(f64, f64)> = model.def.paths.iter().filter(|p| p.kind == 0).map(|p| (p.start[0] as f64, p.width as f64)).collect();
    if lanes.is_empty() {
        return model.half_width as f64 * 2.0;
    }
    let lo = lanes.iter().map(|(x, w)| x - w / 2.0).fold(f64::MAX, f64::min);
    let hi = lanes.iter().map(|(x, w)| x + w / 2.0).fold(f64::MIN, f64::max);
    hi - lo + 1.0
}

impl Editor {
    /// The crossing tool's click: a crossing put into the road under the cursor.
    pub fn insert_crossing_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor else { return };
        let Some((k, id, at)) = self.road_at(c.truncate()) else {
            self.error(tr("No road there to cut", "Здесь нет дороги, которую можно разрезать"));
            return;
        };
        self.insert_crossing_at(assets, k, id, at);
    }

    /// A crossing put into spline `id` at `at` m along it, all of it one undo step: the road
    /// cut and [`GAP`] m of it taken out, the piece laid in the gap. The piece's IDCode.
    pub fn insert_crossing_at(&mut self, assets: &mut Assets, k: TileKey, id: i64, at: f64) -> Option<i64> {
        self.cut_in(assets, k, id, at, None, None)
    }

    /// The same with a hump, a raised crossing or a dip instead.
    pub fn insert_piece_at(&mut self, assets: &mut Assets, k: TileKey, id: i64, at: f64, hump: Option<crate::junction::hump::Hump>) -> Option<i64> {
        self.cut_in(assets, k, id, at, hump, None)
    }

    /// And an entrance into a garage or a yard on the side of the street `p` lies on.
    pub fn insert_entrance(&mut self, assets: &mut Assets, k: TileKey, id: i64, at: f64, p: DVec2, entry: crate::junction::kerbs::Entry) -> Option<i64> {
        let s = self.doc.as_ref()?.spline(k, id)?;
        let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(k));
        let out = roads::norm_deg(c.heading_at(at));
        let right = (p - c.point_at(at).truncate()).dot(roads::right(out)) > 0.0;
        self.cut_in(assets, k, id, at, None, Some(crate::junction::kerbs::Entry { out, right, ..entry }))
    }

    fn cut_in(&mut self, assets: &mut Assets, k: TileKey, id: i64, at: f64, hump: Option<crate::junction::hump::Hump>, entry: Option<crate::junction::kerbs::Entry>) -> Option<i64> {
        let gap = entry.map_or(GAP, |e| e.gap());
        let Some(doc) = self.doc.as_ref() else { return None };
        let file = doc.spline(k, id)?.file.clone();
        let (Some(content), asphalt) = (self.content_dir.clone(), self.asphalt.clone()) else {
            self.error(tr("The crossing's plate needs a content folder to be written into", "Для площадки перехода нужна папка контента"));
            return None;
        };
        let Some(model) = assets.spline_wait(&file, 3000).filter(|m| m.joinable() && !m.is_track()) else {
            self.error(tr("A crossing goes into a road, not a track or a path", "Переход ставится на дорогу, а не на путь или тропу"));
            return None;
        };
        let left_hand = doc.global.left_hand_traffic;
        let lights = self.insert_crossing.lights && hump.is_none() && entry.is_none();
        let near = doc.spline(k, id).map(|s| omsi_geometry::SplineCurve::from_map(s, tile_origin(k)).point_at(at).truncate())?;
        let doc = self.doc.as_mut()?;
        self.history.begin(tr("Insert crossing", "Вставить переход"));
        // (every tile round it: the pieces of road, the plate and its signal poles)
        let (lo, hi) = (tile_of(near - DVec2::splat(gap + 40.0)), tile_of(near + DVec2::splat(gap + 40.0)));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                if doc.tiles.contains_key(&(x, y)) {
                    self.history.touch_tile(doc, (x, y));
                }
            }
        }
        self.history.touch_global(doc);
        let look = if lights { self.medians.look.clone() } else { Default::default() };
        let made = (|| {
            let (Some(a), Some(b)) = doc.cut_at(k, id, at) else { return None };
            let a = doc.trim(a.0, a.1, a.2, gap / 2.0)?;
            let b = doc.trim(b.0, b.1, b.2, gap / 2.0)?;
            let arms = [crate::junction::Arm { key: a.0, id: a.1, at_end: a.2 }, crate::junction::Arm { key: b.0, id: b.1, at_end: b.2 }];
            // the ends either side of the gap, and the way each runs out of it
            let end = |arm: &crate::junction::Arm| -> Option<(DVec3, f64)> {
                let s = doc.spline(arm.key, arm.id)?;
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(arm.key));
                let l = if arm.at_end { s.length } else { 0.0 };
                Some((c.point_at(l), roads::norm_deg(if arm.at_end { c.heading_at(l) + 180.0 } else { c.heading_at(l) })))
            };
            let ((pa, out_a), (pb, out_b)) = (end(&arms[0])?, end(&arms[1])?);
            if (pa - pb).truncate().length() > gap * 1.5 {
                return None;
            }
            let opts = crate::junction::Options { look: look.clone(), ..piece_options(out_a, out_b, carriageway(&model), lights, left_hand) };
            // (no two places of a worn road alike)
            let hump = hump.map(|h| if h.worn() && h.seed == 0 { crate::junction::hump::Hump { seed: 1 + ((at * 37.0) as u32).wrapping_add(id as u32 * 131) % 99991, ..h } } else { h });
            let opts = match hump {
                Some(h) => crate::junction::Options { crossings: if h.shape == crate::junction::hump::Shape::Table { opts.crossings.clone() } else { Vec::new() }, hump: Some(h), ..opts },
                None => opts,
            };
            let opts = match entry {
                Some(e) => crate::junction::Options { crossings: Vec::new(), entry: Some(e), ..opts },
                None => opts,
            };
            crate::junction::make_with(doc, assets, &content, asphalt.as_deref(), (pa + pb) * 0.5, &arms, &opts).map_err(|e| log::warn!("crossing: {e}")).ok()
        })();
        let Some(doc) = self.doc.as_mut() else { return None };
        match made {
            Some(piece) => {
                self.history.commit();
                let pk = doc.tiles.iter().find(|(_, t)| t.tile.objects.iter().any(|o| o.id == piece)).map(|(k, _)| *k).unwrap_or(k);
                self.set_selection(vec![Sel::Object(pk, piece)]);
                if entry.is_some() {
                    self.toast(tr("Entrance put in: click on it with Select to change it or take it out", "Entrance put in: click on it with Select to change it or take it out"));
                } else if hump.is_none() {
                    self.toast(tr("Crossing put in: cars give way to people on it", "Переход вставлен: машины уступают людям на нём"));
                }
                Some(piece)
            }
            None => {
                self.history.rollback(doc);
                self.error(if entry.is_some() { tr("There is no room for it here: it needs a kerb with a footway, and a few metres of street without a junction", "There is no room for it here: it needs a kerb with a footway, and a few metres of street without a junction") } else if hump.is_some() { tr("There is no room for it here: too near the road's end or a junction", "Здесь нет места: слишком близко к концу дороги или перекрёстку") } else { tr("There is no room for a crossing here: too near the road's end or a junction", "Здесь нет места для перехода: слишком близко к концу дороги или перекрёстку") });
                None
            }
        }
    }
}

#[cfg(test)]
mod tests;
