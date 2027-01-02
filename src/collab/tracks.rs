//! The GPS tracks laid over the map are everybody's in a session: one who loads a track, a bus
//! line's or one recorded on a phone, shows it to the others, and who comes later gets it too.
//! Each shows or hides them as they like; one taken away is taken from all.

use std::collections::BTreeMap;

use openmapper_collab::{files, Msg};
use serde::{Deserialize, Serialize};

use super::{Collab, Phase};
use crate::trace::Trace;

/// The most told in one frame: a whole city's lines are a few hundred.
const AT_ONCE: usize = 8;

/// A track as it goes, with where the map lies for who has not placed it on the Earth.
#[derive(Serialize, Deserialize)]
struct Goes {
    track: Trace,
    #[serde(default)]
    geo: String,
}

/// What tells one track from another, on every computer.
pub fn key(t: &Trace) -> u64 {
    let mut b = t.name.clone().into_bytes();
    for p in &t.points { for v in [p.0, p.1] { b.extend_from_slice(&((v * 1e6).round() as i64).to_le_bytes()) } }
    files::hash(&b)
}

/// What came of them: a track put up, or the key of one taken away; and who did it.
pub enum News {
    Put(Box<Trace>, String),
    Gone(u64),
}

#[derive(Default)]
pub(super) struct Tracks {
    /// Those everybody has, and what came of them and is not looked at yet.
    all: BTreeMap<u64, ()>,
    came: Vec<(u64, u32, Option<Vec<u8>>)>,
    /// Where the map lies, from who has it placed.
    geo: Option<String>,
}

impl Tracks {
    pub fn received(&mut self, key: u64, by: u32, data: Option<Vec<u8>>) {
        self.came.push((key, by, data));
    }
}

impl Collab {
    /// Each frame: the tracks here (by key, each once) told to the others where they differ from
    /// what all have; what the others did, for the list here.
    pub fn tracks(&mut self, mine: &[(u64, &Trace)], geo: impl FnOnce() -> String) -> Vec<News> {
        let Phase::Live(l) = &mut self.phase else { return Vec::new() };
        let mut out = Vec::new();
        for (k, by, data) in std::mem::take(&mut l.tracks.came) {
            let Some(d) = data else {
                if l.tracks.all.remove(&k).is_some() { out.push(News::Gone(k)) }
                continue;
            };
            let Ok(g) = serde_json::from_slice::<Goes>(&d) else { continue };
            if g.track.points.len() < 2 || key(&g.track) != k { continue }
            l.tracks.all.insert(k, ());
            if !g.geo.is_empty() { l.tracks.geo = Some(g.geo) }
            if !mine.iter().any(|m| m.0 == k) {
                let who = l.peers.iter().find(|p| p.id == by).map(|p| p.name.clone()).unwrap_or_default();
                out.push(News::Put(Box::new(Trace { shown: true, ..g.track }), who));
            }
        }
        // (the list here follows first: one that just came is not one taken away)
        if !out.is_empty() { return out }
        let new: Vec<_> = mine.iter().filter(|m| !l.tracks.all.contains_key(&m.0)).take(AT_ONCE).collect();
        let geo = if new.is_empty() { String::new() } else { geo() };
        for (k, t) in new {
            l.tracks.all.insert(*k, ());
            if let Ok(d) = serde_json::to_vec(&Goes { track: (*t).clone(), geo: geo.clone() }) { l.client.send(Msg::Track { key: *k, by: 0, data: Some(d) }) }
        }
        let gone: Vec<u64> = l.tracks.all.keys().filter(|k| !mine.iter().any(|m| m.0 == **k)).copied().take(AT_ONCE).collect();
        for k in gone {
            l.tracks.all.remove(&k);
            l.client.send(Msg::Track { key: k, by: 0, data: None });
        }
        out
    }

    /// Where the map lies, when a track came from somebody who has it placed.
    pub fn take_geo(&mut self) -> Option<String> {
        if let Phase::Live(l) = &mut self.phase { l.tracks.geo.take() } else { None }
    }
}
