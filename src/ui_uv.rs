//! The UV editor (a window beside the edit mode, as Blender's UV Editor): the picture lies
//! still and the faces chosen on the building are moved over it. G, S and R move, size and
//! turn them after the mouse (X or Y keep them to one way, a click or Enter takes it, Esc
//! gives it up); their box is dragged and stretched by its handles; in the point mode each
//! corner is taken on its own. A photograph chosen or pasted goes on the faces, and can be
//! pulled straight by four points on it. The building's shape is never touched here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use glam::{Affine2, Vec2 as GVec2, Vec3};
use openmapper_mesh::edit::Selection;
use openmapper_mesh::Mesh;
use winit::keyboard::KeyCode;

use crate::editor::Editor;
use crate::facade;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::meshedit::Session;
use crate::theme::pal;

/// A face's corner: the face, and which of its corners.
type Corner = (usize, usize);

/// What the hand does with the corners taken.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Move {
    Shift,
    Size,
    Turn,
    /// By the box round them: which of its sides goes along (left, right, top, low).
    Box([bool; 4]),
}

/// A move going on: where the corners were, and where the pointer took hold.
struct Grab {
    what: Move,
    base: Vec<(Corner, GVec2)>,
    from: Pos2,
    /// Kept to one way (0: across, 1: down).
    only: Option<usize>,
    /// Begun by a key: it follows the pointer until a click.
    keyed: bool,
}

/// Four points on the photo, being put on the corners of the front.
struct Straight {
    pts: [[f32; 2]; 4],
}

pub struct UvEditor {
    /// The picture shown under the faces, the file it was read from, and its texels.
    tex: Option<(PathBuf, egui::TextureHandle, (u32, u32))>,
    zoom: f32,
    pan: Vec2,
    /// The corners taken, and the faces they were taken for.
    sel: BTreeSet<Corner>,
    of: BTreeSet<usize>,
    /// Point by point (else the faces as they are chosen, by their box).
    points: bool,
    /// The other faces shown too, faintly, and taken by a click.
    others: bool,
    grab: Option<Grab>,
    area: Option<(Pos2, Pos2)>,
    straight: Option<Straight>,
    /// The pointer is over the drawing: it takes the keys.
    pub over: bool,
    pointer: Option<Pos2>,
    paste: bool,
    dropped: Option<PathBuf>,
    /// The view is put round the faces next time it is drawn.
    see: bool,
}

impl Default for UvEditor {
    fn default() -> UvEditor {
        UvEditor { tex: None, zoom: 1.0, pan: Vec2::ZERO, sel: Default::default(), of: Default::default(), points: false, others: false, grab: None, area: None, straight: None, over: false, pointer: None, paste: false, dropped: None, see: true }
    }
}

/// What the window asks of the program.
#[derive(Default)]
pub struct Asks {
    pub error: Option<String>,
    /// The photos are done: out of the mode.
    pub leave: bool,
}

impl UvEditor {
    /// Afresh for a building.
    pub fn begin(&mut self) {
        *self = UvEditor::default();
    }

    pub fn paste(&mut self) {
        self.paste = true;
    }

    pub fn drop_file(&mut self, p: PathBuf) {
        self.dropped = Some(p);
    }

    /// Whether the faces follow the pointer: a click is for them, wherever it falls.
    pub fn holds(&self) -> bool {
        self.grab.as_ref().is_some_and(|g| g.keyed)
    }

    /// A key while the pointer is over the drawing, as Blender's: whether it was taken.
    pub fn key(&mut self, code: KeyCode, (ctrl, alt): (bool, bool), m: &mut Session) -> bool {
        if ctrl || alt {
            return false;
        }
        if let Some(g) = self.grab.as_mut() {
            match code {
                KeyCode::KeyX => g.only = if g.only == Some(0) { None } else { Some(0) },
                KeyCode::KeyY => g.only = if g.only == Some(1) { None } else { Some(1) },
                KeyCode::Escape => self.give_up(m),
                KeyCode::Enter | KeyCode::NumpadEnter => self.settle(m),
                _ => {}
            }
            return true;
        }
        if self.straight.is_some() && code == KeyCode::Escape {
            self.straight = None;
            return true;
        }
        if !self.over || self.straight.is_some() {
            return false;
        }
        match code {
            KeyCode::KeyG => self.start(m, Move::Shift),
            KeyCode::KeyS => self.start(m, Move::Size),
            KeyCode::KeyR => self.start(m, Move::Turn),
            KeyCode::KeyA => {
                let all = corners_of(m.mesh(), &self.of);
                self.sel = if self.sel.len() == all.len() { Default::default() } else { all };
            }
            KeyCode::Digit1 => self.points = true,
            KeyCode::Digit3 => self.points = false,
            KeyCode::Home | KeyCode::NumpadDecimal => self.see = true,
            // (the keys that change a mesh do nothing over the picture)
            KeyCode::KeyE | KeyCode::KeyI | KeyCode::KeyF | KeyCode::KeyM | KeyCode::KeyJ | KeyCode::KeyX | KeyCode::KeyY | KeyCode::KeyP | KeyCode::Delete | KeyCode::Backspace => {}
            _ => return false,
        }
        true
    }

    fn start(&mut self, m: &mut Session, what: Move) {
        if let Some(p) = self.pointer {
            self.take(m, what, p, true);
        }
    }

    fn take(&mut self, m: &mut Session, what: Move, from: Pos2, keyed: bool) {
        let base: Vec<(Corner, GVec2)> = self.sel.iter().filter_map(|c| Some((*c, *m.mesh().faces.get(c.0)?.uvs.get(c.1)?))).collect();
        if base.is_empty() {
            return;
        }
        m.checkpoint();
        m.live = true;
        self.grab = Some(Grab { what, base, from, only: None, keyed });
    }

    fn settle(&mut self, m: &mut Session) {
        if self.grab.take().is_some() {
            m.live = false;
            m.changed();
        }
    }

    fn give_up(&mut self, m: &mut Session) {
        if let Some(g) = self.grab.take() {
            put(m.mesh_mut(), &g.base, |p| p);
            m.live = false;
            m.drop_checkpoint();
            m.changed();
        }
    }
}

