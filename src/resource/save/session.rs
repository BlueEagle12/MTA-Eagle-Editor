use super::*;

pub(super) const ACTIVITY_LOG_LIMIT: usize = 4_000;

pub(crate) fn append_activity_entry(app: &mut AppState, message: impl Into<String>) {
    let elapsed = app.activity_started_at.elapsed();
    let minutes = elapsed.as_secs() / 60;
    let seconds = elapsed.as_secs() % 60;
    let tenths = elapsed.subsec_millis() / 100;
    app.activity_log.push(format!(
        "[{minutes:02}:{seconds:02}.{tenths}] {}",
        message.into()
    ));
    if app.activity_log.len() > ACTIVITY_LOG_LIMIT {
        let excess = app.activity_log.len() - ACTIVITY_LOG_LIMIT;
        app.activity_log.drain(..excess);
    }
    if app.save_log_open && app.save_log_follow_tail {
        // update_save_log_input clamps this sentinel to the exact wrapped-row
        // maximum before drawing the console.
        app.save_log_scroll = f32::MAX;
    }
}

pub(crate) fn record_activity_status(app: &mut AppState) {
    let status = app.status_message.trim();
    if status.is_empty() || status == app.activity_last_status {
        return;
    }
    let status = status.to_string();
    append_activity_entry(app, status.clone());
    app.activity_last_status = status;
}

pub(crate) fn set_save_log(app: &mut AppState, title: &str, entries: Vec<String>, open: bool) {
    app.save_log.clear();
    app.save_log.push(title.to_string());
    app.save_log.extend(entries.iter().cloned());
    append_activity_entry(app, format!("── {title} ──"));
    for entry in entries {
        append_activity_entry(app, format!("  {entry}"));
    }
    if open {
        app.save_log_open = true;
        app.save_log_follow_tail = true;
        app.save_log_scroll = f32::MAX;
    }
}

pub(super) fn record_txd_generation_failure(app: &mut AppState, error: String) {
    app.status_message = "Generate TXD failed. View log for details.".to_string();
    set_save_log(app, "TXD Generation failed", vec![error], true);
}

pub(crate) fn apply_pending_inspector_edit_for_save(app: &mut AppState) {
    if app.inspector_edit.is_some() {
        apply_inspector_edit(app);
    }
}

pub(super) fn apply_pending_editing_dff_for_save(app: &mut AppState) -> Result<(), String> {
    let should_stage_col = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Col(col)) if col.dirty
    );
    if should_stage_col {
        editing_stage_col_asset(app);
        if matches!(
            app.editing.asset.as_ref(),
            Some(EditingAsset::Col(col)) if col.dirty
        ) {
            return Err(app.status_message.clone());
        }
    }
    let traffic_dff_name = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff)
            if dff
                .raw
                .effects_2dfx
                .iter()
                .any(|effect| effect.effect_id == 0 && effect.payload.get(20) == Some(&7)) =>
        {
            Some(dff.name.clone())
        }
        _ => None,
    });
    if let Some(dff_name) = traffic_dff_name.as_deref() {
        ensure_traffic_native_model_for_dff(app, dff_name);
    }
    let should_stage = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dirty
    );
    if !should_stage {
        return Ok(());
    }
    if editing_stage_dff_asset(app) {
        Ok(())
    } else {
        Err(app.status_message.clone())
    }
}

pub(super) fn save_race_tracks_for_root(app: &mut AppState, root: &Path) -> Result<bool, String> {
    if !app.race.loaded && app.race.tracks.is_empty() {
        return Ok(false);
    }
    save_race_tracks(
        root,
        &app.race.tracks,
        &app.race.radar_path,
        app.race.world_size,
        app.race.world_center_x,
        app.race.world_center_y,
    )?;
    if !app.race.tracks.is_empty() {
        patch_map_meta_for_tracks(root)?;
    }
    Ok(true)
}

#[derive(Clone)]
pub(super) enum ManualSaveMode {
    Resource,
    Wip,
    SaveAs(PathBuf),
}

impl ManualSaveMode {
    fn label(&self) -> &'static str {
        match self {
            Self::Resource => "Save",
            Self::Wip => "Save WIP",
            Self::SaveAs(_) => "Save As",
        }
    }

    fn writes_resource(&self) -> bool {
        !matches!(self, Self::Wip)
    }
}

pub(super) struct ManualSaveWriteSnapshot {
    pub(super) mode: ManualSaveMode,
    pub(super) source_root: PathBuf,
    pub(super) zones: Vec<String>,
    pub(super) map_documents: Vec<crate::resource::mta_maps::MapDocument>,
    pub(super) eagle_zone_offsets: EagleZoneOffsets,
    pub(super) placements: Vec<Placement>,
    pub(super) definitions: HashMap<String, Definition>,
    pub(super) readonly_definition_ids: HashSet<String>,
    pub(super) element_states: Vec<ElementState>,
    pub(super) lights: Vec<EditorLight>,
    pub(super) material_emitters: HashMap<String, MaterialEmitter>,
    pub(super) material_classes: TextureMaterialClasses,
    pub(super) safe_collisions: SafeCollisions,
    pub(super) shadow_casting: HashMap<String, bool>,
    pub(super) water_planes: Vec<WaterPlane>,
    pub(super) cull_zones: Vec<CullZone>,
    pub(super) race_loaded: bool,
    pub(super) race_tracks: Vec<RaceTrack>,
    pub(super) race_radar_path: String,
    pub(super) race_world_size: f32,
    pub(super) race_world_center_x: f32,
    pub(super) race_world_center_y: f32,
    pub(super) replacement_assets: BTreeMap<String, (String, Vec<u8>)>,
    pub(super) asset_deletes: HashSet<String>,
    pub(super) vertex_meshes: Vec<AutosaveVertexMesh>,
    pub(super) col_writes: HashMap<(PathBuf, u64), u8>,
}

pub(super) struct ManualSaveReconcile {
    pub(super) mode: ManualSaveMode,
    pub(super) saved_content: SavedContentSnapshot,
    pub(super) pending_col_writes: HashMap<(PathBuf, u64), u8>,
    pub(super) pending_replacement_assets: BTreeMap<String, (String, Vec<u8>)>,
    pub(super) pending_txd_writes: HashSet<String>,
    pub(super) pending_asset_deletes: HashSet<String>,
    pub(super) pending_vertex_light_meshes: HashSet<String>,
    pub(super) vertex_colors: VertexColorSnapshot,
    pub(super) editing_modified_entries: BTreeMap<String, Vec<u8>>,
    pub(super) editing_added_entries: BTreeSet<String>,
    pub(super) material_emitters: HashMap<String, MaterialEmitter>,
    pub(super) material_classes: TextureMaterialClasses,
    pub(super) safe_collisions: SafeCollisions,
    pub(super) shadow_casting: HashMap<String, bool>,
}

pub(crate) struct ManualSaveJob {
    rx: mpsc::Receiver<ManualSaveMessage>,
    reconcile: ManualSaveReconcile,
}

pub(super) enum ManualSaveMessage {
    Progress(String),
    Finished(ManualSaveResult),
}

pub(crate) struct ManualSaveResult {
    pub(super) mode: ManualSaveMode,
    pub(super) errors: Vec<String>,
    pub(super) warnings: Vec<String>,
    pub(super) flushed_vertex_light_assets: usize,
    pub(super) replacement_assets: usize,
    pub(super) col_writes: usize,
    pub(super) deleted_assets: usize,
    pub(super) saved_race_tracks: bool,
    pub(super) worker_thread: thread::ThreadId,
}

pub(super) fn capture_staged_replacement_assets(
    app: &AppState,
) -> BTreeMap<String, (String, Vec<u8>)> {
    let mut replacement_assets = app.pending_replacement_assets.clone();
    for (key, bytes) in &app.editing.modified_entries {
        if app.editing.deleted_entries.contains(key) || asset_ext(key).is_none() {
            continue;
        }
        let name = app
            .editing
            .rows
            .iter()
            .find(|row| lower(&row.entry.name) == *key)
            .map(|row| row.entry.name.clone())
            .unwrap_or_else(|| key.clone());
        let normalized = normalize_legacy_light_mapper_asset_name(&name);
        replacement_assets.insert(lower(&normalized), (normalized, bytes.clone()));
    }
    replacement_assets
}

pub(super) fn capture_save_vertex_meshes(app: &AppState) -> Vec<AutosaveVertexMesh> {
    app.pending_vertex_light_meshes
        .iter()
        .filter(|key| !is_simulation_mesh_key(key))
        .filter(|key| {
            !vertex_lighting_targets_deleted_asset(
                key,
                &app.pending_asset_deletes,
                &app.editing.deleted_entries,
            )
        })
        .filter_map(|key| {
            let mesh = app.meshes.get(key)?.clone();
            let dff_name = key.split('|').next().unwrap_or(key);
            Some(AutosaveVertexMesh {
                key: key.clone(),
                mesh,
                options: dff_write_options_for_asset(app, dff_name),
            })
        })
        .collect()
}

