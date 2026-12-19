//! Export dialog: the border (with its live preview) and the run of several presets at once.

use craft::ui::buttons::Button;
use craft::ui::contract::{Props as _, Show as _};
use lightcraft_develop::ControlSpec;
use lightcraft_engine::export::{Border, ExportOptions, KeylineSide, Placement, Track as OutTrack};

use super::core::{button, check, choices, field, num, text};
use super::{LightcraftApp, Tokens};

/// Width and keyline of the digital track (pixels) and the print track (inches).
const BORDER_PX: ControlSpec = super::spec("export.borderWidthPx", "Border width (px)", 0.0, 1000.0, 0.0, 1.0);
const BORDER_IN: ControlSpec = ControlSpec { decimals: 2, ..super::spec("export.borderWidthIn", "Margin (inches)", 0.0, 5.0, 0.0, 0.05) };
const KEYLINE_PX: ControlSpec = super::spec("export.keylineWidthPx", "Keyline width (px)", 0.0, 100.0, 0.0, 1.0);
const KEYLINE_IN: ControlSpec = ControlSpec { decimals: 2, ..super::spec("export.keylineWidthIn", "Keyline width (inches)", 0.0, 0.5, 0.0, 0.01) };
const CANVAS_W: ControlSpec = super::spec("export.borderCanvasWidth", "Canvas width (px, 4:5)", 256.0, 4000.0, 1080.0, 1.0);

/// `#rrggbb` for an sRGB colour.
pub(super) fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// An sRGB colour typed as `#rgb` or `#rrggbb` (the `#` is optional); `None` for anything else.
pub(super) fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if !s.is_ascii() {
        return None;
    }
    let digit = |i: usize, n: usize| u8::from_str_radix(s.get(i..i + n)?, 16).ok();
    match s.len() {
        3 => Some([digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17]),
        6 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?]),
        _ => None,
    }
}

/// A colour row: a `#rrggbb` field that follows the colour when something else changes it (a
/// preset) and changes it when it holds a colour.
fn colour_field(ui: &mut egui::Ui, id: &str, label: &str, colour: &mut [u8; 3]) {
    let key = egui::Id::unique(("export-border-hex", id));
    let (mut typed, last) = ui.data(|d| d.get_temp::<(String, [u8; 3])>(key)).unwrap_or_else(|| (hex(*colour), *colour));
    if last != *colour {
        typed = hex(*colour);
    }
    field(ui, label, |ui| {
        text(ui, id, label, &mut typed, "#ffffff");
    });
    if let Some(c) = parse_hex(&typed) {
        *colour = c;
    }
    ui.data_mut(|d| d.insert_temp(key, (typed, *colour)));
}

fn frame_key() -> egui::Id {
    egui::Id::unique(("exportFrame", "open"))
}

/// Export dialog: the button, beside the Preset menu, that opens the border and the run-several
/// list ([`export_frame_section`]). They stay folded away so the dialog keeps its height while they
/// are not in use; `in_use` (a border or a ticked preset is set) marks the button.
pub(super) fn frame_toggle(ui: &mut egui::Ui, in_use: bool) {
    let mut open = ui.ctx().data(|d| d.get_temp::<bool>(frame_key())).unwrap_or(false);
    let label = if in_use { "Border and recipes (on)" } else { "Border and recipes" };
    let shown = Button::new(crate::i18n::tr(label)).id_salt("export-frame").selected(open).show(ui);
    if !craft::ui::runtime::measure::active(ui.ctx()) {
        crate::widgets::register_response("button:exportFrame", shown.response.rect, &shown.response);
        if shown.clicked() {
            open = !open;
            ui.ctx().data_mut(|d| d.insert_temp(frame_key(), open));
        }
    }
}

