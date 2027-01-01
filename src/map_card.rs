//! What a map is shown with where maps are chosen - its name, its description and its picture -
//! changed from the start page, without opening the map.

use std::path::{Path, PathBuf};

use egui::{RichText, Vec2};

use crate::descriptions::Descriptions;
use crate::doc::safe::Op;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::pal;
use crate::ui::Action;

pub struct Card {
    pub cfg: PathBuf,
    name: String,
    description: String,
    langs: Descriptions,
    was: (String, String, Descriptions),
    /// Another picture, cut to size, to be saved.
    picture: Option<image::RgbaImage>,
    shown: Option<egui::TextureHandle>,
    looked: bool,
    pub error: Option<String>,
}

/// The lines of a global.cfg between a keyword and the next one (a description: up to its
/// `[end]`): where they begin and end.
fn block(lines: &[String], word: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < lines.len() {
        let Some(k) = omsi_cfg::keyword_of(lines[i].trim()).map(|k| k.to_ascii_lowercase()) else { i += 1; continue };
        let mut end = i + 1;
        if k == "description" {
            while end < lines.len() && !lines[end].trim().eq_ignore_ascii_case("[end]") { end += 1 }
        } else {
            while end < lines.len() && omsi_cfg::keyword_of(lines[end].trim()).is_none() { end += 1 }
        }
        if k == word { return Some((i + 1, end)) }
        i = end.max(i + 1);
    }
    None
}

