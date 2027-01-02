//! Where the others work: each editor sends its cursor on the ground, what it has selected
//! and its tool (a few times a second at most, only when it changed); the view draws the
//! others' cursors with their names and their selection in their colours.

use std::time::{Duration, Instant};

use std::collections::HashMap;

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use glam::DVec3;
use openmapper_collab::{Peer, Presence};

use crate::doc::{tile_origin, Sel};
use crate::editor::{Editor, Tool};
use crate::i18n::tr;

/// The least time between two presences sent.
const EVERY: Duration = Duration::from_millis(100);
/// The same presence sent again this often (somebody standing still stays drawn).
const AGAIN: Duration = Duration::from_secs(3);
/// How long the others' presence is drawn after it was last heard.
pub const SEEN_FOR: Duration = Duration::from_secs(10);
/// Selected things sent at most (a box over a town selects thousands).
const MAX_SELECTED: usize = 200;

/// This editor's presence now.
pub fn mine(ed: &Editor) -> Presence {
    // (to a tenth of a metre: the cursor's jitter is not worth sending)
    let cursor = ed.cursor.filter(|_| ed.cursor_in_view).map(|c| [(c.x * 10.0).round() / 10.0, (c.y * 10.0).round() / 10.0, (c.z * 10.0).round() / 10.0]);
    let selected = ed
        .selected
        .iter()
        .chain(&ed.also)
        .take(MAX_SELECTED)
        .map(|s| match *s {
            Sel::Object(k, id) | Sel::Spline(k, id) | Sel::Attached(k, id) => (k.0, k.1, id),
        })
        .collect();
    Presence { cursor, selected, tool: format!("{:?}", ed.tool), view: None }
}

/// Keeps what was sent last: a change goes out at most every `EVERY`, the same every `AGAIN`.
#[derive(Default)]
pub struct Sender {
    last: Option<(Instant, Presence)>,
}

impl Sender {
    /// The presence to send now, if any.
    pub fn next(&mut self, now: Instant, p: Presence) -> Option<Presence> {
        if let Some((at, last)) = &self.last {
            let since = now.duration_since(*at);
            if since < EVERY || (*last == p && since < AGAIN) {
                return None;
            }
        }
        self.last = Some((now, p.clone()));
        Some(p)
    }
}

/// How long what somebody said stays beside their cursor.
const SAID_FOR: Duration = Duration::from_secs(9);

pub fn color_of(p: &Peer) -> Color32 {
    Color32::from_rgb(p.color[0], p.color[1], p.color[2])
}

/// One or two letters for a name.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| c.is_whitespace() || c == '_' || c == '-' || c == '.').filter(|w| !w.is_empty()).collect();
    let letters: String = if let [one] = words.as_slice() { one.chars().take(2).collect() } else { words.iter().take(2).filter_map(|w| w.chars().next()).collect() };
    letters.to_uppercase()
}

/// A person as a round badge of their colour.
pub fn badge(p: &egui::Painter, at: Pos2, r: f32, peer: &Peer) {
    let c = color_of(peer);
    p.circle(at, r, c, Stroke::new(1.5, Color32::WHITE));
    p.circle_stroke(at, r + 1.2, Stroke::new(1.0, Color32::from_black_alpha(120)));
    p.text(at, Align2::CENTER_CENTER, initials(&peer.name), FontId::proportional(r * 0.95), crate::theme::ink_on(c));
}

/// What somebody is at, in a few words.
pub fn doing(p: &Presence) -> String {
    if p.selected.len() > 1 { return tr("{n} things selected", "{n} things selected").replace("{n}", &p.selected.len().to_string()) }
    // (each editor names its tools in its own language: told apart by what does not change)
    match Tool::ALL.into_iter().find(|t| format!("{t:?}") == p.tool) {
        Some(Tool::Select) => if p.selected.is_empty() { tr("Looking around", "Looking around") } else { tr("With one thing selected", "With one thing selected") },
        Some(Tool::Roads) => tr("Streets and roads", "Streets and roads"),
        Some(t) => t.label(),
        None => "",
    }.to_string()
}

