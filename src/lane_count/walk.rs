//! The footway of a road type taken off on a side, its kerb left standing, and given back: as
//! the type it was first made from has it.

use super::*;
use crate::sli::edit::surface_at;

/// The kerb on a side: its line and where its stone ends (outward from the middle), and how high
/// its top lies.
fn kerb(s: &Sli, sg: f64) -> Option<(f64, f64, f64)> {
    let lane = cars(s, sg).first()?.1;
    let z = |x: f64| surface_at(s, x * sg);
    let road = z(lane);
    let near = (0..300).map(|i| lane + i as f64 * 0.05).find(|x| z(*x + 0.05) - z(*x) > 0.02 && z(*x + 0.05) - road > 0.03)? + 0.05;
    let pts = || s.profiles.iter().flat_map(|p| &p.pts).map(|q| (q.x * sg, q.h));
    let edge = pts().map(|p| p.0).filter(|x| (x - near).abs() < 0.08).min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs())).unwrap_or(near);
    let top = z(edge + 0.1);
    // (its stone as it is drawn, else 15 cm)
    let stone = pts().filter(|p| (edge + 0.06..edge + 0.42).contains(&p.0) && (p.1 - top).abs() < 0.04).map(|p| p.0).fold(f64::MAX, f64::min);
    Some((edge, if stone < f64::MAX { stone } else { edge + 0.15 }, top))
}

fn outermost(s: &Sli, sg: f64) -> f64 {
    s.profiles.iter().flat_map(|p| &p.pts).map(|q| q.x * sg).fold(f64::MIN, f64::max)
}

/// A strip's part on the near side of `x` (`inner`), or beyond it. None: nothing of it lies there.
fn part(pts: &[Pnt], sg: f64, x: f64, inner: bool) -> Option<Vec<Pnt>> {
    let here = |p: &Pnt| if inner { p.x * sg <= x + 1e-4 } else { p.x * sg >= x - 1e-4 };
    if pts.iter().all(here) {
        // (what stands on the line itself belongs to the inner side)
        return (inner || pts.iter().any(|p| p.x * sg > x + 1e-4)).then(|| pts.to_vec());
    }
    let (i, at) = cut(pts, sg, x)?;
    let first = here(&pts[0]);
    let v: Vec<Pnt> = if first { pts[..=i].iter().copied().chain([at]).collect() } else { [at].into_iter().chain(pts[i + 1..].iter().copied()).collect() };
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    (v.len() > 1 && hi - lo > 1e-4).then_some(v)
}

/// The road type with no footway on `side`: what lies past the kerb's stone goes, the kerb gets
/// a back. None: there is no kerb, or nothing past it.
pub fn bare(s: &mut Sli, side: Side) -> Option<()> {
    let sg = sign(side);
    let (edge, end, top) = kerb(s, sg)?;
    if outermost(s, sg) < end + 0.15 { return None }
    let (tex, u) = s.profiles.iter().filter(|p| { let xs = || p.pts.iter().map(|q| q.x * sg); xs().fold(f64::MAX, f64::min) < end - 0.02 && xs().fold(f64::MIN, f64::max) > edge + 0.05 && p.pts.iter().any(|q| (q.h - top).abs() < 0.04) }).map(|p| (p.tex, u_at(&p.pts, sg, end))).next()?;
    let v = s.profiles.iter().find(|p| p.tex == tex).map_or(0.0, |p| p.pts[0].v);
    for p in s.profiles.iter_mut() {
        p.v.pts = part(&p.pts, sg, end, true).unwrap_or_default();
    }
    s.profiles.retain(|p| p.pts.len() > 1);
    let (up, down) = (Pnt { x: end * sg, h: top, u, v }, Pnt { x: end * sg, h: top - 0.5, u, v });
    s.profiles.push(El::noted(Profile { tex, pts: if sg > 0.0 { vec![up, down] } else { vec![down, up] } }, "The kerb's back"));
    s.paths.retain(|p| p.kind != 1 || p.x * sg < edge);
    for h in s.heights.iter_mut() {
        let (x0, x1) = (h.x0 * sg, h.x1 * sg);
        let (lo, hi) = (x0.min(x1), x0.max(x1));
        if hi <= end + 1e-4 || lo >= end - 1e-4 { continue }
        let at = h.h0 + (h.h1 - h.h0) * ((end - x0) / (x1 - x0));
        if x1 > x0 { (h.v.x1, h.v.h1) = (end * sg, at) } else { (h.v.x0, h.v.h0) = (end * sg, at) }
    }
    s.heights.retain(|h| (h.x0 * sg).min(h.x1 * sg) < end - 1e-4);
    for q in s.holes.iter_mut().flat_map(|h| h.v.pts.iter_mut()) {
        if q[0] * sg > end - 0.05 { q[0] = (end - 0.05) * sg }
    }
    Some(())
}

