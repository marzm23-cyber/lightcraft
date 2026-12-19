//! Tag suggestions from what is in a photo (milestone L4, "Suggest tags").
//!
//! A small CLIP model runs on the user's own computer and scores each photo against the words of their own keyword list
//! ([`vocab`]): it can say "bridge" or "night", never a word the user doesn't use, and never a person. Nothing leaves the
//! machine, and **nothing is written to a photo until the user approves it** ([`Session::tags_apply`]).
//!
//! - **Off by default.** [`Settings::enabled`] is false until the user turns it on; with it off, or without the model
//!   files, no code here loads the model.
//! - **The model is downloaded only after the user says yes** (`visualTags.model.download {acknowledged: true}`), from
//!   `lightcraft_segment::tags::files`; or the files are put in the model folder by hand.
//! - **A photo is read once.** Its picture vector is kept beside the library ([`store`]), so a change to the keyword
//!   list or the sensitivity re-scores instantly, and a backlog run over a whole library can stop and go on later.
//! - **The window never waits.** Reading pictures and running the model is [`Work::measure`], on any thread; the backlog
//!   run ([`Session::tags_scan_start`], advanced by [`Session::tags_tick`]) keeps one row in the activity stack.
//!
//! Commands: `visualTags.*` (`cmd/visual_tags.rs`).

pub mod model;
pub mod score;
pub mod store;
pub mod vocab;
pub mod work;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use lightcraft_catalog::{Op, PhotoId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use self::model::{ModelSlot, TagModel};
pub use self::score::Sensitivity;
pub use self::vocab::Suggestion;
pub use self::work::{Found, Work};
use crate::activity::{Cancel, TaskGuard};
use crate::media::content_key;
use crate::{EngineError, Result, Session};

/// The activity row's kind.
pub const KIND: &str = "tags";

/// Photos read per step of the backlog run.
const CHUNK: usize = 16;

/// The user's choices, kept in [`VisualTags::settings_file`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Suggest tags at all (off until the user turns it on).
    pub enabled: bool,
    /// `fewer`, `balanced` or `more`.
    pub sensitivity: Option<String>,
    /// Keywords never suggested (and what is under them).
    pub skip: Vec<String>,
}

impl Settings {
    pub fn sensitivity(&self) -> Sensitivity {
        self.sensitivity.as_deref().and_then(Sensitivity::parse).unwrap_or_default()
    }
}

/// How the last backlog run ended.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub read: usize,
    pub failed: usize,
    pub stopped: bool,
    pub error: Option<String>,
}

/// A backlog run in progress.
struct Scan {
    guard: TaskGuard,
    cancel: Arc<AtomicBool>,
    todo: VecDeque<PhotoId>,
    total: usize,
    done: usize,
    failed: usize,
    inflight: Option<Receiver<Found>>,
    library: u64,
}

/// Everything the session knows about tag suggestions.
pub struct VisualTags {
    /// The model's folder (`None`: no model).
    pub dir: Option<PathBuf>,
    /// The user's own list of download mirrors, if any.
    pub mirrors_file: Option<PathBuf>,
    /// Where [`Settings`] are kept (`None`: only for this session).
    pub settings_file: Option<PathBuf>,
    settings: Settings,
    slot: Arc<ModelSlot>,
    #[cfg(feature = "sam")]
    download: crate::segment::download::Downloader,
    /// The picture vectors, for the library `bound` names.
    store: store::Store,
    dismissed: store::Dismissed,
    bound: Option<u64>,
    /// Vectors of words, by [`vocab::word_key`], for the model in `slot`.
    words: HashMap<String, Vec<f32>>,
    /// Content keys that couldn't be read, not tried again until the session ends.
    failed: HashSet<String>,
    scan: Option<Scan>,
    last_scan: Option<ScanReport>,
    last_error: Option<String>,
}

impl Default for VisualTags {
    fn default() -> Self {
        VisualTags {
            dir: None,
            mirrors_file: None,
            settings_file: None,
            settings: Settings::default(),
            slot: Arc::new(ModelSlot::in_dir(None)),
            #[cfg(feature = "sam")]
            download: Default::default(),
            store: store::Store::default(),
            dismissed: store::Dismissed::default(),
            bound: None,
            words: HashMap::new(),
            failed: HashSet::new(),
            scan: None,
            last_scan: None,
            last_error: None,
        }
    }
}

impl VisualTags {
    /// Whether this build has the model code at all.
    pub const AVAILABLE: bool = cfg!(feature = "sam");

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    /// Whether the model's files are in place.
    pub fn installed(&self) -> bool {
        self.slot.installed()
    }

