//! A light copy of a vehicle that is installed, for the AI and for standing in a depot: only
//! what is seen of it from outside (body, doors, wheels, mirrors), its windows black so that
//! nobody misses what was inside, fewer triangles and smaller pictures, its own paint. The
//! vehicle itself is read and never changed.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Vec2, Vec3};
use openmapper_mesh::modifiers::{self, Modifier};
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
    /// The most triangles of the body.
    pub triangles: usize,
    /// The longer side of a picture at most (pixels).
    pub pictures: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { triangles: 6000, pictures: 1024 }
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
}

/// A triangle of the vehicle, with what it is painted with.
struct Tri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
    material: u32,
}

/// The names of the paints a vehicle has.
pub fn paints(roots: &Roots, rel: &str) -> Vec<String> {
    let load = |r: &Path| { let p = omsi_cfg::resolve_path(r, rel); omsi_cfg::vfs::exists(&p).then(|| VehicleType::load_ai(&roots.omsi, &p).ok()).flatten() };
    load(&roots.content).or_else(|| load(&roots.omsi)).map(|t| t.paint_schemes.iter().map(|s| s.name.clone()).collect()).unwrap_or_default()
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
}

impl Light {
    /// Made of the vehicle file `rel`, in its paint number `paint`.
    pub fn of(roots: &Roots, rel: &str, paint: Option<usize>, o: Options) -> Result<Light, String> {
        let path = [&roots.content, &roots.omsi].into_iter().map(|r| omsi_cfg::resolve_path(r, rel)).find(|p| omsi_cfg::vfs::exists(p)).ok_or_else(|| format!("{} {rel}", tr("Not found:", "Не найдено:")))?;
        let ty = Arc::new(VehicleType::load(&roots.omsi, &path).map_err(|e| format!("{rel}: {e:#}"))?);
        // (what its script shows once it is set up, and its paint asks for)
        let mut v = VehicleInstance::new(ty.clone(), VehicleHost::new(SimClock::default()));
        v.apply_paint_vars(paint);
        let scheme = paint.and_then(|i| ty.paint_schemes.get(i));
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
                        if alpha == 2 && solid < 0.85 { material = 0 }
                    }
                    if clear { material = 0 }
                    own.push(Tri { p, uv, material });
                }
            }
            match wheel {
                Some(w) => match wheels.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&w)) { Some(x) => x.1.append(&mut own), None => wheels.push((w, own)) },
                None => tris.append(&mut own),
            }
        }
        if tris.is_empty() {
            return Err(format!("{rel}: {}", tr("nothing of it could be read (its models may be locked)", "nothing of it could be read (its models may be locked)")));
        }
        let split = tris.len();
        let whose: Vec<usize> = wheels.iter().map(|w| w.1.len()).collect();
        tris.extend(wheels.iter_mut().flat_map(|w| std::mem::take(&mut w.1)));
        let seen = outside(&tris);
        // (which materials are left, in the order they come)
        let mut slots: Vec<u32> = vec![0];
        let mut mesh = |from: usize, to: usize, most: usize| -> Mesh {
            let mut out = Mesh::default();
            let mut at: HashMap<[i32; 3], u32> = HashMap::new();
            for (t, look) in tris[from..to].iter().zip(&seen[from..to]) {
                let Some(look) = look else { continue };
                let slot = slots.iter().position(|s| *s == t.material).unwrap_or_else(|| { slots.push(t.material); slots.len() - 1 }) as u32;
                let v = t.p.map(|p| { let k = (p * 2000.0).round().as_ivec3().to_array(); *at.entry(k).or_insert_with(|| out.add_vertex(p)) });
                if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] { continue }
                let uv = if t.material == 0 || t.material >= PLAIN { [Vec2::splat(0.5); 3] } else { t.uv };
                let turned = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).dot(*look) < 0.0;
                let (v, uv) = if turned { ([v[0], v[2], v[1]], [uv[0], uv[2], uv[1]]) } else { (v, uv) };
                let mut f = Face::new(v.to_vec(), uv.to_vec(), slot);
                f.smooth = true;
                out.faces.push(f);
            }
            if out.faces.len() > most {
                out = modifiers::apply(&out, &Modifier::Decimate { ratio: most as f32 / out.faces.len() as f32 }, &modifiers::Context { operand: &|_| None, ground: None });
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
        let mut heavy = 0u64;
        for p in &pictures { if let Some(i) = &p.image { heavy += i.width as u64 * i.height as u64 * 4 } }
        let kept: Vec<image::RgbaImage> = slots.iter().map(|s| match *s {
            0 => image::RgbaImage::from_fn(16, 16, |_, y| { let k = 15 + (15 - y as u8) / 3; image::Rgba([k, k + 1, k + 3, 255]) }),
            s if s >= PLAIN => { let c = colours[(s - PLAIN) as usize]; image::RgbaImage::from_pixel(8, 8, image::Rgba([c[0], c[1], c[2], 255])) }
            s => {
                let p = &pictures[s as usize - 1];
                match p.image.as_ref().and_then(|i| image::RgbaImage::from_raw(i.width, i.height, i.rgba.clone())) {
                    Some(mut i) => {
                        // (solid throughout: what let light through is a window of the copy)
                        i.pixels_mut().for_each(|p| p.0[3] = 255);
                        let k = o.pictures as f32 / i.width().max(i.height()) as f32;
                        if k < 1.0 { image::imageops::resize(&i, ((i.width() as f32 * k) as u32).max(4), ((i.height() as f32 * k) as u32).max(4), image::imageops::FilterType::Triangle) } else { i }
                    }
                    None => { log::warn!("light copy: {} cannot be read", p.path.display()); image::RgbaImage::from_pixel(8, 8, image::Rgba([150, 150, 150, 255])) }
                }
            }
        }).collect();
        let saved = Saved {
            triangles: (was, body.faces.len() + made.iter().map(|w| w.mesh.faces.len()).sum::<usize>()),
            pictures: (heavy, kept.iter().map(|p| p.width() as u64 * p.height() as u64 * 4).sum()),
        };
        Ok(Light { paint: scheme.map(|s| s.name.clone()), ty, body, wheels: made, pictures: kept, saved })
    }

    /// The box it takes (least and greatest corner).
    pub fn size(&self) -> (Vec3, Vec3) {
        self.body.positions.iter().chain(self.wheels.iter().flat_map(|w| &w.mesh.positions)).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)))
    }

    fn materials(&self, stem: &str) -> Vec<Material> {
        (0..self.pictures.len()).map(|i| Material { name: format!("M{i}"), color: [1.0; 4], texture: Some(format!("{stem}_{i}.png")), specular: [if i == 0 { 0.6 } else { 0.25 }; 3], power: 40.0, ..Default::default() }).collect()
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

    /// Written as a vehicle of its own for the AI's lists: its file.
    pub fn write_vehicle(&self, content: &Path) -> anyhow::Result<String> {
        let stem = self.stem();
        let car = !self.ty.def.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bus"));
        let rel = format!("{FOLDER}\\{stem}.{}", if car { "ovh" } else { "bus" });
        let path = omsi_cfg::resolve_path(content, &rel);
        let dir = path.parent().unwrap_or(content);
        std::fs::create_dir_all(dir.join("model"))?;
        self.write_pictures(&dir.join("texture"), &stem)?;
        let materials = self.materials(&stem);
        let mut cfg = String::from("[LOD]\n0.01\n\n");
        std::fs::write(dir.join("model").join(format!("{stem}.o3d")), openmapper_mesh::export::to_o3d(&self.body, &materials).0)?;
        let _ = write!(cfg, "[mesh]\n{stem}.o3d\n\n");
        for (i, w) in self.wheels.iter().enumerate() {
            std::fs::write(dir.join("model").join(format!("{stem}_r{i}.o3d")), openmapper_mesh::export::to_o3d(&w.mesh, &materials).0)?;
            let _ = write!(cfg, "[mesh]\n{stem}_r{i}.o3d\n\n[newanim]\norigin_trans\n{}\n{}\n{}\nanim_rot\n{}\n57.3\n\n", w.centre.x, w.centre.y, w.centre.z, w.variable);
        }
        std::fs::write(dir.join("model").join(format!("{stem}.cfg")), cfg)?;
        let d = &self.ty.def;
        let (lo, hi) = self.size();
        let bb = d.bounding_box.unwrap_or([hi.x - lo.x, hi.y - lo.y, hi.z - lo.z, 0.0, (hi.y + lo.y) * 0.5, (hi.z + lo.z) * 0.5]);
        let plain = |s: &str| s.chars().filter(|c| c.is_ascii() && *c != '[').collect::<String>();
        let mut t = String::new();
        let _ = write!(t, "[friendlyname]\n{}\n{} (IA)\n{}\n\n[description]\nCopia liviana para la IA hecha por Open Agus de {}. No pesa como el original y no se maneja.\n[end]\n\n", plain(&d.manufacturer), plain(&d.type_name), plain(self.paint.as_deref().unwrap_or("Standard")), plain(&d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
        if car { t.push_str("[type]\n0\n\n") }
        let _ = write!(t, "[ai_veh_type]\n{}\n\n[model]\nmodel\\{stem}.cfg\n\n[boundingbox]\n{}\n{}\n{}\n{}\n{}\n{}\n\n", d.ai_veh_type, bb[0], bb[1], bb[2], bb[3], bb[4], bb[5]);
        let _ = write!(t, "[mass]\n{}\n\n[momentofintertia]\n{}\n{}\n{}\n\n[schwerpunkt]\n{}\n\n[rollwiderstand]\n{}\n\n[rot_pnt_long]\n{}\n\n[inv_min_turnradius]\n{}\n\n[ai_deltaheight]\n{}\n\n", d.mass, d.moment_of_inertia[0], d.moment_of_inertia[1], d.moment_of_inertia[2], d.cog_height, d.rolling_resistance, d.rot_pnt_long, d.inv_min_turn_radius, d.ai_delta_height);
        for a in &d.axles {
            let _ = write!(t, "[newachse]\nachse_long\n{}\nachse_maxwidth\n{}\nachse_minwidth\n{}\nachse_raddurchmesser\n{}\nachse_feder\n{}\nachse_maxforce\n{}\nachse_daempfer\n{}\nachse_antrieb\n{}\n\n", a.long, a.max_width, a.min_width, a.wheel_diameter, a.spring, a.max_force, a.damper, a.driven as u8);
        }
        std::fs::write(&path, t)?;
        Ok(rel)
    }

    /// Written as an object that stands where it is put: its file.
    pub fn write_object(&self, content: &Path) -> anyhow::Result<String> {
        let stem = self.stem();
        let rel = format!("{STILL}\\{stem}.sco");
        let path = omsi_cfg::resolve_path(content, &rel);
        let dir = path.parent().unwrap_or(content);
        std::fs::create_dir_all(dir.join("model"))?;
        self.write_pictures(&dir.join("texture"), &stem)?;
        let mut all = self.body.clone();
        for w in &self.wheels { all.append(&w.mesh, 0); }
        std::fs::write(dir.join("model").join(format!("{stem}.o3d")), openmapper_mesh::export::to_o3d(&all, &self.materials(&stem)).0)?;
        let (lo, hi) = self.size();
        let plain = |s: &str| s.chars().filter(|c| c.is_ascii() && *c != '[').collect::<String>();
        std::fs::write(&path, format!("[friendlyname]\n{} {} {}\n\n[groups]\n2\nOpen Agus\nColectivos\n\n[boundingbox]\n{}\n{}\n{}\n{}\n{}\n{}\n\n[mesh]\n{stem}.o3d\n", plain(&self.ty.def.manufacturer), plain(&self.ty.def.type_name), plain(self.paint.as_deref().unwrap_or("")), hi.x - lo.x, hi.y - lo.y, hi.z - lo.z, (hi.x + lo.x) * 0.5, (hi.y + lo.y) * 0.5, (hi.z + lo.z) * 0.5))?;
        Ok(rel)
    }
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

/// The copy of `rel` in paint `paint`, made and written as a vehicle unless it is there.
pub fn vehicle(roots: &Roots, rel: &str, paint: Option<usize>) -> Result<(String, Saved), String> {
    let l = Light::of(roots, rel, paint, Options::default())?;
    let f = l.write_vehicle(&roots.content).map_err(|e| format!("{e:#}"))?;
    Ok((f, l.saved))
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
        let o = l.write_object(&d).unwrap();
        let m = crate::assets::load_object(&omsi_cfg::resolve_path(&d, &o), &d, &d).unwrap();
        assert!((m.hi.y - m.lo.y - 12.0).abs() < 0.3);
        if let Ok(out) = std::env::var("LOOK_OUT") {
            let (mut ed, mut a, dir) = crate::editor::rehearse_tests::troubled("copylook");
            let to = dir.join("content");
            let roots = Roots { omsi: d.clone(), content: d.clone() };
            let l = Light::of(&roots, &rel, None, Options::default()).unwrap();
            for (x, f) in [(120.0, l.write_object(&to).unwrap()), (126.0, l.write_object(&to).unwrap())] {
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
}
