//! One map edited by several people, each with a copy on their own computer: what tells the map
//! apart whatever its folder is called, and its last version packed for who has an older one.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Commit, Files, Repo};
use crate::i18n::tr;

pub const EXTENSION: &str = "omsync";

/// What the copies of a map have in common.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub id: String,
    /// The last version everybody had.
    #[serde(default)]
    pub common: String,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: u32,
    share: String,
    folder: String,
    commit: Commit,
    /// Every version it was made from, and what those were made from.
    past: Vec<(String, Vec<String>)>,
    /// The groups of things, which the map's files do not hold.
    groups: Vec<crate::mapgroups::MapGroup>,
    /// Where the map lies on the Earth.
    geo: String,
}

/// Versions unpacked into a history.
#[derive(Debug, Clone)]
pub struct Came {
    pub id: String,
    pub groups: Vec<crate::mapgroups::MapGroup>,
    pub geo: String,
}

/// What a packed map says of itself.
pub struct About {
    pub share: String,
    pub folder: String,
}

fn open(packed: &[u8]) -> anyhow::Result<(zip::ZipArchive<std::io::Cursor<&[u8]>>, Manifest)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(packed))?;
    let mut s = String::new();
    z.by_name("map.json")?.read_to_string(&mut s)?;
    let m: Manifest = serde_json::from_str(&s)?;
    anyhow::ensure!(m.format == 1, tr("made by another version of Open Agus", "made by another version of Open Agus"));
    Ok((z, m))
}

pub fn about(packed: &[u8]) -> anyhow::Result<About> {
    let (_, m) = open(packed)?;
    Ok(About { share: m.share, folder: m.folder })
}

/// The files of the content folder that came packed with a map.
pub fn content(packed: &[u8]) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    let (mut z, _) = open(packed)?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let Some(path) = f.name()?.strip_prefix("content/").map(str::to_string) else { continue };
        let mut b = Vec::new();
        f.by_ref().take(openmapper_collab::files::LARGEST as u64 + 1).read_to_end(&mut b)?;
        out.push((path, b));
    }
    Ok(out)
}

/// The folder of the map with this mark, among those of a content folder.
pub fn find(content: &Path, share: &str) -> Option<PathBuf> {
    if share.is_empty() { return None }
    std::fs::read_dir(content.join("openMapper").join("history")).ok()?.flatten().filter_map(|e| {
        let dir = content.join("maps").join(e.file_name());
        (dir.join("global.cfg").is_file() && Repo::of(&dir).share()?.id == share).then_some(dir)
    }).next()
}

impl Repo {
    pub fn share(&self) -> Option<Share> {
        serde_json::from_slice(&std::fs::read(self.root.join("share.json")).ok()?).ok()
    }

    pub fn set_share(&self, s: &Share) -> anyhow::Result<()> {
        super::write_json(&self.root.join("share.json"), s)
    }

