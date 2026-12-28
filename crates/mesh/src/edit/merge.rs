//! Taking geometry away or joining it: merge, dissolve, delete, fill and bridge.

use super::*;

/// Faces cut where a vertex comes round twice (as merging leaves them), pieces of fewer than
/// three corners dropped.
fn split_repeats(f: Face) -> Vec<Face> {
    let f = dedup_corners(f);
    let n = f.verts.len();
    for i in 0..n {
        if let Some(j) = (i + 1..n).find(|&j| f.verts[j] == f.verts[i]) {
            let a = face_like(f.verts[i..j].to_vec(), f.uvs[i..j].to_vec(), &f);
            let b = face_like(f.verts[j..].iter().chain(&f.verts[..i]).copied().collect(), f.uvs[j..].iter().chain(&f.uvs[..i]).copied().collect(), &f);
            return split_repeats(a).into_iter().chain(split_repeats(b)).collect();
        }
    }
    if n >= 3 {
        vec![f]
    } else {
        Vec::new()
    }
}

/// A face's corners turned to start at its lowest vertex.
fn canonical(verts: &[u32]) -> Vec<u32> {
    let at = verts.iter().enumerate().min_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
    verts[at..].iter().chain(&verts[..at]).copied().collect()
}

/// Renumber vertices by `map` (several onto one to merge them), then tidy the faces: corners
/// that come together go, faces that pinch are cut apart, faces left back to back on the same
/// corners go both, copies of a face go.
fn apply_vertex_map(mesh: &mut Mesh, map: &[u32]) {
    mesh.remap(map);
    let faces: Vec<Face> = std::mem::take(&mut mesh.faces).into_iter().flat_map(split_repeats).collect();
    let keys: Vec<Vec<u32>> = faces.iter().map(|f| canonical(&f.verts)).collect();
    let mut by_key: HashMap<Vec<u32>, Vec<usize>> = HashMap::new();
    for (i, k) in keys.iter().enumerate() {
        by_key.entry(k.clone()).or_default().push(i);
    }
    let mut drop = vec![false; faces.len()];
    for (i, f) in faces.iter().enumerate() {
        if drop[i] {
            continue;
        }
        if by_key.get(&keys[i]).is_some_and(|l| l.iter().any(|&j| j < i && !drop[j])) {
            drop[i] = true;
            continue;
        }
        let rev: Vec<u32> = f.verts.iter().rev().copied().collect();
        if let Some(&j) = by_key.get(&canonical(&rev)).and_then(|l| l.iter().find(|&&j| j != i && !drop[j])) {
            drop[i] = true;
            drop[j] = true;
        }
    }
    mesh.faces = faces.into_iter().zip(drop).filter(|(_, d)| !d).map(|(f, _)| f).collect();
    prune_marks(mesh);
}

/// Merge (M): the selected vertices into one (each connected piece into one with
/// `Collapse`); the merged vertices are selected after.
pub fn merge(mesh: &mut Mesh, sel: &Selection, at: MergeAt) -> Selection {
    let verts = sel_verts(mesh, sel);
    if verts.is_empty() {
        return Selection::default();
    }
    let groups: Vec<Vec<u32>> = if at == MergeAt::Collapse {
        let mut root: HashMap<u32, u32> = verts.iter().map(|&v| (v, v)).collect();
        fn find(root: &mut HashMap<u32, u32>, v: u32) -> u32 {
            let r = root[&v];
            if r == v {
                return v;
            }
            let top = find(root, r);
            root.insert(v, top);
            top
        }
        for (a, b) in mesh.edges() {
            if verts.contains(&a) && verts.contains(&b) {
                let (ra, rb) = (find(&mut root, a), find(&mut root, b));
                root.insert(ra.max(rb), ra.min(rb));
            }
        }
        let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &v in &verts {
            let r = find(&mut root, v);
            groups.entry(r).or_default().push(v);
        }
        groups.into_values().collect()
    } else {
        vec![verts.iter().copied().collect()]
    };
    let mut map: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    let mut targets = Vec::new();
    for g in groups {
        let mean = g.iter().map(|&v| mesh.positions[v as usize]).sum::<Vec3>() / g.len() as f32;
        let (first, last) = (g[0], g[g.len() - 1]);
        let (t, p) = match at {
            MergeAt::Center | MergeAt::Collapse => (first, mean),
            MergeAt::First => (first, mesh.positions[first as usize]),
            MergeAt::Last => (last, mesh.positions[last as usize]),
            MergeAt::Cursor(c) => (first, c),
        };
        mesh.positions[t as usize] = p;
        for v in g {
            map[v as usize] = t;
        }
        targets.push(t);
    }
    apply_vertex_map(mesh, &map);
    let map = compact(mesh);
    Selection::from_verts(mesh, targets.into_iter().filter_map(|t| mapped(&map, t)).collect::<Vec<_>>())
}

