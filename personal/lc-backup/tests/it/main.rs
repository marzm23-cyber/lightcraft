mod mock;

use lc_backup::backup::{restore_folder, run_backup};
use lc_backup::config::Config;
use lc_backup::keystore::{Credentials, MemoryStore, SecretStore};
use lc_backup::s3::S3;
use lc_backup::sigv4::{SignInput, authorization, sha256_hex};
use mock::Mock;
use std::error::Error;
use std::path::{Path, PathBuf};

type R = Result<(), Box<dyn Error>>;

fn creds() -> Credentials {
    Credentials { key_id: "TESTKEYID".into(), secret: "test-secret-not-real".into() }
}

fn temp(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("lc-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn setup(name: &str, mock: &Mock) -> Result<(PathBuf, Config, S3), Box<dyn Error>> {
    let root = temp(name)?;
    let originals = root.join("Originals");
    std::fs::create_dir_all(originals.join("2026"))?;
    std::fs::write(originals.join("2026/a.dng"), vec![1u8; 5000])?;
    std::fs::write(originals.join("2026/a.xmp"), b"<x:xmpmeta/>")?;
    std::fs::write(originals.join("b.dng"), vec![2u8; 3000])?;
    let cfg = Config {
        endpoint: mock.endpoint(),
        region: "us-west-004".into(),
        bucket: "test-bucket".into(),
        prefix: "lightcraft".into(),
        folders: vec![originals],
    };
    let s3 = S3::new(&cfg.endpoint, &cfg.region, &cfg.bucket, creds())?;
    Ok((root, cfg, s3))
}

fn run(cfg: &Config, s3: &S3, state: &Path) -> Result<lc_backup::backup::Report, Box<dyn Error>> {
    let mut log = Vec::new();
    let r = run_backup(cfg, s3, state, &mut log)?;
    let text = String::from_utf8(log)?;
    assert!(!text.contains("test-secret-not-real"), "the key must never reach the log");
    Ok(r)
}

#[test]
fn signing_matches_the_published_aws_example() {
    // The "GET Object with Range header" example from the AWS Signature Version 4 documentation.
    let empty = sha256_hex(b"");
    let auth = authorization(&SignInput {
        method: "GET",
        path: "/test.txt",
        query: &[],
        headers: &[
            ("host", "examplebucket.s3.amazonaws.com"),
            ("range", "bytes=0-9"),
            ("x-amz-content-sha256", &empty),
            ("x-amz-date", "20130524T000000Z"),
        ],
        payload_hash: &empty,
        region: "us-east-1",
        access_key: "AKIAIOSFODNN7EXAMPLE",
        secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        amz_date: "20130524T000000Z",
    });
    assert!(auth.ends_with("Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"), "{auth}");
}

#[test]
fn first_run_uploads_second_run_uploads_nothing() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("two-runs", &mock)?;
    let state = root.join("state.json");
    let first = run(&cfg, &s3, &state)?;
    assert_eq!(first.uploaded, 3);
    assert_eq!(first.failed, 0);
    assert!(mock.has("lightcraft/Originals/2026/a.xmp"), "sidecars go up with the originals");
    let puts_after_first = mock.puts();
    let second = run(&cfg, &s3, &state)?;
    assert_eq!(second.uploaded, 0);
    assert_eq!(second.unchanged, 3);
    assert_eq!(mock.puts(), puts_after_first);
    Ok(())
}

#[test]
fn a_changed_file_uploads_again_and_only_that_one() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("changed", &mock)?;
    let state = root.join("state.json");
    run(&cfg, &s3, &state)?;
    std::fs::write(root.join("Originals/b.dng"), vec![9u8; 3100])?;
    let again = run(&cfg, &s3, &state)?;
    assert_eq!(again.uploaded, 1);
    assert_eq!(again.unchanged, 2);
    Ok(())
}

#[test]
fn a_lost_state_file_does_not_cause_a_re_upload() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("lost-state", &mock)?;
    run(&cfg, &s3, &root.join("state.json"))?;
    let puts = mock.puts();
    let again = run(&cfg, &s3, &root.join("fresh-state.json"))?;
    assert_eq!(again.uploaded, 0);
    assert_eq!(mock.puts(), puts);
    Ok(())
}

#[test]
fn an_interrupted_run_resumes_with_the_remaining_files() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("resume", &mock)?;
    let state = root.join("state.json");
    mock.fail_puts_after(1);
    let broken = run(&cfg, &s3, &state)?;
    assert_eq!(broken.uploaded, 1);
    assert_eq!(broken.failed, 2);
    mock.fail_puts_after(usize::MAX);
    let resumed = run(&cfg, &s3, &state)?;
    assert_eq!(resumed.uploaded, 2, "only the files that did not make it");
    assert_eq!(resumed.unchanged, 1);
    Ok(())
}

#[test]
fn restore_matches_checksums_and_catches_damage() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("restore", &mock)?;
    run(&cfg, &s3, &root.join("state.json"))?;

    let dest = root.join("restored");
    let mut log = Vec::new();
    let ok = restore_folder(&cfg, &s3, "Originals/2026", &dest, &mut log)?;
    assert_eq!(ok.restored, 2);
    assert_eq!(ok.mismatched, 0);
    let original = std::fs::read(root.join("Originals/2026/a.dng"))?;
    let restored = std::fs::read(dest.join("Originals/2026/a.dng"))?;
    assert_eq!(sha256_hex(&original), sha256_hex(&restored));

    mock.corrupt("lightcraft/Originals/b.dng");
    let dest2 = root.join("restored2");
    let bad = restore_folder(&cfg, &s3, "Originals/b.dng", &dest2, &mut log)?;
    assert_eq!(bad.mismatched, 1);
    assert!(!dest2.join("Originals/b.dng").exists(), "a damaged file is not left behind");

    // Restore never overwrites what is already there.
    let again = restore_folder(&cfg, &s3, "Originals/2026", &dest, &mut log)?;
    assert_eq!(again.skipped_existing, 2);
    Ok(())
}

#[test]
fn requests_are_signed_with_the_key_and_carry_the_payload_hash() -> R {
    let mock = Mock::start()?;
    let (root, cfg, s3) = setup("signed", &mock)?;
    run(&cfg, &s3, &root.join("state.json"))?;
    assert!(mock.all_requests_signed());
    assert!(mock.all_puts_hash_matches_body());
    Ok(())
}

#[test]
fn the_key_store_round_trips_and_hides_the_secret() -> R {
    let store = MemoryStore::default();
    assert!(store.load()?.is_none());
    store.save(&creds())?;
    let back = store.load()?.ok_or("missing")?;
    assert_eq!(back.key_id, "TESTKEYID");
    assert!(!format!("{back:?}").contains("test-secret-not-real"));
    Ok(())
}
