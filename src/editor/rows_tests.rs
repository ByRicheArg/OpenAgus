//! Blocks built along the footways ([`crate::zone::rows`]), on roads drawn in the editor.

use super::line236_tests::draw;
use super::median_tests::settle;
use super::*;
use crate::building_gen::poly;
use crate::zone::look::{Kind, Side};
use crate::zone::plan::{Corners, Found, Ground, Options, Zone};
use crate::zone::{rows, site::Site};

/// A piece of a town: two streets across, two along, one aslant, one that bends.
fn town(tag: &str) -> (Editor, Assets, std::path::PathBuf, crate::install::Roots) {
    let (mut ed, mut a, d, roots, _) = super::lane_tests::streets(tag, &[(true, [(20., 60.), (400., 60.)]), (true, [(20., 170.), (400., 170.)]), (true, [(80., 15.), (80., 215.)]), (true, [(200., 15.), (200., 215.)]), (true, [(290., 15.), (345., 215.)])]);
    ed.set_road_mode(RoadMode::Curve);
    draw(&mut ed, &mut a, &[DVec2::new(430., 40.), DVec2::new(560., 40.), DVec2::new(560., 200.)]);
    ed.set_road_mode(RoadMode::Straight);
    settle(&mut ed, &mut a);
    (ed, a, d, roots)
}

fn box_at(c: DVec2, w: f64, h: f64, turn: f64) -> Vec<DVec2> {
    let u = DVec2::from_angle(turn);
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| c + u * (x * w) + u.perp() * (y * h)).to_vec()
}

/// Roofs as data from above has them: most plots along the streets, huts and yards behind,
/// a hall, a tower in the middle of a block, and a lot with nothing on it.
fn roofs() -> Vec<Ground> {
    let g = |r: Vec<DVec2>, seed: u64| Ground { rings: vec![r], seed, height: None, estimate: None, floors: None, class: String::new(), subtype: String::new() };
    let mut out = Vec::new();
    let mut n = 0u64;
    for y in [60., 170.] {
        for up in [-1.0, 1.0] {
            let mut x = 26.0;
            while x < 398.0 {
                n += 1;
                let c = DVec2::new(x + 4.3, y + up * (15.5 + (n % 5) as f64 * 0.7));
                let lot = y == 60. && up > 0. && (225.0..262.0).contains(&x);
                if n % 13 != 0 && !lot && !(y == 170. && up < 0. && (110.0..150.0).contains(&x)) { out.push(g(box_at(c, 7.6, 12.0, ((n * 7 % 11) as f64 - 5.0) * 0.012), n)); }
                if n % 3 == 0 { out.push(g(box_at(c + DVec2::new(0.0, up * 14.0), 4.0, 5.0, 0.1), n + 900)) }
                x += 8.7;
            }
        }
    }
    for x in [80., 200., 318.] { for s in [-1.0, 1.0] { for i in 0..5 { n += 1; out.push(g(box_at(DVec2::new(x + s * 15.0, 90.0 + i as f64 * 10.0), 11.0, 9.0, 0.02), n)) } } }
    for i in 0..26 { let t = i as f64 / 25.0; let p = DVec2::new(430., 40.) * (1.0 - t) * (1.0 - t) + DVec2::new(560., 40.) * 2.0 * t * (1.0 - t) + DVec2::new(560., 200.) * t * t; for r in [15.0, -15.0] { n += 1; let d = (DVec2::new(130., 0.) * (1.0 - t) + DVec2::new(0., 160.) * t).normalize(); out.push(g(box_at(p + d.perp() * r, 8.0, 12.0, d.to_angle()), n)) } }
    // (round the bend of the last street, whose middle is at 540, 60)
    for i in 0..8 { let u = DVec2::from_angle(-1.75 + i as f64 * 0.26); n += 1; out.push(g(box_at(DVec2::new(540., 60.) + u * 34.0, 12.0, 9.5, u.to_angle()), n)) }
    out.push(g(box_at(DVec2::new(532., 68.), 12.0, 12.0, 0.0), 5000));
    let mut hall = g(box_at(DVec2::new(130., 146.), 34.0, 30.0, 0.0), 5001);
    hall.height = Some(7.5);
    let mut tower = g(box_at(DVec2::new(140., 112.), 17.0, 15.0, 0.0), 5002);
    tower.floors = Some(9);
    let mut flats = g(box_at(DVec2::new(170., 77.), 13.0, 18.0, 0.0), 5003);
    flats.floors = Some(7);
    out.extend([hall, tower, flats]);
    for (i, g) in out.iter_mut().enumerate() { if g.floors.is_none() && g.height.is_none() { g.estimate = Some(if i % 6 == 0 { 6.4 } else { 3.6 }) } }
    out
}

