//! The Board view: an infinite board to lay photos out on, in frames for a post, a carousel, a print or a zine.
//!
//! The boards are the engine's ([`lightcraft_engine::board`], the `board.*` commands): this file only draws the open
//! board and turns pointer input into commands. A drag previews locally, with the engine's own functions on a copy of
//! the photo, and runs one command when it ends, so a drag is one undo step and the preview is what the command
//! makes. Nothing here ever locks a photo: whatever is under it, a photo moves when it is dragged.
//!
//! * Pan: space and drag, middle-button drag, or two-finger scroll. Zoom to the cursor: Cmd/Ctrl and scroll, or pinch;
//!   the toolbar has zoom buttons and Fit All.
//! * Photos: drag them from the strip below onto a frame or the open board. Drag a photo to move it, a corner to
//!   resize it (proportions locked), a corner with Shift held to crop it.
//! * Slots and snap (B2): while a photo is dragged or resized its edges and centre are pulled onto slot edges, frame
//!   edges and other photos within [`SNAP_REACH`] screen points (Alt turns it off for that drag, the toolbar's Snap
//!   edges toggle for good). Shift on release, or the Fill slot on drop toggle, sizes the photo to the slot under the
//!   pointer; a photo already there swaps out. The inspector (a small panel at the canvas's top right) has X, Y, Width and
//!   Height, a button per slot, and the arrow keys nudge the photo by 1 unit, Shift by 10. Nothing ever locks.
//! * Delete or Backspace removes the selected photo (or frame); Escape lets go of the selection; Cmd/Ctrl+Z and
//!   Shift+Cmd/Ctrl+Z undo and redo board changes.

use std::ops::RangeInclusive;

use craft::ui::contract::{Bind, Props as _, Show as _};
use craft::ui::text::NumberField;
use egui::{Align2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use lightcraft_catalog::PhotoId;
use lightcraft_engine::board::slots::{self, slot_near};
use lightcraft_engine::board::snap::{self, Lines};
use lightcraft_engine::board::{Board, Frame, Layer, Placed, Preset, Track};
use serde_json::{Value, json};

use crate::LightcraftApp;
use crate::theme::Tokens;
use crate::widgets::{register, text_button};

pub(crate) mod geometry;
mod inspector;
pub mod list;

use geometry::{Corner, View};

/// A corner handle's side, points, and how far from its centre a press still grabs it.
const HANDLE: f32 = 9.0;
const HANDLE_REACH: f32 = 9.0;
/// How close, in screen points, an edge or centre has to come to a line for the snap to pull it onto it.
pub const SNAP_REACH: f32 = 8.0;
/// The toolbar's two rows.
const ROW_H: f32 = 30.0;
const TOOLBAR_H: f32 = ROW_H * 2.0 + 10.0;

/// What is selected on the open board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    Nothing,
    Photo(u32),
    Frame(u32),
}

/// What a drag in progress is doing.
#[derive(Clone, Debug)]
enum Gesture {
    Pan,
    /// A photo moving (`corner: None`), or resized or cropped by `corner`.
    Photo {
        start: Placed,
        corner: Option<Corner>,
        press: (f64, f64),
        now: Placed,
        /// The vertical and horizontal lines the photo is snapped to, drawn as guides.
        guides: Guides,
        /// The frame and slot the photo would fill if let go now.
        fill: Option<(u32, String)>,
    },
    /// A frame moving with the photos on it.
    Frame {
        start: Frame,
        press: (f64, f64),
        to: (f64, f64),
    },
}

/// The vertical and horizontal lines a drag is snapped to, board units.
type Guides = (Option<f64>, Option<f64>);

/// What the Board view remembers between frames (not saved).
#[derive(Clone, Debug)]
pub struct BoardUi {
    pub(crate) view: View,
    /// The board and track the view was last fitted to: a different one is fitted when it is drawn.
    fitted: Option<(u64, Track)>,
    pub pick: Pick,
    gesture: Option<Gesture>,
    /// The name being typed for the open board.
    pub renaming: Option<String>,
    /// Snap edges (toolbar toggle, on by default) and Fill slot on drop (off by default). Not saved.
    pub snap: bool,
    pub fill_on_drop: bool,
    /// The snap lines of the drag in progress, worked out once when it starts (not every frame).
    snap_lines: Option<Lines>,
    /// Slides of the next IG carousel.
    slides: u32,
    /// Size of the next free-size frame: pixels (digital) and inches (print).
    size_px: (f64, f64),
    size_in: (f64, f64),
}

impl Default for BoardUi {
    fn default() -> Self {
        BoardUi {
            view: View::default(),
            fitted: None,
            pick: Pick::Nothing,
            gesture: None,
            renaming: None,
            snap: true,
            fill_on_drop: false,
            snap_lines: None,
            slides: 3,
            size_px: (1080.0, 1080.0),
            size_in: (8.0, 10.0),
        }
    }
}

fn measuring(ui: &Ui) -> bool {
    ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx())
}

