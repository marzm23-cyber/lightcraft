//! The two CLIP towers, in the tensor layout of Hugging Face's `CLIPModel` (OpenAI's `clip-vit-base-patch32`, LAION's `CLIP-ViT-B-32-laion2B-s34B-b79K`).
//!
//! Image: 32 × 32 patches of a 224 × 224 picture, a class token, learned positions, a layer norm, 12 pre-norm
//! blocks with the "quick GELU" (`x · σ(1.702 x)`), the class token's layer norm and a bias-free projection.
//! Text: byte-pair tokens, learned positions, 12 causal pre-norm blocks, a final layer norm, and the end token's
//! features through a bias-free projection. Both come out L2-normalised, so a dot product is a cosine.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use candle_core::{Device, Module, Tensor};
use candle_nn::{LayerNorm, Linear, VarBuilder};

use crate::nn::{Attention, ln};
use crate::tokenizer::Tokenizer;
use crate::weights::{Backend, Weights};
use crate::{Error, Result};

const EPS: f64 = 1e-5;

/// The size of a CLIP model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Side of the square picture the image tower takes.
    pub image: usize,
    pub patch: usize,
    pub vision_width: usize,
    pub vision_layers: usize,
    pub vision_heads: usize,
    pub text_width: usize,
    pub text_layers: usize,
    pub text_heads: usize,
    /// Most tokens of a text, start and end included.
    pub context: usize,
    pub vocab: usize,
    /// Width of the shared space the towers end in.
    pub embed: usize,
    /// Whether the image tower's MLPs use CLIP's quick GELU (OpenAI's weights) or the exact GELU (LAION's).
    pub vision_quick_gelu: bool,
    /// The same for the text tower.
    pub text_quick_gelu: bool,
}

/// OpenAI's CLIP ViT-B/32.
pub const VIT_B32: Config = Config {
    image: 224,
    patch: 32,
    vision_width: 768,
    vision_layers: 12,
    vision_heads: 12,
    text_width: 512,
    text_layers: 12,
    text_heads: 8,
    context: 77,
    vocab: 49408,
    embed: 512,
    vision_quick_gelu: true,
    text_quick_gelu: true,
};

impl Config {
    /// ViT-B/32 with the activations its `config.json` names. The two families of weights are the same shape and differ
    /// in this (OpenAI: `quick_gelu`, LAION: `gelu`), and a wrong one still runs and gives plausible, worse vectors, so a
    /// missing or unknown name is refused.
    pub fn for_dir(dir: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(dir.join("config.json")).map_err(|e| Error::Model(format!("the tag model's config.json: {e}")))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| Error::Model(format!("the tag model's config.json: {e}")))?;
        let act = |tower: &str| -> Result<bool> {
            match json[tower]["hidden_act"].as_str() {
                Some("quick_gelu") => Ok(true),
                Some("gelu") => Ok(false),
                other => Err(Error::Model(format!("the tag model's {tower} activation is {other:?}: expected quick_gelu or gelu"))),
            }
        };
        Ok(Config { vision_quick_gelu: act("vision_config")?, text_quick_gelu: act("text_config")?, ..VIT_B32 })
    }

    fn patches(&self) -> usize {
        let side = self.image / self.patch;
        side * side
    }

    /// Every tensor the model reads, with its shape (what a checkpoint must hold).
    pub fn tensors(&self) -> Vec<(String, Vec<usize>)> {
        let mut t: Vec<(String, Vec<usize>)> = Vec::new();
        let mut add = |name: String, shape: &[usize]| t.push((name, shape.to_vec()));
        let norm = |add: &mut dyn FnMut(String, &[usize]), prefix: &str, w: usize| {
            add(format!("{prefix}.weight"), &[w]);
            add(format!("{prefix}.bias"), &[w]);
        };
        let layers = |add: &mut dyn FnMut(String, &[usize]), root: &str, n: usize, w: usize| {
            for i in 0..n {
                let l = format!("{root}.encoder.layers.{i}");
                norm(add, &format!("{l}.layer_norm1"), w);
                for p in ["q_proj", "k_proj", "v_proj", "out_proj"] {
                    add(format!("{l}.self_attn.{p}.weight"), &[w, w]);
                    add(format!("{l}.self_attn.{p}.bias"), &[w]);
                }
                norm(add, &format!("{l}.layer_norm2"), w);
                add(format!("{l}.mlp.fc1.weight"), &[4 * w, w]);
                add(format!("{l}.mlp.fc1.bias"), &[4 * w]);
                add(format!("{l}.mlp.fc2.weight"), &[w, 4 * w]);
                add(format!("{l}.mlp.fc2.bias"), &[w]);
            }
        };
        let (vw, tw) = (self.vision_width, self.text_width);
        add("vision_model.embeddings.class_embedding".into(), &[vw]);
        add("vision_model.embeddings.patch_embedding.weight".into(), &[vw, 3, self.patch, self.patch]);
        add("vision_model.embeddings.position_embedding.weight".into(), &[self.patches() + 1, vw]);
        norm(&mut add, "vision_model.pre_layrnorm", vw);
        layers(&mut add, "vision_model", self.vision_layers, vw);
        norm(&mut add, "vision_model.post_layernorm", vw);
        add("visual_projection.weight".into(), &[self.embed, vw]);
        add("text_model.embeddings.token_embedding.weight".into(), &[self.vocab, tw]);
        add("text_model.embeddings.position_embedding.weight".into(), &[self.context, tw]);
        layers(&mut add, "text_model", self.text_layers, tw);
        norm(&mut add, "text_model.final_layer_norm", tw);
        add("text_projection.weight".into(), &[self.embed, tw]);
        t
    }
}

