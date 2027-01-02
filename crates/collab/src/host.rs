//! The host: keeps every part of the map with its version, takes or turns down edits and
//! passes them on.
//!
//! One thread (the hub) owns the parts and handles everything in the order it came; each
//! peer has a thread reading from it and one writing to it. A peer whose writes pile up (a
//! slow connection) is let go rather than holding the others up.
//!
//! The port may be reached from the LAN or, through a tunnel, from anywhere, so the host
//! takes nothing unbounded: connections and handshakes are counted and capped, a handshake
//! has a deadline as a whole, password answers are checked one at a time with a growing wait
//! after each wrong one (whoever sends them: through a tunnel every peer comes from the
//! loopback), and what an edit may add is bounded in bytes, in parts and in where its tiles
//! lie.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::files;
use crate::lanes::{bulky, Lanes, Out};
use crate::wire::{self, Came, File, MapInfo, Msg, Part, Peer, Refusal, State, Why, PROTOCOL};
use crate::{auth, delta, ID_BLOCK};

/// The most a peer's message may carry (its parts unpacked).
const MAX_FROM_PEER: u64 = 64 << 20;
/// The most parts one edit may change.
const MAX_EDIT_PARTS: usize = 4096;
/// The GPS tracks kept for a session, how many and how large.
const MAX_TRACKS: usize = 200;
const LARGEST_TRACK: usize = 4 << 20;
/// Messages waiting to be written to one peer before it is let go.
const QUEUE: usize = 512;
/// A peer not heard from this long is gone (they send a ping every few seconds).
const SILENCE: Duration = Duration::from_secs(45);
const PING_EVERY: Duration = Duration::from_secs(10);
/// Connections still in their handshake at once (more are closed at once).
pub const MAX_HANDSHAKES: usize = 8;
/// The wait after the first wrong password, doubled for each next one, at most `MAX_WAIT`;
/// forgotten after `FORGIVE` without a wrong one.
const FIRST_WAIT: Duration = Duration::from_millis(250);
const MAX_WAIT: Duration = Duration::from_secs(4);
const FORGIVE: Duration = Duration::from_secs(60);
/// The longest name taken.
const MAX_NAME: usize = 32;
/// The longest chat line passed on.
const MAX_SAY: usize = 500;
/// What of a presence is passed on: selected things, letters of the tool.
const MAX_SELECTED: usize = 200;
const MAX_TOOL: usize = 32;

/// Far apart from each other, on grass and on asphalt, for who sees colours otherwise too.
const COLORS: [[u8; 3]; 10] = [[255, 138, 0], [0, 150, 255], [240, 60, 190], [60, 205, 70], [255, 220, 0], [150, 95, 255], [0, 210, 200], [235, 45, 45], [255, 255, 255], [165, 110, 60]];

pub struct HostConfig {
    pub bind: SocketAddr,
    pub password: String,
    /// No password at all: anybody who reaches the port may join. Never by default: the
    /// host does not start with an empty password unless this says so.
    pub open: bool,
    /// The work factor of the password's key (`auth::WORK`; tests take less).
    pub work: u32,
    pub map: MapInfo,
    /// The first IDCode not used yet (the map's `next_id_code`).
    pub next_id: i64,
    pub max_peers: usize,
    /// How long a connection has for its handshake, all of it.
    pub handshake: Duration,
    /// What the host holds at most beyond the map it started with: bytes, parts.
    pub room_bytes: u64,
    pub room_parts: usize,
    /// How many tiles beyond the map's tiles at the start new ones may lie.
    pub margin: i32,
    /// Where the files the editors make are kept (none: they are not passed on), and the most
    /// bytes of them taken from the others in a session.
    pub files: Option<Arc<dyn crate::FileStore>>,
    pub files_bytes: u64,
    /// Whether what somebody lacks of the mods the map uses is passed on too.
    pub mods: bool,
    /// Where the versions of the map are kept (none: nobody has a copy of it).
    pub versions: Option<Arc<dyn crate::VersionStore>>,
}

