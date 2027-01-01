//! A light copy of a vehicle that is installed, for the AI and for standing in a depot: only
//! what is seen of it from outside (body, doors, wheels, mirrors), its windows black so that
//! nobody misses what was inside, fewer triangles and smaller pictures, its own paint. The
//! vehicle itself is read and never changed.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Vec2, Vec3};
use openmapper_mesh::{Face, Material, Mesh};
use omsi_sim::{SimClock, VehicleHost, VehicleInstance, VehicleType};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::install::Roots;

/// The copies' folder, beside the others' in the content folder.
pub const FOLDER: &str = "Vehicles\\OpenAgus_IA";
/// The same standing still, as objects.
pub const STILL: &str = "Sceneryobjects\\OpenAgus_Colectivos";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Options {
    /// The most triangles of the body: a model with no more of them is left as it was made.
    pub triangles: usize,
    /// The longer side of a picture at most (pixels).
    pub pictures: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { triangles: 120_000, pictures: 2048 }
    }
}

/// What the copy saves.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Saved {
    pub triangles: (usize, usize),
    /// Bytes of pictures on the graphics card.
    pub pictures: (u64, u64),
}

struct Wheel {
    mesh: Mesh,
    variable: String,
    centre: Vec3,
}

/// The copy, before it is written.
pub struct Light {
    ty: Arc<VehicleType>,
    body: Mesh,
    wheels: Vec<Wheel>,
    /// Each material's picture: the windows' first.
    pictures: Vec<image::RgbaImage>,
    pub saved: Saved,
    pub paint: Option<String>,
    /// What is coupled behind it (the rear of an articulated bus), whether that is turned round,
    /// and how far back its middle lies.
    behind: Option<Box<(Light, bool, f32)>>,
}

/// A triangle of the vehicle, with what it is painted with.
struct Tri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    material: u32,
}

/// The names of the paints a vehicle has.
/// (Reads the vehicle: see [`paints_soon`] for the window.)
pub fn paints(roots: &Roots, rel: &str) -> Vec<String> {
    if rel.eq_ignore_ascii_case(crate::ugarte::REL) { return crate::ugarte::SKINS.iter().map(|s| s.1.to_string()).collect() }
    let load = |r: &Path| { let p = omsi_cfg::resolve_path(r, rel); omsi_cfg::vfs::exists(&p).then(|| VehicleType::load_ai(&roots.omsi, &p).ok()).flatten() };
    load(&roots.content).or_else(|| load(&roots.omsi)).map(|t| t.paint_schemes.iter().map(|s| s.name.clone()).collect()).unwrap_or_default()
}

/// The same without waiting: None while they are being read, on a thread of their own.
pub fn paints_soon(roots: &Roots, rel: &str) -> Option<Vec<String>> {
    static KNOWN: std::sync::Mutex<BTreeMap<String, Option<Vec<String>>>> = std::sync::Mutex::new(BTreeMap::new());
    let key = format!("{}|{}", roots.content.display(), rel.to_lowercase());
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = known.get(&key) { return k.clone() }
    if rel.eq_ignore_ascii_case(crate::ugarte::REL) { return Some(paints(roots, rel)) }
    known.insert(key.clone(), None);
    drop(known);
    let (roots, rel) = (roots.clone(), rel.to_string());
    std::thread::spawn(move || {
        // (a vehicle that makes the reader panic has none)
        let p = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| paints(&roots, &rel))).unwrap_or_default();
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).insert(key, Some(p));
    });
    None
}

struct Picture {
    path: PathBuf,
    image: Option<omsi_texture::Image>,
}

impl Picture {
    /// How solid it is at `uv` (0..1).
    fn solid(&self, uv: Vec2) -> f32 {
        let Some(i) = self.image.as_ref().filter(|i| i.has_alpha && i.width > 0 && i.height > 0) else { return 1.0 };
        let at = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1);
        let k = (at(uv.y, i.height) * i.width + at(uv.x, i.width)) as usize * 4 + 3;
        i.rgba.get(k).map_or(1.0, |a| *a as f32 / 255.0)
    }

    /// Whether it is of a strong colour at `uv`, as a lamp's glass is.
    fn bright(&self, uv: Vec2) -> bool {
        let Some(i) = self.image.as_ref().filter(|i| i.width > 0 && i.height > 0) else { return false };
        let at = |v: f32, n: u32| ((v.rem_euclid(1.0) * n as f32) as u32).min(n - 1);
        let k = (at(uv.y, i.height) * i.width + at(uv.x, i.width)) as usize * 4;
        let Some(c) = i.rgba.get(k..k + 3) else { return false };
        let (lo, hi) = (*c.iter().min().unwrap() as f32, *c.iter().max().unwrap() as f32);
        hi > 90.0 && (hi - lo) / hi > 0.55 && c[0] as f32 >= hi * 0.99
    }
}

impl Light {
    /// All of it with no more than some `most` triangles, for seeing it from farther off.
    fn fewer(&self, most: usize, off: f32) -> Mesh {
        let mut all = self.body.clone();
        for w in &self.wheels { all.append(&w.mesh, 0); }
        Light::simpler(&all, most, off)
    }

    fn simpler(all: &Mesh, most: usize, off: f32) -> Mesh {
        let mut at: HashMap<(u32, [i32; 2], u32), u32> = HashMap::new();
        let (mut places, mut looks, mut own, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for f in &all.faces {
            for (v, u) in f.verts.iter().zip(&f.uvs) {
                idx.push(*at.entry((*v, (*u * 8192.0).round().as_ivec2().to_array(), f.material)).or_insert_with(|| {
                    places.push(all.positions[*v as usize].to_array());
                    looks.extend([u.x, u.y]);
                    own.push((*u, f.material));
                    places.len() as u32 - 1
                }));
            }
        }
        let idx = meshopt::simplify_with_attributes_and_locks_decoder(&idx, &places, &looks, &[0.5, 0.5], 8, &vec![false; places.len()], (most * 3).min(idx.len()), off, meshopt::SimplifyOptions::ErrorAbsolute | meshopt::SimplifyOptions::Prune | meshopt::SimplifyOptions::Permissive, None);
        let mut out = Mesh::default();
        let mut whole: HashMap<[i32; 3], u32> = HashMap::new();
        for t in idx.chunks_exact(3) {
            let v = [0, 1, 2].map(|i| { let p = Vec3::from(places[t[i] as usize]); *whole.entry((p * 2000.0).round().as_ivec3().to_array()).or_insert_with(|| out.add_vertex(p)) });
            if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] { continue }
            let mut f = Face::new(v.to_vec(), [0, 1, 2].map(|i| own[t[i] as usize].0).to_vec(), own[t[0] as usize].1);
            f.smooth = true;
            out.faces.push(f);
        }
        out
    }

