use super::*;

pub(super) fn apply_dff_material_preset(
    properties: &mut RawMaterial,
    color: Option<V3>,
    alpha: Option<f32>,
) -> bool {
    let next_color = color.unwrap_or(properties.color);
    let next_alpha = alpha.unwrap_or(properties.alpha).clamp(0.0, 1.0);
    if properties.color == next_color && properties.alpha == next_alpha {
        return false;
    }
    properties.color = next_color;
    properties.alpha = next_alpha;
    true
}

pub(super) fn editing_apply_dff_material_preset(
    app: &mut AppState,
    color: Option<V3>,
    alpha: Option<f32>,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let material = dff.selected_material;
    let count = dff_material_slot_count(&dff.raw).max(material + 1);
    ensure_dff_material_slots(&mut dff.raw, count);
    let properties = &mut dff.raw.materials[material];
    if !apply_dff_material_preset(properties, color, alpha) {
        return false;
    }
    dff.dirty = true;
    refresh_editing_dff_preview(app);
    app.status_message = format!("Updated DFF material #{material:02} color");
    true
}

// ---------------------------------------------------------------------------
// Optimize / repair, transparent face ordering, and external TXD pairing
// ---------------------------------------------------------------------------

/// Material slots the renderer will blend rather than draw opaque.
///
/// Both sources matter: the material's own RGBA alpha, and the alpha flag on
/// whichever texture native the material resolves to. A fully opaque material
/// pointing at a cut-out foliage texture still has to render last.
pub(crate) fn editing_dff_transparent_materials(
    app: &AppState,
    raw: &RawMesh,
    txd_context: Option<&str>,
) -> BTreeSet<usize> {
    let txd_key = txd_context.map(|txd| asset_key(txd, ".txd"));
    dff_transparent_material_set(raw, |texture| {
        texture_transparency_mode(
            texture,
            txd_key.as_deref(),
            &app.texture_files,
            &app.txd_textures,
            app.options.textures,
        ) == TransparencyMode::Blend
    })
}

/// Distinct texture names the DFF references that no indexed TXD provides.
///
/// Empty texture names are skipped: an untextured material is a legitimate
/// (if unusual) authoring choice and is not evidence of a missing dictionary.
pub(crate) fn editing_dff_unresolved_textures(
    app: &AppState,
    raw: &RawMesh,
    txd_context: Option<&str>,
) -> Vec<String> {
    let txd_key = txd_context.map(|txd| asset_key(txd, ".txd"));
    let mut seen = BTreeSet::new();
    let mut missing = Vec::new();
    for texture in &raw.material_textures {
        let trimmed = texture.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = lower(trimmed);
        if !seen.insert(key.clone()) {
            continue;
        }
        let resolved = app.txd_textures.get(&key).is_some_and(|entries| {
            match txd_key.as_ref() {
                // With an explicit pairing, only that dictionary counts —
                // otherwise a same-named texture in an unrelated TXD would mask
                // the fact that the paired one is wrong.
                Some(txd) => entries
                    .iter()
                    .any(|entry| entry.txd_name.eq_ignore_ascii_case(txd)),
                None => !entries.is_empty(),
            }
        });
        if !resolved {
            missing.push(trimmed.to_string());
        }
    }
    missing
}

/// Open the TXD pairing prompt if the freshly opened DFF has textures the
/// editor cannot resolve. Called right after a DFF is loaded.
pub(crate) fn maybe_prompt_dff_txd_pairing(app: &mut AppState) {
    if app.dff_txd_pair_dialog.is_some() {
        return;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    let name = dff.name.clone();
    let raw = dff.raw.clone();
    let txd_context = dff.txd_context.clone();
    let missing = editing_dff_unresolved_textures(app, &raw, txd_context.as_deref());
    if missing.is_empty() {
        return;
    }
    let material_count = dff_material_slot_count(&raw);
    app.dff_txd_pair_dialog = Some(DffTxdPairDialog {
        dff_name: name,
        missing_textures: missing,
        material_count,
        scroll: 0.0,
    });
}

/// Ask the OS for a `.txd` to pair with the open DFF.
pub(crate) fn start_editing_dff_txd_pair_browse(app: &mut AppState) {
    if !matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(_))) {
        app.status_message = "Open a DFF in Editing first".to_string();
        return;
    }
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "A file browser is already open".to_string();
        return;
    }
    let start_dir = app.root.clone();
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = "Choose a TXD to pair with this DFF...".to_string();
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingPairTxd,
            choose_editing_open_path(start_dir),
        ));
    });
}

/// Index a loose `.txd` and point the open DFF at it.
pub(crate) fn editing_pair_dff_txd(app: &mut AppState, path: PathBuf) {
    let is_txd = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txd"));
    if !is_txd {
        app.status_message = format!("{} is not a .txd file", path.display());
        return;
    }
    let Some(txd_name) = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| asset_key(name, ".txd"))
    else {
        app.status_message = "Selected TXD has no usable name".to_string();
        return;
    };
    let before = app.txd_textures.len();
    index_standalone_txd_file(&path, &mut app.txd_textures);
    if app.txd_textures.len() == before
        && !app.txd_textures.values().any(|entries| {
            entries
                .iter()
                .any(|e| e.txd_name.eq_ignore_ascii_case(&txd_name))
        })
    {
        app.status_message = format!("No textures could be read from {}", path.display());
        return;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.txd_context = Some(txd_name.clone());
        dff.txd_source_label = format!("Paired TXD: {txd_name}");
        dff.collision_material_picker_scope = CollisionMaterialAssignmentScope::ExactTxd;
    }
    refresh_editing_dff_preview(app);
    app.dff_txd_pair_dialog = None;
    let still_missing = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => {
            editing_dff_unresolved_textures(app, &dff.raw, dff.txd_context.as_deref()).len()
        }
        _ => 0,
    };
    app.status_message = if still_missing > 0 {
        format!("Paired {txd_name}; {still_missing} texture(s) still unresolved")
    } else {
        format!("Paired {txd_name}; all textures resolved")
    };
}

/// Open the optimize toggle sheet for the DFF currently in the editor.
pub(crate) fn open_dff_optimize_dialog(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        app.status_message = "Open a DFF in Editing first".to_string();
        return;
    };
    drain_text_input();
    app.dff_optimize_dialog = Some(DffOptimizeDialog {
        dff_name: dff.name.clone(),
        options: app.dff_optimize_options,
    });
}

/// Run the enabled passes against the open DFF as one undoable edit.
pub(crate) fn apply_dff_optimize(app: &mut AppState, options: DffOptimizeOptions) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        app.status_message = "Open a DFF in Editing first".to_string();
        return;
    };
    if !options.any() {
        app.status_message = "Enable at least one optimization first".to_string();
        return;
    }
    let mut raw = dff.raw.clone();
    let transparent = editing_dff_transparent_materials(app, &raw, dff.txd_context.as_deref());
    let report = run_dff_optimize(&mut raw, options, &transparent);
    if !report.changed() {
        app.status_message = report.summary();
        return;
    }
    let before = editing_history_snapshot_with_material_sidecars(app);
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.raw = raw;
        dff.dirty = true;
        // Face and vertex indices just moved, so any live selection is stale.
        dff.selected_face = None;
        dff.selected_faces.clear();
        dff.selected_edges.clear();
        dff.selected_vertex = None;
        dff.selected_vertices.clear();
        dff.hovered_face = None;
        dff.hovered_vertex = None;
        let slots = dff_material_slot_count(&dff.raw);
        dff.selected_material = dff.selected_material.min(slots.saturating_sub(1));
        sync_dff_uv_editor_material(dff);
    }
    commit_editing_history(app, "Optimize DFF", before);
    refresh_editing_dff_preview(app);
    app.status_message = report.summary();
}

pub(super) fn set_dff_material_texture(
    raw: &mut RawMesh,
    material: usize,
    texture_name: &str,
) -> Result<bool, String> {
    let texture_name = texture_name.trim();
    if texture_name.is_empty() {
        return Err("Texture name is empty".to_string());
    }
    let count = dff_material_slot_count(raw);
    if material >= count {
        return Err("Selected DFF material no longer exists".to_string());
    }
    if raw
        .material_textures
        .get(material)
        .is_some_and(|current| current.eq_ignore_ascii_case(texture_name))
    {
        return Ok(false);
    }
    ensure_dff_material_slots(raw, count);
    raw.material_textures[material] = texture_name.to_string();
    Ok(true)
}

pub(super) fn editing_set_dff_material_texture(
    app: &mut AppState,
    expected_dff: Option<&str>,
    material: usize,
    texture_name: &str,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        app.status_message = "Open a DFF in Editing first".to_string();
        return false;
    };
    if expected_dff.is_some_and(|name| !dff.name.eq_ignore_ascii_case(name)) {
        app.status_message = "The DFF changed while the texture browser was open".to_string();
        return false;
    }
    match set_dff_material_texture(&mut dff.raw, material, texture_name) {
        Ok(true) => {
            dff.selected_material = material;
            sync_dff_uv_editor_material(dff);
            dff.texture_picker_open = false;
            dff.dirty = true;
            app.status_message = format!(
                "Set material #{material:02} texture to '{}'",
                texture_name.trim()
            );
            refresh_editing_dff_preview(app);
            true
        }
        Ok(false) => {
            dff.texture_picker_open = false;
            app.status_message = "Selected material already uses that texture".to_string();
            false
        }
        Err(error) => {
            app.status_message = error;
            false
        }
    }
}

pub(crate) fn editing_set_selected_dff_material_texture(
    app: &mut AppState,
    texture_name: &str,
) -> bool {
    let material = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff.selected_material,
        _ => return false,
    };
    editing_set_dff_material_texture(app, None, material, texture_name)
}

pub(super) fn append_dff_material_slot(
    raw: &mut RawMesh,
    source: usize,
    texture: Option<&str>,
    copy_animation: bool,
) -> Result<usize, String> {
    let count = dff_material_slot_count(raw);
    if count > u16::MAX as usize {
        return Err("Too many DFF materials to add another".to_string());
    }
    ensure_dff_material_slots(raw, count);
    let source = source.min(count.saturating_sub(1));
    let texture = texture
        .map(str::to_string)
        .unwrap_or_else(|| raw.material_textures[source].clone());
    let properties = raw.materials[source];
    let animation = if copy_animation {
        raw.material_animations[source].clone()
    } else {
        DffMaterialAnim::default()
    };
    raw.material_textures.push(texture);
    raw.materials.push(properties);
    raw.material_animations.push(animation);
    Ok(count)
}

