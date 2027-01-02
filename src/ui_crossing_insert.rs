//! The Roads tool's crossing tool: with the box ticked a click puts a zebra crossing on the
//! junction's arm or into the street there (see [`crate::editor::zebra_tool`]), until it is
//! switched off.

use egui::Margin;

use crate::crossing_insert::Ask;
use crate::editor::{zebra_tool::Which, Editor};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::ui::check;

/// Its tick box and, while it is on, whether the crossing gets lights.
pub fn options(ui: &mut egui::Ui, ed: &mut Editor) {
    let others = ed.bus_pocket || ed.fork_tool || ed.roundabout || ed.multi.on;
    let lamps = ed.insert_crossing.lamps;
    let r = check(ui, &mut ed.insert_crossing.on, if ed.insert_crossing.ramps { icons::labelled(Icon::Walk, tr("Ramps at corners", "Ramps at corners")) } else if ed.insert_crossing.water { icons::labelled(Icon::Junction, tr("Water at the corners", "Water at the corners")) } else if lamps { icons::labelled(Icon::Traffic, tr("Traffic lights", "Светофоры")) } else { icons::labelled(Icon::Walk, tr("Insert crossing", "Вставить переход")) });
    let r = r.on_hover_text(tr("Tick it, then press on a road: a short piece of the same road is cut in there with zebra bars, lowered kerbs and a footpath across joined to the footways on both sides. Cars give way to people on it. One undo takes it away; in its properties it can get lights or be taken out again", "Включите и нажмите на дорогу: в неё вставляется короткий кусок той же дороги с зеброй, опущенными бордюрами и тропой поперёк, соединённой с тротуарами с обеих сторон. Машины уступают людям на нём. Одна отмена убирает его; в его свойствах можно добавить светофор или убрать переход"));
    if r.changed() && ed.insert_crossing.on {
        ed.bus_pocket = false;
        ed.fork_tool = false;
        ed.roundabout = false;
        if ed.multi.on {
            ed.multi.on = false;
            ed.multi.stop();
        }
        ed.replan = true;
    } else if ed.insert_crossing.on && others && !ed.insert_crossing.others_were {
        // (another of the Roads tool's tools ticked: this one gives way)
        ed.insert_crossing.on = false;
    }
    ed.insert_crossing.others_were = ed.bus_pocket || ed.fork_tool || ed.roundabout || ed.multi.on;
    if !ed.insert_crossing.on {
        return;
    }
    if ed.insert_crossing.water {
        ui.label(egui::RichText::new(tr("At a corner, click on the street the rain water crosses: a channel of concrete goes from kerb to kerb, a little lower than the street. Click again to take it away.", "At a corner, click on the street the rain water crosses: a channel of concrete goes from kerb to kerb, a little lower than the street. Click again to take it away.")).small().color(crate::theme::pal().text_dim));
        ui.label(egui::RichText::new(tr("On the whole map", "On the whole map")).strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("All the corners", "All the corners")).on_hover_text(tr("At every junction the water runs along the main street and crosses those that come into it. Earth streets get none. One undo takes them all away", "At every junction the water runs along the main street and crosses those that come into it. Earth streets get none. One undo takes them all away")).clicked() { ed.insert_crossing.ask = Some(Ask::Water(true)) }
            if ui.button(tr("Take them all away", "Take them all away")).clicked() { ed.insert_crossing.ask = Some(Ask::Water(false)) }
        });
        return;
    }
    if ed.insert_crossing.ramps {
        ui.label(egui::RichText::new(tr("At a corner, click on the street: both its kerbs come down in a ramp for wheelchairs, where its zebra crossing is or would be. Click again to take them away.", "At a corner, click on the street: both its kerbs come down in a ramp for wheelchairs, where its zebra crossing is or would be. Click again to take them away.")).small().color(crate::theme::pal().text_dim));
        ui.label(egui::RichText::new(tr("On the whole map", "On the whole map")).strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("All the corners", "All the corners")).on_hover_text(tr("Every street into every junction whose footways are wide enough. One undo takes them all away", "Every street into every junction whose footways are wide enough. One undo takes them all away")).clicked() { ed.insert_crossing.ask = Some(Ask::Ramps(true)) }
            if ui.button(tr("Take them all away", "Take them all away")).clicked() { ed.insert_crossing.ask = Some(Ask::Ramps(false)) }
        });
        return;
    }
    if ed.insert_crossing.lamps {
        ui.label(egui::RichText::new(tr("Click on a junction: it gets traffic lights, or loses them. Their times are in its properties.", "Click on a junction: it gets traffic lights, or loses them. Their times are in its properties.")).small().color(crate::theme::pal().text_dim));
        return;
    }
    egui::Frame::new().inner_margin(Margin { left: 18, ..Default::default() }).show(ui, |ui| {
        check(ui, &mut ed.insert_crossing.lights, tr("With lights on request", "Со светофором по вызову")).on_hover_text(tr("Lights that stay green for the vehicles until somebody waiting at the crossing asks, with heads for the cars and for the people on both kerbs", "Светофор, который горит зелёным для транспорта, пока ожидающий у перехода не вызовет, с головками для машин и для людей на обоих бордюрах"));
        ui.label(egui::RichText::new(tr("Click by a corner: that street gets it, or loses it. Click further along: one in the middle of the block.", "Click by a corner: that street gets it, or loses it. Click further along: one in the middle of the block.")).small().color(crate::theme::pal().text_dim));
        ui.label(egui::RichText::new(tr("On the whole map", "On the whole map")).strong());
        ui.horizontal_wrapped(|ui| {
            let r = ui.button(tr("Junctions with traffic lights", "Junctions with traffic lights")).on_hover_text(tr("Every street into a junction with traffic lights gets its zebra crossing. One undo takes them all away", "Every street into a junction with traffic lights gets its zebra crossing. One undo takes them all away"));
            if r.clicked() { ed.insert_crossing.ask = Some(Ask::Map(Which::Lights, true)) }
            let r = ui.button(tr("All the junctions", "All the junctions")).on_hover_text(tr("Every paved street into every junction gets its zebra crossing. One undo takes them all away", "Every paved street into every junction gets its zebra crossing. One undo takes them all away"));
            if r.clicked() { ed.insert_crossing.ask = Some(Ask::Map(Which::All, true)) }
            if ui.button(tr("Take them all away", "Take them all away")).clicked() { ed.insert_crossing.ask = Some(Ask::Map(Which::All, false)) }
        });
    });
}
