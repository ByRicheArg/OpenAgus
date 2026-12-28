//! The words of the guides shown while a road is drawn (`editor::guides`): how long, how steep,
//! at what angle, each on a small dark plate with its sign.

use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::editor::guides::Says;
use crate::editor::Editor;

const HIGH: f32 = 20.0;

fn text(s: Says) -> String {
    match s {
        Says::Metres(m) if m < 100.0 => format!("{m:.1} m"),
        Says::Metres(m) => format!("{m:.0} m"),
        Says::Degrees(d) if (d - d.round()).abs() < 0.05 => format!("{d:.0}°"),
        Says::Degrees(d) => format!("{d:.1}°"),
        // (no -0.0)
        Says::Slope(p) if p.abs() < 0.05 => "0 %".into(),
        Says::Slope(p) => format!("{p:+.1} %"),
    }
}

fn sign(p: &egui::Painter, s: Says, c: Pos2) {
    let pen = Stroke::new(1.8, Color32::WHITE);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    match s {
        Says::Metres(_) => {
            p.line_segment([at(-6.0, 0.0), at(6.0, 0.0)], pen);
            for x in [-1.0, 1.0] {
                p.line_segment([at(6.0 * x, 0.0), at(3.0 * x, -3.0)], pen);
                p.line_segment([at(6.0 * x, 0.0), at(3.0 * x, 3.0)], pen);
            }
        }
        Says::Degrees(_) => {
            p.line_segment([at(-5.5, 4.5), at(5.5, 4.5)], pen);
            p.line_segment([at(-5.5, 4.5), at(2.5, -4.5)], pen);
        }
        Says::Slope(v) => {
            let k = if v < 0.0 { -1.0 } else { 1.0 };
            p.add(egui::Shape::convex_polygon(vec![at(-6.0 * k, 4.5), at(6.0 * k, 4.5), at(6.0 * k, -4.5)], Color32::WHITE, Stroke::NONE));
        }
    }
}

/// The plates over the view, none on another.
pub fn paint(ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, view: Rect) {
    let notes = ed.guide_notes(cam);
    if notes.is_empty() || !view.is_positive() || !ed.cursor_in_view {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("road guides"))).with_clip_rect(view);
    let mut taken: Vec<Rect> = Vec::new();
    for (at, says) in notes {
        let Some((x, y)) = crate::selection::project(cam, at, view.width(), view.height()) else { continue };
        let c = view.min + Vec2::new(x, y);
        if !view.expand(20.0).contains(c) {
            continue;
        }
        let rows: Vec<_> = says.iter().map(|s| (*s, painter.layout_no_wrap(text(*s), egui::FontId::proportional(12.5), Color32::WHITE))).collect();
        let wide = rows.iter().map(|r| r.1.size().x).fold(0.0, f32::max) + 32.0;
        let size = Vec2::new(wide, rows.len() as f32 * (HIGH + 2.0) - 2.0);
        // (beside, over or under where it belongs when another lies there)
        let step = Vec2::new(size.x + 4.0, HIGH + 3.0);
        let places = [(0.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, -2.0), (0.0, 2.0), (1.0, -1.0), (-1.0, 1.0)];
        let r = places.iter().map(|(i, j)| Rect::from_center_size(c + Vec2::new(i * step.x, j * step.y), size)).find(|r| !taken.iter().any(|t| t.expand(1.0).intersects(*r)));
        let Some(r) = r else { continue };
        taken.push(r);
        for (i, (s, g)) in rows.into_iter().enumerate() {
            let row = Rect::from_min_size(r.min + Vec2::new(0.0, i as f32 * (HIGH + 2.0)), Vec2::new(wide, HIGH));
            painter.rect_filled(row, CornerRadius::same(3), Color32::from_rgba_unmultiplied(24, 29, 38, 225));
            sign(&painter, s, row.left_center() + Vec2::new(13.0, 0.0));
            painter.galley(Pos2::new(row.right() - 6.0 - g.size().x, row.center().y - g.size().y * 0.5), g, Color32::WHITE);
        }
    }
}
