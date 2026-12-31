//! The bus that comes with the program for the AI: the Ugarte Europeo IV OH1618 by El Rishe
//! (Riche), given by him, as [`crate::light_copy`] leaves it: without its inside, its scripts
//! or its sounds. Its paints are those of the bus itself. One is written into the content
//! folder when it is first wanted.

use std::io::{Cursor, Read};
use std::path::Path;

/// How it is named among the installed ones.
pub const REL: &str = "OpenAgus\\Ugarte Europeo IV OH1618";
pub const NAME: &str = "Ugarte Europeo IV OH1618 (Open Agus)";

/// Each paint: its files' three letters, its name.
pub const SKINS: [(&str, &str); 8] = [("105", "Línea 105"), ("110", "Línea 110"), ("124", "Línea 124"), ("126", "Línea 126"), ("166", "Línea 166"), ("236", "Línea 236"), ("504", "Línea 504"), ("582", "Línea 582")];
/// White.
const PLAIN: &str = "000";

static FILES: &[u8] = include_bytes!("../assets/ugarte/ugarte.zip");
/// What stands for the paint in the files that all paints share.
const MARK: &[u8] = b"UgarteIV_XXX";

/// The bus in paint `paint` (none: white) written into the content folder: its file.
pub fn write(content: &Path, paint: Option<usize>) -> anyhow::Result<String> {
    let code = paint.and_then(|i| SKINS.get(i)).map_or(PLAIN, |s| s.0);
    let own = format!("UgarteIV_{code}");
    let dir = omsi_cfg::resolve_path(content, crate::light_copy::FOLDER);
    let mut z = zip::ZipArchive::new(Cursor::new(FILES))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let name = f.name()?.to_string();
        // (each lies in a folder with the numbers of the paints it is for)
        let Some((of, name)) = name.split_once('/') else { continue };
        if f.is_dir() || !of.split('-').any(|c| c == code) { continue }
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        let mut from = 0;
        while let Some(k) = data[from..].windows(MARK.len()).position(|w| w == MARK) {
            data[from + k..from + k + MARK.len()].copy_from_slice(own.as_bytes());
            from += k + MARK.len();
        }
        let to = omsi_cfg::resolve_path(&dir, &name.replace("UgarteIV_XXX", &own));
        if std::fs::metadata(&to).is_ok_and(|m| m.len() == data.len() as u64) { continue }
        if let Some(p) = to.parent() { std::fs::create_dir_all(p)? }
        std::fs::write(&to, &data)?;
    }
    Ok(format!("{}\\{own}.bus", crate::light_copy::FOLDER))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every paint is written, is read by the game and finds all its pictures.
    #[test]
    fn every_paint_is_a_whole_bus() {
        let d = std::env::temp_dir().join(format!("oa-ugarte-{}", std::process::id()));
        for i in std::iter::once(None).chain((0..SKINS.len()).map(Some)) {
            let f = write(&d, i).unwrap();
            let p = omsi_cfg::resolve_path(&d, &f);
            let t = omsi_sim::VehicleType::load(&d, &p).unwrap();
            let (lo, hi) = t.model_box().unwrap();
            assert!((10.0..12.5).contains(&(hi.y - lo.y)) && t.def.axles.len() == 2, "{f} {lo} {hi}");
            assert!(t.model.lods.len() == 3 && t.model.meshes.iter().filter(|m| !m.animations.is_empty()).count() >= 4);
            let dirs = [p.parent().unwrap().join("texture")];
            let dirs: Vec<&Path> = dirs.iter().map(|p| p.as_path()).collect();
            for m in &t.meshes { for x in &m.materials { assert!(omsi_texture::find_texture(&x.texture, &dirs).is_some_and(|p| omsi_texture::decode_file(&p).is_ok()), "{f}: {}", x.texture) } }
        }
        assert_eq!(crate::light_copy::paint_of(&SKINS.map(|s| s.1.to_string()), "236 A"), Some(5));
        let _ = std::fs::remove_dir_all(d);
    }
}
