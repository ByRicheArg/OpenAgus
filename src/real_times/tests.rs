use super::*;

fn hm(h: f32, m: f32) -> f32 { h * 60.0 + m }

#[test]
fn the_lines_that_come_with_it() {
    let l = of_line("236 Morón");
    // (the newer one first, then its branches)
    assert!(l.len() > 5 && l[0].ways.len() == 2 && l[0].branch.is_empty(), "{:?}", l.iter().map(|t| t.label()).collect::<Vec<_>>());
    let w = &l[0].ways[0];
    assert_eq!((w.from.as_str(), w.minutes), ("Estación Morón", Some(44.0)));
    // (as its company's table has them: from three to two at night)
    let d = &w.days[0];
    assert!(d[..6].iter().eq([hm(3., 0.), hm(4., 0.), hm(4., 30.), hm(5., 0.), hm(5., 30.), hm(6., 0.)].iter()) && d.last() == Some(&hm(26., 0.)), "{d:?}");
    assert_eq!(d.iter().filter(|t| (hm(8., 0.)..hm(10., 0.)).contains(*t)).count(), 12);
    assert_eq!(w.days[1][2], hm(4., 40.));
    // (the first line's official count of a weekday)
    let one = &of_line("1")[0];
    assert_eq!([one.ways[0].days[0].len(), one.ways[1].days[0].len(), one.ways[0].days[1].len(), one.ways[0].days[2].len()], [165, 163, 114, 104]);
    assert!(of_line("9999").is_empty() && of_line("Ramal").is_empty() && of_line("").is_empty());
}

#[test]
fn every_line_of_the_published_timetables() {
    let all = known();
    let lines: std::collections::HashSet<(&str, &str)> = all.iter().map(|t| (&t.city[..], &t.line[..])).collect();
    println!("REAL {} branches of {} lines", all.len(), lines.len());
    assert!(all.len() > 1100 && lines.len() > 370, "{} {}", all.len(), lines.len());
    for t in all {
        assert!((1..=2).contains(&t.ways.len()) && !t.source.is_empty() && !t.line.is_empty(), "{}", t.label());
        for w in &t.ways {
            assert!(!w.from.is_empty() && !w.to.is_empty() && w.days.iter().any(|d| !d.is_empty()), "{}", t.label());
            assert!(w.days.iter().all(|d| d.windows(2).all(|x| x[0] < x[1]) && d.iter().all(|t| (0.0..2880.0).contains(t))), "{}", t.label());
        }
    }
    // most have both their ways
    assert!(all.iter().filter(|t| t.ways.len() == 2).count() > all.len() * 17 / 20);
    // the 236's branch to Laferrere, as the feed has its weekday; those of other cities by name
    let g = of_line("236").into_iter().find(|t| t.branch == "G").unwrap();
    assert_eq!((g.ways[0].days[0].len(), g.ways[0].days[0][0], g.ways[0].to.as_str()), (215, hm(2., 25.), "Laferrere"));
    for city in ["La Plata", "Junín", "Paraná", "Bariloche", "Mar del Plata", "La Matanza", "Morón"] { assert!(all.iter().any(|t| t.city == city), "{city}") }
    assert!(of_line("Verde").iter().all(|t| t.city == "Junín") && !of_line("verde").is_empty());
}

#[test]
fn runs_are_unpacked() {
    assert_eq!(unpacked("5:00 5:30+10*3 24:10"), vec![300.0, 330.0, 340.0, 350.0, 1450.0]);
}

#[test]
fn a_page_of_frequencies_is_read() {
    // as copied from a table on a page
    let t = read("Día hábil\nDESDE\nEstación Morón\n→\nHACIA\nEstación Tres de Febrero\nHorario\tCada\tServicios\n00:25–03:45\t40,0 min\t6\n03:45–04:25\t20,0 min\t2\n04:25–22:55\t15,0 min\t74\n22:55–23:55\t20,0 min\t3\nTotal programado\n86 servicios\nDESDE\nEstación Tres de Febrero\nHACIA\nEstación Morón\n00:00–01:00\t20,0 min\t4\n01:00–05:00\t30,0 min\t8", Day::Weekday).unwrap();
    assert_eq!(t.ways.len(), 2, "{t:?}");
    assert_eq!((t.ways[0].from.as_str(), t.ways[0].to.as_str(), t.ways[1].from.as_str()), ("Estación Morón", "Estación Tres de Febrero", "Estación Tres de Febrero"));
    assert_eq!((t.ways[0].days[0].len(), t.ways[0].days[0][0], t.ways[1].days[0].len()), (85, 25.0, 12));
    // as the CNRT's documents have them, the second way after the first
    let t = read("DOMINGO Y FERIADOS\nDE: Haedo\n0 0 ➔ 3 0 60,0 4\n3 0 4 0 30,0 2\nDE: Almagro\n0 30 4 30 60,0 4", Day::Weekday).unwrap();
    assert_eq!((t.ways.len(), t.ways[0].days[2].len(), t.ways[1].days[2].len()), (2, 6, 5), "{t:?}");
    assert!(t.ways[0].days[0].is_empty());
    // times one by one, a column for each kind of day, past midnight
    let t = read("| Días hábiles | sábado | domingo |\n| 5:30 | 6:20 | 6:10 |\n| 23:50 | 22:00 | 22:15 |\n| 0:20 |", Day::Weekday).unwrap();
    assert_eq!(t.ways[0].days, [vec![330.0, 1430.0, 1460.0], vec![380.0, 1320.0], vec![370.0, 1335.0]]);
    let t = read("6:00 6:15 6:30\n7:00", Day::Saturday).unwrap();
    assert_eq!(t.ways[0].days[1], vec![360.0, 375.0, 390.0, 420.0]);
    assert!(read("nada de nada\nLínea 236", Day::Weekday).is_none());
}

