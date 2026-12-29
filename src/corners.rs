//! The corners of the real place a map is of: which streets meet there and which way their
//! traffic goes (OpenStreetMap), and what number each block begins with (Georef, Argentina's
//! own service of addresses). For the plates with streets' names ([`crate::sign_model`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU8, Ordering};

use glam::DVec2;
use serde_json::{json, Value};

/// Streets of one name are taken for one corner within this (an avenue's two ways).
const TOGETHER: f64 = 34.0;

/// A street with a name, as OpenStreetMap has a piece of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub name: String,
    /// Traffic goes only along its nodes.
    pub oneway: bool,
    pub nodes: Vec<i64>,
    /// Latitude and longitude.
    pub line: Vec<(f64, f64)>,
}

pub fn query(b: [f64; 4]) -> String {
    format!("[out:json][timeout:60];way[\"highway\"~\"^(primary|secondary|tertiary|unclassified|residential|living_street|trunk|pedestrian)$\"][\"name\"]({:.6},{:.6},{:.6},{:.6});out geom;", b[0], b[1], b[2], b[3])
}

pub fn parse(body: &str) -> Result<Vec<Way>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(v["elements"].as_array().into_iter().flatten().filter_map(|e| {
        let tag = |k: &str| e["tags"][k].as_str().unwrap_or("");
        let name = tag("name").trim().to_string();
        let mut nodes: Vec<i64> = e["nodes"].as_array()?.iter().filter_map(|n| n.as_i64()).collect();
        let mut line: Vec<(f64, f64)> = e["geometry"].as_array()?.iter().filter_map(|p| Some((p["lat"].as_f64()?, p["lon"].as_f64()?))).collect();
        if name.is_empty() || nodes.len() < 2 || nodes.len() != line.len() { return None }
        let back = tag("oneway") == "-1";
        if back { nodes.reverse(); line.reverse() }
        Some(Way { name, oneway: back || matches!(tag("oneway"), "yes" | "1" | "true") || tag("junction") == "roundabout", nodes, line })
    }).collect())
}

/// One street at a corner.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Street {
    pub name: String,
    /// The ways it leaves the corner (unit, world).
    pub arms: Vec<DVec2>,
    /// Where its traffic goes, if only one way.
    pub flow: Option<DVec2>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Corner {
    pub at: DVec2,
    pub streets: [Street; 2],
}

/// The corners of the ways: where two streets of other names meet.
pub fn corners(ways: &[Way], world: impl Fn(f64, f64) -> DVec2) -> Vec<Corner> {
    // node → its streets by name: where they leave it, and their traffic's way there
    type Of = BTreeMap<String, Vec<(DVec2, Option<DVec2>)>>;
    let mut at: HashMap<i64, (DVec2, Of)> = HashMap::new();
    for w in ways {
        let p: Vec<DVec2> = w.line.iter().map(|g| world(g.0, g.1)).collect();
        // (the way it takes a dozen metres off, not that of a stub of one)
        let off = |i: usize, fore: bool| {
            let mut q = p[i];
            let mut j = i;
            while (q - p[i]).length() < 12.0 && if fore { j + 1 < p.len() } else { j > 0 } {
                j = if fore { j + 1 } else { j - 1 };
                q = p[j];
            }
            (q - p[i]).normalize_or_zero()
        };
        for (i, n) in w.nodes.iter().enumerate() {
            let e = &mut at.entry(*n).or_insert_with(|| (p[i], Of::new())).1;
            for fore in [false, true] {
                let d = off(i, fore);
                if d == DVec2::ZERO { continue }
                e.entry(w.name.clone()).or_default().push((d, w.oneway.then_some(if fore { d } else { -d })));
            }
        }
    }
    let mut out: Vec<(Corner, f64, [Vec<Option<DVec2>>; 2])> = Vec::new();
    let mut nodes: Vec<(&i64, &(DVec2, Of))> = at.iter().filter(|(_, v)| v.1.len() >= 2).collect();
    nodes.sort_by_key(|n| *n.0);
    for (_, (p, of)) in nodes {
        // (three streets at one node: the two that cross best)
        let names: Vec<&String> = of.keys().collect();
        let mut best: Option<(f64, usize, usize)> = None;
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                let s = of[names[i]].iter().flat_map(|a| of[names[j]].iter().map(move |b| a.0.perp_dot(b.0).abs())).fold(0.0, f64::max);
                if best.is_none_or(|b| s > b.0 + 1e-6) { best = Some((s, i, j)) }
            }
        }
        // (one name carrying on as another is no corner)
        let Some((s, i, j)) = best else { continue };
        if s < 0.5 { continue }
        let (a, b) = (names[i], names[j]);
        let add = |s: &mut Street, f: &mut Vec<Option<DVec2>>, v: &Vec<(DVec2, Option<DVec2>)>| {
            for (d, w) in v {
                if s.arms.iter().all(|o| o.dot(*d) < 0.8) { s.arms.push(*d) }
                f.push(*w);
            }
        };
        let k = match out.iter().position(|(c, n, _)| c.streets[0].name == *a && c.streets[1].name == *b && (c.at / *n - *p).length() < TOGETHER) {
            Some(k) => k,
            None => {
                let st = |n: &str| Street { name: n.into(), ..Default::default() };
                out.push((Corner { at: DVec2::ZERO, streets: [st(a), st(b)] }, 0.0, Default::default()));
                out.len() - 1
            }
        };
        let (c, n, f) = &mut out[k];
        c.at += *p;
        *n += 1.0;
        add(&mut c.streets[0], &mut f[0], &of[a]);
        add(&mut c.streets[1], &mut f[1], &of[b]);
    }
    out.into_iter().map(|(mut c, n, f)| {
        c.at /= n;
        for (s, f) in c.streets.iter_mut().zip(f) {
            // (one way only if every piece says so, and the same one)
            let all: Option<Vec<DVec2>> = f.into_iter().collect();
            s.flow = all.filter(|a| a.iter().all(|d| d.dot(a[0]) > 0.6)).map(|a| a.iter().sum::<DVec2>().normalize_or_zero());
        }
        c
    }).collect()
}

