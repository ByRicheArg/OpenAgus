//! The generator's Argentine streets, made from photographs: they lay, join and load, and
//! (`LOOK_OUT=dir`) are drawn to look at beside what was made before.

use super::median_tests::settle;
use super::*;
use openmapper_roadnet as rn;

pub(super) fn way(id: i64, nodes: &[i64], pts: &[(f64, f64)], tags: &[(&str, &str)]) -> rn::Way {
    rn::Way { id, nodes: nodes.to_vec(), pts: pts.iter().map(|p| DVec2::new(p.0, p.1)).collect(), tags: tags.iter().map(|t| (t.0.to_string(), t.1.to_string())).collect() }
}

/// A few blocks of a neighbourhood: an avenue, a street of asphalt, one of concrete, one of
/// earth, a boulevard.
pub(crate) fn blocks(region: rn::Region) -> rn::Input {
    let ys = [("Avenida Eva Peron", 60.0), ("Los Alamos", 160.0), ("Carlos Casares", 250.0)];
    let xs = [("Polledo", 90.0), ("Pola", 200.0), ("Conde", 310.0), ("Boulevard", 440.0)];
    let mut ways = Vec::new();
    let node = |i: usize, j: usize| (i * 10 + j + 100) as i64;
    for (j, (name, y)) in ys.iter().enumerate() {
        let mut nodes = vec![1 + j as i64];
        let mut pts = vec![(5.0, *y)];
        for (i, (_, x)) in xs.iter().enumerate() {
            nodes.push(node(i, j));
            pts.push((*x, *y));
        }
        nodes.push(11 + j as i64);
        pts.push((595.0, *y));
        let tags: &[(&str, &str)] = match j {
            0 => &[("highway", "primary"), ("lanes", "4")],
            1 => &[("highway", "residential"), ("surface", "asphalt")],
            _ => &[("highway", "residential"), ("surface", "concrete:plates")],
        };
        ways.push(way(1 + j as i64, &nodes, &pts, &[tags, &[("name", name)]].concat()));
    }
    for (i, (name, x)) in xs.iter().enumerate() {
        let nodes: Vec<i64> = std::iter::once(21 + i as i64).chain((0..3).map(|j| node(i, j))).chain([31 + i as i64]).collect();
        let pts: Vec<(f64, f64)> = std::iter::once((*x, 5.0)).chain(ys.iter().map(|y| (*x, y.1))).chain([(*x, 295.0)]).collect();
        let tags: &[(&str, &str)] = match i {
            0 => &[("highway", "residential"), ("surface", "dirt")],
            1 => &[("highway", "residential"), ("surface", "asphalt"), ("oneway", "yes")],
            2 => &[("highway", "residential"), ("surface", "sett")],
            _ => &[("highway", "secondary"), ("lanes", "4"), ("oa:median", "4")],
        };
        ways.push(way(20 + i as i64, &nodes, &pts, &[tags, &[("name", name)]].concat()));
    }
    rn::Input { ways, clip: rn::geom::Bbox { min: DVec2::ZERO, max: DVec2::new(600., 300.) }, region, ..Default::default() }
}

pub(crate) fn built(tag: &str, input: &rn::Input, photos: bool) -> (Editor, Assets, std::path::PathBuf, DesignReport) {
    let (mut ed, mut a, d) = super::aim_tests::net(tag, &[]);
    let pic = |n: &str, c: [u8; 3], cell: u32| {
        let p = d.join(n);
        image::RgbImage::from_fn(256, 256, |x, y| {
            let k = ((x * 7919 + y * 104729) % 23) as i32 - 11;
            let line = cell > 0 && (x % cell < 2 || y % cell < 2);
            image::Rgb(c.map(|v| (v as i32 + k - if line { 40 } else { 0 }).clamp(0, 255) as u8))
        })
        .save(&p)
        .unwrap();
        p
    };
    let looks = DesignLooks { asphalt: pic("a.png", [74, 74, 78], 0), paving: pic("p.png", [128, 126, 124], 32), grass: Some(pic("g.png", [78, 98, 52], 0)), sett: Some(pic("s.png", [104, 100, 96], 16)), gravel: None, concrete: None, path: String::new(), photos, own: Vec::new() };
    let design = rn::design(input, &rn::Options { paths: false, props: false });
    let roots = a.roots();
    let t = std::time::Instant::now();
    let rep = ed.build_design(&mut a, &roots, &design, &looks);
    println!("LOOK {tag}: {} types in {:.1} s", rep.types, t.elapsed().as_secs_f32());
    settle(&mut ed, &mut a);
    settle(&mut ed, &mut a);
    (ed, a, d, rep)
}

