//! A map being opened that ends the program (its memory full, most of all): noted on disk while
//! it is read and put up, so that the next time the same map is opened with little of it at once.
//! And how much of a big map is loaded without being asked.

use std::path::{Path, PathBuf};

use crate::doc::Document;

/// About how many objects and roads are put up at once, on a map that has more.
const AT_ONCE: usize = 15_000;
/// The windows of tiles offered.
pub const WINDOWS: [u32; 5] = [9, 25, 49, 100, 225];

fn file() -> PathBuf {
    crate::install::openomsi_data_dir().join("opening.txt")
}

/// The map in `dir` is being opened. Whether the program ended while it was the last time.
pub fn begin(dir: &Path) -> bool {
    begin_in(&file(), dir)
}

fn begin_in(note: &Path, dir: &Path) -> bool {
    let now = dir.to_string_lossy().to_string();
    let before = std::fs::read_to_string(note).is_ok_and(|t| t.trim() == now);
    if let Some(p) = note.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(note, now);
    before
}

/// It is all there, or it was closed as it should be.
pub fn done() {
    let _ = std::fs::remove_file(file());
}

/// How many tiles round the camera to load of a map with more on it than a computer may hold at
/// once (None: all of it).
pub fn window(doc: &Document) -> Option<u32> {
    window_of(doc.tiles.values().map(|t| t.tile.objects.len() + t.tile.splines.len() + t.tile.spline_attachments.len() + t.tile.attach_objects.len()).collect())
}

fn window_of(mut things: Vec<usize>) -> Option<u32> {
    if things.iter().sum::<usize>() <= AT_ONCE {
        return None;
    }
    // (by its fullest quarter: a town is not spread evenly over its map)
    things.sort_unstable_by(|a, b| b.cmp(a));
    let some = things.len().div_ceil(4);
    let full = (things[..some].iter().sum::<usize>() / some).max(1);
    let n = WINDOWS.into_iter().rev().find(|n| *n as usize * full <= AT_ONCE).unwrap_or(WINDOWS[0]);
    (things.len() > n as usize).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_map_is_loaded_by_parts() {
        assert_eq!(window_of(vec![100; 100]), None, "a map of ten thousand things is all loaded");
        assert_eq!(window_of(vec![300; 200]), Some(49));
        assert_eq!(window_of(vec![2000; 60]), Some(9));
        // (a dense town in a wide empty country goes by the town)
        let mut v = vec![2; 400];
        v.extend([900; 100]);
        assert_eq!(window_of(v), Some(9));
        assert_eq!(window_of(vec![20_000]), None, "one tile is not divided");
    }

    #[test]
    fn a_map_that_ended_the_program_is_known_again() {
        let d = std::env::temp_dir().join(format!("oa-opening-{}", std::process::id()));
        let note = d.join("opening.txt");
        assert!(!begin_in(&note, Path::new("maps/A")));
        assert!(begin_in(&note, Path::new("maps/A")));
        assert!(!begin_in(&note, Path::new("maps/B")));
        let _ = std::fs::remove_dir_all(d);
    }
}
