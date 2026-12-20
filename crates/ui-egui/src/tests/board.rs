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
    // these tests are about free dragging; the snap has its own test below
    h.app.ui.board.snap = false;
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
    assert!(!cropped.is_whole() && cropped.w < smaller.w && (cropped.h - smaller.h).abs() < 1e-3, "{cropped:?}");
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

fn set_snap(h: &mut Headless, on: bool) {
    h.app.ui.board.snap = on;
    h.settle(T);
}

/// A photo dragged until an edge is a few points short of a slot line ends exactly on the line; with Snap edges off it
/// ends where the pointer left it; and a snapped photo moves freely on the next drag.
#[test]
fn a_dragged_photo_snaps_to_a_nearby_edge_unless_snap_is_off_and_is_never_held() {
    let (mut h, _) = with_photo();
    set_snap(&mut h, true);
    let zoom = f64::from(h.app.ui.board.view.zoom);
    let frame = h.app.session.boards.current().unwrap().digital.frames[0].clone();
    let border = frame.w.min(frame.h) * lightcraft_engine::board::slots::BORDER_FRACTION;
    let start = placed(&h);
    assert!(start.x.abs() < 1e-6, "the photo starts on the frame's left edge");
    // its left edge ends 10 units short of the photo area's left edge (a few points at this zoom): inside the reach
    let short = (border - 10.0) * zoom;
    let r = screen(&h, &start);
    drag(&mut h, r.center(), r.center() + egui::vec2(short as f32, 0.0), false);
    let snapped = placed(&h);
    assert!((snapped.x - border).abs() < 1e-6, "pulled onto the slot's edge: {} vs {border}", snapped.x);
    // nothing holds it: the next drag, far from any line, is exactly the pointer's movement
    let r = screen(&h, &snapped);
    drag(&mut h, r.center(), r.center() + egui::vec2(0.0, 40.0), false);
    let down = placed(&h);
    assert!(down.y > snapped.y + 20.0 / zoom, "moved freely off the line: {} vs {}", down.y, snapped.y);
    // snap off: back by the same distance it ends where the pointer put it (10 units from the frame edge), not on it
    set_snap(&mut h, false);
    let r = screen(&h, &down);
    drag(&mut h, r.center(), r.center() + egui::vec2(-short as f32, 0.0), false);
    let free = placed(&h);
    assert!((free.x - 10.0).abs() < 1.0, "not pulled onto the frame edge: {}", free.x);
}

/// Shift on release sizes the dragged photo to the slot under the pointer: inside the border post's photo area.
#[test]
fn letting_go_with_shift_fills_the_slot_and_the_toggle_does_the_same() {
    let (mut h, item) = with_photo();
    let frame = h.app.session.boards.current().unwrap().digital.frames[0].clone();
    let border = frame.w.min(frame.h) * lightcraft_engine::board::slots::BORDER_FRACTION;
    let start = placed(&h);
    assert!(start.x < border, "the photo starts as wide as the frame, over the border");
    let r = screen(&h, &start);
    drag(&mut h, r.center(), r.center() + egui::vec2(6.0, 4.0), true);
    let filled = placed(&h);
    assert_eq!(filled.id, item);
    assert!(filled.x >= frame.x + border - 1e-6 && filled.x + filled.w <= frame.x + frame.w - border + 1e-6, "inside the border: {filled:?}");
    // the toggle: the same without Shift (move it out of the slot first, then drag it back with the toggle on)
    h.app.run("board.photo.move", json!({"item": item, "x": 400.0, "y": 300.0})).unwrap();
    h.app.ui.board.fill_on_drop = true;
    h.settle(T);
    let moved = placed(&h);
    let r = screen(&h, &moved);
    drag(&mut h, r.center(), r.center() + egui::vec2(3.0, 3.0), false);
    let again = placed(&h);
    assert!((again.w - filled.w).abs() < 1e-6 && again.x >= frame.x + border - 1e-6, "{again:?}");
    // and it is not locked: with the toggle off it drags away
    h.app.ui.board.fill_on_drop = false;
    h.settle(T);
    let r = screen(&h, &again);
    drag(&mut h, r.center(), r.center() + egui::vec2(30.0, 0.0), false);
    assert!(placed(&h).x > again.x, "free to move");
}

