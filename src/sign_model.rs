//! Argentine road signs with one's own words: the green ones over an avenue, a motorway's
//! gantry, destinations on posts, routes, services and roadworks, and the plates with the
//! street's name, its numbers and its way at a corner.
//!
//! A sign's frame: y the way the traffic it speaks to goes, x to its right (away from the
//! road), z up from its foot; its face looks back along y. A corner post's: y along its
//! first street.
//!
//! Colours and layout after Argentina's traffic law (Decreto 779/95, Anexo L) and the plates
//! that hang in Morón and Buenos Aires.

use std::path::Path;
use std::sync::OnceLock;

use ab_glyph::FontRef;
use glam::{Vec2, Vec3};
use openmapper_mesh::{Material, Model, Part};
use serde::{Deserialize, Serialize};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::editable::Source;
use crate::i18n::tr;
use crate::install::Roots;
use crate::pole_model::Build;
use crate::surfaces;

pub const FOLDER: &str = "Sceneryobjects\\openMapper\\Signs";
/// Before the settings in the object's file.
const MARK: &str = "OpenAgus sign: ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A steel column whose arm holds the sign over the road.
    #[default]
    Arm,
    /// A gantry over the whole carriageway, up to three signs on it.
    Gantry,
    /// Beside the road on two posts.
    Posts,
    /// Beside the road on one.
    Post,
    /// A kilometre post.
    Km,
    /// Two plates with streets' names on a post at the corner.
    Corner,
    /// A plate with a street's name on a wall.
    Wall,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Arm, Kind::Gantry, Kind::Posts, Kind::Post, Kind::Km, Kind::Corner, Kind::Wall];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Arm => tr("Column with an arm over the road", "Column with an arm over the road"),
            Kind::Gantry => tr("Gantry over the road", "Gantry over the road"),
            Kind::Posts => tr("On two posts", "On two posts"),
            Kind::Post => tr("On one post", "On one post"),
            Kind::Km => tr("Kilometre post", "Kilometre post"),
            Kind::Corner => tr("Street names at a corner", "Street names at a corner"),
            Kind::Wall => tr("Street name on a wall", "Street name on a wall"),
        }
    }

    /// It has panels (else plates or figures).
    pub fn panels(self) -> bool {
        matches!(self, Kind::Arm | Kind::Gantry | Kind::Posts | Kind::Post)
    }

}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ground {
    #[default]
    Green,
    Blue,
    White,
    Orange,
}

impl Ground {
    pub const ALL: [Ground; 4] = [Ground::Green, Ground::Blue, Ground::White, Ground::Orange];

    pub fn name(self) -> &'static str {
        match self {
            Ground::Green => tr("Green: destinations", "Green: destinations"),
            Ground::Blue => tr("Blue: services and places", "Blue: services and places"),
            Ground::White => tr("White: notices", "White: notices"),
            Ground::Orange => tr("Orange: roadworks", "Orange: roadworks"),
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self { Ground::Green => [0, 122, 86], Ground::Blue => [0, 82, 150], Ground::White => PAPER, Ground::Orange => [240, 122, 22] }
    }

    fn ink(self) -> [u8; 3] {
        match self { Ground::Green | Ground::Blue => PAPER, _ => INK }
    }
}

const PAPER: [u8; 3] = [240, 241, 238];
const INK: [u8; 3] = [24, 24, 26];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrow {
    #[default]
    None,
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

impl Arrow {
    pub const ALL: [(Arrow, &'static str); 9] = [(Arrow::None, "—"), (Arrow::Up, "↑"), (Arrow::UpRight, "↗"), (Arrow::Right, "→"), (Arrow::DownRight, "↘"), (Arrow::Down, "↓"), (Arrow::DownLeft, "↙"), (Arrow::Left, "←"), (Arrow::UpLeft, "↖")];

    /// Clockwise from up (degrees).
    fn turn(self) -> Option<f32> {
        let i = Arrow::ALL.iter().position(|a| a.0 == self)?;
        (i > 0).then(|| (i - 1) as f32 * 45.0)
    }
}

/// Where a panel's arrow is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    #[default]
    Below,
    Left,
    Right,
}

/// A panel and what it says.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub ground: Ground,
    /// The white band on top (empty: none).
    pub band: String,
    /// Its lines; what follows a `|` stands at the right edge (a distance).
    pub text: String,
    pub arrow: Arrow,
    pub at: At,
    /// A route's shield: `RN 7`, `RP 4` (empty: none). With no text the sign is the shield.
    pub route: String,
    /// One or two letters in a white square (`H`, `E`).
    pub square: String,
}

/// How the traffic goes in a plate's street, against the plate's own way (the first street:
/// along y; the second: `cross` degrees clockwise of it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    #[default]
    On,
    Back,
    Both,
    /// No arrow.
    Unsaid,
}

