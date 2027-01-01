//! The way of a line shown to who drives it: at every turn an arrow over the road, as the
//! game's own maps have them (`[helparrow]`: seen only while they are switched on in the
//! game), or a road sign some way before it. They are found from the trips of the map and
//! are objects like any other: moved, taken away or put again after the streets change.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use glam::{DVec2, DVec3, Vec2, Vec3};
use openmapper_mesh::{Face, Material, Mesh};

use crate::assets::Assets;
use crate::doc::{tile_of, tile_origin, Document, Sel};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::install::Roots;
use crate::roads;
use crate::sign_model::{self, Arrow, At, Ground, Panel, Paper, Sign};
use crate::timetable::network::{Files, Network};

const FOLDER: &str = "Sceneryobjects\\OpenAgus\\Flechas";
/// How the files of the signs made here begin, among the other signs.
const SIGN: &str = "recorrido";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    Left,
    Right,
    KeepLeft,
    KeepRight,
    Straight,
    Back,
}

/// Something to do on the way: where the bus enters it, which way it looks then, and the
/// lines that do it with where each goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub at: DVec3,
    pub on: DVec2,
    pub way: Way,
    pub lines: BTreeMap<String, String>,
    /// A place on the lane some way before it, and the heading there: for a sign.
    pub before: (DVec3, DVec2),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub lines: BTreeSet<String>,
    pub arrows: bool,
    pub signs: bool,
    /// Also where it goes straight on and could turn.
    pub straight: bool,
}

/// The way a turn is, from the one one enters to the one one leaves.
fn way(on: DVec2, out: DVec2, ways: usize) -> Option<Way> {
    let a = on.perp_dot(out).atan2(on.dot(out)).to_degrees();
    Some(match a {
        a if a.abs() > 155.0 => Way::Back,
        a if a > 38.0 => Way::Left,
        a if a < -38.0 => Way::Right,
        _ if ways < 2 => return None,
        a if a > 11.0 => Way::KeepLeft,
        a if a < -11.0 => Way::KeepRight,
        _ => Way::Straight,
    })
}

/// Where one comes out of a junction entered by lane `from`: the street's lane, and the
/// heading there. (Its ways may be cut in many short pieces.)
fn outs(net: &Network, from: usize) -> Vec<(usize, DVec2)> {
    let mut seen = BTreeSet::from([from]);
    let (mut now, mut out) = (vec![from], Vec::new());
    while let Some(l) = now.pop() {
        let x = &net.lanes[l];
        let n = x.pts.len();
        for j in &x.next {
            if net.lanes[*j].spline { out.push((*j, (x.pts[n - 1] - x.pts[n - 2]).truncate().normalize_or_zero())) } else if seen.len() < 400 && seen.insert(*j) { now.push(*j) }
        }
    }
    out
}