/// Merge by distance: selected vertices closer than `distance` to each other become one.
/// How many went (the vertices are renumbered: select again after).
pub fn merge_by_distance(mesh: &mut Mesh, sel: &Selection, distance: f32) -> usize {
    let verts: Vec<u32> = sel_verts(mesh, sel).into_iter().collect();
    if verts.len() < 2 {
        return 0;
    }
    let pts: Vec<Vec3> = verts.iter().map(|&v| mesh.positions[v as usize]).collect();
    let sub = crate::weld_map(&pts, distance.max(0.0));
    let mut map: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    let mut gone = 0;
    for (i, &v) in verts.iter().enumerate() {
        map[v as usize] = verts[sub[i] as usize];
        gone += usize::from(sub[i] as usize != i);
    }
    if gone > 0 {
        apply_vertex_map(mesh, &map);
        compact(mesh);
    }
    gone
}

/// The faces round a vertex joined into one polygon without it (none when they do not make
/// one simple polygon).
fn joined_round(mesh: &Mesh, fan: &Fan) -> Option<Face> {
    let n = fan.corners.len();
    let mut verts = Vec::new();
    let mut uvs = Vec::new();
    for (k, i) in (0..n).rev().enumerate() {
        let (f, c) = fan.corners[i];
        let face = &mesh.faces[f];
        let m = face.verts.len();
        // the corners after the vertex round to the one before it; all but the last, which
        // starts the next face, except for the last face of an open fan
        let take = if !fan.closed && k == n - 1 { m - 1 } else { m - 2 };
        for s in 1..=take {
            verts.push(face.verts[(c + s) % m]);
            uvs.push(face.uvs[(c + s) % m]);
        }
    }
    let distinct: HashSet<u32> = verts.iter().copied().collect();
    (verts.len() >= 3 && distinct.len() == verts.len()).then(|| face_like(verts, uvs, &mesh.faces[fan.corners[0].0]))
}

/// The vertices joined to `v` through the faces round it.
fn face_neighbours(mesh: &Mesh, around: &[usize], v: u32) -> BTreeSet<u32> {
    around
        .iter()
        .flat_map(|&f| {
            let face = &mesh.faces[f];
            let c = face.verts.iter().position(|&x| x == v).unwrap_or(0);
            [prev_vert(face, c), next_vert(face, c)]
        })
        .collect()
}

/// Take out a vertex lying between just two edges (its two edges become one), unless a face
/// would drop below three corners or its two neighbours are joined already.
fn drop_between(mesh: &mut Mesh, around: &[usize], v: u32) {
    let nb = face_neighbours(mesh, around, v);
    let [a, b] = nb.iter().copied().collect::<Vec<_>>()[..] else { return };
    if around.is_empty() || around.iter().any(|&f| mesh.faces[f].verts.len() <= 3) || mesh.faces.iter().any(|f| f.edges().any(|e| e == (a, b) || e == (b, a))) {
        return;
    }
    for &f in around {
        let face = &mut mesh.faces[f];
        if let Some(c) = face.verts.iter().position(|&x| x == v) {
            face.verts.remove(c);
            face.uvs.remove(c);
        }
    }
}

