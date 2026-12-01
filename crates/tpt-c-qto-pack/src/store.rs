// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A plugin-style store for packs, kept as plain files:
//!
//! ```text
//! <root>/<namespace>/<name>/<version>/pack.json
//! <root>/<namespace>/<name>/pin          (optional: the version to use, as text)
//! ```
//!
//! - **Install** checks the pack first. Installing a version that is already present
//!   with the same bytes does nothing. Installing a different file under an existing
//!   version is refused, so a version number always means one set of rules.
//! - **Update** is an install of a newer version. The active version is then the
//!   highest installed one, unless a pin says otherwise.
//! - **Pin** makes one installed version the active one, for reproducible work or a
//!   rollback. **Unpin** goes back to the highest version.
//! - **Remove** deletes one version, or every version of a pack.
//!
//! Writes go to a temporary file and are then renamed, so an interrupted install
//! leaves no half-written pack behind.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{parse_version, valid_id, Pack, PackError, GENERIC_PACK_ID, GENERIC_PACK_JSON};

const PACK_FILE: &str = "pack.json";
const PIN_FILE: &str = "pin";
const ORIGIN_FILE: &str = "origin.txt";

/// The outcome of [`PackStore::install`].
#[derive(Clone, Debug, PartialEq)]
pub enum InstallOutcome {
    /// The pack is now installed. `previous_active` is the version that was active before,
    /// so a caller can report an update.
    Installed {
        /// Pack id.
        id: String,
        /// Installed version.
        version: String,
        /// SHA-256 of the installed file.
        sha256: String,
        /// The version that was active before this install, if any.
        previous_active: Option<String>,
    },
    /// This exact version was already installed with the same content.
    Unchanged {
        /// Pack id.
        id: String,
        /// The version already present.
        version: String,
    },
}

/// A pack id with its installed versions.
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledPack {
    /// Pack id.
    pub id: String,
    /// Installed versions, lowest first.
    pub versions: Vec<String>,
    /// The version used by default: the pin if set, otherwise the highest.
    pub active: Option<String>,
    /// The pinned version, if a pin is set.
    pub pinned: Option<String>,
}

/// A directory of installed packs.
#[derive(Clone, Debug)]
pub struct PackStore {
    root: PathBuf,
}

impl PackStore {
    /// A store rooted at `root`. The directory is created on first install.
    pub fn open(root: impl Into<PathBuf>) -> Self {
        PackStore { root: root.into() }
    }

    /// The root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn pack_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Check and install a pack from its bytes.
    ///
    /// # Errors
    ///
    /// Returns the pack's own errors if it does not pass its checks, and
    /// [`PackError::Store`] if this version is already installed with different content.
    pub fn install(&self, bytes: &[u8]) -> Result<InstallOutcome, PackError> {
        self.install_with_origin(bytes, "local file")
    }

    /// Check and install a pack, recording where it came from in `origin.txt` beside
    /// the pack. The origin is text such as a URL, the time it was fetched, and the hash.
    /// It is not part of the pack's identity, so it does not affect checks.
    ///
    /// # Errors
    ///
    /// As for [`PackStore::install`].
    pub fn install_with_origin(
        &self,
        bytes: &[u8],
        origin: &str,
    ) -> Result<InstallOutcome, PackError> {
        let pack = Pack::from_bytes(bytes)?;
        let id = pack.manifest.id.clone();
        let version = pack.manifest.version.clone();
        let dir = self.pack_dir(&id).join(&version);
        let file = dir.join(PACK_FILE);
        if file.exists() {
            let existing = fs::read(&file).map_err(io)?;
            let same = Pack::from_bytes(&existing)
                .map(|p| p.sha256 == pack.sha256)
                .unwrap_or(false);
            return if same {
                Ok(InstallOutcome::Unchanged { id, version })
            } else {
                Err(PackError::Store(format!(
                    "{id} {version} is already installed with different content; bump the version"
                )))
            };
        }
        let previous_active = self.active_version(&id)?;
        fs::create_dir_all(&dir).map_err(io)?;
        let tmp = dir.join(format!("{PACK_FILE}.tmp"));
        fs::write(&tmp, bytes).map_err(io)?;
        fs::rename(&tmp, &file).map_err(io)?;
        let fetched = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        fs::write(
            dir.join(ORIGIN_FILE),
            format!(
                "origin: {origin}
fetched_unix: {fetched}
sha256: {}
",
                pack.sha256
            ),
        )
        .map_err(io)?;
        Ok(InstallOutcome::Installed {
            id,
            version,
            sha256: pack.sha256,
            previous_active,
        })
    }