#[test]
fn argentine_streets_are_made_from_photographs() {
    let look = std::env::var("LOOK_OUT").ok();
    for (tag, region, photos) in [("antes", rn::Region::Generic, false), ("ahora", rn::Region::Argentina, true)] {
        if look.is_none() && !photos {
            continue;
        }
        let (mut ed, mut a, d, rep) = built(&format!("photost{tag}"), &blocks(region), photos);
        assert!(rep.problems.is_empty(), "{:?}", rep.problems);
        assert_eq!(rep.junctions, 12, "{tag}");
        if photos {
            // every picture a road or a junction names is there, and is one of ours
            let tex = d.join("content/Splines/openMapper/texture");
            let mut n = 0;
            for f in std::fs::read_dir(d.join("content/Splines/openMapper")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "sli")) {
                let t = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).to_string();
                for w in t.lines().zip(t.lines().skip(1)).filter(|(k, _)| k.trim() == "[texture]").map(|w| w.1.trim().to_string()) {
                    if w.starts_with("oa_") {
                        assert!(omsi_texture::decode_file(&tex.join(&w)).is_ok(), "{w}");
                        n += 1;
                    }
                }
            }
            assert!(n > 8, "{n}");
            let made: std::collections::HashSet<String> = std::fs::read_dir(&tex).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            for s in ["asfalto_viejo", "hormigon", "adoquin", "tierra"] {
                assert!(made.iter().any(|m| m.starts_with(&format!("oa_{s}_"))), "{s}: {made:?}");
            }
        }
        if let Some(out) = &look {
            let to = |n: &str| format!("{out}/calle_{n}_{tag}.png");
            let mut see = |n: &str, at: DVec3, far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &to(n), at, far, yaw, pitch, 12.0);
            see("arriba", DVec3::new(270., 150., 0.), 260.0, 0.0, 60.0);
            see("asfalto", DVec3::new(222., 160., 1.0), 26.0, 75.0, 14.0);
            see("avenida", DVec3::new(330., 60., 1.0), 34.0, 78.0, 16.0);
            see("hormigon", DVec3::new(250., 250., 1.0), 26.0, 80.0, 14.0);
            see("tierra", DVec3::new(90., 110., 1.0), 28.0, 5.0, 16.0);
            see("adoquin", DVec3::new(310., 205., 1.0), 26.0, 5.0, 16.0);
            see("boulevard", DVec3::new(440., 110., 1.0), 40.0, 8.0, 18.0);
            see("cruce", DVec3::new(200., 160., 0.0), 45.0, 40.0, 35.0);
        }
        let _ = std::fs::remove_dir_all(d);
    }
}

