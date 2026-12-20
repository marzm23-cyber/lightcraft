//! The model behind tag suggestions, as the engine sees it: something that turns a picture and a text into vectors of
//! the same space. The real one is CLIP ViT-B/32 (`lightcraft-segment`, cargo feature `sam`, which the desktop app
//! enables); tests put a stand-in in its place.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// A picture-and-text model.
pub trait TagModel: Send + Sync {
    /// Names the model in the embedding file, so vectors of another model are never mixed with these.
    fn id(&self) -> String;
    /// A unit vector for a picture: `rgb` is `width × height` interleaved sRGB values in `0..=1`.
    fn embed_image(&self, rgb: &[f32], width: usize, height: usize) -> Result<Vec<f32>, String>;
    /// A unit vector for each text.
    fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String>;
}

/// What [`ModelSlot::get`] holds once it has tried.
type Loaded = Result<Arc<dyn TagModel>, String>;

/// The model, loaded the first time something needs it (on the thread that asks, which is a worker, never the window's)
/// and kept. A failure is kept too, so a broken file isn't read again for every photo.
pub struct ModelSlot {
    dir: Option<PathBuf>,
    loaded: Mutex<Option<Loaded>>,
}

impl ModelSlot {
    /// The model files in `dir` (loaded on first use; `None`: no model).
    pub fn in_dir(dir: Option<PathBuf>) -> Self {
        ModelSlot { dir, loaded: Mutex::new(None) }
    }

    /// A model that is already here (tests).
    pub fn with(model: Arc<dyn TagModel>) -> Self {
        ModelSlot { dir: None, loaded: Mutex::new(Some(Ok(model))) }
    }

    /// Whether there is a model to use: files in place, or one put here.
    pub fn installed(&self) -> bool {
        let there = self.loaded.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(Result::is_ok);
        there || self.dir.as_deref().is_some_and(files_in_place)
    }

    /// The id of the model that is, or would be, loaded (without loading it).
    pub fn id(&self) -> String {
        match self.loaded.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            Some(Ok(m)) => m.id(),
            _ => CLIP_ID.into(),
        }
    }

    /// Whether the model is in memory.
    pub fn loaded(&self) -> bool {
        self.loaded.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(Result::is_ok)
    }

    /// The model, loading it if this is the first call.
    pub fn get(&self) -> Result<Arc<dyn TagModel>, String> {
        let mut slot = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(self.load());
        }
        slot.clone().unwrap_or_else(|| Err("the tag model is not available".into()))
    }

    #[cfg(feature = "sam")]
    fn load(&self) -> Loaded {
        let dir = self.dir.as_deref().ok_or("no folder is set for the tag model")?;
        if !files_in_place(dir) {
            return Err(format!("the tag model is not in {}", dir.display()));
        }
        // the GPU where there is one, the CPU when it can't take the model
        let model = lightcraft_segment::tags::ClipModel::load(dir).or_else(|_| lightcraft_segment::tags::ClipModel::load_cpu(dir));
        let model = model.map_err(|e| e.to_string())?;
        Ok(Arc::new(Clip(model)))
    }

    #[cfg(not(feature = "sam"))]
    fn load(&self) -> Loaded {
        Err("tag suggestions are not available in this build".into())
    }
}

fn files_in_place(dir: &Path) -> bool {
    #[cfg(feature = "sam")]
    return lightcraft_segment::tags::files::is_model_dir(dir);
    #[cfg(not(feature = "sam"))]
    {
        let _ = dir;
        false
    }
}

#[cfg(feature = "sam")]
struct Clip(lightcraft_segment::tags::ClipModel);

#[cfg(feature = "sam")]
impl TagModel for Clip {
    fn id(&self) -> String {
        CLIP_ID.into()
    }

    fn embed_image(&self, rgb: &[f32], width: usize, height: usize) -> Result<Vec<f32>, String> {
        let chw =
            lightcraft_segment::tags::preprocess::prepare(rgb, width, height, self.0.image_size()).ok_or("a picture the tag model can't read")?;
        self.0.embed_image(&chw).map_err(|e| e.to_string())
    }

    fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        self.0.embed_texts(texts).map_err(|e| e.to_string())
    }
}

/// The id [`TagModel::id`] of the real model (what the app's embedding file is named for).
pub const CLIP_ID: &str = "clip-vit-b32-laion2b";