/// The name and the description of a global.cfg.
pub fn read(text: &str) -> (String, String) {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let one = |w: &str| block(&lines, w).and_then(|b| lines[b.0..b.1].first().map(|l| l.trim().to_string())).filter(|s| !s.is_empty());
    let about = block(&lines, "description").map(|b| lines[b.0..b.1].iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n").trim().to_string()).unwrap_or_default();
    (one("friendlyname").or_else(|| one("name")).unwrap_or_default(), about)
}

/// A global.cfg with another name and description, all the rest of it as it was.
pub fn write(text: &str, name: &str, description: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    // (a line of its own that says [end] would end the description there)
    let about: Vec<String> = description.trim().lines().map(|l| l.trim_end().to_string()).filter(|l| !l.trim().eq_ignore_ascii_case("[end]")).collect();
    let name = name.trim().replace(['\r', '\n'], " ");
    match block(&lines, "description") {
        Some((a, b)) => { lines.splice(a..b, about); }
        None => {
            let at = block(&lines, "friendlyname").or_else(|| block(&lines, "name")).map_or(0, |b| b.1);
            lines.splice(at..at, ["[description]".to_string()].into_iter().chain(about).chain(["[end]".to_string(), String::new()]));
        }
    }
    match block(&lines, "friendlyname") {
        Some((a, b)) if b > a => lines[a] = name,
        Some((a, _)) => lines.insert(a, name),
        None => {
            let at = block(&lines, "name").map_or(0, |b| b.1);
            lines.splice(at..at, ["[friendlyname]".to_string(), name, String::new()]);
        }
    }
    lines.join("\n") + "\n"
}

impl Card {
    pub fn open(cfg: &Path) -> anyhow::Result<Card> {
        let (name, description) = read(&omsi_cfg::decode_text(&std::fs::read(cfg)?));
        let langs = cfg.parent().map(Descriptions::load).unwrap_or_default();
        Ok(Card { cfg: cfg.to_path_buf(), was: (name.clone(), description.clone(), langs.clone()), name, description, langs, picture: None, shown: None, looked: false, error: None })
    }

    /// Another picture for the map, cut to the size the game shows.
    pub fn take_picture(&mut self, file: &Path) -> anyhow::Result<()> {
        let img = image::open(file)?.to_rgba8();
        let crop = [0, 0, img.width(), img.height()];
        self.picture = Some(crate::app::map_picture(&img, crop)?);
        (self.shown, self.looked) = (None, false);
        Ok(())
    }

    fn changed(&self) -> bool {
        self.picture.is_some() || (self.name.trim(), &self.description) != (self.was.0.trim(), &self.was.1) || self.langs.langs != self.was.2.langs
    }

    /// Written into the map's folder; the rest of its files are not touched.
    pub fn save(&mut self) -> anyhow::Result<()> {
        let dir = self.cfg.parent().ok_or_else(|| anyhow::anyhow!("no folder"))?;
        anyhow::ensure!(!self.name.trim().is_empty(), "{}", tr("The map needs a name", "The map needs a name"));
        let mut ops: Vec<Op> = self.langs.plan(dir);
        if (self.name.trim(), &self.description) != (self.was.0.trim(), &self.was.1) {
            // (read again: as it is on the disk now)
            let text = omsi_cfg::decode_text(&std::fs::read(&self.cfg)?);
            ops.push(Op::Write(self.cfg.clone(), crate::doc::save::utf16(&write(&text, &self.name, &self.description))));
        }
        if let Some(img) = &self.picture {
            let mut jpg = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img.clone()).to_rgb8().write_to(&mut jpg, image::ImageFormat::Jpeg)?;
            ops.push(Op::Write(dir.join("picture.jpg"), jpg.into_inner()));
        }
        crate::doc::safe::commit(&ops)
    }

    fn picture(&mut self, ctx: &egui::Context) {
        if self.looked { return }
        self.looked = true;
        let img = self.picture.clone().or_else(|| image::open(self.cfg.with_file_name("picture.jpg")).ok().map(|i| i.to_rgba8()));
        self.shown = img.map(|i| ctx.load_texture("map card picture", egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()), egui::TextureOptions::LINEAR));
    }

    /// The window. Whether it stays open.
    pub fn window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) -> bool {
        self.picture(ctx);
        let (mut open, mut stay) = (true, true);
        egui::Window::new(icons::heading(Icon::Edit, tr("Name, description and picture", "Name, description and picture"))).id(egui::Id::new("map card")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(600.0);
            ui.label(RichText::new(tr("What openOMSI shows where maps are chosen", "What openOMSI shows where maps are chosen")).small().color(pal().text_dim));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    let size = Vec2::new(222.0, 168.0);
                    ui.set_width(size.x);
                    match &self.shown {
                        Some(t) => { ui.add(egui::Image::new((t.id(), size)).corner_radius(3.0)); }
                        None => {
                            let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            ui.painter().rect_filled(r, 3.0, pal().thumb);
                            icons::paint(ui.painter(), Icon::Map, r.center(), 40.0, pal().text_dim);
                        }
                    }
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(icons::labelled(Icon::Import, tr("Choose a picture…", "Choose a picture…"))).min_size(Vec2::new(size.x, 26.0))).clicked() { actions.push(Action::MapCardPicture) }
                    ui.add(egui::Label::new(RichText::new(tr("Any picture of yours: its middle is cut to 370 × 280", "Any picture of yours: its middle is cut to 370 × 280")).small().color(pal().text_dim)).wrap());
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("Name", "Название")).color(pal().text_dim));
                    ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
                    ui.add_space(6.0);
                    let name = self.name.clone();
                    crate::descriptions::fields(ui, &name, &mut self.description, &mut self.langs, 8);
                });
            });
            if let Some(e) = &self.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e).color(pal().warn));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(self.changed(), egui::Button::new(icons::labelled(Icon::Save, tr("Save", "Сохранить"))).min_size(Vec2::new(110.0, 28.0))).clicked() { actions.push(Action::SaveMapCard) }
                if ui.add(egui::Button::new(tr("Cancel", "Отмена")).min_size(Vec2::new(90.0, 28.0))).clicked() { stay = false }
            });
        });
        open && stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name, the description and the picture are changed, and nothing else of the map.
    #[test]
    fn a_maps_card_is_changed_without_opening_it() {
        let roots = crate::doc::tests::scratch("mapcard");
        let mut doc = crate::doc::tests::sample_map(&roots);
        doc.global.description = "Old\n[strange] line".into();
        doc.global_dirty = true;
        crate::doc::save(&mut doc).unwrap();
        let cfg = doc.dir.join("global.cfg");
        let old = omsi_cfg::decode_text(&std::fs::read(&cfg).unwrap());
        let mut c = Card::open(&cfg).unwrap();
        assert_eq!(c.description, "Old\n[strange] line");
        assert!(!c.changed());
        c.name = "Morón City".into();
        c.description = "Línea 236\n\nDe Morón a Laferrere\n[end]".into();
        c.langs.set("ESP", "Morón".into(), "El centro".into());
        let pic = roots.content.join("foto.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([40, 120, 60, 255])).save(&pic).unwrap();
        c.take_picture(&pic).unwrap();
        c.save().unwrap();
        let back = crate::doc::Document::load(&roots, &cfg, |_| {}).unwrap();
        assert_eq!(back.global.friendly_name, "Morón City");
        assert_eq!(back.global.description.trim(), "Línea 236\n\nDe Morón a Laferrere");
        assert_eq!(back.descriptions.langs["ESP"], ("Morón".to_string(), "El centro".to_string()));
        assert_eq!(back.tiles.len(), doc.tiles.len());
        let p = image::open(doc.dir.join("picture.jpg")).unwrap();
        assert_eq!((p.width(), p.height()), (370, 280));
        // (the rest of the file word for word)
        let new = omsi_cfg::decode_text(&std::fs::read(&cfg).unwrap());
        assert_eq!(new[new.find("[version]").unwrap()..].trim(), old[old.find("[version]").unwrap()..].trim());
        // (and a file that had neither gets both)
        assert_eq!(read(&write("[name]\nX\n\n[version]\n14\n", "Y", "Z")), ("Y".into(), "Z".into()));
        let _ = std::fs::remove_dir_all(&roots.content);
    }
}
