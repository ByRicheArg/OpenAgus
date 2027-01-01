//! The real departures of bus lines: those of Buenos Aires and its outskirts, La Plata, Junín,
//! Paraná, Bariloche and Mar del Plata, which come with the editor (`lines.tsv.gz`, made from
//! their published timetables by `tools/horarios/armar.py`; `lines.tsv`: newer ones of a few, the
//! frequencies their companies declare), and those of any other, read from the text of a page or
//! a document they are copied from. And the buses that run a line's departures: each goes back
//! and forth, with a rest at the ends.

/// Weekdays, Saturdays, Sundays and holidays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Weekday,
    Saturday,
    Sunday,
}

impl Day {
    pub const ALL: [Day; 3] = [Day::Weekday, Day::Saturday, Day::Sunday];

    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Day::Weekday => tr("Weekdays", "Weekdays"),
            Day::Saturday => tr("Saturday", "Saturday"),
            Day::Sunday => tr("Sunday and holidays", "Sunday and holidays"),
        }
    }

    /// The days as a tour names them (a tour runs in and out of the school holidays).
    pub fn mask(self) -> i32 {
        0x300 | match self { Day::Weekday => 0x1f, Day::Saturday => 0x20, Day::Sunday => 0xc0 }
    }
}

/// One way of a line: from where to where, and when buses leave on each kind of day (minutes
/// after midnight; past 24 hours after the next).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Way {
    pub from: String,
    pub to: String,
    pub days: [Vec<f32>; 3],
    /// How long the whole trip takes (min), where it is known.
    pub minutes: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Times {
    /// Where the line runs (empty: Buenos Aires and its outskirts), its number, its branch.
    pub city: String,
    pub line: String,
    pub branch: String,
    pub company: String,
    pub ways: Vec<Way>,
    pub source: String,
}

/// The number in a line's name (`236 Morón`: 236).
pub fn number(name: &str) -> String {
    let digits = |c: &char| c.is_ascii_digit();
    name.chars().skip_while(|c| !digits(c)).take_while(digits).collect::<String>().trim_start_matches('0').to_string()
}

/// Departures from `a` on every `every` minutes until `b` (which is another's start or, `last`,
/// has one too where it falls on it).
fn spread(a: f32, b: f32, every: f32, last: bool, out: &mut Vec<f32>) {
    if !(every >= 1.0) || b < a {
        return;
    }
    for i in 0..2000 {
        let t = a + every * i as f32;
        if t > b + 0.01 || (!last && t > b - 0.01) { break }
        // (a departure is on a whole minute)
        out.push(t.floor());
    }
}

/// Bands (from, to, every) put into departures.
fn departures(bands: &[(f32, f32, f32)]) -> Vec<f32> {
    let mut out = Vec::new();
    for (i, (a, b, every)) in bands.iter().enumerate() {
        let last = bands.get(i + 1).is_none_or(|n| n.0 > b + 0.5);
        spread(*a, *b, *every, last, &mut out);
    }
    out.sort_by(f32::total_cmp);
    out.dedup();
    out
}

fn clock(t: &str) -> Option<f32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 48 && m < 60).then_some((h * 60 + m) as f32)
}

/// A list of departures: `h:mm`, or some a like time apart, `h:mm+every*times`.
fn unpacked(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    for w in text.split(' ').filter(|w| !w.is_empty()) {
        let (a, more) = w.split_once('+').map_or((w, None), |(a, m)| (a, m.split_once('*')));
        let Some(a) = clock(a) else { continue };
        let (every, n) = more.and_then(|(e, n)| Some((e.parse::<f32>().ok()?, n.parse::<usize>().ok()?))).unwrap_or((0.0, 1));
        out.extend((0..n.min(1500)).map(|i| a + every * i as f32));
    }
    out
}

impl Times {
    /// `236 G  Morón – Laferrere`.
    pub fn label(&self) -> String {
        let ends = self.ways.first().map(|w| format!("{} – {}", w.from, w.to)).unwrap_or_default();
        let name = [&self.line[..], &self.branch[..]].join(" ");
        let city = if self.city.is_empty() { String::new() } else { format!(" ({})", self.city) };
        format!("{}{city}  {ends}", name.trim())
    }
}