/// Every corner of these faces.
fn corners_of(mesh: &Mesh, faces: &BTreeSet<usize>) -> BTreeSet<Corner> {
    faces.iter().filter(|f| **f < mesh.faces.len()).flat_map(|f| (0..mesh.faces[*f].uvs.len()).map(move |i| (*f, i))).collect()
}

/// Corners put where `f` takes the places they had.
fn put(mesh: &mut Mesh, base: &[(Corner, GVec2)], f: impl Fn(GVec2) -> GVec2) {
    for ((face, i), at) in base {
        if let Some(uv) = mesh.faces.get_mut(*face).and_then(|x| x.uvs.get_mut(*i)) {
            *uv = f(*at);
        }
    }
}

/// How a move takes places on the picture. `wide`: the picture's width over its height, so a
/// turn turns what is seen; `d`: how far the pointer went (on the picture, 0..1 each way);
/// `size` and `angle`: how it went about the middle; `fine`: Shift, a fifth as far (by the box:
/// the proportions kept).
fn moved(what: Move, (lo, hi): (GVec2, GVec2), wide: f32, d: GVec2, size: f32, angle: f32, only: Option<usize>, fine: bool) -> Affine2 {
    let c = (lo + hi) * 0.5;
    let about = |m: Affine2| Affine2::from_translation(c) * m * Affine2::from_translation(-c);
    let slow = if fine { 0.2 } else { 1.0 };
    let one = |v: GVec2, still: f32| match only { Some(0) => GVec2::new(v.x, still), Some(_) => GVec2::new(still, v.y), None => v };
    match what {
        Move::Shift => Affine2::from_translation(one(d * slow, 0.0)),
        Move::Size => about(Affine2::from_scale(one(GVec2::splat((1.0 + (size - 1.0) * slow).max(0.001)), 1.0))),
        Move::Turn => {
            let k = GVec2::new(wide, 1.0);
            about(Affine2::from_scale(1.0 / k) * Affine2::from_angle(angle * slow) * Affine2::from_scale(k))
        }
        Move::Box([left, right, top, low]) => {
            const LEAST: f32 = 0.002;
            let (mut a, mut b) = (lo, hi);
            if left { a.x = (a.x + d.x).min(b.x - LEAST) }
            if right { b.x = (b.x + d.x).max(a.x + LEAST) }
            if top { a.y = (a.y + d.y).min(b.y - LEAST) }
            if low { b.y = (b.y + d.y).max(a.y + LEAST) }
            let was = (hi - lo).max(GVec2::splat(1e-6));
            if fine && (left || right) && (top || low) {
                let h = was.y * (b.x - a.x) / was.x;
                if top { a.y = b.y - h } else { b.y = a.y + h }
            }
            Affine2::from_translation(a) * Affine2::from_scale((b - a) / was) * Affine2::from_translation(-lo)
        }
    }
}

/// The faces laid as they stand on the building (metres; right, and down), wall beside wall
/// round its corners.
fn as_built(mesh: &Mesh, faces: &BTreeSet<usize>) -> Vec<(Corner, GVec2)> {
    struct Wall { n: Vec3, off: f32, faces: Vec<usize> }
    let mut walls: Vec<Wall> = Vec::new();
    for &f in faces.iter().filter(|f| **f < mesh.faces.len()) {
        let n = mesh.face_normal(f);
        let off = mesh.positions[mesh.faces[f].verts[0] as usize].dot(n);
        match walls.iter_mut().find(|w| w.n.dot(n) > 0.94 && (w.off - off).abs() < 0.5) {
            Some(w) => w.faces.push(f),
            None => walls.push(Wall { n, off, faces: vec![f] }),
        }
    }
    // (as one walks round it to the right, from after the widest gap)
    let turn = |w: &Wall| w.n.y.atan2(w.n.x);
    walls.sort_by(|a, b| turn(a).total_cmp(&turn(b)).then(a.off.total_cmp(&b.off)));
    if walls.len() > 1 {
        let gap = |i: usize| (turn(&walls[(i + 1) % walls.len()]) - turn(&walls[i])).rem_euclid(std::f32::consts::TAU);
        let widest = (0..walls.len()).max_by(|a, b| gap(*a).total_cmp(&gap(*b))).unwrap_or(0);
        let first = (widest + 1) % walls.len();
        walls.rotate_left(first);
    }
    let mut out = Vec::new();
    let mut x = 0.0;
    for w in &walls {
        let (right, down) = crate::building_gen::uv::frame(w.n);
        let at = |f: usize, i: usize| { let p = mesh.positions[mesh.faces[f].verts[i] as usize]; GVec2::new(p.dot(right), p.dot(down)) };
        let all: Vec<(Corner, GVec2)> = w.faces.iter().flat_map(|f| (0..mesh.faces[*f].uvs.len()).map(move |i| (*f, i))).map(|c| (c, at(c.0, c.1))).collect();
        let (lo, hi) = bounds(all.iter().map(|c| c.1));
        out.extend(all.into_iter().map(|(c, p)| (c, GVec2::new(p.x - lo.x + x, p.y))));
        x += hi.x - lo.x;
    }
    out
}

fn bounds(p: impl Iterator<Item = GVec2>) -> (GVec2, GVec2) {
    let b = p.fold((GVec2::MAX, GVec2::MIN), |b, p| (b.0.min(p), b.1.max(p)));
    if b.0.x > b.1.x { (GVec2::ZERO, GVec2::ZERO) } else { b }
}

/// The box of what is seen of faces laid as built: a wall goes on into the ground (the generated
/// ones a metre and a half, for slopes), and a front's photo ends at the street.
fn seen(flat: &[(Corner, GVec2)]) -> (GVec2, GVec2) {
    let (a, mut b) = bounds(flat.iter().map(|c| c.1));
    if a.y < -1.0 && b.y > 0.0 { b.y = 0.0 }
    (a, b)
}

/// The faces laid over a picture `wide` times as wide as high as they stand on the building,
/// none of them stretched: within `(lo, hi)` of it.
fn lay_as_built(mesh: &mut Mesh, faces: &BTreeSet<usize>, wide: f32, (lo, hi): (GVec2, GVec2)) {
    let flat = as_built(mesh, faces);
    let (a, b) = seen(&flat);
    let size = (b - a).max(GVec2::splat(1e-4));
    // (the picture's width in its heights)
    let room = (hi - lo) * GVec2::new(wide, 1.0);
    let k = (room.x / size.x).min(room.y / size.y);
    let m = (lo + hi) * 0.5;
    put(mesh, &flat, |p| m + (p - (a + b) * 0.5) * k / GVec2::new(wide, 1.0));
}

