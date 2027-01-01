//! An object at random of the list in front of the person: the folder open in the Assets browser,
//! the favourites, a shelf, or what was searched for.

use super::*;

/// What to choose from, as the lists on the screen show it.
fn pool(st: &mut UiState, ed: &Editor, lib: &Library) -> Vec<String> {
    let all: Vec<&crate::library::Asset> = if st.assets.open {
        st.assets.objects(lib, &st.favourites)
    } else if st.dock.shown(ed) {
        dock_tools::objects(st, lib)
    } else {
        lib.filter(Kind::Object, st.object_cat, &st.search).collect()
    };
    // (not what only the editor shows, nor what wants settings of its own)
    let plain: Vec<String> = all.iter().filter(|a| a.category != Category::Technical && !a.is_entry_point && !a.is_bus_stop && !a.light_head).map(|a| a.rel.clone()).collect();
    if plain.is_empty() { all.iter().map(|a| a.rel.clone()).collect() } else { plain }
}

/// Another object in hand, none twice before all of them were. `say`: its name is told.
pub fn random_object(st: &mut UiState, ed: &mut Editor, lib: &Library, say: bool) {
    let mut from = pool(st, ed, lib);
    if from.is_empty() {
        ed.random_each = false;
        ed.toast(tr("Open a folder with objects first, or star some", "Open a folder with objects first, or star some"));
        return;
    }
    let low = |r: &str| r.to_lowercase();
    let now = ed.object_type.as_deref().map(low);
    if from.iter().all(|r| ed.random_seen.contains(&low(r))) { ed.random_seen.clear() }
    let left: Vec<String> = from.iter().filter(|r| !ed.random_seen.contains(&low(r)) && Some(low(r)) != now).cloned().collect();
    if !left.is_empty() { from = left }
    let rel = from[((ed.chance() * from.len() as f64) as usize).min(from.len() - 1)].clone();
    ed.random_seen.insert(low(&rel));
    if ed.tool != Tool::Objects { ed.set_tool(Tool::Objects) }
    ed.plant_brush = false;
    if say && let Some(a) = lib.find(&rel) { ed.toast(a.name.clone()) }
    st.dock.show_object(&rel);
    ed.object_type = Some(rel);
}
