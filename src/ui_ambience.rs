//! "Buses of the AI": the real lines that run through the map, to choose from, and the bus
//! each goes with, taken from those installed and made light (see [`crate::light_copy`] and
//! [`crate::ambience`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::Receiver;

use egui::RichText;
use glam::DVec2;

use crate::ambience::{self, Ask, Made, Real};
use crate::assets::Assets;
use crate::bus_routes::{known, Way};
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::light_copy::Saved;
use crate::theme::pal;
use crate::traffic::catalogue::Item;
use crate::ui::check;

/// A bus and which of its paints.
type Bus = (String, Option<usize>);
type Copies = Vec<(Bus, Result<(String, Saved), String>)>;
type Lines = BTreeMap<String, (String, Vec<Real>)>;

#[derive(Default)]
pub struct AmbienceUi {
    pub open: bool,
    /// The tracks loaded in the window of GPS tracks: lines of the person's own.
    pub tracks: Vec<crate::trace::Trace>,
    /// That window is asked for.
    pub want_tracks: bool,
    /// The lines through the map: name, company, ways; and for which map they were looked up.
    here: Option<(u64, Lines)>,
    chosen: BTreeSet<String>,
    find: String,
    fleet: Option<Vec<Item>>,
    find_bus: String,
    /// The buses for all lines, and those of a line of its own: they take turns.
    buses: Vec<Bus>,
    own: BTreeMap<String, Vec<Bus>>,
    paints: BTreeMap<String, Vec<String>>,
    no_stops: bool,
    /// The buses go as they are installed, with all they have.
    whole: bool,
    every: f32,
    /// At least one every so many minutes (0: as they really run).
    least: f32,
    often: bool,
    /// What the stops put are, and the stops that the installation has: their files and names.
    stop: crate::ambience::StopLook,
    find_stop: String,
    making: Option<Receiver<Copies>>,
    /// The lines being put: their stops, a way a frame, and then their ways beside the window.
    work: Option<ambience::Work>,
    job: Option<Receiver<ambience::Done>>,
    at: (usize, usize),
    made: Option<Made>,
    saved: Vec<(String, Saved)>,
    error: Option<String>,
}

/// The buses installed as far as they are known, and whether all of them have been read.
#[derive(Default, Clone)]
struct Found { list: std::sync::Arc<Vec<Item>>, all: bool, going: bool }

static KNOWN: std::sync::Mutex<BTreeMap<std::path::PathBuf, Found>> = std::sync::Mutex::new(BTreeMap::new());

/// The list without waiting, and whether it is whole: it is read on a thread of its own (an
/// installation has thousands of files among its vehicles), the folders first, so that every bus
/// can be chosen at once, then what each calls itself.
fn fleet_soon(roots: &Roots) -> (std::sync::Arc<Vec<Item>>, bool) {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let k = known.entry(roots.content.clone()).or_default();
    if !k.all && !k.going {
        k.going = true;
        let roots = roots.clone();
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let say = |list: Vec<Item>, all: bool| {
                if let Some(k) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&roots.content) { (k.list, k.all, k.going) = (std::sync::Arc::new(list), all, !all) }
            };
            let all = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut all = installed(&roots);
                say(listed(&all), false);
                log::info!("{} buses installed in {} and {}, found in {:.1} s", all.len(), roots.content.display(), roots.omsi.display(), t.elapsed().as_secs_f32());
                for (i, p) in &mut all {
                    if let Some(name) = crate::traffic::catalogue::name(p) { i.name = name }
                }
                listed(&all)
            })).unwrap_or_else(|_| own_bus());
            log::info!("{} buses read in {:.1} s", all.len(), t.elapsed().as_secs_f32());
            say(all, true);
        });
    }
    (k.list.clone(), k.all)
}

/// The installed buses other than the light copies.
fn installed(roots: &Roots) -> Vec<(Item, std::path::PathBuf)> {
    let own = crate::light_copy::FOLDER.to_lowercase();
    crate::traffic::catalogue::buses(&[roots.content.clone(), roots.omsi.clone()]).into_iter().filter(|v| !v.0.rel.to_lowercase().starts_with(&own)).collect()
}

/// The program's own first, then those installed by name.
fn listed(all: &[(Item, std::path::PathBuf)]) -> Vec<Item> {
    let mut v: Vec<Item> = all.iter().map(|i| i.0.clone()).collect();
    v.sort_by_cached_key(|i| (i.name.to_lowercase(), i.rel.to_lowercase()));
    let mut out = own_bus();
    out.extend(v);
    out
}