/// The branches of the lines that come with the editor, in the order of their numbers; of those
/// known twice the newer first.
pub fn known() -> &'static [Times] {
    static ALL: std::sync::OnceLock<Vec<Times>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        use std::io::Read;
        let mut newer: Vec<Times> = Vec::new();
        for row in include_str!("lines.tsv").lines().filter(|l| !l.starts_with('#')) {
            let c: Vec<&str> = row.split('\t').collect();
            let [line, from, to, day, bands, minutes, source] = c[..] else { continue };
            let i = newer.iter().position(|t| t.line == line).unwrap_or_else(|| {
                newer.push(Times { line: line.into(), source: source.into(), ..Default::default() });
                newer.len() - 1
            });
            let ways = &mut newer[i].ways;
            let w = ways.iter().position(|w| w.from == from).unwrap_or_else(|| {
                ways.push(Way { from: from.into(), to: to.into(), minutes: minutes.parse().ok(), ..Default::default() });
                ways.len() - 1
            });
            let bands: Vec<(f32, f32, f32)> = bands.split(' ').filter_map(|b| {
                let (span, every) = b.split_once('/')?;
                let (a, b) = span.split_once('-')?;
                Some((clock(a)?, clock(b)?, every.parse().ok()?))
            }).collect();
            let d = match day { "weekday" => 0, "saturday" => 1, _ => 2 };
            ways[w].days[d] = departures(&bands);
        }
        let mut text = String::new();
        if let Err(e) = flate2::read::GzDecoder::new(&include_bytes!("lines.tsv.gz")[..]).read_to_string(&mut text) {
            log::warn!("the lines' timetables: {e}");
        }
        let mut sources: Vec<(&str, &str)> = Vec::new();
        let mut all: Vec<Times> = Vec::new();
        for row in text.lines() {
            if let Some((k, v)) = row.strip_prefix('#').and_then(|r| r.split_once('\t')) {
                sources.push((k, v));
                continue;
            }
            let c: Vec<&str> = row.split('\t').collect();
            let [city, line, branch, company, from, to, minutes, d0, d1, d2, source, back] = c[..] else { continue };
            // (its two ways stand one after the other)
            if back == "0" || all.is_empty() {
                all.extend(newer.iter().position(|t| city.is_empty() && t.line == line).map(|i| newer.remove(i)));
                all.push(Times { city: city.into(), line: line.into(), branch: branch.into(), company: company.into(), ways: Vec::new(), source: sources.iter().find(|s| s.0 == source).map_or(source, |s| s.1).into() });
            }
            if let Some(t) = all.last_mut() { t.ways.push(Way { from: from.into(), to: to.into(), minutes: minutes.parse().ok(), days: [d0, d1, d2].map(unpacked) }) }
        }
        all.extend(newer);
        all
    })
}

/// The branches of the line a name has the number (or word) of.
pub fn of_line(name: &str) -> Vec<&'static Times> {
    let n = number(name);
    let word = plain(name.trim());
    known().iter().filter(|t| if n.is_empty() { !word.is_empty() && plain(&t.line) == word } else { t.line == n || number(&t.line) == n && plain(&t.line) == word }).collect()
}

/// Lower case, without accents.
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' | 'ü' => 'u', c => c }).collect()
}

/// Whether two names of places share a word that says something.
pub fn alike(a: &str, b: &str) -> bool {
    const COMMON: [&str; 9] = ["estacion", "avenida", "calle", "plaza", "barrio", "terminal", "linea", "parada", "hacia"];
    let words = |s: &str| -> Vec<String> { plain(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 3 && !COMMON.contains(w)).map(str::to_string).collect() };
    let b = words(b);
    words(a).iter().any(|w| b.contains(w))
}

/// What a text says of departures: a table for each way and day in it.
struct Table {
    day: Option<Day>,
    from: String,
    to: String,
    bands: Vec<(f32, f32, f32)>,
    single: Vec<f32>,
}