/// Where somebody works: their cursor, or what they look at.
pub fn place(p: &Presence) -> Option<DVec3> {
    p.cursor.map(DVec3::from_array).or_else(|| p.view.map(|v| DVec3::new(v[0], v[1], v[2])))
}

/// Metres, in short.
pub fn far(d: f64) -> String {
    if d < 995.0 { format!("{:.0} m", (d / 5.0).round() * 5.0) } else { format!("{:.1} km", d / 1000.0) }
}

/// Where a ray from the middle of `r` this way leaves it.
fn edge(r: Rect, way: Vec2) -> Pos2 {
    let (h, w) = (r.size() * 0.5, way.normalized());
    let t = (h.x / w.x.abs().max(1e-4)).min(h.y / w.y.abs().max(1e-4));
    r.center() + w * t
}

/// The others over the view (`view`: what of it nothing covers): what each has selected with their name, their cursor, and at the
/// edge an arrow to those who work somewhere else.
pub fn paint(ctx: &egui::Context, c: &super::Collab, ed: &Editor, cam: &crate::camera::Camera, whole: Rect, view: Rect) {
    let (Some(l), Some(doc)) = (c.live(), ed.doc.as_ref()) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("collab presence"))).with_clip_rect(view);
    let at = |p: DVec3| crate::selection::project(cam, p, whole.width(), whole.height()).map(|(x, y)| whole.min + Vec2::new(x, y));
    // (where each cursor is shown: it follows the one told a few times a second, smoothly)
    let id = egui::Id::new("collab cursors");
    let mut shown: HashMap<u32, DVec3> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    shown.retain(|k, _| l.seen.contains_key(k));
    let k = 1.0 - (-(ctx.input(|i| i.stable_dt) as f64).min(0.1) * 14.0).exp();
    let mut edges: Vec<Pos2> = Vec::new();
    let mut moving = false;
    for (id, (p, heard)) in &l.seen {
        if *id == l.you.id || heard.elapsed() > SEEN_FOR { continue }
        let Some(peer) = l.peers.iter().find(|q| q.id == *id) else { continue };
        let color = color_of(peer);
        let dark = Color32::from_black_alpha(150);
        let mut first: Option<Pos2> = None;
        for &(x, y, sid) in &p.selected {
            let k = (x, y);
            if let Some(o) = doc.object(k, sid) {
                let Some(s) = at(doc.object_world(k, o, false) + DVec3::Z * 0.5) else { continue };
                painter.circle_stroke(s, 12.0, Stroke::new(6.0, dark));
                painter.circle_stroke(s, 12.0, Stroke::new(3.0, color));
                first = first.or(Some(s).filter(|s| view.contains(*s)));
            } else if let Some(sp) = doc.spline(k, sid) {
                let curve = omsi_geometry::SplineCurve::from_map(sp, tile_origin(k));
                let pts: Vec<Pos2> = (0..=12).filter_map(|i| at(curve.point_at(sp.length * i as f64 / 12.0) + DVec3::Z * 0.3)).collect();
                if pts.len() < 2 { continue }
                first = first.or(pts.get(pts.len() / 2).copied().filter(|s| view.contains(*s)));
                painter.add(Shape::line(pts.clone(), Stroke::new(8.0, dark)));
                painter.add(Shape::line(pts, Stroke::new(4.5, color)));
            }
        }
        let said = l.said.get(id).filter(|s| s.1.elapsed() < SAID_FOR).map(|s| s.0.as_str());
        let cursor = p.cursor.map(|to| {
            let to = DVec3::from_array(to);
            let now = shown.entry(*id).or_insert(to);
            if (to - *now).length() > 300.0 { *now = to } else { *now += (to - *now) * k }
            moving |= (to - *now).length() > 0.05;
            *now
        });
        if cursor.is_none() { shown.remove(id); }
        let on = cursor.and_then(at).filter(|s| view.shrink(4.0).contains(*s));
        // (what they hold is theirs even when their pointer is over their menus)
        if let Some(s) = first.filter(|s| on.is_none_or(|o| (o - *s).length() > 150.0)) {
            tag(&painter, s + Vec2::new(14.0, -28.0), peer, "", None, view);
        }
        if let Some(s) = on {
            pointer(&painter, s, color);
            tag(&painter, s + Vec2::new(16.0, 14.0), peer, &doing(p), said, view);
            continue;
        }
        if first.is_some() { continue }
        let Some(w) = place(p) else { continue };
        let inside = view.shrink2(Vec2::new(34.0, 34.0));
        // (looking at what is in this view too, without the pointer on it)
        if let Some(s) = at(w).filter(|s| p.cursor.is_none() && inside.contains(*s)) {
            badge(&painter, s, 11.0, peer);
            tag(&painter, s + Vec2::new(14.0, -12.0), peer, &doing(p), said, view);
            continue;
        }
        let d = (w - cam.smooth_target_now()).truncate();
        let fwd = crate::roads::dir(cam.yaw);
        let way = Vec2::new((d.x * fwd.y - d.y * fwd.x) as f32, -(d.dot(fwd)) as f32);
        if way.length() < 1.0 { continue }
        let mut s = edge(inside, way);
        // (two people the same way: one beside the other)
        for _ in 0..8 {
            if edges.iter().all(|e| (*e - s).length() > 38.0) { break }
            s = (s + if (s.x - inside.left()).abs() < 1.0 || (s.x - inside.right()).abs() < 1.0 { Vec2::new(0.0, 40.0) } else { Vec2::new(70.0, 0.0) }).clamp(inside.min, inside.max);
        }
        edges.push(s);
        let (u, side) = (way.normalized(), way.normalized().rot90());
        painter.add(Shape::convex_polygon(vec![s + u * 27.0, s + u * 13.0 + side * 10.0, s + u * 13.0 - side * 10.0], color, Stroke::new(1.5, Color32::WHITE)));
        badge(&painter, s, 15.0, peer);
        let text = painter.layout_no_wrap(format!("{}  {}", peer.name, far(d.length())), FontId::proportional(13.0), Color32::WHITE);
        let left = s.x > view.center().x;
        let min = Pos2::new(if left { s.x - 22.0 - text.size().x - 12.0 } else { s.x + 22.0 }, s.y - text.size().y * 0.5 - 3.0);
        painter.rect_filled(Rect::from_min_size(min, text.size() + Vec2::new(12.0, 6.0)), CornerRadius::same(6), Color32::from_black_alpha(190));
        painter.galley(min + Vec2::new(6.0, 3.0), text, Color32::WHITE);
    }
    ctx.data_mut(|d| d.insert_temp(id, shown));
    if moving { ctx.request_repaint() }
}