pub(super) fn assign_dff_faces_to_material(
    raw: &mut RawMesh,
    faces: &BTreeSet<usize>,
    material: usize,
) -> usize {
    let material = material as u16;
    let mut changed = 0;
    for face in faces {
        if let Some(triangle) = raw.triangles.get_mut(*face)
            && triangle.material != material
        {
            triangle.material = material;
            changed += 1;
        }
    }
    changed
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct DffMaterialRemap {
    pub(super) old_to_new: Vec<Option<usize>>,
    pub(super) removed: usize,
}

pub(super) fn compact_unused_dff_material_slots(raw: &mut RawMesh) -> DffMaterialRemap {
    let count = dff_material_slot_count(raw);
    ensure_dff_material_slots(raw, count);
    let mut used = vec![false; count];
    for triangle in &raw.triangles {
        used[triangle.material as usize] = true;
    }
    if !used.iter().any(|value| *value) {
        used[0] = true;
    }
    let mut old_to_new = vec![None; count];
    let mut textures = Vec::new();
    let mut materials = Vec::new();
    let mut animations = Vec::new();
    for (old, keep) in used.into_iter().enumerate() {
        if keep {
            let new = textures.len();
            old_to_new[old] = Some(new);
            textures.push(raw.material_textures[old].clone());
            materials.push(raw.materials[old]);
            animations.push(raw.material_animations[old].clone());
        }
    }
    for triangle in &mut raw.triangles {
        triangle.material = old_to_new[triangle.material as usize]
            .expect("referenced DFF material must survive compaction")
            as u16;
    }
    let removed = count - textures.len();
    raw.material_textures = textures;
    raw.materials = materials;
    raw.material_animations = animations;
    DffMaterialRemap {
        old_to_new,
        removed,
    }
}

pub(super) fn remap_dff_material_sidecar_keys<T>(
    values: &mut HashMap<String, T>,
    dff_name: &str,
    remap: &[Option<usize>],
) {
    let mut moved = Vec::new();
    for old in 0..remap.len() {
        if let Some(value) = values.remove(&material_emitter_key(dff_name, old))
            && let Some(new) = remap[old]
        {
            moved.push((material_emitter_key(dff_name, new), value));
        }
    }
    values.extend(moved);
}

pub(crate) fn editing_remove_unused_dff_materials(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let dff_name = dff.name.clone();
    let selected = dff.selected_material;
    let count = dff_material_slot_count(&dff.raw);
    let slots_were_aligned = dff.raw.material_textures.len() == count
        && dff.raw.materials.len() == count
        && dff.raw.material_animations.len() == count;
    let remap = compact_unused_dff_material_slots(&mut dff.raw);
    if remap.removed == 0 {
        if !slots_were_aligned {
            dff.dirty = true;
            refresh_editing_dff_preview(app);
            app.status_message = "Repaired sparse DFF material slots".to_string();
            return true;
        }
        app.status_message = "This DFF has no unused material slots".to_string();
        return false;
    }
    dff.selected_material = remap
        .old_to_new
        .get(selected)
        .and_then(|material| *material)
        .or_else(|| {
            remap
                .old_to_new
                .iter()
                .take(selected + 1)
                .rev()
                .find_map(|material| *material)
        })
        .unwrap_or(0);
    dff.material_scroll = dff.selected_material as f32;
    sync_dff_uv_editor_material(dff);
    dff.dirty = true;
    remap_dff_material_sidecar_keys(&mut app.material_emitters, &dff_name, &remap.old_to_new);
    remap_dff_material_sidecar_keys(&mut app.shadow_casting, &dff_name, &remap.old_to_new);
    refresh_editing_dff_preview(app);
    app.status_message = format!(
        "Removed {} unused DFF material slot(s). Save to keep the remapped EagleScene metadata.",
        remap.removed
    );
    true
}

pub(super) fn selected_dff_material_source(
    dff: &EditingDffState,
    faces: &BTreeSet<usize>,
) -> usize {
    faces
        .iter()
        .find_map(|face| {
            dff.raw
                .triangles
                .get(*face)
                .map(|triangle| triangle.material as usize)
        })
        .unwrap_or(dff.selected_material)
}

pub(crate) fn editing_create_material_for_selected_faces(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = dff_selected_face_set(dff);
    if !faces.iter().any(|face| *face < dff.raw.triangles.len()) {
        app.status_message = "Select one or more DFF faces first".to_string();
        return false;
    }
    let source = selected_dff_material_source(dff, &faces);
    let new_material = match append_dff_material_slot(&mut dff.raw, source, None, false) {
        Ok(material) => material,
        Err(error) => {
            app.status_message = error;
            return false;
        }
    };
    assign_dff_faces_to_material(&mut dff.raw, &faces, new_material);
    dff.selected_material = new_material;
    dff.material_scroll = new_material as f32;
    sync_dff_uv_editor_material(dff);
    dff.dirty = true;
    dff.texture_picker_open = false;
    app.status_message = format!(
        "Created material #{new_material:02} for {} selected face(s)",
        faces.len()
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_assign_selected_material_to_faces(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = dff_selected_face_set(dff);
    if !faces.iter().any(|face| *face < dff.raw.triangles.len()) {
        app.status_message = "Select one or more DFF faces first".to_string();
        return false;
    }
    let material = dff.selected_material;
    let count = dff_material_slot_count(&dff.raw);
    if material >= count {
        app.status_message = "Select a valid DFF material first".to_string();
        return false;
    }
    let changed = faces
        .iter()
        .filter_map(|face| dff.raw.triangles.get(*face))
        .filter(|triangle| triangle.material as usize != material)
        .count();
    if changed == 0 {
        app.status_message = "Selected faces already use this material".to_string();
        return false;
    }
    ensure_dff_material_slots(&mut dff.raw, count);
    assign_dff_faces_to_material(&mut dff.raw, &faces, material);
    dff.texture_picker_open = false;
    dff.dirty = true;
    app.status_message = format!("Assigned material #{material:02} to {changed} selected face(s)");
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn reassign_selected_dff_faces_texture(app: &mut AppState, texture_name: &str) -> bool {
    let texture_name = texture_name.trim();
    if texture_name.is_empty() {
        app.status_message = "Texture name is empty".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = dff_selected_face_set(dff);
    if faces.is_empty() {
        app.status_message = "Select one or more DFF faces first".to_string();
        return false;
    }
    if !faces.iter().any(|face| *face < dff.raw.triangles.len()) {
        app.status_message = "Selected DFF faces no longer exist".to_string();
        return false;
    }
    // A texture name is not material identity: create a distinct slot so the
    // selected faces can carry independent surface values and animation.
    let source = selected_dff_material_source(dff, &faces);
    let material_index =
        match append_dff_material_slot(&mut dff.raw, source, Some(texture_name), false) {
            Ok(material) => material,
            Err(error) => {
                app.status_message = error;
                return false;
            }
        };
    assign_dff_faces_to_material(&mut dff.raw, &faces, material_index);
    dff.selected_material = material_index;
    dff.material_scroll = material_index as f32;
    sync_dff_uv_editor_material(dff);
    dff.dirty = true;
    dff.texture_picker_open = false;
    app.status_message = format!(
        "Created material #{material_index:02} with texture '{}' for {} face(s)",
        texture_name,
        faces.len()
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_dff_uv_anim_options(dff: &EditingDffState) -> Vec<String> {
    let mut names = BTreeSet::new();
    for animation in &dff.raw.uv_animations {
        let name = animation.name.trim();
        if !name.is_empty() {
            names.insert(name.to_string());
        }
    }
    for animation in &dff.raw.material_animations {
        for name in &animation.names {
            let name = name.trim();
            if !name.is_empty() {
                names.insert(name.to_string());
            }
        }
    }
    for dictionary in &dff.raw.uv_anim_dictionaries {
        let mut start = None;
        for (idx, byte) in dictionary.iter().copied().enumerate() {
            if (32..=126).contains(&byte) {
                start.get_or_insert(idx);
            } else if let Some(s) = start.take() {
                let len = idx.saturating_sub(s);
                if (2..=32).contains(&len) {
                    if let Ok(name) = std::str::from_utf8(&dictionary[s..idx]) {
                        let name = name.trim();
                        if !name.is_empty() {
                            names.insert(name.to_string());
                        }
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

pub(super) fn selected_material_emitter_keys(app: &AppState) -> Option<(String, Option<String>)> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    let local = material_emitter_key(&dff.name, dff.selected_material);
    let global = dff
        .raw
        .material_textures
        .get(dff.selected_material)
        .map(|texture| texture.trim())
        .filter(|texture| !texture.is_empty())
        .map(material_emitter_texture_key);
    Some((local, global))
}

pub(crate) fn dff_material_emitter(
    app: &AppState,
    dff_name: &str,
    material: usize,
) -> MaterialEmitter {
    let local = material_emitter_key(dff_name, material);
    if let Some(emitter) = app.material_emitters.get(&local) {
        return *emitter;
    }
    let texture = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if dff.name.eq_ignore_ascii_case(dff_name) => {
            dff.raw.material_textures.get(material).map(String::as_str)
        }
        _ => None,
    };
    texture
        .map(str::trim)
        .filter(|texture| !texture.is_empty())
        .and_then(|texture| {
            app.material_emitters
                .get(&material_emitter_texture_key(texture))
        })
        .copied()
        .unwrap_or_default()
}

pub(crate) fn editing_toggle_dff_material_emitter(
    app: &mut AppState,
    dff_name: &str,
    material: usize,
) -> bool {
    let valid = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.name.eq_ignore_ascii_case(dff_name)
                && material < dff_material_slot_count(&dff.raw)
    );
    if !valid {
        app.status_message = "The selected DFF material is no longer available".to_string();
        return false;
    }
    let mut emitter = dff_material_emitter(app, dff_name, material);
    emitter.enabled = !emitter.enabled;
    app.material_emitters
        .insert(material_emitter_key(dff_name, material), emitter);
    persist_material_emitter_edit(
        app,
        if emitter.enabled {
            "Material marked as a light source emitter"
        } else {
            "Material light source emitter disabled"
        },
    );
    true
}

pub(super) fn dff_face_casts_shadow_from_parts(
    overrides: &HashMap<String, bool>,
    dff_name: &str,
    face: usize,
    material: usize,
    texture: &str,
) -> bool {
    if let Some(casts_shadow) = overrides.get(&material_emitter_face_key(dff_name, face)) {
        return *casts_shadow;
    }
    if let Some(casts_shadow) = overrides.get(&material_emitter_key(dff_name, material)) {
        return *casts_shadow;
    }
    if texture.trim().is_empty() {
        true
    } else {
        overrides
            .get(&material_emitter_texture_key(texture))
            .copied()
            .unwrap_or(true)
    }
}

pub(super) fn editing_dff_face_casts_shadow(
    app: &AppState,
    dff: &EditingDffState,
    face: usize,
) -> bool {
    let material = dff
        .raw
        .triangles
        .get(face)
        .map(|triangle| triangle.material as usize)
        .unwrap_or(dff.selected_material);
    let texture = dff
        .raw
        .material_textures
        .get(material)
        .map(|texture| texture.trim())
        .unwrap_or("");
    dff_face_casts_shadow_from_parts(&app.shadow_casting, &dff.name, face, material, texture)
}

pub(super) fn selected_shadow_casting(app: &AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return true;
    };
    if dff_has_selected_faces(dff) {
        let faces = dff_selected_face_set(dff);
        return faces
            .iter()
            .all(|face| editing_dff_face_casts_shadow(app, dff, *face));
    }
    let local = material_emitter_key(&dff.name, dff.selected_material);
    if let Some(casts_shadow) = app.shadow_casting.get(&local) {
        return *casts_shadow;
    }
    let texture = dff
        .raw
        .material_textures
        .get(dff.selected_material)
        .map(|texture| texture.trim())
        .unwrap_or("");
    if texture.is_empty() {
        true
    } else {
        app.shadow_casting
            .get(&material_emitter_texture_key(texture))
            .copied()
            .unwrap_or(true)
    }
}

pub(super) fn selected_shadow_casting_is_global(app: &AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    if dff_has_selected_faces(dff) {
        return false;
    }
    let local = material_emitter_key(&dff.name, dff.selected_material);
    if app.shadow_casting.contains_key(&local) {
        return false;
    }
    dff.raw
        .material_textures
        .get(dff.selected_material)
        .map(|texture| material_emitter_texture_key(texture))
        .is_some_and(|key| app.shadow_casting.contains_key(&key))
}

pub(super) fn persist_shadow_casting_edit(app: &mut AppState, message: &str) {
    app.status_message = format!("{message}. Save to keep this EagleScene change.");
}

pub(super) fn toggle_selected_shadow_casting(app: &mut AppState) {
    let casts_shadow = !selected_shadow_casting(app);
    let face_target = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if dff_has_selected_faces(dff) => Some((
            dff.name.clone(),
            dff_selected_face_set(dff).into_iter().collect::<Vec<_>>(),
        )),
        _ => None,
    };
    if let Some((dff_name, faces)) = face_target {
        for face in &faces {
            app.shadow_casting
                .insert(material_emitter_face_key(&dff_name, *face), casts_shadow);
        }
        persist_shadow_casting_edit(
            app,
            &format!(
                "{} shadow casting for {} selected face(s)",
                if casts_shadow { "Enabled" } else { "Disabled" },
                faces.len()
            ),
        );
        return;
    }
    let Some((local, global)) = selected_material_emitter_keys(app) else {
        return;
    };
    let key = if app.shadow_casting.contains_key(&local) {
        local
    } else if let Some(global) = global.filter(|key| app.shadow_casting.contains_key(key)) {
        global
    } else {
        local
    };
    app.shadow_casting.insert(key, casts_shadow);
    persist_shadow_casting_edit(
        app,
        if casts_shadow {
            "Material now casts shadows"
        } else {
            "Material no longer casts shadows"
        },
    );
}

pub(super) fn toggle_selected_shadow_casting_scope(app: &mut AppState) {
    let Some((local, global)) = selected_material_emitter_keys(app) else {
        return;
    };
    let Some(global) = global else {
        app.status_message =
            "This material has no texture, so shadow scope must stay on this DFF".to_string();
        return;
    };
    let (current, target, global_scope) = if app.shadow_casting.contains_key(&local) {
        (local, global, true)
    } else if app.shadow_casting.contains_key(&global) {
        (global, local, false)
    } else {
        (local, global, true)
    };
    let casts_shadow = app
        .shadow_casting
        .remove(&current)
        .unwrap_or_else(|| selected_shadow_casting(app));
    app.shadow_casting.insert(target, casts_shadow);
    persist_shadow_casting_edit(
        app,
        if global_scope {
            "Shadow setting now applies to every material using this texture"
        } else {
            "Shadow setting now applies only to this DFF material"
        },
    );
}

pub(super) fn dff_has_selected_faces(dff: &EditingDffState) -> bool {
    dff.select_mode == EditingSelectMode::Face && !dff_selected_face_set(dff).is_empty()
}

pub(super) fn selected_dff_faces_are_emitter_target(dff: &EditingDffState) -> bool {
    dff.emitter_targets_faces && dff_has_selected_faces(dff)
}

pub(super) fn dff_face_emitter_entries(
    app: &AppState,
    dff_name: &str,
) -> Vec<(String, Vec<usize>, MaterialEmitter)> {
    let dff_key = asset_key(dff_name, ".dff");
    let mut entries: Vec<_> = app
        .material_emitters
        .iter()
        .filter_map(|(key, emitter)| {
            if let Some((dff, faces)) = material_emitter_face_group_from_key(key) {
                return (dff == dff_key).then(|| (key.clone(), faces, *emitter));
            }
            let (dff, face) = material_emitter_face_from_key(key)?;
            (dff == dff_key).then(|| (key.clone(), vec![face], *emitter))
        })
        .collect();
    entries.sort_by(|a, b| a.1.cmp(&b.1));
    entries
}

pub(crate) fn dff_face_emitter_entry_count(app: &AppState, dff_name: &str) -> usize {
    dff_face_emitter_entries(app, dff_name).len()
}

pub(crate) fn editing_clear_dff_face_lighting(
    app: &mut AppState,
    dff_name: &str,
    emitter_key: &str,
) -> bool {
    let dff_key = asset_key(dff_name, ".dff");
    let entry_faces = material_emitter_face_group_from_key(emitter_key)
        .filter(|(entry_dff, _)| *entry_dff == dff_key)
        .map(|(_, faces)| faces)
        .or_else(|| {
            material_emitter_face_from_key(emitter_key)
                .filter(|(entry_dff, _)| *entry_dff == dff_key)
                .map(|(_, face)| vec![face])
        });
    let valid_asset = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.name.eq_ignore_ascii_case(dff_name)
    );
    let Some(faces) = entry_faces.filter(|_| valid_asset) else {
        app.status_message = "The selected face lighting is no longer available".to_string();
        return false;
    };
    if !app.material_emitters.contains_key(emitter_key) {
        app.status_message = "The selected face lighting is no longer available".to_string();
        return false;
    }

    let before = editing_history_snapshot_with_material_sidecars(app);
    app.material_emitters.remove(emitter_key);
    commit_editing_history(app, "Clear Face Lighting", before);
    persist_material_emitter_edit(
        app,
        &format!(
            "Cleared face lighting values from {} face{}",
            faces.len(),
            if faces.len() == 1 { "" } else { "s" }
        ),
    );
    true
}

pub(super) fn selected_face_emitter_keys(app: &AppState) -> Option<Vec<String>> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    if !selected_dff_faces_are_emitter_target(dff) {
        return None;
    }
    let faces: Vec<_> = dff_selected_face_set(dff).into_iter().collect();
    let group_key = material_emitter_face_group_key(&dff.name, &faces);
    if faces.len() > 1 || app.material_emitters.contains_key(&group_key) {
        return Some(vec![group_key]);
    }
    let face_key = material_emitter_face_key(&dff.name, faces[0]);
    if app.material_emitters.contains_key(&face_key) {
        return Some(vec![face_key]);
    }
    dff_face_emitter_entries(app, &dff.name)
        .into_iter()
        .find(|(_, group_faces, _)| group_faces.contains(&faces[0]))
        .map(|(key, _, _)| vec![key])
        .or(Some(vec![face_key]))
}

pub(super) fn selected_emitter_keys(app: &AppState) -> Option<Vec<String>> {
    if let Some(keys) = selected_face_emitter_keys(app) {
        return Some(keys);
    }
    selected_material_emitter_key_for_material(app).map(|key| vec![key])
}

pub(super) fn selected_material_emitter_key_for_material(app: &AppState) -> Option<String> {
    let (local, global) = selected_material_emitter_keys(app)?;
    if app.material_emitters.contains_key(&local) {
        Some(local)
    } else if let Some(global) = global {
        Some(global)
    } else {
        Some(local)
    }
}

pub(crate) fn selected_material_emitter_key(app: &AppState) -> Option<String> {
    selected_emitter_keys(app)?.into_iter().next_back()
}

pub(crate) fn selected_material_emitter(app: &AppState) -> MaterialEmitter {
    selected_material_emitter_key(app)
        .and_then(|key| app.material_emitters.get(&key).copied())
        .unwrap_or_default()
}

pub(crate) fn selected_material_emitter_is_global(app: &AppState) -> bool {
    selected_material_emitter_key(app)
        .as_deref()
        .and_then(material_emitter_texture_from_key)
        .is_some()
}

pub(crate) fn update_selected_emitters(
    app: &mut AppState,
    update: impl FnOnce(&mut MaterialEmitter),
) -> bool {
    let Some(keys) = selected_emitter_keys(app) else {
        return false;
    };
    let mut emitter = selected_material_emitter(app);
    let face_target = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if selected_dff_faces_are_emitter_target(dff) => Some((
            dff.name.clone(),
            dff_selected_face_set(dff).into_iter().collect::<Vec<_>>(),
        )),
        _ => None,
    };
    update(&mut emitter);
    if let Some((dff_name, faces)) = face_target {
        let exact_group = faces.len() > 1
            && keys
                .first()
                .is_some_and(|key| app.material_emitters.contains_key(key));
        let individual = faces.len() == 1
            && app
                .material_emitters
                .contains_key(&material_emitter_face_key(&dff_name, faces[0]));
        if exact_group || individual {
            app.material_emitters.insert(keys[0].clone(), emitter);
            return true;
        }

        // Editing part of a group first detaches those faces. The remainder
        // keeps the old settings, while this selection receives its own entry.
        let selected: BTreeSet<_> = faces.iter().copied().collect();
        let groups = dff_face_emitter_entries(app, &dff_name);
        for (key, group_faces, group_emitter) in groups {
            if material_emitter_face_group_from_key(&key).is_none()
                || !group_faces.iter().any(|face| selected.contains(face))
            {
                continue;
            }
            app.material_emitters.remove(&key);
            let remaining: Vec<_> = group_faces
                .into_iter()
                .filter(|face| !selected.contains(face))
                .collect();
            match remaining.as_slice() {
                [] => {}
                [face] => {
                    app.material_emitters
                        .insert(material_emitter_face_key(&dff_name, *face), group_emitter);
                }
                _ => {
                    app.material_emitters.insert(
                        material_emitter_face_group_key(&dff_name, &remaining),
                        group_emitter,
                    );
                }
            }
        }
        if faces.len() > 1 {
            for face in &faces {
                app.material_emitters
                    .remove(&material_emitter_face_key(&dff_name, *face));
            }
            app.material_emitters
                .insert(material_emitter_face_group_key(&dff_name, &faces), emitter);
        } else {
            app.material_emitters
                .insert(material_emitter_face_key(&dff_name, faces[0]), emitter);
        }
    } else {
        for key in keys {
            app.material_emitters.insert(key, emitter);
        }
    }
    true
}

pub(super) fn toggle_selected_material_emitter_scope(app: &mut AppState) {
    if app
        .editing
        .asset
        .as_ref()
        .is_some_and(|asset| matches!(asset, EditingAsset::Dff(dff) if selected_dff_faces_are_emitter_target(dff)))
    {
        app.status_message = "Face emitters always apply only to the selected DFF faces".to_string();
        return;
    }
    let Some((local, global)) = selected_material_emitter_keys(app) else {
        return;
    };
    let Some(global) = global else {
        app.status_message =
            "This material has no texture, so it can only use DFF scope".to_string();
        return;
    };
    let current = if app.material_emitters.contains_key(&local) {
        local.clone()
    } else {
        global.clone()
    };
    let target = if material_emitter_texture_from_key(&current).is_some() {
        local
    } else {
        global
    };
    let emitter = app.material_emitters.remove(&current).unwrap_or_default();
    let global_scope = material_emitter_texture_from_key(&target).is_some();
    app.material_emitters.insert(target, emitter);
    persist_material_emitter_edit(
        app,
        if global_scope {
            "Emitter now applies to every material using this texture"
        } else {
            "Emitter now applies only to this DFF material"
        },
    );
}

pub(crate) fn persist_material_emitter_edit(app: &mut AppState, message: &str) {
    app.material_emitters_dirty = false;
    app.status_message = format!("{message}. Save to keep this EagleScene change.");
}

pub(crate) fn editing_dff_filtered_uv_anim_options(dff: &EditingDffState) -> Vec<String> {
    let query = lower(dff.uv_anim_picker_search.trim());
    editing_dff_uv_anim_options(dff)
        .into_iter()
        .filter(|name| query.is_empty() || lower(name).contains(&query))
        .collect()
}

pub(super) fn default_dff_uv_animation(name: &str) -> DffUvAnimation {
    DffUvAnimation {
        name: name.to_string(),
        type_id: 0x1c1,
        flags: 0,
        duration: 1.0,
        node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
        // Frame layout follows DragonFF/Kam's UV animation convention:
        // rotation_z, scale_x, scale_y, unused, position_x, flipped_position_y.
        frames: vec![
            DffUvAnimFrame {
                time: 0.0,
                uv: [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
                prev: -1,
            },
            DffUvAnimFrame {
                time: 1.0,
                // Move by one complete wrapped texture tile. The animation
                // restarts at time zero, so a fractional offset visibly snaps
                // backward while a whole-tile offset loops seamlessly.
                uv: [0.0, 1.0, 1.0, 0.0, -1.0, 0.0],
                prev: 0,
            },
        ],
    }
}

pub(super) fn ensure_dff_uv_animation(raw: &mut RawMesh, name: &str) -> usize {
    if let Some(idx) = raw
        .uv_animations
        .iter()
        .position(|animation| animation.name.eq_ignore_ascii_case(name))
    {
        return idx;
    }
    raw.uv_animations.push(default_dff_uv_animation(name));
    raw.uv_animations.len() - 1
}

pub(super) fn selected_dff_uv_animation_name(dff: &EditingDffState) -> Option<String> {
    dff.raw
        .material_animations
        .get(dff.selected_material)
        .and_then(|animation| animation.names.first())
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(ToString::to_string)
}

pub(super) fn selected_dff_uv_animation(dff: &EditingDffState) -> Option<&DffUvAnimation> {
    let name = selected_dff_uv_animation_name(dff)?;
    dff.raw
        .uv_animations
        .iter()
        .find(|animation| animation.name.eq_ignore_ascii_case(&name))
}

pub(super) fn dff_uv_animation_is_continuous(animation: &DffUvAnimation) -> bool {
    let (Some(first), Some(last)) = (animation.frames.first(), animation.frames.last()) else {
        return false;
    };
    [4, 5].into_iter().all(|component| {
        let motion = last.uv[component] - first.uv[component];
        (motion - motion.round()).abs() < 0.0001
    })
}

pub(crate) fn toggle_selected_material_uv_animation_continuous(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(name) = selected_dff_uv_animation_name(dff) else {
        app.status_message = "Assign a UV animation first".to_string();
        return false;
    };
    let idx = ensure_dff_uv_animation(&mut dff.raw, &name);
    if dff.raw.uv_animations[idx].frames.len() < 2 {
        dff.raw.uv_animations[idx] = default_dff_uv_animation(&name);
    }
    let animation = &mut dff.raw.uv_animations[idx];
    let continuous = dff_uv_animation_is_continuous(animation);
    let first = animation.frames.first().copied().unwrap();
    let last = animation.frames.last_mut().unwrap();
    for component in [4, 5] {
        let motion = last.uv[component] - first.uv[component];
        last.uv[component] = if continuous {
            first.uv[component]
                + if motion.abs() < 0.0001 {
                    0.0
                } else {
                    motion.signum() * 0.25
                }
        } else {
            let whole_tiles = if motion.abs() < 0.0001 {
                0.0
            } else {
                motion.signum() * motion.abs().round().max(1.0)
            };
            first.uv[component] + whole_tiles
        };
    }
    if continuous
        && (last.uv[4] - first.uv[4]).abs() < 0.0001
        && (last.uv[5] - first.uv[5]).abs() < 0.0001
    {
        last.uv[4] = first.uv[4] - 0.25;
    }
    dff.dirty = true;
    app.status_message = if continuous {
        format!(
            "UV animation '{}' seamless looping disabled",
            animation.name
        )
    } else {
        format!("UV animation '{}' now loops continuously", animation.name)
    };
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn adjust_selected_material_uv_animation_speed(
    app: &mut AppState,
    faster: bool,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(name) = selected_dff_uv_animation_name(dff) else {
        app.status_message = "Assign a UV animation first".to_string();
        return false;
    };
    let idx = ensure_dff_uv_animation(&mut dff.raw, &name);
    let animation = &mut dff.raw.uv_animations[idx];
    let factor = if faster { 0.8 } else { 1.25 };
    animation.duration = (animation.duration.max(0.05) * factor).clamp(0.05, 60.0);
    dff.dirty = true;
    app.status_message = format!(
        "UV animation '{}' speed: {:.2} loops/sec ({:.2}s loop)",
        animation.name,
        1.0 / animation.duration,
        animation.duration
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn adjust_selected_material_uv_animation_motion(
    app: &mut AppState,
    axis: usize,
    positive: bool,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(name) = selected_dff_uv_animation_name(dff) else {
        app.status_message = "Assign a UV animation first".to_string();
        return false;
    };
    let idx = ensure_dff_uv_animation(&mut dff.raw, &name);
    let animation = &mut dff.raw.uv_animations[idx];
    if animation.frames.len() < 2 {
        *animation = default_dff_uv_animation(&name);
    }
    animation.duration = animation.duration.max(0.05);
    let component = if axis == 0 { 4 } else { 5 };
    let start = animation
        .frames
        .first()
        .map(|frame| frame.uv[component])
        .unwrap_or(0.0);
    let continuous = dff_uv_animation_is_continuous(animation);
    let frame = animation
        .frames
        .last_mut()
        .expect("default animation has frames");
    let step = if continuous { 1.0 } else { 0.25 };
    let delta = if positive { -step } else { step };
    let motion = frame.uv[component] - start;
    let base = if continuous { motion.round() } else { motion };
    frame.uv[component] = (start + base + delta).clamp(-16.0, 16.0);
    dff.dirty = true;
    app.status_message = format!(
        "UV animation '{}' continuous motion: U {:.0}, V {:.0} tiles/loop",
        animation.name, frame.uv[4], frame.uv[5]
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn assign_selected_material_uv_animation(app: &mut AppState, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        app.status_message = "UV animation name is empty".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let material = dff.selected_material;
    if material >= dff.raw.material_textures.len().max(1) {
        app.status_message = "Selected material no longer exists".to_string();
        return false;
    }
    if dff.raw.material_animations.len() <= material {
        dff.raw
            .material_animations
            .resize_with(material + 1, DffMaterialAnim::default);
    }
    dff.raw.material_animations[material].names = vec![name.to_string()];
    ensure_dff_uv_animation(&mut dff.raw, name);
    dff.uv_anim_picker_open = false;
    dff.uv_anim_picker_search.clear();
    dff.uv_anim_picker_scroll = 0.0;
    dff.dirty = true;
    app.status_message = format!("Assigned UV animation '{name}' to material {material}");
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn clear_selected_material_uv_animation(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let material = dff.selected_material;
    if dff.raw.material_animations.len() <= material
        || dff.raw.material_animations[material].names.is_empty()
    {
        app.status_message = "Selected material has no UV animation".to_string();
        return false;
    }
    dff.raw.material_animations[material].names.clear();
    dff.dirty = true;
    app.status_message = format!("Cleared UV animation from material {material}");
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn update_dff_uv_anim_picker_text_input(app: &mut AppState) -> bool {
    if app.editing.texture_category_menu.is_some() {
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.texture_picker_open {
        if is_key_pressed(KeyCode::Escape) {
            dff.texture_picker_open = false;
            return true;
        }
        let mut changed = false;
        if is_key_pressed(KeyCode::Backspace) && !dff.texture_picker_search.is_empty() {
            dff.texture_picker_search.pop();
            changed = true;
        }
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() {
                dff.texture_picker_search.push(ch);
                changed = true;
            }
        }
        if changed {
            dff.texture_picker_scroll = 0.0;
        }
        return changed
            || (!is_mouse_button_pressed(MouseButton::Left)
                && !is_mouse_button_down(MouseButton::Left)
                && !is_mouse_button_pressed(MouseButton::Right)
                && safe_mouse_wheel().1 == 0.0);
    }
    if !dff.uv_anim_picker_open
        && !dff.dff_2dfx_type_picker_open
        && !dff.dff_2dfx_corona_preset_picker_open
        && !dff.dff_2dfx_payload_editor_open
    {
        return false;
    }
    let mut changed = false;
    if is_key_pressed(KeyCode::Escape) {
        dff.uv_anim_picker_open = false;
        dff.dff_2dfx_type_picker_open = false;
        dff.dff_2dfx_pending_add_position = None;
        dff.dff_2dfx_corona_preset_picker_open = false;
        dff.dff_2dfx_payload_editor_open = false;
        return true;
    }
    if dff.dff_2dfx_corona_preset_picker_open {
        drain_text_input();
        // This picker has no text fields. Leave pointer input unclaimed so
        // `handle_editing_2dfx_modal_click` can activate its rows and Close
        // button later in the input pass.
        return false;
    }
    if dff.dff_2dfx_payload_editor_open {
        if selected_dff_2dfx_effect_id(dff) == Some(0) && is_mouse_button_down(MouseButton::Left) {
            let mouse: Vec2 = mouse_position().into();
            for channel in 0..3 {
                let rect = editing_dff_2dfx_light_color_bar_rect(channel);
                if rect.contains(mouse) {
                    let value =
                        (((mouse.x - rect.x) / rect.w).clamp(0.0, 1.0) * 255.0).round() as u8;
                    set_dff_2dfx_light_color_value(dff, channel, value);
                    return true;
                }
            }
        }
        if dff_2dfx_active_choice_info(dff).is_some() {
            drain_text_input();
            // Choice rows are pointer-driven. Do not consume the frame here:
            // `handle_editing_2dfx_modal_click` still needs to receive the
            // click so it can select an option or dismiss the dropdown.
            return false;
        }
        if let Some(active) = dff.dff_2dfx_payload_active_field {
            let active_particle_name = dff_2dfx_active_payload_is_particle_name(dff);
            if let Some(value) = dff.dff_2dfx_payload_fields.get_mut(active) {
                if is_key_pressed(KeyCode::Backspace) && !value.is_empty() {
                    value.pop();
                    changed = true;
                    if active_particle_name {
                        dff.dff_2dfx_particle_picker_scroll = 0.0;
                    }
                }
                while let Some(ch) = get_char_pressed() {
                    if !ch.is_control() {
                        value.push(ch);
                        changed = true;
                        if active_particle_name {
                            dff.dff_2dfx_particle_picker_scroll = 0.0;
                        }
                    }
                }
            } else {
                dff.dff_2dfx_payload_active_field = None;
                drain_text_input();
            }
        } else {
            drain_text_input();
        }
        return changed
            || (!is_mouse_button_pressed(MouseButton::Left)
                && !is_mouse_button_down(MouseButton::Left)
                && !is_mouse_button_pressed(MouseButton::Right)
                && safe_mouse_wheel().1 == 0.0);
    }
    if dff.dff_2dfx_type_picker_open {
        if is_key_pressed(KeyCode::Backspace) && !dff.dff_2dfx_type_picker_search.is_empty() {
            dff.dff_2dfx_type_picker_search.pop();
            dff.dff_2dfx_type_picker_scroll = 0.0;
            changed = true;
        }
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() {
                dff.dff_2dfx_type_picker_search.push(ch);
                dff.dff_2dfx_type_picker_scroll = 0.0;
                changed = true;
            }
        }
        return changed
            || (!is_mouse_button_pressed(MouseButton::Left)
                && !is_mouse_button_down(MouseButton::Left)
                && !is_mouse_button_pressed(MouseButton::Right)
                && safe_mouse_wheel().1 == 0.0);
    }
    if is_key_pressed(KeyCode::Backspace) && !dff.uv_anim_picker_search.is_empty() {
        dff.uv_anim_picker_search.pop();
        dff.uv_anim_picker_scroll = 0.0;
        changed = true;
    }
    while let Some(ch) = get_char_pressed() {
        if !ch.is_control() {
            dff.uv_anim_picker_search.push(ch);
            dff.uv_anim_picker_scroll = 0.0;
            changed = true;
        }
    }
    changed
        || (!is_mouse_button_pressed(MouseButton::Left)
            && !is_mouse_button_down(MouseButton::Left)
            && !is_mouse_button_pressed(MouseButton::Right)
            && safe_mouse_wheel().1 == 0.0)
}

pub(crate) fn editing_make_face_from_selected_vertices(app: &mut AppState) -> bool {
    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            if dff.raw.components.len() > 1 {
                app.status_message = "Topology creation is disabled for multi-geometry DFFs because appended faces cannot be assigned safely; separate the target geometry first".to_string();
                return false;
            }
            let material = dff_topology_material(dff);
            let selected_edges = dff_selected_edge_set(dff);
            if selected_edges.len() > 2 {
                if let Some(components) = selected_edge_components(&selected_edges) {
                    if let [(polygon, true)] = components.as_slice() {
                        let Some(polygon) =
                            orient_polygon_toward_camera(app.camera.pos, polygon.clone(), |idx| {
                                dff.raw.vertices.get(idx).map(|vertex| to_mq(*vertex))
                            })
                        else {
                            app.status_message =
                                "Could not orient the selected DFF boundary".to_string();
                            return false;
                        };
                        let Some((first, face_count)) =
                            append_dff_polygon_fill(&mut dff.raw, &polygon, material)
                        else {
                            app.status_message =
                                "The selected DFF boundary is not a simple, planar polygon"
                                    .to_string();
                            return false;
                        };
                        recalc_raw_normals(&mut dff.raw);
                        sync_single_dff_component_ranges(&mut dff.raw);
                        dff.selected_face = Some(first);
                        dff.selected_faces = (first..dff.raw.triangles.len()).collect();
                        dff.selected_edges.clear();
                        dff.selected_vertices = dff_uv_face_vertices(&dff.raw, &dff.selected_faces);
                        dff.selected_vertex = dff.selected_vertices.iter().next_back().copied();
                        dff.dirty = true;
                        app.status_message = format!(
                            "Filled {}-edge DFF boundary with {face_count} contextual-UV face(s)",
                            polygon.len()
                        );
                        refresh_editing_dff_preview(app);
                        return true;
                    }
                }
                let Some(faces) =
                    bridge_selected_edge_loops(app.camera.pos, &selected_edges, |idx| {
                        dff.raw.vertices.get(idx).map(|vertex| to_mq(*vertex))
                    })
                else {
                    app.status_message =
                        "Select two matching DFF edge loops or chains to bridge".to_string();
                    return false;
                };
                let first = dff.raw.triangles.len();
                let face_count = bridge_face_triangle_count(&faces);
                push_dff_bridge_faces(&mut dff.raw, &faces, material);
                recalc_raw_normals(&mut dff.raw);
                sync_single_dff_component_ranges(&mut dff.raw);
                dff.selected_face = Some(first);
                dff.selected_faces = (first..dff.raw.triangles.len()).collect();
                dff.dirty = true;
                app.status_message = format!("Bridged DFF edge loops into {face_count} face(s)");
                refresh_editing_dff_preview(app);
                return true;
            }
            if selected_edges.len() == 2 {
                let edges = selected_edges.iter().copied().collect::<Vec<_>>();
                let Some(indices) =
                    bridge_edge_indices(app.camera.pos, edges[0], edges[1], |idx| {
                        dff.raw.vertices.get(idx).map(|vertex| to_mq(*vertex))
                    })
                else {
                    app.status_message = "Could not bridge selected DFF edges".to_string();
                    return false;
                };
                let first = dff.raw.triangles.len();
                dff.raw.triangles.push(Tri {
                    a: indices[0] as u32,
                    b: indices[1] as u32,
                    c: indices[2] as u32,
                    material,
                });
                dff.raw.triangles.push(Tri {
                    a: indices[0] as u32,
                    b: indices[2] as u32,
                    c: indices[3] as u32,
                    material,
                });
                recalc_raw_normals(&mut dff.raw);
                sync_single_dff_component_ranges(&mut dff.raw);
                dff.selected_face = Some(first);
                dff.selected_faces.clear();
                dff.selected_faces.insert(first);
                dff.selected_faces.insert(first + 1);
                dff.dirty = true;
                app.status_message = "Bridged 2 DFF edges into 2 face(s)".to_string();
                refresh_editing_dff_preview(app);
                return true;
            }
            // Box selection can select several UV-seam vertex records at one
            // visible point. Topology creation operates on visible positions,
            // so collapse those coincident records before ordering the polygon.
            let selected = dff_selected_vertex_positions(dff);
            if selected.len() < 3 {
                app.status_message =
                    "Select at least 3 DFF vertices or a closed edge boundary".to_string();
                return false;
            }
            if selected.iter().any(|idx| *idx >= dff.raw.vertices.len()) {
                app.status_message = "Selected DFF vertex no longer exists".to_string();
                return false;
            }
            let selected_indices = selected.iter().copied().collect::<Vec<_>>();
            let ordered_boundary =
                if let Some(boundary) = dff_selected_vertex_boundary(&dff.raw, &selected) {
                    boundary
                } else {
                    let Some(ordered) =
                        camera_facing_vertex_order(app.camera.pos, &selected_indices, |idx| {
                            dff.raw.vertices.get(idx).map(|vertex| to_mq(*vertex))
                        })
                    else {
                        app.status_message = "Could not order selected DFF vertices".to_string();
                        return false;
                    };
                    ordered
                };
            let Some(indices) =
                orient_polygon_toward_camera(app.camera.pos, ordered_boundary, |idx| {
                    dff.raw.vertices.get(idx).map(|vertex| to_mq(*vertex))
                })
            else {
                app.status_message = "Could not order selected DFF vertices".to_string();
                return false;
            };
            let Some((first_face, face_count)) =
                append_dff_polygon_fill(&mut dff.raw, &indices, material)
            else {
                app.status_message =
                    "Selected DFF vertices do not form a simple, planar polygon".to_string();
                return false;
            };
            recalc_raw_normals(&mut dff.raw);
            sync_single_dff_component_ranges(&mut dff.raw);
            dff.selected_face = Some(first_face);
            dff.selected_faces = (first_face..dff.raw.triangles.len()).collect();
            dff.selected_edges.clear();
            dff.selected_vertices = dff_uv_face_vertices(&dff.raw, &dff.selected_faces);
            dff.selected_vertex = dff.selected_vertices.iter().next_back().copied();
            dff.dirty = true;
            app.status_message = format!(
                "Created {face_count} contextual-UV DFF face(s) from {} selected vertices",
                indices.len()
            );
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) => {
            let selected_vertices = col_selected_vertex_set(col);
            if col_vertices_touch_generated_primitive(col, selected_vertices.iter().copied()) {
                app.status_message =
                    "Generated capsule and rotated-box vertices cannot be used to create faces; select the primitive instead"
                        .to_string();
                return false;
            }
            let selected_edges = col_selected_edge_set(col);
            if selected_edges.len() > 2 {
                let Some(faces) =
                    bridge_selected_edge_loops(app.camera.pos, &selected_edges, |idx| {
                        col.mesh.vertices.get(idx).map(|vertex| to_mq(*vertex))
                    })
                else {
                    app.status_message =
                        "Select two matching COL edge loops or chains to bridge".to_string();
                    return false;
                };
                if !bridge_faces_fit_col(&faces) {
                    app.status_message = "Selected COL edge loop cannot be written".to_string();
                    return false;
                }
                let template = col.mesh.faces.get(col.selected_face).cloned();
                let material = template.as_ref().map(|face| face.material).unwrap_or(0);
                let light = template.as_ref().map(|face| face.light).unwrap_or(255);
                let img_path = template
                    .as_ref()
                    .map(|face| face.img_path.clone())
                    .unwrap_or_default();
                let first = col.mesh.faces.len();
                let face_count = bridge_face_triangle_count(&faces);
                push_col_bridge_faces(&mut col.mesh, &faces, material, light, &img_path);
                col.selected_face = first;
                col.selected_faces = (first..col.mesh.faces.len()).collect();
                col.selected_vertex = 0;
                col.dirty = true;
                app.status_message = format!("Bridged COL edge loops into {face_count} face(s)");
                return true;
            }
            if selected_edges.len() == 2 {
                let edges = selected_edges.iter().copied().collect::<Vec<_>>();
                let Some(indices) =
                    bridge_edge_indices(app.camera.pos, edges[0], edges[1], |idx| {
                        col.mesh.vertices.get(idx).map(|vertex| to_mq(*vertex))
                    })
                else {
                    app.status_message = "Could not bridge selected COL edges".to_string();
                    return false;
                };
                if indices.iter().any(|idx| *idx > u16::MAX as usize) {
                    app.status_message = "Selected COL edge cannot be written".to_string();
                    return false;
                }
                let template = col.mesh.faces.get(col.selected_face).cloned();
                let material = template.as_ref().map(|face| face.material).unwrap_or(0);
                let light = template.as_ref().map(|face| face.light).unwrap_or(255);
                let img_path = template
                    .as_ref()
                    .map(|face| face.img_path.clone())
                    .unwrap_or_default();
                let first = col.mesh.faces.len();
                for (a, b, c) in [
                    (indices[0], indices[1], indices[2]),
                    (indices[0], indices[2], indices[3]),
                ] {
                    col.mesh.faces.push(CollisionFace {
                        a: a as u16,
                        b: b as u16,
                        c: c as u16,
                        material,
                        light,
                        img_path: img_path.clone(),
                        material_file_offset: 0,
                        light_file_offset: 0,
                    });
                }
                col.selected_face = first;
                col.selected_faces.clear();
                col.selected_faces.insert(first);
                col.selected_faces.insert(first + 1);
                col.selected_vertex = 0;
                col.dirty = true;
                app.status_message = "Bridged 2 COL edges into 2 face(s)".to_string();
                return true;
            }
            let selected = col_selected_vertex_set(col);
            if selected.len() >= 6 && selected.len() % 2 == 0 {
                let selected_indices = selected.iter().copied().collect::<Vec<_>>();
                let Some(quads) =
                    bridge_vertex_loop_indices(app.camera.pos, &selected_indices, |idx| {
                        col.mesh.vertices.get(idx).map(|vertex| to_mq(*vertex))
                    })
                else {
                    app.status_message =
                        "Could not split selected COL vertices into two bridge loops".to_string();
                    return false;
                };
                if selected.iter().any(|idx| *idx > u16::MAX as usize) {
                    app.status_message = "Selected COL vertex cannot be written".to_string();
                    return false;
                }
                let template = col.mesh.faces.get(col.selected_face).cloned();
                let material = template.as_ref().map(|face| face.material).unwrap_or(0);
                let light = template.as_ref().map(|face| face.light).unwrap_or(255);
                let img_path = template
                    .as_ref()
                    .map(|face| face.img_path.clone())
                    .unwrap_or_default();
                let first = col.mesh.faces.len();
                for indices in &quads {
                    for (a, b, c) in [
                        (indices[0], indices[1], indices[2]),
                        (indices[0], indices[2], indices[3]),
                    ] {
                        col.mesh.faces.push(CollisionFace {
                            a: a as u16,
                            b: b as u16,
                            c: c as u16,
                            material,
                            light,
                            img_path: img_path.clone(),
                            material_file_offset: 0,
                            light_file_offset: 0,
                        });
                    }
                }
                col.selected_face = first;
                col.selected_faces = (first..col.mesh.faces.len()).collect();
                col.selected_vertex = 0;
                col.dirty = true;
                app.status_message = format!(
                    "Bridged {} COL vertices into {} face(s)",
                    selected.len(),
                    quads.len() * 2
                );
                return true;
            }
            if selected.len() < 3 || selected.len() > 4 {
                app.status_message =
                    "Select 3/4 COL vertices, an even bridge loop, or 2 COL edges".to_string();
                return false;
            }
            if selected
                .iter()
                .any(|idx| *idx >= col.mesh.vertices.len() || *idx > u16::MAX as usize)
            {
                app.status_message = "Selected COL vertex cannot be written".to_string();
                return false;
            }
            let selected_indices = selected.iter().copied().collect::<Vec<_>>();
            let Some(indices) =
                camera_facing_vertex_order(app.camera.pos, &selected_indices, |idx| {
                    col.mesh.vertices.get(idx).map(|vertex| to_mq(*vertex))
                })
            else {
                app.status_message = "Could not order selected COL vertices".to_string();
                return false;
            };
            let template = col.mesh.faces.get(col.selected_face).cloned();
            let material = template.as_ref().map(|face| face.material).unwrap_or(0);
            let light = template.as_ref().map(|face| face.light).unwrap_or(255);
            let img_path = template
                .as_ref()
                .map(|face| face.img_path.clone())
                .unwrap_or_default();
            let push_face = |mesh: &mut CollisionMesh, a: usize, b: usize, c: usize| {
                mesh.faces.push(CollisionFace {
                    a: a as u16,
                    b: b as u16,
                    c: c as u16,
                    material,
                    light,
                    img_path: img_path.clone(),
                    material_file_offset: 0,
                    light_file_offset: 0,
                });
            };
            push_face(&mut col.mesh, indices[0], indices[1], indices[2]);
            if indices.len() == 4 {
                push_face(&mut col.mesh, indices[0], indices[2], indices[3]);
            }
            col.selected_face =
                col.mesh
                    .faces
                    .len()
                    .saturating_sub(if indices.len() == 4 { 2 } else { 1 });
            col.selected_faces.clear();
            col.selected_faces.insert(col.selected_face);
            if indices.len() == 4 {
                col.selected_faces.insert(col.selected_face + 1);
            }
            col.selected_vertex = 0;
            col.dirty = true;
            app.status_message = format!(
                "Created {} COL face(s) from {} selected vertices",
                if indices.len() == 4 { 2 } else { 1 },
                indices.len()
            );
            true
        }
        _ => false,
    }
}

pub(crate) fn editing_extrude_selected(app: &mut AppState) -> bool {
    if let Some(changed) =
        apply_dff_operation_to_multi_selection(app, "Extruded geometry", editing_extrude_selected)
    {
        return changed;
    }
    if matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(dff)) if dff.raw.components.len() > 1)
    {
        app.status_message =
            "Extrusion is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return false;
    }
    match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff))
            if dff.select_mode == EditingSelectMode::Face
                && !dff_selected_face_set(dff).is_empty() =>
        {
            editing_extrude_selected_faces(app)
        }
        Some(EditingAsset::Col(col))
            if col.select_mode == EditingSelectMode::Face
                && !col_selected_face_set(col).is_empty() =>
        {
            editing_extrude_selected_faces(app)
        }
        Some(EditingAsset::Dff(dff))
            if dff.select_mode == EditingSelectMode::Edge
                && !dff_selected_edge_set(dff).is_empty() =>
        {
            editing_extrude_selected_edges(app)
        }
        Some(EditingAsset::Col(col))
            if col.select_mode == EditingSelectMode::Edge
                && !col_selected_edge_set(col).is_empty() =>
        {
            editing_extrude_selected_edges(app)
        }
        Some(EditingAsset::Dff(dff))
            if dff.select_mode == EditingSelectMode::Vertex
                && !dff_explicit_selected_vertex_set(dff).is_empty() =>
        {
            editing_extrude_selected_vertices(app)
        }
        Some(EditingAsset::Col(col))
            if col.select_mode == EditingSelectMode::Vertex
                && !col_explicit_selected_vertex_set(col).is_empty() =>
        {
            editing_extrude_selected_vertices(app)
        }
        Some(EditingAsset::Dff(dff)) if !dff_selected_edge_set(dff).is_empty() => {
            editing_extrude_selected_edges(app)
        }
        Some(EditingAsset::Col(col)) if !col_selected_edge_set(col).is_empty() => {
            editing_extrude_selected_edges(app)
        }
        _ => {
            app.status_message =
                "Select face(s), edge(s), or vertex(es) before extruding".to_string();
            false
        }
    }
}

pub(super) fn editing_extrude_selected_faces(app: &mut AppState) -> bool {
    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            let selected = dff_selected_face_set(dff);
            if selected.is_empty() {
                app.status_message = "Select DFF face(s) before extruding".to_string();
                return false;
            }
            let source = selected
                .iter()
                .filter_map(|&index| {
                    dff.raw
                        .triangles
                        .get(index)
                        .copied()
                        .map(|tri| (index, tri))
                })
                .collect::<Vec<_>>();
            let mut remap = BTreeMap::<usize, usize>::new();
            let mut boundary = BTreeMap::<(usize, usize), (usize, usize, u16, usize)>::new();
            for (_, tri) in &source {
                for (a, b) in [
                    (tri.a as usize, tri.b as usize),
                    (tri.b as usize, tri.c as usize),
                    (tri.c as usize, tri.a as usize),
                ] {
                    let entry =
                        boundary
                            .entry(editing_edge_key(a, b))
                            .or_insert((a, b, tri.material, 0));
                    entry.3 += 1;
                }
                for old in [tri.a as usize, tri.b as usize, tri.c as usize] {
                    if old < dff.raw.vertices.len() && !remap.contains_key(&old) {
                        let new = raw_append_vertex_copy(&mut dff.raw, old);
                        remap.insert(old, new);
                    }
                }
            }
            if remap.is_empty() {
                app.status_message = "Selected DFF face(s) no longer exist".to_string();
                return false;
            }
            let mut cap_faces = BTreeSet::new();
            for (index, tri) in source {
                let (Some(a), Some(b), Some(c)) = (
                    remap.get(&(tri.a as usize)).copied(),
                    remap.get(&(tri.b as usize)).copied(),
                    remap.get(&(tri.c as usize)).copied(),
                ) else {
                    continue;
                };
                dff.raw.triangles[index] = Tri {
                    a: a as u32,
                    b: b as u32,
                    c: c as u32,
                    material: tri.material,
                };
                cap_faces.insert(index);
            }
            for (_, (a, b, material, count)) in boundary {
                if count != 1 {
                    continue;
                }
                let (Some(na), Some(nb)) = (remap.get(&a).copied(), remap.get(&b).copied()) else {
                    continue;
                };
                dff.raw.triangles.push(Tri {
                    a: a as u32,
                    b: b as u32,
                    c: nb as u32,
                    material,
                });
                dff.raw.triangles.push(Tri {
                    a: a as u32,
                    b: nb as u32,
                    c: na as u32,
                    material,
                });
            }
            recalc_raw_normals(&mut dff.raw);
            dff.selected_face = cap_faces.iter().next_back().copied();
            dff.selected_faces = cap_faces;
            dff.selected_edges.clear();
            dff.selected_vertex = None;
            dff.selected_vertices = remap.values().copied().collect();
            dff.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} DFF face(s)", dff.selected_faces.len());
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) => {
            let selected = col_selected_face_set(col);
            if selected.is_empty() {
                app.status_message = "Select COL face(s) before extruding".to_string();
                return false;
            }
            if selected
                .iter()
                .any(|face| col_generated_primitive_for_face(col, *face).is_some())
            {
                app.status_message =
                    "Generated capsule and rotated-box faces cannot be extruded; select the primitive instead"
                        .to_string();
                return false;
            }
            let source = selected
                .iter()
                .filter_map(|&index| col.mesh.faces.get(index).cloned().map(|face| (index, face)))
                .collect::<Vec<_>>();
            let mut remap = BTreeMap::<usize, usize>::new();
            let mut boundary =
                BTreeMap::<(usize, usize), (usize, usize, CollisionFace, usize)>::new();
            for (_, face) in &source {
                for (a, b) in [
                    (face.a as usize, face.b as usize),
                    (face.b as usize, face.c as usize),
                    (face.c as usize, face.a as usize),
                ] {
                    let entry =
                        boundary
                            .entry(editing_edge_key(a, b))
                            .or_insert((a, b, face.clone(), 0));
                    entry.3 += 1;
                }
                for old in [face.a as usize, face.b as usize, face.c as usize] {
                    if old >= col.mesh.vertices.len() || remap.contains_key(&old) {
                        continue;
                    }
                    if col.mesh.vertices.len() > u16::MAX as usize {
                        app.status_message = "COL has too many vertices to extrude".to_string();
                        return false;
                    }
                    let new = col.mesh.vertices.len();
                    col.mesh.vertices.push(col.mesh.vertices[old]);
                    remap.insert(old, new);
                }
            }
            if remap.is_empty() {
                app.status_message = "Selected COL face(s) no longer exist".to_string();
                return false;
            }
            let mut cap_faces = BTreeSet::new();
            for (index, mut face) in source {
                let (Some(a), Some(b), Some(c)) = (
                    remap.get(&(face.a as usize)).copied(),
                    remap.get(&(face.b as usize)).copied(),
                    remap.get(&(face.c as usize)).copied(),
                ) else {
                    continue;
                };
                face.a = a as u16;
                face.b = b as u16;
                face.c = c as u16;
                col.mesh.faces[index] = face;
                cap_faces.insert(index);
            }
            for (_, (a, b, template, count)) in boundary {
                if count != 1 {
                    continue;
                }
                let (Some(na), Some(nb)) = (remap.get(&a).copied(), remap.get(&b).copied()) else {
                    continue;
                };
                for (fa, fb, fc) in [(a, b, nb), (a, nb, na)] {
                    col.mesh.faces.push(CollisionFace {
                        a: fa as u16,
                        b: fb as u16,
                        c: fc as u16,
                        material: template.material,
                        light: template.light,
                        img_path: template.img_path.clone(),
                        material_file_offset: 0,
                        light_file_offset: 0,
                    });
                }
            }
            refresh_editing_col_bounds(col);
            col.selected_face = cap_faces.iter().next_back().copied().unwrap_or(usize::MAX);
            col.selected_faces = cap_faces;
            col.selected_edges.clear();
            col.selected_vertex = 0;
            col.selected_vertices = remap.values().copied().collect();
            col.selected_primitive = None;
            col.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} COL face(s)", col.selected_faces.len());
            true
        }
        _ => false,
    }
}

pub(super) fn editing_extrude_selected_vertices(app: &mut AppState) -> bool {
    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            let selected = dff_explicit_selected_vertex_set(dff);
            if selected.is_empty() {
                app.status_message = "Select DFF vertex(es) before extruding".to_string();
                return false;
            }
            let mut new_vertices = BTreeSet::new();
            let mut new_edges = BTreeSet::new();
            for old in selected {
                let Some(vertex) = dff.raw.vertices.get(old).copied() else {
                    continue;
                };
                let new_idx = dff.raw.vertices.len();
                dff.raw.vertices.push(vertex);
                if dff.raw.normals.len() == new_idx {
                    dff.raw
                        .normals
                        .push(dff.raw.normals.get(old).copied().unwrap_or_default());
                }
                if dff.raw.uvs.len() == new_idx {
                    dff.raw
                        .uvs
                        .push(dff.raw.uvs.get(old).copied().unwrap_or_default());
                }
                for uvs in &mut dff.raw.secondary_uvs {
                    if uvs.len() == new_idx {
                        uvs.push(uvs.get(old).copied().unwrap_or_default());
                    }
                }
                if dff.raw.prelit_colors.len() == new_idx {
                    dff.raw
                        .prelit_colors
                        .push(dff.raw.prelit_colors.get(old).copied().unwrap_or_default());
                }
                if dff.raw.prelit_alphas.len() == new_idx {
                    dff.raw
                        .prelit_alphas
                        .push(dff.raw.prelit_alphas.get(old).copied().unwrap_or(1.0));
                }
                if dff.raw.night_prelit_colors.len() == new_idx {
                    dff.raw.night_prelit_colors.push(
                        dff.raw
                            .night_prelit_colors
                            .get(old)
                            .copied()
                            .unwrap_or_default(),
                    );
                }
                if dff.raw.night_prelit_alphas.len() == new_idx {
                    dff.raw
                        .night_prelit_alphas
                        .push(dff.raw.night_prelit_alphas.get(old).copied().unwrap_or(1.0));
                }
                if dff.raw.light_flags.len() == new_idx {
                    dff.raw
                        .light_flags
                        .push(dff.raw.light_flags.get(old).copied().unwrap_or(false));
                }
                new_vertices.insert(new_idx);
                new_edges.insert(editing_edge_key(old, new_idx));
            }
            if new_vertices.is_empty() {
                app.status_message = "Could not extrude selected DFF vertex(es)".to_string();
                return false;
            }
            dff.selected_vertices = new_vertices;
            dff.selected_vertex = dff.selected_vertices.iter().next_back().copied();
            dff.selected_edges = new_edges;
            dff.selected_faces.clear();
            dff.selected_face = None;
            dff.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} DFF vertex(es)", dff.selected_vertices.len());
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) => {
            let selected = col_explicit_selected_vertex_set(col);
            if selected.is_empty() {
                app.status_message = "Select COL vertex(es) before extruding".to_string();
                return false;
            }
            if col_vertices_touch_generated_primitive(col, selected.iter().copied()) {
                app.status_message =
                    "Generated capsule and rotated-box vertices cannot be extruded; select the primitive instead"
                        .to_string();
                return false;
            }
            let mut new_vertices = BTreeSet::new();
            let mut new_edges = BTreeSet::new();
            for old in selected {
                let Some(vertex) = col.mesh.vertices.get(old).copied() else {
                    continue;
                };
                let new_idx = col.mesh.vertices.len();
                if new_idx > u16::MAX as usize {
                    app.status_message = "COL has too many vertices to extrude".to_string();
                    return false;
                }
                col.mesh.vertices.push(vertex);
                new_vertices.insert(new_idx);
                new_edges.insert(editing_edge_key(old, new_idx));
            }
            if new_vertices.is_empty() {
                app.status_message = "Could not extrude selected COL vertex(es)".to_string();
                return false;
            }
            col.selected_vertices = new_vertices;
            col.selected_edges = new_edges;
            col.selected_faces.clear();
            col.selected_face = usize::MAX;
            col.selected_vertex = 0;
            col.selected_primitive = None;
            refresh_editing_col_bounds(col);
            col.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} COL vertex(es)", col.selected_vertices.len());
            true
        }
        _ => false,
    }
}

