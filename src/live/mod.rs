//! Claude (or any program that speaks the Model Context Protocol) beside the person who is
//! editing: it sees the map that is open in this very window, the window itself and the log,
//! and, only where the person allows it, edits with the editor's own tools.
//!
//! Off until it is switched on (File > Connect with Claude). While it is on the window listens
//! on this computer alone (127.0.0.1, a port of the system's choosing) and answers whoever
//! knows the key in `~/.openomsi/openagus-live.json`, made new each time. The other end is
//! `openmapper --mcp-live` ([`bridge`]): Claude's application starts it and speaks to it on
//! stdin / stdout, and it passes each call on. The calls are done by [`crate::mcp::Server`],
//! lent the window's editor for as long as one takes.

pub mod bridge;
pub mod setup;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// The longest request taken in.
const LONGEST: u64 = 16 << 20;
/// A call not answered in this time is given up.
const PATIENCE: Duration = Duration::from_secs(300);

/// What the server's tools do to the files behind the window's back, or take another map for:
/// the person does these.
pub const NOT_HERE: &[&str] = &["open_map", "new_map", "reload", "shot", "save", "export", "list_maps", "raster"];

/// To a change, while the person allows none.
pub const NO_CHANGES: &str = "the person has not allowed changes: they can in OpenAgus, File > Connect with Claude (Archivo > Conectar con Claude). Tell them what you would change";

/// The tools only a window has.
pub fn tools() -> Vec<Value> {
    let tool = |name: &str, what: &str, properties: Value| {
        json!({ "name": name, "description": what, "inputSchema": { "type": "object", "properties": properties },
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false } })
    };
    vec![
        tool("now", "What the person has in front of them: the version, the map, where the camera is and what it looks at, the tool, the selection, the last steps they did (undo_steps, the latest first) and the messages and errors the editor showed them lately. Start here.", json!({})),
        tool("screen", "A picture of the editor's window as the person sees it now (JPEG): the view with its panels and open windows. Nothing outside the editor's own window.", json!({ "width": { "type": "integer", "description": "At most this many pixels across (1600)." } })),
        tool("log", "The editor's own log, the latest lines last: what it did, warnings, errors and the backtrace of a crash.", json!({
            "lines": { "type": "integer", "description": "How many (150)." },
            "problems": { "type": "boolean", "description": "Only warnings and errors." },
            "previous": { "type": "boolean", "description": "The run before this one (if the editor closed by itself)." }
        })),
        tool("show", "Moves the person's camera to a place on the map, to show it to them.", json!({ "at": { "description": "[x, y] in world metres, {lat, lon}, or {tile, local}." }, "distance": { "type": "number", "description": "Metres from it (as it is now)." } })),
    ]
}

/// A call from the other end, and where its answer goes.
pub struct Call {
    pub name: String,
    pub args: Value,
    pub came: Instant,
    back: Sender<String>,
}

impl Call {
    /// Answers with what a tool gave: an MCP tool result.
    pub fn answer(&self, result: &Value) {
        let _ = self.back.send(result.to_string());
    }

    pub fn refuse(&self, why: &str) {
        self.answer(&failed(why));
    }
}

/// A tool result that tells what went wrong.
pub fn failed(why: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": why }], "isError": true })
}

pub fn text(v: &Value) -> Value {
    json!({ "content": [{ "type": "text", "text": v.to_string() }], "isError": false })
}

/// Where the window tells the other end its port and key.
fn told() -> PathBuf {
    crate::install::openomsi_data_dir().join("openagus-live.json")
}

fn key() -> std::io::Result<String> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(std::io::Error::other)?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

/// The window listening. Dropped, it stops.
struct Line {
    calls: Receiver<Call>,
    stop: Arc<AtomicBool>,
    key: String,
    told: PathBuf,
}

