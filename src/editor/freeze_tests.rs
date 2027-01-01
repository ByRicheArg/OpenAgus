//! How long the window waits for what the newer tools do, on a map as big as a real line's:
//! the 236 laid whole, its tiles full of streets and houses, many lines through it.

use super::*;
use crate::geo::Georef;
use std::time::Instant;

/// The map: its editor, its folder and its place on the Earth.
pub(crate) fn big(tag: &str) -> (Editor, Assets, std::path::PathBuf, Georef) {
    let (ed0, a0, d0, _) = super::photo_street_tests::built(&format!("{tag}src"), &super::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), false);
    let blocks: Vec<crate::doc::TileDoc> = [(0, 0), (1, 0)].iter().filter_map(|k| ed0.doc.as_ref().unwrap().tiles.get(k).cloned()).collect();
    drop((ed0, a0));
    let (mut ed, mut a, d) = super::line236_tests::begin(tag);
    crate::editable::copy_tree_missing(&d0.join("content"), &d.join("content"));
    let w = crate::bus_routes::known().ways.iter().filter(|w| w.line == "236").max_by_key(|w| w.path.len()).expect("the 236");
    let g = Georef::Local { at: DVec2::new(150.0, 150.0), lat: w.path[0].0, lon: w.path[0].1, rot: 0.0 };
    let line: Vec<DVec2> = w.path.iter().map(|p| g.world(p.0, p.1)).collect();
    let flat = ed.doc.as_ref().unwrap().tiles[&(0, 0)].clone();
    let doc = ed.doc.as_mut().unwrap();
    doc.tiles.clear();
    for w in line.windows(2) {
        let n = ((w[1] - w[0]).length() / 50.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let k = tile_of(w[0].lerp(w[1], i as f64 / n as f64));
            for x in -1..=1 { for y in -1..=1 { doc.tiles.entry((k.0 + x, k.1 + y)).or_insert_with(|| flat.clone()); } }
        }
    }
    let t = Instant::now();
    let mut pts: Vec<DVec2> = Vec::new();
    for p in &line { if pts.last().is_none_or(|q: &DVec2| (*q - *p).length() > 45.0) { pts.push(*p) } }
    ed.auto_junctions = false;
    for c in pts.chunks(39) { super::line236_tests::draw(&mut ed, &mut a, c); }
    // the rest of each tile, its junctions each a file of its own as a map's are
    let content = d.join("content");
    let doc = ed.doc.as_mut().unwrap();
    let keys: Vec<TileKey> = doc.tiles.keys().copied().collect();
    for (n, k) in keys.iter().enumerate() {
        let src = &blocks[n % blocks.len()].tile;
        let base = doc.new_id() + 10;
        let hi = src.objects.iter().map(|o| o.id).chain(src.splines.iter().map(|s| s.id)).max().unwrap_or(0) + 1;
        let to = |id: i64| if id > 0 { id + base } else { id };
        let t = doc.tiles.get_mut(k).unwrap();
        t.tile.splines.extend(src.splines.iter().cloned().map(|mut s| { (s.id, s.prev_id, s.next_id) = (to(s.id), to(s.prev_id), to(s.next_id)); s }));
        for o in &src.objects {
            let mut o = o.clone();
            (o.id, o.var_parent, o.parent_id) = (to(o.id), o.var_parent.map(to), o.parent_id.map(to));
            if is_own_junction(&o.file) {
                let (from, rel) = (omsi_cfg::resolve_path(&content, &o.file), o.file.replace(".sco", &format!("_{n}.sco")));
                let _ = std::fs::copy(&from, omsi_cfg::resolve_path(&content, &rel));
                o.file = rel;
            }
            t.tile.objects.push(o);
        }
        t.touch_content();
        doc.global.next_id_code = doc.global.next_id_code.max(base + hi + 1);
    }
    doc.order = keys;
    let (s, o) = doc.tiles.values().fold((0, 0), |n, t| (n.0 + t.tile.splines.len(), n.1 + t.tile.objects.len()));
    println!("BIG {} tiles, {s} splines, {o} objects, {:.1} s to make", doc.tiles.len(), t.elapsed().as_secs_f32());
    (ed, a, d, g)
}