pub fn show(app: &mut LightcraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let full = ui.max_rect();
    let show_film = app.ui.filmstrip && !app.ui.fullscreen;
    let film_h = if show_film { crate::state::film_height(app.ui.film_height, full.height()) } else { 0.0 };
    let toolbar = Rect::from_min_size(full.min, vec2(full.width(), TOOLBAR_H));
    let canvas = Rect::from_min_max(pos2(full.left(), toolbar.bottom()), pos2(full.right(), full.bottom() - film_h));
    ui.painter().rect_filled(toolbar, 0.0, t.chrome);
    ui.painter().line_segment([toolbar.left_bottom(), toolbar.right_bottom()], Stroke::new(1.0, t.divider));
    if show_film {
        crate::panels::detail::filmstrip(app, ui, Rect::from_min_max(pos2(full.left(), canvas.bottom()), full.max), full.height());
    }
    toolbar_ui(app, ui, toolbar);
    canvas_ui(app, ui, canvas);
}

// ------------------------------------------------------------------------------ toolbar

fn run(app: &mut LightcraftApp, ctx: &egui::Context, id: &str, params: Value) -> Option<Value> {
    match app.run(id, params) {
        Ok(v) => Some(v),
        Err(e) => {
            app.toast_error(ctx, e);
            None
        }
    }
}

fn toolbar_ui(app: &mut LightcraftApp, ui: &mut Ui, bar: Rect) {
    let t = Tokens::get(ui.ctx());
    crate::widgets::announce_region(ui, egui::accesskit::Role::Toolbar, crate::i18n::tr("Board toolbar"));
    let first = Rect::from_min_size(bar.min + vec2(10.0, 5.0), vec2(bar.width() - 20.0, ROW_H));
    let second = first.translate(vec2(0.0, ROW_H));
    let board = app.session.boards.current().cloned();
    let mut top = ui.new_child(egui::UiBuilder::new().max_rect(first).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui1 = &mut top;
    ui1.spacing_mut().item_spacing.x = 6.0;
    if text_button(ui1, "boardBack", "← Back", false).clicked() {
        run(app, ui1.ctx(), "view.photoGrid", json!({}));
    }
    let Some(board) = board else {
        ui1.label(egui::RichText::new(crate::i18n::tr("No board open")).color(t.text_dim));
        if text_button(ui1, "boardNew", "New Board", false).clicked() {
            run(app, ui1.ctx(), "board.new", json!({}));
        }
        return;
    };
    ui1.label(egui::RichText::new(&board.name).font(t.semibold(13.0)).color(t.text));
    for track in Track::ALL {
        let id = format!("boardTrack-{}", track.id());
        if text_button(ui1, &id, track.label(), board.track == track).clicked() && board.track != track {
            run(app, ui1.ctx(), "board.track", json!({"track": track.id()}));
        }
    }
    ui1.add_space(8.0);
    frame_buttons(app, ui1, &board);

    let mut bottom = ui.new_child(egui::UiBuilder::new().max_rect(second).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui2 = &mut bottom;
    ui2.spacing_mut().item_spacing.x = 6.0;
    selection_buttons(app, ui2, &board);
    ui2.add_space(8.0);
    history_and_view_buttons(app, ui2, &board);
}

fn frame_buttons(app: &mut LightcraftApp, ui: &mut Ui, board: &Board) {
    let track = board.track;
    for preset in Preset::for_track(track) {
        match preset {
            Preset::IgCarousel => {
                step_buttons(ui, "boardSlides", &mut app.ui.board.slides, 1..=20);
                let label = format!("IG carousel: {} slides", app.ui.board.slides);
                if text_button(ui, "boardAdd-igCarousel", &label, false).clicked() {
                    let slides = app.ui.board.slides;
                    add_frame(app, ui, json!({"preset": preset.id(), "slides": slides}));
                }
            }
            Preset::PrintBorder | Preset::Custom => {}
            _ => {
                if text_button(ui, &format!("boardAdd-{}", preset.id()), preset.label(), false).clicked() {
                    add_frame(app, ui, json!({"preset": preset.id()}));
                }
            }
        }
    }
    // the two free-size frames share one size field
    let (unit, range, step) = match track {
        Track::Digital => ("px", 64.0..=8000.0, 10.0),
        Track::Print => ("in", 1.0..=60.0, 0.5),
    };
    let size = if track == Track::Digital { &mut app.ui.board.size_px } else { &mut app.ui.board.size_in };
    if let Some(w) = number(ui, "boardWidth", "Width", size.0, range.clone(), step, unit) {
        size.0 = w;
    }
    if let Some(h) = number(ui, "boardHeight", "Height", size.1, range, step, unit) {
        size.1 = h;
    }
    let (w, h) = *size;
    for preset in Preset::for_track(track).into_iter().filter(|p| p.has_free_size()) {
        if text_button(ui, &format!("boardAdd-{}", preset.id()), preset.label(), false).clicked() {
            add_frame(app, ui, json!({"preset": preset.id(), "width": w, "height": h}));
        }
    }
}

fn add_frame(app: &mut LightcraftApp, ui: &Ui, params: Value) {
    if let Some(v) = run(app, ui.ctx(), "board.frame.add", params)
        && let Some(f) = v["frame"].as_u64().and_then(|f| u32::try_from(f).ok())
    {
        app.ui.board.pick = Pick::Frame(f);
        app.ui.board.fitted = None;
    }
}

/// `-` and `+` buttons that step `n` within `range`.
fn step_buttons(ui: &mut Ui, id: &str, n: &mut u32, range: RangeInclusive<u32>) {
    if text_button(ui, &format!("{id}Less"), "-", false).clicked() && *n > *range.start() {
        *n -= 1;
    }
    if text_button(ui, &format!("{id}More"), "+", false).clicked() && *n < *range.end() {
        *n += 1;
    }
}

fn number(ui: &mut Ui, id: &str, label: &str, value: f64, range: RangeInclusive<f64>, step: f64, unit: &str) -> Option<f64> {
    let mut typed = Some(value);
    let (rect, _) = ui.allocate_exact_size(vec2(86.0, 24.0), Sense::hover());
    let decimals = if step < 0.1 { 2 } else { usize::from(step < 1.0) };
    let shown = NumberField::new(crate::i18n::tr(label).to_owned(), Bind::bound(&mut typed))
        .id_salt(("board-number", id))
        .range(range)
        .step(step)
        .commit_decimals(decimals)
        .fixed_decimals(decimals)
        .unit(unit.to_owned())
        .show_at(ui, rect);
    if measuring(ui) {
        return None;
    }
    let returned = ui.input(|i| i.raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, .. })));
    if returned && crate::text_field::has_focus_id(ui.ctx(), shown.response.id) {
        crate::text_field::blur_id(ui.ctx(), shown.response.id);
    }
    crate::widgets::register_response(format!("drag:{id}"), rect, &shown.response);
    typed.filter(|v| ui.is_enabled() && v.is_finite() && *v != value)
}

