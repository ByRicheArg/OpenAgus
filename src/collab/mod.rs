//! Editing one map together (File > Multiplayer): this editor hosts the map open now, or
//! joins one somebody else hosts, on the LAN or through a Cloudflare quick tunnel (openOMSI's
//! own, `omsi_net::tunnel`). The connection is `openmapper-collab`'s; this puts the map's
//! parts in and out of it (`sync`, `codec`) and keeps the session going each frame.
//!
//! The tiles, the global settings and the groups are shared. The timetable, the traffic and
//! the descriptions stay the host's in this version (a guest's change of them is put back),
//! and the host is the one who saves the map.

pub mod apart;
pub mod again;
pub mod codec;
pub(crate) mod merge;
pub mod presence;
pub mod share;
pub(crate) mod recovery;
pub mod sync;
pub mod tracks;
#[cfg(test)]
mod apart_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod together;
#[cfg(test)]
mod weight;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use openmapper_collab::gateway::{self, Gateway};
use openmapper_collab::{Client, Event, Host, HostConfig, JoinError, MapInfo, Msg, Part, Peer, Presence, Refusal, Welcome, Why, DEFAULT_PORT};

use crate::doc::{next_rev, Document};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::install::Roots;
use sync::{Note, Sync};

/// The shortest password a host on the internet takes.
pub const MIN_PASSWORD: usize = 8;
/// People in one session, the host's own editor counted.
const MAX_PEERS: usize = 16;
/// Chat lines kept.
const CHAT: usize = 200;
/// The most of the others' work held while an edit of this editor's is open: messages, and
/// the bytes of their parts.
const MAX_HELD: usize = 4096;
const MAX_HELD_BYTES: u64 = 512 << 20;
/// How long the files of a junction are waited for before it is made again: who has them gives them
/// when they join.
const LOST: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 2 } else { 20 });

pub struct Collab {
    pub open: bool,
    pub name: String,
    pub address: String,
    pub password: String,
    pub port: u16,
    /// Others on this network may join (the host listens on every address, not the loopback).
    pub lan: bool,
    /// What somebody lacks of the mods the map uses is passed on and taken.
    pub mods: bool,
    /// Others anywhere may join through a Cloudflare quick tunnel.
    pub internet: bool,
    /// Hosting without a password was chosen and confirmed (never with `internet`; typing a
    /// password undoes it).
    pub no_password: bool,
    /// The window asks whether to host without a password.
    pub asking_no_password: bool,
    pub error: Option<String>,
    pub say: String,
    phase: Phase,
    /// A map joined, for the app to open (`take_joined`).
    joined: Option<Document>,
    /// Its groups, put in once it is open (opening reads them from its folder): the session
    /// waits until then.
    joined_groups: Option<Vec<crate::mapgroups::MapGroup>>,
    /// How far joining, or reading a file in, has come.
    pub step: apart::Steps,
    /// What waits for the map to be saved.
    jobs: std::collections::VecDeque<apart::Job>,
    /// Answers told once all of the map's is with the server.
    told: Vec<(Instant, std::sync::mpsc::Sender<Result<(), String>>, Result<(), String>)>,
    keeping: apart::Keeping,
    writing: Option<apart::Writing>,
    shared: std::cell::RefCell<(PathBuf, bool, Instant)>,
    /// Nobody is at the mouse or the keys now (the app says it): time for what takes a moment.
    pub quiet: bool,
    /// What the view looks at, and from how far (the app says it).
    pub view: Option<[f64; 4]>,
    /// Files of the map were written and read in again: the app's watch of the folder is told.
    wrote: bool,
    /// The connection broke: coming back by itself.
    pub again: Option<again::Again>,
    /// The person whose view is followed here, and one to go and look at.
    pub follow: Option<u32>,
    pub look_at: Option<u32>,
}

