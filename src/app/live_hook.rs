//! The calls of [`crate::live`] done on the window's own editor.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::live::{failed, log_lines, text, Call, NOT_HERE};
use crate::mcp::Server;

/// The calls that only look.
const READS: &[&str] = &["now", "show", "map_info", "convert", "check", "query", "inspect", "terrain", "render", "catalogue", "timetable", "editor_state", "script", "street_check"];

impl App {
    /// The calls that came, one a frame.
    pub(super) fn serve_live(&mut self) {
        self.live.hear(&self.ed.toasts);
        let free = !self.mouse.left && !self.opening && !self.ed.history.is_open();
        let Some(call) = self.live.next(free) else { return };
        if call.name == "screen" {
            self.live.pictures.push(call);
            return;
        }
        let r = self.live_call(&call);
        let ok = r["isError"] != true;
        log::info!("live: {}{}", call.name, if ok { "" } else { " (refused or failed)" });
        self.live.finished(&call.name, ok);
        call.answer(&r);
    }

    /// The pictures asked for of a window that draws none now (minimised).
    pub(super) fn live_pictures_late(&mut self) {
        let late = |c: &Call| c.came.elapsed() > Duration::from_secs(6);
        for c in self.live.pictures.iter().filter(|c| late(c)) {
            c.refuse("the OpenAgus window is minimised or hidden: ask the person to bring it up");
        }
        self.live.pictures.retain(|c| !late(c));
    }

