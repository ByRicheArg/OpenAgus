//! Map > Signs: Argentine road signs with one's own words (what they are made of:
//! [`crate::sign_model`]): choose one, write on it, see it, put it on the map; a sign that
//! stands is written on again; and the plates of the real corners put all at once.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use egui::{RichText, TextEdit, Vec2};
use glam::DVec2;

use crate::corners::{self, Corner, Numbers};
use crate::doc::TileKey;
use crate::editor::sign_tool::{Known, Put};
use crate::editor::Editor;
use crate::geo::Georef;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::sign_model::{models, Arrow, At, Flow, Ground, Kind, Panel, Sign, Tint};
use crate::theme::pal;
use crate::ui::prop_row;

/// What the window asks the program to do.
pub enum Ask {
    /// The sign into the hand: to be put with a click.
    Hand,
    /// The sign in the place of the one that is edited.
    Swap(TileKey, i64),
    Corners(Vec<Known>),
    /// The map's real place first.
    Place,
}

/// The ways of the place, the corners' numbers, and why there are none.
type Found = (Vec<corners::Way>, Numbers, Option<String>);

struct Job {
    done: Arc<AtomicU8>,
    rx: Receiver<Result<Found, String>>,
    /// Only the corner nearest to it; within this of it (m).
    one: bool,
    centre: DVec2,
    reach: f64,
}

pub struct SignUi {
    pub open: bool,
    pub sign: Sign,
    model: Option<usize>,
    panel: usize,
    editing: Option<(TileKey, i64)>,
    seen: Option<(Sign, egui::TextureHandle)>,
    small: Vec<egui::TextureHandle>,
    reach: f64,
    two: bool,
    job: Option<Job>,
    status: Option<(String, bool)>,
}

impl Default for SignUi {
    fn default() -> SignUi {
        SignUi { open: false, sign: models().swap_remove(0).1, model: Some(0), panel: 0, editing: None, seen: None, small: Vec::new(), reach: 400.0, two: false, job: None, status: None }
    }
}

fn texture(ctx: &egui::Context, name: &str, p: &image::RgbaImage) -> egui::TextureHandle {
    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], p.as_raw()), egui::TextureOptions::LINEAR)
}

impl SignUi {
    /// Write on one that stands.
    pub fn edit(&mut self, k: TileKey, id: i64, sign: Sign) {
        (self.open, self.sign, self.editing, self.model, self.panel, self.status) = (true, sign, Some((k, id)), None, 0, None);
    }

    /// What came of the corners.
    pub fn told(&mut self, p: &Put) {
        let mut t = format!("{} {}", tr("Corners with their signs put:", "Corners with their signs put:"), p.placed);
        for (n, w) in [(p.no_number, tr("without numbers, which are not known:", "without numbers, which are not known:")), (p.there, tr("had them already:", "had them already:")), (p.no_road, tr("the map has no streets there yet:", "the map has no streets there yet:"))] {
            if n > 0 { t += &format!(" · {w} {n}") }
        }
        self.status = Some((t, p.placed > 0));
    }

    pub fn failed(&mut self, e: String) {
        self.status = Some((e, false));
    }