fn made(ed: &Editor, a: &mut Assets, opt: &Options) -> (Found, Site) {
    let z = Zone::new(DVec2::new(22., 17.), DVec2::new(585., 212.), DVec2::X);
    let (lo, hi) = z.bounds();
    let site = Site::read(ed.doc.as_ref().unwrap(), a, lo, hi);
    (rows::lay_out(roofs(), &z, &site, opt, None), site)
}

#[test]
fn a_block_is_built_wall_to_wall_along_its_footways() {
    let (ed, mut a, d, _) = town("rows");
    for corners in [Corners::Mixed, Corners::Cut, Corners::Square] {
        let (f, site) = made(&ed, &mut a, &Options { corners, ..Default::default() });
        let houses: Vec<_> = f.lots.iter().filter(|l| l.house.rings[0].iter().map(|p| p.length()).fold(0.0, f64::max) > 3.0 && poly::area(&l.house.rings[0]).abs() > 12.0).collect();
        println!("SHOW {corners:?}: {} lots, {} houses, open {}, taken {}", f.lots.len(), houses.len(), f.open, f.taken);
        assert!(houses.len() > 120, "{}", houses.len());
        let (mut hidden, mut walls, mut far) = (0, 0, 0);
        for l in &houses {
            let r = &l.rings()[0];
            assert!(poly::area(r) > 0.0 && poly::simple(std::slice::from_ref(r)));
            // (nothing over the footway)
            let over = crate::zone::site::samples(std::slice::from_ref(r), 120).into_iter().filter(|p| site.covered(*p)).count();
            assert!(over <= 1, "over the footway: {over} {r:?}");
            let front: Vec<usize> = (0..r.len()).filter(|i| l.house.sides[*i] == Side::Front).collect();
            if front.is_empty() { far += 1; assert!(l.house.floors >= 4, "behind the row only tall ones: {r:?}"); continue }
            hidden += l.house.sides.iter().filter(|s| **s == Side::Hidden).count();
            walls += l.house.sides.len();
            // (its front on the footway's line, but for a garden's)
            let near = front.iter().map(|i| { let (p, q) = (r[*i], r[(*i + 1) % r.len()]); let out = -(q - p).perp().normalize(); (0..60).map(|k| k as f64 * 0.1).find(|s| site.covered((p + q) * 0.5 + out * *s)).unwrap_or(9.0) }).fold(f64::MAX, f64::min);
            assert!(near < if l.house.kind == Kind::House { 4.2 } else { 1.0 }, "{near} from the footway: {r:?}");
        }
        assert_eq!(far, 1, "the tower in the middle of the block");
        assert!(hidden * 12 > walls, "{hidden} of {walls} walls not made");
        // (none in another)
        let rings: Vec<Vec<DVec2>> = houses.iter().map(|l| l.rings()[0].clone()).collect();
        for (i, r) in rings.iter().enumerate() {
            let s = crate::zone::site::samples(std::slice::from_ref(r), 80);
            let on = s.iter().filter(|p| rings.iter().enumerate().any(|(j, q)| j != i && poly::inside(q, **p))).count();
            assert!(on * 100 <= s.len() * 9, "{on} of {} of one in another: {r:?}", s.len());
        }
        // (gaps along a straight front: along the south side of the first street)
        let mut on: Vec<(f64, f64)> = f.lots.iter().map(|l| l.rings()[0].clone()).filter(|r| r.iter().any(|p| p.y > 49.0 && p.y < 60.0) && r.iter().all(|p| p.y < 60.0 && p.x > 90.0 && p.x < 192.0)).map(|r| (r.iter().map(|p| p.x).fold(f64::MAX, f64::min), r.iter().map(|p| p.x).fold(f64::MIN, f64::max))).collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(on.len() >= 9, "{on:?}");
        for w in on.windows(2) { assert!(w[1].0 - w[0].1 < 0.1, "a gap: {w:?}") }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The user's own houses among those made, each as wide as its plot; none that is a place of
/// its own.
#[test]
fn a_row_takes_the_users_houses_as_they_are() {
    let (ed, mut a, d, _) = town("rowsown");
    let z = Zone::new(DVec2::new(22., 17.), DVec2::new(585., 212.), DVec2::X);
    let (lo, hi) = z.bounds();
    let site = Site::read(ed.doc.as_ref().unwrap(), &mut a, lo, hi);
    let item = |n: &str, wide: f64, deep: f64, high: f64| crate::zone::shelf::Item { rel: format!("Sceneryobjects\\Mias\\{n}.sco"), mid: DVec2::new(1.0, -2.0), front: -DVec2::Y, wide, deep, high };
    let shelf = crate::zone::shelf::Shelf { items: vec![item("c1", 9.2, 13.0, 4.2), item("c2", 7.4, 10.0, 6.5), item("c3", 11.0, 16.0, 4.0), item("rc4", 8.1, 12.0, 5.0), item("c5", 6.6, 9.0, 3.8), item("c6", 10.0, 14.0, 6.8), item("torre", 14.0, 14.0, 30.0), item("banco_provincia", 8.0, 10.0, 5.0)] };
    let t0 = std::time::Instant::now();
    let f = rows::lay_out(roofs(), &z, &site, &Options { own: 100, ..Default::default() }, Some(&shelf));
    let own: Vec<_> = f.lots.iter().filter(|l| l.object.is_some()).collect();
    println!("SHOW {} of {} from the shelf in {:?}", own.len(), f.lots.len(), t0.elapsed());
    assert!(own.len() > 40);
    assert!(own.iter().all(|l| !l.object.as_ref().unwrap().file.contains("banco")), "a bank is not dealt out");
    assert!(own.iter().filter(|l| l.object.as_ref().unwrap().file.contains("torre")).count() <= 2, "a tower only where there is one");
    for l in &own {
        let (r, o) = (&l.rings()[0], l.object.as_ref().unwrap());
        let i = shelf.items.iter().find(|i| i.rel == o.file).unwrap();
        // (where it is put, its own front looks at the street and touches the footway)
        let u = DVec2::from_angle(-o.turn.to_radians());
        let out = u.rotate(i.front);
        let face = l.at + u.rotate(i.mid) + out * (i.deep * 0.5);
        let gap = (0..40).map(|k| k as f64 * 0.05).find(|s| site.covered(face + out * *s));
        assert!(gap.is_some_and(|g| g < 0.6) && !site.covered(face - out * 0.3), "{gap:?} {o:?} {r:?}");
        for m in &own {
            let near: Vec<_> = (m.object.as_ref().unwrap().file == o.file && m.at.distance(l.at) > 0.1).then(|| m.at.distance(l.at)).into_iter().collect();
            assert!(near.iter().all(|d| *d > 28.0), "the same one close by: {near:?}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The town from above and from the street, to look at (LOOK_OUT).
#[test]
#[ignore]
fn rows_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d, roots) = town("rowslook");
    let (mut f, mut site) = made(&ed, &mut a, &Options { gardens: 30, shops: 40, ..Default::default() });
    for (i, l) in f.lots.iter_mut().enumerate() { if i % 11 == 4 && l.house.kind == Kind::House && l.house.floors == 1 && l.house.sides.len() == 4 && l.house.rings[0][0].distance(l.house.rings[0][1]) > 6.0 { (l.house.kind, l.house.height) = (Kind::Shed, 6.6) } }
    // a plan: footways grey, fronts red, hidden walls blue
    let k = 3.0;
    let mut pm = tiny_skia::Pixmap::new((570.0 * k) as u32, (200.0 * k) as u32).unwrap();
    let to = |p: DVec2| ((((p.x - 20.0) * k) as f32), (((215.0 - p.y) * k) as f32));
    for y in 0..pm.height() { for x in 0..pm.width() { let p = DVec2::new(x as f64 / k + 20.0, 215.0 - y as f64 / k); let c = if site.covered(p) { 150 } else { 245 }; let i = ((y * pm.width() + x) * 4) as usize; pm.data_mut()[i..i + 4].copy_from_slice(&[c, c, c, 255]) } }
    for l in &f.lots { let r = &l.rings()[0]; for i in 0..r.len() { let mut b = tiny_skia::PathBuilder::new(); let (p, q) = (to(r[i]), to(r[(i + 1) % r.len()])); b.move_to(p.0, p.1); b.line_to(q.0, q.1); let mut paint = tiny_skia::Paint::default(); let c = match l.house.sides[i] { Side::Front => [220, 30, 30], Side::Hidden => [120, 170, 255], _ => [30, 30, 30] }; paint.set_color_rgba8(c[0], c[1], c[2], 255); paint.anti_alias = true; if let Some(p) = b.finish() { pm.stroke_path(&p, &paint, &tiny_skia::Stroke { width: 1.6, ..Default::default() }, tiny_skia::Transform::identity(), None) } } }
    image::RgbaImage::from_raw(pm.width(), pm.height(), pm.data().to_vec()).unwrap().save(format!("{out}/rows_plan.png")).unwrap();
    let files = crate::zone::make_all(&roots, "Town", &f.lots, &Default::default()).unwrap();
    println!("SHOW put {}", crate::zone::put(&mut ed, &mut site, &f.lots, &files));
    ed.select(None);
    let mut shot = |n: &str, at: (f64, f64, f64), far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(at.0, at.1, at.2), far, yaw, pitch, 11.5);
    shot("rows_air", (165., 110., 0.), 190.0, 20.0, 38.0);
    shot("rows_corner", (80., 60., 3.), 34.0, 45.0, 14.0);
    shot("rows_street", (150., 60., 3.), 40.0, 84.0, 5.0);
    shot("rows_eye", (175., 69., 2.6), 15.0, 52.0, 3.0);
    shot("rows_eye2", (250., 179., 2.6), 15.0, 52.0, 3.0);
    shot("rows_eye3", (232., 51., 2.6), 15.0, 128.0, 3.0);
    shot("rows_eye4", (120., 179., 2.6), 15.0, 52.0, 3.0);
    shot("rows_roofs", (120., 75., 3.), 46.0, 30.0, 30.0);
    shot("rows_slant", (318., 118., 2.), 95.0, 20.0, 32.0);
    shot("rows_curve", (520., 90., 0.), 130.0, 330.0, 34.0);
    let _ = std::fs::remove_dir_all(d);
}

/// A filling station where it is known to be: the one of its brand, its front to the street,
/// nothing left standing in it.
#[test]
fn a_filling_station_takes_its_place() {
    let (ed, mut a, d, _) = town("rowsfuel");
    let (mut f, site) = made(&ed, &mut a, &Default::default());
    let item = |n: &str| crate::zone::shelf::Item { rel: format!("Sceneryobjects\\Neuquen2\\Estaciones de Servicio\\{n}.sco"), mid: DVec2::new(2.0, 1.0), front: DVec2::X, wide: 24.0, deep: 17.0, high: 5.5 };
    let items = [item("Estacion de Servicio Shell"), item("Estacion de Servicio YPF")];
    let before = f.lots.len();
    crate::zone::fuel::place(&mut f, &[(DVec2::new(150.0, 76.0), "ypf".into()), (DVec2::new(150.0, 76.5), "shell".into())], &site, &items);
    // (the second is a mapping slip: the first stands there)
    let own: Vec<_> = f.lots.iter().filter(|l| l.object.is_some()).collect();
    assert_eq!((own.len(), f.stations), (1, 1), "{before} {}", f.no_station);
    let o = own[0].object.as_ref().unwrap();
    println!("SHOW station {} at {:.1} turned {:.1}, ring {:.1?}; {before} -> {}", o.file, own[0].at, o.turn, own[0].rings()[0], f.lots.len());
    assert!(o.file.contains("YPF") && f.lots.len() < before);
    let out = DVec2::from_angle(-o.turn.to_radians()).rotate(DVec2::X);
    assert!(out.y < -0.98, "to its street: {out}");
    let r = own[0].rings();
    assert!(f.lots.iter().filter(|l| l.object.is_none()).all(|l| !l.rings()[0].iter().any(|p| poly::inside_shape(&r, *p))));
    let _ = std::fs::remove_dir_all(d);
}

/// Every new shop, factory and warehouse in a row, to look at (LOOK_OUT).
#[test]
#[ignore]
fn the_new_fronts_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d, roots) = town("rowsnew");
    let (mut f, mut site) = made(&ed, &mut a, &Options { two_floors: 0, ..Default::default() });
    f.lots.clear();
    let mut seen = std::collections::HashSet::new();
    let (mut x, mut seed) = (24.0, 0u64);
    while x < 385.0 && seed < 60_000 {
        seed += 1;
        let shed = seed % 5 < 3;
        let w = [5.2, 6.4, 8.7, 12.2, 13.8, 17.0][(seed / 5 % 6) as usize];
        let one = crate::zone::look::House { rings: vec![vec![DVec2::ZERO, DVec2::new(w, 0.0), DVec2::new(w, 14.0), DVec2::new(0.0, 14.0)]], sides: vec![Side::Front, Side::Party, Side::Back, Side::Party], kind: if shed { Kind::Shed } else { Kind::Shop }, floors: 1, height: if shed { 7.2 } else { 4.2 + (seed % 3) as f64 * 0.9 }, seed };
        let p = one.photos();
        if one.sheet() != 7 || p.len() != 1 || !seen.insert(p[0]) { continue }
        f.lots.push(crate::zone::plan::Lot { at: DVec2::new(x, 177.6), house: one, object: None });
        x += w;
    }
    println!("SHOW {} new fronts up to {x:.0}", seen.len());
    let files = crate::zone::make_all(&roots, "Town", &f.lots, &Default::default()).unwrap();
    crate::zone::put(&mut ed, &mut site, &f.lots, &files);
    ed.select(None);
    let mut shot = |n: &str, at: (f64, f64, f64), far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(at.0, at.1, at.2), far, yaw, pitch, 11.5);
    for i in 0..4 { shot(&format!("new_{i}"), (44.0 + 34.0 * i as f64, 177.0, 3.4), 27.0, 12.0, 4.0) }
    let _ = std::fs::remove_dir_all(d);
}