impl Default for Collab {
    fn default() -> Collab {
        let name = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
        Collab { open: false, name: name.chars().take(32).collect(), address: String::new(), password: String::new(), port: DEFAULT_PORT, lan: true, mods: true, internet: false, no_password: false, asking_no_password: false, error: None, say: String::new(), phase: Phase::Off, joined: None, joined_groups: None, step: Arc::new(Mutex::new(apart::Step::Start)), jobs: Default::default(), told: Vec::new(), keeping: Default::default(), writing: None, shared: std::cell::RefCell::new((PathBuf::new(), false, Instant::now())), quiet: true, view: None, wrote: false, again: None, follow: None, look_at: None }
    }
}

enum Phase {
    Off,
    /// (and the bytes that came so far)
    Joining(Receiver<Result<Box<apart::Joined>, String>>, Arc<AtomicU64>),
    /// A map read from a file somebody gave.
    Reading(Receiver<Result<Box<Document>, String>>),
    Live(Box<Live>),
}

pub struct Live {
    client: Client,
    sync: Sync,
    pub you: Peer,
    pub peers: Vec<Peer>,
    pub map: MapInfo,
    /// Where each of the others works, and when it was heard.
    pub seen: HashMap<u32, (Presence, Instant)>,
    pub chat: Vec<(u32, String)>,
    /// What each said last, and when.
    pub said: HashMap<u32, (String, Instant)>,
    tracks: tracks::Tracks,
    /// Since when junctions of the map have been without their files.
    lost: Option<Instant>,
    /// What of this editor's presence was sent last.
    presence: presence::Sender,
    /// What came from the host while an edit was held open, to put in once it is closed,
    /// and the bytes of the parts it carries.
    held: std::collections::VecDeque<Msg>,
    held_bytes: u64,
    pub hosting: Option<Hosting>,
    /// The files the map names, passed round (None: no content folder to keep them in).
    pub share: Option<share::Share>,
    /// The folder of the map the session is about (another map opened ends it).
    dir: PathBuf,
    /// Everybody here has a copy of the map of their own, kept at the end too.
    linked: bool,
    /// What the host's threads ask of this editor.
    asked: Option<Receiver<apart::Request>>,
}

impl Live {
    pub fn linked(&self) -> bool {
        self.linked
    }
}