/// The faces over the whole picture (half a texel in: the game repeats pictures, and the far
/// edge would show along this one).
fn lay_whole(mesh: &mut Mesh, faces: &BTreeSet<usize>, size: (u32, u32)) {
    let flat = as_built(mesh, faces);
    let (a, b) = seen(&flat);
    let e = GVec2::new(0.5 / size.0.max(1) as f32, 0.5 / size.1.max(1) as f32);
    let k = (b - a).max(GVec2::splat(1e-4));
    put(mesh, &flat, |p| e + (p - a) / k * (GVec2::ONE - 2.0 * e));
}

/// The faces of the wall a face is part of: in its plane, give or take a window's reveal, and
/// joined to it.
pub fn wall_of(mesh: &Mesh, face: usize) -> BTreeSet<usize> {
    let mut got: BTreeSet<usize> = [face].into();
    if face >= mesh.faces.len() {
        return Default::default();
    }
    let n = mesh.face_normal(face);
    let off = |f: usize| mesh.positions[mesh.faces[f].verts[0] as usize].dot(n);
    let (right, _) = crate::building_gen::uv::frame(n);
    let span = |f: usize| bounds(mesh.faces[f].verts.iter().map(|v| { let p = mesh.positions[*v as usize]; GVec2::new(p.dot(right), p.z) }));
    let near = |a: usize, b: usize| { let (p, q) = (span(a), span(b)); p.0.x <= q.1.x + 0.05 && q.0.x <= p.1.x + 0.05 && p.0.y <= q.1.y + 0.05 && q.0.y <= p.1.y + 0.05 };
    let same: Vec<usize> = (0..mesh.faces.len()).filter(|f| mesh.face_normal(*f).dot(n) > 0.94 && (off(*f) - off(face)).abs() < 0.5).collect();
    let mut todo = vec![face];
    while let Some(a) = todo.pop() {
        for &b in &same {
            if !got.contains(&b) && near(a, b) {
                got.insert(b);
                todo.push(b);
            }
        }
    }
    got
}

/// The wall that looks at a point the most (in the object's frame), the wider before.
pub fn facing(mesh: &Mesh, eye: Vec3) -> BTreeSet<usize> {
    let mut left: BTreeSet<usize> = (0..mesh.faces.len()).filter(|f| mesh.face_normal(*f).z.abs() < 0.3).collect();
    let mut best: (f32, BTreeSet<usize>) = (f32::MIN, Default::default());
    while let Some(f) = left.pop_first() {
        let w = wall_of(mesh, f);
        left.retain(|x| !w.contains(x));
        let area: f32 = w.iter().map(|f| mesh.face_area(*f)).sum();
        let to = (eye - mesh.face_center(f)).normalize_or_zero();
        let score = mesh.face_normal(f).dot(to) * area.min(80.0).sqrt();
        if area > 1.0 && score > best.0 {
            best = (score, w);
        }
    }
    best.1
}

/// A photo's texture is called `foto_<mark>_<its own width>x<height>.dds`: what it says of the
/// photo's shape (its texels are powers of two, as the game wants them).
fn shape_of(name: &str) -> Option<f32> {
    let (w, h) = name.strip_prefix("foto_")?.rsplit_once('.')?.0.rsplit_once('_')?.1.split_once('x')?;
    let (w, h): (f32, f32) = (w.parse().ok()?, h.parse().ok()?);
    (w > 0.0 && h > 0.0).then_some(w / h)
}

/// The photo a texture was made from, as it was taken in.
fn photo_of(dir: &Path, name: &str) -> Option<PathBuf> {
    let mark = name.strip_prefix("foto_")?.split('_').next()?;
    let f = dir.parent()?.join("fotos").join(format!("{mark}.jpg"));
    f.is_file().then_some(f)
}

/// The side in texels a photo's gets: the power of two it loses nothing by, 2048 at most.
fn side(v: u32) -> u32 {
    v.clamp(4, 2048).next_power_of_two().min(2048)
}

/// A photo made a texture of the building: its file name and its texels. (The photo itself is
/// kept beside it.)
fn photo_texture(roots: &crate::install::Roots, m: &Session, img: image::DynamicImage) -> anyhow::Result<(String, (u32, u32))> {
    let (kept, img) = facade::take_picture(roots, &m.rel, img)?;
    let (w, h) = img.dimensions();
    let size = (side(w), side(h));
    let name = format!("foto_{}_{w}x{h}.dds", kept.trim_end_matches(".jpg"));
    let to = m.tex_dir.join(&name);
    if !to.is_file() {
        std::fs::create_dir_all(&m.tex_dir)?;
        let fit = if size == (w, h) { img } else { image::imageops::resize(&img, size.0, size.1, image::imageops::FilterType::CatmullRom) };
        std::fs::write(to, crate::import3d::textures::dds_dxt(&fit, 0))?;
    }
    Ok((name, size))
}

/// The material that shows a texture, made if there is none.
fn material_with(m: &mut Session, name: &str) -> u32 {
    let mats = &mut m.src.model.materials;
    if let Some(i) = mats.iter().position(|x| x.texture.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(name))) {
        return i as u32;
    }
    mats.push(openmapper_mesh::Material { name: format!("Foto {}", mats.len() + 1), color: [1.0; 4], texture: Some(name.into()), specular: [0.03; 3], ..Default::default() });
    mats.len() as u32 - 1
}

/// A photo on the faces chosen, laid as they stand on the building in the middle of it.
pub fn photo_on(roots: &crate::install::Roots, m: &mut Session, img: image::DynamicImage) -> anyhow::Result<()> {
    let faces = m.sel.faces.clone();
    anyhow::ensure!(!faces.is_empty(), "{}", tr("Choose the faces on the building first: click one, Shift adds more", "Choose the faces on the building first: click one, Shift adds more"));
    let (name, _) = photo_texture(roots, m, img)?;
    m.checkpoint();
    let mat = material_with(m, &name);
    let mesh = m.mesh_mut();
    for f in &faces { mesh.faces[*f].material = mat }
    lay_as_built(mesh, &faces, shape_of(&name).unwrap_or(1.0), (GVec2::ZERO, GVec2::ONE));
    m.changed();
    Ok(())
}

