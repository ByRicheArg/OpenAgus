use super::*;

/// Every train that comes with the program is read by the game, its pictures are all there,
/// and its cars are coupled with a cab at each end.
#[test]
fn every_train_is_whole() {
    let d = std::env::temp_dir().join(format!("oa-toshiba-{}", std::process::id()));
    for k in &KINDS {
        let zug = write(&d, k, k.cars).unwrap();
        let cars = cars_of(std::slice::from_ref(&d), &zug);
        assert!(cars.len() == k.cars + k.diesel() as usize && !cars[0].1 && (k.diesel() || k.cars % 2 == 1 && k.file.starts_with("Tosh") || cars[cars.len() - 1].1), "{zug} {cars:?}");
        let mut long = 0.0;
        for file in &cars {
        let p = omsi_cfg::resolve_path(&d, &file.0);
        let t = omsi_sim::VehicleType::load_ai(&d, &p).unwrap();
        let (lo, hi) = t.model_box().unwrap();
        println!("{} {lo} {hi} axles {}", k.file, t.def.axles.len());
        assert!(t.def.is_rail() && [4, 6].contains(&t.def.axles.len()) && t.model.lods.len() == 3);
        long += (hi.y - lo.y) as f64;
        assert!(lo.z.abs() < 0.12 && (3.7..5.7).contains(&hi.z) && hi.x - lo.x < 3.4, "{} {lo} {hi}", file.0);
        let dirs = [p.parent().unwrap().join("texture")];
        let dirs: Vec<&Path> = dirs.iter().map(|p| p.as_path()).collect();
        for m in &t.meshes { for x in &m.materials { assert!(omsi_texture::find_texture(&x.texture, &dirs).is_some_and(|p| omsi_texture::decode_file(&p).is_ok()), "{}: {}", k.file, x.texture) } }
        }
        assert!((long - k.long(k.cars)).abs() < 0.6 * cars.len() as f64, "{}: {long} {}", k.file, k.long(k.cars));
    }
    for i in 0..TRACKS.len() {
        let p = omsi_cfg::resolve_path(&d, &track(&d, i).unwrap());
        let s = omsi_scenery::Spline::load(&p).unwrap();
        assert!(s.paths.len() == if i % 2 == 0 { 2 } else { 1 } && s.paths.iter().all(|p| p.kind == 2) && s.profiles.len() > 4, "{p:?}");
        let dirs = [p.parent().unwrap().join("texture")];
        let dirs: Vec<&Path> = dirs.iter().map(|p| p.as_path()).collect();
        for t in &s.textures { assert!(omsi_texture::find_texture(&t.file, &dirs).is_some(), "{}", t.file) }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Sounds of a train of Open Rails (`TRAIN_SOUND=dir`: that one) are given to the trains:
/// every file the game asks for is there, its script runs, and only the head has the horn.
#[test]
fn trains_take_the_sounds_of_another() {
    let d = std::env::temp_dir().join(format!("oa-trainsound-{}", std::process::id()));
    let own = std::env::var_os("TRAIN_SOUND").map(std::path::PathBuf::from);
    let from = own.clone().unwrap_or_else(|| train_sound::tests::sample(&d.join("otro")));
    let zug = write(&d, &KINDS[0], 4).unwrap();
    assert!(!sound(&d) && set_sound(&d, Some(&d.join("nada"))).is_err());
    let n = set_sound(&d, Some(&from)).unwrap();
    println!("TRAINS {n} sounds");
    assert!(sound(&d) && n >= 5);
    let cars = cars_of(std::slice::from_ref(&d), &zug);
    for (i, (f, _)) in cars.iter().enumerate() {
        let t = omsi_sim::VehicleType::load_ai(&d, &omsi_cfg::resolve_path(&d, f)).unwrap();
        assert!(t.program.errors.is_empty(), "{:?}", t.program.errors);
        let p = omsi_cfg::resolve_path(t.def.dir(), t.def.sound_ai.as_ref().unwrap());
        let c = omsi_vehicle::SoundCfg::load(&p).unwrap();
        println!("TRAINS car {i}: {:?}", c.sounds.iter().map(|s| (&s.file, s.volume, &s.triggers, s.vol_curves.len())).collect::<Vec<_>>());
        assert!(c.unknown_keywords.is_empty() && c.sounds.iter().all(|s| p.parent().unwrap().join(&s.file).is_file()));
        assert_eq!(c.sounds.iter().any(|s| s.triggers.iter().any(|t| t == "oa_bocina")), i == 0);
        for s in c.sounds.iter().filter(|s| s.is_loop) { assert!(t.program.var(&s.pitch_variable).is_some() && s.vol_curves.iter().all(|v| t.program.var(&v.variable).is_some()), "{s:?}") }
    }
    // it gains speed, goes on, stops at a station and leaves
    let t = std::sync::Arc::new(omsi_sim::VehicleType::load_ai(&d, &omsi_cfg::resolve_path(&d, &cars[0].0)).unwrap());
    let mut v = omsi_sim::VehicleInstance::new(t, omsi_sim::VehicleHost::new(omsi_sim::SimClock::default()));
    let mut fired: Vec<String> = Vec::new();
    let (mut pull, mut tone, mut left) = (Vec::new(), Vec::new(), false);
    for k in 0..1200 {
        let s = k as f32 * 0.05;
        let kmh = if s < 20.0 { s * 2.5 } else if s < 30.0 { 50.0 } else if s < 42.0 { (50.0 - (s - 30.0) * 4.5).max(0.0) } else if s < 50.0 { 0.0 } else { (s - 50.0) * 2.5 };
        v.update_ai(0.05, &omsi_sim::vehicle::AiFrame { speed: kmh / 3.6, at_station: if (42.0..47.0).contains(&s) { 1 } else if s >= 47.0 && !left { -1 } else { 0 }, ..Default::default() });
        // (the game waits until the script says that the doors are shut)
        left |= s >= 47.1 && v.station_released();
        if s < 49.0 { assert!(!left || s > 49.0, "{s}") }
        fired.append(&mut v.host.fired_triggers);
        if k % 100 == 50 { pull.push(v.var("oa_fuerza").unwrap_or(-1.0)); tone.push(v.var("oa_tono0").unwrap_or(-1.0)) }
    }
    println!("TRAINS fired {fired:?}\npull {pull:?}\ntone {tone:?}");
    assert!(left && pull[3] > 80.0 && pull[7] < 15.0 && pull[9] < 5.0, "{pull:?}");
    assert_eq!(fired.iter().filter(|f| f.starts_with("oa_")).map(|s| s.as_str()).collect::<Vec<_>>(), ["oa_aire", "oa_bocina", "oa_aire", "oa_abre", "oa_cierra", "oa_bocina"]);
    // (without them: the horn, the doors and the brake that come with the program)
    set_sound(&d, None).unwrap();
    assert!(!sound(&d));
    for (i, (f, _)) in cars.iter().enumerate() {
        let t = omsi_sim::VehicleType::load_ai(&d, &omsi_cfg::resolve_path(&d, f)).unwrap();
        let p = omsi_cfg::resolve_path(t.def.dir(), t.def.sound_ai.as_ref().unwrap());
        let c = omsi_vehicle::SoundCfg::load(&p).unwrap();
        assert!(t.program.errors.is_empty() && c.sounds.len() == if i == 0 { 4 } else { 3 } && c.sounds.iter().all(|s| p.parent().unwrap().join(&s.file).is_file()));
    }
    let _ = std::fs::remove_dir_all(d);
}

fn lay(ed: &mut Editor, roots: &Roots, i: usize, pts: &[DVec2]) {
    let rel = track(&roots.content, i).unwrap();
    let segs = crate::osm::segments(pts, crate::osm::Class::Street);
    ed.lay_chain(&rel, &segs, None, None, 0.0).unwrap();
}

fn ask(way: Way, kind: usize, cars: usize, stations: Vec<DVec2>) -> Ask {
    Ask { kind, cars, way, back: true, stations, every: 10.0, from: 300.0, to: 1380.0, speed: 45.0 }
}

fn put(ed: &mut Editor, roots: &Roots, a: Ask) -> Made {
    let (w, j) = begin(ed, roots, a).unwrap();
    w.end(ed, Some(j.run()))
}

/// On a double track the trains go and come back on their left; the game's own timetable runs
/// them, and they drive, all their cars on the rails, when the AI is tried. Put again they are
/// not doubled; one undo takes all away.
#[test]
fn trains_run_on_a_double_track() {
    let (mut ed, a, d) = crate::editor::rehearse_tests::troubled("trains");
    let roots = a.roots();
    // (a map's trains of before, which went to and fro: each run is a train of its own now)
    let trip = |n: &str| omsi_timetable::TourTrip { trip: n.into(), profile: 0, departure: 5.0 };
    let old = vec![omsi_timetable::Tour { number: "1".into(), ai_group: GROUP.into(), extra: "1023".into(), trips: vec![trip("a"), trip("b"), trip("a")] }];
    let new = real::one_run_each(old);
    assert!(new.len() == 3 && new.iter().all(|t| t.trips.len() == 1 && t.extra == "1023") && new[2].number == "3");
    let n = ed.doc.as_ref().unwrap().tiles.len();
    println!("TRAINS tiles {n} {:?}", ed.doc.as_ref().unwrap().order);
    lay(&mut ed, &roots, 0, &[DVec2::new(30.0, 20.0), DVec2::new(40.0, 150.0), DVec2::new(75.0, 280.0)]);
    let all = ways(ed.doc.as_ref().unwrap(), &roots);
    assert!(all.len() == 1 && !all[0].both, "{}", all.len());
    let w = all[0].clone();
    let back = w.back.clone().expect("the other track");
    // (the one that comes back is on the right: they keep to the left)
    let (p, _) = at(&w.there, w.length() * 0.5);
    let (s, off, _) = beside(&back, p.truncate());
    assert!((3.5..4.8).contains(&off) && beside(&w.there, at(&back, s).0.truncate()).2, "{off}");
    assert!((at(&back, 0.0).0 - at(&w.there, 1e9).0).length() < 6.0);
    let steps = ed.history.undo_len();
    let m = put(&mut ed, &roots, ask(w.clone(), 2, 2, vec![DVec2::new(40.0, 140.0)]));
    println!("TRAINS {m:?}");
    assert!(m.not.is_none() && m.trips > 150 && m.trains >= 1, "{m:?}");
    assert_eq!(ed.history.undo_len(), steps + 1);
    let m = put(&mut ed, &roots, ask(w.clone(), 0, 2, vec![DVec2::new(40.0, 140.0)]));
    let doc = ed.doc.as_ref().unwrap();
    assert_eq!((lines(doc), doc.timetable.trips.iter().filter(|t| t.name.starts_with("Tren")).count()), (vec![m.line.clone()], 2));
    assert_eq!(doc.tiles.values().flat_map(|t| &t.tile.objects).filter(|o| o.file == STOP).count(), 6);
    // the game itself (it looks in its own folder: here they are put there)
    // (with sounds: its script opens and shuts the doors, and the train goes on)
    for c in [&roots.content, &roots.omsi] { set_sound(c, Some(&train_sound::tests::sample(&d.join("otro")))).unwrap(); write(c, &KINDS[0], 2).unwrap(); }
    crate::doc::save::save(ed.doc.as_mut().unwrap()).unwrap();
    let game = crate::ai_game::check(ed.doc.as_ref().unwrap(), &roots, false, true);
    println!("TRAINS game {game:?}");
    assert!(ed.doc.as_ref().unwrap().timetable.lines.iter().filter(|l| l.name == m.line).all(|l| l.tours.len() > 150 && l.tours.iter().all(|t| t.trips.len() == 1)));
    let own = game.lines.iter().find(|l| l.name == m.line).unwrap();
    assert!(own.trips > 150 && own.run == own.trips, "{own:?}");
    // tried in the editor: every car on the rails, one behind the other
    let doc = ed.doc.as_ref().unwrap();
    let here = DVec2::new(40.0, 150.0).extend(0.0);
    let mut r = crate::ai_try::AiTry::start(doc, &roots, here, crate::ai_try::REACH).unwrap();
    r.want = 0;
    while r.loading() { r.tick(0.02, here); std::thread::sleep(std::time::Duration::from_millis(5)); }
    let (mut most, mut far, mut worst) = (0, 0.0f64, 0.0f64);
    let mut first: HashMap<u64, DVec3> = HashMap::new();
    let mut stood: HashMap<u64, (DVec3, f64)> = HashMap::new();
    let (mut gone, mut longest) = (HashSet::new(), 0.0f64);
    for _ in 0..4200 {
        r.tick(0.05, here);
        let v = r.vehicles();
        // (one that has come to its last station stops there and is taken away)
        gone.extend(first.keys().copied().filter(|k| !v.iter().any(|x| x.0 == *k)));
        for c in v.chunks(2) {
            let s = stood.entry(c[0].0).or_insert((c[0].2, 0.0));
            if (s.0 - c[0].2).length() < 0.02 { s.1 += 0.05 } else { *s = (c[0].2, 0.0) }
            longest = longest.max(s.1);
        }
        most = most.max(v.len());
        for c in v.chunks(2) {
            far = far.max((*first.entry(c[0].0).or_insert(c[0].2) - c[0].2).length());
            for x in c {
                if (20.0..280.0).contains(&x.2.y) { worst = worst.max(w.off(x.2.truncate())) }
                assert!(x.1.contains("Toshiba_Sarmiento_TBA"));
            }
            assert!(((c[0].2 - c[1].2).length() - KINDS[0].length).abs() < 1.0, "{c:?}");
            // (the second car turned round: its cab looks back)
            assert!((c[0].3[0] - c[1].3[0]).to_radians().cos() < -0.9, "{c:?}");
        }
    }
    println!("TRAINS cars {most}, the furthest went {far:.0} m, off the rails {worst:.2} m");
    println!("TRAINS {} gone at the end, the longest stood {longest:.0} s", gone.len());
    assert!(most == 4 && far > 90.0 && worst < 0.6);
    assert!(gone.len() >= 2 && longest < 60.0, "{gone:?} {longest}");
    while lines(ed.doc.as_ref().unwrap()).len() == 1 { ed.undo() }
    assert!(ed.doc.as_ref().unwrap().tiles.values().flat_map(|t| &t.tile.objects).all(|o| o.file != STOP));
    let _ = std::fs::remove_dir_all(d);
}

/// On a single track the same train goes and comes back, however often they were asked for;
/// taken away, nothing of them is left.
#[test]
fn one_train_goes_and_comes_back_on_a_single_track() {
    let (mut ed, a, d) = crate::editor::rehearse_tests::troubled("train");
    let roots = a.roots();
    lay(&mut ed, &roots, 1, &[DVec2::new(20.0, 30.0), DVec2::new(20.0, 280.0)]);
    let w = ways(ed.doc.as_ref().unwrap(), &roots).remove(0);
    assert!(w.both && w.back.is_none());
    let was = { let doc = ed.doc.as_ref().unwrap(); (counts(doc), crate::stops::all(doc).len()) };
    let m = put(&mut ed, &roots, Ask { every: 2.0, ..ask(w, 1, 2, Vec::new()) });
    println!("TRAIN {m:?}");
    assert!(m.not.is_none() && m.trains == 1 && m.trips > 100, "{m:?}");
    remove(&mut ed, &m.line);
    let doc = ed.doc.as_ref().unwrap();
    assert_eq!((counts(doc), crate::stops::all(doc).len()), was);
    let _ = std::fs::remove_dir_all(d);
}

/// Two single tracks side by side, one longer than the other and drawn either way: the trains go
/// on one and come back on the other, as far as both go.
#[test]
fn trains_go_and_come_back_on_two_single_tracks() {
    for turned in [false, true] {
        let (mut ed, a, d) = crate::editor::rehearse_tests::troubled(&format!("trainpair{turned}"));
        let roots = a.roots();
        let mut long = vec![DVec2::new(20.0, 15.0), DVec2::new(20.0, 285.0)];
        if turned { long.reverse() }
        lay(&mut ed, &roots, 1, &long);
        lay(&mut ed, &roots, 1, &[DVec2::new(24.2, 30.0), DVec2::new(24.2, 155.0)]);
        let all = ways(ed.doc.as_ref().unwrap(), &roots);
        assert!(all.len() == 2 && all.iter().all(|w| w.back.is_none() && w.both), "{}", all.len());
        // (chosen by a click on the map)
        let mut w = crate::ui_trains::TrainsUi::with(all);
        assert!(w.press(Some(DVec3::new(24.5, 60.0, 0.0))));
        let way = w.now().unwrap().clone();
        let back = way.back.clone().expect("the way back");
        println!("PAIR {:.0} m and {:.0} m", way.length(), length(&back));
        assert!((way.length() - length(&back)).abs() < 8.0 && way.length() < 140.0);
        // (they keep to the left)
        assert!(beside(&way.there, at(&back, 20.0).0.truncate()).2);
        assert!((at(&back, 0.0).0 - at(&way.there, 1e9).0).length() < 8.0);
        let m = put(&mut ed, &roots, ask(way, 1, 2, Vec::new()));
        println!("PAIR {m:?}");
        assert!(m.not.is_none() && m.trips > 150, "{m:?}");
        let _ = std::fs::remove_dir_all(d);
    }
}

/// The trains on their tracks, to look at (`LOOK_OUT=dir`).
#[test]
fn trains_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d) = crate::editor::rehearse_tests::troubled("trainlook");
    let roots = a.roots();
    for (i, x) in [(0, 20.0), (2, 110.0), (4, 185.0), (6, 245.0)] { lay(&mut ed, &roots, i, &[DVec2::new(x, 20.0), DVec2::new(x + 4.0, 150.0), DVec2::new(x + 22.0, 290.0)]); }
    for (x, kinds) in [(20.0, [0, 1]), (110.0, [4, 6]), (185.0, [7, 8]), (245.0, [9, 9])] {
        let w = ways(ed.doc.as_ref().unwrap(), &roots).into_iter().find(|w| w.off(DVec2::new(x, 21.0)) < 5.0).unwrap();
        for (pts, (k, head)) in [w.there.clone(), w.back.clone().unwrap()].iter().zip(kinds.into_iter().zip([215.0, 262.0])) {
            let kind = &KINDS[k];
            let cars = cars_of(std::slice::from_ref(&roots.content), &write(&roots.content, kind, 6).unwrap());
            let mut done = 0.0;
            for ((file, turned), long) in cars.into_iter().zip(kind.lengths(6)) {
                let mid = head - done - long * 0.5;
                done += long;
                let (f, b) = (at(pts, mid + 7.3).0, at(pts, mid - 7.3).0);
                let (p, v) = ((f + b) * 0.5, f - b);
                let key = tile_of(p.truncate());
                let q = p - tile_origin(key).extend(0.0);
                let doc = ed.doc.as_mut().unwrap();
                let id = doc.new_id();
                let rot = [v.x.atan2(v.y).to_degrees() + if turned { 180.0 } else { 0.0 }, 0.0, 0.0];
                if let Some(t) = doc.tiles.get_mut(&key) { t.tile.objects.push(MapObject { file, id, pos: [q.x, q.y, q.z], rot, ..Default::default() }); t.touch_content(); }
            }
        }
    }
    ed.set_tool(crate::editor::Tool::Select);
    ed.select(None);
    for (n, x, y, z, far, yaw, pitch, hour) in [("sarmiento", 32.0, 231.0, 2.2, 15.0, 215.0, 5.0, 12.0), ("sarmiento-lado", 22.0, 165.0, 2.0, 46.0, 62.0, 10.0, 12.0), ("sarmiento-tba", 29.0, 152.0, 2.2, 17.0, 222.0, 6.0, 12.0), ("mitre", 122.0, 231.0, 2.2, 15.0, 215.0, 5.0, 12.0), ("roca", 118.0, 142.0, 2.2, 17.0, 222.0, 6.0, 12.0), ("sanmartin", 197.0, 231.0, 2.2, 15.0, 215.0, 5.0, 12.0), ("sanmartin-a924", 194.0, 152.0, 2.2, 17.0, 222.0, 6.0, 12.0), ("belgrano", 257.0, 231.0, 2.2, 14.0, 215.0, 5.0, 12.0), ("belgrano-lado", 247.0, 185.0, 2.0, 40.0, 62.0, 10.0, 12.0), ("nuevos", 190.0, 200.0, 0.0, 95.0, 200.0, 24.0, 12.0), ("vias", 36.0, 248.0, 0.5, 8.0, 20.0, 24.0, 12.0), ("noche", 32.0, 231.0, 2.2, 15.0, 215.0, 5.0, 18.5), ("arriba", 55.0, 170.0, 0.0, 120.0, 215.0, 28.0, 12.0)] {
        crate::editor::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/tren-{n}.png"), DVec3::new(x, y, z), far, yaw, pitch, hour);
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A diesel's engine goes by its turns and is heard of the locomotive alone; the electric trains
/// keep their own sounds.
#[test]
fn a_diesel_takes_the_sounds_of_a_diesel() {
    let d = std::env::temp_dir().join(format!("oa-diesel-{}", std::process::id()));
    let content = d.join("content");
    let diesel = KINDS.iter().find(|k| k.diesel()).unwrap();
    let text = |f: &str| String::from_utf8_lossy(&std::fs::read(omsi_cfg::resolve_path(&content, f)).unwrap()).to_string();
    write(&content, &KINDS[0], 2).unwrap();
    write(&content, diesel, 3).unwrap();
    let (loco, electric) = (format!("{CARS}\\LSM_SDD7.ovh"), format!("{CARS}\\Toshiba_Sarmiento_TBA.ovh"));
    assert!(text(&loco).contains(train_sound::OWN_DIESEL) && text(&electric).contains(train_sound::OWN));
    // (the engine's files as their author made them, his readme beside them)
    assert!(text(&format!("{CARS}\\sound_rf\\Read_Me.txt")).contains("Ron Furto"));
    assert!(text(&format!("{CARS}\\sound_rf\\toshiba_punta.cfg")).contains("x_RF_U23Bengine6AI.wav") && !text(&format!("{CARS}\\sound_rf\\toshiba_coche.cfg")).contains("RF_"));
    let from = train_sound::tests::sample(&d.join("otra"));
    let sms = from.join("Sound").join("tren.sms");
    let t: Vec<u16> = std::fs::read(&sms).unwrap()[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let t = String::from_utf16(&t).unwrap().replace("Variable1Controlled CurvePoints ( 2 0 0.0 100 1.0 )", "Variable2Controlled CurvePoints ( 3 0 1.0 0.125 1.0 0.143 0.0 )");
    std::fs::write(&sms, [vec![0xFF, 0xFE], t.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat()).unwrap();
    assert!(set_sound(&content, Some(&from)).unwrap() > 0);
    assert!(text(&loco).contains(train_sound::DIESEL) && text(&electric).contains(train_sound::OWN), "{}", text(&loco));
    let (head, rest) = (text(&format!("{CARS}\\sound_diesel\\toshiba_punta.cfg")), text(&format!("{CARS}\\sound_diesel\\toshiba_coche.cfg")));
    assert!(head.contains("motor.wav") && head.contains("12.50") && !rest.contains("motor.wav") && rest.contains("oa_abre"), "{head}");
    // its script runs in the game
    let t = omsi_sim::VehicleType::load_ai(&content, &omsi_cfg::resolve_path(&content, &loco)).unwrap();
    assert!(t.def.is_rail());
    set_sound(&content, None).unwrap();
    assert!(text(&loco).contains(train_sound::OWN_DIESEL));
    let _ = std::fs::remove_dir_all(d);
}