pub struct Hosting {
    _host: Host,
    _gateway: Option<Gateway>,
    /// The addresses on this network to give out, and what each is (read once).
    pub addrs: Vec<(String, &'static str)>,
    pub tunnel: Arc<Mutex<TunnelState>>,
}

pub enum TunnelState {
    Off,
    /// cloudflared starting (fetched first when it is not there).
    Starting,
    Up(omsi_net::tunnel::Tunnel),
    Failed,
}

impl TunnelState {
    pub fn url(&self) -> Option<String> {
        match self {
            TunnelState::Up(t) => t.url.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            _ => None,
        }
    }
}

impl Collab {
    pub fn live(&self) -> Option<&Live> {
        match &self.phase {
            Phase::Live(l) => Some(l),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn live_mut(&mut self) -> Option<&mut Live> {
        match &mut self.phase {
            Phase::Live(l) => Some(l),
            _ => None,
        }
    }

    pub fn joining(&self) -> bool {
        matches!(self.phase, Phase::Joining(..) | Phase::Reading(_))
    }

    /// Something of a session goes on, or is to.
    pub fn busy(&self) -> bool {
        !matches!(self.phase, Phase::Off) || self.again.is_some() || !self.jobs.is_empty()
    }

    /// The bytes of the map that came so far while joining.
    pub fn got(&self) -> u64 {
        match &self.phase {
            Phase::Joining(_, n) => n.load(Ordering::Relaxed),
            _ => 0,
        }
    }

    /// Whether the session wrote this file a moment ago (the folders' watcher sees it too, and
    /// it is read already).
    pub fn just_came(&self, p: &std::path::Path) -> bool {
        self.live().and_then(|l| l.share.as_ref()).is_some_and(|s| s.just_came(p))
    }

    /// In a session somebody else hosts (the host saves the map, not this editor).
    pub fn is_guest(&self) -> bool {
        self.live().map(|l| l.hosting.is_none()).unwrap_or(false)
    }

    /// A guest whose map is the host's alone: there is nothing here to save it to.
    pub fn only_looks(&self) -> bool {
        self.live().is_some_and(|l| l.hosting.is_none() && !l.linked)
    }

    /// In a session of a map each has a copy of.
    pub fn is_linked(&self) -> bool {
        self.live().is_some_and(|l| l.linked)
    }

    /// Waiting for the last version before leaving.
    pub fn is_leaving(&self) -> bool {
        self.keeping.leaving.is_some()
    }

    pub fn settled(&self) -> bool {
        self.live().map(|l| l.sync.settled()).unwrap_or(true)
    }

    /// Host the map open in the editor.
    pub fn host(&mut self, ed: &mut Editor, roots: Option<&Roots>) {
        self.error = None;
        let Some(doc) = ed.doc.as_mut() else { return };
        if self.internet && self.password.chars().count() < MIN_PASSWORD {
            self.error = Some(format!("{} {MIN_PASSWORD}", tr("A host on the internet needs a password of at least", "Хосту в интернете нужен пароль не короче")));
            return;
        }
        // (no password only when chosen and confirmed, and never on the internet)
        let open = self.password.is_empty() && self.no_password && !self.internet;
        if self.password.is_empty() && !open {
            self.error = Some(tr("Type a password, or choose explicitly to host without one", "Введите пароль или явно выберите открыть без пароля").into());
            return;
        }
        ed.history.commit();
        let _ = ed.history.take_changed(doc);
        ed.history.keep_before = true;
        let ip: std::net::IpAddr = if self.lan { std::net::Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv4Addr::LOCALHOST.into() };
        let folder = doc.dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        // (a map in a folder of its own: who joins gets a copy, and can go on with it alone)
        let share = roots.and_then(|_| crate::vcs::Repo::of(&doc.dir).share_or_new().map_err(|e| log::warn!("multiplayer: no copies can be kept: {e:#}")).ok()).map(|s| s.id).unwrap_or_default();
        let (linked, (ask, asked)) = (!share.is_empty(), mpsc::channel());
        let versions = linked.then(|| Arc::new(apart::Desk(Mutex::new(ask), doc.dir.clone())) as Arc<dyn openmapper_collab::VersionStore>);
        let map = MapInfo { folder, name: doc.global.friendly_name.clone(), geo: geo_text(&doc.dir), share, mods: self.mods };
        let cfg = HostConfig { bind: (ip, self.port).into(), password: self.password.clone(), open, map, next_id: doc.global.next_id_code.max(doc.highest_id() + 1), max_peers: MAX_PEERS, files: roots.map(share::store), mods: self.mods, versions, ..Default::default() };
        let host = match Host::start(cfg, sync::all_states(doc)) {
            Ok(h) => h,
            Err(e) => {
                self.error = Some(format!("{} {}: {e}", tr("Could not listen on port", "Не удалось открыть порт"), self.port));
                return;
            }
        };
        let port = host.addr().port();
        let (client, w) = match Client::connect(&format!("127.0.0.1:{port}"), &self.name, &self.password, false) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(join_error(&e));
                return;
            }
        };
        let tunnel = Arc::new(Mutex::new(TunnelState::Off));
        let mut gw = None;
        if self.internet {
            match Gateway::start(host.addr()) {
                Ok(g) => {
                    *tunnel.lock().unwrap_or_else(|e| e.into_inner()) = TunnelState::Starting;
                    let (t, gw_port) = (tunnel.clone(), g.addr().port());
                    // (cloudflared may have to be fetched first: off the window's thread)
                    std::thread::spawn(move || {
                        let state = match omsi_net::tunnel::Tunnel::start(gw_port) {
                            Some(tun) => TunnelState::Up(tun),
                            None => TunnelState::Failed,
                        };
                        *t.lock().unwrap_or_else(|e| e.into_inner()) = state;
                    });
                    gw = Some(g);
                }
                Err(e) => self.error = Some(format!("{}: {e}", tr("The way in for the tunnel could not be opened", "Не удалось открыть вход для туннеля"))),
            }
        }
        let sync = Sync::new(&w.states, w.ids, true, doc);
        let addrs = if self.lan { omsi_net::addrs::joinable_addresses().iter().map(|a| (format!("{}:{port}", a.ip), a.label())).collect() } else { Vec::new() };
        let hosting = Hosting { _host: host, _gateway: gw, addrs, tunnel };
        self.phase = Phase::Live(Box::new(Live { client, sync, you: w.you, peers: w.peers, map: w.map, seen: HashMap::new(), chat: Vec::new(), said: HashMap::new(), tracks: Default::default(), lost: None, presence: Default::default(), held: Default::default(), held_bytes: 0, hosting: Some(hosting), share: roots.map(|r| share::Share::start(r.clone(), true, self.mods)), dir: doc.dir.clone(), linked, asked: Some(asked) }));
        self.keeping = Default::default();
        ed.toast(tr("Hosting this map: others can join it now", "Карта открыта для совместной правки"));
    }

