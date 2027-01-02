//! The connection broke, and the map is here too: coming back by itself. What was done here
//! meanwhile is saved first and put together with the others' as at any joining.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use openmapper_collab::{gateway, Client, JoinError, DEFAULT_PORT};

use super::{apart::Job, Collab};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::install::Roots;

/// How long until each try, in seconds; after the last one it is left.
const WAITS: [u64; 10] = [2, 3, 5, 10, 15, 30, 30, 60, 60, 60];
const SECOND: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 1000 });

#[derive(Default)]
pub struct Again {
    tries: usize,
    since: Option<Instant>,
    /// Whether the host is there again: asked aside, so that the work here goes on.
    knock: Option<Receiver<Result<(), Option<String>>>>,
}

impl Again {
    /// The seconds until the next try (None: trying now).
    pub fn waits(&self) -> Option<u64> {
        let left = WAITS.get(self.tries).map(|w| w.saturating_sub(self.since.map_or(0, |s| s.elapsed().as_secs())))?;
        (self.knock.is_none() && left > 0).then_some(left)
    }
}

/// Whether anybody answers there. Err: nobody yet; with words: no use in trying again.
fn knock(address: &str, name: &str, password: &str) -> Result<(), Option<String>> {
    let target = match gateway::tunnel_url(address) {
        Some(url) => omsi_net::ws::tcp_forward(&url).map_err(|_| None)?.to_string(),
        None if address.contains(':') => address.to_string(),
        None => format!("{address}:{DEFAULT_PORT}"),
    };
    match Client::connect(&target, name, password, false) {
        Ok(_) => Ok(()),
        Err(e @ JoinError::Refused(_)) => Err(Some(super::join_error(&e))),
        Err(_) => Err(None),
    }
}

impl Collab {
    /// Joining again broke (`why`): whether it is tried once more.
    pub(super) fn once_more(&mut self, why: &str) -> bool {
        let Some(a) = &mut self.again else { return false };
        // (only what may be otherwise in a moment)
        let fits = why.starts_with(tr("No connection", "Нет связи")) || why == tr("The other side does not answer", "The other side does not answer");
        (a.tries, a.since, a.knock) = (a.tries + 1, Some(Instant::now()), None);
        let more = fits && a.tries < WAITS.len();
        if !more { self.again = None }
        more
    }

    /// Each frame without a session: back to the one that broke, when it is time.
    pub(super) fn come_back(&mut self, ed: &mut Editor, roots: Option<&Roots>) {
        let Some(a) = &mut self.again else { return };
        let since = *a.since.get_or_insert_with(Instant::now);
        let Some(wait) = WAITS.get(a.tries) else { self.again = None; return };
        if let Some(rx) = &a.knock {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(())) => {
                    // (what is being done is whole and on disk first)
                    if ed.history.is_open() || !self.jobs.is_empty() { return }
                    if ed.doc.as_ref().is_some_and(|d| d.is_dirty()) { self.jobs.push_back(Job::Own); return }
                    a.knock = None;
                    self.join(roots);
                }
                Ok(Err(None)) | Err(TryRecvError::Disconnected) => {
                    (a.tries, a.since, a.knock) = (a.tries + 1, Some(Instant::now()), None);
                    if a.tries == WAITS.len() {
                        self.again = None;
                        ed.error(tr("The host does not answer any more. The map is here with what was done: you can go on alone, and join again when the host is back.", "The host does not answer any more. The map is here with what was done: you can go on alone, and join again when the host is back."));
                    }
                }
                Ok(Err(Some(why))) => {
                    self.again = None;
                    ed.error(why);
                }
            }
        } else if since.elapsed() >= SECOND * *wait as u32 {
            let (tx, rx) = mpsc::channel();
            let (address, name, password) = (self.address.trim().to_string(), self.name.clone(), self.password.clone());
            std::thread::spawn(move || { let _ = tx.send(knock(&address, &name, &password)); });
            a.knock = Some(rx);
        }
    }
}
