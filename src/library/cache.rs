//! The catalogue as it was read the last time, kept in the content folder: an object or a road
//! is read again only when its own file changed. Without it every start read each file of the
//! installation, which took minutes on one with many mods.

use std::collections::HashMap;
use std::io::{BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::Asset;

/// Goes up when what is read off a file changes (`describe`): what was kept is read again then.
const FORMAT: u32 = 1;

/// A file as it was: its size, when it was written (ns since 1970), and what was read of it
/// (None: it could not be read).
pub type Entry = (u64, u64, Option<Asset>);

pub type Kept = HashMap<String, Entry>;

/// What this run has read or kept, by the file it is kept in: a scan begun again has it at hand.
static HELD: Mutex<Option<(PathBuf, Kept)>> = Mutex::new(None);

pub fn file(content: &Path) -> PathBuf {
    content.join("openMapper").join("catalogue.jsonl")
}

/// When a file was written and its size.
pub fn stamp(m: &std::fs::Metadata) -> (u64, u64) {
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
    (m.len(), t)
}

pub fn load(file: &Path) -> Kept {
    if let Some((f, k)) = HELD.lock().unwrap_or_else(|e| e.into_inner()).as_ref() && f == file {
        return k.clone();
    }
    let Ok(f) = std::fs::File::open(file) else { return Kept::new() };
    let mut lines = std::io::BufReader::new(f).lines();
    if lines.next().and_then(|l| l.ok()).as_deref() != Some(&format!("{FORMAT}")) {
        return Kept::new();
    }
    // (a line cut short or not understood is a file read again, nothing more)
    lines.map_while(|l| l.ok()).filter_map(|l| serde_json::from_str::<(String, u64, u64, Option<Asset>)>(&l).ok()).map(|(p, a, b, c)| (p, (a, b, c))).collect()
}

/// Kept for the next scan and the next start. Written beside and put in place whole.
pub fn store(file: &Path, kept: &Kept) {
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some((file.to_path_buf(), kept.clone()));
    let part = file.with_extension(format!("{}.part", std::process::id()));
    let write = || -> std::io::Result<()> {
        if let Some(d) = file.parent() { std::fs::create_dir_all(d)? }
        let mut w = BufWriter::new(std::fs::File::create(&part)?);
        writeln!(w, "{FORMAT}")?;
        for (p, (a, b, c)) in kept {
            if let Ok(l) = serde_json::to_string(&(p, a, b, c)) { writeln!(w, "{l}")? }
        }
        w.flush()?;
        drop(w);
        std::fs::rename(&part, file)
    };
    if let Err(e) = write() {
        log::warn!("catalogue: not kept for the next start: {e}");
        let _ = std::fs::remove_file(&part);
    }
}

#[cfg(test)]
pub fn forget_for_tests() {
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A junction piece's points, whose type is openOMSI's own.
pub mod helpers {
    use omsi_scenery::sco::SplineHelper;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &[SplineHelper], s: S) -> Result<S::Ok, S::Error> {
        v.iter().map(|h| (&h.spline, [h.x, h.y, h.z, h.heading, h.length, h.radius])).collect::<Vec<_>>().serialize(s)
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<SplineHelper>, D::Error> {
        Ok(Vec::<(String, [f32; 6])>::deserialize(d)?.into_iter().map(|(spline, [x, y, z, heading, length, radius])| SplineHelper { spline, x, y, z, heading, length, radius }).collect())
    }
}