/// What is painted is what is built, sides and all; the rest is as the data has it.
#[test]
fn painted_places_get_what_was_painted() {
    use crate::zone::uses::{Use, Uses};
    let (ed, mut a, d, _) = town("rowsuses");
    let mut u = Uses::default();
    // (stretches between the cross streets)
    let at = [88.0, 124.0, 160.0, 212.0, 252.0, 292.0, 352.0];
    for (x, what) in at.into_iter().zip(Use::ALL) {
        u.fill(&[DVec2::new(x, 176.0), DVec2::new(x + 32.0, 176.0), DVec2::new(x + 32.0, 200.0), DVec2::new(x, 200.0)], Some(what));
    }
    let (f, _) = made(&ed, &mut a, &Options { uses: std::sync::Arc::new(u), strict: 100, tall_behind: false, ..Default::default() });
    let mut seen = std::collections::BTreeMap::<usize, Vec<Kind>>::new();
    for l in &f.lots {
        let r = &l.rings()[0];
        let m = (r[0] + r[1]) * 0.5;
        if (176.0..179.5).contains(&m.y) && l.house.sides[0] == Side::Front {
            if let Some(k) = at.iter().position(|x| m.x > x + 5.0 && m.x < x + 24.0) { seen.entry(k).or_default().push(l.house.kind) }
        }
    }
    println!("SHOW painted: {seen:?}; {} empty plots, {} with works", f.vacant, f.works);
    for (k, kinds) in &seen {
        let ok = |q: &Kind| match k { 0 | 1 => *q == Kind::House, 2 => *q == Kind::Shop, 3 => *q == Kind::Shed, 4 => *q == Kind::Flats, 5 => matches!(q, Kind::Empty | Kind::Works), _ => false };
        assert!(kinds.iter().all(ok), "{k}: {kinds:?}");
    }
    assert!((0..6).all(|k| seen.contains_key(&k)) && !seen.contains_key(&6));
    let _ = std::fs::remove_dir_all(d);
}

