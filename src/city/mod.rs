//! The place in 3D as Google has it (its Photorealistic 3D Tiles), drawn in the view under what
//! the map has, as the aerial pictures are: to look at while building. It comes over the network
//! as the camera goes, by Google's own service and the person's own key (Google's, or a free one
//! of Cesium ion, which has the same tiles). Nothing of it is kept on the disk, goes into the map
//! or can be taken out of the view; whose pictures they are is written on the view.

pub mod glb;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec2, DVec3};
use serde_json::Value;

use crate::camera::Camera;
use crate::geo::Georef;
use crate::i18n::tr;

/// The name its free key is kept under, and where one is got.
pub const ION: &str = "Cesium ion";
pub const ION_LINK: &str = "https://ion.cesium.com/tokens";
const HOST: &str = "https://tile.googleapis.com";
/// Cesium ion's number for Google's tiles.
const ION_ASSET: &str = "https://api.cesium.com/v1/assets/2275207/endpoint";
/// Downloads at once, pictures of them in the graphics card's memory (bytes), and how long what
/// is out of sight is kept (frames).
const WORKERS: usize = 8;
const ROOM: usize = 900 << 20;
const KEEP: u64 = 240;
/// How far the editor's view reaches round the camera at least (m).
const REACH: f64 = 900.0;

/// Who lets the tiles be had.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Google(String),
    Ion(String),
}

impl Key {
    /// The one the person has: Cesium's first, which asks for no card.
    pub fn of(keys: &crate::geo::sources::GeoPrefs) -> Option<Key> {
        keys.key(ION).map(|k| Key::Ion(k.to_string())).or_else(|| keys.key(crate::geo::sources::GOOGLE).map(|k| Key::Google(k.to_string())))
    }
}

/// A box on the Earth: its middle and its three half sides (ECEF, m).
#[derive(Debug, Clone, Copy)]
struct Hull {
    c: DVec3,
    half: [DVec3; 3],
}

impl Hull {
    fn distance(&self, p: DVec3) -> f64 {
        let d = p - self.c;
        self.half.iter().map(|h| { let l = h.length(); if l < 1e-6 { 0.0 } else { (d.dot(*h / l).abs() - l).max(0.0).powi(2) } }).sum::<f64>().sqrt()
    }

    fn radius(&self) -> f64 {
        self.half.iter().map(|h| h.length_squared()).sum::<f64>().sqrt()
    }

    fn read(v: &Value, m: &DMat4) -> Option<Hull> {
        let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<f64>>());
        if let Some(b) = list(&v["box"]).filter(|b| b.len() == 12) {
            let at = |i: usize| DVec3::new(b[i], b[i + 1], b[i + 2]);
            return Some(Hull { c: m.transform_point3(at(0)), half: [3, 6, 9].map(|i| m.transform_vector3(at(i))) });
        }
        if let Some(s) = list(&v["sphere"]).filter(|s| s.len() == 4) {
            let r = s[3];
            return Some(Hull { c: m.transform_point3(DVec3::new(s[0], s[1], s[2])), half: [DVec3::X * r, DVec3::Y * r, DVec3::Z * r] });
        }
        // (west, south, east, north in radians, lowest, highest: a box that holds it)
        let r = list(&v["region"]).filter(|r| r.len() == 6)?;
        let (la, lo) = ((r[1] + r[3]) * 0.5, (r[0] + r[2]) * 0.5);
        let c = ecef(la.to_degrees(), lo.to_degrees(), (r[4] + r[5]) * 0.5);
        let far = [(r[1], r[0]), (r[1], r[2]), (r[3], r[0]), (r[3], r[2])].iter().flat_map(|p| [r[4], r[5]].map(|h| (ecef(p.0.to_degrees(), p.1.to_degrees(), h) - c).length())).fold(1.0, f64::max);
        Some(Hull { c, half: [DVec3::X * far, DVec3::Y * far, DVec3::Z * far] })
    }
}

const A: f64 = 6_378_137.0;
const E2: f64 = 6.694_379_990_141_316e-3;

/// A place on the Earth (degrees, m over the ellipsoid) from its middle.
pub fn ecef(lat: f64, lon: f64, h: f64) -> DVec3 {
    let (s, c) = lat.to_radians().sin_cos();
    let (sl, cl) = lon.to_radians().sin_cos();
    let n = A / (1.0 - E2 * s * s).sqrt();
    DVec3::new((n + h) * c * cl, (n + h) * c * sl, (n * (1.0 - E2) + h) * s)
}

