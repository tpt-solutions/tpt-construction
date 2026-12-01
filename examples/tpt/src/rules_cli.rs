// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Installed verify rule sets: `tpt rules` and store lookup for `tpt verify`.
//!
//! A separate store from the takeoff packs. Takeoff packs and verify rule sets
//! use different formats, and a rule set has no takeoff samples, so one store
//! would need a kind field and a format change. Layout:
//!
//! ```text
//! <root>/<namespace>/<name>/<version>.json
//! <root>/<namespace>/<name>/pin.txt        (optional, pinned version)
//! ```
//!
//! Installs are checked before they are written: the rules must build, and every
//! self-test sample must produce its declared failure count. The same bytes
//! reinstalled are a no-op. A different file under an existing version is refused.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tpt_c_verify::declarative::DeclarativeRuleSet;

/// Directory holding installed verify rule sets.
pub fn rules_dir(explicit: Option<&str>) -> PathBuf {
    if let Some(d) = explicit {
        return PathBuf::from(d);
    }
    if let Ok(d) = std::env::var("TPT_RULES_DIR") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    Path::new(&home).join(".tpt").join("rules")
}

/// Parse, self-test and check a rule-set document. Returns the parsed set.
pub fn check_document(text: &str) -> Result<DeclarativeRuleSet, String> {
    let doc = DeclarativeRuleSet::from_json(text).map_err(|e| e.to_string())?;
    if !tpt_c_qto_pack::valid_id(&doc.meta.id) {
        return Err(
            "meta.id must be `namespace/name` with lowercase letters, digits and hyphens".into(),
        );
    }
    if tpt_c_qto_pack::parse_version(&doc.meta.version).is_none() {
        return Err("meta.version must be MAJOR.MINOR.PATCH with numbers only".into());
    }
    doc.check_samples().map_err(|e| e.to_string())?;
    Ok(doc)
}

fn dir_of(root: &Path, id: &str) -> PathBuf {
    root.join(id)
}

fn version_file(root: &Path, id: &str, version: &str) -> PathBuf {
    dir_of(root, id).join(format!("{version}.json"))
}

/// Installed versions of an id, oldest first (numeric order).
pub fn versions(root: &Path, id: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir_of(root, id)) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .filter(|v| tpt_c_qto_pack::parse_version(v).is_some())
        .collect();
    found.sort_by_key(|v| tpt_c_qto_pack::parse_version(v));
    found
}