pub(crate) fn editing_extrude_selected_edges(app: &mut AppState) -> bool {
    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            let selected_edges = dff_selected_edge_set(dff);
            if selected_edges.is_empty() {
                app.status_message = "Select DFF edge(s) before extruding".to_string();
                return false;
            }
            let mut remap = BTreeMap::<usize, usize>::new();
            for (a, b) in &selected_edges {
                for old in [*a, *b] {
                    if remap.contains_key(&old) {
                        continue;
                    }
                    let Some(vertex) = dff.raw.vertices.get(old).copied() else {
                        continue;
                    };
                    let new_idx = dff.raw.vertices.len();
                    dff.raw.vertices.push(vertex);
                    if dff.raw.normals.len() == new_idx {
                        dff.raw
                            .normals
                            .push(dff.raw.normals.get(old).copied().unwrap_or_default());
                    }
                    if dff.raw.uvs.len() == new_idx {
                        dff.raw
                            .uvs
                            .push(dff.raw.uvs.get(old).copied().unwrap_or_default());
                    }
                    for uvs in &mut dff.raw.secondary_uvs {
                        if uvs.len() == new_idx {
                            uvs.push(uvs.get(old).copied().unwrap_or_default());
                        }
                    }
                    if dff.raw.prelit_colors.len() == new_idx {
                        dff.raw
                            .prelit_colors
                            .push(dff.raw.prelit_colors.get(old).copied().unwrap_or_default());
                    }
                    if dff.raw.prelit_alphas.len() == new_idx {
                        dff.raw
                            .prelit_alphas
                            .push(dff.raw.prelit_alphas.get(old).copied().unwrap_or(1.0));
                    }
                    if dff.raw.night_prelit_colors.len() == new_idx {
                        dff.raw.night_prelit_colors.push(
                            dff.raw
                                .night_prelit_colors
                                .get(old)
                                .copied()
                                .unwrap_or_default(),
                        );
                    }
                    if dff.raw.night_prelit_alphas.len() == new_idx {
                        dff.raw
                            .night_prelit_alphas
                            .push(dff.raw.night_prelit_alphas.get(old).copied().unwrap_or(1.0));
                    }
                    if dff.raw.light_flags.len() == new_idx {
                        dff.raw
                            .light_flags
                            .push(dff.raw.light_flags.get(old).copied().unwrap_or(false));
                    }
                    remap.insert(old, new_idx);
                }
            }
            let material =
                dff.selected_material
                    .min(dff.raw.material_textures.len().saturating_sub(1)) as u16;
            let first_face = dff.raw.triangles.len();
            let mut new_edges = BTreeSet::new();
            for (a, b) in selected_edges {
                let (Some(na), Some(nb)) = (remap.get(&a).copied(), remap.get(&b).copied()) else {
                    continue;
                };
                dff.raw.triangles.push(Tri {
                    a: a as u32,
                    b: b as u32,
                    c: nb as u32,
                    material,
                });
                dff.raw.triangles.push(Tri {
                    a: a as u32,
                    b: nb as u32,
                    c: na as u32,
                    material,
                });
                new_edges.insert(editing_edge_key(na, nb));
            }
            if new_edges.is_empty() {
                app.status_message = "Could not extrude selected DFF edge(s)".to_string();
                return false;
            }
            recalc_raw_normals(&mut dff.raw);
            dff.selected_edges = new_edges;
            dff.selected_vertices.clear();
            dff.selected_vertex = None;
            dff.selected_face = Some(first_face);
            dff.selected_faces = (first_face..dff.raw.triangles.len()).collect();
            dff.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} DFF edge(s)", dff.selected_edges.len());
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) => {
            let selected_edges = col_selected_edge_set(col);
            if selected_edges.is_empty() {
                app.status_message = "Select COL edge(s) before extruding".to_string();
                return false;
            }
            if col_vertices_touch_generated_primitive(
                col,
                selected_edges.iter().flat_map(|(a, b)| [*a, *b]),
            ) {
                app.status_message =
                    "Generated capsule and rotated-box edges cannot be extruded; select the primitive instead"
                        .to_string();
                return false;
            }
            let mut remap = BTreeMap::<usize, usize>::new();
            for (a, b) in &selected_edges {
                for old in [*a, *b] {
                    if remap.contains_key(&old) {
                        continue;
                    }
                    let Some(vertex) = col.mesh.vertices.get(old).copied() else {
                        continue;
                    };
                    let new_idx = col.mesh.vertices.len();
                    if new_idx > u16::MAX as usize {
                        app.status_message = "COL has too many vertices to extrude".to_string();
                        return false;
                    }
                    col.mesh.vertices.push(vertex);
                    remap.insert(old, new_idx);
                }
            }
            let template = col.mesh.faces.get(col.selected_face).cloned();
            let material = template.as_ref().map(|face| face.material).unwrap_or(0);
            let light = template.as_ref().map(|face| face.light).unwrap_or(255);
            let img_path = template
                .as_ref()
                .map(|face| face.img_path.clone())
                .unwrap_or_default();
            let first_face = col.mesh.faces.len();
            let mut new_edges = BTreeSet::new();
            for (a, b) in selected_edges {
                let (Some(na), Some(nb)) = (remap.get(&a).copied(), remap.get(&b).copied()) else {
                    continue;
                };
                for (fa, fb, fc) in [(a, b, nb), (a, nb, na)] {
                    col.mesh.faces.push(CollisionFace {
                        a: fa as u16,
                        b: fb as u16,
                        c: fc as u16,
                        material,
                        light,
                        img_path: img_path.clone(),
                        material_file_offset: 0,
                        light_file_offset: 0,
                    });
                }
                new_edges.insert(editing_edge_key(na, nb));
            }
            if new_edges.is_empty() {
                app.status_message = "Could not extrude selected COL edge(s)".to_string();
                return false;
            }
            refresh_editing_col_bounds(col);
            col.selected_edges = new_edges;
            col.selected_faces = (first_face..col.mesh.faces.len()).collect();
            col.selected_face = first_face;
            col.selected_vertices.clear();
            col.selected_vertex = 0;
            col.selected_primitive = None;
            col.dirty = true;
            app.transform_mode = TransformMode::Move;
            app.status_message = format!("Extruded {} COL edge(s)", col.selected_edges.len());
            true
        }
        _ => false,
    }
}