    /// Use the model files in `dir`.
    pub fn set_dir(&mut self, dir: Option<PathBuf>) {
        self.dir = dir.clone();
        self.slot = Arc::new(ModelSlot::in_dir(dir));
        self.words.clear();
        self.failed.clear();
    }

    /// Use a model that is already here (tests).
    pub fn use_model(&mut self, model: Arc<dyn TagModel>) {
        self.slot = Arc::new(ModelSlot::with(model));
        self.words.clear();
        self.failed.clear();
    }

    /// Read [`Settings`] from [`VisualTags::settings_file`] (missing or damaged: the defaults, which are off).
    pub fn load_settings(&mut self) {
        let read = self.settings_file.as_deref().and_then(|f| crate::denoise::read_capped(f, 64 << 10));
        self.settings = read.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    }

    fn save_settings(&self) -> Result<()> {
        let Some(f) = &self.settings_file else { return Ok(()) };
        if let Some(parent) = f.parent() {
            std::fs::create_dir_all(parent).map_err(|e| EngineError::Other(format!("could not create {}: {e}", parent.display())))?;
        }
        let bytes = serde_json::to_vec_pretty(&self.settings).map_err(|e| EngineError::Other(e.to_string()))?;
        crate::denoise::write_atomic(f, &bytes).map_err(EngineError::Other)
    }

    /// Change the settings and keep them.
    pub fn update_settings(&mut self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        change(&mut self.settings);
        self.save_settings()
    }

    /// How the last backlog run ended.
    pub fn last_scan(&self) -> Option<&ScanReport> {
        self.last_scan.as_ref()
    }

    /// Whether a backlog run is going.
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Where the model is downloaded from, in order.
    pub fn mirrors(&self) -> Vec<String> {
        #[cfg(feature = "sam")]
        {
            let env = std::env::var(lightcraft_segment::tags::files::MIRRORS_ENV).ok();
            lightcraft_segment::tags::files::mirrors(env.as_deref(), self.mirrors_file.as_deref())
        }
        #[cfg(not(feature = "sam"))]
        Vec::new()
    }

    /// Start downloading the model in the background. `Ok(false)` when it is here or coming already.
    pub fn start_download(&self, activity: &crate::activity::Activity) -> Result<bool> {
        let other = |why: &str| EngineError::Other(why.into());
        if !Self::AVAILABLE {
            return Err(other("tag suggestions are not available in this build"));
        }
        let dir = self.dir.clone().ok_or_else(|| other("no folder is set for the tag model"))?;
        if self.installed() {
            return Ok(false);
        }
        #[cfg(feature = "sam")]
        {
            use lightcraft_segment::tags::files;
            let mirrors = self.mirrors();
            if mirrors.is_empty() {
                return Err(other("no download location is configured for the tag model"));
            }
            self.download.start(files::FILES, mirrors, dir, files::options(), activity, "Tag model").map_err(EngineError::Other)
        }
        #[cfg(not(feature = "sam"))]
        {
            let _ = (dir, activity);
            Ok(false)
        }
    }

    /// Stop a running download (what has arrived stays, to resume). False when none runs.
    pub fn cancel_download(&self) -> bool {
        #[cfg(feature = "sam")]
        return self.download.cancel();
        #[cfg(not(feature = "sam"))]
        false
    }

    /// The download's state.
    pub fn download_status(&self) -> Value {
        #[cfg(feature = "sam")]
        return serde_json::to_value(self.download.status()).unwrap_or_default();
        #[cfg(not(feature = "sam"))]
        json!({"running": false})
    }
}

/// The photos' suggestions, and what is still to be read.
#[derive(Debug, Default)]
pub struct Suggested {
    /// Photos with at least one suggestion, in the order asked.
    pub photos: Vec<(PhotoId, Vec<Suggestion>)>,
    /// Photos with no picture vector yet (nothing can be said until they are read).
    pub unread: Vec<PhotoId>,
    /// Whether some words have no vector yet (the plan will embed them).
    pub words_missing: bool,
}

impl Session {
    /// Make the stores beside the library the ones for the library that is open now.
    fn tags_bind(&mut self) {
        let generation = self.library_generation();
        if self.visual_tags.bound == Some(generation) {
            return;
        }
        let dir = self.library.as_ref().filter(|l| l.on_disk).map(|l| l.dir.clone());
        let vt = &mut self.visual_tags;
        // (a run for the library before this one has nothing left to find: its photos are gone)
        vt.scan = None;
        vt.failed.clear();
        let id = vt.slot.id();
        let _ = vt.store.save();
        let _ = vt.dismissed.save();
        vt.store = store::Store::open(dir.as_ref().map(|d| d.join(store::FILE)), &id);
        vt.dismissed = store::Dismissed::open(dir.map(|d| d.join(store::DISMISSED_FILE)));
        vt.bound = Some(generation);
    }