/// Export dialog: the border and the run-several list, shown while [`frame_toggle`] is open.
pub(super) fn export_frame_section(
    app: &mut LightcraftApp,
    ui: &mut egui::Ui,
    t: &Tokens,
    opts: &mut ExportOptions,
    recipes: &mut Vec<String>,
    photo: Option<lightcraft_catalog::PhotoId>,
) {
    if !ui.ctx().data(|d| d.get_temp::<bool>(frame_key())).unwrap_or(false) {
        return;
    }
    if opts.format.is_rendered() {
        export_border_rows(app, ui, t, opts, photo);
    }
    export_recipe_rows(app, ui, t, recipes);
}

/// Export dialog: the border switch, its settings and a preview of where the photo goes.
fn export_border_rows(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, opts: &mut ExportOptions, photo: Option<lightcraft_catalog::PhotoId>) {
    let mut on = opts.border.is_some();
    if check(ui, "check:exportBorder", "Border", &mut on).changed() {
        opts.border = on.then(|| Box::new(Border { width: if opts.track == OutTrack::Print { 0.5 } else { 40.0 }, ..Default::default() }));
    }
    let before_track = opts.track;
    choices(ui, "Track", "exportTrack", &[(OutTrack::Digital, "Digital"), (OutTrack::Print, "Print")], &mut opts.track);
    if opts.track != before_track
        && let Some(b) = &mut opts.border
    {
        // pixels and inches don't convert into each other: start the other track's border over
        **b = Border { placement: Placement::Even, width: if opts.track == OutTrack::Print { 0.5 } else { 40.0 }, ..Border::default() };
    }
    if opts.track == OutTrack::Print {
        ui.label(egui::RichText::new(crate::i18n::tr("Margins are in inches at the PPI set under Size.")).color(t.text_dim));
    }
    let track = opts.track;
    let Some(b) = &mut opts.border else { return };
    let placements: &[(Placement, &str)] = match track {
        OutTrack::Digital => &[(Placement::Even, "Even"), (Placement::Fit45, "Fit inside 4:5")],
        OutTrack::Print => &[(Placement::Even, "Even margin"), (Placement::Gallery, "Gallery (heavier bottom)")],
    };
    if !placements.iter().any(|(p, _)| *p == b.placement) {
        b.placement = Placement::Even;
    }
    choices(ui, "Placement", "exportBorderPlacement", placements, &mut b.placement);
    let (width_spec, keyline_spec) = if track == OutTrack::Print { (&BORDER_IN, &KEYLINE_IN) } else { (&BORDER_PX, &KEYLINE_PX) };
    let mut width = f64::from(b.width);
    if num(ui, width_spec, &mut width) {
        b.width = width as f32;
    }
    colour_field(ui, "field:exportBorderColor", "Border colour", &mut b.color);
    let mut keyline = f64::from(b.keyline);
    if num(ui, keyline_spec, &mut keyline) {
        b.keyline = keyline as f32;
    }
    if b.keyline > 0.0 {
        colour_field(ui, "field:exportKeylineColor", "Keyline colour", &mut b.keyline_color);
        choices(ui, "Keyline", "exportKeylineSide", &[(KeylineSide::Inner, "Inner"), (KeylineSide::Outer, "Outer")], &mut b.keyline_side);
    }
    if b.placement == Placement::Fit45 {
        let mut canvas = f64::from(b.canvas_width);
        if num(ui, &CANVAS_W, &mut canvas) {
            b.canvas_width = canvas as u32;
        }
    }
    border_preview(app, ui, opts, photo);
}