    /// The map's mark, given to it the first time it is shared.
    pub fn share_or_new(&self) -> anyhow::Result<Share> {
        if let Some(s) = self.share() { return Ok(s) }
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("{e}"))?;
        let s = Share { id: b.iter().map(|x| format!("{x:02x}")).collect(), common: String::new() };
        self.set_share(&s)?;
        Ok(s)
    }

    /// Every version kept here.
    pub fn known(&self) -> Vec<String> {
        std::fs::read_dir(self.root.join("commits")).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json").map(str::to_string)).collect()
    }

    /// Whether `id` is `of` or one it was made from.
    pub fn within(&self, id: &str, of: &str) -> bool {
        id == of || self.ancestors(of).contains(id)
    }

    /// The map's last version packed, without the files that are in the versions `have`, which
    /// who it is for has; with files of the content folder (their path and bytes).
    pub fn pack(&self, have: &[String], content: &[(String, Vec<u8>)]) -> anyhow::Result<Vec<u8>> {
        let Some(tip) = self.head() else { anyhow::bail!(tr("The map has no history yet", "У карты ещё нет истории")) };
        let past: Vec<(String, Vec<String>)> = self.ancestors(&tip.id).into_iter().filter_map(|id| self.commit(&id)).map(|c| (c.id, c.parents)).collect();
        let there: BTreeSet<String> = have.iter().filter(|h| past.iter().any(|p| p.0 == **h)).filter_map(|h| self.commit(h)).flat_map(|c| c.files.into_values()).collect();
        let wanted: BTreeSet<String> = tip.files.values().filter(|h| !there.contains(*h)).cloned().collect();
        let folder = self.map_dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let m = Manifest { format: 1, share: self.share().map(|s| s.id).unwrap_or_default(), folder, commit: tip, past, groups: crate::mapgroups::load(&self.map_dir), geo: crate::collab::geo_text(&self.map_dir) };
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(false);
        z.start_file("map.json", opts)?;
        z.write_all(&serde_json::to_vec(&m)?)?;
        for h in wanted {
            z.start_file(format!("objects/{h}"), opts)?;
            z.write_all(&self.get(&h)?)?;
        }
        for (path, b) in content {
            z.start_file(format!("content/{}", path.replace('\\', "/")), opts)?;
            z.write_all(b)?;
        }
        Ok(z.finish()?.into_inner())
    }

    /// A packed version put among those kept here. Nothing of the map changes yet.
    pub fn unpack(&self, packed: &[u8]) -> anyhow::Result<Came> {
        let (mut z, m) = open(packed)?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(h) = f.name()?.strip_prefix("objects/").map(str::to_string) else { continue };
            let mut b = Vec::new();
            f.read_to_end(&mut b)?;
            anyhow::ensure!(super::hash(&b) == h, tr("a file of the map came damaged", "a file of the map came damaged"));
            self.put(&b)?;
        }
        // (nothing that would be written outside the map's folder)
        let fine = |rel: &str| !rel.is_empty() && !rel.contains([':', '\\']) && rel.split('/').all(crate::collab::codec::plain_file_name);
        let mut c = m.commit;
        anyhow::ensure!(c.id.chars().all(|x| x.is_ascii_hexdigit()) && c.files.iter().all(|(r, h)| fine(r) && h.len() > 8 && h.chars().all(|x| x.is_ascii_hexdigit())) && c.case.iter().all(|(r, w)| fine(w) && w.to_lowercase() == *r), tr("a file of the map came damaged", "a file of the map came damaged"));
        anyhow::ensure!(c.files.values().all(|h| self.blob_path(h).is_file()), tr("files of the map are missing in what came", "files of the map are missing in what came"));
        let _l = super::lock();
        if self.commit(&c.id).is_none() {
            // (of those it was made from, the last that are here: from them it came, for this copy)
            let past: BTreeMap<String, Vec<String>> = m.past.into_iter().collect();
            let (mut near, mut seen) = (Vec::new(), BTreeSet::new());
            let mut todo: VecDeque<String> = c.parents.iter().cloned().collect();
            while let Some(id) = todo.pop_front() {
                if !seen.insert(id.clone()) { continue }
                if self.commit(&id).is_some() { near.push(id) } else { todo.extend(past.get(&id).cloned().unwrap_or_default()) }
            }
            let older: BTreeSet<String> = near.iter().flat_map(|n| self.ancestors(n).into_iter().filter(move |a| a != n)).collect();
            near.retain(|n| !older.contains(n));
            c.parents = near;
            self.write_commit(&c)?
        }
        Ok(Came { id: c.id, groups: m.groups, geo: m.geo })
    }

    /// The map taken on to version `id`, made from the one it is at: nothing to put together.
    pub fn forward(&self, id: &str) -> anyhow::Result<()> {
        let _l = super::lock();
        let Some(c) = self.commit(id) else { anyhow::bail!("{id}: no such version") };
        std::fs::create_dir_all(&self.map_dir)?;
        self.write_files(&c.files, &c.case)?;
        let mut r = self.refs();
        if r.head.is_empty() { r.head = super::MAIN.into() }
        r.branches.insert(r.head.clone(), c.id);
        self.save_refs(&r)
    }

    /// The map as it is here now, which has all that is in version `theirs` but for the files
    /// `live` is not said of: those taken from it, and a version kept that was made from both.
    /// Which files were written.
    pub fn keep_with(&self, theirs: &str, live: &dyn Fn(&str) -> bool, author: &str) -> anyhow::Result<Vec<String>> {
        let _l = super::lock();
        let Some(t) = self.commit(theirs) else { anyhow::bail!("{theirs}: no such version") };
        let (now, mut case) = self.scan()?;
        let mut files: Files = now.iter().filter(|(r, _)| live(r)).map(|(r, h)| (r.clone(), h.clone())).collect();
        files.extend(t.files.iter().filter(|(r, _)| !live(r)).map(|(r, h)| (r.clone(), h.clone())));
        case.extend(t.case.iter().map(|(a, b)| (a.clone(), b.clone())));
        case.retain(|r, _| files.contains_key(r));
        let wrote: Vec<String> = now.keys().chain(files.keys()).filter(|r| now.get(*r) != files.get(*r)).cloned().collect::<BTreeSet<_>>().into_iter().collect();
        self.write_files(&files, &case)?;
        let r = self.refs();
        let head = r.branches.get(&r.head).cloned();
        if files == t.files && head.as_ref().is_none_or(|h| self.within(h, theirs)) {
            let mut r = r;
            if r.head.is_empty() { r.head = super::MAIN.into() }
            r.branches.insert(r.head.clone(), t.id);
            self.save_refs(&r)?;
            return Ok(wrote);
        }
        let parents = head.into_iter().filter(|h| !self.within(h, theirs)).chain([theirs.to_string()]).collect();
        self.record(files, case, parents, &r.head, tr("Edited together", "Edited together"), author)?;
        Ok(wrote)
    }
}

/// The objects, roads and ground pictures the tiles of `now` name that those of `before` do not.
pub fn new_things(repo: &Repo, before: &Files, now: &Files) -> Vec<String> {
    let of = |f: &Files, other: &Files| -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (rel, h) in f.iter().filter(|(r, h)| super::diff::is_tile(r) && other.get(*r) != Some(*h)) {
            let Ok(b) = repo.get(h) else { continue };
            let t = super::diff::parse_tile(rel, &b);
            for n in t.objects.iter().chain(&t.attach_objects).map(|o| &o.file).chain(t.splines.iter().map(|s| &s.file)).chain(t.spline_attachments.iter().map(|a| &a.file)) {
                out.entry(n.to_lowercase()).or_insert_with(|| n.clone());
            }
        }
        out
    };
    let was = of(before, now);
    of(now, before).into_iter().filter(|(k, _)| !was.contains_key(k)).map(|(_, n)| n).collect()
}