    /// Join the host at the address typed (a LAN `host:port` or a tunnel's `https://…`).
    pub fn join(&mut self, roots: Option<&Roots>) {
        self.error = None;
        let (address, name, password) = (self.address.trim().to_string(), self.name.clone(), self.password.clone());
        let (tx, rx) = mpsc::channel();
        let got = Arc::new(AtomicU64::new(0));
        let count = got.clone();
        let (mods, roots) = (self.mods, roots.cloned());
        let step: apart::Steps = Arc::new(Mutex::new(apart::Step::Start));
        self.step = step.clone();
        std::thread::spawn(move || {
            let r = (|| {
                let target = match gateway::tunnel_url(&address) {
                    // (openOMSI's forwarding: a local port whose connections go through the tunnel)
                    Some(url) => omsi_net::ws::tcp_forward(&url).map_err(|e| e.to_string())?.to_string(),
                    None if address.contains(':') => address,
                    None => format!("{address}:{DEFAULT_PORT}"),
                };
                apart::Who { target, name, password, mods, roots, step, got: count }.join().map(Box::new)
            })();
            let _ = tx.send(r);
        });
        self.phase = Phase::Joining(rx, got);
    }

    pub fn cancel_join(&mut self) {
        self.again = None;
        if self.joining() {
            self.phase = Phase::Off;
        }
    }

    /// End the session, with what was done kept first where each has a copy of the map.
    pub fn leave(&mut self, ed: &mut Editor) {
        if self.is_linked() && self.is_guest() && self.keeping.leaving.is_none() {
            self.keeping.leaving = Some(Instant::now());
            return;
        }
        self.end(ed);
    }

    /// End the session (hosting stops with it). The next IDCode handed out is past every one
    /// the map has: the others' blocks may lie above this editor's.
    fn end(&mut self, ed: &mut Editor) {
        let linked = self.live().filter(|l| l.linked).map(|l| l.you.id as i64);
        if let (Phase::Live(_), Some(doc)) = (&self.phase, ed.doc.as_mut()) {
            let top = doc.tiles.values().flat_map(|t| t.tile.objects.iter().map(|o| o.id).chain(t.tile.splines.iter().map(|s| s.id))).max().unwrap_or(0);
            doc.global.next_id_code = doc.global.next_id_code.max(top + 1);
            doc.global_dirty = true;
            if let Some(who) = linked {
                doc.global.next_id_code = top + 1;
                apart::number_apart(doc, who);
                self.jobs.push_back(apart::Job::Own);
            }
        }
        self.keeping = Default::default();
        ed.history.keep_before = false;
        Document::no_own_ids();
        (self.follow, self.look_at) = (None, None);
        self.phase = Phase::Off;
        self.joined = None;
        self.joined_groups = None;
    }

    /// A map joined, for the app to open (then `joined_open`).
    pub fn take_joined(&mut self) -> Option<Document> {
        self.joined.take()
    }

    /// After the app opened the joined map (opening reads the groups from its folder).
    pub fn joined_open(&mut self, ed: &mut Editor) {
        if let (Some(groups), Some(doc)) = (self.joined_groups.take(), ed.doc.as_mut()) {
            doc.groups = groups;
            if let Phase::Live(l) = &mut self.phase {
                l.dir = doc.dir.clone();
            }
        }
    }

