//! Building a chosen set of city blocks: finding what to replace, fetching real
//! heights, laying out lots, making the buildings' files, and putting them on the
//! map in a single undo step.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::DVec2;
use omsi_map::MapObject;

use super::align;
use super::block::Block;
use super::heights::Heights;
use super::look;
use super::lots::{self, Options, Plot};
use super::plan::Progress;
use super::site::Site;
use crate::assets::Assets;
use crate::building_gen::{is_generated, poly};
use crate::doc::{tile_of, tile_origin, Sel};
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::install::Roots;
use crate::selection;

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub plots: Vec<Plot>,
    pub seen: usize,
    pub guessed: usize,
    pub yards: usize,
    /// How many of the blocks have hardly anything built on them (a park, it may be).
    pub bare: usize,
    /// Why Google's heights could not be had, if they could not.
    pub no_heights: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Put {
    pub built: usize,
    pub replaced: usize,
    pub trees: usize,
}

/// The buildings openMapper made whose middle is in one of the blocks (their ids).
pub fn replaced(ed: &Editor, assets: &mut Assets, blocks: &[Block]) -> HashSet<i64> {
    let Some(doc) = ed.doc.as_ref() else { return HashSet::new() };
    let bounds: Vec<(DVec2, DVec2)> = blocks.iter().map(Block::bounds).collect();
    // (one changed by hand stays, as it does when a zone is made anew)
    let kept = super::uses::Uses::load(&doc.dir).kept;
    let mut out = HashSet::new();
    for (k, t) in &doc.tiles {
        let org = tile_origin(*k);
        for o in &t.tile.objects {
            if !is_generated(&o.file) || kept.contains(&o.id) {
                continue;
            }
            let at = org + DVec2::new(o.pos[0], o.pos[1]);
            if !bounds.iter().any(|(lo, hi)| {
                at.x >= lo.x - 150.0
                    && at.x <= hi.x + 150.0
                    && at.y >= lo.y - 150.0
                    && at.y <= hi.y + 150.0
            }) {
                continue;
            }
            let mid = assets
                .object_wait(&o.file, 5000)
                .and_then(|m| align::Piece::of_model(&m, at, o.rot))
                .map_or(at, |p| p.middle());
            if blocks.iter().any(|b| b.holds(mid)) {
                out.insert(o.id);
            }
        }
    }
    out
}