    /// Made of the vehicle file `rel`, in its paint number `paint`, with all that is coupled
    /// behind it.
    pub fn of(roots: &Roots, rel: &str, paint: Option<usize>, o: Options) -> Result<Light, String> {
        let mut parts = vec![(Light::part(roots, rel, paint, o)?, false)];
        let mut seen = vec![parts[0].0.ty.def.path.clone()];
        while parts.len() < 6 {
            let (last, turned) = parts.last().unwrap();
            let Some((path, turned)) = omsi_vehicle::vehicle::next_coupled(&last.ty.def, *turned, true) else { break };
            if omsi_vehicle::vehicle::chain_has_part(&seen, &path) { break }
            let Some(rel) = [&roots.content, &roots.omsi].into_iter().find_map(|r| path.strip_prefix(r).ok()).map(|r| r.to_string_lossy().replace('/', "\\")) else { break };
            // (the paint of the same name, or the one in the same place of its list)
            let names = paints(roots, &rel);
            let paint = parts[0].0.paint.as_ref().and_then(|p| names.iter().position(|n| n.eq_ignore_ascii_case(p))).or(paint.filter(|p| *p < names.len()));
            match Light::part(roots, &rel, paint, o) {
                Ok(l) => { seen.push(path); parts.push((l, turned)) }
                Err(e) => { log::warn!("light copy: what is coupled behind it is left out: {e}"); break }
            }
        }
        let (mut behind, mut was): (Option<Box<(Light, bool, f32)>>, Option<(Light, bool)>) = (None, None);
        for (mut l, turned) in parts.into_iter().rev() {
            if let Some((b, b_turned)) = was.take() {
                // (the one's hind coupling on the other's front one: their own ends where they have none)
                let (lo, hi) = (b.size(), l.size());
                let (fore, hind) = if b_turned { (b.ty.def.coupling_back.as_ref().map(|c| c.pos[1]).unwrap_or(lo.0.y), -1.0) } else { (b.ty.def.coupling_front.as_ref().map(|c| c.pos[1]).unwrap_or(lo.1.y), 1.0) };
                let own = if turned { -l.ty.def.coupling_front.as_ref().map(|c| c.pos[1]).unwrap_or(hi.1.y) } else { l.ty.def.coupling_back.as_ref().map(|c| c.pos[1]).unwrap_or(hi.0.y) };
                behind = Some(Box::new((b, b_turned, own - fore * hind)));
            }
            l.behind = behind.take();
            was = Some((l, turned));
        }
        Ok(was.unwrap().0)
    }

    /// It and all behind it in one piece, standing straight.
    fn whole(&self) -> (Mesh, Vec<image::RgbaImage>) {
        let mut all = self.body.clone();
        for w in &self.wheels { all.append(&w.mesh, 0); }
        let mut pictures = self.pictures.clone();
        let (mut part, mut at, mut way) = (self, 0.0f32, 1.0f32);
        while let Some(b) = &part.behind {
            at += b.2;
            way = if b.1 { -1.0 } else { 1.0 };
            let mut m = b.0.body.clone();
            for w in &b.0.wheels { m.append(&w.mesh, 0); }
            for p in &mut m.positions { *p = Vec3::new(p.x * way, p.y * way + at, p.z); }
            for f in &mut m.faces { f.material += pictures.len() as u32; }
            all.append(&m, 0);
            pictures.extend(b.0.pictures.iter().cloned());
            part = &b.0;
        }
        let _ = way;
        (all, pictures)
    }