/// New streets run into one the map has already: they are joined to it, nothing is laid over
/// it, and one undo takes all of them away.
#[test]
fn new_streets_join_the_one_the_map_has() {
    use crate::mapgen::streets::Found;
    let (mut ed, mut a, d) = super::aim_tests::net("photojoin", &[(true, [(20., 160.), (580., 160.)])]);
    let count = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().map(|t| t.tile.splines.iter().filter(|s| !s.deleted).count()).sum::<usize>();
    let before = count(&ed);
    // (the map's own street is Los Alamos: way 2 left out, its corners the joins)
    let mut i = blocks(rn::Region::Argentina);
    i.ways.retain(|w| w.id != 2);
    let f = Found { joins: vec![DVec2::new(90., 160.), DVec2::new(200., 160.), DVec2::new(310., 160.), DVec2::new(440., 160.)], ways: i.ways.clone(), clip: (i.clip.min, i.clip.max), region: i.region, ..Default::default() };
    let (design, _) = crate::mapgen::streets::design(&f, &Default::default(), 1);
    let pic = d.join("asph.png");
    let looks = DesignLooks { asphalt: pic.clone(), paving: pic, grass: None, sett: None, gravel: None, concrete: None, path: String::new(), photos: true, own: Vec::new() };
    let roots = a.roots();
    let rep = crate::ui_streets::build(&mut ed, &mut a, &roots, &f, &design, &looks);
    settle(&mut ed, &mut a);
    settle(&mut ed, &mut a);
    assert!(rep.junctions >= 12, "{} {:?}", rep.junctions, rep.problems);
    if let Ok(out) = std::env::var("LOOK_OUT") {
        ed.right_click();
        ed.set_tool(Tool::Select);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/calle_union.png"), DVec3::new(200., 160., 0.0), 48.0, 40.0, 35.0, 12.0);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/calle_union2.png"), DVec3::new(270., 150., 0.), 260.0, 0.0, 60.0, 12.0);
    }
    // the map's street is there from end to end still, cut only at its corners
    for x in [40., 150., 260., 370., 520.] {
        let n = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !s.deleted).map(move |s| (k, s))).filter(|(k, s)| {
            let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(**k));
            (0..=40).any(|i| (c.point_at(s.length * i as f64 / 40.0).truncate() - DVec2::new(x, 160.)).length() < 3.0)
        }).count();
        assert_eq!(n, 1, "at {x}");
    }
    ed.undo();
    assert_eq!(count(&ed), before, "one step");
    let _ = std::fs::remove_dir_all(d);
}

/// A street gets the person's own road type of its lanes nearest to its width.
#[test]
fn own_road_types_are_used_where_they_fit() {
    let (mut ed, mut a, d, _) = built("photoown", &rn::Input { ways: Vec::new(), ..blocks(rn::Region::Argentina) }, true);
    let p = d.join("p.png");
    let mut rel = Vec::new();
    for (n, w, l) in [("Mi calle", 3.4f32, 1u8), ("Mi avenida", 3.4, 2), ("Mi autopista", 3.75, 3)] {
        let s = crate::road_maker::RoadSpec { name: n.into(), lanes_fwd: l, lanes_back: l, lane_width: w, footway: 2.0, roadway_tex: p.clone(), footway_tex: p.clone(), ..Default::default() };
        let r = s.write(&d.join("content")).unwrap();
        rel.push(OwnType::of(&r, &a.spline_wait(&r, 5000).unwrap()).unwrap());
    }
    assert_eq!(rel[1].lanes, (2, 2));
    assert!((rel[1].width - 13.6).abs() < 0.1, "{:?}", rel[1]);
    let design = rn::design(&blocks(rn::Region::Argentina), &rn::Options { paths: false, props: false });
    let looks = DesignLooks { asphalt: p.clone(), paving: p, photos: true, own: rel, ..Default::default() };
    let roots = a.roots();
    let rep = ed.build_design(&mut a, &roots, &design, &looks);
    assert!(rep.own > 10 && rep.types > 0, "{} own, {} made", rep.own, rep.types);
    let _ = std::fs::remove_dir_all(d);
}

/// What openOMSI's wheels stand on over an object at `at` of its frame: only the first mesh of
/// an object that says `[surface]`, probed as the game does.
pub(crate) fn wheel(content: &std::path::Path, rel: &str, at: DVec2) -> Option<f32> {
    let sco = omsi_cfg::resolve_path(content, rel);
    let o = omsi_scenery::SceneryObject::load(&sco).ok()?;
    if !o.surface { return None }
    let text = omsi_cfg::decode_text(&std::fs::read(&sco).ok()?).to_string();
    let first = text.lines().skip_while(|l| l.trim() != "[mesh]").nth(1)?.trim().to_string();
    let m = omsi_o3d::load_mesh(&sco.with_file_name("model").join(first)).ok()?;
    let mut s = omsi_geometry::TileSurface::new(64);
    s.add_drive_mesh(&omsi_geometry::mesh_from_o3d(&m), &glam::Mat4::IDENTITY, DVec3::new(150., 150., 0.), 0, 0);
    s.finish();
    s.drive.probe(150. + at.x as f32, 150. + at.y as f32, 1.0).below
}

