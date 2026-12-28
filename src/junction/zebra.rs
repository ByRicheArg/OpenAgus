//! Zebra crossings over a junction's arms: the footpath over each, joined to the footways on
//! both sides, and its bars laid on the asphalt.

use super::*;

/// One laid: its middle, the way out of its arm, and the kerbs to the left and right (m).
pub(super) type Zebra = (DVec2, f64, f64, f64);

/// How far in from the arm's end its middle lies, and how long its bars are (m).
const IN: f64 = 2.0;
const LONG: f64 = 3.0;

/// Those of the arms `opts` has them on, a step inside each arm's end (a crossing piece's in its
/// middle), their footpaths added to `recs`.
pub(super) fn walks(arms: &[ArmGeo], lanes: &[LaneEnd], opts: &Options, plan: Option<&crate::signal_plan::Plan>, recs: &mut Vec<PathRec>) -> Vec<Zebra> {
    let mut out = Vec::new();
    for (n, g) in arms.iter().enumerate().filter(|(_, g)| opts.crossing_at(g.out)) {
        let r = roads::right(g.out);
        let mid = g.end.truncate() - roads::dir(g.out) * if opts.mid_crossing { g.end.truncate().length() } else { IN };
        let (a, b) = (mid - r * (g.left_w + 0.5), mid + r * (g.right_w + 0.5));
        if roads::straight(a, b).is_none() {
            continue;
        }
        let z = g.end.z;
        let mut way = vec![DVec3::new(a.x, a.y, z), DVec3::new(b.x, b.y, z)];
        // (and on to the arm's footways either side, where the footways round the corners
        // begin: a crossing ending on the kerb leaves its pedestrians standing there)
        let footway = |end: DVec2, sign: f64| {
            lanes
                .iter()
                .filter(|l| l.arm == n && l.kind == 1 && (l.pos.truncate() - mid).dot(r) * sign > 0.0)
                .min_by(|p, q| (p.pos.truncate() - end).length().total_cmp(&(q.pos.truncate() - end).length()))
                .map(|l| l.pos)
        };
        if let Some(f) = footway(a, -1.0) {
            way.insert(0, f);
        }
        if let Some(f) = footway(b, 1.0) {
            way.push(f);
        }
        let first = recs.len();
        recs.extend(footpath(&way));
        if let Some(p) = plan {
            signals::walk_light(&mut recs[first..], p, n, mid);
        }
        out.push((mid, g.out, g.left_w, g.right_w));
    }
    out
}

/// Their bars: half a metre wide, a metre apart (laid on the roadway's surface, which lies over
/// the roads' lines by their profile). Over a boulevard wide enough to wait on they leave off for
/// a stretch of paving, level with the roadway.
pub(super) fn paint(mesh: &mut Mesh, zebras: &[Zebra], medians: &[&median::Median], tex_dir: &Path) {
    if zebras.is_empty() {
        return;
    }
    let white = tex_dir.join("om_zebra_white.png");
    if !white.exists() {
        let _ = image::RgbaImage::from_pixel(8, 8, image::Rgba([235, 235, 230, 255])).save(&white);
    }
    let mat = mesh.material(Some(white));
    for (mid, out, lw, rw) in zebras {
        let (d, r) = (roads::dir(*out), roads::right(*out));
        let refuge = medians.iter().filter_map(|m| m.refuge(*mid)).filter(|q| { let x = (q.0 - *mid).dot(r); x > -lw && x < *rw && (q.0 - *mid).dot(d).abs() < 0.5 }).map(|q| ((q.0 - *mid).dot(r), q.2)).next();
        if let Some((at, half)) = refuge
            && let Ok(()) = crate::surfaces::keep(tex_dir, "om_paving.png", || crate::surfaces::paving(11))
        {
            let slabs = mesh.material(Some(tex_dir.join("om_paving.png")));
            let from = mesh.verts.len();
            let c = *mid + r * at;
            mesh.paint_strip(c - d * (LONG / 2.0), c + d * (LONG / 2.0), half * 2.0, slabs);
            for v in &mut mesh.verts[from..] {
                let p = DVec2::new(v.0[0], v.0[1]) - c;
                v.2 = [p.dot(r) / 2.4, p.dot(d) / 2.4];
            }
        }
        let mut x = -lw + 0.25;
        while x < rw - 0.25 {
            let c = *mid + r * x;
            if refuge.is_some_and(|(at, half)| (x - at).abs() < half + 0.2) {
                x += 1.0;
                continue;
            }
            mesh.paint_strip(c - d * (LONG / 2.0), c + d * (LONG / 2.0), 0.5, mat);
            x += 1.0;
        }
    }
}
