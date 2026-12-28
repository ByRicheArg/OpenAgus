use super::*;
use crate::install::Roots;
use glam::DVec2;

/// A made house of three storeys, its session as the photos' mode opens it.
fn house(tag: &str) -> (Session, Roots, PathBuf) {
    let dir = std::env::temp_dir().join(format!("oa-uv-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let roots = Roots { omsi: dir.join("omsi"), content: dir.join("content") };
    let rel = "Sceneryobjects\\openMapper\\Buildings\\Mapa\\Bcasa.sco";
    let h = crate::zone::look::House { rings: vec![vec![DVec2::ZERO, DVec2::new(11.0, 0.0), DVec2::new(11.0, 14.0), DVec2::new(0.0, 14.0)]], sides: vec![crate::zone::look::Side::Front; 4], kind: crate::zone::look::Kind::Flats, floors: 3, height: 9.0, seed: 5 };
    let src = crate::zone::look::source("casa", &h);
    crate::editable::save(&roots, rel, &src).unwrap();
    let to = crate::editable::folder_of(&roots, rel).0.join("texture");
    std::fs::create_dir_all(&to).unwrap();
    crate::zone::look::write_into(&to).unwrap();
    let mut m = Session::open(&roots, rel, crate::doc::Sel::Object((0, 0), 1)).unwrap();
    (m.editing, m.photo) = (true, true);
    m.choose_facing(glam::DVec3::new(5.0, -30.0, 4.0));
    (m, roots, dir)
}

fn photo() -> image::DynamicImage {
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(900, 600, |x, y| image::Rgba([(x / 4) as u8, (y / 3) as u8, if (x / 50 + y / 50) % 2 == 0 { 200 } else { 60 }, 255])))
}

/// The wall seen is the one chosen first, whole; a photo goes on it as it stands there.
#[test]
fn a_photo_lies_on_the_wall_that_is_seen_unstretched() {
    let (mut m, roots, dir) = house("photo");
    let faces = m.sel.faces.clone();
    assert!(faces.len() > 3 && faces.iter().all(|f| m.mesh().face_normal(*f).y < -0.99), "{}", faces.len());
    photo_on(&roots, &mut m, photo()).unwrap();
    let mats: BTreeSet<u32> = faces.iter().map(|f| m.mesh().faces[*f].material).collect();
    assert_eq!(mats.len(), 1);
    let name = m.src.model.materials[*mats.iter().next().unwrap() as usize].texture.clone().unwrap();
    assert_eq!(shape_of(&name), Some(1.5));
    assert!(m.tex_dir.join(&name).is_file() && photo_of(&m.tex_dir, &name).is_some());
    assert_eq!(crate::models::picture(None, Some(&m.tex_dir.join(&name))).unwrap().dimensions(), (1024, 1024));
    // (a metre right is as long on the photo as a metre up)
    for f in &faces {
        let f = &m.mesh().faces[*f];
        for i in 0..f.verts.len() {
            let j = (i + 1) % f.verts.len();
            let real = m.mesh().positions[f.verts[i] as usize].distance(m.mesh().positions[f.verts[j] as usize]);
            let seen = ((f.uvs[i] - f.uvs[j]) * GVec2::new(900.0, 600.0)).length();
            let first = &m.mesh().faces[*faces.iter().next().unwrap()];
            let k = ((first.uvs[0] - first.uvs[1]) * GVec2::new(900.0, 600.0)).length() / m.mesh().positions[first.verts[0] as usize].distance(m.mesh().positions[first.verts[1] as usize]);
            assert!((seen / real - k).abs() < 0.02 * k, "{seen} {real} {k}");
        }
    }
    // the shape is as it was, and one undo takes it all back
    let shape = m.mesh().positions.clone();
    m.undo();
    assert!(m.mesh().positions == shape && !faces.iter().any(|f| mats.contains(&m.mesh().faces[*f].material)));
    m.redo();
    // pulled straight between four points: over the whole of them
    let file = m.tex_dir.join(&name);
    straighten(&roots, &mut m, &file, &[[0.1, 0.2], [0.8, 0.1], [0.85, 0.9], [0.12, 0.8]]).unwrap();
    let b = bounds(faces.iter().flat_map(|f| m.mesh().faces[*f].uvs.clone()));
    // (the photo's foot at the street: what is sunk into the ground goes on below it)
    let foot = faces.iter().flat_map(|f| { let f = &m.mesh().faces[*f]; f.verts.iter().zip(&f.uvs).map(|(v, uv)| (m.mesh().positions[*v as usize].z, uv.y)).collect::<Vec<_>>() }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let top = faces.iter().flat_map(|f| m.mesh().faces[*f].verts.iter().map(|v| m.mesh().positions[*v as usize].z)).fold(f32::MIN, f32::max);
    assert!(b.0.max_element() < 0.002 && b.1.x > 0.998, "{b:?}");
    assert!(foot.0 < -1.0 && (foot.1 - (1.0 - foot.0 / top)).abs() < 0.01, "{foot:?} {top}");
    // the storeys joined: four corners, over the photo as they were
    assert!(m.join_faces().is_none());
    assert_eq!(m.sel.faces.len(), 1);
    let f = &m.mesh().faces[*m.sel.faces.iter().next().unwrap()];
    assert_eq!(f.verts.len(), 4);
    let c = bounds(f.uvs.iter().copied());
    assert!(c.0.distance(b.0) < 1e-3 && c.1.distance(b.1) < 1e-3, "{c:?}");
    // written, and what the game reads has the photo
    let t = std::time::Instant::now();
    assert!(m.write_if_due(&roots, true, None).unwrap());
    println!("written in {:?}", t.elapsed());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn moves_are_as_blenders() {
    let b = (GVec2::new(0.2, 0.2), GVec2::new(0.6, 0.4));
    let to = |m: Affine2, p: (f32, f32)| m.transform_point2(GVec2::new(p.0, p.1));
    let near = |a: GVec2, b: (f32, f32)| assert!(a.distance(GVec2::new(b.0, b.1)) < 1e-5, "{a:?} {b:?}");
    let d = GVec2::new(0.1, -0.05);
    near(to(moved(Move::Shift, b, 1.0, d, 1.0, 0.0, None, false), (0.2, 0.2)), (0.3, 0.15));
    near(to(moved(Move::Shift, b, 1.0, d, 1.0, 0.0, Some(0), false), (0.2, 0.2)), (0.3, 0.2));
    near(to(moved(Move::Size, b, 1.0, d, 2.0, 0.0, None, false), (0.6, 0.4)), (0.8, 0.5));
    near(to(moved(Move::Size, b, 1.0, d, 2.0, 0.0, Some(1), false), (0.6, 0.4)), (0.6, 0.5));
    // (a quarter turn on a picture twice as wide as high: what is seen keeps its shape)
    near(to(moved(Move::Turn, b, 2.0, d, 1.0, std::f32::consts::FRAC_PI_2, None, false), (0.6, 0.3)), (0.4, 0.7));
    near(to(moved(Move::Box([false, true, false, false]), b, 1.0, d, 1.0, 0.0, None, false), (0.6, 0.3)), (0.7, 0.3));
    near(to(moved(Move::Box([true, false, true, false]), b, 1.0, d, 1.0, 0.0, None, false), (0.6, 0.4)), (0.6, 0.4));
    let k = moved(Move::Box([false, true, false, true]), b, 1.0, GVec2::new(0.4, 0.0), 1.0, 0.0, None, true);
    near(to(k, (0.6, 0.4)), (1.0, 0.6));
}

/// The window drawn and worked with the mouse and keys. `UI_OUT=dir` keeps its pictures (and
/// `UI_PHOTO=file` is the photo).
#[test]
fn the_faces_are_moved_over_the_picture() {
    let (mut m, roots, dir) = house("window");
    let img = std::env::var("UI_PHOTO").ok().and_then(|p| facade::read_picture(Path::new(&p)).ok()).unwrap_or_else(photo);
    if std::env::var("UI_OUT").is_ok() { crate::i18n::set(crate::i18n::from_code("es")) }
    let ctx = egui::Context::default();
    ctx.set_fonts(icons::fonts());
    crate::ui::style(&ctx);
    let mut st = UvEditor::default();
    let mut shot = crate::ui_shot::Shot::default();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 760.0));
    let mut t = 0.0;
    let mut frame = |st: &mut UvEditor, m: &mut Session, events: Vec<egui::Event>, name: &str| {
        t += 0.05;
        let mut asks = Asks::default();
        let o = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, time: Some(t), ..Default::default() }, |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| contents(ui, st, m, Some(&roots), &mut asks));
        });
        let out = std::env::var("UI_OUT").ok().filter(|_| !name.is_empty());
        if let Some(p) = shot.frame(&ctx, o, out.is_some().then_some((900, 760))) { p.save(format!("{}/{name}.png", out.unwrap())).unwrap() }
        assert!(asks.error.is_none(), "{:?}", asks.error);
    };
    let mv = |x: f32, y: f32| egui::Event::PointerMoved(Pos2::new(x, y));
    let button = |x: f32, y: f32, pressed: bool| egui::Event::PointerButton { pos: Pos2::new(x, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for n in ["", "", "atlas"] { frame(&mut st, &mut m, vec![], n) }
    photo_on(&roots, &mut m, img).unwrap();
    st.see = true;
    for n in ["", "", "foto"] { frame(&mut st, &mut m, vec![], n) }
    let place = |m: &Session| bounds(m.sel.faces.iter().flat_map(|f| m.mesh().faces[*f].uvs.clone()));
    let was = place(&m);
    // dragged from its middle: all of it moves, and an undo brings it back
    let (cx, cy) = (450.0, 420.0);
    frame(&mut st, &mut m, vec![mv(cx, cy)], "");
    frame(&mut st, &mut m, vec![button(cx, cy, true)], "");
    for i in 1..=6 { frame(&mut st, &mut m, vec![mv(cx + 8.0 * i as f32, cy)], "") }
    frame(&mut st, &mut m, vec![button(cx + 48.0, cy, false)], "");
    frame(&mut st, &mut m, vec![], "");
    let now = place(&m);
    assert!(now.0.x > was.0.x + 0.03 && (now.0.y - was.0.y).abs() < 1e-4 && ((now.1 - now.0) - (was.1 - was.0)).length() < 1e-4, "{was:?} {now:?}");
    assert!(st.grab.is_none() && !m.live);
    m.undo();
    assert!(place(&m).0.distance(was.0) < 1e-5);
    // S and the mouse out: larger; X: across only; a click leaves it
    frame(&mut st, &mut m, vec![mv(cx + 60.0, cy + 10.0)], "");
    assert!(st.over && st.key(KeyCode::KeyS, (false, false), &mut m) && st.holds());
    assert!(st.key(KeyCode::KeyX, (false, false), &mut m));
    frame(&mut st, &mut m, vec![mv(cx + 90.0, cy + 15.0)], "");
    frame(&mut st, &mut m, vec![mv(cx + 90.0, cy + 15.0)], "");
    let big = place(&m);
    assert!(big.1.x - big.0.x > (was.1.x - was.0.x) * 1.3 && (big.1.y - big.0.y - (was.1.y - was.0.y)).abs() < 1e-4, "{big:?}");
    frame(&mut st, &mut m, vec![button(cx + 90.0, cy + 15.0, true)], "");
    frame(&mut st, &mut m, vec![button(cx + 90.0, cy + 15.0, false)], "");
    assert!(!st.holds() && place(&m).0.distance(big.0) < 1e-5);
    // G and Esc: as it was, with no step left behind
    m.undo();
    let steps = m.can_undo();
    frame(&mut st, &mut m, vec![mv(cx, cy)], "");
    assert!(st.key(KeyCode::KeyG, (false, false), &mut m));
    frame(&mut st, &mut m, vec![mv(cx + 70.0, cy + 40.0)], "");
    assert!(place(&m).0.distance(was.0) > 0.02);
    assert!(st.key(KeyCode::Escape, (false, false), &mut m));
    assert!(place(&m).0.distance(was.0) < 1e-5 && m.can_undo() == steps);
    // a corner on its own (those on top of it with it), and a key that would change the mesh does not
    st.points = true;
    let n = m.mesh().faces.len();
    assert!(st.key(KeyCode::KeyX, (false, false), &mut m) && st.key(KeyCode::Delete, (false, false), &mut m) && m.mesh().faces.len() == n);
    st.sel.clear();
    for n in ["", "puntos"] { frame(&mut st, &mut m, vec![], n) }
    st.points = false;
    st.straight = Some(Straight { pts: [[0.163, 0.08], [0.844, 0.197], [0.844, 0.79], [0.163, 0.894]] });
    (st.zoom, st.pan) = (1.0, Vec2::ZERO);
    for n in ["", "", "enderezar"] { frame(&mut st, &mut m, vec![], n) }
    let _ = std::fs::remove_dir_all(dir);
}
