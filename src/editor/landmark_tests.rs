//! Pictures of objects made outside the program, on a plain map (`SHOTS` a file of lines
//! `name x y z far turn tilt hour | file px py turn | ...`, `OBJECTS` the folder that holds
//! `Sceneryobjects`, `LOOK_OUT` where they go).

use super::*;

#[test]
#[ignore]
fn look_at_objects() {
    let (Ok(shots), Ok(from), Ok(out)) = (std::env::var("SHOTS"), std::env::var("OBJECTS"), std::env::var("LOOK_OUT")) else { return };
    for (n, line) in std::fs::read_to_string(shots).unwrap().lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let (mut ed, mut a, d) = super::line236_tests::begin(&format!("shots{n}"));
        crate::editable::copy_tree_missing(std::path::Path::new(&from), &d.join("content"));
        let mut parts = line.split('|');
        let head: Vec<&str> = parts.next().unwrap().split_whitespace().collect();
        let f = |i: usize| head[i].parse::<f64>().unwrap();
        for p in parts {
            let v: Vec<&str> = p.trim().rsplitn(4, ' ').collect();
            let (turn, y, x) = (v[0].parse::<f64>().unwrap(), v[1].parse::<f64>().unwrap(), v[2].parse::<f64>().unwrap());
            let doc = ed.doc.as_mut().unwrap();
            let id = doc.new_id();
            let k = tile_of(DVec2::new(x, y));
            let o = tile_origin(k);
            let t = doc.tiles.get_mut(&k).unwrap();
            t.tile.objects.push(omsi_map::MapObject { file: v[3].into(), id, pos: [x - o.x, y - o.y, 0.0], rot: [turn, 0.0, 0.0], ..Default::default() });
            t.touch_content();
        }
        super::median_tests::settle(&mut ed, &mut a);
        ed.set_tool(Tool::Select);
        ed.select(None);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{}.png", head[0]), DVec3::new(f(1), f(2), f(3)), f(4), f(5), f(6), f(7) as f32);
        let _ = std::fs::remove_dir_all(d);
    }
}

