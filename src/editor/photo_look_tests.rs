//! Pictures of a photo on a building and of junctions of streets with leaves along their kerbs
//! (`LOOK_OUT=dir`, `UI_PHOTO=file`), and how soon a move of the photo is seen.

use super::*;

/// Footways of slabs of several kinds, one after the other along the street.
fn slabs(f: &std::path::Path) {
    image::RgbImage::from_fn(256, 1024, |x, y| {
        let c: [u8; 3] = [[200, 178, 150], [92, 92, 84], [190, 192, 196], [120, 118, 100]][(y / 256) as usize];
        let joint = x % 64 < 3 || y % 64 < 3;
        image::Rgb(c.map(|v| if joint { v / 2 } else { v }))
    }).save(f).unwrap();
}

#[test]
#[ignore]
fn photos_and_junctions_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d) = super::line236_tests::begin("photolook");
    let content = d.join("content");
    let dir = content.join("Splines").join("Prueba");
    std::fs::create_dir_all(dir.join("texture")).unwrap();
    std::fs::rename(crate::junction::tests::leafy(&dir), dir.join("texture").join("calle.png")).unwrap();
    slabs(&dir.join("texture").join("vereda.png"));
    let pnt = |x: f64, z: f64, u: f64, v: f64| format!("[profilepnt]\n{x}\n{z}\n{u}\n{v}\n\n");
    let sli = format!("[texture]\ncalle.png\n\n[texture]\nvereda.png\n\n[profile]\n0\n\n{}{}[profile]\n1\n\n{}{}[profile]\n1\n\n{}{}[path]\n0\n-1.75\n0\n3.2\n1\n\n[path]\n0\n1.75\n0\n3.2\n0\n\n", pnt(-3.5, 0.0, 0.0, 0.14), pnt(3.5, 0.0, 1.0, 0.14), pnt(-6.0, 0.15, 0.0, 0.0625), pnt(-3.5, 0.15, 1.0, 0.0625), pnt(3.5, 0.15, 1.0, 0.0625), pnt(6.0, 0.15, 0.0, 0.0625));
    std::fs::write(dir.join("calle.sli"), sli).unwrap();
    let rel = "Splines\\Prueba\\calle.sli".to_string();
    a.spline_wait(&rel, 5000).unwrap();
    ed.road_type = Some(rel);
    ed.medians.chamfer = 5.0;
    let c = DVec2::new(400.0, 400.0);
    super::line236_tests::draw(&mut ed, &mut a, &[c + DVec2::new(-90.0, -20.0), c + DVec2::new(90.0, 20.0)]);
    super::line236_tests::draw(&mut ed, &mut a, &[c + DVec2::new(-6.0, 80.0), c + DVec2::new(5.0, -80.0)]);
    super::median_tests::settle(&mut ed, &mut a);
    ed.set_tool(Tool::Select);
    ed.select(None);
    super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/cruce.png"), c.extend(0.0), 34.0, 25.0, 38.0, 11.0);

    // a house with a photo on its front, as the photos' mode has it
    let roots = crate::install::Roots { omsi: d.join("omsi"), content: content.clone() };
    let h = crate::zone::look::House { rings: vec![vec![DVec2::ZERO, DVec2::new(12.0, 0.0), DVec2::new(12.0, 10.0), DVec2::new(0.0, 10.0)]], sides: vec![crate::zone::look::Side::Front; 4], kind: crate::zone::look::Kind::Flats, floors: 3, height: 9.0, seed: 5 };
    let house = crate::zone::look::make(&roots, "Line236", &h).unwrap();
    crate::zone::look::write_into(&crate::editable::folder_of(&roots, &house).0.join("texture")).unwrap();
    let at = DVec2::new(700.0, 400.0);
    let k = tile_of(at);
    let doc = ed.doc.as_mut().unwrap();
    let id = doc.new_id();
    let p = at - tile_origin(k);
    doc.tiles.get_mut(&k).unwrap().tile.objects.push(omsi_map::MapObject { file: house.clone(), id, pos: [p.x, p.y, 0.0], ..Default::default() });
    doc.tiles.get_mut(&k).unwrap().touch_content();
    a.object_wait(&house, 10_000).unwrap();
    let sel = Sel::Object(k, id);
    ed.select(Some(sel));
    let mut m = crate::meshedit::Session::open(&roots, &house, sel).unwrap();
    (m.editing, m.photo, m.tex_preview, m.shade) = (true, true, true, 0.0);
    m.place = crate::editable::placement(at.extend(0.0), [0.0; 3]);
    m.choose_facing(at.extend(3.0) + DVec3::new(6.0, -40.0, 0.0));
    assert!(!m.sel.faces.is_empty());
    let img = std::env::var("UI_PHOTO").ok().and_then(|p| crate::facade::read_picture(std::path::Path::new(&p)).ok()).unwrap_or_else(|| image::DynamicImage::new_rgb8(600, 400));
    crate::ui_uv::photo_on(&roots, &mut m, img).unwrap();
    // its panels made one, and the front pulled straight over it
    assert!(m.join_faces().is_none() && m.sel.faces.len() == 1);
    let face = *m.sel.faces.iter().next().unwrap();
    let file = m.tex_dir.join(m.src.model.materials[m.mesh().faces[face].material as usize].texture.clone().unwrap());
    crate::ui_uv::straighten(&roots, &mut m, &file, &[[0.163, 0.08], [0.844, 0.197], [0.844, 0.79], [0.163, 0.894]]).unwrap();
    // (how long a move takes to be seen)
    let t = std::time::Instant::now();
    for _ in 0..10 {
        m.changed();
        m.write_if_due(&roots, true, None).unwrap();
        a.reread_object(&house, None, 5000);
    }
    a.reread_object(&house, Some(&crate::editable::folder_of(&roots, &house).0), 5000);
    println!("a move is written and read again in {:?}", t.elapsed() / 10);
    ed.gizmo_view = Some(crate::gizmo::View { cam: crate::camera::Camera::default(), w: 1280.0, h: 720.0, pointer: DVec2::ZERO });
    let mut cam = crate::camera::Camera::default();
    (cam.fov_y, cam.yaw, cam.pitch) = (50f32.to_radians(), -25.0, 10.0);
    cam.jump_to(at.extend(4.0) + DVec3::new(6.0, 0.0, 0.0), 26.0);
    cam.snap();
    ed.gizmo_view.as_mut().unwrap().cam = cam;
    ed.mesh = Some(m);
    super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/edificio.png"), at.extend(4.0) + DVec3::new(6.0, 0.0, 0.0), 26.0, -25.0, 10.0, 11.0);
    let _ = std::fs::remove_dir_all(d);
}