/// The arrow keys nudge the selected photo by 1 and Shift by 10, and never step through the library.
#[test]
fn arrow_keys_nudge_the_selected_photo_one_unit_and_shift_ten() {
    let (mut h, _) = with_photo();
    let before = placed(&h);
    let r = screen(&h, &before);
    h.request("ui.click", json!({"x": r.center().x, "y": r.center().y}), T);
    h.settle(T);
    let active = h.app.session.active();
    h.request("ui.key", json!({"key": "Right"}), T);
    h.settle(T);
    assert_eq!(placed(&h).x, before.x + 1.0);
    h.request("ui.key", json!({"key": "Down", "shift": true}), T);
    h.settle(T);
    assert_eq!(placed(&h).y, before.y + 10.0);
    assert_eq!(h.app.session.active(), active, "the library's current photo did not change");
}

#[test]
fn right_click_add_to_board_puts_the_photo_on_the_chosen_board_and_stays_in_the_grid() {
    let mut h = board();
    let first = cmd(&mut h, "board.new", json!({"name": "First"}))["board"]["id"].as_u64().unwrap();
    let second = cmd(&mut h, "board.new", json!({"name": "Second"}))["board"]["id"].as_u64().unwrap();
    cmd(&mut h, "board.open", json!({"board": first}));
    h.app.run("view.photoGrid", json!({})).unwrap();
    h.settle(T);
    let id = h.app.session.visible_cloned()[0].0;
    let thumb = h.app.widgets.iter().find(|(w, _)| *w == format!("thumb:{id}")).map(|(_, r)| *r).expect("the photo is in the grid");
    let r = h.request("ui.click", json!({"x": thumb.center().x, "y": thumb.center().y, "button": "right"}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.step();
    h.step();
    let r = h.request("ui.hoverWidget", json!({"id": "button:contextAddToBoard"}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.step();
    h.step();
    let r = h.request("ui.clickWidget", json!({"id": format!("button:contextBoard:{second}")}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(T);
    assert_eq!(h.app.session.boards.get(second).map(|b| b.digital.photos.len()), Some(1), "it landed on the board that was named");
    assert_eq!(h.app.session.boards.get(first).map(|b| b.digital.photos.len()), Some(0));
    assert_eq!(h.app.session.boards.current_id(), Some(first), "the open board did not change");
    assert_eq!(h.app.ui.view, ViewMode::PhotoGrid);
}

#[test]
fn back_lets_go_of_the_selection_first_and_the_next_back_leaves_the_board_for_the_grid() {
    let (mut h, item) = with_photo();
    h.app.ui.board.pick = crate::panels::board::Pick::Photo(item);
    h.app.run("view.back", json!({})).unwrap();
    assert_eq!(h.app.ui.view, ViewMode::Board);
    assert_eq!(h.app.ui.board.pick, crate::panels::board::Pick::Nothing);
    h.app.run("view.back", json!({})).unwrap();
    assert_eq!(h.app.ui.view, ViewMode::PhotoGrid);
    // the board is still there, and still has its photo
    assert!(h.app.session.boards.current().is_some_and(|b| !b.digital.photos.is_empty()));
}

#[test]
fn the_back_button_in_the_board_toolbar_goes_to_the_grid() {
    let (mut h, _) = with_photo();
    let r = h.request("ui.clickWidget", json!({"id": "button:boardLeave"}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(T);
    assert_eq!(h.app.ui.view, ViewMode::PhotoGrid);
}

#[test]
fn the_boards_section_lists_boards_by_folder_and_a_click_opens_one_in_the_board_view() {
    let mut h = board();
    let folder = h.app.session.execute("album.create", &json!({"name": "Trips", "folder": true})).unwrap()["id"].as_u64().unwrap();
    let filed = cmd(&mut h, "board.new", json!({"name": "Filed", "folder": folder}))["board"]["id"].as_u64().unwrap();
    let loose = cmd(&mut h, "board.new", json!({"name": "Loose"}))["board"]["id"].as_u64().unwrap();
    h.app.run("view.photoGrid", json!({})).unwrap();
    h.app.ui.left_panel = true;
    h.settle(T);
    let has = |h: &Headless, id: &str| h.app.widgets.iter().any(|(w, _)| w.ends_with(id));
    assert!(has(&h, &format!("board:{loose}")), "a loose board is a row of the Boards section");
    // a click on a row opens it in the Board view
    let r = h.request("ui.clickWidget", json!({"id": format!("source:board:{loose}")}), T);
    assert_eq!(r["ok"], true, "{r}");
    h.settle(T);
    assert_eq!(h.app.ui.view, ViewMode::Board);
    assert_eq!(h.app.session.boards.current_id(), Some(loose));
    // and the one in a folder is listed, under the folder
    assert!(has(&h, &format!("board:{filed}")), "the filed board is listed inside its folder");
}

/// The row of the sidebar's list that has `key`, as a screen rectangle.
fn drag_rows(h: &mut Headless, from: egui::Pos2, to: egui::Pos2) {
    drag(h, from, to, false);
}

fn row_rect(h: &Headless, key: &str) -> egui::Rect {
    h.app.widgets.iter().find(|(w, _)| w == &format!("source:{key}")).map(|(_, r)| *r).unwrap_or_else(|| panic!("no row {key}"))
}

#[test]
fn a_board_dragged_onto_a_folder_row_is_filed_in_it_in_one_undo_step() {
    let mut h = board();
    let trips = h.app.session.execute("album.create", &json!({"name": "Trips", "folder": true})).unwrap()["id"].as_u64().unwrap();
    let other = h.app.session.execute("album.create", &json!({"name": "Zoo", "folder": true})).unwrap()["id"].as_u64().unwrap();
    // a board in each folder shows both folders in the Boards section; a third board is loose
    cmd(&mut h, "board.new", json!({"name": "Anchor", "folder": trips}));
    cmd(&mut h, "board.new", json!({"name": "Holder", "folder": other}));
    let loose = cmd(&mut h, "board.new", json!({"name": "Loose"}))["board"]["id"].as_u64().unwrap();
    h.app.run("view.photoGrid", json!({})).unwrap();
    h.app.ui.left_panel = true;
    h.settle(T);
    let albums = |h: &Headless| h.app.session.catalog.albums().map(|a| (a.id.0, a.parent)).collect::<std::collections::BTreeSet<_>>();
    let albums_before = albums(&h);
    let from = row_rect(&h, &format!("board:{loose}")).center();
    let to = row_rect(&h, &format!("boardfolder:{trips}")).center();
    drag_rows(&mut h, from, to);
    let parent = |h: &Headless| h.app.session.boards.get(loose).and_then(|b| b.parent);
    assert_eq!(parent(&h), Some(trips), "dropped on the folder: the board is filed in it");
    assert!(h.app.ui.dragging_board.is_none(), "and the drag is over");
    // the board is no album: the albums stay where they were
    assert_eq!(albums(&h), albums_before);
    // one undo step puts it back at the top level
    h.app.run("board.undo", json!({})).unwrap();
    assert_eq!(parent(&h), None);
}

#[test]
fn a_board_dropped_on_its_own_folder_or_on_a_board_changes_nothing() {
    let mut h = board();
    let trips = h.app.session.execute("album.create", &json!({"name": "Trips", "folder": true})).unwrap()["id"].as_u64().unwrap();
    let a = cmd(&mut h, "board.new", json!({"name": "A", "folder": trips}))["board"]["id"].as_u64().unwrap();
    let b = cmd(&mut h, "board.new", json!({"name": "B", "folder": trips}))["board"]["id"].as_u64().unwrap();
    h.app.run("view.photoGrid", json!({})).unwrap();
    h.app.ui.left_panel = true;
    h.settle(T);
    let (from, to) = (row_rect(&h, &format!("board:{a}")).center(), row_rect(&h, &format!("boardfolder:{trips}")).center());
    drag_rows(&mut h, from, to);
    assert_eq!(h.app.session.boards.get(a).and_then(|x| x.parent), Some(trips));
    let (from, to) = (row_rect(&h, &format!("board:{a}")).center(), row_rect(&h, &format!("board:{b}")).center());
    drag_rows(&mut h, from, to);
    assert_eq!(h.app.session.boards.get(a).and_then(|x| x.parent), Some(trips));
    assert!(h.app.ui.dragging_board.is_none());
}