impl Flow {
    pub const ALL: [(Flow, &'static str); 4] = [(Flow::On, "→"), (Flow::Back, "←"), (Flow::Both, "↔"), (Flow::Unsaid, "—")];
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Plate {
    pub name: String,
    /// The block's numbers: `800-700`.
    pub numbers: String,
    pub flow: Flow,
    /// Small words in the band over the name.
    pub band: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    /// Grey with a red band, as Morón's.
    #[default]
    Moron,
    /// Black, as Buenos Aires'.
    Black,
    Blue,
    Green,
}

impl Tint {
    pub const ALL: [Tint; 4] = [Tint::Moron, Tint::Black, Tint::Blue, Tint::Green];

    pub fn name(self) -> &'static str {
        match self {
            Tint::Moron => tr("Morón: grey with a red band", "Morón: grey with a red band"),
            Tint::Black => tr("Buenos Aires: black", "Buenos Aires: black"),
            Tint::Blue => tr("Blue", "Blue"),
            Tint::Green => tr("Green", "Green"),
        }
    }

    /// The plate and its band.
    fn rgb(self) -> ([u8; 3], [u8; 3]) {
        match self { Tint::Moron => ([66, 72, 88], [190, 40, 54]), Tint::Black => ([26, 26, 29], [58, 58, 62]), Tint::Blue => ([20, 66, 140], [12, 44, 100]), Tint::Green => ([0, 104, 74], [0, 74, 54]) }
    }
}

/// A sign as one asks for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sign {
    pub kind: Kind,
    pub panels: Vec<Panel>,
    pub plates: [Plate; 2],
    pub tint: Tint,
    /// The town's name in the band beside the arrow.
    pub town: String,
    /// The second street's way, clockwise from the first's (degrees).
    pub cross: f32,
    /// A kilometre post's figure.
    pub km: String,
    /// How tall the letters are (m).
    pub letters: f32,
    /// How high its lower edge is (m).
    pub clear: f32,
    /// How far the arm reaches before the sign, or how wide the gantry is (m).
    pub reach: f32,
    /// It stands on the left of its traffic: the arm goes to the right.
    pub left: bool,
}

impl Default for Sign {
    fn default() -> Sign {
        Sign { kind: Kind::Arm, panels: vec![Panel::default()], plates: Default::default(), tint: Tint::Moron, town: String::new(), cross: 90.0, km: String::new(), letters: 0.25, clear: 5.0, reach: 1.6, left: false }
    }
}

/// Signs to begin with, with what each is.
pub fn models() -> Vec<(&'static str, Sign)> {
    let p = |ground, band: &str, text: &str, arrow, at| Panel { ground, band: band.into(), text: text.into(), arrow, at, ..Default::default() };
    let s = Sign::default;
    let plate = |name: &str, numbers: &str, flow, band: &str| Plate { name: name.into(), numbers: numbers.into(), flow, band: band.into() };
    vec![
        (tr("Notice over the road", "Notice over the road"), Sign { panels: vec![p(Ground::Green, "ATENCION A 300 M", "CIUDAD UNIVERSITARIA\nFADU/UBA DEPORTES", Arrow::DownRight, At::Below)], ..s() }),
        (tr("Motorway gantry", "Motorway gantry"), Sign { kind: Kind::Gantry, panels: vec![Panel { route: "RN 7".into(), ..p(Ground::Green, "", "LUJAN\nMORENO", Arrow::Down, At::Below) }, p(Ground::Green, "SALIDA A 500 M", "MORON\nHAEDO", Arrow::UpRight, At::Right)], clear: 5.5, reach: 12.0, ..s() }),
        (tr("Destinations and distances", "Destinations and distances"), Sign { kind: Kind::Posts, panels: vec![p(Ground::Green, "", "MORON | 4\nSAN JUSTO | 9\nLAFERRERE | 15", Arrow::None, At::Below)], letters: 0.18, clear: 1.6, ..s() }),
        (tr("Town limit", "Town limit"), Sign { kind: Kind::Posts, panels: vec![p(Ground::Green, "", "GREGORIO DE LAFERRERE\nPARTIDO DE LA MATANZA", Arrow::None, At::Below)], letters: 0.16, clear: 1.6, ..s() }),
        (tr("Route shield", "Route shield"), Sign { kind: Kind::Post, panels: vec![Panel { route: "RN 3".into(), ..Default::default() }], letters: 0.22, clear: 1.9, ..s() }),
        (tr("Services", "Services"), Sign { kind: Kind::Post, panels: vec![Panel { square: "H".into(), ..p(Ground::Blue, "", "HOSPITAL", Arrow::Right, At::Below) }], letters: 0.10, clear: 1.9, ..s() }),
        (tr("Roadworks", "Roadworks"), Sign { kind: Kind::Posts, panels: vec![p(Ground::Orange, "", "DESVIO\nA 100 M", Arrow::Left, At::Below)], letters: 0.16, clear: 1.1, ..s() }),
        (tr("Kilometre post", "Kilometre post"), Sign { kind: Kind::Km, km: "24".into(), ..s() }),
        (tr("Corner in Morón", "Corner in Morón"), Sign { kind: Kind::Corner, plates: [plate("25 de Mayo", "100-200", Flow::On, "SAME 107"), plate("Alte. Brown", "800-700", Flow::On, "Bomberos 100")], town: "Municipio de Morón".into(), clear: 2.3, ..s() }),
        (tr("Corner in Buenos Aires", "Corner in Buenos Aires"), Sign { kind: Kind::Corner, tint: Tint::Black, plates: [plate("Av. Corrientes", "1000-1100", Flow::Both, ""), plate("Libertad", "400-500", Flow::On, "")], clear: 2.3, ..s() }),
        (tr("Plate on a wall", "Plate on a wall"), Sign { kind: Kind::Wall, tint: Tint::Blue, plates: [plate("Belgrano", "300-400", Flow::On, ""), Plate::default()], clear: 2.8, ..s() }),
    ]
}

// ---------------------------------------------------------------------- the pictures

fn font(street: bool) -> &'static FontRef<'static> {
    static F: OnceLock<[FontRef<'static>; 2]> = OnceLock::new();
    let f = F.get_or_init(|| [FontRef::try_from_slice(include_bytes!("../assets/fonts/SignRoad.ttf")).expect("a typeface"), FontRef::try_from_slice(include_bytes!("../assets/fonts/SignStreet.ttf")).expect("a typeface")]);
    &f[street as usize]
}

/// Both typefaces' capitals are this much of their size.
const CAPITAL: f32 = 0.7;

/// How wide a text is with capitals `cap` tall.
fn wide(street: bool, s: &str, cap: f32) -> f32 {
    use ab_glyph::Font;
    let f = font(street);
    let k = cap / CAPITAL / f.units_per_em().unwrap_or(1000.0);
    s.chars().map(|c| f.h_advance_unscaled(f.glyph_id(c)) * k).sum()
}

/// A picture drawn in metres (y down from its top).
pub(crate) struct Paper {
    pm: Pixmap,
    to: Transform,
}

impl Paper {
    pub(crate) fn new(size: (u32, u32), of: Vec2) -> Paper {
        Paper { pm: Pixmap::new(size.0.max(1), size.1.max(1)).expect("a size over 0"), to: Transform::from_scale(size.0 as f32 / of.x, size.1 as f32 / of.y) }
    }

    pub(crate) fn path(&mut self, p: &tiny_skia::Path, at: Transform, c: [u8; 3]) {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
        paint.anti_alias = true;
        self.pm.fill_path(p, &paint, FillRule::Winding, self.to.pre_concat(at), None);
    }

    fn line(&mut self, p: &tiny_skia::Path, at: Transform, w: f32, c: [u8; 3]) {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
        paint.anti_alias = true;
        self.pm.stroke_path(p, &paint, &Stroke { width: w, line_cap: LineCap::Butt, line_join: LineJoin::Miter, ..Default::default() }, self.to.pre_concat(at), None);
    }

    /// A box with round corners.
    pub(crate) fn slab(&mut self, lo: Vec2, hi: Vec2, r: f32, c: [u8; 3]) {
        let r = r.min((hi.x - lo.x) / 2.0).min((hi.y - lo.y) / 2.0).max(0.0);
        let k = r * 0.4477;
        let mut b = PathBuilder::new();
        b.move_to(lo.x + r, lo.y);
        b.line_to(hi.x - r, lo.y);
        b.cubic_to(hi.x - k, lo.y, hi.x, lo.y + k, hi.x, lo.y + r);
        b.line_to(hi.x, hi.y - r);
        b.cubic_to(hi.x, hi.y - k, hi.x - k, hi.y, hi.x - r, hi.y);
        b.line_to(lo.x + r, hi.y);
        b.cubic_to(lo.x + k, hi.y, lo.x, hi.y - k, lo.x, hi.y - r);
        b.line_to(lo.x, lo.y + r);
        b.cubic_to(lo.x, lo.y + k, lo.x + k, lo.y, lo.x + r, lo.y);
        b.close();
        if let Some(p) = b.finish() { self.path(&p, Transform::identity(), c) }
    }

    /// A text with its baseline at `at`; `side` 0 begins there, 0.5 its middle, 1 its end.
    /// Made narrower where it would be wider than `room`.
    pub(crate) fn text(&mut self, street: bool, s: &str, at: Vec2, cap: f32, side: f32, room: f32, c: [u8; 3]) {
        let Some((p, w)) = crate::osm_map::text_path(font(street), s, 1.0) else { return };
        let k = cap / CAPITAL;
        let squeeze = if w * k > room { room / (w * k) } else { 1.0 };
        // (no thinner than two thirds: from there on smaller)
        let (sx, sy) = if squeeze < 0.66 { (k * squeeze, k * squeeze / 0.66) } else { (k * squeeze, k) };
        let mid = (k - sy) * CAPITAL / 2.0;
        self.path(&p, Transform::from_row(sx, 0.0, 0.0, sy, at.x - w * sx * side, at.y - mid), c);
    }

    /// A broad arrow in a square of side `s` about `at`, `turn` clockwise from up.
    fn arrow(&mut self, at: Vec2, s: f32, turn: f32, c: [u8; 3]) {
        let mut b = PathBuilder::new();
        for (i, (x, y)) in [(0.0, -0.5), (0.40, -0.02), (0.17, -0.02), (0.17, 0.5), (-0.17, 0.5), (-0.17, -0.02), (-0.40, -0.02)].into_iter().enumerate() {
            if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) }
        }
        b.close();
        if let Some(p) = b.finish() { self.path(&p, Transform::from_rotate(turn).post_scale(s, s).post_translate(at.x, at.y), c) }
    }

