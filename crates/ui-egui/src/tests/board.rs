//! The Board view, driven with real pointer input: dragging a photo, resizing it by a corner, cropping with Shift,
//! deleting with the key, undo with the shortcut, and what the key never does (delete a photo from the library).

use std::time::Duration;

use serde_json::{Value, json};

use crate::LightcraftApp;
use crate::headless::Headless;
use crate::state::ViewMode;

const T: Duration = Duration::from_secs(30);

fn board() -> Headless {
    let app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Default::default());
    let mut h = Headless::new(app, [1400.0, 900.0], 1.0);
    h.settle(T);
    h.app.run("view.board", json!({})).unwrap();
    h.settle(T);
    h
}

fn cmd(h: &mut Headless, id: &str, params: Value) -> Value {
    let r = h.request("engine.execute", json!({"command": id, "params": params}), T);
    assert_eq!(r["ok"], true, "{id}: {r}");
    h.settle(T);
    r["result"].clone()
}

fn canvas(h: &Headless) -> egui::Rect {
    h.app.widgets.iter().find(|(w, _)| w == "board:canvas").map(|(_, r)| *r).expect("the board canvas is drawn")
}

/// The one placed photo of the open board's digital track, as the engine holds it.
fn placed(h: &Headless) -> lightcraft_engine::board::Placed {
    let b = h.app.session.boards.current().expect("a board is open");
    b.digital.photos.last().cloned().expect("a placed photo")
}

/// A board with one border-post frame and one photo on it, shown whole.
fn with_photo() -> (Headless, u32) {
    let mut h = board();
    cmd(&mut h, "board.new", json!({"name": "Test"}));
    let frame = cmd(&mut h, "board.frame.add", json!({"preset": "igBorderPost"}))["frame"].as_u64().unwrap();
    let id = h.app.session.catalog.photos().next().unwrap().id.0;
    let added = cmd(&mut h, "board.photo.add", json!({"ids": [id], "frame": frame}));
    let item = added["items"][0].as_u64().unwrap() as u32;
    // the next frame draws the board fitted to the canvas
    h.app.ui.board.fitted_reset();
    h.settle(T);
    (h, item)
}

fn screen(h: &Headless, p: &lightcraft_engine::board::Placed) -> egui::Rect {
    h.app.ui.board.view.rect(canvas(h), (p.x, p.y, p.w, p.h))
}

fn drag(h: &mut Headless, from: egui::Pos2, to: egui::Pos2, shift: bool) {
    let r = h.request("ui.drag", json!({"x": from.x, "y": from.y, "toX": to.x, "toY": to.y, "steps": 8, "shift": shift}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(T);
}

#[test]
fn dragging_a_photo_moves_it_in_one_undo_step() {
    let (mut h, _) = with_photo();
    assert_eq!(h.app.ui.view, ViewMode::Board);
    let before = placed(&h);
    let r = screen(&h, &before);
    drag(&mut h, r.center(), r.center() + egui::vec2(60.0, 25.0), false);
    let after = placed(&h);
    let zoom = f64::from(h.app.ui.board.view.zoom);
    assert!((after.x - before.x - 60.0 / zoom).abs() < 2.0 / zoom, "moved right by the drag: {} vs {}", after.x - before.x, 60.0 / zoom);
    assert!(after.y > before.y, "and down");
    assert_eq!((after.w, after.h), (before.w, before.h), "same size");
    // Undo in this view is the board's: one step puts it back
    h.app.run("edit.undo", json!({})).unwrap();
    assert_eq!(placed(&h).x, before.x);
}

#[test]
fn pulling_a_corner_out_resizes_with_the_proportions_kept_and_shift_crops_instead() {
    let (mut h, item) = with_photo();
    // select it first, so its handles are there
    let before = placed(&h);
    let r = screen(&h, &before);
    h.request("ui.click", json!({"x": r.center().x, "y": r.center().y}), T);
    h.settle(T);
    let r = screen(&h, &before);
    drag(&mut h, r.right_bottom(), r.right_bottom() + egui::vec2(-40.0, -30.0), false);
    let smaller = placed(&h);
    assert!(smaller.w < before.w, "pulled in: {} vs {}", smaller.w, before.w);
    assert!((smaller.w / smaller.h - before.w / before.h).abs() < 1e-6, "proportions kept");
    assert!(smaller.is_whole());
    // the same corner with Shift crops: the box changes shape, the photo's pixels keep their scale
    let r = screen(&h, &smaller);
    drag(&mut h, r.right_bottom(), r.right_bottom() + egui::vec2(-30.0, 0.0), true);
    let cropped = placed(&h);
    assert!(!cropped.is_whole() && cropped.w < smaller.w && (cropped.h - smaller.h).abs() < 1e-6, "{cropped:?}");
    assert_eq!(cropped.id, item);
}

#[test]
fn delete_takes_the_photo_off_the_board_and_never_out_of_the_library() {
    let (mut h, _) = with_photo();
    let before = placed(&h);
    let r = screen(&h, &before);
    h.request("ui.click", json!({"x": r.center().x, "y": r.center().y}), T);
    h.settle(T);
    let library = h.app.session.catalog.photos().count();
    let trashed = h.app.session.catalog.photos().filter(|p| p.deleted).count();
    let r = h.request("ui.key", json!({"key": "Delete"}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(T);
    let b = h.app.session.boards.current().unwrap();
    assert!(b.digital.photos.is_empty(), "off the board");
    assert_eq!(h.app.session.catalog.photos().count(), library);
    assert_eq!(h.app.session.catalog.photos().filter(|p| p.deleted).count(), trashed, "no library photo went to Recently Deleted");
}

#[test]
fn dragging_empty_board_pans_it_and_leaves_the_photos_where_they_are() {
    let (mut h, _) = with_photo();
    let c = canvas(&h);
    let (pan, before) = (h.app.ui.board.view.pan, placed(&h));
    // a point on the canvas that no frame or photo covers: the corner
    let from = c.left_top() + egui::vec2(8.0, 8.0);
    drag(&mut h, from, from + egui::vec2(40.0, 10.0), false);
    assert!(h.app.ui.board.view.pan != pan, "an empty-board drag pans");
    assert_eq!(placed(&h), before, "the photos did not move");
}
