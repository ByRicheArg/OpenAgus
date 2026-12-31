//! Road signs put down: one from the Signs window goes to the kerb of the road it is pointed
//! at, facing the traffic of that side; and the plates with streets' names at the corners the
//! map's real place has (what they are made of: [`crate::sign_model`]; what is known of the
//! corners: [`crate::corners`]).

use std::path::Path;

use super::*;
use crate::corners::{block, short, Corner};
use crate::sign_model::{self, Flow, Kind, Sign};

/// The sign in hand: its file, and for an arm the one that stands left of its traffic.
#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    pub kind: Kind,
    pub right: String,
    pub left: String,
}

#[derive(Default)]
pub struct Tool {
    pub hand: Option<Hand>,
    /// How wide the road under the cursor is, kerb to kerb (for a gantry).
    pub width: Option<f64>,
}

/// What came of putting the corners' plates.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Put {
    pub placed: usize,
    /// They had them already; the map has no streets there.
    pub there: usize,
    pub no_road: usize,
    /// Put without numbers: nobody knows them.
    pub no_number: usize,
}

/// A corner and where the hundreds of its two streets are (world).
pub type Known = (Corner, [Vec<(i32, DVec2)>; 2]);

impl Editor {
    /// The sign in hand under the cursor `c`: at the kerb, facing its traffic. False: no road
    /// near, it goes where the cursor is.
    pub(super) fn plan_sign(&mut self, assets: &mut Assets, c: DVec3) -> bool {
        let Some(hand) = self.signs.hand.clone().filter(|h| self.object_type.as_ref().is_some_and(|o| *o == h.right || *o == h.left)) else { return false };
        self.signs.width = None;
        let p = c.truncate();
        let Ok(spot) = self.stop_place(assets, p, 14.0, 0.2, false) else { return false };
        let (kerb, flow) = spot.at(0.0);
        let out = roads::right(spot.line.heading(spot.mid)) * spot.out;
        let over = (p - kerb.truncate()).dot(out);
        let (mut at, mut heading) = (kerb.truncate() + out * over.clamp(0.55, 6.0), flow);
        let mut z = kerb.z + spot.walk;
        match hand.kind {
            Kind::Gantry => {
                let Ok(far) = self.stop_place(assets, p, 14.0, 0.2, true) else { return false };
                let far = spot.line.offset(spot.mid, far.kerb);
                self.signs.width = Some((far - kerb.truncate()).length());
                (at, z) = ((far + kerb.truncate()) / 2.0, kerb.z);
            }
            Kind::Wall => {
                // (its back to the wall: it looks at the street)
                (at, heading) = (p, roads::heading_of(out));
            }
            Kind::Corner => at += roads::dir(flow) * (p - kerb.truncate()).dot(roads::dir(flow)),
            _ => {}
        }
        self.object_type = Some(if spot.left() { hand.left } else { hand.right });
        self.align_guide = Some((kerb, at.extend(z)));
        self.ghost_pos = Some((at.extend(z), roads::norm_deg(heading + self.place_heading)));
        true
    }

    /// Where a post stands at the kerb beside `p`, for traffic that goes `on`: its place and
    /// heading. None: no road there.
    pub(crate) fn sign_spot(&self, assets: &mut Assets, p: DVec2, on: DVec2) -> Option<(DVec3, f64)> {
        let spot = self.stop_place(assets, p, 14.0, 0.2, false).ok()?;
        let (kerb, _) = spot.at(0.0);
        let out = roads::right(spot.line.heading(spot.mid)) * spot.out;
        Some(((kerb.truncate() + out * 0.55).extend(kerb.z + spot.walk), roads::heading_of(on)))
    }

    /// Another sign in the place of one that stands: one step to undo.
    pub fn swap_sign(&mut self, k: TileKey, id: i64, file: &str) -> bool {
        let Some(doc) = self.doc.as_mut() else { return false };
        if !doc.tiles.get(&k).is_some_and(|t| t.tile.objects.iter().any(|o| o.id == id)) { return false }
        self.history.begin(tr("Edit sign", "Edit sign"));
        self.history.touch_tile(doc, k);
        self.history.touch_global(doc);
        if let Some(t) = doc.tiles.get_mut(&k) {
            if let Some(o) = t.tile.objects.iter_mut().find(|o| o.id == id) { o.file = file.to_string() }
            t.touch_content();
        }
        self.history.commit();
        true
    }

