//! Two friends with a copy each: apart, together again, and by a file.

use std::time::{Duration, Instant};

use omsi_map::MapObject;

use super::apart::{Choice, Step};
use super::codec;
use super::together::Friend;
use crate::doc::tests::{sample_map, scratch};
use crate::doc::Document;
use crate::editor::Editor;
use crate::install::Roots;
use crate::vcs::{merge::Side, Repo};

fn friend(name: &str, roots: &Roots, doc: Option<Document>) -> Friend {
    let mut ed = Editor::default();
    if let Some(d) = doc { ed.open(d) }
    ed.content_dir = Some(roots.content.clone());
    Friend::new(name, ed, roots.clone())
}

/// The map of both as `Friend`s on one wire; `side`: what the guest says to what both changed.
fn meet(ana: &mut Friend, bruno: &mut Friend, side: Option<Side>) -> usize {
    ana.c.host(&mut ana.ed, Some(&ana.roots));
    assert!(ana.c.error.is_none(), "{:?}", ana.c.error);
    let port = ana.c.live().unwrap().hosting.as_ref().unwrap()._host.addr().port();
    bruno.c.address = format!("127.0.0.1:{port}");
    bruno.c.join(Some(&bruno.roots));
    let (until, mut asked) = (Instant::now() + Duration::from_secs(40), 0);
    while !(bruno.c.live().is_some() && bruno.ed.doc.as_ref().is_some_and(|d| d.dir == bruno.c.live().unwrap().dir)) {
        ana.frame();
        bruno.frame();
        asked += answer(bruno, side);
        assert!(bruno.c.error.is_none() && Instant::now() < until, "never joined: {:?}", bruno.c.error);
        std::thread::sleep(Duration::from_millis(3));
    }
    quiet(ana, bruno);
    asked
}

fn answer(f: &mut Friend, side: Option<Side>) -> usize {
    let mut s = f.c.step.lock().unwrap();
    let Step::Ask(parts, tx) = &*s else { return 0 };
    let n = parts.len();
    println!("ASKED {parts:?}");
    tx.send(side.map(|side| parts.iter().map(|p| (p.key.clone(), side)).collect::<Choice>())).unwrap();
    *s = Step::Together;
    n
}

/// The line breaks: who joined goes on alone, comes back by itself, and what each did meanwhile
/// is on both.
#[test]
fn a_line_that_breaks_comes_back_by_itself() {
    let _map = crate::doc::one_map();
    let (mut ana, mut bruno) = two("again");
    let k = (1, 0);
    let count = |f: &Friend, x: f64| f.ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).filter(|o| (o.pos[0] - x).abs() < 1e-6).count();
    meet(&mut ana, &mut bruno, None);
    let was = bruno.ed.doc.as_ref().unwrap().tiles[&k].clone();
    edit(&mut ana, |d| { add(d, 11.0); });
    quiet(&mut ana, &mut bruno);
    // (of a tile where a thing was put the ground and the paint are not shown anew)
    let now = &bruno.ed.doc.as_ref().unwrap().tiles[&k];
    assert!((now.terrain_rev, now.mask_rev) == (was.terrain_rev, was.mask_rev) && now.content_rev != was.content_rev);
    // what something changes without a step to undo is the other's too
    let t = bruno.ed.doc.as_mut().unwrap().tiles.get_mut(&k).unwrap();
    let mut o = t.tile.objects.last().unwrap().clone();
    (o.id, o.pos[0]) = (o.id + 7_000_000, 22.0);
    t.tile.objects.push(o);
    t.touch_content();
    let t = Instant::now();
    while !at(&ana, 22.0) {
        assert!(t.elapsed() < Duration::from_secs(5));
        quiet(&mut ana, &mut bruno);
    }
    let port = ana.c.live().unwrap().hosting.as_ref().unwrap()._host.addr().port();
    ana.c.leave(&mut ana.ed);
    let t = Instant::now();
    while bruno.c.again.is_none() {
        bruno.frame();
        assert!(t.elapsed() < Duration::from_secs(5));
    }
    for _ in 0..40 { ana.frame(); bruno.frame(); std::thread::sleep(Duration::from_millis(5)) }
    edit(&mut ana, |d| { add(d, 33.0); });
    edit(&mut bruno, |d| { add(d, 44.0); });
    for _ in 0..100 { ana.frame(); bruno.frame(); std::thread::sleep(Duration::from_millis(5)) }
    assert!(bruno.c.again.is_some() && bruno.c.live().is_none());
    ana.c.port = port;
    ana.c.host(&mut ana.ed, Some(&ana.roots));
    assert!(ana.c.error.is_none(), "{:?}", ana.c.error);
    let t = Instant::now();
    while bruno.c.live().is_none() {
        ana.frame();
        bruno.frame();
        std::thread::sleep(Duration::from_millis(3));
        assert!(bruno.c.error.is_none() && t.elapsed() < Duration::from_secs(30), "{:?}", bruno.c.error);
    }
    quiet(&mut ana, &mut bruno);
    assert!(bruno.c.again.is_none());
    for f in [&ana, &bruno] { for x in [11.0, 22.0, 33.0, 44.0] { assert_eq!(count(f, x), 1, "{x}") } }
    same(&ana, &bruno);
    bye(ana, bruno);
}

