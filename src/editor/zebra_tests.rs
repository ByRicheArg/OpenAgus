//! Zebra crossings: on every kind of junction and in the streets with one click, painted on the
//! asphalt with a way over for those on foot, and taken away again.

use super::median_tests::{drawn, only, settle, NEAR, X};
use super::zebra_tool::Which;
use super::*;

fn press(ed: &mut Editor, a: &mut Assets, x: f64, y: f64) {
    ed.set_tool(Tool::Roads);
    ed.insert_crossing.on = true;
    ed.cursor = Some(DVec3::new(x, y, 0.));
    ed.plan_road(a);
    ed.zebra_click(a);
    for _ in 0..3 { settle(ed, a) }
    ed.insert_crossing.on = false;
}

fn said(ed: &Editor) -> Vec<String> { ed.toasts.iter().map(|t| t.text.clone()).collect() }

/// The zebra crossings of all the junctions: where each junction is and the ways out they are on.
fn zebras(ed: &Editor, content: &std::path::Path) -> Vec<(DVec2, f64)> {
    let mut v = Vec::new();
    for (k, t) in &ed.doc.as_ref().unwrap().tiles {
        for o in &t.tile.objects {
            let at = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            let sco = omsi_cfg::resolve_path(content, &o.file);
            if is_own_junction(&o.file) {
                let c = crate::junction::Options::read(&sco).crossings;
                // (what is asked for is painted, and only that; and somebody can walk over it)
                let x = omsi_cfg::decode_text(&std::fs::read(sco.with_extension("x").parent().unwrap().join("model").join(sco.with_extension("x").file_name().unwrap())).unwrap()).to_string();
                assert_eq!(x.contains("om_zebra_white"), !c.is_empty(), "{}", o.file);
                v.extend(c.into_iter().map(|h| (at, h)));
            } else if crate::cjunction::is_creator_object(&o.file) {
                v.extend(crate::cjunction::Junction::read(&sco).unwrap().arms.iter().filter(|a| a.crosswalk).map(|a| (at, a.heading)));
            }
        }
    }
    v
}

/// Every street of the maker's junctions still ends where its arm does.
fn joined(ed: &Editor, a: &Assets) {
    let (doc, roots) = (ed.doc.as_ref().unwrap(), a.roots());
    for (k, t) in &doc.tiles {
        for o in t.tile.objects.iter().filter(|o| crate::cjunction::is_creator_object(&o.file)) {
            let d = crate::cjunction::map::Draft::open(doc, &roots, *k, o.id).unwrap();
            assert!(d.links.iter().all(|l| l.is_some()), "{} at {:?}", o.file, d.centre);
        }
    }
}

fn look(ed: &mut Editor, a: &mut Assets, d: &std::path::Path, name: &str, at: (f64, f64), far: f64) {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let tool = ed.tool;
    ed.set_tool(Tool::Select);
    ed.select(None);
    super::look_tests::look(ed, a, d, &format!("{out}/{name}.png"), DVec3::new(at.0, at.1, 0.), far, 0.0, 55.0, 13.0);
    ed.set_tool(tool);
}