pub(super) fn capture_manual_save(
    app: &AppState,
    mode: ManualSaveMode,
) -> (ManualSaveWriteSnapshot, ManualSaveReconcile) {
    let vertex_meshes = capture_save_vertex_meshes(app);
    let vertex_colors = capture_vertex_colors(app, app.pending_vertex_light_meshes.iter());
    let mut saved_content = saved_content_snapshot(app);
    if mode.writes_resource() {
        let previous = app.saved_snapshot.as_ref();
        saved_content.editing_modified_entries = previous
            .map(|saved| {
                saved
                    .editing_modified_entries
                    .iter()
                    .filter(|(key, _)| asset_ext(key).is_none())
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default();
        saved_content.editing_added_entries = previous
            .map(|saved| {
                saved
                    .editing_added_entries
                    .iter()
                    .filter(|key| asset_ext(key).is_none())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // Editing-tab deletions are committed only by Save IMG. Resource Save
        // must not mark them clean unless they were separately staged through
        // the resource-wide asset-delete queue.
        saved_content.editing_deleted_entries =
            saved_editing_deleted_baseline(previous.map(|saved| &saved.editing_deleted_entries));
    }
    let write = ManualSaveWriteSnapshot {
        mode: mode.clone(),
        source_root: app.root.clone(),
        zones: app.zones.clone(),
        map_documents: app.map_documents.clone(),
        eagle_zone_offsets: app.eagle_zone_offsets,
        placements: app.placements.clone(),
        definitions: app.definitions.clone(),
        readonly_definition_ids: app.readonly_definition_ids.clone(),
        element_states: app.element_states.clone(),
        lights: app.lights.clone(),
        material_emitters: app.material_emitters.clone(),
        material_classes: app.material_classes.clone(),
        safe_collisions: app.safe_collisions.clone(),
        shadow_casting: app.shadow_casting.clone(),
        water_planes: app.water_planes.clone(),
        cull_zones: app.cull_zones.clone(),
        race_loaded: app.race.loaded,
        race_tracks: app.race.tracks.clone(),
        race_radar_path: app.race.radar_path.clone(),
        race_world_size: app.race.world_size,
        race_world_center_x: app.race.world_center_x,
        race_world_center_y: app.race.world_center_y,
        replacement_assets: capture_staged_replacement_assets(app),
        asset_deletes: app.pending_asset_deletes.clone(),
        vertex_meshes,
        col_writes: app.pending_col_writes.clone(),
    };
    let reconcile = ManualSaveReconcile {
        mode,
        saved_content,
        pending_col_writes: app.pending_col_writes.clone(),
        pending_replacement_assets: app.pending_replacement_assets.clone(),
        pending_txd_writes: app.pending_txd_writes.clone(),
        pending_asset_deletes: app.pending_asset_deletes.clone(),
        pending_vertex_light_meshes: app.pending_vertex_light_meshes.clone(),
        vertex_colors,
        editing_modified_entries: app.editing.modified_entries.clone(),
        editing_added_entries: app.editing.added_entries.clone(),
        material_emitters: app.material_emitters.clone(),
        material_classes: app.material_classes.clone(),
        safe_collisions: app.safe_collisions.clone(),
        shadow_casting: app.shadow_casting.clone(),
    };
    (write, reconcile)
}

pub(super) fn saved_editing_deleted_baseline(
    previous: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    previous.cloned().unwrap_or_default()
}

pub(super) fn save_race_tracks_from_snapshot(
    snapshot: &ManualSaveWriteSnapshot,
    root: &Path,
) -> Result<bool, String> {
    if !snapshot.race_loaded && snapshot.race_tracks.is_empty() {
        return Ok(false);
    }
    save_race_tracks(
        root,
        &snapshot.race_tracks,
        &snapshot.race_radar_path,
        snapshot.race_world_size,
        snapshot.race_world_center_x,
        snapshot.race_world_center_y,
    )?;
    if !snapshot.race_tracks.is_empty() {
        patch_map_meta_for_tracks(root)?;
    }
    Ok(true)
}

pub(super) fn apply_pending_asset_deletes_from_parts(
    deletes: &HashSet<String>,
    root: &Path,
) -> Result<usize, String> {
    let mut removed = 0usize;
    for key in deletes {
        if remove_loose_asset_file(root, key) {
            removed += 1;
        }
    }
    removed += remove_packed_img_entries(root, deletes)?;
    Ok(removed)
}

pub(super) fn promote_wip_replacement_assets_from_roots(
    source_root: &Path,
    target_root: &Path,
) -> Result<usize, String> {
    let replacements = pending_replacement_entries_for_root(source_root)?;
    merge_replacement_entries_into_root(source_root, target_root, replacements)
}

pub(super) fn collect_project_legacy_scene_imports(
    root: &Path,
) -> Result<Vec<LegacySceneImport>, String> {
    let attr_re = Regex::new(r#"([A-Za-z_][A-Za-z0-9_]*)="([^"]*)""#)
        .map_err(|err| format!("Could not build the legacy light parser: {err}"))?;
    let mut imports = collect_legacy_scene_section_imports(root, &attr_re)?;
    if let Some(value) = load_legacy_material_classes_section(root)? {
        imports.push(LegacySceneImport::new("eagleMaterialClasses.json", value)?);
    }
    if let Some(value) = load_legacy_safe_collisions_section(root)? {
        imports.push(LegacySceneImport::new("eagleSafeCollisions.json", value)?);
    }
    Ok(imports)
}

pub(super) fn section_for_legacy_scene_file(file_name: &str) -> Option<&'static str> {
    match file_name {
        "Light_Emitters.json" => Some(SECTION_MATERIAL_EMITTERS),
        "Shadow_Casters.json" => Some(SECTION_SHADOW_CASTERS),
        "Collision_Capsules.json" => Some(crate::resource::eagle_scene::SECTION_COLLISION_CAPSULES),
        "Collision_Cuboids.json" => Some(crate::resource::eagle_scene::SECTION_COLLISION_CUBOIDS),
        "eagleMaterialClasses.json" => Some(SECTION_MATERIAL_CLASSES),
        "eagleSafeCollisions.json" => Some(SECTION_SAFE_COLLISIONS),
        "Light_List.xml" => Some(SECTION_LIGHTS),
        _ => None,
    }
}

/// Seeds a detached WIP/autosave scene document from the resource without
/// moving any legacy source files. Existing unified sections win over legacy
/// compatibility data.
pub(super) fn seed_detached_eagle_scene(
    source_root: &Path,
    target_root: &Path,
) -> Result<(), String> {
    if source_root == target_root {
        return Ok(());
    }
    fs::create_dir_all(target_root)
        .map_err(|err| format!("Could not create {}: {err}", target_root.display()))?;
    if read_eagle_scene(source_root)?.is_some() {
        fs::copy(eagle_scene_path(source_root), eagle_scene_path(target_root)).map_err(|err| {
            format!(
                "{} -> {}: {err}",
                eagle_scene_path(source_root).display(),
                eagle_scene_path(target_root).display()
            )
        })?;
    } else if eagle_scene_path(target_root).is_file() {
        fs::remove_file(eagle_scene_path(target_root)).map_err(|err| {
            format!(
                "Could not clear stale detached {}: {err}",
                eagle_scene_path(target_root).display()
            )
        })?;
    }
    let imports = collect_project_legacy_scene_imports(source_root)?;
    let mut updates = Vec::new();
    for import in imports {
        let Some(section) = section_for_legacy_scene_file(&import.file_name) else {
            continue;
        };
        if read_eagle_scene_section(target_root, section)?.is_none() {
            updates.push(EagleSceneSectionUpdate::new(section, import.value)?);
        }
    }
    update_eagle_scene_sections(target_root, &updates)
}

pub(super) fn live_scene_section_updates(
    lights: &[EditorLight],
    material_emitters: &HashMap<String, MaterialEmitter>,
    material_classes: &TextureMaterialClasses,
    safe_collisions: &SafeCollisions,
    shadow_casting: &HashMap<String, bool>,
) -> Result<Vec<EagleSceneSectionUpdate>, String> {
    Ok(vec![
        EagleSceneSectionUpdate::new(SECTION_LIGHTS, lights_section_value(lights))?,
        EagleSceneSectionUpdate::new(
            SECTION_MATERIAL_EMITTERS,
            material_emitters_section_value(material_emitters),
        )?,
        EagleSceneSectionUpdate::new(
            SECTION_MATERIAL_CLASSES,
            material_classes_section_value(material_classes),
        )?,
        EagleSceneSectionUpdate::new(
            SECTION_SAFE_COLLISIONS,
            safe_collisions_section_value(safe_collisions),
        )?,
        EagleSceneSectionUpdate::new(
            SECTION_SHADOW_CASTERS,
            shadow_casting_section_value(shadow_casting),
        )?,
    ])
}

pub(super) fn write_manual_scene_documents(
    snapshot: &ManualSaveWriteSnapshot,
    root: &Path,
    include_resource_sidecars: bool,
    errors: &mut Vec<String>,
) -> bool {
    if let Err(mut scene_errors) = write_scene_files_data(
        &snapshot.zones,
        &snapshot.map_documents,
        snapshot.eagle_zone_offsets,
        &snapshot.placements,
        &snapshot.definitions,
        &snapshot.readonly_definition_ids,
        &snapshot.element_states,
        root,
    ) {
        errors.append(&mut scene_errors);
    }
    if !include_resource_sidecars
        && let Err(err) = seed_detached_eagle_scene(&snapshot.source_root, root)
    {
        errors.push(err);
    }
    match live_scene_section_updates(
        &snapshot.lights,
        &snapshot.material_emitters,
        &snapshot.material_classes,
        &snapshot.safe_collisions,
        &snapshot.shadow_casting,
    )
    .and_then(|updates| update_eagle_scene_sections(root, &updates))
    {
        Ok(()) => {}
        Err(err) => errors.push(err),
    }
    if let Err(err) = save_water_dat(&water_dat_path(root), &snapshot.water_planes) {
        errors.push(err);
    }
    if let Err(err) = save_cull_system(root, &snapshot.cull_zones, include_resource_sidecars) {
        errors.push(err);
    }
    if include_resource_sidecars {
        match save_race_tracks_from_snapshot(snapshot, root) {
            Ok(saved) => saved,
            Err(err) => {
                errors.push(err);
                false
            }
        }
    } else {
        false
    }
}

pub(super) fn write_manual_save_snapshot(snapshot: ManualSaveWriteSnapshot) -> ManualSaveResult {
    let worker_thread = thread::current().id();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut flushed_vertex_light_assets = 0usize;
    let mut replacement_assets = 0usize;
    let mut col_writes = 0usize;
    let mut deleted_assets = 0usize;
    let mut prepared_migration: Option<PreparedEagleSceneMigration> = None;
    let saved_race_tracks;
    let source_root = snapshot.source_root.clone();
    let target_root = match &snapshot.mode {
        ManualSaveMode::Resource => source_root.clone(),
        ManualSaveMode::Wip => wip_root_path(&source_root),
        ManualSaveMode::SaveAs(target) => target.clone(),
    };

    if matches!(snapshot.mode, ManualSaveMode::SaveAs(_))
        && let Err(mut copy_errors) = copy_resource_shell(&source_root, &target_root)
    {
        errors.append(&mut copy_errors);
    }
    if errors.is_empty() && !matches!(snapshot.mode, ManualSaveMode::Wip) {
        match collect_project_legacy_scene_imports(&target_root)
            .and_then(|imports| prepare_eagle_scene_migration(&target_root, &imports))
        {
            Ok(prepared) => prepared_migration = prepared,
            Err(err) => errors.push(format!("Legacy EagleScene migration failed: {err}")),
        }
    }
    if !errors.is_empty() {
        return ManualSaveResult {
            mode: snapshot.mode,
            errors,
            warnings,
            flushed_vertex_light_assets,
            replacement_assets,
            col_writes,
            deleted_assets,
            saved_race_tracks: false,
            worker_thread,
        };
    }

    let staged_entries =
        match pending_replacement_entries_from_parts(&source_root, &snapshot.replacement_assets) {
            Ok(entries) => entries,
            Err(err) => {
                errors.push(err);
                Vec::new()
            }
        };
    let stage_wip_root = if matches!(snapshot.mode, ManualSaveMode::SaveAs(_)) {
        wip_root_path(&target_root)
    } else {
        wip_root_path(&source_root)
    };
    if errors.is_empty() && !staged_entries.is_empty() {
        let wip_img_dir = stage_wip_root.join("imgs");
        match fs::create_dir_all(&wip_img_dir)
            .map_err(|err| format!("{}: {err}", wip_img_dir.display()))
            .and_then(|_| write_img_archive(&wip_img_dir.join(REPLACEMENT_IMG), &staged_entries))
        {
            Ok(()) => replacement_assets = staged_entries.len(),
            Err(err) => errors.push(err),
        }
    }
    if errors.is_empty() {
        match write_vertex_lighting_meshes_resilient(
            &source_root,
            &stage_wip_root,
            snapshot
                .vertex_meshes
                .iter()
                .map(|vertex| (vertex.key.as_str(), &vertex.mesh, vertex.options)),
        ) {
            Ok(outcome) => {
                flushed_vertex_light_assets = outcome.written;
                warnings.extend(outcome.warnings);
            }
            Err(err) => errors.push(err),
        }
    }

    match &snapshot.mode {
        ManualSaveMode::Wip => {
            saved_race_tracks = false;
            let _ = write_manual_scene_documents(&snapshot, &target_root, false, &mut errors);
            let readme = target_root.join("README.txt");
            if let Err(err) = fs::write(
                &readme,
                "Light Mapper WIP snapshot. Normal Save promotes this state to the resource.\nGenerated replacement DFF/TXD/COL archives are stored in imgs/.\nwater.dat is stored here when water planes are edited.\n",
            ) {
                errors.push(format!("{}: {err}", readme.display()));
            }
            if let Err(err) = save_wip_asset_deletes(&source_root, &snapshot.asset_deletes) {
                errors.push(err);
            }
        }
        ManualSaveMode::Resource | ManualSaveMode::SaveAs(_) => {
            saved_race_tracks =
                write_manual_scene_documents(&snapshot, &target_root, true, &mut errors);
            if matches!(snapshot.mode, ManualSaveMode::SaveAs(_))
                && let Err(err) = update_save_as_meta_root(&target_root)
            {
                errors.push(err);
            }
            if errors.is_empty() {
                match promote_wip_replacement_assets_from_roots(&source_root, &target_root) {
                    Ok(count) => replacement_assets = count,
                    Err(err) => errors.push(err),
                }
                if errors.is_empty() && matches!(snapshot.mode, ManualSaveMode::SaveAs(_)) {
                    match promote_wip_replacement_assets_from_roots(&target_root, &target_root) {
                        Ok(count) => replacement_assets += count,
                        Err(err) => errors.push(err),
                    }
                }
            }
            match apply_pending_col_writes_from_parts(
                &source_root,
                &target_root,
                &snapshot.col_writes,
            ) {
                Ok(count) => col_writes = count,
                Err(mut col_errors) => errors.append(&mut col_errors),
            }
            if errors.is_empty() {
                match apply_pending_asset_deletes_from_parts(&snapshot.asset_deletes, &target_root)
                {
                    Ok(count) => deleted_assets = count,
                    Err(err) => errors.push(err),
                }
            }
            if errors.is_empty()
                && let Some(prepared) = prepared_migration.take()
            {
                match finalize_eagle_scene_migration(prepared) {
                    Ok(outcome) => warnings.push(format!(
                        "Migrated {} legacy scene section(s) and moved {} verified source file(s) to {}.",
                        outcome.migrated_sections,
                        outcome.archived_files,
                        outcome.archive_dir.display()
                    )),
                    Err(err) => errors.push(format!(
                        "Could not finalize legacy EagleScene migration; source files were retained: {err}"
                    )),
                }
            }
            if errors.is_empty() {
                if matches!(snapshot.mode, ManualSaveMode::Resource) {
                    if let Err(err) = save_wip_asset_deletes(&source_root, &HashSet::new()) {
                        warnings.push(err);
                    }
                    let src_wip = wip_root_path(&source_root);
                    if src_wip.is_dir()
                        && let Err(err) = fs::remove_dir_all(&src_wip)
                    {
                        warnings.push(format!("Could not remove {}: {err}", src_wip.display()));
                    }
                    if let Err(err) = invalidate_autosave_after_resource_save(&source_root) {
                        warnings.push(err);
                    }
                }
                let dst_wip = wip_root_path(&target_root);
                if dst_wip.is_dir()
                    && let Err(err) = fs::remove_dir_all(&dst_wip)
                {
                    warnings.push(format!("Could not remove {}: {err}", dst_wip.display()));
                }
            }
        }
    }

    ManualSaveResult {
        mode: snapshot.mode,
        errors,
        warnings,
        flushed_vertex_light_assets,
        replacement_assets,
        col_writes,
        deleted_assets,
        saved_race_tracks,
        worker_thread,
    }
}

pub(super) fn spawn_manual_save_worker(
    snapshot: ManualSaveWriteSnapshot,
) -> mpsc::Receiver<ManualSaveMessage> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mode = snapshot.mode.clone();
        let worker_thread = thread::current().id();
        let _ = tx.send(ManualSaveMessage::Progress(
            "Writing scene files and composing asset archives...".to_string(),
        ));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            write_manual_save_snapshot(snapshot)
        }))
        .unwrap_or_else(|panic| {
            let detail = panic
                .downcast_ref::<&str>()
                .map(|value| (*value).to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            ManualSaveResult {
                mode,
                errors: vec![format!("Manual save worker crashed: {detail}")],
                warnings: Vec::new(),
                flushed_vertex_light_assets: 0,
                replacement_assets: 0,
                col_writes: 0,
                deleted_assets: 0,
                saved_race_tracks: false,
                worker_thread,
            }
        });
        let _ = tx.send(ManualSaveMessage::Finished(result));
    });
    rx
}

