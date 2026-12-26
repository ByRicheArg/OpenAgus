//! Junctions where there is little room: right beside a level crossing, streets that come in a
//! little apart, two side by side. The street keeps its width all through.

use super::aim_tests::net;
use super::level_crossing_tests::{press, track};
use super::line236_tests::draw;
use super::median_tests::settle;
use super::*;

/// The narrowest place between the kerbs of the map's junctions, and what of a car's way lies
/// nearer than a metre to a kerb (how often). Read from the junctions' own models.
fn necks(ed: &Editor, d: &std::path::Path) -> Vec<(i64, usize, usize)> {
    let doc = ed.doc.as_ref().unwrap();
    let mut out = Vec::new();
    for (k, t) in &doc.tiles {
        for o in t.tile.objects.iter().filter(|o| is_own_junction(&o.file)) {
            let f = omsi_cfg::resolve_path(&d.join("content"), &o.file);
            let m = omsi_o3d::load_mesh(&f.with_file_name("model").join(f.file_name().unwrap()).with_extension("x")).unwrap();
            let at = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            let mat = object_matrix(DVec3::ZERO, o.rot);
            let v: Vec<DVec3> = m.vertices.iter().map(|v| { let p = v.position; (mat.transform_point3(Vec3::new(p[0], p[2], p[1])).as_dvec3()) + at.extend(0.0) }).collect();
            let tris: Vec<[DVec3; 3]> = m.triangles.iter().map(|t| t.indices.map(|i| v[i as usize])).collect();
            // (how high the plate is at a point: its highest face there)
            let high = |p: DVec2| tris.iter().filter_map(|t| {
                let (a, b, c) = (t[0].truncate(), t[1].truncate(), t[2].truncate());
                let den = (b - a).perp_dot(c - a);
                if den.abs() < 1e-6 { return None }
                let (wb, wc) = ((p - a).perp_dot(c - a) / den, (b - a).perp_dot(p - a) / den);
                (wb >= 0.0 && wc >= 0.0 && wb + wc <= 1.0).then(|| t[0].z + (t[1].z - t[0].z) * wb + (t[2].z - t[0].z) * wc)
            }).fold(f64::MIN, f64::max);
            let ways = super::median_tests::ways(ed, d, (*k, o.id));
            // (a kerb is a step up from the roadway)
            let bad = ways.iter().filter(|w| {
                // (streets climb to rails close by, but not a decimetre in half a metre)
                [-0.6, 0.0, 0.6].iter().any(|x| {
                    let z: Vec<f64> = (1..w.len() - 1).map(|i| { let r = (w[i + 1] - w[i - 1]).normalize_or_zero().perp(); high(w[i] + r * *x) }).filter(|z| *z > f64::MIN).collect();
                    z.windows(2).any(|q| (q[1] - q[0]).abs() > 0.1)
                })
            }).count();
            out.push((o.id, ways.len(), bad));
        }
    }
    out
}

/// The places of the map's captures (1984 and 0,1 of Morón's): a street over the rails with
/// others coming in right beside them.
pub(super) fn cases() -> Vec<(&'static str, Vec<[(f64, f64); 2]>, Option<f64>, Vec<[(f64, f64); 2]>, DVec2)> {
    let main = [(20., 150.), (580., 150.)];
    vec![
        ("t9", vec![main], Some(300.), vec![[(312., 280.), (312., 150.)]], DVec2::new(306., 150.)),
        ("t12", vec![main], Some(300.), vec![[(315., 280.), (315., 150.)]], DVec2::new(306., 150.)),
        ("t18", vec![main], Some(300.), vec![[(321., 280.), (321., 150.)]], DVec2::new(306., 150.)),
        ("x12", vec![main], Some(300.), vec![[(286., 280.), (286., 20.)]], DVec2::new(294., 150.)),
        ("apart", vec![main], Some(300.), vec![[(262., 280.), (262., 150.)], [(284., 20.), (284., 150.)]], DVec2::new(280., 150.)),
        ("beside", vec![[(20., 150.), (580., 150.)]], None, vec![[(286., 280.), (286., 150.)], [(314., 280.), (314., 150.)]], DVec2::new(300., 150.)),
        ("bent", vec![[(270., 20.), (270., 120.)], [(270., 120.), (300., 146.)], [(300., 146.), (560., 150.)]], None, vec![[(282., 290.), (282., 131.)], [(308., 290.), (308., 146.)]], DVec2::new(295., 142.)),
    ]
}

pub(super) fn laid(tag: &str, first: &[[(f64, f64); 2]], rails: Option<f64>, then: &[[(f64, f64); 2]]) -> (Editor, Assets, std::path::PathBuf) {
    let first: Vec<(bool, [(f64, f64); 2])> = first.iter().map(|p| (true, *p)).collect();
    let (mut ed, mut a, d) = net(tag, &first);
    if let Some(x) = rails {
        track(&mut ed, &mut a, &d, (x, 25.0), 0.0, 250.0, 0.0);
        press(&mut ed, &mut a, (x, 150.));
    }
    ed.set_tool(Tool::Roads);
    for p in then {
        draw(&mut ed, &mut a, &p.map(|p| DVec2::new(p.0, p.1)));
        settle(&mut ed, &mut a);
    }
    super::aim_tests::ready(&mut ed, &mut a);
    (ed, a, d)
}

#[test]
fn streets_keep_their_width_where_there_is_little_room() {
    // (at the bent one the way back from the one street into the other beside it turns on the spot)
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut wrong = Vec::new();
    for (name, first, rails, then, at) in cases() {
        if !only.is_empty() && !only.split(',').any(|o| o == name) { continue }
        let (mut ed, mut a, d) = laid(&format!("tight{name}"), &first, rails, &then);
        let n = necks(&ed, &d);
        println!("LOOK {name}: junctions (ways, over a kerb) {:?}", n.iter().map(|n| (n.1, n.2)).collect::<Vec<_>>());
        if n.is_empty() || n.iter().any(|n| n.1 < 4 || n.2 > usize::from(name == "bent")) { wrong.push(name) }
        if let Ok(out) = std::env::var("LOOK_OUT") {
            ed.set_tool(Tool::Select);
            ed.select(None);
            super::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/tight_{name}.png"), DVec3::new(at.x, at.y, 0.), 60.0, 0.0, 65.0, 13.0);
        }
        let _ = std::fs::remove_dir_all(d);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