/// The one that comes with the program.
pub fn own_bus() -> Vec<Item> {
    vec![Item { rel: crate::ugarte::REL.into(), name: crate::ugarte::NAME.into() }]
}

/// The list kept in `kept` once all is read; until then those known so far, with a word that they
/// are being looked for. Under it how many there are, and a button to look again (a bus installed
/// with the program open).
pub fn fleet_now(ui: &mut egui::Ui, kept: &mut Option<Vec<Item>>, roots: &Roots) -> Vec<Item> {
    if let Some(k) = kept.as_ref() {
        let n = k.len().saturating_sub(1);
        let mut again = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} {n}", tr("Installed buses:", "Installed buses:"))).small().color(pal().text_dim)).on_hover_text(format!("{}\n{}", roots.omsi.join("Vehicles").display(), roots.content.join("Vehicles").display()));
            again = ui.small_button(tr("Look again", "Look again")).on_hover_text(tr("For a bus installed just now", "For a bus installed just now")).clicked();
        });
        if !again { return k.clone() }
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).remove(&roots.content);
        *kept = None;
    }
    let (list, all) = fleet_soon(roots);
    if all { *kept = Some(list.to_vec()) }
    if !all {
        ui.horizontal(|ui| { ui.spinner(); ui.label(if list.is_empty() { tr("Looking for the buses installed…", "Looking for the buses installed…") } else { tr("Reading the buses' names…", "Reading the buses' names…") }); });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    if list.is_empty() { own_bus() } else { list.to_vec() }
}

/// The buses to choose from: the one that comes with the program and those installed. (Reads
/// them all: the windows take them from [`fleet_now`].)
#[cfg(test)]
pub fn fleet(roots: &Roots) -> Vec<Item> {
    let mut all = installed(roots);
    for (i, p) in &mut all { if let Some(n) = crate::traffic::catalogue::name(p) { i.name = n } }
    listed(&all)
}

fn boxes(ed: &Editor, g: &Georef) -> Vec<[f64; 4]> {
    let Some(doc) = ed.doc.as_ref() else { return Vec::new() };
    let size = crate::doc::tile_size();
    crate::bus_lines::boxes(&doc.tiles.keys().copied().collect::<Vec<_>>(), 10).iter().map(|b| {
        let (lo, hi) = (crate::doc::tile_origin((b[0], b[1])), crate::doc::tile_origin((b[2], b[3])) + DVec2::splat(size));
        [lo, hi, DVec2::new(lo.x, hi.y), DVec2::new(hi.x, lo.y)].iter().map(|c| g.lat_lon(*c)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (la, lo)| [b[0].min(la), b[1].min(lo), b[2].max(la), b[3].max(lo)])
    }).collect()
}

/// The buses with these words in their name or path, by the folder they lie in: the program's own
/// first, then by what is read on the line.
fn by_folder<'a>(fleet: &'a [Item], words: &[String]) -> Vec<(String, Vec<&'a Item>)> {
    let mut out: BTreeMap<String, (String, Vec<&Item>)> = BTreeMap::new();
    for i in fleet.iter().filter(|i| { let t = format!("{} {}", i.name, i.rel).to_lowercase(); words.iter().all(|w| t.contains(w)) }) {
        let folder = i.rel.split(['\\', '/']).nth(1).unwrap_or("").to_string();
        out.entry(folder.to_lowercase()).or_insert_with(|| (folder.replace('_', " "), Vec::new())).1.push(i);
    }
    let mut out: Vec<_> = out.into_values().collect();
    out.sort_by_cached_key(|g| (g.1[0].rel != crate::ugarte::REL, if g.1.len() == 1 { g.1[0].name.to_lowercase() } else { g.0.to_lowercase() }));
    out
}