    /// Ask the open services for the corners round `centre`.
    fn look(&mut self, ctx: &egui::Context, g: Georef, centre: DVec2, one: bool) {
        let reach = if one { 90.0 } else { self.reach };
        let (done, (tx, rx)) = (Arc::new(AtomicU8::new(0)), channel());
        let (d, ctx) = (done.clone(), ctx.clone());
        std::thread::spawn(move || {
            let run = || -> Result<Found, String> {
                // (a street whose nodes lie outside is brought whole with it)
                let c = [DVec2::new(-1.0, -1.0), DVec2::new(1.0, -1.0), DVec2::new(1.0, 1.0), DVec2::new(-1.0, 1.0)].map(|k| g.lat_lon(centre + k * (reach + 60.0)));
                let lo = |f: fn(&(f64, f64)) -> f64| c.iter().map(f).fold(f64::MAX, f64::min);
                let hi = |f: fn(&(f64, f64)) -> f64| c.iter().map(f).fold(f64::MIN, f64::max);
                let ways = corners::parse(&crate::geo::fetch::overpass(&corners::query([lo(|p| p.0), lo(|p| p.1), hi(|p| p.0), hi(|p| p.1)]))?)?;
                d.store(5, Ordering::Relaxed);
                let near = pick(corners::corners(&ways, |a, b| g.world(a, b)), centre, reach, one);
                let places: Vec<(f64, f64)> = near.iter().map(|c| g.lat_lon(c.at)).collect();
                // (the names alone are worth having when the numbers cannot be had)
                let ask = |what: &str, list: &str, q: &[serde_json::Value]| crate::geo::fetch::georef_ar(what, list, q);
                Ok(match if near.is_empty() { Ok(Numbers::new()) } else { corners::numbers(&near, &places, &d, &ask) } {
                    Ok(n) => (ways, n, None),
                    Err(e) => (ways, Numbers::new(), Some(e)),
                })
            };
            let _ = tx.send(run());
            ctx.request_repaint();
        });
        self.status = None;
        self.job = Some(Job { done, rx, one, centre, reach });
    }