fn selection_buttons(app: &mut LightcraftApp, ui: &mut Ui, board: &Board) {
    let layer = board.active();
    match app.ui.board.pick {
        Pick::Photo(item) if layer.photo(item).is_some() => {
            for (id, label, order) in [("boardFront", "To Front", "toFront"), ("boardBack", "To Back", "toBack")] {
                if text_button(ui, id, crate::i18n::tr(label), false).clicked() {
                    run(app, ui.ctx(), "board.photo.stack", json!({"item": item, "order": order}));
                }
            }
            if text_button(ui, "boardDuplicatePhoto", "Duplicate", false).clicked()
                && let Some(v) = run(app, ui.ctx(), "board.photo.duplicate", json!({"item": item}))
                && let Some(copy) = v["item"].as_u64().and_then(|n| u32::try_from(n).ok())
            {
                app.ui.board.pick = Pick::Photo(copy);
            }
            if layer.photo(item).is_some_and(|p| !p.is_whole()) && text_button(ui, "boardShowWhole", "Show Whole Photo", false).clicked() {
                run(app, ui.ctx(), "board.photo.resetCrop", json!({"item": item}));
            }
            if text_button(ui, "boardRemovePhoto", "Remove", false).clicked() {
                remove_pick(app, ui.ctx());
            }
        }
        Pick::Frame(frame) if layer.frame(frame).is_some() => {
            if text_button(ui, "boardDuplicateFrame", "Duplicate Frame", false).clicked()
                && let Some(v) = run(app, ui.ctx(), "board.frame.duplicate", json!({"frame": frame}))
                && let Some(copy) = v["frame"].as_u64().and_then(|n| u32::try_from(n).ok())
            {
                app.ui.board.pick = Pick::Frame(copy);
            }
            if text_button(ui, "boardRemoveFrame", "Remove Frame", false).clicked() {
                remove_pick(app, ui.ctx());
            }
        }
        _ => {
            let t = Tokens::get(ui.ctx());
            ui.label(egui::RichText::new(crate::i18n::tr("Drag photos from the strip below onto a frame or the board")).color(t.text_dim));
        }
    }
}

fn remove_pick(app: &mut LightcraftApp, ctx: &egui::Context) {
    match std::mem::take(&mut app.ui.board.pick) {
        Pick::Photo(item) => {
            run(app, ctx, "board.photo.delete", json!({"item": item}));
        }
        Pick::Frame(frame) => {
            run(app, ctx, "board.frame.delete", json!({"frame": frame}));
        }
        Pick::Nothing => {}
    }
}

fn history_and_view_buttons(app: &mut LightcraftApp, ui: &mut Ui, _board: &Board) {
    let t = Tokens::get(ui.ctx());
    let (can_undo, can_redo) = (app.session.boards.can_undo(), app.session.boards.can_redo());
    ui.add_enabled_ui(can_undo, |ui| {
        if text_button(ui, "boardUndo", "Undo", false).clicked() {
            run(app, ui.ctx(), "board.undo", json!({}));
        }
    });
    ui.add_enabled_ui(can_redo, |ui| {
        if text_button(ui, "boardRedo", "Redo", false).clicked() {
            run(app, ui.ctx(), "board.redo", json!({}));
        }
    });
    ui.add_space(8.0);
    let canvas = app.ui.board_canvas;
    if text_button(ui, "boardZoomOut", "-", false).clicked()
        && let Some(c) = canvas
    {
        app.ui.board.view.zoom_at(c, c.center(), 1.0 / 1.25);
    }
    ui.label(egui::RichText::new(format!("{:.0}%", app.ui.board.view.zoom * 100.0)).color(t.text_dim));
    if text_button(ui, "boardZoomIn", "+", false).clicked()
        && let Some(c) = canvas
    {
        app.ui.board.view.zoom_at(c, c.center(), 1.25);
    }
    if text_button(ui, "boardFit", "Fit All", false).clicked() {
        app.ui.board.fitted = None;
    }
    ui.add_space(8.0);
    // two toggles for this session: the pull onto edges (Alt overrides it for one drag) and fill-on-drop
    let snap = app.ui.board.snap;
    if text_button(ui, "boardSnap", "Snap edges", snap).clicked() {
        app.ui.board.snap = !snap;
    }
    let fill = app.ui.board.fill_on_drop;
    if text_button(ui, "boardFillOnDrop", "Fill slot on drop", fill).clicked() {
        app.ui.board.fill_on_drop = !fill;
    }
    if text_button(ui, "boardExport", "Export Frames…", false).clicked() {
        run(app, ui.ctx(), "board.exportFrames", json!({}));
    }
}