/// The centre of Morón on a map that lies there: each piece where it stands and turned as it
/// is, on level ground, once only, whichever way the map is turned.
#[test]
fn the_centre_of_moron_goes_where_it_is() {
    use crate::geo::{Anchor, Georef};
    use crate::landmarks::{self, PIECES};
    for rot in [0.0, 30.0] {
        let (mut ed, mut a, d) = super::line236_tests::begin(&format!("moron{rot}"));
        let files = landmarks::install(&d.join("content")).unwrap();
        assert_eq!(files.len(), landmarks::OBJECTS);
        assert!(files.iter().all(|f| f.is_file()));
        for f in &files {
            let rel = format!("{}\\{}", landmarks::FOLDER, f.file_name().unwrap().to_string_lossy());
            let m = a.object_wait(&rel, 10_000).unwrap_or_else(|| panic!("{rel} is not read"));
            assert!(m.hi.x - m.lo.x > 8.0, "{rel}");
        }
        let doc = ed.doc.as_mut().unwrap();
        // (a bumpy ground, and a map with its middle between the two squares)
        for t in doc.tiles.values_mut() {
            for (i, h) in t.terrain.heights.iter_mut().enumerate() { *h = 10.0 + (i % 7) as f32 * 0.2 }
            t.touch_terrain();
        }
        let (n, sum) = doc.tiles.keys().fold((0.0, DVec2::ZERO), |s, k| (s.0 + 1.0, s.1 + tile_origin(*k)));
        let mid = tile_of(sum / n + DVec2::splat(10.0));
        let geo = Georef::local(&Anchor { tile: [mid.0, mid.1], lat: -34.6500, lon: -58.6205, rotation: rot, scale: 1.0 }, tile_size());
        let before = ed.doc.as_ref().unwrap().tiles.values().map(|t| t.tile.objects.len()).sum::<usize>();
        let r = landmarks::put_all(&mut ed, &mut a, geo);
        assert_eq!((r.put + r.off, r.there), (PIECES.len(), 0), "{r:?}");
        assert!(r.put >= 7, "{r:?}");
        let doc = ed.doc.as_ref().unwrap();
        for p in &PIECES {
            let Some((k, o)) = doc.tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.file == p.file()).map(|o| (*k, o))) else { continue };
            let at = tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]);
            // ten metres to the front of the model, seen on the Earth
            let m = object_matrix(DVec3::new(at.x, at.y, 0.0), o.rot);
            let q = m.transform_point3(Vec3::new(0.0, 10.0, 0.0));
            let (la, lo) = geo.lat_lon(DVec2::new(q.x as f64, q.y as f64));
            let (n, e) = ((la - p.at.0) * 110_920.0, (lo - p.at.1) * 91_580.0);
            assert!((n - 10.0 * p.turn.to_radians().cos()).abs() < 0.15 && (e - 10.0 * p.turn.to_radians().sin()).abs() < 0.15, "{} {n} {e}", p.stem);
            // (it stands on level ground; a small shop's reaches no further than itself)
            if ["Comida", "Tokio", "Cementerio"].iter().any(|n| p.stem.contains(n)) { continue }
            let foot = doc.ground(at) + o.pos[2];
            for s in [Vec3::new(4.0, 9.0, 0.0), Vec3::new(-4.0, 9.0, 0.0), Vec3::new(0.0, 12.0, 0.0)] {
                let q = m.transform_point3(s);
                assert!((doc.ground(DVec2::new(q.x as f64, q.y as f64)) - foot).abs() < 0.02, "{}", p.stem);
            }
        }
        // (people walk in both squares and at the station, and no way ends in the middle of nowhere)
        for (p, least) in [(1usize, 60), (3, 60), (4, 30), (6, 10)] {
            let at = geo.world(PIECES[p].at.0, PIECES[p].at.1);
            if !doc.tiles.contains_key(&tile_of(at)) { continue }
            let m = a.object_wait(&PIECES[p].file(), 10_000).unwrap();
            assert!(m.paths.iter().filter(|w| w.kind == 1).count() >= least, "{}", PIECES[p].stem);
            let (_, ends) = crate::lanes::near(doc, &mut a, at, 40.0);
            let loose: Vec<_> = ends.iter().filter(|e| e.kind == 1 && !e.linked).map(|e| e.pos.truncate() - at).collect();
            assert!(!ends.is_empty() && loose.is_empty(), "{}: {loose:?}", PIECES[p].stem);
        }
        // again: nothing twice; and one undo takes it all back
        let again = landmarks::put_all(&mut ed, &mut a, geo);
        assert_eq!((again.put, again.there), (0, r.put));
        ed.undo();
        assert_eq!(ed.doc.as_ref().unwrap().tiles.values().map(|t| t.tile.objects.len()).sum::<usize>(), before);
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A map five tiles by four with `at` in its middle.
#[cfg(test)]
fn map_at(tag: &str, at: (f64, f64)) -> (Editor, Assets, std::path::PathBuf, crate::geo::Georef) {
    let (ed, a, d) = super::line236_tests::begin(tag);
    crate::landmarks::install(&d.join("content")).unwrap();
    let geo = crate::geo::Georef::local(&crate::geo::Anchor { tile: [2, 2], lat: at.0 - 150.0 / 110_920.0, lon: at.1 - 150.0 / 91_580.0, rotation: 0.0, scale: 1.0 }, tile_size());
    (ed, a, d, geo)
}

