//! What waits to go out to one other side, and in which order.
//!
//! What is edited, said and pointed at goes at once; files and versions of the map, megabytes
//! of them, go in slices between, and no more of them are on their way than the line carries in
//! a moment: else an edit made meanwhile would stand behind all of it.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufWriter, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::wire::{self, Msg, Presence};

/// A slice of a file, and how many bytes of slices may be on their way at the start, at least
/// and at most.
const SLICE: usize = 32 << 10;
const START: u64 = 128 << 10;
const LEAST: u64 = 64 << 10;
const MOST: u64 = 8 << 20;
/// A slice known to be there this soon: the line has room for more; this late: too much waits in it.
const SOON: Duration = Duration::from_millis(150);
const LATE: Duration = Duration::from_millis(400);
/// A presence goes at most this often.
const PRESENCE_EVERY: Duration = Duration::from_millis(50);

/// What waits to be written (a message is put together by the thread that writes it).
pub enum Out {
    Bytes(Arc<Vec<u8>>),
    Msg(Box<Msg>),
    Make(Box<dyn FnOnce() -> Msg + Send>),
}

/// Whether a message goes in slices, behind everything else.
pub fn bulky(m: &Msg) -> bool {
    matches!(m, Msg::Files(_) | Msg::Versions { data: Some(_), .. })
}

struct State {
    urgent: VecDeque<Out>,
    bulk: VecDeque<Out>,
    /// The one being sliced, and how far.
    slicing: Option<(Arc<Vec<u8>>, usize)>,
    /// The next one is being packed: taken from the queue, and not being sliced yet.
    packing: bool,
    presence: Option<Presence>,
    /// Where each of the others works, the last word only.
    seen: BTreeMap<u32, Arc<Vec<u8>>>,
    /// Bytes of slices that came and are to be told.
    came: u32,
    /// Slices on their way, and the bytes they come to.
    away: VecDeque<(Instant, u32)>,
    out: u64,
    room: u64,
    cut: Option<Instant>,
    closed: bool,
}

pub struct Lanes {
    state: Mutex<State>,
    wake: Condvar,
}

enum Next {
    Urgent(Out),
    Ready(Arc<Vec<u8>>),
    Msg(Msg),
    Slice(Arc<Vec<u8>>, usize, usize),
    /// The next of the files, to be packed.
    Pack(Out),
    Ping,
    Over,
}

impl Default for Lanes {
    fn default() -> Lanes {
        Lanes { state: Mutex::new(State { urgent: VecDeque::new(), bulk: VecDeque::new(), slicing: None, packing: false, presence: None, seen: BTreeMap::new(), came: 0, away: VecDeque::new(), out: 0, room: START, cut: None, closed: false }), wake: Condvar::new() }
    }
}

impl Lanes {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let r = f(&mut self.lock());
        self.wake.notify_one();
        r
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// At once, in the order given; false: over `most` wait already.
    pub fn send(&self, o: Out, most: usize) -> bool {
        self.with(|s| {
            let fits = s.urgent.len() < most && !s.closed;
            if fits { s.urgent.push_back(o) }
            fits
        })
    }

    pub fn send_bulk(&self, o: Out, most: usize) -> bool {
        self.with(|s| {
            let fits = s.bulk.len() < most && !s.closed;
            if fits { s.bulk.push_back(o) }
            fits
        })
    }

    /// How many files and versions have not gone out whole yet.
    pub fn bulk(&self) -> usize {
        let s = self.lock();
        s.bulk.len() + (s.slicing.is_some() || s.packing) as usize
    }

    pub fn presence(&self, p: Presence) {
        self.with(|s| s.presence = Some(p));
    }

    pub fn seen(&self, peer: u32, bytes: Arc<Vec<u8>>) {
        self.with(|s| s.seen.insert(peer, bytes));
    }

    /// A slice came from the other side.
    pub fn came(&self, bytes: usize) {
        self.with(|s| s.came = s.came.saturating_add(bytes as u32));
    }