/// Empty plots and flats going up, seen from the street (LOOK_OUT).
#[test]
#[ignore]
fn empty_plots_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d, roots) = town("rowsempty");
    let (mut f, mut site) = made(&ed, &mut a, &Options { ..Default::default() });
    f.lots.clear();
    let mut x = 24.0;
    let mut n = 0u64;
    while x < 390.0 {
        n += 1;
        let kind = match n % 5 { 0 => Kind::House, 1 | 3 => Kind::Empty, 2 => Kind::Empty, _ => if n % 10 == 4 { Kind::Works } else { Kind::Flats } };
        let w = [8.6, 9.8, 11.5, 17.0, 14.0][(n % 5) as usize];
        let ring = vec![DVec2::ZERO, DVec2::new(w, 0.0), DVec2::new(w, 16.0), DVec2::new(0.0, 16.0)];
        f.lots.push(crate::zone::plan::Lot { at: DVec2::new(x, 177.6), house: crate::zone::look::House { rings: vec![ring], sides: vec![Side::Front, Side::Party, Side::Back, Side::Party], kind, floors: if kind == Kind::House { 1 } else { 5 }, height: if kind == Kind::House { 3.4 } else { 14.6 }, seed: n * 7919 << 8 | n }, object: None });
        x += w;
    }
    let files = crate::zone::make_all(&roots, "Town", &f.lots, &Default::default()).unwrap();
    crate::zone::put(&mut ed, &mut site, &f.lots, &files);
    ed.select(None);
    let mut shot = |n: &str, at: (f64, f64, f64), far, yaw, pitch| super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/{n}.png"), DVec3::new(at.0, at.1, at.2), far, yaw, pitch, 11.5);
    for i in 0..6 { shot(&format!("vacio_{i}"), (44.0 + 52.0 * i as f64, 177.0, 3.0), 30.0, 14.0, 6.0) }
    shot("vacio_alto", (110.0, 185.0, 2.0), 70.0, 25.0, 32.0);
    let _ = std::fs::remove_dir_all(d);
}

