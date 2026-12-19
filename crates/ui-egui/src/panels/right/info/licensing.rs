//! The Info panel's Licensing and archive section (milestone L1): rights label, credit line, PLUS licensor,
//! releases, data mining, source type and the archive record, filled once for the whole selection. The fields
//! are `photo.setMeta` keys, so every edit is one undo step and works from the command line too.

use super::{LightcraftApp, MIXED, PhotoId, Tokens, divider, json, meta_field, text_button};
use craft::ui::runtime::env::Env;
use lightcraft_engine::cmd::licensing::{Gap, gaps};
use lightcraft_meta::{DataMining, DateCertainty, Licensing, ModelRelease, PropertyRelease, SourceType};

/// The text keys of the section, in the order they are drawn, with their labels.
const ARCHIVE_TEXT: [(&str, &str); 6] = [
    ("objectName", "Object Name"),
    ("dateEarliest", "Earliest Date"),
    ("dateLatest", "Latest Date"),
    ("measurements", "Measurements"),
    ("originalLocation", "Location of Original"),
    ("condition", "Condition"),
];

/// The value of one of the section's text keys.
fn text<'a>(l: &'a Licensing, key: &str) -> &'a str {
    match key {
        "creditLine" => &l.credit_line,
        "licensorName" => &l.licensor_name,
        "licensorEmail" => &l.licensor_email,
        "licensorUrl" => &l.licensor_url,
        "objectName" => &l.object_name,
        "dateEarliest" => &l.date_earliest,
        "dateLatest" => &l.date_latest,
        "measurements" => &l.measurements,
        "originalLocation" => &l.original_location,
        "condition" => &l.condition,
        "source" => &l.source,
        "accessDate" => &l.access_date,
        _ => "",
    }
}

/// The id a choice key holds: one of the section's pickers (`rightsLabel` is the label its copyright URL names).
fn choice(m: &lightcraft_catalog::Meta, key: &str) -> String {
    let l = &m.licensing;
    match key {
        "rightsLabel" => lightcraft_meta::rights_label_for_uri(&m.copyright_url).map_or_else(
            || if m.copyright_url.trim().is_empty() { lightcraft_meta::DEFAULT_RIGHTS_LABEL } else { "custom" }.to_string(),
            |label| label.id.to_string(),
        ),
        "modelRelease" => l.model_release.id().to_string(),
        "propertyRelease" => l.property_release.id().to_string(),
        "dataMining" => l.data_mining.id().to_string(),
        "sourceType" => l.source_type.id().to_string(),
        "dateCertainty" => l.date_certainty.id().to_string(),
        _ => String::new(),
    }
}

const TEXT_KEYS: [&str; 12] = [
    "creditLine",
    "licensorName",
    "licensorEmail",
    "licensorUrl",
    "objectName",
    "dateEarliest",
    "dateLatest",
    "measurements",
    "originalLocation",
    "condition",
    "source",
    "accessDate",
];
const CHOICE_KEYS: [&str; 6] = ["rightsLabel", "modelRelease", "propertyRelease", "dataMining", "sourceType", "dateCertainty"];

/// The section's fields (`photo.setMeta` keys, and `accession`) where one of the photos `ids` differs from `shown`.
pub(crate) fn mixed(catalog: &lightcraft_catalog::Catalog, ids: &[PhotoId], shown: &lightcraft_catalog::Meta) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for m in ids.iter().filter_map(|&id| catalog.photo(id)).map(|p| &p.meta) {
        for key in TEXT_KEYS {
            if !out.contains(&key) && text(&m.licensing, key) != text(&shown.licensing, key) {
                out.push(key);
            }
        }
        for key in CHOICE_KEYS {
            if !out.contains(&key) && choice(m, key) != choice(shown, key) {
                out.push(key);
            }
        }
        if !out.contains(&"accession") && m.licensing.accession != shown.licensing.accession {
            out.push("accession");
        }
    }
    out
}

/// The picker entries `(id, label)` of a choice key.
fn entries(key: &str) -> Vec<(&'static str, &'static str)> {
    match key {
        "rightsLabel" => lightcraft_meta::RIGHTS_LABELS.iter().map(|l| (l.id, l.label)).collect(),
        "modelRelease" => ModelRelease::ALL.iter().map(|v| (v.id(), v.label())).collect(),
        "propertyRelease" => PropertyRelease::ALL.iter().map(|v| (v.id(), v.label())).collect(),
        "dataMining" => DataMining::ALL.iter().map(|v| (v.id(), v.label())).collect(),
        "sourceType" => SourceType::ALL.iter().map(|v| (v.id(), v.label())).collect(),
        "dateCertainty" => DateCertainty::ALL.iter().map(|v| (v.id(), v.label())).collect(),
        _ => Vec::new(),
    }
}

