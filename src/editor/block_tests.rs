//! End-to-end tests for filling a city block: finding it, laying out lots,
//! replacing generated buildings, sparing manual objects and yard trees,
//! and undoing everything in a single step.

use std::collections::BTreeMap;

use glam::DVec2;
use omsi_map::MapObject;

use super::*;
use crate::zone::block::{self, Look};
use crate::zone::fill;
use crate::zone::look::{House, Kind, Side};
use crate::zone::lots::Options;
use crate::zone::site::Site;

fn write_test_tree(roots: &crate::install::Roots, assets: &mut Assets) -> String {
    let dir = roots.content.join("Sceneryobjects").join("Prueba");
    std::fs::create_dir_all(&dir).unwrap();
    let sco = dir.join("test_tree.sco");
    std::fs::write(
        &sco,
        "[friendlyname]\nTest Tree\n\n[groups]\n1\nTrees\n\n[tree]\n",
    )
    .unwrap();
    let rel = "Sceneryobjects\\Prueba\\test_tree.sco".to_string();
    let m = assets.object_wait(&rel, 5000).unwrap();
    assert!(m.is_tree, "test tree must be recognized as is_tree");
    rel
}

fn write_test_manual(roots: &crate::install::Roots, assets: &mut Assets) -> String {
    let dir = roots.content.join("Sceneryobjects").join("Prueba");
    std::fs::create_dir_all(&dir).unwrap();
    let sco = dir.join("manual_box.sco");
    std::fs::write(
        &sco,
        "[friendlyname]\nManual Box\n\n[groups]\n1\nMisc\n",
    )
    .unwrap();
    let rel = "Sceneryobjects\\Prueba\\manual_box.sco".to_string();
    let _ = assets.object_wait(&rel, 5000);
    rel
}

fn push_object(ed: &mut Editor, at: DVec2, file: &str) -> i64 {
    let k = tile_of(at);
    let doc = ed.doc.as_mut().unwrap();
    let id = doc.new_id();
    let p = at - tile_origin(k);
    doc.tiles.get_mut(&k).unwrap().tile.objects.push(MapObject {
        file: file.to_string(),
        id,
        pos: [p.x, p.y, 0.0],
        ..Default::default()
    });
    doc.tiles.get_mut(&k).unwrap().touch_content();
    id
}

fn all_objects(ed: &Editor) -> BTreeMap<i64, (TileKey, String, [u64; 3], [u64; 3])> {
    let doc = ed.doc.as_ref().unwrap();
    doc.tiles
        .iter()
        .flat_map(|(k, t)| {
            t.tile.objects.iter().map(move |o| {
                (
                    o.id,
                    (
                        *k,
                        o.file.clone(),
                        o.pos.map(f64::to_bits),
                        o.rot.map(f64::to_bits),
                    ),
                )
            })
        })
        .collect()
}