fn quiet(ana: &mut Friend, bruno: &mut Friend) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(900) || !ana.c.settled() || !bruno.c.settled() {
        ana.frame();
        bruno.frame();
        std::thread::sleep(Duration::from_millis(3));
        assert!(t.elapsed() < Duration::from_secs(20));
    }
}

fn part(ana: &mut Friend, bruno: &mut Friend) {
    bruno.c.leave(&mut bruno.ed);
    let t = Instant::now();
    while bruno.c.live().is_some() {
        ana.frame();
        bruno.frame();
        std::thread::sleep(Duration::from_millis(3));
        assert!(t.elapsed() < Duration::from_secs(20), "never left");
    }
    ana.c.leave(&mut ana.ed);
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(600) { ana.frame(); bruno.frame(); std::thread::sleep(Duration::from_millis(3)) }
}

fn edit(f: &mut Friend, what: impl FnOnce(&mut Document)) {
    let doc = f.ed.doc.as_mut().unwrap();
    f.ed.history.begin("edit");
    for k in doc.tiles.keys().copied().collect::<Vec<_>>() { f.ed.history.touch_tile(doc, k) }
    what(doc);
    doc.tiles.values_mut().for_each(|t| t.touch_content());
    f.ed.history.commit();
}

fn save(f: &mut Friend) {
    crate::doc::save(f.ed.doc.as_mut().unwrap()).unwrap();
}

fn add(d: &mut Document, x: f64) -> i64 {
    let id = d.new_id();
    d.tiles.get_mut(&(1, 0)).unwrap().tile.objects.push(MapObject { file: "Sceneryobjects\\new.sco".into(), id, pos: [x, 10.0, 0.0], ..Default::default() });
    id
}

fn at(f: &Friend, x: f64) -> bool {
    f.ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).any(|o| (o.pos[0] - x).abs() < 1e-6)
}

fn shift(d: &mut Document, id: i64, x: f64) {
    d.tiles.values_mut().flat_map(|t| t.tile.objects.iter_mut()).find(|o| o.id == id).unwrap().pos[0] = x;
}

fn same(a: &Friend, b: &Friend) {
    let (da, db) = (a.ed.doc.as_ref().unwrap(), b.ed.doc.as_ref().unwrap());
    assert_eq!(da.tiles.keys().collect::<Vec<_>>(), db.tiles.keys().collect::<Vec<_>>());
    for (k, t) in &da.tiles { assert!(codec::tile_bytes(t) == codec::tile_bytes(&db.tiles[k]), "tile {k:?} differs") }
}

/// What lies on the disk of each is what is open.
fn kept(f: &Friend) -> Document {
    let d = f.ed.doc.as_ref().unwrap();
    let on_disk = Document::load(&f.roots, &d.dir.join("global.cfg"), |_| {}).unwrap();
    for (k, t) in &d.tiles { assert!(codec::tile_bytes(t) == codec::tile_bytes(&on_disk.tiles[k]), "{}: tile {k:?} is not saved", f.c.name) }
    on_disk
}

fn two(name: &str) -> (Friend, Friend) {
    let (ra, rb) = (scratch(&format!("apart-{name}-a")), scratch(&format!("apart-{name}-b")));
    let mut doc = sample_map(&ra);
    crate::doc::save(&mut doc).unwrap();
    std::fs::create_dir_all(doc.dir.join("TTData")).unwrap();
    std::fs::write(doc.dir.join("TTData/Busstops.cfg"), "one\r\n").unwrap();
    let doc = Document::load(&ra, &doc.dir.join("global.cfg"), |_| {}).unwrap();
    (friend("Ana", &ra, Some(doc)), friend("Bruno", &rb, None))
}

fn bye(a: Friend, b: Friend) {
    for r in [&a.roots, &b.roots] { let _ = std::fs::remove_dir_all(&r.content); }
}

