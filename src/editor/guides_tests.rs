//! The white guides shown while a road is drawn (`LOOK_OUT=dir`: drawn).

use super::aim_tests::{click, net, ready};
use super::guides::{angles_to, corners};
use super::road_modes::through;
use super::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn hover(ed: &mut Editor, a: &mut Assets, p: (f64, f64)) {
    ed.hover_point(a, &Library::default(), DVec3::new(p.0, p.1, 0.0));
}

#[test]
fn a_curve_is_read_back_as_the_corners_it_was_drawn_by() {
    for pts in [vec![v(0., 0.), v(0., 80.), v(60., 110.)], vec![v(0., 0.), v(0., 60.), v(80., 60.), v(80., 140.)], vec![v(0., 0.), v(0., 60.), v(80., 60.), v(80., -30.)], vec![v(5., 5.), v(90., 40.)]] {
        let got = corners(&through(&pts).unwrap());
        assert_eq!(got.len(), pts.len(), "{got:?}");
        for (g, p) in got.iter().zip(&pts) { assert!((*g - *p).length() < 1e-6, "{got:?} for {pts:?}") }
    }
    // a bend of more than half a turn has corners all the same, none of them far away
    let loop_ = [Seg { start: v(0., 0.), heading: 0.0, length: 40.0 * 4.5, radius: 40.0 }];
    assert!(corners(&loop_).iter().all(|p| p.length() < 200.0));
}

#[test]
fn angles_are_told_on_either_side() {
    let deg = |new: f64, there: &[f64]| angles_to(DVec3::ZERO, new, there, 50.0).iter().map(|a| a.sweep.round()).collect::<Vec<_>>();
    assert_eq!(deg(30.0, &[0.0, 180.0]), [150.0, 30.0]);
    assert_eq!(deg(90.0, &[0.0, 180.0]), [90.0, 90.0]);
    // on from the end of a road: once
    assert_eq!(deg(10.0, &[190.0]), [180.0]);
    assert_eq!(deg(0.0, &[82.0, 180.0]), [82.0, 180.0]);
    // (a road alone, to the left: not the way round by the right)
    assert_eq!(deg(0.0, &[300.0]), [60.0]);
    assert!(deg(0.0, &[]).is_empty());
}