/// The front between four points of the photo under the faces, pulled straight, over the whole
/// of them.
pub(crate) fn straighten(roots: &crate::install::Roots, m: &mut Session, file: &Path, pts: &[[f32; 2]; 4]) -> anyhow::Result<()> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let from = photo_of(&m.tex_dir, &name).unwrap_or_else(|| file.to_path_buf());
    let img = crate::models::picture(None, Some(&from)).ok_or_else(|| anyhow::anyhow!("{}", tr("The photo could not be read:", "Фотографию не удалось прочитать:")))?;
    let img = facade::straight(&img, pts);
    let faces = m.sel.faces.clone();
    let (name, size) = photo_texture(roots, m, image::DynamicImage::ImageRgba8(img))?;
    m.checkpoint();
    let mat = material_with(m, &name);
    let mesh = m.mesh_mut();
    for f in &faces { mesh.faces[*f].material = mat }
    lay_whole(mesh, &faces, size);
    m.changed();
    Ok(())
}

const PICTURES: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "tga", "dds", "tif", "tiff", "webp"];

/// The window, while it is open and a mesh is being edited.
pub fn window(ctx: &egui::Context, st: &mut UvEditor, open: &mut bool, ed: &mut Editor, roots: Option<&crate::install::Roots>) -> Asks {
    let mut asks = Asks::default();
    st.over = false;
    let Some(m) = ed.mesh.as_mut().filter(|m| m.editing) else { return asks };
    if !*open {
        if st.grab.is_some() { st.settle(m) }
        return asks;
    }
    let mut keep_open = true;
    let title = if m.photo { icons::labelled(Icon::Image, tr("Photos on its walls", "Photos on its walls")) } else { icons::labelled(Icon::Texture, tr("UV editor", "UV-редактор")) };
    egui::Window::new(title).id(egui::Id::new("uv editor")).open(&mut keep_open).default_size([720.0, 640.0]).resizable(true).show(ctx, |ui| contents(ui, st, m, roots, &mut asks));
    if !keep_open {
        st.settle(m);
        st.straight = None;
        asks.leave = m.photo;
    }
    *open = keep_open;
    asks
}

