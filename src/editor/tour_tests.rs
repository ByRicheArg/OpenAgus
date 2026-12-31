//! Every lane of a map driven along as a bus's wheels would, on the ground openOMSI gives them:
//! the splines' own meshes and the first mesh of each object that says `[surface]`. Where there
//! is nothing under a wheel, or it meets a step, is told. `TOUR=1` drives over every map that is
//! drawn to look at.

use super::*;

/// What went wrong at a place: nothing under the wheel, or a step (how high).
#[derive(Debug, Clone)]
pub(super) struct Bad {
    pub at: DVec2,
    pub fall: bool,
    pub by: f64,
    /// Under the middle of the way, not only an outer wheel.
    pub middle: bool,
    pub on: String,
}

pub(super) fn drive(ed: &Editor, a: &mut Assets, content: &std::path::Path) -> (f64, Vec<Bad>) {
    drive_by(ed, a, content, 0.09)
}

/// The same, a step being what is higher than `step` (m).
pub(super) fn drive_by(ed: &Editor, a: &mut Assets, content: &std::path::Path, step: f64) -> (f64, Vec<Bad>) {
    let doc = ed.doc.as_ref().unwrap();
    let size = tile_size();
    // one ground for the whole map, tile by tile as the game has it
    let mut ground: std::collections::HashMap<TileKey, omsi_geometry::TileSurface> = doc.tiles.keys().map(|k| (*k, omsi_geometry::TileSurface::new(16))).collect();
    let mut ways: Vec<(Vec<DVec3>, String)> = Vec::new();
    let mut lay = |mesh: &omsi_geometry::MeshData, m: &glam::Mat4, at: DVec3, k: TileKey| {
        for x in k.0 - 1..=k.0 + 1 {
            for y in k.1 - 1..=k.1 + 1 {
                if let Some(s) = ground.get_mut(&(x, y)) { s.add_drive_mesh(mesh, m, at, x, y) }
            }
        }
    };
    for (k, t) in &doc.tiles {
        for s in &t.tile.splines {
            let Some(model) = a.spline_wait(&s.file, 5000) else { continue };
            let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(*k));
            if !model.def.only_editor {
                let mesh = omsi_geometry::build_spline_mesh(&model.def, &c, s.mirror, tile_origin(*k).extend(0.0));
                lay(&mesh, &glam::Mat4::IDENTITY, tile_origin(*k).extend(0.0), *k);
            }
            for p in model.def.paths.iter().filter(|p| p.kind == 0) {
                let x = p.start[0] as f64 * if s.mirror { -1.0 } else { 1.0 };
                let n = (s.length / 0.25).ceil().max(1.0) as usize;
                ways.push(((0..=n).map(|i| c.offset_point(s.length * i as f64 / n as f64, x, p.start[2] as f64)).collect(), s.file.clone()));
            }
        }
        for o in &t.tile.objects {
            let sco = omsi_cfg::resolve_path(content, &o.file);
            let Ok(def) = omsi_scenery::SceneryObject::load(&sco) else { continue };
            let at = doc.object_world(*k, o, def.abs_height);
            let text = omsi_cfg::decode_text(&std::fs::read(&sco).unwrap()).to_string();
            if def.surface && !def.only_editor {
                let first = text.lines().skip_while(|l| l.trim() != "[mesh]").nth(1).map(|l| l.trim().to_string());
                if let Some(m) = first.and_then(|f| omsi_o3d::load_mesh(&sco.with_file_name("model").join(f)).ok()) {
                    lay(&omsi_geometry::mesh_from_o3d(&m), &object_matrix(DVec3::ZERO, o.rot), at, *k);
                }
            }
            for b in text.split("[path]").skip(1) {
                let v: Vec<f64> = b.lines().skip(1).take(12).filter_map(|l| l.trim().parse().ok()).collect();
                if v.len() < 12 || v[8] != 0.0 { continue }
                let s = crate::roads::Seg { start: DVec2::new(v[0], v[1]), heading: v[3], radius: v[4], length: v[5] };
                let n = (s.length / 0.25).ceil().max(1.0) as usize;
                let g = v[6] / if v[6].abs() > 1.0 { 100.0 } else { 1.0 };
                ways.push(((0..=n).map(|i| { let q = s.length * i as f64 / n as f64; (at.truncate() + roads::turn_cw(s.point(q), o.rot[0])).extend(at.z + v[2] + g * q) }).collect(), o.file.clone()));
            }
        }
    }
    ground.values_mut().for_each(|s| s.finish());
    let probe = |p: DVec2, top: f64| -> Option<f64> {
        // (on the very line between two tiles neither has the point)
        let p = p + DVec2::splat(0.0013);
        let k = tile_of(p);
        let o = tile_origin(k);
        ground.get(&k)?.drive.probe((p.x - o.x) as f32, (p.y - o.y) as f32, top as f32).below.map(|z| z as f64)
    };
    let mut bad: Vec<Bad> = Vec::new();
    let mut far = 0.0;
    for (w, on) in &ways {
        far += w.windows(2).map(|q| (q[1] - q[0]).length()).sum::<f64>();
        for x in [-0.9, 0.0, 0.9] {
            let mut last: Option<f64> = None;
            for i in 0..w.len() {
                let d = (w[(i + 1).min(w.len() - 1)] - w[i.saturating_sub(1)]).truncate().normalize_or_zero();
                let p = w[i].truncate() + DVec2::new(d.y, -d.x) * x;
                if !doc.tiles.contains_key(&tile_of(p)) { continue }
                let z = probe(p, w[i].z + 0.7).filter(|z| *z > w[i].z - 0.35);
                match (z, last) {
                    (None, _) => bad.push(Bad { at: p, fall: true, by: probe(p, w[i].z + 8.0).map_or(-99.0, |z| z - w[i].z), middle: x == 0.0, on: on.clone() }),
                    (Some(z), Some(l)) if (z - l).abs() > step => bad.push(Bad { at: p, fall: false, by: z - l, middle: x == 0.0, on: on.clone() }),
                    _ => {}
                }
                last = z;
            }
        }
    }
    let _ = size;
    (far, bad)
}