    /// Whether suggestions can be made now, or why not.
    fn tags_ready(&self) -> Result<()> {
        let other = |why: &str| EngineError::Other(why.into());
        if !self.visual_tags.settings.enabled {
            return Err(other("Suggest tags is off: turn it on first (`visualTags.enable`)"));
        }
        if !self.visual_tags.slot.installed() {
            return Err(other("the tag model is not installed: download it first (`visualTags.model.download`)"));
        }
        Ok(())
    }

    /// The work for `ids`: the photos with no vector yet, and the words of the keyword list that have none. No
    /// file-system calls beyond the render jobs' own, and nothing runs until [`Work::measure`].
    pub fn tags_plan(&mut self, ids: &[PhotoId]) -> Result<Work> {
        self.tags_ready()?;
        self.tags_bind();
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for id in ids {
            let Some(photo) = self.catalog.photo(*id) else { continue };
            let key = content_key(photo);
            if photo.is_video() || self.visual_tags.store.contains(&key) || self.visual_tags.failed.contains(&key) || !seen.insert(key.clone()) {
                continue;
            }
            // (the grid's own thumbnail: from its cache when the grid has made it)
            if let Some(job) = self.thumb_job(*id, THUMB_EDGE) {
                jobs.push((key, job));
            }
        }
        let entries = vocab::entries(&self.catalog, &self.visual_tags.settings.skip);
        let words = vocab::missing_words(&entries, &self.visual_tags.words);
        Ok(Work { jobs, words, slot: self.visual_tags.slot.clone() })
    }

    /// Keep what [`Work::measure`] made (also when it was stopped: it holds for the photos it read). Returns why the
    /// work could not go on, if it couldn't.
    pub fn tags_keep(&mut self, found: Found) -> Option<String> {
        self.tags_bind();
        let vt = &mut self.visual_tags;
        if !found.model.is_empty() && found.model != vt.store.tag() {
            // another model's vectors: the store starts over for it
            let path = vt.store.path();
            vt.store = store::Store::open(path, &found.model);
        }
        for (key, v) in &found.images {
            vt.store.insert(key, v);
        }
        vt.failed.extend(found.failed);
        vt.words.extend(found.words);
        if let Err(e) = vt.store.save() {
            log::warn!("could not save the tag vectors: {e}");
        }
        vt.last_error.clone_from(&found.error);
        found.error
    }

    /// What to suggest for `ids` from what is known now: nothing is read or run. Photos not read yet are in
    /// [`Suggested::unread`].
    pub fn tags_suggest(&mut self, ids: &[PhotoId], sensitivity: Option<Sensitivity>) -> Result<Suggested> {
        self.tags_ready()?;
        self.tags_bind();
        let vt = &self.visual_tags;
        let entries = vocab::entries(&self.catalog, &vt.settings.skip);
        let words_missing = !vocab::missing_words(&entries, &vt.words).is_empty();
        let vocabulary = vocab::vocabulary(&entries, &vt.words);
        let params = sensitivity.unwrap_or_else(|| vt.settings.sensitivity()).params();
        let mut out = Suggested { words_missing, ..Default::default() };
        let mut seen = HashSet::new();
        for id in ids {
            let Some(photo) = self.catalog.photo(*id) else { continue };
            if !seen.insert(*id) {
                continue;
            }
            let key = content_key(photo);
            let Some(embedding) = vt.store.get(&key) else {
                out.unread.push(*id);
                continue;
            };
            let turned_down = |keyword: &str| vt.dismissed.contains(&key, keyword);
            let tags = vocab::suggest(&vocabulary, &entries, &embedding, params, &photo.meta.keywords, &turned_down);
            if !tags.is_empty() {
                out.photos.push((*id, tags));
            }
        }
        Ok(out)
    }

    /// [`Session::tags_plan`], [`Work::measure`], [`Session::tags_keep`] and [`Session::tags_suggest`] in one, waiting for
    /// the model (the command line and agents; the app reads pictures on a worker thread instead).
    pub fn tags_suggest_now(&mut self, ids: &[PhotoId], sensitivity: Option<Sensitivity>) -> Result<Suggested> {
        let work = self.tags_plan(ids)?;
        if !work.is_empty() {
            let found = work.measure(&AtomicBool::new(false), &|_| {});
            if let Some(why) = self.tags_keep(found) {
                return Err(EngineError::Other(why));
            }
        }
        self.tags_suggest(ids, sensitivity)
    }

