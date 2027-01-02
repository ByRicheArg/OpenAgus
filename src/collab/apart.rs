//! One map edited by several, each with a copy of it on their own computer: they go on working
//! alone, and what each did since they last had it alike is put together when one joins the
//! other, and kept on both. Without a connection the same goes in a file.
//!
//! Each copy has the map's history (`crate::vcs`). Who joins gets the host's last version, puts
//! it together with their own (what both changed in two ways is asked about), and sends the
//! result back; the host's editor puts it into the map open there. During the session what one
//! does is the other's at once, as in any, and every few minutes, and when somebody leaves, the
//! host's version is kept as one both had.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openmapper_collab::{files, Client, Event, File, FileStore, Msg, Part, State, VersionStore, Welcome};

use super::{codec, share, sync, Collab, Phase};
use crate::doc::Document;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::install::Roots;
use crate::mapgroups::MapGroup;
use crate::vcs::{bundle, merge, Files, Repo};

/// How long the other side may take over an answer: a big map saved and packed.
const PATIENCE: Duration = Duration::from_secs(900);
/// How often what was done together is kept as a version both have, and how long leaving waits
/// for the last one.
const EVERY: Duration = Duration::from_secs(150);
const LAST: Duration = Duration::from_secs(40);
/// IDCodes left free between what two people number on their own.
const APART: i64 = 100_000;
/// The most files of the content folder that go with a map in a file (bytes).
const MOST: usize = 500 << 20;

pub type Choice = BTreeMap<String, merge::Side>;

/// How far joining, or reading a file in, has come.
pub enum Step {
    Start,
    /// The other's version coming: pieces there, and of how many.
    Coming(u32, u32),
    Together,
    /// What both changed in two ways, and where the answer goes (None: given up).
    Ask(Vec<merge::Part>, Sender<Option<Choice>>),
    Going(u32, u32),
    /// The other's editor puts it into the map.
    There,
    Map,
}

pub type Steps = Arc<Mutex<Step>>;

fn now_at(s: &Steps, step: Step) {
    *s.lock().unwrap_or_else(|e| e.into_inner()) = step;
}

/// What the host's threads ask of its editor.
pub enum Request {
    Give { have: Vec<String>, reply: Sender<Result<Vec<u8>, String>> },
    Take { came: bundle::Came, from: String, reply: Sender<Result<(), String>> },
}

/// The host's end of it: a request goes to the editor, which saves the map first. And the map's folder.
pub(super) struct Desk(pub Mutex<Sender<Request>>, pub PathBuf);

impl Desk {
    fn ask<T>(&self, r: impl FnOnce(Sender<Result<T, String>>) -> Request) -> Result<T, String> {
        let (reply, answer) = mpsc::channel();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).send(r(reply)).map_err(|e| e.to_string())?;
        answer.recv_timeout(PATIENCE).map_err(|e| e.to_string())?
    }
}

impl VersionStore for Desk {
    fn give(&self, have: Vec<String>) -> Result<Vec<u8>, String> {
        self.ask(|reply| Request::Give { have, reply })
    }

    fn take(&self, packed: Vec<u8>, from: &str) -> Result<(), String> {
        // (unpacked here: the editor goes on meanwhile)
        let came = Repo::of(&self.1).unpack(&packed).map_err(said)?;
        self.ask(|reply| Request::Take { came, from: from.to_string(), reply })
    }
}

/// What waits for the map to be saved.
pub(super) enum Job {
    Asked(Request),
    /// The host's version `0` came: kept as one both have.
    Keep(String),
    /// The session is over: the copy here is kept as it is.
    Own,
    /// The map into a file.
    File(PathBuf),
}

/// A guest's keeping of versions during the session.
#[derive(Default)]
pub(super) struct Keeping {
    last: Option<Instant>,
    asked: Option<Instant>,
    pieces: files::Pieces,
    /// Somebody wants to leave: after the last one.
    pub leaving: Option<Instant>,
    /// A version being unpacked, and one being put together with what is here, both aside.
    unpacked: Option<Receiver<Option<String>>>,
    wrote: Option<Receiver<Result<Vec<String>, String>>>,
    /// Somebody waits for the map while something is being done on it.
    held: Option<(Instant, bool)>,
}