#[test]
fn block_find_fill_replace_and_undo() {
    let (mut ed, mut a, d, _) = super::photo_street_tests::built(
        "manzana",
        &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina),
        true,
    );
    let roots = a.roots();

    let on_map = {
        let doc = ed.doc.as_ref().unwrap();
        let keys: std::collections::HashSet<TileKey> = doc.tiles.keys().copied().collect();
        move |p: DVec2| keys.contains(&tile_of(p))
    };

    let site_all = Site::read(ed.doc.as_ref().unwrap(), &mut a, DVec2::ZERO, DVec2::new(600.0, 300.0));

    // Click at (255, 110): interior block inside x 200-310, y 60-160, all sides Street.
    let blk = block::find(&site_all, &on_map, DVec2::new(255.0, 110.0)).expect("interior block");
    let (lo, hi) = blk.bounds();
    assert!(lo.x >= 200.0 && hi.x <= 310.0, "x bounds {lo}..{hi}");
    assert!(lo.y >= 60.0 && hi.y <= 160.0, "y bounds {lo}..{hi}");
    assert!(blk.sides.iter().all(|&s| s == Look::Street), "all sides street: {:?}", blk.sides);

    // Click at (30, 30): the streets start 5 m inside the map, so it leaks out along the edge.
    let corner = DVec2::new(30.0, 30.0);
    assert_eq!(block::find(&site_all, &on_map, corner), Err(block::Miss::Open));
    // With the edge where the streets do reach it, it closes there, Blind.
    let cut_map = |p: DVec2| on_map(p) && p.x >= 10.0 && p.y >= 10.0;
    let corner_blk = block::find(&site_all, &cut_map, corner).expect("edge block");
    assert!(corner_blk.sides.contains(&Look::Blind), "expected blind sides: {:?}", corner_blk.sides);

    // Prepare objects inside the block: a generated building, a manual object, a front tree, and a center tree.
    let gen_house = House {
        rings: vec![vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 10.0), DVec2::new(0.0, 10.0)]],
        sides: vec![Side::Front, Side::Party, Side::Back, Side::Party],
        kind: Kind::House,
        floors: 2,
        height: 6.0,
        seed: 7,
    };
    let gen_rel = crate::zone::look::make(&roots, "manzana", &gen_house).unwrap();
    let _ = a.object_wait(&gen_rel, 5000);
    let tree_rel = write_test_tree(&roots, &mut a);
    let manual_rel = write_test_manual(&roots, &mut a);

    let gen_pos = DVec2::new(230.0, 80.0);
    let manual_pos = DVec2::new(260.0, 100.0);
    let manual_front_pos = DVec2::new(270.0, 75.0);
    let front_tree_pos = DVec2::new(250.0, 75.0);
    let center_tree_pos = DVec2::new(255.0, 110.0);

    let gen_id = push_object(&mut ed, gen_pos, &gen_rel);
    let manual_id = push_object(&mut ed, manual_pos, &manual_rel);
    let manual_front_id = push_object(&mut ed, manual_front_pos, &manual_rel);
    let front_tree_id = push_object(&mut ed, front_tree_pos, &tree_rel);
    let center_tree_id = push_object(&mut ed, center_tree_pos, &tree_rel);

    let before = all_objects(&ed);

    // First test: put without replace keeps the generated building and does not stack on it.
    let opts = Options::default();
    let site_keep = Site::read(ed.doc.as_ref().unwrap(), &mut a, lo, hi);
    let found_keep = fill::work(None, vec![(blk.clone(), site_keep)], &opts, &Default::default()).unwrap();
    let files_keep = fill::make_all(&roots, "manzana", &found_keep.plots, &Default::default()).unwrap();
    let put_keep = fill::put(&mut ed, &mut a, &roots, &[blk.clone()], &found_keep.plots, &files_keep, false);
    assert_eq!(put_keep.replaced, 0);
    assert!(put_keep.built > 0, "expected built > 0 when replace=false");
    let after_keep = all_objects(&ed);
    assert!(after_keep.contains_key(&gen_id), "generated building must remain when replace=false");
    // No newly placed building may overlap the 10x10 generated building by more than site::TAKEN (0.10).
    for (id, (k, _, pos_bits, _)) in &after_keep {
        if before.contains_key(id) {
            continue;
        }
        let pos = tile_origin(*k) + DVec2::new(f64::from_bits(pos_bits[0]), f64::from_bits(pos_bits[1]));
        let plot = found_keep
            .plots
            .iter()
            .find(|pl| pl.at.distance(pos) < 0.05)
            .expect("placed object matches a Plot");
        let ring = plot.ring();
        let pts = crate::zone::site::samples(std::slice::from_ref(&ring), 200);
        let hits = pts
            .iter()
            .filter(|&&q| {
                q.x >= gen_pos.x
                    && q.x <= gen_pos.x + 10.0
                    && q.y >= gen_pos.y
                    && q.y <= gen_pos.y + 10.0
            })
            .count();
        let share = hits as f64 / pts.len().max(1) as f64;
        assert!(share <= 0.10, "new plot at {pos} overlaps generated building by {share}");
    }
    ed.undo();
    assert_eq!(all_objects(&ed), before);

    // Second test: work without georef, make_all, put with replace=true.
    let old = fill::replaced(&ed, &mut a, &[blk.clone()]);
    assert!(old.contains(&gen_id), "generated building should be marked for replacement");
    let site_rep = Site::read_without(ed.doc.as_ref().unwrap(), &mut a, lo, hi, &old);
    let found = fill::work(None, vec![(blk.clone(), site_rep)], &opts, &Default::default()).unwrap();
    let files = fill::make_all(&roots, "manzana", &found.plots, &Default::default()).unwrap();
    let put = fill::put(&mut ed, &mut a, &roots, &[blk.clone()], &found.plots, &files, true);
    assert!(put.built > 8, "expected built > 8, got {}", put.built);

    let after = all_objects(&ed);
    assert!(!after.contains_key(&gen_id), "generated building should be replaced");
    assert!(after.contains_key(&manual_id), "manual object must remain");
    assert!(after.contains_key(&manual_front_id), "manual object on the front must remain");
    assert!(
        found.plots.iter().any(|pl| crate::building_gen::poly::inside(&pl.ring(), manual_front_pos)),
        "front manual object should lie inside a placed plot's ring"
    );
    assert!(after.contains_key(&center_tree_id), "center tree must remain");
    assert!(!after.contains_key(&front_tree_id), "front tree under a building must be removed");

    // One undo restores the exact same objects.
    ed.undo();
    assert_eq!(all_objects(&ed), before, "single undo must restore exact previous objects");

    let _ = std::fs::remove_dir_all(d);
}

#[test]
#[ignore]
fn block_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d, _) = super::photo_street_tests::built(
        "manzanalook",
        &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina),
        true,
    );
    let roots = a.roots();
    let on_map = {
        let doc = ed.doc.as_ref().unwrap();
        let keys: std::collections::HashSet<TileKey> = doc.tiles.keys().copied().collect();
        move |p: DVec2| keys.contains(&tile_of(p))
    };
    let site_all = Site::read(ed.doc.as_ref().unwrap(), &mut a, DVec2::ZERO, DVec2::new(600.0, 300.0));
    let blk = block::find(&site_all, &on_map, DVec2::new(255.0, 110.0)).unwrap();
    let (lo, hi) = blk.bounds();
    let site = Site::read(ed.doc.as_ref().unwrap(), &mut a, lo, hi);
    let found = fill::work(None, vec![(blk.clone(), site)], &Options::default(), &Default::default()).unwrap();
    let files = fill::make_all(&roots, "manzanalook", &found.plots, &Default::default()).unwrap();
    let put = fill::put(&mut ed, &mut a, &roots, &[blk], &found.plots, &files, true);
    println!("LOOK manzana: {} buildings", put.built);
    assert!(put.built > 8);
    ed.set_tool(Tool::Select);
    ed.select(None);
    for (i, (at, far, yaw, pitch, hour)) in [
        ((255.0, 110.0), 150.0, 25.0, 30.0, 11.0),
        ((235.0, 64.0), 40.0, 72.0, 9.0, 11.0),
        ((205.0, 155.0), 70.0, 35.0, 20.0, 11.5),
    ]
    .into_iter()
    .enumerate()
    {
        super::look_tests::look(
            &mut ed,
            &mut a,
            &d,
            &format!("{out}/manzana-{i}.png"),
            DVec3::new(at.0, at.1, 1.5),
            far,
            yaw,
            pitch,
            hour,
        );
    }
    let _ = std::fs::remove_dir_all(d);
}