/// Dissolve vertices: each selected vertex goes, the faces round it joined into one (a vertex
/// between just two edges only leaves the faces). The joined faces are selected after.
pub fn dissolve_vertices(mesh: &mut Mesh, sel: &Selection) -> Selection {
    let verts = sel_verts(mesh, sel);
    let mut made: Vec<bool> = vec![false; mesh.faces.len()];
    for v in verts {
        let vf = mesh.vertex_faces();
        let around = &vf[v as usize];
        if around.is_empty() {
            continue;
        }
        if face_neighbours(mesh, around, v).len() == 2 {
            drop_between(mesh, around, v);
            continue;
        }
        let dir = directed(mesh);
        let Some(fan) = fan(mesh, &dir, &vf, v) else { continue };
        let Some(joined) = joined_round(mesh, &fan) else { continue };
        let gone: HashSet<usize> = fan.corners.iter().map(|c| c.0).collect();
        let old = std::mem::take(&mut mesh.faces);
        let old_made = std::mem::take(&mut made);
        for (i, (f, m)) in old.into_iter().zip(old_made).enumerate() {
            if !gone.contains(&i) {
                mesh.faces.push(f);
                made.push(m);
            }
        }
        mesh.faces.push(joined);
        made.push(true);
    }
    compact(mesh);
    Selection::from_faces(mesh, made.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i).collect::<Vec<_>>())
}

/// A polygon's spikes (a corner whose neighbours are the same vertex) and repeated corners
/// taken out.
fn despike(mut verts: Vec<u32>, mut uvs: Vec<Vec2>) -> (Vec<u32>, Vec<Vec2>) {
    loop {
        let n = verts.len();
        if n < 3 {
            return (verts, uvs);
        }
        let hit = (0..n).find(|&i| verts[i] == verts[(i + 1) % n]).map(|i| vec![(i + 1) % n]).or_else(|| (0..n).find(|&i| verts[(i + n - 1) % n] == verts[(i + 1) % n]).map(|i| vec![i, (i + 1) % n]));
        let Some(mut drop) = hit else { return (verts, uvs) };
        drop.sort_unstable_by(|a, b| b.cmp(a));
        for i in drop {
            verts.remove(i);
            uvs.remove(i);
        }
    }
}

/// Dissolve edges: the two faces on each selected edge joined into one; vertices left between
/// just two edges go too. The joined faces are selected after.
pub fn dissolve_edges(mesh: &mut Mesh, sel: &Selection) -> Selection {
    let edges = sel_edges(mesh, sel);
    let mut made: Vec<bool> = vec![false; mesh.faces.len()];
    let mut touched = BTreeSet::new();
    for &(a, b) in &edges {
        let dir = directed(mesh);
        let (Some(&fa), Some(&fb)) = (dir.get(&(a, b)), dir.get(&(b, a))) else { continue };
        if fa == fb {
            continue;
        }
        let (f, g) = (&mesh.faces[fa], &mesh.faces[fb]);
        let (Some(ia), Some(ib)) = (f.verts.iter().position(|&x| x == b), g.verts.iter().position(|&x| x == a)) else { continue };
        // fa from b round to a, then fb from a round to b, without the ends again
        let (n, m) = (f.verts.len(), g.verts.len());
        let mut verts: Vec<u32> = (0..n).map(|s| f.verts[(ia + s) % n]).collect();
        let mut uvs: Vec<Vec2> = (0..n).map(|s| f.uvs[(ia + s) % n]).collect();
        verts.extend((1..m - 1).map(|s| g.verts[(ib + s) % m]));
        uvs.extend((1..m - 1).map(|s| g.uvs[(ib + s) % m]));
        let (verts, uvs) = despike(verts, uvs);
        let distinct: HashSet<u32> = verts.iter().copied().collect();
        if verts.len() < 3 || distinct.len() != verts.len() {
            continue;
        }
        mesh.faces[fa] = face_like(verts, uvs, f);
        made[fa] = true;
        mesh.faces.remove(fb);
        made.remove(fb);
        touched.extend([a, b]);
    }
    for v in touched {
        let vf = mesh.vertex_faces();
        if let Some(around) = vf.get(v as usize) {
            drop_between(mesh, around, v);
        }
    }
    compact(mesh);
    Selection::from_faces(mesh, made.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i).collect::<Vec<_>>())
}