    fn live_call(&mut self, c: &Call) -> Value {
        let a = &c.args;
        let n = |k: &str| a.get(k).and_then(|v| v.as_f64());
        match c.name.as_str() {
            "log" => {
                let Some(p) = crate::logging::path() else { return failed("there is no log") };
                let p = if a["previous"] == true { p.with_file_name("openagus.previous.log") } else { p.clone() };
                let t = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                return text(&json!({ "log": log_lines(&t, n("lines").unwrap_or(150.0).clamp(1.0, 2000.0) as usize, a["problems"] == true) }));
            }
            "now" if self.ed.doc.is_none() => return text(&json!({ "version": env!("CARGO_PKG_VERSION"), "map": null, "messages": self.live.heard() })),
            x if NOT_HERE.contains(&x) => return failed("not from here: the person does that in OpenAgus themselves"),
            _ => {}
        }
        if self.ed.doc.is_none() {
            return failed("no map is open in OpenAgus");
        }
        // (what is on the map can be looked at while the catalogue is still being read)
        if self.opening || self.lib.scanning && !["now", "map_info", "query", "inspect", "render", "editor_state", "timetable", "street_check"].contains(&c.name.as_str()) {
            return failed("OpenAgus is still reading the map or the catalogue: try again in a few seconds");
        }
        let edits = self.prefs.live_edits;
        // (a road half drawn is not taken out of the person's hands)
        if edits && self.ed.road_start_active() && !READS.contains(&c.name.as_str()) {
            return failed("the person is in the middle of drawing a road: try again in a moment");
        }
        let tool = self.ed.tool;
        let known = self.live.warmed.clone();
        let dir = self.ed.doc.as_ref().map(|d| d.dir.clone());
        let steps = self.ed.history.steps().0.len();
        let shown = std::mem::take(&mut self.ed.toasts);
        let (name, args) = (if c.name == "now" { "editor_state" } else { c.name.as_str() }, a);
        let Some(got) = self.lend(|s| {
            s.allow_edit = edits;
            s.warmed = known == dir;
            if name == "show" { s.point(&args["at"]).map(|p| json!([p.x, p.y])).map(crate::mcp::Out::Json) } else { s.call(name, args) }
        }) else { return failed("OpenAgus has not found OMSI 2 on this computer") };
        self.ed.toasts = shown;
        // (their tool stays in their hand, but for the calls that work with the tools themselves)
        if self.ed.tool != tool && !matches!(name, "set_editor" | "click" | "stroke" | "command") {
            self.ed.set_tool(tool);
        }
        let got = match got {
            Ok(g) => g,
            Err(_) => return failed("the editor stumbled over this call; its log tells where"),
        };
        self.live.warmed = dir;
        let after = self.ed.history.steps().0;
        // (what it did is told to the person as well, who can take it back)
        if after.len() != steps && !matches!(name, "undo" | "redo") {
            let what = after.last().map(|s| s.to_string()).unwrap_or_default();
            self.ed.toast(format!("Claude: {what}. {}", tr("Ctrl+Z undoes it", "Ctrl+Z undoes it")));
        }
        match got {
            Ok(crate::mcp::Out::Json(mut v)) => {
                if c.name == "now" {
                    let e = self.cam.eye();
                    let d = self.ed.doc.as_ref();
                    let round = |p: DVec3| json!([p.x.round(), p.y.round(), (p.z * 10.0).round() / 10.0]);
                    v["version"] = json!(env!("CARGO_PKG_VERSION"));
                    v["map"] = json!({ "name": d.map(|d| d.global.name.clone()), "tiles": d.map(|d| d.tiles.len()), "unsaved": d.map(|d| d.is_dirty()) });
                    v["camera"] = json!({ "at": round(e), "looks_at": round(self.cam.target), "yaw": self.cam.yaw.round(), "pitch": self.cam.pitch.round() });
                    v["messages"] = json!(self.live.heard());
                    v["changes_allowed"] = json!(edits);
                } else if c.name == "show" {
                    let p = DVec2::new(v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0));
                    let z = self.ed.doc.as_ref().map_or(0.0, |d| d.ground(p));
                    let far = n("distance").unwrap_or((self.cam.eye() - self.cam.target).length()).clamp(5.0, 5000.0);
                    self.cam.jump_to(p.extend(z), far);
                    v = json!({ "looks_at": [p.x, p.y, z], "distance": far });
                }
                text(&v)
            }
            Ok(crate::mcp::Out::Image { png, meta }) => json!({ "content": [{ "type": "image", "data": crate::mcp::base64(&png), "mimeType": "image/png" }, { "type": "text", "text": meta.to_string() }], "isError": false }),
            Err(e) if e.contains("read-only") => failed("scripts are read and tried here, not written: give the person the text to put in"),
            Err(e) => failed(&e),
        }
    }

    /// The editor, the models and the catalogue lent to a server for one piece of work, and
    /// taken back whatever becomes of it.
    fn lend<T>(&mut self, f: impl FnOnce(&mut Server) -> T) -> Option<std::thread::Result<T>> {
        let roots = self.roots.clone()?;
        let assets = self.assets.take()?;
        let mut s = Server::around(roots, std::mem::take(&mut self.ed), assets, std::mem::take(&mut self.lib), std::mem::take(&mut self.tt));
        let r = catch_unwind(AssertUnwindSafe(|| f(&mut s)));
        (self.ed, self.lib, self.tt) = (s.ed, s.lib, s.tt);
        self.assets = Some(s.assets);
        Some(r)
    }

    pub(super) fn live_window(&mut self, ctx: &egui::Context) {
        if let Some((on, edits)) = self.live.window(ctx, self.prefs.live_edits) {
            if on != self.live.on() {
                self.live.switch(on);
            }
            (self.prefs.live, self.prefs.live_edits) = (self.live.on(), edits);
            self.prefs.save();
        }
    }
}

/// The window's picture for `screen`, no wider than asked for.
pub(super) fn answer_pictures(calls: Vec<Call>, img: anyhow::Result<image::RgbaImage>) -> bool {
    let img = match img {
        Ok(i) => image::DynamicImage::ImageRgba8(i).to_rgb8(),
        Err(e) => {
            calls.iter().for_each(|c| c.refuse(&e.to_string()));
            return false;
        }
    };
    for c in &calls {
        let w = c.args.get("width").and_then(|w| w.as_u64()).unwrap_or(1600).clamp(200, 4000) as u32;
        let small = if img.width() > w { image::imageops::resize(&img, w, (img.height() * w / img.width()).max(1), image::imageops::FilterType::Triangle) } else { img.clone() };
        let mut jpg = Vec::new();
        match image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82).encode_image(&small) {
            Ok(()) => c.answer(&json!({ "content": [{ "type": "image", "data": crate::mcp::base64(&jpg), "mimeType": "image/jpeg" }], "isError": false })),
            Err(e) => c.refuse(&e.to_string()),
        }
    }
    true
}