/// A pointer of their colour.
fn pointer(p: &egui::Painter, at: Pos2, color: Color32) {
    let pts: Vec<Pos2> = [(0.0, 0.0), (0.0, 20.0), (5.2, 15.4), (9.0, 23.0), (12.6, 21.2), (9.0, 13.8), (15.6, 13.0)].iter().map(|(x, y)| at + Vec2::new(*x, *y)).collect();
    p.add(Shape::closed_line(pts.clone(), Stroke::new(5.0, Color32::from_black_alpha(150))));
    // (not convex: the head and the tail apart)
    for part in [[0usize, 1, 2].as_slice(), &[0, 2, 5], &[0, 5, 6], &[2, 3, 4, 5]] {
        p.add(Shape::convex_polygon(part.iter().map(|i| pts[*i]).collect(), color, Stroke::new(0.5, color)));
    }
    p.add(Shape::closed_line(pts, Stroke::new(1.8, Color32::WHITE)));
}

/// Who it is, what they do, and what they just said.
fn tag(p: &egui::Painter, at: Pos2, peer: &Peer, doing: &str, said: Option<&str>, view: Rect) {
    let color = color_of(peer);
    let ink = crate::theme::ink_on(color);
    // (names and chat are shown as plain text)
    let name = p.layout_no_wrap(peer.name.clone(), FontId::proportional(16.0), ink);
    let what = (!doing.is_empty()).then(|| p.layout_no_wrap(doing.to_string(), FontId::proportional(12.0), Color32::WHITE));
    let words = said.map(|s| p.layout(s.chars().take(160).collect(), FontId::proportional(14.0), Color32::from_gray(20), 220.0));
    let (n, w) = (name.size() + Vec2::new(16.0, 6.0), what.as_ref().map_or(Vec2::ZERO, |g| g.size() + Vec2::new(14.0, 5.0)));
    let size = Vec2::new(n.x.max(w.x), n.y + w.y);
    let min = at.clamp(view.min, (view.max - size).max(view.min));
    let all = Rect::from_min_size(min, size);
    let r = Rect::from_min_size(min, Vec2::new(size.x, n.y));
    p.rect_filled(all.expand(1.5), CornerRadius::same(7), Color32::from_black_alpha(170));
    let under = if what.is_some() { 0 } else { 6 };
    p.rect_filled(r, CornerRadius { nw: 6, ne: 6, sw: under, se: under }, color);
    p.galley(r.min + Vec2::new(8.0, 3.0), name, ink);
    if let Some(g) = what { p.galley(Pos2::new(min.x + 7.0, r.max.y + 2.0), g, Color32::WHITE); }
    if let Some(g) = words {
        let b = Rect::from_min_size(Pos2::new(min.x, all.max.y + 5.0), g.size() + Vec2::new(16.0, 10.0));
        p.rect(b, CornerRadius::same(8), Color32::from_gray(245), Stroke::new(2.0, color), egui::StrokeKind::Outside);
        p.galley(b.min + Vec2::new(8.0, 5.0), g, Color32::from_gray(20));
    }
}

