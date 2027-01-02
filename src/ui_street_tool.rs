//! The settings of what is done to a street with a click (see
//! [`crate::editor::street_tool`]): in the panel at the side with the list of what there is,
//! under the cards without it.

use egui::{Margin, RichText};

use crate::editor::lane_buttons::Which;
use crate::editor::street_tool::{Does, WayIn};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::junction::hump::Shape;
use crate::theme::pal;
use crate::ui::check;

pub const HUMPS: [Shape; 8] = [Shape::Hump, Shape::Round, Shape::Rubber, Shape::Studs, Shape::Table, Shape::Dip, Shape::Holes, Shape::Patches];
pub const LANES: [(Which, bool); 6] = [(Which::Both, true), (Which::Right, true), (Which::Left, true), (Which::Both, false), (Which::Right, false), (Which::Left, false)];

pub fn name(d: Does) -> &'static str {
    match d {
        Does::Hump(s) => crate::ctx_menu::items::hump_name(s),
        Does::Garage => tr("Garage entrance", "Garage entrance"),
        Does::End(false) => tr("Dead end with a kerb", "Dead end with a kerb"),
        Does::End(true) => tr("Dead end with a circle", "Dead end with a circle"),
        Does::Lane(w, add) => crate::ctx_menu::items::lanes_name(w, add),
        Does::Join => tr("Join the lanes of a junction", "Join the lanes of a junction"),
        Does::Walk(true) => tr("Kerb alone, no footway", "Kerb alone, no footway"),
        Does::Walk(false) => tr("Give the footway back", "Give the footway back"),
    }
}

pub fn hint(d: Does) -> &'static str {
    match d {
        Does::Hump(_) => tr("Click on the street, where it is to be", "Click on the street, where it is to be"),
        Does::Garage => tr("Click on the kerb, before the gate", "Click on the kerb, before the gate"),
        Does::End(_) => tr("Click near the free end of a street", "Click near the free end of a street"),
        Does::Lane(..) | Does::Walk(_) => tr("Click on the street", "Click on the street"),
        Does::Join => tr("Click on a junction", "Click on a junction"),
    }
}

/// A kind of entrance: its name and what it is.
pub fn way_in(w: WayIn) -> (&'static str, &'static str) {
    match w {
        WayIn::Lowered => (tr("Footway lowered flat", "Footway lowered flat"), tr("The kerb and the whole footway come down to the street, with a slope either side", "The kerb and the whole footway come down to the street, with a slope either side")),
        WayIn::Mouth => (tr("Mouth of asphalt, for buses", "Mouth of asphalt, for buses"), tr("The street's asphalt goes in between rounded kerbs, as at a junction: for depots and terminals", "The street's asphalt goes in between rounded kerbs, as at a junction: for depots and terminals")),
        WayIn::Earth => (tr("Of earth", "Of earth"), tr("Trodden earth with uneven edges, on an earth street or a paved one", "Trodden earth with uneven edges, on an earth street or a paved one")),
        WayIn::Over => (tr("Ramp over the kerb", "Ramp over the kerb"), tr("Laid on top: the street is not cut. For gates close together", "Laid on top: the street is not cut. For gates close together")),
    }
}

