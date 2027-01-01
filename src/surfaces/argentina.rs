//! What the bridges and the motorways of Argentina are made of, drawn from photographs of them:
//! weathered concrete, painted walls, yellow rails, galvanised guard rails, precast panels.

use super::works::{painted, round_bar};
use super::{blots, cloud, concrete_at, paint, shade};
use image::RgbaImage;

/// Their names, after the bridges' own beginning.
pub const NAMES: [&str; 13] = ["ar_hormigon", "ar_muro", "ar_muro_amarillo", "ar_amarillo", "ar_zinc", "ar_postes", "ar_postes_zinc", "ar_jersey", "ar_cerco", "ar_guarda", "ar_postes_guarda", "ar_placas", "ar_gris"];

/// Rain's streaks down a wall: `up` 0 at its foot, 1 at its top.
fn streaks(up: f32, along: f32, seed: u32) -> f32 {
    let a = cloud(0.37, along, 34, 3, seed);
    let long = cloud(0.71, along, 21, 2, seed + 5);
    ((a - 0.52) * 3.2).clamp(0.0, 1.0) * (1.0 - (1.0 - up) / (0.25 + long * 0.9)).clamp(0.0, 1.0)
}

/// Galvanised steel some years in the weather: dull, near even, with faint runs along it.
fn dull(u: f32, v: f32, seed: u32) -> [f32; 3] {
    let k = 0.60 + (cloud(u * 0.2, v, 60, 3, seed) - 0.5) * 0.10 + (cloud(u, 0.3, 9, 2, seed + 3) - 0.5) * 0.06 + (cloud(u * 0.1, v, 5, 3, seed + 7) - 0.5) * 0.14;
    [k * 0.98, k, k * 1.02]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

pub fn draw(name: &str) -> RgbaImage {
    match name.trim_start_matches("om_bridge_").trim_end_matches(".png") {
        "ar_muro" => wall([0.50, 0.485, 0.41], 211, 0.35),
        "ar_muro_amarillo" => wall([0.80, 0.62, 0.17], 223, 1.0),
        "ar_jersey" => jersey(),
        "ar_amarillo" => paint(128, 512, |u, v| (painted(u, v, [0.90, 0.66, 0.06], 0.18, 231), 1.0)),
        "ar_zinc" => paint(128, 512, |u, v| (dull(u, v, 237).map(|c| c * (0.6 + 0.45 * round_bar(u * 2.0 - 1.0))), 1.0)),
        "ar_postes" => posts([0.90, 0.66, 0.06], 0.12),
        "ar_postes_zinc" => posts([0.0; 3], 0.07),
        "ar_cerco" => fence(),
        "ar_guarda" => guard(),
        "ar_postes_guarda" => posts([0.0; 3], 0.11),
        "ar_placas" => panels(),
        _ => concrete(),
    }
}

/// Bare concrete as it came out of the boards, 4 m each way: joints, pores, damp.
fn concrete() -> RgbaImage {
    paint(1024, 1024, |u, v| {
        let c = concrete_at(u, v, 241);
        let board = (v * 20.0).fract();
        let line = if board < 0.035 { 0.90 } else { 1.0 };
        let tone = 1.0 + (blots(0.5, (v * 20.0).floor() / 20.0 + 0.01, 1, 20, 243) - 0.5) * 0.07;
        let damp = ((cloud(u, v, 4, 5, 247) - 0.58) * 2.2).clamp(0.0, 1.0);
        (mix(shade(c, line * tone * 0.97), [0.33, 0.32, 0.28], damp * 0.28), 1.0)
    })
}

/// A parapet's face, from its foot (left) to its top, 4 m along: painted, the paint worn away by
/// `worn`, black where the rain runs down.
fn wall(base: [f32; 3], seed: u32, worn: f32) -> RgbaImage {
    paint(512, 1024, |u, v| {
        let bare = concrete_at(u * 0.3, v, seed + 3);
        let fade = cloud(u * 0.4, v, 5, 5, seed) - 0.5;
        let mut c = shade(base, 1.0 + fade * 0.26);
        let gone = ((cloud(u * 0.5, v, 16, 5, seed + 9) - 0.60) * 9.0 * worn).clamp(0.0, 1.0) * (0.35 + 0.65 * (1.0 - u));
        c = mix(c, shade(bare, 0.92), gone);
        c = mix(c, [0.15, 0.15, 0.13], streaks(u, v, seed + 13) * 0.55);
        // (what the wheels throw at its foot)
        let foot = (1.0 - u / (0.10 + 0.22 * cloud(0.2, v, 12, 3, seed + 17))).clamp(0.0, 1.0);
        c = mix(c, [0.24, 0.22, 0.19], foot * 0.62);
        let joint = (v * 1024.0) < 5.0;
        (if joint { shade(c, 0.45) } else if u > 0.94 { shade(c, 1.06) } else { c }, 1.0)
    })
}

/// A New Jersey wall's face from its foot up: olive, its step paler, as on the General Paz.
fn jersey() -> RgbaImage {
    paint(512, 1024, |u, v| {
        let seed = 251;
        let bare = concrete_at(u * 0.3, v, seed);
        let step = ((u - 0.40) * 40.0).clamp(0.0, 1.0);
        let olive = mix([0.60, 0.575, 0.44], [0.485, 0.465, 0.32], step);
        let mut c = mix(shade(bare, 0.95), olive, 0.80);
        c = shade(c, 1.0 + (cloud(u * 0.4, v, 5, 5, seed + 3) - 0.5) * 0.24);
        c = mix(c, [0.19, 0.185, 0.14], streaks(u, v, seed + 7) * 0.48);
        let tyre = ((cloud(0.4, v * 0.5, 9, 3, seed + 11) - 0.5) * 3.0).clamp(0.0, 1.0) * (1.0 - ((u - 0.26) / 0.13).abs()).clamp(0.0, 1.0);
        c = mix(c, [0.13, 0.13, 0.12], tyre * 0.45);
        // (the holes it was lifted by, and the joint)
        let hole = [0.25f32, 0.75].iter().any(|h| ((v - h) * 8.0).hypot((u - 0.7) * 2.0) < 0.045);
        let joint = v * 1024.0 < 6.0;
        (if joint || hole { shade(c, 0.42) } else { c }, 1.0)
    })
}

/// Posts every 2 m, from the foot up, nothing between them. No colour: galvanised.
fn posts(colour: [f32; 3], wide: f32) -> RgbaImage {
    paint(128, 1024, move |u, v| {
        let along = v * 2.0;
        let t = (along - 0.9) / (wide * 0.5);
        let on = t.abs() < 1.0;
        let c = if colour[0] > 0.0 { painted(u, v, colour, 0.3, 261) } else { dull(u, v, 263) };
        let k = if t.abs() > 0.82 { 0.72 } else { 0.98 + 0.08 * t };
        // (rust where it stands in the ground)
        let c = if colour[0] > 0.0 { c } else { mix(c, [0.36, 0.22, 0.13], (0.34 - u) * 1.6) };
        (shade(c, k), if on { 1.0 } else { 0.0 })
    })
}

/// A curved fence from its foot up, 2 m along: a rib and white bars across.
fn fence() -> RgbaImage {
    paint(1024, 1024, |u, v| {
        let along = v * 2.0;
        let rib = (along - 1.0) / 0.035;
        let n = 26.0;
        let bar = ((u * n).fract() - 0.5) / 0.17;
        let (on_rib, on_bar) = (rib.abs() < 1.0, bar.abs() < 1.0 && u > 0.02);
        let k = if on_rib { round_bar(rib) } else { round_bar(bar) };
        (painted(u, v, [0.90, 0.91, 0.90], 0.0, 271).map(|c| c * (0.45 + k * 0.58)), if on_rib || on_bar { 1.0 } else { 0.0 })
    })
}

/// A guard rail's beam from its lower edge to its upper, 4 m along: zinc, a lap with its bolts,
/// and a reflector.
fn guard() -> RgbaImage {
    paint(256, 2048, |u, v| {
        let along = v * 4.0;
        let wave = (u * std::f32::consts::TAU * 2.0).cos();
        let mut c = dull(u, v, 281).map(|c| c * (1.14 - wave * 0.12));
        c = mix(c, [0.30, 0.28, 0.25], ((cloud(u * 0.3, v, 24, 4, 283) - 0.60) * 2.0).clamp(0.0, 1.0) * 0.3);
        let lap = (along - 0.9).abs();
        if (0.158..0.166).contains(&lap) { c = shade(c, 0.42) }
        for (x, y) in [(0.9f32 - 0.1, 0.25f32), (0.9 - 0.1, 0.75), (0.9 + 0.1, 0.25), (0.9 + 0.1, 0.75), (0.9, 0.5), (2.9, 0.5)] {
            let d = (along - x).hypot((u - y) * 0.33) / 0.016;
            if d < 1.0 { c = shade(c, 1.18 - d * 0.3) } else if d < 1.45 { c = shade(c, 0.55) }
        }
        let (a, b) = ((along - 2.0).abs() / 0.05, (u - 0.5).abs() / 0.10);
        if a < 1.0 && b < 1.0 { c = if along < 2.0 { [0.92, 0.90, 0.84] } else { [0.78, 0.10, 0.07] } }
        (c, 1.0)
    })
}

/// A wall of precast panels, 6 m each way, each 1.5 m high and set half a panel over its
/// neighbours, as those that hold the ramps.
fn panels() -> RgbaImage {
    paint(2048, 2048, |u, v| {
        // (along `v`, down `u`)
        let (x, y) = (v * 6.0, u * 6.0);
        let col = (x / 1.5).floor();
        let y = y + if col as i32 % 2 == 0 { 0.0 } else { 0.75 };
        let row = (y / 1.5).floor().rem_euclid(4.0);
        let (px, py) = (x - col * 1.5, y - (y / 1.5).floor() * 1.5);
        // (the joints step in and out)
        let step = if (0.5..1.0).contains(&(py / 1.5)) { 0.03 } else { 0.0 };
        let edge = (px - step).abs().min((1.5 - px + step).abs()).min(py).min(1.5 - py);
        let own = blots((col + 0.5) / 4.0, (row + 0.5) / 4.0, 4, 4, 291);
        let mut c = shade(concrete_at(u, v, 293), 0.86 + own * 0.16);
        c = mix(c, [0.24, 0.23, 0.20], ((cloud(u * 0.35, v, 18, 5, 297) - 0.53) * 2.4).clamp(0.0, 1.0) * 0.55);
        if edge < 0.012 { c = shade(c, 0.28) } else if edge < 0.03 { c = shade(c, 0.86) }
        (c, 1.0)
    })
}
