//! Suggest Tags: the dialog that offers keywords from what is in the photos, from the user's own keyword list only,
//! and that adds the ones approved. Nothing is applied by itself and nothing is downloaded before the user agrees.
//!
//! The dialog has three states, picked from the engine's `visualTags.status` on every frame:
//!
//! * not ready (off, or the model is not here): what it does, its size and licence, and "Turn On & Download";
//! * downloading: its progress;
//! * ready: the sensitivity, "Suggest for the selected photos", "Read the whole library" (a background run that the
//!   activity stack shows, which can stop), and the list of suggestions with a box on each tag to approve in bulk.
//!
//! Reading a photo takes about a fifth of a second on a CPU, so the pictures are read on a worker thread under a row in
//! the activity stack (as Find Similar does); the dialog shows the suggestions when it ends.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::RichText;
use lightcraft_catalog::PhotoId;
use lightcraft_engine::visual_tags::{Suggested, score::Sensitivity};
use serde_json::{Value, json};

use crate::LightcraftApp;
use crate::i18n::tr;
use crate::panels::settings::{check, choices, heading, hint};
use crate::state::Dialog;
use crate::theme::Tokens;
use crate::widgets::text_button;

/// The activity stack's label for a run on the selected photos (already an English key).
pub const LABEL: &str = "Suggest Tags";

/// The run's kind in the activity stack.
const KIND: &str = "tags.suggest";

/// The most rows drawn at once: a list of thousands would be slow to draw and nobody reads it. Photos beyond are kept and
/// shown after the first ones are approved or turned down.
const SHOWN: usize = 200;

/// One suggested keyword and whether it is ticked.
#[derive(Clone, Debug)]
struct Tag {
    keyword: String,
    score: f32,
    on: bool,
}

/// A photo and what is suggested for it.
#[derive(Clone, Debug)]
struct Row {
    id: PhotoId,
    name: String,
    tags: Vec<Tag>,
}

impl crate::Caches {
    /// How many photos the dialog lists (tests).
    #[cfg(test)]
    pub(crate) fn suggest_tags_len(&self) -> usize {
        self.suggest_tags.rows.len()
    }
}

/// What the dialog keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// "I understand it downloads …": the box that the first download waits for.
    accepted: bool,
    rows: Vec<Row>,
    /// Photos of the last run that could not be read.
    unread: usize,
    /// Why the last run did not give a list, or what it found.
    note: Option<String>,
    /// The keywords typed for the selected photos, not yet added.
    own: String,
}

/// What the engine says now.
struct State {
    enabled: bool,
    installed: bool,
    downloading: bool,
    download_error: Option<String>,
    done: u64,
    total: u64,
    scanning: bool,
    scan_done: u64,
    scan_total: u64,
    sensitivity: Sensitivity,
}

impl State {
    fn of(status: &Value) -> Self {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        State {
            enabled: status["enabled"].as_bool().unwrap_or(false),
            installed: status["installed"].as_bool().unwrap_or(false),
            downloading: status["download"]["running"].as_bool().unwrap_or(false),
            download_error: status["download"]["error"].as_str().map(str::to_owned),
            done: n(&status["download"]["done"]),
            total: n(&status["download"]["total"]),
            scanning: status["scan"]["running"].as_bool().unwrap_or(false),
            scan_done: n(&status["scan"]["done"]),
            scan_total: n(&status["scan"]["total"]),
            sensitivity: status["sensitivity"].as_str().and_then(Sensitivity::parse).unwrap_or(Sensitivity::Balanced),
        }
    }

    fn ready(&self) -> bool {
        self.enabled && self.installed
    }
}

fn state(app: &mut LightcraftApp) -> State {
    State::of(&app.session.tags_status())
}

/// `photo.suggestTags`: open the dialog (from the menu or the Keywording box). When it is ready and photos are selected,
/// the first run starts at once.
pub fn open(app: &mut LightcraftApp) -> Result<Value, String> {
    app.ui.dialog = Some(Dialog::SuggestTags);
    if state(app).ready() && !app.session.selected().is_empty() && app.caches.suggest_tags.rows.is_empty() {
        // (a run that can't start says why in the dialog)
        if let Err(why) = start(app) {
            app.caches.suggest_tags.note = Some(why);
        }
    }
    Ok(json!({"open": true}))
}

