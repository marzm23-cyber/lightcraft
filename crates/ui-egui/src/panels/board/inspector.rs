//! The Board view's inspector and the drawing that goes with slots and snap (milestone B2): a small panel at the canvas's
//! top right for the selected photo (X, Y, Width, Height in the track's unit, a button per slot of the frame it is on,
//! To Front and To Back), the outlines of a frame's slots while a photo is dragged, and the guides a snap draws.
//!
//! Every change goes through a `board.*` command, so the panel does nothing the commands cannot.

use egui::{Align2, Pos2, Rect, Stroke, StrokeKind, Ui, vec2};
use lightcraft_engine::board::slots;
use lightcraft_engine::board::{Layer, Placed, Track};
use serde_json::json;

use super::geometry::View;
use super::{Guides, Pick, number, run};
use crate::LightcraftApp;
use crate::theme::Tokens;
use crate::widgets::text_button;

const WIDTH: f32 = 196.0;

/// The inspector of the selected photo; nothing when no photo is selected.
pub(super) fn show(app: &mut LightcraftApp, ui: &mut Ui, canvas: Rect, layer: &Layer, track: Track) {
    if let (Pick::Frame(frame), Track::Print) = (app.ui.board.pick, track) {
        return margins(app, ui, canvas, layer, frame);
    }
    let Pick::Photo(item) = app.ui.board.pick else { return };
    let Some(p) = layer.photo(item).cloned() else { return };
    let t = Tokens::get(ui.ctx());
    let at = canvas.right_top() + vec2(-WIDTH - 22.0, 10.0);
    egui::Area::new(egui::Id::unique("board-inspector")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(t.chrome).stroke(Stroke::new(1.0, t.divider)).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(WIDTH);
            crate::widgets::announce_region(ui, egui::accesskit::Role::Group, crate::i18n::tr("Photo inspector"));
            ui.label(egui::RichText::new(crate::i18n::tr("Photo")).font(t.semibold(12.5)).color(t.text));
            fields(app, ui, item, &p, track);
            ui.add_space(4.0);
            slot_buttons(app, ui, layer, item);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (id, label, order) in [("boardInspectorFront", "To Front", "toFront"), ("boardInspectorBack", "To Back", "toBack")] {
                    if text_button(ui, id, label, false).clicked() {
                        run(app, ui.ctx(), "board.photo.stack", json!({"item": item, "order": order}));
                    }
                }
            });
            ui.label(egui::RichText::new(crate::i18n::tr("Arrow keys nudge 1, Shift-arrow 10")).font(t.font(11.0)).color(t.text_dim));
        });
    });
}

/// The margins of the selected print frame, in inches: one field for every side, and one per side. The frame's slots
/// (and what a photo snaps to) sit inside them.
fn margins(app: &mut LightcraftApp, ui: &mut Ui, canvas: Rect, layer: &Layer, frame: u32) {
    let Some(f) = layer.frame(frame).cloned() else { return };
    let t = Tokens::get(ui.ctx());
    let u = Track::Print.units();
    let unit = Track::Print.unit_name();
    let at = canvas.right_top() + vec2(-WIDTH - 22.0, 10.0);
    egui::Area::new(egui::Id::unique("board-margins")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(t.chrome).stroke(Stroke::new(1.0, t.divider)).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(WIDTH);
            crate::widgets::announce_region(ui, egui::accesskit::Role::Group, crate::i18n::tr("Margins"));
            ui.label(egui::RichText::new(crate::i18n::tr("Margins")).font(t.semibold(12.5)).color(t.text));
            let [top, right, bottom, left] = f.margin.map(|m| m / u);
            let ctx = ui.ctx().clone();
            let all = if top == right && right == bottom && bottom == left { top } else { 0.0 };
            if let Some(v) = number(ui, "boardMarginAll", "All sides", all, 0.0..=20.0, 0.05, unit) {
                run(app, &ctx, "board.frame.set", json!({"frame": frame, "margin": v}));
            }
            for (row, sides) in
                [[("Top", "top", top), ("Bottom", "bottom", bottom)], [("Left", "left", left), ("Right", "right", right)]].into_iter().enumerate()
            {
                ui.horizontal(|ui| {
                    for (label, key, value) in sides {
                        if let Some(v) = number(ui, &format!("boardMargin-{key}-{row}"), label, value, 0.0..=20.0, 0.05, unit) {
                            run(app, &ctx, "board.frame.set", json!({"frame": frame, "margin": {key: v}}));
                        }
                    }
                });
            }
            // the gap down the middle of a zine or book spread
            let spread = matches!(f.preset, lightcraft_engine::board::Preset::ZineSpread | lightcraft_engine::board::Preset::BookSpread);
            if let Some(v) = spread.then(|| number(ui, "boardGutter", "Gutter", f.gutter / u, 0.0..=10.0, 0.05, unit)).flatten() {
                run(app, &ctx, "board.frame.set", json!({"frame": frame, "gutter": v}));
            }
        });
    });
}