/// The footway of `whole` put back on a side with none. None: it has one, or `whole` has not.
pub fn given(s: &mut Sli, whole: &Sli, side: Side) -> Option<()> {
    let sg = sign(side);
    let ((_, end, top), (edge0, end0, _)) = (kerb(s, sg)?, kerb(whole, sg)?);
    if outermost(s, sg) > end + 0.15 || outermost(whole, sg) < end0 + 0.15 { return None }
    let out = |x: f64| x + (end - end0) * sg;
    s.profiles.retain(|p| !(p.pts.iter().all(|q| (q.x * sg - end).abs() < 1e-3) && p.pts.iter().any(|q| q.h < top - 0.3)));
    for p in &whole.profiles {
        let Some(pts) = part(&p.pts, sg, end0, false) else { continue };
        let t = &whole.textures[p.tex].v;
        let tex = s.textures.iter().position(|x| x.v == *t).unwrap_or_else(|| { s.textures.push(El::new(t.clone())); s.textures.len() - 1 });
        s.profiles.push(El::new(Profile { tex, pts: pts.into_iter().map(|q| Pnt { x: out(q.x), ..q }).collect() }));
    }
    for p in whole.paths.iter().filter(|p| p.kind == 1 && p.x * sg > edge0) {
        s.paths.push(El::new(LanePath { x: out(p.x), ..p.v.clone() }));
    }
    for h in &whole.heights {
        let (x0, x1) = (h.x0 * sg, h.x1 * sg);
        if x0.max(x1) <= end0 + 1e-4 { continue }
        let mut n = h.v;
        let at = |x: f64| h.h0 + (h.h1 - h.h0) * ((x - x0) / (x1 - x0));
        if x0 < end0 { (n.x0, n.h0) = (end0 * sg, at(end0)) }
        if x1 < end0 { (n.x1, n.h1) = (end0 * sg, at(end0)) }
        s.heights.push(El::new(Height { x0: out(n.x0), x1: out(n.x1), ..n }));
    }
    for (a, b) in s.holes.iter_mut().zip(&whole.holes) {
        for (q, w) in a.v.pts.iter_mut().zip(&b.pts) {
            if w[0] * sg > end0 - 0.05 { q[0] = out(w[0]) }
        }
    }
    Some(())
}

fn find(roots: &Roots, rel: &str) -> Option<PathBuf> {
    [&roots.content, &roots.omsi].iter().map(|r| omsi_cfg::resolve_path(r, rel)).find(|p| p.is_file())
}

/// The road type `rel` with its footway on `side` taken off, or put back: its relative path, made
/// the first time.
pub fn footway(roots: &Roots, rel: &str, side: Side, off: bool) -> anyhow::Result<String> {
    use crate::i18n::tr;
    if let Some(m) = crate::busway::made(roots, rel) {
        anyhow::ensure!(m.part == crate::busway::Part::Whole, tr("Take the stations off this road first", "Сначала уберите станции с этой дороги"));
        let of = footway(roots, &m.of, side, off)?;
        return Ok(crate::busway::make(roots, &of, &m.look, m.left_hand, m.part)?.rel);
    }
    if let Some(m) = crate::boulevard::made(roots, rel) {
        let of = footway(roots, &m.of, side, off)?;
        return crate::boulevard::make(roots, &of, &m.look, m.left_hand);
    }
    let from = find(roots, rel).ok_or_else(|| anyhow::anyhow!("{rel} is not installed"))?;
    let mut s = Sli::from_bytes(&std::fs::read(&from)?);
    let origin = s.to_text().lines().find_map(|l| l.trim().strip_prefix(ORIGIN)).unwrap_or(rel).to_string();
    std::fs::create_dir_all(roots.content.join("Splines").join("openMapper").join("texture"))?;
    if off {
        bare(&mut s, side).ok_or_else(|| anyhow::anyhow!(tr("There is no kerb with a footway on that side", "There is no kerb with a footway on that side")))?;
    } else {
        let first = find(roots, &origin).filter(|_| origin != rel).ok_or_else(|| anyhow::anyhow!(tr("This street's footway was not taken off here", "This street's footway was not taken off here")))?;
        given(&mut s, &Sli::from_bytes(&std::fs::read(&first)?), side).ok_or_else(|| anyhow::anyhow!(tr("This street's footway was not taken off here", "This street's footway was not taken off here")))?;
        let (t, dir) = (Textures::of(roots, &first), roots.content.join("Splines").join("openMapper").join("texture"));
        for x in &s.textures { t.bring(x.name(), &dir) }
    }
    keep(roots, rel, &from, s, &origin)
}

