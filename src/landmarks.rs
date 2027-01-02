//! Buildings of Argentina, modelled after their photographs: the Obelisk of Buenos Aires on
//! its island, its stations Once and Constitución, the Casa Rosada, the Congress and the
//! Cabildo; of Morón the town hall and its square, the cathedral, the railway station and
//! its square, the university, the hospital, the cemetery, the football ground and others. Their files are written into the content folder the first
//! time they are wanted, and all of them can be put where they really stand on a map that has
//! its place on the Earth. The ring of real road round
//! the island of Texalar is laid apart from it.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use glam::{DVec2, Vec3};

use crate::assets::Assets;
use crate::doc::{tile_of, tile_origin};
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::render::object_matrix;
use crate::road_maker::RoadSpec;
use crate::roundabout::Core;

/// Where they lie in the content folder.
const FOLDER: &str = "Sceneryobjects\\OpenAgus\\Argentina";
/// Morón's have their own: maps made before there were others look for them there.
const MORON: &str = "Sceneryobjects\\OpenAgus\\Moron";

static FILES: [(&str, &[u8]); 2] = [(MORON, include_bytes!("../assets/moron/moron.zip")), (FOLDER, include_bytes!("../assets/argentina/argentina.zip"))];

pub struct Piece {
    pub stem: &'static str,
    /// The place of the model's own origin, and how far it is turned from north, clockwise.
    pub at: (f64, f64),
    pub turn: f64,
    /// Those of one number stand on ground of one height.
    ground: usize,
    /// What of the model's own plan stands on level ground, going round it (none: the whole
    /// of its box).
    plan: &'static [(f32, f32)],
    /// The ground is left as it is (walls with foundations): only the height is taken from it.
    lies: bool,
}

const ENTRADA: &[(f32, f32)] = &[(13.3, -5.7), (-2.1, 11.2), (-9.5, 4.5), (6.0, -12.4)];
const FONDO: &[(f32, f32)] = &[(138.1, 245.5), (139.5, 174.4), (129.3, 163.2), (69.4, 221.9), (-37.6, 118.2), (-58.6, 119.6), (-156.2, 137.0), (-167.0, -54.1), (-161.8, -60.5), (-70.9, -82.6), (45.4, -110.9), (166.1, 125.3), (280.5, 7.2)];
const BASE: &[(f32, f32)] = &[(21.4, -45.3), (-13.4, -32.8), (-124.6, 12.6), (-127.7, 16.6), (-118.8, 46.3), (-113.0, 49.3), (57.3, 39.4), (59.9, 34.0), (48.5, -2.2)];
const PREDIO: &[(f32, f32)] = &[(-53.1, 112.3), (-48.1, 71.3), (-42.0, 4.6), (-37.5, 1.3), (2.8, 5.0), (11.0, 4.5), (36.9, 7.1), (55.1, 8.9), (59.0, 12.8), (44.6, 125.2)];
const ENFRENTE: &[(f32, f32)] = &[(-12.0, -49.1), (18.0, -28.7), (48.0, -8.3), (48.3, 2.0), (45.0, 130.0), (22.0, 134.0), (17.0, 152.0), (17.0, 212.0), (-38.0, 214.0), (-38.0, -31.5), (-16.0, -33.0)];
const LIBERTAD: &[(f32, f32)] = &[(-84.9, 23.2), (-9.0, -0.8), (2.8, -7.6), (19.3, -7.5), (20.7, -13.5), (88.4, -38.9), (94.4, 389.7), (28.3, 391.4), (20.0, 382.6), (1.5, 364.1), (-28.8, 350.9), (-36.3, 332.1), (-89.3, 333.5)];
const LINEA_1: &[(f32, f32)] = &[(-8.8, -15.4), (-7.0, -17.4), (1.9, -18.0), (4.0, -19.7), (20.7, -19.7), (21.0, -5.0), (31.7, -5.0), (31.7, 6.6), (21.1, 15.5), (12.2, 28.2), (6.4, 33.6), (0.0, 36.8), (-5.5, 41.9), (-8.8, 43.4)];
const EDO: &[(f32, f32)] = &[(-15.8, 25.2), (0.3, 26.7), (10.2, 26.7), (13.5, 26.4), (24.0, 26.4), (24.0, 15.2), (61.4, 12.2), (61.4, -7.5), (63.0, -7.6), (63.0, -15.0), (61.4, -15.1), (61.4, -22.5), (3.2, -22.5), (2.7, -55.1), (-16.4, -55.1)];
const ISLA: &[(f32, f32)] = &[(16.1, -6.9), (-15.0, -6.9), (-18.5, -6.0), (-21.1, -4.4), (-23.1, -1.8), (-23.4, 0.5), (-22.2, 3.4), (-19.2, 5.8), (-12.4, 7.5), (-5.1, 8.3), (4.7, 8.4), (20.7, 6.7), (27.0, 5.4), (28.7, 4.5), (29.1, 3.5), (28.7, -2.7), (27.7, -5.1), (24.2, -6.1)];
const RONDA: &[(f32, f32)] = &[(21.4, -0.5), (23.1, 11.3), (17.5, 22.0), (6.8, 27.3), (-5.0, 25.3), (-13.4, 16.7), (-21.4, 0.5), (-23.1, -11.3), (-17.5, -22.0), (-6.8, -27.3), (5.0, -25.3), (13.4, -16.7)];

