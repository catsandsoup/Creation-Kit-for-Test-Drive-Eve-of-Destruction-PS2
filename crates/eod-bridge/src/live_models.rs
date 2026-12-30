//! Makes sure the running game has every model before it is asked to show one (`EOD-LIVE-02`).
//!
//! The game knows the models of its own tracks and cars. Everything else on the disc, and every
//! model a player imports, is written to a file here and handed over once per connection.

use crate::live_link::{LiveLinkClient, LiveLinkError};
use eod_formats::{custom_model_file, default_kit_cache_dir, detect_retail_install, DiscModels, ModelFile, ModelTexture};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Raise this when disc models are read differently, so old files are not used again.
const EXPORT_VERSION: u32 = 2;

#[derive(Default)]
pub(crate) struct ModelSupply {
    /// Keys this connection has settled, found or not.
    settled: HashSet<String>,
    project: Option<PathBuf>,
    disc: Option<DiscModels>,
    textures: HashMap<String, Option<ModelTexture>>,
}

impl ModelSupply {
    pub(crate) fn forget(&mut self) {
        self.settled.clear();
    }

    /// The first picture on a model or a library texture.
    pub(crate) fn texture(&mut self, key: &str) -> Option<ModelTexture> {
        if let Some(known) = self.textures.get(key) {
            return known.clone();
        }
        let file = self.file_for(key).and_then(|path| std::fs::read(path).ok());
        let found = file.and_then(|bytes| ModelFile::from_bytes(&bytes)?.textures.into_iter().next());
        self.textures.insert(key.to_string(), found.clone());
        found
    }

    /// The file for one model, written on first use. `None` when nobody has such a model.
    fn file_for(&mut self, key: &str) -> Option<PathBuf> {
        if let Some(file) = custom_model_file(self.project.as_deref(), key) {
            return file.is_file().then_some(file);
        }
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let folder = default_kit_cache_dir().join(format!("live_models_{EXPORT_VERSION}"));
        let file = folder.join(format!("{name}.eodmodel"));
        if file.is_file() {
            return Some(file);
        }
        if self.disc.is_none() {
            self.disc = detect_retail_install(None).disc_dir.map(|d| DiscModels::new(&d));
        }
        let model = self.disc.as_mut()?.read(key)?;
        std::fs::create_dir_all(&folder).ok()?;
        let half = folder.join(format!("{name}.{}.part", std::process::id()));
        std::fs::write(&half, model.to_bytes()).ok()?;
        std::fs::rename(&half, &file).ok()?;
        Some(file)
    }
}

impl LiveLinkClient {
    /// Where imported models of the open project live.
    pub fn set_project_folder(&mut self, bundle: Option<&Path>) {
        if self.models.project.as_deref() != bundle {
            self.models.project = bundle.map(Path::to_path_buf);
            self.models.forget();
        }
    }

    /// Hands over the models among `keys` that the game lacks. One it cannot get stays missing, and
    /// the game says so when asked to show it.
    pub(crate) fn supply_models<'a>(
        &mut self,
        keys: impl Iterator<Item = &'a str>,
        timeout: Duration,
    ) -> Result<(), LiveLinkError> {
        self.connect(timeout)?;
        let new: HashSet<&str> = keys.filter(|k| !self.models.settled.contains(*k)).collect();
        if new.is_empty() {
            return Ok(());
        }
        let reply = self.send_request(&json!({"cmd": "model.have", "keys": new}), timeout)?;
        for key in reply.get("missing").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if let Some(path) = self.models.file_for(key) {
                self.send_request(&json!({"cmd": "model.load", "asset_key": key, "path": path}), timeout)?;
            }
        }
        self.models.settled.extend(new.into_iter().map(String::from));
        Ok(())
    }
}