pub(crate) fn contents(ui: &mut egui::Ui, st: &mut UvEditor, m: &mut Session, roots: Option<&crate::install::Roots>, asks: &mut Asks) {
    // (the corners taken follow the faces chosen on the building)
    if st.of != m.sel.faces {
        st.of = m.sel.faces.clone();
        st.sel = corners_of(m.mesh(), &st.of);
        st.straight = None;
        st.grab = None;
        st.see = true;
    }
    let bring = |st: &mut UvEditor, m: &mut Session, asks: &mut Asks, img: anyhow::Result<image::DynamicImage>| {
        let Some(roots) = roots else { return };
        match img.and_then(|i| photo_on(roots, m, i)) {
            Ok(()) => (st.see, st.straight) = (true, None),
            Err(e) => asks.error = Some(e.to_string()),
        }
    };
    let read = |p: &Path| facade::read_picture(p).map_err(|e| anyhow::anyhow!("{} {e}", tr("The photo could not be read:", "Фотографию не удалось прочитать:")));
    if let Some(p) = st.dropped.take() {
        bring(st, m, asks, read(&p));
    }
    if std::mem::take(&mut st.paste) {
        let got = match crate::ui_facade::copied_picture() {
            Some(Ok(i)) => Ok(image::DynamicImage::ImageRgba8(i)),
            Some(Err(p)) => read(&p),
            None => Err(anyhow::anyhow!("{}", tr("There is no picture copied. Take a screenshot (Print Screen, or Windows + Shift + S) and paste it here", "There is no picture copied. Take a screenshot (Print Screen, or Windows + Shift + S) and paste it here"))),
        };
        bring(st, m, asks, got);
    }
    // the picture of the faces chosen (or of the first face)
    let mat = m.sel.faces.iter().next().and_then(|f| m.mesh().faces.get(*f)).or_else(|| m.mesh().faces.first()).map(|f| f.material as usize).unwrap_or(0);
    let name = m.src.model.materials.get(mat).and_then(|x| x.texture.clone());
    let path = name.as_ref().map(|t| m.tex_dir.join(t));
    if st.tex.as_ref().map(|t| &t.0) != path.as_ref() {
        st.tex = path.as_ref().and_then(|p| {
            let img = crate::models::picture(None, Some(p))?;
            let size = img.dimensions();
            // (no larger than the graphics take)
            let most = ui.ctx().input(|i| i.max_texture_side).max(256) as u32;
            let k = (most as f32 / size.0.max(size.1) as f32).min(1.0);
            let img = if k < 1.0 { image::imageops::resize(&img, ((size.0 as f32 * k) as u32).max(1), ((size.1 as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle) } else { img };
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            Some((p.clone(), ui.ctx().load_texture(format!("uv {}", p.display()), ci, egui::TextureOptions::LINEAR), size))
        });
        st.see = true;
    }
    let size = st.tex.as_ref().map_or((1, 1), |t| t.2);
    let wide = name.as_deref().and_then(shape_of).unwrap_or(size.0 as f32 / size.1.max(1) as f32);

    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Image, tr("Choose a photo…", "Выбрать фото…"))).on_hover_text(tr("It goes on the faces chosen on the building. Or drop it onto the window", "It goes on the faces chosen on the building. Or drop it onto the window")).clicked() && let Some(p) = rfd::FileDialog::new().add_filter(tr("Pictures", "Картинки"), &PICTURES).pick_file() {
            bring(st, m, asks, read(&p));
        }
        if ui.button(icons::labelled(Icon::Paste, tr("Paste a screenshot", "Paste a screenshot"))).on_hover_text(tr("What you copied with Print Screen, or with Windows + Shift + S. Ctrl + V does the same", "What you copied with Print Screen, or with Windows + Shift + S. Ctrl + V does the same")).clicked() {
            st.paste = true;
        }
        // the building's pictures: another one under the same faces
        let mut names: Vec<String> = Vec::new();
        for t in m.src.model.materials.iter().filter_map(|x| x.texture.clone()) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&t)) { names.push(t) }
        }
        let shown = |t: &str| match names.iter().filter(|n| n.starts_with("foto_")).position(|n| n == t) { Some(i) => format!("{} {}", tr("Photo", "Photo"), i + 1), None => t.to_string() };
        let mut pick = None;
        egui::ComboBox::from_id_salt("uv picture").width(150.0).selected_text(name.as_deref().map(shown).unwrap_or_else(|| "—".into())).show_ui(ui, |ui| {
            for t in &names {
                if ui.selectable_label(name.as_ref() == Some(t), shown(t)).clicked() { pick = Some(t.clone()) }
            }
        }).response.on_hover_text(tr("The picture under the faces chosen: any of the building's", "The picture under the faces chosen: any of the building's"));
        if let Some(t) = pick.filter(|t| name.as_ref() != Some(t) && !m.sel.faces.is_empty()) {
            m.checkpoint();
            let mat = material_with(m, &t);
            let faces = m.sel.faces.clone();
            for f in faces { m.mesh_mut().faces[f].material = mat }
            m.changed();
        }
        let can = !m.sel.faces.is_empty() && st.tex.is_some() && st.straight.is_none();
        if ui.add_enabled(can, egui::Button::new(icons::labelled(Icon::AutoFix, tr("Pull it straight", "Pull it straight")))).on_hover_text(tr("For a photo taken from one side: put four points on the corners of the front, and it covers the faces, straight", "For a photo taken from one side: put four points on the corners of the front, and it covers the faces, straight")).clicked() {
            st.straight = Some(Straight { pts: [[0.15, 0.15], [0.85, 0.15], [0.85, 0.85], [0.15, 0.85]] });
            (st.zoom, st.pan) = (1.0, Vec2::ZERO);
        }
    });
    if st.straight.is_some() {
        pulling(ui, st, m, roots, wide, asks);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (p, label, tip) in [(false, tr("Move and stretch", "Move and stretch"), tr("The faces chosen, all together (3)", "The faces chosen, all together (3)")), (true, tr("Point by point", "Point by point"), tr("Each corner of the faces on its own (1)", "Each corner of the faces on its own (1)"))] {
            if ui.selectable_label(st.points == p, label).on_hover_text(tip).clicked() {
                st.points = p;
                if !p { st.sel = corners_of(m.mesh(), &st.of) }
            }
        }
        ui.separator();
        let some = !m.sel.faces.is_empty();
        let faces = m.sel.faces.clone();
        let list: Vec<usize> = faces.iter().copied().collect();
        let act = |m: &mut Session, f: &dyn Fn(&mut Mesh)| m.apply(|mesh, _, _| { f(mesh); None });
        if ui.add_enabled(some, egui::Button::new(tr("As on the building", "As on the building"))).on_hover_text(tr("Each face where it stands on the wall, in its own proportions, where they lie now", "Each face where it stands on the wall, in its own proportions, where they lie now")).clicked() {
            let now = bounds(st.sel.iter().filter_map(|c| m.mesh().faces.get(c.0)?.uvs.get(c.1).copied()));
            let now = if now.1.x - now.0.x < 1e-3 || now.1.y - now.0.y < 1e-3 { (GVec2::ZERO, GVec2::ONE) } else { now };
            act(m, &|mesh| lay_as_built(mesh, &faces, wide, now));
        }
        if ui.add_enabled(some, egui::Button::new(icons::labelled(Icon::Fit, tr("The whole picture", "The whole picture")))).on_hover_text(tr("Stretched over all of the picture", "Stretched over all of the picture")).clicked() {
            act(m, &|mesh| lay_whole(mesh, &faces, size));
        }
        if ui.add_enabled(some, egui::Button::new(icons::labelled(Icon::Rotate, "90°"))).clicked() {
            let c = bounds(list.iter().flat_map(|f| m.mesh().faces[*f].uvs.clone()));
            let t = moved(Move::Turn, c, wide, GVec2::ZERO, 1.0, std::f32::consts::FRAC_PI_2, None, false);
            act(m, &|mesh| openmapper_mesh::uv::transform(mesh, &list, t));
        }
        if ui.add_enabled(some, egui::Button::new(icons::labelled(Icon::Swap, tr("Mirror", "Отразить")))).clicked() {
            act(m, &|mesh| openmapper_mesh::uv::flip(mesh, &list, true));
        }
        crate::ui::check(ui, &mut st.others, tr("The other faces too", "The other faces too"));
        if !m.photo {
            ui.menu_button(tr("More", "Больше"), |ui| more(ui, m, &list));
        }
    });
    drawing(ui, st, m, wide);
}

/// The rest of what can be done with UVs, for a mesh being made.
fn more(ui: &mut egui::Ui, m: &mut Session, faces: &[usize]) {
    use openmapper_mesh::uv;
    let op = |m: &mut Session, f: &dyn Fn(&mut Mesh)| m.apply(|mesh, _, _| { f(mesh); None });
    if ui.button(icons::labelled(Icon::AutoFix, tr("Smart unwrap", "Умная развёртка"))).on_hover_text(tr("Every flat side apart in the picture, no faces on top of one another (all faces if none is selected)", "Каждая плоская сторона отдельно на картинке, грани не лежат друг на друге (все, если ничего не выделено)")).clicked() {
        op(m, &|mesh| uv::unwrap(mesh, faces, uv::Unwrap::Smart { angle_deg: 66.0 }, 0.01));
    }
    if ui.button(icons::labelled(Icon::Cube, tr("Box unwrap", "Развёртка коробкой"))).on_hover_text(tr("The six sides of a box apart in the picture", "Шесть сторон коробки отдельно на картинке")).clicked() {
        op(m, &|mesh| uv::unwrap(mesh, faces, uv::Unwrap::Cube { size: 1.0 }, 0.01));
    }
    if ui.button(icons::labelled(Icon::SwapVert, tr("Flip", "Отразить"))).on_hover_text(tr("Top to bottom", "Сверху вниз")).clicked() {
        op(m, &|mesh| uv::flip(mesh, faces, false));
    }
    if ui.button(tr("Pack islands", "Упаковать острова")).clicked() {
        op(m, &|mesh| uv::pack(mesh, faces, 0.01, true));
    }
    if ui.button(tr("Average island scale", "Выровнять масштаб островов")).clicked() {
        op(m, &|mesh| uv::average_scale(mesh, faces));
    }
    if ui.button(tr("Seams from islands", "Швы по островам")).clicked() {
        op(m, &uv::seams_from_islands);
    }
}

