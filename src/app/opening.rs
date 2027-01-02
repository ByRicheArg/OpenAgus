//! What takes its time read on a thread of its own, the window alive meanwhile: a map being
//! opened, an autosave brought back, the models of the real buildings written into the content
//! folder.

use std::sync::mpsc::{Receiver, TryRecvError};

use super::*;

/// A map read, and what is done to it before it is shown.
pub(super) struct Ready {
    pub(super) doc: Document,
    /// The boulevards of an earlier version written again.
    pub(super) regrown: Vec<String>,
    /// The junctions of earlier versions to be made again.
    pub(super) mend: Vec<String>,
}

impl Ready {
    /// All that needs only files (on a thread, where there is one).
    pub(super) fn of(mut doc: Document, roots: &Roots) -> Ready {
        let t = Instant::now();
        // (scaled copies of a name OMSI 2 does not read, made by an earlier openMapper)
        crate::scaled::renew_old_copies(roots, &mut doc);
        // (the asphalt of junctions made before 0.9.4, without the road's leaves and gutter)
        let pictures = omsi_cfg::resolve_path(&roots.content, &format!("Sceneryobjects\\openMapper\\{}\\texture", crate::junction::folder_name(&doc)));
        let n = crate::junction::renew_plain(&pictures);
        if n > 0 { log::info!("{n} pictures of junctions' asphalt made clean") }
        // (boulevards laid by an earlier version: the grass of their street's own footway)
        let types: std::collections::BTreeSet<String> = doc.tiles.values().flat_map(|t| t.tile.splines.iter()).map(|s| s.file.clone()).filter(|f| crate::boulevard::is_one(f)).collect();
        let regrown = crate::boulevard::regrown(roots, &types.into_iter().collect::<Vec<_>>());
        // (the crossings made before 0.9.25 had their trains sink to the ground)
        crate::level_crossing::raise_paths(roots, &doc);
        // (and before 0.9.27 a train stood at the end of its run until the next one)
        if crate::trains::let_them_go(&mut doc) > 0 { log::info!("the trains leave at the end of their run") }
        // (and before 0.9.29 wheels went through the garage entrances)
        if crate::driveway::rideable(&roots.content) > 0 { log::info!("the garage entrances are ridden on") }
        // (and before 0.9.30 the yards of the buses had a floor wheels sank into)
        doc.groups = crate::mapgroups::load(&doc.dir);
        if crate::landmarks::lay_floors(&mut doc) > 0 {
            log::info!("the yards of the buses got their floors");
            if let Err(e) = crate::landmarks::install(&roots.content) { log::warn!("the floors: {e}") }
            let _ = crate::mapgroups::save(&doc.dir, &doc.groups);
        }
        let mend = crate::cjunction::map::to_mend(roots, &doc);
        log::info!("the map's own files looked at in {:.1} s", t.elapsed().as_secs_f32());
        Ready { doc, regrown, mend }
    }
}

/// What is being opened.
enum What {
    Map(PathBuf),
    /// (said once it is there)
    Again(PathBuf, String),
    Autosave(Box<crate::doc::autosave::Meta>),
}

pub(super) struct Opening {
    what: What,
    came: Receiver<anyhow::Result<Ready>>,
    since: Instant,
}

/// The real buildings being written and read, and then put.
pub(super) struct Landing {
    came: Option<Receiver<anyhow::Result<Vec<PathBuf>>>>,
    put: bool,
    round: bool,
    since: Instant,
}

/// Checks without a person at the screen count on the map being there at once.
fn at_once() -> bool {
    std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("OPENMAPPER_")) && std::env::var_os("OPENMAPPER_ASIDE").is_none()
}

/// `work` done on a thread; one that panics is an error like another.
fn aside<T: Send + 'static>(work: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Receiver<anyhow::Result<T>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let job = move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err(anyhow::anyhow!("see the log")));
        let _ = tx.send(r);
    };
    if at_once() { job() } else { std::thread::spawn(job); }
    rx
}

impl App {
    pub(super) fn open_map(&mut self, cfg: &Path) {
        self.open_saying(cfg, None);
    }

    /// The map opened (again), `say` said when it is there.
    pub(super) fn open_saying(&mut self, cfg: &Path, say: Option<String>) {
        let Some(roots) = self.roots.clone() else { return };
        // (what was open is saved or its changes were dropped; an autosave of an earlier
        // session still offered is not this map's)
        if self.ed.doc.is_some() && self.recover.is_none() {
            crate::doc::autosave::clear(&roots.content);
        }
        // (what other programs wrote since is read: openOMSI's listings of folders start afresh)
        omsi_cfg::content_changed();
        // an installation's map that openMapper saved is edited as its copy in the content
        // folder; what OMSI 2's editor changed in the installation's since is offered then
        let copy = crate::doc::sync::copy_of(&roots, cfg);
        if copy.is_some() {
            self.ed.toast(tr("Opened Open Agus's copy of this map in the content folder (the OMSI 2 folder's own is never written)", "Открыта копия этой карты Open Agus в папке контента (карта в папке OMSI 2 не изменяется)"));
        }
        let cfg = copy.unwrap_or_else(|| cfg.to_path_buf());
        let what = match say {
            Some(s) => What::Again(cfg.clone(), s),
            None => What::Map(cfg.clone()),
        };
        self.start_opening(what, move || Ok(Ready::of(Document::load(&roots, &cfg, |_| {})?, &roots)));
    }

    /// Bring an autosave's changes back (or drop them).
    pub(super) fn recover_autosave(&mut self, yes: bool, meta: &crate::doc::autosave::Meta) {
        let Some(roots) = self.roots.clone() else { return };
        if !yes {
            crate::doc::autosave::drop_found(meta);
            return;
        }
        let m = meta.clone();
        self.start_opening(What::Autosave(Box::new(meta.clone())), move || Ok(Ready::of(crate::doc::autosave::restore(&roots, &m)?, &roots)));
    }

