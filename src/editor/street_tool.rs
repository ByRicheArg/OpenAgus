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
    /// The lanes through a junction, joined in the settings beside the cards.
    Join,
}

pub struct Tool {
    pub on: bool,
    pub does: Does,
    /// How wide a garage entrance is (m).
    pub wide: f64,
    /// A lane goes on through the junctions while the street is the same.
    pub on_through: bool,
    /// Where the junction clicked lies: made again, it has another number.
    pub at: Option<DVec2>,
}

impl Default for Tool {
    fn default() -> Tool {
        Tool { on: false, does: Does::Hump(Shape::Hump), wide: 3.0, on_through: false, at: None }
    }
}

impl Tool {
    /// It is one of the lanes' cards.
    pub fn lanes(&self) -> bool {
        matches!(self.does, Does::Lane(..) | Does::Join)
    }
}

impl Editor {
    pub(super) fn street_click(&mut self, assets: &mut Assets) {
        let Some(c) = self.cursor.map(|c| c.truncate()) else { return };
        let roots = assets.roots();
        let road = |ed: &mut Editor| { let r = ed.road_at(c); if r.is_none() { ed.error(tr("Click on a street", "Click on a street")) } r };
        match self.street.does {
            Does::Hump(s) => if let Some((k, id, at)) = road(self) { self.insert_piece_at(assets, k, id, at, Some(Hump::new(s))); },
            Does::Garage => { self.driveway_at(assets, &roots, c, self.street.wide); }
            Does::End(round) => if let Some((k, id, _)) = road(self) { self.dead_end_near(assets, k, id, c, if round { BULB } else { 0.0 }) },
            Does::Lane(which, add) => if let Some((k, id, _)) = road(self) {
                self.set_selection(vec![Sel::Spline(k, id)]);
                let span = if self.street.on_through { Span::Through } else { Span::Road };
                self.change_lanes(assets, &roots, which, add, span);
                self.new_types = true;
                self.select(None);
            },
            Does::Join => {
                self.street.at = self.plate_at(assets, c).map(|p| p.1.truncate());
                if self.street.at.is_none() { self.error(tr("Click on a junction. Several run together into one join their lanes by themselves", "Click on a junction. Several run together into one join their lanes by themselves")) }
            }
        }
        self.replan = true;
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
        let on = self.street.does == Does::Garage || self.road_at(c.truncate()).is_some();
        shapes::disc(&mut x.overlay, cam, c + DVec3::Z * 0.4, size * 4.0, if on { [0.35, 0.95, 0.5, 0.75] } else { [1.0, 0.35, 0.25, 0.6] });
    }
}