/// The Obelisk stands in the middle of Corrientes and 9 de Julio.
const OBELISCO: (f64, f64) = (-34.603711, -58.381617);

pub const PIECES: [Piece; 27] = [
    Piece { stem: "Moron_Municipalidad", at: (-34.6506943, -58.6218961), turn: 2.67, ground: 0, plan: &[], lies: false },
    Piece { stem: "Moron_Plaza_San_Martin", at: (-34.6511902, -58.6219340), turn: 0.0, ground: 0, plan: &[], lies: false },
    Piece { stem: "Moron_Catedral", at: (-34.6517939, -58.6215813), turn: 181.5, ground: 0, plan: &[], lies: false },
    Piece { stem: "Moron_Estacion", at: (-34.6482367, -58.6191631), turn: 0.42, ground: 1, plan: &[], lies: false },
    Piece { stem: "Moron_Plaza_La_Roche", at: (-34.6486463, -58.6190211), turn: 0.0, ground: 1, plan: &[], lies: false },
    Piece { stem: "Moron_Universidad", at: (-34.64692005, -58.62013365), turn: 0.63, ground: 2, plan: &[], lies: false },
    Piece { stem: "Moron_Plaza_Cultura", at: (-34.6471199, -58.6202), turn: 0.63, ground: 2, plan: &[], lies: false },
    Piece { stem: "Moron_Comida_Rapida", at: (-34.6497875, -58.621175), turn: 271.5, ground: 3, plan: &[], lies: false },
    Piece { stem: "Moron_Tokio", at: (-34.6491976, -58.6183297), turn: 0.0, ground: 4, plan: &[], lies: false },
    Piece { stem: "Moron_Hospital", at: (-34.6589366, -58.6093409), turn: 225.5, ground: 5, plan: &[], lies: false },
    Piece { stem: "Moron_Cementerio", at: (-34.6606954, -58.6254428), turn: 0.0, ground: 6, plan: ENTRADA, lies: false },
    Piece { stem: "Moron_Cementerio_fondo", at: (-34.66345, -58.6292), turn: 0.0, ground: 7, plan: FONDO, lies: true },
    Piece { stem: "Moron_Cancha", at: (-34.6619988, -58.631794), turn: 2.73, ground: 8, plan: &[], lies: false },
    Piece { stem: "Moron_Base_Aerea", at: (-34.6729578, -58.6312387), turn: 0.0, ground: 9, plan: BASE, lies: false },
    Piece { stem: "Moron_Rotonda_Texalar", at: (-34.6927908, -58.6374374), turn: 0.0, ground: 10, plan: RONDA, lies: false },
    Piece { stem: "Moron_Predio_216", at: (-34.6451761, -58.611133), turn: 229.5, ground: 11, plan: PREDIO, lies: false },
    Piece { stem: "Libertad_Predio_216", at: (-34.7082897, -58.6781939), turn: 133.0, ground: 12, plan: LIBERTAD, lies: false },
    Piece { stem: "Obelisco", at: OBELISCO, turn: 355.0, ground: 13, plan: &[], lies: false },
    Piece { stem: "Obelisco_Isla", at: OBELISCO, turn: 355.0, ground: 13, plan: ISLA, lies: false },
    Piece { stem: "Buenos_Aires_Estacion_Once", at: (-34.60831, -58.406253), turn: 266.2, ground: 14, plan: &[], lies: false },
    Piece { stem: "Buenos_Aires_Estacion_Constitucion", at: (-34.627861, -58.380699), turn: 178.7, ground: 15, plan: &[], lies: false },
    Piece { stem: "Buenos_Aires_Casa_Rosada", at: (-34.6082306, -58.3707082), turn: 88.0, ground: 16, plan: &[], lies: false },
    Piece { stem: "Buenos_Aires_Congreso", at: (-34.6097679, -58.3921647), turn: 265.0, ground: 17, plan: &[], lies: false },
    Piece { stem: "Buenos_Aires_Cabildo", at: (-34.6088005, -58.3735801), turn: 266.8, ground: 18, plan: &[], lies: false },
    // (the yard over the street from the depot of Morón, on ground of the same height)
    Piece { stem: "Moron_Predio_216_Enfrente", at: (-34.64475, -58.61085), turn: 83.0, ground: 11, plan: ENFRENTE, lies: false },
    // (the yards of two lines by the station of Morón)
    Piece { stem: "Moron_Terminal_Linea_1", at: (-34.64715, -58.61715), turn: 0.0, ground: 19, plan: LINEA_1, lies: false },
    Piece { stem: "Moron_Terminal_EDO", at: (-34.6476204, -58.6218272), turn: 0.0, ground: 20, plan: EDO, lies: false },
];

