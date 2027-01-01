//! Humps, raised crossings and dips cut into a road.

use super::median_tests::{drawn, only, settle};
use super::*;
use crate::junction::hump::{Hump, Shape};

fn text(ed: &Editor, d: &std::path::Path) -> (String, String) {
    let j = only(ed);
    let o = ed.doc.as_ref().unwrap().object(j.0, j.1).unwrap();
    let f = omsi_cfg::resolve_path(&d.join("content"), &o.file);
    (String::from_utf8_lossy(&std::fs::read(&f).unwrap()).to_string(), std::fs::read_to_string(f.with_file_name("model").join(f.file_name().unwrap()).with_extension("x")).unwrap())
}

/// The heights (least, most) of the vertices over the roadway's middle, and of the car lanes'
/// ends.
fn heights(t: &(String, String)) -> ((f64, f64), (f64, f64)) {
    let body = &t.1[t.1.find("Mesh {").unwrap() + 6..];
    let mut n = body.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter(|s| !s.is_empty()).map(|s| s.parse::<f64>().unwrap_or(0.0));
    let count = n.next().unwrap() as usize;
    let v: Vec<[f64; 3]> = (0..count).map(|_| [n.next().unwrap(), n.next().unwrap(), n.next().unwrap()]).collect();
    let mid: Vec<f64> = v.iter().filter(|p| p[0].hypot(p[2]) < 1.0).map(|p| p[1]).collect();
    let lanes: Vec<f64> = t.0.split("[path]").skip(1).filter_map(|b| { let v: Vec<f64> = b.lines().skip(1).take(9).filter_map(|l| l.trim().parse().ok()).collect(); (v[8] == 0.0).then_some(v[2]) }).collect();
    let range = |v: &[f64]| (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
    (range(&mid), range(&lanes))
}

#[test]
fn the_roadway_rises_and_sinks() {
    let (mut ed, mut a, d) = drawn("hump", 2.0, true, &[(false, [(40., 150.), (220., 150.)])], false);
    let (k, id, _) = crate::switches::spline_at(ed.doc.as_ref().unwrap(), DVec2::new(100.0, 150.0), 3.0).unwrap();
    let (_, _, at) = ed.road_at(DVec2::new(120.0, 150.0)).unwrap();
    ed.insert_piece_at(&mut a, k, id, at, Some(Hump::new(Shape::Hump))).expect("put in");
    settle(&mut ed, &mut a);
    let road = {
        let t = text(&ed, &d);
        assert!(t.0.contains("hump=hump:0.070") && t.0.contains("[surface]"), "{}", &t.0[..200]);
        let (mid, lanes) = heights(&t);
        assert!(lanes.1 - lanes.0 > 0.06 && lanes.1 - lanes.0 < 0.075, "the lanes go up over it: {lanes:?}");
        assert!(mid.1 > lanes.1 - 0.02, "{mid:?} {lanes:?}");
        lanes.0
    };
    let j = only(&ed);
    for (shape, up) in [(Shape::Table, 1.0), (Shape::Dip, -1.0)] {
        let j = only(&ed);
        let mut o = ed.junction_options_of(j.0, j.1);
        o.hump = Some(Hump { shape, high: 0.1, seed: 0 });
        o.crossings = if shape == Shape::Table { vec![90.0] } else { vec![] };
        ed.set_junction_options(j.1, o);
        settle(&mut ed, &mut a);
        let t = text(&ed, &d);
        let (_, lanes) = heights(&t);
        assert!((lanes.1 - lanes.0 - 0.1).abs() < 0.004, "{shape:?} {lanes:?}");
        assert!(if up > 0.0 { (lanes.0 - road).abs() < 0.004 } else { (lanes.1 - road).abs() < 0.004 }, "{shape:?}: its ends level with the road: {lanes:?} {road}");
        assert_eq!(t.1.contains("om_zebra_white"), shape == Shape::Table);
    }
    // taken out: the road is whole again
    let _ = j;
    let j = only(&ed);
    ed.set_junction_options(j.1, Default::default());
    settle(&mut ed, &mut a);
    assert!(ed.own_plates().is_empty());
    assert!(ed.road_at(DVec2::new(120.0, 150.0)).is_some(), "joined across");
    let _ = std::fs::remove_dir_all(d);
}

/// `HUMP_OUT=dir`: each, to draw it.
#[test]
fn humps_to_look_at() {
    let Ok(out) = std::env::var("HUMP_OUT") else { return };
    for (name, shape) in [("hump", Shape::Hump), ("table", Shape::Table), ("dip", Shape::Dip)] {
        let (mut ed, mut a, d) = drawn(&format!("humplook{name}"), 2.0, true, &[(false, [(40., 150.), (220., 150.)])], false);
        let (k, id, at) = ed.road_at(DVec2::new(120.0, 150.0)).unwrap();
        ed.insert_piece_at(&mut a, k, id, at, Some(Hump::new(shape))).unwrap();
        settle(&mut ed, &mut a);
        let t = text(&ed, &d);
        let j = only(&ed);
        let o = ed.doc.as_ref().unwrap().object(j.0, j.1).unwrap();
        std::fs::write(format!("{out}/{name}.x"), t.1).unwrap();
        std::fs::write(format!("{out}/{name}.rot"), format!("{} {}", o.rot[0], o.pos[2])).unwrap();
        std::fs::write(format!("{out}/{name}.tri"), b"").unwrap();
    }
}

/// A piece cut into a street with a boulevard: the strip runs on through a hump and a dip, and
/// opens for people at a crossing with a rounded end either side.
#[test]
fn a_boulevard_runs_on_through_them() {
    for (tag, hump) in [("hump", Some(Shape::Hump)), ("round", Some(Shape::Round)), ("rubber", Some(Shape::Rubber)), ("studs", Some(Shape::Studs)), ("table", Some(Shape::Table)), ("dip", Some(Shape::Dip)), ("zebra", None)] {
        let (mut ed, mut a, d) = drawn(&format!("bvhump{tag}"), 2.0, true, &[(true, [(40., 150.), (220., 150.)])], false);
        let (k, id, at) = ed.road_at(DVec2::new(120.0, 150.0)).unwrap();
        ed.insert_piece_at(&mut a, k, id, at, hump.map(Hump::new)).expect("put in");
        settle(&mut ed, &mut a);
        let j = only(&ed);
        let o = ed.doc.as_ref().unwrap().object(j.0, j.1).unwrap();
        let f = omsi_cfg::resolve_path(&d.join("content"), &o.file);
        assert!(omsi_cfg::decode_text(&std::fs::read(&f).unwrap()).contains(crate::junction::RUNS_ON.trim()), "{tag}");
        let m = omsi_o3d::load_mesh(&f.with_file_name("model").join(f.file_name().unwrap()).with_extension("x")).unwrap();
        // (the street runs along the plate's y, the model's z)
        let grass: Vec<[[f32; 3]; 3]> = m.triangles.iter().filter(|t| m.materials[t.material as usize].texture.to_lowercase().contains("grass")).map(|t| t.indices.map(|i| m.vertices[i as usize].position.to_array())).collect();
        let turn = (90.0 - o.rot[0]).to_radians();
        let along = |p: &[f32; 3]| p[0] as f64 * turn.sin() + p[2] as f64 * turn.cos();
        let covers = |s: f64| grass.iter().any(|t| { let v = t.map(|p| along(&p)); v.iter().any(|x| *x <= s) && v.iter().any(|x| *x >= s) });
        for i in -29..=29 {
            let s = i as f64 / 10.0;
            let open = matches!(tag, "table" | "zebra") && s.abs() < 1.5;
            if open || s.abs() > 1.75 || !matches!(tag, "table" | "zebra") {
                assert_eq!(covers(s), !open, "{tag} {s}");
            }
        }
        // (its top stays level over a hump, clear of the roadway)
        let top = grass.iter().flatten().map(|p| p[1]).fold(f32::MIN, f32::max);
        let same = { let e: Vec<f32> = grass.iter().flatten().filter(|p| along(p).abs() > 2.9).map(|p| p[1]).collect(); e.iter().copied().fold(f32::MIN, f32::max) };
        assert!((top - same).abs() < 0.005, "{tag} {top} {same}");
        let (far, bad) = super::tour_tests::drive(&ed, &mut a, &d.join("content"));
        assert!(far > 0.0 && bad.is_empty(), "{tag} {bad:?}");
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A map of before: its humps get the look they have now when it is opened, once.
#[test]
fn humps_of_before_are_made_again_when_their_map_is_opened() {
    let (mut ed, mut a, d) = drawn("humpold", 2.0, true, &[(false, [(40., 150.), (220., 150.)])], false);
    let (k, id, at) = ed.road_at(DVec2::new(120.0, 150.0)).unwrap();
    ed.insert_piece_at(&mut a, k, id, at, Some(Hump::new(Shape::Hump))).unwrap();
    settle(&mut ed, &mut a);
    assert_eq!(ed.round_ends(&mut a), 0);
    let j = only(&ed);
    let o = ed.doc.as_ref().unwrap().object(j.0, j.1).unwrap().clone();
    let f = omsi_cfg::resolve_path(&d.join("content"), &o.file);
    let t = omsi_cfg::decode_text(&std::fs::read(&f).unwrap()).replace(crate::junction::hump::LOOK.trim(), "");
    let old = f.with_file_name("junction_old.sco");
    std::fs::write(&old, t).unwrap();
    std::fs::remove_file(&f).unwrap();
    let rel = format!("{}\\junction_old.sco", o.file.rsplit_once('\\').unwrap().0);
    for t in ed.doc.as_mut().unwrap().tiles.values_mut() { for o in t.tile.objects.iter_mut().filter(|o| o.id == j.1) { o.file = rel.clone() } }
    assert_eq!(ed.round_ends(&mut a), 1);
    settle(&mut ed, &mut a);
    assert!(text(&ed, &d).0.contains(crate::junction::hump::LOOK.trim()));
    assert_eq!(ed.round_ends(&mut a), 0);
    let _ = std::fs::remove_dir_all(d);
}

/// `LOOK_OUT=dir`: a boulevard with each of them.
#[test]
#[ignore]
fn boulevards_with_them_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("bvlook", &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
    ed.set_tool(Tool::Roads);
    ed.boulevard.on = true;
    ed.boulevard.look = crate::boulevard::Look { width: 3.0, ..Default::default() };
    ed.cursor = Some(DVec3::new(255., 60., 0.));
    ed.boulevard_click(&mut a, &crate::library::Library::default());
    for _ in 0..4 { settle(&mut ed, &mut a) }
    ed.boulevard.on = false;
    let all = [("1-lomo", Some(Shape::Hump)), ("2-corto", Some(Shape::Round)), ("3-goma", Some(Shape::Rubber)), ("4-tachas", Some(Shape::Studs)), ("5-senda", None), ("6-elevada", Some(Shape::Table)), ("7-baden", Some(Shape::Dip))];
    // (on the avenue with its boulevard, and on a street without one)
    let spots: Vec<(String, f64, f64, Option<Shape>)> = all.iter().enumerate().flat_map(|(i, (n, s))| [(format!("bv-{n}"), 222.0 + i as f64 * 9.5, 60.0, *s), (format!("calle-{n}"), 222.0 + i as f64 * 9.5, 160.0, *s)]).collect();
    for (n, x, y, hump) in &spots {
        let Some((k, id, at)) = ed.road_at(DVec2::new(*x, *y)) else { println!("LOOK no road at {x}"); continue };
        println!("LOOK {n} {:?}", ed.insert_piece_at(&mut a, k, id, at, hump.map(Hump::new)));
        for _ in 0..3 { settle(&mut ed, &mut a) }
    }
    ed.set_tool(Tool::Select);
    ed.select(None);
    for (n, y) in [("bv", 60.0), ("calle", 160.0)] {
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/todo-{n}.png"), DVec3::new(251., y, 0.), 58.0, 0.0, 42.0, 13.0);
    }
    for (n, x, y, _) in spots.iter().filter(|s| ["bv-1", "bv-7", "calle-3"].iter().any(|k| s.0.starts_with(k))) {
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(*x, *y, 0.3), if *y > 100.0 { 8.0 } else { 14.0 }, 62.0, 20.0, 13.0);
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Potholes go down where the wheels pass and nowhere else, patches stand a little proud; each
/// place has its own, and the lanes stay level. (`LOOK_OUT=dir` to look at them.)
#[test]
fn a_street_has_potholes_and_patches() {
    let (mut ed, mut a, d) = drawn("potholes", 2.0, true, &[(false, [(40., 150.), (220., 150.)])], false);
    let mut texts = Vec::new();
    for (x, shape) in [(70.0, Shape::Holes), (90.0, Shape::Patches), (110.0, Shape::Holes)] {
        let (k, id, at) = ed.road_at(DVec2::new(x, 150.0)).unwrap();
        ed.insert_piece_at(&mut a, k, id, at, Some(Hump::new(shape))).expect("put in");
        settle(&mut ed, &mut a);
    }
    let files: Vec<(String, f64)> = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(move |o| (o.file.clone(), tile_origin(*k).x + o.pos[0]))).collect();
    assert_eq!(files.len(), 3);
    for (f, x) in &files {
        let f = omsi_cfg::resolve_path(&d.join("content"), f);
        let sco = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).to_string();
        let model = std::fs::read_to_string(f.with_file_name("model").join(f.file_name().unwrap()).with_extension("x")).unwrap();
        let body = &model[model.find("Mesh {").unwrap() + 6..];
        let mut n = body.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter(|s| !s.is_empty()).map(|s| s.parse::<f64>().unwrap_or(0.0));
        let count = n.next().unwrap() as usize;
        let v: Vec<[f64; 3]> = (0..count).map(|_| [n.next().unwrap(), n.next().unwrap(), n.next().unwrap()]).collect();
        // (the roadway: no kerb stands within three metres of the middle)
        let z: Vec<f64> = v.iter().filter(|p| p[2].abs() < 2.9 && p[0].abs() < 2.9).map(|p| p[1]).collect();
        let (lo, hi) = (z.iter().copied().fold(f64::MAX, f64::min), z.iter().copied().fold(f64::MIN, f64::max));
        let mut sorted = z.clone();
        sorted.sort_by(f64::total_cmp);
        let road = sorted[sorted.len() * if sco.contains("patches") { 1 } else { 9 } / 10];
        println!("WORN {x:.0} {} vertices, road {road:.3}, {lo:.3}..{hi:.3}", v.len());
        if sco.contains("hump=holes") { assert!(road - lo > 0.035 && road - lo < 0.075 && hi - road < 0.04, "{lo} {road} {hi}") } else { assert!(hi - road > 0.008 && road - lo < 0.02, "{lo} {road} {hi}") }
        assert!(sco.contains("[surface]"));
        let lanes: Vec<f64> = sco.split("[path]").skip(1).filter_map(|b| { let v: Vec<f64> = b.lines().skip(1).take(9).filter_map(|l| l.trim().parse().ok()).collect(); (v[8] == 0.0).then_some(v[2]) }).collect();
        assert!(!lanes.is_empty() && lanes.iter().all(|z| (z - lanes[0]).abs() < 0.03), "{lanes:?}");
        texts.push(model);
    }
    assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
    if let Ok(out) = std::env::var("LOOK_OUT") {
        ed.set_tool(crate::editor::Tool::Select);
        ed.select(None);
        for (n, x, far, yaw, pitch) in [("pozos", 70.0, 7.0, 60.0, 30.0), ("parches", 90.0, 7.0, 60.0, 30.0), ("calle", 90.0, 24.0, 82.0, 16.0)] {
            super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(x, 150.0, 0.2), far, yaw, pitch, 12.0);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}