/// The turns of these lines' trips. (The ways are looked up on the whole map: not for the
/// window's thread.)
pub fn turns(doc: &Document, roots: &Roots, lines: &BTreeSet<String>) -> Vec<Turn> {
    let mut files = Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
    let net = Network::build(doc, &mut files);
    let place: std::collections::HashMap<i64, DVec3> = net.stops.iter().map(|(_, id, p)| (*id, *p)).collect();
    let mut out: Vec<Turn> = Vec::new();
    for t in &doc.timetable.trips {
        let of = doc.timetable.lines.iter().find(|l| l.tours.iter().any(|x| x.trips.iter().any(|y| y.trip.eq_ignore_ascii_case(&t.name)))).map(|l| l.name.clone()).unwrap_or_else(|| t.line.clone());
        if !lines.contains(&of) { continue }
        let at: Vec<Option<DVec3>> = t.stations.iter().map(|id| place.get(id).copied()).collect();
        let r = crate::timetable::way::saved(&net, &doc.timetable, &t.name, &doc.timetable.order, &at, doc.global.left_hand_traffic);
        let l = &r.lanes;
        let mut i = 0;
        while i < l.len() {
            if net.lanes[l[i]].spline { i += 1; continue }
            // (a junction: all the lanes of it one after the other)
            let from = i;
            while i < l.len() && !net.lanes[l[i]].spline { i += 1 }
            let (a, b) = (&net.lanes[l[from]], &net.lanes[l[i - 1]]);
            let dir = |p: DVec3, q: DVec3| (q - p).truncate().normalize_or_zero();
            let (on, n) = (dir(a.pts[0], a.pts[1]), b.pts.len());
            let goes = dir(b.pts[n - 2], b.pts[n - 1]);
            // (the ways one could take there, that are truly others)
            let ends: Vec<DVec2> = net.lanes_by(a.pts[0].truncate(), 1.0).into_iter().map(|i| (i, &net.lanes[i])).filter(|(_, x)| !x.spline && !x.rail && (x.pts[0] - a.pts[0]).truncate().length() < 0.6 && dir(x.pts[0], x.pts[1]).dot(on) > 0.9).flat_map(|(i, _)| outs(&net, i)).map(|x| x.1).collect();
            let ways = 1 + ends.iter().filter(|e| e.dot(goes) < 0.94).count().min(1);
            let Some(w) = way(on, goes, ways) else { continue };
            // back along the way for the sign
            let (mut left, mut before) = (28.0, (a.pts[0], on));
            for k in (0..from).rev() {
                let x = &net.lanes[l[k]];
                let long = x.length();
                let s = if x.spline { (long - left).max(long.min(8.0) * 0.5) } else { break };
                let (p, q) = (x.point_at((s - 0.5).max(0.0)), x.point_at((s + 0.5).min(long)));
                before = (x.point_at(s), dir(p, q));
                if long >= left { break }
                left -= long;
            }
            let to = if t.terminus.trim().is_empty() { t.name.clone() } else { t.terminus.trim().to_string() };
            match out.iter_mut().find(|o| o.way == w && (o.at - a.pts[0]).length() < 1.5 && o.on.dot(on) > 0.97) {
                Some(o) => { o.lines.entry(short(&of)).or_insert(to); }
                None => out.push(Turn { at: a.pts[0], on, way: w, lines: [(short(&of), to)].into(), before }),
            }
        }
    }
    out
}

/// What is written of a line's name: its number, or a few letters.
fn short(name: &str) -> String {
    let n: String = name.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
    if n.is_empty() { name.trim().chars().take(8).collect() } else { n }
}

fn label(t: &Turn) -> String {
    let all: Vec<&str> = t.lines.keys().map(String::as_str).collect();
    if all.len() > 3 { format!("{} +{}", all[..2].join(" "), all.len() - 2) } else { all.join(" ") }
}

/// The arrow's line, from where one comes to where one goes (metres, seen from behind it).
fn shaft(w: Way) -> Vec<Vec2> {
    let v = |x: f32, y: f32| Vec2::new(x, y);
    let bend = |side: f32| {
        let mut p = vec![v(-side * 0.45, 0.0)];
        // (a round corner)
        for i in 0..=8 { let a = i as f32 / 8.0 * std::f32::consts::FRAC_PI_2; p.push(v(-side * 0.45 + side * 0.5 * (1.0 - a.cos()), 0.62 + 0.5 * a.sin())) }
        p.push(v(side * 0.42, 1.12));
        p
    };
    match w {
        Way::Left => bend(-1.0),
        Way::Right => bend(1.0),
        Way::KeepLeft => vec![v(0.25, 0.0), v(0.25, 0.45), v(-0.18, 1.05)],
        Way::KeepRight => vec![v(-0.25, 0.0), v(-0.25, 0.45), v(0.18, 1.05)],
        Way::Straight => vec![v(0.0, 0.0), v(0.0, 1.05)],
        Way::Back => {
            let mut p = vec![v(0.42, 0.0)];
            for i in 0..=14 { let a = i as f32 / 14.0 * std::f32::consts::PI; p.push(v(0.42 * a.cos(), 0.85 + 0.42 * a.sin())) }
            p.push(v(-0.42, 0.62));
            p
        }
    }
}

