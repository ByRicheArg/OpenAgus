//! A tile of 3D Tiles: a binary glTF, its triangles packed by Draco or plain, its picture a JPEG
//! or a PNG. Only what such a tile holds is read.

use glam::{DMat4, DVec3, DVec4};
use serde_json::Value;

/// Triangles as the tile has them, in metres of its own, with where that is on the Earth.
pub struct Part {
    pub at: Vec<DVec3>,
    pub uv: Vec<[f32; 2]>,
    pub tris: Vec<u32>,
    pub image: Option<usize>,
}

#[derive(Default)]
pub struct Glb {
    pub parts: Vec<Part>,
    pub images: Vec<image::RgbaImage>,
    pub copyright: String,
}

struct File<'a> {
    json: Value,
    bin: &'a [u8],
}

fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    b.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
}

impl File<'_> {
    fn view(&self, i: usize) -> Option<(&[u8], usize)> {
        let v = self.json["bufferViews"].get(i)?;
        let (from, len) = (v["byteOffset"].as_u64().unwrap_or(0) as usize, v["byteLength"].as_u64()? as usize);
        Some((self.bin.get(from..from.checked_add(len)?)?, v["byteStride"].as_u64().unwrap_or(0) as usize))
    }

    /// An accessor's numbers, `wide` to an element.
    fn numbers(&self, i: usize, wide: usize) -> Option<Vec<f64>> {
        let a = self.json["accessors"].get(i)?;
        let n = a["count"].as_u64()? as usize;
        let (data, stride) = self.view(a["bufferView"].as_u64()? as usize)?;
        let from = a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let kind = a["componentType"].as_u64()?;
        let norm = a["normalized"].as_bool().unwrap_or(false);
        let size = match kind { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None };
        let step = if stride > 0 { stride } else { size * wide };
        if n > 4_000_000 { return None }
        let mut out = Vec::with_capacity(n * wide);
        for k in 0..n {
            for c in 0..wide {
                let b = data.get(from + k * step + c * size..)?.get(..size)?;
                let (v, most) = match kind {
                    5120 => (b[0] as i8 as f64, 127.0),
                    5121 => (b[0] as f64, 255.0),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f64, 32767.0),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f64, 65535.0),
                    5125 => (u32::from_le_bytes(b.try_into().unwrap()) as f64, 1.0),
                    _ => (f32::from_le_bytes(b.try_into().unwrap()) as f64, 1.0),
                };
                out.push(if norm { (v / most).max(-1.0) } else { v });
            }
        }
        Some(out)
    }
}

/// How a node stands in its parent.
fn stands(n: &Value) -> DMat4 {
    let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<f64>>());
    if let Some(m) = list(&n["matrix"]).filter(|m| m.len() == 16) { return DMat4::from_cols_slice(&m) }
    let t = list(&n["translation"]).filter(|t| t.len() == 3).map_or(DVec3::ZERO, |t| DVec3::from_slice(&t));
    let r = list(&n["rotation"]).filter(|t| t.len() == 4).map_or(glam::DQuat::IDENTITY, |t| glam::DQuat::from_slice(&t).normalize());
    let s = list(&n["scale"]).filter(|t| t.len() == 3).map_or(DVec3::ONE, |t| DVec3::from_slice(&t));
    DMat4::from_scale_rotation_translation(s, r, t)
}

