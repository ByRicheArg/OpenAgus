//! Filling stations where they really are: OpenStreetMap knows each with its brand; the user's
//! own models of them are put there, those of the same brand first, their front to the street.

use std::sync::atomic::AtomicBool;

use glam::DVec2;

use super::look::{House, Kind, Side};
use super::plan::{Found, Lot, Models, Object, Zone};
use super::shelf::{Front, Item, Shelf};
use super::site::{samples, Out, Site};
use crate::building_gen::poly;
use crate::geo::{fetch, Georef};

const BRANDS: [&str; 9] = ["ypf", "shell", "axion", "puma", "petrobras", "gulf", "esso", "refinor", "dapsa"];

/// One of them as OpenStreetMap has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub lat: f64,
    pub lon: f64,
    /// Its brand, small letters; empty: not said.
    pub brand: String,
}

/// Whether an object of an installation is a filling station, whole.
pub fn is_station(rel: &str) -> bool {
    let f = rel.to_lowercase();
    let name = f.rsplit('\\').next().unwrap_or(&f);
    if !name.ends_with(".sco") || ["cartel", "pylon", "museo", "sklep", "sign", "poste", "int_", "precio"].iter().any(|w| name.contains(w)) {
        return false;
    }
    (f.contains("estacion") && f.contains("servicio")) || f.contains("gas station") || BRANDS.iter().any(|b| name == format!("{b}.sco") || name.starts_with(&format!("{b} ")) || name.contains(&format!(" {b}.")))
}

fn brand_of(rel: &str) -> Option<&'static str> {
    let f = rel.to_lowercase();
    let name = f.rsplit('\\').next().unwrap_or(&f).to_string();
    BRANDS.into_iter().find(|b| name.contains(b))
}

pub fn parse(body: &str) -> Vec<Station> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let text = |e: &serde_json::Value, k: &str| e.pointer(&format!("/tags/{k}")).and_then(|t| t.as_str()).unwrap_or_default().to_lowercase();
    v.get("elements").and_then(|e| e.as_array()).into_iter().flatten().filter_map(|e| {
        let at = e.get("center").unwrap_or(e);
        let said = format!("{} {} {}", text(e, "brand"), text(e, "name"), text(e, "operator"));
        Some(Station { lat: at.get("lat")?.as_f64()?, lon: at.get("lon")?.as_f64()?, brand: BRANDS.into_iter().find(|b| said.contains(b)).unwrap_or_default().to_string() })
    }).collect()
}

/// Those in a box (south, west, north, east).
pub fn stations(b: [f64; 4]) -> Result<Vec<Station>, String> {
    Ok(parse(&fetch::overpass(&format!("[out:json][timeout:25];nwr[\"amenity\"=\"fuel\"]({:.5},{:.5},{:.5},{:.5});out center;", b[0], b[1], b[2], b[3]))?))
}

/// The nearest paved ground from a place: which way, how far.
fn street(site: &Site, p: DVec2) -> Option<(DVec2, f64)> {
    let mut best: Option<(DVec2, f64)> = None;
    for i in 0..72 {
        let d = DVec2::from_angle(i as f64 * std::f64::consts::TAU / 72.0);
        let most = best.map_or(60.0, |b| b.1);
        if let Some(r) = (0..(most / 0.5) as usize).map(|k| k as f64 * 0.5).find(|r| site.covered(p + d * *r)) {
            if r < most { best = Some((d, r)) }
        }
    }
    best.filter(|b| b.1 > 0.0)
}

/// The stations put among what was found; what stood in their way is taken out of it.
pub fn put_in(f: &mut Found, g: &Georef, zone: &Zone, site: &Site, models: &Models, stop: &AtomicBool) -> Result<(), String> {
    let known = stations(zone.lat_lon_box(g))?;
    let items = Shelf::read(models, Front::Seen, stop).items;
    let at: Vec<(DVec2, String)> = known.into_iter().map(|s| (g.world(s.lat, s.lon), s.brand)).filter(|s| zone.holds(s.0)).collect();
    place(f, &at, site, &items);
    Ok(())
}