// ------------------------------------------------------------------------------ canvas

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Handle(u32, Corner),
    Photo(u32),
    Frame(u32),
    Nothing,
}

fn hit(layer: &Layer, view: &View, canvas: Rect, pick: Pick, at: Pos2) -> Hit {
    if let Pick::Photo(id) = pick
        && let Some(p) = layer.photo(id)
        && let Some(c) = geometry::corner_at(view.rect(canvas, (p.x, p.y, p.w, p.h)), at, HANDLE_REACH)
    {
        return Hit::Handle(id, c);
    }
    let (bx, by) = view.to_board(canvas, at);
    if let Some(p) = layer.photos.iter().rev().find(|p| bx >= p.x && bx <= p.x + p.w && by >= p.y && by <= p.y + p.h) {
        return Hit::Photo(p.id);
    }
    match layer.frame_at(bx, by) {
        Some(f) => Hit::Frame(f),
        None => Hit::Nothing,
    }
}

fn canvas_ui(app: &mut LightcraftApp, ui: &mut Ui, canvas: Rect) {
    let t = Tokens::get(ui.ctx());
    app.ui.board_canvas = Some(canvas);
    ui.painter().rect_filled(canvas, 0.0, t.grid_bg);
    let Some(board) = app.session.boards.current().cloned() else {
        empty_state(app, ui, canvas, "No board open", "Make a board in the list on the left, or press New Board above.");
        return;
    };
    let layer = board.active().clone();
    let resp = ui.interact(canvas, egui::Id::unique("board-canvas"), Sense::click_and_drag());
    register(ui, "board:canvas", canvas);
    crate::widgets::announce(
        &resp,
        crate::i18n::tr_format!("Board {name}, {track}", name = board.name, track = crate::i18n::tr(board.track.label())),
    );
    // a board, or the other track of it, opened or changed by a frame added: shown whole
    if app.ui.board.fitted != Some((board.id, board.track)) {
        if let Some(b) = layer.bounds() {
            app.ui.board.view.fit(canvas, b);
        } else {
            app.ui.board.view = View { pan: canvas.size() / 2.0, zoom: 0.25 };
        }
        app.ui.board.fitted = Some((board.id, board.track));
    }
    let stale = match app.ui.board.pick {
        Pick::Photo(id) => layer.photo(id).is_none(),
        Pick::Frame(id) => layer.frame(id).is_none(),
        Pick::Nothing => false,
    };
    if stale {
        app.ui.board.pick = Pick::Nothing;
    }
    navigate(app, ui, &resp, canvas);
    gestures(app, ui, &resp, canvas, &layer);
    let (shift, space) = ui.input(|i| (i.modifiers.shift, i.key_down(Key::Space)));
    cursor(app, ui, &resp, canvas, &layer, shift, space);
    paint(app, ui, canvas, &layer, board.track);
    drop_target(app, ui, canvas, &layer);
    inspector::show(app, ui, canvas, &layer, board.track);
    if layer.frames.is_empty() && layer.photos.is_empty() {
        let hint = if board.track == Track::Digital {
            "Add a frame above (IG carousel, border post, story or web), then drag photos here from the strip."
        } else {
            "Add a frame above (print with border, zine or book spread, or a custom size), then drag photos here from the strip."
        };
        empty_state(app, ui, canvas, "Nothing on this track yet", hint);
    }
}

fn empty_state(app: &LightcraftApp, ui: &Ui, canvas: Rect, title: &str, hint: &str) {
    let t = Tokens::get(ui.ctx());
    let _ = app;
    let p = ui.painter();
    p.text(canvas.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, crate::i18n::tr(title), t.semibold(15.0), t.text);
    p.text(canvas.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, crate::i18n::tr(hint), t.font(12.5), t.text_dim);
}

/// Pan with a scroll or a space-drag, zoom to the cursor with Cmd/Ctrl and scroll or a pinch.
fn navigate(app: &mut LightcraftApp, ui: &Ui, resp: &egui::Response, canvas: Rect) {
    if !resp.hovered() {
        return;
    }
    let (zoom, scroll, at) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
    if (zoom - 1.0).abs() > f32::EPSILON
        && let Some(at) = at
    {
        app.ui.board.view.zoom_at(canvas, at, zoom);
    } else if scroll != Vec2::ZERO {
        app.ui.board.view.pan += scroll;
    }
}