/// Dissolve faces: each connected piece of selected faces joined into one polygon (pieces
/// with a hole or no boundary stay). The joined faces are selected after.
pub fn dissolve_faces(mesh: &mut Mesh, sel: &Selection) -> Selection {
    let faces = sel_faces(mesh, sel);
    let mut joined: Vec<(BTreeSet<usize>, Face)> = Vec::new();
    for piece in edge_pieces(mesh, &faces) {
        if piece.len() < 2 {
            continue;
        }
        let (boundary, _) = region_boundary(mesh, &piece);
        let edges: Vec<(u32, u32)> = boundary.iter().map(|&(a, b, _)| (a, b)).collect();
        let loops = chains(&edges);
        let [(ref lp, true)] = loops[..] else { continue };
        if lp.len() != edges.len() {
            continue;
        }
        let corner_uv: HashMap<u32, Vec2> = boundary
            .iter()
            .map(|&(a, _, f)| {
                let face = &mesh.faces[f];
                (a, face.uvs[face.verts.iter().position(|&x| x == a).unwrap_or(0)])
            })
            .collect();
        let first = *piece.iter().next().unwrap_or(&0);
        let uvs = lp.iter().map(|v| corner_uv.get(v).copied().unwrap_or_default()).collect();
        joined.push((piece, face_like(lp.clone(), uvs, &mesh.faces[first])));
    }
    let gone: HashSet<usize> = joined.iter().flat_map(|(p, _)| p.iter().copied()).collect();
    let old = std::mem::take(&mut mesh.faces);
    mesh.faces = old.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, f)| f).collect();
    let first = mesh.faces.len();
    mesh.faces.extend(joined.into_iter().map(|(_, f)| f));
    let n = mesh.faces.len();
    compact(mesh);
    Selection::from_faces(mesh, first..n)
}