/// What matters of what is in hand.
pub fn rows(ui: &mut egui::Ui, ed: &mut Editor) {
    let small = |ui: &mut egui::Ui, t: &str| { ui.label(RichText::new(t).small().color(pal().text_dim)); };
    let d = ed.street.does;
    small(ui, hint(d));
    match d {
        Does::Garage => {
            let was = ed.street.way_in;
            for w in [WayIn::Lowered, WayIn::Mouth, WayIn::Earth, WayIn::Over] {
                let (t, more) = way_in(w);
                ui.radio_value(&mut ed.street.way_in, w, t).on_hover_text(more);
            }
            // (a yard's is as wide as a bus needs to turn in)
            if was != ed.street.way_in { (ed.street.wide, ed.street.into) = match ed.street.way_in { WayIn::Mouth => (7.0, 3.0), WayIn::Earth => (3.5, 4.0), _ => (3.0, 0.0) } }
            ui.horizontal(|ui| {
                ui.label(tr("Width", "Ширина"));
                ui.add(egui::DragValue::new(&mut ed.street.wide).range(2.0..=if ed.street.way_in == WayIn::Over { 8.0 } else { 20.0 }).speed(0.05).max_decimals(1).suffix(" m"));
            });
            if ed.street.way_in != WayIn::Over {
                ui.horizontal(|ui| {
                    ui.label(tr("Into the plot", "Into the plot"));
                    ui.add(egui::DragValue::new(&mut ed.street.into).range(0.0..=40.0).speed(0.1).max_decimals(1).suffix(" m"));
                });
                small(ui, tr("To change it or take it out, click on it with Select", "To change it or take it out, click on it with Select"));
            }
            small(ui, tr("The buildings made by Open Agus with a garage gate can have theirs all at once: right click on one", "The buildings made by Open Agus with a garage gate can have theirs all at once: right click on one"));
        }
        Does::Hump(Shape::Holes | Shape::Patches) => small(ui, tr("Each click makes others. To change their depth, or for others in the same place, click on it with Select", "Each click makes others. To change their depth, or for others in the same place, click on it with Select")),
        Does::Hump(_) => small(ui, tr("To take it off or change its height, click on it with Select", "To take it off or change its height, click on it with Select")),
        Does::Lane(..) => {
            ui.radio_value(&mut ed.street.on_through, false, tr("From junction to junction", "From junction to junction"));
            ui.radio_value(&mut ed.street.on_through, true, tr("The whole street", "The whole street"));
            small(ui, tr("The street gets wider or narrower, what stands on its footways moves with it, and its junctions are made again", "The street gets wider or narrower, what stands on its footways moves with it, and its junctions are made again"));
        }
        Does::Join => crate::ui_lane_conn::alone(ui, ed),
        Does::Walk(_) => {
            ui.radio_value(&mut ed.street.one_side, false, tr("Both sides", "Both sides"));
            ui.radio_value(&mut ed.street.one_side, true, tr("Only the side clicked on", "Only the side clicked on"));
            ui.add_space(4.0);
            ui.radio_value(&mut ed.street.on_through, false, tr("From junction to junction", "From junction to junction"));
            ui.radio_value(&mut ed.street.on_through, true, tr("The whole street", "The whole street"));
            small(ui, tr("What stood on the footway stays where it is, on the ground", "What stood on the footway stays where it is, on the ground"));
        }
        Does::End(_) => {}
    }
}

/// In the panel at the side: the tool, and all it does.
pub fn options(ui: &mut egui::Ui, ed: &mut Editor) {
    let mut on = ed.street.on;
    let r = check(ui, &mut on, icons::labelled(Icon::Slope, tr("Humps, garage entrances and lanes", "Humps, garage entrances and lanes")));
    if r.on_hover_text(tr("Tick it, choose, and click on a street", "Tick it, choose, and click on a street")).changed() {
        ed.road_tools_off();
        ed.street.on = on;
        ed.replan = true;
    }
    if !ed.street.on { return }
    egui::Frame::new().inner_margin(Margin { left: 18, ..Default::default() }).show(ui, |ui| {
        egui::ComboBox::from_id_salt("street does").width(240.0).height(420.0).selected_text(name(ed.street.does)).show_ui(ui, |ui| {
            let all = HUMPS.into_iter().map(Does::Hump).chain([Does::Garage, Does::End(false), Does::End(true)]).chain(LANES.into_iter().map(|(w, a)| Does::Lane(w, a))).chain([Does::Walk(true), Does::Walk(false), Does::Join]);
            for d in all { ui.selectable_value(&mut ed.street.does, d, name(d)); }
        });
        rows(ui, ed);
    });
}
