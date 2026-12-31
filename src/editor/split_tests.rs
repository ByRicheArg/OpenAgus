//! A street that comes apart into two just where others cross it (Eva Perón, arriving at the
//! centre of Morón): the avenue, its two arms, and a street across the arms or the corner itself.

use super::line236_tests::{begin, draw, report};
use super::median_tests::settle;
use super::*;

/// (name, what is drawn: whether the avenue's type, and its points)
type Case = (String, Vec<(usize, Vec<DVec2>)>);

/// The avenue comes from the west to (200, 150) and splits by `angle` degrees; the street across
/// it stands `past` metres beyond the split, `slant` degrees off square.
fn case(angle: f64, past: f64, slant: f64, order: usize) -> Case {
    let at = DVec2::new(200.0, 150.0);
    let arm = |deg: f64| at + DVec2::from_angle(deg.to_radians()) * 160.0;
    let c = at + DVec2::new(past, 0.0);
    let u = DVec2::from_angle((90.0 + slant).to_radians()) * 120.0;
    let all = [(0, vec![DVec2::new(30.0, 150.0), at]), (1, vec![at, arm(angle * 0.5)]), (1, vec![arm(-angle * 0.5), at]), (2, vec![c - u, c + u])];
    let o: [usize; 4] = [[0, 1, 2, 3], [3, 0, 1, 2], [1, 2, 3, 0]][order];
    (format!("a{angle:.0}p{past:.0}s{slant:.0}o{order}"), o.map(|i| all[i].clone()).to_vec())
}

fn laid(name: &str, net: &[(usize, Vec<DVec2>)]) -> (Editor, Assets, std::path::PathBuf, f64) {
    let (mut ed, mut a, d) = begin(&format!("split{name}"));
    let tex = |n: &str, c: [u8; 3]| { let p = d.join(n); image::RgbaImage::from_fn(64, 64, |x, y| { let k = ((x * 7 + y * 3) % 9) as u8; image::Rgba([c[0] + k, c[1] + k, c[2] + k, 255]) }).save(&p).unwrap(); p };
    let (road, walk) = (tex("road.png", [84, 86, 90]), tex("walk.png", [176, 172, 164]));
    let types = [("Avenida", 2, 2), ("Brazo", 2, 0), ("Calle", 1, 1)].map(|(n, f, b)| {
        let mut s = crate::road_maker::RoadSpec { name: n.into(), lanes_fwd: f, lanes_back: b, roadway_tex: road.clone(), footway_tex: walk.clone(), marked: true, ..Default::default() };
        s.markings = s.standard_markings();
        let rel = s.write(&d.join("content")).unwrap();
        assert!(a.spline_wait(&rel, 5000).is_some());
        rel
    });
    for (k, p) in net {
        ed.road_type = Some(types[*k].clone());
        draw(&mut ed, &mut a, p);
        settle(&mut ed, &mut a);
        if std::env::var("STEPS").is_ok() {
            println!("STEP {k} {p:.0?}");
            for (k, t) in &ed.doc.as_ref().unwrap().tiles {
                for s in t.tile.splines.iter().filter(|s| !s.deleted) { let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(*k)); println!("   {} {} {:.1} -> {:.1} r {:.0} ({} .. {})", s.id, s.file.rsplit('\\').next().unwrap(), c.point_at(0.0).truncate(), c.end_point().truncate(), s.radius, s.prev_id, s.next_id); }
                for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file)) { println!("   plate {} at {:.1}", o.id, tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])); }
            }
        }
    }
    let half = a.spline(&types[0]).unwrap().half_width as f64;
    (ed, a, d, half)
}

/// What the program notes down, printed (`STEPS=1`).
pub(super) fn say() {
    let _ = log::set_boxed_logger(Box::new(Say));
    log::set_max_level(log::LevelFilter::Debug);
}

struct Say;
impl log::Log for Say {
    fn enabled(&self, _: &log::Metadata) -> bool { true }
    fn log(&self, r: &log::Record) { if r.target().starts_with("openmapper") { println!("LOG {}: {}", r.target(), r.args()); } }
    fn flush(&self) {}
}

#[test]
fn a_street_across_a_split_leaves_it_whole() {
    let only = std::env::var("ONLY").unwrap_or_default();
    if std::env::var("STEPS").is_ok() { say() }
    let mut bad = Vec::new();
    for angle in [20.0, 35.0, 60.0] {
        for past in [-12.0, 0.0, 8.0, 18.0, 30.0, 45.0] {
            for slant in [0.0, 25.0] {
                for order in 0..3 {
                    let (name, net) = case(angle, past, slant, order);
                    if !only.is_empty() && !only.split(',').any(|o| o == name) { continue }
                    let (mut ed, mut a, d, half) = laid(&name, &net);
                    let streets: Vec<Vec<DVec2>> = net.iter().map(|n| n.1.clone()).collect();
                    let r = report(&ed, &d, &streets, half);
                    // (the arm that leaves is one-way: no lane comes in from its end)
                    let wrong = r.loose > 0 || r.broken > 1 || r.over > 2.0 || r.gone > 4.0 || r.astray > 6.0 || r.spill > 20.0 || r.parts > 1;
                    println!("SPLIT {name}{}: {} plates ({} merged, {} broken), {} loose, {:.0} gone, {:.0} astray, {:.0} spill, {:.0} over, {} parts", if wrong { " WRONG" } else { "" }, r.plates, r.merged, r.broken, r.loose, r.gone, r.astray, r.spill, r.over, r.parts);
                    if wrong { bad.push(name.clone()) }
                    if let (Ok(out), false) = (std::env::var("LOOK_OUT"), only.is_empty()) {
                        super::aim_tests::ready(&mut ed, &mut a);
                        ed.set_tool(Tool::Select);
                        ed.select(None);
                        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/split_{name}.png"), DVec3::new(205.0, 150.0, 0.0), 110.0, 0.0, 80.0, 13.0);
                    }
                    let _ = std::fs::remove_dir_all(d);
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} {bad:?}", bad.len());
}