fn gestures(app: &mut LightcraftApp, ui: &Ui, resp: &egui::Response, canvas: Rect, layer: &Layer) {
    let view = app.ui.board.view;
    let (shift, space) = ui.input(|i| (i.modifiers.shift, i.key_down(Key::Space)));
    let press = ui.input(|i| i.pointer.press_origin());
    let now = ui.input(|i| i.pointer.latest_pos());
    if resp.drag_started() {
        let panning = space || resp.dragged_by(PointerButton::Middle);
        app.ui.board.gesture = match (press, panning) {
            (_, true) => Some(Gesture::Pan),
            (Some(at), false) if resp.dragged_by(PointerButton::Primary) => begin(app, layer, &view, canvas, at),
            _ => None,
        };
    }
    match app.ui.board.gesture.clone() {
        Some(Gesture::Pan) if resp.dragged() => app.ui.board.view.pan += ui.input(|i| i.pointer.delta()),
        Some(Gesture::Photo { start, corner, press, .. }) if resp.dragged() => {
            if let Some(at) = now {
                let to = view.to_board(canvas, at);
                // Alt turns the snap off for this drag
                let alt = ui.input(|i| i.modifiers.alt);
                if app.ui.board.snap && app.ui.board.snap_lines.is_none() {
                    app.ui.board.snap_lines = Some(snap::lines(layer, Some(start.id)));
                }
                let lines = if alt { None } else { app.ui.board.snap_lines.clone().filter(|_| app.ui.board.snap) };
                let snapping = lines.as_ref().map(|lines| Snapping { lines, reach: f64::from(SNAP_REACH / view.zoom) });
                let (mut next, mut guides) =
                    preview_photo(&start, corner, press, to, shift, snapping).unwrap_or_else(|| (start.clone(), (None, None)));
                // Shift, or the toggle, on a move: the photo is shown sized to the slot it would fill
                let fill = (corner.is_none() && (shift || app.ui.board.fill_on_drop)).then(|| slot_under(layer, to)).flatten();
                if let Some((frame, slot)) = &fill
                    && let Some(s) = layer.frame(*frame).and_then(|f| slots::slots(f).into_iter().find(|s| s.id == *slot))
                {
                    let (x, y, w, h) = s.fit(start.box_ratio());
                    next = Placed { x, y, w, h, ..start.clone() };
                    guides = (None, None);
                }
                app.ui.board.gesture = Some(Gesture::Photo { start, corner, press, now: next, guides, fill });
            }
        }
        Some(Gesture::Frame { start, press, .. }) if resp.dragged() => {
            if let Some(at) = now {
                let to = view.to_board(canvas, at);
                let to = geometry::moved_by((start.x, start.y), press, to);
                app.ui.board.gesture = Some(Gesture::Frame { start, press, to });
            }
        }
        _ => {}
    }
    if resp.drag_stopped() {
        finish(app, ui.ctx());
    } else if resp.clicked()
        && let Some(at) = ui.input(|i| i.pointer.interact_pos())
    {
        app.ui.board.pick = match hit(layer, &view, canvas, app.ui.board.pick, at) {
            Hit::Handle(id, _) | Hit::Photo(id) => Pick::Photo(id),
            Hit::Frame(id) => Pick::Frame(id),
            Hit::Nothing => Pick::Nothing,
        };
    }
}

/// A press that starts a drag: on a handle, a photo or a frame (which are selected), else nothing.
fn begin(app: &mut LightcraftApp, layer: &Layer, view: &View, canvas: Rect, at: Pos2) -> Option<Gesture> {
    let press = view.to_board(canvas, at);
    match hit(layer, view, canvas, app.ui.board.pick, at) {
        Hit::Handle(id, corner) => layer.photo(id).map(|p| Gesture::Photo {
            start: p.clone(),
            corner: Some(corner),
            press,
            now: p.clone(),
            guides: (None, None),
            fill: None,
        }),
        Hit::Photo(id) => {
            app.ui.board.pick = Pick::Photo(id);
            layer.photo(id).map(|p| Gesture::Photo { start: p.clone(), corner: None, press, now: p.clone(), guides: (None, None), fill: None })
        }
        Hit::Frame(id) => {
            app.ui.board.pick = Pick::Frame(id);
            layer.frame(id).map(|f| Gesture::Frame { start: f.clone(), press, to: (f.x, f.y) })
        }
        Hit::Nothing => Some(Gesture::Pan),
    }
}

/// The lines a drag snaps to and how far (board units) they reach.
struct Snapping<'a> {
    lines: &'a Lines,
    reach: f64,
}

/// The frame under a board point and the slot of it the point means.
fn slot_under(layer: &Layer, at: (f64, f64)) -> Option<(u32, String)> {
    let frame = layer.frame_at(at.0, at.1)?;
    let slot = slot_near(layer.frame(frame)?, at.0, at.1)?;
    Some((frame, slot.id))
}