#[allow(dead_code)]
pub(crate) fn editing_unwrap_selected_dff_uvs(app: &mut AppState, material_scope: bool) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected_faces = if material_scope {
        dff.raw
            .triangles
            .iter()
            .enumerate()
            .filter_map(|(face, triangle)| {
                (triangle.material as usize == dff.selected_material).then_some(face)
            })
            .collect()
    } else {
        dff_selected_face_set(dff)
    };
    let fallback_vertices = dff_selected_vertex_set(dff);
    let before_split = (!selected_faces.is_empty()).then(|| dff.raw.clone());
    let split_count = auto_split_unwrap_faces(&mut dff.raw, &selected_faces);
    let vertices = planar_unwrap_scope_vertices(
        &dff.raw,
        &selected_faces,
        &fallback_vertices,
        dff.selected_material,
        material_scope,
    );
    let changed = planar_unwrap_raw_vertices(&mut dff.raw, &vertices);
    if changed == 0 {
        if let Some(before_split) = before_split {
            dff.raw = before_split;
        }
        app.status_message = "Select a DFF face, material, or vertices to unwrap".to_string();
        return false;
    }
    dff.dirty = true;
    let action = if material_scope {
        format!("Planar unwrapped {changed} DFF material vertex UV(s)")
    } else {
        format!("Planar unwrapped {changed} selected DFF UV(s)")
    };
    app.status_message = unwrap_status_with_split(action, split_count);
    refresh_editing_dff_preview(app);
    true
}