/// The numbers and the clock times of a row (`00:25–03:45 | 40,0 min | 6`).
fn figures(row: &str) -> (Vec<f32>, Vec<f32>) {
    let (mut times, mut numbers) = (Vec::new(), Vec::new());
    for part in row.split(|c: char| !(c.is_ascii_digit() || matches!(c, ':' | ',' | '.'))) {
        let p = part.trim_matches(|c| matches!(c, ':' | ',' | '.'));
        if p.is_empty() { continue }
        if p.contains(':') { times.extend(clock(&p.split(':').take(2).collect::<Vec<_>>().join(":"))) } else { numbers.extend(p.replace(',', ".").parse::<f32>().ok()) }
    }
    (times, numbers)
}

/// The departures in a text copied from somewhere: rows of an hour, another and every how many
/// minutes (with or without colons, as the CNRT's documents have them), or the departures one by
/// one. `day`: the kind of day where the text does not say it. None: there are none in it.
pub fn read(text: &str, day: Day) -> Option<Times> {
    let mut tables: Vec<Table> = Vec::new();
    let (mut now, mut from, mut to) = (None::<Day>, String::new(), String::new());
    // (the days of the columns, where a row has one for each)
    let mut columns: Vec<Day> = Vec::new();
    let mut fresh = true;
    let mut wants: Option<bool> = None;
    for row in text.lines() {
        let row = row.trim();
        if row.is_empty() { continue }
        let low = plain(row);
        let (times, numbers) = figures(row);
        if times.is_empty() && numbers.len() < 5 {
            // a heading: from where to where, or the days
            let rest = |n: usize| row[n..].trim_matches(|c: char| c == ':' || c.is_whitespace()).to_string();
            if let Some(way) = wants.take() {
                if way { from = row.into() } else { to = row.into() }
            } else if low.starts_with("desde") || low.starts_with("de:") {
                (from, to) = (rest(if low.starts_with("desde") { 5 } else { 3 }), String::new());
                if from.is_empty() { wants = Some(true) }
                fresh = true;
            } else if low.starts_with("hacia") {
                to = rest(5);
                if to.is_empty() { wants = Some(false) }
            } else {
                let mut days: Vec<(usize, Day)> = Vec::new();
                for (word, d) in [("habil", Day::Weekday), ("lunes", Day::Weekday), ("weekday", Day::Weekday), ("sabado", Day::Saturday), ("saturday", Day::Saturday), ("fin de semana", Day::Saturday), ("fines de semana", Day::Saturday), ("weekend", Day::Saturday), ("domingo", Day::Sunday), ("sunday", Day::Sunday)] {
                    if let Some(i) = low.find(word) && !days.iter().any(|x| x.1 == d) { days.push((i, d)) }
                }
                days.sort_by_key(|d| d.0);
                if !days.is_empty() {
                    columns = if days.len() > 1 { days.iter().map(|d| d.1).collect() } else { Vec::new() };
                    now = Some(days[0].1);
                    fresh = true;
                }
            }
            continue;
        }
        wants = None;
        let day = now.unwrap_or(day);
        let hm = |h: f32, m: f32| (h.fract() == 0.0 && m.fract() == 0.0 && h < 25.0 && m < 60.0).then_some(h * 60.0 + m);
        let band = match (&times[..], &numbers[..]) {
            ([a, b], [every, ..]) if *every >= 1.0 => Some((*a, *b, *every)),
            // (hours and minutes in columns of their own)
            ([], [h0, m0, h1, m1, every, ..]) if *every >= 1.0 => hm(*h0, *m0).zip(hm(*h1, *m1)).map(|(a, b)| (a, b, *every)),
            _ => None,
        };
        if let Some((a, b, every)) = band {
            let b = if b < a { b + 1440.0 } else { b };
            // (it begins again: the other way's)
            let again = tables.last().is_some_and(|t| t.bands.last().is_some_and(|l| a < l.0));
            if fresh || again || tables.last().is_none_or(|t| t.bands.is_empty()) {
                if again && !fresh { (from, to) = (String::new(), String::new()) }
                tables.push(Table { day: Some(day), from: from.clone(), to: to.clone(), bands: Vec::new(), single: Vec::new() });
            }
            fresh = false;
            tables.last_mut()?.bands.push((a, b, every));
        } else if !times.is_empty() {
            if columns.len() > 1 && times.len() <= columns.len() {
                // (a column for each kind of day; a short row's first ones)
                for (i, t) in times.iter().enumerate() {
                    let d = columns[i];
                    let k = tables.iter().rposition(|x| x.day == Some(d) && x.bands.is_empty() && !fresh).unwrap_or_else(|| {
                        tables.push(Table { day: Some(d), from: from.clone(), to: to.clone(), bands: Vec::new(), single: Vec::new() });
                        tables.len() - 1
                    });
                    tables[k].single.push(*t);
                }
            } else {
                if fresh || tables.last().is_none_or(|t| t.single.is_empty()) {
                    tables.push(Table { day: Some(day), from: from.clone(), to: to.clone(), bands: Vec::new(), single: Vec::new() });
                }
                tables.last_mut()?.single.extend(&times);
            }
            fresh = false;
        }
    }
    let mut out = Times::default();
    for t in tables {
        let mut dep = departures(&t.bands);
        // (one by one: past midnight they go on)
        let mut add = 0.0;
        let mut before = f32::MIN;
        for s in &t.single {
            if s + add < before - 600.0 { add += 1440.0 }
            before = s + add;
            dep.push(before);
        }
        dep.sort_by(f32::total_cmp);
        dep.dedup();
        if dep.is_empty() { continue }
        let d = Day::ALL.iter().position(|d| Some(*d) == t.day).unwrap_or(0);
        // (the first way that has none for that day yet, or the one from there)
        let k = out.ways.iter().position(|w| w.days[d].is_empty() && (w.from == t.from || w.from.is_empty() || t.from.is_empty())).unwrap_or_else(|| {
            out.ways.push(Way::default());
            out.ways.len() - 1
        });
        let w = &mut out.ways[k];
        if w.from.is_empty() { (w.from, w.to) = (t.from, t.to) }
        w.days[d] = dep;
    }
    (!out.ways.is_empty()).then_some(out)
}

