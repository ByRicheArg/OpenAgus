//! Buildings for whole city blocks, picked on the map with clicks: each block
//! is found from its closing streets, worked out with heights and lots, and put
//! on the map in one undo step.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use egui::{Color32, RichText, Stroke};
use glam::{DVec2, DVec3};

use crate::assets::Assets;
use crate::camera::Camera;
use crate::doc::tile_of;
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::theme::pal;
use crate::zone::block::{self, Block, Miss};
use crate::zone::fill::{self, Found};
use crate::zone::lots::{Options, Plot};
use crate::zone::plan::{self, Progress};
use crate::zone::site::Site;

enum Job {
    /// Waiting for the map's models around a clicked point before looking for its block.
    Pick(DVec2),
    /// Looking for the block that holds a clicked point on a thread of its own.
    Find(Receiver<Result<Block, Miss>>),
    /// Reading the map around each picked block, one per frame.
    Read {
        index: usize,
        left: usize,
        sites: Vec<(Block, Site)>,
        skip: HashSet<i64>,
    },
    /// Working out heights and lots on a thread of its own.
    Work(Arc<Progress>, Receiver<Result<Found, String>>),
    /// Making the building files on a thread of its own.
    Make(Arc<Progress>, Vec<Plot>, Receiver<Result<Vec<Option<String>>, String>>),
}

pub struct BlocksUi {
    pub open: bool,
    /// A zone was asked for instead (the app opens it in this window's place).
    pub swap: bool,
    map: Option<PathBuf>,
    picking: bool,
    /// Whether this window took the current left mouse press.
    held: bool,
    blocks: Vec<Block>,
    opt: Options,
    replace: bool,
    queue: VecDeque<DVec2>,
    job: Option<Job>,
    found: Option<Found>,
    status: Option<(String, bool)>,
    work_asked: bool,
    make_asked: bool,
}

impl Default for BlocksUi {
    fn default() -> Self {
        Self {
            open: false,
            swap: false,
            map: None,
            picking: false,
            held: false,
            blocks: Vec::new(),
            opt: Options::default(),
            replace: true,
            queue: VecDeque::new(),
            job: None,
            found: None,
            status: None,
            work_asked: false,
            make_asked: false,
        }
    }
}