/// The yards that vehicles drive into: their floor is an object of its own, which wheels ride on
/// (`[surface]`; an object that is one stops nobody, and its walls have to).
const FLOORS: [&str; 7] = ["Libertad_Predio_216", "Moron_Base_Aerea", "Moron_Cementerio", "Moron_Predio_216", "Moron_Predio_216_Enfrente", "Moron_Terminal_EDO", "Moron_Terminal_Linea_1"];

/// How many objects there are: the pieces, the two squares without their trees, the floors.
pub const OBJECTS: usize = PIECES.len() + 2 + FLOORS.len();

/// The floor that goes with an object, if it is a yard with one.
pub fn floor_of(file: &str) -> Option<String> {
    if !is_one(file) { return None }
    let name = file.rsplit(['\\', '/']).next()?;
    FLOORS.iter().find(|f| name.eq_ignore_ascii_case(&format!("{f}.sco"))).map(|f| format!("{MORON}\\{f}_piso.sco"))
}

/// The floor of yard `id` laid under it, the two kept together as a group.
pub fn lay_floor(doc: &mut crate::doc::Document, k: crate::doc::TileKey, id: i64) -> Option<i64> {
    let o = doc.tiles.get(&k)?.tile.objects.iter().find(|o| o.id == id)?.clone();
    let file = floor_of(&o.file)?;
    let new = doc.new_id();
    let t = doc.tiles.get_mut(&k)?;
    t.tile.objects.push(omsi_map::MapObject { file, id: new, pos: o.pos, rot: o.rot, ..Default::default() });
    t.touch_content();
    match crate::mapgroups::group_of(&doc.groups, id) {
        Some(g) => doc.groups[g].ids.push(new),
        None => {
            let name = o.file.rsplit('\\').next().unwrap_or("").trim_end_matches(".sco").replace('_', " ");
            doc.groups.push(crate::mapgroups::MapGroup { name, ids: vec![id, new] });
        }
    }
    Some(new)
}

/// The yards a map has had since before 0.9.30 get their floor. How many.
pub fn lay_floors(doc: &mut crate::doc::Document) -> usize {
    let mut todo = Vec::new();
    for (k, t) in &doc.tiles {
        for o in &t.tile.objects {
            let Some(f) = floor_of(&o.file) else { continue };
            let has = doc.tiles.iter().any(|(q, t)| t.tile.objects.iter().any(|x| x.file.eq_ignore_ascii_case(&f) && (tile_origin(*q) + DVec2::new(x.pos[0], x.pos[1])).distance(tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])) < 2.0));
            if !has { todo.push((*k, o.id)) }
        }
    }
    todo.into_iter().filter(|(k, id)| lay_floor(doc, *k, *id).is_some()).count()
}

/// The roundabout of Texalar: its island is as wide as this all round a line this long, which
/// lies this far off north, clockwise; the ring of road runs round it.
const ISLAND: (f64, f64, f64) = (19.38, 18.02, 26.3);
const TEXALAR: &str = "Moron_Rotonda_Texalar";

impl Piece {
    pub fn file(&self) -> String {
        let folder = if self.stem.starts_with("Moron_") || self.stem.starts_with("Libertad_") { MORON } else { FOLDER };
        format!("{folder}\\{}.sco", self.stem)
    }