pub(super) fn reconcile_hash_map<K, V>(current: &mut HashMap<K, V>, captured: &HashMap<K, V>)
where
    K: Eq + std::hash::Hash,
    V: PartialEq,
{
    current.retain(|key, value| captured.get(key) != Some(value));
}

pub(super) fn reconcile_btree_map<K, V>(current: &mut BTreeMap<K, V>, captured: &BTreeMap<K, V>)
where
    K: Ord,
    V: PartialEq,
{
    current.retain(|key, value| captured.get(key) != Some(value));
}

pub(super) fn reconcile_hash_set<T>(current: &mut HashSet<T>, captured: &HashSet<T>)
where
    T: Eq + std::hash::Hash,
{
    current.retain(|value| !captured.contains(value));
}

pub(super) fn reconcile_btree_set<T>(current: &mut BTreeSet<T>, captured: &BTreeSet<T>)
where
    T: Ord,
{
    current.retain(|value| !captured.contains(value));
}

pub(super) fn reconcile_manual_save_success(
    app: &mut AppState,
    reconcile: ManualSaveReconcile,
    result: &ManualSaveResult,
) -> Option<String> {
    if let ManualSaveMode::SaveAs(target) = &result.mode {
        let old_root = app.root.clone();
        if let Some(img_path) = app.editing.img_path.as_ref()
            && let Ok(rel) = img_path.strip_prefix(&old_root)
        {
            app.editing.img_path = Some(target.join(rel));
        }
        app.editing.img_paths.clear();
        app.asset_browser.dff_sources = None;
        app.asset_browser.entries_cache_fingerprint = None;
        app.root = target.clone();
        save_recent_project(target);
    }

    let current_vertex_colors =
        capture_vertex_colors(app, reconcile.pending_vertex_light_meshes.iter());
    for key in &reconcile.pending_vertex_light_meshes {
        if reconcile.vertex_colors.meshes.get(key) == current_vertex_colors.meshes.get(key) {
            app.pending_vertex_light_meshes.remove(key);
        }
    }

    if reconcile.mode.writes_resource() {
        reconcile_hash_map(&mut app.pending_col_writes, &reconcile.pending_col_writes);
        reconcile_btree_map(
            &mut app.pending_replacement_assets,
            &reconcile.pending_replacement_assets,
        );
        reconcile_hash_set(&mut app.pending_txd_writes, &reconcile.pending_txd_writes);
        reconcile_hash_set(
            &mut app.pending_asset_deletes,
            &reconcile.pending_asset_deletes,
        );
        reconcile_btree_map(
            &mut app.editing.modified_entries,
            &reconcile.editing_modified_entries,
        );
        reconcile_btree_set(
            &mut app.editing.added_entries,
            &reconcile.editing_added_entries,
        );
        if app.material_emitters == reconcile.material_emitters {
            app.material_emitters_dirty = false;
        }
        if app.material_classes == reconcile.material_classes {
            app.material_classes_dirty = false;
        }
        if app.safe_collisions == reconcile.safe_collisions {
            app.safe_collisions_dirty = false;
        }
        let _shadow_casting_unchanged = app.shadow_casting == reconcile.shadow_casting;
        app.loaded_wip = false;
    }
    app.loaded_autosave = false;
    app.saved_snapshot = Some(reconcile.saved_content);

    if matches!(
        result.mode,
        ManualSaveMode::Resource | ManualSaveMode::SaveAs(_)
    ) {
        refresh_open_editing_img_rows_after_resource_save(app).err()
    } else {
        None
    }
}