pub fn place(f: &mut Found, at: &[(DVec2, String)], site: &Site, items: &[Item]) {
    let items: Vec<&Item> = items.iter().filter(|i| (7.0..70.0).contains(&i.wide) && (5.0..70.0).contains(&i.deep) && i.high > 2.6 && i.high < 16.0).collect();
    let mut stood: Vec<DVec2> = Vec::new();
    for (p, brand) in at {
        // (mapped twice, as a place and as its ground)
        if stood.iter().any(|q| q.distance(*p) < 35.0) { continue }
        // (its own brand; one without any; whatever there is)
        let of = |i: &&&Item| match brand_of(&i.rel) { Some(b) if b == brand => 0, None => 1, _ => 2 };
        let Some((out, far)) = street(site, *p) else { f.no_station += 1; continue };
        let mut by: Vec<&&Item> = items.iter().collect();
        by.sort_by_key(|i| (of(i), !i.rel.to_lowercase().contains("estacion"), i.rel.len()));
        let mut done = false;
        'try_all: for i in by {
            for back in [1.0, 3.0, 6.0, 10.0] {
                let front = *p + out * (far - back);
                let ring = i.ground(front, out);
                let open = |q: &DVec2| !site.covered(*q);
                if !samples(&[ring.clone()], 60).iter().chain(&ring).all(open) || site.fit(&[ring.clone()]) == Err(Out::Taken) {
                    continue;
                }
                let own = samples(&[ring.clone()], 120);
                if f.lots.iter().filter(|l| l.object.as_ref().is_some_and(|o| is_station(&o.file))).any(|l| { let r = l.rings(); own.iter().any(|q| poly::inside_shape(&r, *q)) }) {
                    continue;
                }
                f.lots.retain(|l| { let r = l.rings(); !own.iter().any(|q| poly::inside_shape(&r, *q)) && !samples(&r, 20).iter().any(|q| poly::inside_shape(&[ring.clone()], *q)) });
                let (at, turn) = i.stand(front, out);
                f.lots.push(Lot { at, house: House { rings: vec![ring.iter().map(|q| *q - at).collect()], sides: vec![Side::Party; 4], kind: Kind::Shed, floors: 1, height: i.high, seed: 0 }, object: Some(Object { file: i.rel.clone(), turn }) });
                stood.push(*p);
                f.stations += 1;
                done = true;
                break 'try_all;
            }
        }
        f.no_station += usize::from(!done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stations_are_known_by_their_names() {
        for (f, is) in [("Sceneryobjects\\Neuquen2\\Estaciones de Servicio\\YPF Petrol.sco", true), ("Sceneryobjects\\Neuquen2\\Estaciones de Servicio\\Estacion de Servicio Shell.sco", true), ("Sceneryobjects\\Buenos Aires - Sceneryobjects\\Edificios\\YPF\\ypf.sco", true), ("Sceneryobjects\\LANUS\\YPF2\\cartel.sco", false), ("Sceneryobjects\\Neuquen2\\Edificios Públicos\\Museo Espacio Enegria YPF.sco", false), ("Sceneryobjects\\Casas\\casa1.sco", false)] {
            assert_eq!(is_station(f), is, "{f}");
        }
        let s = parse(r#"{"elements":[{"type":"node","id":1,"lat":-34.6692,"lon":-58.6275,"tags":{"amenity":"fuel","brand":"Shell"}},{"type":"way","id":2,"center":{"lat":-34.65,"lon":-58.62},"tags":{"amenity":"fuel","name":"YPF Full"}},{"type":"node","id":3,"lat":1.0,"lon":2.0,"tags":{"amenity":"fuel"}}]}"#);
        assert_eq!(s.iter().map(|s| s.brand.as_str()).collect::<Vec<_>>(), ["shell", "ypf", ""]);
        assert_eq!((s[1].lat, s[1].lon), (-34.65, -58.62));
    }
}