    /// The answer of the services, once it is there: the corners to put.
    fn heard(&mut self, g: Option<Georef>) -> Option<Ask> {
        let j = self.job.as_ref()?;
        let r = match j.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("?".to_string()),
            Ok(r) => r,
        };
        let (one, centre, reach) = (j.one, j.centre, j.reach);
        self.job = None;
        let g = g?;
        match r {
            Err(e) => { self.failed(e); None }
            Ok((ways, numbers, why)) => {
                let near = pick(corners::corners(&ways, |a, b| g.world(a, b)), centre, reach, one);
                if near.is_empty() {
                    self.failed(tr("OpenStreetMap has no corner of streets with names there", "OpenStreetMap has no corner of streets with names there").into());
                    return None;
                }
                if let Some(e) = why { log::warn!("numbers of the streets: {e}") }
                let of = |n: &str| numbers.get(n).into_iter().flatten().map(|p| (p.0, g.world(p.1 .0, p.1 .1))).collect::<Vec<_>>();
                Some(Ask::Corners(near.into_iter().map(|c| { let n = [of(&c.streets[0].name), of(&c.streets[1].name)]; (c, n) }).collect()))
            }
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &Editor, georef: Option<Georef>, view: DVec2) -> Option<Ask> {
        let mut ask = self.heard(georef);
        if !self.open {
            return ask;
        }
        if self.job.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(200)) }
        if self.editing.is_some_and(|(k, id)| ed.doc.as_ref().is_none_or(|d| crate::selection::any_object(d, k, id).is_none())) { self.editing = None }
        let mut open = true;
        egui::Window::new(icons::labelled(Icon::Signpost, tr("Signs", "Signs"))).id(egui::Id::new("signs window")).default_pos([220.0, 70.0]).open(&mut open).default_width(440.0).resizable(true).show(ctx, |ui| {
            if self.editing.is_none() { self.shelf(ui) }
            self.picture(ui);
            ui.separator();
            egui::ScrollArea::vertical().max_height(330.0).auto_shrink([false, true]).show(ui, |ui| self.fields(ui, ed));
            ui.separator();
            ui.horizontal_wrapped(|ui| match self.editing {
                Some((k, id)) => {
                    if ui.button(icons::labelled(Icon::Check, tr("Change it on the map", "Change it on the map"))).clicked() { ask = Some(Ask::Swap(k, id)) }
                    if ui.button(tr("Put it as another one", "Put it as another one")).clicked() { self.editing = None; ask = Some(Ask::Hand) }
                    if ui.button(tr("Leave it", "Leave it")).clicked() { self.editing = None }
                }
                None => {
                    if ui.button(icons::labelled(Icon::Add, tr("Put it on the map", "Put it on the map"))).on_hover_text(tr("Then click beside a road: it goes to the kerb and faces its traffic. The wheel turns it; with Shift it goes just where you point", "Then click beside a road: it goes to the kerb and faces its traffic. The wheel turns it; with Shift it goes just where you point")).clicked() { ask = Some(Ask::Hand) }
                }
            });
            if self.sign.kind == Kind::Corner && self.editing.is_none() {
                ui.separator();
                if let Some(a) = self.real(ui, georef, view) { ask = Some(a) }
            }
            if let Some((t, good)) = &self.status { ui.label(RichText::new(t).color(if *good { pal().text_strong } else { pal().error })); }
        });
        self.open = open;
        ask
    }

    /// The signs to begin with.
    fn shelf(&mut self, ui: &mut egui::Ui) {
        let all = models();
        if self.small.len() != all.len() {
            self.small = all.iter().enumerate().map(|(i, m)| texture(ui.ctx(), &format!("sign {i}"), &m.1.front((200, 116)))).collect();
        }
        let size = Vec2::new(100.0, 58.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for (i, (name, s)) in all.into_iter().enumerate() {
                let r = ui.add(egui::Button::new("").min_size(size + Vec2::splat(6.0)).selected(self.model == Some(i))).on_hover_text(name);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                let t = &self.small[i];
                let k = (size.x / t.size_vec2().x).min(size.y / t.size_vec2().y);
                ui.painter().image(t.id(), egui::Rect::from_center_size(r.rect.center(), t.size_vec2() * k), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                if r.clicked() { (self.sign, self.model, self.panel) = (s, Some(i), 0) }
            }
        });
        ui.add_space(4.0);
    }

    /// The sign as it will be.
    fn picture(&mut self, ui: &mut egui::Ui) {
        if self.seen.as_ref().is_none_or(|s| s.0 != self.sign) {
            self.seen = Some((self.sign.clone(), texture(ui.ctx(), "sign as it will be", &self.sign.front((840, 380)))));
        }
        let Some((_, t)) = &self.seen else { return };
        let room = Vec2::new(ui.available_width(), 190.0);
        let k = (room.x / t.size_vec2().x).min(room.y / t.size_vec2().y);
        ui.vertical_centered(|ui| ui.add(egui::Image::new((t.id(), t.size_vec2() * k))));
    }

    fn fields(&mut self, ui: &mut egui::Ui, ed: &Editor) {
        let s = &mut self.sign;
        if s.kind.panels() {
            if s.panels.is_empty() { s.panels.push(Panel::default()) }
            egui::Grid::new("sign kind").num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                prop_row(ui, tr("How it stands", "How it stands"), |ui| {
                    egui::ComboBox::from_id_salt("sign kind").width(230.0).selected_text(s.kind.name()).show_ui(ui, |ui| for k in Kind::ALL.into_iter().filter(|k| k.panels()) { ui.selectable_value(&mut s.kind, k, k.name()); });
                });
            });
            if s.kind == Kind::Gantry {
                ui.horizontal(|ui| {
                    for i in 0..s.panels.len() { ui.selectable_value(&mut self.panel, i, format!("{} {}", tr("Sign", "Sign"), i + 1)); }
                    if s.panels.len() < 3 && ui.small_button("+").on_hover_text(tr("One sign more on the gantry", "One sign more on the gantry")).clicked() {
                        s.panels.push(Panel { text: "MORON".into(), ..Default::default() });
                        self.panel = s.panels.len() - 1;
                    }
                    if s.panels.len() > 1 && ui.small_button("−").on_hover_text(tr("Take this sign off", "Take this sign off")).clicked() { s.panels.remove(self.panel.min(s.panels.len() - 1)); }
                });
            } else {
                self.panel = 0;
            }
            self.panel = self.panel.min(s.panels.len() - 1);
            let p = &mut s.panels[self.panel];
            egui::Grid::new("sign words").num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                prop_row(ui, tr("Colour", "Colour"), |ui| {
                    egui::ComboBox::from_id_salt("sign ground").width(230.0).selected_text(p.ground.name()).show_ui(ui, |ui| for g in Ground::ALL { ui.selectable_value(&mut p.ground, g, g.name()); });
                });
                prop_row(ui, tr("White band on top", "White band on top"), |ui| { ui.add(TextEdit::singleline(&mut p.band).char_limit(60).hint_text(tr("none", "none")).desired_width(280.0)); });
                prop_row(ui, tr("Text", "Текст"), |ui| {
                    ui.add(TextEdit::multiline(&mut p.text).char_limit(240).desired_rows(3).desired_width(280.0)).on_hover_text(tr("A line of the sign on each line. For a distance write it after a bar: MORON | 4", "A line of the sign on each line. For a distance write it after a bar: MORON | 4"));
                });
                prop_row(ui, tr("Arrow", "Arrow"), |ui| { ui.horizontal(|ui| for (a, c) in Arrow::ALL { ui.selectable_value(&mut p.arrow, a, c); }); });
                if p.arrow != Arrow::None {
                    prop_row(ui, tr("Where the arrow is", "Where the arrow is"), |ui| { ui.horizontal(|ui| for (a, c) in [(At::Below, tr("Below", "Below")), (At::Left, tr("At the left", "At the left")), (At::Right, tr("At the right", "At the right"))] { ui.selectable_value(&mut p.at, a, c); }); });
                }
                prop_row(ui, tr("Route", "Route"), |ui| { ui.add(TextEdit::singleline(&mut p.route).char_limit(8).hint_text("RN 7 / RP 4").desired_width(90.0)).on_hover_text(tr("Its shield on the sign: RN for a national route, RP for a province's. With nothing else written, the sign is the shield", "Its shield on the sign: RN for a national route, RP for a province's. With nothing else written, the sign is the shield")); });
                prop_row(ui, tr("White square with a letter", "White square with a letter"), |ui| { ui.add(TextEdit::singleline(&mut p.square).char_limit(3).hint_text("H, E").desired_width(60.0)); });
            });
            egui::Grid::new("sign sizes").num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                prop_row(ui, tr("Letters", "Letters"), |ui| {
                    let mut cm = s.letters * 100.0;
                    if ui.add(egui::Slider::new(&mut cm, 6.0..=45.0).fixed_decimals(0).suffix(" cm")).changed() { s.letters = cm / 100.0 }
                });
                prop_row(ui, tr("Free height under it", "Free height under it"), |ui| { ui.add(egui::Slider::new(&mut s.clear, if s.kind == Kind::Gantry { 4.0..=8.0 } else { 0.5..=8.0 }).fixed_decimals(1).suffix(" m")); });
                match s.kind {
                    Kind::Arm => prop_row(ui, tr("Arm before the sign", "Arm before the sign"), |ui| { ui.add(egui::Slider::new(&mut s.reach, 0.4..=8.0).fixed_decimals(1).suffix(" m")); }),
                    Kind::Gantry => prop_row(ui, tr("Between its columns", "Between its columns"), |ui| {
                        ui.add(egui::Slider::new(&mut s.reach, 6.0..=40.0).fixed_decimals(1).suffix(" m"));
                        if let Some(w) = ed.signs.width { if ui.small_button(format!("{} {w:.1} m", tr("As the road:", "As the road:"))).on_hover_text(tr("The road you last pointed at, from kerb to kerb, and a metre at each side", "The road you last pointed at, from kerb to kerb, and a metre at each side")).clicked() { s.reach = w as f32 + 2.0 } }
                    }),
                    _ => {}
                }
            });
        } else if s.kind == Kind::Km {
            egui::Grid::new("sign km").num_columns(2).show(ui, |ui| prop_row(ui, tr("Kilometre", "Kilometre"), |ui| { ui.add(TextEdit::singleline(&mut s.km).char_limit(6).desired_width(90.0)); }));
        } else {
            let two = s.kind == Kind::Corner;
            egui::Grid::new("sign tint").num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                prop_row(ui, tr("Style", "Стиль"), |ui| { egui::ComboBox::from_id_salt("sign tint").width(230.0).selected_text(s.tint.name()).show_ui(ui, |ui| for t in Tint::ALL { ui.selectable_value(&mut s.tint, t, t.name()); }); });
                prop_row(ui, tr("Town", "Town"), |ui| { ui.add(TextEdit::singleline(&mut s.town).char_limit(40).hint_text(tr("none", "none")).desired_width(230.0)); });
            });
            for (i, p) in s.plates.iter_mut().enumerate().take(if two { 2 } else { 1 }) {
                if two { ui.label(RichText::new([tr("The street you click on", "The street you click on"), tr("The one that crosses it", "The one that crosses it")][i]).strong()); }
                egui::Grid::new(("sign plate", i)).num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                    prop_row(ui, tr("Street name", "Street name"), |ui| { ui.add(TextEdit::singleline(&mut p.name).char_limit(40).desired_width(230.0)); });
                    prop_row(ui, tr("Numbers", "Numbers"), |ui| { ui.add(TextEdit::singleline(&mut p.numbers).char_limit(14).hint_text("800-700").desired_width(110.0)); });
                    prop_row(ui, tr("Way of the traffic", "Way of the traffic"), |ui| { ui.horizontal(|ui| for (f, c) in Flow::ALL { ui.selectable_value(&mut p.flow, f, c); }); });
                    prop_row(ui, tr("Small words over it", "Small words over it"), |ui| { ui.add(TextEdit::singleline(&mut p.band).char_limit(30).hint_text(tr("none", "none")).desired_width(180.0)); });
                });
            }
            egui::Grid::new("sign post").num_columns(2).spacing(Vec2::new(8.0, 5.0)).show(ui, |ui| {
                prop_row(ui, tr("Free height under it", "Free height under it"), |ui| { ui.add(egui::Slider::new(&mut s.clear, 1.9..=4.0).fixed_decimals(1).suffix(" m")); });
                if two { prop_row(ui, tr("Angle between the streets", "Angle between the streets"), |ui| { ui.add(egui::Slider::new(&mut s.cross, 30.0..=330.0).fixed_decimals(0).suffix("°")); }) }
            });
        }
    }

    /// The real corners' own plates.
    fn real(&mut self, ui: &mut egui::Ui, georef: Option<Georef>, view: DVec2) -> Option<Ask> {
        ui.label(RichText::new(tr("The real corners, by themselves", "The real corners, by themselves")).strong());
        ui.label(RichText::new(tr("Each corner gets its true street names and numbers, and the way the cars go on your map. The names come from OpenStreetMap and the numbers from Georef, Argentina's official service: that needs the Internet. The colours and small words are those chosen above", "Each corner gets its true street names and numbers, and the way the cars go on your map. The names come from OpenStreetMap and the numbers from Georef, Argentina's official service: that needs the Internet. The colours and small words are those chosen above")).small().color(pal().text_dim));
        let Some(g) = georef else {
            ui.label(tr("The map has no place on the Earth yet", "The map has no place on the Earth yet"));
            return ui.button(icons::labelled(Icon::Satellite, tr("Find its real place", "Find its real place"))).clicked().then_some(Ask::Place);
        };
        if let Some(j) = &self.job {
            ui.add(egui::ProgressBar::new(j.done.load(Ordering::Relaxed) as f32 / 100.0).text(tr("Asking for the streets and their numbers…", "Asking for the streets and their numbers…")));
            return None;
        }
        ui.horizontal(|ui| {
            ui.label(tr("Up to", "Up to"));
            ui.add(egui::Slider::new(&mut self.reach, 100.0..=2500.0).logarithmic(true).fixed_decimals(0).suffix(" m"));
            ui.label(tr("from the middle of the view", "from the middle of the view"));
        });
        crate::ui::check(ui, &mut self.two, tr("Two posts at each corner, one across from the other", "Two posts at each corner, one across from the other"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(icons::labelled(Icon::Signpost, tr("Put them at all the corners", "Put them at all the corners"))).clicked() { self.look(ui.ctx(), g, view, false) }
            if ui.button(tr("Only at the nearest corner", "Only at the nearest corner")).clicked() { self.look(ui.ctx(), g, view, true) }
        });
        None
    }

    pub fn two(&self) -> bool {
        self.two
    }
}

/// The corners within `reach` of `centre`, or the nearest alone.
fn pick(mut all: Vec<Corner>, centre: DVec2, reach: f64, one: bool) -> Vec<Corner> {
    all.retain(|c| (c.at - centre).length() <= reach);
    all.sort_by(|a, b| (a.at - centre).length().total_cmp(&(b.at - centre).length()));
    if one { all.truncate(1) }
    all
}