/// The border drawn from the engine's own layout: the canvas, the keyline and where the photo
/// goes, to scale. The sizes are the ones the file gets.
fn border_preview(app: &LightcraftApp, ui: &mut egui::Ui, opts: &ExportOptions, photo: Option<lightcraft_catalog::PhotoId>) {
    let Some(b) = opts.border.as_ref() else { return };
    let Some(p) = photo.and_then(|id| app.session.catalog.photo(id)) else { return };
    let Some(lay) = lightcraft_engine::export::border_layout(p, opts) else { return };
    let t = Tokens::get(ui.ctx());
    let label = crate::i18n::tr_format!(
        "Border preview: file {w} × {h} px, photo {pw} × {ph} px",
        w = lay.canvas.0,
        h = lay.canvas.1,
        pw = lay.photo.0,
        ph = lay.photo.1
    );
    let room = ui.available_width().max(1.0);
    let scale = (room.min(320.0) / lay.canvas.0.max(1) as f32).min(220.0 / lay.canvas.1.max(1) as f32);
    let size = egui::vec2(lay.canvas.0 as f32 * scale, lay.canvas.1 as f32 * scale);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    if craft::ui::runtime::measure::active(ui.ctx()) {
        return;
    }
    let colour = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
    let at = |x: usize, y: usize, w: usize, h: usize| {
        egui::Rect::from_min_size(rect.min + egui::vec2(x as f32, y as f32) * scale, egui::vec2(w as f32, h as f32) * scale)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, colour(b.color));
    let k = lay.keyline;
    if k > 0 {
        match lay.side {
            KeylineSide::Outer => {
                painter.rect_filled(rect, 0.0, colour(b.keyline_color));
            }
            KeylineSide::Inner => {
                let ring = at(lay.origin.0.saturating_sub(k), lay.origin.1.saturating_sub(k), lay.photo.0 + 2 * k, lay.photo.1 + 2 * k);
                painter.rect_filled(ring, 0.0, colour(b.keyline_color));
            }
        }
        if lay.side == KeylineSide::Outer {
            painter.rect_filled(at(k, k, lay.canvas.0.saturating_sub(2 * k), lay.canvas.1.saturating_sub(2 * k)), 0.0, colour(b.color));
        }
    }
    painter.rect_filled(at(lay.origin.0, lay.origin.1, lay.photo.0, lay.photo.1), 0.0, t.text_dim.gamma_multiply(0.6));
    painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, t.text_dim), egui::StrokeKind::Outside);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &label));
    crate::widgets::register(ui, "image:exportBorderPreview", rect);
    ui.label(egui::RichText::new(label).color(t.text_dim));
}

/// Export dialog: tick several presets to run them in one pass, each into its own subfolder.
fn export_recipe_rows(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, recipes: &mut Vec<String>) {
    ui.add_space(4.0);
    field(ui, "Run several", |ui| {
        ui.label(egui::RichText::new(crate::i18n::tr("Tick presets to export them all in one run.")).color(t.text_dim));
    });
    let presets = app.session.all_export_presets();
    for (i, (p, builtin)) in presets.iter().enumerate() {
        let mut on = recipes.iter().any(|r| r == &p.name);
        if check(ui, &format!("check:exportRecipe-{i}"), crate::i18n::builtin_label(&p.name, *builtin), &mut on).changed() {
            recipes.retain(|r| r != &p.name);
            if on {
                recipes.push(p.name.clone());
            }
        }
    }
    // a preset deleted since it was ticked can't run
    recipes.retain(|r| presets.iter().any(|(p, _)| &p.name == r));
    if !recipes.is_empty() {
        ui.label(
            egui::RichText::new(crate::i18n::tr_format!(
                "Export runs the {n} ticked presets with their own settings and folders, not the settings above.",
                n = recipes.len()
            ))
            .color(t.text_dim),
        );
        if button(ui, "exportRecipesClear", "Untick all", true) {
            recipes.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hex, parse_hex};

    #[test]
    fn typed_colours_round_trip_and_bad_ones_are_refused() {
        assert_eq!(parse_hex("#00004a"), Some([0, 0, 0x4a]));
        assert_eq!(parse_hex("fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex(&hex([12, 200, 7])), Some([12, 200, 7]));
        for bad in ["", "#", "#12", "#12345", "#gggggg", "é12345"] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
    }
}