    /// Whether a file is this piece (a square without its trees stands for the square).
    fn is(&self, file: &str) -> bool {
        let name = file.rsplit(['\\', '/']).next().unwrap_or("");
        is_one(file) && [format!("{}.sco", self.stem), format!("{}_sin_arboles.sco", self.stem)].iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    /// Where it stands on a map, and how far it is turned there.
    fn place(&self, geo: &Georef) -> (DVec2, f64) {
        let at = geo.world(self.at.0, self.at.1);
        // (which way north is there, on this map)
        let n = geo.world(self.at.0 + 1e-4, self.at.1) - at;
        (at, (self.turn + n.x.atan2(n.y).to_degrees()).rem_euclid(360.0))
    }

    /// Its plan, going round it: its own, or its box.
    fn round(&self, (lo, hi): (Vec3, Vec3)) -> Vec<DVec2> {
        if self.plan.is_empty() {
            return [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|p| DVec2::new(p.0 as f64, p.1 as f64)).to_vec();
        }
        self.plan.iter().map(|p| DVec2::new(p.0 as f64, p.1 as f64)).collect()
    }
}

/// Whether an object is one of these.
pub fn is_one(rel: &str) -> bool {
    // (asked of every object of the catalogue: nothing is copied for it)
    [MORON, FOLDER].iter().any(|folder| {
        let mut c = rel.bytes().map(|b| if b == b'/' { b'\\' } else { b.to_ascii_lowercase() });
        folder.bytes().all(|f| c.next() == Some(f.to_ascii_lowercase())) && c.next() == Some(b'\\')
    })
}

/// Whether their folders are all in the content folder.
pub fn installed(content: &Path) -> bool {
    FILES.iter().all(|(folder, _)| omsi_cfg::resolve_path(content, folder).is_dir())
}

/// The files written into the content folder, those that are there already left alone; the
/// objects among all of them.
pub fn install(content: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let (mut out, mut wrote) = (Vec::new(), false);
    for (folder, files) in FILES {
        let dir = omsi_cfg::resolve_path(content, folder);
        let mut z = zip::ZipArchive::new(Cursor::new(files))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(name) = f.enclosed_name() else { continue };
            if f.is_dir() {
                continue;
            }
            let to = dir.join(&name);
            if to.metadata().map(|m| m.len()).ok() != Some(f.size()) {
                if let Some(p) = to.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let mut b = Vec::with_capacity(f.size() as usize);
                f.read_to_end(&mut b)?;
                std::fs::write(&to, b)?;
                wrote = true;
            }
            if name.extension().is_some_and(|e| e == "sco") {
                out.push(to);
            }
        }
    }
    if wrote {
        crate::hot::own_change();
    }
    Ok(out)
}

/// What came of putting them down.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Put {
    pub put: usize,
    pub there: usize,
    /// Where the map has no tile.
    pub off: usize,
    /// Buildings of the program's own making that stood in the way.
    pub cleared: usize,
}

struct Todo {
    piece: &'static Piece,
    at: DVec2,
    turn: f64,
    round: Vec<DVec2>,
}

/// Whether the models of all of them are read (asked for here, side by side).
pub fn ready(assets: &mut Assets) -> bool {
    static ALL: [Piece; PIECES.len()] = PIECES;
    ALL.iter().filter(|p| assets.object(&p.file()).is_none() && !assets.failed(&p.file())).count() == 0
}

