//! A peer's connection to a host: the handshake, then a thread reading the host's messages
//! (picked up with `poll`, never waited for) and one writing ours.

use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::lanes::{bulky, Lanes, Out};
use crate::wire::{self, Came, MapInfo, Msg, Part, Peer, Presence, Refusal, State, PROTOCOL};
use crate::{auth, delta};

/// The most a host's message may carry (a whole map when joining).
const MAX_FROM_HOST: u64 = 4 << 30;
/// A live update is bounded like an edit sent to the host; only joining takes a whole map.
const MAX_UPDATE: u64 = 512 << 20;
/// Messages waiting to go out. Bounded, so a stalled connection cannot grow it without end;
/// it never fills in use: the editor has one edit on its way at a time, and the presence,
/// sent often, does not queue (only the latest goes, see `send_presence`).
const QUEUE: usize = 64;
/// Messages from the host waiting to be picked up: room for a long busy frame of the editor's
/// (a big import) before the reader stops reading and the host lets this editor go as slow.
const INBOX: usize = 4096;
const CONNECT: Duration = Duration::from_secs(8);
/// A host not heard from this long is gone (it pings every few seconds).
const SILENCE: Duration = Duration::from_secs(45);
const PING_EVERY: Duration = Duration::from_secs(10);

/// What a host sends on joining.
#[derive(Debug, Clone)]
pub struct Welcome {
    pub you: Peer,
    pub map: MapInfo,
    pub ids: (i64, i64),
    pub peers: Vec<Peer>,
    pub states: Vec<State>,
}

#[derive(Debug)]
pub enum JoinError {
    /// Nobody answered, or the connection broke.
    Io(io::Error),
    Refused(Refusal),
    /// Something that is not an openMapper host.
    NotAHost,
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JoinError::Io(e) => write!(f, "{e}"),
            JoinError::Refused(r) => write!(f, "turned away: {r:?}"),
            JoinError::NotAHost => write!(f, "not an openMapper host"),
        }
    }
}

/// What came from the host since the last `poll`.
#[derive(Debug)]
pub enum Event {
    Msg(Msg),
    /// The connection is gone (why).
    Closed(String),
}

/// The parts worked on, as the host has them too: what is sent of them, either way, is what
/// changed. Packed: a big edit is on a hundred tiles.
#[derive(Default)]
struct Kept {
    parts: HashMap<Part, (u64, Vec<u8>)>,
    /// The parts of the edits the host has not answered yet.
    away: HashMap<u64, Vec<(Part, Option<Vec<u8>>)>>,
}

impl Kept {
    fn keep(&mut self, part: Part, version: u64, packed: Option<Vec<u8>>) {
        match packed {
            Some(b) => self.parts.insert(part, (version, b)),
            None => self.parts.remove(&part),
        };
    }

    fn at(&self, part: &Part, version: u64) -> Option<Vec<u8>> {
        self.parts.get(part).filter(|k| k.0 == version).and_then(|k| wire::unpack(&k.1))
    }

    /// An edit on its way out.
    fn goes(&mut self, m: &mut Msg) {
        let Msg::Edit { seq, base, states } = m else { return };
        let mut away = Vec::with_capacity(states.len());
        for s in states {
            away.push((s.part, s.data.as_deref().map(wire::pack)));
            let Some(v) = base.iter().find(|b| b.0 == s.part).map(|b| b.1) else { continue };
            if let (Some(now), Some(was)) = (&s.data, self.at(&s.part, v)) {
                if let Some(d) = delta::make(&was, v, now) { s.data = Some(d) }
            }
        }
        self.away.insert(*seq, away);
    }