/// Heights and lots (on a thread of its own). Each block with the map round it, read without what is to be replaced.
pub fn work(g: Option<&Georef>, blocks: Vec<(Block, Site)>, o: &Options, p: &Progress) -> Result<Found, String> {
    p.step.store(1, Ordering::Relaxed);
    let mut no_heights = None;
    let mut height_maps: Vec<Option<Heights>> = Vec::with_capacity(blocks.len());
    for (block, _) in &blocks {
        if p.stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let h = if o.heights {
            if let Some(g) = g {
                let (mut s, mut w, mut n, mut e) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for &v in &block.ring {
                    let (lat, lon) = g.lat_lon(v);
                    s = s.min(lat);
                    n = n.max(lat);
                    w = w.min(lon);
                    e = e.max(lon);
                }
                match Heights::load([s, w, n, e], &p.stop) {
                    Ok(h) => Some(h),
                    Err(err) => {
                        if no_heights.is_none() {
                            no_heights = Some(err);
                        }
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        height_maps.push(h);
    }

    p.step.store(2, Ordering::Relaxed);
    let mut found = Found { no_heights, ..Default::default() };
    for ((block, site), hmap) in blocks.into_iter().zip(height_maps) {
        if p.stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let laid = match (g, hmap.as_ref()) {
            (Some(g), Some(h)) => {
                let hf = |q: DVec2| {
                    let (lat, lon) = g.lat_lon(q);
                    h.at(lat, lon)
                };
                lots::lay_out(&block, &site, Some(&hf), o)
            }
            _ => lots::lay_out(&block, &site, None, o),
        };
        if laid.built.is_some_and(|b| b < 0.25) {
            found.bare += 1;
        }
        found.seen += laid.seen;
        found.guessed += laid.guessed;
        found.yards += laid.yards;
        found.plots.extend(laid.plots);
    }
    Ok(found)
}

/// The files of the blocks' buildings made, on a few threads; None for one that could not be.
pub fn make_all(roots: &Roots, map: &str, plots: &[Plot], p: &Progress) -> anyhow::Result<Vec<Option<String>>> {
    look::tower::write_pictures(roots, map)?;
    // (no two alike side by side)
    let mut houses: Vec<look::House> = plots.iter().map(|pl| pl.house.clone()).collect();
    look::unlike_neighbours(&mut houses, &plots.iter().map(|pl| pl.at).collect::<Vec<_>>());
    let next = AtomicUsize::new(0);
    let out: Vec<std::sync::Mutex<Option<String>>> = plots.iter().map(|_| Default::default()).collect();
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(h) = houses.get(i) else { break };
                    if p.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let res = if plots[i].tower {
                        look::tower::make(roots, map, &look::tower::Tower { house: h.clone(), shops: plots[i].shops })
                    } else {
                        look::make(roots, map, h)
                    };
                    match res {
                        Ok(rel) => *out[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(rel),
                        Err(e) => log::warn!("house {}: {e}", h.key()),
                    }
                    p.done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    Ok(out.into_iter().map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner())).collect())
}

/// Replace generated buildings in the blocks and put the new ones on the map, removing
/// trees covered by new footprints, all in a single undo step.
pub fn put(
    ed: &mut Editor,
    assets: &mut Assets,
    roots: &Roots,
    blocks: &[Block],
    plots: &[Plot],
    files: &[Option<String>],
    replace: bool,
) -> Put {
    if !files.iter().any(Option::is_some) {
        return Put::default();
    }
    let old = if replace { replaced(ed, assets, blocks) } else { HashSet::new() };
    let Some(doc) = ed.doc.as_ref() else { return Put::default() };

    let sites: Vec<Site> = blocks
        .iter()
        .map(|b| {
            let (lo, hi) = b.bounds();
            Site::read_without(doc, assets, lo, hi, &old)
        })
        .collect();

    let mut ready = Vec::new();
    for (pl, file) in plots.iter().zip(files) {
        let Some(file) = file else { continue };
        let k = tile_of(pl.at);
        if !doc.tiles.contains_key(&k) {
            continue;
        }
        let ring = pl.ring();
        // Do not add newly placed buildings to these sites: adjoining plots share walls.
        let taken = blocks
            .iter()
            .zip(&sites)
            .find(|(b, _)| b.holds(pl.at))
            .is_some_and(|(_, s)| s.mostly_taken(std::slice::from_ref(&ring)));
        if taken {
            continue;
        }
        ready.push((k, pl.at, file.clone(), ring));
    }
    if ready.is_empty() {
        return Put::default();
    }

    let mut old_sels = Vec::new();
    let mut old_ids = Vec::new();
    let mut tree_sels = Vec::new();
    for (k, t) in &doc.tiles {
        let org = tile_origin(*k);
        for o in &t.tile.objects {
            if old.contains(&o.id) {
                old_sels.push(Sel::Object(*k, o.id));
                old_ids.push(o.id);
                continue;
            }
            let pos = org + DVec2::new(o.pos[0], o.pos[1]);
            if ready.iter().any(|(_, _, _, ring)| poly::inside(ring, pos))
                && assets.object(&o.file).is_some_and(|m| m.is_tree)
            {
                tree_sels.push(Sel::Object(*k, o.id));
            }
        }
    }

    ed.select(None);
    let name = tr("Buildings of a block…", "Buildings of a block…").trim_end_matches('…');
    let mark = ed.history.mark();
    let entrances = if old_ids.is_empty() { 0 } else { ed.take_driveways_of(roots, &old_ids) };
    ed.history.begin(name);
    let Some(doc) = ed.doc.as_mut() else {
        ed.history.cancel();
        return Put::default();
    };
    if !old_sels.is_empty() {
        selection::delete(doc, &mut ed.history, &old_sels);
    }
    ed.history.touch_global(doc);
    let mut new_ids = Vec::with_capacity(ready.len());
    for (k, at, file, _) in &ready {
        ed.history.touch_tile(doc, *k);
        let id = doc.new_id();
        let p = *at - tile_origin(*k);
        if let Some(t) = doc.tiles.get_mut(k) {
            t.tile.objects.push(MapObject { file: file.clone(), id, pos: [p.x, p.y, 0.0], rot: [0.0, 0.0, 0.0], ..Default::default() });
            t.touch_content();
            new_ids.push(id);
        }
    }
    if !tree_sels.is_empty() {
        selection::delete(doc, &mut ed.history, &tree_sels);
    }
    ed.history.commit();
    if entrances > 0 {
        ed.driveways_at_gates(assets, roots, Some(&new_ids));
    }
    ed.history.merge_since(mark, name);

    Put { built: new_ids.len(), replaced: old_sels.len(), trees: tree_sels.len() }
}