pub(super) fn refresh_open_editing_img_rows_after_resource_save(
    app: &mut AppState,
) -> Result<(), String> {
    let Some(path) = app.editing.img_path.clone() else {
        return Ok(());
    };
    let selected_name = app
        .editing
        .rows
        .get(app.editing.selected_row)
        .map(|row| row.entry.name.clone());
    let rows = load_editing_img_rows(&path)?;
    app.editing.rows = rows;
    app.editing.selected_row = selected_name
        .and_then(|name| {
            app.editing
                .rows
                .iter()
                .position(|row| row.entry.name.eq_ignore_ascii_case(&name))
        })
        .unwrap_or_else(|| {
            app.editing
                .selected_row
                .min(app.editing.rows.len().saturating_sub(1))
        });
    Ok(())
}

pub(crate) fn poll_manual_save(app: &mut AppState) {
    let Some(job) = app.manual_save_job.take() else {
        return;
    };
    match job.rx.try_recv() {
        Ok(ManualSaveMessage::Progress(status)) => {
            app.status_message = status;
            app.manual_save_job = Some(job);
        }
        Ok(ManualSaveMessage::Finished(result)) => {
            let label = result.mode.label();
            let _worker_thread = result.worker_thread;
            if result.errors.is_empty() {
                let editing_refresh_warning =
                    reconcile_manual_save_success(app, job.reconcile, &result);
                let warning_count =
                    result.warnings.len() + usize::from(editing_refresh_warning.is_some());
                let race = if result.saved_race_tracks {
                    ", race tracks"
                } else {
                    ""
                };
                app.status_message = match &result.mode {
                    ManualSaveMode::Wip => format!(
                        "Saved WIP snapshot; wrote {} vertex-light DFF(s) and stored {} replacement asset(s).",
                        result.flushed_vertex_light_assets, result.replacement_assets
                    ),
                    ManualSaveMode::Resource => format!(
                        "Saved scene{race}; wrote {} vertex-light DFF(s), merged {} replacement asset(s), applied {} COL byte edit(s), and deleted {} staged asset(s).",
                        result.flushed_vertex_light_assets,
                        result.replacement_assets,
                        result.col_writes,
                        result.deleted_assets
                    ),
                    ManualSaveMode::SaveAs(target) => format!(
                        "Saved resource as {}{race}; wrote {} vertex-light DFF(s), merged {} replacement asset(s), applied {} COL byte edit(s), and deleted {} staged asset(s).",
                        ellipsize(target.to_string_lossy().as_ref(), 52),
                        result.flushed_vertex_light_assets,
                        result.replacement_assets,
                        result.col_writes,
                        result.deleted_assets
                    ),
                };
                if warning_count > 0 {
                    app.status_message.push_str(&format!(
                        " Completed with {warning_count} warning(s); click the status bar for details."
                    ));
                }
                let mut log = vec![app.status_message.clone()];
                log.extend(result.warnings);
                if let Some(warning) = editing_refresh_warning {
                    log.push(format!(
                        "Resource saved, but the open IMG index could not be refreshed: {warning}"
                    ));
                }
                let title = if warning_count > 0 {
                    format!("{label} completed with warnings")
                } else {
                    format!("{label} completed")
                };
                set_save_log(app, &title, log, false);
                if let Some(action) = app.pending_after_manual_save.take() {
                    run_confirm_action(app, action);
                }
            } else {
                app.pending_after_manual_save = None;
                app.status_message = format!(
                    "{label} failed with {} error(s). Click status bar to view log.",
                    result.errors.len()
                );
                let mut errors = result.errors;
                errors.extend(result.warnings);
                set_save_log(app, &format!("{label} failed"), errors, true);
            }
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.status_message = format!(
                "{} running in the background...",
                job.reconcile.mode.label()
            );
            app.manual_save_job = Some(job);
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.pending_after_manual_save = None;
            app.status_message = "Manual save worker stopped unexpectedly.".to_string();
            set_save_log(
                app,
                "Manual save failed",
                vec![app.status_message.clone()],
                true,
            );
        }
    }
}

pub(super) fn active_conflicting_save_job(app: &AppState) -> Option<&'static str> {
    if let Some(writer) = primary_save_writer_conflict(
        app.manual_save_job.is_some(),
        app.editing.save_rx.is_some(),
        app.autosave_rx.is_some(),
    ) {
        Some(writer)
    } else if app.autosave_cleanup_rx.is_some() {
        Some("autosave cleanup")
    } else if app.bake_job.is_some() {
        Some("vertex-light bake")
    } else if app.dff_repair_rx.is_some() || app.dff_repair_refresh.is_some() {
        Some("DFF repair")
    } else if app.txd_cleanup_job.is_some() {
        Some("TXD cleanup")
    } else if app.asset_optimization_scan_rx.is_some() {
        Some("asset optimization scan")
    } else if app.asset_optimization_job.is_some() {
        Some("asset optimization")
    } else if app.purge_unused_job.is_some() {
        Some("unused-asset purge")
    } else if app.img_archive_rebalance_job.is_some() {
        Some("IMG archive organization")
    } else if app.object_bounds_fix_job.is_some() {
        Some("object bounds repair")
    } else if app.dff_material_limit_repair_job.is_some() {
        Some("DFF material-limit repair")
    } else if app.water_texture_conversion_job.is_some() {
        Some("texture-to-water conversion")
    } else if app.preview_world_uv_job.is_some() {
        Some("world-scale UV processing")
    } else if app.vehicle_browser.collision_copy_rx.is_some() {
        Some("vehicle collision copy")
    } else if app.editing.txd_import_rx.is_some()
        || app.editing.dff_texture_replace_rx.is_some()
        || app.editing.txd_refresh_job.is_some()
    {
        Some("TXD texture import")
    } else if app.editing.merge_rx.is_some() || app.editing.merge_apply_job.is_some() {
        Some("Editing IMG merge")
    } else if app.dff_picker_rx.is_some() {
        // This receiver is shared by file pickers, exports, and the background
        // TXD generator. Conservatively serialize Save against it because the
        // receiver does not expose which variant is currently running.
        Some("asset file operation")
    } else {
        None
    }
}

pub(super) fn primary_save_writer_conflict(
    manual_save: bool,
    editing_img_save: bool,
    autosave: bool,
) -> Option<&'static str> {
    if manual_save {
        Some("manual save")
    } else if editing_img_save {
        Some("Editing IMG save")
    } else if autosave {
        Some("autosave")
    } else {
        None
    }
}

pub(super) fn block_default_map_save(app: &mut AppState) -> bool {
    if app.options.launch_mode != LaunchMode::DefaultMap {
        return false;
    }
    app.status_message =
        "Default SA map changes are temporary; saving is not supported yet.".to_string();
    true
}

pub(super) fn start_manual_save(app: &mut AppState, mode: ManualSaveMode) -> bool {
    if block_default_map_save(app) {
        return false;
    }
    let label = mode.label();
    if let Some(job) = active_conflicting_save_job(app) {
        app.status_message = format!("Wait for the background {job} to finish before {label}.");
        return false;
    }
    let blocker = if app.instance_lod_removal_job.is_some() {
        Some("instance LOD removal")
    } else if app.lod_generation_job.is_some() {
        Some("LOD generation")
    } else if app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some() {
        Some("collision generation")
    } else if app.corona_generation_job.is_some() {
        Some("2DFX corona generation")
    } else if app.day_night_merge_job.is_some() {
        Some("day/night variant merge")
    } else if app.light_lod_job.is_some() {
        Some("LOD lighting")
    } else if app.fracture_generation_job.is_some() {
        Some("fracture generation")
    } else if app.dff_geometry_job.is_some()
        || app.dff_material_limit_repair_job.is_some()
        || app.oversized_chunk_job.is_some()
    {
        Some("DFF geometry operation")
    } else {
        None
    };
    if let Some(blocker) = blocker {
        app.status_message = format!("Wait for the background {blocker} to finish before {label}.");
        return false;
    }

    apply_pending_inspector_edit_for_save(app);
    if let Err(err) = apply_pending_editing_dff_for_save(app) {
        set_save_log(app, &format!("{label} failed"), vec![err], true);
        return false;
    }
    if matches!(mode, ManualSaveMode::Wip) && !app.pending_col_writes.is_empty() {
        app.status_message =
            "Save WIP stores map/light XML only. Save the resource or discard pending COL byte edits."
                .to_string();
        return false;
    }

    let (snapshot, reconcile) = capture_manual_save(app, mode);
    let rx = spawn_manual_save_worker(snapshot);
    app.manual_save_job = Some(ManualSaveJob { rx, reconcile });
    app.status_message = format!("{label} running in the background...");
    true
}

