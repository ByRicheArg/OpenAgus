use std::collections::BTreeMap;

use draco_core::{DataType, EncoderOptions, FaceIndex, GeometryAttributeType, MeshEncoder, PointAttribute, PointIndex};
use serde_json::json;

use super::*;

const LAT: f64 = -34.6495;
const LON: f64 = -58.6197;
/// How high the made-up place lies over the ellipsoid.
const HIGH: f64 = 41.7;

fn geo() -> Georef {
    Georef::Local { at: DVec2::new(150.0, 150.0), lat: LAT, lon: LON, rot: 0.0 }
}

/// Where a place of the map (height from its ground) is on the Earth.
fn on(p: DVec3) -> DVec3 {
    let (la, lo) = geo().lat_lon(p.truncate());
    ecef(la, lo, p.z + HIGH)
}

/// A tile of these triangles (map places) as Google's are: packed by Draco, its picture a JPEG,
/// standing by its node's matrix, Y up.
fn tile(at: &[DVec3], uv: &[[f32; 2]], tris: &[[u32; 3]], picture: image::RgbImage) -> Vec<u8> {
    let back = DMat4::from_cols(glam::DVec4::X, glam::DVec4::Z, -glam::DVec4::Y, glam::DVec4::W).inverse();
    let c = on(at.iter().sum::<DVec3>() / at.len() as f64);
    let local: Vec<f32> = at.iter().flat_map(|p| back.transform_vector3(on(*p) - c).as_vec3().to_array()).collect();
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let mut mesh = draco_core::Mesh::new();
    let mut put = |kind, wide: u8, v: &[f32]| mesh.add_attribute(PointAttribute::from_packed_bytes(kind, wide, DataType::Float32, false, at.len(), bytes(v)).unwrap());
    let (a, b) = (put(GeometryAttributeType::Position, 3, &local), put(GeometryAttributeType::TexCoord, 2, &uv.concat()));
    let ids = (mesh.attribute(a).unique_id(), mesh.attribute(b).unique_id());
    mesh.set_num_faces(tris.len());
    for (i, t) in tris.iter().enumerate() { mesh.set_face(FaceIndex(i as u32), t.map(PointIndex)); }
    let mut o = EncoderOptions::new();
    o.set_compression_level(7);
    let packed = MeshEncoder::encode_to_vec(mesh, &o).unwrap();
    let mut jpg = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
    let jpg = jpg.into_inner();
    let mut bin = packed.clone();
    while bin.len() % 4 != 0 { bin.push(0) }
    let from = bin.len();
    bin.extend(&jpg);
    while bin.len() % 4 != 0 { bin.push(0) }
    let t = back.transform_vector3(c);
    let j = json!({
        "asset": { "version": "2.0", "generator": "draco_decoder", "copyright": "Airbus;Data SIO" }, "scene": 0, "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "matrix": [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, t.x, t.y, t.z, 1] }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0, "extensions": { "KHR_draco_mesh_compression": { "bufferView": 0, "attributes": { "POSITION": ids.0, "TEXCOORD_0": ids.1 } } } }] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }, "extensions": { "KHR_materials_unlit": {} } }],
        "textures": [{ "source": 0 }], "images": [{ "bufferView": 1, "mimeType": "image/jpeg" }],
        "bufferViews": [{ "buffer": 0, "byteLength": packed.len() }, { "buffer": 0, "byteOffset": from, "byteLength": jpg.len() }], "buffers": [{ "byteLength": bin.len() }],
    }).to_string();
    let mut j = j.into_bytes();
    while j.len() % 4 != 0 { j.push(b' ') }
    let mut out = b"glTF".to_vec();
    for v in [2u32, (12 + 8 + j.len() + 8 + bin.len()) as u32, j.len() as u32] { out.extend(v.to_le_bytes()) }
    out.extend(b"JSON");
    out.extend(&j);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(&bin);
    out
}

