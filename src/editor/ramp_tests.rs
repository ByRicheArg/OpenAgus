//! Ramps at the corners and entrances cut into a street, on a map.

use super::gutter_tests::look;
use super::median_tests::{drawn, settle, NEAR, X};
use super::street_tool::{Does, WayIn};
use super::*;

/// The corners of what wears this picture on every plate, on the map.
fn wearing(ed: &Editor, d: &std::path::Path, name: &str) -> Vec<DVec3> {
    let content = d.join("content");
    let mut v = Vec::new();
    for (k, t) in &ed.doc.as_ref().unwrap().tiles {
        for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file) || crate::cjunction::is_creator_object(&o.file)) {
            let f = omsi_cfg::resolve_path(&content, &o.file);
            let text = omsi_cfg::decode_text(&std::fs::read(&f).unwrap());
            let mesh = text.lines().skip_while(|l| l.trim() != "[mesh]").nth(1).unwrap().trim().to_string();
            let m = omsi_o3d::load_mesh(&f.with_file_name("model").join(mesh)).unwrap();
            let org = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            for p in m.triangles.iter().filter(|t| m.materials[t.material as usize].texture.to_lowercase().contains(name)).flat_map(|t| t.indices).map(|i| m.vertices[i as usize].position) {
                v.push((org + roads::turn_cw(DVec2::new(p.x as f64, p.z as f64), o.rot[0])).extend(o.pos[2] + p.y as f64));
            }
        }
    }
    v
}

fn press(ed: &mut Editor, a: &mut Assets, x: f64, y: f64) {
    ed.set_tool(Tool::Roads);
    (ed.insert_crossing.on, ed.insert_crossing.ramps) = (true, true);
    ed.cursor = Some(DVec3::new(x, y, 0.));
    ed.plan_road(a);
    ed.zebra_click(a);
    for _ in 0..3 { settle(ed, a) }
    (ed.insert_crossing.on, ed.insert_crossing.ramps) = (false, false);
}

