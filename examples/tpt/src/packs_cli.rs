// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `tpt pack` subcommands and pack selection for `tpt qto`.
//!
//! Packs live in a store directory: `--packs-dir DIR`, else the `TPT_PACKS_DIR`
//! environment variable, else `~/.tpt/packs`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tpt_c_qto_pack::store::{InstallOutcome, PackStore};
use tpt_c_qto_pack::{sha256_hex, Pack, GENERIC_PACK_ID};

const PACK_HELP: &str = "tpt pack — install, update, pin and remove takeoff rule packs

USAGE:
    tpt pack install <FILE.json|https://URL>   Check and install a pack (or a newer version)
    tpt pack update <FILE.json|https://URL>    Same as install; reports the version it replaced
    tpt pack list                         Installed packs, versions, and the active version
    tpt pack pin <ID> <VERSION>           Use this version by default
    tpt pack unpin <ID>                   Use the highest installed version by default
    tpt pack remove <ID> [--version V]    Remove one version, or every version of the pack
    tpt pack check <FILE.json|https://URL>     Check a pack and run its samples, without installing

OPTIONS:
    --packs-dir <DIR>    Store directory (default: $TPT_PACKS_DIR, else ~/.tpt/packs)
    --sha256 <HEX>       Refuse the pack unless its file has this SHA-256 (recommended for URLs)

URLs must be https. Downloads use the system `curl`, are capped at 5 MB, and follow
only https redirects. Each installed pack keeps an origin.txt beside it.

A pack is one JSON file. Its samples run before it is accepted, and an installed version
cannot be replaced by different content under the same version number.
";

pub fn help() -> &'static str {
    PACK_HELP
}

/// The store directory for this invocation.
pub fn packs_dir(explicit: Option<&str>) -> PathBuf {
    if let Some(d) = explicit {
        return PathBuf::from(d);
    }
    if let Ok(d) = std::env::var("TPT_PACKS_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    Path::new(&home).join(".tpt").join("packs")
}

/// Select the pack named by `--pack`: a file path if one exists, else an installed id.
/// The bundled generic pack is installed on first use.
pub fn select_pack(arg: &str, store: &PackStore) -> Result<Pack, String> {
    if Path::new(arg).is_file() {
        let bytes = std::fs::read(arg).map_err(|e| format!("read {arg}: {e}"))?;
        return Pack::from_bytes(&bytes).map_err(|e| format!("{arg}: {e}"));
    }
    if arg == GENERIC_PACK_ID {
        store.ensure_generic().map_err(|e| e.to_string())?;
    }
    store.load(arg, None).map_err(|e| e.to_string())
}

/// Largest pack file accepted from a URL, in bytes.
const MAX_PACK_BYTES: u64 = 5 * 1024 * 1024;

/// Read a pack from a file path or an https URL, and check it against `expected_sha`
/// if one was given. Returns the bytes and a short description of where they came from.
fn read_source(arg: &str, expected_sha: Option<&str>) -> Result<(Vec<u8>, String), String> {
    let (bytes, origin) = if arg.starts_with("https://") {
        (fetch_https(arg)?, arg.to_string())
    } else if arg.starts_with("http://") {
        return Err("refusing http://; use an https:// URL".into());
    } else {
        let bytes = std::fs::read(arg).map_err(|e| format!("read {arg}: {e}"))?;
        (bytes, format!("file {arg}"))
    };
    if let Some(expected) = expected_sha {
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(format!(
                "sha256 mismatch for {origin}: expected {expected}, got {actual}; the pack was not installed"
            ));
        }
    }
    Ok((bytes, origin))
}

/// Download an https URL with the system `curl`. No shell is involved, and curl itself
/// refuses non-https schemes, redirects to non-https, and bodies above the size cap.
fn fetch_https(url: &str) -> Result<Vec<u8>, String> {
    let output = std::process::Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "60",
            "--max-filesize",
        ])
        .arg(MAX_PACK_BYTES.to_string())
        .arg(url)
        .output()
        .map_err(|e| {
            format!("could not run curl ({e}); install curl, or download the file and install it from disk")
        })?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!("download failed from {url}: {why}"));
    }
    if output.stdout.len() as u64 > MAX_PACK_BYTES {
        return Err(format!("{url} is larger than {MAX_PACK_BYTES} bytes"));
    }
    Ok(output.stdout)
}