/// The lanes `old` has and `new` has not, each as it is numbered once those before it are gone.
pub fn gone(roots: &Roots, old: &str, new: &str) -> Vec<Moved> {
    let read = |rel: &str| find(roots, rel).and_then(|p| std::fs::read(p).ok()).map(|b| Sli::from_bytes(&b));
    let (Some(a), Some(b)) = (read(old), read(new)) else { return Vec::new() };
    let mut out: Vec<Moved> = Vec::new();
    for (i, p) in a.paths.iter().enumerate().filter(|(_, p)| p.kind == 1) {
        if !b.paths.iter().any(|q| q.kind == 1 && (q.x - p.x).abs() < 0.02) {
            out.push(Moved { by: 0.0, from: 1e6, gone: Some(i - out.len()) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_footway_goes_and_comes_back() {
        let d = std::env::temp_dir().join(format!("openagus-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let tex = |n: &str| { let p = d.join(n); image::RgbaImage::from_pixel(32, 32, image::Rgba([120, 120, 120, 255])).save(&p).unwrap(); p };
        let roots = Roots { omsi: d.join("omsi"), content: d.join("content") };
        let rel = crate::road_maker::RoadSpec { name: "Calle".into(), roadway_tex: tex("road.png"), footway_tex: tex("walk.png"), ..Default::default() }.write(&roots.content).unwrap();
        let read = |rel: &str| Sli::from_bytes(&std::fs::read(find(&roots, rel).unwrap()).unwrap());
        let whole = read(&rel);
        let (edge, end, top) = kerb(&whole, 1.0).unwrap();
        assert!((0.05..0.42).contains(&(end - edge)), "{edge} {end}");
        let one = footway(&roots, &rel, Side::Right, true).unwrap();
        let both = footway(&roots, &one, Side::Left, true).unwrap();
        let (a, b) = (read(&one), read(&both));
        assert!((outermost(&a, 1.0) - end).abs() < 1e-6 && (outermost(&a, -1.0) - outermost(&whole, -1.0)).abs() < 1e-6);
        assert!((outermost(&b, -1.0) - end).abs() < 1e-3);
        assert!(!b.paths.iter().any(|p| p.kind == 1) && b.paths.iter().filter(|p| p.kind == 0).count() == whole.paths.iter().filter(|p| p.kind == 0).count());
        assert!((surface_at(&b, end - 0.02) - top).abs() < 0.02, "the kerb stands");
        assert_eq!(gone(&roots, &rel, &both).len(), whole.paths.iter().filter(|p| p.kind == 1).count());
        assert!(footway(&roots, &both, Side::Right, true).is_err(), "nothing left to take");
        assert!(footway(&roots, &rel, Side::Right, false).is_err());
        let back = footway(&roots, &footway(&roots, &both, Side::Left, false).unwrap(), Side::Right, false).unwrap();
        let c = read(&back);
        for sg in [1.0, -1.0] {
            assert!((outermost(&c, sg) - outermost(&whole, sg)).abs() < 1e-3);
            for x in [edge - 1.0, edge + 0.1, edge + 1.0, edge + 2.0] { assert!((surface_at(&c, x * sg) - surface_at(&whole, x * sg)).abs() < 1e-3, "{x}") }
        }
        assert_eq!(c.paths.iter().filter(|p| p.kind == 1).count(), whole.paths.iter().filter(|p| p.kind == 1).count());
        let _ = std::fs::remove_dir_all(d);
    }
}