    fn part(roots: &Roots, rel: &str, paint: Option<usize>, o: Options) -> Result<Light, String> {
        let path = [&roots.content, &roots.omsi].into_iter().map(|r| omsi_cfg::resolve_path(r, rel)).find(|p| omsi_cfg::vfs::exists(p)).ok_or_else(|| format!("{} {rel}", tr("Not found:", "Не найдено:")))?;
        let ty = Arc::new(VehicleType::load(&roots.omsi, &path).map_err(|e| format!("{rel}: {e:#}"))?);
        // (what its script shows once it is set up, and its paint asks for)
        let mut v = VehicleInstance::new(ty.clone(), VehicleHost::new(SimClock::default()));
        v.apply_paint_vars(paint);
        let scheme = paint.and_then(|i| ty.paint_schemes.get(i));
        // (a sign the paint brings a picture for is the one shown, whichever it was)
        let mut brought: Vec<String> = Vec::new();
        if let Some(s) = scheme {
            let same = |a: &str, b: &str| a.replace('/', "\\").eq_ignore_ascii_case(&b.replace('/', "\\"));
            brought = ty.model.ctc_textures.iter().filter(|(slot, _)| s.textures.iter().any(|(c, _)| c.eq_ignore_ascii_case(slot))).map(|x| x.1.clone()).collect();
            for d in &ty.model.meshes {
                let Some((n, x)) = &d.visible else { continue };
                if d.visible_by(|n| v.var(n)) != Some(false) || s.set_vars.iter().any(|y| y.0.eq_ignore_ascii_case(n)) { continue }
                if d.materials.iter().filter_map(|m| m.nightmap.as_ref()).any(|p| brought.iter().any(|b| same(b, p))) { v.set_var(n, *x); }
            }
        }
        let mut dirs = Vec::new();
        if let Some(s) = scheme { dirs.push(s.dir.clone()) }
        dirs.extend(crate::assets::texture_dirs(&roots.omsi, &roots.content, &ty.model_dir));
        dirs.extend(crate::assets::texture_dirs(&roots.omsi, &roots.content, ty.def.dir()));
        let refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        // (a picture the paint puts in another's place)
        let named = |name: &str| -> String {
            let base = |s: &str| s.replace('/', "\\").rsplit('\\').next().unwrap_or(s).to_lowercase();
            scheme.and_then(|s| ty.model.ctc_textures.iter().filter(|(_, t)| base(t) == base(name)).find_map(|(slot, _)| s.textures.iter().find(|(c, _)| c.eq_ignore_ascii_case(slot)).map(|x| x.1.clone()))).unwrap_or_else(|| name.to_string())
        };
        let mut pictures: Vec<Picture> = Vec::new();
        let mut of: HashMap<String, u32> = HashMap::new();
        let mut tris: Vec<Tri> = Vec::new();
        let mut wheels: Vec<(String, Vec<Tri>)> = Vec::new();
        let mut plain: HashMap<[u8; 3], u32> = HashMap::new();
        let mut was = 0;
        let mut signs: Vec<(usize, usize, bool)> = Vec::new();
        // (material 0 is the windows'; the pictures' from 1 on, then plain colours)
        const PLAIN: u32 = 1 << 20;
        let mut colours: Vec<[u8; 3]> = Vec::new();
        for m in &ty.meshes {
            let def = &ty.model.meshes[m.def_index];
            if def.is_shadow || def.viewpoint != 0 && def.viewpoint & 4 == 0 || def.visible_by(|n| v.var(n)) == Some(false) {
                continue;
            }
            was += m.data.indices.len() / 3;
            let wheel = def.animations.iter().find(|a| a.variable.to_lowercase().starts_with("wheel_rotation_")).map(|a| a.variable.clone());
            let mut uses: HashMap<String, i32> = HashMap::new();
            let looks: Vec<(u32, i32, bool)> = m.materials.iter().map(|x| {
                let key = x.texture.to_lowercase();
                let n = uses.entry(key.clone()).or_insert(-1);
                *n += 1;
                let d = m.overrides.iter().find(|d| d.texture.to_lowercase() == key && d.index == *n);
                // (a display's own writing is not carried over: a dark panel)
                let written = d.is_some_and(|d| d.use_text_texture.is_some() || d.use_script_texture.is_some());
                let alpha = d.map_or(0, |d| d.alpha);
                let file = if written { None } else { omsi_texture::find_texture(&named(&x.texture), &refs).or_else(|| omsi_texture::find_texture(&x.texture, &refs)) };
                let id = match file {
                    Some(p) => *of.entry(p.to_string_lossy().to_lowercase()).or_insert_with(|| {
                        pictures.push(Picture { image: omsi_texture::decode_file(&p).ok(), path: p });
                        pictures.len() as u32
                    }),
                    None => {
                        let c = if written { [14, 14, 16] } else { [0, 1, 2].map(|i| (x.diffuse[i].clamp(0.0, 1.0) * 255.0) as u8) };
                        *plain.entry(c).or_insert_with(|| { colours.push(c); PLAIN + colours.len() as u32 - 1 })
                    }
                };
                (id, alpha, x.diffuse[3] < 0.85 || d.is_some_and(|d| d.transmap.is_some()) && alpha == 2)
            }).collect();
            let mut own = Vec::new();
            for &(first, count, slot) in &m.data.ranges {
                let Some(&(id, alpha, clear)) = looks.get(slot as usize) else { continue };
                for t in m.data.indices[first as usize..(first + count) as usize].chunks_exact(3) {
                    let i = [t[0] as usize, t[1] as usize, t[2] as usize];
                    let (p, uv) = (i.map(|i| m.data.positions[i]), i.map(|i| m.data.uvs.get(i).copied().unwrap_or_default()));
                    let mut material = id;
                    if alpha > 0 && id < PLAIN && id > 0 {
                        let c = (uv[0] + uv[1] + uv[2]) / 3.0;
                        let solid = (pictures[id as usize - 1].solid(c) * 3.0 + uv.iter().map(|u| pictures[id as usize - 1].solid(u.lerp(c, 0.3))).sum::<f32>()) / 6.0;
                        if solid < if alpha == 1 { 0.5 } else { 0.03 } { continue }
                        // (glass of a colour is a lamp's)
                        if alpha == 2 && solid < 0.85 && !pictures[id as usize - 1].bright(c) { material = 0 }
                    }
                    if clear { material = 0 }
                    own.push(Tri { p, uv, material });
                }
            }
            // (what shines by its own picture at night is a sign)
            let sign = wheel.is_none() && def.materials.iter().any(|x| x.nightmap.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&x.texture) || ty.model.ctc_textures.iter().any(|c| c.1.eq_ignore_ascii_case(n))));
            if sign { signs.push((tris.len(), tris.len() + own.len(), def.materials.iter().filter_map(|x| x.nightmap.as_ref()).any(|n| brought.iter().any(|b| b.eq_ignore_ascii_case(n))))) }
            match wheel {
                Some(w) => match wheels.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&w)) { Some(x) => x.1.append(&mut own), None => wheels.push((w, own)) },
                None => tris.append(&mut own),
            }
        }
        if tris.is_empty() {
            return Err(format!("{rel}: {}", tr("nothing of it could be read (its models may be locked)", "nothing of it could be read (its models may be locked)")));
        }
        signs_out(&mut tris, &signs);
        let split = tris.len();
        let whose: Vec<usize> = wheels.iter().map(|w| w.1.len()).collect();
        tris.extend(wheels.iter_mut().flat_map(|w| std::mem::take(&mut w.1)));
        let seen = outside(&tris);
        // (which materials are left, in the order they come)
        let mut slots: Vec<u32> = vec![0];
        let mut mesh = |from: usize, to: usize, most: usize| -> Mesh {
            // (a vertex is a place with a place on the picture: a seam has two of them)
            let mut at: HashMap<([i32; 3], [i32; 2], u32), u32> = HashMap::new();
            let mut verts: Vec<([f32; 3], Vec2, u32)> = Vec::new();
            let mut idx: Vec<u32> = Vec::new();
            for (t, look) in tris[from..to].iter().zip(&seen[from..to]) {
                let Some(look) = look else { continue };
                let slot = slots.iter().position(|s| *s == t.material).unwrap_or_else(|| { slots.push(t.material); slots.len() - 1 }) as u32;
                let uv = if t.material == 0 || t.material >= PLAIN { [Vec2::splat(0.5); 3] } else { t.uv };
                let v = [0, 1, 2].map(|i| {
                    let k = ((t.p[i] * 2000.0).round().as_ivec3().to_array(), (uv[i] * 8192.0).round().as_ivec2().to_array(), slot);
                    *at.entry(k).or_insert_with(|| { verts.push((t.p[i].to_array(), uv[i], slot)); verts.len() as u32 - 1 })
                });
                if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] { continue }
                let turned = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).dot(*look) < 0.0;
                idx.extend(if turned { [v[0], v[2], v[1]] } else { v });
            }
            // fewer triangles: those that change the shape least go first, a hand's breadth is
            // the most it may be off
            let places: Vec<[f32; 3]> = verts.iter().map(|v| v.0).collect();
            let looks: Vec<f32> = verts.iter().flat_map(|v| [v.1.x, v.1.y]).collect();
            for off in [0.006f32, 0.012, 0.02, 0.035] {
                if idx.len() / 3 <= most { break }
                idx = meshopt::simplify_with_attributes_and_locks_decoder(&idx, &places, &looks, &[0.6, 0.6], 8, &vec![false; verts.len()], most * 3, off, meshopt::SimplifyOptions::ErrorAbsolute | meshopt::SimplifyOptions::Prune, None);
            }
            let mut out = Mesh::default();
            let mut whole: HashMap<[i32; 3], u32> = HashMap::new();
            for t in idx.chunks_exact(3) {
                let v = [0, 1, 2].map(|i| { let p = Vec3::from(verts[t[i] as usize].0); *whole.entry((p * 2000.0).round().as_ivec3().to_array()).or_insert_with(|| out.add_vertex(p)) });
                if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] { continue }
                let mut f = Face::new(v.to_vec(), [0, 1, 2].map(|i| verts[t[i] as usize].1).to_vec(), verts[t[0] as usize].2);
                f.smooth = true;
                out.faces.push(f);
            }
            out
        };
        let body = mesh(0, split, o.triangles);
        let mut made = Vec::new();
        let mut from = split;
        for ((variable, _), n) in wheels.iter().zip(whose) {
            let m = mesh(from, from + n, (o.triangles / 16).max(120));
            from += n;
            if m.faces.is_empty() { continue }
            let (lo, hi) = m.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            made.push(Wheel { mesh: m, variable: variable.clone(), centre: (lo + hi) * 0.5 });
        }
        if body.faces.is_empty() {
            return Err(format!("{rel}: {}", tr("nothing of it is seen from outside", "nothing of it is seen from outside")));
        }
        log::info!("light copy: {} of {} triangles are seen from outside", seen.iter().filter(|s| s.is_some()).count(), seen.len());
        #[cfg(test)]
        println!("SEEN {} of {}", seen.iter().filter(|s| s.is_some()).count(), seen.len());
        let mut heavy = 0u64;
        for p in &pictures { if let Some(i) = &p.image { heavy += i.width as u64 * i.height as u64 * 4 } }
        // each picture, only what is used of it and no finer than it is seen
        let whole = |s: u32| -> image::RgbaImage {
            if s == 0 { return image::RgbaImage::from_fn(16, 16, |_, y| { let k = 15 + (15 - y as u8) / 3; image::Rgba([k, k + 1, k + 3, 255]) }) }
            if s >= PLAIN { let c = colours[(s - PLAIN) as usize]; return image::RgbaImage::from_pixel(8, 8, image::Rgba([c[0], c[1], c[2], 255])) }
            let p = &pictures[s as usize - 1];
            match p.image.as_ref().and_then(|i| image::RgbaImage::from_raw(i.width, i.height, i.rgba.clone())) {
                // (solid throughout: what let light through is a window of the copy)
                Some(mut i) => { i.pixels_mut().for_each(|p| p.0[3] = 255); i }
                None => { log::warn!("light copy: {} cannot be read", p.path.display()); image::RgbaImage::from_pixel(8, 8, image::Rgba([150, 150, 150, 255])) }
            }
        };
        let mut body = body;
        let kept = pack(&mut body, made.iter_mut().map(|w| &mut w.mesh).collect(), slots.len(), &|i| whole(slots[i]), o.pictures);
        let saved = Saved {
            triangles: (was, body.faces.len() + made.iter().map(|w| w.mesh.faces.len()).sum::<usize>()),
            pictures: (heavy, kept.iter().map(|p| p.width() as u64 * p.height() as u64 * 4).sum()),
        };
        Ok(Light { paint: scheme.map(|s| s.name.clone()), ty, body, wheels: made, pictures: kept, saved, behind: None })
    }

    /// The box it takes (least and greatest corner).
    pub fn size(&self) -> (Vec3, Vec3) {
        self.body.positions.iter().chain(self.wheels.iter().flat_map(|w| &w.mesh.positions)).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)))
    }

    fn materials(&self, stem: &str) -> Vec<Material> {
        Light::materials_of(self.pictures.len(), stem)
    }

    fn materials_of(n: usize, stem: &str) -> Vec<Material> {
        (0..n).map(|i| Material { name: format!("M{i}"), color: [1.0; 4], texture: Some(format!("{stem}_{i}.png")), specular: [if i == 0 { 0.6 } else { 0.25 }; 3], power: 40.0, ..Default::default() }).collect()
    }

    fn stem(&self) -> String {
        let of = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>();
        let path = &self.ty.def.path;
        let folder = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let name = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let paint = self.paint.as_deref().map(|p| format!("_{}", of(p))).unwrap_or_default();
        format!("{}_{}{}", of(&folder), of(&name), paint).chars().take(80).collect()
    }

    fn write_pictures(&self, dir: &Path, stem: &str) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        for (i, p) in self.pictures.iter().enumerate() { p.save(dir.join(format!("{stem}_{i}.png")))? }
        Ok(())
    }

    /// Written as a vehicle of its own for the AI's lists: its file. What is coupled behind it is
    /// another one, coupled in the game as the real one is.
    pub fn write_vehicle(&self, content: &Path) -> anyhow::Result<String> {
        self.write_part(content, false)
    }

    fn write_part(&self, content: &Path, rear: bool) -> anyhow::Result<String> {
        let stem = self.stem();
        let car = !self.ty.def.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bus"));
        let rel = format!("{FOLDER}\\{stem}.{}", if car { "ovh" } else { "bus" });
        let path = omsi_cfg::resolve_path(content, &rel);
        let dir = path.parent().unwrap_or(content);
        std::fs::create_dir_all(dir.join("model"))?;
        self.write_pictures(&dir.join("texture"), &stem)?;
        let materials = self.materials(&stem);
        let mut cfg = String::from("[LOD]\n0.2\n\n");
        std::fs::write(dir.join("model").join(format!("{stem}.o3d")), openmapper_mesh::export::to_o3d(&self.body, &materials).0)?;
        let _ = write!(cfg, "[mesh]\n{stem}.o3d\n\n");
        for (i, w) in self.wheels.iter().enumerate() {
            std::fs::write(dir.join("model").join(format!("{stem}_r{i}.o3d")), openmapper_mesh::export::to_o3d(&w.mesh, &materials).0)?;
            let _ = write!(cfg, "[mesh]\n{stem}_r{i}.o3d\n\n[newanim]\norigin_trans\n{}\n{}\n{}\nanim_rot\n{}\n57.3\n\n", w.centre.x, w.centre.y, w.centre.z, w.variable);
        }
        // (and all of it in one from far off)
        for (n, most, off, size) in [("medio", 12_000, 0.03, 0.05), ("lejos", 3_000, 0.12, 0.01)] {
            std::fs::write(dir.join("model").join(format!("{stem}_{n}.o3d")), openmapper_mesh::export::to_o3d(&self.fewer(most, off), &materials).0)?;
            let _ = write!(cfg, "[LOD]\n{size}\n\n[mesh]\n{stem}_{n}.o3d\n\n");
        }
        std::fs::write(dir.join("model").join(format!("{stem}.cfg")), cfg)?;
        let d = &self.ty.def;
        let (lo, hi) = self.size();
        let bb = d.bounding_box.unwrap_or([hi.x - lo.x, hi.y - lo.y, hi.z - lo.z, 0.0, (hi.y + lo.y) * 0.5, (hi.z + lo.z) * 0.5]);
        let plain = |s: &str| s.chars().filter(|c| c.is_ascii() && *c != '[').collect::<String>();
        let mut t = String::new();
        // (a rear part has no name of its own: it only ever comes with its front)
        if !rear { let _ = write!(t, "[friendlyname]\n{}\n{} (IA)\n{}\n\n[description]\nCopia liviana para la IA hecha por Open Agus de {}. No pesa como el original y no se maneja.\n[end]\n\n", plain(&d.manufacturer), plain(&d.type_name), plain(self.paint.as_deref().unwrap_or("Standard")), plain(&d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())); }
        if car { t.push_str("[type]\n0\n\n") }
        let _ = write!(t, "[ai_veh_type]\n{}\n\n[model]\nmodel\\{stem}.cfg\n\n[boundingbox]\n{}\n{}\n{}\n{}\n{}\n{}\n\n", d.ai_veh_type, bb[0], bb[1], bb[2], bb[3], bb[4], bb[5]);
        let _ = write!(t, "[mass]\n{}\n\n[momentofintertia]\n{}\n{}\n{}\n\n[schwerpunkt]\n{}\n\n[rollwiderstand]\n{}\n\n[rot_pnt_long]\n{}\n\n[inv_min_turnradius]\n{}\n\n[ai_deltaheight]\n{}\n\n", d.mass, d.moment_of_inertia[0], d.moment_of_inertia[1], d.moment_of_inertia[2], d.cog_height, d.rolling_resistance, d.rot_pnt_long, d.inv_min_turn_radius, d.ai_delta_height);
        for a in &d.axles {
            let _ = write!(t, "[newachse]\nachse_long\n{}\nachse_maxwidth\n{}\nachse_minwidth\n{}\nachse_raddurchmesser\n{}\nachse_feder\n{}\nachse_maxforce\n{}\nachse_daempfer\n{}\nachse_antrieb\n{}\n\n", a.long, a.max_width, a.min_width, a.wheel_diameter, a.spring, a.max_force, a.damper, a.driven as u8);
        }
        if let Some(b) = &self.behind {
            let file = b.0.write_part(content, true)?;
            let at = d.coupling_back.as_ref().map(|c| c.pos).unwrap_or([0.0, lo.y, 0.3]);
            let _ = write!(t, "[coupling_back]\n{}\n{}\n{}\n\n[couple_back]\n{}\n{}\n\n", at[0], at[1], at[2], file.rsplit('\\').next().unwrap_or(&file), b.1);
        }
        if rear {
            let at = d.coupling_front.as_ref().map(|c| c.pos).unwrap_or([0.0, hi.y, 0.3]);
            let _ = write!(t, "[coupling_front]\n{}\n{}\n{}\n\n", at[0], at[1], at[2]);
            if let Some(c) = d.coupling_front_character { let _ = write!(t, "[coupling_front_character]\n{}\n{}\n{}\n{}\n\n", c[0], c[1], c[2], c[3]); }
        }
        std::fs::write(&path, t)?;
        Ok(rel)
    }

    /// Written as an object that stands where it is put, all that is coupled behind it with it:
    /// its file and its box.
    pub fn write_object(&self, content: &Path) -> anyhow::Result<crate::parked::Bus> {
        let stem = self.stem();
        let rel = format!("{STILL}\\{stem}.sco");
        let path = omsi_cfg::resolve_path(content, &rel);
        let dir = path.parent().unwrap_or(content);
        std::fs::create_dir_all(dir.join("model"))?;
        let (all, pictures) = self.whole();
        std::fs::create_dir_all(dir.join("texture"))?;
        for (i, p) in pictures.iter().enumerate() { p.save(dir.join("texture").join(format!("{stem}_{i}.png")))? }
        let materials = Light::materials_of(pictures.len(), &stem);
        let more = if self.behind.is_some() { 3 } else { 2 };
        let (lo, hi) = all.positions.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let (mid, far) = (Light::simpler(&all, 6_000 * more, 0.03), Light::simpler(&all, 1_500 * more, 0.12));
        for (n, m) in [("", all), ("_medio", mid), ("_lejos", far)] {
            std::fs::write(dir.join("model").join(format!("{stem}{n}.o3d")), openmapper_mesh::export::to_o3d(&m, &materials).0)?;
        }
        let plain = |s: &str| s.chars().filter(|c| c.is_ascii() && *c != '[').collect::<String>();
        let name = format!("{} {} {}", plain(&self.ty.def.manufacturer), plain(&self.ty.def.type_name), plain(self.paint.as_deref().unwrap_or("")));
        std::fs::write(&path, still(&name, &stem, &[], (lo, hi)))?;
        Ok(crate::parked::Bus { file: rel, lo: lo.truncate().as_dvec2(), hi: hi.truncate().as_dvec2() })
    }
}