pub(crate) fn save_scene(app: &mut AppState) {
    let _ = start_manual_save(app, ManualSaveMode::Resource);
}

pub(crate) fn save_scene_before_action(app: &mut AppState) -> bool {
    start_manual_save(app, ManualSaveMode::Resource)
}

#[allow(dead_code)]
pub(super) fn save_scene_sync_legacy(app: &mut AppState) {
    if let Some(job) = active_conflicting_save_job(app) {
        app.status_message = format!("Wait for the background {job} to finish before saving.");
        return;
    }
    if app.instance_lod_removal_job.is_some() {
        app.status_message =
            "Wait for background instance LOD removal to finish before saving.".to_string();
        return;
    }
    if app.lod_generation_job.is_some() {
        app.status_message =
            "Wait for background LOD generation to finish before saving.".to_string();
        return;
    }
    if app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some() {
        app.status_message =
            "Wait for background collision generation to finish before saving.".to_string();
        return;
    }
    if app.corona_generation_job.is_some() {
        app.status_message =
            "Wait for background 2DFX corona generation to finish before saving.".to_string();
        return;
    }
    if app.day_night_merge_job.is_some() {
        app.status_message =
            "Wait for the day/night variant merge to finish before saving.".to_string();
        return;
    }
    if app.light_lod_job.is_some() {
        app.status_message = "Wait for Light LOD to finish before saving.".to_string();
        return;
    }
    if app.fracture_generation_job.is_some() {
        app.status_message =
            "Wait for background fracture generation to finish before saving.".to_string();
        return;
    }
    if app.dff_geometry_job.is_some() {
        app.status_message =
            "Wait for the background DFF geometry operation to finish before saving.".to_string();
        return;
    }
    apply_pending_inspector_edit_for_save(app);
    let mut errors = Vec::new();
    if let Err(err) = apply_pending_editing_dff_for_save(app) {
        errors.push(err);
    }
    let wip_root = wip_root_path(&app.root);
    // Compose every staged asset into one archive before vertex writeback.
    // Vertex lighting must be the final DFF mutation; otherwise an in-memory
    // Editing-tab replacement can overwrite the freshly written colors during
    // promotion.
    if errors.is_empty()
        && let Err(err) = copy_replacement_assets_to_wip(app, &wip_root)
    {
        errors.push(err);
    }
    let mut flushed_vertex_light_assets = 0usize;
    if errors.is_empty() {
        match flush_pending_vertex_lighting(app, &wip_root) {
            Ok(count) => flushed_vertex_light_assets = count,
            Err(err) => errors.push(err),
        }
    }
    let mut promoted_replacement_assets = 0usize;
    if errors.is_empty() {
        match promote_wip_replacement_assets(app) {
            Ok(count) => promoted_replacement_assets = count,
            Err(err) => errors.push(err),
        }
    }
    if let Err(mut err) = write_scene_files(app, &app.root) {
        errors.append(&mut err);
    }
    match live_scene_section_updates(
        &app.lights,
        &app.material_emitters,
        &app.material_classes,
        &app.safe_collisions,
        &app.shadow_casting,
    )
    .and_then(|updates| update_eagle_scene_sections(&app.root, &updates))
    {
        Ok(()) => {}
        Err(err) => errors.push(err),
    }
    if let Err(err) = save_water_dat(&water_dat_path(&app.root), &app.water_planes) {
        errors.push(err);
    }
    if let Err(err) = save_cull_system(&app.root, &app.cull_zones, true) {
        errors.push(err);
    }
    let root_for_race = app.root.clone();
    let mut saved_race_tracks = false;
    match save_race_tracks_for_root(app, &root_for_race) {
        Ok(saved) => saved_race_tracks = saved,
        Err(err) => errors.push(err),
    }
    let mut col_writes = 0usize;
    match apply_pending_col_writes(app, &app.root) {
        Ok(written) => col_writes = written,
        Err(mut err) => errors.append(&mut err),
    }
    let mut deleted_assets = 0usize;
    if errors.is_empty() {
        match apply_pending_asset_deletes(app, &app.root) {
            Ok(count) => deleted_assets = count,
            Err(err) => errors.push(err),
        }
    }
    if errors.is_empty() {
        app.pending_col_writes.clear();
        app.pending_replacement_assets.clear();
        app.pending_txd_writes.clear();
        app.pending_asset_deletes.clear();
        app.pending_vertex_light_meshes.clear();
        clear_saved_editing_replacements(app);
        if let Err(err) = save_wip_asset_deletes(&app.root, &app.pending_asset_deletes) {
            app.status_message = format!("Saved, but could not clear WIP purge list: {err}");
            set_save_log(
                app,
                "Save completed with a cleanup warning",
                vec![err],
                true,
            );
            return;
        }
        let _ = fs::remove_dir_all(wip_root_path(&app.root));
        app.loaded_autosave = false;
        app.loaded_wip = false;
        app.material_classes_dirty = false;
        app.safe_collisions_dirty = false;
        mark_saved_snapshot(app);
        app.status_message = if promoted_replacement_assets > 0
            || col_writes > 0
            || deleted_assets > 0
        {
            format!(
                "Saved scene, lights, water.dat{}; wrote {flushed_vertex_light_assets} vertex-light DFF(s), merged {promoted_replacement_assets} staged asset(s) into resource files, applied {col_writes} COL byte edit(s), and {deleted_assets} staged asset delete(s).",
                if saved_race_tracks {
                    ", and race tracks"
                } else {
                    ""
                }
            )
        } else {
            format!(
                "Saved scene maps/definitions, lights, water.dat{}. IMG unchanged: no DFF/TXD/COL mutations pending.",
                if saved_race_tracks {
                    ", and race tracks"
                } else {
                    ""
                }
            )
        };
        set_save_log(
            app,
            "Save completed",
            vec![app.status_message.clone()],
            false,
        );
    } else {
        app.status_message = format!(
            "Save finished with {} error(s). Click status bar to view log.",
            errors.len()
        );
        set_save_log(app, "Save failed", errors, true);
    }
}

pub(crate) fn save_wip_scene(app: &mut AppState) -> bool {
    start_manual_save(app, ManualSaveMode::Wip)
}

#[allow(dead_code)]
pub(super) fn save_wip_scene_sync_legacy(app: &mut AppState) -> bool {
    if let Some(job) = active_conflicting_save_job(app) {
        app.status_message = format!("Wait for the background {job} to finish before saving WIP.");
        return false;
    }
    if app.instance_lod_removal_job.is_some() {
        app.status_message =
            "Wait for background instance LOD removal to finish before saving WIP.".to_string();
        return false;
    }
    if app.lod_generation_job.is_some() {
        app.status_message =
            "Wait for background LOD generation to finish before saving WIP.".to_string();
        return false;
    }
    if app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some() {
        app.status_message =
            "Wait for background collision generation to finish before saving WIP.".to_string();
        return false;
    }
    if app.corona_generation_job.is_some() {
        app.status_message =
            "Wait for background 2DFX corona generation to finish before saving WIP.".to_string();
        return false;
    }
    if app.day_night_merge_job.is_some() {
        app.status_message =
            "Wait for the day/night variant merge to finish before saving WIP.".to_string();
        return false;
    }
    if app.light_lod_job.is_some() {
        app.status_message = "Wait for Light LOD to finish before saving WIP.".to_string();
        return false;
    }
    if app.fracture_generation_job.is_some() {
        app.status_message =
            "Wait for background fracture generation to finish before saving WIP.".to_string();
        return false;
    }
    if app.dff_geometry_job.is_some() {
        app.status_message =
            "Wait for the background DFF geometry operation to finish before saving WIP."
                .to_string();
        return false;
    }
    apply_pending_inspector_edit_for_save(app);
    if let Err(err) = apply_pending_editing_dff_for_save(app) {
        set_save_log(app, "Save WIP failed", vec![err], true);
        return false;
    }
    if !app.pending_col_writes.is_empty() {
        app.status_message =
            "Save WIP stores map/light XML only. Save the resource or discard pending COL byte edits."
                .to_string();
        return false;
    }
    let wip_root = wip_root_path(&app.root);
    let mut errors = Vec::new();
    // Lay down staged DFF/TXD/COL replacements first. Vertex-light writeback
    // must read and update that newest DFF topology, and must be the final
    // writer for any DFF that appears in both sets.
    let copied_replacement_assets = match copy_replacement_assets_to_wip(app, &wip_root) {
        Ok(count) => count,
        Err(err) => {
            errors.push(err);
            0
        }
    };
    let mut flushed_vertex_light_assets = 0usize;
    if errors.is_empty() {
        match flush_pending_vertex_lighting(app, &wip_root) {
            Ok(count) => flushed_vertex_light_assets = count,
            Err(err) => errors.push(err),
        }
    }
    if let Err(mut err) = write_scene_files(app, &wip_root) {
        errors.append(&mut err);
    }
    if let Err(err) = seed_detached_eagle_scene(&app.root, &wip_root) {
        errors.push(err);
    }
    match live_scene_section_updates(
        &app.lights,
        &app.material_emitters,
        &app.material_classes,
        &app.safe_collisions,
        &app.shadow_casting,
    )
    .and_then(|updates| update_eagle_scene_sections(&wip_root, &updates))
    {
        Ok(()) => {}
        Err(err) => errors.push(err),
    }
    if let Err(err) = save_water_dat(&wip_water_dat_path(&app.root), &app.water_planes) {
        errors.push(err);
    }
    if let Err(err) = save_cull_system(&wip_root, &app.cull_zones, false) {
        errors.push(err);
    }
    if let Err(err) = fs::write(
        wip_root.join("README.txt"),
        "Light Mapper WIP snapshot. Normal Save promotes this state to the resource.\nGenerated replacement DFF/TXD/COL archives are stored in imgs/.\nwater.dat is stored here when water planes are edited.\n",
    ) {
        errors.push(format!("{}: {err}", wip_root.join("README.txt").display()));
    }
    if let Err(err) = save_wip_asset_deletes(&app.root, &app.pending_asset_deletes) {
        errors.push(err);
    }
    if errors.is_empty() {
        app.pending_vertex_light_meshes.clear();
        app.loaded_autosave = false;
        mark_saved_snapshot(app);
        app.status_message = format!(
            "Saved WIP snapshot for {}; wrote water.dat, {flushed_vertex_light_assets} vertex-light DFF(s), and stored {copied_replacement_assets} replacement asset archive(s).",
            ellipsize(app.root.to_string_lossy().as_ref(), 42)
        );
        set_save_log(
            app,
            "Save WIP completed",
            vec![app.status_message.clone()],
            false,
        );
        true
    } else {
        app.status_message = format!(
            "WIP save finished with {} error(s). Click status bar to view log.",
            errors.len()
        );
        set_save_log(app, "Save WIP failed", errors, true);
        false
    }
}