    /// What came from the host, its parts whole again. Err: one cannot be.
    fn came(&mut self, m: &mut Msg) -> Result<(), String> {
        match m {
            Msg::Applied { seq: Some(seq), states, .. } => {
                for (part, data) in self.away.remove(seq).unwrap_or_default() {
                    let Some(v) = states.iter().find(|s| s.part == part).map(|s| s.version) else { continue };
                    self.keep(part, v, data);
                }
            }
            Msg::Applied { seq: None, states, .. } => {
                for s in states {
                    if let Some(from) = s.data.as_deref().and_then(delta::of) {
                        let whole = self.at(&s.part, from).and_then(|was| delta::put(&was, s.data.as_deref().unwrap_or_default(), MAX_UPDATE as usize));
                        s.data = Some(whole.ok_or_else(|| format!("{:?} does not fit what is here", s.part))?);
                    }
                    self.keep(s.part, s.version, s.data.as_deref().map(wire::pack));
                }
            }
            Msg::Rejected { seq, states, .. } => {
                self.away.remove(seq);
                for s in states { self.keep(s.part, s.version, s.data.as_deref().map(wire::pack)) }
            }
            _ => {}
        }
        Ok(())
    }
}

/// A connection to a host; dropping it leaves.
pub struct Client {
    lanes: Arc<Lanes>,
    events: Receiver<Event>,
    stream: TcpStream,
}

impl Client {
    /// Join `addr` (host:port). Blocks until the host welcomes or refuses (a few seconds at
    /// most for a refusal; a big map takes as long as it takes to come).
    pub fn connect(addr: &str, name: &str, password: &str, fresh: bool) -> Result<(Client, Welcome), JoinError> {
        Client::connect_counted(addr, name, password, fresh, Default::default())
    }

