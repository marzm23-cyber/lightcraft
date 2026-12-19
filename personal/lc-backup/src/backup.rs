//! Backup and test restore.

use crate::config::Config;
use crate::error::{Result, err};
use crate::s3::S3;
use crate::sigv4::hex;
use crate::state::{Entry, State};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Files above this are skipped and reported: one PUT holds the whole file in memory.
pub const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub uploaded: usize,
    pub unchanged: usize,
    pub failed: usize,
    pub too_large: usize,
    pub bytes_uploaded: u64,
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let ty = e.file_type()?;
        let path = e.path();
        if ty.is_dir() {
            walk(&path, out)?;
        } else if ty.is_file() && e.file_name() != ".DS_Store" {
            out.push(path); // symlinks are not followed
        }
    }
    Ok(())
}

/// The object key for a file: `prefix/<folder name>/<path inside folder>`.
fn object_key(prefix: &str, root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let name = root.file_name()?.to_string_lossy().into_owned();
    let mut parts = vec![name];
    for c in rel.components() {
        parts.push(c.as_os_str().to_str()?.to_string());
    }
    let tail = parts.join("/");
    let prefix = prefix.trim_matches('/');
    Some(if prefix.is_empty() { tail } else { format!("{prefix}/{tail}") })
}

fn mtime_ns(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0)
}

/// Back up every configured folder. State is saved after each file, so an interrupted run resumes
/// where it stopped. One line per file goes to `log`; it never contains the key.
pub fn run_backup(cfg: &Config, s3: &S3, state_path: &Path, log: &mut dyn Write) -> Result<Report> {
    cfg.check()?;
    let mut state = State::load(state_path)?;
    let remote: HashMap<String, u64> = s3.list(&format!("{}/", cfg.prefix.trim_matches('/')))?.into_iter().map(|r| (r.key, r.size)).collect();
    let mut report = Report::default();

    for root in &cfg.folders {
        if !root.is_dir() {
            writeln!(log, "SKIP folder missing: {}", root.display())?;
            report.failed += 1;
            continue;
        }
        let mut files = Vec::new();
        walk(root, &mut files)?;
        for file in files {
            let Some(key) = object_key(&cfg.prefix, root, &file) else {
                writeln!(log, "FAIL name not usable: {}", file.display())?;
                report.failed += 1;
                continue;
            };
            let meta = std::fs::metadata(&file)?;
            let (size, mtime) = (meta.len(), mtime_ns(&meta));
            if size > MAX_FILE {
                writeln!(log, "TOOLARGE {key} {size}")?;
                report.too_large += 1;
                continue;
            }
            // Same size and time as last run, and the bucket still holds it: nothing to do.
            if let Some(e) = state.files.get(&key)
                && e.size == size
                && e.mtime_ns == mtime
                && remote.get(&key) == Some(&size)
            {
                report.unchanged += 1;
                continue;
            }
            let sha = sha256_file(&file)?;
            // The state file may be lost: if the bucket's copy carries the same checksum, adopt it.
            if remote.get(&key) == Some(&size)
                && let Ok(Some(head)) = s3.head(&key)
                && head.sha256.as_deref() == Some(sha.as_str())
            {
                state.files.insert(key.clone(), Entry { size, mtime_ns: mtime, sha256: sha });
                state.save(state_path)?;
                report.unchanged += 1;
                continue;
            }
            match upload_verified(s3, &file, &key, size, &sha) {
                Ok(()) => {
                    state.files.insert(key.clone(), Entry { size, mtime_ns: mtime, sha256: sha });
                    state.save(state_path)?;
                    report.uploaded += 1;
                    report.bytes_uploaded += size;
                    writeln!(log, "UPLOAD {key} {size}")?;
                }
                Err(e) => {
                    report.failed += 1;
                    writeln!(log, "FAIL {key}: {e}")?;
                }
            }
        }
    }
    writeln!(log, "DONE uploaded={} unchanged={} failed={} too_large={}", report.uploaded, report.unchanged, report.failed, report.too_large)?;
    Ok(report)
}

fn upload_verified(s3: &S3, file: &Path, key: &str, size: u64, sha: &str) -> Result<()> {
    let body = std::fs::read(file)?;
    if body.len() as u64 != size {
        return err("the file changed while it was being read; it will be retried next run");
    }
    s3.put(key, &body, sha)?;
    match s3.head(key)? {
        Some(h) if h.size == size && h.sha256.as_deref() == Some(sha) => Ok(()),
        Some(_) => err("the bucket's copy does not match the file after upload"),
        None => err("the bucket does not list the file after upload"),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: usize,
    pub mismatched: usize,
    pub skipped_existing: usize,
}

/// Restore every object under `folder` (a path like `Originals/2026`, relative to the prefix) into `dest`.
/// Every file is checked against its stored SHA-256; a file that does not match is deleted and counted.
pub fn restore_folder(cfg: &Config, s3: &S3, folder: &str, dest: &Path, log: &mut dyn Write) -> Result<RestoreReport> {
    let base = {
        let p = cfg.prefix.trim_matches('/');
        if p.is_empty() { String::new() } else { format!("{p}/") }
    };
    let folder = folder.trim_matches('/');
    let objects = s3.list(&format!("{base}{folder}"))?;
    if objects.is_empty() {
        return err(format!("nothing in the bucket under {folder}"));
    }
    let mut rep = RestoreReport::default();
    for obj in objects {
        let rel = obj.key.strip_prefix(&base).unwrap_or(&obj.key);
        if rel.split('/').any(|s| s.is_empty() || s == ".." || s == ".") {
            return err(format!("refusing an unsafe name from the bucket: {rel}"));
        }
        let target = dest.join(rel);
        if target.exists() {
            writeln!(log, "EXISTS {rel}")?;
            rep.skipped_existing += 1;
            continue;
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = File::create(&target)?;
        let mut hasher = HashingWriter { inner: &mut file, hash: Sha256::new() };
        let (n, stored) = s3.get_into(&obj.key, &mut hasher)?;
        let actual = hex(&hasher.hash.finalize());
        file.flush()?;
        drop(file);
        if n == obj.size && stored.as_deref() == Some(actual.as_str()) {
            writeln!(log, "RESTORED {rel} {n}")?;
            rep.restored += 1;
        } else {
            std::fs::remove_file(&target)?;
            writeln!(log, "MISMATCH {rel}")?;
            rep.mismatched += 1;
        }
    }
    writeln!(log, "RESTORE DONE restored={} mismatched={} existing={}", rep.restored, rep.mismatched, rep.skipped_existing)?;
    Ok(rep)
}

struct HashingWriter<'a> {
    inner: &'a mut File,
    hash: Sha256,
}

impl Write for HashingWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
