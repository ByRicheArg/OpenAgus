//! Streets of earth, ready to draw: the roadway of trodden earth from photographs, no kerb, and a
//! side of earth and grass.

use crate::install::Roots;
use crate::road_maker::RoadSpec;
use crate::street_photo::{self as sp, Road, Walk};

/// Their widths (m).
const WIDE: [f32; 2] = [6.0, 8.0];

/// The road types, made the first time: the narrower first.
pub fn make(roots: &Roots) -> anyhow::Result<Vec<String>> {
    let tex = roots.content.join("Splines").join("openMapper").join("texture");
    // (its sound under the wheels is that of the installation's own earth)
    let like = crate::editor::installed_earth(&roots.omsi).unwrap_or_default();
    WIDE.iter().map(|w| {
        let side = 1.8;
        let walk = sp::footway(&tex, Walk::Dirt, side, false, false, 1).ok_or_else(|| anyhow::anyhow!("the earth's picture could not be written"))?;
        let spec = RoadSpec { name: format!("{} {w:.0} m", crate::i18n::tr("Earth street", "Earth street")), lanes_fwd: 1, lanes_back: 1, lane_width: w / 2.0, footway: side, kerb: 0.0, photo: Road::Dirt.code().into(), roadway_tex: like.clone(), footway_tex: walk, footway_v: sp::footway_v(), ..Default::default() };
        // (told from a paved one by its file: see `zebra_tool::paved`)
        spec.write(&roots.content)
    }).collect()
}