pub(super) struct AutosaveVertexMesh {
    pub(super) key: String,
    pub(super) mesh: RenderMesh,
    pub(super) options: DffWriteOptions,
}

pub(super) enum AutosaveEditingAsset {
    Dff {
        name: String,
        raw: RawMesh,
        boolean_box: Option<DffBooleanBox>,
    },
    Col {
        name: String,
        mesh: CollisionMesh,
        source_bytes: Vec<u8>,
        editing_shadow: bool,
        capsules: Vec<CollisionCapsule>,
        cuboids: Vec<CollisionCuboid>,
        embedded_source_dff_bytes: Option<Vec<u8>>,
    },
}

pub(super) struct AutosaveSnapshot {
    pub(super) root: PathBuf,
    pub(super) captured_at: SystemTime,
    pub(super) zones: Vec<String>,
    pub(super) map_documents: Vec<crate::resource::mta_maps::MapDocument>,
    pub(super) eagle_zone_offsets: EagleZoneOffsets,
    pub(super) placements: Vec<Placement>,
    pub(super) definitions: HashMap<String, Definition>,
    pub(super) readonly_definition_ids: HashSet<String>,
    pub(super) element_states: Vec<ElementState>,
    pub(super) lights: Vec<EditorLight>,
    pub(super) material_emitters: HashMap<String, MaterialEmitter>,
    pub(super) material_classes: TextureMaterialClasses,
    pub(super) safe_collisions: SafeCollisions,
    pub(super) shadow_casting: HashMap<String, bool>,
    pub(super) water_planes: Vec<WaterPlane>,
    pub(super) cull_zones: Vec<CullZone>,
    pub(super) replacement_assets: BTreeMap<String, (String, Vec<u8>)>,
    pub(super) editing_asset: Option<AutosaveEditingAsset>,
    pub(super) asset_deletes: HashSet<String>,
    pub(super) vertex_meshes: Vec<AutosaveVertexMesh>,
}

pub(crate) struct AutosaveResult {
    errors: Vec<String>,
    warnings: Vec<String>,
    flushed_vertex_light_assets: usize,
    copied_replacement_assets: usize,
}

pub(super) fn capture_autosave_snapshot(app: &AppState) -> AutosaveSnapshot {
    let mut replacement_assets = app.pending_replacement_assets.clone();
    for (key, bytes) in &app.editing.modified_entries {
        if app.editing.deleted_entries.contains(key) || asset_ext(key).is_none() {
            continue;
        }
        let name = app
            .editing
            .rows
            .iter()
            .find(|row| lower(&row.entry.name) == *key)
            .map(|row| row.entry.name.clone())
            .unwrap_or_else(|| key.clone());
        let normalized = normalize_legacy_light_mapper_asset_name(&name);
        replacement_assets.insert(lower(&normalized), (normalized, bytes.clone()));
    }
    let vertex_meshes = capture_save_vertex_meshes(app);
    let editing_asset = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if dff.dirty => Some(AutosaveEditingAsset::Dff {
            name: dff.name.clone(),
            raw: dff.raw.clone(),
            boolean_box: dff.boolean_box,
        }),
        Some(EditingAsset::Col(col)) if col.dirty => Some(AutosaveEditingAsset::Col {
            name: col.name.clone(),
            mesh: col.mesh.clone(),
            source_bytes: col.bytes.clone(),
            editing_shadow: col.editing_shadow,
            capsules: col.capsules.clone(),
            cuboids: col.cuboids.clone(),
            embedded_source_dff_bytes: col.embedded_source_dff_bytes.clone(),
        }),
        _ => None,
    };
    AutosaveSnapshot {
        root: app.root.clone(),
        captured_at: SystemTime::now(),
        zones: app.zones.clone(),
        map_documents: app.map_documents.clone(),
        eagle_zone_offsets: app.eagle_zone_offsets,
        placements: app.placements.clone(),
        definitions: app.definitions.clone(),
        readonly_definition_ids: app.readonly_definition_ids.clone(),
        element_states: app.element_states.clone(),
        lights: app.lights.clone(),
        material_emitters: app.material_emitters.clone(),
        material_classes: app.material_classes.clone(),
        safe_collisions: app.safe_collisions.clone(),
        shadow_casting: app.shadow_casting.clone(),
        water_planes: app.water_planes.clone(),
        cull_zones: app.cull_zones.clone(),
        replacement_assets,
        editing_asset,
        asset_deletes: app.pending_asset_deletes.clone(),
        vertex_meshes,
    }
}