impl Default for HostConfig {
    fn default() -> HostConfig {
        HostConfig {
            bind: (std::net::Ipv4Addr::LOCALHOST, crate::DEFAULT_PORT).into(),
            password: String::new(),
            open: false,
            work: auth::WORK,
            map: MapInfo { folder: String::new(), name: String::new(), geo: String::new(), share: String::new(), mods: true },
            next_id: 1,
            max_peers: 16,
            handshake: Duration::from_secs(10),
            room_bytes: 512 << 20,
            room_parts: 4096,
            margin: 32,
            files: None,
            files_bytes: 2 << 30,
            mods: false,
            versions: None,
        }
    }
}

/// A running host; it stops when this is dropped.
pub struct Host {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    open: Arc<AtomicUsize>,
    threads: Vec<JoinHandle<()>>,
}

impl Host {
    /// Listen and keep `states` (each part of the map at version 1).
    pub fn start(cfg: HostConfig, states: Vec<State>) -> io::Result<Host> {
        if cfg.password.is_empty() && !cfg.open {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "a host needs a password unless it is opened to anybody on purpose"));
        }
        let listener = TcpListener::bind(cfg.bind)?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let open = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel();
        let salt = auth::nonce();
        // (derived once: an answer costs the host one HMAC to check)
        let key = auth::derive(&cfg.password, &salt, cfg.work);
        let throttle = Mutex::new(Throttle { wrong: 0, until: Instant::now(), last: Instant::now() });
        let gate = Arc::new(Gate { salt, work: cfg.work, key, throttle, handshake: cfg.handshake, handshaking: AtomicUsize::new(0), max_open: cfg.max_peers + MAX_HANDSHAKES });
        let (ask, asked) = mpsc::channel();
        let (store, mods, answers) = (cfg.files.clone(), cfg.mods, tx.clone());
        // (it ends with the hub, which holds the other end)
        std::thread::Builder::new().name("collab files desk".into()).spawn(move || desk(asked, answers, store, mods))?;
        let (ask_versions, asked_versions) = mpsc::channel();
        let (store, answers) = (cfg.versions.clone(), tx.clone());
        std::thread::Builder::new().name("collab versions desk".into()).spawn(move || versions_desk(asked_versions, answers, store))?;
        let hub = Hub::new(cfg, states, ask, ask_versions);
        let accept = {
            let (stop, open) = (stop.clone(), open.clone());
            std::thread::Builder::new().name("collab accept".into()).spawn(move || accept_loop(listener, tx, gate, open, stop))?
        };
        let hub = {
            let stop = stop.clone();
            std::thread::Builder::new().name("collab hub".into()).spawn(move || hub.run(rx, stop))?
        };
        log::info!("multiplayer: hosting on {addr}");
        Ok(Host { addr, stop, open, threads: vec![accept, hub] })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Connections open now (in their handshake or joined).
    pub fn connections(&self) -> usize {
        self.open.load(Ordering::Relaxed)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        log::info!("multiplayer: host stopped");
    }
}

/// What every handshake shares: the password's key and what keeps guessing slow.
struct Gate {
    salt: String,
    work: u32,
    key: auth::Key,
    throttle: Mutex<Throttle>,
    handshake: Duration,
    handshaking: AtomicUsize,
    max_open: usize,
}

struct Throttle {
    /// Wrong answers in a row, and until when the next answer waits.
    wrong: u32,
    until: Instant,
    last: Instant,
}

impl Gate {
    /// Check an answer: one at a time, each after the wait the wrong ones before it left.
    fn check(&self, nonce: &str, answer: &str) -> bool {
        let mut t = self.throttle.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if t.wrong > 0 && now.duration_since(t.last) > FORGIVE {
            t.wrong = 0;
        }
        if t.until > now {
            std::thread::sleep(t.until - now);
        }
        let ok = auth::check(&self.key, nonce, answer);
        if ok {
            t.wrong = 0;
        } else {
            t.wrong += 1;
            t.last = Instant::now();
            t.until = t.last + FIRST_WAIT.saturating_mul(1 << (t.wrong - 1).min(8)).min(MAX_WAIT);
        }
        ok
    }
}

/// What an editor asks of the files: answered by a thread of its own, so that reading thousands
/// of them does not hold up anybody's edits.
enum Ask {
    Bundles(Vec<String>),
    Files(Vec<String>),
    Mod(String),
}

/// What is asked about the map's versions: answered apart from the files, for the host's editor
/// saves the map first, and puts what comes into it.
enum AskVersions {
    Give(Vec<String>),
    Take(Vec<u8>, String),
}