/// Latitude, longitude and height of a place from the Earth's middle.
pub fn geodetic(p: DVec3) -> (f64, f64, f64) {
    let r = p.truncate().length();
    let mut lat = p.z.atan2(r * (1.0 - E2));
    let mut h = 0.0;
    for _ in 0..5 {
        let (s, c) = lat.sin_cos();
        let n = A / (1.0 - E2 * s * s).sqrt();
        h = r * c + p.z * s - n * (1.0 - E2 * s * s);
        lat = (p.z + E2 * n * s).atan2(r);
    }
    (lat.to_degrees(), p.y.atan2(p.x).to_degrees(), h)
}

/// A tile for the graphics card: its triangles round `at` (world, the height over the ellipsoid).
pub struct Mesh {
    pub at: DVec3,
    /// Each: corners (x, y, z, u, v), triangles, which picture.
    pub parts: Vec<(Vec<[f32; 5]>, Vec<u32>, Option<usize>)>,
    pub images: Vec<crate::render::imagery::Mips>,
    /// Its lowest points, one in each square of a few metres: where the ground is.
    low: Vec<(DVec2, f64)>,
    copyright: String,
    size: usize,
}

impl Mesh {
    fn of(g: glb::Glb, geo: &Georef) -> Option<Mesh> {
        let world = |p: DVec3| { let (la, lo, h) = geodetic(p); geo.world(la, lo).extend(h) };
        let placed: Vec<Vec<DVec3>> = g.parts.iter().map(|p| p.at.iter().map(|q| world(*q)).collect()).collect();
        let n = placed.iter().map(|p| p.len()).sum::<usize>();
        if n == 0 { return None }
        let (lo, hi) = placed.iter().flatten().fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let at = (lo + hi) * 0.5;
        let mut low: HashMap<(i64, i64), (DVec2, f64)> = HashMap::new();
        for p in placed.iter().flatten() {
            let e = low.entry(((p.x / 6.0).floor() as i64, (p.y / 6.0).floor() as i64)).or_insert((p.truncate(), p.z));
            if p.z < e.1 { *e = (p.truncate(), p.z) }
        }
        let mut size = n * 20;
        let parts = g.parts.into_iter().zip(placed).map(|(p, at3)| {
            size += p.tris.len() * 4;
            (at3.iter().zip(&p.uv).map(|(q, u)| { let d = (*q - at).as_vec3(); [d.x, d.y, d.z, u[0], u[1]] }).collect(), p.tris, p.image)
        }).collect();
        let images: Vec<_> = g.images.into_iter().map(|i| { size += i.as_raw().len() * 4 / 3; crate::render::imagery::Mips::of(i, 4096) }).collect();
        Some(Mesh { at, parts, images, low: low.into_values().collect(), copyright: g.copyright, size })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    New,
    Asked,
    Here,
    /// Not had: when it may be asked for again (frame).
    Failed(u64),
}

struct Node {
    hull: Hull,
    /// How far off its shape is (m).
    err: f64,
    uri: Option<String>,
    /// What is behind `uri` is more tiles, not triangles.
    list: bool,
    state: State,
    /// How often it was asked for in vain.
    tries: u32,
    children: Vec<usize>,
    stands: DMat4,
    /// Its middle on the map (the height over the ellipsoid) and how far it reaches from there;
    /// none of what is as large as a country.
    mid: Option<(DVec3, f64)>,
    /// Its triangles are in the graphics card: how much room, whose, and when last drawn.
    size: usize,
    drawn: u64,
    copyright: Arc<str>,
}

enum Got {
    Root(Value),
    List(Value),
    Mesh(Box<Option<Mesh>>),
}

struct Job {
    node: usize,
    url: String,
    list: bool,
    stands: DMat4,
}

/// What the tiles are fetched with (a test gives its own).
type Fetch = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

/// How it is shown, as the person set it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Look {
    /// How much covers what is behind (0..1).
    pub solid: f32,
    /// Raised or lowered by hand (m).
    pub lift: f64,
    /// The map's own ground is left out, so that the place's is seen.
    pub bare: bool,
    /// How fine: pixels it may be off on the screen.
    pub off: f64,
}