fn took(what: &str, t: Instant) {
    println!("WAIT {what}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
}

#[test]
#[ignore]
fn how_long_the_window_waits() {
    let (mut ed, mut a, d, g) = big("freeze");
    let roots = a.roots();
    // many buses installed, each with its files about it
    for i in 0..400 {
        let dir = roots.content.join(format!("Vehicles/Bus{i}"));
        for s in ["model", "texture", "script", "sound"] { std::fs::create_dir_all(dir.join(s)).unwrap(); for n in 0..12 { std::fs::write(dir.join(s).join(format!("f{n}.cfg")), "x").unwrap(); } }
        for v in 0..3 { std::fs::write(dir.join(format!("bus{v}.bus")), format!("[friendlyname]\nMarca{i}\nModelo{v}\nRojo\n{}", "[x]\n1\n".repeat(900))).unwrap(); }
    }
    let t = Instant::now(); let n = crate::ui_ambience::fleet(&roots).len(); took(&format!("the list of {n} buses"), t);
    let t = Instant::now(); let f = crate::landmarks::install(&roots.content).unwrap().len(); took(&format!("the {f} buildings' files written"), t);
    let t = Instant::now(); let r = crate::landmarks::put_all(&mut ed, &mut a, g); took(&format!("the buildings put {r:?}"), t);
    // the lines
    let b: Vec<[f64; 4]> = ed.doc.as_ref().unwrap().tiles.keys().map(|k| { let (p, q) = (g.lat_lon(tile_origin(*k)), g.lat_lon(tile_origin(*k) + DVec2::splat(tile_size()))); [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)] }).collect();
    let ways: Vec<_> = crate::bus_routes::known().ways.iter().filter(|w| w.through(&b)).collect();
    println!("BIG {} ways of lines through it", ways.len());
    let bus = crate::ugarte::write(&roots.content, Some(5)).unwrap();
    let t = Instant::now();
    let some: Vec<_> = ways.iter().filter(|w| w.line == "236").chain(ways.iter().filter(|w| w.line != "236").take(20)).map(|w| crate::ambience::Real::known(w)).collect();
    let ask = crate::ambience::Ask { stop: Default::default(), least: None, bus: some.iter().map(|r| (crate::ambience::name(&r.way), vec![(bus.clone(), String::new())])).collect(), ways: some, stops: true, every: 12.0 };
    let made = crate::ambience::put(&mut ed, &mut a, &g, &ask);
    took(&format!("{} ways asked, {} put, {} stops", ask.ways.len(), made.ways, made.stops), t);
    let all = crate::route_arrows::Ask { lines: ed.doc.as_ref().unwrap().timetable.lines.iter().map(|l| l.name.clone()).collect(), arrows: true, signs: true, straight: false };
    let t = Instant::now(); let r = crate::route_arrows::put(&mut ed, &mut a, &all); took(&format!("the arrows {:?}", r.map(|m| m.turns)), t);
    let t = Instant::now(); crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap(); took("saved", t);
    // the AI tried
    let at = ed.doc.as_ref().unwrap().tiles.keys().nth(ed.doc.as_ref().unwrap().tiles.len() / 2).map(|k| tile_origin(*k) + DVec2::splat(150.0)).unwrap().extend(0.0);
    for n in 0..2 { let t = Instant::now(); let r = crate::ai_try::AiTry::start(ed.doc.as_ref().unwrap(), &roots, at, crate::ai_try::REACH); took(&format!("the AI started ({n}), {:?} lanes", r.as_ref().map(|r| r.lanes).map_err(|e| e.clone())), t); }
    let mut r = crate::ai_try::AiTry::start(ed.doc.as_ref().unwrap(), &roots, at, crate::ai_try::REACH).unwrap();
    while r.loading() { r.tick(0.02, at); std::thread::sleep(std::time::Duration::from_millis(5)); }
    for want in [60usize, 200] {
        r.want = want;
        let t = Instant::now(); let mut worst = 0.0f64;
        for _ in 0..200 { let t = Instant::now(); r.tick(0.05, at); worst = worst.max(t.elapsed().as_secs_f64() * 1000.0); }
        println!("WAIT a frame of the AI, {:?}: {:.1} ms, the worst {worst:.0} ms", r.counts(), t.elapsed().as_secs_f64() * 5.0);
    }
    let doc = ed.doc.as_ref().unwrap();
    let t = Instant::now(); let x = crate::ai_game::check(doc, &roots, false, false); took(&format!("the game's cars looked at ({})", x.notes.len()), t);
    let t = Instant::now(); let x = crate::ai_game::check(doc, &roots, false, true); took(&format!("the game's lines looked at ({:?})", x.lines.iter().map(|l| (l.name.clone(), l.trips, l.run)).collect::<Vec<_>>()), t);
    // the autosave
    for t in ed.doc.as_mut().unwrap().tiles.values_mut() { t.dirty = true }
    let t = Instant::now(); let s = crate::doc::autosave::snapshot(ed.doc.as_ref().unwrap()); took("the autosave's copy", t);
    s.prepare(&roots.content).run().unwrap();
    std::fs::read_dir(roots.content.join("openMapper/autosaves")).unwrap().flatten().for_each(|f| println!("BIG {:?}", f.path()));
    let t = Instant::now(); let m = crate::doc::Document::load(&roots, &ed.doc.as_ref().unwrap().dir.join("global.cfg"), |_| {}).unwrap(); took(&format!("the map read, {} tiles", m.tiles.len()), t);
    // and brought back: what is read aside, and what the window does with it
    let t = Instant::now(); let meta = crate::doc::autosave::pending(&roots.content); took(&format!("an autosave looked for: {}", meta.is_some()), t);
    let own = meta.or_else(|| {
        // (this very run's own is not offered: as one left by another)
        let dir = roots.content.join("openMapper/autosaves");
        let mine = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir())?;
        std::fs::rename(mine, dir.join("1-1")).ok()?;
        crate::doc::autosave::pending(&roots.content)
    }).expect("the autosave");
    let t = Instant::now(); let back = crate::doc::autosave::restore(&roots, &own).unwrap(); took(&format!("the autosave read, {} tiles", back.tiles.len()), t);
    let t = Instant::now(); let n = crate::junction::renew_plain(&omsi_cfg::resolve_path(&roots.content, &format!("Sceneryobjects\\openMapper\\{}\\texture", crate::junction::folder_name(&back)))); took(&format!("the junctions' pictures looked at ({n})"), t);
    let t = Instant::now(); let n = crate::cjunction::map::to_mend(&roots, &back).len(); took(&format!("the junctions looked at ({n})"), t);
    let t = Instant::now(); let n = crate::zone::made_on(&back).len(); took(&format!("the houses listed ({n})"), t);
    let mut a = Assets::new(roots.omsi.clone(), roots.content.clone());
    let t = Instant::now(); ed.open(back); took("the map put in the editor", t);
    let t = Instant::now(); ed.makers_again(&mut a); took("makers_again", t);
    let t = Instant::now(); ed.fills_again(&mut a); took("fills_again", t);
    let t = Instant::now(); ed.round_ends(&mut a); took("round_ends", t);
    let t = Instant::now(); ed.busways_again(&mut a, &roots); took("busways_again", t);
    let mut worst = (0.0f64, 0);
    for i in 0..400 { let t = Instant::now(); a.poll(); ed.tick(&mut a, 0.02, false); let ms = t.elapsed().as_secs_f64() * 1000.0; if ms > worst.0 { worst = (ms, i) } }
    println!("WAIT a frame of the editor after it: the worst {:.0} ms (frame {})", worst.0, worst.1);
    if std::env::var_os("FREEZE_KEEP").is_some() { println!("KEPT {}", d.display()); return }
    let _ = std::fs::remove_dir_all(d);
}