    /// The street plates' arrow: a shaft and two barbs of one thickness, to +x; both ways
    /// when `both`.
    fn barb(&mut self, at: Vec2, s: f32, turn: f32, both: bool, c: [u8; 3]) {
        let mut b = PathBuilder::new();
        let (tip, back) = if both { (0.68, 0.32) } else { (0.40, 0.40) };
        b.move_to(if both { -tip } else { -0.5 }, 0.0);
        b.line_to(tip, 0.0);
        for k in if both { &[1.0f32, -1.0][..] } else { &[1.0][..] } {
            b.move_to(k * (tip - back * 0.9), -back);
            b.line_to(k * tip, 0.0);
            b.line_to(k * (tip - back * 0.9), back);
        }
        if let Some(p) = b.finish() { self.line(&p, Transform::from_rotate(turn).post_scale(s, s).post_translate(at.x, at.y), 0.2, c) }
    }

    /// Weathered a little: the sheet not quite one colour, and dust along its lower edge.
    pub(crate) fn weather(&mut self, seed: u32) {
        let (w, h) = (self.pm.width(), self.pm.height());
        let n = |x: i32, y: i32| { let a = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_147_483_647); let a = (a ^ (a >> 13)).wrapping_mul(1_274_126_177); ((a ^ (a >> 16)) & 0xffff) as f32 / 65535.0 - 0.5 };
        let soft = |x: f32, y: f32| { let (i, j) = (x.floor(), y.floor()); let (fx, fy) = (x - i, y - j); let (i, j) = (i as i32, j as i32); let l = |a: f32, b: f32, t: f32| a + (b - a) * t * t * (3.0 - 2.0 * t); l(l(n(i, j), n(i + 1, j), fx), l(n(i, j + 1), n(i + 1, j + 1), fx), fy) };
        let k = 1.0 / 42.0;
        for (i, p) in self.pm.data_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i as u32 % w) as f32, (i as u32 / w) as f32);
            let low = ((y / h as f32 - 0.86) / 0.14).max(0.0);
            // (streaks: long down, short across)
            let f = 1.0 + 0.05 * soft(x * k, y * k * 0.35) + 0.03 * soft(x * k * 5.0, y * k * 0.5) - 0.05 * low;
            for c in &mut p[..3] { *c = (*c as f32 * f).clamp(0.0, 255.0) as u8 }
        }
    }

    pub(crate) fn done(self) -> image::RgbaImage {
        let (w, h) = (self.pm.width(), self.pm.height());
        let mut d = self.pm.take();
        for p in d.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a > 0 && a < 255 { for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8 } }
        }
        image::RgbaImage::from_raw(w, h, d).expect("its own size")
    }
}

/// A route's kind and number out of `RN 7`, `rp4`, `7`.
fn route(s: &str) -> Option<(bool, String)> {
    let t = s.trim().to_uppercase();
    let national = !t.starts_with("RP") && !t.starts_with("P");
    let n: String = t.trim_start_matches(|c: char| c.is_alphabetic() || c == '.' || c == ' ').trim().into();
    (!n.is_empty()).then_some((national, n))
}

/// How a panel is laid out for letters `cap` tall.
struct Laid {
    size: Vec2,
    rows: Vec<(String, String)>,
    band: f32,
    /// The width of what stands left of the text and right of it.
    left: f32,
    right: f32,
    icon: f32,
    arrow: f32,
    text_h: f32,
}

impl Panel {
    /// Only a shield, with nothing beside it.
    fn bare(&self) -> bool {
        self.text.trim().is_empty() && self.band.trim().is_empty() && self.square.trim().is_empty() && self.arrow == Arrow::None && route(&self.route).is_some()
    }