pub(super) fn auto_split_unwrap_faces(raw: &mut RawMesh, faces: &BTreeSet<usize>) -> usize {
    if faces.is_empty() {
        return 0;
    }
    let selected = dff_uv_face_vertices(raw, faces);
    let old_vertex_count = raw.vertices.len();
    split_raw_uv_selection(raw, faces, &selected);
    raw.vertices.len() - old_vertex_count
}

pub(super) fn unwrap_status_with_split(action: String, split_count: usize) -> String {
    if split_count == 0 {
        action
    } else {
        format!("{action}; split {split_count} boundary UV point(s)")
    }
}

pub(super) fn planar_unwrap_scope_vertices(
    raw: &RawMesh,
    selected_faces: &BTreeSet<usize>,
    fallback_vertices: &BTreeSet<usize>,
    selected_material: usize,
    material_scope: bool,
) -> BTreeSet<usize> {
    if material_scope {
        return raw
            .triangles
            .iter()
            .filter(|triangle| triangle.material as usize == selected_material)
            .flat_map(|triangle| {
                [
                    triangle.a as usize,
                    triangle.b as usize,
                    triangle.c as usize,
                ]
            })
            .filter(|index| *index < raw.vertices.len())
            .collect();
    }

    let face_vertices = dff_uv_face_vertices(raw, selected_faces);
    if face_vertices.is_empty() {
        fallback_vertices
            .iter()
            .copied()
            .filter(|index| *index < raw.vertices.len())
            .collect()
    } else {
        face_vertices
    }
}

pub(crate) fn editing_face_aligned_unwrap_selected_dff_uvs(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = dff_selected_face_set(dff);
    let before_split = (!faces.is_empty()).then(|| dff.raw.clone());
    let split_count = auto_split_unwrap_faces(&mut dff.raw, &faces);
    let vertices = dff_uv_face_vertices(&dff.raw, &faces);
    let changed = face_aligned_unwrap_raw_vertices(&mut dff.raw, &vertices, &faces);
    if changed == 0 {
        if let Some(before_split) = before_split {
            dff.raw = before_split;
        }
        app.status_message =
            "Select one or more connected DFF faces to unwrap face-aligned".to_string();
        return false;
    }
    dff.dirty = true;
    app.status_message = unwrap_status_with_split(
        format!("Face-aligned unwrapped {changed} UV(s) using averaged top/bottom edges"),
        split_count,
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_box_unwrap_selected_dff_uvs(
    app: &mut AppState,
    material_scope: bool,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let mut faces = BTreeSet::<usize>::new();
    let mut vertices = BTreeSet::<usize>::new();
    if material_scope {
        for (face_idx, tri) in dff.raw.triangles.iter().enumerate() {
            if tri.material as usize == dff.selected_material {
                faces.insert(face_idx);
                vertices.insert(tri.a as usize);
                vertices.insert(tri.b as usize);
                vertices.insert(tri.c as usize);
            }
        }
    } else {
        faces = dff_selected_face_set(dff);
        for face_idx in &faces {
            if let Some(indices) = raw_triangle_indices(&dff.raw, *face_idx) {
                vertices.extend(indices);
            }
        }
        if vertices.is_empty() {
            vertices = dff_selected_vertex_set(dff);
        }
    }
    let before_split = (!faces.is_empty()).then(|| dff.raw.clone());
    let split_count = auto_split_unwrap_faces(&mut dff.raw, &faces);
    if !faces.is_empty() {
        vertices = dff_uv_face_vertices(&dff.raw, &faces);
    }
    let changed = box_unwrap_raw_vertices(&mut dff.raw, &vertices, &faces);
    if changed == 0 {
        if let Some(before_split) = before_split {
            dff.raw = before_split;
        }
        app.status_message = "Select DFF faces, a material, or vertices to box unwrap".to_string();
        return false;
    }
    dff.dirty = true;
    let action = if material_scope {
        format!("Box unwrapped {changed} DFF material vertex UV(s)")
    } else {
        format!("Box unwrapped {changed} selected DFF UV(s)")
    };
    app.status_message = unwrap_status_with_split(action, split_count);
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_cliff_wrap_unwrap_selected_dff_uvs(
    app: &mut AppState,
    material_scope: bool,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = if material_scope {
        dff.raw
            .triangles
            .iter()
            .enumerate()
            .filter_map(|(face, triangle)| {
                (triangle.material as usize == dff.selected_material).then_some(face)
            })
            .collect::<BTreeSet<_>>()
    } else {
        dff_selected_face_set(dff)
    };
    if faces.is_empty() {
        app.status_message = if material_scope {
            "The selected DFF material has no faces to cliff-wrap unwrap"
        } else {
            "Select the connected DFF cliff-wall faces to cliff-wrap unwrap"
        }
        .to_string();
        return false;
    }

    let before_split = dff.raw.clone();
    let boundary_splits = auto_split_unwrap_faces(&mut dff.raw, &faces);
    let (changed, seam_splits) = cliff_wrap_unwrap_raw_vertices(&mut dff.raw, &faces);
    if changed == 0 {
        dff.raw = before_split;
        app.status_message =
            "Cliff Wrap needs one connected upright wall band with open top and bottom edges"
                .to_string();
        return false;
    }
    dff.dirty = true;
    let scope = if material_scope {
        "selected material"
    } else {
        "selected faces"
    };
    app.status_message = unwrap_status_with_split(
        format!(
            "Cliff-wrap unwrapped {changed} {scope} UV(s); top/bottom pinned and center rows surface-spaced"
        ),
        boundary_splits + seam_splits,
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_nudge_selected_dff_uvs(app: &mut AppState, du: f32, dv: f32) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = dff_selected_vertex_set(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF vertices before nudging UVs".to_string();
        return false;
    }
    ensure_raw_uvs(&mut dff.raw);
    let mut changed = 0usize;
    for idx in selected {
        if let Some(uv) = dff.raw.uvs.get_mut(idx) {
            uv.u += du;
            uv.v += dv;
            changed += 1;
        }
    }
    dff.dirty = true;
    app.status_message = format!("Nudged {changed} selected DFF UV(s)");
    refresh_editing_dff_preview(app);
    true
}

/// Append a new vertex whose attributes are the average of `indices`.
/// Attribute arrays are only extended when they are in sync with `vertices`.
pub(super) fn raw_append_vertex_average(raw: &mut RawMesh, indices: &[usize]) -> usize {
    let n = raw.vertices.len();
    let count = indices.len().max(1) as f32;
    if raw.normals.len() == n {
        let mut acc = V3::default();
        for &idx in indices {
            let value = raw.normals[idx];
            acc.x += value.x;
            acc.y += value.y;
            acc.z += value.z;
        }
        raw.normals.push(V3 {
            x: acc.x / count,
            y: acc.y / count,
            z: acc.z / count,
        });
    }
    if raw.uvs.len() == n {
        let mut u = 0.0f32;
        let mut v = 0.0f32;
        for &idx in indices {
            u += raw.uvs[idx].u;
            v += raw.uvs[idx].v;
        }
        raw.uvs.push(V2 {
            u: u / count,
            v: v / count,
        });
    }
    for uvs in &mut raw.secondary_uvs {
        if uvs.len() == n {
            let mut u = 0.0f32;
            let mut v = 0.0f32;
            for &idx in indices {
                u += uvs[idx].u;
                v += uvs[idx].v;
            }
            uvs.push(V2 {
                u: u / count,
                v: v / count,
            });
        }
    }
    if n > 0 && raw.prelit_colors.len() == n {
        let color = if indices.is_empty() {
            neutral_vertex_color()
        } else {
            let mut acc = V3::default();
            for &idx in indices {
                let value = raw.prelit_colors[idx];
                acc.x += value.x;
                acc.y += value.y;
                acc.z += value.z;
            }
            V3 {
                x: acc.x / count,
                y: acc.y / count,
                z: acc.z / count,
            }
        };
        raw.prelit_colors.push(color);
    }
    if n > 0 && raw.prelit_alphas.len() == n {
        let value = if indices.is_empty() {
            1.0
        } else {
            indices
                .iter()
                .map(|&idx| raw.prelit_alphas[idx])
                .sum::<f32>()
                / count
        };
        raw.prelit_alphas.push(value);
    }
    if n > 0 && raw.night_prelit_colors.len() == n {
        let color = if indices.is_empty() {
            neutral_vertex_color()
        } else {
            let mut acc = V3::default();
            for &idx in indices {
                let value = raw.night_prelit_colors[idx];
                acc.x += value.x;
                acc.y += value.y;
                acc.z += value.z;
            }
            V3 {
                x: acc.x / count,
                y: acc.y / count,
                z: acc.z / count,
            }
        };
        raw.night_prelit_colors.push(color);
    }
    if n > 0 && raw.night_prelit_alphas.len() == n {
        let value = if indices.is_empty() {
            1.0
        } else {
            indices
                .iter()
                .map(|&idx| raw.night_prelit_alphas[idx])
                .sum::<f32>()
                / count
        };
        raw.night_prelit_alphas.push(value);
    }
    if n > 0 && raw.light_flags.len() == n {
        let flag = indices.iter().any(|&idx| raw.light_flags[idx]);
        raw.light_flags.push(flag);
    }
    let mut pos = V3::default();
    for &idx in indices {
        let value = raw.vertices[idx];
        pos.x += value.x;
        pos.y += value.y;
        pos.z += value.z;
    }
    raw.vertices.push(V3 {
        x: pos.x / count,
        y: pos.y / count,
        z: pos.z / count,
    });
    raw.vertices.len() - 1
}

/// Append an exact copy of vertex `src`, keeping attribute arrays in sync.
pub(super) fn raw_append_vertex_copy(raw: &mut RawMesh, src: usize) -> usize {
    let n = raw.vertices.len();
    if raw.normals.len() == n {
        let value = raw.normals[src];
        raw.normals.push(value);
    }
    if raw.uvs.len() == n {
        let value = raw.uvs[src];
        raw.uvs.push(value);
    }
    for uvs in &mut raw.secondary_uvs {
        if uvs.len() == n {
            uvs.push(uvs[src]);
        }
    }
    if raw.prelit_colors.len() == n {
        let value = raw.prelit_colors[src];
        raw.prelit_colors.push(value);
    }
    if raw.prelit_alphas.len() == n {
        raw.prelit_alphas.push(raw.prelit_alphas[src]);
    }
    if raw.night_prelit_colors.len() == n {
        let value = raw.night_prelit_colors[src];
        raw.night_prelit_colors.push(value);
    }
    if raw.night_prelit_alphas.len() == n {
        raw.night_prelit_alphas.push(raw.night_prelit_alphas[src]);
    }
    if raw.light_flags.len() == n {
        let value = raw.light_flags[src];
        raw.light_flags.push(value);
    }
    let value = raw.vertices[src];
    raw.vertices.push(value);
    raw.vertices.len() - 1
}

/// Append a vertex on an existing edge while preserving every vertex-aligned
/// RenderWare stream. This is used by topology tools so cuts do not smear UVs,
/// prelighting, night colours, or additional UV channels.
pub(super) fn raw_append_vertex_lerp(raw: &mut RawMesh, a: usize, b: usize, t: f32) -> usize {
    let index = raw_append_vertex_copy(raw, a);
    let mix = |left: f32, right: f32| left + (right - left) * t;
    let mix_v3 = |left: V3, right: V3| V3 {
        x: mix(left.x, right.x),
        y: mix(left.y, right.y),
        z: mix(left.z, right.z),
    };
    let mix_v2 = |left: V2, right: V2| V2 {
        u: mix(left.u, right.u),
        v: mix(left.v, right.v),
    };
    raw.vertices[index] = mix_v3(raw.vertices[a], raw.vertices[b]);
    if raw.normals.len() > index {
        raw.normals[index] = mix_v3(raw.normals[a], raw.normals[b]);
    }
    if raw.uvs.len() > index {
        raw.uvs[index] = mix_v2(raw.uvs[a], raw.uvs[b]);
    }
    for uvs in &mut raw.secondary_uvs {
        if uvs.len() > index {
            uvs[index] = mix_v2(uvs[a], uvs[b]);
        }
    }
    if raw.prelit_colors.len() > index {
        raw.prelit_colors[index] = mix_v3(raw.prelit_colors[a], raw.prelit_colors[b]);
    }
    if raw.prelit_alphas.len() > index {
        raw.prelit_alphas[index] = mix(raw.prelit_alphas[a], raw.prelit_alphas[b]);
    }
    if raw.night_prelit_colors.len() > index {
        raw.night_prelit_colors[index] =
            mix_v3(raw.night_prelit_colors[a], raw.night_prelit_colors[b]);
    }
    if raw.night_prelit_alphas.len() > index {
        raw.night_prelit_alphas[index] =
            mix(raw.night_prelit_alphas[a], raw.night_prelit_alphas[b]);
    }
    if raw.light_flags.len() > index {
        raw.light_flags[index] = if t < 0.5 {
            raw.light_flags[a]
        } else {
            raw.light_flags[b]
        };
    }
    index
}

pub(crate) fn editing_add_dff_vertex(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message = "Adding vertices is disabled for multi-geometry DFFs; separate the target geometry first".to_string();
        return false;
    }
    let selected = dff_selected_vertex_set(dff)
        .into_iter()
        .filter(|index| *index < dff.raw.vertices.len())
        .collect::<Vec<_>>();
    let index = raw_append_vertex_average(&mut dff.raw, &selected);
    dff.select_mode = EditingSelectMode::Vertex;
    dff.selected_face = None;
    dff.selected_faces.clear();
    dff.selected_edges.clear();
    dff.selected_vertex = Some(index);
    dff.selected_vertices.clear();
    dff.selected_vertices.insert(index);
    dff.dirty = true;
    app.transform_mode = TransformMode::Move;
    app.status_message = format!(
        "Added DFF vertex {index} at {}; move it with the transform gizmo",
        if selected.is_empty() {
            "the origin"
        } else {
            "the selection center"
        }
    );
    refresh_editing_dff_preview(app);
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DffPrimitiveKind {
    Plane,
    Cube,
}

pub(super) fn raw_append_vertex_at(raw: &mut RawMesh, position: V3, uv: V2) -> usize {
    let index = raw_append_vertex_average(raw, &[]);
    raw.vertices[index] = position;
    if let Some(target) = raw.uvs.get_mut(index) {
        *target = uv;
    }
    index
}

pub(super) fn dff_insertion_center(dff: &EditingDffState) -> V3 {
    let selected = dff_selected_vertex_set(dff);
    if selected.is_empty() {
        return V3::default();
    }
    let (sum, count) = selected
        .iter()
        .fold((Vec3::ZERO, 0usize), |(sum, count), index| {
            dff.raw
                .vertices
                .get(*index)
                .map(|vertex| (sum + to_mq(*vertex), count + 1))
                .unwrap_or((sum, count))
        });
    if count == 0 {
        V3::default()
    } else {
        from_mq(sum / count as f32)
    }
}

pub(super) fn sync_single_dff_component_ranges(raw: &mut RawMesh) {
    if let [component] = raw.components.as_mut_slice() {
        component.vertex_start = 0;
        component.vertex_end = raw.vertices.len();
        component.tri_start = 0;
        component.tri_end = raw.triangles.len();
    }
}

pub(crate) fn editing_add_dff_primitive(app: &mut AppState, kind: DffPrimitiveKind) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Add primitives is limited to single-geometry DFFs; separate or edit the target component first"
                .to_string();
        return false;
    }
    let material = dff_topology_material(dff);
    let center = dff_insertion_center(dff);
    let first_vertex = dff.raw.vertices.len();
    let first_face = dff.raw.triangles.len();
    let local_positions: &[(V3, V2)] = match kind {
        DffPrimitiveKind::Plane => &[
            (
                V3 {
                    x: -1.0,
                    y: -1.0,
                    z: 0.0,
                },
                V2 { u: 0.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: -1.0,
                    z: 0.0,
                },
                V2 { u: 1.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: 0.0,
                },
                V2 { u: 1.0, v: 1.0 },
            ),
            (
                V3 {
                    x: -1.0,
                    y: 1.0,
                    z: 0.0,
                },
                V2 { u: 0.0, v: 1.0 },
            ),
        ],
        DffPrimitiveKind::Cube => &[
            (
                V3 {
                    x: -1.0,
                    y: -1.0,
                    z: -1.0,
                },
                V2 { u: 0.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: -1.0,
                    z: -1.0,
                },
                V2 { u: 1.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: -1.0,
                },
                V2 { u: 1.0, v: 1.0 },
            ),
            (
                V3 {
                    x: -1.0,
                    y: 1.0,
                    z: -1.0,
                },
                V2 { u: 0.0, v: 1.0 },
            ),
            (
                V3 {
                    x: -1.0,
                    y: -1.0,
                    z: 1.0,
                },
                V2 { u: 0.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: -1.0,
                    z: 1.0,
                },
                V2 { u: 1.0, v: 0.0 },
            ),
            (
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                },
                V2 { u: 1.0, v: 1.0 },
            ),
            (
                V3 {
                    x: -1.0,
                    y: 1.0,
                    z: 1.0,
                },
                V2 { u: 0.0, v: 1.0 },
            ),
        ],
    };
    for (position, uv) in local_positions {
        raw_append_vertex_at(
            &mut dff.raw,
            V3 {
                x: center.x + position.x,
                y: center.y + position.y,
                z: center.z + position.z,
            },
            *uv,
        );
    }
    let faces: &[[u32; 3]] = match kind {
        DffPrimitiveKind::Plane => &[[0, 3, 2], [0, 2, 1]],
        DffPrimitiveKind::Cube => &[
            [0, 1, 2],
            [0, 2, 3],
            [4, 6, 5],
            [4, 7, 6],
            [0, 5, 1],
            [0, 4, 5],
            [3, 6, 7],
            [3, 2, 6],
            [0, 7, 4],
            [0, 3, 7],
            [1, 6, 2],
            [1, 5, 6],
        ],
    };
    dff.raw.triangles.extend(faces.iter().map(|indices| Tri {
        a: first_vertex as u32 + indices[0],
        b: first_vertex as u32 + indices[1],
        c: first_vertex as u32 + indices[2],
        material,
    }));
    if kind == DffPrimitiveKind::Cube {
        let source = dff.raw.triangles[first_face..].to_vec();
        for (offset, triangle) in source.into_iter().enumerate() {
            let corners = [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
            .map(|index| raw_append_vertex_copy(&mut dff.raw, index) as u32);
            dff.raw.triangles[first_face + offset] = Tri {
                a: corners[0],
                b: corners[1],
                c: corners[2],
                material,
            };
        }
        compact_raw_vertices(&mut dff.raw);
    }
    sync_single_dff_component_ranges(&mut dff.raw);
    if kind == DffPrimitiveKind::Cube {
        recalc_raw_normals_topological(&mut dff.raw);
    } else {
        recalc_raw_normals(&mut dff.raw);
    }
    dff.select_mode = EditingSelectMode::Face;
    dff.selected_face = Some(first_face);
    dff.selected_faces = (first_face..dff.raw.triangles.len()).collect();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices = dff.raw.triangles[first_face..]
        .iter()
        .flat_map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .collect();
    dff.dirty = true;
    app.transform_mode = TransformMode::Move;
    app.status_message = format!(
        "Added DFF {} with {} face(s); move it with the transform gizmo",
        match kind {
            DffPrimitiveKind::Plane => "plane",
            DffPrimitiveKind::Cube => "cube",
        },
        faces.len()
    );
    refresh_editing_dff_preview(app);
    true
}

/// Split each selected face into three by inserting its centroid.
pub(crate) fn editing_subdivide_selected_dff_faces(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Subdivided faces",
        editing_subdivide_selected_dff_faces,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Subdivision is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return false;
    }
    let selected = dff_selected_face_set(dff);
    if selected.is_empty() {
        app.status_message = "Pick DFF face(s) to subdivide".to_string();
        return false;
    }
    let source = dff.raw.triangles.clone();
    let mut new_triangles = Vec::with_capacity(source.len() + selected.len() * 2);
    let mut new_faces = BTreeSet::new();
    let mut subdivided = 0usize;
    for (idx, tri) in source.into_iter().enumerate() {
        let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
        if !selected.contains(&idx) || indices.iter().any(|&i| i >= dff.raw.vertices.len()) {
            new_triangles.push(tri);
            continue;
        }
        let centroid = raw_append_vertex_average(&mut dff.raw, &indices) as u32;
        for (a, b) in [(tri.a, tri.b), (tri.b, tri.c), (tri.c, tri.a)] {
            new_faces.insert(new_triangles.len());
            new_triangles.push(Tri {
                a,
                b,
                c: centroid,
                material: tri.material,
            });
        }
        subdivided += 1;
    }
    if subdivided == 0 {
        app.status_message = "Selected DFF face(s) no longer exist".to_string();
        return false;
    }
    dff.raw.triangles = new_triangles;
    recalc_raw_normals(&mut dff.raw);
    dff.selected_face = None;
    dff.selected_faces = new_faces;
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!(
        "Subdivided {subdivided} DFF face(s) into {}",
        subdivided * 3
    );
    refresh_editing_dff_preview(app);
    true
}

/// Cut selected edges at their midpoints and retriangulate every attached
/// face. In face mode, the longest edge of each selected face is used, which
/// keeps the tool useful without requiring a mode switch first.
pub(crate) fn editing_knife_selected_dff_faces(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Knife cut faces",
        editing_knife_selected_dff_faces,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Knife is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return false;
    }
    let mut cut_edges = dff_selected_edge_set(dff);
    if cut_edges.is_empty() {
        for face in dff_selected_face_set(dff) {
            let Some(tri) = dff.raw.triangles.get(face) else {
                continue;
            };
            if [tri.a as usize, tri.b as usize, tri.c as usize]
                .iter()
                .any(|index| *index >= dff.raw.vertices.len())
            {
                continue;
            }
            let edges = dff_triangle_edge_vertices(tri);
            let longest = edges.into_iter().max_by(|(a0, b0), (a1, b1)| {
                let length = |a: usize, b: usize| {
                    let a = to_mq(dff.raw.vertices[a]);
                    let b = to_mq(dff.raw.vertices[b]);
                    (b - a).length_squared()
                };
                length(*a0, *b0).total_cmp(&length(*a1, *b1))
            });
            if let Some(edge) = longest {
                cut_edges.insert(edge);
            }
        }
    }
    if cut_edges.is_empty() {
        app.status_message = "Select DFF edge(s) or face(s) to cut".to_string();
        return false;
    }

    let source = dff.raw.triangles.clone();
    let mut midpoints = BTreeMap::<(usize, usize), usize>::new();
    let mut output = Vec::with_capacity(source.len() + cut_edges.len() * 2);
    let mut selected_faces = BTreeSet::new();
    let mut cut_face_count = 0usize;
    for tri in source {
        let corners = [tri.a as usize, tri.b as usize, tri.c as usize];
        if corners.iter().any(|index| *index >= dff.raw.vertices.len()) {
            output.push(tri);
            continue;
        }
        let mut polygon = Vec::with_capacity(6);
        let mut face_cut = false;
        for edge_index in 0..3 {
            let a = corners[edge_index];
            let b = corners[(edge_index + 1) % 3];
            polygon.push(a);
            let edge = editing_edge_key(a, b);
            if cut_edges.contains(&edge) {
                let midpoint = *midpoints
                    .entry(edge)
                    .or_insert_with(|| raw_append_vertex_lerp(&mut dff.raw, a, b, 0.5));
                polygon.push(midpoint);
                face_cut = true;
            }
        }
        if face_cut {
            let start = output.len();
            dff_triangulate_polygon(&mut output, &polygon, tri.material);
            selected_faces.extend(start..output.len());
            cut_face_count += 1;
        } else {
            output.push(tri);
        }
    }
    if cut_face_count == 0 {
        app.status_message = "Selected DFF edge(s) have no attached faces".to_string();
        return false;
    }
    dff.raw.triangles = output;
    sync_single_dff_component_ranges(&mut dff.raw);
    recalc_raw_normals(&mut dff.raw);
    for breakable in dff
        .raw
        .components
        .iter_mut()
        .filter_map(|component| component.breakable.as_mut())
    {
        breakable.stale = true;
    }
    dff.select_mode = EditingSelectMode::Face;
    dff.selected_face = selected_faces.iter().next().copied();
    dff.selected_faces = selected_faces;
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!(
        "Knife cut {cut_face_count} DFF face(s) across {} edge(s)",
        midpoints.len()
    );
    refresh_editing_dff_preview(app);
    true
}