#[test]
fn zebras_at_the_street_makers_junctions() {
    let input = super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina);
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("zebra", &input, true);
    let content = d.join("content");
    assert!(zebras(&ed, &content).is_empty());
    let (_, had) = super::tour_tests::drive(&ed, &mut a, &content);
    look(&mut ed, &mut a, &d, "zebra_before", (310., 60.), 50.);
    // each street of a junction, by its corner; the same click again takes it away
    for (x, y, out) in [(296., 60., 270.), (324., 60., 90.), (310., 74., 0.), (310., 46., 180.)] {
        ed.toasts.clear();
        press(&mut ed, &mut a, x, y);
        let z = zebras(&ed, &content);
        assert!(z.iter().any(|z| (z.0 - DVec2::new(310., 60.)).length() < 3. && roads::signed_deg(z.1 - out).abs() < 5.), "{x} {y}: {z:?} {:?}", said(&ed));
        joined(&ed, &a);
    }
    assert_eq!(zebras(&ed, &content).len(), 4);
    look(&mut ed, &mut a, &d, "zebra_maker", (310., 60.), 50.);
    press(&mut ed, &mut a, 294., 60.);
    assert_eq!(zebras(&ed, &content).len(), 3);
    ed.undo();
    assert_eq!(zebras(&ed, &content).len(), 4);
    for _ in 0..4 { ed.undo() }
    assert!(zebras(&ed, &content).is_empty());
    // from its properties
    let (k, id) = ed.maker_plates()[0];
    let arms = ed.maker_zebras(k, id).unwrap().len();
    ed.select(Some(Sel::Object(k, id)));
    ed.insert_crossing.ask = Some(crate::crossing_insert::Ask::Arm(k, id, None, true));
    for _ in 0..3 { settle(&mut ed, &mut a) }
    assert_eq!(zebras(&ed, &content).len(), arms);
    let Some(Sel::Object(k, id)) = ed.selection().first().copied() else { panic!("it stays selected") };
    assert!(ed.maker_zebras(k, id).unwrap().iter().all(|z| z.1));
    ed.undo();
    // the whole map: every street but the one of earth, one step
    let (done, left) = ed.zebras_everywhere(&mut a, Which::All, true);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    println!("SHOW everywhere {done} left {left}: {}", zebras(&ed, &content).len());
    assert!(done >= 12 && left == 0, "{done} {left}");
    let z = zebras(&ed, &content);
    let earth = |z: &(DVec2, f64)| (z.0.x - 90.).abs() < 3. && (roads::signed_deg(z.1).abs() < 5. || roads::signed_deg(z.1 - 180.).abs() < 5.);
    assert!(!z.iter().any(earth), "on earth: {:?}", z.iter().filter(|z| earth(z)).collect::<Vec<_>>());
    assert!(z.len() >= 40, "{}", z.len());
    joined(&ed, &a);
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    super::tour_tests::tell("zebras", far, &bad);
    println!("SHOW steps before {} after {}", had.len(), bad.len());
    assert!(!bad.iter().any(|b| b.fall || b.middle) && bad.len() <= had.len());
    look(&mut ed, &mut a, &d, "zebra_map", (375., 110.), 150.);
    look(&mut ed, &mut a, &d, "zebra_boulevard", (440., 160.), 50.);
    // in the middle of a block too, and away again
    press(&mut ed, &mut a, 255., 160.);
    assert_eq!(zebras(&ed, &content).len(), z.len() + 1, "{:?}", said(&ed));
    press(&mut ed, &mut a, 255., 160.);
    assert_eq!(zebras(&ed, &content).len(), z.len());
    ed.undo();
    ed.undo();
    ed.zebras_everywhere(&mut a, Which::All, false);
    assert!(zebras(&ed, &content).is_empty());
    ed.undo();
    ed.undo();
    assert!(zebras(&ed, &content).is_empty(), "one step");
    assert_eq!(ed.zebras_everywhere(&mut a, Which::Lights, true).0, 0, "none has lights");
    let _ = std::fs::remove_dir_all(d);
}

