//! What is done to a street with one click where it is: a hump or a dip, a garage entrance,
//! a dead end, a lane more or less; and the lanes of a junction joined with one another.

use super::lane_buttons::{Span, Which};
use super::*;
use crate::junction::hump::{Hump, Shape};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Does {
    Hump(Shape),
    Garage,
    /// The street's free end closed: with a kerb, or with a circle to turn round in.
    End(bool),
    Lane(Which, bool),
    /// Its footways taken off, the kerb left (true), or given back.
    Walk(bool),
    /// The lanes through a junction, joined in the settings beside the cards.
    Join,
}

/// The kinds of garage entrance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WayIn {
    /// A ramp laid over the kerb and the footway, which stay as they are.
    Over,
    /// The kerb and the footway brought down flat.
    Lowered,
    /// The street's asphalt going in between rounded kerbs, as a junction.
    Mouth,
    /// Trodden earth, on any street.
    Earth,
}

pub struct Tool {
    pub on: bool,
    pub does: Does,
    /// How wide a garage entrance is (m).
    pub wide: f64,
    /// What it is like, and how far it goes on into the plot (m).
    pub way_in: WayIn,
    pub into: f64,
    /// A lane goes on through the junctions while the street is the same.
    pub on_through: bool,
    /// A footway goes on the side clicked alone.
    pub one_side: bool,
    /// Where the junction clicked lies: made again, it has another number.
    pub at: Option<DVec2>,
}

impl Default for Tool {
    fn default() -> Tool {
        Tool { on: false, does: Does::Hump(Shape::Hump), wide: 3.0, way_in: WayIn::Lowered, into: 0.0, on_through: false, one_side: false, at: None }
    }
}

impl Tool {
    /// It is one of the lanes' cards.
    pub fn lanes(&self) -> bool {
        matches!(self.does, Does::Lane(..) | Does::Walk(_) | Does::Join)
    }
}