/// The object file of a bus that stands: whole from near, simpler from farther off. `wheels`:
/// models of its own that go with the near one.
pub fn still(name: &str, stem: &str, wheels: &[&str], (lo, hi): (Vec3, Vec3)) -> String {
    let mut t = format!("[friendlyname]\n{}\n\n[groups]\n2\nOpen Agus\nColectivos\n\n[fixed]\n\n[boundingbox]\n{}\n{}\n{}\n{}\n{}\n{}\n\n[LOD]\n0.25\n\n[mesh]\n{stem}.o3d\n\n", name.trim(), hi.x - lo.x, hi.y - lo.y, hi.z - lo.z, (hi.x + lo.x) * 0.5, (hi.y + lo.y) * 0.5, (hi.z + lo.z) * 0.5);
    for w in wheels { let _ = write!(t, "[mesh]\n{stem}{w}.o3d\n\n"); }
    let _ = write!(t, "[LOD]\n0.06\n\n[mesh]\n{stem}_medio.o3d\n\n[LOD]\n0.008\n\n[mesh]\n{stem}_lejos.o3d\n");
    t
}

/// The signs behind a window are brought just before it, now that it is black.
fn signs_out(tris: &mut [Tri], signs: &[(usize, usize, bool)]) {
    let (lo, hi) = tris.iter().flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let mut moves: Vec<(usize, usize, Vec3, f32, bool, [Vec3; 2])> = Vec::new();
    for &(from, to, brought) in signs {
        let own = &tris[from..to];
        let (a, b) = own.iter().flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
        if own.is_empty() || (b - a).length() > 3.5 { continue }
        let side = own.iter().map(|t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0])).fold(Vec3::ZERO, |s, n| if s.dot(n) < 0.0 { s - n } else { s + n }).with_z(0.0).normalize_or_zero();
        // (the way out is the shorter one)
        let mid = (a + b) * 0.5;
        let room = |d: Vec3| [(d.x, if d.x > 0.0 { hi.x - mid.x } else { mid.x - lo.x }), (d.y, if d.y > 0.0 { hi.y - mid.y } else { mid.y - lo.y })].iter().filter(|r| r.0.abs() > 1e-3).map(|r| r.1 / r.0.abs()).fold(f32::MAX, f32::min);
        if side == Vec3::ZERO { continue }
        let out = if room(side) <= room(-side) { side } else { -side };
        let glass: Vec<[Vec3; 3]> = tris.iter().enumerate().filter(|(i, t)| t.material == 0 && !(from..to).contains(i)).map(|(_, t)| t.p).collect();
        let step = (own.len() / 60).max(1);
        let (mut far, mut hit, mut all) = (0.0f32, 0, 0);
        for p in own.iter().step_by(step).flat_map(|t| t.p.map(|p| p.lerp(mid, 0.03))) {
            all += 1;
            let mut near: Option<f32> = None;
            for g in &glass {
                let (e, f) = (g[1] - g[0], g[2] - g[0]);
                let h = out.cross(f);
                let det = e.dot(h);
                if det.abs() < 1e-9 { continue }
                let s = p - g[0];
                let u = s.dot(h) / det;
                let q = s.cross(e);
                let w = out.dot(q) / det;
                let t = f.dot(q) / det;
                if u < 0.0 || w < 0.0 || u + w > 1.0 || !(-0.005..0.5).contains(&t) { continue }
                near = Some(near.map_or(t, |n| n.max(t)));
            }
            if let Some(t) = near { hit += 1; far = far.max(t) }
        }
        if hit * 2 > all { moves.push((from, to, out, far, brought, [a, b])) }
    }
    // (of two in one place one is left: the paint's own, else the one that was before the other)
    moves.sort_by(|a, b| b.4.cmp(&a.4).then(a.3.total_cmp(&b.3)));
    let mut left: Vec<[Vec3; 2]> = Vec::new();
    for (from, to, out, far, _, [a, b]) in moves {
        let pad = Vec3::new(out.x.abs(), out.y.abs(), 0.0) * 0.3;
        let hidden = left.iter().any(|l| { let (lo, hi) = (l[0].max(a - pad), l[1].min(b + pad)); (hi - lo).min_element() > 0.0 && (hi.z - lo.z) > (b.z - a.z) * 0.3 });
        for t in &mut tris[from..to] {
            if hidden { t.p = [t.p[0]; 3] } else { t.p.iter_mut().for_each(|p| *p += out * (far + 0.012)) }
        }
        if !hidden { left.push([a, b]) }
    }
}

