//! The middle of Morón, modelled after its photographs: the town hall and its square, the
//! cathedral, the railway station and its square. Their files are written into the content
//! folder the first time they are wanted, and all of them can be put where they really stand
//! on a map that has its place on the Earth.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use glam::{DVec2, Vec3};

use crate::assets::Assets;
use crate::doc::{tile_of, tile_origin};
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::render::object_matrix;

/// Where they lie in the content folder.
pub const FOLDER: &str = "Sceneryobjects\\OpenAgus\\Moron";

static FILES: &[u8] = include_bytes!("../assets/moron/moron.zip");

pub struct Piece {
    pub stem: &'static str,
    /// The place of the model's own origin, and how far it is turned from north, clockwise.
    pub at: (f64, f64),
    pub turn: f64,
    /// Those of one number stand on ground of one height.
    ground: usize,
}

pub const PIECES: [Piece; 5] = [
    Piece { stem: "Moron_Municipalidad", at: (-34.6506943, -58.6218961), turn: 2.67, ground: 0 },
    Piece { stem: "Moron_Plaza_San_Martin", at: (-34.6511902, -58.6219340), turn: 0.0, ground: 0 },
    Piece { stem: "Moron_Catedral", at: (-34.6517939, -58.6215813), turn: 181.5, ground: 0 },
    Piece { stem: "Moron_Estacion", at: (-34.6482367, -58.6191631), turn: 0.42, ground: 1 },
    Piece { stem: "Moron_Plaza_La_Roche", at: (-34.6486463, -58.6190211), turn: 0.0, ground: 1 },
];

impl Piece {
    pub fn file(&self) -> String {
        format!("{FOLDER}\\{}.sco", self.stem)
    }
}

/// Whether an object is one of these.
pub fn is_one(rel: &str) -> bool {
    rel.replace('/', "\\").to_ascii_lowercase().starts_with(&format!("{}\\", FOLDER.to_ascii_lowercase()))
}

/// The files written into the content folder, those that are there already left alone; the
/// objects among all of them.
pub fn install(content: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let dir = omsi_cfg::resolve_path(content, FOLDER);
    let mut z = zip::ZipArchive::new(Cursor::new(FILES))?;
    let (mut out, mut wrote) = (Vec::new(), false);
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

/// All of them put where they stand, the ground under each made level, the generated
/// buildings in their way taken off: one undo step. (Their files are installed.)
pub fn put_all(ed: &mut Editor, assets: &mut Assets, geo: Georef) -> Put {
    let mut r = Put::default();
    let mut todo = Vec::new();
    for p in &PIECES {
        let at = geo.world(p.at.0, p.at.1);
        // (which way north is there, on this map)
        let n = geo.world(p.at.0 + 1e-4, p.at.1) - at;
        let turn = (p.turn + n.x.atan2(n.y).to_degrees()).rem_euclid(360.0);
        let file = p.file();
        let Some(doc) = ed.doc.as_ref() else { return r };
        // (the square without its trees stands for the square)
        let same = |f: &str| is_one(f) && f.rsplit(['\\', '/']).next().is_some_and(|n| n.to_ascii_lowercase().starts_with(&p.stem.to_ascii_lowercase()));
        if doc.tiles.iter().any(|(k, t)| t.tile.objects.iter().any(|o| same(&o.file) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])).distance(at) < 30.0)) {
            r.there += 1;
        } else if !doc.tiles.contains_key(&tile_of(at)) {
            r.off += 1;
        } else if let Some(m) = assets.object_wait(&file, 10_000) {
            todo.push((file, at, turn, (m.lo, m.hi), p.ground));
        }
    }
    let Some(doc) = ed.doc.as_mut().filter(|_| !todo.is_empty()) else { return r };
    ed.history.begin(tr("Centre of Morón", "Centre of Morón"));
    ed.history.touch_global(doc);
    let mut floor = [None; 2];
    // the ground: of each group the height in the middle of what is there
    for (g, floor) in floor.iter_mut().enumerate() {
        let mut zs: Vec<f64> = Vec::new();
        for (_, at, turn, (lo, hi), _) in todo.iter().filter(|t| t.4 == g) {
            let m = object_matrix(glam::DVec3::ZERO, [*turn, 0.0, 0.0]);
            for i in 0..=12 {
                for j in 0..=12 {
                    let q = m.transform_point3(Vec3::new(lo.x + (hi.x - lo.x) * i as f32 / 12.0, lo.y + (hi.y - lo.y) * j as f32 / 12.0, 0.0));
                    zs.push(doc.ground(*at + DVec2::new(q.x as f64, q.y as f64)));
                }
            }
        }
        zs.sort_by(f64::total_cmp);
        let Some(level) = zs.get(zs.len() / 2).copied() else { continue };
        *floor = Some(level);
        for (_, at, turn, b, _) in todo.iter().filter(|t| t.4 == g) {
            crate::editor::level_ground(doc, &mut ed.history, *at, *turn, *b, level);
        }
    }
    // what was generated there
    let mut gone = Vec::new();
    for (k, t) in &doc.tiles {
        for o in t.tile.objects.iter().filter(|o| crate::building_gen::is_generated(&o.file)) {
            let w = tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1]);
            if todo.iter().any(|(_, at, turn, (lo, hi), _)| {
                let d = w - *at;
                let l = object_matrix(glam::DVec3::ZERO, [*turn, 0.0, 0.0]).inverse().transform_point3(Vec3::new(d.x as f32, d.y as f32, 0.0));
                l.x > lo.x && l.x < hi.x && l.y > lo.y && l.y < hi.y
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
    for (file, at, turn, _, g) in todo {
        let k = tile_of(at);
        ed.history.touch_tile(doc, k);
        let id = doc.new_id();
        let p = at - tile_origin(k);
        // (its front may stand where the level ground runs out into the slope about)
        let z = floor[g].map_or(0.0, |l| l - doc.ground(at));
        if let Some(t) = doc.tiles.get_mut(&k) {
            t.tile.objects.push(omsi_map::MapObject { file, id, pos: [p.x, p.y, z], rot: [turn, 0.0, 0.0], ..Default::default() });
            t.touch_content();
            r.put += 1;
        }
    }
    ed.history.commit();
    r
}

/// What to say of it.
pub fn say(r: &Put) -> String {
    if r.put == 0 && r.there == 0 {
        return tr("The map has no tiles where the centre of Morón is: add them, or put each piece with a click", "The map has no tiles where the centre of Morón is: add them, or put each piece with a click").into();
    }
    let mut s = format!("{} {}", tr("Centre of Morón, pieces put:", "Centre of Morón, pieces put:"), r.put);
    for (n, what) in [(r.there, tr("there already:", "there already:")), (r.cleared, tr("generated buildings taken off:", "generated buildings taken off:")), (r.off, tr("off the map's tiles:", "off the map's tiles:"))] {
        if n > 0 {
            s += &format!(". {}{} {n}", what[..1].to_uppercase(), &what[1..]);
        }
    }
    s
}