    fn start_opening(&mut self, what: What, work: impl FnOnce() -> anyhow::Result<Ready> + Send + 'static) {
        // (nothing is pressed while it comes: what was held is let go of)
        (self.keys, self.mouse.left, self.mouse.right, self.mouse.middle) = (Keys::default(), false, false, false);
        self.coming = Some(Opening { what, came: aside(work), since: Instant::now() });
        self.opening_on();
    }

    /// The map shown once it is read (every frame).
    pub(super) fn opening_on(&mut self) {
        let Some(o) = &self.coming else { return };
        let got = match o.came.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("see the log")),
        };
        let Some(Opening { what, since, .. }) = self.coming.take() else { return };
        let read = since.elapsed().as_secs_f32();
        let t = Instant::now();
        crate::logging::busy("showing the map");
        match (got, what) {
            (Ok(r), What::Autosave(meta)) => {
                // (this openMapper's own from now on: cleared when the map is saved)
                if let Some(roots) = &self.roots { crate::doc::autosave::adopt(&roots.content, &meta) }
                self.after_open(r);
                self.ed.toast(tr("The unsaved changes are back. Save to keep them.", "Несохранённые изменения возвращены. Сохраните, чтобы оставить их."));
            }
            (Ok(r), what) => {
                if let What::Map(cfg) | What::Again(cfg, _) = &what { self.prefs.push_recent(cfg) }
                self.ui.vcs.map_opened(&r.doc, &self.collab.name);
                self.after_open(r);
                if let What::Again(_, say) = what { self.ed.toast(say) }
            }
            // (left where it was found: it is offered again the next time)
            (Err(e), What::Autosave(_)) => self.ed.error(format!("{}: {e}", tr("Could not restore the changes", "Не удалось вернуть изменения"))),
            (Err(e), _) => self.ed.error(format!("{}: {e}", tr("Could not open the map", "Не удалось открыть карту"))),
        }
        crate::logging::busy("");
        log::info!("the map read in {read:.1} s, put up in {:.1} s", t.elapsed().as_secs_f32());
    }

    /// The word that a map is being opened, over everything.
    pub(super) fn opening_window(&self, ctx: &egui::Context) {
        let Some(o) = &self.coming else { return };
        let all = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("opening dim"))).rect_filled(all, 0.0, egui::Color32::from_black_alpha(110));
        egui::Window::new("opening").title_bar(false).resizable(false).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match &o.what {
                    What::Autosave(_) => tr("Bringing the unsaved changes back…", "Bringing the unsaved changes back…"),
                    _ => tr("Opening the map…", "Opening the map…"),
                });
                let s = o.since.elapsed().as_secs();
                if s >= 3 { ui.weak(format!("{s} s")); }
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    /// The real buildings (or the street of Texalar's roundabout): their models first.
    pub(super) fn land(&mut self, put: bool, round: bool) {
        let Some(roots) = self.roots.clone() else { return };
        if self.landing.is_some() { return }
        self.landing = Some(Landing { came: Some(aside(move || crate::landmarks::install(&roots.content))), put, round, since: Instant::now() });
        self.landing_on();
    }

    /// The next of it (every frame): written, then read, then put.
    pub(super) fn landing_on(&mut self) {
        let (Some(l), Some(roots)) = (self.landing.as_mut(), self.roots.clone()) else { return };
        if let Some(rx) = &l.came {
            let got = match rx.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("see the log")),
            };
            l.came = None;
            match got {
                Err(e) => {
                    self.landing = None;
                    return self.ed.toast(format!("{e:#}"));
                }
                Ok(files) => {
                    for f in files {
                        self.lib.add_file(&roots.content, &f, crate::library::Kind::Object);
                    }
                }
            }
        }
        let (put, round) = (l.put, l.round);
        if !put {
            self.landing = None;
            return;
        }
        let Some(geo) = self.geo.georef() else {
            self.landing = None;
            self.geo.open = true;
            return self.ed.toast(tr("The map has no place on the Earth yet: find it here first, or put each piece with a click", "The map has no place on the Earth yet: find it here first, or put each piece with a click"));
        };
        let Some(a) = self.assets.as_mut() else { return self.landing = None };
        if !round && !crate::landmarks::ready(a) && l.since.elapsed().as_secs() < 60 && !at_once() { return }
        self.landing = None;
        if round {
            let done = crate::landmarks::texalar_street(&mut self.ed, a, geo);
            self.lib.add_file(&roots.content, &omsi_cfg::resolve_path(&roots.content, &crate::landmarks::ring_file()), crate::library::Kind::Spline);
            return self.ed.toast(match done {
                Some(true) => tr("Street of the roundabout laid: draw your streets up to it and they join by themselves", "Street of the roundabout laid: draw your streets up to it and they join by themselves"),
                Some(false) => tr("The street of the roundabout lies there already", "The street of the roundabout lies there already"),
                None => tr("The map has no tiles where the roundabout of Texalar is: add them first", "The map has no tiles where the roundabout of Texalar is: add them first"),
            });
        }
        let r = crate::landmarks::put_all(&mut self.ed, a, geo);
        self.ed.toast(crate::landmarks::say(&r));
    }

    /// The word that the buildings are being read.
    pub(super) fn landing_window(&self, ctx: &egui::Context) {
        if self.landing.is_none() { return }
        egui::Window::new("landing").title_bar(false).resizable(false).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -60.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Reading the models of the buildings…", "Reading the models of the buildings…"));
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}