/// Each of the places farther out goes on a map that lies there.
#[test]
fn the_far_places_go_where_they_are() {
    use crate::landmarks::{self, PIECES};
    for i in [9usize, 10, 12, 13, 15, 16] {
        let p = &PIECES[i];
        let (mut ed, mut a, d, geo) = map_at(&format!("far{i}"), p.at);
        for t in ed.doc.as_mut().unwrap().tiles.values_mut() {
            for (i, h) in t.terrain.heights.iter_mut().enumerate() { *h = 10.0 + (i % 7) as f32 * 0.2 }
            t.touch_terrain();
        }
        landmarks::put_all(&mut ed, &mut a, geo);
        let doc = ed.doc.as_ref().unwrap();
        let (k, o) = doc.tiles.iter().find_map(|(k, t)| t.tile.objects.iter().find(|o| o.file == p.file()).map(|o| (*k, o))).unwrap_or_else(|| panic!("{}", p.stem));
        let at = tile_origin(k) + DVec2::new(o.pos[0], o.pos[1]);
        assert!(at.distance(geo.world(p.at.0, p.at.1)) < 0.01, "{}", p.stem);
        // (far outside its plan the ground is as it was: no box round a slanting plot levelled)
        if p.stem.starts_with("Libertad") {
            let m = object_matrix(DVec3::new(at.x, at.y, 0.0), o.rot);
            let h = |x: f32, y: f32| { let q = m.transform_point3(Vec3::new(x, y, 0.0)); (0..9).map(|i| doc.ground(DVec2::new(q.x as f64 + i as f64 * 4.0, q.y as f64))).fold((f64::MAX, f64::MIN), |b, z| (b.0.min(z), b.1.max(z))) };
            let (inside, outside) = (h(0.0, 120.0), h(-90.0, 330.0));
            assert!(inside.1 - inside.0 < 0.02 && outside.1 - outside.0 > 0.3, "{inside:?} {outside:?}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Streets towards the roundabout of Texalar: Eva Perón from the north and the south, Callao
/// from the east and the west; each ends short of the ring or runs on across it.
#[cfg(test)]
fn to_texalar(geo: &crate::geo::Georef, across: bool) -> Vec<Vec<DVec2>> {
    let g = |x: f64, y: f64| geo.world(-34.6927908 + y / 110_920.0, -58.6374374 + x / 91_580.0);
    if across {
        return vec![vec![g(70.0, 190.0), g(-60.0, -190.0)], vec![g(200.0, 110.0), g(-200.0, -60.0)]];
    }
    vec![vec![g(70.0, 190.0), g(14.0, 31.0)], vec![g(-60.0, -190.0), g(-13.0, -31.0)], vec![g(200.0, 110.0), g(27.0, 16.0)], vec![g(-200.0, -60.0), g(-31.0, -8.0)]]
}

/// The roundabout of Texalar: its ring of road round its island, closed and one way; streets
/// drawn up to it join it, those that were there are cut back to it, and buses get round.
#[test]
fn the_roundabout_of_texalar_takes_in_the_streets() {
    use crate::landmarks;
    for across in [false, true] {
        let (mut ed, mut a, d, geo) = map_at(&format!("texalar{across}"), (-34.6927908, -58.6374374));
        let count = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.values().map(|t| (t.tile.splines.len(), t.tile.objects.len())).fold((0, 0), |s, n| (s.0 + n.0, s.1 + n.1));
        let mine = ed.road_type.clone();
        if across {
            for s in to_texalar(&geo, true) { super::line236_tests::draw(&mut ed, &mut a, &s) }
        }
        // (the island is an object alone: no street comes with it, none is changed)
        let streets = count(&ed).0;
        let r = landmarks::put_all(&mut ed, &mut a, geo);
        assert!(r.put == 1 && count(&ed).0 == streets, "{r:?}");
        let before = count(&ed);
        assert_eq!(landmarks::texalar_street(&mut ed, &mut a, geo), Some(true));
        assert!(count(&ed).0 > streets);
        assert_eq!(ed.road_type, mine);
        ed.undo();
        assert_eq!(count(&ed), before, "one undo");
        ed.redo();
        if !across {
            for s in to_texalar(&geo, false) { super::line236_tests::draw(&mut ed, &mut a, &s) }
        }
        super::median_tests::settle(&mut ed, &mut a);
        let doc = ed.doc.as_ref().unwrap();
        let ring: Vec<_> = doc.tiles.values().flat_map(|t| &t.tile.splines).filter(|s| s.file == landmarks::ring_file()).collect();
        assert!(ring.len() >= 4, "{}", ring.len());
        let c = geo.world(-34.6927908, -58.6374374);
        let plates = doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]), o))).filter(|(p, o)| is_own_junction(&o.file) && p.distance(c) < 60.0).count();
        for o in doc.tiles.values().flat_map(|t| &t.tile.objects) { a.object_wait(&o.file, 5000); }
        // (the two streets of the north side come in so close that they may share one)
        assert!(plates == 3 || plates == 4, "{plates} junctions");
        // (from outside the ring every street's lanes run on: none stops short of it)
        let (_, ends) = crate::lanes::near(doc, &mut a, c, 60.0);
        let loose: Vec<_> = ends.iter().filter(|e| e.kind == 0 && !e.linked && e.pos.truncate().distance(c) < 60.0).map(|e| e.pos.truncate() - c).collect();
        assert!(!ends.is_empty() && loose.is_empty(), "{loose:?}");
        // every lane with a wheel
        let (far, bad) = super::tour_tests::drive(&ed, &mut a, &d.join("content"));
        super::tour_tests::tell(&format!("texalar {across}"), far, &bad);
        assert!(far > 300.0 && bad.is_empty());
        // and again: nothing twice
        let now = count(&ed);
        assert_eq!(landmarks::texalar_street(&mut ed, &mut a, geo), Some(false));
        assert_eq!(count(&ed), now);
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Pictures of the places farther out, the roundabout with streets.
#[test]
#[ignore]
fn far_places_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let only = std::env::var("ONLY").unwrap_or_default();
    type View = (&'static str, f64, f64, f64, f64, f64, f64, f64);
    let g = |c: (f64, f64), x: f64, y: f64| (c.0 + y / 110_920.0, c.1 + x / 91_580.0);
    let places: [(&str, (f64, f64), Vec<[(f64, f64); 2]>, Vec<View>); 8] = [
        ("texalar", (-34.6927908, -58.6374374), vec![], vec![("rotonda", 0.0, 0.0, 0.0, 150.0, 20.0, 38.0, 11.0), ("rotonda_piso", 0.0, 0.0, 2.0, 62.0, 205.0, 10.0, 11.0), ("rotonda_boca", -22.0, -26.0, 1.0, 45.0, 40.0, 22.0, 11.0)]),
        ("cruzada", (-34.6927908, -58.6374374), vec![], vec![("rotonda_x", 0.0, 0.0, 0.0, 150.0, 20.0, 50.0, 11.0)]),
        ("universidad", (-34.64712, -58.6202), vec![[(-60.0, -34.0), (120.0, -31.0)], [(45.0, -120.0), (43.0, 120.0)]], vec![("uni", 0.0, 0.0, 3.0, 75.0, -50.0, 15.0, 11.0), ("uni_plaza", -6.0, 0.0, 1.0, 60.0, 30.0, 26.0, 11.0), ("uni_noche", 0.0, 0.0, 3.0, 75.0, -50.0, 12.0, 19.7)]),
        ("cancha", (-34.6619988, -58.631794), vec![[(76.0, -150.0), (69.0, 150.0)]], vec![("cancha", 0.0, 0.0, 3.0, 210.0, -40.0, 34.0, 11.0), ("cancha_calle", 72.0, 0.0, 5.0, 48.0, -60.0, 4.0, 11.0), ("cancha_adentro", 0.0, 10.0, 6.0, 55.0, 60.0, 10.0, 11.0)]),
        ("hospital", (-34.6589366, -58.6093409), vec![], vec![("hospital", -20.0, -20.0, 10.0, 130.0, -50.0, 14.0, 11.0), ("hospital2", -20.0, -20.0, 10.0, 130.0, 40.0, 14.0, 11.0)]),
        ("cementerio", (-34.6606954, -58.6254428), vec![], vec![("cementerio", 0.0, 0.0, 3.0, 24.0, -132.0, 5.0, 11.0), ("cementerio2", 0.0, 0.0, 3.0, 24.0, 48.0, 5.0, 11.0), ("cementerio3", 0.0, 0.0, 3.0, 24.0, 138.0, 5.0, 11.0), ("cementerio_lejos", -100.0, -120.0, 0.0, 420.0, -45.0, 40.0, 11.0)]),
        ("base", (-34.6729578, -58.6312387), vec![[(80.0, 130.0), (18.0, -120.0)]], vec![("base", 0.0, 0.0, 3.0, 34.0, -88.0, 7.0, 11.0), ("base_arriba", 0.0, 0.0, 3.0, 110.0, -60.0, 30.0, 11.0)]),
        ("predios", (-34.6451761, -58.611133), vec![], vec![("predio", 0.0, 0.0, 3.0, 34.0, -130.0, 6.0, 11.0), ("predio_arriba", -40.0, -40.0, 3.0, 120.0, -130.0, 28.0, 11.0)]),
    ];
    for (tag, c, streets, views) in places.into_iter().filter(|p| only.is_empty() || only.split(',').any(|o| o == p.0)) {
        let (mut ed, mut a, d, geo) = map_at(&format!("farlook{tag}"), c);
        let w = |x: f64, y: f64| { let (la, lo) = g(c, x, y); geo.world(la, lo) };
        for s in &streets { super::line236_tests::draw(&mut ed, &mut a, &[w(s[0].0, s[0].1), w(s[1].0, s[1].1)]) }
        if tag == "cruzada" {
            for s in to_texalar(&geo, true) { super::line236_tests::draw(&mut ed, &mut a, &s) }
            crate::landmarks::texalar_street(&mut ed, &mut a, geo).unwrap();
        }
        println!("{tag} {:?}", crate::landmarks::put_all(&mut ed, &mut a, geo));
        if tag == "texalar" {
            let p = w(0.0, 0.0);
            super::median_tests::settle(&mut ed, &mut a);
            ed.set_tool(Tool::Select);
            super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/isla.png"), DVec3::new(p.x, p.y, 1.0), 62.0, 25.0, 20.0, 11.0);
            ed.set_tool(Tool::Roads);
            crate::landmarks::texalar_street(&mut ed, &mut a, geo).unwrap();
            for s in to_texalar(&geo, false) { super::line236_tests::draw(&mut ed, &mut a, &s) }
        }
        super::median_tests::settle(&mut ed, &mut a);
        ed.set_tool(Tool::Select);
        ed.select(None);
        for (name, x, y, z, far, yaw, pitch, hour) in views {
            let p = w(x, y);
            super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{name}.png"), DVec3::new(p.x, p.y, z), far, yaw, pitch, hour as f32);
        }
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Pictures of the centre of Morón put on a map with some of its streets.
#[test]
#[ignore]
fn moron_to_look_at() {
    use crate::geo::{Anchor, Georef};
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d) = super::line236_tests::begin("moronlook");
    crate::landmarks::install(&d.join("content")).unwrap();
    let geo = Georef::local(&Anchor { tile: [2, 2], lat: -34.6506, lon: -58.6208, rotation: 0.0, scale: 1.0 }, tile_size());
    for (p, q) in [
        // Brown, Buen Viaje, San Martín, Belgrano, Rivadavia, 25 de Mayo, Sarmiento, 9 de Julio
        ((-34.65040, -58.62330), (-34.650482, -58.61965)), ((-34.651625, -58.62330), (-34.651680, -58.61965)),
        ((-34.6494, -58.622645), (-34.6530, -58.622727)), ((-34.6487, -58.621085), (-34.6530, -58.62122)),
        ((-34.649195, -58.6233), (-34.649268, -58.6178)), ((-34.648480, -58.619812), (-34.6513, -58.619812)),
        ((-34.648475, -58.619812), (-34.648492, -58.6185)), ((-34.6480, -58.6185), (-34.6500, -58.6185)),
    ] {
        super::line236_tests::draw(&mut ed, &mut a, &[geo.world(p.0, p.1), geo.world(q.0, q.1)]);
    }
    let r = crate::landmarks::put_all(&mut ed, &mut a, geo);
    println!("{r:?} {}", crate::landmarks::say(&r));
    super::median_tests::settle(&mut ed, &mut a);
    ed.set_tool(Tool::Select);
    ed.select(None);
    for (name, la, lo, z, far, yaw, pitch, hour) in [
        ("todo", -34.65005, -58.6206, 0.0, 400.0, 28.0, 38.0, 11.0), ("plaza", -34.6512, -58.6219, 3.0, 125.0, -20.0, 24.0, 11.0), ("monumento", -34.651233, -58.621977, 5.0, 17.0, 118.0, -6.0, 11.0),
        ("municipalidad", -34.65085, -58.6219, 9.0, 78.0, 12.0, 12.0, 11.0), ("catedral", -34.6518, -58.62158, 12.0, 52.0, 160.0, 5.0, 11.0), ("estacion", -34.64842, -58.61938, 2.5, 22.0, 24.0, 4.0, 11.0), ("roche", -34.6486, -58.6190, 1.0, 95.0, -24.0, 27.0, 11.0), ("anden", -34.64829, -58.6192, 3.2, 12.0, 82.0, 2.0, 11.0), ("noche", -34.65105, -58.6219, 4.0, 70.0, 10.0, 11.0, 19.6),
    ] {
        let p = geo.world(la, lo);
        super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{name}.png"), DVec3::new(p.x, p.y, z), far, yaw, pitch, hour as f32);
    }
    let _ = std::fs::remove_dir_all(d);
}
