//! Where a line's timetable comes from: the real one of the line (see [`crate::real_times`]) or
//! one made evenly here; either is put into the line's tours, as many buses as it takes.

use super::*;
use crate::real_times::{self as real, Day, Runs, Times};

/// What this part of the window keeps between frames.
#[derive(Default)]
pub(super) struct Source {
    /// The real timetable is asked for (else one made here); None: not chosen yet.
    real: Option<bool>,
    /// The line these are of.
    line: String,
    /// A text copied from somewhere, for each kind of day; whether it is used rather than the
    /// times that come with the editor.
    text: [String; 3],
    own: bool,
    /// Which of the branches known, and what is looked for among all of them.
    branch: Option<&'static Times>,
    find: String,
    day: usize,
    read: Option<(u64, Option<Times>)>,
    /// The trips that run each way (empty: none), how long after the line's departure a bus is
    /// at their first stop, and the least it stands at an end (min).
    trips: [String; 2],
    after: [f32; 2],
    rest: f32,
    /// The trips take as long as the line's own.
    lasts: bool,
    from: (u32, u32),
    to: (u32, u32),
    every: f32,
}

impl Source {
    /// Another line: what suits it.
    fn start(&mut self, tt: &Timetable, line: &str, trips: &[String], name: impl Fn(i64) -> String) {
        let known = real::of_line(line);
        // (the branch that runs between the ends of the map's trips; else the first)
        let places: Vec<String> = trips.iter().filter_map(|t| tt.trip(t)).map(|t| [Some(t.terminus.clone()), t.stations.first().map(|s| name(*s)), t.stations.last().map(|s| name(*s))].into_iter().flatten().collect::<Vec<_>>().join(" ")).collect();
        let score = |t: &Times| t.ways.iter().flat_map(|w| [&w.from, &w.to]).filter(|e| places.iter().any(|p| real::alike(e, p))).count();
        let found = known.iter().copied().rev().max_by_key(|t| score(t));
        *self = Source { line: line.into(), own: false, branch: found, real: found.is_some().then_some(true), rest: 5.0, from: (5, 0), to: (23, 0), every: 15.0, ..Default::default() };
        // (the trip that goes where the first way goes)
        let ends = |t: &String| tt.trip(t).map(|t| (t.stations.first().map(|s| name(*s)).unwrap_or_default(), format!("{} {}", t.terminus, t.stations.last().map(|s| name(*s)).unwrap_or_default()))).unwrap_or_default();
        let e: Vec<(String, String)> = trips.iter().map(ends).collect();
        let fits = |w: &real::Way, i: usize| real::alike(&w.to, &e[i].1) || real::alike(&w.from, &e[i].0);
        let first = found.and_then(|f| f.ways.first()).and_then(|w| (0..e.len()).find(|i| fits(w, *i))).unwrap_or(0);
        self.trips[0] = trips.get(first).cloned().unwrap_or_default();
        let second = found.and_then(|f| f.ways.get(1)).and_then(|w| (0..e.len()).find(|i| *i != first && fits(w, *i))).or_else(|| (0..e.len()).find(|i| *i != first));
        self.trips[1] = second.and_then(|i| trips.get(i)).cloned().unwrap_or_default();
    }

    /// What the texts pasted say.
    fn pasted(&mut self) -> Option<Times> {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.text.hash(&mut h);
        let key = h.finish();
        if self.read.as_ref().is_none_or(|r| r.0 != key) {
            let mut all: Option<Times> = None;
            for (t, d) in self.text.iter().zip(Day::ALL) {
                let Some(more) = real::read(t, d) else { continue };
                match &mut all { Some(a) => real::join(a, more), None => all = Some(more) }
            }
            self.read = Some((key, all));
        }
        self.read.as_ref()?.1.clone()
    }
}

fn span(dep: &[f32]) -> String {
    match (dep.first(), dep.last()) {
        (Some(a), Some(b)) => format!("{} {}, {} – {}", dep.len(), tr("departures", "departures"), clock(a % 1440.0), clock(b % 1440.0)),
        _ => tr("none", "none").to_string(),
    }
}

