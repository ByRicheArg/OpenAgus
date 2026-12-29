//! Road signs: written, read again, put beside the roads and at the corners.

use super::sign_tool::{Hand, Known, Put};
use super::*;
use crate::corners::{Corner, Street};
use crate::sign_model::{self, models, Flow, Kind, Panel, Sign};

fn signs(ed: &Editor) -> Vec<(DVec3, f64, String)> {
    let doc = ed.doc.as_ref().unwrap();
    doc.tiles.iter().flat_map(|(k, t)| { let org = tile_origin(*k); t.tile.objects.iter().filter(|o| sign_model::is_own(&o.file)).map(move |o| (DVec3::new(org.x + o.pos[0], org.y + o.pos[1], o.pos[2]), o.rot[0], o.file.clone())) }).collect()
}

fn hand(ed: &mut Editor, content: &std::path::Path, s: &Sign) {
    let right = s.write(content).unwrap();
    let left = Sign { left: true, ..s.clone() }.write(content).unwrap();
    ed.set_tool(Tool::Objects);
    (ed.object_type, ed.place_heading) = (Some(right.clone()), 0.0);
    ed.signs.hand = Some(Hand { kind: s.kind, right, left });
}

fn put(ed: &mut Editor, a: &mut Assets, p: (f64, f64)) {
    ed.cursor = Some(DVec3::new(p.0, p.1, 0.0));
    let lib = Library::default();
    ed.plan_object(a, &lib);
    assert!(ed.place_object(&lib, false).is_some());
}