/// Scale and/or rotate the UVs of the current selection around its UV centroid.
/// Scope falls back from selected vertices, to selected faces, to the selected
/// material.
pub(crate) fn editing_transform_selected_dff_uvs(
    app: &mut AppState,
    scale: f32,
    rotate_deg: f32,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let mut vertices = dff_selected_vertex_set(dff);
    if vertices.is_empty() {
        for idx in dff_selected_face_set(dff) {
            if let Some(indices) = raw_triangle_indices(&dff.raw, idx) {
                vertices.extend(indices);
            }
        }
    }
    if vertices.is_empty() {
        for tri in &dff.raw.triangles {
            if tri.material as usize == dff.selected_material {
                vertices.insert(tri.a as usize);
                vertices.insert(tri.b as usize);
                vertices.insert(tri.c as usize);
            }
        }
    }
    if vertices.is_empty() {
        app.status_message = "Select DFF vertices, faces, or a material first".to_string();
        return false;
    }
    ensure_raw_uvs(&mut dff.raw);
    let mut cu = 0.0f32;
    let mut cv = 0.0f32;
    let mut count = 0.0f32;
    for &idx in &vertices {
        if let Some(uv) = dff.raw.uvs.get(idx) {
            cu += uv.u;
            cv += uv.v;
            count += 1.0;
        }
    }
    if count <= 0.0 {
        app.status_message = "Selected DFF vertices have no UVs".to_string();
        return false;
    }
    cu /= count;
    cv /= count;
    let (sin, cos) = rotate_deg.to_radians().sin_cos();
    let mut changed = 0usize;
    for idx in vertices {
        if let Some(uv) = dff.raw.uvs.get_mut(idx) {
            let du = uv.u - cu;
            let dv = uv.v - cv;
            uv.u = cu + (du * cos - dv * sin) * scale;
            uv.v = cv + (du * sin + dv * cos) * scale;
            changed += 1;
        }
    }
    dff.dirty = true;
    app.status_message = if rotate_deg.abs() > f32::EPSILON {
        format!("Rotated {changed} DFF UV(s) by {rotate_deg:.0} deg")
    } else {
        format!("Scaled {changed} DFF UV(s) x{scale:.2}")
    };
    refresh_editing_dff_preview(app);
    true
}

/// Duplicate the selected faces with copied vertices so the copy can be moved
/// independently. The duplicates become the new selection.
pub(crate) fn editing_duplicate_selected_dff_faces(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Duplicated faces",
        editing_duplicate_selected_dff_faces,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message = "Face duplication is disabled for multi-geometry DFFs; separate the target geometry first".to_string();
        return false;
    }
    let selected = dff_selected_face_set(dff);
    if selected.is_empty() {
        app.status_message = "Pick DFF face(s) to duplicate".to_string();
        return false;
    }
    let tris = selected
        .iter()
        .filter_map(|&idx| dff.raw.triangles.get(idx).copied())
        .collect::<Vec<_>>();
    let mut remap = BTreeMap::<usize, usize>::new();
    let mut new_faces = BTreeSet::new();
    for tri in tris {
        let src = [tri.a as usize, tri.b as usize, tri.c as usize];
        if src.iter().any(|&idx| idx >= dff.raw.vertices.len()) {
            continue;
        }
        let mut dst = [0u32; 3];
        for (slot, source) in dst.iter_mut().zip(src) {
            let raw = &mut dff.raw;
            let new_idx = *remap
                .entry(source)
                .or_insert_with(|| raw_append_vertex_copy(raw, source));
            *slot = new_idx as u32;
        }
        new_faces.insert(dff.raw.triangles.len());
        dff.raw.triangles.push(Tri {
            a: dst[0],
            b: dst[1],
            c: dst[2],
            material: tri.material,
        });
    }
    if new_faces.is_empty() {
        app.status_message = "Selected DFF face(s) no longer exist".to_string();
        return false;
    }
    let duplicated = new_faces.len();
    dff.selected_face = None;
    dff.selected_faces = new_faces;
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices = remap.values().copied().collect();
    dff.dirty = true;
    app.status_message = format!("Duplicated {duplicated} DFF face(s)");
    refresh_editing_dff_preview(app);
    true
}

/// Duplicate the active DFF/COL mesh selection in place. The copied geometry
/// becomes the active selection so a following gizmo drag moves only the copy.
pub(crate) fn editing_duplicate_selected_mesh(app: &mut AppState) -> bool {
    match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if dff.select_mode == EditingSelectMode::Face => {
            return editing_duplicate_selected_dff_faces(app);
        }
        Some(EditingAsset::Col(col)) if col.selected_primitive.is_some() => {
            return editing_duplicate_selected_col_primitive(app);
        }
        _ => {}
    }

    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            if dff.raw.components.len() > 1 {
                app.status_message =
                    "Selection duplication is disabled for multi-geometry DFFs; separate the target geometry first"
                        .to_string();
                return false;
            }
            let selected_edges = if dff.select_mode == EditingSelectMode::Edge {
                dff_selected_edge_set(dff)
            } else {
                BTreeSet::new()
            };
            let selected_vertices = if selected_edges.is_empty() {
                dff_explicit_selected_vertex_set(dff)
            } else {
                selected_edges.iter().flat_map(|(a, b)| [*a, *b]).collect()
            };
            if selected_vertices.is_empty() {
                app.status_message =
                    "Select DFF face(s), edge(s), or vertex(es) to duplicate".to_string();
                return false;
            }
            let mut remap = BTreeMap::<usize, usize>::new();
            for old in selected_vertices {
                if old < dff.raw.vertices.len() {
                    let new = raw_append_vertex_copy(&mut dff.raw, old);
                    remap.insert(old, new);
                }
            }
            if remap.is_empty() {
                return false;
            }
            dff.selected_edges = selected_edges
                .into_iter()
                .filter_map(|(a, b)| Some(editing_edge_key(*remap.get(&a)?, *remap.get(&b)?)))
                .collect();
            dff.selected_vertices = remap.values().copied().collect();
            dff.selected_vertex = dff.selected_vertices.iter().next_back().copied();
            dff.selected_face = None;
            dff.selected_faces.clear();
            dff.dirty = true;
            let count = dff.selected_vertices.len();
            app.status_message = format!("Duplicated {count} DFF vertex(es)");
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) if col.select_mode == EditingSelectMode::Face => {
            let selected = col_selected_face_set(col);
            if selected.is_empty() {
                app.status_message = "Select COL face(s) to duplicate".to_string();
                return false;
            }
            if selected
                .iter()
                .any(|face| col_generated_primitive_for_face(col, *face).is_some())
            {
                app.status_message =
                    "Generated capsule and rotated-box faces cannot be duplicated; select the primitive instead"
                        .to_string();
                return false;
            }
            let source = selected
                .iter()
                .filter_map(|&index| col.mesh.faces.get(index).cloned())
                .collect::<Vec<_>>();
            let mut remap = BTreeMap::<usize, usize>::new();
            let mut new_faces = BTreeSet::new();
            for mut face in source {
                let old = [face.a as usize, face.b as usize, face.c as usize];
                if old.iter().any(|index| *index >= col.mesh.vertices.len()) {
                    continue;
                }
                let mut copied = [0usize; 3];
                for (slot, source) in copied.iter_mut().zip(old) {
                    let new = if let Some(&new) = remap.get(&source) {
                        new
                    } else {
                        if col.mesh.vertices.len() > u16::MAX as usize {
                            app.status_message =
                                "COL has too many vertices to duplicate".to_string();
                            return false;
                        }
                        let new = col.mesh.vertices.len();
                        col.mesh.vertices.push(col.mesh.vertices[source]);
                        remap.insert(source, new);
                        new
                    };
                    *slot = new;
                }
                face.a = copied[0] as u16;
                face.b = copied[1] as u16;
                face.c = copied[2] as u16;
                face.material_file_offset = 0;
                face.light_file_offset = 0;
                new_faces.insert(col.mesh.faces.len());
                col.mesh.faces.push(face);
            }
            if new_faces.is_empty() {
                app.status_message = "Selected COL face(s) no longer exist".to_string();
                return false;
            }
            refresh_editing_col_bounds(col);
            let count = new_faces.len();
            col.selected_face = new_faces.iter().next_back().copied().unwrap_or(usize::MAX);
            col.selected_faces = new_faces;
            col.selected_edges.clear();
            col.selected_vertex = 0;
            col.selected_vertices = remap.values().copied().collect();
            col.selected_primitive = None;
            col.dirty = true;
            app.status_message = format!("Duplicated {count} COL face(s)");
            true
        }
        Some(EditingAsset::Col(col)) => {
            let selected_edges = if col.select_mode == EditingSelectMode::Edge {
                col_selected_edge_set(col)
            } else {
                BTreeSet::new()
            };
            let selected_vertices = if selected_edges.is_empty() {
                col_explicit_selected_vertex_set(col)
            } else {
                selected_edges.iter().flat_map(|(a, b)| [*a, *b]).collect()
            };
            if selected_vertices.is_empty() {
                app.status_message =
                    "Select COL face(s), edge(s), or vertex(es) to duplicate".to_string();
                return false;
            }
            if col_vertices_touch_generated_primitive(col, selected_vertices.iter().copied()) {
                app.status_message =
                    "Generated capsule and rotated-box mesh cannot be duplicated; select the primitive instead"
                        .to_string();
                return false;
            }
            let mut remap = BTreeMap::<usize, usize>::new();
            for old in selected_vertices {
                if old >= col.mesh.vertices.len() {
                    continue;
                }
                if col.mesh.vertices.len() > u16::MAX as usize {
                    app.status_message = "COL has too many vertices to duplicate".to_string();
                    return false;
                }
                let new = col.mesh.vertices.len();
                col.mesh.vertices.push(col.mesh.vertices[old]);
                remap.insert(old, new);
            }
            if remap.is_empty() {
                return false;
            }
            refresh_editing_col_bounds(col);
            col.selected_edges = selected_edges
                .into_iter()
                .filter_map(|(a, b)| Some(editing_edge_key(*remap.get(&a)?, *remap.get(&b)?)))
                .collect();
            col.selected_vertices = remap.values().copied().collect();
            col.selected_face = usize::MAX;
            col.selected_faces.clear();
            col.selected_vertex = 0;
            col.selected_primitive = None;
            col.dirty = true;
            let count = col.selected_vertices.len();
            app.status_message = format!("Duplicated {count} COL vertex(es)");
            true
        }
        _ => false,
    }
}