/// The materials brought down to a few: the windows' (0), the picture that covers most of it
/// (1), one sheet with what is used of all the small ones, and those that repeat. Gives their
/// pictures; the faces' materials and places on the pictures are changed to match.
fn pack(body: &mut Mesh, wheels: Vec<&mut Mesh>, count: usize, whole: &dyn Fn(usize) -> image::RgbaImage, most: u32) -> Vec<image::RgbaImage> {
    let mut all: Vec<&mut Mesh> = std::iter::once(body).chain(wheels).collect();
    // how much of the vehicle each covers, how much of itself is used, and where
    struct Use { area: f32, own: f32, lo: Vec2, hi: Vec2 }
    let mut uses: Vec<Use> = (0..count).map(|_| Use { area: 0.0, own: 0.0, lo: Vec2::MAX, hi: Vec2::MIN }).collect();
    for m in &mut all {
        for k in 0..m.faces.len() {
            let p: Vec<Vec3> = m.faces[k].verts.iter().map(|v| m.positions[*v as usize]).collect();
            let f = &mut m.faces[k];
            // (each triangle within the picture, wherever its author laid it)
            let lo = f.uvs.iter().copied().reduce(Vec2::min).unwrap_or_default();
            let by = (lo + 1e-4).floor();
            f.uvs.iter_mut().for_each(|u| *u -= by);
            let u = &mut uses[f.material as usize];
            u.area += (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
            u.own += (f.uvs[1] - f.uvs[0]).perp_dot(f.uvs[2] - f.uvs[0]).abs() * 0.5;
            for q in &f.uvs { u.lo = u.lo.min(*q); u.hi = u.hi.max(*q) }
        }
    }
    let main = (1..count).filter(|i| uses[*i].hi.max_element() < 1.02).max_by(|a, b| uses[*a].area.total_cmp(&uses[*b].area));
    let shrink = |i: image::RgbaImage, k: f32| if k < 0.99 { image::imageops::resize(&i, ((i.width() as f32 * k).round() as u32).max(2), ((i.height() as f32 * k).round() as u32).max(2), image::imageops::FilterType::Triangle) } else { i };
    let mut out = vec![whole(0)];
    // (where each went: which picture, what is added and what it is multiplied by)
    let mut to: Vec<(u32, Vec2, Vec2)> = vec![(0, Vec2::ZERO, Vec2::ONE); count];
    if let Some(m) = main {
        let i = whole(m);
        let k = most as f32 / i.width().max(i.height()) as f32;
        out.push(shrink(i, k));
        to[m] = (1, Vec2::ZERO, Vec2::ONE);
    }
    let mut small: Vec<(usize, image::RgbaImage, Vec2, Vec2)> = Vec::new();
    for i in 1..count {
        if Some(i) == main || uses[i].area <= 0.0 { continue }
        let pic = whole(i);
        let size = Vec2::new(pic.width() as f32, pic.height() as f32);
        // (a hundred pixels a metre is plenty from the pavement across the street)
        let dense = (uses[i].own * size.x * size.y / uses[i].area.max(1e-6)).sqrt();
        let k = (110.0 / dense.max(1.0)).min(1.0);
        if uses[i].hi.max_element() > 1.02 {
            let k = k.max(8.0 / size.max_element()).min(256.0 / size.max_element()).min(1.0);
            to[i] = (out.len() as u32, Vec2::ZERO, Vec2::ONE);
            out.push(shrink(pic, k));
            continue;
        }
        let (lo, hi) = (uses[i].lo.clamp(Vec2::ZERO, Vec2::ONE), uses[i].hi.clamp(Vec2::ZERO, Vec2::ONE));
        let (x0, y0) = ((lo.x * size.x).floor().min(size.x - 1.0), (lo.y * size.y).floor().min(size.y - 1.0));
        let (w, h) = (((hi.x * size.x).ceil() - x0).max(1.0), ((hi.y * size.y).ceil() - y0).max(1.0));
        let cut = image::imageops::crop_imm(&pic, x0 as u32, y0 as u32, (w as u32).min(pic.width() - x0 as u32), (h as u32).min(pic.height() - y0 as u32)).to_image();
        let k = k.min(500.0 / w.max(h));
        small.push((i, shrink(cut, k), Vec2::new(x0, y0) / size, Vec2::new(w, h) / size));
    }
    if !small.is_empty() {
        small.sort_by_key(|s| std::cmp::Reverse(s.1.height()));
        let sheet = out.len() as u32;
        for side in [256u32, 512, 1024, 2048] {
            // (rows of them, two pixels apart)
            let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
            let mut at = Vec::new();
            for s in &small {
                let (w, h) = (s.1.width() + 4, s.1.height() + 4);
                if x + w > side { (x, y, row) = (0, y + row, 0) }
                at.push((x + 2, y + 2));
                x += w;
                row = row.max(h);
            }
            if y + row > side && side < 2048 { continue }
            let mut page = image::RgbaImage::from_pixel(side, side, image::Rgba([90, 90, 90, 255]));
            for (s, (x, y)) in small.iter().zip(at) {
                let (w, h) = s.1.dimensions();
                // (its edge drawn on beyond it, for the smaller copies the card makes)
                for j in 0..h + 4 { for i in 0..w + 4 { let (px, py) = (x + i, y + j); if px >= 2 && py >= 2 && px - 2 < side && py - 2 < side { page.put_pixel(px - 2, py - 2, *s.1.get_pixel(i.saturating_sub(2).min(w - 1), j.saturating_sub(2).min(h - 1))) } } }
                let k = Vec2::new(w as f32, h as f32) / side as f32 / s.3;
                to[s.0] = (sheet, Vec2::new(x as f32, y as f32) / side as f32 - s.2 * k, k);
            }
            out.push(page);
            break;
        }
    }
    for m in &mut all {
        for f in &mut m.faces {
            let (slot, add, by) = to[f.material as usize];
            f.material = slot;
            f.uvs.iter_mut().for_each(|u| *u = *u * by + add);
        }
    }
    out
}

/// Which triangles are seen from outside, and from which side: looked at from all round and
/// from above, the windows shut to the eye.
fn outside(tris: &[Tri]) -> Vec<Option<Vec3>> {
    let (lo, hi) = tris.iter().flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let mid = (lo + hi) * 0.5;
    let r = (hi - lo).length() * 0.5 + 0.05;
    let mut views = vec![Vec3::Z];
    for (up, n, from) in [(2.0f32, 16, 0.0f32), (22.0, 16, 11.0), (50.0, 8, 0.0)] {
        for i in 0..n { let (a, u) = ((from + i as f32 * 360.0 / n as f32).to_radians(), up.to_radians()); views.push(Vec3::new(a.sin() * u.cos(), a.cos() * u.cos(), u.sin())) }
    }
    let n = 900usize;
    let px = r * 2.0 / n as f32;
    let mut hits: Vec<(u32, Vec3)> = vec![(0, Vec3::ZERO); tris.len()];
    let looks: Vec<Vec<(usize, Vec3)>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = views.chunks(views.len().div_ceil(4)).map(|vs| sc.spawn(move || {
            let mut found = Vec::new();
            for &d in vs {
                let x = if d.z > 0.99 { Vec3::X } else { Vec3::Z.cross(d).normalize() };
                let y = d.cross(x);
                let to = |p: Vec3| { let q = p - mid; Vec3::new((q.dot(x) + r) / px, (q.dot(y) + r) / px, q.dot(d)) };
                let mut far = vec![f32::MIN; n * n];
                for t in tris {
                    let q = t.p.map(to);
                    let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
                    if area.abs() < 1e-6 { continue }
                    let (x0, x1) = (q.iter().map(|q| q.x).fold(f32::MAX, f32::min).floor().max(0.0) as usize, q.iter().map(|q| q.x).fold(f32::MIN, f32::max).ceil().min(n as f32 - 1.0) as usize);
                    let (y0, y1) = (q.iter().map(|q| q.y).fold(f32::MAX, f32::min).floor().max(0.0) as usize, q.iter().map(|q| q.y).fold(f32::MIN, f32::max).ceil().min(n as f32 - 1.0) as usize);
                    for j in y0..=y1 {
                        for i in x0..=x1 {
                            let p = Vec2::new(i as f32 + 0.5, j as f32 + 0.5);
                            let e = |a: Vec3, b: Vec3| (b - a).truncate().perp_dot(p - a.truncate()) / area;
                            let (a, b, c) = (e(q[1], q[2]), e(q[2], q[0]), e(q[0], q[1]));
                            if a < -1e-4 || b < -1e-4 || c < -1e-4 { continue }
                            let z = q[0].z * a + q[1].z * b + q[2].z * c;
                            let at = &mut far[j * n + i];
                            if z > *at { *at = z }
                        }
                    }
                }
                for (k, t) in tris.iter().enumerate() {
                    let way = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize_or_zero();
                    let c = way.dot(d).abs();
                    if c < 0.12 { continue }
                    // (a pixel's middle is not the point asked about: as much off as it slopes)
                    let slack = 0.008 + px * (1.0 - c * c).sqrt() / c * 0.75;
                    let mid = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
                    let seen = [mid, t.p[0].lerp(mid, 0.4), t.p[1].lerp(mid, 0.4), t.p[2].lerp(mid, 0.4)].into_iter().any(|p| {
                        let q = to(p);
                        let (i, j) = (q.x as usize, q.y as usize);
                        i < n && j < n && q.z + slack >= far[j * n + i]
                    });
                    if seen { found.push((k, d * c)) }
                }
            }
            found
        })).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });
    for (k, d) in looks.into_iter().flatten() {
        hits[k].0 += 1;
        hits[k].1 += d;
    }
    // (once alone is a gap between two panels)
    hits.into_iter().map(|(n, d)| (n >= 2).then_some(d)).collect()
}