/// Another text's days put to these.
pub fn join(all: &mut Times, more: Times) {
    for (i, w) in more.ways.into_iter().enumerate() {
        let k = all.ways.iter().position(|x| !w.from.is_empty() && x.from == w.from).unwrap_or(i);
        if k >= all.ways.len() {
            all.ways.push(w);
            continue;
        }
        for (d, dep) in w.days.into_iter().enumerate() {
            if !dep.is_empty() { all.ways[k].days[d] = dep }
        }
    }
}

/// Departures every `every` minutes from `from` to `to`, the same every day, both ways.
pub fn even(from: f32, to: f32, every: f32) -> Times {
    let mut dep = Vec::new();
    spread(from, if to < from { to + 1440.0 } else { to }, every.max(1.0), true, &mut dep);
    let way = Way { days: [dep, Vec::new(), Vec::new()], ..Default::default() };
    Times { ways: vec![way.clone(), way], ..Default::default() }
}

/// One of the map's trips that runs a way: its name, how long it takes, and how long after the
/// line's departure a bus is at its first stop (min).
#[derive(Debug, Clone, PartialEq)]
pub struct Runs {
    pub trip: String,
    pub minutes: f32,
    pub after: f32,
}

/// The buses that run some departures: `ways`, those of each way and its trip; `rest`, the least
/// a bus stands at an end (min). Each bus's departures: (which way, when), the first ones the
/// first bus's. A line of one way only: its buses come back unseen, as long as they went.
pub fn buses(ways: [(&[f32], f32); 2], rest: f32) -> Vec<Vec<(usize, f32)>> {
    let mut all: Vec<(f32, usize)> = (0..2).flat_map(|w| ways[w].0.iter().map(move |t| (*t, w))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let single = ways.iter().any(|w| w.0.is_empty());
    // (each: where it is and from when on it can leave)
    let mut out: Vec<Vec<(usize, f32)>> = Vec::new();
    let mut at: Vec<(usize, f32)> = Vec::new();
    for (t, w) in all {
        // (the one that has stood there longest)
        let free = (0..at.len()).filter(|i| at[*i].0 == w && at[*i].1 <= t + 0.01).min_by(|a, b| at[*a].1.total_cmp(&at[*b].1));
        let i = free.unwrap_or_else(|| {
            out.push(Vec::new());
            at.push((w, t));
            out.len() - 1
        });
        out[i].push((w, t));
        let m = ways[w].1.max(1.0);
        at[i] = if single { (w, t + 2.0 * (m + rest)) } else { (1 - w, t + m + rest) };
    }
    out
}

/// A line's tours: `runs`, the trip of each way (none: the map has none that way).
pub fn tours(times: &Times, runs: [Option<&Runs>; 2], rest: f32, depot: &str) -> Vec<omsi_timetable::Tour> {
    let none: [Vec<f32>; 3] = Default::default();
    let ways: [&[Vec<f32>; 3]; 2] = [0, 1].map(|i| match (runs[i], times.ways.get(i)) { (Some(_), Some(w)) => &w.days, _ => &none });
    let has = |d: usize| ways.iter().any(|w| !w[d].is_empty());
    let Some(first) = (0..3).find(|d| has(*d)) else { return Vec::new() };
    // (a day nothing is said of runs as the one before it; those that run alike are one)
    let mut kinds: Vec<(usize, i32)> = Vec::new();
    let mut last = first;
    for (d, day) in Day::ALL.iter().enumerate() {
        if has(d) { last = d }
        match kinds.iter_mut().find(|k| k.0 == last || (0..2).all(|w| ways[w][k.0] == ways[w][last])) {
            Some(k) => k.1 |= day.mask(),
            None => kinds.push((last, day.mask())),
        }
    }
    let mut out = Vec::new();
    for (d, mask) in kinds {
        let m = |i: usize| runs[i].map_or(1.0, |r| r.minutes);
        for bus in buses([(&ways[0][d], m(0)), (&ways[1][d], m(1))], rest) {
            let trips = bus.into_iter().filter_map(|(w, t)| runs[w].map(|r| omsi_timetable::TourTrip { trip: r.trip.clone(), profile: 0, departure: t + r.after })).collect();
            out.push(omsi_timetable::Tour { number: (out.len() + 1).to_string(), ai_group: depot.to_string(), extra: mask.to_string(), trips });
        }
    }
    out
}

/// Each departure a train or a bus of its own: the game takes one off the road as soon as it has
/// stopped at the end of the last run it has to do, and one that had another to do stood there
/// until then.
pub fn one_run_each(tours: Vec<omsi_timetable::Tour>) -> Vec<omsi_timetable::Tour> {
    let mut out: Vec<omsi_timetable::Tour> = Vec::new();
    for t in tours {
        for trip in &t.trips {
            out.push(omsi_timetable::Tour { number: (out.len() + 1).to_string(), ai_group: t.ai_group.clone(), extra: t.extra.clone(), trips: vec![trip.clone()] });
        }
    }
    out
}

/// More departures between those of a trip that are more than `least` minutes apart, evenly (each
/// departure a tour of its own: [`one_run_each`]). The hours a line rests are left as they are.
pub fn more_often(tours: Vec<omsi_timetable::Tour>, least: f32) -> Vec<omsi_timetable::Tour> {
    const REST: f32 = 150.0;
    let mut of: std::collections::BTreeMap<(String, String), Vec<omsi_timetable::Tour>> = Default::default();
    for t in tours {
        let Some(first) = t.trips.first() else { continue };
        of.entry((first.trip.clone(), t.extra.clone())).or_default().push(t);
    }
    let mut out = Vec::new();
    for mut all in of.into_values() {
        all.sort_by(|a, b| a.trips[0].departure.total_cmp(&b.trips[0].departure));
        let mut more = Vec::new();
        for w in all.windows(2) {
            let (from, gap) = (w[0].trips[0].departure, w[1].trips[0].departure - w[0].trips[0].departure);
            if gap <= least + 0.01 || gap > REST { continue }
            let n = (gap / least.max(1.0)).ceil();
            more.extend((1..n as usize).map(|i| { let mut t = w[0].clone(); t.trips[0].departure = (from + gap * i as f32 / n).round(); t }));
        }
        out.extend(all.into_iter().chain(more));
    }
    out.sort_by(|a, b| a.trips[0].departure.total_cmp(&b.trips[0].departure));
    for (i, t) in out.iter_mut().enumerate() { t.number = (i + 1).to_string() }
    out
}

#[cfg(test)]
mod tests;