#[test]
fn a_road_out_of_another_tells_its_angles_and_lengths() {
    let (mut ed, mut a, d) = net("guias", &[(true, [(100.0, 200.0), (500.0, 200.0)])]);
    ed.set_road_mode(RoadMode::Curve);
    click(&mut ed, &mut a, (300.0, 200.0));
    hover(&mut ed, &mut a, (300.0, 280.0));
    let g = ed.guides_now();
    assert_eq!((g.dots.len(), g.legs.len(), g.met.len()), (2, 1, 2), "{g:?}");
    assert!(g.angles.len() == 2 && g.angles.iter().all(|a| (a.sweep - 90.0).abs() < 1.0), "{:?}", g.angles);
    click(&mut ed, &mut a, (300.0, 280.0));
    hover(&mut ed, &mut a, (380.0, 280.0));
    let g = ed.guides_now();
    assert_eq!((g.dots.len(), g.legs.len()), (3, 2));
    assert!((g.angles[0].sweep - 90.0).abs() < 1.0, "the corner first: {:?}", g.angles);
    let (_, long, rise) = g.whole.unwrap();
    assert!(long > 100.0 && long < 160.0 && rise.abs() < 0.5, "{long} {rise}");
    // what is built is what was shown, and the guides go with the click
    click(&mut ed, &mut a, (380.0, 280.0));
    assert!(ed.road_start.is_none() && ed.guides_now().dots.is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_cursor_holds_to_other_roads_lines() {
    let (mut ed, mut a, d) = net("lineas", &[(true, [(100.0, 200.0), (200.0, 200.0)]), (true, [(400.0, 330.0), (400.0, 420.0)])]);
    ed.snap_lines = true;
    ed.set_road_mode(RoadMode::Straight);
    // near the first one's line run on
    hover(&mut ed, &mut a, (300.0, 200.6));
    assert_eq!(ed.guides_now().runs.len(), 1, "{:?}", ed.guides_now().runs);
    click(&mut ed, &mut a, (300.0, 200.6));
    assert!((ed.road_start.unwrap().0.pos.y - 200.0).abs() < 1e-6, "{:?}", ed.road_start);
    // where it crosses the second one's
    hover(&mut ed, &mut a, (400.7, 199.4));
    let end = ed.road_plan.as_ref().unwrap().0.last().unwrap().end();
    assert!((end - v(400.0, 200.0)).length() < 1e-6, "{end:?}");
    // Ctrl, or the switch: not
    ed.snap_lines = false;
    hover(&mut ed, &mut a, (400.7, 199.4));
    let end = ed.road_plan.as_ref().unwrap().0.last().unwrap().end();
    assert!((end - v(400.7, 199.4)).length() < 1e-6 && ed.guides_now().runs.is_empty(), "{end:?}");
    // with whole angle steps the way stays whole
    ed.snap_lines = true;
    ed.snap_angle = true;
    hover(&mut ed, &mut a, (399.5, 201.0));
    let s = ed.road_plan.as_ref().unwrap().0[0];
    assert!((s.heading - 90.0).abs() < 1e-6 && (s.end() - v(400.0, 200.0)).length() < 1e-6, "{s:?}");
    let _ = std::fs::remove_dir_all(d);
}

/// The view with the guides over it, as the program shows it.
fn shot(ed: &mut Editor, a: &mut Assets, d: &std::path::Path, out: &str, at: (f64, f64), far: f64, yaw: f64, pitch: f64) {
    let bare = format!("{out}.map.png");
    let c = DVec3::new(at.0, at.1, 0.0);
    super::look_tests::look(ed, a, d, &bare, c, far, yaw, pitch, 11.0);
    let mut cam = crate::camera::Camera::default();
    (cam.fov_y, cam.yaw, cam.pitch) = (50f32.to_radians(), yaw, pitch);
    cam.jump_to(c, far);
    cam.snap();
    let img = image::open(&bare).unwrap().to_rgba8();
    let (w, h) = img.dimensions();
    let pic = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img);
    let mut tex = None;
    super::look_tests::look_ui(out, w, h, |ctx| {
        let t = tex.get_or_insert_with(|| ctx.load_texture("map", pic.clone(), Default::default()));
        let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        ctx.layer_painter(egui::LayerId::background()).image(t.id(), view, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        crate::ui_guides::paint(ctx, ed, &cam, view);
    });
    let _ = std::fs::remove_file(bare);
}

#[test]
#[ignore]
fn guides_to_look_at() {
    let Ok(out) = std::env::var("LOOK_OUT") else { return };
    let (mut ed, mut a, d) = net("guiasver", &[(true, [(100.0, 200.0), (520.0, 230.0)]), (true, [(420.0, 400.0), (420.0, 480.0)]), (true, [(180.0, 60.0), (180.0, 340.0)])]);
    ready(&mut ed, &mut a);
    ed.snap_lines = true;
    // one bend, out of a road's middle
    ed.set_road_mode(RoadMode::Curve);
    click(&mut ed, &mut a, (330.0, 216.0));
    hover(&mut ed, &mut a, (345.0, 290.0));
    shot(&mut ed, &mut a, &d, &format!("{out}/curva-1.png"), (350.0, 265.0), 170.0, 20.0, 52.0);
    click(&mut ed, &mut a, (345.0, 290.0));
    hover(&mut ed, &mut a, (419.0, 330.0));
    shot(&mut ed, &mut a, &d, &format!("{out}/curva-2.png"), (375.0, 285.0), 190.0, 20.0, 52.0);
    // into the middle of another road
    ed.road_start = None;
    ed.road_bends.clear();
    click(&mut ed, &mut a, (180.0, 280.0));
    click(&mut ed, &mut a, (262.0, 290.0));
    hover(&mut ed, &mut a, (300.0, 214.3));
    shot(&mut ed, &mut a, &d, &format!("{out}/llegada.png"), (245.0, 255.0), 170.0, -15.0, 52.0);
    // two bends and a climb
    ed.road_start = None;
    ed.road_bends.clear();
    ed.set_road_mode(RoadMode::Complex);
    ed.bridges.raise = 0.0;
    click(&mut ed, &mut a, (180.0, 300.0));
    click(&mut ed, &mut a, (255.0, 330.0));
    click(&mut ed, &mut a, (290.0, 255.0));
    ed.bridges.raise = 9.0;
    hover(&mut ed, &mut a, (395.0, 300.0));
    shot(&mut ed, &mut a, &d, &format!("{out}/curva-s.png"), (285.0, 290.0), 230.0, -10.0, 38.0);
    // the usual way, onto another road's line
    ed.road_start = None;
    ed.bridges.raise = 0.0;
    ed.set_road_mode(RoadMode::Auto);
    hover(&mut ed, &mut a, (419.3, 330.0));
    shot(&mut ed, &mut a, &d, &format!("{out}/alinear.png"), (420.0, 350.0), 170.0, 15.0, 55.0);
    // a grid
    ed.set_road_mode(RoadMode::Grid);
    for p in [(250.0, 60.0), (450.0, 75.0)] {
        hover(&mut ed, &mut a, p);
        ed.left_press(&mut a, &Library::default(), false);
        ed.left_release(&mut a, &Library::default(), false);
    }
    hover(&mut ed, &mut a, (440.0, 190.0));
    shot(&mut ed, &mut a, &d, &format!("{out}/cuadras.png"), (350.0, 110.0), 260.0, 10.0, 55.0);
    let _ = std::fs::remove_dir_all(d);
}