pub(super) const DFF_GEOMETRY_PLACEMENT_BATCH: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DffGeometryOperationKind {
    Separate,
    SplitMaterialLimits,
    Pivot,
}

#[derive(Clone, Copy)]
pub(super) enum FractureGenerationMode {
    Automatic,
    ManualZone,
}

pub(super) struct FractureGenerationResult {
    pub(super) asset_name: String,
    pub(super) component_index: usize,
    pub(super) breakable: BreakableGeometry,
    pub(super) mode: FractureGenerationMode,
    pub(super) selected_faces: usize,
}

pub(crate) struct FractureGenerationJob {
    pub(super) rx: mpsc::Receiver<Result<FractureGenerationResult, String>>,
    pub(super) before: EditingHistorySnapshot,
    pub(super) started_at: Instant,
}

pub(super) fn fracture_component_for_faces(
    raw: &RawMesh,
    selected_faces: &BTreeSet<usize>,
) -> Result<usize, String> {
    if raw.components.is_empty() {
        return if raw.triangles.is_empty() {
            Err("the DFF has no geometry".to_string())
        } else {
            Ok(0)
        };
    }
    let mut owners = selected_faces
        .iter()
        .filter_map(|face| {
            raw.components.iter().position(|component| {
                *face >= component.tri_start.min(raw.triangles.len())
                    && *face < component.tri_end.min(raw.triangles.len())
            })
        })
        .collect::<BTreeSet<_>>();
    if owners.len() > 1 {
        return Err("select faces from only one DFF geometry".to_string());
    }
    if let Some(owner) = owners.pop_first() {
        return Ok(owner);
    }
    Ok(0)
}

pub(super) fn fracture_component_for_dff(dff: &EditingDffState) -> Result<usize, String> {
    fracture_component_for_faces(&dff.raw, &dff_selected_face_set(dff))
}

pub(super) fn start_fracture_generation(app: &mut AppState, mode: FractureGenerationMode) -> bool {
    if app.fracture_generation_job.is_some()
        || app.dff_geometry_job.is_some()
        || other_dff_asset_writer_active(app)
    {
        app.status_message =
            "Wait for the current background asset operation to finish".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let frame = dff_name_stem(&dff.name);
    if !raw_mesh_is_safe_for_normalized_rewrite(&dff.raw, frame) {
        app.status_message =
            "Fracture authoring currently requires a single static DFF geometry; this asset has a frame/component hierarchy"
                .to_string();
        return false;
    }
    let selected_faces = dff_selected_face_set(dff);
    if matches!(mode, FractureGenerationMode::ManualZone) && selected_faces.is_empty() {
        app.status_message =
            "Select one or more faces, then create a manual fracture zone".to_string();
        return false;
    }
    let component_index = match fracture_component_for_faces(&dff.raw, &selected_faces) {
        Ok(component) => component,
        Err(err) => {
            app.status_message = err;
            return false;
        }
    };
    let raw = dff.raw.clone();
    let asset_name = dff.name.clone();
    let before = editing_history_snapshot(app);
    let face_count = selected_faces.len();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(move || {
            let breakable = match mode {
                FractureGenerationMode::Automatic => {
                    generate_breakable_geometry(&raw, component_index)?
                }
                FractureGenerationMode::ManualZone => {
                    assign_faces_to_new_fracture_zone(&raw, component_index, &selected_faces)?
                }
            };
            Ok(FractureGenerationResult {
                asset_name,
                component_index,
                breakable,
                mode,
                selected_faces: face_count,
            })
        })
        .unwrap_or_else(|_| Err("fracture generation worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.fracture_generation_job = Some(FractureGenerationJob {
        rx,
        before,
        started_at: Instant::now(),
    });
    app.status_message = match mode {
        FractureGenerationMode::Automatic => {
            "Generating connected fracture zones in the background...".to_string()
        }
        FractureGenerationMode::ManualZone => {
            format!("Creating a manual fracture zone from {face_count} selected face(s)...")
        }
    };
    true
}

pub(crate) fn request_automatic_fracture_generation(app: &mut AppState) -> bool {
    start_fracture_generation(app, FractureGenerationMode::Automatic)
}

pub(crate) fn request_manual_fracture_zone(app: &mut AppState) -> bool {
    start_fracture_generation(app, FractureGenerationMode::ManualZone)
}

pub(crate) fn editing_dff_fracture_preview_physics(
    app: &AppState,
    dff_name: &str,
) -> (Vec3, f32, Option<u16>) {
    let selected_definition = app
        .placements
        .get(app.selected)
        .and_then(|placement| app.definitions.get(&placement.id))
        .filter(|definition| definition_uses_dff(definition, dff_name));
    let definition = selected_definition.or_else(|| {
        app.definitions
            .values()
            .find(|definition| definition_uses_dff(definition, dff_name))
    });
    let root = definition.and_then(|definition| physics_root_value_from_attrs(&definition.attrs));
    let properties = root.and_then(|root| {
        app.physics_root_properties
            .get(&root)
            .or_else(|| physics_root_spec(root).map(|spec| &spec.fallback))
    });
    if let Some(properties) = properties.filter(|properties| properties.is_breakable()) {
        return (
            to_mq(properties.break_velocity),
            properties.break_velocity_randomness.max(0.0),
            root,
        );
    }

    // This matches the common SA lamp, gate, and road-barrier entries. Wood
    // fences differ only by a tiny 0.01 velocity on each axis.
    (vec3(0.0, 0.0, 0.1), 0.07, None)
}

pub(crate) fn toggle_editing_dff_fracture_preview(app: &mut AppState) -> bool {
    let now = get_time();
    let dff_name = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff.name.clone(),
        _ => return false,
    };
    let (_, _, physics_root) = editing_dff_fracture_preview_physics(app, &dff_name);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };

    if let Some(started_at) = dff.fracture_preview_started_at {
        if now - started_at >= FRACTURE_PREVIEW_DURATION_SECONDS {
            dff.fracture_preview_started_at = Some(now);
            app.status_message = "Replaying the breakable-prop preview".to_string();
        } else {
            dff.fracture_preview_started_at = None;
            app.status_message = "Reset the breakable-prop preview".to_string();
        }
        return true;
    }

    let mut zone_count = 0usize;
    for breakable in dff
        .raw
        .components
        .iter()
        .filter_map(|component| component.breakable.as_ref())
    {
        if breakable.stale {
            app.status_message =
                "Fracture data is stale. Regenerate or clear it before simulating.".to_string();
            return false;
        }
        let errors = validate_breakable_geometry(breakable);
        if !errors.is_empty() {
            app.status_message = format!("Cannot simulate invalid fracture data: {}", errors[0]);
            return false;
        }
        zone_count += breakable.groups.len();
    }
    if zone_count == 0 {
        app.status_message =
            "Generate fracture zones before simulating the prop breaking apart".to_string();
        return false;
    }

    dff.fracture_preview_started_at = Some(now);
    let source = physics_root
        .map(|root| format!(" using {}", physics_root_label(Some(root))))
        .unwrap_or_else(|| " using SA's common break velocity".to_string());
    app.status_message = format!(
        "Simulating {zone_count} falling fracture zone(s){source}. Use Reset Preview to restore the intact prop."
    );
    true
}

pub(crate) fn update_fracture_generation_job(app: &mut AppState) {
    let Some(job) = app.fracture_generation_job.take() else {
        return;
    };
    match job.rx.try_recv() {
        Ok(Ok(result)) => {
            let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
                app.status_message =
                    "Fracture generation finished, but the DFF editor was closed".to_string();
                return;
            };
            if asset_key(&dff.name, ".dff") != asset_key(&result.asset_name, ".dff") {
                app.status_message =
                    "Fracture generation finished for a DFF that is no longer open".to_string();
                return;
            }
            let Some(component) = dff.raw.components.get_mut(result.component_index) else {
                app.status_message =
                    "Fracture generation finished after the target geometry changed".to_string();
                return;
            };
            let zone_count = result.breakable.groups.len();
            component.breakable = Some(result.breakable);
            dff.selected_breakable_group = zone_count.saturating_sub(1);
            dff.dirty = true;
            commit_editing_history(
                app,
                match result.mode {
                    FractureGenerationMode::Automatic => "Generate Fracture Zones",
                    FractureGenerationMode::ManualZone => "Create Manual Fracture Zone",
                },
                job.before,
            );
            let elapsed = job.started_at.elapsed().as_secs_f32();
            app.status_message = match result.mode {
                FractureGenerationMode::Automatic => format!(
                    "Generated {zone_count} fracture zone(s) in {elapsed:.2}s. Stage DFF, then Save to apply."
                ),
                FractureGenerationMode::ManualZone => format!(
                    "Defined a manual fracture zone from {} face(s); {zone_count} total zone(s) in {elapsed:.2}s.",
                    result.selected_faces
                ),
            };
        }
        Ok(Err(err)) => {
            app.status_message = format!("Fracture generation failed: {err}");
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.fracture_generation_job = Some(job);
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "Fracture generation worker disconnected".to_string();
        }
    }
}

pub(crate) fn clear_editing_dff_fractures(app: &mut AppState) -> bool {
    let component_index = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => match fracture_component_for_dff(dff) {
            Ok(index) => index,
            Err(err) => {
                app.status_message = err;
                return false;
            }
        },
        _ => return false,
    };
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(component) = dff.raw.components.get_mut(component_index) else {
        return false;
    };
    if component.breakable.take().is_none() {
        app.status_message = "This geometry has no fracture zones".to_string();
        return false;
    }
    dff.selected_breakable_group = 0;
    dff.dirty = true;
    commit_editing_history(app, "Clear Fracture Zones", before);
    app.status_message = "Cleared fracture zones from this geometry".to_string();
    true
}

pub(crate) fn toggle_editing_dff_fracture_origin(app: &mut AppState) -> bool {
    let component_index = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => match fracture_component_for_dff(dff) {
            Ok(index) => index,
            Err(err) => {
                app.status_message = err;
                return false;
            }
        },
        _ => return false,
    };
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(breakable) = dff
        .raw
        .components
        .get_mut(component_index)
        .and_then(|component| component.breakable.as_mut())
    else {
        app.status_message = "Generate fracture zones before changing their origin".to_string();
        return false;
    };
    breakable.origin = match breakable.origin {
        BreakableOrigin::Object => BreakableOrigin::Collision,
        BreakableOrigin::Collision => BreakableOrigin::Object,
    };
    let label = match breakable.origin {
        BreakableOrigin::Object => "Object",
        BreakableOrigin::Collision => "Collision",
    };
    dff.dirty = true;
    commit_editing_history(app, "Change Fracture Origin", before);
    app.status_message = format!("Fracture origin: {label}");
    true
}

pub(crate) fn select_editing_dff_fracture_zone(app: &mut AppState, group: usize) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let component_index = match fracture_component_for_dff(dff) {
        Ok(index) => index,
        Err(err) => {
            app.status_message = err;
            return false;
        }
    };
    let Some(breakable) = dff
        .raw
        .components
        .get(component_index)
        .and_then(|component| component.breakable.as_ref())
    else {
        return false;
    };
    if group >= breakable.groups.len() {
        return false;
    }
    let faces = breakable
        .triangles
        .iter()
        .filter(|triangle| triangle.group as usize == group)
        .filter_map(|triangle| triangle.source_face)
        .collect::<BTreeSet<_>>();
    dff.selected_breakable_group = group;
    if faces.is_empty() {
        app.status_message =
            "This imported zone does not map to intact faces; regenerate to edit it".to_string();
        return true;
    }
    dff.select_mode = EditingSelectMode::Face;
    dff.selected_faces = faces;
    dff.selected_face = dff.selected_faces.iter().next_back().copied();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    app.status_message = format!(
        "Selected fracture zone {} ({} intact face(s))",
        group + 1,
        dff.selected_faces.len()
    );
    true
}

pub(super) enum DffGeometryPlacementChange {
    Add {
        placement: Placement,
        state: ElementState,
    },
    Transform {
        index: usize,
        position: V3,
        rotation: V3,
    },
}

pub(super) struct DffPivotColAsset {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
}

pub(super) struct DffGeometryResult {
    pub(super) kind: DffGeometryOperationKind,
    pub(super) source_name: String,
    pub(super) source_raw: RawMesh,
    pub(super) source_bytes: Vec<u8>,
    pub(super) new_assets: Vec<(String, RawMesh, Vec<u8>)>,
    pub(super) definitions: Vec<(String, Definition)>,
    pub(super) placement_changes: Vec<DffGeometryPlacementChange>,
    pub(super) face_count: usize,
    pub(super) pivot: Option<V3>,
    pub(super) pivot_rotation: Option<V3>,
    pub(super) pivot_cols: Vec<DffPivotColAsset>,
}

pub(crate) struct DffGeometryJob {
    pub(super) rx: mpsc::Receiver<Result<DffGeometryResult, String>>,
    pub(super) result: Option<DffGeometryResult>,
    pub(super) base_applied: bool,
    pub(super) placement_index: usize,
    pub(super) refresh_index: usize,
    pub(super) scene_rebuilt: bool,
    pub(super) started_at: Instant,
}

pub(super) struct DffMaterialLimitRepairResult {
    pub(super) scanned: usize,
    pub(super) unsafe_count: usize,
    pub(super) repaired: usize,
    pub(super) assets: Vec<(String, Vec<u8>)>,
    pub(super) definitions: Vec<(String, Definition)>,
    pub(super) placements: Vec<(Placement, ElementState)>,
    pub(super) errors: Vec<String>,
}

pub(crate) struct DffMaterialLimitRepairJob {
    pub(super) rx: mpsc::Receiver<DffMaterialLimitRepairResult>,
    pub(super) result: Option<DffMaterialLimitRepairResult>,
    pub(super) definitions_applied: bool,
    pub(super) asset_index: usize,
    pub(super) placement_index: usize,
    pub(super) scene_rebuilt: bool,
    pub(super) started_at: Instant,
}

pub(super) struct DffMaterialLimitRepairTarget {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
    pub(super) options: DffWriteOptions,
}

pub(super) struct OversizedChunkTarget {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
    pub(super) options: DffWriteOptions,
}

pub(super) fn oversized_chunk_size(dialog: &OversizedChunkDialog) -> Result<f32, String> {
    match dialog.chunk_size.trim().parse::<f32>() {
        Ok(value) if value.is_finite() && (16.0..=10_000.0).contains(&value) => Ok(value),
        _ => Err("Chunk size must be a number from 16 to 10,000".to_string()),
    }
}

pub(super) fn default_oversized_chunk_size() -> String {
    format!("{DEFAULT_SLICER_CHUNK_SIZE:.0}")
}