pub(super) fn serialize_autosave_editing_asset(
    asset: AutosaveEditingAsset,
) -> Result<(String, Vec<u8>), String> {
    match asset {
        AutosaveEditingAsset::Dff {
            name,
            mut raw,
            boolean_box,
        } => {
            let frame = Path::new(&name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("model");
            if !raw_mesh_is_safe_for_hierarchy_rewrite(&raw, frame) {
                return Err(format!(
                    "Could not autosave {name}: its frame/component hierarchy cannot be preserved by the normalized writer"
                ));
            }
            if let Some(cutter) = boolean_box {
                let removed = apply_dff_boolean_box(&mut raw, cutter);
                if removed > 0 {
                    for breakable in raw
                        .components
                        .iter_mut()
                        .filter_map(|component| component.breakable.as_mut())
                    {
                        breakable.stale = true;
                    }
                    compact_raw_vertices(&mut raw);
                    recalc_raw_normals(&mut raw);
                }
            }
            write_normalized_dff(&raw, frame)
                .map(|bytes| (name, bytes))
                .map_err(|err| format!("Could not autosave DFF: {err}"))
        }
        AutosaveEditingAsset::Col {
            name,
            mut mesh,
            source_bytes,
            editing_shadow,
            capsules,
            cuboids,
            embedded_source_dff_bytes,
        } => {
            if editing_shadow {
                std::mem::swap(&mut mesh.vertices, &mut mesh.shadow_vertices);
                std::mem::swap(&mut mesh.faces, &mut mesh.shadow_faces);
                mesh.bounds = bounds_from_vertices(&mesh.vertices);
            }
            let mut capsules = valid_capsules_for_mesh(&mut mesh, capsules);
            let mut cuboids = valid_cuboids_for_mesh(&mut mesh, cuboids);
            sync_generated_primitive_face_ranges(&mesh, &mut capsules, &mut cuboids)
                .map_err(|err| format!("Could not autosave COL {name}: {err}"))?;
            if !mesh.shadow_faces.is_empty() {
                snap_shadow_vertices_to_col_grid(&mut mesh.shadow_vertices)
                    .and_then(|_| {
                        orient_closed_shadow_components(
                            &mesh.shadow_vertices,
                            &mut mesh.shadow_faces,
                        )
                        .map(|_| ())
                    })
                    .map_err(|err| format!("Could not autosave COL {name}: {err}"))?;
            }
            let template = col_write_template(&source_bytes, &name);
            let mut col_bytes = write_col_mesh_from_template(&template, &mesh)
                .map_err(|err| format!("Could not autosave COL {name}: {err}"))?;
            set_col_model_names_from_entry(&mut col_bytes, &name);
            let bytes = if let Some(dff_bytes) = embedded_source_dff_bytes {
                replace_embedded_vehicle_collision(&dff_bytes, &col_bytes).map_err(|err| {
                    format!("Could not autosave embedded vehicle COL in {name}: {err}")
                })?
            } else {
                col_bytes
            };
            Ok((name, bytes))
        }
    }
}

pub(super) fn write_autosave_snapshot(mut snapshot: AutosaveSnapshot) -> AutosaveResult {
    let autosave_root = autosave_root_path(&snapshot.root);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if let Some(asset) = snapshot.editing_asset.take() {
        match serialize_autosave_editing_asset(asset) {
            Ok((name, bytes)) => {
                let normalized = normalize_legacy_light_mapper_asset_name(&name);
                snapshot
                    .replacement_assets
                    .insert(lower(&normalized), (normalized, bytes));
            }
            Err(err) => errors.push(err),
        }
    }
    let meta_path = autosave_meta_path(&snapshot.root);
    // The metadata file is the snapshot commit marker. Remove the previous
    // marker before touching any payload so a crash or partial write cannot
    // advertise a mixed-generation autosave as complete.
    if meta_path.exists()
        && let Err(err) = fs::remove_file(&meta_path)
    {
        return AutosaveResult {
            errors: vec![format!("Could not clear {}: {err}", meta_path.display())],
            warnings,
            flushed_vertex_light_assets: 0,
            copied_replacement_assets: 0,
        };
    }
    if let Err(mut scene_errors) = write_scene_files_data(
        &snapshot.zones,
        &snapshot.map_documents,
        snapshot.eagle_zone_offsets,
        &snapshot.placements,
        &snapshot.definitions,
        &snapshot.readonly_definition_ids,
        &snapshot.element_states,
        &autosave_root,
    ) {
        errors.append(&mut scene_errors);
    }
    if let Err(err) = seed_detached_eagle_scene(&snapshot.root, &autosave_root) {
        errors.push(err);
    }
    match live_scene_section_updates(
        &snapshot.lights,
        &snapshot.material_emitters,
        &snapshot.material_classes,
        &snapshot.safe_collisions,
        &snapshot.shadow_casting,
    )
    .and_then(|updates| update_eagle_scene_sections(&autosave_root, &updates))
    {
        Ok(()) => {}
        Err(err) => errors.push(err),
    }
    if let Err(err) = save_water_dat(
        &autosave_water_dat_path(&snapshot.root),
        &snapshot.water_planes,
    ) {
        errors.push(err);
    }
    if let Err(err) = save_cull_system(&autosave_root, &snapshot.cull_zones, false) {
        errors.push(err);
    }
    let copied_replacement_assets = match pending_replacement_entries_from_parts(
        &snapshot.root,
        &snapshot.replacement_assets,
    ) {
        Ok(entries) => {
            let count = entries.len();
            let img_dir = autosave_root.join("imgs");
            match fs::create_dir_all(&img_dir)
                .map_err(|err| format!("{}: {err}", img_dir.display()))
                .and_then(|_| write_img_archive(&img_dir.join(REPLACEMENT_IMG), &entries))
            {
                // Writing an empty archive is intentional: it prevents stale
                // replacements from an older autosave from becoming the
                // topology source for this snapshot's vertex-light writeback.
                Ok(()) => count,
                Err(err) => {
                    errors.push(err);
                    0
                }
            }
        }
        Err(err) => {
            errors.push(err);
            0
        }
    };
    // The replacement snapshot is the source topology for dirty runtime
    // meshes. Apply vertex colors after writing it so writeback both reads the
    // newest DFF and remains the final update to the autosave archive.
    let flushed_vertex_light_assets = if errors.is_empty() {
        match write_vertex_lighting_meshes_resilient(
            &snapshot.root,
            &autosave_root,
            snapshot
                .vertex_meshes
                .iter()
                .map(|vertex| (vertex.key.as_str(), &vertex.mesh, vertex.options)),
        ) {
            Ok(outcome) => {
                warnings.extend(outcome.warnings);
                outcome.written
            }
            Err(err) => {
                errors.push(err);
                0
            }
        }
    } else {
        0
    };
    let readme_path = autosave_root.join("README.txt");
    if let Err(err) = fs::write(
        &readme_path,
        "Eagle Editor autosave snapshot. Restore prompts use this only when it is newer than the saved resource or WIP snapshot.\nNormal Save and Save WIP never write here.\nGenerated replacement DFF/TXD/COL archives are stored in imgs/.\n",
    ) {
        errors.push(format!("{}: {err}", readme_path.display()));
    }
    if let Err(err) = save_autosave_asset_deletes(&snapshot.root, &snapshot.asset_deletes) {
        errors.push(err);
    }
    let captured_since_epoch = snapshot
        .captured_at
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let meta = format!(
        "root={}\nunix_seconds={}\nunix_millis={}\n",
        snapshot.root.display(),
        captured_since_epoch.as_secs(),
        captured_since_epoch.as_millis()
    );
    if errors.is_empty() {
        let temporary = meta_path.with_extension(format!("tmp.{}", std::process::id()));
        match fs::write(&temporary, meta)
            .map_err(|err| format!("{}: {err}", temporary.display()))
            .and_then(|_| {
                fs::rename(&temporary, &meta_path)
                    .map_err(|err| format!("{}: {err}", meta_path.display()))
            }) {
            Ok(()) => {}
            Err(err) => {
                let _ = fs::remove_file(&temporary);
                errors.push(err);
            }
        }
    }
    AutosaveResult {
        errors,
        warnings,
        flushed_vertex_light_assets,
        copied_replacement_assets,
    }
}

pub(super) fn poll_autosave(app: &mut AppState) -> bool {
    let Some(rx) = app.autosave_rx.take() else {
        return false;
    };
    match rx.try_recv() {
        Ok(result) => {
            app.autosave_next_at = get_time() + AUTOSAVE_INTERVAL_SECONDS;
            if result.errors.is_empty() {
                let warning_count = result.warnings.len();
                app.status_message = format!(
                    "Autosaved {}; wrote water.dat, {} vertex-light DFF(s), and stored {} replacement asset archive(s).",
                    ellipsize(app.root.to_string_lossy().as_ref(), 42),
                    result.flushed_vertex_light_assets,
                    result.copied_replacement_assets
                );
                if warning_count > 0 {
                    app.status_message.push_str(&format!(
                        " Completed with {warning_count} vertex-light warning(s); click the status bar for details."
                    ));
                    let mut log = vec![app.status_message.clone()];
                    log.extend(result.warnings);
                    set_save_log(app, "Autosave completed with warnings", log, false);
                }
            } else {
                // A failed snapshot did not make the captured dirty state
                // recoverable. Clear its baseline so the next interval retries.
                app.autosave_dirty_snapshot = None;
                app.status_message = format!(
                    "Autosave failed with {} error(s). Click status bar to view log.",
                    result.errors.len()
                );
                let mut log = result.errors;
                log.extend(result.warnings);
                set_save_log(app, "Autosave failed", log, true);
            }
            false
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.autosave_rx = Some(rx);
            true
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.autosave_dirty_snapshot = None;
            app.autosave_next_at = get_time() + AUTOSAVE_INTERVAL_SECONDS;
            app.status_message = "Autosave worker stopped unexpectedly.".to_string();
            false
        }
    }
}

pub(super) fn cleanup_autosaves(root: &Path) -> Result<bool, String> {
    let autosave_dir = root.join(".eagle_autosave");
    if !autosave_dir.exists() {
        return Ok(false);
    }
    fs::remove_dir_all(&autosave_dir)
        .map(|_| true)
        .map_err(|err| format!("Could not remove {}: {err}", autosave_dir.display()))
}

/// A completed resource save contains every change captured by any older
/// autosave.  Removing only the commit marker keeps the old recovery files
/// available for diagnostics while making them ineligible for restoration.
pub(super) fn invalidate_autosave_after_resource_save(root: &Path) -> Result<bool, String> {
    let marker = autosave_meta_path(root);
    if !marker.is_file() {
        return Ok(false);
    }
    fs::remove_file(&marker).map(|()| true).map_err(|err| {
        format!(
            "Could not clear obsolete autosave marker {}: {err}",
            marker.display()
        )
    })
}

pub(super) fn poll_autosave_cleanup(app: &mut AppState) -> bool {
    let Some(rx) = app.autosave_cleanup_rx.take() else {
        return false;
    };
    match rx.try_recv() {
        Ok(Ok(removed)) => {
            // With the on-disk baseline gone, any still-dirty project state
            // must be eligible for a fresh autosave at a later interval.
            app.autosave_dirty_snapshot = None;
            app.autosave_next_at = get_time() + AUTOSAVE_INTERVAL_SECONDS;
            app.status_message = if removed {
                "Cleaned up autosaves for this project.".to_string()
            } else {
                "No autosaves were present for this project.".to_string()
            };
            false
        }
        Ok(Err(err)) => {
            app.status_message = err.clone();
            set_save_log(app, "Autosave cleanup failed", vec![err], true);
            false
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.autosave_cleanup_rx = Some(rx);
            true
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "Autosave cleanup worker stopped unexpectedly.".to_string();
            false
        }
    }
}

pub(crate) fn request_autosave_cleanup(app: &mut AppState) {
    if app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.editing.merge_rx.is_some()
        || app.editing.merge_apply_job.is_some()
        || app.vehicle_browser.collision_copy_rx.is_some()
    {
        app.status_message =
            "Wait for the active save or autosave job before cleaning autosaves.".to_string();
        return;
    }
    let root = app.root.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = cleanup_autosaves(&root);
        let _ = tx.send(result);
    });
    app.autosave_cleanup_rx = Some(rx);
    app.status_message = "Cleaning up autosaves in the background...".to_string();
}

pub(super) fn modified_time(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

pub(super) fn max_time(a: Option<SystemTime>, b: Option<SystemTime>) -> Option<SystemTime> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub(super) fn latest_modified_under(path: &Path) -> Option<SystemTime> {
    if path.is_file() {
        return modified_time(path);
    }
    if !path.is_dir() {
        return None;
    }
    let mut latest = modified_time(path);
    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
    {
        latest = max_time(latest, modified_time(entry.path()));
    }
    latest
}

pub(crate) fn latest_saved_scene_time(root: &Path) -> Option<SystemTime> {
    let mut latest = None;
    for path in [
        root.join("eagleZones.txt"),
        root.join("zones"),
        eagle_scene_path(root),
        // Compatibility until the first verified Resource Save migration.
        light_list_path(root),
        water_dat_path(root),
        cull_map_path(root),
        wip_root_path(root),
    ] {
        latest = max_time(latest, latest_modified_under(&path));
    }
    latest
}

pub(crate) fn autosave_scene_time(root: &Path) -> Option<SystemTime> {
    let meta = autosave_meta_path(root);
    fs::read_to_string(&meta).ok().and_then(|text| {
        text.lines()
            .find_map(|line| line.strip_prefix("unix_millis="))
            .and_then(|value| value.parse::<u64>().ok())
            .map(|millis| SystemTime::UNIX_EPOCH + Duration::from_millis(millis))
    })
}

pub(crate) fn autosave_is_newer_than_saved(root: &Path) -> bool {
    let autosave_root = autosave_root_path(root);
    if !autosave_root.join("eagleZones.txt").is_file() || !autosave_root.join("zones").is_dir() {
        return false;
    }
    let Some(autosave_time) = autosave_scene_time(root) else {
        return false;
    };
    match latest_saved_scene_time(root) {
        Some(saved_time) => autosave_time > saved_time + Duration::from_secs(1),
        None => true,
    }
}

pub(crate) fn maybe_prompt_autosave_restore(app: &mut AppState) {
    if app.loaded_autosave || app.autosave_restore_prompted || app.confirm_dialog.is_some() {
        return;
    }
    app.autosave_restore_prompted = true;
    if !autosave_is_newer_than_saved(&app.root) {
        return;
    }
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::RestoreAutosave(app.root.clone()),
        title: "Recovery Copy Available".to_string(),
        body: "A recovery copy is available with unsaved changes made after the resource was last saved.".to_string(),
        detail: "Open it to review the changes without altering the saved resource. Use Save to apply them, or Save WIP to keep the recovery copy separately.".to_string(),
        primary_label: "Open Recovery Copy".to_string(),
        secondary_label: Some("Keep Saved Version".to_string()),
        secondary_action: Some(ConfirmAction::DismissAutosave),
    });
}