    fn lay(&self, cap: f32) -> Laid {
        if self.bare() {
            let s = cap * 3.0;
            return Laid { size: Vec2::new(s, s * 1.06), rows: Vec::new(), band: 0.0, left: 0.0, right: 0.0, icon: s, arrow: 0.0, text_h: 0.0 };
        }
        let rows: Vec<(String, String)> = self.text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| match l.split_once('|') { Some((a, b)) => (a.trim().to_string(), b.trim().to_string()), None => (l.to_string(), String::new()) }).collect();
        let row = |r: &(String, String)| wide(false, &r.0, cap) + if r.1.is_empty() { 0.0 } else { cap * 1.5 + wide(false, &r.1, cap) };
        let text_w = rows.iter().map(row).fold(0.0, f32::max);
        let text_h = if rows.is_empty() { 0.0 } else { rows.len() as f32 * cap * 1.62 - cap * 0.62 };
        let band = if self.band.trim().is_empty() { 0.0 } else { cap * 1.75 };
        let arrow = if self.arrow == Arrow::None { 0.0 } else if self.at == At::Below { cap * 1.5 } else { cap * 2.0 };
        let square = !self.square.trim().is_empty();
        let shield = route(&self.route).is_some();
        // (a square stands over its words, a shield before them)
        let icon = if square { cap * 4.2 } else if shield { (text_h * 0.95).clamp(cap * 2.4, cap * 3.6) } else { 0.0 };
        let left = if shield && !square { icon + cap * 0.8 } else { 0.0 } + if self.arrow != Arrow::None && self.at == At::Left { arrow + cap * 0.7 } else { 0.0 };
        let right = if self.arrow != Arrow::None && self.at == At::Right { arrow + cap * 0.7 } else { 0.0 };
        let below = if arrow > 0.0 && self.at == At::Below { arrow + cap * 0.55 } else { 0.0 };
        let m = cap * 0.85;
        let over = if square { icon + if text_h > 0.0 { cap * 0.7 } else { 0.0 } } else { 0.0 };
        let inner = (text_h + over + below).max(if shield && !square { icon } else { 0.0 }).max(if left + right > 0.0 { arrow } else { 0.0 });
        let w = (left + right + text_w.max(if square { icon } else { 0.0 })).max(wide(false, self.band.trim(), cap * 0.92)).max(cap * 3.0) + m * 2.0;
        Laid { size: Vec2::new(w, band + inner + m * 2.0), rows, band, left, right, icon, arrow, text_h }
    }

    fn paint(&self, on: &mut Paper, cap: f32) {
        let l = self.lay(cap);
        let (ground, ink) = (self.ground.rgb(), self.ground.ink());
        if self.bare() {
            on.slab(Vec2::ZERO, l.size, 0.0, [150, 154, 156]);
            if let Some((national, n)) = route(&self.route) { shield(on, l.size / 2.0, l.size.x * 0.5, national, &n) }
            return;
        }
        // (the border: the letters' colour, a little in from the edge)
        let edge = (cap * 0.10).max(0.012);
        on.slab(Vec2::ZERO, l.size, 0.0, if ink == PAPER { PAPER } else { INK });
        on.slab(Vec2::splat(edge), l.size - edge, cap * 0.18, ground);
        if l.band > 0.0 {
            on.slab(Vec2::splat(edge), Vec2::new(l.size.x - edge, l.band), cap * 0.18, PAPER);
            on.slab(Vec2::new(edge, l.band * 0.6), Vec2::new(l.size.x - edge, l.band), 0.0, PAPER);
            on.slab(Vec2::new(0.0, l.band - edge * 0.5), Vec2::new(l.size.x, l.band + edge * 0.35), 0.0, INK);
            on.text(false, self.band.trim(), Vec2::new(l.size.x / 2.0, (l.band + edge) / 2.0 + cap * 0.46), cap * 0.92, 0.5, l.size.x - cap, INK);
        }
        let m = cap * 0.85;
        let mid = l.band + (l.size.y - l.band) / 2.0;
        let square = !self.square.trim().is_empty();
        let mut x0 = m;
        if self.arrow != Arrow::None && self.at == At::Left {
            on.arrow(Vec2::new(m + l.arrow / 2.0, mid), l.arrow, self.arrow.turn().unwrap_or(0.0), ink);
            x0 += l.arrow + cap * 0.7;
        }
        if self.arrow != Arrow::None && self.at == At::Right {
            on.arrow(Vec2::new(l.size.x - m - l.arrow / 2.0, mid), l.arrow, self.arrow.turn().unwrap_or(0.0), ink);
        }
        let (a, b) = (m + l.left, l.size.x - m - l.right);
        let mut y = l.band + m;
        if square {
            let c = Vec2::new((a + b) / 2.0, y + l.icon / 2.0);
            on.slab(c - l.icon / 2.0, c + l.icon / 2.0, l.icon * 0.05, PAPER);
            on.text(false, self.square.trim(), c + Vec2::Y * l.icon * 0.33, l.icon * 0.66, 0.5, l.icon * 0.8, INK);
            y += l.icon + cap * 0.7;
        } else if let Some((national, n)) = route(&self.route) {
            shield(on, Vec2::new(x0 + l.icon / 2.0, mid), l.icon / 2.0, national, &n);
        }
        if !square && !(self.arrow != Arrow::None && self.at == At::Below) {
            y = mid - l.text_h / 2.0;
        }
        for r in &l.rows {
            y += cap;
            if r.1.is_empty() {
                on.text(false, &r.0, Vec2::new((a + b) / 2.0, y), cap, 0.5, b - a, ink);
            } else {
                on.text(false, &r.0, Vec2::new(a, y), cap, 0.0, b - a, ink);
                on.text(false, &r.1, Vec2::new(b, y), cap, 1.0, b - a, ink);
            }
            y += cap * 0.62;
        }
        if self.arrow != Arrow::None && self.at == At::Below {
            on.arrow(Vec2::new(l.size.x / 2.0, l.size.y - m - l.arrow / 2.0), l.arrow, self.arrow.turn().unwrap_or(0.0), ink);
        }
        // (bolts along the two rails behind it)
        let n = (l.size.x / 0.6).round().max(2.0) as usize;
        let bolt = [ground[0].saturating_add(38), ground[1].saturating_add(30), ground[2].saturating_add(34)];
        for i in 0..n {
            let x = l.size.x * (i as f32 + 0.5) / n as f32;
            for y in [l.band + (l.size.y - l.band) * 0.09, l.size.y * 0.93] { on.slab(Vec2::new(x - 0.011, y - 0.011), Vec2::new(x + 0.011, y + 0.011), 0.011, bolt) }
        }
    }
}

/// A route's shield about `c`, `r` half its width: a national's outline, or a province's
/// square.
fn shield(on: &mut Paper, c: Vec2, r: f32, national: bool, n: &str) {
    let mut line = |k: f32, ink: [u8; 3]| {
        let q = |x: f32, y: f32| (c.x + x * r * k, c.y + y * r * k);
        let mut b = PathBuilder::new();
        if national {
            let go = |b: &mut PathBuilder, p: [(f32, f32); 3]| { let [a, d, e] = p.map(|p| q(p.0, p.1)); b.cubic_to(a.0, a.1, d.0, d.1, e.0, e.1) };
            let (x, y) = q(-0.72, -1.0);
            b.move_to(x, y);
            go(&mut b, [(-0.45, -0.86), (-0.22, -0.86), (0.0, -0.98)]);
            go(&mut b, [(0.22, -0.86), (0.45, -0.86), (0.72, -1.0)]);
            let (x, y) = q(0.98, -0.66);
            b.line_to(x, y);
            go(&mut b, [(0.80, -0.30), (0.98, 0.0), (0.92, 0.32)]);
            go(&mut b, [(0.82, 0.74), (0.30, 0.80), (0.0, 1.03)]);
            go(&mut b, [(-0.30, 0.80), (-0.82, 0.74), (-0.92, 0.32)]);
            go(&mut b, [(-0.98, 0.0), (-0.80, -0.30), (-0.98, -0.66)]);
        } else {
            for (i, (x, y)) in [(-0.96, -0.96), (0.96, -0.96), (0.96, 0.96), (-0.96, 0.96)].into_iter().enumerate() {
                let (x, y) = q(x, y);
                if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) }
            }
        }
        b.close();
        if let Some(p) = b.finish() { on.path(&p, Transform::identity(), ink) }
    };
    line(1.0, PAPER);
    line(0.95, INK);
    line(0.83, PAPER);
    on.text(false, n, c + Vec2::Y * r * 0.37, r * 0.78, 0.5, r * 1.25, INK);
}