pub(crate) fn refresh_oversized_chunk_candidates(app: &mut AppState) -> bool {
    let Some(dialog) = app.oversized_chunk_dialog.as_ref() else {
        return false;
    };
    let size = match oversized_chunk_size(dialog) {
        Ok(size) => size,
        Err(error) => {
            if let Some(dialog) = app.oversized_chunk_dialog.as_mut() {
                dialog.error = Some(error);
            }
            return false;
        }
    };
    let lod_target_ids = app
        .placements
        .iter()
        .filter_map(|placement| placement.attrs.get("lodParent"))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("self"))
        .map(str::to_ascii_lowercase)
        .collect::<HashSet<_>>();
    let mut grouped = BTreeMap::<String, OversizedChunkCandidate>::new();
    for (index, placement) in app.placements.iter().enumerate() {
        if app
            .element_states
            .get(index)
            .is_some_and(|state| state.deleted)
        {
            continue;
        }
        let dff_name = placement_dff_key(placement, &app.definitions);
        let Some(mesh) = app
            .meshes
            .get(&placement_mesh_key(placement, &app.definitions))
        else {
            continue;
        };
        let extents = V3 {
            x: mesh.bounds.max.x - mesh.bounds.min.x,
            y: mesh.bounds.max.y - mesh.bounds.min.y,
            z: mesh.bounds.max.z - mesh.bounds.min.z,
        };
        if extents.x <= size && extents.y <= size && extents.z <= size {
            continue;
        }
        let mut reason = None;
        if app.readonly_definition_ids.contains(&placement.id) {
            reason = Some("read-only definition".to_string());
        } else if placement.attrs.contains_key("lodParent")
            || lod_target_ids.contains(&placement.id.to_ascii_lowercase())
        {
            reason = Some("LOD-coupled element".to_string());
        } else if mesh.components.len() > 1 {
            reason = Some("multi-geometry DFF".to_string());
        } else if !mesh.effects_2dfx.is_empty() || !mesh.uv_animations.is_empty() {
            reason = Some("contains 2DFX or UV animation".to_string());
        }
        grouped
            .entry(dff_name.clone())
            .and_modify(|candidate| {
                candidate.placement_count += 1;
                candidate.extents.x = candidate.extents.x.max(extents.x);
                candidate.extents.y = candidate.extents.y.max(extents.y);
                candidate.extents.z = candidate.extents.z.max(extents.z);
                if candidate.blocked_reason.is_none() {
                    candidate.blocked_reason = reason.clone();
                }
                candidate.selected &= candidate.blocked_reason.is_none();
            })
            .or_insert_with(|| OversizedChunkCandidate {
                dff_name,
                extents,
                placement_count: 1,
                selected: reason.is_none(),
                blocked_reason: reason,
            });
    }
    if let Some(dialog) = app.oversized_chunk_dialog.as_mut() {
        dialog.candidates = grouped.into_values().collect();
        dialog.scroll = 0.0;
        dialog.error = None;
    }
    true
}

pub(crate) fn open_oversized_chunk_dialog(app: &mut AppState) {
    if app.oversized_chunk_job.is_some() {
        app.status_message = "Oversized-element chunking is already running".to_string();
        return;
    }
    let chunk_size = default_oversized_chunk_size();
    app.oversized_chunk_dialog = Some(OversizedChunkDialog {
        chunk_size_cursor: chunk_size.len(),
        chunk_size_selection_anchor: Some(0),
        chunk_size,
        candidates: Vec::new(),
        scroll: 0.0,
        error: None,
    });
    refresh_oversized_chunk_candidates(app);
    app.status_message = "Review oversized elements before spatial chunking".to_string();
}

pub(super) fn unique_spatial_chunk_stem(
    source_stem: &str,
    part: usize,
    reserved: &mut HashSet<String>,
) -> String {
    let max_stem_len = IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES - ".dff".len();
    for attempt in 1usize.. {
        let suffix = if attempt == 1 {
            format!("_c{part}")
        } else {
            format!("_c{part}_{attempt}")
        };
        let keep = max_stem_len.saturating_sub(suffix.len());
        let prefix = source_stem.chars().take(keep).collect::<String>();
        let stem = format!("{prefix}{suffix}");
        if reserved.insert(asset_key(&stem, ".dff")) {
            return stem;
        }
    }
    unreachable!()
}

pub(crate) fn start_oversized_chunking(app: &mut AppState) -> bool {
    let Some(dialog) = app.oversized_chunk_dialog.as_ref() else {
        return false;
    };
    let size = match oversized_chunk_size(dialog) {
        Ok(size) => size,
        Err(error) => {
            if let Some(dialog) = app.oversized_chunk_dialog.as_mut() {
                dialog.error = Some(error);
            }
            return false;
        }
    };
    let selected = dialog
        .candidates
        .iter()
        .filter(|candidate| candidate.selected && candidate.blocked_reason.is_none())
        .map(|candidate| candidate.dff_name.clone())
        .collect::<BTreeSet<_>>();
    if selected.is_empty() {
        if let Some(dialog) = app.oversized_chunk_dialog.as_mut() {
            dialog.error = Some("Select at least one supported oversized element".to_string());
        }
        return false;
    }
    if let Some(conflict) = validation_operation_conflict(app) {
        app.status_message = format!("Wait for the background {conflict} to finish first.");
        return false;
    }
    let entries = collect_resource_dff_entries(&app.root);
    let mut targets = Vec::new();
    let mut target_errors = Vec::new();
    for name in &selected {
        let bytes = app
            .editing
            .modified_entries
            .get(name)
            .cloned()
            .or_else(|| {
                app.pending_replacement_assets
                    .get(name)
                    .map(|(_, bytes)| bytes.clone())
            })
            .or_else(|| entries.get(name).map(read_img_entry));
        if let Some(bytes) = bytes {
            targets.push(OversizedChunkTarget {
                name: name.clone(),
                bytes,
                options: dff_write_options_for_asset(app, name),
            });
        } else {
            target_errors.push(format!("{name}: selected DFF asset could not be read"));
        }
    }
    if targets.is_empty() {
        if let Some(dialog) = app.oversized_chunk_dialog.as_mut() {
            dialog.error = Some("Selected DFF assets could not be read".to_string());
        }
        return false;
    }
    let scanned = dialog.candidates.len();
    let requested = selected.len();
    let placements = app.placements.clone();
    let element_states = app.element_states.clone();
    let definitions = app.definitions.clone();
    let mut reserved_assets = entries.keys().cloned().collect::<HashSet<_>>();
    reserved_assets.extend(app.pending_replacement_assets.keys().cloned());
    reserved_assets.extend(app.editing.modified_entries.keys().cloned());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut result = OversizedChunkResult {
            scanned,
            requested,
            chunked: 0,
            assets: Vec::new(),
            definitions: Vec::new(),
            added_placements: Vec::new(),
            errors: target_errors,
        };
        let mut reserved_ids = definitions.keys().cloned().collect::<HashSet<_>>();
        reserved_ids.extend(placements.iter().map(|placement| placement.id.clone()));
        for target in targets {
            // A single source DFF is an atomic unit: if any sibling fails to
            // serialize, discard everything prepared for that source.
            let asset_start = result.assets.len();
            let definition_start = result.definitions.len();
            let added_start = result.added_placements.len();
            let reserved_assets_before = reserved_assets.clone();
            let reserved_ids_before = reserved_ids.clone();
            let operation = (|| -> Result<(), String> {
                let source_key = asset_key(&target.name, ".dff");
                let source_stem = dff_name_stem(&target.name).to_string();
                let source = parse_dff_mesh(&target.bytes);
                let chunks = crate::blender_native::split_raw_mesh_spatial(
                    &source,
                    V3 {
                        x: size,
                        y: size,
                        z: size,
                    },
                )?;
                if chunks.len() <= 1 {
                    return Err("model no longer exceeds the selected chunk size".to_string());
                }
                let referenced = placements
                    .iter()
                    .enumerate()
                    .filter(|(_, placement)| {
                        placement_dff_key(placement, &definitions) == source_key
                    })
                    .collect::<Vec<_>>();
                if referenced.is_empty() {
                    return Err("no live placement references this DFF".to_string());
                }
                // Keep the source chunk in the original model coordinate
                // frame. Moving its placement would also move the original
                // COL, while sibling chunks are deliberately render-only.
                let mut source_raw = chunks[0].raw.clone();
                for vertex in &mut source_raw.vertices {
                    vertex.x += chunks[0].center.x;
                    vertex.y += chunks[0].center.y;
                    vertex.z += chunks[0].center.z;
                }
                let source_bytes =
                    write_normalized_dff_with_options(&source_raw, &source_stem, target.options)?;
                result.assets.push((target.name.clone(), source_bytes));
                for (chunk_index, chunk) in chunks.iter().enumerate().skip(1) {
                    let stem = unique_spatial_chunk_stem(
                        &source_stem,
                        chunk_index + 1,
                        &mut reserved_assets,
                    );
                    let name = format!("{stem}.dff");
                    let bytes =
                        write_normalized_dff_with_options(&chunk.raw, &stem, target.options)?;
                    result.assets.push((name, bytes));
                    let mut definition_ids = HashMap::<String, String>::new();
                    for (placement_index, placement) in &referenced {
                        let id = if let Some(id) = definition_ids.get(&placement.id) {
                            id.clone()
                        } else {
                            let id = unique_separated_definition_id(
                                &mut reserved_ids,
                                &stem,
                                &placement.id,
                                definition_ids.is_empty(),
                            );
                            let mut definition = definitions
                                .get(&placement.id)
                                .cloned()
                                .unwrap_or_else(|| Definition {
                                    id: placement.id.clone(),
                                    zone: placement.zone.clone(),
                                    attrs: BTreeMap::new(),
                                });
                            definition.id = id.clone();
                            definition.attrs.insert("id".to_string(), id.clone());
                            definition.attrs.insert("dff".to_string(), stem.clone());
                            definition.attrs.remove("col");
                            result.definitions.push((id.clone(), definition));
                            definition_ids.insert(placement.id.clone(), id.clone());
                            id
                        };
                        let offset =
                            crate::blender_native::rotate_placement(chunk.center, placement.rot);
                        let mut clone = (*placement).clone();
                        clone.id = id;
                        clone.dff = stem.clone();
                        clone.pos = V3 {
                            x: placement.pos.x + offset.x,
                            y: placement.pos.y + offset.y,
                            z: placement.pos.z + offset.z,
                        };
                        clone.attrs.remove("lodParent");
                        sync_placement_attrs(&mut clone);
                        result.added_placements.push((
                            clone,
                            element_states
                                .get(*placement_index)
                                .copied()
                                .unwrap_or_default(),
                        ));
                    }
                }
                result.chunked += 1;
                Ok(())
            })();
            if let Err(error) = operation {
                result.assets.truncate(asset_start);
                result.definitions.truncate(definition_start);
                result.added_placements.truncate(added_start);
                reserved_assets = reserved_assets_before;
                reserved_ids = reserved_ids_before;
                result.errors.push(format!("{}: {error}", target.name));
            }
        }
        let _ = tx.send(result);
    });
    app.oversized_chunk_dialog = None;
    app.oversized_chunk_job = Some(OversizedChunkJob {
        rx,
        result: None,
        definitions_applied: false,
        added_placement_index: 0,
        asset_index: 0,
        scene_rebuilt: false,
        started_at: Instant::now(),
    });
    app.status_message = format!("Chunking {requested} oversized DFF(s) at {size:.0} units...");
    true
}

pub(super) fn selected_dff_geometry_vertices(dff: &EditingDffState) -> BTreeSet<usize> {
    let mut selected = dff_selected_vertex_set(dff);
    for face in dff_selected_face_set(dff) {
        if let Some(tri) = dff.raw.triangles.get(face) {
            selected.extend([tri.a as usize, tri.b as usize, tri.c as usize]);
        }
    }
    for (a, b) in dff_selected_edge_set(dff) {
        selected.extend([a, b]);
    }
    selected
}

pub(super) fn selected_dff_geometry_pivot(dff: &EditingDffState) -> Option<V3> {
    let selected = selected_dff_geometry_vertices(dff);
    let mut sum = Vec3::ZERO;
    let mut count = 0.0f32;
    for index in selected {
        if let Some(vertex) = dff.raw.vertices.get(index) {
            sum += to_mq(*vertex);
            count += 1.0;
        }
    }
    (count > 0.0).then(|| from_mq(sum / count))
}

pub(super) fn dff_bounds_pivot(dff: &EditingDffState) -> Option<V3> {
    (!dff.raw.vertices.is_empty()).then(|| {
        let bounds = bounds_from_vertices(&dff.raw.vertices);
        from_mq((bounds.min + bounds.max) * 0.5)
    })
}

pub(super) fn dff_name_stem(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(name)
}

pub(super) fn validate_separated_dff_name(name: &str) -> Result<(String, String), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Enter a name for the separated object".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Object name cannot contain a path".to_string());
    }
    let stem = dff_name_stem(trimmed).trim();
    if stem.is_empty()
        || !stem
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err("Use only letters, numbers, underscores, and hyphens".to_string());
    }
    let asset_name = format!("{stem}.dff");
    if asset_name.as_bytes().len() > IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES {
        return Err(
            "DFF name must leave room for a terminator in the 24-byte IMG directory field"
                .to_string(),
        );
    }
    Ok((asset_name, stem.to_string()))
}

pub(super) fn unique_separated_definition_id(
    reserved: &mut HashSet<String>,
    requested: &str,
    source_id: &str,
    first: bool,
) -> String {
    let base = if first {
        requested.to_string()
    } else {
        format!("{requested}_{source_id}")
    };
    if reserved.insert(base.clone()) {
        return base;
    }
    for suffix in 2usize.. {
        let candidate = format!("{base}_{suffix}");
        if reserved.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!()
}

pub(crate) fn dff_pivot_rotation_matrix(rotation: V3) -> Mat4 {
    Mat4::from_rotation_z(rotation.z.to_radians())
        * Mat4::from_rotation_y(rotation.y.to_radians())
        * Mat4::from_rotation_x(rotation.x.to_radians())
}

pub(super) fn roadsign_matrix_rotation_degrees(matrix: Mat4) -> V3 {
    // Decompose the road-sign Rz * Rx * Ry convention.
    let x = matrix.y_axis.z.clamp(-1.0, 1.0).asin();
    let cx = x.cos();
    let (y, z) = if cx.abs() > 0.00001 {
        (
            (-matrix.x_axis.z).atan2(matrix.z_axis.z),
            (-matrix.y_axis.x).atan2(matrix.y_axis.y),
        )
    } else {
        (0.0, matrix.x_axis.y.atan2(matrix.x_axis.x))
    };
    V3 {
        x: x.to_degrees(),
        y: y.to_degrees(),
        z: z.to_degrees(),
    }
}

pub(super) fn transform_raw_mesh_pivot(raw: &mut RawMesh, pivot: DffFreeformPivot) {
    let inverse_rotation = dff_pivot_rotation_matrix(pivot.rotation).inverse();
    let transform_point = |value: V3| {
        from_mq(inverse_rotation.transform_vector3(to_mq(value) - to_mq(pivot.position)))
    };
    let transform_direction = |value: V3| {
        let transformed = inverse_rotation.transform_vector3(to_mq(value));
        if transformed.length_squared() > 0.000001 {
            from_mq(transformed.normalize())
        } else {
            value
        }
    };
    for vertex in &mut raw.vertices {
        *vertex = transform_point(*vertex);
    }
    for normal in &mut raw.normals {
        *normal = transform_direction(*normal);
    }
    for effect in &mut raw.effects_2dfx {
        effect.position = transform_point(effect.position);
        if let Some(rotation) = dff_2dfx_effect_rotation(effect) {
            let transformed = inverse_rotation * dff_2dfx_rotation_matrix(rotation);
            set_dff_2dfx_effect_rotation(effect, roadsign_matrix_rotation_degrees(transformed));
        }
    }
    // Do not transform RenderWare frames here. GTA creates the model entity
    // from the clump/atomic frame hierarchy, and moving those frames along with
    // the geometry cancels the authored pivot once the game instantiates the
    // model. Baking the inverse transform into geometry while retaining the
    // source frames makes the entity origin the actual new in-game pivot.
    for breakable in raw
        .components
        .iter_mut()
        .filter_map(|component| component.breakable.as_mut())
    {
        for vertex in &mut breakable.vertices {
            vertex.position = transform_point(vertex.position);
        }
    }
}

pub(super) fn transform_collision_mesh_pivot(
    mesh: &mut CollisionMesh,
    pivot: DffFreeformPivot,
) -> Result<(), String> {
    let inverse_rotation = dff_pivot_rotation_matrix(pivot.rotation).inverse();
    let transform_point = |value: V3| {
        from_mq(inverse_rotation.transform_vector3(to_mq(value) - to_mq(pivot.position)))
    };
    let original_bounds = mesh.bounds;
    let rotating =
        pivot.rotation.x.abs() + pivot.rotation.y.abs() + pivot.rotation.z.abs() > 0.000001;

    if rotating && !mesh.boxes.is_empty() {
        // Native COL boxes are axis-aligned. Preserve an arbitrarily rotated
        // pivot exactly by materializing each box as its equivalent triangle
        // cuboid before transforming the shared vertex stream.
        let boxes = std::mem::take(&mut mesh.boxes);
        for col_box in boxes {
            let center = from_mq((to_mq(col_box.min) + to_mq(col_box.max)) * 0.5);
            let half_extents = from_mq((to_mq(col_box.max) - to_mq(col_box.min)).abs() * 0.5);
            append_cuboid_artifacts(mesh, center, half_extents, V3::default(), col_box.surface)?;
        }
    }

    for vertex in &mut mesh.vertices {
        *vertex = transform_point(*vertex);
    }
    for vertex in &mut mesh.shadow_vertices {
        *vertex = transform_point(*vertex);
    }
    for sphere in &mut mesh.spheres {
        sphere.center = transform_point(sphere.center);
    }
    for col_box in &mut mesh.boxes {
        col_box.min = transform_point(col_box.min);
        col_box.max = transform_point(col_box.max);
        let min = V3 {
            x: col_box.min.x.min(col_box.max.x),
            y: col_box.min.y.min(col_box.max.y),
            z: col_box.min.z.min(col_box.max.z),
        };
        let max = V3 {
            x: col_box.min.x.max(col_box.max.x),
            y: col_box.min.y.max(col_box.max.y),
            z: col_box.min.z.max(col_box.max.z),
        };
        col_box.min = min;
        col_box.max = max;
    }

    let has_geometry =
        !mesh.vertices.is_empty() || !mesh.spheres.is_empty() || !mesh.boxes.is_empty();
    mesh.bounds = if has_geometry {
        collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes)
    } else {
        let corners = [
            V3 {
                x: original_bounds.min.x,
                y: original_bounds.min.y,
                z: original_bounds.min.z,
            },
            V3 {
                x: original_bounds.max.x,
                y: original_bounds.min.y,
                z: original_bounds.min.z,
            },
            V3 {
                x: original_bounds.min.x,
                y: original_bounds.max.y,
                z: original_bounds.min.z,
            },
            V3 {
                x: original_bounds.max.x,
                y: original_bounds.max.y,
                z: original_bounds.min.z,
            },
            V3 {
                x: original_bounds.min.x,
                y: original_bounds.min.y,
                z: original_bounds.max.z,
            },
            V3 {
                x: original_bounds.max.x,
                y: original_bounds.min.y,
                z: original_bounds.max.z,
            },
            V3 {
                x: original_bounds.min.x,
                y: original_bounds.max.y,
                z: original_bounds.max.z,
            },
            V3 {
                x: original_bounds.max.x,
                y: original_bounds.max.y,
                z: original_bounds.max.z,
            },
        ]
        .map(transform_point);
        bounds_from_vertices(&corners)
    };
    Ok(())
}
