//! "Move streets": a street pulled anywhere, a junction pulled, what stands along going too.

use super::aim_tests::{net, ready};
use super::median_tests::settle;
use super::*;

fn press(ed: &mut Editor, a: &mut Assets, from: (f64, f64), to: (f64, f64)) {
    ed.set_mover(true);
    ed.cursor_in_view = true;
    ed.cursor = Some(DVec3::new(from.0, from.1, 0.0));
    assert!(ed.mover_press(a), "nothing taken at {from:?}");
    for i in 1..=4 {
        let t = i as f64 / 4.0;
        ed.cursor = Some(DVec3::new(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, 0.0));
        ed.tick(a, 0.0, true);
    }
    ed.tick(a, 0.0, false);
    ready(ed, a);
    ed.tick(a, 0.0, false);
}

fn put(ed: &mut Editor, file: &str, p: (f64, f64), heading: f64) -> i64 {
    let doc = ed.doc.as_mut().unwrap();
    let id = doc.new_id();
    let k = tile_of(DVec2::new(p.0, p.1));
    let org = tile_origin(k);
    let t = doc.tiles.get_mut(&k).unwrap();
    t.tile.objects.push(omsi_map::tile::MapObject { file: file.into(), id, pos: [p.0 - org.x, p.1 - org.y, 0.0], rot: [heading, 0.0, 0.0], ..Default::default() });
    t.touch_content();
    id
}

fn at(ed: &Editor, id: i64) -> (DVec2, f64) {
    let doc = ed.doc.as_ref().unwrap();
    let (k, o) = doc.tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.id == id).map(|o| (*k, o))).expect("it is gone");
    (tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]), o.rot[0])
}

/// The street at `p`: its line, checked to have no gap and no kink.
fn street(ed: &Editor, a: &mut Assets, p: (f64, f64)) -> replan::Street {
    let (k, id, _) = ed.road_at(DVec2::new(p.0, p.1)).unwrap_or_else(|| panic!("no street at {p:?}"));
    let st = ed.street_of(a, k, id).unwrap();
    let doc = ed.doc.as_ref().unwrap();
    let ends: Vec<(DVec3, DVec3, f64, f64)> = st.pieces.iter().map(|q| {
        let s = doc.spline(q.0, q.1).unwrap();
        let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(q.0));
        if q.2 { (c.point_at(0.0), c.end_point(), c.heading_at(0.0), c.heading_at(s.length)) } else { (c.end_point(), c.point_at(0.0), c.heading_at(s.length) + 180.0, c.heading_at(0.0) + 180.0) }
    }).collect();
    for w in ends.windows(2) {
        assert!((w[0].1 - w[1].0).length() < 0.02, "a gap: {:?} {:?}", w[0].1, w[1].0);
        assert!(roads::signed_deg(w[0].3 - w[1].2).abs() < 0.1, "a kink of {}", roads::signed_deg(w[0].3 - w[1].2));
    }
    st
}

const HOUSE: &str = "Sceneryobjects\\openMapper_buildings\\casa.sco";