/// The selected faces that lie in one plane and touch made one large face each such patch, with
/// no points left along its straight sides. They need not share vertices or whole edges (a
/// wall's storeys, windows and panels made each on its own do not). A picture that ran on over
/// them runs on; else the patch shows what its largest face did. A patch round a hole stays as
/// it is. Gives the large faces (selected), and how many of those chosen were left as they were.
pub fn join_faces(mesh: &mut Mesh, sel: &Selection) -> (Selection, usize) {
    use glam::DVec2;
    let mut left: Vec<usize> = sel_faces(mesh, sel).into_iter().filter(|f| mesh.face_normal(*f).length_squared() > 0.5).collect();
    let chosen = left.len();
    let mut gone: HashSet<usize> = HashSet::new();
    let mut made: Vec<Face> = Vec::new();
    left.sort_by(|a, b| mesh.face_area(*b).total_cmp(&mesh.face_area(*a)));
    while !left.is_empty() {
        // those in the plane of the largest left, on it as (right, up)
        let seed = left[0];
        let n = mesh.face_normal(seed).as_dvec3().normalize();
        let origin = mesh.positions[mesh.faces[seed].verts[0] as usize].as_dvec3();
        let right = if n.z.abs() < 0.9 { glam::DVec3::Z.cross(n).normalize() } else { glam::DVec3::Y.cross(n).normalize() };
        let up = n.cross(right);
        let at = |v: u32| { let d = mesh.positions[v as usize].as_dvec3() - origin; DVec2::new(d.dot(right), d.dot(up)) };
        let (group, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|f| mesh.face_normal(**f).as_dvec3().dot(n) > 0.9995 && mesh.faces[**f].verts.iter().all(|v| (mesh.positions[*v as usize].as_dvec3() - origin).dot(n).abs() < 0.012));
        left = rest;
        if group.len() < 2 {
            continue;
        }
        // their points, those on one another as one
        let mut pts: Vec<(DVec2, u32)> = Vec::new();
        let rings: Vec<Vec<usize>> = group.iter().map(|f| {
            let mut r: Vec<usize> = Vec::new();
            for v in &mesh.faces[*f].verts {
                let p = at(*v);
                let i = pts.iter().position(|q| q.0.distance(p) < 0.004).unwrap_or_else(|| { pts.push((p, *v)); pts.len() - 1 });
                if r.last() != Some(&i) && r.first() != Some(&i) { r.push(i) }
            }
            r
        }).collect();
        // their sides, cut where another's corner lies on them; what two share is inside
        let mut sides: BTreeSet<(usize, usize)> = BTreeSet::new();
        for r in &rings {
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                let (pa, d) = (pts[a].0, pts[b].0 - pts[a].0);
                let long = d.length();
                if long < 1e-6 { continue }
                let mut on: Vec<(f64, usize)> = (0..pts.len()).filter(|i| *i != a && *i != b).filter_map(|i| { let q = pts[i].0 - pa; let t = q.dot(d) / long; (t > 0.004 && t < long - 0.004 && (q.perp_dot(d) / long).abs() < 0.004).then_some((t, i)) }).collect();
                on.sort_by(|x, y| x.0.total_cmp(&y.0));
                let mut from = a;
                for to in on.into_iter().map(|o| o.1).chain([b]) {
                    if from != to && !sides.remove(&(to, from)) { sides.insert((from, to)); }
                    from = to;
                }
            }
        }
        // round their outlines (where two patches touch at a corner, each closes on its own)
        let mut loops: Vec<Vec<usize>> = Vec::new();
        while let Some(first) = sides.pop_first() {
            let mut lp = vec![first.0];
            let mut e = first;
            loop {
                if e.1 == lp[0] { break }
                lp.push(e.1);
                let d = pts[e.1].0 - pts[e.0].0;
                let next = sides.range((e.1, 0)..(e.1 + 1, 0)).copied().max_by(|x, y| { let t = |s: &(usize, usize)| d.angle_to(pts[s.1].0 - pts[s.0].0); t(x).total_cmp(&t(y)) });
                let Some(x) = next else { lp.clear(); break };
                sides.remove(&x);
                e = x;
                if lp.len() > pts.len() * 2 { lp.clear(); break }
            }
            if lp.len() > 2 { loops.push(lp) }
        }
        let area = |l: &[usize]| (0..l.len()).map(|i| pts[l[i]].0.perp_dot(pts[l[(i + 1) % l.len()]].0)).sum::<f64>() * 0.5;
        let within = |p: DVec2, l: &[usize]| (0..l.len()).filter(|i| { let (a, b) = (pts[l[*i]].0, pts[l[(i + 1) % l.len()]].0); (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x }).count() % 2 == 1;
        let middle = |f: usize| { let v = &mesh.faces[f].verts; let t = mesh.triangulate_face(f); let t = t.iter().copied().max_by(|x, y| { let a = |t: &[usize; 3]| (at(v[t[1]]) - at(v[t[0]])).perp_dot(at(v[t[2]]) - at(v[t[0]])).abs(); a(x).total_cmp(&a(y)) }).unwrap_or([0; 3]); (at(v[t[0]]) + at(v[t[1]]) + at(v[t[2]])) / 3.0 };
        for l in loops.iter().filter(|l| area(l) > 1e-5) {
            let of: Vec<usize> = group.iter().copied().filter(|f| within(middle(*f), l)).collect();
            // (faces on top of one another, or a hole in the middle: not one face)
            let whole: f64 = of.iter().map(|f| mesh.face_area(*f) as f64).sum();
            if of.len() < 2 || (whole - area(l)).abs() > 0.004 * whole + 1e-3 {
                continue;
            }
            // no points along its straight sides
            let mut ring = l.clone();
            loop {
                let k = ring.len();
                let Some(i) = (0..k).find(|i| { let (a, b, c) = (pts[ring[(i + k - 1) % k]].0, pts[ring[*i]].0, pts[ring[(i + 1) % k]].0); let d = c - a; k > 3 && ((b - a).perp_dot(d) / d.length().max(1e-9)).abs() < 0.003 && (b - a).dot(c - b) > 0.0 }) else { break };
                ring.remove(i);
            }
            // the picture: how the largest face's lies on it, if the others' go on from it
            let big = of.iter().copied().max_by(|a, b| mesh.face_area(*a).total_cmp(&mesh.face_area(*b))).unwrap_or(of[0]);
            let face = &mesh.faces[big];
            let lie = mesh.triangulate_face(big).into_iter().filter_map(|t| {
                let [p, q, r] = t.map(|k| at(face.verts[k]));
                let [a, b, c] = t.map(|k| face.uvs[k].as_dvec2());
                let det = (q - p).perp_dot(r - p);
                (det.abs() > 1e-6).then_some((det.abs(), move |x: DVec2| { let d = x - p; let (s, t) = (d.perp_dot(r - p) / det, (q - p).perp_dot(d) / det); a + (b - a) * s + (c - a) * t }))
            }).max_by(|x, y| x.0.total_cmp(&y.0)).map(|x| x.1);
            let runs_on = |f: &dyn Fn(DVec2) -> DVec2| of.iter().all(|g| mesh.faces[*g].material == face.material && mesh.faces[*g].verts.iter().zip(&mesh.faces[*g].uvs).all(|(v, uv)| f(at(*v)).distance(uv.as_dvec2()) < 0.004));
            let uvs: Vec<Vec2> = match &lie {
                Some(f) if runs_on(f) => ring.iter().map(|i| f(pts[*i].0).as_vec2()).collect(),
                _ => {
                    let box_of = |p: &[DVec2]| p.iter().fold((DVec2::MAX, DVec2::MIN), |b, q| (b.0.min(*q), b.1.max(*q)));
                    let (lo, hi) = box_of(&ring.iter().map(|i| pts[*i].0).collect::<Vec<_>>());
                    let (a, b) = box_of(&face.verts.iter().map(|v| at(*v)).collect::<Vec<_>>());
                    let k = (b - a) / (hi - lo).max(DVec2::splat(1e-6));
                    ring.iter().map(|i| { let p = a + (pts[*i].0 - lo) * k; lie.as_ref().map_or(DVec2::ZERO, |f| f(p)).as_vec2() }).collect()
                }
            };
            made.push(face_like(ring.iter().map(|i| pts[*i].1).collect(), uvs, face));
            gone.extend(of);
        }
    }
    if made.is_empty() {
        return (sel.clone(), chosen);
    }
    let old = std::mem::take(&mut mesh.faces);
    mesh.faces = old.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, f)| f).collect();
    let first = mesh.faces.len();
    mesh.faces.extend(made);
    let n = mesh.faces.len();
    compact(mesh);
    (Selection::from_faces(mesh, first..n), chosen - gone.len())
}

