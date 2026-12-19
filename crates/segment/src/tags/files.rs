//! The files of the tag model and where they come from. The downloader itself is `lightcraft-fetch` (re-exported by
//! [`crate::fetch`]); this says what to fetch.
//!
//! Nothing is pinned by hash yet: the build that wrote this could not reach Hugging Face to read the files' sizes and
//! SHA-256. What protects the user instead: a size cap per file, and [`crate::tags::ClipModel::load`] reads the
//! whole tensor list and refuses a file whose names or shapes are not ViT-B/32's. Pin them (`FileSpec::size` and
//! `sha256`) once someone has the checksums from a trusted copy; `docs/personal/visual-tags.md` says how.

use std::path::Path;

pub use lightcraft_fetch::{FileSpec, Options};

/// The weights file's name inside the model folder.
pub const WEIGHTS: &str = "model.safetensors";

/// The files [`crate::tags::ClipModel`] needs. The weights are about 605 MB; the cap leaves room, nothing more.
pub const FILES: &[FileSpec] = &[
    FileSpec { name: "config.json", size: None, sha256: None, max: 1 << 20 },
    FileSpec { name: "vocab.json", size: None, sha256: None, max: 4 << 20 },
    FileSpec { name: "merges.txt", size: None, sha256: None, max: 4 << 20 },
    FileSpec { name: WEIGHTS, size: None, sha256: None, max: APPROX_BYTES + (APPROX_BYTES / 10) },
];

/// About how big the download is (the weights, in bytes), for the question asked before it starts.
pub const APPROX_BYTES: u64 = 605_000_000;

/// The licence to name in that question.
pub const LICENCE: &str = "MIT licence, LAION";

/// Where the model is downloaded from, in order: each is a base URL, and file `f` is at `<base>/<f>`. The repository
/// is public (no sign-in or token).
pub const DEFAULT_MIRRORS: &[&str] = &["https://huggingface.co/laion/CLIP-ViT-B-32-laion2B-s34B-b79K/resolve/main"];

/// Environment variable with extra mirrors (base URLs, or a folder to copy from), tried before the defaults.
pub const MIRRORS_ENV: &str = "LIGHTCRAFT_TAGS_MIRRORS";

/// The mirrors to try, in order: the environment variable's, then the mirrors file's, then [`DEFAULT_MIRRORS`].
pub fn mirrors(env: Option<&str>, file: Option<&Path>) -> Vec<String> {
    lightcraft_fetch::mirrors(env, file, DEFAULT_MIRRORS)
}

/// Download settings: no token is ever sent.
pub fn options() -> Options {
    Options::default()
}

/// Whether `dir` holds the model's files.
pub fn is_model_dir(dir: &Path) -> bool {
    FILES.iter().all(|f| dir.join(f.name).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_there_only_when_every_file_is() {
        let dir = std::env::temp_dir().join(format!("lc-tags-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_model_dir(&dir));
        for f in FILES {
            std::fs::write(dir.join(f.name), b"x").unwrap();
        }
        assert!(is_model_dir(&dir));
        std::fs::remove_file(dir.join(WEIGHTS)).unwrap();
        assert!(!is_model_dir(&dir), "a missing weights file is not a model");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_mirror_from_the_environment_is_tried_before_the_default() {
        let m = mirrors(Some("https://a.example/clip"), None);
        assert_eq!(m.first().map(String::as_str), Some("https://a.example/clip"));
        assert_eq!(m.len(), 1 + DEFAULT_MIRRORS.len());
    }
}