pub(crate) fn update_autosave(app: &mut AppState) {
    if app.options.launch_mode == LaunchMode::DefaultMap {
        return;
    }
    // Player and vehicle preview meshes are bundled runtime assets, not project
    // DFFs. Older bake paths could queue them and keep autosave permanently dirty.
    app.pending_vertex_light_meshes
        .retain(|key| !is_simulation_mesh_key(key));
    if poll_autosave_cleanup(app) {
        return;
    }
    if poll_autosave(app) {
        return;
    }
    if get_time() < app.autosave_next_at {
        return;
    }
    if !has_unautosaved_changes(app) {
        app.autosave_next_at = get_time() + AUTOSAVE_INTERVAL_SECONDS;
        return;
    }
    if app.load_job.is_some()
        || app.manual_save_job.is_some()
        || app.inspector_edit.is_some()
        || app.group_rename.is_some()
        || app.outliner_search_active
        || app.asset_browser.search_active
        || app.confirm_dialog.is_some()
        || app.save_as_dialog.is_some()
        || app.load_dialog.is_some()
        || app.preferences_dialog.is_some()
        || app.dff_picker_rx.is_some()
        || app.dff_repair_rx.is_some()
        || app.editing.save_rx.is_some()
        || app.editing.merge_rx.is_some()
        || app.editing.merge_apply_job.is_some()
        || app.editing.txd_import_rx.is_some()
        || app.editing.dff_texture_replace_rx.is_some()
        || app.editing.txd_refresh_job.is_some()
        || app.dff_prelight_import_dialog.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.purge_unused_job.is_some()
        || app.img_archive_rebalance_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.corona_generation_job.is_some()
        || app.day_night_merge_job.is_some()
        || app.light_lod_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.dff_geometry_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
        || app.instance_lod_removal_job.is_some()
        || app.water_texture_conversion_job.is_some()
        || app.preview_world_uv_job.is_some()
        || app.bake_job.is_some()
        || app.vehicle_browser.collision_copy_rx.is_some()
    {
        return;
    }
    let snapshot = capture_autosave_snapshot(app);
    // This is the autosave-clean baseline for the exact data handed to the
    // worker. Edits made after capture compare different and stay dirty.
    app.autosave_dirty_snapshot = Some(autosave_dirty_snapshot(app));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = write_autosave_snapshot(snapshot);
        let _ = tx.send(result);
    });
    app.autosave_rx = Some(rx);
    app.autosave_next_at = get_time() + AUTOSAVE_INTERVAL_SECONDS;
    app.status_message = "Autosaving in the background...".to_string();
}

pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path, errors: &mut Vec<String>) {
    if let Err(err) = fs::create_dir_all(dst) {
        errors.push(format!("{}: {err}", dst.display()));
        return;
    }
    let Ok(items) = fs::read_dir(src) else {
        errors.push(format!("{}: failed to read directory", src.display()));
        return;
    };
    for item in items.filter_map(Result::ok) {
        let src_path = item.path();
        let dst_path = dst.join(item.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path, errors);
        } else if let Err(err) = fs::copy(&src_path, &dst_path) {
            errors.push(format!(
                "{} -> {}: {err}",
                src_path.display(),
                dst_path.display()
            ));
        }
    }
}

pub(crate) fn copy_resource_shell(src_root: &Path, dst_root: &Path) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if let Err(err) = fs::create_dir_all(dst_root) {
        return Err(vec![format!("{}: {err}", dst_root.display())]);
    }
    for file in [
        "meta.xml",
        "eagleZones.txt",
        EAGLE_SCENE_FILE,
        "Light_Emitters.json",
        "Shadow_Casters.json",
        "Collision_Capsules.json",
        "Collision_Cuboids.json",
        "eagleMaterialClasses.json",
        "eagleSafeCollisions.json",
        "Light_List.xml",
        "water.dat",
        CULL_CLIENT_FILE,
    ] {
        let src = src_root.join(file);
        if src.exists() {
            let dst = dst_root.join(file);
            if let Err(err) = fs::copy(&src, &dst) {
                errors.push(format!("{} -> {}: {err}", src.display(), dst.display()));
            }
        }
    }
    if let Ok(entries) = fs::read_dir(src_root) {
        for entry in entries.filter_map(Result::ok) {
            let src = entry.path();
            if !src.is_file() {
                continue;
            }
            let Some(ext) = src.extension().and_then(|value| value.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("map") && !ext.eq_ignore_ascii_case("definition") {
                continue;
            }
            let dst = dst_root.join(entry.file_name());
            if let Err(err) = fs::copy(&src, &dst) {
                errors.push(format!("{} -> {}: {err}", src.display(), dst.display()));
            }
        }
    }
    for dir in ["textures", "imgs", "zones"] {
        let src = src_root.join(dir);
        if src.is_dir() {
            copy_dir_recursive(&src, &dst_root.join(dir), &mut errors);
        }
    }
    if errors.is_empty() {
        if let Err(err) = repair_dff_archive_bounds_in_root(dst_root) {
            errors.push(err);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub(super) fn update_save_as_meta_root(root: &Path) -> Result<(), String> {
    let meta_path = root.join("meta.xml");
    // Map resources may carry gamemode declarations and map dimensions.
    // Keep their metadata intact, including alternative loading scripts.
    if !crate::resource::mta_maps::registered_paths(root).is_empty() && meta_path.is_file() {
        return Ok(());
    }
    let meta = fs::read_to_string(&meta_path).unwrap_or_default();
    let mut info_lines = Vec::new();
    let mut file_lines = Vec::new();
    let mut zone_wildcard_lines = Vec::new();
    let mut script_lines = Vec::new();
    for line in meta.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("<info") {
            info_lines.push(trimmed.to_string());
        } else if trimmed.starts_with("<script") {
            script_lines.push(trimmed.to_string());
        } else if trimmed.starts_with("<file")
            && (trimmed.contains("src=\"zones/*/*.map\"")
                || trimmed.contains("src=\"zones/*/*.definition\""))
        {
            if !zone_wildcard_lines.iter().any(|line| line == trimmed) {
                zone_wildcard_lines.push(trimmed.to_string());
            }
        } else if trimmed.starts_with("<file") && !trimmed.contains("src=\"zones/") {
            file_lines.push(trimmed.to_string());
        }
    }
    if info_lines.is_empty() {
        info_lines.push(
            "<info type=\"script\" name=\"MTA:SA Eagle Edit\" author=\"MTA:SA Eagle Edit\" description=\"Map edited with MTA:SA Eagle Edit\" version=\"1.0\"/>"
                .to_string(),
        );
    }
    if file_lines.is_empty() {
        file_lines.push("<file src=\"textures/textures.txd\" type=\"client\" />".to_string());
        file_lines.push("<file src=\"eagleZones.txt\" type=\"client\" />".to_string());
        file_lines.push("<file src=\"water.dat\" type=\"client\" />".to_string());
        file_lines.push("<file src=\"imgs/*.img\" type=\"client\" />".to_string());
    }
    if !file_lines
        .iter()
        .any(|line| line.contains("src=\"water.dat\""))
    {
        file_lines.push("<file src=\"water.dat\" type=\"client\" />".to_string());
    }
    if root.join(CULL_MAP_FILE).is_file()
        && !file_lines
            .iter()
            .any(|line| line.contains("src=\"cull.map\""))
    {
        file_lines.push("<file src=\"cull.map\" type=\"client\" />".to_string());
    }
    if root.join(CULL_CLIENT_FILE).is_file()
        && !script_lines
            .iter()
            .any(|line| line.contains("src=\"eagle_cull.lua\""))
    {
        script_lines.push("<script src=\"eagle_cull.lua\" type=\"client\" />".to_string());
    }
    if !zone_wildcard_lines
        .iter()
        .any(|line| line.contains("src=\"zones/*/*.definition\""))
    {
        zone_wildcard_lines
            .push("<file src=\"zones/*/*.definition\" type=\"client\" />".to_string());
    }
    if !zone_wildcard_lines
        .iter()
        .any(|line| line.contains("src=\"zones/*/*.map\""))
    {
        zone_wildcard_lines.push("<file src=\"zones/*/*.map\" type=\"client\" />".to_string());
    }

    let mut out = String::from("<meta>\n");
    for line in info_lines {
        out.push_str("    ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push('\n');
    for line in file_lines
        .iter()
        .filter(|line| !line.contains("imgs/*.img"))
    {
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    for line in script_lines {
        out.push_str("    ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push('\n');
    for line in zone_wildcard_lines {
        out.push_str("    ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push('\n');
    for line in file_lines.iter().filter(|line| line.contains("imgs/*.img")) {
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("\n</meta>\n");
    write_file_atomic(&meta_path, out).map_err(|err| format!("{}: {err}", meta_path.display()))
}

#[allow(dead_code)]
pub(crate) fn update_save_as_meta(_app: &AppState, root: &Path) -> Result<(), String> {
    update_save_as_meta_root(root)
}