/// What [`delete`] takes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Delete {
    /// The selected vertices and every face on them.
    Vertices,
    /// The selected edges and every face on them.
    Edges,
    /// The selected faces and the vertices only they used.
    Faces,
    /// The selected faces only: their vertices stay (selected).
    OnlyFaces,
}

/// Delete (X).
pub fn delete(mesh: &mut Mesh, sel: &Selection, what: Delete) -> Selection {
    let gone: Vec<bool> = match what {
        Delete::Vertices => {
            let verts = sel_verts(mesh, sel);
            mesh.faces.iter().map(|f| f.verts.iter().any(|v| verts.contains(v))).collect()
        }
        Delete::Edges => {
            let edges = sel_edges(mesh, sel);
            mesh.faces.iter().map(|f| f.edges().any(|(a, b)| edges.contains(&edge_key(a, b)))).collect()
        }
        Delete::Faces | Delete::OnlyFaces => {
            let faces = sel_faces(mesh, sel);
            (0..mesh.faces.len()).map(|f| faces.contains(&f)).collect()
        }
    };
    let mut freed = BTreeSet::new();
    let old = std::mem::take(&mut mesh.faces);
    for (f, g) in old.into_iter().zip(gone) {
        if g {
            freed.extend(f.verts.iter().copied());
        } else {
            mesh.faces.push(f);
        }
    }
    if what == Delete::OnlyFaces {
        prune_marks(mesh);
        return Selection::from_verts(mesh, freed);
    }
    compact(mesh);
    Selection::default()
}

/// The vertices among these on an open edge or on no face: those a new face can use.
fn open_verts(mesh: &Mesh, ef: &HashMap<(u32, u32), Vec<usize>>, verts: &BTreeSet<u32>) -> BTreeSet<u32> {
    let mut on_face = vec![false; mesh.positions.len()];
    let mut open = vec![false; mesh.positions.len()];
    for f in &mesh.faces {
        for (a, b) in f.edges() {
            on_face[a as usize] = true;
            if ef.get(&edge_key(a, b)).is_some_and(|l| l.len() == 1) {
                open[a as usize] = true;
                open[b as usize] = true;
            }
        }
    }
    verts.iter().copied().filter(|&v| open[v as usize] || !on_face[v as usize]).collect()
}