impl BlocksUi {
    /// Opens or closes the window; opening leaves block picking active.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.picking = true;
        }
    }

    /// Closes the window, stops any pending or running job, and keeps picked blocks.
    pub fn close(&mut self) {
        self.open = false;
        self.picking = false;
        self.work_asked = false;
        self.make_asked = false;
        self.stop();
    }

    /// Esc: no more blocks are picked. Whether any were being.
    pub fn cancel(&mut self) -> bool {
        if !self.open || !self.picking {
            return false;
        }
        self.picking = false;
        true
    }

    fn busy(&self) -> bool {
        matches!(self.job, Some(Job::Read { .. } | Job::Work(..) | Job::Make(..)))
    }

    /// The left button went down on the map. Whether the window takes it.
    pub fn press(&mut self, p: Option<DVec3>) -> bool {
        if !self.open || !self.picking {
            return false;
        }
        self.held = true;
        if self.busy() {
            return true;
        }
        if let Some(p) = p {
            let q = p.truncate();
            if let Some(i) = self.blocks.iter().position(|b| b.holds(q)) {
                self.blocks.remove(i);
                self.found = None;
                self.status = None;
            } else {
                self.queue.push_back(q);
                self.status = None;
            }
        }
        true
    }

    /// The button came up. Whether the click was the window's.
    pub fn release(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }

    /// Picked block outlines (orange) and worked-out building footprints (light blue).
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &Camera, view: egui::Rect) {
        if !self.open || (self.blocks.is_empty() && self.found.is_none()) || !view.is_positive() {
            return;
        }
        let Some(doc) = ed.doc.as_ref() else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("block buildings"))).with_clip_rect(view);
        let at = |p: DVec2| crate::selection::project(cam, p.extend(doc.ground(p) + 0.3), view.width(), view.height()).map(|(x, y)| view.min + egui::vec2(x, y));
        let orange = Color32::from_rgb(255, 170, 40);
        for b in &self.blocks {
            let n = b.ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let (p0, p1) = (b.ring[i], b.ring[(i + 1) % n]);
                if let (Some(a), Some(c)) = (at(p0), at(p1)) {
                    painter.line_segment([a, c], Stroke::new(4.0, Color32::from_black_alpha(110)));
                    painter.line_segment([a, c], Stroke::new(2.0, orange));
                }
            }
        }
        if let Some(f) = &self.found {
            let blue = Color32::from_rgb(90, 200, 255);
            for plot in f.plots.iter().take(3000) {
                for r in &plot.house.rings {
                    let pts: Vec<_> = r.iter().filter_map(|p| at(*p + plot.at)).collect();
                    if pts.len() == r.len() && pts.iter().any(|p| view.contains(*p)) {
                        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, blue)));
                    }
                }
            }
        }
    }

    /// The window. `place`: where the map lies on the Earth. Whether the place's window is asked for.
    pub fn window(&mut self, ctx: &egui::Context, ed: &Editor, place: Option<Georef>) -> bool {
        let map = ed.doc.as_ref().map(|d| d.dir.clone());
        if map != self.map {
            self.stop();
            *self = BlocksUi {
                open: self.open,
                picking: self.open,
                held: self.held,
                opt: self.opt.clone(),
                replace: self.replace,
                map,
                ..Default::default()
            };
        }
        if !self.open {
            return false;
        }
        let mut open = true;
        let mut place_window = false;
        egui::Window::new(icons::labelled(Icon::Building, tr("Buildings of a zone…", "Здания участка…").trim_end_matches('…'))).id(egui::Id::new("building zone window")).open(&mut open).default_width(400.0).resizable(true).vscroll(true).show(ctx, |ui| {
            self.swap |= crate::ui_zone::how(ui, true, self.busy());
            if place.is_none() {
                ui.label(tr("The map has no place on the Earth yet, so all heights are guessed.", "The map has no place on the Earth yet, so all heights are guessed."));
                if ui.button(icons::labelled(Icon::Satellite, tr("Real place: satellite, terrain, OSM…", "Реальное место: спутник, рельеф, OSM…"))).clicked() {
                    place_window = true;
                }
                ui.separator();
            }
            let busy = self.busy();
            let looking = matches!(self.job, Some(Job::Pick(_) | Job::Find(_))) || !self.queue.is_empty();
            // 1. picking blocks
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new(icons::labelled(Icon::Polygon, tr("Pick blocks", "Pick blocks"))).selected(self.picking)).clicked() {
                    self.picking = !self.picking;
                }
                ui.label(format!("{} {}", tr("Blocks picked:", "Blocks picked:"), self.blocks.len()));
                if ui.add_enabled(!busy && !self.blocks.is_empty(), egui::Button::new(tr("Pick none", "Pick none"))).clicked() {
                    self.blocks.clear();
                    self.found = None;
                    self.status = None;
                }
            });
            if self.picking {
                ui.label(RichText::new(tr("Click inside a block to pick it, click it again to leave it out. A block is the ground its streets close in.", "Click inside a block to pick it, click it again to leave it out. A block is the ground its streets close in.")).color(pal().accent));
            }
            if looking {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Looking for the block…", "Looking for the block…"));
                });
            }
            ui.separator();
            // 2. options
            let before = (self.opt.clone(), self.replace);
            ui.add_enabled_ui(!busy, |ui| {
                ui.add(egui::Slider::new(&mut self.opt.middle, 3..=30).text(tr("storeys where the height is not known", "storeys where the height is not known"))).on_hover_text(tr("From two fewer to one more, each building its own", "From two fewer to one more, each building its own"));
                ui.add(egui::Slider::new(&mut self.opt.shops, 0..=100).suffix(" %").text(tr("shops with a roller shutter", "магазинов с рольставнями")));
                ui.add_enabled_ui(place.is_some(), |ui| {
                    crate::ui::check(ui, &mut self.opt.heights, tr("Google's estimated heights", "Высоты по оценке Google")).on_hover_text(tr("Heights Google estimated from satellite pictures, good to a metre or two. The first time in a region some ten megabytes are downloaded.", "Высоты, которые Google оценил по спутниковым снимкам, с точностью до метра-двух. В первый раз в регионе скачивается около десяти мегабайт."));
                });
                crate::ui::check(ui, &mut self.replace, tr("Replace the buildings made here", "Replace the buildings made here")).on_hover_text(tr("Those Open Agus made in these blocks are taken away. What you put by hand stays, and is built round.", "Those Open Agus made in these blocks are taken away. What you put by hand stays, and is built round."));
                ui.horizontal(|ui| {
                    ui.label(tr("Variation ", "Вариант "));
                    ui.add(egui::DragValue::new(&mut self.opt.seed));
                });
            });
            self.options_changed(&before);
            ui.separator();
            // 3. work out, then make
            match &self.job {
                Some(Job::Read { left, .. }) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} {left}", tr("Reading the installation's models", "Читаю модели установки")));
                    });
                }
                Some(Job::Work(p, _)) => {
                    let step = p.step.load(Ordering::Relaxed).min(2) + 1;
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} {step}/3", tr("Downloading…", "Скачивание…")));
                    });
                }
                Some(Job::Make(p, plots, _)) => {
                    let n = p.done.load(Ordering::Relaxed);
                    ui.add(egui::ProgressBar::new(n as f32 / plots.len().max(1) as f32).text(format!("{n} / {}", plots.len())));
                }
                _ => {}
            }
            if busy {
                if ui.button(tr("Cancel", "Отмена")).clicked() {
                    self.stop();
                }
                return;
            }
            let total_area: f64 = self.blocks.iter().map(Block::area).sum();
            let too_big = total_area > plan::LARGEST;
            if ui.add_enabled(!looking && !self.blocks.is_empty() && !too_big && self.found.is_none(), egui::Button::new(icons::labelled(Icon::Search, tr("Work out the buildings", "Work out the buildings")))).clicked() {
                self.work_asked = true;
            }
            if too_big {
                ui.colored_label(pal().error, tr("Too much at once: pick up to 1 km² of blocks.", "Too much at once: pick up to 1 km² of blocks."));
            }
            if let Some(f) = &self.found {
                egui::Grid::new("blocks found").num_columns(2).show(ui, |ui| {
                    let mut row = |name: &str, n: usize, strong: bool| {
                        let t = RichText::new(name);
                        ui.label(if strong { t.strong() } else { t });
                        ui.label(RichText::new(n.to_string()).strong());
                        ui.end_row();
                    };
                    row(tr("To be put", "Будет поставлено"), f.plots.len(), true);
                    row(tr("Google's estimated heights", "Высоты по оценке Google"), f.seen, false);
                    row(tr("Height guessed", "Высота по догадке"), f.guessed, false);
                    row(tr("Low buildings behind", "Low buildings behind"), f.yards, false);
                });
                if f.bare > 0 {
                    ui.colored_label(pal().accent, format!("{} {}", tr("Blocks with hardly anything built on them, a park perhaps:", "Blocks with hardly anything built on them, a park perhaps:"), f.bare));
                }
                if let Some(e) = &f.no_heights {
                    ui.weak(format!("{} ({e})", tr("Google's heights could not be had: usual heights are used.", "Высоты Google получить не удалось: взяты обычные высоты.")));
                }
                if ui.add_enabled(!looking && !f.plots.is_empty(), egui::Button::new(RichText::new(tr("Make the buildings (one undo step)", "Построить здания (один шаг отмены)")).strong())).clicked() {
                    self.make_asked = true;
                }
            }
            if let Some((s, bad)) = &self.status {
                if *bad {
                    ui.colored_label(pal().error, s);
                } else {
                    ui.label(s);
                }
            }
        });
        if !open {
            self.close();
        }
        place_window
    }

    fn options_changed(&mut self, before: &(Options, bool)) {
        if (&self.opt, self.replace) != (&before.0, before.1) {
            self.found = None;
        }
    }

    fn stop(&mut self) {
        self.queue.clear();
        if let Some(Job::Work(p, _) | Job::Make(p, _, _)) = self.job.take() {
            p.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Each frame: queued clicks are looked up, work is begun, finished jobs are taken in.
    pub fn tick(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>, roots: Option<&Roots>, place: Option<Georef>) {
        let (Some(assets), Some(roots)) = (assets, roots) else { return };
        let map = ed.doc.as_ref().and_then(|d| d.dir.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "Shared".into());
        if std::mem::take(&mut self.work_asked) {
            self.status = None;
            let skip = if self.replace { fill::replaced(ed, assets, &self.blocks) } else { HashSet::new() };
            self.job = Some(Job::Read { index: 0, left: 0, sites: Vec::with_capacity(self.blocks.len()), skip });
        }
        if std::mem::take(&mut self.make_asked) {
            if let Some(f) = self.found.take() {
                let (tx, rx) = channel();
                let p = Arc::new(Progress::default());
                let (r, m, q, c, plots) = (roots.clone(), map, p.clone(), ctx.clone(), f.plots.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(fill::make_all(&r, &m, &plots, &q).map_err(|e| e.to_string()));
                    c.request_repaint();
                });
                self.job = Some(Job::Make(p, f.plots, rx));
            }
        }
        if self.job.is_none() {
            if let Some(q) = self.queue.pop_front() {
                self.job = Some(Job::Pick(q));
            }
        }
        match &mut self.job {
            Some(Job::Pick(q)) => {
                let Some(doc) = ed.doc.as_ref() else {
                    self.job = None;
                    return;
                };
                let q = *q;
                let r = DVec2::splat(block::REACH + 20.0);
                assets.poll();
                if Site::unread(doc, assets, q - r, q + r) == 0 {
                    let site = Site::read(doc, assets, q - r, q + r);
                    let tiles: HashSet<(i32, i32)> = doc.tiles.keys().copied().collect();
                    let (tx, rx) = channel();
                    let c = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(block::find(&site, &|pt| tiles.contains(&tile_of(pt)), q));
                        c.request_repaint();
                    });
                    self.job = Some(Job::Find(rx));
                }
            }
            Some(Job::Find(rx)) => {
                if let Ok(res) = rx.try_recv() {
                    self.job = None;
                    match res {
                        Ok(b) => {
                            if !self.blocks.contains(&b) {
                                self.blocks.push(b);
                                self.found = None;
                            }
                        }
                        Err(Miss::Open) => self.status = Some((tr("No streets close that block: one is missing, or it is larger than 6 hectares.", "No streets close that block: one is missing, or it is larger than 6 hectares.").into(), true)),
                        Err(Miss::Street) => self.status = Some((tr("That is a street or a place off the map: click inside a block.", "That is a street or a place off the map: click inside a block.").into(), true)),
                        Err(Miss::Small) => self.status = Some((tr("That piece of ground is too small to build on.", "That piece of ground is too small to build on.").into(), true)),
                    }
                }
            }
            Some(Job::Read { index, left, sites, skip }) => {
                let Some(doc) = ed.doc.as_ref() else {
                    self.job = None;
                    return;
                };
                if *index >= self.blocks.len() {
                    let blocks = std::mem::take(sites);
                    let (tx, rx) = channel();
                    let p = Arc::new(Progress::default());
                    let (o, q, c) = (self.opt.clone(), p.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(fill::work(place.as_ref(), blocks, &o, &q));
                        c.request_repaint();
                    });
                    self.job = Some(Job::Work(p, rx));
                } else {
                    let b = &self.blocks[*index];
                    let (lo, hi) = b.bounds();
                    assets.poll();
                    *left = Site::unread(doc, assets, lo, hi);
                    if *left == 0 {
                        let site = if self.replace {
                            Site::read_without(doc, assets, lo, hi, skip)
                        } else {
                            Site::read(doc, assets, lo, hi)
                        };
                        sites.push((b.clone(), site));
                        *index += 1;
                    }
                }
            }
            Some(Job::Work(_, rx)) => {
                if let Ok(res) = rx.try_recv() {
                    self.job = None;
                    match res {
                        Ok(f) => self.found = Some(f),
                        Err(e) if e.is_empty() => {}
                        Err(e) => self.status = Some((format!("{} {e}", tr("The buildings could not be made:", "Здания не удалось построить:")), true)),
                    }
                }
            }
            Some(Job::Make(_, plots, rx)) => {
                if let Ok(res) = rx.try_recv() {
                    let plots = std::mem::take(plots);
                    self.job = None;
                    match res {
                        Ok(files) => {
                            let put = fill::put(ed, assets, roots, &self.blocks, &plots, &files, self.replace);
                            let mut text = format!("{} {}", tr("Buildings put:", "Зданий поставлено:"), put.built);
                            if put.replaced > 0 {
                                text.push_str(&format!("  ·  {} {}", tr("Buildings taken away:", "Buildings taken away:"), put.replaced));
                            }
                            if put.trees > 0 {
                                text.push_str(&format!("  ·  {} {}", tr("Trees taken away:", "Trees taken away:"), put.trees));
                            }
                            self.blocks.clear();
                            self.found = None;
                            self.status = Some((text.clone(), false));
                            ed.toast(text);
                        }
                        Err(e) => self.status = Some((format!("{} {e}", tr("The buildings could not be made:", "Здания не удалось построить:")), true)),
                    }
                }
            }
            None => {}
        }
        if self.job.is_some() || !self.queue.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