/// The part of a street plate beside the post with its arrow (m), and a plate's height.
const BUTT: f32 = 0.32;
const HIGH: f32 = 0.34;

impl Plate {
    /// How long the part with the name is.
    fn long(&self) -> f32 {
        (wide(true, &self.name, 0.072).max(wide(true, &self.numbers, 0.066)).max(wide(true, &self.band, 0.045)) + 0.10).clamp(0.58, 1.05)
    }

    /// The name's part lies where the traffic goes: on the plate's own way, or against it.
    fn on(&self) -> bool {
        self.flow != Flow::Back
    }

    fn size(&self) -> Vec2 {
        Vec2::new(self.long() + BUTT, HIGH)
    }

    /// One face; `right`: its way runs to the right for who looks at it.
    fn paint(&self, on: &mut Paper, at: Vec2, right: bool, tint: Tint, town: &str) {
        let (ground, band) = tint.rgb();
        let size = self.size();
        // (the name's part at the right: its words end at the right edge, as Morón's)
        let name_right = right == self.on();
        let has = tint == Tint::Moron || !self.band.trim().is_empty() || !town.trim().is_empty();
        let bh = if has { 0.092 } else { 0.0 };
        on.slab(at, at + size, 0.022, if has { band } else { ground });
        if has {
            on.slab(at + Vec2::Y * bh, at + size, 0.022, ground);
            on.slab(at + Vec2::Y * bh, at + Vec2::new(size.x, bh + 0.05), 0.0, ground);
        }
        let (edge, side) = if name_right { (at.x + size.x - 0.035, 1.0) } else { (at.x + 0.035, 0.0) };
        let room = self.long() - 0.075;
        let butt = if name_right { at.x + BUTT / 2.0 } else { at.x + size.x - BUTT / 2.0 };
        if has {
            on.text(true, self.band.trim(), Vec2::new(edge, at.y + 0.067), 0.043, side, room, PAPER);
            on.text(true, town.trim(), Vec2::new(butt, at.y + 0.058), 0.026, 0.5, BUTT - 0.08, PAPER);
        }
        let left = size.y - bh;
        if self.numbers.trim().is_empty() {
            on.text(true, &self.name, Vec2::new(edge, at.y + bh + left / 2.0 + 0.040), 0.080, side, room, PAPER);
        } else {
            on.text(true, &self.name, Vec2::new(edge, at.y + bh + left * 0.46), 0.072, side, room, PAPER);
            on.text(true, &self.numbers, Vec2::new(edge, at.y + bh + left * 0.86), 0.066, side, room, PAPER);
        }
        let c = Vec2::new(butt, at.y + bh + left / 2.0);
        match self.flow {
            Flow::Unsaid => {}
            Flow::Both => on.barb(c, 0.150, 0.0, true, PAPER),
            _ => on.barb(c, 0.155, if name_right { 0.0 } else { 180.0 }, false, PAPER),
        }
    }
}

// ----------------------------------------------------------------------- the model

const STEEL: usize = 0;
const DARK: usize = 1;
const BACK: usize = 2;
const STONE: usize = 3;
const PICTURE: usize = 4;

/// A tile of a picture's side that takes `m` metres.
fn pixels(m: f32, per: f32) -> u32 {
    ((m * per) as u32).next_power_of_two().clamp(128, 1024)
}

impl Sign {
    /// Its signs' sizes, side by side from the left as one drives up to it.
    pub fn sizes(&self) -> Vec<Vec2> {
        self.panels.iter().take(if self.kind == Kind::Gantry { 3 } else { 1 }).map(|p| p.lay(self.cap()).size).collect()
    }

    fn cap(&self) -> f32 {
        self.letters.clamp(0.06, 0.5)
    }

    /// The gantry's width between its columns: at least what its signs take.
    pub fn span(&self) -> f32 {
        let s = self.sizes();
        self.reach.max(s.iter().map(|s| s.x).sum::<f32>() + (s.len() as f32 + 1.0) * 0.5)
    }

    /// A name for it: its first words.
    pub fn label(&self) -> String {
        let t = match self.kind {
            Kind::Km => format!("Km {}", self.km),
            Kind::Corner => format!("{} / {}", self.plates[0].name, self.plates[1].name),
            Kind::Wall => self.plates[0].name.clone(),
            _ => self.panels.first().map(|p| [p.text.lines().next().unwrap_or(""), &p.route, &p.band].into_iter().find(|t| !t.trim().is_empty()).unwrap_or("").to_string()).unwrap_or_default(),
        };
        format!("{}: {}", tr("Sign", "Sign"), t.trim())
    }

    /// The pictures its faces have.
    fn pictures(&self) -> Vec<image::RgbaImage> {
        let cap = self.cap();
        let seed = fnv(&self.text());
        match self.kind {
            Kind::Km => vec![km_picture(&self.km)],
            Kind::Corner | Kind::Wall => self.plates.iter().take(if self.kind == Kind::Wall { 1 } else { 2 }).enumerate().map(|(i, p)| {
                // (its two faces one over the other)
                let s = p.size();
                let mut on = Paper::new((512, 512), Vec2::new(s.x, s.y * 2.0));
                let (ground, _) = self.tint.rgb();
                on.slab(Vec2::ZERO, Vec2::new(s.x, s.y * 2.0), 0.0, ground);
                p.paint(&mut on, Vec2::ZERO, true, self.tint, &self.town);
                p.paint(&mut on, Vec2::new(0.0, s.y), false, self.tint, &self.town);
                on.weather(seed as u32 + i as u32);
                on.done()
            }).collect(),
            _ => self.panels.iter().take(self.sizes().len()).enumerate().map(|(i, p)| {
                let s = p.lay(cap).size;
                // (letters 0.1 m tall get 26 pixels, the big ones no more than they need)
                let per = (26.0 / cap).clamp(90.0, 260.0);
                let mut on = Paper::new((pixels(s.x, per), pixels(s.y, per)), s);
                p.paint(&mut on, cap);
                on.weather(seed as u32 + i as u32);
                on.done()
            }).collect(),
        }
    }