/// Run `tpt pack <args...>`.
pub fn run(args: &[String]) -> ExitCode {
    let mut dir: Option<String> = None;
    let mut version_flag: Option<String> = None;
    let mut sha_flag: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--packs-dir" => {
                i += 1;
                dir = args.get(i).cloned();
            }
            "--version" => {
                i += 1;
                version_flag = args.get(i).cloned();
            }
            "--sha256" => {
                i += 1;
                sha_flag = args.get(i).cloned();
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    let store = PackStore::open(packs_dir(dir.as_deref()));
    let result = match rest.first().map(String::as_str) {
        Some("install") | Some("update") => match rest.get(1) {
            Some(file) => install(&store, file, sha_flag.as_deref()),
            None => Err("usage: tpt pack install <FILE.json>".into()),
        },
        Some("list") => list(&store),
        Some("pin") => match (rest.get(1), rest.get(2)) {
            (Some(id), Some(v)) => store
                .pin(id, v)
                .map(|()| println!("{id} pinned to {v}"))
                .map_err(|e| e.to_string()),
            _ => Err("usage: tpt pack pin <ID> <VERSION>".into()),
        },
        Some("unpin") => match rest.get(1) {
            Some(id) => store
                .unpin(id)
                .map(|()| println!("{id} unpinned"))
                .map_err(|e| e.to_string()),
            None => Err("usage: tpt pack unpin <ID>".into()),
        },
        Some("remove") => match rest.get(1) {
            Some(id) => store
                .remove(id, version_flag.as_deref())
                .map(|()| match &version_flag {
                    Some(v) => println!("{id} {v} removed"),
                    None => println!("{id} removed"),
                })
                .map_err(|e| e.to_string()),
            None => Err("usage: tpt pack remove <ID> [--version V]".into()),
        },
        Some("check") => match rest.get(1) {
            Some(file) => check(file, sha_flag.as_deref()),
            None => Err("usage: tpt pack check <FILE.json>".into()),
        },
        _ => Err(
            "usage: tpt pack <install|update|list|pin|unpin|remove|check> (run `tpt pack --help`)"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn install(store: &PackStore, source: &str, expected_sha: Option<&str>) -> Result<(), String> {
    let (bytes, origin) = read_source(source, expected_sha)?;
    match store
        .install_with_origin(&bytes, &origin)
        .map_err(|e| e.to_string())?
    {
        InstallOutcome::Installed {
            id,
            version,
            sha256,
            previous_active,
        } => {
            match previous_active {
                Some(old) if old != version => {
                    println!("{id} updated {old} -> {version}")
                }
                Some(_) => println!("{id} {version} installed"),
                None => println!("{id} {version} installed"),
            }
            println!("sha256 {sha256}");
            // An update does not override a pin, so say which version is now active.
            if let Some(active) = store.active_version(&id).map_err(|e| e.to_string())? {
                if active != version {
                    println!("{id} stays on {active} (pinned); run `tpt pack unpin {id}` to use {version}");
                }
            }
        }
        InstallOutcome::Unchanged { id, version } => {
            println!("{id} {version} is already installed (same content)");
        }
    }
    Ok(())
}

fn list(store: &PackStore) -> Result<(), String> {
    let packs = store.list().map_err(|e| e.to_string())?;
    if packs.is_empty() {
        println!("no packs installed in {}", store.root().display());
        return Ok(());
    }
    for p in packs {
        let pin = match &p.pinned {
            Some(v) => format!(" (pinned to {v})"),
            None => String::new(),
        };
        println!(
            "{}  active {}{}  installed: {}",
            p.id,
            p.active.as_deref().unwrap_or("-"),
            pin,
            p.versions.join(", ")
        );
    }
    Ok(())
}

fn check(source: &str, expected_sha: Option<&str>) -> Result<(), String> {
    let (bytes, origin) = read_source(source, expected_sha)?;
    let pack = Pack::from_bytes(&bytes).map_err(|e| format!("{origin}: {e}"))?;
    println!(
        "ok: {} {} — {} rules, {} samples passed",
        pack.manifest.id,
        pack.manifest.version,
        pack.manifest.rules.len(),
        pack.manifest.samples.len()
    );
    println!("sha256 {}", pack.sha256);
    Ok(())
}