    /// All the files the map names asked about and compared anew.
    pub fn files_again(&mut self, roots: &Roots) {
        let mods = self.mods;
        if let Phase::Live(l) = &mut self.phase { l.share = Some(share::Share::start(roots.clone(), l.hosting.is_some(), mods)) }
    }

    /// Files that came from the others, for the app to read.
    pub fn take_files(&mut self) -> Vec<(PathBuf, bool)> {
        match &mut self.phase {
            Phase::Live(l) => l.share.as_mut().map(|s| s.take_came()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn say(&mut self) {
        let text = std::mem::take(&mut self.say);
        if let (Phase::Live(l), false) = (&self.phase, text.trim().is_empty()) {
            l.client.send(Msg::Say(text));
        }
    }

    /// Each frame: what came in, what was changed here, what goes out.
    pub fn tick(&mut self, ed: &mut Editor, roots: Option<&Roots>) {
        self.apart_tick(ed);
        if let Phase::Reading(rx) = &self.phase {
            match rx.try_recv() {
                Ok(Ok(doc)) => {
                    self.joined = Some(*doc);
                    self.phase = Phase::Off;
                    ed.toast(tr("The map is here, with what each did", "The map is here, with what each did"));
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.phase = Phase::Off;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.phase = Phase::Off,
            }
            return;
        }
        if let Phase::Joining(rx, _) = &self.phase {
            match rx.try_recv() {
                Ok(Ok(j)) => {
                    if self.again.take().is_some() { ed.toast(tr("Back in the session", "Back in the session")) }
                    self.joined_now(j.client, j.welcome, j.copy, roots)
                }
                Ok(Err(e)) => {
                    self.phase = Phase::Off;
                    if !self.once_more(&e) { self.error = Some(e) }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.phase = Phase::Off,
            }
            return;
        }
        if matches!(self.phase, Phase::Off) { self.come_back(ed, roots) }
        let Phase::Live(l) = &mut self.phase else { return };
        // (the map is opened by the app after joining: until then there is nothing to keep)
        if self.joined_groups.is_some() {
            return;
        }
        ed.history.keep_before = true;
        let Some(doc) = ed.doc.as_mut() else {
            self.phase = Phase::Off;
            Document::no_own_ids();
            return;
        };
        if doc.dir != l.dir {
            // another map was opened
            Document::no_own_ids();
            ed.history.keep_before = false;
            self.phase = Phase::Off;
            ed.toast(tr("Multiplayer ended: another map was opened", "Совместная правка завершена: открыта другая карта"));
            return;
        }
        // (everything that came is read now, whatever the editor is doing: a reader left
        // waiting would fill the host's queue for this editor, and the host would let it go)
        let mut gone = None;
        let mut versions = Vec::new();
        for e in l.client.poll() {
            match e {
                Event::Closed(why) => gone = Some(why),
                Event::Msg(Msg::Peers(p)) => {
                    l.seen.retain(|id, _| p.iter().any(|q| q.id == *id));
                    l.peers = p;
                }
                Event::Msg(Msg::Seen { peer, presence }) => {
                    l.seen.insert(peer, (presence, Instant::now()));
                }
                Event::Msg(Msg::Said { peer, text }) => {
                    l.said.insert(peer, (text.clone(), Instant::now()));
                    l.chat.push((peer, text));
                    if l.chat.len() > CHAT {
                        l.chat.remove(0);
                    }
                }
                Event::Msg(m) if share::Share::takes(&m) => {
                    if let Some(s) = &l.share {
                        s.received(m);
                    }
                }
                Event::Msg(Msg::Track { key, by, data }) => l.tracks.received(key, by, data),
                Event::Msg(Msg::Versions { n, of, data }) => versions.push((n, of, data)),
                Event::Msg(m) => {
                    l.held_bytes += msg_bytes(&m);
                    l.held.push_back(m);
                }
            }
        }
        let overflow = gone.is_none() && (l.held.len() > MAX_HELD || l.held_bytes > MAX_HELD_BYTES);
        if overflow {
            gone = Some("too much came in while an edit was held open".into());
        }
        let mut notes = Vec::new();
        let mut put = false;
        let tiles = doc.tiles.len();
        // A drag, a brush stroke or a road being drawn is one history step, open until it
        // ends: the others' edits wait for it (put in its middle they would end the step while
        // the tool still holds its starting state), and so does sending this editor's.
        let open = ed.history.is_open();
        if !open && gone.is_none() {
            let changed = ed.history.take_changed(doc);
            if !changed.is_empty() {
                notes.extend(l.sync.edited(changed, doc, &mut ed.history));
            }
            while let Some(m) = l.held.pop_front() {
                l.held_bytes -= msg_bytes(&m);
                put |= matches!(m, Msg::Applied { seq: None, .. } | Msg::Rejected { .. });
                notes.extend(l.sync.received(m, doc, &mut ed.history));
                if notes.iter().any(|n| matches!(n, Note::RecoveryFailed(_))) {
                    break;
                }
            }
        }
        if put {
            if doc.tiles.len() != tiles { doc.global_rev = next_rev() }
            keep_selection(ed);
        }
        let Some(doc) = ed.doc.as_mut() else { return };
        if !open && gone.is_none() && !notes.iter().any(|n| matches!(n, Note::RecoveryFailed(_))) {
            l.sync.strays(doc);
            if let Some(g) = l.sync.next_edit(doc) {
                l.client.send_made(move || g.msg());
            }
        }
        if let Some(m) = l.sync.keep_ids(doc) {
            l.client.send(m);
        }
        if let Some(s) = &mut l.share {
            s.tick(doc, &ed.road_styles, &l.client, self.view.map(|v| glam::DVec2::new(v[0], v[1])));
        }
        // (junctions whose files nobody in the session has: made again for their roads, by the host
        // alone, once all that is to come is here)
        if let (Some(s), true, false) = (&l.share, l.hosting.is_some(), open) {
            let lost = l.sync.settled() && s.status.missing.iter().any(|f| crate::editor::is_own_junction(f)) && s.status.left + s.status.asking == 0;
            match l.lost {
                None if lost => l.lost = Some(Instant::now()),
                Some(at) if lost && at.elapsed() > LOST => {
                    l.lost = Some(Instant::now());
                    if let Some(roots) = roots {
                        let n = ed.remake_lost(|f| crate::export::in_content(roots, f).is_some());
                        if n > 0 { ed.toast(tr("{n} junctions had lost their files: made again for their streets", "{n} junctions had lost their files: made again for their streets").replace("{n}", &n.to_string())) }
                    }
                }
                Some(_) if !lost => l.lost = None,
                _ => {}
            }
        }
        if let Some(p) = l.presence.next(Instant::now(), Presence { view: self.view, ..presence::mine(ed) }) {
            l.client.send_presence(p);
        }
        // (somebody silent this long has stopped sending: not drawn)
        l.seen.retain(|_, (_, heard)| heard.elapsed() < presence::SEEN_FOR);
        for n in notes {
            let name = |id: u32| l.peers.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| "?".into());
            match n {
                Note::TurnedDown { tiles, why } => {
                    let what = match why {
                        Why::Stale => tr("Somebody changed this first: your edit was put back", "Кто-то изменил это раньше: ваша правка отменена"),
                        Why::TooMuch => tr("The host takes no more: the edit is too big, or the session holds as much as it may. Your edit was put back", "Хост больше не принимает: правка слишком большая или сессия заполнена. Ваша правка отменена"),
                        Why::NotThere => tr("That lies too far from the map for this session: your edit was put back", "Это слишком далеко от карты для этой сессии: ваша правка отменена"),
                    };
                    ed.error(format!("{what} ({tiles} {})", tr("tiles", "тайлов")));
                }
                Note::Replaced { by, parts } => ed.toast(format!("{} {} ({parts})", name(by), tr("changed what you were editing: it is as they left it", "изменил(а) то, что вы правили: оставлено как у него/неё"))),
                Note::HostOnly => ed.error(tr("The timetable, the traffic and the descriptions are the host's in multiplayer: your change was put back", "Расписание, трафик и описания в совместной правке: у хоста: ваша правка отменена")),
                Note::Unreadable(p) => log::warn!("multiplayer: {p:?} could not be read, left as it was"),
                Note::Recovered(path) => ed.toast(format!("{}: {}", tr("Your conflicting edit was kept", "Ваша конфликтующая правка сохранена"), path.display())),
                Note::RecoveryFailed(error) => {
                    ed.error(format!("{}: {error}", tr("Could not keep your conflicting edit; multiplayer stopped", "Не удалось сохранить конфликтующую правку; совместная правка остановлена")));
                    gone = Some(error);
                }
            }
        }
        if overflow {
            ed.error(tr("Too much of the others' work came in while your edit was held open: multiplayer stopped. The map stays open; it can be saved as a copy.", "Пока ваша правка была открыта, пришло слишком много чужих правок: совместная правка остановлена. Карта остаётся открытой, её можно сохранить как копию."));
        }
        if let Some(why) = gone {
            log::info!("multiplayer: connection closed: {why}");
            let host = l.hosting.is_some();
            // (who has a copy of the map goes on with it, and comes back by itself)
            let back = !host && l.linked && !overflow && self.keeping.leaving.is_none();
            self.end(ed);
            if back {
                self.again = Some(Default::default());
                ed.error(tr("The connection to the host was lost: coming back by itself. You can go on meanwhile, what you do is put together then.", "The connection to the host was lost: coming back by itself. You can go on meanwhile, what you do is put together then."));
            } else if !host && !overflow {
                ed.error(tr("The connection to the host was lost. The map stays open; it can be saved as a copy.", "Связь с хостом потеряна. Карта остаётся открытой, её можно сохранить как копию."));
            }
        }
        for (n, of, data) in versions { self.kept_piece(ed, n, of, data) }
    }

    fn joined_now(&mut self, client: Client, w: Welcome, copy: Option<Document>, roots: Option<&Roots>) {
        let Some(roots) = roots else {
            self.error = Some(tr("No OMSI 2 installation: the map has nowhere to go", "Нет установки OMSI 2: карте некуда сохраниться").into());
            self.phase = Phase::Off;
            return;
        };
        let linked = copy.is_some();
        let mut doc = match copy.map(Ok).unwrap_or_else(|| guest_doc(roots, &w)) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                self.phase = Phase::Off;
                return;
            }
        };
        let groups = w.states.iter().find(|s| s.part == Part::Groups).and_then(|s| s.data.as_deref()).and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let sync = Sync::new(&w.states, w.ids, false, &mut doc);
        if !linked { geo_put(&w.map.geo, &doc.dir) }
        self.keeping = Default::default();
        let dir = doc.dir.clone();
        self.joined = Some(doc);
        self.joined_groups = Some(groups);
        self.phase = Phase::Live(Box::new(Live { client, sync, you: w.you, peers: w.peers, map: w.map, seen: HashMap::new(), chat: Vec::new(), said: HashMap::new(), tracks: Default::default(), lost: None, presence: Default::default(), held: Default::default(), held_bytes: 0, hosting: None, share: Some(share::Share::start(roots.clone(), false, self.mods)), dir, linked, asked: None }));
    }
}

/// Where the map lies on the Earth, for the others to make streets, buildings and heights of the
/// same place, and see the same satellite picture under it (the pictures themselves stay here:
/// theirs are loaded from the same source, for the same tiles).
pub(crate) fn geo_text(dir: &std::path::Path) -> String {
    let g = crate::geo::GeoFile::load(dir);
    let wanted: Vec<String> = g.tiles.iter().filter(|(_, t)| t.imagery.is_some()).map(|(n, _)| n.clone()).collect();
    if g.anchor.is_none() && wanted.is_empty() {
        return String::new();
    }
    serde_json::to_string(&crate::geo::GeoFile { tiles: Default::default(), pictures: Default::default(), wanted, ..g }).unwrap_or_default()
}

pub(crate) fn geo_put(text: &str, dir: &std::path::Path) {
    let Ok(g) = serde_json::from_str::<crate::geo::GeoFile>(text) else { return };
    if let Err(e) = (crate::geo::GeoFile { tiles: Default::default(), pictures: Default::default(), export_imagery: false, ..g }).save(dir) {
        log::warn!("multiplayer: where the map lies could not be kept: {e}");
    }
}

/// The map a host sent, as a document: in its own folder beside the guest's maps
/// (`<folder>_multiplayer`), never over a map of the same name the guest has.
fn guest_doc(roots: &Roots, w: &Welcome) -> Result<Document, String> {
    let global = w.states.iter().find(|s| s.part == Part::Global).and_then(|s| s.data.as_deref()).ok_or_else(|| tr("The host sent no map", "Хост не прислал карту").to_string())?;
    let base: String = w.map.folder.chars().filter(|c| c.is_alphanumeric() || " _-".contains(*c)).take(60).collect::<String>().trim().to_string();
    let base = if base.is_empty() { "Map".to_string() } else { base };
    let maps = roots.content.join("maps");
    let dir = (1..).map(|n| maps.join(if n == 1 { format!("{base}_multiplayer") } else { format!("{base}_multiplayer{n}") })).find(|d| !d.exists()).expect("a free folder");
    let mut doc = placeholder();
    doc.dir = dir.clone();
    doc.global.path = dir.join("global.cfg");
    if !codec::apply_global(&mut doc, global) {
        return Err(tr("The host's map could not be read", "Не удалось прочитать карту хоста").into());
    }
    omsi_map::configure_grid(&doc.global);
    for s in &w.states {
        if let (Part::Tile(x, y), Some(b)) = (s.part, s.data.as_deref()) {
            if !codec::apply_tile(&mut doc, (x, y), Some(b)) {
                log::warn!("multiplayer: tile {x}, {y} could not be read");
            }
        }
    }
    doc.global_dirty = true;
    Ok(doc)
}

/// An empty document to fill.
fn placeholder() -> Document {
    Document {
        global: Default::default(),
        tiles: Default::default(),
        order: Vec::new(),
        dir: PathBuf::new(),
        source: None,
        global_dirty: false,
        fresh: true,
        global_rev: next_rev(),
        timetable: Default::default(),
        traffic: Default::default(),
        descriptions: Default::default(),
        groups: Vec::new(),
        global_extra: Vec::new(),
    }
}

/// What is selected and no longer there (somebody else's edit took it) is let go.
fn keep_selection(ed: &mut Editor) {
    let Some(doc) = ed.doc.as_ref() else { return };
    let there = |s: &crate::doc::Sel| match *s {
        crate::doc::Sel::Object(k, id) => doc.object(k, id).is_some(),
        crate::doc::Sel::Spline(k, id) => doc.spline(k, id).is_some(),
        crate::doc::Sel::Attached(k, id) => doc.attachment(k, id).is_some(),
    };
    ed.also.retain(|s| there(s));
    if ed.selected.as_ref().map(|s| !there(s)).unwrap_or(false) {
        ed.selected = None;
    }
    if ed.hover.as_ref().map(|s| !there(s)).unwrap_or(false) {
        ed.hover = None;
    }
}

pub fn join_error(e: &JoinError) -> String {
    match e {
        JoinError::Io(e) => format!("{}: {e}", tr("No connection", "Нет связи")),
        JoinError::NotAHost => tr("That address is not an Open Agus host", "По этому адресу нет хоста Open Agus").into(),
        JoinError::Refused(Refusal::Password) => tr("Wrong password", "Неверный пароль").into(),
        JoinError::Refused(Refusal::Full) => tr("The session is full", "Сессия заполнена").into(),
        JoinError::Refused(Refusal::Name) => tr("Type a name (up to 32 letters)", "Введите имя (до 32 букв)").into(),
        JoinError::Refused(Refusal::Protocol(v)) => format!("{} ({v})", tr("The host has another version of Open Agus", "У хоста другая версия Open Agus")),
    }
}

/// The bytes of the parts a message carries.
fn msg_bytes(m: &Msg) -> u64 {
    match m {
        Msg::Applied { states, .. } | Msg::Rejected { states, .. } => states.iter().map(|s| s.data.as_ref().map(|d| d.len() as u64).unwrap_or(0)).sum(),
        _ => 0,
    }
}