    /// The settings as text, of plain letters only (the object's file is not of Unicode).
    fn text(&self) -> String {
        let t = serde_json::to_string(self).unwrap_or_default();
        t.chars().flat_map(|c| if c.is_ascii() { vec![c.to_string()] } else { c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\u{u:04x}")).collect() }).collect()
    }

    fn panel(&self, b: &mut Build, m: usize, c: Vec3, s: Vec2) {
        let (x0, x1, z0, z1) = (c.x - s.x / 2.0, c.x + s.x / 2.0, c.z - s.y / 2.0, c.z + s.y / 2.0);
        let y = c.y;
        let p = |x: f32, z: f32, y: f32| Vec3::new(x, y, z);
        b.face(m, &[p(x0, z0, y), p(x1, z0, y), p(x1, z1, y), p(x0, z1, y)], &[Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)], false);
        // (the sheet's edge folded back, and its back)
        let d = 0.035;
        b.face(BACK, &[p(x1, z0, y + d), p(x0, z0, y + d), p(x0, z1, y + d), p(x1, z1, y + d)], &[Vec2::new(x1, -z0), Vec2::new(x0, -z0), Vec2::new(x0, -z1), Vec2::new(x1, -z1)], false);
        for q in [[p(x0, z0, y + d), p(x1, z0, y + d), p(x1, z0, y), p(x0, z0, y)], [p(x0, z1, y), p(x1, z1, y), p(x1, z1, y + d), p(x0, z1, y + d)], [p(x0, z0, y + d), p(x0, z0, y), p(x0, z1, y), p(x0, z1, y + d)], [p(x1, z0, y), p(x1, z0, y + d), p(x1, z1, y + d), p(x1, z1, y)]] {
            b.face(BACK, &q, &[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], false);
        }
        for z in [z0 + s.y * 0.09, z1 - s.y * 0.09] { b.block(STEEL, Vec3::new(x0 + 0.04, y + d, z - 0.025), Vec3::new(x1 - 0.04, y + d + 0.045, z + 0.025)) }
        // (uprights behind a wide one)
        let n = (s.x / 1.1).floor() as i32;
        if n > 1 { for i in 0..n { let x = x0 + s.x * (i as f32 + 0.5) / n as f32; b.block(STEEL, Vec3::new(x - 0.02, y + d, z0 + 0.05), Vec3::new(x + 0.02, y + d + 0.03, z1 - 0.05)) } }
    }

    /// A column's foot: its plate with bolts and four ribs, and the collar at `z`.
    fn foot(b: &mut Build, x: f32, r: f32, collar: Option<f32>) {
        b.block(STEEL, Vec3::new(x - r - 0.14, -r - 0.14, 0.0), Vec3::new(x + r + 0.14, r + 0.14, 0.03));
        for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0f32, 1.0f32)] {
            let c = Vec3::new(x + i * (r + 0.09), j * (r + 0.09), 0.0);
            b.tube(DARK, &[(c + Vec3::Z * 0.03, 0.018), (c + Vec3::Z * 0.09, 0.018)], 6, true);
            // (the ribs: a triangle seen from both sides)
            let (a, o, t) = (Vec3::new(x + i * r * 0.65, j * r * 0.65, 0.03), Vec3::new(x + i * (r + 0.06), j * (r + 0.06), 0.03), Vec3::new(x + i * r * 0.65, j * r * 0.65, 0.30));
            let uv = [Vec2::ZERO, Vec2::X * 0.1, Vec2::Y * 0.3];
            b.face(STEEL, &[a, o, t], &uv, false);
            b.face(STEEL, &[t, o, a], &uv, false);
        }
        b.block(DARK, Vec3::new(x - 0.05, -r - 0.012, 0.55), Vec3::new(x + 0.05, -r + 0.03, 0.85));
        if let Some(z) = collar { b.tube(STEEL, &[(Vec3::new(x, 0.0, z - 0.07), r + 0.035), (Vec3::new(x, 0.0, z + 0.07), r + 0.035)], 14, true) }
    }

    fn build(&self, faces: usize) -> Build {
        let mut b = Build::of(PICTURE + faces);
        let up = |x: f32, z: f32| Vec3::new(x, 0.0, z);
        let sizes = self.sizes();
        let side = if self.left { 1.0 } else { -1.0 };
        match self.kind {
            Kind::Arm => {
                let s = sizes[0];
                let clear = self.clear.clamp(2.0, 9.0);
                let mid = clear + s.y / 2.0;
                let near = side * self.reach.clamp(0.4, 8.0);
                let c = near + side * s.x / 2.0;
                self.panel(&mut b, PICTURE, Vec3::new(c, -0.17, mid), s);
                let bend = (mid - 1.25).max(1.2);
                b.tube(STEEL, &[(up(0.0, 0.0), 0.125), (up(0.0, bend), 0.105)], 14, true);
                Sign::foot(&mut b, 0.0, 0.125, Some(bend));
                // the arm: up out of the collar, over in a bend, rising to the sign and along
                // behind it
                let far = near + side * s.x * 0.80;
                let mut line = vec![(up(0.0, bend), 0.090f32), (up(0.0, bend + 0.30), 0.090)];
                let knee = side * (near.abs() * 0.45).clamp(0.35, 1.4);
                let (p, q, r) = (up(0.0, bend + 0.30), up(0.0, mid - 0.42), up(knee, mid - 0.24));
                for i in 1..=8 { let t = i as f32 / 8.0; line.push((p * (1.0 - t) * (1.0 - t) + q * 2.0 * t * (1.0 - t) + r * t * t, 0.090 - 0.012 * t)) }
                line.push((up(near, mid - 0.03), 0.075));
                line.push((up(near + side * 0.25, mid), 0.072));
                line.push((up(far, mid + 0.02), 0.065));
                b.tube(STEEL, &line, 10, true);
                for k in [0.18, 0.72] { let x = near + side * s.x * k; b.block(DARK, Vec3::new(x - 0.05, -0.10, mid - s.y * 0.42), Vec3::new(x + 0.05, -0.065, mid + s.y * 0.42)) }
            }
            Kind::Gantry => {
                let span = self.span();
                let tall = sizes.iter().map(|s| s.y).fold(0.0, f32::max);
                let clear = self.clear.clamp(4.0, 9.0);
                // (a lattice beam behind the signs, from column to column)
                let (z0, z1) = (clear + tall / 2.0 - 0.35, clear + tall / 2.0 + 0.35);
                for k in [-1.0, 1.0f32] {
                    let x = k * span / 2.0;
                    b.tube(STEEL, &[(up(x, 0.0), 0.16), (up(x, z1 + 0.25), 0.13)], 14, true);
                    Sign::foot(&mut b, x, 0.16, None);
                }
                for z in [z0, z1] { b.tube(STEEL, &[(up(-span / 2.0, z), 0.055), (up(span / 2.0, z), 0.055)], 8, true) }
                let n = (span / 0.75).round().max(2.0) as i32;
                for i in 0..n {
                    let x = |i: i32| -span / 2.0 + span * i as f32 / n as f32;
                    let (a, c) = if i % 2 == 0 { (z0, z1) } else { (z1, z0) };
                    b.tube(STEEL, &[(up(x(i), a), 0.026), (up(x(i + 1), c), 0.026)], 5, false);
                }
                let free = (span - sizes.iter().map(|s| s.x).sum::<f32>()) / (sizes.len() as f32 + 1.0);
                let mut x = -span / 2.0;
                for (i, s) in sizes.iter().enumerate() {
                    x += free;
                    self.panel(&mut b, PICTURE + i, Vec3::new(x + s.x / 2.0, -0.16, clear + tall / 2.0), *s);
                    x += s.x;
                }
            }
            Kind::Posts | Kind::Post => {
                let s = sizes[0];
                let clear = self.clear.clamp(0.5, 5.0);
                self.panel(&mut b, PICTURE, Vec3::new(0.0, -0.10, clear + s.y / 2.0), s);
                let xs: Vec<f32> = if self.kind == Kind::Post { vec![0.0] } else { vec![-s.x * 0.31, s.x * 0.31] };
                for x in xs { b.tube(STEEL, &[(up(x, 0.0), 0.038), (up(x, clear + s.y - 0.03), 0.038)], 8, true) }
            }
            Kind::Km => {
                // (a square pillar with a point; its figures on the two faces along the road)
                let (r, z) = (0.12, 0.86);
                let c = [Vec2::new(-r, -r), Vec2::new(r, -r), Vec2::new(r, r), Vec2::new(-r, r)];
                for i in 0..4 {
                    let (p, q) = (c[i], c[(i + 1) % 4]);
                    let m = if i % 2 == 0 { PICTURE } else { STONE };
                    b.face(m, &[p.extend(0.0), q.extend(0.0), q.extend(z), p.extend(z)], &[Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::X, Vec2::ZERO], false);
                    b.face(STONE, &[p.extend(z), q.extend(z), up(0.0, z + 0.13)], &[Vec2::new(0.1, 0.1), Vec2::new(0.3, 0.1), Vec2::new(0.2, 0.0)], false);
                }
            }
            Kind::Corner => {
                let clear = self.clear.clamp(1.9, 4.0);
                let top = clear + HIGH * 2.0 + 0.02;
                b.tube(STEEL, &[(up(0.0, 0.0), 0.030), (up(0.0, top + 0.03), 0.030)], 10, true);
                for (i, p) in self.plates.iter().enumerate() {
                    // (y turned by its street's way)
                    let a = if i == 0 { 0.0 } else { self.cross.to_radians() };
                    let way = Vec3::new(a.sin(), a.cos(), 0.0);
                    let z = if i == 0 { clear } else { clear + HIGH + 0.02 };
                    plate(&mut b, PICTURE + i, Vec3::Z * z, way, p);
                }
            }
            Kind::Wall => {
                // (its way to the right of who looks at it, and that along the wall)
                let p = &self.plates[0];
                let s = p.size();
                let z = self.clear.clamp(1.5, 6.0);
                let (x0, x1) = (-s.x / 2.0, s.x / 2.0);
                let q = |x: f32, z: f32, y: f32| Vec3::new(x, y, z);
                b.face(PICTURE, &[q(x0, z, -0.02), q(x1, z, -0.02), q(x1, z + s.y, -0.02), q(x0, z + s.y, -0.02)], &[Vec2::new(0.0, 0.5), Vec2::new(1.0, 0.5), Vec2::X, Vec2::ZERO], false);
                b.block(BACK, Vec3::new(x0, -0.0195, z), Vec3::new(x1, 0.0, z + s.y));
            }
        }
        b
    }

    pub fn source(&self, stem: &str) -> Source {
        let faces = self.pictures().len();
        let b = self.build(faces);
        let mat = |name: &str, file: &str, color: [f32; 4], shine: f32| Material { name: name.into(), color, texture: Some(file.into()), specular: [shine; 3], power: 24.0, ..Default::default() };
        let mut materials = vec![mat("Steel", "om_steel.png", [1.0; 4], 0.3), mat("Dark", "om_coat.png", [0.30, 0.31, 0.32, 1.0], 0.15), mat("Back", "om_coat.png", [0.62, 0.64, 0.65, 1.0], 0.12), mat("Stone", "om_coat.png", [0.86, 0.86, 0.83, 1.0], 0.02)];
        for i in 0..faces { materials.push(mat(&format!("Face{}", i + 1), &format!("{stem}_{}.png", i + 1), [1.0; 4], 0.06)) }
        let parts = b.mesh.into_iter().enumerate().filter(|(_, m)| !m.is_empty()).map(|(i, m)| Part::new(&materials[i].name, m)).collect();
        Source { name: self.label(), model: Model { parts, materials }, abs_height: false, collision: matches!(self.kind, Kind::Arm | Kind::Gantry | Kind::Posts), extra: format!("{MARK}{}\n", self.text()), ..Default::default() }
    }

    /// Written as an object, unless it is there: its file as a map names it.
    pub fn write(&self, content: &Path) -> anyhow::Result<String> {
        self.write_as(content, match self.kind { Kind::Arm => "columna", Kind::Gantry => "portico", Kind::Posts | Kind::Post => "cartel", Kind::Km => "km", Kind::Corner => "esquina", Kind::Wall => "chapa" })
    }

    /// The same under a name of its own.
    pub fn write_as(&self, content: &Path, word: &str) -> anyhow::Result<String> {
        let stem = format!("{word}_{:012x}", fnv(&self.text()) & 0xffff_ffff_ffff);
        let rel = format!("{FOLDER}\\{stem}.sco");
        let path = omsi_cfg::resolve_path(content, &rel);
        if !path.is_file() {
            let tex = path.parent().unwrap_or(content).join("texture");
            surfaces::keep(&tex, "om_steel.png", || surfaces::steel(14))?;
            surfaces::keep(&tex, "om_coat.png", || surfaces::coat(15))?;
            for (i, p) in self.pictures().into_iter().enumerate() { surfaces::keep(&tex, &format!("{stem}_{}.png", i + 1), || p)? }
            let roots = Roots { omsi: content.to_path_buf(), content: content.to_path_buf() };
            crate::editable::save(&roots, &rel, &self.source(&stem))?;
        }
        Ok(rel)
    }

    /// The sign seen from in front, on nothing, at most `most` pixels: for the window.
    pub fn front(&self, most: (u32, u32)) -> image::RgbaImage {
        let steel = [150, 154, 156];
        let sizes = self.sizes();
        let fit = |of: Vec2| { let k = (most.0 as f32 / of.x).min(most.1 as f32 / of.y); (((of.x * k) as u32).max(1), ((of.y * k) as u32).max(1)) };
        let paste = |on: &mut Paper, at: Vec2, p: &Panel, cap: f32| {
            let was = on.to;
            on.to = was.pre_translate(at.x, at.y);
            p.paint(on, cap);
            on.to = was;
        };
        let cap = self.cap();
        match self.kind {
            Kind::Arm => {
                let s = sizes[0];
                let reach = self.reach.clamp(0.4, 8.0);
                let of = Vec2::new(s.x + reach + 0.2, s.y + 1.9);
                let mut on = Paper::new(fit(of), of);
                let (x, mid) = (if self.left { 0.12 } else { of.x - 0.12 }, s.y / 2.0);
                let to = if self.left { reach + 0.2 } else { of.x - reach - 0.2 };
                let mut b = PathBuilder::new();
                b.move_to(x, of.y);
                b.line_to(x, mid + 1.0);
                b.quad_to(x, mid + 0.35, x + (to - x) * 0.45, mid + 0.22);
                b.line_to(to, mid);
                if let Some(p) = b.finish() { on.line(&p, Transform::identity(), 0.18, steel) }
                on.slab(Vec2::new(x - 0.14, mid + 1.18), Vec2::new(x + 0.14, mid + 1.32), 0.02, [118, 122, 124]);
                paste(&mut on, Vec2::new(if self.left { of.x - s.x } else { 0.0 }, 0.0), &self.panels[0], cap);
                on.done()
            }
            Kind::Gantry => {
                let span = self.span();
                let tall = sizes.iter().map(|s| s.y).fold(0.0, f32::max);
                let of = Vec2::new(span + 0.4, tall + 1.4);
                let mut on = Paper::new(fit(of), of);
                for z in [tall / 2.0 - 0.35, tall / 2.0 + 0.35] { on.slab(Vec2::new(0.2, z - 0.05), Vec2::new(of.x - 0.2, z + 0.05), 0.0, steel) }
                for x in [0.2, of.x - 0.2] { on.slab(Vec2::new(x - 0.14, 0.0f32.max(tall / 2.0 - 0.6)), Vec2::new(x + 0.14, of.y), 0.0, steel) }
                let free = (span - sizes.iter().map(|s| s.x).sum::<f32>()) / (sizes.len() as f32 + 1.0);
                let mut x = 0.2;
                for (s, p) in sizes.iter().zip(&self.panels) {
                    x += free;
                    paste(&mut on, Vec2::new(x, (tall - s.y) / 2.0), p, cap);
                    x += s.x;
                }
                on.done()
            }
            Kind::Posts | Kind::Post => {
                let s = sizes[0];
                let of = Vec2::new(s.x, s.y * 1.35);
                let mut on = Paper::new(fit(of), of);
                let xs: Vec<f32> = if self.kind == Kind::Post { vec![0.5] } else { vec![0.19, 0.81] };
                for x in xs { on.slab(Vec2::new(s.x * x - 0.04, s.y * 0.5), Vec2::new(s.x * x + 0.04, of.y), 0.0, steel) }
                paste(&mut on, Vec2::ZERO, &self.panels[0], cap);
                on.done()
            }
            Kind::Km => km_picture(&self.km),
            Kind::Corner | Kind::Wall => {
                let two = self.kind == Kind::Corner;
                let (a, b) = (&self.plates[0], &self.plates[1]);
                let half = a.long().max(if two { b.long() } else { 0.0 }).max(BUTT);
                let of = if two { Vec2::new(half * 2.0, HIGH * 2.0 + 0.32) } else { a.size() };
                let mut on = Paper::new(fit(of), of);
                if two {
                    on.slab(Vec2::new(half - 0.03, 0.0), Vec2::new(half + 0.03, of.y), 0.0, steel);
                    // (the second one on top, each with its way to the right)
                    for (p, y) in [(b, 0.02), (a, HIGH + 0.04)] { p.paint(&mut on, Vec2::new(if p.on() { half - BUTT } else { half - p.long() }, y), true, self.tint, &self.town) }
                } else {
                    a.paint(&mut on, Vec2::ZERO, true, self.tint, &self.town);
                }
                on.done()
            }
        }
    }
}