/// The pinned version of an id, if one is pinned.
pub fn pinned(root: &Path, id: &str) -> Option<String> {
    fs::read_to_string(dir_of(root, id).join("pin.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Install a rule-set document. Returns `true` if it was written, `false` if the
/// same bytes were already installed.
pub fn install(root: &Path, text: &str) -> Result<bool, String> {
    let doc = check_document(text)?;
    let (id, version) = (doc.meta.id.as_str(), doc.meta.version.as_str());
    let file = version_file(root, id, version);
    if file.exists() {
        let existing =
            fs::read_to_string(&file).map_err(|e| format!("read {}: {e}", file.display()))?;
        if existing == text {
            return Ok(false);
        }
        return Err(format!(
            "{id} {version} is already installed with different contents; bump the version"
        ));
    }
    let dir = dir_of(root, id);
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let tmp = dir.join(format!("{version}.json.tmp"));
    fs::write(&tmp, text).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &file).map_err(|e| format!("install {}: {e}", file.display()))?;
    Ok(true)
}

/// Load a rule set by id: the given version, else the pinned one, else the newest.
pub fn load(root: &Path, id: &str, version: Option<&str>) -> Result<DeclarativeRuleSet, String> {
    let chosen = match version {
        Some(v) => v.to_string(),
        None => match pinned(root, id) {
            Some(p) => p,
            None => versions(root, id)
                .pop()
                .ok_or_else(|| format!("no installed rule set `{id}`"))?,
        },
    };
    let file = version_file(root, id, &chosen);
    let text = fs::read_to_string(&file)
        .map_err(|_| format!("`{id}` version {chosen} is not installed"))?;
    DeclarativeRuleSet::from_json(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Pin an installed version, so that loads without a version use it.
pub fn pin(root: &Path, id: &str, version: &str) -> Result<(), String> {
    if !version_file(root, id, version).exists() {
        return Err(format!("{id} {version} is not installed"));
    }
    fs::write(dir_of(root, id).join("pin.txt"), format!("{version}\n")).map_err(|e| e.to_string())
}

/// Remove the pin for an id.
pub fn unpin(root: &Path, id: &str) -> Result<(), String> {
    match fs::remove_file(dir_of(root, id).join("pin.txt")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Remove one installed version, or every version when `version` is `None`.
pub fn remove(root: &Path, id: &str, version: Option<&str>) -> Result<usize, String> {
    let targets: Vec<String> = match version {
        Some(v) => vec![v.to_string()],
        None => versions(root, id),
    };
    if targets.is_empty() {
        return Err(format!("no installed rule set `{id}`"));
    }
    for v in &targets {
        let file = version_file(root, id, v);
        fs::remove_file(&file).map_err(|e| format!("remove {}: {e}", file.display()))?;
    }
    if versions(root, id).is_empty() {
        let _ = fs::remove_file(dir_of(root, id).join("pin.txt"));
        let _ = fs::remove_dir(dir_of(root, id));
    }
    Ok(targets.len())
}

/// Every installed id with its versions and pin, sorted by id.
pub fn list(root: &Path) -> Vec<(String, Vec<String>, Option<String>)> {
    let mut out = Vec::new();
    let Ok(namespaces) = fs::read_dir(root) else {
        return out;
    };
    for ns in namespaces.filter_map(|e| e.ok()) {
        let Ok(names) = fs::read_dir(ns.path()) else {
            continue;
        };
        for name in names.filter_map(|e| e.ok()) {
            let id = format!(
                "{}/{}",
                ns.file_name().to_string_lossy(),
                name.file_name().to_string_lossy()
            );
            let vs = versions(root, &id);
            if !vs.is_empty() {
                let pin = pinned(root, &id);
                out.push((id, vs, pin));
            }
        }
    }
    out.sort();
    out
}

/// Resolve a `tpt verify` rule argument: an existing file, or an installed id
/// (`namespace/name`, optionally `@version`).
pub fn resolve(root: &Path, arg: &str) -> Result<DeclarativeRuleSet, String> {
    if Path::new(arg).is_file() {
        let text = fs::read_to_string(arg).map_err(|e| format!("read {arg}: {e}"))?;
        return DeclarativeRuleSet::from_json(&text).map_err(|e| format!("{arg}: {e}"));
    }
    let (id, version) = match arg.split_once('@') {
        Some((id, v)) => (id, Some(v)),
        None => (arg, None),
    };
    load(root, id, version)
}

/// Run `tpt rules <subcommand>`.
pub fn run(args: &[String]) -> ExitCode {
    let mut dir_arg: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--rules-dir" {
            i += 1;
            dir_arg = args.get(i).cloned();
        } else {
            rest.push(args[i].clone());
        }
        i += 1;
    }
    let root = rules_dir(dir_arg.as_deref());
    let result: Result<String, String> = match rest.first().map(String::as_str) {
        Some("install") => match rest.get(1) {
            Some(path) => fs::read_to_string(path)
                .map_err(|e| format!("read {path}: {e}"))
                .and_then(|text| install(&root, &text))
                .map(|written| {
                    if written {
                        format!("installed {path}")
                    } else {
                        format!("{path} is already installed")
                    }
                }),
            None => Err("usage: tpt rules install <FILE>".into()),
        },
        Some("list") => Ok(list(&root)
            .into_iter()
            .map(|(id, vs, pin)| {
                let pin = pin.map(|p| format!(" (pinned {p})")).unwrap_or_default();
                format!("{id}  {}{pin}", vs.join(", "))
            })
            .collect::<Vec<_>>()
            .join("\n")),
        Some("remove") => match rest.get(1) {
            Some(id) => remove(&root, id, rest.get(2).map(String::as_str))
                .map(|n| format!("removed {n} version(s) of {id}")),
            None => Err("usage: tpt rules remove <ID> [VERSION]".into()),
        },
        Some("pin") => match (rest.get(1), rest.get(2)) {
            (Some(id), Some(v)) => pin(&root, id, v).map(|_| format!("pinned {id} {v}")),
            _ => Err("usage: tpt rules pin <ID> <VERSION>".into()),
        },
        Some("unpin") => match rest.get(1) {
            Some(id) => unpin(&root, id).map(|_| format!("unpinned {id}")),
            None => Err("usage: tpt rules unpin <ID>".into()),
        },
        _ => Err(
            "usage: tpt rules <install FILE | list | remove ID [VERSION] | pin ID VERSION | unpin ID> [--rules-dir DIR]"
                .into(),
        ),
    };
    match result {
        Ok(text) => {
            if !text.is_empty() {
                println!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tpt-rules-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn document(version: &str, expect_failed: usize) -> String {
        format!(
            r#"{{
              "meta": {{"id": "acme/walls", "version": "{version}", "title": "Walls", "source": "convention"}},
              "rules": [{{"id": "V-01", "title": "Walls have volume", "category": "Wall",
                          "constraint": {{"MinQuantity": {{"name": "GrossVolume", "min": 0.5}}}}}}],
              "samples": [{{"name": "empty", "expect_failed": {expect_failed},
                            "model": {{"id": "00000000-0000-0000-0000-000000000000", "name": "E",
                                      "default_system": "master_format"}}}}]
            }}"#
        )
    }

    #[test]
    fn install_list_pin_and_load_round_trip() {
        let root = temp_root("round");
        assert_eq!(install(&root, &document("0.1.0", 0)), Ok(true));
        assert_eq!(install(&root, &document("0.2.0", 0)), Ok(true));
        assert_eq!(install(&root, &document("0.2.0", 0)), Ok(false));
        assert_eq!(versions(&root, "acme/walls"), vec!["0.1.0", "0.2.0"]);
        assert_eq!(
            load(&root, "acme/walls", None).unwrap().meta.version,
            "0.2.0"
        );
        pin(&root, "acme/walls", "0.1.0").unwrap();
        assert_eq!(
            load(&root, "acme/walls", None).unwrap().meta.version,
            "0.1.0"
        );
        assert_eq!(list(&root)[0].0, "acme/walls");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_changed_document_under_an_installed_version_is_refused() {
        let root = temp_root("changed");
        install(&root, &document("0.1.0", 0)).unwrap();
        let changed = document("0.1.0", 0).replace("0.5", "0.6");
        assert!(install(&root, &changed).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failing_sample_or_missing_samples_are_refused() {
        let root = temp_root("samples");
        // The empty model has no walls, so the sample expects 0 failures; 1 is wrong.
        assert!(install(&root, &document("0.1.0", 1)).is_err());
        let no_samples = r#"{"meta": {"id": "acme/x", "version": "0.1.0", "title": "X", "source": "c"},
                             "rules": []}"#;
        assert!(install(&root, no_samples).is_err());
        assert!(versions(&root, "acme/x").is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_takes_one_version_or_all() {
        let root = temp_root("remove");
        install(&root, &document("0.1.0", 0)).unwrap();
        install(&root, &document("0.2.0", 0)).unwrap();
        assert_eq!(remove(&root, "acme/walls", Some("0.1.0")), Ok(1));
        assert_eq!(versions(&root, "acme/walls"), vec!["0.2.0"]);
        assert_eq!(remove(&root, "acme/walls", None), Ok(1));
        assert!(list(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