/// A block of the place: ground and houses on it.
fn block(lo: DVec2, side: f64, houses: u32, tint: [u8; 3]) -> Vec<u8> {
    let (mut at, mut uv, mut tris) = (Vec::new(), Vec::new(), Vec::new());
    // (the picture: the left half the ground, the right half a wall with windows)
    let mut quad = |c: [DVec3; 4], u: [f32; 4]| {
        let n = at.len() as u32;
        at.extend(c);
        uv.extend([[u[0], u[1]], [u[2], u[1]], [u[2], u[3]], [u[0], u[3]]]);
        tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
    };
    let n = 24;
    let p = |x: f64, y: f64, z: f64| (lo + DVec2::new(x, y)).extend(z);
    for i in 0..n {
        for j in 0..n {
            let (a, b, w) = (i as f64 * side / n as f64, j as f64 * side / n as f64, side / n as f64);
            let z = |x: f64, y: f64| 0.15 * (x * 0.21).sin() * (y * 0.17).cos();
            quad([p(a, b, z(a, b)), p(a + w, b, z(a + w, b)), p(a + w, b + w, z(a + w, b + w)), p(a, b + w, z(a, b + w))], [0.02, 0.02, 0.45, 0.98]);
        }
    }
    for h in 0..houses {
        let (x, y) = (14.0 + (h % 5) as f64 * 27.0, 14.0 + (h / 5) as f64 * 30.0);
        let (w, d, z) = (16.0, 18.0, 6.0 + (h * 7 % 5) as f64 * 5.0);
        if x + w > side || y + d > side { continue }
        let c = [(x, y), (x + w, y), (x + w, y + d), (x, y + d)];
        for k in 0..4 { let (a, b) = (c[k], c[(k + 1) % 4]); quad([p(a.0, a.1, -0.5), p(b.0, b.1, -0.5), p(b.0, b.1, z), p(a.0, a.1, z)], [0.55, 0.98, 0.98, 0.02]) }
        quad([p(x, y, z), p(x + w, y, z), p(x + w, y + d, z), p(x, y + d, z)], [0.05, 0.05, 0.3, 0.3]);
    }
    let pic = image::RgbImage::from_fn(256, 128, |x, y| {
        let k = if x < 128 { [118, 120, 112] } else if (x / 12) % 2 == 0 && (y / 14) % 2 == 0 { [52, 60, 74] } else { [tint[0], tint[1], tint[2]] };
        image::Rgb(k.map(|c: u8| c.saturating_add(((x * 7 + y * 13) % 11) as u8)))
    });
    tile(&at, &uv, &tris, pic)
}