/// A street plate through the post: its foot at `at`, along `way`; both faces.
fn plate(b: &mut Build, m: usize, at: Vec3, way: Vec3, p: &Plate) {
    // (from the post the name's part goes where the traffic goes, the arrow's the other way)
    let (lo, hi) = if p.on() { (-BUTT, p.long()) } else { (-p.long(), BUTT) };
    let out = Vec3::new(way.y, -way.x, 0.0);
    let d = 0.007;
    let (a, z) = (|s: f32, up: f32, o: f32| at + way * s + Vec3::Z * up + out * o, HIGH);
    // (seen from its right side, `out`, its way runs to the right... that is, leftwards on
    // the other face)
    b.face(m, &[a(lo, 0.0, d), a(hi, 0.0, d), a(hi, z, d), a(lo, z, d)], &[Vec2::new(0.0, 0.5), Vec2::new(1.0, 0.5), Vec2::X, Vec2::ZERO], false);
    b.face(m, &[a(hi, 0.0, -d), a(lo, 0.0, -d), a(lo, z, -d), a(hi, z, -d)], &[Vec2::ONE.with_x(0.0), Vec2::ONE, Vec2::new(1.0, 0.5), Vec2::new(0.0, 0.5)], false);
    for q in [[a(lo, 0.0, -d), a(hi, 0.0, -d), a(hi, 0.0, d), a(lo, 0.0, d)], [a(lo, z, d), a(hi, z, d), a(hi, z, -d), a(lo, z, -d)], [a(lo, 0.0, -d), a(lo, 0.0, d), a(lo, z, d), a(lo, z, -d)], [a(hi, 0.0, d), a(hi, 0.0, -d), a(hi, z, -d), a(hi, z, d)]] {
        b.face(BACK, &q, &[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y], false);
    }
}