/// The paint of `list` that is the line's own: its number stands in the paint's name.
pub fn paint_of(list: &[String], line: &str) -> Option<usize> {
    let number: String = line.chars().take_while(|c| c.is_ascii_digit()).collect();
    if number.is_empty() { return None }
    list.iter().position(|n| {
        let mut words = n.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty());
        words.next().is_some_and(|w| w.trim_start_matches('0') == number)
    })
}

/// The copy of `rel` in paint `paint`, made and written as a vehicle.
pub fn vehicle(roots: &Roots, rel: &str, paint: Option<usize>) -> Result<(String, Saved), String> {
    if rel.eq_ignore_ascii_case(crate::ugarte::REL) {
        return crate::ugarte::write(&roots.content, paint).map(|f| (f, Saved::default())).map_err(|e| format!("{e:#}"));
    }
    let l = Light::of(roots, rel, paint, Options::default())?;
    let f = l.write_vehicle(&roots.content).map_err(|e| format!("{e:#}"))?;
    Ok((f, l.saved))
}

/// The same that stands still, as an object.
pub fn object(roots: &Roots, rel: &str, paint: Option<usize>) -> Result<crate::parked::Bus, String> {
    if rel.eq_ignore_ascii_case(crate::ugarte::REL) { return crate::ugarte::object(&roots.content, paint).map_err(|e| format!("{e:#}")) }
    Light::of(roots, rel, paint, Options::default())?.write_object(&roots.content).map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light_bus::{Livery, Size};

    /// A bus with seats inside and windows one sees through comes out without its inside, its
    /// windows black, its wheels turning, and is read by the game and as an object.
    #[test]
    fn a_vehicle_is_left_with_its_outside() {
        let d = std::env::temp_dir().join(format!("oa-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let roots = Roots { omsi: d.clone(), content: d.clone() };
        let rel = Livery { size: Size::Long, line: "236".into(), ..Default::default() }.write_full(&d).unwrap();
        let l = Light::of(&roots, &rel, None, Options::default()).unwrap();
        println!("LIGHT {:?} {} pictures, {} wheels", l.saved, l.pictures.len(), l.wheels.len());
        assert!(l.saved.triangles.0 > 12_000 && l.saved.triangles.1 < 3_000, "{:?}", l.saved);
        assert_eq!(l.wheels.len(), 4);
        // (nothing red as the seats is left, and there is black glass)
        assert!(!l.pictures.iter().any(|p| p.get_pixel(1, 1).0[0] > 200 && p.get_pixel(1, 1).0[1] < 40 && p.width() < 64), "a seat is seen");
        assert!(l.body.faces.iter().any(|f| f.material == 0), "no window");
        let f = l.write_vehicle(&d).unwrap();
        let t = VehicleType::load(&d, &omsi_cfg::resolve_path(&d, &f)).unwrap();
        let (lo, hi) = t.model_box().unwrap();
        assert!((hi.y - lo.y - 12.0).abs() < 0.3 && t.def.axles.len() == 2, "{lo} {hi}");
        assert!(t.model.meshes.iter().filter(|m| !m.animations.is_empty()).count() == 4);
        let o = l.write_object(&d).unwrap().file;
        let m = crate::assets::load_object(&omsi_cfg::resolve_path(&d, &o), &d, &d).unwrap();
        assert!((m.hi.y - m.lo.y - 12.0).abs() < 0.3);
        if let Ok(out) = std::env::var("LOOK_OUT") {
            let (mut ed, mut a, dir) = crate::editor::rehearse_tests::troubled("copylook");
            let to = dir.join("content");
            let roots = Roots { omsi: d.clone(), content: d.clone() };
            let l = Light::of(&roots, &rel, None, Options::default()).unwrap();
            for (x, f) in [(120.0, l.write_object(&to).unwrap().file), (126.0, l.write_object(&to).unwrap().file)] {
                let doc = ed.doc.as_mut().unwrap();
                let id = doc.new_id();
                let t = doc.tiles.get_mut(&(0, 0)).unwrap();
                t.tile.objects.push(omsi_map::MapObject { file: f, id, pos: [x, 120.0, 0.0], rot: [if x > 122.0 { 180.0 } else { 0.0 }, 0.0, 0.0], ..Default::default() });
                t.touch_content();
            }
            ed.set_tool(crate::editor::Tool::Select);
            ed.select(None);
            crate::editor::look_tests::look(&mut ed, &mut a, &dir, &format!("{out}/copia.png"), glam::DVec3::new(123.0, 121.0, 1.4), 17.0, 215.0, 16.0, 11.0);
            let _ = std::fs::remove_dir_all(dir);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// An articulated bus keeps its rear: one long object, and two vehicles coupled for the AI.
    #[test]
    fn an_articulated_bus_keeps_its_rear() {
        let d = std::env::temp_dir().join(format!("oa-artic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let roots = Roots { omsi: d.clone(), content: d.clone() };
        let front = Livery { size: Size::Long, line: "166".into(), ..Default::default() }.write_full(&d).unwrap();
        let rear = Livery { size: Size::Short, line: "166".into(), ..Default::default() }.write(&d).unwrap();
        let at = |r: &str| omsi_cfg::resolve_path(&d, r);
        let add = |r: &str, t: String| { let b = std::fs::read(at(r)).unwrap(); let b = omsi_cfg::decode_text(&b); std::fs::write(at(r), format!("{b}\n{t}")).unwrap() };
        add(&front, format!("[coupling_back]\n0\n-6.3\n0.3\n\n[couple_back]\n{}\nfalse\n", rear.rsplit('\\').next().unwrap()));
        add(&rear, "[coupling_front]\n0\n4.4\n0.3\n".into());
        let l = Light::of(&roots, &front, None, Options::default()).unwrap();
        let b = l.behind.as_ref().expect("its rear");
        assert!((b.2 + 10.7).abs() < 0.01 && !b.1, "{}", b.2);
        let o = l.write_object(&d).unwrap();
        // (from the front's nose, 6 m before its middle, to the rear's end, 4.1 m behind its own)
        assert!((o.hi.y - 6.0).abs() < 0.2 && (o.lo.y + 10.7 + 4.1).abs() < 0.2, "{o:?}");
        let m = crate::assets::load_object(&at(&o.file), &d, &d).unwrap();
        assert!((m.hi.y - m.lo.y - 20.8).abs() < 0.4, "{} {}", m.lo.y, m.hi.y);
        let f = l.write_vehicle(&d).unwrap();
        let t = VehicleType::load(&d, &at(&f)).unwrap();
        let (next, turned) = omsi_vehicle::vehicle::next_coupled(&t.def, false, true).unwrap();
        let r = VehicleType::load(&d, &next).unwrap();
        assert!(!turned && r.def.is_rear_section() && (r.def.coupling_front.as_ref().unwrap().pos[1] - 4.4).abs() < 1e-3 && (t.def.coupling_back.as_ref().unwrap().pos[1] + 6.3).abs() < 1e-3);
        if let Ok(out) = std::env::var("LOOK_OUT") {
            let (mut ed, mut a, dir) = crate::editor::rehearse_tests::troubled("articlook");
            let f = l.write_object(&dir.join("content")).unwrap().file;
            let doc = ed.doc.as_mut().unwrap();
            let id = doc.new_id();
            let t = doc.tiles.get_mut(&(0, 0)).unwrap();
            t.tile.objects.push(omsi_map::MapObject { file: f, id, pos: [120.0, 120.0, 0.0], ..Default::default() });
            t.touch_content();
            ed.set_tool(crate::editor::Tool::Select);
            ed.select(None);
            crate::editor::look_tests::look(&mut ed, &mut a, &dir, &format!("{out}/articulado.png"), glam::DVec3::new(120.0, 116.0, 1.4), 22.0, 215.0, 16.0, 11.0);
            let _ = std::fs::remove_dir_all(dir);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// A real bus (`REAL_BUS=folder that holds Vehicles`, `LOOK_OUT=dir`): every paint asked for
    /// (`PAINTS=0,3`) made light and drawn from in front and behind.
    #[test]
    fn a_real_bus_to_look_at() {
        let (Ok(root), Ok(out)) = (std::env::var("REAL_BUS"), std::env::var("LOOK_OUT")) else { return };
        let root = PathBuf::from(root);
        let roots = Roots { omsi: root.clone(), content: root.clone() };
        for v in crate::traffic::catalogue::Catalogue::scan(&[root.clone()]).vehicles.iter().filter(|v| v.rel.ends_with(".bus") && !v.rel.contains("OpenAgus")) {
            let names = paints(&roots, &v.rel);
            println!("REAL {} {} paints {names:?}", v.rel, names.len());
            let (mut ed, mut a, dir) = crate::editor::rehearse_tests::troubled("realbus");
            let to = dir.join("content");
            let mut x = 120.0;
            let which: Vec<Option<usize>> = std::env::var("PAINTS").ok().map(|p| p.split(',').map(|n| n.parse().ok()).collect()).unwrap_or(vec![None]);
            for (i, paint) in which.into_iter().enumerate() {
                let t = std::time::Instant::now();
                let l = Light::of(&roots, &v.rel, paint, Options::default()).unwrap();
                println!("REAL medium {} far {}", l.fewer(12_000, 0.03).faces.len(), l.fewer(3_000, 0.12).faces.len());
                println!("REAL {paint:?} {:?} {} pictures {} wheels in {:?}, size {:?}", l.saved, l.pictures.len(), l.wheels.len(), t.elapsed(), l.size());
                let f = l.write_object(&to).unwrap().file;
                let made = std::env::var("MADE").map(PathBuf::from).unwrap_or(to.clone());
                l.write_vehicle(&made).unwrap();
                if std::env::var("LODS").is_ok() {
                    for (k, m) in [l.fewer(12_000, 0.03), l.fewer(3_000, 0.12)].into_iter().enumerate() {
                        let (g, h) = (f.replace(".sco", &format!("_l{k}.sco")), format!("{}_l{k}.o3d", l.stem()));
                        let p = omsi_cfg::resolve_path(&to, &g);
                        std::fs::write(p.parent().unwrap().join("model").join(&h), openmapper_mesh::export::to_o3d(&m, &l.materials(&l.stem())).0).unwrap();
                        std::fs::write(&p, format!("[friendlyname]\nx\n\n[mesh]\n{h}\n")).unwrap();
                        let doc = ed.doc.as_mut().unwrap();
                        let id = doc.new_id();
                        let t = doc.tiles.get_mut(&(0, 0)).unwrap();
                        t.tile.objects.push(omsi_map::MapObject { file: g, id, pos: [x, 105.0, 0.0], rot: [0.0; 3], ..Default::default() });
                        t.touch_content();
                        x += 5.5;
                    }
                }
                for turn in [0.0, 180.0] {
                    let doc = ed.doc.as_mut().unwrap();
                    let id = doc.new_id();
                    let t = doc.tiles.get_mut(&(0, 0)).unwrap();
                    t.tile.objects.push(omsi_map::MapObject { file: f.clone(), id, pos: [x, 105.0 - i as f64 * 0.0, 0.0], rot: [turn, 0.0, 0.0], ..Default::default() });
                    t.touch_content();
                    x += 5.5;
                }
            }
            ed.set_tool(crate::editor::Tool::Select);
            ed.select(None);
            let mid = (120.0 + x - 5.5) * 0.5;
            for (n, yaw, pitch, far) in [("a", 215.0, 14.0, 19.0), ("b", 145.0, 14.0, 19.0), ("c", 30.0, 35.0, 24.0)] {
                crate::editor::look_tests::look(&mut ed, &mut a, &dir, &format!("{out}/real-{n}.png"), glam::DVec3::new(mid, 105.0, 1.4), far, yaw, pitch, 11.0);
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