fn no_faults(ed: &Editor, a: &mut Assets) {
    let f: Vec<_> = ed.faults_near(a, &[DVec2::new(100.0, 150.0), DVec2::new(200.0, 150.0)], 120.0).into_iter().filter(|f| f.what != Fault::Close).collect();
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn a_street_bends_where_it_is_pulled_and_the_houses_go_with_it() {
    let (mut ed, mut a, d) = net("move", &[(false, [(20.0, 150.0), (280.0, 150.0)])]);
    assert!(crate::building_gen::is_generated(HOUSE));
    let (by, far, lamp, back) = (put(&mut ed, HOUSE, (150.0, 170.0), 90.0), put(&mut ed, HOUSE, (30.0, 170.0), 90.0), put(&mut ed, "Sceneryobjects\\lamp.sco", (165.0, 144.0), 0.0), put(&mut ed, "Sceneryobjects\\lamp.sco", (150.0, 185.0), 0.0));
    let was: Vec<String> = ed.doc.as_ref().unwrap().tiles.values().map(|t| format!("{:?}{:?}", t.tile.objects, t.tile.splines)).collect();
    press(&mut ed, &mut a, (150.0, 150.0), (150.0, 162.0));
    let st = street(&ed, &mut a, (150.0, 162.0));
    assert!((st.at(0.0).0 - DVec2::new(20.0, 150.0)).length().min((st.at(st.len).0 - DVec2::new(20.0, 150.0)).length()) < 0.05);
    assert!(st.nearest(DVec2::new(150.0, 162.0)).1 < 0.1 && st.nearest(DVec2::new(60.0, 150.0)).1 < 0.05);
    assert!((at(&ed, by).0 - DVec2::new(150.0, 182.0)).length() < 0.3, "{:?}", at(&ed, by));
    assert!((at(&ed, far).0 - DVec2::new(30.0, 170.0)).length() < 0.01);
    assert!((at(&ed, back).0 - DVec2::new(150.0, 185.0)).length() < 0.01, "not by the street");
    let (p, turned) = at(&ed, lamp);
    assert!((st.nearest(p).1 - 6.0).abs() < 0.3 && roads::signed_deg(turned).abs() > 2.0, "{p:?} {turned} {}", st.nearest(p).1);
    ed.undo();
    assert_eq!(ed.doc.as_ref().unwrap().tiles.values().map(|t| format!("{:?}{:?}", t.tile.objects, t.tile.splines)).collect::<Vec<_>>(), was, "one step takes it all back");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_street_between_junctions_keeps_them_and_a_junction_takes_its_streets_along() {
    let (mut ed, mut a, d) = net("move2", &[(false, [(20.0, 150.0), (280.0, 150.0)]), (false, [(90.0, 40.0), (90.0, 260.0)]), (false, [(210.0, 40.0), (210.0, 260.0)])]);
    no_faults(&ed, &mut a);
    let house = put(&mut ed, HOUSE, (150.0, 172.0), 90.0);
    press(&mut ed, &mut a, (150.0, 150.0), (152.0, 141.0));
    no_faults(&ed, &mut a);
    street(&ed, &mut a, (152.0, 141.0));
    assert!((at(&ed, house).0.y - 163.0).abs() < 0.5, "{:?}", at(&ed, house));
    // the junction at the right, up and to the right
    let corner = put(&mut ed, HOUSE, (232.0, 172.0), 90.0);
    press(&mut ed, &mut a, (210.0, 150.0), (216.0, 160.0));
    settle(&mut ed, &mut a);
    no_faults(&ed, &mut a);
    assert!((at(&ed, corner).0 - DVec2::new(232.0, 172.0)).length() > 4.0, "{:?}", at(&ed, corner));
    let plates: Vec<DVec2> = ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own_junction(&o.file)).map(|o| tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]))).collect();
    assert!(plates.len() == 2 && plates.iter().any(|p| (*p - DVec2::new(216.0, 160.0)).length() < 1.5), "{plates:?}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_streets_end_is_pulled_to_another_street_and_joined() {
    let (mut ed, mut a, d) = net("move3", &[(false, [(20.0, 150.0), (280.0, 150.0)]), (false, [(150.0, 200.0), (150.0, 280.0)])]);
    press(&mut ed, &mut a, (150.0, 200.5), (150.0, 150.5));
    no_faults(&ed, &mut a);
    let n = ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).filter(|o| is_own_junction(&o.file)).count();
    assert_eq!(n, 1, "joined there");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_whole_street_is_made_straight() {
    let (mut ed, mut a, d) = net("move4", &[(false, [(20.0, 150.0), (280.0, 150.0)]), (false, [(90.0, 40.0), (90.0, 260.0)]), (false, [(210.0, 40.0), (210.0, 260.0)])]);
    press(&mut ed, &mut a, (150.0, 150.0), (150.0, 162.0));
    let house = put(&mut ed, HOUSE, (150.0, 184.0), 90.0);
    let (k, id, _) = ed.road_at(DVec2::new(150.0, 162.0)).unwrap();
    assert!(ed.straighten_street(&mut a, k, id));
    settle(&mut ed, &mut a);
    no_faults(&ed, &mut a);
    let st = street(&ed, &mut a, (150.0, 150.0));
    assert!(st.pts.iter().all(|p| (p.0.y - 150.0).abs() < 0.1), "{:?}", st.pts);
    assert!((at(&ed, house).0.y - 172.0).abs() < 0.5, "{:?}", at(&ed, house));
    let _ = std::fs::remove_dir_all(d);
}