fn km_picture(km: &str) -> image::RgbaImage {
    let of = Vec2::new(0.24, 0.86);
    let mut on = Paper::new((128, 512), of);
    on.slab(Vec2::ZERO, of, 0.0, [220, 220, 212]);
    on.text(false, "KM", Vec2::new(0.12, 0.13), 0.045, 0.5, 0.2, INK);
    on.text(false, km.trim(), Vec2::new(0.12, 0.27), 0.10, 0.5, 0.21, INK);
    on.weather(7);
    on.done()
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

// ------------------------------------------------------------------- made ones again

pub fn is_own(file: &str) -> bool {
    file.replace('/', "\\").to_lowercase().starts_with(&FOLDER.to_lowercase())
}

/// It has street names at a corner.
pub fn is_corner(file: &str) -> bool {
    file.rsplit(['\\', '/']).next().is_some_and(|f| f.starts_with("esquina_"))
}

/// What a sign's file says it is.
pub fn read(content: &Path, file: &str) -> Option<Sign> {
    if !is_own(file) {
        return None;
    }
    let text = std::fs::read(omsi_cfg::resolve_path(content, file)).ok()?;
    let text = String::from_utf8_lossy(&text);
    let line = text.lines().find_map(|l| l.strip_prefix(MARK))?;
    let mut s: Sign = serde_json::from_str(line.trim()).ok()?;
    if s.panels.is_empty() { s.panels.push(Panel::default()) }
    Some(s)
}
