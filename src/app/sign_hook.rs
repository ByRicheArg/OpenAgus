//! What the Signs window ([`crate::ui_sign`]) asks for, done.

use super::*;
use crate::editor::sign_tool::Hand;
use crate::sign_model::{self, Kind};
use crate::ui_sign::Ask;

impl App {
    /// A sign that stands, opened to be written on.
    pub(super) fn edit_sign(&mut self, sel: Sel) {
        let (Some(roots), Some(doc), Sel::Object(k, id)) = (&self.roots, &self.ed.doc, sel) else { return };
        let file = crate::selection::any_object(doc, k, id).map(|o| o.file.clone()).unwrap_or_default();
        match sign_model::read(&roots.content, &file) {
            Some(s) => self.signs.edit(k, id, s),
            None => self.ed.toast(tr("This is not a sign made here: its words cannot be changed", "This is not a sign made here: its words cannot be changed")),
        }
    }

    pub(super) fn sign_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.signs.window(ctx, &self.ed, self.geo.georef(), self.cam.target.truncate()) else { return };
        let Some(content) = self.roots.as_ref().map(|r| r.content.clone()) else { return };
        let s = self.signs.sign.clone();
        let known = |lib: &mut Library, f: &str| { lib.add_file(&content, &omsi_cfg::resolve_path(&content, f), crate::library::Kind::Object); };
        match ask {
            Ask::Place => self.geo.open = true,
            Ask::Hand => {
                let both = s.write(&content).and_then(|a| Ok((if s.kind == Kind::Arm { sign_model::Sign { left: !s.left, ..s.clone() }.write(&content)? } else { a.clone() }, a)));
                match both {
                    Err(e) => self.ed.error(format!("{e:#}")),
                    Ok((other, a)) => {
                        known(&mut self.lib, &a);
                        known(&mut self.lib, &other);
                        let (right, left) = if s.left { (other, a.clone()) } else { (a.clone(), other) };
                        self.ed.set_tool(Tool::Objects);
                        self.ed.signs.hand = Some(Hand { kind: s.kind, right, left });
                        self.ed.object_type = Some(a);
                        self.ed.place_heading = 0.0;
                        self.ed.toast(tr("Click beside a road, on the side it is to stand", "Click beside a road, on the side it is to stand"));
                    }
                }
            }
            Ask::Swap(k, id) => match s.write(&content) {
                Err(e) => self.ed.error(format!("{e:#}")),
                Ok(f) => {
                    known(&mut self.lib, &f);
                    if self.ed.swap_sign(k, id, &f) { self.ed.toast(tr("Sign changed", "Sign changed")) }
                }
            },
            Ask::Corners(all) => {
                let Some(a) = self.assets.as_mut() else { return };
                match self.ed.put_corners(a, &content, &all, &s, self.signs.two()) {
                    Err(e) => self.signs.failed(format!("{e:#}")),
                    Ok((r, files)) => {
                        for f in &files { known(&mut self.lib, f) }
                        self.signs.told(&r);
                    }
                }
            }
        }
    }
}