    /// Add the approved keywords to photos, as one step that Undo takes back. Only keywords the library has: a name
    /// that isn't (a typo, a tag deleted since) is left out. Returns how many photos changed.
    pub fn tags_apply(&mut self, items: &[(PhotoId, Vec<String>)]) -> Result<usize> {
        use lightcraft_catalog::keywords::{clean, same};
        let known: Vec<String> =
            self.catalog.keywords().into_iter().map(|(k, _)| k).chain(self.catalog.listed_keywords().map(|l| l.path.clone())).collect();
        let mut ops = Vec::new();
        for (id, keywords) in items {
            let Some(photo) = self.catalog.photo(*id) else { continue };
            let mut meta = photo.meta.clone();
            let mut changed = false;
            for k in keywords {
                let k = clean(k);
                let Some(spelled) = known.iter().find(|x| same(&clean(x), &k)) else { continue };
                if !meta.keywords.iter().any(|x| same(&clean(x), spelled)) {
                    meta.keywords.push(spelled.clone());
                    changed = true;
                }
            }
            if changed {
                ops.push(Op::SetMeta { id: *id, meta: Box::new(meta) });
            }
        }
        let n = ops.len();
        if n > 0 {
            self.commit("Add Suggested Tags", Op::Batch { ops })?;
        }
        Ok(n)
    }

    /// Remember that the user turned these suggestions down: they are not offered for the same photo again.
    pub fn tags_dismiss(&mut self, items: &[(PhotoId, Vec<String>)]) -> usize {
        self.tags_bind();
        let mut n = 0;
        for (id, keywords) in items {
            let Some(photo) = self.catalog.photo(*id) else { continue };
            let key = content_key(photo);
            for k in keywords {
                self.visual_tags.dismissed.insert(&key, k);
                n += 1;
            }
        }
        if let Err(e) = self.visual_tags.dismissed.save() {
            log::warn!("could not save the turned-down tag suggestions: {e}");
        }
        n
    }

    /// Start reading every photo of the library that has no vector yet, a few at a time in the background, under one row
    /// of the activity stack. The selection goes first. Returns how many photos are to be read.
    pub fn tags_scan_start(&mut self) -> Result<usize> {
        self.tags_ready()?;
        self.tags_bind();
        if self.visual_tags.scan.is_some() {
            return Err(EngineError::Other("tag suggestions are already reading the library".into()));
        }
        if cfg!(target_arch = "wasm32") {
            return Err(EngineError::Other("reading the library for tag suggestions is not available on the web".into()));
        }
        let selected = self.selected();
        let first: HashSet<PhotoId> = selected.iter().copied().collect();
        let rest = self.catalog.photos().filter(|p| p.in_library() && !p.is_video() && !first.contains(&p.id)).map(|p| p.id).collect::<Vec<_>>();
        let vt = &self.visual_tags;
        let unread = |id: &PhotoId| {
            self.catalog.photo(*id).is_some_and(|p| {
                let key = content_key(p);
                !vt.store.contains(&key) && !vt.failed.contains(&key)
            })
        };
        let todo: VecDeque<PhotoId> = selected.into_iter().chain(rest).filter(unread).collect();
        let cancel = Arc::new(AtomicBool::new(false));
        let guard = self.activity.start(KIND, "Suggesting tags", Cancel::Flag(cancel.clone()));
        let total = todo.len();
        guard.progress(0, total as u64);
        let library = self.library_generation();
        self.visual_tags.last_scan = None;
        self.visual_tags.scan = Some(Scan { guard, cancel, todo, total, done: 0, failed: 0, inflight: None, library });
        Ok(total)
    }