/// Who is in, in the view's corner: a click goes to where they work, another follows them.
pub fn strip(ctx: &egui::Context, c: &mut super::Collab, cam: &crate::camera::Camera, view: Rect) {
    let Some(l) = c.live() else { return };
    let others: Vec<(Peer, Option<Presence>)> = l.peers.iter().filter(|p| p.id != l.you.id).map(|p| (p.clone(), l.seen.get(&p.id).filter(|s| s.1.elapsed() < SEEN_FOR).map(|s| s.0.clone()))).collect();
    if others.is_empty() { return }
    let (mut go, mut follow) = (None, c.follow);
    egui::Area::new(egui::Id::new("collab people")).fixed_pos(view.left_top() + Vec2::new(12.0, 12.0)).order(egui::Order::Middle).constrain_to(view).show(ctx, |ui| {
        for (peer, p) in &others {
            let on = follow == Some(peer.id);
            let d = p.as_ref().and_then(place).map(|w| (w - cam.smooth_target_now()).truncate().length());
            let second = match (on, d) {
                (true, _) => tr("Following", "Following").to_string(),
                (_, Some(d)) => [p.as_ref().map(doing).unwrap_or_default(), far(d)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "),
                _ => tr("Away for now", "Away for now").to_string(),
            };
            let name = ui.painter().layout_no_wrap(peer.name.clone(), FontId::proportional(14.0), Color32::WHITE);
            let what = ui.painter().layout_no_wrap(second, FontId::proportional(11.5), Color32::from_gray(205));
            let (r, resp) = ui.allocate_exact_size(Vec2::new(44.0 + name.size().x.max(what.size().x) + 12.0, 38.0), Sense::click());
            let fill = Color32::from_black_alpha(if resp.hovered() { 225 } else { 185 });
            ui.painter().rect(r, CornerRadius::same(19), fill, Stroke::new(if on { 3.0 } else { 1.5 }, color_of(peer)), egui::StrokeKind::Inside);
            badge(ui.painter(), Pos2::new(r.left() + 19.0, r.center().y), 14.0, peer);
            ui.painter().galley(Pos2::new(r.left() + 42.0, r.top() + 3.0), name, Color32::WHITE);
            ui.painter().galley(Pos2::new(r.left() + 42.0, r.top() + 20.0), what, Color32::WHITE);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Click: go to where they work. Double click: follow their view, until you move yours", "Click: go to where they work. Double click: follow their view, until you move yours"));
            if resp.double_clicked() { follow = Some(peer.id) } else if resp.clicked() { if on { follow = None } else { go = Some(peer.id) } }
            ui.add_space(4.0);
        }
    });
    c.follow = follow;
    if go.is_some() { c.look_at = go }
}

impl super::Collab {
    /// Where the view is to go, and from how far: to somebody, once or all the time.
    pub fn view_to(&mut self) -> Option<(DVec3, f64)> {
        let once = self.look_at.take();
        let of = |id: u32| self.live().and_then(|l| l.seen.get(&id)).map(|s| &s.0);
        if let Some(p) = once.and_then(of) {
            let v = p.view.map_or(250.0, |v| v[3]);
            return place(p).map(|w| (w, v.clamp(60.0, 600.0)));
        }
        let v = self.follow.and_then(of)?.view?;
        Some((DVec3::new(v[0], v[1], v[2]), v[3]))
    }

    /// The others on a map from above: where, their colour, their letters.
    pub fn people_at(&self) -> Vec<(glam::DVec2, Peer)> {
        let Some(l) = self.live() else { return Vec::new() };
        l.seen.iter().filter(|(id, s)| **id != l.you.id && s.1.elapsed() < SEEN_FOR).filter_map(|(id, s)| Some((place(&s.0)?.truncate(), l.peers.iter().find(|p| p.id == *id)?.clone()))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_goes_when_it_changed_and_not_too_often() {
        let mut s = Sender::default();
        let t = Instant::now();
        let p = |x: f64| Presence { cursor: Some([x, 0.0, 0.0]), ..Default::default() };
        assert!(s.next(t, p(1.0)).is_some());
        // (the same again: nothing; another too soon: nothing)
        assert!(s.next(t + Duration::from_millis(500), p(1.0)).is_none());
        assert!(s.next(t + Duration::from_millis(50), p(2.0)).is_none());
        assert!(s.next(t + Duration::from_millis(150), p(2.0)).is_some());
        // (standing still: told again now and then, well within the time it is drawn)
        assert!(s.next(t + Duration::from_millis(3200), p(2.0)).is_some());
        assert!(AGAIN * 2 < SEEN_FOR);
    }

    #[test]
    fn the_selection_and_the_cursor_are_told() {
        let mut ed = Editor::default();
        ed.selected = Some(Sel::Object((1, -2), 77));
        ed.also = vec![Sel::Spline((0, 0), 5)];
        ed.cursor = Some(DVec3::new(10.04, 20.06, 3.0));
        ed.cursor_in_view = true;
        let p = mine(&ed);
        assert_eq!(p.selected, vec![(1, -2, 77), (0, 0, 5)]);
        assert_eq!(p.cursor, Some([10.0, 20.1, 3.0]));
        // (a cursor off the view is not where they work)
        ed.cursor_in_view = false;
        assert_eq!(mine(&ed).cursor, None);
        ed.also = (0..1000).map(|i| Sel::Object((0, 0), i)).collect();
        assert_eq!(mine(&ed).selected.len(), MAX_SELECTED);
    }
}