#[test]
fn what_each_did_alone_is_put_together_when_they_meet() {
    let _map = crate::doc::one_map();
    let (mut ana, mut bruno) = two("meet");
    // the first time: Bruno gets a copy, the timetable with it
    assert_eq!(meet(&mut ana, &mut bruno, None), 0);
    same(&ana, &bruno);
    let here = bruno.ed.doc.as_ref().unwrap().dir.clone();
    assert!(here.join("TTData/Busstops.cfg").is_file() || here.join("ttdata/Busstops.cfg").is_file() || here.join("TTData/busstops.cfg").is_file(), "{here:?}");
    // together, as in any session; and the host's timetable changes meanwhile
    edit(&mut bruno, |d| { add(d, 31.0); });
    quiet(&mut ana, &mut bruno);
    assert!(at(&ana, 31.0));
    let hers = ana.ed.doc.as_ref().unwrap().dir.clone();
    std::fs::write(hers.join("TTData/Busstops.cfg"), "one\r\ntwo\r\n").unwrap();
    part(&mut ana, &mut bruno);
    assert!(kept(&bruno).tiles[&(1, 0)].tile.objects.iter().any(|o| o.pos[0] == 31.0));
    kept(&ana);
    let text = |d: &std::path::Path| std::fs::read_to_string(crate::doc::safe::own_path(d, "ttdata/busstops.cfg")).unwrap();
    assert_eq!(text(&here), "one\r\ntwo\r\n");
    // apart: each on their own, in one tile, one of them closing and opening it again
    edit(&mut ana, |d| { add(d, 41.0); d.tiles.get_mut(&(0, 0)).unwrap().terrain.heights[5] = 3.0; });
    let house = "Sceneryobjects\\openMapper\\Buildings\\De Bruno.sco";
    let p = omsi_cfg::resolve_path(&bruno.roots.content, house);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "[friendlyname]\r\nDe Bruno\r\n").unwrap();
    edit(&mut bruno, |d| { let id = add(d, 55.0); d.tiles.get_mut(&(1, 0)).unwrap().tile.objects.iter_mut().find(|o| o.id == id).unwrap().file = house.into(); });
    edit(&mut bruno, |d| { add(d, 51.0); shift(d, 8, 61.0); d.tiles.get_mut(&(0, 0)).unwrap().terrain.heights[9] = 4.0; });
    std::fs::write(crate::doc::safe::own_path(&here, "ttdata/busstops.cfg"), "one\r\ntwo\r\nthree\r\n").unwrap();
    save(&mut ana);
    save(&mut bruno);
    let d = Document::load(&bruno.roots, &here.join("global.cfg"), |_| {}).unwrap();
    bruno.ed.open(d);
    assert_eq!(meet(&mut ana, &mut bruno, None), 0, "nothing to ask");
    assert_eq!(bruno.ed.doc.as_ref().unwrap().dir, here, "his own copy");
    same(&ana, &bruno);
    for f in [&ana, &bruno] {
        for x in [31.0, 41.0, 51.0, 55.0, 61.0] { assert!(at(f, x), "{}: {x}", f.c.name) }
        let h = &f.ed.doc.as_ref().unwrap().tiles[&(0, 0)].terrain.heights;
        assert_eq!((h[5], h[9]), (3.0, 4.0));
        let ids: Vec<i64> = f.ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| t.tile.objects.iter().map(|o| o.id).chain(t.tile.splines.iter().map(|s| s.id))).collect();
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len(), "one IDCode each");
    }
    assert_eq!(text(&hers), "one\r\ntwo\r\nthree\r\n");
    assert!(omsi_cfg::resolve_path(&ana.roots.content, house).is_file(), "what he built came with it");
    part(&mut ana, &mut bruno);
    kept(&ana);
    kept(&bruno);
    // the same object moved by both is asked about, and nothing else
    edit(&mut ana, |d| { shift(d, 7, 71.0); add(d, 72.0); });
    edit(&mut bruno, |d| { shift(d, 7, 81.0); add(d, 82.0); });
    save(&mut ana);
    save(&mut bruno);
    assert_eq!(meet(&mut ana, &mut bruno, Some(Side::Mine)), 1);
    same(&ana, &bruno);
    for x in [81.0, 72.0, 82.0] { assert!(at(&ana, x), "{x}") }
    assert!(!at(&ana, 71.0), "the guest's was chosen");
    part(&mut ana, &mut bruno);
    // given up: both as they were
    edit(&mut ana, |d| shift(d, 7, 91.0));
    edit(&mut bruno, |d| shift(d, 7, 92.0));
    save(&mut ana);
    save(&mut bruno);
    ana.c.host(&mut ana.ed, Some(&ana.roots));
    let port = ana.c.live().unwrap().hosting.as_ref().unwrap()._host.addr().port();
    bruno.c.address = format!("127.0.0.1:{port}");
    bruno.c.join(Some(&bruno.roots));
    let t = Instant::now();
    while bruno.c.error.is_none() { ana.frame(); bruno.frame(); answer(&mut bruno, None); assert!(t.elapsed() < Duration::from_secs(20)); std::thread::sleep(Duration::from_millis(3)) }
    assert!(at(&ana, 91.0) && at(&bruno, 92.0) && kept(&bruno).tiles.values().any(|t| t.tile.objects.iter().any(|o| o.pos[0] == 92.0)));
    bye(ana, bruno);
}

