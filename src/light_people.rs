//! People on foot for "Try the AI": plain figures seen from a street away, objects of a few
//! hundred triangles each.

use std::path::Path;

use glam::{Vec2, Vec3};
use openmapper_mesh::Material;

use crate::pole_model::Build;

/// How many different people there are.
pub const PEOPLE: usize = 8;

/// Somebody on foot, seen from a street away: written as an object, its file.
pub fn person(content: &Path, n: usize) -> anyhow::Result<String> {
    let rel = format!("Sceneryobjects\\openMapper\\IA\\persona_{}.sco", n % PEOPLE);
    let path = omsi_cfg::resolve_path(content, &rel);
    if path.is_file() {
        return Ok(rel);
    }
    let shirts = [[0.70, 0.16, 0.15], [0.16, 0.30, 0.56], [0.88, 0.88, 0.86], [0.20, 0.42, 0.26], [0.82, 0.62, 0.20], [0.42, 0.42, 0.46], [0.13, 0.14, 0.18], [0.60, 0.34, 0.52f32]];
    let trousers = [[0.16, 0.20, 0.32], [0.10, 0.10, 0.12], [0.34, 0.31, 0.26], [0.22, 0.28, 0.42f32]];
    let skins = [[0.80, 0.60, 0.48], [0.64, 0.45, 0.34], [0.88, 0.70, 0.58f32]];
    let hairs = [[0.10, 0.07, 0.05], [0.26, 0.17, 0.10], [0.55, 0.52, 0.50f32]];
    let mut b = Build::of(5);
    let k = 0.94 + (n % 5) as f32 * 0.03;
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * k;
    for side in [-1.0, 1.0f32] {
        // (a step: one leg ahead, the arm of the other side with it)
        let step = side * 0.17;
        b.tube(1, &[(p(side * 0.09, 0.0, 0.88), 0.085), (p(side * 0.09, step * 0.6, 0.48), 0.065), (p(side * 0.09, step - 0.02, 0.09), 0.048)], 7, true);
        b.block(4, p(side * 0.09 - 0.045, step - 0.08, 0.0), p(side * 0.09 + 0.045, step + 0.17, 0.09));
        b.tube(0, &[(p(side * 0.20, 0.0, 1.40), 0.055), (p(side * 0.23, -step * 0.5, 1.12), 0.045)], 6, true);
        b.tube(2, &[(p(side * 0.23, -step * 0.5, 1.12), 0.036), (p(side * 0.23, -step * 0.9 + 0.05, 0.86), 0.032)], 6, true);
    }
    b.tube(0, &[(p(0.0, 0.0, 0.84), 0.13), (p(0.0, 0.0, 1.02), 0.135), (p(0.0, 0.0, 1.30), 0.155), (p(0.0, 0.0, 1.42), 0.13), (p(0.0, 0.0, 1.47), 0.06)], 9, true);
    b.tube(2, &[(p(0.0, 0.0, 1.44), 0.05), (p(0.0, 0.01, 1.52), 0.055), (p(0.0, 0.02, 1.58), 0.088), (p(0.0, 0.02, 1.66), 0.095), (p(0.0, 0.01, 1.72), 0.075)], 9, true);
    b.tube(3, &[(p(0.0, -0.025, 1.60), 0.092), (p(0.0, -0.015, 1.68), 0.102), (p(0.0, 0.0, 1.745), 0.07), (p(0.0, 0.0, 1.76), 0.03)], 9, true);
    let colours = [shirts[n % 8], trousers[n % 4], skins[n % 3], hairs[(n / 2) % 3], [0.09, 0.08, 0.08]];
    let file = format!("persona_{}.png", n % PEOPLE);
    let picture = || image::RgbaImage::from_fn(80, 16, |x, _| { let c = colours[(x / 16) as usize].map(|v| (v.powf(1.0 / 1.4) * 255.0) as u8); image::Rgba([c[0], c[1], c[2], 255]) });
    let mut all = openmapper_mesh::Mesh::default();
    for (i, mut m) in b.mesh.into_iter().enumerate() {
        m.faces.iter_mut().for_each(|f| { f.material = 0; f.uvs.iter_mut().for_each(|u| *u = Vec2::new((i as f32 + 0.5) / 5.0, 0.5)) });
        all.append(&m, 0);
    }
    let materials = vec![Material { name: "Persona".into(), color: [1.0; 4], texture: Some(file.clone()), specular: [0.03; 3], power: 8.0, ..Default::default() }];
    let parts = vec![openmapper_mesh::Part::new("Persona", all)];
    crate::surfaces::keep(&path.parent().unwrap_or(content).join("texture"), &file, picture)?;
    let roots = crate::install::Roots { omsi: content.to_path_buf(), content: content.to_path_buf() };
    crate::editable::save(&roots, &rel, &crate::editable::Source { name: "Persona".into(), model: openmapper_mesh::Model { parts, materials }, ..Default::default() })?;
    Ok(rel)
}