/// One building changed by hand stands where it stood, stays when the zone is made anew, and
/// comes back with an undo.
#[test]
fn a_building_is_changed_and_stays_so() {
    use crate::zone::uses::{Change, Use};
    let (mut ed, mut a, d, roots) = town("rowschange");
    let (f, mut site) = made(&ed, &mut a, &Default::default());
    let files = crate::zone::make_all(&roots, "Town", &f.lots, &Default::default()).unwrap();
    crate::zone::put(&mut ed, &mut site, &f.lots, &files);
    let all = |ed: &Editor| -> Vec<(i64, String, [f64; 3])> { ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.objects.iter().filter(|o| crate::building_gen::is_generated(&o.file)).map(|o| (o.id, o.file.clone(), o.pos))).collect() };
    let kind = |f: &str| crate::editable::load(&roots, f).unwrap().house.unwrap().kind;
    let before = all(&ed);
    let one = before.iter().find(|o| kind(&o.1) == Kind::House).unwrap().clone();
    for (to, is) in [(Change::Alike, Kind::House), (Change::Into(Use::Shops), Kind::Shop), (Change::Into(Use::Flats), Kind::Flats), (Change::Into(Use::Works), Kind::Shed), (Change::Into(Use::Vacant), Kind::Empty), (Change::Into(Use::High), Kind::House)] {
        let was = all(&ed).into_iter().find(|o| o.0 == one.0).unwrap();
        crate::zone::change(&mut ed, &mut a, &roots, one.0, to).unwrap();
        let now = all(&ed).into_iter().find(|o| o.0 == one.0).unwrap();
        assert!(now.1 != was.1 && now.2 == one.2 && kind(&now.1) == is, "{to:?}: {:?}", kind(&now.1));
    }
    ed.undo();
    assert_eq!(kind(&all(&ed).into_iter().find(|o| o.0 == one.0).unwrap().1), Kind::Empty);
    let z = Zone::new(DVec2::new(-50.0, -50.0), DVec2::new(700.0, 350.0), DVec2::X);
    let gone = crate::zone::clear(&mut ed, &roots, &z);
    assert_eq!((gone, all(&ed).len()), (before.len() - 1, 1), "the one changed is left");
    let _ = std::fs::remove_dir_all(d);
}