/// Read the selected photos on a worker thread, then list what to suggest for them.
fn start(app: &mut LightcraftApp) -> Result<(), String> {
    if app.tasks.is_running(LABEL) {
        return Err(tr("Suggest Tags is already running").to_owned());
    }
    let ids = app.session.selected();
    if ids.is_empty() {
        return Err(tr("Select some photos first").to_owned());
    }
    let work = app.session.tags_plan(&ids).map_err(|e| e.to_string())?;
    let total = work.len() as u64;
    let library = app.session.library_generation();
    let cancel = Arc::new(AtomicBool::new(false));
    let stopped = cancel.clone();
    let flag = cancel.clone();
    let job = move |task: lightcraft_engine::activity::TaskHandle| {
        task.progress(0, total);
        lightcraft_engine::guard::catch(LABEL, || work.measure(&flag, &|done| task.progress(done as u64, total)))
    };
    let done = move |app: &mut LightcraftApp, _: &egui::Context, found: Result<_, String>| {
        if app.session.library_generation() != library {
            return;
        }
        let outcome = match found {
            Ok(found) => app.session.tags_keep(found).map_or_else(|| list(app, &ids), Err),
            Err(e) => Err(e),
        };
        let ui = &mut app.caches.suggest_tags;
        match outcome {
            Ok(()) if stopped.load(Ordering::Relaxed) => ui.note = Some(tr("Stopped. What was read is kept.").to_owned()),
            Ok(()) => {}
            Err(why) => ui.note = Some(why),
        }
    };
    app.caches.suggest_tags.note = None;
    crate::tasks::spawn_tracked(app, LABEL, KIND, cancel, job, done)
}

/// The list to show for `ids` from what is known now.
fn list(app: &mut LightcraftApp, ids: &[PhotoId]) -> Result<(), String> {
    let found = app.session.tags_suggest(ids, None).map_err(|e| e.to_string())?;
    let rows = rows_of(app, &found);
    let ui = &mut app.caches.suggest_tags;
    ui.unread = found.unread.len();
    ui.note = rows.is_empty().then(|| tr("Nothing to suggest for these photos").to_owned());
    ui.rows = rows;
    Ok(())
}

fn rows_of(app: &LightcraftApp, found: &Suggested) -> Vec<Row> {
    found
        .photos
        .iter()
        .map(|(id, tags)| Row {
            id: *id,
            name: app.session.catalog.photo(*id).map(|p| p.file_name.clone()).unwrap_or_default(),
            tags: tags.iter().map(|t| Tag { keyword: t.keyword.clone(), score: t.score, on: true }).collect(),
        })
        .collect()
}

/// The dialog's body.
pub fn body(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens) {
    let st = state(app);
    if !st.ready() {
        return setup_body(app, ui, t, &st);
    }
    ready_body(app, ui, t, &st);
}

fn wrapped(ui: &mut egui::Ui, text: String, colour: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

/// Before the model is here: what this does and what it costs, and the box that agrees to the download.
fn setup_body(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, st: &State) {
    wrapped(
        ui,
        tr("Suggest Tags looks at your photos and offers keywords from your own keyword list. It runs on this computer: no photo or keyword leaves it. It never names people and never adds a keyword by itself: you approve each batch.").to_owned(),
        t.text_label,
    );
    ui.add_space(6.0);
    if st.downloading {
        let percent = if st.total > 0 { (st.done as f64 / st.total as f64 * 100.0).round() } else { 0.0 };
        wrapped(ui, format!("{} {percent:.0}%", tr("Downloading the model…")), t.text);
        return;
    }
    if let Some(e) = &st.download_error {
        wrapped(ui, format!("{} {e}", tr("The download did not finish:")), t.caution);
    }
    wrapped(
        ui,
        format!(
            "{} {:.0} MB · {}",
            tr("It needs a model of about"),
            lightcraft_engine::visual_tags::APPROX_BYTES as f64 / 1e6,
            lightcraft_engine::visual_tags::LICENSE
        ),
        t.text,
    );
    ui.add_space(4.0);
    let mut accepted = app.caches.suggest_tags.accepted;
    check(ui, "suggestTags.accept", &mut accepted, "Download the model and turn Suggest Tags on");
    app.caches.suggest_tags.accepted = accepted;
    hint(ui, t, "It stays off until you do. You can turn it off again in this dialog.");
}

/// With the model: run, read the library, and approve.
fn ready_body(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, st: &State) {
    controls(app, ui, t, st);
    ui.add_space(6.0);
    own_tags(app, ui, t);
    ui.add_space(6.0);
    let running = app.tasks.is_running(LABEL);
    if running {
        wrapped(ui, tr("Reading the photos…").to_owned(), t.text_dim);
    } else if let Some(note) = &app.caches.suggest_tags.note {
        wrapped(ui, note.clone(), t.text_dim);
    }
    if app.caches.suggest_tags.unread > 0 {
        let n = app.caches.suggest_tags.unread;
        wrapped(ui, format!("{n} {}", tr("photos could not be read")), t.caution);
    }
    rows(app, ui, t);
}

/// A field for the user's own keywords, beside the suggestions: typed names (commas between) are added to the selected
/// photos by `photo.setMeta`, as one undo step, the way the Keywording box adds them.
fn own_tags(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens) {
    heading(ui, t, "Your own tags");
    let mut text = std::mem::take(&mut app.caches.suggest_tags.own);
    let n = app.session.selected().len();
    let mut go = false;
    ui.horizontal(|ui| {
        let field = crate::text_field::TextField::singleline("suggestTags.own", &mut text)
            .hint(tr("Type keywords, separated by commas"))
            .label(tr("Your own tags"))
            .width(ui.available_width() - 70.0)
            .show(ui);
        go = field.ending == Some(crate::text_field::Ending::Return);
        go |= text_button(ui, "suggestTags.addOwn", "Add", false).clicked();
    });
    if go && n > 0 {
        let names: Vec<String> = text.split(',').map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()).collect();
        if !names.is_empty() {
            match app.run("photo.setMeta", json!({"addKeywords": names})) {
                Ok(_) => text.clear(),
                Err(why) => app.caches.suggest_tags.note = Some(why),
            }
        }
    }
    app.caches.suggest_tags.own = text;
}