#[test]
fn buses_roll_on_every_junction_the_street_maker_lays() {
    let (mut ed, mut a, d, _) = built("wheels", &blocks(rn::Region::Argentina), true);
    let content = d.join("content");
    let plates = |ed: &Editor| -> Vec<(String, DVec2)> { ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (o.file.clone(), tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])))).filter(|o| { let f = o.0.to_lowercase(); f.contains("\\cj_") || f.contains("rn_end_") || is_own_junction(&o.0) }).collect() };
    let all = plates(&ed);
    assert!(all.iter().filter(|o| !o.0.contains("rn_end_")).count() >= 12, "{}", all.len());
    for (f, p) in &all {
        let at = if f.contains("rn_end_") { DVec2::new(0.3, 0.4) } else { DVec2::ZERO };
        assert!(wheel(&content, f, at).is_some_and(|z| z.abs() < 0.3), "{f} at {p:?}: {:?}", wheel(&content, f, at));
    }
    if let Ok(out) = std::env::var("LOOK_OUT") {
        for (n, c) in [("gen_bv1", (440., 160.)), ("gen_bv2", (440., 60.))] {
            super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(c.0, c.1, 0.), 45.0, 0.0, 55.0, 13.0);
        }
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/gen_near.png"), DVec3::new(440., 172., 0.5), 14.0, 25.0, 18.0, 13.0);
    }
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    super::tour_tests::tell("generator", far, &bad);
    // a map of before: mended when it is opened, once
    let cj: Vec<_> = all.iter().filter(|o| !is_own_junction(&o.0)).map(|o| omsi_cfg::resolve_path(&content, &o.0)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for f in &cj {
        let t = omsi_cfg::decode_text(&std::fs::read(f).unwrap()).replace("[surface]", "");
        std::fs::write(f, t).unwrap();
    }
    assert!(all.iter().any(|o| !is_own_junction(&o.0) && wheel(&content, &o.0, DVec2::ZERO).is_none()));
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    super::tour_tests::tell("generator_without_ground", far, &bad);
    assert!(bad.iter().filter(|b| b.fall).count() > 100);
    let roots = a.roots();
    let mend = |a: &mut Assets| crate::cjunction::map::mend(&roots, a, crate::cjunction::map::to_mend(&roots, ed.doc.as_ref().unwrap()), None);
    assert_eq!(mend(&mut a), cj.len());
    assert_eq!(mend(&mut a), 0);
    for (f, _) in &all {
        assert!(wheel(&content, f, if f.contains("rn_end_") { DVec2::new(0.3, 0.4) } else { DVec2::ZERO }).is_some(), "{f}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A boulevard laid on a street with grass in its footway has that grass; one of an earlier
/// version gets it when its map is opened, and its ends rounded at the junctions.
#[test]
fn a_boulevard_has_the_grass_of_its_streets_footway() {
    use crate::boulevard::{self, Look};
    let (mut ed, mut a, d, _) = built("turf", &blocks(rn::Region::Argentina), true);
    let content = d.join("content");
    let roots = a.roots();
    let files: std::collections::BTreeSet<String> = ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.splines.iter()).map(|s| s.file.clone()).collect();
    let textures = |f: &str| crate::sli::Sli::from_bytes(&std::fs::read(omsi_cfg::resolve_path(&content, f)).unwrap()).textures.iter().map(|t| t.name().to_lowercase()).collect::<Vec<_>>();
    let green = files.iter().filter(|f| boulevard::made(&roots, f).is_none()).find_map(|f| { let t = textures(f); t.iter().any(|n| n.starts_with("oa_pasto") || (n.starts_with("oa_vereda") && n.contains('p') && n.rsplit('_').next().unwrap().contains('p'))).then(|| boulevard::make(&roots, f, &Look { width: 3.0, ..Default::default() }, false).ok()).flatten().map(|b| (f.clone(), b)) });
    let (of, with) = green.expect("a street with grass that takes a boulevard");
    assert!(textures(&with).iter().any(|n| n == "oa_pasto_isla.dds"), "{with}: {:?}", textures(&with));
    assert!(content.join("Splines/openMapper/Boulevard/texture/oa_pasto_isla.dds").is_file());
    // (as an earlier version wrote it)
    let path = omsi_cfg::resolve_path(&content, &with);
    let old = omsi_cfg::decode_text(&std::fs::read(&path).unwrap()).to_string();
    let mut made = boulevard::made(&roots, &with).unwrap();
    assert!(made.of == of && made.turf.is_some());
    made.turf = None;
    let first = old.lines().next().unwrap().to_string();
    let bare = old.replace(&first, &format!("openMapper boulevard: {}", serde_json::to_string(&made).unwrap())).replace("oa_pasto_isla.dds", "om_bv_grass.png");
    std::fs::write(&path, omsi_cfg::encode_text(&bare)).unwrap();
    assert_eq!(boulevard::regrown(&roots, std::slice::from_ref(&with)), vec![with.clone()]);
    assert!(boulevard::made(&roots, &with).unwrap().turf.is_some());
    assert!(boulevard::regrown(&roots, std::slice::from_ref(&with)).is_empty());
    if let Ok(out) = std::env::var("LOOK_OUT") {
        let at = DVec3::new(255., 160., 0.);
        ed.set_tool(Tool::Roads);
        ed.boulevard.on = true;
        ed.boulevard.look = Look { width: 1.2, ..Default::default() };
        ed.cursor = Some(at);
        ed.boulevard_click(&mut a, &Library::default());
        settle(&mut ed, &mut a);
        settle(&mut ed, &mut a);
        ed.boulevard.on = false;
        ed.set_tool(Tool::Select);
        ed.select(None);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/turf.png"), at, 24.0, 60.0, 30.0, 13.0);
    }
    let _ = std::fs::remove_dir_all(d);
}

/// What somebody does after the street maker: boulevards, lanes for turning, a street of their
/// own, on its junctions. Everything is driven over after each.
#[test]
fn what_is_done_on_the_street_makers_map_can_be_driven() {
    let (mut ed, mut a, d, _) = built("after", &blocks(rn::Region::Argentina), true);
    let content = d.join("content");
    let said = |ed: &Editor| ed.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    let check = |ed: &Editor, a: &mut Assets, what: &str| { let (far, bad) = super::tour_tests::drive(ed, a, &content); super::tour_tests::tell(what, far, &bad); assert!(bad.iter().filter(|b| b.middle || b.fall).count() == 0, "{what}"); };
    check(&ed, &mut a, "after_0_made");
    ed.set_tool(Tool::Roads);
    ed.boulevard.on = true;
    ed.boulevard.look = crate::boulevard::Look { width: 3.0, ..Default::default() };
    let click = |ed: &mut Editor, a: &mut Assets, x: f64, y: f64| { ed.cursor = Some(DVec3::new(x, y, 0.)); ed.boulevard_click(a, &Library::default()); for _ in 0..3 { settle(ed, a) } };
    click(&mut ed, &mut a, 255., 60.);
    println!("AFTER boulevard on the avenue: {:?}", said(&ed));
    // (its ends round at the maker's junctions, which keep their shape)
    let round = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.objects.iter()).filter(|o| o.file.contains("\\cj_")).filter_map(|o| crate::cjunction::Junction::read(&omsi_cfg::resolve_path(&content, &o.file))).flat_map(|j| j.arms).filter(|a| a.profile.median.is_some() && crate::boulevard::is_one(&a.road)).count();
    assert!(round(&ed) >= 2, "{}", round(&ed));
    if let Ok(out) = std::env::var("LOOK_OUT") {
        ed.set_tool(Tool::Select);
        ed.boulevard.on = false;
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/after_boulevard.png"), DVec3::new(300., 60., 0.), 60.0, 0.0, 60.0, 13.0);
        ed.set_tool(Tool::Roads);
        ed.boulevard.on = true;
    }
    check(&ed, &mut a, "after_1_boulevard");
    ed.boulevard.does = super::boulevard_tool::Does::Turn;
    ed.toasts.clear();
    click(&mut ed, &mut a, 280., 61.);
    println!("AFTER lane for turning: {:?}", said(&ed));
    let turns = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.objects.iter()).filter(|o| is_own_junction(&o.file)).flat_map(|o| crate::junction::Options::read(&omsi_cfg::resolve_path(&content, &o.file)).turns).filter(|t| t.has_lane()).count();
    assert_eq!(turns(&ed), 1, "{:?}", said(&ed));
    check(&ed, &mut a, "after_2_turn");
    if let Ok(out) = std::env::var("LOOK_OUT") {
        ed.boulevard.on = false;
        ed.set_tool(Tool::Select);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/after_turn.png"), DVec3::new(300., 60., 0.), 60.0, 0.0, 60.0, 13.0);
        ed.set_tool(Tool::Roads);
    }
    ed.boulevard.on = false;
    ed.toasts.clear();
    ed.road_type = ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.splines.iter()).find(|s| (s.pos[1] - 160.0).abs() < 2.0).map(|s| s.file.clone());
    // a street of one's own across two of the maker's, and one into a junction of the maker's
    super::line236_tests::draw(&mut ed, &mut a, &[DVec2::new(255., 20.), DVec2::new(255., 215.)]);
    for _ in 0..4 { settle(&mut ed, &mut a) }
    println!("AFTER street across: {:?}", said(&ed));
    check(&ed, &mut a, "after_3_street");
    ed.toasts.clear();
    super::line236_tests::draw(&mut ed, &mut a, &[DVec2::new(360., 110.), DVec2::new(310., 160.)]);
    for _ in 0..4 { settle(&mut ed, &mut a) }
    println!("AFTER street into a junction: {:?}", said(&ed));
    check(&ed, &mut a, "after_4_into");
    if let Ok(out) = std::env::var("LOOK_OUT") {
        ed.set_tool(Tool::Select);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/after_streets.png"), DVec3::new(290., 115., 0.), 130.0, 0.0, 70.0, 13.0);
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A map on which an earlier version laid a boulevard and left the maker's junctions as they
/// were: put right when it is opened, once, and one undo takes it back.
#[test]
fn the_makers_junctions_follow_their_streets_when_a_map_is_opened() {
    let (mut ed, mut a, d, _) = built("makers", &blocks(rn::Region::Argentina), true);
    let roots = a.roots();
    let look = crate::boulevard::Look { width: 3.0, ..Default::default() };
    let doc = ed.doc.as_mut().unwrap();
    let mut n = 0;
    for t in doc.tiles.values_mut() {
        for s in t.tile.splines.iter_mut().filter(|s| (s.pos[1] - 60.0).abs() < 1.0 && s.pos[0] > 205.0 && s.pos[0] < 305.0) {
            s.file = crate::boulevard::make(&roots, &s.file, &look, s.mirror).unwrap();
            n += 1;
        }
        t.touch_content();
    }
    assert!(n > 0);
    let files = |ed: &Editor| { let mut v: Vec<String> = ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.objects.iter()).filter(|o| o.file.contains("\\cj_")).map(|o| o.file.clone()).collect(); v.sort(); v };
    let was = files(&ed);
    assert!(ed.makers_again(&mut a) >= 2);
    let now = files(&ed);
    assert!(was.len() == now.len() && was != now);
    assert_eq!(ed.makers_again(&mut a), 0);
    let (_, bad) = super::tour_tests::drive(&ed, &mut a, &d.join("content"));
    // (far from there the street is cut half way along its block by this test itself)
    assert!(bad.iter().all(|b| b.at.x > 500.0), "{bad:?}");
    ed.undo();
    settle(&mut ed, &mut a);
    assert_eq!(files(&ed), was);
    let _ = std::fs::remove_dir_all(d);
}