fn versions_desk(rx: Receiver<(u64, AskVersions)>, tx: Sender<Event>, store: Option<Arc<dyn crate::VersionStore>>) {
    for (conn, ask) in rx {
        let none = || "this host keeps no versions".to_string();
        let out = match ask {
            AskVersions::Give(have) => match store.as_ref().ok_or_else(none).and_then(|s| s.give(have)) {
                Ok(b) => files::in_pieces(&b),
                Err(e) => {
                    log::warn!("multiplayer: the versions could not be given: {e}");
                    vec![Msg::Versions { n: 0, of: 0, data: None }]
                }
            },
            AskVersions::Take(b, from) => vec![Msg::VersionsTaken(store.as_ref().ok_or_else(none).and_then(|s| s.take(b, &from)))],
        };
        for m in out {
            if tx.send(Event::Answer { conn, bulk: bulky(&m), bytes: Arc::new(wire::encode(&m)) }).is_err() {
                return;
            }
        }
    }
}

/// As many of the files asked for as fit in a message.
fn some_files(store: Option<&Arc<dyn crate::FileStore>>, mods: bool, paths: Vec<String>) -> Msg {
    let mut out = Vec::new();
    let mut bytes = 0;
    for path in paths.into_iter().take(files::ASK).filter(|p| files::allowed(p) || mods && files::of_mod(p)) {
        let data = store.and_then(|s| s.read(&path)).filter(|d| d.len() <= files::LARGEST);
        let size = data.as_ref().map(|d| d.len()).unwrap_or(0);
        if bytes > 0 && bytes + size > files::CHUNK {
            break;
        }
        bytes += size;
        out.push(File { hash: data.as_deref().map(files::hash).unwrap_or(0), path, base: None, data });
    }
    Msg::Files(out)
}

/// The thread that answers about files, in the order it was asked.
fn desk(rx: Receiver<(u64, Ask)>, tx: Sender<Event>, store: Option<Arc<dyn crate::FileStore>>, mods: bool) {
    for (conn, ask) in rx {
        let m = match ask {
            // What these objects and roads need.
            Ask::Bundles(of) => {
                let of: Vec<String> = of.into_iter().take(files::ASK).collect();
                let list = store.as_ref().map(|s| {
                    let own: Vec<String> = of.iter().filter(|p| files::allowed(p)).cloned().collect();
                    files::clean(s.bundles(&own)).into_iter().filter_map(|p| s.hash(&p).map(|h| (p, h))).collect()
                });
                Msg::FileList { of, files: list.unwrap_or_default() }
            }
            Ask::Files(paths) => some_files(store.as_ref(), mods, paths),
            Ask::Mod(of) => {
                let files = store.as_ref().filter(|_| mods && files::of_mod(&of)).map(|s| s.mod_files(&of)).unwrap_or_default();
                Msg::ModFiles { of, files }
            }
        };
        if tx.send(Event::Answer { conn, bulk: bulky(&m), bytes: Arc::new(wire::encode(&m)) }).is_err() {
            return;
        }
    }
}

enum Event {
    /// What was asked about files.
    Answer { conn: u64, bulk: bool, bytes: Arc<Vec<u8>> },
    Joined { conn: u64, name: String, fresh: bool, stream: TcpStream, lanes: Arc<Lanes> },
    Got { conn: u64, msg: Msg },
    Left { conn: u64 },
}