/// A picker for a choice key: its choice goes to the photos `targets` (`photo.setMeta` `key`). `mixed`: the selected
/// photos differ, and any choice made is given to all of them.
fn pick(app: &mut LightcraftApp, ui: &mut egui::Ui, label: &'static str, key: &'static str, current: &str, mixed: bool, targets: &[PhotoId]) {
    use craft::behavior::Mixed;
    use craft::i18n::{Word, WordRows};
    use craft::ui::contract::{Bind, Entry, Props as _, Show as _};
    use craft::ui::pickers::Select;
    use craft::ui::runtime::env::{WordsOverride, with_env};

    let t = Tokens::get(ui.ctx());
    let tokens = Env::of(ui).tokens.clone();
    let label = crate::i18n::tr(label);
    ui.label(egui::RichText::new(label).color(t.text_label));
    let measuring = ui.is_sizing_pass() || craft::ui::runtime::measure::active(ui.ctx());
    let editable = ui.is_enabled() && !targets.is_empty() && !measuring;
    let mut options = entries(key);
    // a copyright URL that is no label of the list is shown, not lost
    if key == "rightsLabel" && current == "custom" {
        options.insert(0, ("custom", "Other link"));
    }
    let list: Vec<_> = options.iter().map(|(id, name)| Entry::new(*id, crate::i18n::tr(name))).collect();
    let value = if mixed { Mixed::Mixed } else { Mixed::Same(options.iter().map(|(id, _)| *id).find(|id| *id == current).unwrap_or("")) };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(1.0), tokens.size.control.md), egui::Sense::hover());
    if measuring {
        ui.add_space(tokens.space.gap.section);
        return;
    }
    let words = WordRows::new().row(Word::keyed("select.mixed", MIXED), crate::i18n::tr(MIXED));
    let shown = with_env(
        ui,
        |scope| scope.words = Some(WordsOverride::Overlay(words)),
        |ui| Select::new(label, Bind::given(value), &list).id_salt(("info-licensing", key)).enabled(editable).show_at(ui, rect),
    );
    crate::widgets::register_response(format!("field:{key}"), shown.response.rect, &shown.response);
    if let Some(id) = shown.events.committed().copied().filter(|id| mixed || *id != current)
        && editable
        && id != "custom"
    {
        let ids: Vec<u64> = targets.iter().map(|id| id.0).collect();
        if let Err(e) = app.run("photo.setMeta", json!({"ids": ids, key: id})) {
            app.toast_error(ui.ctx(), e);
        }
    }
    ui.add_space(tokens.space.gap.section);
}

/// A small heading between the section's groups.
fn group(ui: &mut egui::Ui, title: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(4.0);
    ui.label(egui::RichText::new(crate::i18n::tr(title)).strong().color(t.text));
}

/// The Ready to license line for the photos `ids`: what they still lack, counted by photo.
fn ready_line(catalog: &lightcraft_catalog::Catalog, ids: &[PhotoId]) -> (bool, String) {
    let mut counts = [0usize; 4];
    let mut photos = 0usize;
    for m in ids.iter().filter_map(|&id| catalog.photo(id)).map(|p| &p.meta) {
        photos += 1;
        for g in gaps(m) {
            if let Some(i) = Gap::ALL.iter().position(|a| *a == g) {
                counts[i] += 1;
            }
        }
    }
    let missing: Vec<String> = Gap::ALL
        .iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(g, n)| if photos > 1 { format!("{} ({n})", crate::i18n::tr(g.label())) } else { crate::i18n::tr(g.label()).to_string() })
        .collect();
    if missing.is_empty() {
        (true, crate::i18n::tr("Ready to license").to_string())
    } else {
        (false, format!("{}: {}", crate::i18n::tr("Not ready to license, missing"), missing.join(", ")))
    }
}

