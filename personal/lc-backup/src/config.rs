//! Settings file. Holds the bucket and folders, never the key.

use crate::error::{Result, err};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    /// e.g. https://s3.us-west-004.backblazeb2.com
    pub endpoint: String,
    /// e.g. us-west-004
    pub region: String,
    pub bucket: String,
    /// Folder-like prefix inside the bucket, e.g. "lightcraft".
    #[serde(default = "default_prefix")]
    pub prefix: String,
    /// Folders to back up: originals (their `.xmp` sidecars sit beside them) and the catalog backups folder.
    pub folders: Vec<PathBuf>,
}

fn default_prefix() -> String {
    "lightcraft".into()
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path).map_err(|e| crate::error::Error(format!("cannot read {}: {e}", path.display())))?;
        let cfg: Config = serde_json::from_str(&text)?;
        cfg.check()?;
        Ok(cfg)
    }

    pub fn check(&self) -> Result<()> {
        if self.bucket.is_empty() || self.endpoint.is_empty() || self.region.is_empty() {
            return err("settings need endpoint, region and bucket");
        }
        if self.folders.is_empty() {
            return err("settings list no folders to back up");
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Where settings, state and run logs live: `~/.lightcraft-backup/`.
pub fn home_dir() -> Result<PathBuf> {
    match std::env::var_os("HOME") {
        Some(h) => Ok(PathBuf::from(h).join(".lightcraft-backup")),
        None => err("HOME is not set"),
    }
}