/// Check that `weights` holds exactly the tensors `config` reads, with the right shapes: a file that is not this
/// model (or a damaged download) is named here, not by a failure in the middle of a forward pass.
fn check(weights: &Weights, config: &Config) -> Result<()> {
    for (name, shape) in config.tensors() {
        match weights.shape(&name) {
            None => return Err(Error::Model(format!("the tag model has no tensor {name}: this is not CLIP ViT-B/32 in Hugging Face format"))),
            Some(found) if found != shape.as_slice() => {
                return Err(Error::Model(format!("the tag model's {name} is {found:?}, expected {shape:?}")));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// `x · σ(1.702 x)`, CLIP's activation.
fn quick_gelu(x: &Tensor) -> Result<Tensor> {
    Ok((x * candle_nn::ops::sigmoid(&(x * 1.702)?)?)?)
}

struct Mlp {
    fc1: Linear,
    fc2: Linear,
    quick: bool,
}

impl Mlp {
    fn new(width: usize, quick: bool, vb: VarBuilder) -> Result<Self> {
        Ok(Self { fc1: candle_nn::linear(width, 4 * width, vb.pp("fc1"))?, fc2: candle_nn::linear(4 * width, width, vb.pp("fc2"))?, quick })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let h = self.fc1.forward(x)?;
        let h = if self.quick { quick_gelu(&h)? } else { h.gelu_erf()? };
        Ok(self.fc2.forward(&h)?)
    }
}

struct Block {
    ln1: LayerNorm,
    attn: Attention,
    ln2: LayerNorm,
    mlp: Mlp,
}

impl Block {
    fn new(width: usize, heads: usize, quick: bool, vb: VarBuilder) -> Result<Self> {
        Ok(Self {
            ln1: ln(width, EPS, vb.pp("layer_norm1"))?,
            attn: Attention::named(width, width, heads, "out_proj", vb.pp("self_attn"))?,
            ln2: ln(width, EPS, vb.pp("layer_norm2"))?,
            mlp: Mlp::new(width, quick, vb.pp("mlp"))?,
        })
    }

    fn forward(&self, x: &Tensor, bias: Option<&Tensor>) -> Result<Tensor> {
        let h = self.ln1.forward(x)?;
        let x = (x + self.attn.forward(&h, &h, &h, bias)?)?;
        let h = self.ln2.forward(&x)?;
        Ok((&x + self.mlp.forward(&h)?)?)
    }
}

fn blocks(root: &str, n: usize, width: usize, heads: usize, quick: bool, vb: &VarBuilder) -> Result<Vec<Block>> {
    (0..n).map(|i| Block::new(width, heads, quick, vb.pp(format!("{root}.encoder.layers.{i}")))).collect()
}

/// A loaded model: both towers, the tokenizer, and the lock that lets one thread at a time use the device.
pub struct ClipModel {
    config: Config,
    device: Device,
    // image tower
    patch: Tensor,
    class: Tensor,
    positions: Tensor,
    pre: LayerNorm,
    vision: Vec<Block>,
    post: LayerNorm,
    visual_projection: Linear,
    // text tower
    tokens: Tensor,
    text_positions: Tensor,
    text: Vec<Block>,
    final_ln: LayerNorm,
    text_projection: Linear,
    tokenizer: Tokenizer,
    busy: Mutex<()>,
}

impl ClipModel {
    /// Load the model in `dir` (`model.safetensors`, `vocab.json`, `merges.txt`) on the best device here.
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_on(dir, Config::for_dir(dir)?, crate::best_device())
    }

    /// [`ClipModel::load`] on the CPU, whatever GPU there is.
    pub fn load_cpu(dir: &Path) -> Result<Self> {
        Self::load_on(dir, Config::for_dir(dir)?, Device::Cpu)
    }

    pub fn load_on(dir: &Path, config: Config, device: Device) -> Result<Self> {
        if !super::files::is_model_dir(dir) {
            return Err(Error::Model(format!("the tag model's files are not all in {}", dir.display())));
        }
        let weights = Weights::open(&dir.join(super::files::WEIGHTS))?;
        check(&weights, &config)?;
        let tokenizer = Tokenizer::load(dir)?;
        Self::build(&weights, config, device, tokenizer)
    }

    fn build(weights: &Arc<Weights>, config: Config, device: Device, tokenizer: Tokenizer) -> Result<Self> {
        let vb = VarBuilder::from_backend(Box::new(Backend(weights.clone())), candle_core::DType::F32, device.clone());
        let (vw, tw) = (config.vision_width, config.text_width);
        let e = vb.pp("vision_model.embeddings");
        // stored as [width, 3, patch, patch]; the patches are rows of (channel, y, x), so it is used as [width, 3·patch²]
        let patch = e.get((vw, 3, config.patch, config.patch), "patch_embedding.weight")?.reshape((vw, 3 * config.patch * config.patch))?;
        let class = e.get(vw, "class_embedding")?;
        let positions = e.get((config.patches() + 1, vw), "position_embedding.weight")?;
        let t = vb.pp("text_model.embeddings");
        Ok(Self {
            patch,
            class,
            positions,
            pre: ln(vw, EPS, vb.pp("vision_model.pre_layrnorm"))?,
            vision: blocks("vision_model", config.vision_layers, vw, config.vision_heads, config.vision_quick_gelu, &vb)?,
            post: ln(vw, EPS, vb.pp("vision_model.post_layernorm"))?,
            visual_projection: candle_nn::linear_no_bias(vw, config.embed, vb.pp("visual_projection"))?,
            tokens: t.get((config.vocab, tw), "token_embedding.weight")?,
            text_positions: t.get((config.context, tw), "position_embedding.weight")?,
            text: blocks("text_model", config.text_layers, tw, config.text_heads, config.text_quick_gelu, &vb)?,
            final_ln: ln(tw, EPS, vb.pp("text_model.final_layer_norm"))?,
            text_projection: candle_nn::linear_no_bias(tw, config.embed, vb.pp("text_projection"))?,
            tokenizer,
            config,
            device,
            busy: Mutex::new(()),
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Where the model runs ("CPU" or "Metal GPU").
    pub fn device_name(&self) -> &'static str {
        if self.device.is_cpu() { "CPU" } else { "GPU" }
    }

    /// Side of the picture [`ClipModel::embed_image`] takes.
    pub fn image_size(&self) -> usize {
        self.config.image
    }

    /// The unit-length embedding of a picture: `chw` is `3 × image × image` values, normalised the way CLIP
    /// expects (see [`super::preprocess`]). One thread at a time uses the device.
    pub fn embed_image(&self, chw: &[f32]) -> Result<Vec<f32>> {
        let c = &self.config;
        let (side, p) = (c.image, c.patch);
        if chw.len() != 3 * side * side {
            return Err(Error::Model(format!("a picture for the tag model has {} values, expected {}", chw.len(), 3 * side * side)));
        }
        // the patches as rows of (channel, y, x), the order the convolution's weights are flattened in
        let grid = side / p;
        let mut rows = Vec::with_capacity(grid * grid * 3 * p * p);
        for gy in 0..grid {
            for gx in 0..grid {
                for ch in 0..3 {
                    for y in 0..p {
                        let start = ch * side * side + (gy * p + y) * side + gx * p;
                        rows.extend_from_slice(chw.get(start..start + p).unwrap_or(&[]));
                    }
                }
            }
        }
        let _one_at_a_time = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let patches = Tensor::from_vec(rows, (grid * grid, 3 * p * p), &self.device)?;
        let x = patches.matmul(&self.patch.t()?)?;
        let x = Tensor::cat(&[&self.class.unsqueeze(0)?, &x], 0)?.broadcast_add(&self.positions)?.unsqueeze(0)?;
        let mut x = self.pre.forward(&x)?;
        for b in &self.vision {
            x = b.forward(&x, None)?;
        }
        let cls = self.post.forward(&x.narrow(1, 0, 1)?.squeeze(1)?)?;
        finish(&self.visual_projection.forward(&cls)?)
    }

    /// The unit-length embedding of a text (cut to the model's context).
    pub fn embed_text(&self, text: &str) -> Result<Vec<f32>> {
        self.embed_texts(&[text])?.pop().ok_or_else(|| Error::Model("no embedding".into()))
    }

    /// The unit-length embeddings of several texts at once (a few dozen texts cost little more than one: the
    /// towers' matrices are small, and each call has fixed costs). Texts are cut to the model's context.
    pub fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        let mut out = Vec::with_capacity(texts.len());
        for group in texts.chunks(TEXT_BATCH) {
            let ids: Vec<Vec<u32>> = group.iter().map(|t| self.tokenizer.ids(t, self.config.context)).collect();
            let n = ids.iter().map(Vec::len).max().unwrap_or(2);
            // short texts are padded after their end token; the mask is causal, so what comes before the end token
            // does not see the padding, and the end token's features are read where each text ends
            let mut flat: Vec<u32> = Vec::with_capacity(ids.len() * n);
            for row in &ids {
                flat.extend_from_slice(row);
                flat.resize(flat.len() + n - row.len(), row.last().copied().unwrap_or(0));
            }
            let _one_at_a_time = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
            let flat = Tensor::from_vec(flat, (ids.len() * n,), &self.device)?;
            let x = self.tokens.index_select(&flat, 0)?.reshape((ids.len(), n, self.config.text_width))?;
            let mut x = x.broadcast_add(&self.text_positions.narrow(0, 0, n)?)?;
            let mut mask = vec![0f32; n * n];
            for (q, row) in mask.chunks_mut(n).enumerate() {
                for v in row.iter_mut().skip(q + 1) {
                    *v = f32::MIN;
                }
            }
            let bias = Tensor::from_vec(mask, (1, 1, n, n), &self.device)?;
            for b in &self.text {
                x = b.forward(&x, Some(&bias))?;
            }
            let x = self.final_ln.forward(&x)?;
            let mut ends = Vec::with_capacity(ids.len());
            for (i, row) in ids.iter().enumerate() {
                ends.push(x.narrow(0, i, 1)?.narrow(1, row.len() - 1, 1)?.reshape((1, self.config.text_width))?);
            }
            let ends = Tensor::cat(&ends, 0)?;
            let features = self.text_projection.forward(&ends)?;
            for i in 0..ids.len() {
                out.push(finish(&features.narrow(0, i, 1)?)?);
            }
        }
        Ok(out)
    }
}

/// Most texts run through the text tower at once.
const TEXT_BATCH: usize = 64;

/// `[1, d]` features to a unit-length vector.
fn finish(x: &Tensor) -> Result<Vec<f32>> {
    let mut v = x.flatten_all()?.to_vec1::<f32>()?;
    let norm = v.iter().map(|a| a * a).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return Err(Error::Model("the tag model produced an unusable embedding".into()));
    }
    for a in &mut v {
        *a /= norm;
    }
    Ok(v)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A model small enough to run in a test: the same layout as ViT-B/32 with every width cut down (the vocabulary
    /// stays whole: the start and end tokens are the last two ids).
    pub(crate) const TINY: Config = Config {
        image: 64,
        patch: 32,
        vision_width: 16,
        vision_layers: 2,
        vision_heads: 2,
        text_width: 16,
        text_layers: 2,
        text_heads: 2,
        context: 12,
        vocab: 49408,
        embed: 8,
        vision_quick_gelu: true,
        text_quick_gelu: true,
    };

    /// Write a model folder for `config` with weights from a seeded generator. `seed` changes the model.
    pub(crate) fn write_model(name: &str, config: &Config, seed: u32) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lc-clip-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(12345);
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        let mut header = serde_json::Map::new();
        let mut data: Vec<u8> = Vec::new();
        for (tensor, shape) in config.tensors() {
            let n: usize = shape.iter().product();
            let is_norm_weight = tensor.ends_with("layer_norm1.weight")
                || tensor.ends_with("layer_norm2.weight")
                || tensor.ends_with("pre_layrnorm.weight")
                || tensor.ends_with("post_layernorm.weight")
                || tensor.ends_with("final_layer_norm.weight");
            let start = data.len();
            for _ in 0..n {
                let v = if is_norm_weight { 1.0 } else { next() * 0.2 };
                data.extend_from_slice(&v.to_le_bytes());
            }
            header.insert(tensor, serde_json::json!({"dtype": "F32", "shape": shape, "data_offsets": [start, data.len()]}));
        }
        let header = serde_json::to_vec(&header).unwrap();
        let mut file = (header.len() as u64).to_le_bytes().to_vec();
        file.extend(header);
        file.extend(data);
        std::fs::write(dir.join(super::super::files::WEIGHTS), file).unwrap();
        // a vocabulary of single letters, enough for the test texts, and no merges
        let vocab: HashMap<String, u32> =
            ('a'..='z').enumerate().flat_map(|(i, c)| [(c.to_string(), i as u32), (format!("{c}</w>"), 26 + i as u32)]).collect();
        std::fs::write(dir.join("vocab.json"), serde_json::to_vec(&vocab).unwrap()).unwrap();
        std::fs::write(dir.join("merges.txt"), "#version: 0.2\n").unwrap();
        write_config(&dir, "quick_gelu", "quick_gelu");
        dir
    }

    /// The `config.json` a Hugging Face CLIP folder has, as far as the loader reads it.
    pub(crate) fn write_config(dir: &std::path::Path, vision: &str, text: &str) {
        let json = serde_json::json!({"vision_config": {"hidden_act": vision}, "text_config": {"hidden_act": text}});
        std::fs::write(dir.join("config.json"), serde_json::to_vec(&json).unwrap()).unwrap();
    }

    fn model(name: &str, seed: u32) -> (ClipModel, std::path::PathBuf) {
        let dir = write_model(name, &TINY, seed);
        (ClipModel::load_on(&dir, TINY, Device::Cpu).unwrap(), dir)
    }

    fn picture(seed: f32) -> Vec<f32> {
        (0..3 * 64 * 64).map(|i| (i as f32 * 0.37 + seed).sin() * 0.5).collect()
    }

    #[test]
    fn a_picture_becomes_a_unit_vector_the_same_every_time() {
        let (m, dir) = model("image", 1);
        let a = m.embed_image(&picture(0.0)).unwrap();
        assert_eq!(a.len(), TINY.embed);
        assert!((a.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-4);
        assert_eq!(a, m.embed_image(&picture(0.0)).unwrap(), "deterministic");
        let b = m.embed_image(&picture(3.0)).unwrap();
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 1e-4), "another picture, another embedding");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_text_becomes_a_unit_vector_and_a_long_one_is_cut_not_refused() {
        let (m, dir) = model("text", 2);
        let a = m.embed_text("a cat").unwrap();
        assert_eq!(a.len(), TINY.embed);
        assert!((a.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-4);
        let b = m.embed_text("abcdefghijklmnopqrstuvwxyz abcdefghijklmnopqrstuvwxyz").unwrap();
        assert_eq!(b.len(), TINY.embed, "longer than the context");
        assert_ne!(a, m.embed_text("dog").unwrap());
        assert_eq!(m.embed_text("").unwrap().len(), TINY.embed, "an empty text is the start and end tokens");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn texts_embedded_together_match_the_same_texts_embedded_alone() {
        let (m, dir) = model("batch", 5);
        let texts = ["a", "dog on a road", "x", "the quick brown fox jumps over the lazy dog and keeps going"];
        let together = m.embed_texts(&texts).unwrap();
        for (t, together) in texts.iter().zip(&together) {
            let alone = m.embed_texts(&[t]).unwrap().remove(0);
            assert!(alone.iter().zip(together).all(|(a, b)| (a - b).abs() < 1e-4), "{t}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_of_the_wrong_size_is_an_error() {
        let (m, dir) = model("size", 3);
        assert!(m.embed_image(&[0.0; 10]).unwrap_err().to_string().contains("values"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_is_not_the_model_is_named_before_anything_runs() {
        // the tiny model's folder, read as the real one: the first tensor's shape differs
        let dir = write_model("other", &TINY, 4);
        let err = ClipModel::load_on(&dir, VIT_B32, Device::Cpu).err().unwrap().to_string();
        assert!(err.contains("expected"), "{err}");
        // a folder with a file missing
        std::fs::remove_file(dir.join("merges.txt")).unwrap();
        assert!(ClipModel::load_on(&dir, TINY, Device::Cpu).err().unwrap().to_string().contains("not all in"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_real_models_tensor_list_matches_the_published_layout() {
        let t: HashMap<String, Vec<usize>> = VIT_B32.tensors().into_iter().collect();
        assert_eq!(t["vision_model.embeddings.patch_embedding.weight"], [768, 3, 32, 32]);
        assert_eq!(t["vision_model.embeddings.position_embedding.weight"], [50, 768]);
        assert_eq!(t["text_model.embeddings.position_embedding.weight"], [77, 512]);
        assert_eq!(t["visual_projection.weight"], [512, 768]);
        assert_eq!(t["text_model.encoder.layers.11.mlp.fc1.weight"], [2048, 512]);
        assert!(!t.contains_key("text_model.encoder.layers.12.mlp.fc1.weight"));
    }

    #[test]
    fn the_activation_comes_from_the_models_config_and_changes_what_it_makes() {
        let dir = write_model("act", &TINY, 5);
        // OpenAI's weights say quick_gelu, LAION's say gelu
        assert!(Config::for_dir(&dir).unwrap().vision_quick_gelu);
        let quick = ClipModel::load_on(&dir, TINY, Device::Cpu).unwrap().embed_image(&picture(0.3)).unwrap();
        write_config(&dir, "gelu", "gelu");
        let named = Config::for_dir(&dir).unwrap();
        assert!(!named.vision_quick_gelu && !named.text_quick_gelu);
        // (the sizes are the tiny model's; only what the file names is taken from it)
        let config = Config { vision_quick_gelu: named.vision_quick_gelu, text_quick_gelu: named.text_quick_gelu, ..TINY };
        let exact = ClipModel::load_on(&dir, config, Device::Cpu).unwrap().embed_image(&picture(0.3)).unwrap();
        assert_ne!(quick, exact, "the two activations are not the same function");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_config_that_names_no_known_activation_is_refused() {
        let dir = write_model("badact", &TINY, 6);
        write_config(&dir, "relu", "gelu");
        assert!(Config::for_dir(&dir).unwrap_err().to_string().contains("activation"));
        std::fs::remove_file(dir.join("config.json")).unwrap();
        assert!(Config::for_dir(&dir).is_err(), "no config.json");
        let _ = std::fs::remove_dir_all(dir);
    }
}