/// A server with a made-up place as Google's: a list, in it another, a coarse tile and four fine
/// ones in its place.
fn server() -> (Fetch, Arc<Mutex<Vec<String>>>) {
    let hull = |c: DVec3, r: f64| json!({ "box": [c.x, c.y, c.z, r, 0, 0, 0, r, 0, 0, 0, r] });
    let mid = on(DVec3::new(150.0, 150.0, 0.0));
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let quads: Vec<Value> = (0..4).map(|q| {
        let lo = DVec2::new((q % 2) as f64 * 150.0, (q / 2) as f64 * 150.0);
        files.insert(format!("/v1/3dtiles/datasets/CgA/files/q{q}.glb"), block(lo, 150.0, 25, [[176, 120, 96], [200, 190, 170], [150, 160, 150], [188, 170, 120]][q]));
        json!({ "boundingVolume": hull(on((lo + 75.0).extend(10.0)), 110.0), "geometricError": 1.5, "content": { "uri": format!("/v1/3dtiles/datasets/CgA/files/q{q}.glb") } })
    }).collect();
    files.insert("/v1/3dtiles/datasets/CgA/files/coarse.glb".into(), block(DVec2::ZERO, 300.0, 0, [0, 0, 0]));
    files.insert("/v1/3dtiles/root.json".into(), json!({ "asset": { "version": "1.0" }, "geometricError": 1e100, "root": { "boundingVolume": { "box": [0, 0, 0, 7972671, 0, 0, 0, 7972671, 0, 0, 0, 7945940] }, "geometricError": 1e100, "refine": "REPLACE", "children": [
        { "boundingVolume": hull(mid, 4000.0), "geometricError": 5000, "content": { "uri": "/v1/3dtiles/datasets/CgA/files/a.json?session=S1" } },
        { "boundingVolume": hull(-mid, 4000.0), "geometricError": 5000, "content": { "uri": "/v1/3dtiles/datasets/CgA/files/far.json?session=S1" } },
    ] } }).to_string().into_bytes());
    files.insert("/v1/3dtiles/datasets/CgA/files/a.json".into(), json!({ "asset": { "version": "1.0" }, "root": { "boundingVolume": hull(mid, 300.0), "geometricError": 40, "content": { "uri": "/v1/3dtiles/datasets/CgA/files/coarse.glb" }, "children": quads } }).to_string().into_bytes());
    let asked: Arc<Mutex<Vec<String>>> = Default::default();
    let log = asked.clone();
    (Arc::new(move |url| {
        log.lock().unwrap().push(url.to_string());
        if url.starts_with("https://api.cesium.com/") { return if url.ends_with("access_token=good") { Ok(br#"{"type":"3DTILES","options":{"url":"https://tile.googleapis.com/v1/3dtiles/root.json?key=G1"}}"#.to_vec()) } else { Err("401 Invalid access token".into()) } }
        let path = url.strip_prefix(HOST).unwrap().split('?').next().unwrap();
        if param(url, "key").as_deref() != Some("G1") || !path.ends_with("root.json") && param(url, "session").as_deref() != Some("S1") { return Err("403 no".into()) }
        files.get(path).cloned().ok_or_else(|| "404".to_string())
    }), asked)
}

fn camera(at: DVec3, far: f64, yaw: f64, pitch: f64) -> Camera {
    let mut c = Camera::default();
    (c.yaw, c.pitch) = (yaw, pitch);
    c.jump_to(at, far);
    c.snap();
    c
}

/// There and back.
#[test]
fn places_on_the_earth() {
    for (la, lo, h) in [(LAT, LON, 41.0), (0.0, 0.0, 0.0), (51.5, -0.1, 800.0), (-89.9, 120.0, 10.0), (64.1, -21.9, -20.0)] {
        let (a, b, c) = geodetic(ecef(la, lo, h));
        assert!((a - la).abs() < 1e-9 && (b - lo).abs() < 1e-9 && (c - h).abs() < 1e-3, "{la} {lo} {h}: {a} {b} {c}");
    }
    assert!((ecef(0.0, 0.0, 0.0) - DVec3::X * A).length() < 1e-6);
}

/// The tiles come as the camera needs them, the fine ones in place of the coarse; they lie where
/// they belong, their ground on the map's; what is behind the Earth is never asked for; nothing
/// of it is on the disk.
#[test]
fn the_place_comes_as_the_camera_goes() {
    let (fetch, asked) = server();
    let mut c = City::with(Key::Ion("good".into()), geo(), fetch.clone());
    let cam = camera(DVec3::new(150.0, 150.0, 0.0), 260.0, 20.0, 45.0);
    let look = Look::default();
    let ground = |_: DVec2| Some(0.0);
    let (mut mesh, mut seen_coarse) = (BTreeMap::new(), false);
    for _ in 0..2000 {
        c.tick(&cam, (1280.0, 720.0), &look, &ground);
        for (i, m) in std::mem::take(&mut c.fresh) { mesh.insert(i, m); c.taken.push(i) }
        if c.draws.len() == 1 { seen_coarse = true }
        if c.draws.len() == 4 && c.base.is_some() { break }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert_eq!(c.error, None);
    assert!(c.draws.len() == 4, "{:?} {:?}", c.draws, asked.lock().unwrap());
    let _ = seen_coarse;
    // (where they lie: the ground about 0, the highest roof 26 m up)
    let base = c.base.unwrap();
    assert!((base - HIGH).abs() < 0.2, "{base}");
    let all: Vec<DVec3> = c.draws.iter().flat_map(|i| { let m = &mesh[i]; m.parts.iter().flat_map(move |p| p.0.iter().map(move |v| m.at + DVec3::new(v[0] as f64, v[1] as f64, v[2] as f64))) }).collect();
    let (lo, hi) = all.iter().fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    assert!((lo.truncate()).length() < 0.2 && (hi.truncate() - 300.0).length() < 0.2 && (hi.z - HIGH - 26.0).abs() < 0.1 && (lo.z - HIGH + 0.5).abs() < 0.1, "{lo} {hi}");
    assert!((c.raise(&look) + base - look.lift).abs() < 1e-9);
    assert_eq!(c.credits(), "Google Maps · Cesium ion · Airbus; Data SIO");
    let a = asked.lock().unwrap().clone();
    assert!(!a.iter().any(|u| u.contains("far.json")), "{a:?}");
    assert_eq!(a.iter().filter(|u| u.contains("root.json")).count(), 1, "one session");
    // a map whose ground rises along it: laid anew where one goes on
    let slope = |p: DVec2| Some(p.x * 0.02);
    for x in [150.0, 280.0, 560.0] {
        let cam = camera(DVec3::new(x, 150.0, 0.0), 260.0, 20.0, 45.0);
        for _ in 0..40 { c.tick(&cam, (1280.0, 720.0), &look, &slope); for (i, _) in std::mem::take(&mut c.fresh) { c.taken.push(i) } std::thread::sleep(std::time::Duration::from_millis(1)); }
        println!("LEVEL {x} {:?}", c.base);
    }
    assert!((c.base.unwrap() - base).abs() > 1.0, "{:?}", c.base);
    // from far off the coarse one is enough
    let n = a.len();
    let far = camera(DVec3::new(150.0, 150.0, 0.0), 9000.0, 20.0, 60.0);
    for _ in 0..60 { c.tick(&far, (1280.0, 720.0), &look, &ground); for (i, _) in std::mem::take(&mut c.fresh) { c.taken.push(i) } std::thread::sleep(std::time::Duration::from_millis(2)); }
    assert!(c.draws.len() == 1 && asked.lock().unwrap().len() <= n + 1, "{:?}", c.draws);
    // elsewhere there is nothing to see
    let away = camera(DVec3::new(9000.0, 150.0, 0.0), 200.0, 20.0, 45.0);
    c.tick(&away, (1280.0, 720.0), &look, &ground);
    assert!(c.draws.is_empty());
    // a key that is none says so
    let mut c = City::with(Key::Ion("bad".into()), geo(), fetch);
    for _ in 0..200 { c.tick(&cam, (1280.0, 720.0), &look, &ground); if c.error.is_some() { break } std::thread::sleep(std::time::Duration::from_millis(3)); }
    assert!(c.error.as_deref().is_some_and(|e| e.contains("401")), "{:?}", c.error);
}

/// Drawn with the map's streets on it (`LOOK_OUT=dir` to look at it).
#[test]
fn the_place_is_drawn_with_the_map() {
    use crate::gpu::Gpu;
    use crate::render::{quality::Quality, Renderer};
    let (mut ed, mut a, d, _, _) = crate::editor::lane_tests::streets("city", &[(true, [(5.0, 150.0), (295.0, 150.0)]), (false, [(150.0, 5.0), (150.0, 295.0)])]);
    for _ in 0..4 { a.poll(); ed.tick(&mut a, 0.0, false) }
    let (w, h) = (1280u32, 720u32);
    let gpu = Gpu::headless(w, h, 1).unwrap();
    let mut r = Renderer::new(&gpu, Quality::High);
    r.roots = vec![d.join("content"), d.join("omsi")];
    r.daytime = Some(crate::render::daylight::at_map(12.0, &ed.doc.as_ref().unwrap().traffic.timezone));
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: gpu.scene_format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
    let view = target.create_view(&Default::default());
    let cam = camera(DVec3::new(150.0, 140.0, 0.0), 190.0, 25.0, 32.0);
    let mut c = City::with(Key::Google("G1".into()), geo(), server().0);
    let mut shots = Vec::new();
    for (name, look) in [("sin", None), ("con", Some(Look::default())), ("medio", Some(Look { solid: 0.5, ..Default::default() })), ("pasto", Some(Look { bare: false, ..Default::default() }))] {
        let mut good = 0;
        for _ in 0..800 {
            a.poll();
            let mut x = ed.extras(&cam, &mut a);
            x.grid = false;
            r.sync(&gpu, ed.doc.as_ref().unwrap(), &mut a, &x, &cam);
            match &look {
                Some(l) => { c.tick(&cam, (w as f32, h as f32), l, &|_| Some(0.0)); r.city.sync(&gpu, Some((&mut c, l)), cam.origin()) }
                None => r.city.sync(&gpu, None, cam.origin()),
            }
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            r.draw(&gpu, &mut enc, &view, &cam, &x, [0.0, 0.0, w as f32, h as f32]);
            gpu.queue.submit([enc.finish()]);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            good = if r.settled(&a) && (look.is_none() || c.draws.len() == 4 && c.base.is_some()) { good + 1 } else { 0 };
            if good >= 4 { break }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert!(good >= 4, "{name}: {:?} {:?}", c.draws, c.error);
        let img = crate::app::read_frame(&gpu, &target).unwrap();
        if let Ok(out) = std::env::var("LOOK_OUT") { img.save(format!("{out}/3d-{name}.png")).unwrap(); }
        shots.push(img);
    }
    let differ = |a: &image::RgbaImage, b: &image::RgbaImage| a.pixels().zip(b.pixels()).filter(|(a, b)| (0..3).any(|i| a.0[i].abs_diff(b.0[i]) > 12)).count() as f64 / (w * h) as f64;
    println!("CITY {:.2} {:.2} {:.2}", differ(&shots[0], &shots[1]), differ(&shots[0], &shots[2]), differ(&shots[1], &shots[3]));
    assert!(differ(&shots[0], &shots[1]) > 0.2, "the houses are seen");
    assert!(differ(&shots[1], &shots[2]) > 0.2, "half of it is seen through");
    assert!(differ(&shots[1], &shots[3]) > 0.2, "its own ground is seen");
    let _ = std::fs::remove_dir_all(d);
}
