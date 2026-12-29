//! Custom `.obj` model import (`WF2-IMPORT-01`) and `.eodmod` Schema 2 USTAR export (`WF2-PUBLISH-01`).

use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    compose_affine_mat4, custom_model_file, custom_model_key, import_obj_model, sha256_hex,
    write_eodmod_ustar, EntityKind, EntityLayer, ModFileEntry, ModKind, ModManifest,
    MOD_MANIFEST_SCHEMA, OVERSIZED_TRI_WARNING_THRESHOLD,
};
use std::fs;
use std::path::{Path, PathBuf};

impl StudioState {
    pub(crate) fn exec_import_custom_model(
        &mut self,
        obj_path: PathBuf,
        name: String,
        layer: EntityLayer,
        position: Option<[f32; 3]>,
    ) -> Result<CommandOutcome, StudioError> {
        let bad = |e: String| StudioError::InvalidViewportParam(e);
        let bundle = self.bundle_dir.clone().ok_or(StudioError::NoProjectOpen)?;
        let imported = import_obj_model(&obj_path).map_err(|e| bad(e.to_string()))?;
        let bytes = imported.model.to_bytes();
        let key = custom_model_key(&bytes);
        let file = custom_model_file(Some(&bundle), &key).ok_or(StudioError::NoProjectOpen)?;
        // The name is a hash of the contents, so a file that is there is already the right one.
        if !file.is_file() {
            let save = |file: &Path| {
                fs::create_dir_all(file.parent().unwrap_or(&bundle))?;
                fs::write(file.with_extension("part"), &bytes)?;
                fs::rename(file.with_extension("part"), file)
            };
            save(&file).map_err(|e| bad(format!("the model could not be saved in the project: {e}")))?;
        }
        let at = position.unwrap_or(imported.origin);
        let transform = compose_affine_mat4(at, [0.0; 3], [1.0; 3], [0.0; 3]);
        let mut outcome = self.exec_spawn_entity(name.clone(), EntityKind::AssetProp, layer, Some(key), transform)?;
        let triangles = imported.model.triangles();
        outcome.message = format!("Imported `{name}` ({triangles} triangles, {} pictures)", imported.model.textures.len());
        if triangles > OVERSIZED_TRI_WARNING_THRESHOLD {
            outcome.message += ". It has over 250,000 triangles and may slow the game down";
        }
        for note in &imported.notes {
            outcome.message += &format!(". {note}");
        }
        Ok(outcome)
    }

    pub(crate) fn exec_export_eodmod_package(
        &mut self,
        out_path: PathBuf,
        mod_id: String,
        kind: ModKind,
        retail_refs: Vec<String>,
    ) -> Result<CommandOutcome, StudioError> {
        let proj = self.project.as_ref().ok_or(StudioError::NoProjectOpen)?;
        let scene = self.scene.as_ref().ok_or(StudioError::NoProjectOpen)?;

        let scene_bytes = serde_json::to_vec_pretty(scene)
            .map_err(|e| StudioError::InvalidViewportParam(e.to_string()))?;
        let nav_bytes = serde_json::to_vec_pretty(&self.navigation)
            .map_err(|e| StudioError::InvalidViewportParam(e.to_string()))?;
        let content_files = vec![
            ("tracks/scene.json".to_string(), scene_bytes),
            ("tracks/navigation.json".to_string(), nav_bytes),
        ];
        let files: Vec<ModFileEntry> = content_files
            .iter()
            .map(|(p, b)| ModFileEntry {
                path: p.clone(),
                sha256: sha256_hex(b),
                size: b.len() as u64,
            })
            .collect();

        let manifest = ModManifest {
            schema: MOD_MANIFEST_SCHEMA,
            id: mod_id,
            version: 1,
            kind,
            title: proj.settings.name.clone(),
            author: proj.settings.author.clone(),
            description: proj.settings.description.clone(),
            tags: vec!["creation-kit".into()],
            game_min: "1.0.0".into(),
            depends: Vec::new(),
            retail_refs,
            files,
            has_preview: false,
        };
        write_eodmod_ustar(&out_path, &manifest, &content_files, None)
            .map_err(|e| StudioError::InvalidViewportParam(e.to_string()))?;
        Ok(self.outcome(format!(
            "Exported .eodmod Schema 2 package to {}",
            out_path.display()
        )))
    }
}