/// The numbers of streets: where each hundred of a street lies, by its name as
/// OpenStreetMap has it.
pub type Numbers = HashMap<String, Vec<(i32, (f64, f64))>>;

/// A street's name without what it is (`Avenida Rivadavia`: `Rivadavia`), to ask for.
fn plain(name: &str) -> &str {
    let t = name.trim();
    for w in ["Avenida ", "Av. ", "Av ", "Calle ", "Pasaje ", "Pje. ", "Boulevard ", "Bulevar "] {
        if let Some(r) = t.get(..w.len()).filter(|h| h.eq_ignore_ascii_case(w)).map(|_| &t[w.len()..]) {
            // (`Calle 12` is called so)
            if r.chars().any(|c| c.is_alphabetic()) { return r }
        }
    }
    t
}

/// The hundreds of every street at these corners. `places`: each corner's latitude and
/// longitude. `done` runs from 0 to 100. Outside Argentina: none.
pub fn numbers(corners: &[Corner], places: &[(f64, f64)], done: &AtomicU8, ask: &dyn Fn(&str, &str, &[Value]) -> Result<Vec<Value>, String>) -> Result<Numbers, String> {
    // which district each corner is in (a line of buses crosses several)
    let q: Vec<Value> = places.iter().map(|p| json!({ "lat": p.0, "lon": p.1 })).collect();
    let at = ask("ubicacion", "ubicaciones", &q)?;
    let mut streets: BTreeMap<(String, String), ()> = BTreeMap::new();
    for (c, v) in corners.iter().zip(&at) {
        let Some(d) = v["ubicacion"]["departamento"]["id"].as_str() else { continue };
        for s in &c.streets { streets.insert((s.name.clone(), d.to_string()), ()); }
    }
    done.store(15, Ordering::Relaxed);
    let keys: Vec<(String, String)> = streets.into_keys().collect();
    let q: Vec<Value> = keys.iter().map(|k| json!({ "nombre": plain(&k.0), "departamento": k.1, "max": 3, "campos": "id,nombre,altura" })).collect();
    let known = if q.is_empty() { Vec::new() } else { ask("calles", "calles", &q)? };
    done.store(35, Ordering::Relaxed);
    let mut asks: Vec<(usize, i32, Value)> = Vec::new();
    for (i, v) in known.iter().enumerate() {
        for s in v["calles"].as_array().into_iter().flatten() {
            let end = |a: &str, b: &str| s["altura"][a][b].as_i64().unwrap_or(0) as i32;
            let (lo, hi) = (end("inicio", "derecha").min(end("inicio", "izquierda")), end("fin", "derecha").max(end("fin", "izquierda")).min(30_000));
            let Some(name) = s["nombre"].as_str() else { continue };
            for h in lo / 100..=hi / 100 { asks.push((i, h * 100, json!({ "direccion": format!("{name} {}", h * 100), "departamento": keys[i].1, "max": 2, "campos": "altura.valor,calle.id,calle.nombre,ubicacion.lat,ubicacion.lon" }))) }
        }
    }
    let mut out = Numbers::new();
    for (n, part) in asks.chunks(500).enumerate() {
        let q: Vec<Value> = part.iter().map(|a| a.2.clone()).collect();
        for ((i, h, _), v) in part.iter().zip(ask("direcciones", "direcciones", &q)?) {
            for d in v["direcciones"].as_array().into_iter().flatten() {
                let (Some(la), Some(lo)) = (d["ubicacion"]["lat"].as_f64(), d["ubicacion"]["lon"].as_f64()) else { continue };
                out.entry(keys[*i].0.clone()).or_default().push((*h, (la, lo)));
            }
        }
        done.store((35 + 65 * (n + 1) * 500 / asks.len().max(1)).min(100) as u8, Ordering::Relaxed);
    }
    Ok(out)
}