#[test]
fn every_sign_is_written_and_read_again_as_it_was() {
    let d = std::env::temp_dir().join(format!("om_signs_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let out = std::env::var("LOOK_OUT").ok();
    let mut all = models();
    let mut own = Sign { kind: Kind::Posts, panels: vec![Panel { text: "ÑANDÚ \"2\"\nMORÓN | 4 km".into(), route: "RP 4".into(), ..Default::default() }], ..Default::default() };
    all.push(("letters of ours", own.clone()));
    for (i, (name, s)) in all.iter().enumerate() {
        let rel = s.write(&d).unwrap();
        assert_eq!(sign_model::read(&d, &rel).as_ref(), Some(s), "{name}");
        assert_eq!(s.write(&d).unwrap(), rel, "the same words, the same file");
        assert_eq!(sign_model::is_corner(&rel), s.kind == Kind::Corner);
        let sco = std::fs::read(omsi_cfg::resolve_path(&d, &rel)).unwrap();
        assert!(sco.windows(6).any(|w| w == b"[mesh]"), "{name}");
        if let Some(o) = &out { s.front((900, 500)).save(format!("{o}/sign_{i:02}.png")).unwrap() }
    }
    // (other words are another object: what stands elsewhere stays as it is)
    let was = own.write(&d).unwrap();
    own.panels[0].text = "HAEDO".into();
    assert_ne!(own.write(&d).unwrap(), was);
    // (nothing written, too much written: still a sign)
    for text in ["", "A|B|C", &"PALABRAS ".repeat(20)] {
        let s = Sign { panels: vec![Panel { text: text.to_string(), ..Default::default() }], ..Default::default() };
        assert!(s.sizes()[0].min_element() > 0.1);
        s.front((300, 200));
        s.write(&d).unwrap();
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The faces of a corner post: the name's part goes from the post where the traffic goes, and
/// reads the right way round from both sides.
#[test]
fn a_plate_points_where_its_street_goes() {
    let mut s = models().into_iter().map(|m| m.1).find(|s| s.kind == Kind::Corner).unwrap();
    for (flow, sign) in [(Flow::On, 1.0f32), (Flow::Back, -1.0)] {
        s.plates[0].flow = flow;
        s.plates[1].flow = flow;
        let src = s.source("t");
        for (part, axis) in [("Face1", glam::Vec3::Y), ("Face2", glam::Vec3::X)] {
            let p = src.model.parts.iter().find(|p| p.name == part).unwrap();
            let along: Vec<f32> = p.mesh.positions.iter().map(|v| v.dot(axis)).collect();
            let (lo, hi) = (along.iter().copied().fold(f32::MAX, f32::min), along.iter().copied().fold(f32::MIN, f32::max));
            assert!((lo + hi) * sign > 0.2, "{flow:?} {part}: {lo} {hi}");
        }
    }
}

#[test]
fn a_sign_goes_to_the_kerb_and_faces_its_traffic() {
    let (mut ed, mut a, d, _, _) = super::lane_tests::streets("signput", &[(true, [(20., 150.), (580., 150.)])]);
    let content = d.join("content");
    hand(&mut ed, &content, &models()[0].1);
    // (south of the road the cars go east, north of it west)
    put(&mut ed, &mut a, (200., 143.));
    put(&mut ed, &mut a, (260., 157.));
    let mut v = signs(&ed);
    v.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(v.len(), 2);
    for (s, (h, side)) in v.iter().zip([(90.0, -1.0), (270.0, 1.0)]) {
        assert!((s.1 - h).abs() < 0.5, "{s:?}");
        assert!((s.0.y - 150.0) * side > 3.0 && (s.0.y - 150.0) * side < 10.0, "beside the road: {s:?}");
        assert!(!sign_model::read(&content, &s.2).unwrap().left);
    }
    // (a gantry stands over the middle)
    hand(&mut ed, &content, &models()[1].1);
    put(&mut ed, &mut a, (330., 144.));
    let g = signs(&ed).into_iter().find(|s| s.2.contains("portico")).unwrap();
    assert!((g.0.y - 150.0).abs() < 0.3 && (g.1 - 90.0).abs() < 0.5, "{g:?}");
    assert!(ed.signs.width.unwrap() > 5.0);
    // written on again, and undone
    let (k, id) = { let doc = ed.doc.as_ref().unwrap(); doc.tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.file == g.2).map(|o| (*k, o.id))).unwrap() };
    let mut s = sign_model::read(&content, &g.2).unwrap();
    s.panels[0].text = "OESTE".into();
    let f = s.write(&content).unwrap();
    assert!(ed.swap_sign(k, id, &f));
    assert_eq!(ed.doc.as_ref().unwrap().object(k, id).unwrap().file, f);
    let mut doc = ed.doc.take().unwrap();
    ed.history.undo(&mut doc);
    assert_eq!(doc.object(k, id).unwrap().file, g.2);
    ed.doc = Some(doc);
    let _ = std::fs::remove_dir_all(d);
}

/// An avenue of both ways and a street of one that cross at (300, 150), as the real ones are
/// known, and one that the map has not.
fn known() -> Vec<Known> {
    let (e, n) = (DVec2::X, DVec2::Y);
    let c = Corner { at: DVec2::new(300., 150.), streets: [Street { name: "Avenida Rivadavia".into(), arms: vec![e, -e], flow: None }, Street { name: "Belgrano".into(), arms: vec![n, -n], flow: Some(n) }] };
    let far = Corner { at: DVec2::new(150., 60.), ..c.clone() };
    let line = |from: i32, d: DVec2| (0..5).map(|i| (from + i * 100, c.at + d * (i as f64 - 2.0) * 110.0)).collect::<Vec<_>>();
    vec![(c.clone(), [line(17_800, e), line(100, -n)]), (far, Default::default())]
}

#[test]
fn a_corner_gets_its_names_numbers_and_ways() {
    let (mut ed, mut a, d, _, _) = super::lane_tests::streets("signcorner", &[(true, [(20., 150.), (580., 150.)]), (true, [(300., 30.), (300., 270.)])]);
    let content = d.join("content");
    let look = models().into_iter().map(|m| m.1).find(|s| s.kind == Kind::Corner).unwrap();
    let steps = ed.history.undo_len();
    let (r, files) = ed.put_corners(&mut a, &content, &known(), &look, true).unwrap();
    assert_eq!(r, Put { placed: 2, no_road: 1, ..Default::default() });
    assert_eq!(files.len(), 2);
    assert_eq!(ed.history.undo_len(), steps + 1, "one step");
    let v = signs(&ed);
    let lanes = crate::lanes::near(ed.doc.as_ref().unwrap(), &mut a, DVec2::new(300., 150.), 40.0).0;
    for (at, _, file) in &v {
        let p = at.truncate();
        assert!(lanes.iter().filter(|l| l.kind == 0).filter_map(|l| l.nearest(p)).all(|n| n.2 > 1.9), "not on the road: {p}");
        // (on the footway: over the kerb, not on the asphalt)
        assert!(at.z > 0.08 && (p - DVec2::new(300., 150.)).length() > 8.0, "{at}");
        assert!((p - DVec2::new(300., 150.)).length() < 20.0, "{p}");
        let s = sign_model::read(&content, file).unwrap();
        println!("SHOW {p} {:?} cross {}", s.plates, s.cross);
        assert_eq!([&s.plates[0].name[..], &s.plates[1].name[..]], ["Av. Rivadavia", "Belgrano"]);
        assert_eq!(s.plates[0].flow, Flow::Both);
        // (the avenue's numbers grow to the east; the street's to the south)
        assert_eq!(s.plates[0].numbers, if p.x > 300.0 { "18000-18100" } else { "17900-18000" });
        assert_eq!(s.plates[0].band, look.plates[0].band);
        assert!(s.plates[1].numbers.contains("300") && s.plates[1].numbers.contains(if p.y > 150.0 { "200" } else { "400" }), "{:?}", s.plates[1]);
    }
    assert!((v[0].0 - v[1].0).truncate().length() > 12.0, "across from each other");
    // (once is enough)
    let again = ed.put_corners(&mut a, &content, &known()[..1], &look, true).unwrap().0;
    assert_eq!(again, Put { there: 1, ..Default::default() });
    let _ = std::fs::remove_dir_all(d);
}

/// The signs on a street and the window, to look at (LOOK_OUT).
#[test]
#[ignore]
fn signs_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    crate::i18n::set(crate::i18n::from_code("es"));
    let (mut ed, mut a, d, _, _) = super::lane_tests::streets("signlook", &[(true, [(20., 150.), (580., 150.)]), (true, [(300., 30.), (300., 270.)])]);
    let content = d.join("content");
    ed.set_tool(Tool::Roads);
    ed.flows.on = true;
    ed.cursor = Some(DVec3::new(300., 60., 0.0));
    ed.flow_click(&mut a);
    super::median_tests::settle(&mut ed, &mut a);
    ed.flows.on = false;
    let all = models();
    let look = all.iter().map(|m| m.1.clone()).find(|s| s.kind == Kind::Corner).unwrap();
    println!("SHOW {:?}", ed.put_corners(&mut a, &content, &known(), &look, true).unwrap().0);
    for (i, p) in [(0, (200., 143.)), (1, (120., 144.)), (2, (230., 142.)), (3, (370., 142.)), (4, (390., 142.)), (5, (410., 142.)), (6, (430., 142.)), (7, (450., 142.))] {
        hand(&mut ed, &content, &all[i].1);
        put(&mut ed, &mut a, p);
    }
    ed.set_tool(Tool::Select);
    ed.select(None);
    let mut shot = |n: &str, at: (f64, f64, f64), far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(at.0, at.1, at.2), far, yaw, pitch, 11.5);
    shot("signs_arm", (200., 146., 3.8), 15.0, 90.0, 4.0);
    shot("signs_arm_back", (200., 146., 3.0), 17.0, 300.0, 12.0);
    shot("signs_gantry", (120., 150., 4.5), 22.0, 90.0, 4.0);
    shot("signs_side", (400., 144., 1.6), 30.0, 62.0, 8.0);
    shot("signs_posts", (232., 142., 1.8), 9.0, 80.0, 6.0);
    shot("signs_small", (420., 143., 1.6), 14.0, 72.0, 6.0);
    let v: Vec<DVec3> = signs(&ed).into_iter().filter(|s| sign_model::is_corner(&s.2)).map(|s| s.0).collect();
    for (i, p) in v.iter().enumerate() {
        let to = roads::heading_of(p.truncate() - DVec2::new(300., 150.));
        let mut shot = |n: String, far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(p.x, p.y, 2.75), far, yaw, pitch, 11.5);
        shot(format!("corner_{i}"), 2.3, to, 2.0);
        shot(format!("corner_{i}_far"), 24.0, to + 20.0, 28.0);
    }
    let mut w = crate::ui_sign::SignUi::default();
    w.open = true;
    super::look_tests::look_ui(&format!("{out}/signs_window.png"), 760, 900, |ctx| { w.window(ctx, &ed, None, DVec2::ZERO); });
    let mut w = crate::ui_sign::SignUi::default();
    (w.open, w.sign) = (true, look);
    let g = crate::geo::Georef::Local { at: DVec2::ZERO, lat: -34.65, lon: -58.62, rot: 0.0 };
    super::look_tests::look_ui(&format!("{out}/signs_corner_window.png"), 760, 1100, |ctx| { w.window(ctx, &ed, Some(g), DVec2::ZERO); });
    let _ = std::fs::remove_dir_all(d);
}
