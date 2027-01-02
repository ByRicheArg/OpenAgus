//! What a bus meets of the things made here, by the game's own collisions (`omsi-sim`), from
//! their files as the game reads them.

use std::path::Path;
use std::sync::Arc;

use glam::{DVec2, DVec3, Vec3};
use omsi_sim::collision::{CollisionWorld, MeshObstacle, MeshShape, Obb};

use crate::install::Roots;
use crate::zone::look::{House, Side};

/// The collision an object has for the game (`omsi-scene`, `object_collision`).
fn shape(content: &Path, rel: &str) -> Result<MeshShape, String> {
    let path = omsi_cfg::resolve_path(content, rel);
    let sco = omsi_scenery::SceneryObject::load(&path).map_err(|e| e.to_string())?;
    if sco.surface || sco.no_collision || !sco.fixed { return Err(format!("surface {} none {} fixed {}", sco.surface, sco.no_collision, sco.fixed)) }
    let f = sco.collision_mesh.as_ref().ok_or("no collision mesh")?;
    let dir = path.parent().unwrap();
    let file = [dir.join("model"), dir.to_path_buf()].iter().map(|d| omsi_cfg::resolve_path(d, f)).find(|p| p.is_file()).ok_or("its file is not there")?;
    let m = omsi_o3d::load_mesh(&file).map_err(|e| e.to_string())?;
    // (the file has y up: turned as the game does)
    let at = |i: u32| { let p = Vec3::from(m.vertices[i as usize].position); Vec3::new(p.x, p.z, p.y).as_dvec3() };
    let tris: Vec<[DVec3; 3]> = m.triangles.iter().map(|t| [at(t.indices[0] as u32), at(t.indices[1] as u32), at(t.indices[2] as u32)]).collect();
    Ok(MeshShape::from_triangles(tris.into_iter(), 0.3))
}

/// How far from the object's outline a bus driven at it from `way` gets into it (m; None: right
/// through).
fn stops(s: MeshShape, way: DVec2, aside: f64) -> Option<f64> {
    let (lo, hi) = (s.lo, s.hi);
    let mid = ((lo + hi) * 0.5).truncate() + DVec2::new(way.y, -way.x) * aside;
    let reach = (hi - lo).truncate().length() + 8.0;
    let mut w = CollisionWorld::default();
    w.add_mesh(MeshObstacle::new(Arc::new(s), DVec3::ZERO, 0.0, 1));
    let bus = |p: DVec2| { let h = way.x.atan2(way.y); let mut b = Obb::vehicle(p, h.to_degrees(), 5.5, 5.5, 1.25); (b.z0, b.z1) = (0.35, 3.1); b };
    let n = (reach * 2.0 / 0.1) as usize;
    (0..n).map(|i| i as f64 * 0.1).find(|d| !w.obstacles_near(&bus(mid + way * (*d - reach))).is_empty())
}

const WAYS: [DVec2; 4] = [DVec2::new(0.0, 1.0), DVec2::new(1.0, 0.0), DVec2::new(0.0, -1.0), DVec2::new(-1.0, 0.0)];