impl TimetableUi {
    /// The choice, and what each needs, above the line's tours.
    pub(super) fn source_section(&mut self, ui: &mut egui::Ui, doc: &mut Document, li: usize, trips: &[String]) {
        let line = doc.timetable.lines[li].name.clone();
        if trips.is_empty() { return }
        if self.source.line != line || self.source.trips.iter().any(|t| !t.is_empty() && !trips.contains(t)) || self.source.trips.iter().all(|t| t.is_empty()) {
            let names: HashMap<i64, String> = trips.iter().filter_map(|t| doc.timetable.trip(t)).flat_map(|t| t.stations.iter()).map(|id| (*id, self.stop_name(&doc.timetable, *id))).collect();
            self.source.start(&doc.timetable, &line, trips, |id| names.get(&id).cloned().unwrap_or_default());
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Timetable of the line", "Timetable of the line")).strong());
            for (which, label, help) in [(true, tr("The real one", "The real one"), tr("As the line really runs: at each hour, every so many minutes, on weekdays, Saturdays and Sundays", "As the line really runs: at each hour, every so many minutes, on weekdays, Saturdays and Sundays")), (false, tr("Made by OpenAgus", "Made by OpenAgus"), tr("A bus every so many minutes, or each bus by hand below", "A bus every so many minutes, or each bus by hand below"))] {
                if ui.add(egui::Button::selectable(self.source.real == Some(which), label)).on_hover_text(help).clicked() {
                    self.source.real = if self.source.real == Some(which) { None } else { Some(which) };
                }
            }
        });
        let Some(is_real) = self.source.real else { return };
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let times = if is_real { self.real_part(ui, &line) } else { self.even_part(ui) };
            let Some(times) = times else { return };
            self.trips_part(ui, doc, trips, &times, is_real);
            let runs: [Option<Runs>; 2] = [0, 1].map(|i| {
                let t = doc.timetable.trip(&self.source.trips[i]).filter(|_| !self.source.trips[i].is_empty())?;
                let own = times.ways.get(i).and_then(|w| w.minutes).filter(|_| self.source.lasts);
                Some(Runs { trip: t.name.clone(), minutes: own.unwrap_or(minutes(t)), after: self.source.after[i] })
            });
            let made = real::tours(&times, [runs[0].as_ref(), runs[1].as_ref()], self.source.rest, "");
            let most = Day::ALL.iter().map(|d| made.iter().filter(|t| t.extra.parse::<i32>().is_ok_and(|m| m & d.mask() & 0xff != 0)).count()).max().unwrap_or(0);
            let count: usize = made.iter().map(|t| t.trips.len()).sum();
            ui.horizontal(|ui| {
                let had = !doc.timetable.lines[li].tours.is_empty();
                let r = ui.add_enabled(!made.is_empty(), egui::Button::new(icons::labelled(Icon::Schedule, tr("Make the timetable", "Make the timetable"))));
                if r.on_hover_text(tr("It is put into the line's tours in place of those it has, each bus back and forth", "It is put into the line's tours in place of those it has, each bus back and forth")).clicked() {
                    self.put_times(doc, li, &times, &runs, made);
                } else {
                    ui.label(RichText::new(format!("{} {}, {} {}", most, tr("buses at once", "buses at once"), count, tr("departures", "departures"))).color(pal().text_dim));
                    if had { ui.label(RichText::new(tr("(in place of the tours below)", "(in place of the tours below)")).small().color(pal().text_dim)); }
                }
            });
        });
    }

    fn put_times(&mut self, doc: &mut Document, li: usize, times: &Times, runs: &[Option<Runs>; 2], mut made: Vec<Tour>) {
        if self.source.lasts {
            for (r, w) in runs.iter().zip(&times.ways) {
                let (Some(r), Some(m)) = (r, w.minutes) else { continue };
                if let Some(t) = doc.timetable.trip_mut(&r.trip) {
                    let n = t.stations.len();
                    if t.profiles.is_empty() { t.profiles.push(omsi_timetable::TripProfile { name: "standard".into(), factor: m, ..Default::default() }) }
                    crate::timetable::profile::set_total(&mut t.profiles[0], n, m);
                }
                doc.timetable.touch_trip(&r.trip);
            }
        }
        let depot = doc.timetable.lines[li].tours.iter().map(|t| t.ai_group.trim().to_string()).find(|g| !g.is_empty()).or_else(|| doc.traffic.depots().next().map(|d| d.name.clone())).unwrap_or_default();
        for t in &mut made { t.ai_group = depot.clone() }
        let name = doc.timetable.lines[li].name.clone();
        doc.timetable.lines[li].tours = made;
        doc.timetable.touch_line(&name);
        self.tour = Some(0);
        // (the depots' files know the line's destinations, stops and routes)
        crate::ui_hof::follow_lines(doc);
    }

    /// The real timetable: the one that comes with the editor, or one pasted.
    fn real_part(&mut self, ui: &mut egui::Ui, line: &str) -> Option<Times> {
        let s = &mut self.source;
        ui.horizontal(|ui| {
            if ui.selectable_label(!s.own, tr("Of the lines OpenAgus knows", "Of the lines OpenAgus knows")).clicked() { s.own = false }
            if ui.selectable_label(s.own, tr("Paste another", "Paste another")).clicked() { s.own = true }
        });
        if !s.own {
            let mine = real::of_line(line);
            let shown = s.branch.map_or_else(|| tr("Choose a line", "Choose a line").to_string(), |b| b.label());
            egui::ComboBox::from_id_salt("real branch").selected_text(shown).width(440.0).height(340.0).show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut s.find).hint_text(tr("Number, company or place: 236, Morón", "Number, company or place: 236, Morón")).desired_width(f32::INFINITY));
                let words: Vec<String> = s.find.split_whitespace().map(real::plain).collect();
                let list: Vec<&'static Times> = if words.is_empty() { if mine.is_empty() { real::known().iter().collect() } else { mine } } else {
                    // (a number is the line's, a word anywhere)
                    real::known().iter().filter(|t| words.iter().all(|w| if w.starts_with(|c: char| c.is_ascii_digit()) { real::plain(&t.line) == *w || real::plain(&format!("{}{}", t.line, t.branch)) == *w } else { real::plain(&format!("{} {}", t.label(), t.company)).contains(w.as_str()) })).collect()
                };
                for t in list.iter().take(150) {
                    if ui.selectable_label(s.branch.is_some_and(|b| std::ptr::eq(b, *t)), t.label()).on_hover_text(format!("{}\n{}", t.company, t.source)).clicked() {
                        s.branch = Some(t);
                        s.find.clear();
                        ui.close();
                    }
                }
                if list.len() > 150 { ui.label(RichText::new(format!("… {}", list.len())).color(pal().text_dim)); }
                if list.is_empty() { ui.label(RichText::new(tr("Not known: paste its times", "Not known: paste its times")).color(pal().text_dim)); }
            });
            let Some(f) = s.branch else {
                ui.label(RichText::new(tr("Buenos Aires and its outskirts, La Plata, Junín, Paraná, Bariloche and Mar del Plata are known. Any other can be pasted", "Buenos Aires and its outskirts, La Plata, Junín, Paraná, Bariloche and Mar del Plata are known. Any other can be pasted")).small().color(pal().text_dim));
                return None;
            };
            ui.label(RichText::new([&f.company[..], &format!("{} {}", tr("Source:", "Source:"), f.source)].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · ")).small().color(pal().text_dim));
            return Some(f.clone());
        }
        ui.label(RichText::new(tr("Copy the table of a page or a document and paste it here: rows such as 06:00–16:30 every 7 min, or the departures one by one. If it has both ways, one after the other.", "Copy the table of a page or a document and paste it here: rows such as 06:00–16:30 every 7 min, or the departures one by one. If it has both ways, one after the other.")).small().color(pal().text_dim));
        ui.horizontal(|ui| {
            for (i, d) in Day::ALL.iter().enumerate() {
                let label = if s.text[i].trim().is_empty() { d.name().to_string() } else { format!("{} •", d.name()) };
                if ui.selectable_label(s.day == i, label).clicked() { s.day = i }
            }
            let n = real::number(line);
            if ui.button(icons::labelled(Icon::Search, tr("Look for it on the web", "Look for it on the web"))).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://www.google.com/search?q=horarios+frecuencia+colectivo+l%C3%ADnea+{n}")));
            }
        });
        egui::ScrollArea::vertical().id_salt("real times text").max_height(110.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut s.text[s.day]).desired_rows(5).desired_width(f32::INFINITY).hint_text("06:00–16:30  7 min\n16:30–20:10  5,5 min"));
        });
        let got = s.pasted();
        if got.is_none() && s.text.iter().any(|t| !t.trim().is_empty()) {
            ui.label(RichText::new(tr("No times were found in that text", "No times were found in that text")).color(pal().warn));
        }
        got
    }

    fn even_part(&mut self, ui: &mut egui::Ui) -> Option<Times> {
        let s = &mut self.source;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("A bus every", "A bus every"));
            ui.add(egui::DragValue::new(&mut s.every).range(1.0..=240.0).speed(0.5).max_decimals(1).suffix(tr(" min", " мин")));
            ui.label(tr("from", "from"));
            time_edit(ui, &mut s.from);
            ui.label(tr("to", "до"));
            time_edit(ui, &mut s.to);
        });
        let m = |t: (u32, u32)| (t.0 * 60 + t.1) as f32;
        Some(real::even(m(s.from), m(s.to), s.every))
    }

    /// Which of the map's trips runs each way, and the days' departures.
    fn trips_part(&mut self, ui: &mut egui::Ui, doc: &Document, trips: &[String], times: &Times, is_real: bool) {
        let s = &mut self.source;
        egui::Grid::new("real times ways").num_columns(4).spacing(Vec2::new(10.0, 4.0)).show(ui, |ui| {
            for (i, w) in times.ways.iter().take(2).enumerate() {
                let title = if w.from.is_empty() && w.to.is_empty() { [tr("There", "There"), tr("Back", "Back")][i].to_string() } else { format!("{} » {}", w.from, w.to) };
                ui.label(title).on_hover_text(Day::ALL.iter().zip(&w.days).map(|(d, t)| format!("{}: {}", d.name(), span(t))).collect::<Vec<_>>().join("\n"));
                let shown = if s.trips[i].is_empty() { tr("(not on this map)", "(not on this map)").to_string() } else { s.trips[i].clone() };
                egui::ComboBox::from_id_salt(("real trip", i)).selected_text(shown).width(170.0).show_ui(ui, |ui| {
                    for t in trips { ui.selectable_value(&mut s.trips[i], t.clone(), t); }
                    ui.selectable_value(&mut s.trips[i], String::new(), tr("(not on this map)", "(not on this map)"));
                });
                let lasts = doc.timetable.trip(&s.trips[i]).map(minutes);
                ui.label(RichText::new(match (lasts, w.minutes) { (Some(m), Some(r)) => format!("{} / {} min", mmss(m), r), (Some(m), None) => format!("{} min", mmss(m)), _ => String::new() }).color(pal().text_dim)).on_hover_text(tr("How long the trip takes on this map, and the line's own whole one", "How long the trip takes on this map, and the line's own whole one"));
                if is_real {
                    ui.horizontal(|ui| {
                        ui.label("+");
                        ui.add(egui::DragValue::new(&mut s.after[i]).range(0.0..=180.0).speed(0.25).max_decimals(0).suffix(tr(" min", " мин"))).on_hover_text(tr("Where the map begins along the way: how long after leaving its terminal the bus is at the trip's first stop", "Where the map begins along the way: how long after leaving its terminal the bus is at the trip's first stop"));
                    });
                } else {
                    s.after[i] = 0.0;
                    ui.label("");
                }
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Rest at each end, at least", "Rest at each end, at least"));
            ui.add(egui::DragValue::new(&mut s.rest).range(0.0..=60.0).speed(0.25).max_decimals(0).suffix(tr(" min", " мин")));
            if times.ways.iter().any(|w| w.minutes.is_some()) {
                check(ui, s.lasts, tr("The trips last as long as the real ones", "The trips last as long as the real ones")).then(|| s.lasts = !s.lasts);
            } else {
                s.lasts = false;
            }
        });
        if is_real {
            if let Some(w) = times.ways.first() {
                for (d, t) in Day::ALL.iter().zip(&w.days).filter(|x| !x.1.is_empty()) {
                    ui.label(RichText::new(format!("{}: {}", d.name(), span(t))).small().color(pal().text_dim));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map with a line of two trips, as they are once their stops were picked.
    fn map(line: &str) -> Editor {
        let mut ed = Editor::default();
        let mut doc = crate::selection::tests::flat_map(2);
        let k = *doc.tiles.keys().next().unwrap();
        let stops: Vec<omsi_timetable::BusStopEntry> = ["Estación Morón", "Av. Rivadavia", "San Justo", "Estación Laferrere"].iter().enumerate().map(|(i, n)| {
            let mut o = omsi_map::MapObject { file: "Sceneryobjects\\Generic\\bus_stop.sco".into(), id: 900 + i as i64, pos: [20.0 + 60.0 * i as f64, 30.0, 0.0], flag: 7, ..Default::default() };
            o.extra = crate::stops::StopSettings::new_strings(n, Default::default());
            doc.tiles.get_mut(&k).unwrap().tile.objects.push(o);
            (k, 900 + i as i64)
        }).collect::<Vec<_>>().into_iter().flat_map(|x| crate::timetable::stop_entries(&doc, &[x])).collect();
        doc.timetable.sync_stops(stops);
        let l = doc.timetable.add_line(line);
        // (the way back first: it is told by where it goes)
        for (n, ids, end) in [("vuelta", vec![903, 902, 901, 900], "Morón"), ("ida", vec![900, 901, 902, 903], "Laferrere")] {
            let t = doc.timetable.add_trip(&l, n, ids);
            doc.timetable.trip_mut(&t).unwrap().terminus = end.into();
        }
        ed.open(doc);
        ed
    }

    fn frames(ui: &mut TimetableUi, ed: &mut Editor, click: Option<&str>) {
        let ctx = egui::Context::default();
        ctx.set_fonts(icons::fonts());
        let mut events: Vec<egui::Event> = Vec::new();
        let mut done = click.is_none();
        for i in 0..14 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0))), events: std::mem::take(&mut events), ..Default::default() };
            let out = ctx.run_ui(input, |u| ui.window(&u.ctx().clone(), ed, None, &mut Vec::new()));
            if i > 3 && !done && let Some(p) = place(&out, click.unwrap()) {
                events = vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }];
                done = true;
                let input = egui::RawInput { events: std::mem::take(&mut events), ..Default::default() };
                let _ = ctx.run_ui(input, |u| ui.window(&u.ctx().clone(), ed, None, &mut Vec::new()));
                events = vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }];
            }
        }
        assert!(done, "nothing to click: {click:?}");
    }

    /// Where a text is drawn.
    fn place(out: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
        fn find(s: &egui::Shape, text: &str) -> Option<egui::Pos2> {
            match s {
                egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.pos + t.galley.size() / 2.0),
                egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        out.shapes.iter().find_map(|s| find(&s.shape, text))
    }

    #[test]
    fn a_line_gets_its_real_timetable_with_a_click() {
        let mut ed = map("236");
        let mut ui = TimetableUi { open: true, tours_tab: true, want_line: Some("236".into()), ..TimetableUi::new() };
        frames(&mut ui, &mut ed, None);
        // (the trips are told by where they go, though the way back was made first)
        assert_eq!((ui.source.real, ui.source.trips[0].as_str(), ui.source.trips[1].as_str()), (Some(true), "ida", "vuelta"));
        frames(&mut ui, &mut ed, Some("Make the timetable"));
        let l = &ed.doc.as_ref().unwrap().timetable.lines[0];
        let there: Vec<f32> = l.tours.iter().filter(|t| t.extra.parse::<i32>().unwrap() & 1 != 0).flat_map(|t| &t.trips).filter(|t| t.trip == "ida").map(|t| t.departure).collect();
        assert_eq!(there.len(), real::of_line("236")[0].ways[0].days[0].len());
        assert!(there.contains(&180.0) && there.contains(&490.0));
        // one step to go back
        ed.undo();
        assert!(ed.doc.as_ref().unwrap().timetable.lines[0].tours.is_empty());
        // one of its own, pasted
        ui.source.own = true;
        ui.source.text[0] = "DESDE Morón\n06:00–08:00 20 min\nDESDE Laferrere\n07:00–09:00 30 min".into();
        frames(&mut ui, &mut ed, Some("Make the timetable"));
        let l = &ed.doc.as_ref().unwrap().timetable.lines[0];
        assert_eq!(l.tours.iter().map(|t| t.trips.len()).sum::<usize>(), 7 + 5);
        assert!(l.tours.iter().all(|t| t.extra == ALL_DAYS.to_string()));
        // and made here
        ui.source.real = Some(false);
        frames(&mut ui, &mut ed, Some("Make the timetable"));
        assert_eq!(ed.doc.as_ref().unwrap().timetable.lines[0].tours.iter().map(|t| t.trips.len()).sum::<usize>(), 2 * (18 * 4 + 1));
    }

    /// `LOOK_OUT=dir`: the window, to look at.
    #[test]
    fn times_to_look_at() {
        let Ok(out) = std::env::var("LOOK_OUT") else { return };
        crate::i18n::set(crate::i18n::from_code("es"));
        for (name, line, which) in [("horario_real", "236", Some(true)), ("horario_pegado", "257", Some(true)), ("horario_generado", "236", Some(false))] {
            let mut ed = map(line);
            let mut ui = TimetableUi { open: true, tours_tab: true, want_line: Some(line.into()), ..TimetableUi::new() };
            frames(&mut ui, &mut ed, None);
            ui.source.real = which;
            if name == "horario_pegado" { ui.source.own = true; ui.source.text[0] = "DESDE Estación Morón\nHACIA Estación Laferrere\n05:00–07:00  20,0 min\n07:00–20:00  12,0 min\n20:00–23:30  25,0 min\nDESDE Estación Laferrere\nHACIA Estación Morón\n05:00–07:00  20,0 min\n07:00–20:00  12,0 min\n20:00–23:30  25,0 min".into() }
            if name == "horario_real" { frames(&mut ui, &mut ed, Some("Armar el horario")); }
            crate::editor::look_tests::look_ui(&format!("{out}/{name}.png"), 1180, 900, |ctx| ui.window(ctx, &mut ed, None, &mut Vec::new()));
        }
        crate::i18n::set(crate::i18n::from_code("en"));
    }
}
