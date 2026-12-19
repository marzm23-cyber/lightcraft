//! The heavy part of suggesting tags, split so the window never waits for it (like `library.findSimilar`): the session
//! makes the plan (which needs the catalog), [`Work::measure`] reads pictures and runs the model on any thread, and the
//! session keeps what it found.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::model::ModelSlot;
use super::vocab::{prompts, word_key};
use crate::media::RenderJob;

/// Words embedded in one go.
const WORD_BATCH: usize = 32;
/// Pictures read at once: one decodes while the model works on another.
const LANES: usize = 2;

/// Pictures to read and words to embed.
pub struct Work {
    /// A photo's content key and the job that renders its thumbnail.
    pub(crate) jobs: Vec<(String, RenderJob)>,
    /// Words with no vector yet.
    pub(crate) words: Vec<String>,
    pub(crate) slot: Arc<ModelSlot>,
}

/// What [`Work::measure`] made.
#[derive(Default)]
pub struct Found {
    /// A photo's content key and its picture vector.
    pub images: Vec<(String, Vec<f32>)>,
    /// Content keys of photos that could not be read (or that the model refused): not tried again this session.
    pub failed: Vec<String>,
    /// A word's key ([`word_key`]) and its vector.
    pub words: Vec<(String, Vec<f32>)>,
    /// Why nothing could be done at all (the model would not load, or broke).
    pub error: Option<String>,
    /// The model's id.
    pub model: String,
}

impl Work {
    /// Pictures and words, for progress.
    pub fn len(&self) -> usize {
        self.jobs.len() + self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Do the work. Doesn't touch the session. `progress(done)` is called from the threads working; once `cancel` is set
    /// nothing more is started and what was made comes back. A photo whose decoder panics is that photo's failure.
    pub fn measure(self, cancel: &AtomicBool, progress: &(dyn Fn(usize) + Sync)) -> Found {
        let mut found = Found::default();
        if self.is_empty() {
            return found;
        }
        let model = match self.slot.get() {
            Ok(m) => m,
            Err(e) => {
                found.error = Some(e);
                return found;
            }
        };
        found.model = model.id();
        let done = AtomicUsize::new(0);
        for group in self.words.chunks(WORD_BATCH) {
            if cancel.load(Ordering::Relaxed) {
                return found;
            }
            match embed_words(model.as_ref(), group) {
                Ok(v) => found.words.extend(group.iter().map(|w| word_key(w)).zip(v)),
                Err(e) => {
                    found.error = Some(e);
                    return found;
                }
            }
            progress(done.fetch_add(group.len(), Ordering::Relaxed).saturating_add(group.len()));
        }
        let images = Mutex::new(Vec::new());
        let failed = Mutex::new(Vec::new());
        let queue = Mutex::new(self.jobs.into_iter());
        let work = || {
            while !cancel.load(Ordering::Relaxed) {
                let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some((key, job)) = next else { break };
                match picture_vector(job, model.as_ref()) {
                    Some(v) => images.lock().unwrap_or_else(PoisonError::into_inner).push((key, v)),
                    None => failed.lock().unwrap_or_else(PoisonError::into_inner).push(key),
                }
                progress(done.fetch_add(1, Ordering::Relaxed).saturating_add(1));
            }
        };
        run_lanes(&work);
        found.images = images.into_inner().unwrap_or_else(PoisonError::into_inner);
        found.failed = failed.into_inner().unwrap_or_else(PoisonError::into_inner);
        found
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_lanes(work: &(dyn Fn() + Sync)) {
    std::thread::scope(|sc| {
        for k in 1..LANES {
            // a lane that can't start leaves its photos to the others
            if std::thread::Builder::new().name(format!("visual-tags-{k}")).spawn_scoped(sc, work).is_err() {
                break;
            }
        }
        work();
    });
}

#[cfg(target_arch = "wasm32")]
fn run_lanes(work: &(dyn Fn() + Sync)) {
    work();
}

/// Each word's vector: the mean of its prompts' vectors, as a unit vector.
fn embed_words(model: &dyn super::model::TagModel, words: &[String]) -> Result<Vec<Vec<f32>>, String> {
    let texts: Vec<String> = words.iter().flat_map(|w| prompts(w)).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let vectors = model.embed_texts(&refs)?;
    let per = prompts("x").len();
    if vectors.len() != words.len() * per {
        return Err("the tag model returned the wrong number of vectors".into());
    }
    vectors.chunks(per).map(mean_unit).collect()
}

fn mean_unit(vs: &[Vec<f32>]) -> Result<Vec<f32>, String> {
    let dim = vs.first().map_or(0, Vec::len);
    let mut m = vec![0f32; dim];
    for v in vs {
        if v.len() != dim {
            return Err("the tag model returned vectors of different widths".into());
        }
        m.iter_mut().zip(v).for_each(|(a, b)| *a += b);
    }
    let norm = m.iter().map(|a| a * a).sum::<f32>().sqrt();
    if dim == 0 || !norm.is_finite() || norm <= 0.0 {
        return Err("the tag model returned an unusable vector".into());
    }
    m.iter_mut().for_each(|a| *a /= norm);
    Ok(m)
}

/// A photo's vector: render its thumbnail and run the model on it. `None` when it can't be read.
fn picture_vector(job: RenderJob, model: &dyn super::model::TagModel) -> Option<Vec<f32>> {
    crate::guard::catch("Suggest Tags", || {
        let rendered = crate::memory::in_background(|| job.run()).rendered.ok()?;
        let image = &rendered.image;
        let (w, h) = (image.width, image.height);
        if w == 0 || h == 0 {
            return None;
        }
        let mut rgb = Vec::with_capacity(w.saturating_mul(h).saturating_mul(3));
        for px in &image.data {
            rgb.extend(px.iter().take(3).map(|v| f32::from(*v) / 255.0));
        }
        model.embed_image(&rgb, w, h).ok()
    })
    .ok()
    .flatten()
}
