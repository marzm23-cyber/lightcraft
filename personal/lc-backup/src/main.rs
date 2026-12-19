//! Command line: `lc-backup set-key | run | restore <folder> <dest> | init ...`

use lc_backup::backup::{restore_folder, run_backup};
use lc_backup::config::{Config, home_dir};
use lc_backup::error::{Error, Result, err};
use lc_backup::keystore::{Credentials, os_store};
use lc_backup::s3::S3;
use std::io::{BufRead, Write};
use std::path::PathBuf;

const HELP: &str = "lc-backup: back up to Backblaze B2

  lc-backup init <endpoint> <region> <bucket> <folder> [<folder> ...]
      Write the settings file (~/.lightcraft-backup/config.json). No key is stored there.
  lc-backup set-key
      Ask for the B2 key ID and key, and store them in the macOS keychain.
  lc-backup run
      Upload new or changed files, check each one, skip the rest.
  lc-backup restore <folder in bucket> <empty destination folder>
      Test restore of one folder; every file is checked against its checksum.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = real_main(&args) {
        eprintln!("lc-backup: {e}");
        std::process::exit(1);
    }
}

fn prompt(label: &str, hidden: bool) -> Result<String> {
    print!("{label}: ");
    std::io::stdout().flush()?;
    if hidden {
        let _ = std::process::Command::new("stty").arg("-echo").status();
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if hidden {
        let _ = std::process::Command::new("stty").arg("echo").status();
        println!();
    }
    read?;
    Ok(line.trim().to_string())
}

fn real_main(args: &[String]) -> Result<()> {
    let dir = home_dir()?;
    let cfg_path = dir.join("config.json");
    let state_path = dir.join("state.json");
    match args.first().map(String::as_str) {
        Some("init") if args.len() >= 5 => {
            let cfg = Config {
                endpoint: args[1].clone(),
                region: args[2].clone(),
                bucket: args[3].clone(),
                prefix: "lightcraft".into(),
                folders: args[4..].iter().map(PathBuf::from).collect(),
            };
            cfg.check()?;
            cfg.save(&cfg_path)?;
            println!("Settings written to {}", cfg_path.display());
            Ok(())
        }
        Some("set-key") => {
            let store = os_store()?;
            let key_id = prompt("B2 key ID", false)?;
            let secret = prompt("B2 application key (not shown)", true)?;
            if key_id.is_empty() || secret.is_empty() {
                return err("both the key ID and the key are needed");
            }
            store.save(&Credentials { key_id, secret })?;
            println!("Saved in the macOS keychain.");
            Ok(())
        }
        Some("run") => {
            let (cfg, s3) = connect(&cfg_path)?;
            std::fs::create_dir_all(&dir)?;
            let mut log = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("runs.log"))?;
            writeln!(log, "RUN {}", chrono::Utc::now().to_rfc3339())?;
            let r = run_backup(&cfg, &s3, &state_path, &mut log)?;
            println!(
                "Uploaded {} ({} bytes), unchanged {}, failed {}, too large {}. Log: {}",
                r.uploaded,
                r.bytes_uploaded,
                r.unchanged,
                r.failed,
                r.too_large,
                dir.join("runs.log").display()
            );
            if r.failed > 0 { err("some files failed; run again to retry them") } else { Ok(()) }
        }
        Some("restore") if args.len() == 3 => {
            let (cfg, s3) = connect(&cfg_path)?;
            let dest = PathBuf::from(&args[2]);
            let mut log = std::io::stdout();
            let r = restore_folder(&cfg, &s3, &args[1], &dest, &mut log)?;
            if r.mismatched > 0 { err("some files did not match their checksum and were removed") } else { Ok(()) }
        }
        _ => {
            println!("{HELP}");
            Ok(())
        }
    }
}

fn connect(cfg_path: &std::path::Path) -> Result<(Config, S3)> {
    let cfg = Config::load(cfg_path)?;
    let creds = os_store()?.load()?.ok_or_else(|| Error("no key yet: run `lc-backup set-key` first".into()))?;
    let s3 = S3::new(&cfg.endpoint, &cfg.region, &cfg.bucket, creds)?;
    Ok((cfg, s3))
}