/// X, Y, Width and Height of the photo, in px (digital) or inches (print). Width and Height keep the proportions.
fn fields(app: &mut LightcraftApp, ui: &mut Ui, item: u32, p: &Placed, track: Track) {
    let u = track.units();
    let unit = track.unit_name();
    let (step, side) = match track {
        Track::Digital => (1.0, 8.0..=20_000.0),
        Track::Print => (0.05, 0.08..=200.0),
    };
    let reach = 900_000.0 / u;
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        if let Some(x) = number(ui, "boardInspectorX", "X", p.x / u, -reach..=reach, step, unit) {
            run(app, &ctx, "board.photo.move", json!({"item": item, "x": x * u, "y": p.y}));
        }
        if let Some(y) = number(ui, "boardInspectorY", "Y", p.y / u, -reach..=reach, step, unit) {
            run(app, &ctx, "board.photo.move", json!({"item": item, "x": p.x, "y": y * u}));
        }
    });
    ui.horizontal(|ui| {
        if let Some(w) = number(ui, "boardInspectorW", "Width", p.w / u, side.clone(), step, unit) {
            run(app, &ctx, "board.photo.resize", json!({"item": item, "width": w * u, "anchor": "tl"}));
        }
        if let Some(h) = number(ui, "boardInspectorH", "Height", p.h / u, side, step, unit) {
            run(app, &ctx, "board.photo.resize", json!({"item": item, "width": h * u * p.box_ratio(), "anchor": "tl"}));
        }
    });
}

/// A button per slot of the frame the photo is on.
fn slot_buttons(app: &mut LightcraftApp, ui: &mut Ui, layer: &Layer, item: u32) {
    let Some(frame) = layer.frame_of(item).and_then(|f| layer.frame(f)) else { return };
    let t = Tokens::get(ui.ctx());
    ui.label(egui::RichText::new(crate::i18n::tr("Fill slot")).font(t.font(11.0)).color(t.text_dim));
    ui.horizontal_wrapped(|ui| {
        for s in slots::slots(frame) {
            if text_button(ui, &format!("boardSlot-{}", s.id), &s.label, false).clicked() {
                run(app, ui.ctx(), "board.photo.fill", json!({"item": item, "frame": frame.id, "slot": s.id}));
            }
        }
    });
}

/// Outlines of every frame's slots, labelled; `active` (frame, slot) is filled in: the one a photo would fill.
pub(super) fn paint_slots(p: &egui::Painter, t: &Tokens, view: &View, canvas: Rect, layer: &Layer, active: Option<(u32, &str)>) {
    for f in &layer.frames {
        if !view.rect(canvas, (f.x, f.y, f.w, f.h)).intersects(canvas) {
            continue;
        }
        for s in slots::slots(f) {
            let r = view.rect(canvas, (s.x, s.y, s.w, s.h));
            if !r.intersects(canvas) {
                continue;
            }
            let on = active == Some((f.id, s.id.as_str()));
            if on {
                p.rect_filled(r, 0.0, t.accent.gamma_multiply(0.18));
                p.rect_stroke(r, 0.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
            } else {
                let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                p.add(egui::Shape::dashed_line(&corners, Stroke::new(1.0, t.accent.gamma_multiply(0.7)), 5.0, 4.0));
            }
            if r.width() > 70.0 && r.height() > 22.0 {
                p.text(r.left_top() + vec2(5.0, 4.0), Align2::LEFT_TOP, &s.label, t.font(10.5), if on { t.accent } else { t.text_dim });
            }
        }
    }
}

/// The lines a drag is snapped to, across the whole canvas.
pub(super) fn paint_guides(p: &egui::Painter, t: &Tokens, view: &View, canvas: Rect, (x, y): Guides) {
    let stroke = Stroke::new(1.0, t.accent);
    if let Some(x) = x {
        let sx = view.to_screen(canvas, x, 0.0).x;
        p.line_segment([Pos2::new(sx, canvas.top()), Pos2::new(sx, canvas.bottom())], stroke);
    }
    if let Some(y) = y {
        let sy = view.to_screen(canvas, 0.0, y).y;
        p.line_segment([Pos2::new(canvas.left(), sy), Pos2::new(canvas.right(), sy)], stroke);
    }
}