/// Fill (F): a face over each loop of selected boundary edges, or else over the selected
/// vertices on open edges (or on no face) in order round their middle; two vertices of one
/// face are joined across it instead. The new faces are selected after.
pub fn fill(mesh: &mut Mesh, sel: &Selection) -> Selection {
    let verts = sel_verts(mesh, sel);
    if verts.len() == 2 {
        let (a, b) = (verts.first().copied().unwrap_or(0), verts.last().copied().unwrap_or(0));
        if mesh.faces.iter().any(|f| f.verts.contains(&a) && f.verts.contains(&b)) {
            return connect(mesh, sel);
        }
    }
    let ef = mesh.edge_faces();
    let dir = directed(mesh);
    let rim: Vec<(u32, u32)> = sel_edges(mesh, sel).into_iter().filter(|e| ef.get(e).is_some_and(|l| l.len() == 1)).map(|(a, b)| if dir.contains_key(&(a, b)) { (b, a) } else { (a, b) }).collect();
    let loops: Vec<Vec<u32>> = chains(&rim).into_iter().filter(|(l, closed)| *closed && l.len() >= 3).map(|(l, _)| l).collect();
    let like = |v: u32| mesh.faces.iter().find(|f| f.verts.contains(&v)).cloned().unwrap_or_default();
    let open = open_verts(mesh, &ef, &verts);
    let mut new_faces = Vec::new();
    if !loops.is_empty() {
        for lp in loops {
            new_faces.push(planar_face(mesh, lp.clone(), &like(lp[0])));
        }
    } else if open.len() >= 3 {
        let verts = open;
        let pts: Vec<Vec3> = verts.iter().map(|&v| mesh.positions[v as usize]).collect();
        let c = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        // the plane's normal: the largest cross product of two spokes from the middle
        let mut n = Vec3::ZERO;
        for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                let x = (pts[i] - c).cross(pts[j] - c);
                if x.length_squared() > n.length_squared() {
                    n = x;
                }
            }
        }
        let n = if n == Vec3::ZERO { Vec3::Z } else { n.normalize() };
        let u = n.any_orthonormal_vector();
        let w = n.cross(u);
        let mut order: Vec<u32> = verts.iter().copied().collect();
        order.sort_by(|&a, &b| {
            let (pa, pb) = (mesh.positions[a as usize] - c, mesh.positions[b as usize] - c);
            pa.dot(w).atan2(pa.dot(u)).total_cmp(&pb.dot(w).atan2(pb.dot(u)))
        });
        // agree with faces along its edges, or else face away from the mesh's middle
        let k = order.len();
        let votes: i32 = (0..k).map(|i| (order[i], order[(i + 1) % k])).map(|(a, b)| i32::from(dir.contains_key(&(b, a))) - i32::from(dir.contains_key(&(a, b)))).sum();
        let mid = mesh.positions.iter().copied().sum::<Vec3>() / mesh.positions.len().max(1) as f32;
        if votes < 0 || (votes == 0 && n.dot(c - mid) < 0.0) {
            order.reverse();
        }
        new_faces.push(planar_face(mesh, order.clone(), &like(order[0])));
    }
    let first = mesh.faces.len();
    mesh.faces.extend(new_faces);
    Selection::from_faces(mesh, first..mesh.faces.len())
}