#[test]
fn by_a_file_there_and_back() {
    let _map = crate::doc::one_map();
    let (mut ana, mut bruno) = two("file");
    let out = ana.roots.content.join("mapa.omsync");
    let give = |f: &mut Friend| {
        let _ = std::fs::remove_file(&out);
        f.c.give_file(out.clone());
        let t = Instant::now();
        while !out.is_file() { f.frame(); assert!(t.elapsed() < Duration::from_secs(20)); std::thread::sleep(Duration::from_millis(3)) }
        for _ in 0..20 { f.frame(); std::thread::sleep(Duration::from_millis(3)) }
    };
    let take = |f: &mut Friend| {
        f.c.take_file(out.clone(), &f.roots);
        let t = Instant::now();
        while f.c.joining() { f.frame(); assert!(f.c.error.is_none() && t.elapsed() < Duration::from_secs(20), "{:?}", f.c.error); std::thread::sleep(Duration::from_millis(3)) }
        assert!(f.c.error.is_none(), "{:?}", f.c.error);
    };
    // an object of the editor's own making goes with it
    let house = "Sceneryobjects\\openMapper\\Buildings\\Casa.sco";
    let p = omsi_cfg::resolve_path(&ana.roots.content, house);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "[friendlyname]\r\nCasa\r\n").unwrap();
    edit(&mut ana, |d| { let id = add(d, 21.0); d.tiles.get_mut(&(1, 0)).unwrap().tile.objects.iter_mut().find(|o| o.id == id).unwrap().file = house.into(); });
    give(&mut ana);
    take(&mut bruno);
    assert!(at(&bruno, 21.0) && omsi_cfg::resolve_path(&bruno.roots.content, house).is_file());
    edit(&mut bruno, |d| { add(d, 22.0); });
    edit(&mut ana, |d| { add(d, 23.0); });
    save(&mut ana);
    give(&mut bruno);
    take(&mut ana);
    assert!(at(&ana, 21.0) && at(&ana, 22.0) && at(&ana, 23.0));
    let (ra, rb) = (Repo::of(&ana.ed.doc.as_ref().unwrap().dir), Repo::of(&bruno.ed.doc.as_ref().unwrap().dir));
    assert_eq!(ra.share().unwrap().id, rb.share().unwrap().id);
    give(&mut ana);
    save(&mut bruno);
    take(&mut bruno);
    assert!(at(&bruno, 23.0));
    bye(ana, bruno);
}

/// `LOOK_OUT=dir`: the window before joining, and while it asks.
#[test]
#[ignore]
fn the_windows_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let _map = crate::doc::one_map();
    let (ana, _bruno) = two("look");
    crate::i18n::set(crate::i18n::from_code("es"));
    let mut f = ana;
    save(&mut f);
    f.c.open = true;
    f.c.name = "Agus".into();
    f.c.address = "192.168.0.10:27560".into();
    let roots = f.roots.clone();
    crate::editor::look_tests::look_ui(&format!("{out}/multi_inicio.png"), 760, 860, |ctx| crate::ui_collab::window(ctx, &mut f.c, &mut f.ed, Some(&roots)));
    let (tx, _rx) = std::sync::mpsc::channel();
    let p = |key: &str, label: &str, x: f64, y: f64| crate::vcs::merge::Part { key: key.into(), label: label.into(), at: Some(glam::DVec2::new(x, y)), conflict: true };
    let t = |s: &'static str| crate::i18n::tr(s, s);
    let parts = vec![p("a", t("The same street or junction changed by both"), 412.0, 1180.0), p("b", "objeto 5127 Sceneryobjects\\openMapper\\Buildings\\Casa.sco: cambiado", 655.0, 1204.0)];
    let (_keep, rx) = std::sync::mpsc::channel();
    f.c.phase = super::Phase::Reading(rx);
    *f.c.step.lock().unwrap() = Step::Ask(parts, tx);
    crate::editor::look_tests::look_ui(&format!("{out}/multi_elegir.png"), 760, 420, |ctx| crate::ui_collab::window(ctx, &mut f.c, &mut f.ed, Some(&roots)));
}