/// A list of buses to choose one of. What was chosen, if anything was (None in it: none).
pub fn bus_box(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, fleet: &[Item], find: &mut String, now: Option<&Bus>, none: &str) -> Option<Option<String>> {
    let shown = now.and_then(|b| fleet.iter().find(|i| i.rel == b.0)).map_or(none.to_string(), |i| i.name.clone());
    let mut got = None;
    // (a click in the search field must not shut the list)
    egui::ComboBox::from_id_salt(salt).selected_text(shown).width(250.0).height(360.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        let field = ui.add(egui::TextEdit::singleline(find).hint_text(tr("Search", "Поиск")).desired_width(f32::INFINITY));
        // (what is typed goes there at once)
        if ui.ctx().memory(|m| m.focused()).is_none() { field.request_focus() }
        if ui.selectable_label(now.is_none(), none).clicked() { got = Some(None); ui.close() }
        let mut one = |ui: &mut egui::Ui, i: &Item, name: &str| {
            if ui.selectable_label(now.is_some_and(|b| b.0 == i.rel), name).on_hover_text(&i.rel).clicked() {
                got = Some(Some(i.rel.clone()));
                ui.close();
            }
        };
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        // (one line for each folder: some hold forty of the same bus)
        for g in by_folder(fleet, &words) {
            if let [i] = g.1[..] { one(ui, i, &i.name); continue }
            egui::CollapsingHeader::new(format!("{} ({})", g.0, g.1.len())).id_salt(&g.0).open((!words.is_empty() && g.1.len() <= 12).then_some(true)).show(ui, |ui| for i in &g.1 { one(ui, i, &i.name) });
        }
    });
    got
}

/// The paints of a bus.
pub fn paint_box(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, list: &[String], b: &mut Bus) {
    if list.is_empty() { return }
    egui::ComboBox::from_id_salt(salt).selected_text(b.1.and_then(|i| list.get(i)).map_or(tr("Its own paint", "Its own paint"), |s| s.as_str())).height(320.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut b.1, None, tr("Its own paint", "Its own paint"));
        for (i, n) in list.iter().enumerate() { ui.selectable_value(&mut b.1, Some(i), n); }
    });
}

/// What a list of buses is chosen from.
pub struct Kit<'a> {
    pub fleet: &'a [Item],
    pub find: &'a mut String,
    pub paints: &'a mut BTreeMap<String, Vec<String>>,
    pub roots: &'a Roots,
}

/// Buses with their paints, one below the other, and a button for one more; at least `least`.
/// `line`: whose they are, for its paint.
pub fn bus_list(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug + Copy, list: &mut Vec<Bus>, kit: &mut Kit, line: Option<&str>, least: usize) {
    let mut gone = None;
    let many = list.len() > least;
    for (i, b) in list.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if let Some(Some(f)) = bus_box(ui, (salt, i), kit.fleet, kit.find, Some(b), tr("Choose a bus", "Choose a bus")) {
                let p = line.and_then(|n| crate::light_copy::paint_of(kit.paints.get(&f)?, n));
                *b = (f, p);
            }
            if !kit.paints.contains_key(&b.0) {
                match crate::light_copy::paints_soon(kit.roots, &b.0) {
                    Some(p) => {
                        // (the line's, now that they are known)
                        if b.1.is_none() { b.1 = line.and_then(|n| crate::light_copy::paint_of(&p, n)) }
                        kit.paints.insert(b.0.clone(), p);
                    }
                    None => {
                        ui.spinner();
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
            }
            if let Some(paints) = kit.paints.get(&b.0) { paint_box(ui, (salt, i, "paint"), paints, b); }
            if many && ui.button(Icon::Close.text(14.0)).on_hover_text(tr("Take it off the list", "Take it off the list")).clicked() { gone = Some(i) }
        });
    }
    if let Some(i) = gone { list.remove(i); }
    if list.len() < 12 && ui.button(icons::labelled(Icon::Add, tr("Another one, mixed in", "Another one, mixed in"))).clicked() {
        // (the last one's next paint)
        let (f, p) = list.last().cloned().unwrap_or((crate::ugarte::REL.into(), None));
        let n = kit.paints.get(&f).map_or(0, Vec::len);
        list.push((f, p.map(|p| (p + 1) % n.max(1)).or((n > 0).then_some(0))));
    }
}