/// What a drag of a photo makes of it, by the engine's own functions on a copy, and the lines it is snapped to. With
/// `snapping`, a move is pulled by its edges and centre, a resize by the corner being dragged, a crop by the pointer.
fn preview_photo(
    start: &Placed,
    corner: Option<Corner>,
    press: (f64, f64),
    to: (f64, f64),
    shift: bool,
    snapping: Option<Snapping>,
) -> Option<(Placed, Guides)> {
    let mut one = Layer { frames: Vec::new(), photos: vec![start.clone()], next_id: start.id };
    let rect = (start.x, start.y, start.w, start.h);
    let mut guides: Guides = (None, None);
    let made = match corner {
        None => {
            let (mut x, mut y) = geometry::moved_by((start.x, start.y), press, to);
            if let Some(s) = &snapping {
                let pull = snap::snap_move(s.lines, (x, y, start.w, start.h), s.reach);
                (x, y, guides) = (x + pull.dx, y + pull.dy, (pull.x_line, pull.y_line));
            }
            one.move_photo(start.id, x, y)
        }
        Some(c) if shift => {
            let mut to = to;
            if let Some(s) = &snapping {
                let (p, gx, gy) = snap::snap_point(s.lines, to, s.reach);
                (to, guides) = (p, (gx, gy));
            }
            let (x, y, w, h) = geometry::free_box(rect, c, to);
            one.crop_photo(start.id, x, y, w, h)
        }
        Some(c) => {
            let mut w = geometry::locked_width(rect, c, to, start.box_ratio());
            if let Some(s) = &snapping
                && let Some((snapped, gx, gy)) =
                    snap::snap_resize(s.lines, geometry::fixed_point(rect, c), geometry::signs(c), start.box_ratio(), w, s.reach)
            {
                (w, guides) = (snapped, (gx, gy));
            }
            one.resize_photo(start.id, w, c.opposite().anchor())
        }
    };
    made.ok()?;
    Some((one.photos.pop()?, guides))
}

/// The drag ended: one command for what it made.
fn finish(app: &mut LightcraftApp, ctx: &egui::Context) {
    app.ui.board.snap_lines = None;
    let Some(gesture) = app.ui.board.gesture.take() else { return };
    match gesture {
        Gesture::Pan => {}
        Gesture::Photo { start, corner: None, fill: Some((frame, slot)), .. } => {
            // let go over a slot with Shift (or the toggle) on: sized to it, and a photo there swaps out
            run(app, ctx, "board.photo.fill", json!({"item": start.id, "frame": frame, "slot": slot}));
        }
        Gesture::Photo { start, corner, now, .. } => {
            if now == start {
                return;
            }
            let item = start.id;
            let params = match corner {
                None => ("board.photo.move", json!({"item": item, "x": now.x, "y": now.y})),
                Some(_) if now.crop != start.crop => {
                    ("board.photo.crop", json!({"item": item, "x": now.x, "y": now.y, "width": now.w, "height": now.h}))
                }
                Some(c) => ("board.photo.resize", json!({"item": item, "width": now.w, "anchor": anchor_name(c)})),
            };
            run(app, ctx, params.0, params.1);
        }
        Gesture::Frame { start, to, .. } => {
            if to != (start.x, start.y) {
                run(app, ctx, "board.frame.move", json!({"frame": start.id, "x": to.0, "y": to.1, "withPhotos": true}));
            }
        }
    }
}

/// The corner that stays put while `dragged` is dragged, as `board.photo.resize` names it.
fn anchor_name(dragged: Corner) -> &'static str {
    match dragged.opposite() {
        Corner::TopLeft => "tl",
        Corner::TopRight => "tr",
        Corner::BottomLeft => "bl",
        Corner::BottomRight => "br",
    }
}

fn cursor(app: &LightcraftApp, ui: &Ui, resp: &egui::Response, canvas: Rect, layer: &Layer, shift: bool, space: bool) {
    let ctx = ui.ctx();
    match &app.ui.board.gesture {
        Some(Gesture::Pan) => return ctx.set_cursor_icon(CursorIcon::Grabbing),
        Some(Gesture::Photo { corner: Some(_), .. }) => {
            return ctx.set_cursor_icon(if shift { CursorIcon::Crosshair } else { CursorIcon::ResizeNwSe });
        }
        Some(_) => return ctx.set_cursor_icon(CursorIcon::Grabbing),
        None => {}
    }
    if !resp.hovered() {
        return;
    }
    if space {
        return ctx.set_cursor_icon(CursorIcon::Grab);
    }
    let Some(at) = ui.input(|i| i.pointer.hover_pos()) else { return };
    match hit(layer, &app.ui.board.view, canvas, app.ui.board.pick, at) {
        Hit::Handle(..) => ctx.set_cursor_icon(if shift { CursorIcon::Crosshair } else { CursorIcon::ResizeNwSe }),
        Hit::Photo(_) | Hit::Frame(_) => ctx.set_cursor_icon(CursorIcon::Grab),
        Hit::Nothing => {}
    }
}