#[test]
fn ramps_at_the_roads_tools_junctions() {
    let (mut ed, mut a, d) = drawn("rampx", 2.0, true, X, false);
    let content = d.join("content");
    press(&mut ed, &mut a, 150., 166.);
    let v = wearing(&ed, &d, "om_ramp");
    assert!(!v.is_empty() && v.iter().all(|p| p.y > 154.), "{:?} {v:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    assert!(v.iter().any(|p| p.x < 146.) && v.iter().any(|p| p.x > 154.), "both kerbs: {v:?}");
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |e, p| (e.0.min(p.z), e.1.max(p.z)));
    assert!(hi - lo > 0.08, "it goes up: {lo} {hi}");
    press(&mut ed, &mut a, 150., 166.);
    assert!(wearing(&ed, &d, "om_ramp").is_empty());
    assert_eq!(ed.ramps_everywhere(&mut a, true), 1);
    settle(&mut ed, &mut a);
    assert!(ed.zebras_everywhere(&mut a, super::zebra_tool::Which::All, true).0 == 1);
    settle(&mut ed, &mut a);
    let v = wearing(&ed, &d, "om_ramp");
    let places = v.iter().fold(Vec::<DVec3>::new(), |mut s, p| { if s.iter().all(|q| (*q - *p).length() > 2.4) { s.push(*p) } s });
    assert!(places.len() >= 8, "eight of them: {places:?}");
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "rampa_x", (150., 150.), 34., 20., 38.);
    look(&mut ed, &mut a, &d, "rampa_x2", (156., 157.), 10., 215., 28.);
    assert_eq!(ed.ramps_everywhere(&mut a, true), 0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn ramps_at_joint_junctions_and_the_street_makers() {
    let (mut ed, mut a, d) = drawn("rampnear", 2.0, true, NEAR, false);
    assert_eq!(ed.ramps_everywhere(&mut a, true), 1);
    settle(&mut ed, &mut a);
    assert!(!wearing(&ed, &d, "om_ramp").is_empty());
    look(&mut ed, &mut a, &d, "rampa_unidos", (141., 150.), 45., 20., 35.);
    let _ = std::fs::remove_dir_all(d);
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("rampmaker", &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
    let n = ed.ramps_everywhere(&mut a, true);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    assert!(n >= 6, "{n}");
    let v = wearing(&ed, &d, "om_ramp");
    assert!(v.iter().any(|p| (p.truncate() - DVec2::new(200., 150.)).length() < 14.), "{v:?}");
    look(&mut ed, &mut a, &d, "rampa_2", (200., 150.), 24., 62., 30.);
    let one = *v.iter().filter(|p| p.x < 200. && p.y < 150.).min_by(|p, q| (p.truncate() - DVec2::new(200., 150.)).length().total_cmp(&(q.truncate() - DVec2::new(200., 150.)).length())).unwrap();
    for (i, yaw) in [20., 110., 200., 290.].into_iter().enumerate() { look(&mut ed, &mut a, &d, &format!("rampa_cerca{i}"), (one.x, one.y), 7., yaw, 30.) }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn entrances_cut_into_a_street() {
    let (mut ed, mut a, d) = drawn("entrance", 3.0, true, &[(false, [(60., 100.), (240., 100.)])], false);
    let content = d.join("content");
    let street = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.splines).filter(|s| !s.deleted).count();
    let was = street(&ed);
    ed.road_tools_off();
    ed.street.on = true;
    ed.street.does = Does::Garage;
    for (way, wide, into, x, y) in [(WayIn::Lowered, 3.0, 0.0, 100., 106.), (WayIn::Mouth, 8.0, 6.0, 150., 94.), (WayIn::Lowered, 5.0, 4.0, 200., 94.)] {
        (ed.street.way_in, ed.street.wide, ed.street.into) = (way, wide, into);
        ed.cursor = Some(DVec3::new(x, y, 0.));
        ed.street_click(&mut a);
        settle(&mut ed, &mut a);
    }
    assert!(street(&ed) > was, "{:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    let pieces: Vec<(TileKey, i64)> = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(|o| (*k, o.id))).collect();
    assert_eq!(pieces.len(), 3);
    let slab = wearing(&ed, &d, "om_entrance.png");
    assert!(slab.iter().any(|p| p.y > 103. && (p.x - 100.).abs() < 1.7) && slab.iter().any(|p| p.y < 91. && (p.x - 200.).abs() < 2.7), "{slab:?}");
    assert!(!slab.iter().any(|p| (p.x - 150.).abs() < 10.));
    let kerb = wearing(&ed, &d, "om_entrance_kerb");
    assert!(kerb.iter().any(|p| (p.x - 150.).abs() > 4.5 && (p.x - 150.).abs() < 8.), "{kerb:?}");
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "entrada_plana", (100., 104.), 12., 200., 25.);
    look(&mut ed, &mut a, &d, "entrada_boca", (150., 94.), 20., 20., 30.);
    look(&mut ed, &mut a, &d, "entrada_boca2", (150., 92.), 17., 200., 30.);
    look(&mut ed, &mut a, &d, "entrada_plana3", (100., 104.), 12., 20., 28.);
    look(&mut ed, &mut a, &d, "entrada_plana2", (200., 94.), 14., 35., 25.);
    // changed in its properties, and taken out
    let (k, id) = *pieces.iter().find(|p| ed.junction_options_of(p.0, p.1).entry.is_some_and(|e| e.kind == crate::junction::kerbs::Kind::Road)).unwrap();
    let mut o = ed.junction_options_of(k, id);
    let e = o.entry.unwrap();
    o.entry = Some(crate::junction::kerbs::Entry { right: !e.right, ..e });
    ed.set_junction_options(id, o);
    settle(&mut ed, &mut a);
    assert!(wearing(&ed, &d, "om_entrance_kerb").iter().any(|p| (p.x - 150.).abs() < 8. && p.y > 103.));
    let (_, id) = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(|o| (*k, o.id))).collect::<Vec<_>>().into_iter().find(|p| ed.junction_options_of(p.0, p.1).entry.is_some_and(|e| e.kind == crate::junction::kerbs::Kind::Road)).unwrap();
    ed.set_junction_options(id, Default::default());
    settle(&mut ed, &mut a);
    assert_eq!(ed.own_plates().len(), 2);
    assert!(ed.road_at(DVec2::new(150., 100.)).is_some(), "joined again");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_street_keeps_its_kerb_alone() {
    let (mut ed, mut a, d) = drawn("kerbalone", 2.0, true, X, false);
    let content = d.join("content");
    let walks = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.splines).filter(|s| !s.deleted).map(|s| crate::sli::Sli::from_bytes(&std::fs::read(omsi_cfg::resolve_path(&content, &s.file)).unwrap()).paths.iter().filter(|p| p.kind == 1).count()).collect::<Vec<_>>();
    let was = walks(&ed);
    assert!(was.iter().all(|n| *n == 2));
    ed.road_tools_off();
    (ed.street.on, ed.street.does, ed.street.on_through) = (true, Does::Walk(true), true);
    ed.cursor = Some(DVec3::new(150., 200., 0.));
    ed.street_click(&mut a);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    let now = walks(&ed);
    assert!(now.contains(&0) && now.contains(&2), "{now:?} {:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "cordon_1", (150., 158.), 34., 20., 35.);
    look(&mut ed, &mut a, &d, "cordon_cerca", (155., 168.), 9., 335., 25.);
    // the avenue's on one side alone
    (ed.street.one_side, ed.street.on_through) = (true, true);
    ed.cursor = Some(DVec3::new(90., 158., 0.));
    ed.street_click(&mut a);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    assert!(walks(&ed).contains(&1), "{:?} {:?}", walks(&ed), ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    look(&mut ed, &mut a, &d, "cordon_2", (150., 150.), 40., 20., 40.);
    (ed.street.one_side, ed.street.does) = (false, Does::Walk(false));
    for p in [(90., 150.), (150., 200.)] {
        ed.cursor = Some(DVec3::new(p.0, p.1 + 3., 0.));
        ed.street_click(&mut a);
        for _ in 0..3 { settle(&mut ed, &mut a) }
    }
    assert_eq!(walks(&ed), was, "{:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(d);
}

/// An earth street, its junction with another, and entrances of earth on it and on a paved one.
#[test]
fn earth_streets_have_earth_entrances() {
    let (mut ed, mut a, d) = super::line236_tests::begin("earth");
    let roots = crate::install::Roots { omsi: d.join("omsi"), content: d.join("content") };
    let paved = ed.road_type.clone().unwrap();
    let rels = crate::earth_street::make(&roots).unwrap();
    assert!(a.spline_wait(&rels[0], 8000).is_some_and(|m| m.joinable()));
    super::line236_tests::draw(&mut ed, &mut a, &[DVec2::new(60., 150.), DVec2::new(240., 150.)]);
    ed.road_type = Some(rels[0].clone());
    super::line236_tests::draw(&mut ed, &mut a, &[DVec2::new(150., 60.), DVec2::new(150., 240.)]);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    assert!(!ed.own_plates().is_empty());
    assert!(!super::zebra_tool::paved(&mut a, &rels[0]) && super::zebra_tool::paved(&mut a, &paved));
    ed.road_tools_off();
    (ed.street.on, ed.street.does, ed.street.way_in, ed.street.wide, ed.street.into) = (true, Does::Garage, WayIn::Earth, 3.5, 5.0);
    for (x, y) in [(156., 200.), (144., 90.), (200., 156.)] {
        ed.cursor = Some(DVec3::new(x, y, 0.));
        ed.street_click(&mut a);
        for _ in 0..3 { settle(&mut ed, &mut a) }
    }
    let pieces = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(|o| (*k, o.id))).collect::<Vec<_>>().into_iter().filter(|p| ed.junction_options_of(p.0, p.1).entry.is_some()).count();
    assert_eq!(pieces, 3, "{:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &d.join("content"));
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "tierra_cruce", (150., 156.), 34., 20., 32.);
    look(&mut ed, &mut a, &d, "tierra_entrada", (154., 200.), 15., 120., 27.);
    look(&mut ed, &mut a, &d, "tierra_en_asfalto", (200., 155.), 15., 200., 27.);
    let _ = std::fs::remove_dir_all(d);
}

/// On streets made from photographs (`LOOK_OUT=dir`).
#[test]
#[ignore]
fn entrances_to_look_at() {
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("entrylook", &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
    ed.road_tools_off();
    ed.street.on = true;
    ed.street.does = Does::Garage;
    for (way, wide, into, x, y) in [(WayIn::Mouth, 8.0, 7.0, 232., 157.), (WayIn::Lowered, 3.0, 0.0, 250., 157.), (WayIn::Lowered, 4.0, 3.0, 262., 157.)] {
        (ed.street.way_in, ed.street.wide, ed.street.into) = (way, wide, into);
        ed.cursor = Some(DVec3::new(x, y, 0.));
        ed.street_click(&mut a);
        for _ in 0..3 { settle(&mut ed, &mut a) }
        println!("LOOK {:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    }
    look(&mut ed, &mut a, &d, "foto_boca", (232., 154.), 19., 20., 27.);
    look(&mut ed, &mut a, &d, "foto_plana", (250., 154.), 11., 25., 27.);
    look(&mut ed, &mut a, &d, "foto_todas", (244., 153.), 34., 15., 30.);
    (ed.street.does, ed.street.one_side) = (Does::Walk(true), false);
    ed.cursor = Some(DVec3::new(200., 110., 0.));
    ed.street_click(&mut a);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    look(&mut ed, &mut a, &d, "foto_cordon", (200., 120.), 20., 200., 25.);
    look(&mut ed, &mut a, &d, "foto_cordon2", (200., 136.), 26., 160., 28.);
    let _ = std::fs::remove_dir_all(d);
}
