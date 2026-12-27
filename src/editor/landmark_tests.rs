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
        assert_eq!(files.len(), 7);
        assert!(files.iter().all(|f| f.is_file()));
        for f in &files {
            let rel = format!("{}\\{}", landmarks::FOLDER, f.file_name().unwrap().to_string_lossy());
            let m = a.object_wait(&rel, 10_000).unwrap_or_else(|| panic!("{rel} is not read"));
            assert!(m.hi.x - m.lo.x > 20.0, "{rel}");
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
        assert_eq!((r.put + r.off, r.there), (5, 0), "{r:?}");
        assert!(r.put >= 3, "{r:?}");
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
            // (it stands on level ground)
            let foot = doc.ground(at) + o.pos[2];
            for s in [Vec3::new(4.0, 9.0, 0.0), Vec3::new(-4.0, 9.0, 0.0), Vec3::new(0.0, 12.0, 0.0)] {
                let q = m.transform_point3(s);
                assert!((doc.ground(DVec2::new(q.x as f64, q.y as f64)) - foot).abs() < 0.02, "{}", p.stem);
            }
        }
        // (people walk in both squares and at the station, and no way ends in the middle of nowhere)
        for (p, least) in [(1usize, 60), (3, 60), (4, 30)] {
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