fn accept_loop(listener: TcpListener, tx: Sender<Event>, gate: Arc<Gate>, open: Arc<AtomicUsize>, stop: Arc<AtomicBool>) {
    let mut next = 1u64;
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, from)) => {
                // (over the caps: closed at once, no thread for it)
                if gate.handshaking.load(Ordering::Relaxed) >= MAX_HANDSHAKES || open.load(Ordering::Relaxed) >= gate.max_open {
                    log::debug!("multiplayer: {from}: too many connections, closed");
                    let _ = stream.shutdown(Shutdown::Both);
                    continue;
                }
                open.fetch_add(1, Ordering::Relaxed);
                gate.handshaking.fetch_add(1, Ordering::Relaxed);
                let (t, g, o, conn) = (tx.clone(), gate.clone(), open.clone(), next);
                next += 1;
                let spawned = std::thread::Builder::new().name("collab peer".into()).spawn(move || {
                    if let Err(e) = serve(stream, conn, &t, &g) {
                        log::info!("multiplayer: {from}: {e}");
                    }
                    let _ = t.send(Event::Left { conn });
                    o.fetch_sub(1, Ordering::Relaxed);
                });
                if spawned.is_err() {
                    open.fetch_sub(1, Ordering::Relaxed);
                    gate.handshaking.fetch_sub(1, Ordering::Relaxed);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                log::warn!("multiplayer: {e}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// A stream read until a deadline as a whole (a peer sending a byte now and then does not
/// keep its handshake open).
struct Deadline<'a> {
    s: &'a TcpStream,
    until: Instant,
}

impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "handshake took too long"));
        }
        self.s.set_read_timeout(Some(left))?;
        (&mut &*self.s).read(buf)
    }
}

/// One peer's connection: the handshake, then its messages to the hub.
fn serve(stream: TcpStream, conn: u64, tx: &Sender<Event>, gate: &Gate) -> io::Result<()> {
    let shake = handshake(&stream, gate);
    gate.handshaking.fetch_sub(1, Ordering::Relaxed);
    let (name, fresh) = shake?;
    stream.set_read_timeout(Some(SILENCE))?;
    let lanes = Arc::new(Lanes::default());
    if tx.send(Event::Joined { conn, name, fresh, stream: stream.try_clone()?, lanes: lanes.clone() }).is_err() {
        return Ok(());
    }
    let mut r = BufReader::new(stream.try_clone()?);
    let mut slices = wire::Slices::default();
    loop {
        let msg = match wire::read_any(&mut r, MAX_FROM_PEER, &mut slices)? {
            Came::Msg(Msg::Took(n)) => { lanes.took(n); continue }
            Came::Msg(m) => m,
            Came::Slice(n, m) => { lanes.came(n); let Some(m) = m else { continue }; m }
        };
        if tx.send(Event::Got { conn, msg }).is_err() {
            return Ok(());
        }
    }
}

/// The challenge and the hello: the peer's name and whether it wants the map's parts.
fn handshake(stream: &TcpStream, gate: &Gate) -> io::Result<(String, bool)> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    let until = Instant::now() + gate.handshake;
    let nonce = auth::nonce();
    let mut w = stream;
    w.write_all(&wire::encode(&Msg::Challenge { protocol: PROTOCOL, nonce: nonce.clone(), salt: gate.salt.clone(), work: gate.work }))?;
    let refuse = |why: Refusal| {
        let _ = (&mut &*stream).write_all(&wire::encode(&Msg::Refused(why.clone())));
        io::Error::other(format!("turned away: {why:?}"))
    };
    // (read unbuffered: nothing past the hello is taken from the stream)
    match wire::read(&mut Deadline { s: stream, until }, 0)? {
        Msg::Hello { protocol, .. } if protocol != PROTOCOL => Err(refuse(Refusal::Protocol(PROTOCOL))),
        Msg::Hello { name, proof, fresh, .. } => {
            // (a wrong answer ends the connection: the next guess needs a new one, and waits)
            if !gate.check(&nonce, &proof) {
                return Err(refuse(Refusal::Password));
            }
            let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
            if name.is_empty() || name.chars().count() > MAX_NAME {
                return Err(refuse(Refusal::Name));
            }
            Ok((name, fresh))
        }
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "no hello")),
    }
}

struct Member {
    peer: Peer,
    out: Arc<Lanes>,
    stream: TcpStream,
    /// The parts it has as they are now, worked on since it came: what changes of them is told.
    knows: HashSet<Part>,
    /// Versions of the map it is sending.
    pieces: files::Pieces,
}

struct Hub {
    cfg: HostConfig,
    ask: Sender<(u64, Ask)>,
    ask_versions: Sender<(u64, AskVersions)>,
    parts: BTreeMap<Part, (u64, Option<Vec<u8>>)>,
    /// The last version given out (every new state gets the next).
    clock: u64,
    members: HashMap<u64, Member>,
    next_peer: u32,
    /// The bytes the parts come to, and the most they may.
    held: u64,
    max_bytes: u64,
    max_parts: usize,
    /// The bytes of files taken from the others.
    files_in: u64,
    /// Who was asked for each thing of a mod the host lacks.
    lent: HashMap<String, u64>,
    /// Where tiles may lie (x from, x to, y from, y to: both ends included).
    tiles: (i32, i32, i32, i32),
    /// The GPS tracks put up, and by whom.
    tracks: BTreeMap<u64, (u32, Vec<u8>)>,
    /// The colour each name had.
    colors: HashMap<String, [u8; 3]>,
}