/// Its outline as triangles, `grow` wider all round.
fn sheet(w: Way, grow: f32) -> Vec<[Vec2; 3]> {
    let p = shaft(w);
    let half = 0.17 + grow;
    let n = p.len();
    let side = |i: usize| {
        let d = if i == 0 { p[1] - p[0] } else if i == n - 1 { p[n - 1] - p[n - 2] } else { (p[i] - p[i - 1]).normalize() + (p[i + 1] - p[i]).normalize() }.normalize();
        let r = Vec2::new(d.y, -d.x);
        // (as wide in the bend as before it)
        let wide = if i == 0 || i == n - 1 { 1.0 } else { 1.0 / r.dot(Vec2::new((p[i] - p[i - 1]).y, -(p[i] - p[i - 1]).x).normalize()).max(0.5) };
        (p[i] - r * half * wide, p[i] + r * half * wide)
    };
    let mut out = Vec::new();
    let end = (p[n - 1] - p[n - 2]).normalize();
    for i in 0..n - 1 {
        let ((mut a, mut b), (c, d)) = (side(i), side(i + 1));
        if i == 0 { let back = (p[1] - p[0]).normalize() * grow; a -= back; b -= back }
        out.push([a, b, d]);
        out.push([a, d, c]);
    }
    let (tip, r) = (p[n - 1], Vec2::new(end.y, -end.x));
    out.push([tip - r * (0.42 + grow * 2.0) - end * grow, tip + r * (0.42 + grow * 2.0) - end * grow, tip + end * (0.52 + grow * 2.1)]);
    out
}