/// The AI alone on the map the other leaves (`FREEZE_KEEP`): `FREEZE_DIR=<its folder>`.
#[test]
#[ignore]
fn how_long_the_ai_takes() {
    let Some(d) = std::env::var_os("FREEZE_DIR").map(std::path::PathBuf::from) else { return };
    let content = d.join("content");
    let map = std::fs::read_dir(content.join("maps")).unwrap().flatten().map(|e| e.path().join("global.cfg")).find(|p| p.is_file()).unwrap();
    let roots = crate::install::Roots { omsi: content.clone(), content: content.clone() };
    let t = Instant::now(); let doc = crate::doc::Document::load(&roots, &map, |_| {}).unwrap(); took(&format!("the map read, {} tiles", doc.tiles.len()), t);
    let at = doc.tiles.keys().nth(doc.tiles.len() / 2).map(|k| tile_origin(*k) + DVec2::splat(150.0)).unwrap().extend(0.0);
    for reach in [crate::ai_try::FIRST, crate::ai_try::REACH] {
        let t = Instant::now(); let r = crate::ai_try::AiTry::start(&doc, &roots, at, reach).unwrap(); took(&format!("the AI started, {reach} m, {} lanes, {} in rings", r.lanes, r.sim.net.lanes.iter().filter(|l| l.ring).count()), t);
    }
    let t = Instant::now(); let x = crate::ai_game::check(&doc, &roots, false, true); took(&format!("the game's lines looked at ({:?})", x.lines.iter().map(|l| (l.name.clone(), l.trips, l.run, l.why.clone())).collect::<Vec<_>>()), t);
}