/// Streets run together into one junction had a box to tick that did nothing.
#[test]
fn zebras_at_joint_and_common_junctions() {
    for (tag, streets) in [("zjoint", NEAR), ("zcross", X)] {
        for on_through in [false, true] {
            let (mut ed, mut a, d) = drawn(&format!("{tag}{on_through}"), 2.0, true, streets, on_through);
            super::aim_tests::ready(&mut ed, &mut a);
            let content = d.join("content");
            let (k, id) = only(&ed);
            let joint = crate::junction::merged::is_merged(&omsi_cfg::resolve_path(&content, &ed.doc.as_ref().unwrap().object(k, id).unwrap().file));
            assert_eq!(joint, tag == "zjoint");
            // (a metre inside the end of each street)
            let arms = ed.arms_of_plate(&mut a, id);
            let clicks: Vec<(f64, f64)> = arms.iter().map(|r| { let s = ed.doc.as_ref().unwrap().spline(r.key, r.id).unwrap(); let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(r.key)); let p = c.point_at(if r.at_end { s.length } else { 0.0 }); (p.x, p.y) }).collect();
            assert_eq!(clicks.len(), 4);
            println!("SHOW {tag} {clicks:?}");
            let ways = |ed: &Editor, a: &mut Assets| { let (k, id) = only(ed); let f = ed.doc.as_ref().unwrap().object(k, id).unwrap().file.clone(); let _ = a; omsi_scenery::sco::SceneryObject::load(&omsi_cfg::resolve_path(&content, &f)).unwrap().paths.iter().filter(|p| p.kind == 1).count() };
            let before = ways(&ed, &mut a);
            for (n, c) in clicks.iter().enumerate() {
                ed.toasts.clear();
                press(&mut ed, &mut a, c.0, c.1);
                super::aim_tests::ready(&mut ed, &mut a);
                assert_eq!(zebras(&ed, &content).len(), n + 1, "{tag} {c:?}: {:?}", said(&ed));
            }
            assert!(ways(&ed, &mut a) >= before + 4);
            look(&mut ed, &mut a, &d, &format!("{tag}{on_through}"), (141., 150.), 50.);
            // made again it keeps them
            let (_, id) = only(&ed);
            ed.remake_junction(id);
            settle(&mut ed, &mut a);
            super::aim_tests::ready(&mut ed, &mut a);
            assert_eq!(zebras(&ed, &content).len(), 4);
            for (n, c) in clicks.iter().enumerate() {
                press(&mut ed, &mut a, c.0, c.1);
                super::aim_tests::ready(&mut ed, &mut a);
                assert_eq!(zebras(&ed, &content).len(), 3 - n, "{tag} {c:?} off: {:?}", said(&ed));
            }
            // (with lights the walkers have theirs)
            let (_, id) = only(&ed);
            let mut o = crate::junction::Options { lights: true, ..Default::default() };
            o.plan = Some(crate::signal_plan::Choice { template: crate::signal_plan::Template::TwoPhase, times: crate::signal_plan::Times { greens: Vec::new(), yellow: 3.0, all_red: 2.0, red_yellow: 2.0 } });
            ed.set_junction_options(id, o);
            settle(&mut ed, &mut a);
            super::aim_tests::ready(&mut ed, &mut a);
            assert_eq!(ed.zebras_everywhere(&mut a, Which::Lights, true).0, 1);
            settle(&mut ed, &mut a);
            assert_eq!(zebras(&ed, &content).len(), 4);
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn arms_and_zebras(ed: &Editor, a: &mut Assets, d: &std::path::Path) -> Vec<(DVec2, usize, usize)> {
    let content = d.join("content");
    let mut v = Vec::new();
    for id in ed.own_plates() {
        let arms = ed.plate_streets(a, id);
        let n = arms.len();
        let (k, o) = ed.doc.as_ref().unwrap().tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.id == id).map(|o| (*k, o.clone()))).unwrap();
        // (one asked for on a street counts for another a few degrees off as well)
        let had = crate::junction::Options::read(&omsi_cfg::resolve_path(&content, &o.file));
        let z = arms.iter().filter(|a| had.crossing_at(a.1)).count();
        v.push((tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]), n, z));
    }
    v
}

/// Everything a person can draw with a few streets, by hand.
fn by_hand() -> Vec<(&'static str, Vec<(bool, [(f64, f64); 2])>)> {
    vec![
        ("T", super::median_tests::T.to_vec()), ("X", X.to_vec()), ("NEAR", NEAR.to_vec()),
        ("Y", vec![(true, [(40., 150.), (260., 150.)]), (false, [(240., 260.), (150., 150.)])]),
        ("SHARP", vec![(true, [(40., 150.), (260., 150.)]), (false, [(270., 200.), (150., 150.)])]),
        ("BLOCKS", vec![(true, [(20., 150.), (280., 150.)]), (false, [(80., 20.), (80., 280.)]), (false, [(200., 20.), (200., 280.)]), (false, [(20., 230.), (280., 230.)])]),
        ("FIVE", vec![(true, [(20., 150.), (280., 150.)]), (false, [(150., 20.), (150., 280.)]), (false, [(150., 150.), (260., 250.)])]),
    ]
}

/// The junctions' lights, and the heads that stand for them.
fn lit(ed: &Editor) -> Vec<(bool, usize)> {
    let doc = ed.doc.as_ref().unwrap();
    ed.own_plates().into_iter().map(|id| (ed.plate_options(id).unwrap().2.lights, crate::junction::children(doc, id).len())).collect()
}