impl Hub {
    fn new(cfg: HostConfig, states: Vec<State>, ask: Sender<(u64, Ask)>, ask_versions: Sender<(u64, AskVersions)>) -> Hub {
        let parts: BTreeMap<Part, (u64, Option<Vec<u8>>)> = states.into_iter().map(|s| (s.part, (1, s.data))).collect();
        let held = parts.values().map(|p| size(&p.1)).sum::<u64>();
        let keys = parts.keys().filter_map(|p| match p {
            Part::Tile(x, y) => Some((*x, *y)),
            _ => None,
        });
        let (mut x0, mut x1, mut y0, mut y1) = (0, 0, 0, 0);
        for (i, (x, y)) in keys.enumerate() {
            if i == 0 {
                (x0, x1, y0, y1) = (x, x, y, y);
            }
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        let m = cfg.margin.max(0);
        let tiles = (x0.saturating_sub(m), x1.saturating_add(m), y0.saturating_sub(m), y1.saturating_add(m));
        let (max_bytes, max_parts) = (held + cfg.room_bytes, parts.len() + cfg.room_parts);
        Hub { cfg, ask, ask_versions, parts, clock: 1, members: HashMap::new(), next_peer: 1, held, max_bytes, max_parts, files_in: 0, lent: HashMap::new(), tiles, tracks: BTreeMap::new(), colors: HashMap::new() }
    }

    fn run(mut self, rx: Receiver<Event>, stop: Arc<AtomicBool>) {
        while !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(e) => self.handle(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        for m in self.members.values() {
            m.out.close();
            let _ = m.stream.shutdown(Shutdown::Both);
        }
    }

    fn handle(&mut self, e: Event) {
        match e {
            Event::Joined { conn, name, fresh, stream, lanes } => self.join(conn, name, fresh, stream, lanes),
            Event::Left { conn } => {
                if let Some(m) = self.members.get(&conn) {
                    log::info!("multiplayer: {} left", m.peer.name);
                    self.drop_member(conn);
                }
            }
            Event::Got { conn, msg } => self.got(conn, msg),
            Event::Answer { conn, bulk, bytes } => self.put(conn, Out::Bytes(bytes), bulk),
        }
    }

    fn join(&mut self, conn: u64, name: String, fresh: bool, stream: TcpStream, out: Arc<Lanes>) {
        if self.members.len() >= self.cfg.max_peers {
            let mut s = &stream;
            let _ = s.write_all(&wire::encode(&Msg::Refused(Refusal::Full)));
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
        let id = self.next_peer;
        self.next_peer += 1;
        let peer = Peer { id, color: self.color(&name), name };
        let Ok(w) = stream.try_clone() else { return };
        let l = out.clone();
        let _ = std::thread::Builder::new().name("collab write".into()).spawn(move || l.write(w, PING_EVERY, |_| {}));
        let states = self.parts.iter().map(|(&part, (version, data))| State { part, version: *version, data: if fresh { data.clone() } else { None } }).collect();
        let ids = self.grant_ids();
        let mut peers: Vec<Peer> = self.members.values().map(|m| m.peer.clone()).collect();
        peers.push(peer.clone());
        peers.sort_by_key(|p| p.id);
        let welcome = Msg::Welcome { you: peer.clone(), map: self.cfg.map.clone(), ids, peers, states };
        log::info!("multiplayer: {} joined", peer.name);
        self.members.insert(conn, Member { peer, out, stream, knows: HashSet::new(), pieces: Default::default() });
        // (a whole map to pack: by the thread that writes it)
        self.put(conn, Out::Msg(Box::new(welcome)), false);
        for (key, (by, data)) in self.tracks.clone() {
            self.put(conn, Out::Msg(Box::new(Msg::Track { key, by, data: Some(data) })), false);
        }
        self.send_peers();
    }

    fn got(&mut self, conn: u64, msg: Msg) {
        let Some(author) = self.members.get(&conn).map(|m| m.peer.id) else { return };
        match msg {
            Msg::Edit { seq, base, states } => self.edit(conn, author, seq, base, states),
            Msg::Presence(mut presence) => {
                presence.selected.truncate(MAX_SELECTED);
                presence.tool = presence.tool.chars().filter(|c| !c.is_control()).take(MAX_TOOL).collect();
                // (only the last word of each waits on a slow line)
                let bytes = Arc::new(wire::encode(&Msg::Seen { peer: author, presence }));
                for (_, m) in self.members.iter().filter(|(c, _)| **c != conn) { m.out.seen(author, bytes.clone()) }
            }
            Msg::Say(text) => {
                let text: String = text.chars().filter(|c| !c.is_control()).take(MAX_SAY).collect();
                if !text.trim().is_empty() {
                    self.broadcast(&Msg::Said { peer: author, text }, None);
                }
            }
            Msg::NeedIds => {
                let (a, b) = self.grant_ids();
                self.send(conn, &Msg::Ids(a, b));
            }
            Msg::WantBundles(of) => self.ask(conn, Ask::Bundles(of)),
            Msg::HasMods(of) => self.has_mods(conn, of),
            Msg::WantMod(of) => self.ask(conn, Ask::Mod(of)),
            Msg::WantFiles(paths) => self.ask(conn, Ask::Files(paths)),
            Msg::Files(f) => self.files(conn, f),
            Msg::WantVersions(have) => {
                let _ = self.ask_versions.send((conn, AskVersions::Give(have)));
            }
            Msg::Versions { n, of, data } => {
                let Some(m) = self.members.get_mut(&conn) else { return };
                match m.pieces.add(n, of, data.unwrap_or_default()) {
                    Ok(Some(all)) => {
                        let from = m.peer.name.clone();
                        let _ = self.ask_versions.send((conn, AskVersions::Take(all, from)));
                    }
                    Ok(None) => {}
                    Err(_) => self.drop_member(conn),
                }
            }
            Msg::Track { key, data, .. } => {
                let fits = match &data {
                    Some(d) => d.len() <= LARGEST_TRACK && self.tracks.len() < MAX_TRACKS && self.tracks.insert(key, (author, d.clone())).is_none(),
                    None => self.tracks.remove(&key).is_some(),
                };
                if fits { self.broadcast(&Msg::Track { key, by: author, data }, Some(conn)) }
            }
            Msg::Ping => {}
            // (what only a host sends, or a second hello)
            _ => self.drop_member(conn),
        }
    }

    fn ask(&mut self, conn: u64, what: Ask) {
        let _ = self.ask.send((conn, what));
    }

    /// Somebody has these things of mods: those the host lacks are asked of the first who says so.
    fn has_mods(&mut self, conn: u64, of: Vec<String>) {
        let Some(store) = self.cfg.files.clone().filter(|_| self.cfg.mods) else { return };
        let of: Vec<String> = files::once(of).into_iter().filter(|p| files::of_mod(p) && !self.lent.contains_key(&files::key(p)) && !store.has(p)).collect();
        self.lent.extend(of.iter().map(|p| (files::key(p), conn)));
        if !of.is_empty() {
            self.send(conn, &Msg::LackMods(of));
        }
    }

    /// Whether a file may be passed on here.
    fn passes(&self, path: &str) -> bool {
        files::allowed(path) || self.cfg.mods && files::of_mod(path)
    }

    /// Files from an editor, before the edit that uses them. One the host has already in
    /// another form is taken only from who knew that form; else the sender gets the host's.
    fn files(&mut self, conn: u64, list: Vec<File>) {
        let Some(store) = self.cfg.files.clone() else { return };
        let (mut changed, mut back) = (Vec::new(), Vec::new());
        for f in list {
            if !self.passes(&f.path) {
                continue;
            }
            // (a mod's: only where there is none, never over what is installed)
            if files::of_mod(&f.path) && store.has(&f.path) {
                continue;
            }
            let Some(data) = f.data else {
                // (the host's own editor: it wrote where the host reads)
                if let Some(h) = store.hash(&f.path) {
                    changed.push((f.path, h));
                }
                continue;
            };
            let now = store.hash(&f.path);
            let new = files::hash(&data);
            if now == Some(new) {
                continue;
            }
            if now.is_some() && now != f.base {
                back.push(f.path);
                continue;
            }
            self.files_in += data.len() as u64;
            if data.len() > files::LARGEST || self.files_in > self.cfg.files_bytes || !store.write(&f.path, &data) {
                log::warn!("multiplayer: a file was not taken: {}", f.path);
                continue;
            }
            changed.push((f.path, new));
        }
        if !changed.is_empty() {
            store.written();
            self.broadcast(&Msg::FilesChanged(changed), Some(conn));
        }
        if !back.is_empty() {
            self.ask(conn, Ask::Files(back));
        }
    }

    /// Take the edit if every part it changes is still at the version it was changed from, is
    /// one the host keeps (a tile within reach of the map) and what the host holds stays within
    /// its bounds; else none of it.
    fn edit(&mut self, conn: u64, author: u32, seq: u64, base: Vec<(Part, u64)>, states: Vec<State>) {
        let base: HashMap<Part, u64> = base.into_iter().collect();
        // (a part twice: the last one counts)
        let mut by_part: BTreeMap<Part, Option<Vec<u8>>> = BTreeMap::new();
        for s in states {
            by_part.insert(s.part, s.data);
        }
        let now = |p: &Part| self.parts.get(p).map(|v| v.0).unwrap_or(0);
        // (what changed put onto what it was changed from, when that is what is here)
        let mut broken = false;
        for (part, data) in &mut by_part {
            let Some(from) = data.as_deref().and_then(delta::of) else { continue };
            let whole = self.parts.get(part).filter(|p| p.0 == from).and_then(|p| delta::put(p.1.as_deref()?, data.as_deref()?, MAX_FROM_PEER as usize));
            broken |= whole.is_none();
            if whole.is_some() { *data = whole }
        }
        let why = if by_part.len() > MAX_EDIT_PARTS {
            Some(Why::TooMuch)
        } else if by_part.keys().any(|p| !self.keeps(p)) {
            Some(Why::NotThere)
        } else if broken || by_part.keys().any(|p| base.get(p) != Some(&now(p))) {
            Some(Why::Stale)
        } else {
            let gone: u64 = by_part.keys().map(|p| self.parts.get(p).map(|v| size(&v.1)).unwrap_or(0)).sum();
            let came: u64 = by_part.values().map(size).sum();
            let new_parts = by_part.keys().filter(|p| !self.parts.contains_key(p)).count();
            (self.held - gone + came > self.max_bytes || self.parts.len() + new_parts > self.max_parts).then_some(Why::TooMuch)
        };
        if let Some(why) = why {
            log::info!("multiplayer: an edit turned down: {why:?}");
            // (every part the edit changed, as it is now: the sender puts back all of them, the
            // ones that were fine too, since none of the edit was taken)
            let states: Vec<State> = by_part.keys().map(|&part| State { part, version: now(&part), data: self.parts.get(&part).and_then(|p| p.1.clone()) }).collect();
            self.now_knows(conn, &states);
            self.send(conn, &Msg::Rejected { seq, why, states });
            return;
        }
        let mut taken = Vec::with_capacity(by_part.len());
        let mut changes = Vec::with_capacity(by_part.len());
        for (part, data) in by_part {
            self.clock += 1;
            self.held += size(&data);
            let old = self.parts.insert(part, (self.clock, data.clone()));
            self.held -= old.as_ref().map(|o| size(&o.1)).unwrap_or(0);
            // (made when somebody has the one before)
            let told = self.members.iter().any(|(c, m)| *c != conn && m.knows.contains(&part));
            changes.push(old.filter(|_| told).and_then(|(v, was)| delta::make(was.as_deref()?, v, data.as_deref()?)));
            taken.push(State { part, version: self.clock, data });
        }
        // (the author has the bytes: only the new versions go back)
        let versions = taken.iter().map(|s| State { part: s.part, version: s.version, data: None }).collect();
        self.now_knows(conn, &taken);
        self.send(conn, &Msg::Applied { author, seq: Some(seq), states: versions });
        // (each of the others gets what changed of the parts it has, and the rest whole)
        let mut packed: HashMap<Vec<bool>, Arc<Vec<u8>>> = HashMap::new();
        for c in self.members.keys().copied().filter(|c| *c != conn).collect::<Vec<_>>() {
            let Some(m) = self.members.get(&c) else { continue };
            let has: Vec<bool> = taken.iter().zip(&changes).map(|(s, d)| d.is_some() && m.knows.contains(&s.part)).collect();
            let bytes = packed.entry(has).or_insert_with_key(|has| {
                let states = taken.iter().zip(&changes).zip(has).map(|((s, d), has)| State { part: s.part, version: s.version, data: if *has { d.clone() } else { s.data.clone() } }).collect();
                Arc::new(wire::encode(&Msg::Applied { author, seq: None, states }))
            }).clone();
            self.now_knows(c, &taken);
            self.send_bytes(c, bytes);
        }
    }

    /// It has these parts now.
    fn now_knows(&mut self, conn: u64, states: &[State]) {
        let Some(m) = self.members.get_mut(&conn) else { return };
        for s in states {
            if s.data.is_some() { m.knows.insert(s.part); } else { m.knows.remove(&s.part); }
        }
    }

    /// The colour of somebody who comes: the one they had, else the first nobody here has.
    fn color(&mut self, name: &str) -> [u8; 3] {
        let used = |c: &[u8; 3]| self.members.values().filter(|m| m.peer.color == *c).count();
        let had = self.colors.get(name).filter(|c| used(c) == 0).copied();
        let others: HashSet<[u8; 3]> = self.colors.values().copied().collect();
        let c = had.unwrap_or_else(|| *COLORS.iter().min_by_key(|c| (used(c), others.contains(*c))).expect("some colours"));
        self.colors.insert(name.to_string(), c);
        c
    }

    /// Whether the host keeps this part: a tile within reach of the map, or one of the parts
    /// it started with.
    fn keeps(&self, p: &Part) -> bool {
        match *p {
            Part::Tile(x, y) => (self.tiles.0..=self.tiles.1).contains(&x) && (self.tiles.2..=self.tiles.3).contains(&y),
            _ => self.parts.contains_key(p),
        }
    }

    fn grant_ids(&mut self) -> (i64, i64) {
        let from = self.cfg.next_id.max(1);
        self.cfg.next_id = from + ID_BLOCK;
        (from, from + ID_BLOCK)
    }

    fn send_peers(&mut self) {
        let mut peers: Vec<Peer> = self.members.values().map(|m| m.peer.clone()).collect();
        peers.sort_by_key(|p| p.id);
        self.broadcast(&Msg::Peers(peers), None);
    }

    fn send(&mut self, conn: u64, m: &Msg) {
        self.send_bytes(conn, Arc::new(wire::encode(m)));
    }

    fn send_bytes(&mut self, conn: u64, bytes: Arc<Vec<u8>>) {
        self.put(conn, Out::Bytes(bytes), false);
    }

    fn put(&mut self, conn: u64, o: Out, bulk: bool) {
        let Some(member) = self.members.get(&conn) else { return };
        if !(if bulk { member.out.send_bulk(o, QUEUE) } else { member.out.send(o, QUEUE) }) {
            log::warn!("multiplayer: {} cannot keep up, let go", member.peer.name);
            self.drop_member(conn);
        }
    }

    fn broadcast(&mut self, m: &Msg, except: Option<u64>) {
        let bytes = Arc::new(wire::encode(m));
        let conns: Vec<u64> = self.members.keys().copied().filter(|c| Some(*c) != except).collect();
        for c in conns {
            self.send_bytes(c, bytes.clone());
        }
    }

    fn drop_member(&mut self, conn: u64) {
        if let Some(m) = self.members.remove(&conn) {
            m.out.close();
            let _ = m.stream.shutdown(Shutdown::Both);
            self.send_peers();
            // (what they were bringing is asked of the others)
            if let Some(store) = self.cfg.files.clone() {
                let of: Vec<String> = self.lent.extract_if(|_, c| *c == conn).map(|(k, _)| k).filter(|k| !store.has(k)).collect();
                if !of.is_empty() {
                    self.broadcast(&Msg::LackMods(of), None);
                }
            }
        }
    }
}

fn size(d: &Option<Vec<u8>>) -> u64 {
    d.as_ref().map(|d| d.len() as u64).unwrap_or(0)
}