/// Bridge edge loops: two selected boundary loops (or open chains) joined by a band of quads,
/// with triangles where their vertex counts differ. Selected faces are deleted first and the
/// boundaries they leave bridged. The new faces are selected after.
pub fn bridge_loops(mesh: &mut Mesh, sel: &Selection) -> Selection {
    let faces = sel_faces(mesh, sel);
    // each loop runs its edges the way the faces beside it (that stay) do
    let rim: Vec<(u32, u32)> = if !faces.is_empty() {
        region_boundary(mesh, &faces).0.into_iter().map(|(a, b, _)| (b, a)).collect()
    } else {
        let ef = mesh.edge_faces();
        let dir = directed(mesh);
        sel_edges(mesh, sel).into_iter().filter(|e| ef.get(e).is_some_and(|l| l.len() == 1)).map(|(a, b)| if dir.contains_key(&(a, b)) { (a, b) } else { (b, a) }).collect()
    };
    let loops = chains(&rim);
    let [(a, closed), (b, closed_b)] = &loops[..] else { return kept(mesh, sel) };
    if closed != closed_b {
        return kept(mesh, sel);
    }
    let (a, closed) = (a.clone(), *closed);
    let like = faces.iter().next().map(|&f| mesh.faces[f].clone()).or_else(|| mesh.faces.iter().find(|f| f.verts.contains(&a[0])).cloned()).unwrap_or_default();
    if !faces.is_empty() {
        let old = std::mem::take(&mut mesh.faces);
        mesh.faces = old.into_iter().enumerate().filter(|(i, _)| !faces.contains(i)).map(|(_, f)| f).collect();
    }
    let p = |v: u32| mesh.positions[v as usize];
    let centre = |l: &[u32]| l.iter().map(|&v| p(v)).sum::<Vec3>() / l.len() as f32;
    let loop_normal = |l: &[u32]| polygon_normal(&l.iter().map(|&v| p(v)).collect::<Vec<_>>());
    // b runs against a when the two face each other; turn it to run alongside
    let mut bp: Vec<u32> = b.iter().rev().copied().collect();
    let mut turned = false;
    if closed {
        if loop_normal(&a).dot(loop_normal(&bp)) < 0.0 {
            bp.reverse();
            turned = true;
        }
        let (ca, cb) = (centre(&a), centre(&bp));
        let cost = |o: usize| -> f32 {
            if a.len() == bp.len() {
                (0..a.len()).map(|i| ((p(a[i]) - ca) - (p(bp[(i + o) % bp.len()]) - cb)).length_squared()).sum()
            } else {
                ((p(a[0]) - ca).normalize_or_zero() - (p(bp[o]) - cb).normalize_or_zero()).length_squared()
            }
        };
        let best = (0..bp.len()).min_by(|&x, &y| cost(x).total_cmp(&cost(y))).unwrap_or(0);
        bp.rotate_left(best);
    } else {
        let (a0, a1, b0, b1) = (p(a[0]), p(a[a.len() - 1]), p(bp[0]), p(bp[bp.len() - 1]));
        if a0.distance(b0) + a1.distance(b1) > a0.distance(b1) + a1.distance(b0) {
            bp.reverse();
            turned = true;
        }
    }
    // walk both by length along them, a quad where they step together, a triangle elsewhere
    let along_len = |l: &[u32]| -> Vec<f32> {
        let k = if closed { l.len() } else { l.len() - 1 };
        let mut t = vec![0.0];
        for i in 0..k {
            let d = p(l[i]).distance(p(l[(i + 1) % l.len()]));
            t.push(t[i] + d);
        }
        let total = t[k].max(1e-12);
        t.iter().map(|x| x / total).collect()
    };
    let (ta, tb) = (along_len(&a), along_len(&bp));
    let (ea, eb) = (ta.len() - 1, tb.len() - 1);
    let av = |i: usize| a[i % a.len()];
    let bv = |j: usize| bp[j % bp.len()];
    let (mut i, mut j) = (0, 0);
    let mut new_faces: Vec<Vec<u32>> = Vec::new();
    while i < ea || j < eb {
        let both = i < ea && j < eb;
        if both && (ea == eb || (ta[i + 1] - tb[j + 1]).abs() <= 0.25 * ((ta[i + 1] - ta[i]) + (tb[j + 1] - tb[j]))) {
            new_faces.push(vec![av(i + 1), av(i), bv(j), bv(j + 1)]);
            i += 1;
            j += 1;
        } else if j >= eb || (i < ea && ta[i + 1] <= tb[j + 1]) {
            new_faces.push(vec![av(i + 1), av(i), bv(j)]);
            i += 1;
        } else {
            new_faces.push(vec![av(i), bv(j), bv(j + 1)]);
            j += 1;
        }
    }
    let first = mesh.faces.len();
    for verts in new_faces {
        let distinct: HashSet<u32> = verts.iter().copied().collect();
        if distinct.len() == verts.len() {
            let f = planar_face(mesh, verts, &like);
            mesh.faces.push(f);
        }
    }
    let n = mesh.faces.len();
    // which way the band faces: along the faces beside it; between loose loops, away from the
    // line through their middles
    let ef = mesh.edge_faces();
    let has_faces = |l: &[u32]| (0..l.len()).any(|k| ef.get(&edge_key(l[k], l[(k + 1) % l.len()])).is_some_and(|f| f.iter().any(|&g| g < first)));
    let (fa, fb) = (has_faces(&a), has_faces(&bp));
    let flip = if !fa && fb {
        turned
    } else if !fa && !fb {
        let (ca, axis) = (centre(&a), (centre(&bp) - centre(&a)).normalize_or_zero());
        let out: f32 = (first..n)
            .map(|f| {
                let c = mesh.face_center(f) - ca;
                mesh.face_normal(f).dot(c - axis * c.dot(axis))
            })
            .sum();
        out < 0.0
    } else {
        false
    };
    if flip {
        for f in first..n {
            mesh.faces[f].reverse();
        }
    }
    compact(mesh);
    Selection::from_faces(mesh, first..n)
}