    /// The other side says it has this many bytes more of the slices.
    pub fn took(&self, bytes: u32) {
        self.with(|s| {
            let (mut left, now) = (bytes, Instant::now());
            while left > 0 {
                let Some((at, n)) = s.away.front_mut() else { break };
                let took = now.duration_since(*at);
                let m = left.min(*n);
                (left, *n) = (left - m, *n - m);
                let whole = *n == 0;
                s.out = s.out.saturating_sub(m as u64);
                if whole { s.away.pop_front(); }
                if took < SOON {
                    s.room = (s.room + m as u64).min(MOST);
                } else if took > LATE && s.cut.is_none_or(|c| now.duration_since(c) > took) {
                    (s.room, s.cut) = ((s.room / 2).max(LEAST), Some(now));
                }
            }
        });
    }

    pub fn close(&self) {
        self.with(|s| s.closed = true);
    }

    fn next(&self, wrote: Instant, told: Instant, ping: Duration) -> Next {
        let mut s = self.lock();
        loop {
            if s.came > 0 { return Next::Msg(Msg::Took(std::mem::take(&mut s.came))) }
            if let Some(o) = s.urgent.pop_front() { return Next::Urgent(o) }
            if s.closed { return Next::Over }
            if told.elapsed() >= PRESENCE_EVERY {
                if let Some(p) = s.presence.take() { return Next::Msg(Msg::Presence(p)) }
                if let Some((_, b)) = s.seen.pop_first() { return Next::Ready(b) }
            }
            if s.out < s.room {
                if let Some((b, from)) = s.slicing.take() {
                    let to = (from + SLICE).min(b.len());
                    if to < b.len() { s.slicing = Some((b.clone(), to)) }
                    s.away.push_back((Instant::now(), (to - from) as u32));
                    s.out += (to - from) as u64;
                    return Next::Slice(b, from, to);
                }
                if let Some(o) = s.bulk.pop_front() { s.packing = true; return Next::Pack(o) }
            }
            if wrote.elapsed() >= ping { return Next::Ping }
            let mut wait = ping.saturating_sub(wrote.elapsed());
            if s.presence.is_some() || !s.seen.is_empty() { wait = wait.min(PRESENCE_EVERY.saturating_sub(told.elapsed())) }
            s = self.wake.wait_timeout(s, wait.max(Duration::from_millis(1))).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Write what waits until it is closed or the line breaks; `ready` sees each message made
    /// here before it is packed. `ping`: something goes at least this often.
    pub fn write(&self, stream: TcpStream, ping: Duration, mut ready: impl FnMut(&mut Msg)) {
        let mut w = BufWriter::with_capacity(64 << 10, stream);
        let (mut wrote, mut told) = (Instant::now(), Instant::now() - PRESENCE_EVERY);
        let mut pack = |o: Out| match o {
            Out::Bytes(b) => b,
            Out::Msg(mut m) => { ready(&mut m); Arc::new(wire::encode(&m)) }
            Out::Make(f) => { let mut m = f(); ready(&mut m); Arc::new(wire::encode(&m)) }
        };
        loop {
            let done: io::Result<()> = match self.next(wrote, told, ping) {
                Next::Over => break,
                Next::Urgent(o) => w.write_all(&pack(o)),
                Next::Ready(b) => { if self.lock().seen.is_empty() { told = Instant::now() } w.write_all(&b) }
                Next::Msg(m) => { if matches!(m, Msg::Presence(_)) { told = Instant::now() } w.write_all(&wire::encode(&m)) }
                Next::Ping => w.write_all(&wire::encode(&Msg::Ping)),
                Next::Slice(b, from, to) => wire::write_slice(&mut w, &b[from..to], to == b.len()),
                Next::Pack(o) => { let b = pack(o); let mut s = self.lock(); (s.slicing, s.packing) = (Some((b, 0)), false); continue }
            };
            if done.and_then(|_| w.flush()).is_err() {
                self.close();
                break;
            }
            wrote = Instant::now();
        }
        let _ = w.get_ref().shutdown(Shutdown::Both);
    }
}