    /// Which way the map's own cars go in a street, `arm` metres off the corner along `way`;
    /// None: it has no lanes there.
    fn traffic(lanes: &[crate::lanes::Lane], at: DVec2, way: DVec2) -> Option<Flow> {
        let probe = at + way * 24.0;
        let (mut on, mut back) = (false, false);
        for l in lanes.iter().filter(|l| l.kind == 0) {
            let Some((_, h, _, _)) = l.nearest(probe).filter(|n| n.2 < 11.0) else { continue };
            let d = roads::dir(h).dot(way);
            if d.abs() < 0.85 { continue }
            if l.direction == 2 { (on, back) = (true, true) } else if (d > 0.0) != (l.direction == 1) { on = true } else { back = true }
        }
        match (on, back) { (true, true) => Some(Flow::Both), (true, false) => Some(Flow::On), (false, true) => Some(Flow::Back), _ => None }
    }

    /// Where a post stands on the footway between two streets of a corner: over the kerbs'
    /// meeting point and on past the bend between them.
    fn corner_place(&self, assets: &mut Assets, lanes: &[crate::lanes::Lane], tops: &[(DVec3, DVec3, DVec3)], taken: &[DVec2], at: DVec2, a: DVec2, b: DVec2) -> Option<DVec3> {
        let kerb = |ed: &Editor, assets: &mut Assets, on: DVec2, to: DVec2| [16.0, 24.0, 34.0].iter().find_map(|s| ed.stop_place(assets, at + on * *s + to * 7.0, 14.0, 0.2, false).ok().map(|k| { let (p, h) = k.at(0.0); (p, roads::dir(h), k.walk) }).filter(|k| k.1.dot(on).abs() > 0.8 && (k.0.truncate() - at).dot(to) > 0.0));
        let (ka, kb) = (kerb(self, assets, a, b)?, kerb(self, assets, b, a)?);
        let (p, q) = (ka.0.truncate(), kb.0.truncate());
        let den = ka.1.perp_dot(kb.1);
        if den.abs() < 0.4 { return None }
        let x = p + ka.1 * ((q - p).perp_dot(kb.1) / den);
        if (x - at).length() > 32.0 { return None }
        let diag = (a + b).normalize_or_zero();
        let road = ka.0.z;
        let top = |p: DVec2| tops.iter().filter_map(|t| crate::ed_surface::face_z(t.0, t.1, t.2, p)).filter(|z| (*z - road).abs() < 1.2).reduce(f64::max);
        // (from the asphalt outwards: the kerb is the step up)
        let (mut s, mut was, mut kerbed) = (-4.0, None::<f64>, false);
        while s < 9.0 {
            let p = x + diag * s;
            // (past the kerb where the junction has one to be seen, else well clear of the cars)
            let z = top(p);
            if let (Some(z), Some(w)) = (z, was) { if (z - w).abs() > 0.05 { kerbed = z > w } }
            was = z.or(was);
            let up = z.map(|_| kerbed);
            let clear = lanes.iter().filter(|l| l.kind == 0).filter_map(|l| l.nearest(p)).all(|n| n.2 > if up == Some(true) { 1.9 } else { 4.2 });
            if clear && up != Some(false) {
                let mut p = x + diag * (s + 0.45);
                // (not into another post)
                for _ in 0..4 { if taken.iter().any(|t| (*t - p).length() < 0.6) { p += diag * 0.6 } }
                return Some(p.extend(top(p).unwrap_or(road + ka.2.max(kb.2))));
            }
            s += 0.2;
        }
        None
    }

