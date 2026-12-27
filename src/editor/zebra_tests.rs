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