/// All of them put where they stand, the ground under each made level, the generated
/// buildings in their way taken off: one undo step. (Their files are installed.) No street is
/// laid or changed: that of the roundabout is [`texalar_street`]'s.
pub fn put_all(ed: &mut Editor, assets: &mut Assets, geo: Georef) -> Put {
    let mut r = Put::default();
    let mut todo: Vec<Todo> = Vec::new();
    static ALL: [Piece; PIECES.len()] = PIECES;
    for p in &ALL {
        let (at, turn) = p.place(&geo);
        let Some(doc) = ed.doc.as_ref() else { return r };
        if doc.tiles.iter().any(|(k, t)| t.tile.objects.iter().any(|o| p.is(&o.file) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])).distance(at) < 30.0)) {
            r.there += 1;
        } else if !doc.tiles.contains_key(&tile_of(at)) {
            r.off += 1;
        } else if let Some(m) = assets.object_wait(&p.file(), 10_000) {
            todo.push(Todo { piece: p, at, turn, round: p.round((m.lo, m.hi)) });
        }
    }
    if todo.is_empty() {
        return r;
    }
    let Some(doc) = ed.doc.as_mut() else { return r };
    ed.history.begin(tr("Buildings of Argentina", "Buildings of Argentina"));
    ed.history.touch_global(doc);
    let mut floor = [None; PIECES.len()];
    // the ground: of each group the height in the middle of what is there
    for (g, floor) in floor.iter_mut().enumerate() {
        let mut zs: Vec<f64> = Vec::new();
        for t in todo.iter().filter(|t| t.piece.ground == g) {
            let m = object_matrix(glam::DVec3::ZERO, [t.turn, 0.0, 0.0]);
            let mut see = |p: DVec2| {
                let q = m.transform_point3(Vec3::new(p.x as f32, p.y as f32, 0.0));
                zs.push(doc.ground(t.at + DVec2::new(q.x as f64, q.y as f64)));
            };
            if t.piece.lies {
                // (along the walls)
                t.round.windows(2).for_each(|w| (0..8).for_each(|i| see(w[0].lerp(w[1], i as f64 / 8.0))));
                continue;
            }
            let (lo, hi) = t.round.iter().fold((t.round[0], t.round[0]), |b, p| (b.0.min(*p), b.1.max(*p)));
            for i in 0..=12 {
                for j in 0..=12 {
                    let p = lo + (hi - lo) * DVec2::new(i as f64 / 12.0, j as f64 / 12.0);
                    if out_of(&t.round, p) < 0.5 {
                        see(p);
                    }
                }
            }
        }
        zs.sort_by(f64::total_cmp);
        let Some(level) = zs.get(zs.len() / 2).copied() else { continue };
        *floor = Some(level);
        for t in todo.iter().filter(|t| t.piece.ground == g && !t.piece.lies) {
            let reach = t.round.iter().map(|p| p.length()).fold(0.0, f64::max);
            crate::editor::level_ground_about(doc, &mut ed.history, t.at, t.turn, reach, level, |p| out_of(&t.round, p));
        }
    }
    // what was generated there
    let mut gone = Vec::new();
    for (k, t) in &doc.tiles {
        for o in t.tile.objects.iter().filter(|o| crate::building_gen::is_generated(&o.file)) {
            let w = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            if todo.iter().any(|t| {
                let d = w - t.at;
                let l = object_matrix(glam::DVec3::ZERO, [t.turn, 0.0, 0.0]).inverse().transform_point3(Vec3::new(d.x as f32, d.y as f32, 0.0));
                !t.piece.lies && out_of(&t.round, DVec2::new(l.x as f64, l.y as f64)) == 0.0
            }) {
                gone.push((*k, o.id));
            }
        }
    }
    r.cleared = gone.len();
    for (k, id) in gone {
        ed.history.touch_tile(doc, k);
        doc.delete_object(k, id);
    }
    for t in &todo {
        let k = tile_of(t.at);
        ed.history.touch_tile(doc, k);
        let id = doc.new_id();
        let p = t.at - tile_origin(k);
        // (its front may stand where the level ground runs out into the slope about)
        let z = floor[t.piece.ground].map_or(0.0, |l| l - doc.ground(t.at));
        if let Some(tile) = doc.tiles.get_mut(&k) {
            tile.tile.objects.push(omsi_map::MapObject { file: t.piece.file(), id, pos: [p.x, p.y, z], rot: [t.turn, 0.0, 0.0], ..Default::default() });
            tile.touch_content();
            r.put += 1;
        }
        ed.history.touch_groups(doc);
        lay_floor(doc, k, id);
    }
    ed.history.commit();
    ed.save_groups();
    r
}