/// The toggle, and with it on the fields. `shown` is the metadata the panel shows, `mixed` the keys where the selected
/// photos differ ([`mixed`]), `targets` the photos an edit goes to.
pub(super) fn section(app: &mut LightcraftApp, ui: &mut egui::Ui, shown: &lightcraft_catalog::Meta, mixed: &[&str], targets: &[PhotoId]) {
    let t = Tokens::get(ui.ctx());
    let on = app.ui.settings.licensing_panel;
    ui.add_space(6.0);
    divider(ui);
    ui.add_space(6.0);
    let hover = crate::i18n::tr("Rights, licensing and archive fields. Off hides them; what they hold is kept.");
    if text_button(ui, "licensingToggle", crate::i18n::tr(if on { "Hide Licensing and archive" } else { "Licensing and archive" }), on)
        .on_hover_text(hover)
        .clicked()
    {
        let _ = app.run("view.licensingPanel", json!({"on": !on}));
    }
    if !on {
        return;
    }
    ui.add_space(6.0);
    let l = &shown.licensing;

    group(ui, "Rights");
    pick(app, ui, "Rights Label", "rightsLabel", &choice(shown, "rightsLabel"), mixed.contains(&"rightsLabel"), targets);
    let credit = lightcraft_meta::credit_line(l, &shown.creator);
    meta_field(app, ui, "Credit Line", "creditLine", &credit, 1, mixed.contains(&"creditLine"), targets);

    group(ui, "Licensing");
    for (label, key) in [("Licensor", "licensorName"), ("Licensor Email", "licensorEmail"), ("Licensor Web Address", "licensorUrl")] {
        meta_field(app, ui, label, key, text(l, key), 1, mixed.contains(&key), targets);
    }
    pick(app, ui, "Model Release", "modelRelease", &choice(shown, "modelRelease"), mixed.contains(&"modelRelease"), targets);
    pick(app, ui, "Property Release", "propertyRelease", &choice(shown, "propertyRelease"), mixed.contains(&"propertyRelease"), targets);
    pick(app, ui, "Data Mining", "dataMining", &choice(shown, "dataMining"), mixed.contains(&"dataMining"), targets);

    group(ui, "Source");
    pick(app, ui, "Digital Source Type", "sourceType", &choice(shown, "sourceType"), mixed.contains(&"sourceType"), targets);

    group(ui, "Archive");
    ui.label(egui::RichText::new(crate::i18n::tr("Accession Number")).color(t.text_label));
    ui.horizontal_wrapped(|ui| {
        let number = if mixed.contains(&"accession") {
            crate::i18n::tr(MIXED).to_string()
        } else if l.accession.is_empty() {
            "—".to_string()
        } else {
            l.accession.clone()
        };
        ui.add(egui::Label::new(egui::RichText::new(number).color(t.text)).selectable(true));
        if text_button(ui, "assignAccession", crate::i18n::tr("Assign"), false)
            .on_hover_text(crate::i18n::tr("Give each selected photo without one the next year.group.item number. A number set never changes."))
            .clicked()
        {
            let ids: Vec<u64> = targets.iter().map(|id| id.0).collect();
            if let Err(e) = app.run("licensing.assignAccession", json!({"ids": ids})) {
                app.toast_error(ui.ctx(), e);
            }
        }
    });
    ui.add_space(Env::of(ui).tokens.space.gap.section);
    pick(app, ui, "Date Certainty", "dateCertainty", &choice(shown, "dateCertainty"), mixed.contains(&"dateCertainty"), targets);
    for (key, label) in ARCHIVE_TEXT {
        meta_field(app, ui, label, key, text(l, key), 1, mixed.contains(&key), targets);
    }
    meta_field(app, ui, "Source", "source", text(l, "source"), 1, mixed.contains(&"source"), targets);
    meta_field(app, ui, "Source Access Date", "accessDate", text(l, "accessDate"), 1, mixed.contains(&"accessDate"), targets);

    group(ui, "Presets");
    ui.horizontal_wrapped(|ui| {
        let names: Vec<String> = app.session.all_metadata_presets().into_iter().map(|p| p.name).collect();
        for name in names {
            if text_button(ui, &format!("licensingPreset-{name}"), &name, false)
                .on_hover_text(crate::i18n::tr("Apply this metadata preset to the selected photos"))
                .clicked()
                && let Err(e) = app.run("metadata.applyPreset", json!({"name": name, "ids": targets.iter().map(|id| id.0).collect::<Vec<_>>()}))
            {
                app.toast_error(ui.ctx(), e);
            }
        }
    });

    ui.add_space(6.0);
    let (ready, line) = ready_line(&app.session.catalog, targets);
    ui.label(egui::RichText::new(line).color(if ready { t.text_dim } else { t.accent }));
}