    /// Install the bundled generic pack if no version of it is present.
    ///
    /// # Errors
    ///
    /// Returns an error only if the store cannot be written.
    pub fn ensure_generic(&self) -> Result<(), PackError> {
        if self.versions(GENERIC_PACK_ID)?.is_empty() {
            self.install(GENERIC_PACK_JSON.as_bytes())?;
        }
        Ok(())
    }

    /// Every installed pack, sorted by id.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Io`] if the store cannot be read.
    pub fn list(&self) -> Result<Vec<InstalledPack>, PackError> {
        let mut out = Vec::new();
        if !self.root.exists() {
            return Ok(out);
        }
        for ns in read_dirs(&self.root)? {
            for name in read_dirs(&ns)? {
                let id = format!("{}/{}", file_name(&ns), file_name(&name));
                if !valid_id(&id) {
                    continue;
                }
                let versions = self.versions(&id)?;
                if versions.is_empty() {
                    continue;
                }
                let pinned = self.pin_of(&id)?;
                let active = self.active_version(&id)?;
                out.push(InstalledPack {
                    id,
                    versions,
                    active,
                    pinned,
                });
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// Installed versions of a pack, lowest first. Empty if none.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Store`] for an invalid id, and [`PackError::Io`] on read failure.
    pub fn versions(&self, id: &str) -> Result<Vec<String>, PackError> {
        check_id(id)?;
        let dir = self.pack_dir(id);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut found: Vec<(String, (u64, u64, u64))> = read_dirs(&dir)?
            .iter()
            .filter(|d| d.join(PACK_FILE).exists())
            .filter_map(|d| {
                let name = file_name(d);
                parse_version(&name).map(|v| (name, v))
            })
            .collect();
        found.sort_by_key(|(_, v)| *v);
        Ok(found.into_iter().map(|(n, _)| n).collect())
    }

    /// The version used by default: the pin if one is set and installed, otherwise the highest.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid id or an unreadable store.
    pub fn active_version(&self, id: &str) -> Result<Option<String>, PackError> {
        if let Some(pin) = self.pin_of(id)? {
            if self.versions(id)?.contains(&pin) {
                return Ok(Some(pin));
            }
        }
        Ok(self.versions(id)?.pop())
    }

    fn pin_of(&self, id: &str) -> Result<Option<String>, PackError> {
        check_id(id)?;
        let file = self.pack_dir(id).join(PIN_FILE);
        if !file.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&file).map_err(io)?;
        Ok(Some(text.trim().to_string()))
    }

    /// Load an installed pack. `version` of `None` loads the active version.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Store`] if the pack or version is not installed.
    pub fn load(&self, id: &str, version: Option<&str>) -> Result<Pack, PackError> {
        let version = match version {
            Some(v) => v.to_string(),
            None => self
                .active_version(id)?
                .ok_or_else(|| PackError::Store(format!("{id} is not installed")))?,
        };
        let file = self.pack_dir(id).join(&version).join(PACK_FILE);
        if !file.exists() {
            return Err(PackError::Store(format!("{id} {version} is not installed")));
        }
        let bytes = fs::read(&file).map_err(io)?;
        Pack::from_bytes(&bytes)
    }

    /// Make an installed version the active one.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Store`] if that version is not installed.
    pub fn pin(&self, id: &str, version: &str) -> Result<(), PackError> {
        if !self.versions(id)?.iter().any(|v| v == version) {
            return Err(PackError::Store(format!("{id} {version} is not installed")));
        }
        fs::write(self.pack_dir(id).join(PIN_FILE), version).map_err(io)
    }

    /// Remove the pin, so the highest installed version is active again.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Io`] if the pin file cannot be removed.
    pub fn unpin(&self, id: &str) -> Result<(), PackError> {
        check_id(id)?;
        let file = self.pack_dir(id).join(PIN_FILE);
        if file.exists() {
            fs::remove_file(&file).map_err(io)?;
        }
        Ok(())
    }

    /// Remove one version of a pack, or every version if `version` is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Store`] if nothing matches, and [`PackError::Io`] on failure.
    pub fn remove(&self, id: &str, version: Option<&str>) -> Result<(), PackError> {
        check_id(id)?;
        let dir = self.pack_dir(id);
        match version {
            None => {
                if !dir.exists() {
                    return Err(PackError::Store(format!("{id} is not installed")));
                }
                fs::remove_dir_all(&dir).map_err(io)?;
            }
            Some(v) => {
                if !self.versions(id)?.iter().any(|x| x == v) {
                    return Err(PackError::Store(format!("{id} {v} is not installed")));
                }
                fs::remove_dir_all(dir.join(v)).map_err(io)?;
                if self.pin_of(id)?.as_deref() == Some(v) {
                    self.unpin(id)?;
                }
                if self.versions(id)?.is_empty() {
                    fs::remove_dir_all(&dir).map_err(io)?;
                }
            }
        }
        Ok(())
    }
}

fn check_id(id: &str) -> Result<(), PackError> {
    if valid_id(id) {
        Ok(())
    } else {
        Err(PackError::Store(format!("`{id}` is not a valid pack id")))
    }
}

fn read_dirs(dir: &Path) -> Result<Vec<PathBuf>, PackError> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(io)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    Ok(out)
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn io(e: std::io::Error) -> PackError {
    PackError::Io(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory that is removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("tpt-packs-{}", uuid::Uuid::now_v7()));
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The bundled pack, with its version and id changed, so several versions can coexist.
    fn variant(id: &str, version: &str, title: &str) -> Vec<u8> {
        let mut v: serde_json::Value = serde_json::from_str(GENERIC_PACK_JSON).unwrap();
        v["id"] = id.into();
        v["version"] = version.into();
        v["title"] = title.into();
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn install_update_pin_and_remove_follow_plugin_rules() {
        let scratch = Scratch::new();
        let store = PackStore::open(&scratch.0);
        let id = "acme/concrete";

        // First install, then the same bytes again: no change.
        let v1 = variant(id, "1.0.0", "v1");
        assert!(matches!(
            store.install(&v1),
            Ok(InstallOutcome::Installed {
                previous_active: None,
                ..
            })
        ));
        assert!(matches!(
            store.install(&v1),
            Ok(InstallOutcome::Unchanged { .. })
        ));

        // A different file under the same version is refused.
        let v1_edited = variant(id, "1.0.0", "edited");
        assert!(matches!(
            store.install(&v1_edited),
            Err(PackError::Store(_))
        ));

        // An update is a newer version, and it becomes active.
        let v2 = variant(id, "1.1.0", "v2");
        match store.install(&v2).unwrap() {
            InstallOutcome::Installed {
                previous_active,
                version,
                ..
            } => {
                assert_eq!(previous_active.as_deref(), Some("1.0.0"));
                assert_eq!(version, "1.1.0");
            }
            other => panic!("expected an install, got {other:?}"),
        }
        assert_eq!(store.load(id, None).unwrap().manifest.title, "v2");

        // A pin overrides the highest version; unpinning restores it.
        store.pin(id, "1.0.0").unwrap();
        assert_eq!(store.load(id, None).unwrap().manifest.title, "v1");
        store.unpin(id).unwrap();
        assert_eq!(store.load(id, None).unwrap().manifest.title, "v2");

        // Removing the pinned version clears the pin; removing all clears the pack.
        store.pin(id, "1.0.0").unwrap();
        store.remove(id, Some("1.0.0")).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].pinned, None);
        assert_eq!(listed[0].active.as_deref(), Some("1.1.0"));
        store.remove(id, None).unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn versions_sort_numerically_not_as_text() {
        let scratch = Scratch::new();
        let store = PackStore::open(&scratch.0);
        for v in ["1.10.0", "1.9.0", "1.2.0"] {
            store.install(&variant("acme/x", v, "t")).unwrap();
        }
        assert_eq!(
            store.versions("acme/x").unwrap(),
            vec!["1.2.0", "1.9.0", "1.10.0"]
        );
        assert_eq!(
            store.active_version("acme/x").unwrap().as_deref(),
            Some("1.10.0")
        );
    }

    #[test]
    fn a_bad_pack_is_never_written() {
        let scratch = Scratch::new();
        let store = PackStore::open(&scratch.0);
        let mut v: serde_json::Value = serde_json::from_str(GENERIC_PACK_JSON).unwrap();
        v["samples"][0]["expect"][0]["quantity"] = 1.0.into();
        let bytes = serde_json::to_vec(&v).unwrap();
        assert!(store.install(&bytes).is_err());
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn ids_that_could_escape_the_store_are_refused() {
        let scratch = Scratch::new();
        let store = PackStore::open(&scratch.0);
        assert!(matches!(store.versions("../etc"), Err(PackError::Store(_))));
        assert!(matches!(
            store.pin("a/../b", "1.0.0"),
            Err(PackError::Store(_))
        ));
    }

    #[test]
    fn ensure_generic_installs_the_bundled_pack_once() {
        let scratch = Scratch::new();
        let store = PackStore::open(&scratch.0);
        store.ensure_generic().unwrap();
        store.ensure_generic().unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, GENERIC_PACK_ID);
        assert_eq!(listed[0].versions, vec!["1.0.0"]);
    }
}
