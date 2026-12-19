//! Match Look to Hero: the dialog that carries the active photo's look to the other selected photos and shows each one
//! before and after, with an Undo on every photo. The work is the engine's `develop.matchLook` (tone only: no model, no
//! detection); this file only asks for it and draws what `Session::look_match` holds.

use egui::{Color32, Rect, RichText, Stroke, vec2};
use lightcraft_catalog::PhotoId;
use serde_json::{Value, json};

use crate::LightcraftApp;
use crate::i18n::tr;
use crate::panels::presets::cover_uv;
use crate::panels::settings::{heading, hint};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::widgets::{text_button, text_button_named};

/// The side of one thumbnail in the grid, in points, and the edge asked of the renderer.
const THUMB: f32 = 96.0;
const EDGE: usize = 192;

/// What the dialog keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The last command's note: why it did nothing, or how many photos it left alone.
    pub note: Option<String>,
}

/// `dialog.matchLook`: open the dialog.
pub fn open(app: &mut LightcraftApp) -> Result<Value, String> {
    app.caches.match_look = Ui::default();
    app.ui.dialog = Some(Dialog::MatchLook);
    Ok(json!({"open": true}))
}

fn name(app: &LightcraftApp, id: PhotoId) -> String {
    app.session.catalog.photo(id).map(|p| p.file_name.clone()).unwrap_or_default()
}

fn wrapped(ui: &mut egui::Ui, text: String, colour: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

/// The dialog's body.
pub fn body(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens) {
    wrapped(
        ui,
        tr("Match Look to Hero copies the active photo's look to the other selected photos, then sets each one's Exposure and Contrast so its tones match. Each photo keeps its own crop and local adjustments. Nothing is detected and no model is used: it reads brightness only.").to_owned(),
        t.text_label,
    );
    ui.add_space(6.0);
    let hero = app.session.active();
    let others = app.session.selected().into_iter().filter(|id| Some(*id) != hero).count();
    ui.horizontal_wrapped(|ui| {
        let hero_name = hero.map(|h| name(app, h)).unwrap_or_default();
        let label = if hero.is_none() { tr("Select a hero photo first").to_owned() } else { format!("{} {hero_name}", tr("Match to")) };
        if ui.add_enabled_ui(hero.is_some() && others > 0, |ui| text_button(ui, "matchLook.run", &label, false)).inner.clicked() {
            app.caches.match_look.note = app.run("develop.matchLook", json!({})).err();
        }
        if ui.add_enabled_ui(!app.session.look_match.rows.is_empty(), |ui| text_button(ui, "matchLook.undoAll", "Undo all", false)).inner.clicked() {
            app.caches.match_look.note = app.run("develop.matchLookUndo", json!({})).err();
        }
    });
    if hero.is_some() && others == 0 {
        hint(ui, t, "Select the photos to match as well: the active photo is the hero.");
    }
    if let Some(note) = &app.caches.match_look.note {
        wrapped(ui, note.clone(), t.caution);
    }
    grid(app, ui, t);
}

/// The before and after of each matched photo, and its Undo.
fn grid(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens) {
    let rows = app.session.look_match.rows.clone();
    if rows.is_empty() {
        return;
    }
    let matched = rows.iter().filter(|r| r.fit.within).count();
    heading(ui, t, "Before and after");
    wrapped(ui, format!("{matched} / {} {}", rows.len(), tr("photos matched within the tolerance")), t.text_dim);
    egui::ScrollArea::vertical().max_height(340.0).id_salt("matchLook.grid").show(ui, |ui| {
        for r in &rows {
            ui.horizontal(|ui| {
                for (settings, caption) in [(&r.before, "Before"), (&r.after, "After")] {
                    ui.vertical(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(THUMB, THUMB), egui::Sense::hover());
                        thumb(app, ui, r.id, settings, rect, t);
                        ui.label(RichText::new(tr(caption)).color(t.text_dim));
                    });
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(name(app, r.id)).font(t.semibold(12.5)).color(t.text));
                    ui.label(
                        RichText::new(format!(
                            "{} {:+.2} → {:+.2}   {} {:+.0} → {:+.0}",
                            tr("Exposure"),
                            r.before.light.exposure,
                            r.after.light.exposure,
                            tr("Contrast"),
                            r.before.light.contrast,
                            r.after.light.contrast
                        ))
                        .color(t.text_label),
                    );
                    // (words as well as a colour: a match is not told by colour alone)
                    let (word, colour) = if r.fit.within { (tr("Matched"), t.text) } else { (tr("Close, not exact"), t.caution) };
                    ui.label(RichText::new(word).color(colour));
                    let label = tr("Undo");
                    let named = format!("{label} {}", name(app, r.id));
                    if text_button_named(ui, &format!("matchLook.undo-{}", r.id.0), label, &named, false).clicked() {
                        app.caches.match_look.note = app.run("develop.matchLookUndo", json!({"ids": [r.id.0]})).err();
                    }
                });
            });
            ui.add_space(4.0);
        }
    });
}

fn thumb(app: &mut LightcraftApp, ui: &egui::Ui, id: PhotoId, settings: &lightcraft_develop::DevelopSettings, rect: Rect, t: &Tokens) {
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, t.canvas);
    if let Some(job) = app.session.variant_job(id, settings, EDGE)
        && let Some(tex) = app.renderer.variant(job)
    {
        painter.image(tex.id(), rect, cover_uv(rect, tex.size), Color32::WHITE);
    }
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, t.text_dim), egui::StrokeKind::Outside);
}