/// A bus line that leaves the map: the tiles under the stretch chosen are added, in one undo
/// step, and the blocks along it alone are built.
#[test]
fn a_stretch_of_a_line_gets_its_tiles_and_its_blocks() {
    let (mut ed, mut a, d, _) = town("rowsline");
    let had = ed.doc.as_ref().unwrap().tiles.len();
    let mut l = crate::ui_area::AlongLine::default();
    l.tracks = vec![("236".into(), vec![DVec2::new(100.0, 170.0), DVec2::new(1900.0, 170.0)])];
    let need = l.missing(&ed).len();
    assert!(need > 0);
    assert_eq!(l.add_tiles(&mut ed), need);
    assert!(l.missing(&ed).is_empty() && ed.doc.as_ref().unwrap().tiles.len() == had + need);
    ed.undo();
    assert_eq!(ed.doc.as_ref().unwrap().tiles.len(), had);
    l.tracks[0].1 = vec![DVec2::new(100.0, 170.0), DVec2::new(300.0, 170.0)];
    let z = l.zone().unwrap();
    let (lo, hi) = z.bounds();
    let site = Site::read(ed.doc.as_ref().unwrap(), &mut a, lo, hi);
    let f = rows::lay_out(roofs(), &z, &site, &Default::default(), None);
    assert!(f.lots.len() > 20 && f.lots.iter().filter(|l| l.house.sides.first() == Some(&Side::Front)).all(|l| z.holds((l.rings()[0][0] + l.rings()[0][1]) * 0.5)), "{}", f.lots.len());
    let _ = std::fs::remove_dir_all(d);
}