#[test]
fn what_junctions_have_is_kept_as_more_streets_are_drawn() {
    for (name, s) in by_hand() {
        for style in [true, false] {
            let (mut ed, mut a, d) = super::line236_tests::begin(&format!("hand{name}{style}"));
            let (plain, av) = (ed.road_type.clone().unwrap(), super::median_tests::avenue(&d, &mut a, 0.0, false));
            if style {
                for t in [&plain, &av] {
                    let mut st = ed.road_styles.get(t);
                    (st.crossings, st.lights) = (true, true);
                    ed.road_styles.set(t, st);
                }
            }
            let all = |ed: &mut Editor, a: &mut Assets, what: &str| {
                super::aim_tests::ready(ed, a);
                let v = arms_and_zebras(ed, a, &d);
                assert!(!v.is_empty() && v.iter().all(|j| j.1 == j.2), "{name} style={style} {what}: {v:?}");
                let l = lit(ed);
                assert!(l.iter().all(|l| l.0 && l.1 >= 2), "{name} style={style} {what}: lights {l:?}");
            };
            for (wide, p) in &s {
                ed.road_type = Some(if *wide { av.clone() } else { plain.clone() });
                super::line236_tests::draw(&mut ed, &mut a, &p.map(|p| DVec2::new(p.0, p.1)));
                super::aim_tests::ready(&mut ed, &mut a);
            }
            if !style {
                assert!(arms_and_zebras(&ed, &mut a, &d).iter().all(|j| j.2 == 0));
                // each by a click with the tools
                ed.set_tool(Tool::Roads);
                for id in ed.own_plates() {
                    let at = ed.plate_options(id).unwrap().1;
                    (ed.insert_crossing.on, ed.insert_crossing.lamps) = (true, true);
                    ed.cursor = Some(at.extend(0.0));
                    ed.plan_road(&mut a);
                    ed.zebra_click(&mut a);
                    settle(&mut ed, &mut a);
                }
                (ed.insert_crossing.on, ed.insert_crossing.lamps) = (false, false);
                assert!(lit(&ed).iter().all(|l| l.0 && l.1 >= 2), "{name}: {:?} {:?}", lit(&ed), said(&ed));
                super::aim_tests::ready(&mut ed, &mut a);
                ed.zebras_everywhere(&mut a, Which::Lights, true);
            }
            all(&mut ed, &mut a, "made");
            let steps = ed.history.undo_len();
            ed.road_type = Some(plain.clone());
            super::line236_tests::draw(&mut ed, &mut a, &[DVec2::new(20., 100.), DVec2::new(280., 170.)]);
            // (what another junction had is not given to a new one of its own)
            super::aim_tests::ready(&mut ed, &mut a);
            let v = arms_and_zebras(&ed, &mut a, &d);
            println!("SHOW {name} {style}: {v:?} {:?}", lit(&ed));
            if name != "BLOCKS" || style { all(&mut ed, &mut a, "one more street") }
            assert_eq!(ed.history.undo_len(), steps + 1, "{name}: one step");
            look(&mut ed, &mut a, &d, &format!("hand_{name}_{style}"), (165., 150.), 70.);
            ed.undo();
            all(&mut ed, &mut a, "undone");
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[test]
fn lights_at_the_street_makers_junctions() {
    let input = super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina);
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("lamps", &input, true);
    let at = DVec2::new(310., 60.);
    let find = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (*k, o))).find(|(k, o)| (is_own_junction(&o.file) || crate::cjunction::is_creator_object(&o.file)) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]) - at).length() < 3.0).map(|(k, o)| (k, o.id)).unwrap();
    press(&mut ed, &mut a, 296., 60.);
    let (k, id) = find(&ed);
    assert_eq!(ed.lights_of(k, id), Some(false));
    ed.select(Some(Sel::Object(k, id)));
    ed.insert_crossing.ask = Some(crate::crossing_insert::Ask::Lights(k, id, true));
    for _ in 0..3 { settle(&mut ed, &mut a) }
    let (k, id) = find(&ed);
    assert_eq!(ed.lights_of(k, id), Some(true), "{:?}", said(&ed));
    assert!(ed.selection().contains(&Sel::Object(k, id)));
    assert!(crate::junction::children(ed.doc.as_ref().unwrap(), id).len() >= 2);
    assert_eq!(ed.plate_options(id).unwrap().2.crossings.len(), 1, "its zebra stays");
    look(&mut ed, &mut a, &d, "lamps_maker", (310., 60.), 50.);
    ed.undo();
    let (k, id) = find(&ed);
    assert_eq!(ed.lights_of(k, id), Some(false));
    let _ = std::fs::remove_dir_all(d);
}