/// The files of a map whose changes go from editor to editor during a session.
fn live(rel: &str) -> bool {
    crate::vcs::diff::is_tile(rel) || rel == "global.cfg" || rel.ends_with(".terrain") || rel.ends_with(".water") || rel.starts_with("texture/map/")
}

fn said(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// What came of a session joined.
pub(super) struct Joined {
    pub client: Client,
    pub welcome: Welcome,
    /// The copy on this computer, open and as the host has the map.
    pub copy: Option<Document>,
}

/// Who joins, and where.
pub(super) struct Who {
    pub target: String,
    pub name: String,
    pub password: String,
    pub mods: bool,
    pub roots: Option<Roots>,
    pub step: Steps,
    pub got: Arc<std::sync::atomic::AtomicU64>,
}

impl Who {
    fn connect(&self, fresh: bool) -> Result<(Client, Welcome), String> {
        Client::connect_counted(&self.target, &self.name, &self.password, fresh, self.got.clone()).map_err(|e| super::join_error(&e))
    }

    pub fn join(self) -> Result<Joined, String> {
        let (client, w) = self.connect(false)?;
        let mut dir = None;
        if let (Some(roots), false) = (&self.roots, w.map.share.is_empty()) {
            dir = Some(self.together(&client, &w, roots)?);
        }
        drop(client);
        now_at(&self.step, Step::Map);
        let (client, mut welcome) = self.connect(true)?;
        let copy = match (dir, &self.roots) {
            (Some(d), Some(roots)) => Some(as_there(roots, &d, &mut welcome).map_err(said)?),
            _ => None,
        };
        Ok(Joined { client, welcome, copy })
    }

    /// The copy here and the host's map put together, on both. Its folder here.
    fn together(&self, client: &Client, w: &Welcome, roots: &Roots) -> Result<PathBuf, String> {
        let here = bundle::find(&roots.content, &w.map.share);
        let dir = here.clone().unwrap_or_else(|| free_folder(roots, &w.map.folder));
        let repo = Repo::of(&dir);
        if here.is_some() {
            repo.snapshot(tr("Before joining the others", "Before joining the others"), &self.name).map_err(said)?;
        }
        client.send(Msg::WantVersions(repo.known()));
        let packed = self.answer(client, |m, pieces| match m {
            Msg::Versions { n, of, data: Some(d) } => {
                let r = pieces.add(n, of, d).map_err(|files::Broken| tr("The host's map came broken: try again", "The host's map came broken: try again").to_string());
                if let Ok(None) = r { let (a, b) = pieces.so_far(); now_at(&self.step, Step::Coming(a, b)) }
                r
            }
            Msg::Versions { .. } => Err(tr("The host's editor could not save the map", "The host's editor could not save the map").into()),
            _ => Ok(None),
        })?;
        now_at(&self.step, Step::Together);
        let came = repo.unpack(&packed).map_err(said)?;
        if here.is_none() {
            repo.forward(&came.id).map_err(said)?;
            let _ = crate::mapgroups::save(&dir, &came.groups);
            super::geo_put(&came.geo, &dir);
        } else {
            settle(&repo, &came.id, &self.step, &self.name)?;
            // (placed on the Earth since)
            if crate::geo::GeoFile::load(&dir).anchor.is_none() { super::geo_put(&w.map.geo, &dir) }
        }
        let share = bundle::Share { id: w.map.share.clone(), common: came.id.clone() };
        repo.set_share(&share).map_err(said)?;
        let theirs = repo.commit(&came.id).map(|c| c.files).unwrap_or_default();
        if here.is_some() && repo.head().is_some_and(|h| h.files != theirs) {
            self.send(client, &repo, roots, &came.id, &theirs)?;
            if let Some(h) = repo.head() {
                repo.set_share(&bundle::Share { common: h.id, ..share }).map_err(said)?;
            }
        }
        Ok(dir)
    }

    /// What the host has not, to it: the files its map will need, then the version itself.
    fn send(&self, client: &Client, repo: &Repo, roots: &Roots, known: &str, theirs: &Files) -> Result<(), String> {
        let packed = repo.pack(&[known.to_string()], &[]).map_err(said)?;
        let now = repo.head().map(|h| h.files).unwrap_or_default();
        let mut msgs: Vec<Msg> = Vec::new();
        let (mut lot, mut size) = (Vec::new(), 0);
        for (path, data) in things(roots, repo, theirs, &now, self.mods) {
            size += data.len();
            lot.push(File { hash: files::hash(&data), path, base: None, data: Some(data) });
            if size > files::CHUNK { msgs.push(Msg::Files(std::mem::take(&mut lot))); size = 0 }
        }
        if !lot.is_empty() { msgs.push(Msg::Files(lot)) }
        msgs.extend(files::in_pieces(&packed));
        let (of, until) = (msgs.len() as u32, Instant::now() + PATIENCE);
        for (n, mut m) in msgs.into_iter().enumerate() {
            now_at(&self.step, Step::Going(n as u32, of));
            while let Err(back) = client.offer(m) {
                m = *back;
                if Instant::now() > until { return Err(tr("The other side does not answer", "The other side does not answer").into()) }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        now_at(&self.step, Step::There);
        self.answer(client, |m, _| match m {
            Msg::VersionsTaken(r) => r.map(Some).map_err(|e| format!("{}: {e}", tr("The host's editor could not put the two maps together", "The host's editor could not put the two maps together"))),
            _ => Ok(None),
        })
    }

    fn answer<T>(&self, client: &Client, mut of: impl FnMut(Msg, &mut files::Pieces) -> Result<Option<T>, String>) -> Result<T, String> {
        let mut pieces = files::Pieces::default();
        let mut heard = Instant::now();
        loop {
            for e in client.poll() {
                match e {
                    Event::Closed(why) => return Err(format!("{}: {why}", tr("No connection", "Нет связи"))),
                    Event::Msg(m) => {
                        if matches!(m, Msg::Versions { .. }) { heard = Instant::now() }
                        if let Some(x) = of(m, &mut pieces)? { return Ok(x) }
                    }
                }
            }
            if heard.elapsed() > PATIENCE { return Err(tr("The other side does not answer", "The other side does not answer").into()) }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A folder for a map that is not here yet.
pub(super) fn free_folder(roots: &Roots, name: &str) -> PathBuf {
    let base: String = name.chars().filter(|c| c.is_alphanumeric() || " _-".contains(*c)).take(60).collect::<String>().trim().to_string();
    let base = if base.is_empty() { "Map".to_string() } else { base };
    let maps = roots.content.join("maps");
    std::iter::once(base.clone()).chain((1..).map(|n| if n == 1 { format!("{base}_multiplayer") } else { format!("{base}_multiplayer{n}") })).map(|n| maps.join(n)).find(|d| !d.exists() && !Repo::of(d).exists()).expect("a free folder")
}

/// The copy here taken on to what it gives with version `theirs`; what both changed in two ways
/// is asked about.
fn settle(repo: &Repo, theirs: &str, step: &Steps, author: &str) -> Result<(), String> {
    let Some(mine) = repo.head() else { return repo.forward(theirs).map_err(said) };
    if repo.within(theirs, &mine.id) { return Ok(()) }
    if repo.within(&mine.id, theirs) { return repo.forward(theirs).map_err(said) }
    let their = repo.commit(theirs).ok_or("no such version")?;
    let base = repo.merge_base(&mine.id, theirs).filter(|b| repo.within(b, &mine.id)).and_then(|b| repo.commit(&b)).map(|b| b.files);
    let base = base.ok_or_else(|| tr("These two copies of the map have no version in common: nobody can tell what each did", "These two copies of the map have no version in common: nobody can tell what each did").to_string())?;
    let clashes: Vec<merge::Part> = merge::merge(repo, &base, &mine.files, &their.files, &Choice::new()).map_err(said)?.parts.into_iter().filter(|p| p.conflict).collect();
    let mut choice = Choice::new();
    if !clashes.is_empty() {
        let (tx, rx) = mpsc::channel();
        now_at(step, Step::Ask(clashes, tx));
        choice = rx.recv().ok().flatten().ok_or_else(|| tr("Nothing was changed: the two maps stay as they were", "Nothing was changed: the two maps stay as they were").to_string())?;
        now_at(step, Step::Together);
    }
    repo.merge_into_head(theirs, &choice, author).map_err(said)?;
    Ok(())
}

/// The files of the content folder that the map at `now` needs and at `before` did not.
fn things(roots: &Roots, repo: &Repo, before: &Files, now: &Files, mods: bool) -> Vec<(String, Vec<u8>)> {
    let store = share::store(roots);
    let all = bundle::new_things(repo, before, now);
    let (own, others): (Vec<String>, Vec<String>) = all.into_iter().partition(|p| files::allowed(p));
    let mut paths = files::clean(store.bundles(&own));
    if mods {
        for o in others { paths.extend(store.mod_files(&o).into_iter().map(|f| f.0)) }
    }
    let (mut seen, mut left) = (std::collections::HashSet::new(), MOST);
    paths.into_iter().filter(|p| seen.insert(files::key(p))).filter_map(|p| {
        let d = store.read(&p).filter(|d| d.len() <= files::LARGEST && d.len() <= left)?;
        left -= d.len();
        Some((p, d))
    }).collect()
}

/// The copy in `dir` open, each part of it as the host has it now.
fn as_there(roots: &Roots, dir: &Path, w: &mut Welcome) -> anyhow::Result<Document> {
    let mut doc = Document::load(roots, &dir.join("global.cfg"), |_| {})?;
    let mut states: Vec<&State> = w.states.iter().collect();
    states.sort_by_key(|s| s.part != Part::Global);
    for s in states {
        if sync::bytes_of(&doc, s.part) == s.data { continue }
        let b = s.data.as_deref();
        let ok = match s.part {
            Part::Tile(x, y) => codec::apply_tile(&mut doc, (x, y), b),
            Part::Global => b.is_some_and(|b| codec::apply_global(&mut doc, b)),
            _ => true,
        };
        if !ok { log::warn!("multiplayer: {:?} could not be read", s.part) }
    }
    let gone: Vec<_> = doc.tiles.keys().filter(|k| !w.states.iter().any(|s| s.part == Part::Tile(k.0, k.1) && s.data.is_some())).copied().collect();
    for k in gone { doc.tiles.remove(&k); doc.global_dirty = true }
    Ok(doc)
}

/// A map from a file: put together with the copy here, or a new one.
pub(super) fn from_file(path: &Path, roots: &Roots, name: &str, step: &Steps) -> Result<Document, String> {
    now_at(step, Step::Together);
    let packed = std::fs::read(path).map_err(|e| e.to_string())?;
    let about = bundle::about(&packed).map_err(said)?;
    if about.share.is_empty() { return Err(tr("That file is not of a shared map", "That file is not of a shared map").into()) }
    let here = bundle::find(&roots.content, &about.share);
    let dir = here.clone().unwrap_or_else(|| free_folder(roots, &about.folder));
    let repo = Repo::of(&dir);
    if here.is_some() {
        repo.snapshot(tr("Before joining the others", "Before joining the others"), name).map_err(said)?;
    }
    let came = repo.unpack(&packed).map_err(said)?;
    settle(&repo, &came.id, step, name)?;
    repo.set_share(&bundle::Share { id: about.share, common: came.id }).map_err(said)?;
    let store = share::store(roots);
    for (p, d) in bundle::content(&packed).map_err(said)? {
        if (files::allowed(&p) || files::of_mod(&p)) && !store.has(&p) && d.len() <= files::LARGEST { store.write(&p, &d); }
    }
    store.written();
    omsi_cfg::content_changed();
    let mut groups = crate::mapgroups::load(&dir);
    if add_groups(&mut groups, came.groups, &BTreeMap::new()) { let _ = crate::mapgroups::save(&dir, &groups); }
    if here.is_none() { super::geo_put(&came.geo, &dir) }
    now_at(step, Step::Map);
    let mut doc = Document::load(roots, &dir.join("global.cfg"), |_| {}).map_err(said)?;
    number_apart(&mut doc, crate::vcs::now() as i64 % 89 + 1);
    Ok(doc)
}

/// The next IDCode set well past every one there is, a place of its own for each person: what
/// two number on their own stays apart.
pub(super) fn number_apart(doc: &mut Document, who: i64) {
    doc.global.next_id_code = doc.global.next_id_code.max(doc.highest_id() + 1) + who * APART;
    doc.global_dirty = true;
}

/// Theirs added where there is none of the name. Whether any was.
fn add_groups(mine: &mut Vec<MapGroup>, theirs: Vec<MapGroup>, renumbered: &BTreeMap<i64, i64>) -> bool {
    let was = mine.len();
    for mut g in theirs {
        if mine.iter().any(|m| m.name == g.name) { continue }
        for id in &mut g.ids { if let Some(n) = renumbered.get(id) { *id = *n } }
        mine.push(g);
    }
    mine.len() > was
}

/// These files of the open map's folder, written since, read into it as an edit: the others of a
/// session get it too.
fn read_again(ed: &mut Editor, files: &[String]) {
    let Some(doc) = ed.doc.as_mut() else { return };
    let dir = doc.dir.clone();
    let mut c = crate::doc::sync::classify(doc, files);
    if c.global && let Ok(g) = omsi_map::GlobalCfg::load(&dir.join("global.cfg")) {
        // (tiles that came: their files are theirs by the new list)
        c.tiles.extend(g.tiles.iter().map(|t| (t.x, t.y)).filter(|k| !doc.tiles.contains_key(k)));
        c.tiles.extend(doc.tiles.keys().filter(|k| !g.tiles.iter().any(|t| (t.x, t.y) == **k)).copied().collect::<Vec<_>>());
    }
    let next = doc.global.next_id_code;
    ed.history.begin(tr("The others' work", "The others' work"));
    for k in &c.tiles { ed.history.touch_tile(doc, *k) }
    if c.global { ed.history.touch_global(doc) }
    crate::doc::sync::reload(doc, &dir, &c, true);
    // (the numbers this editor gives out stay its own)
    if doc.global.next_id_code != next {
        doc.global.next_id_code = doc.global.next_id_code.max(next);
        if doc.global.next_id_code != next { doc.global.next_id_code = next; doc.global_dirty = true }
    }
    doc.global_rev = crate::doc::next_rev();
    ed.history.commit();
    ed.select(None);
    ed.hover = None;
}

impl Collab {
    /// Something waits for the map to be saved: do that, then call [`Collab::saved`].
    pub fn wants_save(&self, ed: &Editor) -> bool {
        // (what is being done is whole first, and the others have it)
        !self.jobs.is_empty() && !ed.history.is_open() && self.settled()
    }

    /// The map is on disk as it is here (`ok`): what waited for it. Whether files of the map were
    /// written and read in again.
    pub fn saved(&mut self, ed: &mut Editor, roots: Option<&Roots>, ok: bool) -> bool {
        let Some(job) = self.jobs.pop_front() else { return false };
        let Some(dir) = ed.doc.as_ref().map(|d| d.dir.clone()) else { return false };
        let repo = Repo::of(&dir);
        let (name, failed) = (self.name.clone(), || tr("Could not save (the changes are still here, nothing is lost)", "Не удалось сохранить (изменения остались здесь, ничего не потеряно)").to_string());
        let message = tr("Edited together", "Edited together");
        match job {
            Job::Asked(Request::Give { have, reply }) => {
                std::thread::spawn(move || {
                    let _ = reply.send(if ok { repo.snapshot(message, &name).and_then(|_| repo.pack(&have, &[])).map_err(said) } else { Err(failed()) });
                });
                false
            }
            Job::Asked(Request::Take { came, from, reply }) => {
                let r = if ok { self.take_in(ed, &repo, came) } else { Err(failed()) };
                match &r {
                    Ok(()) => ed.toast(format!("{} {from}", tr("Put together with what was done apart by", "Put together with what was done apart by"))),
                    Err(e) => ed.error(e.clone()),
                }
                let read = r.is_ok();
                // (told once the host's server has it: who joins gets it then)
                self.told.push((Instant::now(), reply, r));
                read
            }
            Job::Keep(theirs) => {
                let (tx, rx) = mpsc::channel();
                self.keeping.wrote = Some(rx);
                std::thread::spawn(move || {
                    let wrote = if ok { repo.keep_with(&theirs, &live, &name).map_err(said) } else { Err(failed()) };
                    if let Some(s) = repo.share().filter(|_| wrote.is_ok()) { let _ = repo.set_share(&bundle::Share { common: theirs, ..s }); }
                    let _ = tx.send(wrote);
                });
                false
            }
            Job::Own => {
                if ok { std::thread::spawn(move || repo.snapshot(message, &name).map_err(|e| log::warn!("history: {e:#}"))); }
                false
            }
            Job::File(path) => {
                let (Some(roots), true) = (roots.cloned(), ok) else { ed.error(failed()); return false };
                let (tx, rx) = mpsc::channel();
                let mods = self.mods;
                std::thread::spawn(move || {
                    let made = (|| {
                        repo.snapshot(message, &name)?;
                        let share = repo.share_or_new()?;
                        let known = repo.commit(&share.common).map(|c| c.files).unwrap_or_default();
                        let now = repo.head().map(|h| h.files).unwrap_or_default();
                        // (whole: whoever gets it may have any version, or none)
                        let b = repo.pack(&[], &things(&roots, &repo, &known, &now, mods))?;
                        crate::doc::safe::write_atomic(&path, &b)?;
                        anyhow::Ok(b.len())
                    })();
                    let _ = tx.send(made.map(|n| (path, n)).map_err(said));
                });
                self.writing = Some(rx);
                false
            }
        }
    }

    /// Versions from somebody put into the map open here, just saved.
    fn take_in(&mut self, ed: &mut Editor, repo: &Repo, came: bundle::Came) -> Result<(), String> {
        let before = { repo.snapshot(tr("Edited together", "Edited together"), &self.name).map_err(said)?; repo.head().ok_or("no version")? };
        let mut renumbered = BTreeMap::new();
        if repo.within(&came.id, &before.id) {
            return Ok(());
        } else if repo.within(&before.id, &came.id) {
            repo.forward(&came.id).map_err(said)?;
        } else {
            renumbered = repo.merge_told(&came.id, &Choice::new(), &self.name).map_err(said)?.1;
        }
        let after = repo.head().map(|h| h.files).unwrap_or_default();
        let files: Vec<String> = before.files.keys().chain(after.keys()).filter(|r| before.files.get(*r) != after.get(*r)).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        read_again(ed, &files);
        if let Some(doc) = ed.doc.as_mut() {
            let was = doc.groups.clone();
            if add_groups(&mut doc.groups, came.groups, &renumbered) {
                ed.history.push_snapshot(tr("The others' work", "The others' work"), crate::history::Snapshot { groups: Some(was), ..Default::default() });
            }
        }
        if let Some(s) = repo.share() { let _ = repo.set_share(&bundle::Share { common: came.id, ..s }); }
        Ok(())
    }

    /// Each frame: what the host's threads ask, and a guest's keeping of versions.
    pub(super) fn apart_tick(&mut self, ed: &mut Editor) {
        if let Some(r) = self.writing.as_ref().and_then(|w| w.try_recv().ok()) {
            self.writing = None;
            match r {
                Ok((path, n)) => ed.toast(format!("{} {} ({:.1} MB)", tr("The map is in the file:", "The map is in the file:"), path.display(), n as f64 / 1e6)),
                Err(e) => ed.error(e),
            }
        }
        // (the host's own edit of it is with its server in a frame or two; the server's answer comes)
        if self.settled() && !ed.history.is_open() {
            self.told.retain(|(at, reply, r)| {
                let wait = at.elapsed() < Duration::from_millis(300);
                if !wait { let _ = reply.send(r.clone()); }
                wait
            });
        }
        self.kept_aside(ed);
        let Phase::Live(l) = &mut self.phase else { return };
        if let Some(rx) = &l.asked {
            self.jobs.extend(rx.try_iter().map(Job::Asked));
        }
        // (the person here may be in the middle of a street and not know)
        let waited = self.jobs.iter().any(|j| matches!(j, Job::Asked(_))) && ed.history.is_open();
        match &mut self.keeping.held {
            Some((at, told)) if waited => if !*told && at.elapsed() > Duration::from_secs(3) {
                *told = true;
                ed.toast(tr("Somebody is joining and waits for the map: finish what you are doing, or press Esc", "Somebody is joining and waits for the map: finish what you are doing, or press Esc"));
            },
            h => *h = waited.then(|| (Instant::now(), false)),
        }
        if !l.linked || l.hosting.is_some() || self.joined_groups.is_some() { return }
        let k = &mut self.keeping;
        let Some(doc) = ed.doc.as_ref() else { return };
        let last = k.last.get_or_insert_with(Instant::now);
        let idle = self.quiet || last.elapsed() > EVERY * 3;
        let due = k.leaving.is_some() || (last.elapsed() > EVERY && idle && doc.is_dirty());
        if due && k.asked.is_none() && k.unpacked.is_none() && k.wrote.is_none() && self.jobs.is_empty() && !ed.history.is_open() && l.sync.settled() {
            k.asked = Some(Instant::now());
            l.client.send(Msg::WantVersions(Repo::of(&doc.dir).known()));
        }
        if k.leaving.is_some_and(|t| t.elapsed() > LAST) && self.jobs.is_empty() && k.wrote.is_none() { self.end(ed) }
    }

    /// A piece of the host's version.
    pub(super) fn kept_piece(&mut self, ed: &mut Editor, n: u32, of: u32, data: Option<Vec<u8>>) {
        let Some(dir) = ed.doc.as_ref().map(|d| d.dir.clone()) else { return };
        let k = &mut self.keeping;
        let all = match data.map(|d| k.pieces.add(n, of, d)) {
            Some(Ok(None)) => return,
            Some(Ok(Some(b))) => Some(b),
            _ => None,
        };
        let (tx, rx) = mpsc::channel();
        k.unpacked = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(all.and_then(|b| Repo::of(&dir).unpack(&b).map_err(|e| log::warn!("multiplayer: {e:#}")).ok()).map(|c| c.id));
        });
    }

    /// What was unpacked and put together aside.
    fn kept_aside(&mut self, ed: &mut Editor) {
        let k = &mut self.keeping;
        let over = k.leaving.is_some();
        if let Some(r) = k.unpacked.as_ref().and_then(|r| r.try_recv().ok()) {
            (k.unpacked, k.asked, k.last) = (None, None, Some(Instant::now()));
            match r {
                Some(id) => self.jobs.push_back(Job::Keep(id)),
                None if over => { self.end(ed); return }
                None => {}
            }
        }
        // (what it wrote is read while nothing is being done)
        if ed.history.is_open() { return }
        let Some(r) = self.keeping.wrote.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.keeping.wrote = None;
        if over { self.end(ed) }
        match r {
            Ok(f) if !f.is_empty() => { read_again(ed, &f); self.wrote = true }
            Ok(_) => {}
            Err(e) => log::warn!("multiplayer: the version both have was not kept: {e}"),
        }
    }

    /// Whether files of the open map's folder were written and read in again since the last call.
    pub fn take_wrote(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    /// Whether the map's folder is being written to.
    pub fn writes(&self) -> bool {
        self.joining() || self.keeping.wrote.is_some()
    }

    /// What waits needs the map on disk just as it is here, not as it was a moment ago.
    pub fn needs_all(&self) -> bool {
        matches!(self.jobs.front(), Some(Job::Asked(Request::Take { .. }) | Job::Own))
    }

    /// The map open here written into a file, for somebody who has a copy of it, or none yet.
    pub fn give_file(&mut self, path: PathBuf) {
        self.jobs.push_back(Job::File(path));
    }

    /// A file somebody gave read in.
    pub fn take_file(&mut self, path: PathBuf, roots: &Roots) {
        self.error = None;
        let (tx, rx) = mpsc::channel();
        let (roots, name, step) = (roots.clone(), self.name.clone(), Steps::new(Mutex::new(Step::Start)));
        self.step = step.clone();
        std::thread::spawn(move || { let _ = tx.send(from_file(&path, &roots, &name, &step).map(Box::new)); });
        self.phase = Phase::Reading(rx);
    }

    /// Whether the map open here is one others have a copy of (looked up once a folder).
    pub fn is_shared(&self, dir: &Path) -> bool {
        let mut k = self.shared.borrow_mut();
        if k.0 != dir || k.2.elapsed() > Duration::from_secs(3) { *k = (dir.to_path_buf(), Repo::of(dir).share().is_some(), Instant::now()) }
        k.1
    }
}

pub(super) type Writing = Receiver<Result<(PathBuf, usize), String>>;