impl Editor {
    pub(super) fn street_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor.map(|c| c.truncate()) else { return };
        let roots = assets.roots();
        let road = |ed: &mut Editor| { let r = ed.road_at(c); if r.is_none() { ed.error(tr("Click on a street", "Click on a street")) } r };
        match self.street.does {
            Does::Hump(s) => if let Some((k, id, at)) = road(self) { self.insert_piece_at(assets, k, id, at, Some(Hump::new(s))); },
            Does::Garage if self.street.way_in == WayIn::Over => { self.driveway_at(assets, &roots, c, self.street.wide); }
            Does::Garage => match self.street_by(c) {
                Some((k, id, at)) => {
                    let e = crate::junction::kerbs::Entry { out: 0.0, right: true, wide: self.street.wide, kind: match self.street.way_in { WayIn::Mouth => crate::junction::kerbs::Kind::Road, WayIn::Earth => crate::junction::kerbs::Kind::Earth, _ => crate::junction::kerbs::Kind::Flat }, into: self.street.into };
                    self.insert_entrance(assets, k, id, at, c, e);
                }
                None => self.error(tr("No kerb with a footway here", "Здесь нет бордюра с тротуаром")),
            },
            Does::End(round) => if let Some((k, id, _)) = road(self) { self.dead_end_near(assets, k, id, c, if round { BULB } else { 0.0 }) },
            Does::Lane(which, add) => if let Some((k, id, _)) = road(self) {
                self.set_selection(vec![Sel::Spline(k, id)]);
                let span = if self.street.on_through { Span::Through } else { Span::Road };
                self.change_lanes(assets, &roots, which, add, span);
                self.new_types = true;
                self.select(None);
            },
            Does::Walk(off) => match self.street_by(c) {
                Some((k, id, at)) => {
                    let right = self.doc.as_ref().and_then(|d| d.spline(k, id)).is_some_and(|s| { let l = omsi_geometry::SplineCurve::from_map(s, tile_origin(k)); (c - l.point_at(at).truncate()).dot(roads::right(l.heading_at(at))) >= 0.0 });
                    let which = match (self.street.one_side, right) { (false, _) => Which::Both, (_, true) => Which::Right, _ => Which::Left };
                    self.set_selection(vec![Sel::Spline(k, id)]);
                    self.change_footways(assets, &roots, which, off, if self.street.on_through { Span::Through } else { Span::Road });
                    self.new_types = true;
                    self.select(None);
                }
                None => self.error(tr("Click on a street", "Click on a street")),
            },
            Does::Join => {
                self.street.at = self.plate_at(assets, c).map(|p| p.1.truncate());
                if self.street.at.is_none() { self.error(tr("Click on a junction. Several run together into one join their lanes by themselves", "Click on a junction. Several run together into one join their lanes by themselves")) }
            }
        }
        self.replan = true;
    }

    /// The street whose kerb or footway is clicked on, or which passes before the gate clicked on.
    fn street_by(&self, c: DVec2) -> Option<(TileKey, i64, f64)> {
        self.road_at(c).or_else(|| {
            let doc = self.doc.as_ref()?;
            let mut best: Option<(f64, (TileKey, i64, f64))> = None;
            for (k, t) in &doc.tiles {
                for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 4.0) {
                    let curve = omsi_geometry::SplineCurve::from_map(s, tile_origin(*k));
                    if (curve.point_at(s.length * 0.5).truncate() - c).length() > s.length * 0.5 + 25.0 { continue }
                    let n = (s.length / 0.5).ceil() as usize;
                    let Some((d, at)) = (1..n).map(|i| s.length * i as f64 / n as f64).map(|at| ((curve.point_at(at).truncate() - c).length(), at)).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
                    if d < 16.0 && best.is_none_or(|b| d < b.0) { best = Some((d, (*k, s.id, at))) }
                }
            }
            best.map(|b| b.1)
        })
    }

    /// The junction whose lanes are being joined.
    pub fn joined_junction(&self) -> Option<(TileKey, i64)> {
        let at = self.street.at.filter(|_| self.street.on && self.street.does == Does::Join)?;
        self.doc.as_ref()?.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(|o| (*k, o.id, tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])))).map(|(k, id, p)| ((p - at).length(), k, id)).filter(|x| x.0 < 3.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| (x.1, x.2))
    }

    /// The place the click would be at; and over the junction chosen, which lane leads where.
    pub(super) fn street_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera) {
        let Some(doc) = self.doc.as_ref() else { return };
        let size = (cam.distance * 0.006).clamp(0.25, 3.0) as f32;
        if self.street.does == Does::Join {
            let Some((_, id)) = self.joined_junction() else { return };
            let Some((_, view)) = self.lane_links.view.as_ref().filter(|v| v.0 == id) else { return };
            let chosen = self.junction_options.get(&id).and_then(|o| o.lanes.clone());
            let ways = view.ways(chosen.as_deref());
            let up = |p: DVec2| p.extend(doc.ground(p) + 0.6);
            for (i, a, j, b) in &ways {
                // (a colour for each arm the lanes come from)
                let c = [[0.35, 0.85, 1.0], [1.0, 0.72, 0.2], [0.55, 1.0, 0.5], [1.0, 0.5, 0.8], [0.8, 0.7, 1.0]][i % 5];
                let line: Vec<DVec3> = crate::junction::lane_curve(view.arms[*i].ins[*a], view.arms[*j].outs[*b]).into_iter().map(up).collect();
                shapes::ribbon(&mut x.overlay, cam, &line, size, [c[0], c[1], c[2], 0.85]);
                if let [.., p, q] = line.as_slice() {
                    let d = (*q - *p).truncate().normalize_or_zero();
                    let r = DVec2::new(d.y, -d.x);
                    let s = size as f64 * 3.0;
                    let v = |p: DVec2| OverlayPoint { pos: p.extend(q.z + 0.05), color: [c[0], c[1], c[2], 1.0] };
                    let q = q.truncate();
                    x.overlay.extend([v(q + d * s), v(q + r * s * 0.6), v(q - r * s * 0.6)]);
                }
            }
            return;
        }
        let Some(c) = self.cursor.filter(|_| self.cursor_in_view) else { return };
        let on = matches!(self.street.does, Does::Garage | Does::Walk(_)) || self.road_at(c.truncate()).is_some();
        shapes::disc(&mut x.overlay, cam, c + DVec3::Z * 0.4, size * 4.0, if on { [0.35, 0.95, 0.5, 0.75] } else { [1.0, 0.35, 0.25, 0.6] });
    }
}