/// Sensitivity, the two runs and the library backlog.
fn controls(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens, st: &State) {
    heading(ui, t, "How many tags");
    let mut level = st.sensitivity;
    let options = [(Sensitivity::Fewer, "Fewer"), (Sensitivity::Balanced, "Balanced"), (Sensitivity::More, "More")];
    ui.horizontal(|ui| {
        if choices(ui, "suggestTags.sensitivity", &options, &mut level) {
            // (the list is made again from what is known: nothing is read twice)
            let _ = app.run("visualTags.settings", json!({"sensitivity": level.id()}));
            app.caches.suggest_tags.rows.clear();
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let n = app.session.selected().len();
        let idle = !app.tasks.is_running(LABEL);
        let label = if n == 1 { tr("Suggest for the selected photo").to_owned() } else { format!("{} ({n})", tr("Suggest for the selected photos")) };
        if ui.add_enabled_ui(idle && n > 0, |ui| text_button(ui, "suggestTags.run", &label, false)).inner.clicked()
            && let Err(why) = start(app)
        {
            app.caches.suggest_tags.note = Some(why);
        }
        backlog_button(app, ui, st);
    });
    if st.scanning {
        wrapped(ui, format!("{} {} / {}", tr("Reading the library:"), st.scan_done, st.scan_total), t.text_dim);
    } else {
        hint(ui, t, "The whole library is read in the background, a few photos at a time, and can be stopped.");
    }
}

fn backlog_button(app: &mut LightcraftApp, ui: &mut egui::Ui, st: &State) {
    let (label, on) = if st.scanning { ("Stop reading the library", false) } else { ("Read the whole library", true) };
    if text_button(ui, "suggestTags.scan", label, st.scanning).clicked()
        && let Err(why) = app.run("visualTags.scan", json!({"on": on}))
    {
        app.caches.suggest_tags.note = Some(why);
    }
}

/// The suggestions: a box on each tag, the whole list's buttons, and the first [`SHOWN`] photos.
fn rows(app: &mut LightcraftApp, ui: &mut egui::Ui, t: &Tokens) {
    let ticked = ticked(&app.caches.suggest_tags.rows);
    let all = app.caches.suggest_tags.rows.iter().map(|r| r.tags.len()).sum::<usize>();
    if all == 0 {
        return;
    }
    heading(ui, t, "Suggestions");
    ui.horizontal_wrapped(|ui| {
        wrapped(ui, format!("{ticked} / {all} {}", tr("tags ticked")), t.text_dim);
        for (id, label, on) in [("suggestTags.all", "Tick all", true), ("suggestTags.none", "Tick none", false)] {
            if text_button(ui, id, label, false).clicked() {
                app.caches.suggest_tags.rows.iter_mut().flat_map(|r| &mut r.tags).for_each(|tag| tag.on = on);
            }
        }
        if text_button(ui, "suggestTags.turnDown", "Turn down unticked", false)
            .on_hover_text(tr("They are not offered for these photos again"))
            .clicked()
        {
            turn_down(app);
        }
    });
    egui::ScrollArea::vertical().max_height(260.0).id_salt("suggestTags.list").show(ui, |ui| {
        for (i, row) in app.caches.suggest_tags.rows.iter_mut().take(SHOWN).enumerate() {
            row_ui(ui, t, i, row);
        }
    });
}

fn row_ui(ui: &mut egui::Ui, t: &Tokens, i: usize, row: &mut Row) {
    ui.label(RichText::new(&row.name).font(t.semibold(12.5)).color(t.text));
    ui.horizontal_wrapped(|ui| {
        for (j, tag) in row.tags.iter_mut().enumerate() {
            let label = format!("{} · {:.2}", tag.keyword, tag.score);
            check(ui, &format!("suggestTags.tag-{i}-{j}"), &mut tag.on, &label);
        }
    });
}

fn ticked(rows: &[Row]) -> usize {
    rows.iter().flat_map(|r| &r.tags).filter(|t| t.on).count()
}

/// The ticked or unticked tags as the commands take them: `[{id, keywords}]`.
fn items(rows: &[Row], on: bool) -> Vec<Value> {
    rows.iter()
        .filter_map(|r| {
            let keywords: Vec<&str> = r.tags.iter().filter(|t| t.on == on).map(|t| t.keyword.as_str()).collect();
            (!keywords.is_empty()).then(|| json!({"id": r.id.0, "keywords": keywords}))
        })
        .collect()
}

/// Don't offer the unticked tags again for their photos; the ticked ones stay listed.
fn turn_down(app: &mut LightcraftApp) {
    let down = items(&app.caches.suggest_tags.rows, false);
    if down.is_empty() {
        return;
    }
    if let Err(why) = app.run("visualTags.dismiss", json!({"items": down})) {
        app.caches.suggest_tags.note = Some(why);
        return;
    }
    let ui = &mut app.caches.suggest_tags;
    ui.rows.iter_mut().for_each(|r| r.tags.retain(|t| t.on));
    ui.rows.retain(|r| !r.tags.is_empty());
}

fn ready(app: &LightcraftApp) -> bool {
    let vt = &app.session.visual_tags;
    vt.enabled() && vt.installed()
}

fn downloading(app: &LightcraftApp) -> bool {
    app.session.visual_tags.download_status()["running"].as_bool().unwrap_or(false)
}

/// The confirm button's words: "Turn On & Download" before the model is here, "Add 12 Tags" with ticked tags, none otherwise.
pub fn ok_label(app: &LightcraftApp) -> String {
    if !ready(app) {
        return if downloading(app) { String::new() } else { tr("Turn On & Download").to_owned() };
    }
    let n = ticked(&app.caches.suggest_tags.rows);
    if n == 0 { String::new() } else { crate::i18n::tr_format!("Add {n} Tag{}", crate::i18n::plural_s(n), n = n) }
}

/// Whether the confirm button works: the box ticked before the download, a ticked tag after.
pub fn can_confirm(app: &LightcraftApp) -> bool {
    if !ready(app) {
        return app.caches.suggest_tags.accepted && !downloading(app);
    }
    ticked(&app.caches.suggest_tags.rows) > 0
}

/// Whether the dialog stays open after its confirm worked: until the model is here, and while suggestions are left.
pub fn keeps_open(app: &LightcraftApp) -> bool {
    !ready(app) || !app.caches.suggest_tags.rows.is_empty() || app.tasks.is_running(LABEL)
}

/// The confirm button: turn it on and download the model (after the box), or add the ticked tags.
pub fn confirm(app: &mut LightcraftApp) -> Result<Value, String> {
    let st = state(app);
    if st.ready() {
        return add_ticked(app);
    }
    if !app.caches.suggest_tags.accepted {
        return Err(tr("Tick the box first: nothing is downloaded until you agree").to_owned());
    }
    app.run("visualTags.enable", json!({"on": true}))?;
    app.run("visualTags.model.download", json!({"acknowledged": true}))
}

/// Add the ticked tags as one step (Undo takes them back), and take their photos' rows out of the list.
fn add_ticked(app: &mut LightcraftApp) -> Result<Value, String> {
    let add = items(&app.caches.suggest_tags.rows, true);
    let answer = app.run("visualTags.apply", json!({"items": add}))?;
    let ui = &mut app.caches.suggest_tags;
    ui.rows.iter_mut().for_each(|r| r.tags.retain(|t| !t.on));
    ui.rows.retain(|r| !r.tags.is_empty());
    Ok(answer)
}

/// The dialog was closed: forget the list (the next run makes it again from what is known), and the box.
pub fn closed(app: &mut LightcraftApp) {
    app.caches.suggest_tags = Ui::default();
}

/// Once per frame: go on with the library run (its chunks are read on worker threads and kept here), and keep the window
/// awake while it runs.
pub fn tick(app: &mut LightcraftApp, ctx: &egui::Context) {
    if !matches!(app.ui.dialog, Some(Dialog::SuggestTags)) && !app.tasks.is_running(LABEL) {
        closed(app);
    }
    if app.session.tags_tick() || app.session.visual_tags.scanning() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}