impl BlocksUi {
    /// The window as it is once blocks were worked out, to look at.
    pub fn sample() -> BlocksUi {
        let block = Block {
            ring: vec![DVec2::ZERO, DVec2::new(100.0, 0.0), DVec2::new(100.0, 80.0), DVec2::new(0.0, 80.0)],
            sides: vec![],
        };
        let found = Found { plots: vec![], seen: 18, guessed: 4, yards: 12, bare: 0, no_heights: None };
        BlocksUi { open: true, picking: true, blocks: vec![block], found: Some(found), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Option<DVec3> {
        Some(DVec3::new(x, y, 0.0))
    }

    fn sq(x: f64, y: f64, s: f64) -> Block {
        Block {
            ring: vec![DVec2::new(x, y), DVec2::new(x + s, y), DVec2::new(x + s, y + s), DVec2::new(x, y + s)],
            sides: vec![],
        }
    }

    #[test]
    fn closed_does_not_take_clicks_and_open_takes_both_press_and_release() {
        let mut ui = BlocksUi::default();
        assert!(!ui.press(p(5.0, 5.0)));
        assert!(!ui.release());
        ui.toggle();
        assert!(ui.open && ui.picking);
        assert!(ui.press(p(5.0, 5.0)));
        assert!(ui.release());
    }

    #[test]
    fn esc_stops_picking_and_keeps_blocks() {
        let mut ui = BlocksUi::default();
        ui.toggle();
        ui.blocks.push(sq(0.0, 0.0, 50.0));
        assert!(ui.cancel());
        assert!(!ui.picking);
        assert_eq!(ui.blocks.len(), 1);
        assert!(!ui.cancel());
    }

    #[test]
    fn click_inside_picked_block_removes_it() {
        let mut ui = BlocksUi::default();
        ui.toggle();
        ui.blocks.push(sq(0.0, 0.0, 50.0));
        ui.found = Some(Found::default());
        assert!(ui.press(p(25.0, 25.0)));
        assert!(ui.blocks.is_empty());
        assert!(ui.found.is_none());
    }

    #[test]
    fn release_without_press_is_not_taken_and_cancel_keeps_held_once() {
        let mut ui = BlocksUi::default();
        ui.toggle();
        assert!(!ui.release(), "release without press must not be taken");
        assert!(ui.press(p(5.0, 5.0)));
        assert!(ui.cancel());
        assert!(ui.release(), "release after press+cancel is taken once");
        assert!(!ui.release(), "second release is not taken");
    }

    #[test]
    fn close_stops_work_and_keeps_blocks() {
        let mut ui = BlocksUi::default();
        ui.toggle();
        ui.blocks.push(sq(0.0, 0.0, 50.0));
        let progress = Arc::new(Progress::default());
        let (_tx, rx) = channel();
        ui.job = Some(Job::Work(progress.clone(), rx));
        ui.work_asked = true;
        ui.make_asked = true;
        ui.close();
        assert!(!ui.open && !ui.picking);
        assert!(progress.stop.load(Ordering::Relaxed));
        assert!(ui.job.is_none());
        assert!(!ui.work_asked && !ui.make_asked);
        assert_eq!(ui.blocks.len(), 1);
    }

    #[test]
    fn changing_an_option_clears_found() {
        let mut ui = BlocksUi::sample();
        let before = (ui.opt.clone(), ui.replace);
        ui.options_changed(&before);
        assert!(ui.found.is_some(), "unchanged options keep found");

        ui.opt.middle = 15;
        ui.options_changed(&before);
        assert!(ui.found.is_none(), "changing an option clears found");

        ui.found = Some(Found::default());
        let before = (ui.opt.clone(), ui.replace);
        ui.replace = !ui.replace;
        ui.options_changed(&before);
        assert!(ui.found.is_none(), "changing replace clears found");
    }

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let (mut b, ed) = (BlocksUi::sample(), Editor::default());
        crate::editor::look_tests::look_ui(&format!("{out}/blocks.png"), 460, 620, |ctx| {
            b.window(ctx, &ed, Some(Georef::Local { at: DVec2::ZERO, lat: -34.6, lon: -58.6, rot: 0.0 }));
        });
    }
}