/// Told as few places: those within a few metres of one another are one.
pub(super) fn tell(name: &str, far: f64, bad: &[Bad]) -> Vec<DVec2> {
    let mut spots: Vec<(Bad, usize)> = Vec::new();
    for b in bad {
        match spots.iter_mut().find(|s| s.0.fall == b.fall && s.0.middle == b.middle && (s.0.at - b.at).length() < 6.0) {
            Some(s) => s.1 += 1,
            None => spots.push((b.clone(), 1)),
        }
    }
    println!("TOUR {name}: {:.1} km, {} falls, {} steps", far / 1000.0, spots.iter().filter(|s| s.0.fall).count(), spots.iter().filter(|s| !s.0.fall).count());
    for (b, n) in spots.iter().take(12) {
        println!("TOUR   {} {} at {:.1} {:.1} by {:.2} x{n} on {}", if b.middle { "MIDDLE" } else { "outer" }, if b.fall { "FALL" } else { "step" }, b.at.x, b.at.y, b.by, b.on);
    }
    spots.iter().map(|s| s.0.at).collect()
}

pub(super) fn when_asked(ed: &Editor, a: &mut Assets, d: &std::path::Path, name: &str) -> Vec<DVec2> {
    if std::env::var_os("TOUR").is_none() { return Vec::new() }
    let name = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let (far, bad) = drive(ed, a, &d.join("content"));
    let at = tell(&name, far, &bad);
    at
}

/// `TOUR_PICS=dir`: each such place from above.
pub(super) fn pictures(ed: &mut Editor, a: &mut Assets, d: &std::path::Path, name: &str, at: &[DVec2]) {
    thread_local!(static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(out) = std::env::var_os("TOUR_PICS").filter(|_| !at.is_empty() && !BUSY.get()) else { return };
    BUSY.set(true);
    let name = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    for (i, p) in at.iter().take(2).enumerate() {
        let z = ed.doc.as_ref().map_or(0.0, |d| d.ground(*p));
        super::look_tests::look(ed, a, d, &std::path::Path::new(&out).join(format!("bad_{name}_{i}.png")).to_string_lossy(), p.extend(z), 11.0, 0.0, 75.0, 13.0);
    }
    BUSY.set(false);
}

/// `TOUR_ALL=1`: every map the tests make, each time one is done with a step.
pub(super) fn everywhere(ed: &mut Editor) {
    use std::hash::{Hash, Hasher};
    if std::env::var_os("TOUR_ALL").is_none() { return }
    let (Some(doc), Some(content)) = (ed.doc.as_ref(), ed.content_dir.clone()) else { return };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut keys: Vec<_> = doc.tiles.keys().copied().collect();
    keys.sort();
    for k in keys {
        for s in &doc.tiles[&k].tile.splines { (s.id, &s.file, s.pos.map(f64::to_bits), s.length.to_bits()).hash(&mut h) }
        for o in &doc.tiles[&k].tile.objects { (o.id, &o.file).hash(&mut h) }
    }
    thread_local!(static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    if LAST.replace(h.finish()) == h.finish() { return }
    let omsi = content.parent().map(|p| p.join("omsi")).unwrap_or_default();
    let mut a = Assets::new(omsi, content.clone());
    let (far, bad) = drive(ed, &mut a, &content);
    let name = std::thread::current().name().unwrap_or("?").replace("editor::", "").to_string();
    println!("TOURED {:.2} km {name}", far / 1000.0);
    if !bad.is_empty() {
        let at = tell(&name, far, &bad);
        let d = content.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        pictures(ed, &mut a, &d, &format!("{}_{:04x}.x", name.replace("::", "-"), h.finish() & 0xffff), &at);
    }
}
