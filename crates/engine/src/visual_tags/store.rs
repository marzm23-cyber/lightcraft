//! What suggestions remember between runs, beside the library: each photo's picture vector (so a photo is read once,
//! however many times the keyword list changes), and the suggestions the user turned down.
//!
//! The vectors are one append-only file (`visual-tags.bin`): a header naming the model and the vector width, then
//! records of a content key and the vector as signed bytes (a unit vector's values times 127: a cosine moves by about
//! a hundredth of a percent, and 160 000 photos take 82 MB). Keys are the photos' content keys, so a copy of a photo
//! and a moved file share one vector, and a file replaced by other content gets a new one.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"LCVT";
const VERSION: u8 = 1;
/// Largest vector file read (a mistaken or hostile file isn't read to its end).
const MAX_FILE: u64 = 2 << 30;
/// The longest key kept, in bytes.
const MAX_KEY: usize = 2048;
/// The file's name beside the library.
pub const FILE: &str = "visual-tags.bin";
/// The turned-down suggestions' file.
pub const DISMISSED_FILE: &str = "visual-tags-dismissed.json";

/// A unit vector as signed bytes.
fn quantize(v: &[f32]) -> Vec<i8> {
    v.iter().map(|x| (x.clamp(-1.0, 1.0) * 127.0).round() as i8).collect()
}

/// Bytes back to a unit vector.
fn dequantize(q: &[i8]) -> Vec<f32> {
    let mut v: Vec<f32> = q.iter().map(|b| f32::from(*b) / 127.0).collect();
    let norm = v.iter().map(|a| a * a).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|a| *a /= norm);
    }
    v
}

/// The vectors of the photos seen so far.
#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    tag: String,
    dim: usize,
    map: HashMap<String, Vec<i8>>,
    unsaved: Vec<String>,
    /// The file holds this model's header and nothing torn: new records can be appended to it.
    file_matches: bool,
    rewrite: bool,
}

impl Store {
    /// The vectors `tag`'s model made, as kept in the file at `path` (`None`: only in memory). A file made by another
    /// model, or one that can't be read, is not used (and is replaced at the first save).
    pub fn open(path: Option<PathBuf>, tag: &str) -> Store {
        let mut s = Store { path, tag: tag.to_string(), ..Default::default() };
        if let Some(p) = s.path.clone() {
            s.load(&p);
        }
        s
    }

    fn header(&self) -> Vec<u8> {
        let tag = self.tag.as_bytes().get(..usize::from(u16::MAX)).unwrap_or(self.tag.as_bytes());
        let mut h = MAGIC.to_vec();
        h.push(VERSION);
        h.extend_from_slice(&(tag.len() as u16).to_le_bytes());
        h.extend_from_slice(tag);
        h.extend_from_slice(&(self.dim as u32).to_le_bytes());
        h
    }

