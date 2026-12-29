//! Custom `.obj` model import (`WF2-IMPORT-01`) and `.eodmod` Schema 2 USTAR export (`WF2-PUBLISH-01`).

use crate::commands::TrackEditMode;
use crate::state::{CommandOutcome, StudioError, StudioState};
use eod_formats::{
    compose_affine_mat4, parse_obj_mesh, sha256_hex, write_eodmod_ustar, EntityKind, EntityLayer,
    ModFileEntry, ModKind, ModManifest, SceneEntity, MOD_MANIFEST_SCHEMA,
};
use std::fs;
use std::path::PathBuf;

impl StudioState {
    pub(crate) fn exec_import_custom_model(
        &mut self,
        obj_path: PathBuf,
        name: String,
        layer: EntityLayer,
    ) -> Result<CommandOutcome, StudioError> {
        let bytes = fs::read(&obj_path)
            .map_err(|e| StudioError::InvalidViewportParam(format!("failed reading OBJ: {e}")))?;
        let parsed = parse_obj_mesh(&bytes)
            .map_err(|e| StudioError::InvalidViewportParam(e.to_string()))?;
        self.push_undo_snapshot()?;
        let scene = self.scene.as_mut().ok_or(StudioError::NoProjectOpen)?;
        let id = scene.next_entity_id;
        scene.next_entity_id += 1;
        let center = [
            (parsed.bounds_min[0] + parsed.bounds_max[0]) * 0.5,
            (parsed.bounds_min[1] + parsed.bounds_max[1]) * 0.5,
            (parsed.bounds_min[2] + parsed.bounds_max[2]) * 0.5,
        ];
        scene.entities.push(SceneEntity {
            id,
            name: name.clone(),
            kind: EntityKind::AssetProp,
            layer,
            asset_key: Some(format!("custom::{}", obj_path.display())),
            transform: compose_affine_mat4(center, [0.0; 3], [1.0; 3], [0.0; 3]),
            visible: true,
            frozen: false,
            retail_object: None,
        });
        if layer == EntityLayer::Permanent {
            self.mark_mode_dirty(TrackEditMode::SceneEdit);
        }
        let warn = if parsed.oversized_warning {
            " (WARNING: >250k tris — consider auto-decimation)"
        } else {
            ""
        };
        Ok(self.outcome(format!(
            "Imported `{name}` (#{id}, {} tris){warn}",
            parsed.triangles.len()
        )))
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
