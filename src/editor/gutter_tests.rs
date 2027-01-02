//! The channels the rain water crosses the streets in at the corners, on every kind of junction.

use super::median_tests::{drawn, settle, NEAR, X};
use super::*;

fn press(ed: &mut Editor, a: &mut Assets, x: f64, y: f64) {
    ed.set_tool(Tool::Roads);
    (ed.insert_crossing.on, ed.insert_crossing.water) = (true, true);
    ed.toasts.clear();
    ed.cursor = Some(DVec3::new(x, y, 0.));
    ed.plan_road(a);
    ed.zebra_click(a);
    for _ in 0..3 { settle(ed, a) }
    (ed.insert_crossing.on, ed.insert_crossing.water) = (false, false);
}

/// Where the concrete of the map's channels lies lowest under the street: its corners on the map
/// more than 4 cm under the highest of its piece.
fn deep(ed: &Editor, d: &std::path::Path) -> Vec<DVec2> {
    let content = d.join("content");
    let mut v = Vec::new();
    for (k, t) in &ed.doc.as_ref().unwrap().tiles {
        for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file) || crate::cjunction::is_creator_object(&o.file)) {
            let f = omsi_cfg::resolve_path(&content, &o.file);
            let text = omsi_cfg::decode_text(&std::fs::read(&f).unwrap());
            let mesh = text.lines().skip_while(|l| l.trim() != "[mesh]").nth(1).unwrap().trim().to_string();
            let m = omsi_o3d::load_mesh(&f.with_file_name("model").join(mesh)).unwrap();
            let at = |i: u32| m.vertices[i as usize].position;
            let bed: Vec<glam::Vec3> = m.triangles.iter().filter(|t| m.materials[t.material as usize].texture.to_lowercase().contains("om_cuneta")).flat_map(|t| t.indices.map(at)).map(|p| glam::Vec3::new(p.x, p.y, p.z)).collect();
            let high = bed.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            let org = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            v.extend(bed.iter().filter(|p| p.y < high - 0.04).map(|p| org + crate::roads::turn_cw(DVec2::new(p.x as f64, p.z as f64), o.rot[0])));
        }
    }
    v
}

fn near(v: &[DVec2], x: f64, y: f64) -> bool { v.iter().any(|p| (*p - DVec2::new(x, y)).length() < 1.2) }

pub(super) fn look(ed: &mut Editor, a: &mut Assets, d: &std::path::Path, name: &str, at: (f64, f64), far: f64, yaw: f64, pitch: f64) {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    ed.set_tool(Tool::Select);
    ed.select(None);
    super::look_tests::look(ed, a, d, &format!("{out}/{name}.png"), DVec3::new(at.0, at.1, 0.), far, yaw, pitch, 13.0);
}

#[test]
fn on_a_junction_of_the_roads_tool() {
    let (mut ed, mut a, d) = drawn("waterx", 2.0, true, X, false);
    let content = d.join("content");
    assert!(deep(&ed, &d).is_empty());
    // the street from the north, by its corner
    press(&mut ed, &mut a, 150., 166.);
    let v = deep(&ed, &d);
    assert!(!v.is_empty() && v.iter().all(|p| p.y > 154. && (p.x - 150.).abs() < 18.), "{:?} {v:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    assert!(v.iter().any(|p| p.x < 147.) && v.iter().any(|p| p.x > 153.), "right across it");
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "agua_x", (150., 156.), 26., 20., 30.);
    // kept when the junction is made again; the same click takes it away
    let id = super::median_tests::only(&ed);
    let o = ed.junction_options_of(id.0, id.1);
    assert_eq!(o.gutters.len(), 1);
    press(&mut ed, &mut a, 150., 166.);
    assert!(deep(&ed, &d).is_empty());
    // all the map's: along the avenue, across both sides
    assert_eq!(ed.gutters_everywhere(&mut a, true), 1);
    settle(&mut ed, &mut a);
    let v = deep(&ed, &d);
    assert!(v.iter().any(|p| p.y > 154.) && v.iter().any(|p| p.y < 146.) && v.iter().all(|p| (p.y - 150.).abs() > 4.), "{v:?}");
    assert_eq!(ed.gutters_everywhere(&mut a, true), 0);
    ed.undo();
    settle(&mut ed, &mut a);
    assert!(deep(&ed, &d).is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn on_a_joint_junction() {
    let (mut ed, mut a, d) = drawn("waternear", 2.0, true, NEAR, false);
    assert_eq!(ed.gutters_everywhere(&mut a, true), 1);
    settle(&mut ed, &mut a);
    let v = deep(&ed, &d);
    look(&mut ed, &mut a, &d, "agua_unidos", (141., 150.), 45., 20., 35.);
    let span = |up: bool| v.iter().filter(|p| (p.y > 150.) == up).fold((f64::MAX, f64::MIN), |e, p| (e.0.min(p.x), e.1.max(p.x)));
    println!("WATER north {:?} south {:?}", span(true), span(false));
    assert!(v.iter().any(|p| p.y > 154. && (p.x - 130.).abs() < 3.) && v.iter().any(|p| p.y < 146. && (p.x - 152.).abs() < 3.), "{v:?}");
    assert!(!v.iter().any(|p| p.y > 154. && (p.x - 152.).abs() < 3.), "not where no street comes in");
    assert_eq!(ed.gutters_everywhere(&mut a, false), 1);
    settle(&mut ed, &mut a);
    assert!(deep(&ed, &d).is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn at_the_street_makers_junctions() {
    let (mut ed, mut a, d, _) = super::photo_street_tests::built("watermaker", &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
    let content = d.join("content");
    press(&mut ed, &mut a, 200., 145.);
    let v = deep(&ed, &d);
    assert!(near(&v, 200., 156.5) || v.iter().any(|p| (p.x - 200.).abs() < 2. && p.y > 152. && p.y < 159.), "{:?} {v:?}", ed.toasts.iter().map(|t| &t.text).collect::<Vec<_>>());
    let n = ed.gutters_everywhere(&mut a, true);
    for _ in 0..3 { settle(&mut ed, &mut a) }
    println!("WATER {n} junctions");
    assert!(n >= 6, "{n}");
    let (far, bad) = super::tour_tests::drive(&ed, &mut a, &content);
    assert!(far > 0. && !bad.iter().any(|b| b.fall || b.middle), "{bad:?}");
    look(&mut ed, &mut a, &d, "agua_2", (200., 160.), 17., 62., 17.);
    look(&mut ed, &mut a, &d, "agua_3", (310., 160.), 24., 25., 28.);
    let _ = std::fs::remove_dir_all(d);
}