/// The numbers of a street's block that leaves a corner by `arm`: the hundred at the corner
/// and the one at the block's other end. `points`: the street's hundreds (world).
pub fn block(at: DVec2, arm: DVec2, points: &[(i32, DVec2)]) -> Option<(i32, i32)> {
    let here = points.iter().filter(|p| (p.1 - at).length() < 45.0).min_by(|a, b| (a.1 - at).length().total_cmp(&(b.1 - at).length()))?.0;
    // (the next hundred the way of the arm; of several a block off, the nearest)
    points.iter().filter(|p| (p.0 - here).abs() == 100 && (p.1 - at).normalize_or_zero().dot(arm) > 0.6 && (p.1 - at).length() < 400.0).min_by(|a, b| (a.1 - at).length().total_cmp(&(b.1 - at).length())).map(|p| (here, p.0))
}

/// A name as a plate has it: the titles short (`Almirante Brown`: `Alte. Brown`).
pub fn short(name: &str) -> String {
    let t = |w: &str| Some(match w.to_lowercase().as_str() {
        "avenida" => "Av.", "almirante" => "Alte.", "general" => "Gral.", "coronel" => "Cnel.", "presidente" => "Pte.", "doctor" => "Dr.", "doctora" => "Dra.", "teniente" => "Tte.", "intendente" => "Int.", "ingeniero" => "Ing.", "capitán" | "capitan" => "Cap.", "comandante" => "Cmte.", "sargento" => "Sgto.", "pasaje" => "Pje.", "boulevard" | "bulevar" => "Bv.", "brigadier" => "Brig.", "gobernador" => "Gob.", "profesor" => "Prof.", "comodoro" => "Cdro.", "subteniente" => "Subtte.", "soldado" => "Sdo.", _ => return None,
    });
    let words: Vec<&str> = name.split_whitespace().collect();
    let n = words.len();
    words.iter().enumerate().map(|(i, w)| if i + 1 < n { t(w).unwrap_or(w).to_string() } else { w.to_string() }).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The very corner of Morón: Almirante Brown and 25 de Mayo, as both services had it on
    /// 29 December 2026, and the plates that hang there (800-700 and 100-200).
    #[test]
    fn a_corner_of_moron_gets_its_own_names_and_numbers() {
        let w = |name: &str, oneway, nodes: Vec<i64>, line| Way { name: name.into(), oneway, nodes, line };
        let c = (-34.650507, -58.619812);
        let ways = vec![w("Almirante Brown", true, vec![1, 2, 3], vec![(-34.6498, -58.6206), c, (-34.6512, -58.6190)]), w("25 de Mayo", true, vec![4, 2, 5], vec![(-34.6512, -58.6206), c, (-34.6498, -58.6190)]), w("25 de Mayo", true, vec![5, 6], vec![(-34.6498, -58.6190), (-34.6490, -58.6181)])];
        let g = crate::geo::Georef::Local { at: DVec2::ZERO, lat: c.0, lon: c.1, rot: 0.0 };
        let got = corners(&ways, |a, b| g.world(a, b));
        assert_eq!(got.len(), 1, "a street's own next piece is no corner");
        let k = &got[0];
        assert!(k.at.length() < 0.01);
        assert_eq!([&k.streets[0].name[..], &k.streets[1].name[..]], ["25 de Mayo", "Almirante Brown"]);
        assert_eq!([k.streets[0].arms.len(), k.streets[1].arms.len()], [2, 2]);
        assert!(k.streets[0].flow.unwrap().y > 0.5 && k.streets[1].flow.unwrap().y < -0.5, "each way as its nodes run");
        let done = AtomicU8::new(0);
        let ask = |what: &str, _: &str, q: &[Value]| -> Result<Vec<Value>, String> {
            Ok(q.iter().map(|q| match what {
                "ubicacion" => json!({"ubicacion": {"departamento": {"id": "06568", "nombre": "Morón"}}}),
                "calles" if q["nombre"] == "Almirante Brown" => json!({"calles": [{"altura": {"fin": {"derecha": 1299, "izquierda": 1500}, "inicio": {"derecha": 0, "izquierda": 0}}, "nombre": "ALMTE GUILLERMO BROWN"}]}),
                "calles" => json!({"calles": [{"altura": {"fin": {"derecha": 1299, "izquierda": 1300}, "inicio": {"derecha": 0, "izquierda": 0}}, "nombre": "25 DE MAYO"}]}),
                _ => {
                    let a = q["direccion"].as_str().unwrap();
                    let n: f64 = a.rsplit(' ').next().unwrap().parse().unwrap();
                    // (a block is a thousandth of a degree or so, along each street)
                    let k = if a.starts_with("ALMTE") { (n - 800.0) / 100.0 * -0.0009 } else { (n - 200.0) / 100.0 * 0.0009 };
                    json!({"direcciones": [{"ubicacion": {"lat": c.0 + k, "lon": c.1 + if a.starts_with("ALMTE") { -k } else { k }}}]})
                }
            }).collect())
        };
        let n = numbers(&got, &[c], &done, &ask).unwrap();
        assert_eq!(done.load(Ordering::Relaxed), 100);
        let of = |s: &str| n[s].iter().map(|p| (p.0, g.world(p.1 .0, p.1 .1))).collect::<Vec<_>>();
        let south = DVec2::new(1.0, -1.0).normalize();
        assert_eq!(block(k.at, -south, &of("Almirante Brown")), Some((800, 700)));
        assert_eq!(block(k.at, south, &of("Almirante Brown")), Some((800, 900)));
        assert_eq!(block(k.at, DVec2::new(-1.0, -1.0).normalize(), &of("25 de Mayo")), Some((200, 100)));
        assert_eq!(block(DVec2::new(5000.0, 0.0), south, &of("25 de Mayo")), None, "no number out of nothing");
    }

    #[test]
    fn an_avenue_of_two_ways_is_one_corner_and_goes_both_ways() {
        let w = |name: &str, nodes: Vec<i64>, line: Vec<(f64, f64)>| Way { name: name.into(), oneway: name != "Belgrano", nodes, line };
        let ways = vec![w("Avenida Rivadavia", vec![1, 2, 3], vec![(0.0, -100.0), (0.0, 0.0), (0.0, 100.0)]), w("Avenida Rivadavia", vec![6, 5, 4], vec![(20.0, 100.0), (20.0, 0.0), (20.0, -100.0)]), w("Belgrano", vec![7, 2, 5, 8], vec![(-100.0, 0.0), (0.0, 0.0), (20.0, 0.0), (120.0, 0.0)])];
        let got = corners(&ways, |a, b| DVec2::new(b, a));
        assert_eq!(got.len(), 1);
        assert!((got[0].at - DVec2::new(0.0, 10.0)).length() < 1e-6);
        assert_eq!(got[0].streets[0].arms.len(), 2);
        assert!(got[0].streets.iter().all(|s| s.flow.is_none()));
    }

    #[test]
    fn names_are_asked_plain_and_written_short() {
        assert_eq!((plain("Avenida Rivadavia"), plain("Calle 12"), plain("25 de Mayo")), ("Rivadavia", "Calle 12", "25 de Mayo"));
        assert_eq!((short("Almirante Brown"), short("Avenida General San Martín"), short("Presidente")), ("Alte. Brown".into(), "Av. Gral. San Martín".into(), "Presidente".into()));
    }

    #[test]
    fn ways_are_read_and_turned_as_their_traffic() {
        let b = r#"{"elements":[{"type":"way","id":1,"nodes":[1,2],"geometry":[{"lat":1,"lon":2},{"lat":3,"lon":4}],"tags":{"highway":"residential","name":"Mitre","oneway":"-1"}},{"type":"way","id":2,"nodes":[1,2],"geometry":[{"lat":1,"lon":2},{"lat":3,"lon":4}],"tags":{"highway":"residential"}}]}"#;
        let w = parse(b).unwrap();
        assert_eq!(w.len(), 1);
        assert!(w[0].oneway && w[0].nodes == [2, 1] && w[0].line[0] == (3.0, 4.0));
    }
}