    fn load(&mut self, path: &Path) {
        let Ok(bytes) = lightcraft_catalog::safe_file::read_regular(path, MAX_FILE) else { return };
        let Some((tag, dim, mut rest)) = parse_header(&bytes) else { return };
        if tag != self.tag || dim == 0 {
            return;
        }
        self.dim = dim;
        self.file_matches = true;
        while let Some((key, q, after)) = parse_record(rest, dim) {
            self.map.insert(key, q);
            rest = after;
        }
        // a torn last record (a crash or a full disk while appending) is dropped, and the file is written fresh at the
        // next save so later records aren't appended after it and shifted
        self.rewrite = !rest.is_empty();
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The model the vectors are of.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The file they are kept in.
    pub fn path(&self) -> Option<PathBuf> {
        self.path.clone()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    /// The unit vector kept for `key`.
    pub fn get(&self, key: &str) -> Option<Vec<f32>> {
        self.map.get(key).map(|q| dequantize(q))
    }

    /// Keep `v` (a unit vector) for `key`. A vector of another width than the file's, a key that is empty or too long,
    /// and non-finite values are not kept.
    pub fn insert(&mut self, key: &str, v: &[f32]) {
        if key.is_empty() || key.len() > MAX_KEY || v.is_empty() || !v.iter().all(|a| a.is_finite()) {
            return;
        }
        if self.dim == 0 {
            self.dim = v.len();
        }
        if v.len() != self.dim || self.map.contains_key(key) {
            return;
        }
        self.map.insert(key.to_string(), quantize(v));
        self.unsaved.push(key.to_string());
    }

    pub fn has_unsaved(&self) -> bool {
        !self.unsaved.is_empty() || self.rewrite
    }

    /// Write what was added since the last save: appended when the file is this model's, else the whole store is written
    /// fresh (atomically). A failure is returned and the records stay pending.
    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = self.path.clone() else {
            self.unsaved.clear();
            self.rewrite = false;
            return Ok(());
        };
        if !self.has_unsaved() {
            return Ok(());
        }
        if self.file_matches && !self.rewrite {
            let mut buf = Vec::new();
            for key in &self.unsaved {
                if let Some(q) = self.map.get(key) {
                    push_record(&mut buf, key, q);
                }
            }
            append(&path, &buf)?;
        } else {
            let mut buf = self.header();
            for (key, q) in &self.map {
                push_record(&mut buf, key, q);
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            lightcraft_catalog::safe_file::write_atomic_nosync(&path, &buf)?;
            self.file_matches = true;
            self.rewrite = false;
        }
        self.unsaved.clear();
        Ok(())
    }
}

fn push_record(buf: &mut Vec<u8>, key: &str, q: &[i8]) {
    buf.extend_from_slice(&(key.len() as u16).to_le_bytes());
    buf.extend_from_slice(key.as_bytes());
    buf.extend(q.iter().map(|b| *b as u8));
}

/// The model's tag, the vector width, and the bytes after the header.
fn parse_header(bytes: &[u8]) -> Option<(String, usize, &[u8])> {
    let rest = bytes.strip_prefix(MAGIC.as_slice())?;
    let (&version, rest) = rest.split_first()?;
    if version != VERSION {
        return None;
    }
    let (len, rest) = rest.split_first_chunk::<2>()?;
    let (tag, rest) = rest.split_at_checked(usize::from(u16::from_le_bytes(*len)))?;
    let (dim, rest) = rest.split_first_chunk::<4>()?;
    Some((String::from_utf8(tag.to_vec()).ok()?, u32::from_le_bytes(*dim) as usize, rest))
}

/// One record and what follows it; `None` at the end or at a record cut short.
fn parse_record(bytes: &[u8], dim: usize) -> Option<(String, Vec<i8>, &[u8])> {
    let (len, rest) = bytes.split_first_chunk::<2>()?;
    let len = usize::from(u16::from_le_bytes(*len));
    if len == 0 || len > MAX_KEY {
        return None;
    }
    let (key, rest) = rest.split_at_checked(len)?;
    let (q, rest) = rest.split_at_checked(dim)?;
    Some((String::from_utf8(key.to_vec()).ok()?, q.iter().map(|b| *b as i8).collect(), rest))
}

/// Append `buf` to the file; when the write fails (a full disk) the file is cut back to its old length so the part that
/// got in does not shift what is appended later.
fn append(path: &Path, buf: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new().append(true).open(path)?;
    let old_len = f.metadata()?.len();
    let written = f.write_all(buf);
    if written.is_err() {
        drop(f);
        if let Ok(w) = std::fs::OpenOptions::new().write(true).open(path) {
            let _ = w.set_len(old_len);
        }
    }
    written
}

/// The suggestions the user turned down: a photo (by content key) and a keyword, so the same one doesn't come back.
#[derive(Default)]
pub struct Dismissed {
    path: Option<PathBuf>,
    set: HashSet<String>,
    dirty: bool,
}

/// The photo and keyword in one string (the keyword in lower case).
fn pair(key: &str, keyword: &str) -> String {
    format!("{key}\u{1}{}", keyword.to_lowercase())
}

impl Dismissed {
    pub fn open(path: Option<PathBuf>) -> Dismissed {
        let items = path
            .as_deref()
            .and_then(|p| lightcraft_catalog::safe_file::read_regular(p, 64 << 20).ok())
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default();
        Dismissed { path, set: items.into_iter().collect(), dirty: false }
    }

    pub fn contains(&self, key: &str, keyword: &str) -> bool {
        self.set.contains(&pair(key, keyword))
    }

    pub fn insert(&mut self, key: &str, keyword: &str) {
        self.dirty |= self.set.insert(pair(key, keyword));
    }

    pub fn len(&self) -> usize {
        self.set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// Write the list if it changed.
    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = self.path.clone() else { return Ok(()) };
        if !self.dirty {
            return Ok(());
        }
        let mut items: Vec<&String> = self.set.iter().collect();
        items.sort();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        lightcraft_catalog::safe_file::write_atomic_nosync(&path, &serde_json::to_vec(&items).map_err(std::io::Error::other)?)?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lc-vtags-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn unit(v: &[f32]) -> Vec<f32> {
        let n = v.iter().map(|a| a * a).sum::<f32>().sqrt();
        v.iter().map(|a| a / n).collect()
    }

    #[test]
    fn vectors_survive_a_restart_and_stay_close() {
        let dir = temp("roundtrip");
        let path = dir.join(FILE);
        let v = unit(&[0.3, -0.5, 0.8, 0.1]);
        let mut a = Store::open(Some(path.clone()), "m1");
        a.insert("hash-a", &v);
        a.insert("hash-b", &unit(&[1.0, 0.0, 0.0, 0.0]));
        a.save().unwrap();
        a.insert("hash-c", &unit(&[0.0, 1.0, 0.0, 0.0]));
        a.save().unwrap();
        let b = Store::open(Some(path), "m1");
        assert_eq!(b.len(), 3);
        let back = b.get("hash-a").unwrap();
        let cos: f32 = back.iter().zip(&v).map(|(x, y)| x * y).sum();
        assert!(cos > 0.999, "{cos}");
        assert!(b.get("nothing").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_models_file_is_not_used_and_is_replaced() {
        let dir = temp("tag");
        let path = dir.join(FILE);
        let mut a = Store::open(Some(path.clone()), "m1");
        a.insert("k", &unit(&[1.0, 1.0]));
        a.save().unwrap();
        let mut b = Store::open(Some(path.clone()), "m2");
        assert!(b.is_empty(), "m1's vectors aren't m2's");
        b.insert("other", &unit(&[1.0, 2.0, 3.0]));
        b.save().unwrap();
        assert!(Store::open(Some(path.clone()), "m1").is_empty());
        assert_eq!(Store::open(Some(path), "m2").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_torn_tail_loses_only_the_torn_record_and_later_records_stay_aligned() {
        let dir = temp("torn");
        let path = dir.join(FILE);
        let mut a = Store::open(Some(path.clone()), "m");
        a.insert("one", &unit(&[1.0, 0.0, 1.0]));
        a.insert("two", &unit(&[0.0, 1.0, 1.0]));
        a.save().unwrap();
        // a crash in the middle of the next record
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(&[3, 0, b't', b'h']).unwrap();
        let mut b = Store::open(Some(path.clone()), "m");
        assert_eq!(b.len(), 2);
        b.insert("three", &unit(&[1.0, 1.0, 0.0]));
        b.save().unwrap();
        let c = Store::open(Some(path), "m");
        assert!(c.contains("one") && c.contains("two") && c.contains("three"), "{}", c.len());
        assert!(c.get("three").unwrap()[0] > 0.5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nonsense_is_not_kept() {
        let mut s = Store::open(None, "m");
        s.insert("a", &[1.0, 0.0]);
        s.insert("b", &[1.0, 0.0, 0.0]);
        s.insert("c", &[f32::NAN, 0.0]);
        s.insert("", &[1.0, 0.0]);
        s.insert(&"k".repeat(MAX_KEY + 1), &[1.0, 0.0]);
        assert_eq!(s.len(), 1, "only the first fits the width and is a real key");
        assert!(s.save().is_ok() && !s.has_unsaved(), "an in-memory store has nothing to write");
    }

    #[test]
    fn a_turned_down_suggestion_stays_turned_down() {
        let dir = temp("dismissed");
        let path = dir.join(DISMISSED_FILE);
        let mut d = Dismissed::open(Some(path.clone()));
        d.insert("hash-a", "Animals|Dog");
        d.save().unwrap();
        let d = Dismissed::open(Some(path));
        assert!(d.contains("hash-a", "animals|dog"), "case doesn't matter");
        assert!(!d.contains("hash-b", "Animals|Dog") && !d.contains("hash-a", "Animals|Cat"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