/// Read one; `tile`: how the tile stands on the Earth (ECEF, Z to the north pole).
pub fn read(b: &[u8], tile: DMat4) -> Result<Glb, String> {
    let bad = |w: &str| format!("glb: {w}");
    // (a tile of the older kind carries the glTF behind a header of its own)
    let b = if b.get(..4) == Some(b"b3dm") {
        let skip = 28 + [12, 16, 20, 24].iter().map(|i| u32_at(b, *i).unwrap_or(0)).sum::<usize>();
        b.get(skip..).ok_or_else(|| bad("short"))?
    } else { b };
    if b.get(..4) != Some(b"glTF") { return Err(bad("not one")) }
    let (mut json, mut bin, mut i) = (None, &[][..], 12);
    while let (Some(len), Some(kind)) = (u32_at(b, i), b.get(i + 4..i + 8)) {
        let data = b.get(i + 8..i + 8 + len).ok_or_else(|| bad("cut short"))?;
        if kind == b"JSON" { json = Some(serde_json::from_slice::<Value>(data).map_err(|e| bad(&e.to_string()))?) } else if kind == b"BIN\0" { bin = data }
        i += 8 + len;
    }
    let f = File { json: json.ok_or_else(|| bad("no JSON"))?, bin };
    let mut out = Glb { copyright: f.json["asset"]["copyright"].as_str().unwrap_or("").to_string(), ..Default::default() };
    // pictures, each once
    let mut images: std::collections::HashMap<usize, usize> = Default::default();
    // (glTF has Y up, the Earth's Z: turned as 3D Tiles says)
    let up = DMat4::from_cols(DVec4::X, DVec4::Z, -DVec4::Y, DVec4::W);
    let empty = Vec::new();
    let roots: Vec<usize> = f.json["scenes"].get(f.json["scene"].as_u64().unwrap_or(0) as usize).and_then(|s| s["nodes"].as_array()).unwrap_or(&empty).iter().filter_map(|n| n.as_u64().map(|n| n as usize)).collect();
    let mut open: Vec<(usize, DMat4, usize)> = roots.into_iter().map(|n| (n, tile * up, 0)).collect();
    while let Some((n, m, deep)) = open.pop() {
        let Some(node) = f.json["nodes"].get(n) else { continue };
        let m = m * stands(node);
        if deep < 24 { open.extend(node["children"].as_array().unwrap_or(&empty).iter().filter_map(|c| c.as_u64().map(|c| (c as usize, m, deep + 1)))) }
        let Some(mesh) = node["mesh"].as_u64().and_then(|i| f.json["meshes"].get(i as usize)) else { continue };
        for p in mesh["primitives"].as_array().unwrap_or(&empty) {
            if p["mode"].as_u64().unwrap_or(4) != 4 { continue }
            let (at, uv, tris) = triangles(&f, p).ok_or_else(|| bad("a mesh is not understood"))?;
            let image = p["material"].as_u64().and_then(|i| {
                let m = &f.json["materials"][i as usize]["pbrMetallicRoughness"]["baseColorTexture"]["index"];
                let t = &f.json["textures"][m.as_u64()? as usize];
                t["source"].as_u64().map(|s| s as usize)
            }).and_then(|s| {
                if let Some(i) = images.get(&s) { return Some(*i) }
                let v = f.json["images"].get(s)?["bufferView"].as_u64()? as usize;
                let img = image::load_from_memory(f.view(v)?.0).ok()?.to_rgba8();
                out.images.push(img);
                images.insert(s, out.images.len() - 1);
                Some(out.images.len() - 1)
            });
            let at: Vec<DVec3> = at.chunks_exact(3).map(|p| m.transform_point3(DVec3::from_slice(p))).collect();
            if tris.iter().any(|i| *i as usize >= at.len()) { return Err(bad("a triangle points nowhere")) }
            let uv: Vec<[f32; 2]> = if uv.len() == at.len() * 2 { uv.chunks_exact(2).map(|u| [u[0] as f32, u[1] as f32]).collect() } else { vec![[0.0; 2]; at.len()] };
            out.parts.push(Part { at, uv, tris, image });
        }
    }
    Ok(out)
}

/// A primitive's places, places on the picture, and triangles.
fn triangles(f: &File, p: &Value) -> Option<(Vec<f64>, Vec<f64>, Vec<u32>)> {
    let packed = &p["extensions"]["KHR_draco_mesh_compression"];
    if packed.is_object() {
        let data = f.view(packed["bufferView"].as_u64()? as usize)?.0;
        let mesh = draco_core::MeshDecoder::new().decode_bytes(data, draco_core::DecodeLimits::default()).map_err(|e| log::debug!("draco: {e:?}")).ok()?;
        let n = mesh.num_points();
        let of = |name: &str, wide: usize| -> Option<Vec<f64>> {
            let id = packed["attributes"][name].as_u64()? as u32;
            let a = (0..mesh.num_attributes()).map(|i| mesh.attribute(i)).find(|a| a.unique_id() == id)?;
            Some(a.read_f32s(n, wide).into_iter().map(|v| v as f64).collect())
        };
        let tris = mesh.faces().iter().flat_map(|t| t.iter().map(|i| i.0)).collect();
        return Some((of("POSITION", 3)?, of("TEXCOORD_0", 2).unwrap_or_default(), tris));
    }
    let of = |name: &str, wide: usize| p["attributes"][name].as_u64().and_then(|i| f.numbers(i as usize, wide));
    let at = of("POSITION", 3)?;
    let tris = match p["indices"].as_u64() { Some(i) => f.numbers(i as usize, 1)?.into_iter().map(|v| v as u32).collect(), None => (0..at.len() as u32 / 3).collect() };
    Some((at, of("TEXCOORD_0", 2).unwrap_or_default(), tris))
}