impl Default for Look {
    fn default() -> Self {
        Look { solid: 1.0, lift: -0.3, bare: true, off: 14.0 }
    }
}

pub struct City {
    /// Another for each one made.
    pub id: u64,
    key: Key,
    geo: Georef,
    fetch: Fetch,
    nodes: Vec<Node>,
    session: Option<String>,
    /// Google's key (with Cesium's it comes with the answer).
    google: String,
    jobs: Sender<Job>,
    done: (Sender<(usize, Result<Got, String>)>, Receiver<(usize, Result<Got, String>)>),
    out: usize,
    frame: u64,
    begun: bool,
    /// What the graphics card is to take in, and to let go of.
    pub fresh: Vec<(usize, Mesh)>,
    /// Those it has taken in since the last frame.
    pub taken: Vec<usize>,
    pub gone: Vec<usize>,
    /// What is drawn now.
    pub draws: Vec<usize>,
    size: usize,
    /// The height over the ellipsoid the map's 0 lies at (None: not known yet).
    base: Option<f64>,
    /// Where that was found, and whether all of the place had come by then.
    level_at: Option<(DVec2, bool)>,
    low: HashMap<usize, Vec<(DVec2, f64)>>,
    pub error: Option<String>,
}

impl City {
    pub fn new(key: Key, geo: Georef) -> City {
        static NET: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
        let net = NET.get_or_init(|| ureq::Agent::config_builder().user_agent(crate::geo::fetch::USER_AGENT).timeout_global(Some(std::time::Duration::from_secs(30))).http_status_as_error(false).build().into());
        City::with(key, geo, Arc::new(|url| {
            let mut r = net.get(url).call().map_err(|e| match e {
                ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => tr("No connection to the server: are you online?", "Нет связи с сервером: есть ли интернет?").to_string(),
                // (never the address: the key is in it)
                _ => "network".to_string(),
            })?;
            let status = r.status().as_u16();
            let body = r.body_mut().with_config().limit(64 << 20).read_to_vec().map_err(|_| "network".to_string())?;
            if status == 200 { return Ok(body) }
            let said = serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).map(str::to_string)).unwrap_or_default();
            Err(format!("{status} {said}").trim().to_string())
        }))
    }

    fn with(key: Key, geo: Georef, fetch: Fetch) -> City {
        let (jobs, take) = std::sync::mpsc::channel::<Job>();
        let take = Arc::new(Mutex::new(take));
        let done = std::sync::mpsc::channel();
        for _ in 0..WORKERS {
            let (take, done, fetch) = (take.clone(), done.0.clone(), fetch.clone());
            std::thread::spawn(move || loop {
                let Ok(job) = take.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let b = fetch(&job.url)?;
                    if job.list { return serde_json::from_slice(&b).map(Got::List).map_err(|e| e.to_string()) }
                    let g = glb::read(&b, job.stands)?;
                    Ok(Got::Mesh(Box::new(Mesh::of(g, &geo))))
                })).unwrap_or_else(|_| Err("a tile could not be read".into()));
                if done.send((job.node, got)).is_err() { return }
            });
        }
        static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        City { id: MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed), taken: Vec::new(), key, geo, fetch, nodes: Vec::new(), session: None, google: String::new(), jobs, done, out: 0, frame: 0, begun: false, fresh: Vec::new(), gone: Vec::new(), draws: Vec::new(), size: 0, base: None, level_at: None, low: HashMap::new(), error: None }
    }

    /// Made for this key and place (else another one is to be made).
    pub fn is_for(&self, key: &Key, geo: &Georef) -> bool {
        self.key == *key && self.geo.stamp() == geo.stamp()
    }

    /// The first list: one of these a session is what Google and Cesium count.
    fn begin(&mut self) {
        self.begun = true;
        let (fetch, key, done) = (self.fetch.clone(), self.key.clone(), self.done.0.clone());
        self.out += 1;
        std::thread::spawn(move || {
            let run = || -> Result<Got, String> {
                let google = match &key {
                    Key::Google(k) => k.clone(),
                    Key::Ion(t) => {
                        let v: Value = serde_json::from_slice(&fetch(&format!("{ION_ASSET}?access_token={t}")).map_err(|e| if e.starts_with("401") || e.starts_with("403") || e.starts_with("404") { format!("{} ({e})", tr("Cesium ion does not take this key", "Cesium ion does not take this key")) } else { e })?).map_err(|e| e.to_string())?;
                        let url = v["options"]["url"].as_str().or(v["url"].as_str()).unwrap_or("").to_string();
                        param(&url, "key").ok_or_else(|| tr("Cesium ion gave no way to Google's tiles", "Cesium ion gave no way to Google's tiles").to_string())?
                    }
                };
                let mut v: Value = serde_json::from_slice(&fetch(&format!("{HOST}/v1/3dtiles/root.json?key={google}"))?).map_err(|e| e.to_string())?;
                v["key"] = google.into();
                Ok(Got::Root(v))
            };
            let _ = done.send((usize::MAX, run()));
        });
    }

    /// The tiles of a list put under `parent`.
    fn add(&mut self, v: &Value, parent: Option<usize>, stands: DMat4, deep: u32) {
        let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<f64>>());
        let stands = stands * list(&v["transform"]).filter(|m| m.len() == 16).map_or(DMat4::IDENTITY, |m| DMat4::from_cols_slice(&m));
        let hull = Hull::read(&v["boundingVolume"], &stands).or_else(|| parent.map(|p| self.nodes[p].hull));
        let Some(hull) = hull.filter(|_| deep < 64) else { return };
        let uri = v["content"]["uri"].as_str().or(v["content"]["url"].as_str()).map(str::to_string);
        if let Some(s) = uri.as_deref().and_then(|u| param(u, "session")) { self.session = Some(s) }
        let more = uri.as_deref().is_some_and(|u| u.split('?').next().unwrap_or("").ends_with(".json"));
        let i = self.nodes.len();
        let far = hull.radius();
        let mid = (far < 30_000.0).then(|| { let (la, lo, h) = geodetic(hull.c); (self.geo.world(la, lo).extend(h), far) });
        self.nodes.push(Node { hull, err: v["geometricError"].as_f64().unwrap_or(0.0), list: more, state: if uri.is_some() { State::New } else { State::Here }, tries: 0, uri, children: Vec::new(), stands, mid, size: 0, drawn: 0, copyright: "".into() });
        if let Some(p) = parent { self.nodes[p].children.push(i) }
        for c in v["children"].as_array().into_iter().flatten() { self.add(c, Some(i), stands, deep + 1) }
    }

    fn address(&self, uri: &str) -> String {
        let mut u = if uri.starts_with("https://") { uri.to_string() } else { format!("{HOST}/{}", uri.trim_start_matches('/')) };
        let mut put = |k: &str, v: &str| if param(&u, k).is_none() { u = format!("{u}{}{k}={v}", if u.contains('?') { '&' } else { '?' }) };
        if let Some(s) = &self.session { put("session", s) }
        put("key", &self.google);
        u
    }

    /// A frame: what has come is taken in, what is to be drawn chosen, what it lacks asked for.
    /// `ground`: the map's height at a place, where it has one.
    pub fn tick(&mut self, cam: &Camera, size: (f32, f32), look: &Look, ground: &dyn Fn(DVec2) -> Option<f64>) {
        self.frame += 1;
        if !self.begun { self.begin() }
        // (a tile is there once the graphics card has it: until then what is coarser is drawn)
        for n in std::mem::take(&mut self.taken) { (self.nodes[n].state, self.nodes[n].drawn) = (State::Here, self.frame) }
        while let Ok((n, got)) = self.done.1.try_recv() {
            self.out = self.out.saturating_sub(1);
            match got {
                Ok(Got::Root(v)) => {
                    self.google = v["key"].as_str().unwrap_or("").to_string();
                    self.error = None;
                    self.add(&v["root"], None, DMat4::IDENTITY, 0);
                }
                Ok(Got::List(v)) => {
                    let stands = self.nodes[n].stands;
                    self.nodes[n].state = State::Here;
                    self.add(&v["root"], Some(n), stands, 0);
                }
                Ok(Got::Mesh(m)) => {
                    if m.is_none() { self.nodes[n].state = State::Here }
                    if let Some(mut m) = *m {
                        (self.nodes[n].size, self.nodes[n].drawn, self.nodes[n].copyright) = (m.size, self.frame, m.copyright.as_str().into());
                        self.size += m.size;
                        if self.nodes[n].err < 6.0 { self.low.insert(n, std::mem::take(&mut m.low)); }
                        self.fresh.push((n, m));
                    }
                }
                Err(e) if n == usize::MAX => {
                    log::warn!("the place in 3D: {e}");
                    self.error = Some(e);
                }
                Err(e) => {
                    self.nodes[n].tries += 1;
                    let times = self.nodes[n].tries;
                    log::debug!("the place in 3D: a tile: {e}");
                    // (the session is over after some hours: another one is begun)
                    if (e.starts_with("400") || e.starts_with("403")) && times >= 2 && self.frame > 3600 { self.start_again(); return }
                    self.nodes[n].state = State::Failed(self.frame + 60 * (1u64 << times.min(6)));
                }
            }
        }
        self.draws.clear();
        if self.nodes.is_empty() { return }
        let base = self.base.unwrap_or(30.0);
        let eye = cam.eye();
        let on_earth = |p: DVec3| { let (la, lo) = self.geo.lat_lon(p.truncate()); ecef(la, lo, p.z + base) };
        let see = See {
            eye: on_earth(eye),
            at: on_earth(cam.target),
            reach: REACH.max(cam.distance * 1.5),
            per: size.1 as f64 / (2.0 * (cam.fov_y as f64 * 0.5).tan()),
            off: look.off.max(4.0),
            frustum: crate::render::cull::Frustum::new(cam.proj(size.0 / size.1.max(1.0)) * cam.view()),
            origin: cam.origin(),
            base,
        };
        let mut want: Vec<(f64, usize)> = Vec::new();
        let mut draws = Vec::new();
        self.choose(0, &see, &mut draws, &mut want);
        for i in &draws { self.nodes[*i].drawn = self.frame }
        self.draws = draws;
        // the nearest and coarsest first
        want.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, n) in want {
            if self.out >= WORKERS * 2 { break }
            let Some(uri) = self.nodes[n].uri.clone() else { continue };
            let job = Job { node: n, url: self.address(&uri), list: self.nodes[n].list, stands: self.nodes[n].stands };
            if self.jobs.send(job).is_ok() {
                self.out += 1;
                self.nodes[n].state = State::Asked;
            }
        }
        self.let_go();
        if self.frame % 15 == 0 && self.base.zip(self.level_at).is_none_or(|(_, (at, whole))| (at - cam.target.truncate()).length() > 250.0 || !whole && !self.busy()) { self.settle(cam, ground) }
    }

    /// Which tiles show `n` and all in it, pushed on `draws`; what they lack on `want`, the more
    /// it matters the greater. Whether all of it is covered.
    fn choose(&self, n: usize, see: &See, draws: &mut Vec<usize>, want: &mut Vec<(f64, usize)>) -> bool {
        let node = &self.nodes[n];
        let far = node.hull.distance(see.eye);
        // (what is out of reach or of the view is nothing to wait for)
        if far.min(node.hull.distance(see.at)) > see.reach { return true }
        if let Some((mid, r)) = node.mid {
            let c = (mid - DVec3::Z * see.base - see.origin).as_vec3();
            let mut b = crate::render::cull::Aabb::EMPTY;
            b.add_sphere(c, r as f32);
            if !see.frustum.sees(&b) { return true }
        }
        let off = node.err * see.per / far.max(1.0);
        let here = node.state == State::Here;
        let may = match node.state { State::New => true, State::Failed(at) => self.frame >= at && node.tries < 8, _ => false };
        if node.list || node.uri.is_none() {
            if !here {
                if may { want.push((off * 4.0, n)) }
                return false;
            }
            return node.children.iter().fold(true, |all, c| self.choose(*c, see, draws, want) && all);
        }
        if off <= see.off || node.children.is_empty() {
            if here { draws.push(n); return true }
            if may { want.push((off, n)) }
            return false;
        }
        let from = draws.len();
        if node.children.iter().fold(true, |all, c| self.choose(*c, see, draws, want) && all) { return true }
        // (until all that is finer has come, it itself - unless it is so coarse that it is no use)
        if here {
            draws.truncate(from);
            draws.push(n);
            return true;
        }
        if may && off < see.off * 24.0 { want.push((off, n)) }
        false
    }

    /// What was not drawn for long goes when there is too much.
    fn let_go(&mut self) {
        if self.size < ROOM { return }
        let mut old: Vec<usize> = (0..self.nodes.len()).filter(|i| self.nodes[*i].size > 0 && self.nodes[*i].drawn + KEEP < self.frame).collect();
        old.sort_by_key(|i| self.nodes[*i].drawn);
        for i in old {
            if self.size < ROOM / 10 * 8 { break }
            self.size -= self.nodes[i].size;
            (self.nodes[i].size, self.nodes[i].state) = (0, State::New);
            self.low.remove(&i);
            self.gone.push(i);
        }
    }

    /// The place is brought to the map's height: its ground to the map's, where both have one.
    /// It goes by what lies round the camera, so a flat map has the place's streets on its own
    /// wherever one works, though the place rises.
    fn settle(&mut self, cam: &Camera, ground: &dyn Fn(DVec2) -> Option<f64>) {
        let at = cam.target.truncate();
        let mut off: Vec<f64> = self.draws.iter().filter_map(|i| self.low.get(i)).flatten().filter(|p| (p.0 - at).length() < 450.0).filter_map(|p| ground(p.0).map(|g| p.1 - g)).collect();
        if off.len() < 200 { return }
        // (roofs and trees are over the ground, little is under it)
        off.sort_by(f64::total_cmp);
        let base = off[off.len() / 5];
        self.level_at = Some((at, !self.busy()));
        if self.base.is_some_and(|b| (b - base).abs() < 0.1) { return }
        self.base = Some(base);
        log::info!("the place in 3D: the map's 0 lies {:.1} m over the ellipsoid ({} places)", self.base.unwrap(), off.len());
    }

    /// The graphics card has none of it any more (another quality of the view was chosen).
    pub fn forget(&mut self) {
        for n in &mut self.nodes { if n.size > 0 { (n.size, n.state) = (0, State::New) } }
        self.fresh.clear();
        self.taken.clear();
        self.size = 0;
    }

    /// Its height found again.
    pub fn level(&mut self) {
        (self.base, self.level_at) = (None, None);
    }

    /// How much is added to its heights to lie on the map.
    pub fn raise(&self, look: &Look) -> f64 {
        look.lift - self.base.unwrap_or(30.0)
    }

    /// Whether there is anything to come yet.
    pub fn busy(&self) -> bool {
        self.out > 0
    }

    fn start_again(&mut self) {
        let all: HashSet<usize> = (0..self.nodes.len()).filter(|i| self.nodes[*i].size > 0).collect();
        let base = self.base;
        let mut new = City::with(self.key.clone(), self.geo, self.fetch.clone());
        (new.base, new.gone) = (base, all.into_iter().collect());
        new.gone.extend(std::mem::take(&mut self.gone));
        *self = new;
    }

    /// Whose the pictures in sight are, those of most first.
    pub fn credits(&self) -> String {
        let mut n: HashMap<&str, usize> = HashMap::new();
        for i in &self.draws { for c in self.nodes[*i].copyright.split(';').map(str::trim).filter(|c| !c.is_empty()) { *n.entry(c).or_default() += 1 } }
        let mut v: Vec<_> = n.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let by = if matches!(self.key, Key::Ion(_)) { "Google Maps · Cesium ion" } else { "Google Maps" };
        std::iter::once(by).chain((!v.is_empty()).then_some("·")).map(str::to_string).chain(v.iter().map(|c| c.0.to_string()).reduce(|a, b| format!("{a}; {b}"))).collect::<Vec<_>>().join(" ")
    }
}

/// What a frame's choice goes by.
struct See {
    /// The eye and what it looks at, on the Earth.
    eye: DVec3,
    at: DVec3,
    reach: f64,
    /// Pixels a metre covers a metre off.
    per: f64,
    off: f64,
    frustum: crate::render::cull::Frustum,
    origin: DVec3,
    base: f64,
}

/// A parameter of an address.
fn param(url: &str, name: &str) -> Option<String> {
    url.split_once('?')?.1.split('&').find_map(|p| p.split_once('=').filter(|p| p.0 == name).map(|p| p.1.to_string()))
}

#[cfg(test)]
mod tests;
