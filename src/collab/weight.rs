//! How long a map as large as a bus line's takes to come to a friend, and how long either
//! editor stands still meanwhile (`cargo test -- --ignored a_whole_line`).

use std::time::{Duration, Instant};

use glam::{DVec2, DVec3};
use super::together::Friend;
use crate::doc::{tile_origin, tile_of};
use crate::install::Roots;
use crate::zone::look::{House, Kind, Side};

/// What took longest, by what it was.
#[derive(Default)]
struct Worst(std::collections::BTreeMap<&'static str, (Duration, Duration, usize)>);

impl Worst {
    fn time<T>(&mut self, what: &'static str, f: impl FnOnce() -> T) -> T {
        let t = Instant::now();
        let r = f();
        let d = t.elapsed();
        let e = self.0.entry(what).or_default();
        *e = (e.0.max(d), e.1 + d, e.2 + usize::from(d > Duration::from_millis(100)));
        r
    }
    fn say(&self, who: &str) {
        for (k, (most, all, n)) in &self.0 {
            println!("LOOK {who}: {k}: longest {most:.0?}, in all {all:.1?}, over 100 ms: {n}");
        }
    }
}

#[test]
#[ignore]
fn a_whole_line_comes_to_a_friend() {
    let side: i32 = std::env::var("TILES").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
    let houses: usize = std::env::var("HOUSES").ok().and_then(|v| v.parse().ok()).unwrap_or(2500);
    let (mut ed, a, d) = crate::editor::line236_tests::begin("peso");
    drop(a);
    let ra = Roots { omsi: d.join("omsi"), content: d.join("content") };
    let rb = Roots { omsi: d.join("omsi"), content: d.join("friend").join("content") };
    std::fs::create_dir_all(&rb.content).unwrap();
    let t = Instant::now();
    let doc = ed.doc.as_mut().unwrap();
    let tile = doc.tiles[&(0, 0)].clone();
    doc.global.ground_textures = vec![Default::default(); 4];
    let size = crate::doc::mask_size(&doc.global.ground_textures[1]);
    for x in 0..side {
        for y in 0..side {
            let mut t = tile.clone();
            t.masks = vec![None; 4];
            for l in 1..4usize { t.masks[l] = Some((0..size * size).map(|i| ((i / size + i % size * l + x as usize) % 251) as u8).collect()) }
            doc.tiles.insert((x, y), t);
        }
    }
    doc.order = doc.tiles.keys().copied().collect();
    // houses of the program's
    let ts = crate::doc::tile_size();
    let per = (houses as f64).sqrt().ceil() as usize;
    let gap = side as f64 * ts / per as f64;
    for i in 0..houses {
        let at = DVec2::new((i % per) as f64 + 0.3, (i / per) as f64 + 0.3) * gap;
        let h = House { rings: vec![vec![DVec2::ZERO, DVec2::new(8.0 + (i % 7) as f64, 0.0), DVec2::new(8.0 + (i % 7) as f64, 12.0), DVec2::new(0.0, 12.0)]], sides: vec![Side::Front; 4], kind: Kind::House, floors: 1 + (i % 3) as u32, height: 3.4 * (1 + i % 3) as f64, seed: i as u64 + 1 };
        let rel = crate::zone::look::make(&ra, "Line236", &h).unwrap();
        if i == 0 { crate::zone::look::write_into(&crate::editable::folder_of(&ra, &rel).0.join("texture")).unwrap() }
        let k = tile_of(at);
        let id = doc.new_id();
        let p = at - tile_origin(k);
        let t = doc.tiles.get_mut(&k).unwrap();
        t.tile.objects.push(omsi_map::MapObject { file: rel, id, pos: [p.x, p.y, 0.0], ..Default::default() });
        t.touch_content();
    }
    println!("LOOK made in {:.1?}: {} tiles, {houses} houses, masks of {size}", t.elapsed(), doc.tiles.len());
    let mut w = Worst::default();
    let mut ana = Friend::new("Ana", ed, ra);
    w.time("open the session", || ana.c.host(&mut ana.ed, Some(&ana.roots)));
    assert!(ana.c.error.is_none(), "{:?}", ana.c.error);
    let port = ana.c.live().unwrap().hosting.as_ref().map(|h| h._host.addr().port()).unwrap();
    let mut bruno = Friend::new("Bruno", crate::editor::Editor::default(), rb.clone());
    bruno.c.address = format!("127.0.0.1:{port}");
    let start = Instant::now();
    bruno.c.join(Some(&bruno.roots));
    let mut lib = crate::library::Library::default();
    let quality = crate::render::quality::Quality::Low;
    let gpu = crate::gpu::Gpu::headless(640, 360, quality.samples()).unwrap();
    let mut r = crate::render::Renderer::new(&gpu, quality);
    r.roots = vec![rb.content.clone(), rb.omsi.clone()];
    let mut cam = crate::camera::Camera::default();
    (cam.fov_y, cam.pitch) = (50f32.to_radians(), 40.0);
    cam.jump_to(DVec3::new(side as f64 * ts * 0.5, side as f64 * ts * 0.5, 0.0), 420.0);
    cam.snap();
    let mut g = Worst::default();
    let (mut opened, mut quiet, mut last) = (None, Instant::now(), 0);
    loop {
        w.time("a frame", || ana.frame());
        bruno.a.poll();
        lib.poll();
        g.time("take in what came", || bruno.c.tick(&mut bruno.ed, Some(&bruno.roots)));
        if let Some(doc) = bruno.c.take_joined() {
            g.time("open the map", || {
                crate::cjunction::map::mend(&rb, &mut bruno.a, crate::cjunction::map::to_mend(&rb, &doc), None);
                bruno.ed.open(doc);
                bruno.ed.content_dir = Some(rb.content.clone());
                bruno.ed.makers_again(&mut bruno.a);
                bruno.ed.fills_again(&mut bruno.a);
                bruno.ed.round_ends(&mut bruno.a);
                bruno.c.joined_open(&mut bruno.ed);
            });
            opened = Some(start.elapsed());
        }
        let came = bruno.c.take_files();
        if !came.is_empty() {
            g.time("styles", || super::share::take_styles(&came, &rb.content, &mut bruno.ed.road_styles));
            omsi_cfg::content_changed();
            g.time("catalogue", || lib.arrive(&rb, &came));
            let read = g.time("models again", || bruno.a.refresh(crate::assets::Scope::Arrived(&came)));
            r.models_arrive(&read);
            bruno.came.extend(came);
        }
        g.time("tools", || bruno.ed.tick(&mut bruno.a, 0.0, false));
        if bruno.ed.doc.is_some() {
            let x = bruno.ed.extras(&cam, &mut bruno.a);
            g.time("scene", || r.sync(&gpu, bruno.ed.doc.as_ref().unwrap(), &mut bruno.a, &x, &cam));
            if let Some(s) = bruno.c.live().and_then(|l| l.share.as_ref()).map(|s| s.status.clone()) {
                if s.left + s.asking > 0 || s.came != last || s.came == 0 { quiet = Instant::now() }
                last = s.came;
            }
            if quiet.elapsed() > Duration::from_secs(4) { break }
        }
        assert!(start.elapsed() < Duration::from_secs(500), "never whole: {:?}", bruno.c.live().and_then(|l| l.share.as_ref()).map(|s| s.status.clone()));
        std::thread::sleep(Duration::from_millis(3));
    }
    w.say("host");
    g.say("friend");
    let line: usize = bruno.came.iter().filter(|f| !crate::zone::look::is_sheet(&f.0.file_name().unwrap().to_string_lossy())).filter_map(|f| std::fs::read(&f.0).ok()).map(|b| {
        let m = openmapper_collab::Msg::Files(vec![openmapper_collab::File { path: String::new(), hash: 0, base: None, data: Some(b) }]);
        openmapper_collab::wire::encode(&m).len()
    }).sum();
    println!("LOOK over the line: {} MB; the largest: {:?}", line >> 20, bruno.came.iter().filter(|f| !crate::zone::look::is_sheet(&f.0.file_name().unwrap().to_string_lossy())).map(|f| (std::fs::metadata(&f.0).map_or(0, |m| m.len()) >> 10, f.0.file_name().unwrap().to_owned())).max());
    let went: u64 = bruno.came.iter().filter_map(|f| std::fs::metadata(&f.0).ok()).map(|m| m.len()).sum();
    println!("LOOK the map is seen after {:.1?}, whole after {:.1?}; {} files, {} MB", opened.unwrap(), start.elapsed() - Duration::from_secs(4), bruno.came.len(), went >> 20);
    drop((ana, bruno));
    let _ = std::fs::remove_dir_all(d);
}

/// Houses that lie by the dozen in one folder come whole, each read once, and the pictures
/// every Open Agus has are made here rather than fetched.
#[test]
fn houses_come_whole_and_only_the_new_ones_are_read() {
    let (mut ed, a, d) = crate::editor::line236_tests::begin("casasjuntos");
    drop(a);
    let ra = Roots { omsi: d.join("omsi"), content: d.join("content") };
    let rb = Roots { omsi: d.join("omsi"), content: d.join("friend").join("content") };
    std::fs::create_dir_all(&rb.content).unwrap();
    let house = |i: usize| House { rings: vec![vec![DVec2::ZERO, DVec2::new(8.0, 0.0), DVec2::new(8.0, 12.0), DVec2::new(0.0, 12.0)]], sides: vec![Side::Front; 4], kind: Kind::House, floors: 1, height: 3.4, seed: i as u64 + 1 };
    let put = |ed: &mut crate::editor::Editor, i: usize| {
        let rel = crate::zone::look::make(&ra, "Line236", &house(i)).unwrap();
        crate::zone::look::write_into(&crate::editable::folder_of(&ra, &rel).0.join("texture")).unwrap();
        let doc = ed.doc.as_mut().unwrap();
        ed.history.begin("house");
        ed.history.touch_tile(doc, (0, 0));
        let id = doc.new_id();
        let t = doc.tiles.get_mut(&(0, 0)).unwrap();
        t.tile.objects.push(omsi_map::MapObject { file: rel.clone(), id, pos: [20.0 + (i % 10) as f64 * 20.0, 20.0 + (i / 10) as f64 * 20.0, 0.0], ..Default::default() });
        t.touch_content();
        ed.history.commit();
        rel
    };
    let first: Vec<String> = (0..40).map(|i| put(&mut ed, i)).collect();
    let (mut ana, mut bruno) = super::together::joined(Friend::new("Ana", ed, ra.clone()), rb.clone());
    super::together::settle(&mut ana, &mut bruno);
    assert!(super::together::same(&ana, &bruno) > 120);
    let share = |f: &Friend| f.c.live().unwrap().share.as_ref().unwrap().status.clone();
    // (what was made here is not counted as come)
    let s = share(&bruno);
    assert!(s.missing.is_empty() && s.came < 40 * 4 + 10, "{s:?}");
    for f in &first { assert!(bruno.a.object_wait(f, 5000).is_some(), "{f}") }
    // one more: it alone is read
    let reads = bruno.a.reads_so_far();
    let new = put(&mut ana.ed, 40);
    super::together::settle(&mut ana, &mut bruno);
    super::together::same(&ana, &bruno);
    assert!(bruno.a.object_wait(&new, 5000).is_some());
    let more = bruno.a.reads_so_far() - reads;
    assert!(more < 8, "{more} read again for one house");
    // one of them made anew by Ana shows anew where Bruno sits
    let swaps = bruno.a.swaps_of(&first[3]);
    let mut src = crate::editable::load(&ra, &first[3]).unwrap();
    src.model.parts[0].mesh.positions.iter_mut().for_each(|p| p.z *= 1.5);
    crate::editable::save(&ra, &first[3], &src).unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while bruno.a.swaps_of(&first[3]) == swaps {
        ana.frame();
        bruno.frame();
        assert!(Instant::now() < until, "never read again");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop((ana, bruno));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
#[ignore]
fn the_window_while_a_map_comes_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (ed, a, d) = crate::editor::line236_tests::begin("ventana");
    drop(a);
    let ra = Roots { omsi: d.join("omsi"), content: d.join("content") };
    let rb = Roots { omsi: d.join("omsi"), content: d.join("friend").join("content") };
    std::fs::create_dir_all(&rb.content).unwrap();
    let (ana, mut bruno) = super::together::joined(Friend::new("Agus", ed, ra), rb.clone());
    let l = bruno.c.live_mut().unwrap();
    l.map.name = "Moron City".into();
    let s = &mut l.share.as_mut().unwrap().status;
    (s.came, s.left) = (6120, 3880);
    bruno.c.open = true;
    crate::i18n::set(crate::i18n::from_code("es"));
    crate::editor::look_tests::look_ui(&format!("{out}/multijugador.png"), 760, 620, |ctx| crate::ui_collab::window(ctx, &mut bruno.c, &mut bruno.ed, Some(&rb)));
    drop((ana, bruno));
    let _ = std::fs::remove_dir_all(d);
}