impl AmbienceUi {
    /// The buses line `n` goes with: its own or those for all, in the line's paint where they
    /// have it.
    fn buses_of(&self, n: &str) -> Vec<Bus> {
        if let Some(b) = self.own.get(n).filter(|b| !b.is_empty()) { return b.clone() }
        self.buses.iter().map(|(f, p)| (f.clone(), p.or_else(|| crate::light_copy::paint_of(self.paints.get(f)?, n)))).collect()
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// The next piece of putting the lines on the map: the window draws between them.
    fn on(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>) {
        use std::sync::mpsc::TryRecvError;
        if self.work.as_ref().is_some_and(|w| !w.is_of(ed)) { (self.work, self.job) = (None, None) }
        if self.work.is_none() { return }
        ctx.request_repaint();
        let done = match self.job.as_ref().map(|j| j.try_recv()) {
            Some(Ok(d)) => Some(d),
            Some(Err(TryRecvError::Empty)) => return,
            Some(Err(TryRecvError::Disconnected)) => None,
            None => {
                let (Some(w), Some(a)) = (self.work.as_mut(), assets) else { return };
                if w.stops(ed, a) { self.at = w.at(); return }
                if let Some(job) = w.job(ed, &a.roots()) {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.job = Some(rx);
                    std::thread::spawn(move || { let _ = tx.send(job.run()); });
                    return;
                }
                None
            }
        };
        self.job = None;
        self.made = self.work.take().map(|w| w.end(ed, done));
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, assets: Option<&mut Assets>, roots: Option<&Roots>, lib: Option<&crate::library::Library>, georef: Option<Georef>) {
        if !self.open { return self.on(ctx, ed, assets) }
        if self.every < 1.0 { self.every = 12.0 }
        if self.least < 1.0 { self.least = 6.0 }
        let mut open = true;
        let mut go = false;
        let mut gone: Option<(String, bool)> = None;
        egui::Window::new(icons::labelled(Icon::Bus, tr("Buses of the AI", "Buses of the AI"))).id(egui::Id::new("ambience window")).open(&mut open).default_width(520.0).default_height(560.0).show(ctx, |ui| {
            let (Some(g), Some(roots)) = (georef.as_ref(), roots) else {
                ui.label(tr("The map needs its place on the Earth: set it in Map > Real place", "The map needs its place on the Earth: set it in Map > Real place"));
                return;
            };
            let loaded = self.tracks.iter().fold(self.tracks.len() as u64, |h, t| h.wrapping_mul(31).wrapping_add(t.points.len() as u64 + t.stops.len() as u64));
            let key = loaded.wrapping_mul(0x1000_0000_01b3) ^ ed.doc.as_ref().map_or(0, |d| d.tiles.keys().fold(g.stamp(), |h, k| h.wrapping_add((((k.0 as u32 as u64) << 32) | k.1 as u32 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15))));
            if self.here.as_ref().is_none_or(|h| h.0 != key) {
                let b = boxes(ed, g);
                let mut all: Lines = BTreeMap::new();
                for w in known().ways.iter().filter(|w| w.through(&b)) {
                    all.entry(ambience::name(w)).or_insert_with(|| (w.company.clone(), Vec::new())).1.push(Real::known(w));
                }
                // (one of a known line's number is another way of doing it: named apart)
                for t in &self.tracks {
                    let Some((w, stops)) = Way::of_track(t).filter(|(w, _)| w.through(&b)) else { continue };
                    let name = format!("{} GPS", ambience::name(&w));
                    all.entry(name.clone()).or_insert_with(|| (t.name.clone(), Vec::new())).1.push(Real { way: std::sync::Arc::new(Way { line: name, ..w }), stops: std::sync::Arc::new(stops) });
                }
                self.here = Some((key, all));
            }
            let fleet = fleet_now(ui, &mut self.fleet, roots);
            // (the one that comes with the program, until another is chosen)
            if self.buses.is_empty() && !fleet.is_empty() { self.buses.push((fleet[0].rel.clone(), None)) }
            ui.label(RichText::new(tr("Real lines that run through your map: their track, their stops and their departures. The buses are the one that comes with Open Agus or any that you have installed.", "Real lines that run through your map: their track, their stops and their departures. The buses are the one that comes with Open Agus or any that you have installed.")).color(pal().text_dim));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("1. The buses", "1. The buses")).strong());
            let mut kit = Kit { fleet: &fleet, find: &mut self.find_bus, paints: &mut self.paints, roots };
            bus_list(ui, "ambience all", &mut self.buses, &mut kit, None, 1);
            if self.buses.iter().chain(self.own.values().flatten()).any(|b| b.0 == crate::ugarte::REL) {
                ui.label(RichText::new(tr("Bus made by El Rishe (Riche). Paints: Lucas Aranda (110 and 582), Santino Giupponi (126 and Empresa Línea 216), Juan Abramowitz (105).", "Bus made by El Rishe (Riche). Paints: Lucas Aranda (110 and 582), Santino Giupponi (126 and Empresa Línea 216), Juan Abramowitz (105).")).small().color(pal().text_dim));
            }
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.whole, false, tr("Light copy", "Light copy")).on_hover_text(tr("Its model as it is seen from outside, with black windows and without its inside, its scripts or its sounds. The bus installed is not touched.", "Its model as it is seen from outside, with black windows and without its inside, its scripts or its sounds. The bus installed is not touched."));
                ui.radio_value(&mut self.whole, true, tr("Whole, as it is installed", "Whole, as it is installed")).on_hover_text(tr("With its inside, its lights and its sounds: every bus of the AI costs what the one you drive does", "With its inside, its lights and its sounds: every bus of the AI costs what the one you drive does"));
            });
            ui.label(RichText::new(tr("Each line takes the paint that has its number, if the bus has one.", "Each line takes the paint that has its number, if the bus has one.")).small().color(pal().text_dim));
            ui.add_space(6.0);
            let mut start: Option<String> = None;
            let lines = &self.here.as_ref().unwrap().1;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} ({})", tr("2. The lines", "2. The lines"), lines.len())).strong());
                ui.add(egui::TextEdit::singleline(&mut self.find).hint_text(tr("Number or company", "Number or company")).desired_width(150.0));
                if ui.button(tr("All", "Все")).clicked() { self.chosen = lines.keys().cloned().collect() }
                if ui.button(tr("None", "Нет")).clicked() { self.chosen.clear() }
                if ui.button(tr("A track of mine…", "A track of mine…")).on_hover_text(tr("Load a GPS file there, or find a line: it appears in this list with GPS after its name", "Load a GPS file there, or find a line: it appears in this list with GPS after its name")).clicked() { self.want_tracks = true }
            });
            let has: BTreeSet<String> = ed.doc.as_ref().map(|d| d.timetable.lines.iter().map(|l| l.name.to_lowercase()).collect()).unwrap_or_default();
            egui::ScrollArea::vertical().max_height(230.0).auto_shrink([false, true]).show(ui, |ui| {
                if lines.is_empty() { ui.label(tr("None of the lines known runs through this map", "None of the lines known runs through this map")); }
                let find = self.find.to_lowercase();
                for (n, (company, ways)) in lines.iter().filter(|(n, l)| find.is_empty() || n.to_lowercase().starts_with(&find) || l.0.to_lowercase().contains(&find)) {
                    ui.horizontal(|ui| {
                        let mut on = self.chosen.contains(n);
                        let tip = ways.iter().map(|w| format!("{} → {} ({})", w.way.from, w.way.to, w.stops.len())).collect::<Vec<_>>().join("\n");
                        if check(ui, &mut on, n.as_str()).on_hover_text(tip).changed() { if on { self.chosen.insert(n.clone()); } else { self.chosen.remove(n); } }
                        if on {
                            let own = self.own.get(n).is_some_and(|b| !b.is_empty());
                            if !own {
                                ui.label(RichText::new(tr("the buses chosen above", "the buses chosen above")).small().color(pal().text_dim));
                                if ui.button(tr("Its own…", "Its own…")).on_hover_text(tr("This line with buses of its own: one or several, mixed", "This line with buses of its own: one or several, mixed")).clicked() { start = Some(n.clone()) }
                            } else if ui.button(tr("The ones above", "The ones above")).clicked() { start = Some(String::new()); self.own.remove(n); }
                        } else {
                            ui.label(RichText::new(company).small().color(pal().text_dim));
                        }
                        if has.contains(&n.to_lowercase()) { ui.label(RichText::new(tr("on the map already", "on the map already")).small().color(pal().warn)).on_hover_text(tr("Its track and its times stay as they are: only its buses are changed", "Its track and its times stay as they are: only its buses are changed")); }
                    });
                    if self.chosen.contains(n) && let Some(own) = self.own.get_mut(n).filter(|b| !b.is_empty()) {
                        let mut kit = Kit { fleet: &fleet, find: &mut self.find_bus, paints: &mut self.paints, roots };
                        ui.indent(("ambience own", n), |ui| bus_list(ui, ("ambience of", n), own, &mut kit, Some(n), 1));
                    }
                }
            });
            if let Some(n) = start.filter(|n| !n.is_empty()) { let b = self.buses_of(&n); self.own.insert(n, b); }
            ui.add_space(6.0);
            let mut stops = !self.no_stops;
            if check(ui, &mut stops, tr("Put the stops the map lacks", "Put the stops the map lacks")).changed() { self.no_stops = !stops }
            if stops { stop_choice(ui, &mut self.stop, &mut self.find_stop, lib); }
            ui.horizontal(|ui| {
                ui.label(tr("Where the real departures are not known, every", "Where the real departures are not known, every"));
                ui.add(egui::DragValue::new(&mut self.every).range(2.0..=120.0).suffix(" min"));
            });
            ui.horizontal(|ui| {
                check(ui, &mut self.often, tr("More often than they really run: one at least every", "More often than they really run: one at least every")).on_hover_text(tr("A line that goes by every twenty minutes and has only some blocks on the map is hardly ever seen. Also for the lines that are on the map already", "A line that goes by every twenty minutes and has only some blocks on the map is hardly ever seen. Also for the lines that are on the map already"));
                ui.add_enabled(self.often, egui::DragValue::new(&mut self.least).range(2.0..=60.0).suffix(" min"));
            });
            ui.add_space(4.0);
            let ready = !self.chosen.is_empty() && !self.buses.is_empty();
            if self.making.is_some() || self.work.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if self.making.is_some() { tr("Making the light copies of the buses…", "Making the light copies of the buses…").to_string() } else if self.job.is_some() { tr("Finding their way along the streets…", "Finding their way along the streets…").to_string() } else { format!("{} {}/{}", tr("Putting their stops:", "Putting their stops:"), self.at.0, self.at.1) });
                });
            } else {
                go = ui.add_enabled(ready && assets.is_some(), egui::Button::new(icons::labelled(Icon::Bus, tr("Put them on the map", "Put them on the map")))).clicked();
            }
            let there = ed.doc.as_ref().map(ambience::there).unwrap_or_default();
            if !there.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{} ({})", tr("On the map now", "On the map now"), there.len())).strong());
                egui::ScrollArea::vertical().id_salt("ambience there").max_height(110.0).show(ui, |ui| for (l, n) in &there {
                    ui.horizontal(|ui| {
                        ui.label(l.as_str());
                        ui.label(RichText::new(format!("{n} {}", tr("departures", "отправлений"))).small().color(pal().text_dim));
                        if ui.button(icons::labelled(Icon::Delete, tr("Take away", "Take away"))).on_hover_text(tr("The line, its departures and its buses; its stops stay", "The line, its departures and its buses; its stops stay")).clicked() { gone = Some((l.clone(), false)) }
                        if ui.button(tr("With its stops", "With its stops")).on_hover_text(tr("Its stops too, but for those that another line serves", "Its stops too, but for those that another line serves")).clicked() { gone = Some((l.clone(), true)) }
                    });
                });
            }
            for (n, s) in &self.saved {
                ui.label(RichText::new(format!("{n}: {} → {} {}, {:.0} → {:.0} MB", s.triangles.0, s.triangles.1, tr("triangles", "треугольников"), s.pictures.0 as f64 / 1e6, s.pictures.1 as f64 / 1e6)).small().color(pal().text_dim));
            }
            if let Some(e) = &self.error { ui.colored_label(pal().error, e); }
            if let Some(m) = &self.made {
                if !m.changed.is_empty() { ui.colored_label(pal().ok, format!("{} {}", tr("Lines that were there, with their buses changed:", "Lines that were there, with their buses changed:"), m.changed.join(", "))); }
                if m.ways > 0 || m.changed.is_empty() { ui.colored_label(if m.ways > 0 { pal().ok } else { pal().error }, format!("{} {}   {} {}   {} {}", tr("Lines:", "Линии:"), m.lines.len(), tr("ways:", "ways:"), m.ways, tr("stops put:", "stops put:"), m.stops)); }
                if !m.not.is_empty() {
                    egui::CollapsingHeader::new(format!("{} {}", tr("Not put:", "Not put:"), m.not.len())).show(ui, |ui| for (n, why) in &m.not { ui.label(RichText::new(format!("{n}: {why}")).small()); });
                }
            }
        });
        self.open = open;
        if let Some((l, stops)) = gone { ambience::remove(ed, &l, stops); self.made = None }
        if go && let Some(roots) = roots.cloned() {
            let want: BTreeSet<Bus> = self.chosen.iter().flat_map(|n| self.buses_of(n)).collect();
            let whole = self.whole;
            let (tx, rx) = std::sync::mpsc::channel();
            (self.making, self.made, self.error) = (Some(rx), None, None);
            self.saved.clear();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(want.into_iter().map(|b| { let r = if whole && b.0 != crate::ugarte::REL { Ok((b.0.clone(), Saved::default())) } else { crate::light_copy::vehicle(&roots, &b.0, b.1) }; (b, r) }).collect());
                ctx.request_repaint();
            });
        }
        let step = assets;
        let got = self.making.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(got) = got {
            self.making = None;
            let mut of: BTreeMap<Bus, (String, String)> = BTreeMap::new();
            for (b, r) in got {
                match r {
                    Ok((f, s)) => {
                        if s.triangles.0 > 0 { self.saved.push((b.0.rsplit('\\').next().unwrap_or(&b.0).to_string(), s)) }
                        // (one that goes as it is installed is painted by the depot's list)
                        let paint = b.1.filter(|_| f == b.0).and_then(|i| self.paints.get(&b.0)?.get(i).cloned()).unwrap_or_default();
                        of.insert(b, (f, paint));
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            if let (true, Some(g), Some((_, lines))) = (step.is_some(), georef.as_ref(), self.here.as_ref()) {
                let mut ask = Ask { ways: Vec::new(), bus: BTreeMap::new(), stops: !self.no_stops, stop: self.stop.clone(), every: self.every, least: self.often.then_some(self.least) };
                for n in &self.chosen {
                    let f: Vec<(String, String)> = self.buses_of(n).iter().filter_map(|b| of.get(b).cloned()).collect();
                    if f.is_empty() { continue }
                    ask.bus.insert(n.clone(), f);
                    ask.ways.extend(lines.get(n).into_iter().flat_map(|l| l.1.iter().cloned()));
                }
                if !ask.ways.is_empty() { self.work = ambience::begin(ed, g, &ask) }
            }
        }
        self.on(ctx, ed, step);
    }
}

/// Which stop is put: one the editor makes, the invisible one of OMSI, any that is installed.
fn stop_choice(ui: &mut egui::Ui, stop: &mut ambience::StopLook, find: &mut String, lib: Option<&crate::library::Library>) {
    use crate::{ambience::StopLook, stop_model::Kind};
    const PLAIN: &str = "Sceneryobjects\\Generic\\bus_stop.sco";
    let plain = tr("The invisible one of OMSI", "The invisible one of OMSI");
    let name = |f: &str| if f.eq_ignore_ascii_case(PLAIN) { plain.to_string() } else { lib.and_then(|l| l.find(f)).map_or_else(|| f.to_string(), |a| a.name.clone()) };
    let now = match stop { StopLook::Own(k) => k.name().to_string(), StopLook::File(f) => name(f) };
    ui.horizontal(|ui| {
        ui.label(tr("Which stop:", "Which stop:"));
        egui::ComboBox::from_id_salt("ambience stop").selected_text(now).width(260.0).height(360.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            let mut took = None;
            if ui.selectable_label(matches!(stop, StopLook::File(f) if f.eq_ignore_ascii_case(PLAIN)), plain).clicked() { took = Some(StopLook::File(PLAIN.into())) }
            for k in Kind::ALL { if ui.selectable_label(*stop == StopLook::Own(k), k.name()).clicked() { took = Some(StopLook::Own(k)) } }
            ui.separator();
            ui.label(RichText::new(tr("Those installed", "Those installed")).small().color(pal().text_dim));
            ui.add(egui::TextEdit::singleline(find).hint_text(tr("Search", "Поиск")).desired_width(f32::INFINITY));
            let word = find.trim().to_lowercase();
            // (the editor's own are made for the place they stand at)
            let all = lib.map(|l| l.assets.iter().filter(|a| a.is_bus_stop && !a.rel.eq_ignore_ascii_case(PLAIN) && !a.rel.to_lowercase().starts_with("sceneryobjects\\openmapper\\stops\\") && (word.is_empty() || a.name.to_lowercase().contains(&word) || a.rel.to_lowercase().contains(&word))).take(200).collect::<Vec<_>>()).unwrap_or_default();
            for a in all { if ui.selectable_label(matches!(stop, StopLook::File(f) if f.eq_ignore_ascii_case(&a.rel)), &a.name).on_hover_text(&a.rel).clicked() { took = Some(StopLook::File(a.rel.clone())) } }
            if let Some(t) = took { *stop = t; ui.close(); }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The buses of the installation and of the content folder, every one, named after their folder
    /// and then as they call themselves; a pack of many on one line.
    #[test]
    fn every_installed_bus_is_listed() {
        let d = std::env::temp_dir().join(format!("oa-fleet-{}", std::process::id()));
        let roots = Roots { omsi: d.join("omsi"), content: d.join("content") };
        let put = |p: std::path::PathBuf, t: &str| { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap() };
        for i in 0..230 { put(roots.omsi.join(format!("Vehicles/A_Pack/v{i}.bus")), &format!("[friendlyname]\nAutobus\nTipo {i}\nBlanco\n")) }
        put(roots.omsi.join("Vehicles/Todobus/Madero.BUS"), "[friendlyname]\nTodobus\nMadero\nRojo\n");
        put(roots.content.join("Vehicles/Mio/uno.bus"), "nothing\n");
        put(roots.omsi.join("Vehicles/Todobus/Texture/x.bus"), "");
        let first = listed(&installed(&roots));
        assert_eq!(first.len(), 233);
        let all = fleet(&roots);
        assert_eq!(all[0].rel, crate::ugarte::REL);
        assert!(all.iter().any(|i| i.rel == "Vehicles\\Todobus\\Madero.BUS" && i.name.contains("Madero")) && all.iter().any(|i| i.rel == "Vehicles\\Mio\\uno.bus"));
        let g = by_folder(&all, &[]);
        assert_eq!((g.len(), g.iter().map(|g| g.1.len()).max()), (4, Some(230)));
        assert_eq!(by_folder(&all, &["todobus".into(), "made".into()]).len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    /// A click in the search field leaves the list open, and what is typed narrows it.
    #[test]
    fn a_bus_is_searched_for_and_chosen() {
        let fleet: Vec<Item> = (0..60).map(|i| Item { rel: format!("Vehicles\\Pack\\v{i}.bus"), name: format!("Autobus {i}") }).chain([Item { rel: "Vehicles\\Todobus\\Madero.bus".into(), name: "Todobus Madero".into() }]).collect();
        let ctx = egui::Context::default();
        let (mut find, mut t) = (String::new(), 0.0);
        let mut frame = |events: Vec<egui::Event>, find: &mut String| {
            t += 0.3;
            let mut got = None;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| got = bus_box(ui, "x", &fleet, find, None, "none"));
            (got, egui::Popup::is_any_open(&ctx))
        };
        let click = |x: f32, y: f32, down: bool| vec![egui::Event::PointerMoved(egui::pos2(x, y)), egui::Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }];
        let mut press = |x: f32, y: f32, find: &mut String| { frame(click(x, y, true), find); let r = frame(click(x, y, false), find); let o = frame(Vec::new(), find); (r.0, o.1) };
        press(300.0, 500.0, &mut find);
        assert!(press(60.0, 12.0, &mut find).1, "the list did not open");
        assert!(press(60.0, 38.0, &mut find).1, "a click in the search field shut the list");
        let _ = press;
        frame(vec![egui::Event::Text("made".into())], &mut find);
        frame(Vec::new(), &mut find);
        assert_eq!(find, "made");
        let got = (60..140).step_by(6).rev().find_map(|y| { if !frame(Vec::new(), &mut find).1 { frame(click(60.0, 12.0, true), &mut find); frame(click(60.0, 12.0, false), &mut find); frame(Vec::new(), &mut find); } frame(click(60.0, y as f32, true), &mut find); frame(click(60.0, y as f32, false), &mut find).0.flatten() });
        assert_eq!(got.as_deref(), Some("Vehicles\\Todobus\\Madero.bus"));
    }

    /// The window, to look at (`LOOK_OUT=dir`).
    #[test]
    fn window_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(4));
        let tour = |n: usize| omsi_timetable::Tour { number: n.to_string(), ai_group: "IA 1 A".into(), extra: "1023".into(), trips: vec![omsi_timetable::TourTrip { trip: "x".into(), profile: 0, departure: 300.0 }] };
        ed.doc.as_mut().unwrap().timetable.lines.push(omsi_timetable::Line { name: "1 A".into(), tours: (1..=96).map(tour).collect(), ..Default::default() });
        let d = std::env::temp_dir().join("oa-amb-none");
        let roots = Roots { omsi: d.clone(), content: d };
        let g = Georef::Local { at: DVec2::new(400.0, 400.0), lat: -34.6496, lon: -58.6204, rot: 0.0 };
        let item = |r: &str, n: &str| Item { rel: r.into(), name: n.into() };
        let mut w = AmbienceUi { open: true, fleet: Some(vec![item("Vehicles\\A\\a.bus", "Ugarte Europeo IV OH1618"), item("Vehicles\\B\\b.bus", "Mercedes-Benz 1114")]), buses: vec![("Vehicles\\A\\a.bus".into(), None)], ..Default::default() };
        w.paints.insert("Vehicles\\A\\a.bus".into(), vec!["Línea 236".into()]);
        crate::editor::look_tests::look_ui(&format!("{out}/colectivos-ia.png"), 660, 760, |ctx| {
            w.window(ctx, &mut ed, None, Some(&roots), None, Some(g));
            if w.chosen.is_empty() { w.chosen = w.here.iter().flat_map(|h| h.1.keys().take(3).cloned()).collect(); if let Some(n) = w.chosen.iter().nth(1).cloned() { w.own.insert(n, vec![("Vehicles\\A\\a.bus".into(), Some(0)), ("Vehicles\\B\\b.bus".into(), None)]); } }
        });
    }
}