/// The arrow with its lines' numbers under it, written as an object: its file. `up`: how high
/// its foot hangs.
pub fn arrow(content: &Path, w: Way, text: &str, up: f32) -> anyhow::Result<String> {
    let word = match w { Way::Left => "izquierda", Way::Right => "derecha", Way::KeepLeft => "a_la_izquierda", Way::KeepRight => "a_la_derecha", Way::Straight => "derecho", Way::Back => "vuelta" };
    let plain: String = text.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let stem = format!("flecha_{word}_{plain}_{}", (up * 10.0).round() as i32);
    let rel = format!("{FOLDER}\\{stem}.sco");
    let path = omsi_cfg::resolve_path(content, &rel);
    if path.is_file() { return Ok(rel) }
    let dir = path.parent().unwrap_or(content).to_path_buf();
    std::fs::create_dir_all(dir.join("model"))?;
    let (dark, bright) = ([26u8, 26, 28], [255u8, 206, 20]);
    crate::surfaces::keep(&dir.join("texture"), "flecha_colores.png", || image::RgbaImage::from_fn(32, 16, |x, _| { let c = if x < 16 { dark } else { bright }; image::Rgba([c[0], c[1], c[2], 255]) }))?;
    // the numbers
    let (pw, ph) = ((0.34 * text.chars().count() as f32 + 0.25).clamp(1.0, 2.6), 0.52f32);
    let picture = format!("{stem}.png");
    crate::surfaces::keep(&dir.join("texture"), &picture, || {
        let of = Vec2::new(pw, ph);
        let mut on = Paper::new(((pw * 200.0) as u32, (ph * 200.0) as u32), of);
        on.slab(Vec2::ZERO, of, 0.0, dark);
        on.slab(Vec2::splat(0.025), of - 0.025, 0.05, bright);
        on.slab(Vec2::splat(0.05), of - 0.05, 0.035, dark);
        on.text(false, text, Vec2::new(pw / 2.0, ph / 2.0 + 0.14), 0.28, 0.5, pw - 0.2, bright);
        on.done()
    })?;
    // seen by who comes towards it and by nobody else: it has no back
    let mut m = Mesh::default();
    let mut tri = |p: [Vec3; 3], uv: [Vec2; 3], material: u32| {
        let turned = (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0;
        let v = p.map(|p| m.add_vertex(p));
        let (v, uv) = if turned { (vec![v[0], v[2], v[1]], vec![uv[0], uv[2], uv[1]]) } else { (v.to_vec(), uv.to_vec()) };
        m.faces.push(Face::new(v, uv, material));
    };
    let foot = up + ph + 0.12;
    for (grow, y, u) in [(0.055f32, 0.04f32, 0.25f32), (0.0, 0.0, 0.75)] {
        for t in sheet(w, grow) { tri(t.map(|q| Vec3::new(q.x * 1.35, y, foot + q.y * 1.35)), [Vec2::new(u, 0.5); 3], 0) }
    }
    let q = |x: f32, z: f32| (Vec3::new((x - 0.5) * pw, 0.0, up + z * ph), Vec2::new(x, 1.0 - z));
    let c = [q(0.0, 0.0), q(1.0, 0.0), q(1.0, 1.0), q(0.0, 1.0)];
    for t in [[0, 1, 2], [0, 2, 3]] { tri(t.map(|i| c[i].0), t.map(|i| c[i].1), 1) }
    let mat = |name: &str, file: &str| Material { name: name.into(), color: [1.0; 4], texture: Some(file.into()), specular: [0.0; 3], power: 4.0, ..Default::default() };
    std::fs::write(dir.join("model").join(format!("{stem}.o3d")), openmapper_mesh::export::to_o3d(&m, &[mat("Flecha", "flecha_colores.png"), mat("Lineas", &picture)]).0)?;
    // (its own pictures at night too: it is no thing of the street, no lamp lights it)
    let night = |f: &str| format!("[matl]\n{f}\n0\n\n[matl_nightmap]\n{f}\n\n");
    std::fs::write(&path, format!("[friendlyname]\nFlecha del recorrido {plain} {word}\n\n[groups]\n2\nOpen Agus\nFlechas del recorrido\n\n[helparrow]\n\n[nocollision]\n\n[mesh]\n{stem}.o3d\n\n{}{}", night("flecha_colores.png"), night(&picture)))?;
    Ok(rel)
}

/// The road sign for a turn: the lines' numbers with where they go, and an arrow.
fn sign(t: &Turn) -> Sign {
    let arrow = match t.way { Way::Left => Arrow::Left, Way::Right => Arrow::Right, Way::KeepLeft => Arrow::UpLeft, Way::KeepRight => Arrow::UpRight, Way::Straight => Arrow::Up, Way::Back => Arrow::Left };
    let at = match arrow { Arrow::Left | Arrow::UpLeft => At::Left, Arrow::Up => At::Below, _ => At::Right };
    let mut text: Vec<String> = t.lines.iter().take(3).map(|(n, to)| format!("{n} {}", to.to_uppercase().chars().take(22).collect::<String>().trim())).collect();
    if t.lines.len() > 3 { text = vec![label(t)] }
    Sign { kind: sign_model::Kind::Post, panels: vec![Panel { ground: Ground::Green, text: text.join("\n"), arrow, at, ..Default::default() }], letters: 0.13, clear: 2.1, ..Default::default() }
}

/// Whether an object was put here.
pub fn is_own(file: &str) -> bool {
    let f = file.replace('/', "\\").to_lowercase();
    f.starts_with(&FOLDER.to_lowercase()) || f.starts_with(&format!("{}\\{SIGN}_", sign_model::FOLDER).to_lowercase())
}

/// Those on the map.
pub fn there(doc: &Document) -> Vec<Sel> {
    doc.tiles.iter().flat_map(|(k, t)| t.tile.objects.iter().filter(|o| is_own(&o.file)).map(|o| Sel::Object(*k, o.id))).collect()
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Made {
    pub turns: usize,
    pub arrows: usize,
    pub signs: usize,
    /// Files new to the catalogue.
    pub files: Vec<String>,
}

/// All of them found and put at once.
#[cfg(test)]
pub fn put(ed: &mut Editor, assets: &mut Assets, ask: &Ask) -> anyhow::Result<Made> {
    let Some(doc) = ed.doc.as_ref() else { return Ok(Made::default()) };
    let found = turns(doc, &assets.roots(), &ask.lines);
    place(ed, assets, ask, found)
}

/// Arrows and signs for the turns `found`, those there before taken away: one step to undo.
pub fn place(ed: &mut Editor, assets: &mut Assets, ask: &Ask, found: Vec<Turn>) -> anyhow::Result<Made> {
    let roots = assets.roots();
    let mut r = Made::default();
    let Some(doc) = ed.doc.as_ref() else { return Ok(r) };
    let all: Vec<Turn> = found.into_iter().filter(|t| ask.straight || t.way != Way::Straight).collect();
    r.turns = all.len();
    let mut things: Vec<(String, DVec3, f64)> = Vec::new();
    let mut taken: Vec<(DVec3, DVec2)> = Vec::new();
    for t in &all {
        if ask.arrows {
            // (over the lane, a little into the junction; two ways from one lane one over the other)
            let at = t.at + (t.on * 5.0).extend(0.0);
            let n = taken.iter().filter(|x| (x.0 - at).length() < 4.0 && x.1.dot(t.on) > 0.7).count();
            taken.push((at, t.on));
            things.push((arrow(&roots.content, t.way, &label(t), 2.9 + n as f32 * 2.9)?, at, roads::heading_of(t.on)));
            r.arrows += 1;
        }
        if ask.signs {
            let (p, on) = t.before;
            let side = roads::right(roads::heading_of(on)) * if doc.global.left_hand_traffic { -1.0 } else { 1.0 };
            let Some((at, heading)) = ed.sign_spot(assets, p.truncate() + side * 3.5, on) else { continue };
            // (one post, one sign: another turn's stands farther back)
            let n = things.iter().filter(|x| (x.1 - at).length() < 1.0).count();
            things.push((sign(t).write_as(&roots.content, SIGN)?, at - (on * 3.0 * n as f64).extend(0.0), heading));
            r.signs += 1;
        }
    }
    r.files = things.iter().map(|t| t.0.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    let mark = ed.history.mark();
    clear(ed);
    if let (Some(doc), false) = (ed.doc.as_mut(), things.is_empty()) {
        ed.history.begin(tr("Arrows of the route", "Arrows of the route"));
        for (file, at, h) in things {
            let k = tile_of(at.truncate());
            if !doc.tiles.contains_key(&k) { continue }
            ed.history.touch_tile(doc, k);
            ed.history.touch_global(doc);
            let id = doc.new_id();
            let (org, up) = (tile_origin(k), at.z - doc.ground(at.truncate()));
            let Some(t) = doc.tiles.get_mut(&k) else { continue };
            t.tile.objects.push(omsi_map::MapObject { file, id, pos: [at.x - org.x, at.y - org.y, if up.abs() > 0.02 { up } else { 0.0 }], rot: [h, 0.0, 0.0], ..Default::default() });
            t.touch_content();
        }
        ed.history.commit();
    }
    ed.history.merge_since(mark, tr("Arrows of the route", "Arrows of the route"));
    Ok(r)
}

/// All of them taken away. How many.
pub fn clear(ed: &mut Editor) -> usize {
    let Some(doc) = ed.doc.as_mut() else { return 0 };
    let all = there(doc);
    if all.is_empty() { return 0 }
    ed.history.begin(tr("Arrows of the route", "Arrows of the route"));
    let mut n = 0;
    for k in all.iter().filter_map(|s| if let Sel::Object(k, _) = s { Some(*k) } else { None }).collect::<BTreeSet<_>>() {
        ed.history.touch_tile(doc, k);
        if let Some(t) = doc.tiles.get_mut(&k) {
            let was = t.tile.objects.len();
            t.tile.objects.retain(|o| !is_own(&o.file));
            n += was - t.tile.objects.len();
            t.touch_content();
        }
    }
    ed.history.commit();
    ed.select(None);
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_told_by_its_angle() {
        let on = DVec2::Y;
        let to = |deg: f64| roads::dir(deg);
        assert_eq!(way(on, to(90.0), 1), Some(Way::Right));
        assert_eq!(way(on, to(-80.0), 1), Some(Way::Left));
        assert_eq!(way(on, to(178.0), 1), Some(Way::Back));
        assert_eq!(way(on, to(20.0), 1), None, "nowhere else to go");
        assert_eq!((way(on, to(20.0), 2), way(on, to(-20.0), 2), way(on, to(3.0), 2)), (Some(Way::KeepRight), Some(Way::KeepLeft), Some(Way::Straight)));
        assert_eq!((short("236 A"), short("Rapido Oeste")), ("236".into(), "Rapido O".into()));
    }

    /// A line that turns twice has an arrow and a sign at each turn, for who comes; put again
    /// they are not doubled, and one undo takes them away.
    #[test]
    fn a_line_that_turns_gets_its_arrows() {
        let (mut ed, mut a, d, _) = crate::editor::photo_street_tests::built("arrows", &crate::editor::photo_street_tests::blocks(openmapper_roadnet::Region::Argentina), true);
        let roots = a.roots();
        // stops round a corner, on the lanes themselves
        let doc = ed.doc.as_ref().unwrap();
        let mut files = Files::new(vec![roots.content.clone(), roots.omsi.clone()]);
        let net = Network::build(doc, &mut files);
        // a street's lane whose junction leads round a corner into another's
        let dir = |p: DVec3, q: DVec3| (q - p).truncate().normalize_or_zero();
        let begins = |l: usize| dir(net.lanes[l].pts[0], net.lanes[l].pts[1]);
        let ways: Vec<(Way, usize, usize, usize)> = net.lanes.iter().enumerate().filter(|(_, x)| x.spline && !x.rail && x.length() > 15.0).flat_map(|(i, x)| x.next.iter().filter(|j| !net.lanes[**j].spline).flat_map(|j| outs(&net, *j).into_iter().filter(|(k, _)| net.lanes[*k].length() > 15.0).filter_map(|(k, out)| way(begins(*j), out, 1).map(|w| (w, i, *j, k))).collect::<Vec<_>>()).collect::<Vec<_>>()).collect();
        println!("ARROWS {} ways that turn", ways.len());
        for (n, want) in [Way::Left, Way::Right].into_iter().enumerate() {
            // two stops round the corner, and a line that goes from one to the other
            let done = ways.iter().filter(|w| w.0 == want).take(60).any(|&(_, i, j, k)| {
                let (from, to) = (net.lanes[i].point_at(net.lanes[i].length() * 0.4), net.lanes[k].point_at(net.lanes[k].length() * 0.6));
                let right = |p: DVec3, l: usize| p.truncate() + roads::right(roads::heading_of(begins(l))) * 4.0;
                let stops = [(right(from, i), "Uno".to_string()), (right(to, k), "Dos".to_string())];
                let part = [from.truncate(), net.lanes[j].pts[0].truncate(), to.truncate()];
                let count = |ed: &Editor| crate::stops::all(ed.doc.as_ref().unwrap()).len();
                let was = count(&ed);
                ed.place_line_stops(&mut a, &stops, &part, crate::stop_model::Kind::Pole, None);
                if count(&ed) != was + 2 { return false }
                let doc = ed.doc.as_mut().unwrap();
                let all = crate::stops::all(doc);
                let near = |p: DVec2| all.iter().min_by(|a, b| (a.at - p).length().total_cmp(&(b.at - p).length())).unwrap().id;
                let two = [near(stops[0].0), near(stops[1].0)];
                let ids: Vec<_> = all.iter().filter_map(|f| crate::selection::object_by_id(doc, f.id).map(|(k, _)| (k, f.id))).collect();
                let entries = crate::timetable::stop_entries(doc, &ids);
                doc.timetable.sync_stops(entries);
                let net = Network::build(doc, &mut files);
                let line = doc.timetable.add_line(["236 A", "166"][n]);
                let (trip, ok) = crate::timetable::route::add_trip(doc, &mut files, &net, &line, &format!("viaje {n}"), &two);
                if ok.is_err() { doc.timetable.lines.retain(|l| l.name != line); doc.timetable.trips.retain(|t| t.name != trip); return false }
                doc.timetable.trip_mut(&trip).unwrap().terminus = ["Laferrere", "Palermo"][n].into();
                true
            });
            assert!(done, "a line that turns {want:?}");
        }
        let doc = ed.doc.as_ref().unwrap();
        let lines: BTreeSet<String> = doc.timetable.trips.iter().map(|t| t.line.clone()).collect();
        let found = turns(doc, &roots, &lines);
        println!("ARROWS {found:?}");
        assert!(found.iter().any(|t| t.way == Way::Left) && found.iter().any(|t| t.way == Way::Right), "{found:?}");
        let count = |ed: &Editor| there(ed.doc.as_ref().unwrap()).len();
        let ask = Ask { lines, arrows: true, signs: true, straight: false };
        let m = put(&mut ed, &mut a, &ask).unwrap();
        println!("ARROWS {m:?}");
        assert!(m.arrows == m.turns && m.signs > 0 && count(&ed) == m.arrows + m.signs, "{m:?}");
        for f in &m.files { let o = a.object_wait(f, 10_000).unwrap_or_else(|| panic!("{f}")); assert!(!o.parts.is_empty()) }
        let again = put(&mut ed, &mut a, &ask).unwrap();
        assert_eq!((again.arrows, count(&ed)), (m.arrows, m.arrows + m.signs), "not doubled");
        if let Ok(out) = std::env::var("LOOK_OUT") {
            ed.set_tool(crate::editor::Tool::Logic);
            ed.select(None);
            for (n, t) in found.iter().filter(|t| matches!(t.way, Way::Left | Way::Right)).take(2).enumerate() {
                let eye = t.at + (t.on * -6.0).extend(1.2);
                crate::editor::look_tests::look(&mut ed, &mut a, &d, &format!("{out}/flecha-{n}.png"), eye, 26.0, roads::heading_of(t.on), 6.0, 11.0);
            }
        }
        ed.undo();
        ed.undo();
        assert_eq!(count(&ed), 0, "undone");
        let _ = std::fs::remove_dir_all(d);
    }
}