impl Line {
    fn open(told: PathBuf) -> std::io::Result<Line> {
        let l = TcpListener::bind(("127.0.0.1", 0))?;
        l.set_nonblocking(true)?;
        let port = l.local_addr()?.port();
        let key = key()?;
        if let Some(d) = told.parent() {
            std::fs::create_dir_all(d)?;
        }
        let text = json!({ "port": port, "key": key, "version": env!("CARGO_PKG_VERSION") }).to_string();
        let mut how = std::fs::OpenOptions::new();
        how.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
        how.open(&told)?.write_all(text.as_bytes())?;
        let (tx, calls) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (k, s) = (key.clone(), stop.clone());
        std::thread::Builder::new().name("live".into()).spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((c, _)) => {
                        let (k, tx) = (k.clone(), tx.clone());
                        let _ = std::thread::Builder::new().name("live call".into()).spawn(move || {
                            if let Err(e) = serve(c, &k, &tx) {
                                log::debug!("live: {e}");
                            }
                        });
                    }
                    _ => std::thread::sleep(Duration::from_millis(40)),
                }
            }
        })?;
        Ok(Line { calls, stop, key, told })
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // (another window may have put its own there since)
        if std::fs::read_to_string(&self.told).is_ok_and(|t| t.contains(&self.key)) {
            let _ = std::fs::remove_file(&self.told);
        }
    }
}

/// One call: a line in ({key, name, arguments}), a line out.
fn serve(mut c: TcpStream, key: &str, tx: &Sender<Call>) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = String::new();
    BufReader::new((&c).take(LONGEST)).read_line(&mut line)?;
    let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    // (whoever does not know the key learns nothing, not even that)
    if v.get("key").and_then(|k| k.as_str()) != Some(key) {
        return Ok(());
    }
    let (back, answer) = std::sync::mpsc::channel();
    let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
    let args = v.get("arguments").cloned().unwrap_or(Value::Null);
    let said = match tx.send(Call { name, args, came: Instant::now(), back }) {
        Ok(()) => answer.recv_timeout(PATIENCE).unwrap_or_else(|_| failed("OpenAgus did not answer in time").to_string()),
        Err(_) => failed("the connection was switched off in OpenAgus").to_string(),
    };
    c.write_all(said.as_bytes())?;
    c.write_all(b"\n")
}

/// The window's side: whether it listens, what may be done, and what was asked for.
#[derive(Default)]
pub struct Live {
    pub open: bool,
    line: Option<Line>,
    pub error: Option<String>,
    waiting: VecDeque<Call>,
    /// The calls for a picture of the window, taken at the frame's end.
    pub pictures: Vec<Call>,
    /// The last calls: when, which, and whether it went well.
    pub done: VecDeque<(Instant, String, bool)>,
    /// What the editor showed lately: when, what, whether an error.
    said: VecDeque<(Instant, String, bool)>,
    /// The map's spline types were loaded for this map already.
    pub warmed: Option<PathBuf>,
    /// Where Claude's application would find it, looked up when the window opens.
    pub setup: Option<setup::Found>,
    pub note: Option<Result<String, String>>,
}

impl Live {
    pub fn on(&self) -> bool {
        self.line.is_some()
    }

    pub fn switch(&mut self, on: bool) {
        self.switch_at(on, told());
    }

