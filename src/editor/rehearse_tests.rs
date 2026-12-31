//! What is shown before a click is what the click makes; junctions with faults are found and
//! put right; two close together are laid in more ways than one.

use super::aim_tests::{click, net, ready};
use super::line236_tests::draw;
use super::median_tests::settle;
use super::*;

fn files(ed: &Editor) -> Vec<String> {
    let mut v: Vec<String> = ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).filter(|o| is_own_junction(&o.file)).map(|o| o.file.clone()).collect();
    v.sort();
    v
}

fn all(ed: &Editor) -> String {
    let d = ed.doc.as_ref().unwrap();
    d.tiles.values().map(|t| format!("{:?}{:?}", t.tile.objects, t.tile.splines)).collect()
}

const HERE: [DVec2; 4] = [DVec2::new(100.0, 150.0), DVec2::new(150.0, 150.0), DVec2::new(200.0, 150.0), DVec2::new(150.0, 80.0)];

fn wrong(ed: &Editor, a: &mut Assets) -> Vec<Found> {
    ed.faults_near(a, &HERE, 90.0).into_iter().filter(|f| f.what != Fault::Close).collect()
}

#[test]
fn a_road_is_shown_as_the_click_makes_it() {
    let (mut ed, mut a, d) = net("ahead", &[(false, [(20.0, 150.0), (280.0, 150.0)]), (false, [(110.0, 40.0), (110.0, 260.0)])]);
    ready(&mut ed, &mut a);
    let was = all(&ed);
    click(&mut ed, &mut a, (190.0, 40.0));
    ed.cursor = Some(DVec3::new(190.0, 260.0, 0.0));
    ed.plan_road(&mut a);
    ed.look_ahead(&mut a);
    assert!(ed.road_ahead().is_none(), "not while it moves");
    std::thread::sleep(std::time::Duration::from_millis(140));
    ed.look_ahead(&mut a);
    let seen = ed.road_ahead().expect("tried out").clone();
    println!("AHEAD {} ms", ed.ahead.cost.as_millis());
    assert_eq!(all(&ed), was, "the map is left alone");
    assert!(seen.faults.is_empty() && seen.plates.len() == 1, "{seen:?}");
    if let Ok(out) = std::env::var("LOOK_OUT") {
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/vista-previa.png"), DVec3::new(165.0, 150.0, 0.0), 75.0, 15.0, 45.0, 12.0);
    }
    let before = files(&ed);
    click(&mut ed, &mut a, (190.0, 260.0));
    settle(&mut ed, &mut a);
    let mut then = before;
    then.extend(seen.plates.iter().map(|p| p.0.clone()));
    then.sort();
    assert_eq!(files(&ed), then);
    assert!(wrong(&ed, &mut a).is_empty(), "{:?}", wrong(&ed, &mut a));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn faults_are_found_and_put_right() {
    let (mut ed, mut a, d) = net("faults", &[(false, [(20.0, 150.0), (280.0, 150.0)]), (false, [(150.0, 40.0), (150.0, 260.0)])]);
    settle(&mut ed, &mut a);
    assert!(wrong(&ed, &mut a).is_empty(), "{:?}", wrong(&ed, &mut a));
    // the junction taken away by hand: its four roads end short of one another, which is no
    // fault to be sure of; one crossing without a junction is
    ed.auto_junctions = false;
    let rel = ed.road_type.clone().unwrap();
    let segs = crate::osm::segments(&[DVec2::new(80.0, 40.0), DVec2::new(80.0, 260.0)], crate::osm::Class::Street);
    ed.build_road(&mut a, &rel, &segs, 0.0, 0.0, Anchor { pos: segs[0].start.extend(0.0), heading: segs[0].heading, ..Default::default() }, None, 4.0);
    ed.finish_step();
    ed.auto_junctions = true;
    let f = wrong(&ed, &mut a);
    assert_eq!(f.iter().map(|f| f.what).collect::<Vec<_>>(), [Fault::Missing], "{f:?}");
    assert!((f[0].at.truncate() - DVec2::new(80.0, 150.0)).length() < 1.0);
    assert!(ed.mend_junctions(&mut a, f[0].at.truncate()));
    settle(&mut ed, &mut a);
    assert!(wrong(&ed, &mut a).is_empty(), "{:?}", wrong(&ed, &mut a));
    assert_eq!(files(&ed).len(), 2);
    // a road taken from a junction, its plate left as it was
    let doc = ed.doc.as_mut().unwrap();
    let gone: Vec<i64> = doc.tiles[&(0, 0)].tile.splines.iter().filter(|s| !s.deleted && (s.pos[0] - 150.0).abs() < 1.0 && s.pos[1] > 153.0).map(|s| s.id).collect();
    for id in gone { doc.delete_spline((0, 0), id); }
    let f = wrong(&ed, &mut a);
    assert_eq!(f.iter().map(|f| f.what).collect::<Vec<_>>(), [Fault::Empty], "{f:?}");
    assert!(ed.mend_junctions(&mut a, DVec2::new(150.0, 150.0)));
    settle(&mut ed, &mut a);
    assert!(wrong(&ed, &mut a).is_empty(), "{:?}", wrong(&ed, &mut a));
    let _ = std::fs::remove_dir_all(d);
}

/// Two streets reach a third from its two sides, `apart` metres from one another.
fn stagger(tag: &str, apart: f64) -> (Editor, Assets, std::path::PathBuf) {
    let (mut ed, mut a, d) = net(tag, &[(false, [(20.0, 150.0), (280.0, 150.0)])]);
    draw(&mut ed, &mut a, &[DVec2::new(150.0, 40.0), DVec2::new(150.0, 150.0)]);
    settle(&mut ed, &mut a);
    draw(&mut ed, &mut a, &[DVec2::new(150.0 + apart, 260.0), DVec2::new(150.0 + apart, 150.0)]);
    settle(&mut ed, &mut a);
    (ed, a, d)
}

#[test]
fn two_junctions_close_together_are_laid_as_asked() {
    if std::env::var("STEPS").is_ok() { super::split_tests::say() }
    for apart in [12.0, 20.0, 27.0, 34.0] {
        let (mut ed, mut a, d) = stagger(&format!("stagger{apart}"), apart);
        let at = DVec2::new(150.0 + apart * 0.5, 150.0);
        let was = all(&ed);
        let ways = ed.ways_to_lay(&mut a, at, 40.0);
        assert_eq!(all(&ed), was, "tried out beside the map");
        println!("WAYS {apart}: {:?}", ways.iter().map(|w| (w.0, w.1.plates.len(), w.1.faults.iter().map(|f| (f.what, f.at.round())).collect::<Vec<_>>())).collect::<Vec<_>>());
        let of = |l: Lay| ways.iter().find(|w| w.0 == l).map(|w| w.1.plates.len());
        assert_eq!(of(Lay::One), Some(1), "{apart}");
        assert_eq!(of(Lay::Moved).or(of(Lay::Apart)), Some(2), "{apart}");
        assert_eq!(ways[0].0, if apart > 30.0 { Lay::Apart } else { Lay::One }, "{apart}");
        for (lay, seen) in &ways {
            ed.lay_junctions(&mut a, at, 40.0, *lay);
            settle(&mut ed, &mut a);
            assert_eq!(files(&ed).len(), seen.plates.len(), "{apart} {lay:?}");
            assert!(wrong(&ed, &mut a).is_empty(), "{apart} {lay:?} {:?}", wrong(&ed, &mut a));
            if let Ok(out) = std::env::var("LOOK_OUT") {
                ready(&mut ed, &mut a);
                ed.set_tool(Tool::Select);
                ed.select(None);
                super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/way_{apart}_{lay:?}.png"), at.extend(0.0), 90.0, 0.0, 80.0, 13.0);
            }
            ed.undo();
            assert_eq!(all(&ed), was, "{apart} {lay:?}: one undo");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Two junctions close together, and two roads laid over others without a junction.
pub(crate) fn troubled(tag: &str) -> (Editor, Assets, std::path::PathBuf) {
    let (mut ed, mut a, d) = stagger(tag, 27.0);
    ed.lay_junctions(&mut a, DVec2::new(163.5, 150.0), 40.0, Lay::Apart);
    settle(&mut ed, &mut a);
    ed.auto_junctions = false;
    let rel = ed.road_type.clone().unwrap();
    for x in [60.0, 240.0] {
        let segs = crate::osm::segments(&[DVec2::new(x, 60.0), DVec2::new(x, 240.0)], crate::osm::Class::Street);
        ed.build_road(&mut a, &rel, &segs, 0.0, 0.0, Anchor { pos: segs[0].start.extend(0.0), heading: segs[0].heading, ..Default::default() }, None, 4.0);
        ed.finish_step();
    }
    ed.auto_junctions = true;
    ready(&mut ed, &mut a);
    (ed, a, d)
}
