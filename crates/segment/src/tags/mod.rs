//! Tag suggestions from what is in a photo: a small CLIP model (image tower and text tower) that scores a photo
//! against the words of the user's own keyword list. Everything runs locally; nothing here touches the network
//! except [`files`], which downloads the model only when the caller asks it to.
//!
//! - [`model`]: the two towers on candle (OpenAI CLIP ViT-B/32 in Hugging Face format).
//! - [`preprocess`]: a picture to the model's input, as CLIP's own preprocessing does it.
//! - [`files`]: which files make up the model and where they are downloaded from.
//!
//! The weights are never part of LightCraft: they are LAION's `CLIP-ViT-B-32-laion2B-s34B-b79K` checkpoint (MIT licence, see
//! `NOTICE`), read from a folder the user downloads them to. Without them nothing in LightCraft changes.
//!
//! Modified work (Apache License 2.0, §4(b)): the CLIP towers follow the architecture of the Hugging Face
//! Transformers `CLIPModel` (Copyright The HuggingFace Team, Apache-2.0) and OpenAI's CLIP paper and model card
//! (MIT), written for candle on this crate's attention and weight reader. See `NOTICE`.

pub mod files;
pub mod model;
pub mod preprocess;

pub use model::{ClipModel, Config, VIT_B32};