/// The wheel sizes the view about the pointer, the middle or right button moves it.
fn view(ui: &egui::Ui, st: &mut UvEditor, resp: &egui::Response, rect: Rect, wide: f32) -> (Pos2, Vec2) {
    let frame = |st: &UvEditor| {
        let high = ((rect.width() - 60.0) / wide).min(rect.height() - 70.0).max(20.0) * st.zoom;
        let side = Vec2::new(high * wide, high);
        (rect.center() - side * 0.5 + st.pan, side)
    };
    if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
        st.pan += resp.drag_delta();
    }
    if let Some(p) = resp.hover_pos() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let (o, s) = frame(st);
            let at = (p - o) / s;
            st.zoom = (st.zoom * (1.0 + scroll * 0.002)).clamp(0.1, 60.0);
            let (o, s) = frame(st);
            st.pan += p - (o + at * s);
        }
    }
    frame(st)
}

/// The picture and the faces over it, taken by the hand.
fn drawing(ui: &mut egui::Ui, st: &mut UvEditor, m: &mut Session, wide: f32) {
    let (rect, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::splat(240.0)), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, pal().view);
    if std::mem::take(&mut st.see) {
        // (the picture whole, and the faces if they reach past it)
        let (lo, hi) = bounds(st.sel.iter().filter_map(|c| m.mesh().faces.get(c.0)?.uvs.get(c.1).copied()).chain([GVec2::ZERO, GVec2::ONE]));
        let span = (hi - lo).max_element().clamp(1.0, 8.0);
        st.zoom = 1.0 / span;
        st.pan = Vec2::ZERO;
        let (_, s) = view(ui, st, &resp, rect, wide);
        let c = (lo + hi) * 0.5 - GVec2::splat(0.5);
        st.pan = if span > 1.0 { -Vec2::new(c.x * s.x, c.y * s.y) } else { Vec2::ZERO };
    }
    let (origin, side) = view(ui, st, &resp, rect, wide);
    let on = |uv: GVec2| Pos2::new(origin.x + uv.x * side.x, origin.y + uv.y * side.y);
    let under = |p: Pos2| GVec2::new((p.x - origin.x) / side.x, (p.y - origin.y) / side.y);
    // the picture once, and its repeats faintly round it
    let unit = Rect::from_min_size(origin, side);
    if let Some((_, h, _)) = &st.tex {
        for dy in -2..=2 {
            for dx in -2..=2 {
                let r = unit.translate(Vec2::new(dx as f32 * side.x, dy as f32 * side.y));
                if r.intersects(rect) {
                    painter.image(h.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), if dx == 0 && dy == 0 { Color32::WHITE } else { Color32::from_gray(60) });
                }
            }
        }
    } else {
        painter.rect_filled(unit, 0.0, Color32::from_gray(45));
    }
    painter.rect_stroke(unit, 0.0, Stroke::new(1.0, Color32::from_gray(160)), egui::StrokeKind::Middle);

    let pointer = ui.input(|i| i.pointer.latest_pos());
    st.pointer = pointer;
    st.over = resp.hovered() || (st.grab.is_some() && pointer.is_some_and(|p| rect.contains(p)));
    let shift = ui.input(|i| i.modifiers.shift);
    let uv_of = |m: &Session, c: &Corner| m.mesh().faces.get(c.0).and_then(|f| f.uvs.get(c.1)).copied();
    // a move going on
    if let Some(g) = &st.grab && let Some(p) = pointer {
        let b = bounds(g.base.iter().map(|x| x.1));
        let c = on((b.0 + b.1) * 0.5);
        let d = p - g.from;
        let (r0, r1) = ((g.from - c).length().max(8.0), (p - c).length());
        let turn = { let (a, b) = (g.from - c, p - c); (a.x * b.y - a.y * b.x).atan2(a.x * b.x + a.y * b.y) };
        let t = moved(g.what, b, wide, GVec2::new(d.x / side.x, d.y / side.y), r1 / r0, turn, g.only, shift);
        put(m.mesh_mut(), &g.base, |q| t.transform_point2(q));
        m.changed();
        let (keyed, only) = (g.keyed, g.only);
        if let Some(way) = only {
            let (a, b) = if way == 0 { (Pos2::new(rect.min.x, c.y), Pos2::new(rect.max.x, c.y)) } else { (Pos2::new(c.x, rect.min.y), Pos2::new(c.x, rect.max.y)) };
            painter.line_segment([a, b], Stroke::new(1.0, if way == 0 { Color32::from_rgb(230, 80, 80) } else { Color32::from_rgb(110, 200, 90) }));
        }
        if keyed {
            if ui.input(|i| i.pointer.primary_pressed()) { st.settle(m) } else if ui.input(|i| i.pointer.secondary_pressed()) { st.give_up(m) }
        } else if !ui.input(|i| i.pointer.primary_down()) {
            st.settle(m);
        }
        ui.ctx().request_repaint();
    }
    // the faces
    let faces: Vec<usize> = if st.others { (0..m.mesh().faces.len()).collect() } else { st.of.iter().copied().collect() };
    let faces: Vec<usize> = { let mesh = m.mesh(); let mat = st.of.iter().next().and_then(|a| mesh.faces.get(*a)).map(|f| f.material); faces.into_iter().filter(|f| mesh.faces.get(*f).is_some_and(|f| mat.is_none_or(|x| x == f.material))).collect() };
    for &f in &faces {
        let Some(face) = m.mesh().faces.get(f) else { continue };
        let pts: Vec<Pos2> = face.uvs.iter().map(|uv| on(*uv)).collect();
        let chosen = st.of.contains(&f);
        if chosen {
            for t in m.mesh().triangulate_face(f) {
                painter.add(egui::Shape::convex_polygon(t.iter().map(|k| pts[*k]).collect(), Color32::from_rgba_unmultiplied(255, 140, 40, 38), Stroke::NONE));
            }
        }
        painter.add(egui::Shape::closed_line(pts, if chosen { Stroke::new(1.5, Color32::from_rgb(255, 160, 60)) } else { Stroke::new(1.0, Color32::from_rgba_unmultiplied(235, 235, 240, 110)) }));
    }
    let taken: Vec<GVec2> = st.sel.iter().filter_map(|c| uv_of(m, c)).collect();
    let b = bounds(taken.iter().copied());
    let frame = Rect::from_two_pos(on(b.0), on(b.1));
    let handles = [([true, false, true, false], 0.0, 0.0), ([false, false, true, false], 0.5, 0.0), ([false, true, true, false], 1.0, 0.0), ([true, false, false, false], 0.0, 0.5), ([false, true, false, false], 1.0, 0.5), ([true, false, false, true], 0.0, 1.0), ([false, false, false, true], 0.5, 1.0), ([false, true, false, true], 1.0, 1.0)];
    let place = |x: f32, y: f32| frame.min + Vec2::new(frame.width() * x, frame.height() * y);
    let near_handle = |p: Pos2| handles.iter().map(|h| (h.0, place(h.1, h.2).distance(p))).filter(|h| h.1 < 11.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0);
    let of = st.of.clone();
    let near_point = |p: Pos2, m: &Session| corners_of(m.mesh(), &of).into_iter().filter_map(|c| Some((c, on(uv_of(m, &c)?).distance(p)))).filter(|c| c.1 < 11.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0);
    if st.points {
        for c in corners_of(m.mesh(), &st.of) {
            let Some(p) = uv_of(m, &c).map(on) else { continue };
            let on = st.sel.contains(&c);
            painter.rect(Rect::from_center_size(p, Vec2::splat(if on { 8.0 } else { 6.0 })), 1.0, if on { Color32::from_rgb(255, 160, 60) } else { Color32::BLACK }, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Middle);
        }
    } else if !taken.is_empty() {
        painter.rect_stroke(frame, 0.0, Stroke::new(1.0, pal().accent), egui::StrokeKind::Middle);
        for h in handles {
            painter.rect(Rect::from_center_size(place(h.1, h.2), Vec2::splat(9.0)), 1.0, Color32::WHITE, Stroke::new(1.5, pal().accent), egui::StrokeKind::Middle);
        }
    }
    // the hand
    if st.grab.is_none() {
        if let Some(p) = resp.hover_pos() && st.area.is_none() {
            let icon = if st.points { near_point(p, m).map(|_| egui::CursorIcon::Grab) } else {
                match near_handle(p) {
                    Some([l, r, t, b]) if (l || r) && (t || b) => Some(if (l && t) || (r && b) { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw }),
                    Some([l, r, ..]) => Some(if l || r { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical }),
                    None => frame.contains(p).then_some(egui::CursorIcon::Move),
                }
            };
            if let Some(i) = icon { ui.ctx().set_cursor_icon(i) }
        }
        let press = ui.input(|i| i.pointer.press_origin()).filter(|p| rect.contains(*p));
        if resp.drag_started_by(egui::PointerButton::Primary) && let Some(p) = press {
            if st.points {
                match near_point(p, m) {
                    Some(c) => {
                        // (the corners that lie on one another go together)
                        if !st.sel.contains(&c) {
                            let at = uv_of(m, &c).unwrap_or_default();
                            let with: BTreeSet<Corner> = corners_of(m.mesh(), &st.of).into_iter().filter(|o| uv_of(m, o).is_some_and(|q| q.distance(at) < 1e-4)).collect();
                            if shift { st.sel.extend(with) } else { st.sel = with }
                        }
                        st.take(m, Move::Shift, p, false);
                    }
                    None => st.area = Some((p, p)),
                }
            } else if let Some(h) = near_handle(p) {
                st.take(m, Move::Box(h), p, false);
            } else if !taken.is_empty() {
                st.take(m, Move::Shift, p, false);
            }
        }
        if resp.clicked() && let Some(p) = resp.interact_pointer_pos() {
            let uv = under(p);
            if st.points {
                let with: BTreeSet<Corner> = near_point(p, m).and_then(|c| uv_of(m, &c)).map(|at| corners_of(m.mesh(), &st.of).into_iter().filter(|o| uv_of(m, o).is_some_and(|q| q.distance(at) < 1e-4)).collect()).unwrap_or_default();
                if !shift { st.sel = with } else if with.is_subset(&st.sel) { st.sel.retain(|c| !with.contains(c)) } else { st.sel.extend(with) }
            } else if st.others && let Some(f) = faces.iter().rev().copied().find(|f| inside(uv, &m.mesh().faces[*f].uvs)) {
                let mut s: BTreeSet<usize> = if shift { m.sel.faces.clone() } else { Default::default() };
                if !s.remove(&f) { s.insert(f); }
                m.mode = openmapper_mesh::edit::SelectMode::Face;
                m.sel = Selection::from_faces(m.mesh(), s);
            }
        }
    }
    if let Some((a, _)) = st.area {
        let b = pointer.unwrap_or(a);
        st.area = Some((a, b));
        let r = Rect::from_two_pos(a, b);
        painter.rect(r, 0.0, Color32::from_white_alpha(18), Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Middle);
        if !ui.input(|i| i.pointer.primary_down()) {
            let with: BTreeSet<Corner> = corners_of(m.mesh(), &st.of).into_iter().filter(|c| uv_of(m, c).is_some_and(|q| r.contains(on(q)))).collect();
            if shift { st.sel.extend(with) } else { st.sel = with }
            st.area = None;
        }
        ui.ctx().request_repaint();
    }
    let help = if st.of.is_empty() {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, tr("Click a face of the building (Shift adds more)", "Click a face of the building (Shift adds more)"), egui::FontId::proportional(17.0), Color32::WHITE);
        ""
    } else if st.holds() {
        tr("X or Y: one way only · Shift: finer · click: leave it here · Esc: as it was", "X or Y: one way only · Shift: finer · click: leave it here · Esc: as it was")
    } else if st.points {
        tr("Drag a point · Shift adds · drag beside them: a box · G move · S size · R turn · wheel: nearer", "Drag a point · Shift adds · drag beside them: a box · G move · S size · R turn · wheel: nearer")
    } else {
        tr("Drag: move · handles: stretch (Shift keeps the shape) · G move · S size · R turn · wheel: nearer · right button: the view", "Drag: move · handles: stretch (Shift keeps the shape) · G move · S size · R turn · wheel: nearer · right button: the view")
    };
    caption(&painter, rect, help);
}

