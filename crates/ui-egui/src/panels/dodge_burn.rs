//! Dodge and burn by brightness, in the Masking panel: pick a band of the photo's own brightness (deep shadow to
//! highlight), then lighten or darken it everywhere or paint it on with the brush. Bands come from brightness alone.

use egui::{Color32, Stroke, StrokeKind, vec2};
use lightcraft_catalog::PhotoId;
use lightcraft_develop::dodge_burn::{self, Band, DEFAULT_BANDS, MAX_BANDS, MIN_BANDS};
use serde_json::json;

use super::masking::controls::{Fill, Hit};
use crate::LightcraftApp;
use crate::theme::Tokens;
use crate::widgets::{segmented, text_button, text_button_quiet};

/// How far Lighter and Darker move the selected mask, in stops.
const STEP_EV: f64 = 0.25;
/// What Dodge and Burn start with, in stops.
const START_EV: f64 = 0.7;
/// The band counts offered.
const COUNTS: [usize; 4] = [5, 7, 9, 11];

#[derive(Clone, Copy)]
struct Pick {
    bands: usize,
    /// 1-based, 1 the deepest shadow.
    band: usize,
    brush: bool,
}

pub(super) fn show(app: &mut LightcraftApp, ui: &mut egui::Ui, id: PhotoId) {
    let t = Tokens::get(ui.ctx());
    let d = app.session.develop_of(id).unwrap_or_default();
    let selected = app.session.active_mask.and_then(|m| d.masks.iter().find(|x| x.id == m)).and_then(|m| dodge_burn::read(m).map(|r| (m.id, r)));
    let key = egui::Id::unique("dodge-burn-pick");
    let mut pick: Pick = ui.data(|d| d.get_temp(key)).unwrap_or(Pick { bands: DEFAULT_BANDS, band: DEFAULT_BANDS, brush: false });
    if let Some((_, r)) = &selected {
        // a dodge and burn mask that is selected shows (and edits) its own band
        pick.bands = r.band.count;
        pick.band = r.band.index + 1;
    }
    let edit = |app: &mut LightcraftApp, mask: u32, params: serde_json::Value| {
        let mut p = params;
        p["id"] = json!(mask);
        let _ = app.run("dodgeBurn.update", p);
    };

    egui::Frame::NONE.inner_margin(egui::Margin { left: 16, right: 16, top: 8, bottom: 10 }).show(ui, |ui| {
        ui.add(
            egui::Label::new(egui::RichText::new(crate::i18n::tr("Dodge and Burn by Brightness")).font(t.semibold(13.0)).color(t.text_label))
                .selectable(false),
        );
        ui.add(
            egui::Label::new(
                egui::RichText::new(crate::i18n::tr("Pick a band of brightness, then lighten or darken only that band."))
                    .color(t.text_dim)
                    .size(11.5),
            )
            .wrap(),
        );
        ui.add_space(4.0);

        // the band strip: dark to light, the picked band outlined
        let gap = 2.0;
        let n = pick.bands;
        let w = ((ui.available_width() - gap * (n as f32 - 1.0)) / n as f32).floor().max(8.0);
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for i in 0..n {
                let band = Band::new(n, i);
                let (_, r) = ui.allocate_space(vec2(w, 26.0));
                let name = format!("{} {} / {}: {}", crate::i18n::tr("Band"), i + 1, n, crate::i18n::tr(band.name()));
                let out = Hit::new(&format!("dodgeBurnBand:{i}"), name.clone()).fill(Fill::NONE).selected(i + 1 == pick.band).show_at(ui, r);
                let centre = (i as f32 + 0.5) / n as f32;
                let grey = (centre.powf(0.9) * 255.0) as u8;
                ui.painter().rect_filled(r, 2.0, Color32::from_gray(grey));
                if i + 1 == pick.band {
                    ui.painter().rect_stroke(r.expand(1.0), 2.0, Stroke::new(2.0, t.accent), StrokeKind::Outside);
                }
                if out.clicked() {
                    clicked = Some(i + 1);
                }
                out.response.on_hover_text(name);
            }
        });
        if let Some(b) = clicked {
            pick.band = b;
            if let Some((mask, _)) = &selected {
                edit(app, *mask, json!({"band": b}));
            }
        }
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("{} · {} / {}", crate::i18n::tr(Band::new(pick.bands, pick.band - 1).name()), pick.band, pick.bands))
                    .color(t.text_dim)
                    .size(11.5),
            )
            .selectable(false),
        );
        ui.add_space(4.0);

        // how many bands the scale is cut into
        let labels: Vec<String> = COUNTS.iter().map(|c| format!("{c}")).collect();
        let items: Vec<(&str, &str)> = labels.iter().map(|l| (l.as_str(), l.as_str())).collect();
        debug_assert!(COUNTS.iter().all(|c| (MIN_BANDS..=MAX_BANDS).contains(c)));
        let active = COUNTS.iter().position(|c| *c == pick.bands);
        if let Some(i) = segmented(ui, "dodgeBurnBands", &items, active, COUNTS.len()) {
            let bands = COUNTS[i];
            pick.band = (((pick.band as f64 - 0.5) / pick.bands as f64) * bands as f64).floor() as usize + 1;
            pick.band = pick.band.clamp(1, bands);
            pick.bands = bands;
            if let Some((mask, _)) = &selected {
                edit(app, *mask, json!({"bands": bands}));
            }
        }
        ui.add_space(6.0);

        match &selected {
            Some((mask, r)) => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} {:+.2} {}", crate::i18n::tr("Amount"), r.amount, crate::i18n::tr("stops")))
                            .color(t.text_dim)
                            .size(11.5),
                    )
                    .selectable(false),
                );
                ui.horizontal(|ui| {
                    if text_button(ui, "dodgeBurnLighter", crate::i18n::tr("Lighter"), false).clicked() {
                        edit(app, *mask, json!({"amount": r.amount + STEP_EV}));
                    }
                    if text_button(ui, "dodgeBurnDarker", crate::i18n::tr("Darker"), false).clicked() {
                        edit(app, *mask, json!({"amount": r.amount - STEP_EV}));
                    }
                    if r.brush && text_button_quiet(ui, "dodgeBurnPaint", crate::i18n::tr("Paint"), false).clicked() {
                        let _ = app.run("tool.brush", json!({}));
                    }
                });
            }
            None => {
                let brush = pick.brush;
                if text_button_quiet(ui, "dodgeBurnBrush", crate::i18n::tr("Paint it on with the brush"), brush).clicked() {
                    pick.brush = !brush;
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    for (kind, label, sign) in [("dodge", "Dodge", 1.0), ("burn", "Burn", -1.0)] {
                        if text_button(ui, &format!("dodgeBurn:{kind}"), crate::i18n::tr(label), false).clicked() {
                            let ran = app.run(
                                "dodgeBurn.add",
                                json!({"band": pick.band, "bands": pick.bands, "amount": sign * START_EV, "brush": pick.brush}),
                            );
                            if ran.is_ok() && pick.brush {
                                let _ = app.run("tool.brush", json!({}));
                            }
                        }
                    }
                });
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(key, pick));
}