    fn switch_at(&mut self, on: bool, told: PathBuf) {
        self.error = None;
        self.line = None;
        self.waiting.clear();
        self.pictures.clear();
        if on {
            match Line::open(told) {
                Ok(l) => self.line = Some(l),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        log::info!("live connection: {}", if self.on() { "on" } else { "off" });
    }

    /// The next call, once `free` (the person holds nothing in the middle of being done); one
    /// that has waited is done all the same.
    pub fn next(&mut self, free: bool) -> Option<Call> {
        self.waiting.extend(self.line.iter().flat_map(|l| l.calls.try_iter()));
        if !free && self.waiting.front()?.came.elapsed() < Duration::from_secs(3) {
            return None;
        }
        self.waiting.pop_front()
    }

    pub fn has_calls(&mut self) -> bool {
        self.waiting.extend(self.line.iter().flat_map(|l| l.calls.try_iter()));
        !self.waiting.is_empty()
    }

    pub fn finished(&mut self, name: &str, ok: bool) {
        self.done.push_front((Instant::now(), name.to_string(), ok));
        self.done.truncate(30);
    }

    /// The messages on show, kept for `now`.
    pub fn hear(&mut self, toasts: &[crate::editor::Toast]) {
        let last = self.said.back().map(|s| s.0);
        for t in toasts.iter().filter(|t| last.is_none_or(|l| t.at > l)) {
            self.said.push_back((t.at, t.text.clone(), t.error));
        }
        while self.said.len() > 40 {
            self.said.pop_front();
        }
    }

    pub fn heard(&self) -> Vec<Value> {
        self.said.iter().rev().map(|(at, t, e)| json!({ "seconds_ago": at.elapsed().as_secs(), "text": t, "error": e })).collect()
    }
}

/// The log's last lines, as `log` gives them.
pub fn log_lines(text: &str, lines: usize, problems: bool) -> String {
    let mut keep: Vec<&str> = Vec::new();
    // (what follows a line of the log without a time of its own belongs to it: a backtrace)
    let mut of_problem = false;
    for l in text.lines() {
        if l.starts_with('[') {
            of_problem = l.contains(" WARN ") || l.contains(" ERROR ");
        }
        if !problems || of_problem {
            keep.push(l);
        }
    }
    keep[keep.len().saturating_sub(lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("openagus-live-{name}-{}", std::process::id())).join("live.json")
    }

    #[test]
    fn a_call_goes_to_the_window_and_its_answer_back() {
        let p = place("call");
        let mut l = Live::default();
        assert!(!l.on() && bridge::ask(&p, "now", &Value::Null).is_err(), "off until it is switched on");
        l.switch_at(true, p.clone());
        assert!(l.on() && l.error.is_none());
        let q = p.clone();
        let t = std::thread::spawn(move || bridge::ask(&q, "query", &json!({ "text": "ñandú\n2" })));
        let c = loop {
            if let Some(c) = l.next(true) { break c }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(c.name == "query" && c.args["text"] == "ñandú\n2");
        c.answer(&text(&json!({ "found": 3 })));
        assert_eq!(t.join().unwrap().unwrap()["content"][0]["text"], "{\"found\":3}");
        // without the key nothing comes to the window
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", v["port"].as_u64().unwrap() as u16)).unwrap();
        s.write_all(b"{\"key\":\"guess\",\"name\":\"now\"}\n").unwrap();
        let mut got = String::new();
        s.read_to_string(&mut got).unwrap();
        assert!(got.is_empty() && !l.has_calls());
        // a new key each time; off, its file is gone and nobody answers
        l.switch_at(true, p.clone());
        assert!(!std::fs::read_to_string(&p).unwrap().contains(v["key"].as_str().unwrap()));
        l.switch_at(false, p.clone());
        assert!(!l.on() && !p.exists() && bridge::ask(&p, "now", &Value::Null).is_err());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_call_waits_for_what_the_person_is_doing() {
        let mut l = Live::default();
        let (back, _r) = std::sync::mpsc::channel();
        l.waiting.push_back(Call { name: "now".into(), args: Value::Null, came: Instant::now(), back: back.clone() });
        assert!(l.next(false).is_none() && l.has_calls());
        assert!(l.next(true).is_some());
        l.waiting.push_back(Call { name: "now".into(), args: Value::Null, came: Instant::now() - Duration::from_secs(4), back });
        assert!(l.next(false).is_some(), "not for ever");
    }

    #[test]
    fn the_log_is_told_with_its_problems() {
        let log = "[t INFO  a] one\n[t WARN  a] two\n[t ERROR a] panic\n  0: frame\n  1: frame\n[t INFO  a] three";
        assert_eq!(log_lines(log, 2, false), "  1: frame\n[t INFO  a] three");
        assert_eq!(log_lines(log, 9, true), "[t WARN  a] two\n[t ERROR a] panic\n  0: frame\n  1: frame");
        assert_eq!(log_lines("", 9, true), "");
    }
}