#[test]
fn the_buses_go_back_and_forth() {
    let l = of_line("236")[0];
    let runs = [Runs { trip: "ida".into(), minutes: 44.0, after: 0.0 }, Runs { trip: "vuelta".into(), minutes: 42.0, after: 3.0 }];
    let made = tours(l, [Some(&runs[0]), Some(&runs[1])], 5.0, "dep");
    let days = |mask: i32| -> Vec<&omsi_timetable::Tour> { made.iter().filter(|t| t.extra.parse::<i32>().unwrap() & mask != 0).collect() };
    // every departure once, none lost; Saturday and Sunday run alike, so they are one
    let count = |t: &[&omsi_timetable::Tour]| t.iter().map(|t| t.trips.len()).sum::<usize>();
    assert_eq!(count(&days(1)), l.ways[0].days[0].len() + l.ways[1].days[0].len());
    assert_eq!(count(&days(0x20)), l.ways[0].days[1].len() + l.ways[1].days[1].len());
    assert!(days(0x20).iter().all(|t| t.extra == (0x300 | 0xe0).to_string()) && days(1).iter().all(|t| t.extra == (0x300 | 0x1f).to_string()));
    // each bus there and back in turn, with its rest; no more of them than the round trip needs
    for t in &made {
        for w in t.trips.windows(2) {
            assert_ne!(w[0].trip, w[1].trip);
            let (m, off) = if w[0].trip == "ida" { (44.0, 0.0) } else { (42.0, 3.0) };
            let next = if w[1].trip == "ida" { 0.0 } else { 3.0 };
            assert!(w[1].departure - next >= w[0].departure - off + m + 5.0 - 0.01, "{:?}", w);
        }
    }
    let n = days(1).len();
    assert!((10..=12).contains(&n), "{n} buses for ten minutes and 96 round");
    // one way only: they come back unseen
    let one = tours(l, [Some(&runs[0]), None], 5.0, "");
    assert!(one.iter().flat_map(|t| &t.trips).all(|t| t.trip == "ida") && one.iter().all(|t| t.trips.windows(2).all(|w| w[1].departure - w[0].departure >= 98.0)));
    // made evenly, the same every day
    let e = even(hm(5., 0.), hm(23., 0.), 20.0);
    let made = tours(&e, [Some(&runs[0]), Some(&runs[1])], 5.0, "");
    assert!(made.iter().all(|t| t.extra == crate::timetable::ALL_DAYS.to_string()) && made.iter().map(|t| t.trips.len()).sum::<usize>() == 110);
}

#[test]
fn places_are_known_by_their_words() {
    assert!(alike("Estación Morón", "236 a Moron (Descenso)") && !alike("Estación Morón", "Estación Laferrere"));
}

/// A line that goes by every half an hour asked for at least every ten minutes; its night stays
/// as it is, and what comes oftener too.
#[test]
fn buses_go_by_more_often_when_asked() {
    let t = |d: f32| omsi_timetable::Tour { number: "1".into(), ai_group: "IA 1".into(), extra: "960".into(), trips: vec![omsi_timetable::TourTrip { trip: "a".into(), profile: 0, departure: d }] };
    let out = more_often([30.0, 300.0, 330.0, 335.0, 360.0].map(t).to_vec(), 10.0);
    let at: Vec<f32> = out.iter().map(|t| t.trips[0].departure).collect();
    assert_eq!(at, [30.0, 300.0, 310.0, 320.0, 330.0, 335.0, 343.0, 352.0, 360.0]);
    assert!(out.iter().enumerate().all(|(i, t)| t.number == (i + 1).to_string() && t.trips.len() == 1 && t.ai_group == "IA 1"));
    assert_eq!(more_often(out.clone(), 10.0), out, "once is enough");
}