fn caption(painter: &egui::Painter, rect: Rect, text: &str) {
    if text.is_empty() {
        return;
    }
    let g = painter.layout(text.to_string(), egui::FontId::proportional(12.0), Color32::from_gray(225), rect.width() - 20.0);
    let r = Rect::from_min_size(Pos2::new(rect.min.x + 6.0, rect.max.y - g.size().y - 10.0), g.size() + Vec2::new(12.0, 6.0));
    painter.rect_filled(r, 3.0, Color32::from_black_alpha(170));
    painter.galley(r.min + Vec2::new(6.0, 3.0), g, Color32::WHITE);
}

/// The photo with its four points, and round the one in hand a glass that shows it larger.
fn pulling(ui: &mut egui::Ui, st: &mut UvEditor, m: &mut Session, roots: Option<&crate::install::Roots>, wide: f32, asks: &mut Asks) {
    let mut done = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Put the four points on the corners of the front", "Put the four points on the corners of the front"));
        done = ui.button(icons::labelled(Icon::Check, tr("Done: put it on the faces", "Done: put it on the faces"))).clicked();
        if ui.button(tr("Cancel", "Отмена")).clicked() { st.straight = None }
    });
    let (rect, resp) = ui.allocate_exact_size(ui.available_size().max(Vec2::splat(240.0)), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, pal().view);
    let (origin, side) = view(ui, st, &resp, rect, wide);
    let Some((file, tex)) = st.tex.as_ref().map(|t| (t.0.clone(), t.1.id())) else { return };
    let Some(s) = st.straight.as_mut() else { return };
    let frame = Rect::from_min_size(origin, side);
    painter.image(tex, frame, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_gray(130));
    let on = |c: [f32; 2]| origin + Vec2::new(c[0] * side.x, c[1] * side.y);
    let id = resp.id.with("point");
    let near = |p: Pos2, s: &Straight| (0..4).map(|i| (i, on(s.pts[i]).distance(p))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 < 40.0).map(|n| n.0);
    let mut held = None;
    if resp.dragged_by(egui::PointerButton::Primary) {
        let press = ui.input(|i| i.pointer.press_origin());
        let got: Option<(usize, Vec2)> = ui.data(|d| d.get_temp(id)).or_else(|| press.and_then(|p| near(p, s).map(|i| (i, on(s.pts[i]) - p))));
        if let (Some((i, off)), Some(p)) = (got, resp.interact_pointer_pos()) {
            ui.data_mut(|d| d.insert_temp(id, (i, off)));
            let q = (p + off - origin) / side;
            let mut pts = s.pts;
            pts[i] = [q.x.clamp(0.0, 1.0), q.y.clamp(0.0, 1.0)];
            if facade::sound(&pts.map(|c| GVec2::from(c) * 100.0)) { s.pts = pts }
            held = Some(i);
        }
    } else {
        ui.data_mut(|d| d.remove::<(usize, Vec2)>(id));
    }
    // (as bright as it is where it will be shown)
    let mut lit = egui::Mesh::with_texture(tex);
    for c in s.pts { lit.vertices.push(egui::epaint::Vertex { pos: on(c), uv: Pos2::new(c[0], c[1]), color: Color32::WHITE }) }
    lit.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(lit);
    painter.add(egui::Shape::closed_line(s.pts.map(on).to_vec(), Stroke::new(1.5, pal().accent)));
    for (i, c) in s.pts.iter().enumerate().filter(|c| held != Some(c.0)) {
        painter.circle(on(*c), 8.0, Color32::from_white_alpha(if i == 0 { 230 } else { 200 }), Stroke::new(2.5, pal().accent));
        painter.circle_filled(on(*c), 2.0, pal().accent);
    }
    if let Some(i) = held {
        // the glass, in the corner away from the hand
        const R: f32 = 80.0;
        let c = s.pts[i];
        let p = on(c);
        let at = Pos2::new(if p.x < rect.center().x { rect.max.x - R - 14.0 } else { rect.min.x + R + 14.0 }, rect.min.y + R + 14.0);
        let glass = Rect::from_center_size(at, Vec2::splat(2.0 * R));
        let half = Vec2::new(R / 5.0 / side.x, R / 5.0 / side.y) * st.zoom.max(1.0);
        painter.rect_filled(glass, 0.0, Color32::BLACK);
        // (only what of it lies on the photo)
        let uv = Rect::from_center_size(Pos2::new(c[0], c[1]), half * 2.0);
        let seen = uv.intersect(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        let to = |q: Pos2| Pos2::new(glass.min.x + (q.x - uv.min.x) / uv.width() * glass.width(), glass.min.y + (q.y - uv.min.y) / uv.height() * glass.height());
        painter.image(tex, Rect::from_min_max(to(seen.min), to(seen.max)), seen, Color32::WHITE);
        for (a, b) in [(Vec2::new(-R, 0.0), Vec2::new(R, 0.0)), (Vec2::new(0.0, -R), Vec2::new(0.0, R))] { painter.line_segment([at + a, at + b], Stroke::new(1.0, pal().accent)) ; }
        painter.rect_stroke(glass, 0.0, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
        painter.circle_stroke(p, 5.0, Stroke::new(1.5, pal().accent));
    }
    caption(&painter, rect, tr("Wheel: nearer · right button: move the photo", "Wheel: nearer · right button: move the photo"));
    if done && let (Some(roots), Some(s)) = (roots, st.straight.take()) {
        match straighten(roots, m, &file, &s.pts) {
            Ok(()) => st.see = true,
            Err(e) => asks.error = Some(e.to_string()),
        }
    }
}

fn inside(p: GVec2, poly: &[GVec2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
    }
    c
}

#[cfg(test)]
#[path = "ui_uv_tests.rs"]
mod tests;