#[test]
fn a_bus_does_not_drive_through_the_buildings() {
    let d = std::env::temp_dir().join(format!("oa-solid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let roots = Roots { omsi: d.join("omsi"), content: d.join("content") };
    for p in [&roots.omsi, &roots.content] { std::fs::create_dir_all(p).unwrap() }
    let house = |kind, floors: u32| House { rings: vec![vec![DVec2::ZERO, DVec2::new(8.66, 0.0), DVec2::new(8.66, 18.0), DVec2::new(0.0, 18.0)]], sides: vec![Side::Front, Side::Party, Side::Back, Side::Party], kind, floors, height: 3.3 * floors as f64, seed: 7 };
    use crate::zone::look::Kind;
    let mut all: Vec<String> = [(Kind::House, 1), (Kind::House, 2), (Kind::Shop, 1), (Kind::Flats, 4), (Kind::Shed, 1)].map(|(k, f)| crate::zone::look::make(&roots, "Mapa", &house(k, f)).unwrap()).to_vec();
    all.push(crate::zone::look::tower::make(&roots, "Mapa", &crate::zone::look::tower::Tower { house: house(Kind::Flats, 12), shops: true }).unwrap());
    for f in &all {
        for way in WAYS {
            let at = stops(shape(&roots.content, f).unwrap_or_else(|e| panic!("{f}: {e}")), way, 1.0);
            assert!(at.is_some(), "{f}: a bus goes through it from {way}");
        }
    }
    // the real places that come with the editor
    crate::landmarks::install(&roots.content).unwrap();
    let (mut bad, mut floors) = (Vec::new(), 0);
    let mut stack = vec![roots.content.join("Sceneryobjects")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
            if e.is_dir() { stack.push(e); continue }
            let rel = e.strip_prefix(&roots.content).unwrap().to_string_lossy().replace('/', "\\");
            if !rel.to_lowercase().ends_with(".sco") || !crate::landmarks::is_one(&rel) { continue }
            // (a yard's floor is there to ride on)
            if rel.ends_with("_piso.sco") {
                let sco = omsi_scenery::SceneryObject::load(&e).unwrap();
                assert!(sco.surface && sco.collision_mesh.is_none() && !sco.model.meshes.is_empty(), "{rel}");
                floors += 1;
                continue;
            }
            match shape(&roots.content, &rel) {
                Ok(s) => {
                    let size = s.hi - s.lo;
                    let parts = s.parts.len();
                    let hit: Vec<String> = WAYS.iter().map(|w| stops(shape(&roots.content, &rel).unwrap(), *w, 0.0).map_or("through".into(), |d| format!("{d:.0}"))).collect();
                    println!("SOLID {rel}: {size:.0} {parts} parts {hit:?}");
                }
                Err(e) => bad.push(format!("{rel}: {e}")),
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
    assert_eq!(floors, 7);
    let _ = std::fs::remove_dir_all(d);
}

/// Wheels ride on a garage entrance, the ones made before too.
#[test]
fn wheels_ride_on_a_garage_entrance() {
    let d = std::env::temp_dir().join(format!("oa-ramp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let rel = crate::driveway::Size::of(3.0, 3.0, 0.15).file(&d).unwrap();
    let path = omsi_cfg::resolve_path(&d, &rel);
    let rides = || omsi_scenery::SceneryObject::load(&path).unwrap().surface;
    assert!(rides());
    let t = std::fs::read_to_string(&path).unwrap().replace("[surface]", "");
    std::fs::write(&path, t).unwrap();
    assert!(!rides());
    assert_eq!((crate::driveway::rideable(&d), crate::driveway::rideable(&d)), (1, 0));
    assert!(rides());
    let _ = std::fs::remove_dir_all(d);
}

/// The bus yards a map had before get their floor, kept with them, once.
#[test]
fn a_bus_yard_gets_its_floor() {
    let mut doc = crate::selection::tests::flat_map(2);
    let id = doc.new_id();
    let o = omsi_map::MapObject { file: "Sceneryobjects\\OpenAgus\\Moron\\Moron_Predio_216.sco".into(), id, pos: [120.0, 80.0, 0.1], rot: [229.5, 0.0, 0.0], ..Default::default() };
    doc.tiles.get_mut(&(1, 0)).unwrap().tile.objects.push(o);
    assert_eq!((crate::landmarks::lay_floors(&mut doc), crate::landmarks::lay_floors(&mut doc)), (1, 0));
    let all = &doc.tiles[&(1, 0)].tile.objects;
    let f = all.iter().find(|o| o.file.ends_with("Moron_Predio_216_piso.sco")).unwrap();
    assert_eq!((f.pos, f.rot), ([120.0, 80.0, 0.1], [229.5, 0.0, 0.0]));
    assert_eq!(doc.groups.len(), 1);
    assert_eq!(doc.groups[0].ids, [id, f.id]);
}