    /// The same, `got` counting the bytes of the map that came so far.
    pub fn connect_counted(addr: &str, name: &str, password: &str, fresh: bool, got: Arc<AtomicU64>) -> Result<(Client, Welcome), JoinError> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
        let mut stream = None;
        for a in addr.to_socket_addrs().map_err(JoinError::Io)? {
            match TcpStream::connect_timeout(&a, CONNECT) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last = e,
            }
        }
        let stream = stream.ok_or(JoinError::Io(last))?;
        stream.set_nodelay(true).map_err(JoinError::Io)?;
        stream.set_read_timeout(Some(SILENCE)).map_err(JoinError::Io)?;
        let mut r = BufReader::with_capacity(64 << 10, Counted(stream.try_clone().map_err(JoinError::Io)?, got));
        let (nonce, salt, work) = match wire::read(&mut r, 0) {
            Ok(Msg::Challenge { protocol, .. }) if protocol != PROTOCOL => return Err(JoinError::Refused(Refusal::Protocol(protocol))),
            // (a host asking for more work than any would is not one to wait for)
            Ok(Msg::Challenge { work, .. }) if work > auth::MAX_WORK => return Err(JoinError::NotAHost),
            Ok(Msg::Challenge { nonce, salt, work, .. }) => (nonce, salt, work),
            Ok(_) => return Err(JoinError::NotAHost),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => return Err(JoinError::NotAHost),
            Err(e) => return Err(JoinError::Io(e)),
        };
        let hello = Msg::Hello { protocol: PROTOCOL, name: name.to_string(), proof: auth::proof(&auth::derive(password, &salt, work), &nonce), fresh };
        (&stream).write_all(&wire::encode(&hello)).map_err(JoinError::Io)?;
        let welcome = match wire::read(&mut r, MAX_FROM_HOST).map_err(JoinError::Io)? {
            Msg::Welcome { you, map, ids, peers, states } => Welcome { you, map, ids, peers, states },
            Msg::Refused(why) => return Err(JoinError::Refused(why)),
            _ => return Err(JoinError::NotAHost),
        };
        let (tx, events) = mpsc::sync_channel(INBOX);
        let w = stream.try_clone().map_err(JoinError::Io)?;
        let (lanes, kept) = (Arc::new(Lanes::default()), Arc::new(Mutex::new(Kept::default())));
        let (l, k) = (lanes.clone(), kept.clone());
        let held = |k: &Mutex<Kept>, f: &mut dyn FnMut(&mut Kept)| f(&mut k.lock().unwrap_or_else(|e| e.into_inner()));
        std::thread::Builder::new().name("collab write".into()).spawn(move || l.write(w, PING_EVERY, |m| held(&k, &mut |k| k.goes(m)))).map_err(JoinError::Io)?;
        let l = lanes.clone();
        std::thread::Builder::new()
            .name("collab read".into())
            .spawn(move || {
                let mut slices = wire::Slices::default();
                let mut next = move || -> Result<Option<Msg>, String> {
                    let mut m = match wire::read_any(&mut r, MAX_UPDATE, &mut slices).map_err(|e| e.to_string())? {
                        Came::Msg(Msg::Ping) => return Ok(None),
                        Came::Msg(Msg::Took(n)) => { l.took(n); return Ok(None) }
                        Came::Msg(m) => m,
                        Came::Slice(n, m) => { l.came(n); let Some(m) = m else { return Ok(None) }; m }
                    };
                    let mut r = Ok(());
                    held(&kept, &mut |k| r = k.came(&mut m));
                    r.map(|_| Some(m))
                };
                loop {
                    match next() {
                        Ok(None) => {}
                        Ok(Some(m)) => if tx.send(Event::Msg(m)).is_err() { break },
                        Err(why) => { let _ = tx.send(Event::Closed(why)); break }
                    }
                }
            })
            .map_err(JoinError::Io)?;
        Ok((Client { lanes, events, stream }, welcome))
    }

    fn put(&self, o: Out, bulk: bool) {
        let fits = if bulk { self.lanes.send_bulk(o, usize::MAX) } else { self.lanes.send(o, QUEUE) };
        if !fits { let _ = self.stream.shutdown(Shutdown::Both); }
    }

    /// Send a message (queued: never waits). A full queue (the connection stalled) closes
    /// the connection rather than blocking the editor or dropping an edit unseen; the reader
    /// reports it, and the editor keeps its map open to be saved as a copy.
    pub fn send(&self, m: Msg) {
        let bulk = bulky(&m);
        self.put(Out::Msg(Box::new(m)), bulk);
    }

    /// The same for a message that takes a while to make: the thread that writes makes it.
    pub fn send_made(&self, make: impl FnOnce() -> Msg + Send + 'static) {
        self.put(Out::Make(Box::new(make)), false);
    }

    /// Send a message if there is room for it now; it is given back if not (files: many, large
    /// and in no hurry; a slow line is not a reason to end the session).
    pub fn offer(&self, m: Msg) -> Result<(), Box<Msg>> {
        // (what is edited goes between what waits)
        if bulky(&m) && self.lanes.bulk() > 0 {
            return Err(Box::new(m));
        }
        self.send(m);
        Ok(())
    }

    /// Send where this editor works: only the latest goes, however often it is called (an
    /// older one not sent yet is replaced, never queued).
    pub fn send_presence(&self, p: Presence) {
        self.lanes.presence(p);
    }

    /// The next thing that came, if any.
    pub fn poll_one(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// What came since the last call.
    pub fn poll(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

/// A stream that counts what is read of it.
struct Counted(TcpStream, Arc<AtomicU64>);

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.lanes.close();
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_send_queue_closes_instead_of_blocking_or_losing_an_edit() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut remote, _) = listener.accept().unwrap();
        remote.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let (_tx, events) = mpsc::sync_channel(QUEUE);
        let client = Client { lanes: Default::default(), events, stream };
        for _ in 0..QUEUE {
            client.send(Msg::NeedIds);
        }
        remote.set_nonblocking(true).unwrap();
        assert!(std::io::Read::read(&mut remote, &mut [0]).is_err());
        remote.set_nonblocking(false).unwrap();
        client.send(Msg::NeedIds);
        let mut byte = [0];
        assert_eq!(std::io::Read::read(&mut remote, &mut byte).unwrap(), 0);
    }
}