/// The arrow keys in the Board view with a photo selected: nudge it 1 board unit (a pixel, or a hundredth of an inch),
/// Shift 10. Whether the keys were used (then they do not reach the library's photo navigation).
pub(crate) fn arrow_nudge(app: &mut LightcraftApp, ctx: &egui::Context) -> bool {
    use egui::{Event, Modifiers};
    if app.ui.view != crate::state::ViewMode::Board || app.ui.fullscreen || app.ui.board.gesture.is_some() {
        return false;
    }
    let Pick::Photo(item) = app.ui.board.pick else { return false };
    let plain = |m: &Modifiers| !(m.alt || m.ctrl || m.command || m.mac_cmd);
    let step = |key: &Key| match key {
        Key::ArrowLeft => Some((-1.0, 0.0)),
        Key::ArrowRight => Some((1.0, 0.0)),
        Key::ArrowUp => Some((0.0, -1.0)),
        Key::ArrowDown => Some((0.0, 1.0)),
        _ => None,
    };
    let (mut dx, mut dy, mut used) = (0.0, 0.0, false);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            Event::Key { key, pressed, modifiers, .. } if plain(modifiers) && step(key).is_some() => {
                if let (true, Some((x, y))) = (*pressed, step(key)) {
                    let k = if modifiers.shift { 10.0 } else { 1.0 };
                    (dx, dy, used) = (dx + x * k, dy + y * k, true);
                }
                false
            }
            _ => true,
        });
    });
    if used && let Some(p) = app.session.boards.current().and_then(|b| b.active().photo(item).cloned()) {
        run(app, ctx, "board.photo.move", json!({"item": item, "x": p.x + dx, "y": p.y + dy}));
    }
    used
}

/// The arrow keys in the Board view with a photo selected: nudge it 1 board unit (a pixel, or a hundredth of an inch),
/// Shift 10. Whether the keys were used (then they do not reach the library's photo navigation).
pub(crate) fn arrow_nudge(app: &mut LightcraftApp, ctx: &egui::Context) -> bool {
    use egui::{Event, Modifiers};
    if app.ui.view != crate::state::ViewMode::Board || app.ui.fullscreen || app.ui.board.gesture.is_some() {
        return false;
    }
    let Pick::Photo(item) = app.ui.board.pick else { return false };
    let plain = |m: &Modifiers| !(m.alt || m.ctrl || m.command || m.mac_cmd);
    let step = |key: &Key| match key {
        Key::ArrowLeft => Some((-1.0, 0.0)),
        Key::ArrowRight => Some((1.0, 0.0)),
        Key::ArrowUp => Some((0.0, -1.0)),
        Key::ArrowDown => Some((0.0, 1.0)),
        _ => None,
    };
    let (mut dx, mut dy, mut used) = (0.0, 0.0, false);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            Event::Key { key, pressed, modifiers, .. } if plain(modifiers) && step(key).is_some() => {
                if let (true, Some((x, y))) = (*pressed, step(key)) {
                    let k = if modifiers.shift { 10.0 } else { 1.0 };
                    (dx, dy, used) = (dx + x * k, dy + y * k, true);
                }
                false
            }
            _ => true,
        });
    });
    if used && let Some(p) = app.session.boards.current().and_then(|b| b.active().photo(item).cloned()) {
        run(app, ctx, "board.photo.move", json!({"item": item, "x": p.x + dx, "y": p.y + dy}));
    }
    used
}

/// Delete or Backspace in the Board view: takes the selected photo or frame off the board. Whether the key was used.
pub(crate) fn delete_key(app: &mut LightcraftApp, ctx: &egui::Context) -> bool {
    if app.ui.view != crate::state::ViewMode::Board || app.ui.fullscreen {
        return false;
    }
    remove_pick(app, ctx);
    true
}

/// Photos dragged from the strip: a label says where they would go, and letting go on the canvas adds them.
fn drop_target(app: &mut LightcraftApp, ui: &Ui, canvas: Rect, layer: &Layer) {
    let Some(ids) = app.ui.dragging_photos.clone() else { return };
    let (at, released) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_released()));
    let Some(at) = at.filter(|p| canvas.contains(*p)) else { return };
    let (x, y) = app.ui.board.view.to_board(canvas, at);
    // Shift on the drop, or the toolbar toggle, sizes the photo to the slot under the pointer
    let fill_wanted = app.ui.board.fill_on_drop || ui.input(|i| i.modifiers.shift);
    let fill = fill_wanted.then(|| slot_under(layer, (x, y))).flatten();
    let slot_label = fill.as_ref().and_then(|(f, s)| slots::slots(layer.frame(*f)?).into_iter().find(|n| n.id == *s)).map(|s| s.label);
    let hint = match (layer.frame_at(x, y).and_then(|f| layer.frame(f)), slot_label) {
        (Some(f), Some(slot)) => crate::i18n::tr_format!("Fill {slot} of {name}", slot = slot, name = f.name),
        (Some(f), None) => crate::i18n::tr_format!("Add to {name}", name = f.name),
        (None, _) => crate::i18n::tr("Add to board").to_string(),
    };
    crate::panels::grid::drag_hint(ui.ctx(), hint);
    inspector::paint_slots(
        &ui.painter_at(canvas),
        &Tokens::get(ui.ctx()),
        &app.ui.board.view,
        canvas,
        layer,
        fill.as_ref().map(|(f, s)| (*f, s.as_str())),
    );
    if released {
        app.ui.dragging_photos = None;
        let mut params = json!({"ids": ids, "x": x, "y": y});
        if fill.is_some() {
            params["fill"] = json!(true);
        }
        if let Some(v) = run(app, ui.ctx(), "board.photo.add", params)
            && let Some(first) = v["items"][0].as_u64().and_then(|n| u32::try_from(n).ok())
        {
            app.ui.board.pick = Pick::Photo(first);
        }
    }
}