    /// Stop the backlog run (what was read stays). False when none was going.
    pub fn tags_scan_stop(&mut self) -> bool {
        match &self.visual_tags.scan {
            Some(scan) => {
                scan.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Move the backlog run on: take what the last step read, start the next. Cheap; the app calls it every frame.
    /// True when something was kept (vectors changed).
    pub fn tags_tick(&mut self) -> bool {
        let Some(mut scan) = self.visual_tags.scan.take() else { return false };
        if scan.library != self.library_generation() {
            return false;
        }
        let mut changed = false;
        if let Some(rx) = &scan.inflight {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.visual_tags.scan = Some(scan);
                    return false;
                }
                Ok(found) => {
                    scan.failed += found.failed.len();
                    scan.done = scan.done.saturating_add(found.images.len() + found.failed.len());
                    let error = self.tags_keep(found);
                    changed = true;
                    if let Some(e) = error {
                        self.tags_scan_end(scan, false, Some(e));
                        return changed;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.tags_scan_end(scan, false, Some("reading pictures for tag suggestions stopped unexpectedly".into()));
                    return changed;
                }
            }
            scan.inflight = None;
        }
        if scan.cancel.load(Ordering::SeqCst) {
            self.tags_scan_end(scan, true, None);
            return changed;
        }
        match self.tags_next_chunk(&mut scan) {
            Ok(Some(rx)) => {
                scan.inflight = Some(rx);
                self.visual_tags.scan = Some(scan);
            }
            Ok(None) => self.tags_scan_end(scan, false, None),
            Err(e) => self.tags_scan_end(scan, false, Some(e)),
        }
        changed
    }

    /// Start reading the next few photos of `scan`; `None` when there are none left.
    fn tags_next_chunk(&mut self, scan: &mut Scan) -> std::result::Result<Option<Receiver<Found>>, String> {
        let mut ids = Vec::with_capacity(CHUNK);
        while ids.len() < CHUNK {
            let Some(id) = scan.todo.pop_front() else { break };
            ids.push(id);
        }
        if ids.is_empty() {
            return Ok(None);
        }
        let work = self.tags_plan(&ids).map_err(|e| e.to_string())?;
        scan.guard.progress(scan.done as u64, scan.total as u64);
        let cancel = scan.cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new()
            .name("visual-tags-scan".into())
            .spawn(move || {
                let found = crate::guard::catch("Suggest Tags", || work.measure(&cancel, &|_| {}))
                    .unwrap_or_else(|e| Found { error: Some(e), ..Default::default() });
                // (a window that has gone on has nobody to read it)
                let _ = tx.send(found);
            })
            .map_err(|e| format!("could not start reading pictures: {e}"))?;
        #[cfg(target_arch = "wasm32")]
        let _ = (work, cancel, tx);
        Ok(Some(rx))
    }

    fn tags_scan_end(&mut self, scan: Scan, stopped: bool, error: Option<String>) {
        self.visual_tags.last_scan = Some(ScanReport { read: scan.done, failed: scan.failed, stopped, error });
        // (the row goes with the guard)
        drop(scan);
    }

    /// Run the backlog run to its end, waiting (the command line and agents).
    pub fn tags_scan_wait(&mut self) {
        while self.visual_tags.scan.is_some() {
            self.tags_tick();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// The state for `visualTags.status`.
    pub fn tags_status(&mut self) -> Value {
        self.tags_bind();
        let vt = &self.visual_tags;
        let scan = vt.scan.as_ref().map(|s| json!({"running": true, "done": s.done, "total": s.total, "failed": s.failed}));
        json!({
            "available": VisualTags::AVAILABLE || vt.slot.installed(),
            "enabled": vt.settings.enabled,
            "installed": vt.slot.installed(),
            "loaded": vt.slot.loaded(),
            "dir": vt.dir.as_ref().map(|d| d.display().to_string()),
            "sensitivity": vt.settings.sensitivity().id(),
            "skip": vt.settings.skip,
            "photosRead": vt.store.len(),
            "turnedDown": vt.dismissed.len(),
            "sizeBytes": APPROX_BYTES,
            "license": LICENSE,
            "mirrors": vt.mirrors().len(),
            "download": vt.download_status(),
            "scan": scan.unwrap_or_else(|| json!({"running": false})),
            "lastScan": vt.last_scan,
            "error": vt.last_error,
        })
    }
}

/// The long edge of the thumbnail a picture is read from: 400 px is more than the model's 224 px needs on its shorter
/// side, and small enough that a raw's embedded preview serves.
const THUMB_EDGE: usize = 400;

/// About how big the model download is.
pub const APPROX_BYTES: u64 = 605_000_000;

/// The model's licence, as named when asking to download it.
pub const LICENSE: &str = "MIT licence (OpenAI CLIP ViT-B/32)";

/// A suggestion list as JSON for commands.
pub fn suggested_json(s: &Suggested) -> Value {
    json!({
        "photos": s.photos.iter().map(|(id, tags)| json!({
            "id": id.0,
            "suggestions": tags.iter().map(|t| json!({"keyword": t.keyword, "score": (f64::from(t.score) * 1000.0).round() / 1000.0})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "unread": s.unread.iter().map(|i| i.0).collect::<Vec<_>>(),
        "wordsMissing": s.words_missing,
    })
}