    /// Plates with their streets' names at these corners, one post a corner or two across
    /// from each other: one step to undo. `look`: the colours and small words they have.
    pub fn put_corners(&mut self, assets: &mut Assets, content: &Path, corners: &[Known], look: &Sign, two: bool) -> anyhow::Result<(Put, Vec<String>)> {
        let mut r = Put::default();
        let mut made: Vec<(Sign, DVec3, f64)> = Vec::new();
        let Some(doc) = self.doc.as_ref() else { return Ok((r, Vec::new())) };
        let all: Vec<(DVec2, String)> = doc.tiles.iter().flat_map(|(k, t)| { let org = tile_origin(*k); t.tile.objects.iter().map(move |o| (org + DVec2::new(o.pos[0], o.pos[1]), o.file.clone())) }).collect();
        for (c, numbers) in corners {
            if all.iter().any(|o| (o.0 - c.at).length() < 20.0 && sign_model::is_own(&o.1) && sign_model::is_corner(&o.1)) { r.there += 1; continue }
            let doc = self.doc.as_ref().expect("the map was there");
            // (a junction read only now would have neither lanes nor a kerb yet)
            for f in all.iter().filter(|o| (o.0 - c.at).length() < 60.0 && (is_own_junction(&o.1) || crate::cjunction::is_creator_object(&o.1))) { assets.object_wait(&f.1, 3000); }
            let lanes: Vec<crate::lanes::Lane> = crate::lanes::near(doc, assets, c.at, 45.0).0.into_iter().filter(|l| l.kind == 0).collect();
            if !lanes.iter().any(|l| l.nearest(c.at).is_some_and(|n| n.2 < 14.0)) { r.no_road += 1; continue }
            let junction = |f: &str| is_own_junction(f) || crate::cjunction::is_creator_object(f);
            let near: Vec<(TileKey, i64, bool)> = doc.tiles.iter().flat_map(|(k, t)| { let org = tile_origin(*k); t.tile.objects.iter().filter(move |o| (org + DVec2::new(o.pos[0], o.pos[1]) - c.at).length() < 60.0).map(move |o| (*k, o.id, junction(&o.file))) }).collect();
            let mut tops = Vec::new();
            for (k, id, own) in near {
                let Some((pose, m)) = crate::ed_snap::pose_of_map_object(doc, assets, k, id) else { continue };
                if !own && m.helpers.is_empty() && !m.surface { continue }
                tops.extend(crate::ed_surface::upward_faces(pose, &m).into_iter().filter(|t| { let (lo, hi) = (t.0.min(t.1).min(t.2), t.0.max(t.1).max(t.2)); lo.x < c.at.x + 30.0 && hi.x > c.at.x - 30.0 && lo.y < c.at.y + 30.0 && hi.y > c.at.y - 30.0 }));
            }
            let taken: Vec<DVec2> = all.iter().map(|o| o.0).filter(|p| (*p - c.at).length() < 40.0).chain(made.iter().map(|m| m.1.truncate())).collect();
            let mut here: Vec<(DVec3, DVec2)> = Vec::new();
            for a in &c.streets[0].arms {
                for b in &c.streets[1].arms {
                    if a.perp_dot(*b).abs() < 0.5 { continue }
                    let diag = (*a + *b).normalize_or_zero();
                    // (the second across from the first)
                    if here.len() > usize::from(two) || here.first().is_some_and(|h| h.1.dot(diag) > -0.5) { continue }
                    let Some(at) = self.corner_place(assets, &lanes, &tops, &taken, c.at, *a, *b) else { continue };
                    here.push((at, diag));
                    let mut s = Sign { kind: Kind::Corner, ..look.clone() };
                    s.cross = (roads::norm_deg(roads::heading_of(*b) - roads::heading_of(*a)) as f32 * 10.0).round() / 10.0;
                    for (i, arm) in [*a, *b].into_iter().enumerate() {
                        let st = &c.streets[i];
                        let said = st.flow.map(|f| if f.dot(arm) > 0.0 { Flow::On } else { Flow::Back });
                        let flow = Editor::traffic(&lanes, c.at, arm).or(said).unwrap_or(Flow::Both);
                        let of = block(c.at, arm, &numbers[i]);
                        s.plates[i].name = short(&st.name);
                        // (the numbers as one drives past them; both ways: as they grow)
                        s.plates[i].numbers = of.map(|(n, m)| match flow { Flow::On => (n, m), Flow::Back => (m, n), _ => (n.min(m), n.max(m)) }).map(|(n, m)| format!("{n}-{m}")).unwrap_or_default();
                        s.plates[i].flow = flow;
                    }
                    if s.plates.iter().any(|p| p.numbers.is_empty()) { r.no_number += 1 }
                    made.push((s, at, roads::heading_of(*a)));
                }
            }
            if here.is_empty() { r.no_road += 1 } else { r.placed += here.len() }
        }
        // (hundreds of pictures: the first alone, which brings the steel, the rest on a few threads)
        let mut files: Vec<String> = Vec::with_capacity(made.len());
        if let Some(m) = made.first() { files.push(m.0.write(content)?) }
        let rest = made.get(1..).unwrap_or_default();
        let each = rest.len().div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8)).max(1);
        let parts: Vec<anyhow::Result<Vec<String>>> = std::thread::scope(|t| {
            let jobs: Vec<_> = rest.chunks(each).map(|c| t.spawn(move || c.iter().map(|m| m.0.write(content)).collect())).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err(anyhow::anyhow!("a sign could not be drawn")))).collect()
        });
        for p in parts { files.extend(p?) }
        if let (Some(doc), false) = (self.doc.as_mut(), made.is_empty()) {
            self.history.begin(tr("Street names at the corners", "Street names at the corners"));
            for ((_, at, h), file) in made.into_iter().zip(files.iter().cloned()) {
                let k = tile_of(at.truncate());
                if !doc.tiles.contains_key(&k) { continue }
                self.history.touch_tile(doc, k);
                self.history.touch_global(doc);
                let id = doc.new_id();
                let (org, ground) = (tile_origin(k), doc.ground(at.truncate()));
                let Some(t) = doc.tiles.get_mut(&k) else { continue };
                let up = at.z - ground;
                t.tile.objects.push(MapObject { file, id, pos: [at.x - org.x, at.y - org.y, if up.abs() > 0.02 { up } else { 0.0 }], rot: [h, 0.0, 0.0], ..Default::default() });
                t.touch_content();
            }
            self.history.commit();
        }
        Ok((r, files))
    }
}