/// How far a place is outside a plan (0 inside).
fn out_of(round: &[DVec2], p: DVec2) -> f64 {
    let (mut inside, mut near) = (false, f64::MAX);
    for i in 0..round.len() {
        let (a, b) = (round[i], round[(i + 1) % round.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
        near = near.min(crate::roads::dist_to_segment(p, a, b));
    }
    if inside { 0.0 } else { near }
}

/// A ring of road: what it runs round, how far off its middle line, its type and half width.
pub(crate) struct RingRoad {
    pub core: Core,
    pub r: f64,
    pub rel: String,
    pub half: f64,
}

/// The street of the roundabout of Texalar alone, a ring round where its island stands: the
/// streets that ran across it are cut back to it and joined, as the roundabout of the Roads
/// tool does. One undo step. Whether it was laid (not where it lies already); None: not on
/// the map's tiles.
pub fn texalar_street(ed: &mut Editor, assets: &mut Assets, geo: Georef) -> Option<bool> {
    let (at, turn) = PIECES.iter().find(|p| p.stem == TEXALAR)?.place(&geo);
    let g = ed.ring_road(assets, at, turn)?;
    let laid = ed.doc.as_ref()?.tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().map(|s| (tile_origin(*k), s))).any(|(o, s)| {
        !s.deleted && s.file.eq_ignore_ascii_case(&g.rel) && (g.core.dist(o + DVec2::new(s.pos[0], s.pos[1])) - g.r).abs() < 1.0
    });
    if laid {
        return Some(false);
    }
    if ed.ring_is_free(assets, &g) {
        return Some(ed.lay_ring_alone(assets, &g));
    }
    let kept = ed.road_type.replace(g.rel.clone());
    ed.build_ring(assets, at.extend(ed.doc.as_ref()?.ground(at)), g.core, g.r);
    ed.road_type = kept;
    Some(true)
}

impl Editor {
    /// The ring round the island at `at`: its road type written if it is not there yet. None
    /// where it would run off the map's tiles, or its type cannot be read.
    pub(crate) fn ring_road(&mut self, assets: &mut Assets, at: DVec2, turn: f64) -> Option<RingRoad> {
        let content = self.content_dir.clone()?;
        let dir = content.join("Splines").join("openMapper").join("texture");
        let spec = ring_type(&dir);
        let rel = spec.write(&content).ok()?;
        let half = assets.spline_wait(&rel, 10_000)?.half_width as f64;
        let core = Core::oval(at, turn + ISLAND.2, ISLAND.1);
        // (its roadway's inner edge lies along the island's kerb)
        let r = ISLAND.0 - spec.edges().0 as f64;
        let doc = self.doc.as_ref()?;
        let on = |i: i32| { let (q, u) = core.place(i as f64 * 11.25, r); doc.tiles.contains_key(&tile_of(q + u * (r + half))) };
        (0..32).all(on).then_some(RingRoad { core, r, rel, half })
    }

    /// Whether no street of the map comes where the ring would lie.
    pub(crate) fn ring_is_free(&self, assets: &mut Assets, g: &RingRoad) -> bool {
        let Some(doc) = self.doc.as_ref() else { return false };
        for (k, t) in &doc.tiles {
            for s in t.tile.splines.iter().filter(|s| !s.deleted) {
                let Some(half) = assets.spline(&s.file).filter(|m| m.joinable()).map(|m| m.half_width as f64) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(*k));
                let n = (s.length / 2.0).ceil().max(1.0) as usize;
                if (0..=n).any(|i| g.core.dist(c.point_at(s.length * i as f64 / n as f64).truncate()) < g.r + g.half + half) {
                    return false;
                }
            }
        }
        true
    }
}

/// The ring's road type, as the library has it.
pub fn ring_file() -> String {
    format!("Splines\\openMapper\\{}.sli", RoadSpec { name: RING.into(), ..Default::default() }.file_stem())
}

const RING: &str = "OA Rotonda 3 carriles";

/// The ring's road: three lanes one way of old asphalt, a cement footway outside and nothing
/// inside, where the island's own kerb stands.
fn ring_type(textures: &Path) -> RoadSpec {
    let walk = crate::street_photo::footway(textures, crate::street_photo::Walk::Cement, 2.0, false, false, 1).unwrap_or_default();
    RoadSpec {
        name: RING.into(),
        lanes_fwd: 3,
        lanes_back: 0,
        lane_width: 3.7,
        footway: 0.0,
        footway_right: Some(2.0),
        footway_tex: walk.clone(),
        footway_right_tex: walk,
        footway_v: crate::street_photo::footway_v(),
        photo: crate::street_photo::Road::AsphaltOld.code().into(),
        ..Default::default()
    }
}

/// What to say of it.
pub fn say(r: &Put) -> String {
    if r.put == 0 && r.there == 0 {
        return tr("The map has no tiles where these buildings are: add them, or put each one with a click", "The map has no tiles where these buildings are: add them, or put each one with a click").into();
    }
    let mut s = format!("{} {}", tr("Buildings of Argentina, put:", "Buildings of Argentina, put:"), r.put);
    for (n, what) in [(r.there, tr("there already:", "there already:")), (r.cleared, tr("generated buildings taken off:", "generated buildings taken off:")), (r.off, tr("off the map's tiles:", "off the map's tiles:"))] {
        if n > 0 {
            s += &format!(". {}{} {n}", what[..1].to_uppercase(), &what[1..]);
        }
    }
    s
}
