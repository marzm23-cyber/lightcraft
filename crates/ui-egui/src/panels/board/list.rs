//! The boards list: what the left panel shows in the Board view, in place of the library's sources. Every board in the
//! library with its name and what is on it; a click opens one. New Board makes one, and the open board can be renamed
//! or deleted (Undo in the toolbar brings a deleted one back).

use egui::{Align2, Sense, Stroke, Ui, pos2, vec2};
use serde_json::json;

use crate::LightcraftApp;
use crate::text_field::{Ending, TextField};
use crate::theme::Tokens;
use crate::widgets::{register, text_button};

const ROW_H: f32 = 40.0;

pub fn show(app: &mut LightcraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let frame = egui::Frame::NONE.fill(t.chrome).stroke(Stroke::new(1.0, t.divider)).inner_margin(egui::Margin::same(8));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        crate::widgets::announce_region(ui, egui::accesskit::Role::Navigation, crate::i18n::tr("Boards"));
        ui.label(egui::RichText::new(crate::i18n::tr("Boards")).font(t.semibold(13.0)).color(t.text));
        ui.horizontal(|ui| {
            if text_button(ui, "boardListNew", "New Board", false).clicked() {
                let _ = app.run("board.new", json!({}));
            }
            let open = app.session.boards.current_id();
            ui.add_enabled_ui(open.is_some(), |ui| {
                if text_button(ui, "boardListRename", "Rename", false).clicked() {
                    app.ui.board.renaming = app.session.boards.current().map(|b| b.name.clone());
                    crate::text_field::focus(ui.ctx(), "field:boardName");
                }
                if text_button(ui, "boardListDelete", "Delete", false).clicked() {
                    let _ = app.run("board.delete", json!({}));
                }
            });
        });
        rename_field(app, ui);
        egui::ScrollArea::vertical().id_salt("board-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let boards: Vec<_> = app.session.boards.list().iter().map(|b| (b.id, b.name.clone(), frames(b), photos(b))).collect();
            if boards.is_empty() {
                ui.label(egui::RichText::new(crate::i18n::tr("No boards yet")).color(t.text_dim));
            }
            let open = app.session.boards.current_id();
            for (id, name, frames, photos) in boards {
                row(app, ui, id, &name, (frames, photos), open == Some(id));
            }
        });
    });
}

fn frames(b: &lightcraft_engine::board::Board) -> usize {
    b.digital.frames.len() + b.print.frames.len()
}

fn photos(b: &lightcraft_engine::board::Board) -> usize {
    b.digital.photos.len() + b.print.photos.len()
}

fn rename_field(app: &mut LightcraftApp, ui: &mut Ui) {
    let Some(mut text) = app.ui.board.renaming.take() else { return };
    let shown =
        TextField::singleline("field:boardName", &mut text).label(crate::i18n::tr("Board name")).width(f32::INFINITY).select_on_focus(true).show(ui);
    match shown.ending {
        Some(Ending::Return | Ending::Away) => {
            if !text.trim().is_empty()
                && let Err(e) = app.run("board.rename", json!({"name": text}))
            {
                app.toast_error(ui.ctx(), e);
            }
        }
        Some(Ending::Escape) => {}
        None => app.ui.board.renaming = Some(text),
    }
}

fn row(app: &mut LightcraftApp, ui: &mut Ui, id: u64, name: &str, (frames, photos): (usize, usize), open: bool) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let resp = ui.interact(r, egui::Id::unique(("board-row", id)), Sense::click());
    register(ui, format!("board:row:{id}"), r);
    let spoken = crate::i18n::tr_format!("{name}, {frames} frames, {photos} photos", name = name, frames = frames, photos = photos);
    crate::widgets::announce(&resp, spoken);
    let p = ui.painter();
    if open {
        p.rect_filled(r, 4.0, t.pressed);
    } else if resp.hovered() {
        p.rect_filled(r, 4.0, t.hover);
    }
    p.text(pos2(r.left() + 10.0, r.top() + 12.0), Align2::LEFT_CENTER, name, t.semibold(12.5), t.text);
    let detail = crate::i18n::tr_format!("{frames} frames · {photos} photos", frames = frames, photos = photos);
    p.text(pos2(r.left() + 10.0, r.bottom() - 11.0), Align2::LEFT_CENTER, detail, t.font(11.0), t.text_dim);
    if resp.clicked() && !open {
        let _ = app.run("board.open", json!({"board": id}));
    }
}