// ------------------------------------------------------------------------------ painting

fn paint(app: &mut LightcraftApp, ui: &mut Ui, canvas: Rect, layer: &Layer, track: Track) {
    let t = Tokens::get(ui.ctx());
    let view = app.ui.board.view;
    let painter = ui.painter_at(canvas);
    let gesture = app.ui.board.gesture.clone();
    // a frame being dragged carries the photos on it: shown moved by the same distance
    let carried = match &gesture {
        Some(Gesture::Frame { start, to, .. }) => Some((start.id, (to.0 - start.x, to.1 - start.y), layer.photos_on(start.id))),
        _ => None,
    };
    for f in &layer.frames {
        let mut f = f.clone();
        if let Some((id, (dx, dy), _)) = &carried
            && *id == f.id
        {
            (f.x, f.y) = (f.x + dx, f.y + dy);
        }
        paint_frame(&painter, &t, &view, canvas, &f, track, app.ui.board.pick == Pick::Frame(f.id));
    }
    let ppp = ui.ctx().pixels_per_point();
    for p in &layer.photos {
        let mut p = p.clone();
        match &gesture {
            Some(Gesture::Photo { start, now, .. }) if start.id == p.id => p = now.clone(),
            _ => {
                if let Some((_, (dx, dy), on)) = &carried
                    && on.contains(&p.id)
                {
                    (p.x, p.y) = (p.x + dx, p.y + dy);
                }
            }
        }
        let r = view.rect(canvas, (p.x, p.y, p.w, p.h));
        if !r.intersects(canvas) {
            continue;
        }
        paint_photo(app, &painter, &t, &p, r, ppp);
        if app.ui.board.pick == Pick::Photo(p.id) {
            paint_selection(&painter, &t, r);
        }
    }
    if let Some(Gesture::Photo { corner: Some(c), now, .. }) = &gesture {
        let r = view.rect(canvas, (now.x, now.y, now.w, now.h));
        painter.circle_filled(c.of(r), 4.0, t.accent);
    }
    // slot outlines while a photo is being moved, the one it would fill marked; the lines it is snapped to
    if let Some(Gesture::Photo { corner: None, fill, .. }) = &gesture {
        inspector::paint_slots(&painter, &t, &view, canvas, layer, fill.as_ref().map(|(f, s)| (*f, s.as_str())));
    }
    if let Some(Gesture::Photo { guides, .. }) = &gesture {
        inspector::paint_guides(&painter, &t, &view, canvas, *guides);
    }
}

fn paint_frame(p: &egui::Painter, t: &Tokens, view: &View, canvas: Rect, f: &Frame, track: Track, selected: bool) {
    let r = view.rect(canvas, (f.x, f.y, f.w, f.h));
    if !r.intersects(canvas) {
        return;
    }
    p.rect_filled(r, 0.0, t.chrome);
    // slides of a carousel are shown joined, with a seam between them
    for n in 1..f.slides {
        let x = r.left() + r.width() * n as f32 / f.slides as f32;
        p.add(egui::Shape::dashed_line(&[pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, t.text_dim), 6.0, 4.0));
    }
    let stroke = if selected { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.divider) };
    p.rect_stroke(r, 0.0, stroke, StrokeKind::Outside);
    let unit = track.units();
    let size = format!("{} × {} {}", trim(f.w / unit), trim(f.h / unit), track.unit_name());
    let label = format!("{} · {}", f.name, size);
    if r.width() > 40.0 {
        p.text(r.left_top() - vec2(0.0, 4.0), Align2::LEFT_BOTTOM, label, t.font(11.5), if selected { t.accent } else { t.text_dim });
    }
}

fn trim(v: f64) -> String {
    if (v - v.round()).abs() < 0.005 { format!("{v:.0}") } else { format!("{v:.1}") }
}

fn paint_photo(app: &mut LightcraftApp, p: &egui::Painter, t: &Tokens, placed: &Placed, r: Rect, ppp: f32) {
    let id = PhotoId(placed.photo);
    crate::panels::grid::request_thumb(app, id, crate::panels::grid::thumb_px(r.width().max(r.height()), ppp), 10);
    match app.renderer.thumb(id) {
        Some(tex) => {
            let [l, tp, rt, b] = placed.crop.map(|v| v as f32);
            p.image(tex.id(), r, Rect::from_min_max(pos2(l, tp), pos2(rt, b)), Color32::WHITE);
        }
        None => {
            p.rect_filled(r, 0.0, t.chrome.gamma_multiply(1.3));
            let label = if app.session.catalog.photo(id).is_some() { "…" } else { "?" };
            p.text(r.center(), Align2::CENTER_CENTER, label, t.font(14.0), t.text_dim);
        }
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, t.divider), StrokeKind::Inside);
}

fn paint_selection(p: &egui::Painter, t: &Tokens, r: Rect) {
    p.rect_stroke(r, 0.0, Stroke::new(2.0, t.accent), StrokeKind::Outside);
    for c in Corner::ALL {
        let h = geometry::handle_rect(c.of(r), HANDLE);
        p.rect_filled(h, 1.0, Color32::WHITE);
        p.rect_stroke(h, 1.0, Stroke::new(1.5, t.accent), StrokeKind::Inside);
    }
}
