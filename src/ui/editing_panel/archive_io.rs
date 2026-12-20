use super::*;

pub(crate) fn open_external_editing_img_picker(app: &mut AppState) {
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("imgs");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = "Choose an external IMG archive...".to_string();
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingOpenImg,
            choose_editing_img_open_path(start_dir),
        ));
    });
}

pub(crate) fn open_editing_merge_img_picker(app: &mut AppState) {
    if app.editing.img_path.is_none() {
        app.status_message = "Open the destination IMG before merging another archive".to_string();
        return;
    }
    drain_text_input();
    if app.dff_picker_rx.is_some()
        || app.editing.merge_rx.is_some()
        || app.editing.merge_apply_job.is_some()
        || app.editing.save_rx.is_some()
    {
        app.status_message = "An IMG file operation is already running".to_string();
        return;
    }
    let start_dir = app.root.join("imgs");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = "Choose an external IMG to merge...".to_string();
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingMergeImg,
            choose_editing_merge_img_path(start_dir),
        ));
    });
}

pub(super) fn load_editing_img_merge_plan(
    source_path: PathBuf,
    existing_keys: BTreeSet<String>,
) -> Result<EditingImgMergePlan, String> {
    let mut file = fs::File::open(&source_path)
        .map_err(|err| format!("Could not open {}: {err}", source_path.display()))?;
    let mut header = [0u8; 8];
    if file.read_exact(&mut header).is_err() || &header[..4] != b"VER2" {
        return Err(format!(
            "{} is not a supported VER2 IMG archive",
            source_path.display()
        ));
    }
    let parsed = parse_img(&source_path);
    if parsed.is_empty() {
        return Err(format!(
            "{} contains no readable IMG entries",
            source_path.display()
        ));
    }
    let mut seen = BTreeSet::new();
    let mut entries = Vec::with_capacity(parsed.len());
    let mut matching_entries = 0usize;
    for entry in parsed {
        let key = editing_key(&entry.name);
        if !seen.insert(key.clone()) {
            return Err(format!(
                "{} contains the duplicate entry name {}",
                source_path.display(),
                entry.name
            ));
        }
        let mut bytes = read_img_entry_from(&mut file, &entry);
        if bytes.len() != entry.size as usize {
            return Err(format!(
                "Could not read source IMG entry {} completely: expected {} bytes, got {}",
                entry.name,
                entry.size,
                bytes.len()
            ));
        }
        bytes.truncate(replacement_entry_len(&entry.name, &bytes));
        let matches_existing = existing_keys.contains(&key);
        matching_entries += usize::from(matches_existing);
        entries.push(EditingImgMergeEntry {
            name: entry.name,
            bytes,
            matches_existing,
        });
    }
    Ok(EditingImgMergePlan {
        source_path,
        entries,
        matching_entries,
    })
}

pub(crate) fn start_editing_img_merge_scan(app: &mut AppState, source_path: PathBuf) {
    let Some(target_path) = app.editing.img_path.as_ref() else {
        app.status_message = "Open the destination IMG before merging another archive".to_string();
        return;
    };
    if same_resource_path(target_path, &source_path) {
        app.status_message =
            "Choose a different IMG; an archive cannot be merged into itself".to_string();
        return;
    }
    if app.editing.merge_rx.is_some()
        || app.editing.merge_apply_job.is_some()
        || app.editing.save_rx.is_some()
    {
        app.status_message = "An IMG file operation is already running".to_string();
        return;
    }
    let existing_keys = app
        .editing
        .rows
        .iter()
        .map(|row| editing_key(&row.entry.name))
        .filter(|key| !app.editing.deleted_entries.contains(key))
        .collect::<BTreeSet<_>>();
    let (tx, rx) = mpsc::channel();
    app.editing.merge_rx = Some(rx);
    app.status_message = format!("Reading {} in the background...", source_path.display());
    thread::spawn(move || {
        let result = load_editing_img_merge_plan(source_path, existing_keys);
        let _ = tx.send(result);
    });
}

pub(crate) fn start_editing_img_merge_apply(
    app: &mut AppState,
    plan: Arc<EditingImgMergePlan>,
    overwrite_matching: bool,
) {
    let source_path = plan.source_path.clone();
    let total_entries = plan.entries.len();
    let entries = match Arc::try_unwrap(plan) {
        Ok(plan) => plan.entries.into(),
        Err(plan) => plan.entries.iter().cloned().collect(),
    };
    app.editing.merge_apply_job = Some(EditingImgMergeApplyJob {
        source_path,
        entries,
        overwrite_matching,
        total_entries,
        added: 0,
        replaced: 0,
        skipped: 0,
    });
    app.status_message = format!("Merging {total_entries} IMG entries...");
}

pub(crate) fn update_editing_img_merge(app: &mut AppState) {
    if let Some(rx) = app.editing.merge_rx.as_ref() {
        let result = match rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("IMG merge worker stopped unexpectedly".to_string()))
            }
        };
        if let Some(result) = result {
            app.editing.merge_rx = None;
            match result {
                Ok(plan) if plan.matching_entries > 0 => {
                    let matching = plan.matching_entries;
                    let new_entries = plan.entries.len().saturating_sub(matching);
                    let source_name = plan
                        .source_path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("the imported IMG")
                        .to_string();
                    let plan = Arc::new(plan);
                    app.confirm_dialog = Some(ConfirmDialog {
                        action: ConfirmAction::ApplyEditingImgMerge {
                            plan: Arc::clone(&plan),
                            overwrite_matching: true,
                        },
                        title: "Matching IMG Entries".to_string(),
                        body: format!(
                            "{source_name} has {matching} matching entr{} and {new_entries} new entr{}. Overwrite the matching items?",
                            if matching == 1 { "y" } else { "ies" },
                            if new_entries == 1 { "y" } else { "ies" },
                        ),
                        detail: "Overwrite Matches replaces same-name entries case-insensitively, including staged changes. Keep Existing imports only new names. Nothing is written until you use Write IMG.".to_string(),
                        primary_label: "Overwrite Matches".to_string(),
                        secondary_label: Some("Keep Existing".to_string()),
                        secondary_action: Some(ConfirmAction::ApplyEditingImgMerge {
                            plan,
                            overwrite_matching: false,
                        }),
                    });
                    app.status_message = "Choose how to handle matching IMG entries".to_string();
                }
                Ok(plan) => start_editing_img_merge_apply(app, Arc::new(plan), false),
                Err(err) => {
                    app.editing.message = format!("IMG merge failed: {err}");
                    app.status_message = app.editing.message.clone();
                }
            }
        }
    }

    let Some(mut job) = app.editing.merge_apply_job.take() else {
        return;
    };
    let frame_started = Instant::now();
    let mut applied = 0usize;
    while applied < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && (applied == 0 || frame_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET)
    {
        let Some(entry) = job.entries.pop_front() else {
            break;
        };
        applied += 1;
        if entry.matches_existing && !job.overwrite_matching {
            job.skipped += 1;
            continue;
        }
        if entry.matches_existing {
            let active_matches = app.editing.asset.as_ref().is_some_and(|asset| match asset {
                EditingAsset::Txd(txd) => txd.name.eq_ignore_ascii_case(&entry.name),
                EditingAsset::Dff(dff) => dff.name.eq_ignore_ascii_case(&entry.name),
                EditingAsset::Col(col) => col.name.eq_ignore_ascii_case(&entry.name),
            });
            if active_matches {
                app.editing.asset = None;
            }
            job.replaced += 1;
        } else {
            job.added += 1;
        }
        editing_stage_added_entry(
            &mut app.editing,
            job.source_path.clone(),
            &entry.name,
            entry.bytes,
        );
    }
    let processed = job
        .added
        .saturating_add(job.replaced)
        .saturating_add(job.skipped);
    if job.entries.is_empty() {
        let source_name = job
            .source_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("IMG");
        app.editing.message = format!(
            "Merged {source_name}: added {}, replaced {}, skipped {}. Use Write IMG to save.",
            job.added, job.replaced, job.skipped
        );
        app.status_message = app.editing.message.clone();
        invalidate_validation_cache(app);
    } else {
        app.status_message = format!("Merging IMG entries: {processed}/{}...", job.total_entries);
        app.editing.merge_apply_job = Some(job);
    }
}

pub(crate) fn open_editing_add_entry_picker(app: &mut AppState) {
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("imgs");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingAddEntry,
            choose_editing_asset_path(start_dir),
        ));
    });
}

pub(crate) fn open_editing_replace_entry_picker(app: &mut AppState) {
    let Some(row) = editing_selected_row(app) else {
        app.status_message = "Select an IMG entry before replacing".to_string();
        return;
    };
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let entry_name = row.entry.name.clone();
    let start_dir = app.root.join("imgs");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingReplaceEntry { entry_name },
            choose_editing_asset_path(start_dir),
        ));
    });
}

pub(crate) fn open_editing_extract_entry_picker(app: &mut AppState) {
    let Some(row) = editing_selected_row(app) else {
        app.status_message = "Select an IMG entry before extracting".to_string();
        return;
    };
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let entry_name = row.entry.name.clone();
    let default_path = app.root.join(&entry_name);
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingExtractEntry { entry_name },
            choose_editing_extract_path(default_path),
        ));
    });
}

pub(crate) fn open_editing_txd_texture_picker(app: &mut AppState, replace: bool) {
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_ref() else {
        return;
    };
    let entry_name = txd.name.clone();
    let texture_name = txd
        .textures
        .get(txd.selected)
        .map(|entry| entry.name.clone());
    if replace && texture_name.is_none() {
        app.status_message = "Select a texture before replacing".to_string();
        return;
    }
    drain_text_input();
    if app.dff_picker_rx.is_some() || app.editing.txd_source_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("txd_build");
    if !replace {
        let (tx, rx) = mpsc::channel();
        app.editing.txd_source_picker_rx = Some(rx);
        app.status_message = "Choose one or more PNG textures...".to_string();
        thread::spawn(move || {
            let result = choose_texture_image_paths(start_dir);
            let _ = tx.send(EditingTxdSourcePickerResult {
                entry_name,
                kind: EditingTxdSourcePickerKind::Files,
                result,
            });
        });
        return;
    }
    let kind = DffPickerKind::EditingTextureReplace {
        entry_name,
        texture_name: texture_name.unwrap(),
    };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((kind, choose_texture_image_path(start_dir)));
    });
}

pub(crate) fn open_editing_txd_folder_picker(app: &mut AppState) {
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_ref() else {
        return;
    };
    if app.dff_picker_rx.is_some() || app.editing.txd_source_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let entry_name = txd.name.clone();
    let start_dir = app.root.join("txd_build");
    let (tx, rx) = mpsc::channel();
    app.editing.txd_source_picker_rx = Some(rx);
    app.status_message = "Choose a folder of PNG textures...".to_string();
    thread::spawn(move || {
        let result = choose_editing_texture_folder(start_dir)
            .map(|folder| folder.map(|folder| texture_paths_in_folder(&folder)));
        let _ = tx.send(EditingTxdSourcePickerResult {
            entry_name,
            kind: EditingTxdSourcePickerKind::Folder,
            result,
        });
    });
}

pub(crate) fn texture_paths_in_folder(folder: &Path) -> Vec<PathBuf> {
    let mut paths = WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .collect::<Vec<_>>();
    paths.sort_by(|a, b| lower(&a.to_string_lossy()).cmp(&lower(&b.to_string_lossy())));
    paths
}

pub(crate) fn open_editing_txd_export_all_picker(app: &mut AppState) {
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_ref() else {
        return;
    };
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let entry_name = txd.name.clone();
    let start_dir = app.root.join("txd_export");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingTextureExportAll { entry_name },
            choose_editing_export_textures_dir(start_dir),
        ));
    });
}

pub(crate) fn open_dff_face_texture_picker(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    if dff.txd_context.is_none() {
        app.status_message = "This model has no resolved TXD to pick textures from".to_string();
        return;
    }
    if dff_selected_face_set(dff).is_empty() {
        app.status_message = "Select one or more DFF faces first".to_string();
        return;
    }
    populate_dff_texture_picker(app, false);
}

pub(crate) fn open_dff_material_texture_picker(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    if dff.txd_context.is_none() {
        app.status_message = "This model has no resolved TXD to pick textures from".to_string();
        return;
    }
    if dff.selected_material >= dff_material_slot_count(&dff.raw) {
        app.status_message = "Select a valid DFF material first".to_string();
        return;
    }
    populate_dff_texture_picker(app, true);
}

pub(crate) fn start_dff_face_texture_browse(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message = "This model has no resolved TXD to import textures into".to_string();
        return;
    };
    if dff_selected_face_set(dff).is_empty() {
        app.status_message = "Select one or more DFF faces first".to_string();
        return;
    }
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("txd_build");
    let kind = DffPickerKind::EditingFaceTextureImport { txd_name };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((kind, choose_texture_image_path(start_dir)));
    });
}

pub(crate) fn start_dff_material_texture_browse(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message = "This model has no resolved TXD to import textures into".to_string();
        return;
    };
    let material = dff.selected_material;
    if material >= dff_material_slot_count(&dff.raw) {
        app.status_message = "Select a valid DFF material first".to_string();
        return;
    }
    let dff_name = dff.name.clone();
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("txd_build");
    let kind = DffPickerKind::EditingMaterialTextureImport {
        txd_name,
        dff_name,
        material,
    };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((kind, choose_texture_image_path(start_dir)));
    });
}

pub(crate) fn start_dff_material_texture_replace_browse(
    app: &mut AppState,
    dff_name: &str,
    material: usize,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    if !dff.name.eq_ignore_ascii_case(dff_name) {
        app.status_message = "The selected DFF changed".to_string();
        return false;
    }
    if dff.read_only {
        app.status_message = "Preview-only GTA assets cannot be modified".to_string();
        return false;
    }
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message = "This model has no resolved TXD to replace textures in".to_string();
        return false;
    };
    let Some(texture_name) = dff
        .raw
        .material_textures
        .get(material)
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
    else {
        app.status_message = "The selected material has no texture to replace".to_string();
        return false;
    };
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return false;
    }
    let kind = DffPickerKind::EditingMaterialTextureReplace {
        txd_name,
        dff_name: dff.name.clone(),
        material,
        texture_name: texture_name.clone(),
    };
    let start_dir = load_last_dff_export_dir();
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = format!("Choose an image to replace '{texture_name}'...");
    thread::spawn(move || {
        let _ = tx.send((kind, choose_texture_image_path(start_dir)));
    });
    true
}

pub(crate) fn editing_add_entry_from_path(app: &mut AppState, path: PathBuf) {
    if app.editing.img_path.is_none() {
        app.status_message = "Open an IMG archive before adding entries".to_string();
        return;
    }
    let Some(name) = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
    else {
        app.status_message = "Selected file has no usable name".to_string();
        return;
    };
    let Ok(mut bytes) = fs::read(&path) else {
        app.status_message = format!("Could not read {}", path.display());
        return;
    };
    if name.to_ascii_lowercase().ends_with(".col") {
        set_col_model_names_from_entry(&mut bytes, &name);
    }
    if app
        .editing
        .rows
        .iter()
        .any(|row| row.entry.name.eq_ignore_ascii_case(&name))
    {
        app.status_message = format!("{name} already exists; use Replace instead");
        return;
    }
    let Some(img_path) = app.editing.img_path.clone() else {
        return;
    };
    let logical_size = replacement_entry_len(&name, &bytes);
    let entry = ImgEntry {
        img_path,
        name: name.clone(),
        offset: 0,
        size: bytes.len().min(u32::MAX as usize) as u32,
    };
    app.editing.rows.push(EditingImgRow {
        entry,
        logical_size,
    });
    app.editing
        .modified_entries
        .insert(editing_key(&name), bytes);
    app.editing.added_entries.insert(editing_key(&name));
    app.editing.message = format!("Staged add for {name}");
    app.status_message = app.editing.message.clone();
}

pub(crate) fn editing_replace_entry_from_path(
    app: &mut AppState,
    entry_name: String,
    path: PathBuf,
) {
    let Ok(mut bytes) = fs::read(&path) else {
        app.status_message = format!("Could not read {}", path.display());
        return;
    };
    if entry_name.to_ascii_lowercase().ends_with(".col") {
        set_col_model_names_from_entry(&mut bytes, &entry_name);
    }
    editing_stage_modified_entry(app, &entry_name, bytes);
    app.editing
        .deleted_entries
        .remove(&editing_key(&entry_name));
    app.editing.message = format!("Staged replacement for {entry_name}");
    app.status_message = app.editing.message.clone();
    if app.editing.asset.as_ref().is_some_and(|asset| match asset {
        EditingAsset::Txd(txd) => txd.name.eq_ignore_ascii_case(&entry_name),
        EditingAsset::Dff(dff) => dff.name.eq_ignore_ascii_case(&entry_name),
        EditingAsset::Col(col) => col.name.eq_ignore_ascii_case(&entry_name),
    }) {
        editing_open_selected_asset(app);
    }
}

pub(crate) fn editing_extract_entry_to_path(app: &mut AppState, entry_name: String, path: PathBuf) {
    let Some(row) = app
        .editing
        .rows
        .iter()
        .find(|row| row.entry.name.eq_ignore_ascii_case(&entry_name))
        .cloned()
    else {
        app.status_message = format!("{entry_name} is no longer in the open IMG");
        return;
    };
    let bytes = match editing_entry_bytes(app, &row) {
        Ok(bytes) => bytes,
        Err(err) => {
            app.status_message = err;
            return;
        }
    };
    if let Some(parent) = path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            app.status_message = format!("Could not create {}: {err}", parent.display());
            return;
        }
    }
    match fs::write(&path, bytes) {
        Ok(()) => app.status_message = format!("Extracted {entry_name} to {}", path.display()),
        Err(err) => app.status_message = format!("Could not extract {entry_name}: {err}"),
    }
}

pub(crate) fn editing_export_all_txd_textures(
    app: &mut AppState,
    entry_name: String,
    dir: PathBuf,
) {
    let Some(row) = app
        .editing
        .rows
        .iter()
        .find(|row| row.entry.name.eq_ignore_ascii_case(&entry_name))
        .cloned()
    else {
        app.status_message = format!("{entry_name} is no longer in the open IMG");
        return;
    };
    let bytes = match editing_entry_bytes(app, &row) {
        Ok(bytes) => bytes,
        Err(err) => {
            app.status_message = err;
            return;
        }
    };
    if let Err(err) = fs::create_dir_all(&dir) {
        app.status_message = format!("Could not create {}: {err}", dir.display());
        return;
    }

    let txd_name = asset_key(&entry_name, ".txd");
    let mut index = TxdTextureIndex::new();
    index_one_txd(
        &bytes,
        0,
        bytes.len(),
        Path::new("<editing>"),
        &txd_name,
        &mut index,
    );
    let mut exported = 0usize;
    let mut failed = 0usize;
    let mut used_names = HashSet::new();
    for (texture_name, textures) in &index {
        for texture in textures {
            if !texture.txd_name.eq_ignore_ascii_case(&txd_name) {
                continue;
            }
            let Some((width, height, rgba)) = decode_txd_texture_from_bytes(texture, &bytes) else {
                failed += 1;
                continue;
            };
            let path = unique_export_texture_path(&dir, texture_name, &mut used_names);
            match image::save_buffer(&path, &rgba, width, height, image::ColorType::Rgba8) {
                Ok(()) => exported += 1,
                Err(_) => failed += 1,
            }
        }
    }
    app.status_message = if failed == 0 {
        format!(
            "Exported {exported} texture(s) from {entry_name} to {}",
            dir.display()
        )
    } else {
        format!("Exported {exported} texture(s) from {entry_name}; {failed} failed")
    };
}

pub(crate) fn unique_export_texture_path(
    dir: &Path,
    texture_name: &str,
    used_names: &mut HashSet<String>,
) -> PathBuf {
    let file_name = export_texture_png_name(texture_name);
    let stem = Path::new(&file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("texture");
    let ext = Path::new(&file_name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("PNG");
    let mut index = 0usize;
    loop {
        let candidate = if index == 0 {
            file_name.clone()
        } else {
            format!("{stem}_{index}.{ext}")
        };
        if used_names.insert(candidate.to_ascii_lowercase()) {
            return dir.join(candidate);
        }
        index += 1;
    }
}

pub(crate) fn editing_import_texture_from_path(
    app: &mut AppState,
    entry_name: String,
    texture_name: Option<String>,
    path: PathBuf,
) {
    editing_import_textures_from_paths(app, entry_name, texture_name, vec![path]);
}

pub(crate) fn editing_import_textures_from_paths(
    app: &mut AppState,
    entry_name: String,
    texture_name: Option<String>,
    paths: Vec<PathBuf>,
) {
    let paths = paths
        .into_iter()
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    if paths.is_empty() {
        app.status_message = "No PNG textures were selected".to_string();
        return;
    }
    if texture_name.is_some() && paths.len() != 1 {
        app.status_message = "Replacing a texture requires exactly one image".to_string();
        return;
    }
    let target_texture = sanitize_texture_name(&texture_name.unwrap_or_else(|| {
        paths
            .last()
            .and_then(|path| path.file_stem())
            .and_then(|stem| stem.to_str())
            .unwrap_or("texture")
            .to_string()
    }));
    if app.editing.txd_import_rx.is_some()
        || app.editing.dff_texture_replace_rx.is_some()
        || app.editing.txd_refresh_job.is_some()
    {
        app.status_message = "Wait for the current TXD import to finish".to_string();
        return;
    }
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
    {
        app.status_message =
            "Texture import cannot start while another asset writer is running".to_string();
        return;
    }
    let Some(row) = app
        .editing
        .rows
        .iter()
        .find(|row| row.entry.name.eq_ignore_ascii_case(&entry_name))
        .cloned()
    else {
        app.status_message = format!("{entry_name} is no longer in the open IMG");
        return;
    };
    let bytes = match editing_entry_bytes(app, &row) {
        Ok(bytes) => bytes,
        Err(err) => {
            app.status_message = err;
            return;
        }
    };
    let txd_key = asset_key(&entry_name, ".txd");
    let linked_definition_ids = app
        .definitions
        .iter()
        .filter_map(|(id, definition)| {
            definition_txd_name_from_attrs(definition)
                .is_some_and(|name| asset_key(name, ".txd") == txd_key)
                .then(|| id.clone())
        })
        .collect::<Vec<_>>();
    let root = app.root.clone();
    let worker_entry_name = entry_name.clone();
    let worker_texture_name = target_texture.clone();
    let (tx, rx) = mpsc::channel();
    app.editing.txd_import_rx = Some(rx);
    let imported_count = paths.len();
    app.status_message =
        format!("Importing {imported_count} texture(s) into {entry_name} in the background...");
    thread::spawn(move || {
        let result = (|| {
            let mut updated = bytes;
            for path in &paths {
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("texture");
                let name = if paths.len() == 1 {
                    worker_texture_name.as_str()
                } else {
                    name
                };
                let native = imported_image_texture_native(path, name)?;
                updated = replace_or_append_texture_native_in_txd(updated, &native, name)?;
            }
            let wip_root = wip_root_path(&root);
            upsert_replacement_txd(&wip_root, &worker_entry_name, &updated)?;

            // Index the rewritten overlay archive on the worker. Rewriting one
            // member can move every other member, so all of its TXD offsets must
            // be refreshed together before linked meshes are recompiled.
            let replacement_img = wip_root.join("imgs").join(REPLACEMENT_IMG);
            let replacement_entries = parse_img(&replacement_img);
            let replacement_txd_names = replacement_entries
                .iter()
                .filter(|entry| lower(&entry.name).ends_with(".txd"))
                .map(|entry| asset_key(&entry.name, ".txd"))
                .collect::<HashSet<_>>();
            let mut indexed = TxdTextureIndex::new();
            index_txd_entries(&replacement_img, &replacement_entries, &mut indexed);
            let mut indexed_textures = indexed.into_iter().collect::<Vec<_>>();
            indexed_textures.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(EditingTxdImportOutput {
                updated,
                indexed_textures,
                replacement_txd_names,
            })
        })();
        let _ = tx.send(EditingTxdImportResult {
            entry_name: worker_entry_name,
            target_texture: worker_texture_name,
            imported_count,
            linked_definition_ids,
            result,
        });
    });
}

pub(crate) fn update_editing_txd_import(app: &mut AppState) {
    if let Some(rx) = app.editing.txd_source_picker_rx.as_ref() {
        let received = match rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                app.editing.txd_source_picker_rx = None;
                app.status_message = "Texture picker closed unexpectedly".to_string();
                return;
            }
        };
        if let Some(picked) = received {
            app.editing.txd_source_picker_rx = None;
            match picked.result {
                Ok(Some(paths)) if !paths.is_empty() => {
                    editing_import_textures_from_paths(app, picked.entry_name, None, paths)
                }
                Ok(_) => {
                    app.status_message = match picked.kind {
                        EditingTxdSourcePickerKind::Files => "Add textures cancelled".to_string(),
                        EditingTxdSourcePickerKind::Folder => {
                            "No PNG textures found in the selected folder".to_string()
                        }
                    }
                }
                Err(err) => app.status_message = format!("Texture picker failed: {err}"),
            }
        }
    }
    if let Some(rx) = app.editing.txd_import_rx.as_ref() {
        let received = match rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                app.editing.txd_import_rx = None;
                app.status_message = "TXD import worker stopped unexpectedly".to_string();
                return;
            }
        };
        if let Some(result) = received {
            app.editing.txd_import_rx = None;
            match result.result {
                Ok(output) => {
                    editing_stage_modified_entry(app, &result.entry_name, output.updated.clone());
                    let textures = txd_entries_from_bytes(&result.entry_name, &output.updated);
                    let selected = textures
                        .iter()
                        .position(|entry| entry.name.eq_ignore_ascii_case(&result.target_texture))
                        .unwrap_or(0);
                    app.editing.asset = Some(EditingAsset::Txd(EditingTxdState {
                        name: result.entry_name.clone(),
                        textures,
                        selected,
                        scroll: selected.saturating_sub(4) as f32,
                        search: String::new(),
                        search_cursor: 0,
                        search_anchor: None,
                        search_active: false,
                        category_filter: String::new(),
                        preview_texture: None,
                        preview_zoom: 1.0,
                        preview_pan: Vec2::ZERO,
                        preview_dragging: false,
                        preview_drag_last: Vec2::ZERO,
                        material_picker_open: false,
                        material_picker_search: String::new(),
                        material_picker_scroll: 0.0,
                        material_picker_scope: CollisionMaterialAssignmentScope::ExactTxd,
                    }));
                    editing_update_txd_preview(app);
                    let txd_name = asset_key(&result.entry_name, ".txd");
                    app.pending_txd_writes.insert(txd_name.clone());
                    app.loaded_wip = true;
                    app.editing.txd_refresh_job = Some(EditingTxdRefreshJob {
                        txd_name,
                        texture_name: result.target_texture,
                        indexed_textures: output.indexed_textures.into(),
                        replacement_txd_names: output.replacement_txd_names,
                        linked_definition_ids: result.linked_definition_ids.into(),
                        recompiled: 0,
                        index_complete: false,
                    });
                    invalidate_validation_cache(app);
                    app.status_message = format!(
                        "Staged {} texture(s) in {}; refreshing linked DFFs...",
                        result.imported_count, result.entry_name
                    );
                }
                Err(err) => app.status_message = format!("Could not update TXD: {err}"),
            }
        }
    }

    let Some(mut job) = app.editing.txd_refresh_job.take() else {
        return;
    };
    let frame_started = Instant::now();
    let mut applied = 0usize;
    while applied < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && frame_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET
    {
        let Some((texture_name, entries)) = job.indexed_textures.pop_front() else {
            break;
        };
        let indexed = app.txd_textures.entry(texture_name).or_default();
        indexed.retain(|entry| {
            !job.replacement_txd_names
                .contains(&asset_key(&entry.txd_name, ".txd"))
        });
        indexed.extend(entries);
        applied += 1;
    }
    if !job.indexed_textures.is_empty() {
        app.status_message = format!(
            "Refreshing TXD index ({} texture group(s) remaining)...",
            job.indexed_textures.len()
        );
        app.editing.txd_refresh_job = Some(job);
        return;
    }
    if !job.index_complete {
        invalidate_cached_txd_textures(app, &job.txd_name, Some(&job.texture_name));
        job.index_complete = true;
    }

    let mut recompiled_this_frame = 0usize;
    while recompiled_this_frame < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && frame_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET
    {
        let Some(definition_id) = job.linked_definition_ids.pop_front() else {
            break;
        };
        if recompile_definition_mesh(app, &definition_id) {
            job.recompiled += 1;
        }
        recompiled_this_frame += 1;
    }
    if !job.linked_definition_ids.is_empty() {
        app.status_message = format!(
            "Refreshing linked DFFs ({} definition(s) remaining)...",
            job.linked_definition_ids.len()
        );
        app.editing.txd_refresh_job = Some(job);
        return;
    }

    if job.recompiled > 0 {
        rebuild_render_cells(app);
    }
    refresh_editing_dff_preview(app);
    app.status_message = format!(
        "Staged texture '{}' in {}; refreshed {} linked definition(s)",
        job.texture_name, job.txd_name, job.recompiled
    );
}

pub(crate) fn editing_import_face_texture_from_path(
    app: &mut AppState,
    txd_name: String,
    path: PathBuf,
) {
    let texture_name = texture_name_from_path(&path);
    if texture_name.is_empty() {
        app.status_message = "Could not derive a texture name from the file".to_string();
        return;
    }
    let native = match imported_image_texture_native(&path, &texture_name) {
        Ok(native) => native,
        Err(err) => {
            app.status_message = format!("Could not import texture: {err}");
            return;
        }
    };
    let before = editing_history_snapshot(app);
    if let Err(err) = stage_texture_native_into_txd(app, &txd_name, &texture_name, &native) {
        app.status_message = format!("Could not stage texture into {txd_name}: {err}");
        return;
    }
    if reassign_selected_dff_faces_texture(app, &texture_name) {
        commit_editing_history(app, "Create DFF Material", before);
        app.status_message = format!(
            "Imported '{texture_name}' into {txd_name} and created a material for selected face(s)"
        );
    }
}

pub(crate) fn editing_import_material_texture_from_path(
    app: &mut AppState,
    txd_name: String,
    dff_name: String,
    material: usize,
    path: PathBuf,
) {
    let still_valid = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.name.eq_ignore_ascii_case(&dff_name)
                && dff.txd_context.as_ref().is_some_and(|current| current.eq_ignore_ascii_case(&txd_name))
                && material < dff_material_slot_count(&dff.raw)
    );
    if !still_valid {
        app.status_message =
            "The DFF or material changed while the texture browser was open".to_string();
        return;
    }
    let texture_name = texture_name_from_path(&path);
    if texture_name.is_empty() {
        app.status_message = "Could not derive a texture name from the file".to_string();
        return;
    }
    let native = match imported_image_texture_native(&path, &texture_name) {
        Ok(native) => native,
        Err(error) => {
            app.status_message = format!("Could not import texture: {error}");
            return;
        }
    };
    let before = editing_history_snapshot(app);
    if let Err(error) = stage_texture_native_into_txd(app, &txd_name, &texture_name, &native) {
        app.status_message = format!("Could not stage texture into {txd_name}: {error}");
        return;
    }
    let material_changed =
        editing_set_dff_material_texture(app, Some(&dff_name), material, &texture_name);
    commit_editing_history(app, "Set DFF Material Texture", before);
    app.status_message = if material_changed {
        format!("Imported '{texture_name}' into {txd_name} and set material #{material:02}")
    } else {
        format!("Imported updated texture '{texture_name}' into {txd_name}")
    };
}

pub(crate) fn editing_replace_material_texture_from_path(
    app: &mut AppState,
    txd_name: String,
    dff_name: String,
    material: usize,
    texture_name: String,
    path: PathBuf,
) {
    let still_valid = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if !dff.read_only
                && dff.name.eq_ignore_ascii_case(&dff_name)
                && dff.txd_context.as_ref().is_some_and(|current| current.eq_ignore_ascii_case(&txd_name))
                && dff.raw.material_textures.get(material).is_some_and(|current| current.eq_ignore_ascii_case(&texture_name))
    );
    if !still_valid {
        app.status_message =
            "The DFF, material, or texture changed while the browser was open".to_string();
        return;
    }
    if app.editing.txd_import_rx.is_some()
        || app.editing.dff_texture_replace_rx.is_some()
        || app.editing.txd_refresh_job.is_some()
    {
        app.status_message = "Wait for the current TXD update to finish".to_string();
        return;
    }
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
    {
        app.status_message =
            "Texture replacement cannot start while another asset writer is running".to_string();
        return;
    }
    let Some(destination) = find_txd_entry_for_app(app, &txd_name) else {
        app.status_message = format!("Could not locate destination TXD {txd_name}");
        return;
    };
    let linked_definition_ids = app
        .definitions
        .iter()
        .filter_map(|(id, definition)| {
            definition_txd_name_from_attrs(definition)
                .is_some_and(|name| asset_key(name, ".txd") == asset_key(&txd_name, ".txd"))
                .then(|| id.clone())
        })
        .collect::<Vec<_>>();
    let root = app.root.clone();
    let worker_txd_name = asset_key(&txd_name, ".txd");
    let worker_dff_name = dff_name.clone();
    let worker_texture_name = texture_name.clone();
    let worker_path = path.clone();
    let (tx, rx) = mpsc::channel();
    app.editing.dff_texture_replace_rx = Some(rx);
    app.status_message = format!("Replacing '{texture_name}' in {txd_name} in the background...");
    thread::spawn(move || {
        let result = (|| {
            let bytes = read_txd_entry_bytes(&destination);
            let native = imported_image_texture_native(&worker_path, &worker_texture_name)?;
            let updated =
                replace_or_append_texture_native_in_txd(bytes, &native, &worker_texture_name)?;
            let wip_root = wip_root_path(&root);
            upsert_replacement_txd(&wip_root, &worker_txd_name, &updated)?;

            let replacement_img = wip_root.join("imgs").join(REPLACEMENT_IMG);
            let replacement_entries = parse_img(&replacement_img);
            let replacement_txd_names = replacement_entries
                .iter()
                .filter(|entry| lower(&entry.name).ends_with(".txd"))
                .map(|entry| asset_key(&entry.name, ".txd"))
                .collect::<HashSet<_>>();
            let mut indexed = TxdTextureIndex::new();
            index_txd_entries(&replacement_img, &replacement_entries, &mut indexed);
            let mut indexed_textures = indexed.into_iter().collect::<Vec<_>>();
            indexed_textures.sort_by(|a, b| a.0.cmp(&b.0));
            Ok(EditingDffTextureReplaceOutput {
                indexed_textures,
                replacement_txd_names,
            })
        })();
        let _ = tx.send(EditingDffTextureReplaceResult {
            txd_name: worker_txd_name,
            dff_name: worker_dff_name,
            material,
            texture_name: worker_texture_name,
            source_path: worker_path,
            linked_definition_ids,
            result,
        });
    });
}

pub(crate) fn update_editing_dff_texture_replace(app: &mut AppState) {
    let Some(rx) = app.editing.dff_texture_replace_rx.as_ref() else {
        return;
    };
    let received = match rx.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.editing.dff_texture_replace_rx = None;
            app.status_message = "Texture replacement worker stopped unexpectedly".to_string();
            return;
        }
    };
    let Some(result) = received else {
        return;
    };
    app.editing.dff_texture_replace_rx = None;
    let still_valid = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.name.eq_ignore_ascii_case(&result.dff_name)
                && dff.raw.material_textures.get(result.material)
                    .is_some_and(|name| name.eq_ignore_ascii_case(&result.texture_name))
    );
    match result.result {
        Ok(output) => {
            app.pending_txd_writes.insert(result.txd_name.clone());
            app.loaded_wip = true;
            app.editing.txd_refresh_job = Some(EditingTxdRefreshJob {
                txd_name: result.txd_name.clone(),
                texture_name: result.texture_name.clone(),
                indexed_textures: output.indexed_textures.into(),
                replacement_txd_names: output.replacement_txd_names,
                linked_definition_ids: result.linked_definition_ids.into(),
                recompiled: 0,
                index_complete: false,
            });
            invalidate_validation_cache(app);
            app.status_message = if still_valid {
                format!(
                    "Replaced '{}' in {} from {}; refreshing linked DFFs...",
                    result.texture_name,
                    result.txd_name,
                    result.source_path.display()
                )
            } else {
                format!(
                    "Replaced '{}' in {}; the originally selected DFF or material changed",
                    result.texture_name, result.txd_name
                )
            };
        }
        Err(error) => {
            app.status_message = format!(
                "Could not replace '{}' in {}: {error}",
                result.texture_name, result.txd_name
            );
        }
    }
}

pub(super) fn build_gif_uv_animation(name: &str, fb: &GifFlipbook) -> DffUvAnimation {
    let inv_cols = 1.0 / fb.cols as f32;
    let inv_rows = 1.0 / fb.rows as f32;
    // A tiny hold-off so each cell holds steady, then snaps to the next.
    let eps = (fb.duration / (fb.frame_count.max(1) as f32 * 4.0)).clamp(0.0005, 0.02);
    let mut frames: Vec<DffUvAnimFrame> = Vec::with_capacity(fb.frame_count * 2);
    for i in 0..fb.frame_count {
        let col = (i % fb.cols) as f32;
        let row = (i / fb.cols) as f32;
        let matrix = [
            0.0,
            inv_cols,
            inv_rows,
            0.0,
            col * inv_cols,
            1.0 - (row * inv_rows + inv_rows),
        ];
        let start = fb.frame_starts[i];
        let end = if i + 1 < fb.frame_count {
            fb.frame_starts[i + 1]
        } else {
            fb.duration
        };
        let prev = frames.len() as i32 - 1;
        frames.push(DffUvAnimFrame {
            time: start,
            uv: matrix,
            prev,
        });
        let hold = (end - eps).max(start);
        let prev = frames.len() as i32 - 1;
        frames.push(DffUvAnimFrame {
            time: hold,
            uv: matrix,
            prev,
        });
    }
    DffUvAnimation {
        name: name.to_string(),
        type_id: 0x1c1,
        flags: 0,
        duration: fb.duration,
        node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
        frames,
    }
}

pub(crate) fn start_dff_gif_anim_browse(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return;
    };
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message =
            "This model has no resolved TXD to import the GIF texture into".to_string();
        return;
    };
    if dff.raw.material_textures.is_empty() {
        app.status_message = "This model has no materials to animate".to_string();
        return;
    }
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let start_dir = app.root.join("txd_build");
    let kind = DffPickerKind::EditingGifAnimImport { txd_name };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((kind, choose_gif_path(start_dir)));
    });
}

pub(crate) fn editing_import_gif_anim_from_path(
    app: &mut AppState,
    txd_name: String,
    path: PathBuf,
) {
    let texture_name = texture_name_from_path(&path);
    if texture_name.is_empty() {
        app.status_message = "Could not derive a texture name from the GIF".to_string();
        return;
    }
    let anim_name = sanitize_texture_name(&format!("{texture_name}_gif"));
    let fb = match bake_gif_flipbook(&path) {
        Ok(fb) => fb,
        Err(err) => {
            app.status_message = format!("Could not read GIF: {err}");
            return;
        }
    };
    let native = texture_native_from_rgba(&fb.rgba, fb.width, fb.height, &texture_name);
    let before = editing_history_snapshot(app);
    if let Err(err) = stage_texture_native_into_txd(app, &txd_name, &texture_name, &native) {
        app.status_message = format!("Could not stage GIF texture into {txd_name}: {err}");
        return;
    }

    let animation = build_gif_uv_animation(&anim_name, &fb);
    let mut assigned = false;
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        let material = dff
            .selected_material
            .min(dff.raw.material_textures.len() - 1);
        dff.raw.material_textures[material] = texture_name.clone();
        if let Some(idx) = dff
            .raw
            .uv_animations
            .iter()
            .position(|existing| existing.name.eq_ignore_ascii_case(&anim_name))
        {
            dff.raw.uv_animations[idx] = animation;
        } else {
            dff.raw.uv_animations.push(animation);
        }
        if dff.raw.material_animations.len() <= material {
            dff.raw
                .material_animations
                .resize_with(material + 1, DffMaterialAnim::default);
        }
        dff.raw.material_animations[material].names = vec![anim_name.clone()];
        dff.selected_material = material;
        sync_dff_uv_editor_material(dff);
        dff.dirty = true;
        assigned = true;
        app.status_message = format!(
            "Imported GIF '{texture_name}' ({} frames, {}x{} grid) and set up animation on material {material}",
            fb.frame_count, fb.cols, fb.rows
        );
    }
    if assigned {
        commit_editing_history(app, "Setup GIF Animation", before);
        refresh_editing_dff_preview(app);
    }
}

pub(crate) fn open_img_entry_in_editing(app: &mut AppState, entry: ImgEntry) {
    let target = entry.name.clone();
    let same_archive = app
        .editing
        .img_path
        .as_ref()
        .is_some_and(|path| path == &entry.img_path);
    let blocked = if same_archive {
        request_discard_active_editing_asset(
            app,
            ConfirmAction::OpenEditingImgEntry(entry.clone()),
            &target,
        )
    } else {
        request_discard_editing_context(
            app,
            ConfirmAction::OpenEditingImgEntry(entry.clone()),
            &target,
        )
    };
    if blocked {
        return;
    }
    open_img_entry_in_editing_unchecked(app, entry);
}

pub(crate) fn open_img_entry_in_editing_unchecked(app: &mut AppState, entry: ImgEntry) {
    let name = entry.name.clone();
    remember_world_camera_before_editing(app);
    let same_archive = app
        .editing
        .img_path
        .as_ref()
        .is_some_and(|path| path == &entry.img_path);
    if !same_archive {
        open_editing_img_unchecked(app, entry.img_path.clone());
    }
    app.editing.search.clear();
    app.editing.search_cursor = 0;
    if let Some(row_idx) = app
        .editing
        .rows
        .iter()
        .position(|row| row.entry.name.eq_ignore_ascii_case(&name))
    {
        app.editing.selected_row = row_idx;
        app.editing.scroll = row_idx.saturating_sub(4) as f32;
        editing_open_selected_asset(app);
        app.editing.camera = Some(app.camera);
        app.active_tab = AppTab::Editing;
    }
}

pub(super) fn scene_camera_relative_to_placement(
    camera: CameraState,
    placement: &Placement,
) -> Option<CameraState> {
    let inverse = placement_matrix(placement).inverse();
    let local_pos = inverse.transform_point3(camera.pos);
    let (world_forward, _) = camera_vectors(&camera);
    let local_forward = inverse.transform_vector3(world_forward).normalize_or_zero();
    if !local_pos.is_finite() || !local_forward.is_finite() || local_forward.length_squared() < 0.5
    {
        return None;
    }
    let mut local = camera;
    local.pos = local_pos;
    local.yaw = local_forward.x.atan2(local_forward.y);
    local.pitch = local_forward
        .z
        .atan2(Vec2::new(local_forward.x, local_forward.y).length());
    local.looking = false;
    Some(local)
}

pub(super) fn selected_scene_dff_camera(
    app: &AppState,
    placement: &Placement,
) -> Option<CameraState> {
    if app.active_tab == AppTab::Editing
        || !is_visible_element(app, app.selected)
        || !app.options.render
    {
        return None;
    }
    let mesh = element_mesh(app, placement)?;
    let model = placement_matrix(placement);
    let world_bounds = transformed_bounds(mesh.bounds, &model.to_cols_array());
    let closest = app.camera.pos.clamp(world_bounds.min, world_bounds.max);
    if app.camera.pos.distance(closest) > DFF_SCENE_CAMERA_TRANSFER_MAX_DISTANCE {
        return None;
    }
    let viewport = editor_viewport_rect();
    let frustum = frustum_planes(view_projection(app, viewport));
    if !aabb_in_frustum(&frustum, world_bounds.min, world_bounds.max) {
        return None;
    }
    scene_camera_relative_to_placement(app.camera, placement)
}

pub(crate) fn open_scene_dff_in_editing_unchecked(
    app: &mut AppState,
    entry: ImgEntry,
    camera: Option<CameraState>,
) {
    let entry_name = entry.name.clone();
    open_img_entry_in_editing_unchecked(app, entry);
    let opened = app.active_tab == AppTab::Editing
        && matches!(
            app.editing.asset.as_ref(),
            Some(EditingAsset::Dff(dff)) if dff.name.eq_ignore_ascii_case(&entry_name)
        );
    if opened && let Some(mut camera) = camera {
        camera.last_mouse = mouse_position().into();
        camera.looking = false;
        app.camera = camera;
        app.camera_mode = CameraMode::Freeroam;
        app.editing.camera = Some(camera);
        app.editing.camera_mode = Some(CameraMode::Freeroam);
        app.editing.camera_focus = Some(app.camera_focus);
    }
}

pub(crate) fn open_scene_dffs_in_editing_unchecked(
    app: &mut AppState,
    models: Vec<(usize, Placement, ImgEntry)>,
    camera: Option<CameraState>,
) {
    let Some((_, anchor_placement, anchor_entry)) = models.first().cloned() else {
        return;
    };
    open_scene_dff_in_editing_unchecked(app, anchor_entry, camera);
    if !matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(_))) {
        return;
    }
    let anchor_inverse = placement_matrix(&anchor_placement).inverse();
    let mut open_models = Vec::with_capacity(models.len());
    for (placement_index, placement, entry) in models {
        let name = entry.name.clone();
        let raw = if open_models.is_empty() {
            match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => dff.raw.clone(),
                _ => return,
            }
        } else {
            let key = editing_key(&name);
            let bytes = app
                .editing
                .modified_entries
                .get(&key)
                .cloned()
                .unwrap_or_else(|| read_img_entry(&entry));
            parse_dff_mesh(&bytes)
        };
        if raw.vertices.is_empty() {
            continue;
        }
        let to_workspace = anchor_inverse * placement_matrix(&placement);
        let mut workspace_raw = raw;
        transform_editor_raw_mesh(&mut workspace_raw, to_workspace);
        let (txd_context, txd_source_label) = resolve_editing_dff_txd_context(app, &name);
        let preview_mesh = build_editing_dff_preview(
            app,
            &workspace_raw,
            txd_context.as_deref(),
            dff_looks_like_vehicle(&workspace_raw).then_some(VehicleMaterialPreview::default()),
        );
        open_models.push(EditingDffOpenModel {
            name,
            placement_index,
            to_workspace,
            raw: workspace_raw,
            preview_mesh,
            txd_context,
            txd_source_label,
            vehicle_collision_override: None,
            dirty: false,
            selected_face: None,
            selected_faces: BTreeSet::new(),
            selected_edges: BTreeSet::new(),
            selected_vertex: None,
            selected_vertices: BTreeSet::new(),
        });
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        if let Some(anchor) = open_models.first().cloned() {
            dff.raw = anchor.raw;
            dff.preview_mesh = anchor.preview_mesh;
            dff.txd_context = anchor.txd_context;
            dff.txd_source_label = anchor.txd_source_label;
            dff.vehicle_collision_override = anchor.vehicle_collision_override;
        }
        dff.open_models = open_models;
        dff.active_open_model = 0;
        dff.multi_select = false;
        let count = dff.open_models.len();
        app.editing.message = format!("Opened {count} scene DFF models at relative offsets");
        app.status_message = app.editing.message.clone();
    }
}

pub(crate) fn open_selected_dff_in_editing(app: &mut AppState) {
    let Some(active_placement) = selected_placement(app).cloned() else {
        app.status_message = "Select an element before opening the DFF editor".to_string();
        return;
    };
    let mut indices = vec![app.selected];
    for index in app
        .selected_element_order
        .iter()
        .copied()
        .chain(app.selected_elements.iter().copied())
    {
        if !indices.contains(&index) {
            indices.push(index);
        }
    }
    let mut seen_assets = HashSet::new();
    let mut models = Vec::new();
    for index in indices {
        let Some(placement) = app.placements.get(index).cloned() else {
            continue;
        };
        if app
            .element_states
            .get(index)
            .is_some_and(|state| state.deleted)
        {
            continue;
        }
        // Match the game-view loader: the definition's explicit DFF reference
        // is authoritative, while Placement::dff is only a cache.
        let dff_key = placement_dff_key(&placement, &app.definitions);
        if !seen_assets.insert(dff_key.clone()) {
            continue;
        }
        let Some(entry) = find_dff_entry_for_app(app, &dff_key) else {
            app.status_message = format!("Could not resolve DFF {dff_key}");
            return;
        };
        models.push((index, placement, entry));
    }
    if let Some((_, _, entry)) = models.first() {
        let camera = selected_scene_dff_camera(app, &active_placement);
        let target = if models.len() > 1 {
            format!("{} selected DFF models", models.len())
        } else {
            entry.name.clone()
        };
        let same_archive = app
            .editing
            .img_path
            .as_ref()
            .is_some_and(|path| path == &entry.img_path);
        let action = ConfirmAction::OpenSceneDffsInEditing {
            models: models.clone(),
            camera,
        };
        let blocked = if same_archive {
            request_discard_active_editing_asset(app, action, &target)
        } else {
            request_discard_editing_context(app, action, &target)
        };
        if !blocked {
            open_scene_dffs_in_editing_unchecked(app, models, camera);
        }
    } else {
        app.status_message = "None of the selected elements has a readable DFF".to_string();
    }
}

pub(crate) fn open_selected_txd_in_editing(app: &mut AppState) {
    let Some((_definition_id, txd_name)) = selected_definition_id_and_txd(app) else {
        app.status_message = "Selected element has no TXD definition".to_string();
        return;
    };
    if let Some(entry) = find_txd_entry_for_app(app, &txd_name) {
        open_img_entry_in_editing(app, entry);
    } else {
        app.status_message = format!("Could not resolve TXD {txd_name}");
    }
}

pub(crate) fn open_staged_asset_in_editing(app: &mut AppState, name: &str) -> bool {
    if request_discard_active_editing_asset(
        app,
        ConfirmAction::OpenEditingStagedAsset(name.to_string()),
        name,
    ) {
        return true;
    }
    open_staged_asset_in_editing_unchecked(app, name)
}

pub(super) fn normalized_new_txd_name(value: &str) -> Result<(String, String), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("Enter a name for the new TXD".to_string());
    }
    if trimmed.contains(['/', '\\']) {
        return Err("TXD names cannot contain path separators".to_string());
    }
    let stem = if Path::new(trimmed)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("txd"))
    {
        Path::new(trimmed)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("")
    } else {
        trimmed
    };
    if stem.is_empty()
        || !stem
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    {
        return Err("Use only letters, numbers, underscores, and hyphens".to_string());
    }
    let entry_name = format!("{stem}.txd");
    if entry_name.len() > 23 {
        return Err("TXD names must be at most 19 ASCII characters".to_string());
    }
    Ok((stem.to_string(), entry_name))
}

pub(crate) fn create_empty_txd_for_selected(app: &mut AppState, value: &str) -> bool {
    let (stem, entry_name) = match normalized_new_txd_name(value) {
        Ok(names) => names,
        Err(error) => {
            app.status_message = error;
            return false;
        }
    };
    let key = asset_key(&entry_name, ".txd");
    let already_exists = find_txd_entry_for_app(app, &entry_name).is_some()
        || app.editing.modified_entries.contains_key(&key)
        || scene_txd_names(app)
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&stem));
    if already_exists {
        app.status_message = format!("TXD {stem} already exists; select it from the list");
        return false;
    }

    let bytes = rw_chunk(0x16, rw_chunk(0x01, vec![0, 0, 0, 0]));
    let wip_root = wip_root_path(&app.root);
    if let Err(error) = upsert_replacement_asset(&wip_root, &entry_name, &bytes) {
        app.status_message = format!("Could not create TXD {stem}: {error}");
        return false;
    }
    let fallback_img_path = wip_root.join("imgs").join(REPLACEMENT_IMG);
    editing_stage_added_entry(&mut app.editing, fallback_img_path, &entry_name, bytes);
    app.pending_txd_writes.insert(key);
    app.loaded_wip = true;
    assign_selected_definition_txd(app, &stem);
    invalidate_validation_cache(app);
    if open_staged_asset_in_editing(app, &entry_name) {
        app.status_message = format!("Created and assigned TXD {stem}");
    }
    true
}

pub(crate) fn open_staged_asset_in_editing_unchecked(app: &mut AppState, name: &str) -> bool {
    let key = editing_key(name);
    let Some(bytes) = app.editing.modified_entries.get(&key).cloned() else {
        return false;
    };
    let fallback_img_path = app.root.join("imgs").join(REPLACEMENT_IMG);
    editing_stage_added_entry(&mut app.editing, fallback_img_path, name, bytes);
    let Some(row_index) = app
        .editing
        .rows
        .iter()
        .position(|row| editing_key(&row.entry.name) == key)
    else {
        return false;
    };
    remember_world_camera_before_editing(app);
    app.editing.search.clear();
    app.editing.search_cursor = 0;
    app.editing.search_anchor = None;
    app.editing.selected_row = row_index;
    app.editing.scroll = row_index.saturating_sub(4) as f32;
    editing_open_selected_asset(app);
    app.editing.camera = Some(app.camera);
    app.active_tab = AppTab::Editing;
    true
}

pub(crate) fn open_selected_col_in_editing(app: &mut AppState) {
    let Some(placement) = selected_placement(app).cloned() else {
        app.status_message = "Select an element before opening the COL editor".to_string();
        return;
    };
    let col_name = element_collision_key(app, &placement);
    if open_staged_asset_in_editing(app, &col_name) {
        return;
    }
    if let Some(entry) = find_col_entry(&app.root, &col_name) {
        open_img_entry_in_editing(app, entry);
    } else {
        app.status_message = format!("Could not resolve COL {col_name}");
    }
}

pub(crate) fn update_editing_search_input(app: &mut AppState, mouse: Vec2) -> bool {
    let rect = editing_search_rect();
    if is_mouse_button_pressed(MouseButton::Left) {
        app.editing.search_active = rect.contains(mouse);
        if app.editing.search_active {
            app.editing.search_cursor = app.editing.search.len();
            app.editing.search_anchor = None;
            drain_text_input();
            return true;
        }
    }
    if !app.editing.search_active {
        return false;
    }
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let mut changed = false;
    if is_key_pressed(KeyCode::Escape) {
        app.editing.search_active = false;
        return true;
    }
    if is_key_pressed(KeyCode::Backspace) {
        if delete_text_selection(
            &mut app.editing.search,
            &mut app.editing.search_cursor,
            &mut app.editing.search_anchor,
        ) {
            changed = true;
        } else if app.editing.search_cursor > 0 {
            let prev = if ctrl {
                prev_word_boundary(&app.editing.search, app.editing.search_cursor)
            } else {
                prev_char_boundary(&app.editing.search, app.editing.search_cursor)
            };
            app.editing
                .search
                .replace_range(prev..app.editing.search_cursor, "");
            app.editing.search_cursor = prev;
            changed = true;
        }
    }
    if is_key_pressed(KeyCode::Delete) {
        if delete_text_selection(
            &mut app.editing.search,
            &mut app.editing.search_cursor,
            &mut app.editing.search_anchor,
        ) {
            changed = true;
        } else if app.editing.search_cursor < app.editing.search.len() {
            let next = next_char_boundary(&app.editing.search, app.editing.search_cursor);
            app.editing
                .search
                .replace_range(app.editing.search_cursor..next, "");
            changed = true;
        }
    }
    while let Some(ch) = get_char_pressed() {
        if !ch.is_control() {
            insert_text_at_cursor(
                &mut app.editing.search,
                &mut app.editing.search_cursor,
                &mut app.editing.search_anchor,
                &ch.to_string(),
            );
            changed = true;
        }
    }
    if changed {
        app.editing.selected_row = 0;
        app.editing.scroll = 0.0;
    }
    !is_mouse_button_pressed(MouseButton::Left)
        && !is_mouse_button_down(MouseButton::Left)
        && !is_mouse_button_pressed(MouseButton::Right)
        && safe_mouse_wheel().1 == 0.0
}

pub(crate) fn update_editing_txd_search_input(app: &mut AppState, mouse: Vec2) -> bool {
    let rect = editing_txd_search_rect();
    if is_mouse_button_pressed(MouseButton::Left) && editing_txd_category_rect().contains(mouse) {
        let current = app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Txd(txd) => Some(txd.category_filter.clone()),
            _ => None,
        });
        if let Some(current) = current {
            let next = next_texture_category_filter(&current, &app.material_classes);
            if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
                txd.category_filter = next;
                txd.search_active = false;
                txd.scroll = 0.0;
                txd.selected = editing_txd_filtered_indices(txd, &app.material_classes)
                    .first()
                    .copied()
                    .unwrap_or(0);
            }
            editing_update_txd_preview(app);
            return true;
        }
    }
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() else {
        return false;
    };
    if is_mouse_button_pressed(MouseButton::Left) {
        txd.search_active = rect.contains(mouse);
        if txd.search_active {
            txd.search_cursor = txd.search.len();
            txd.search_anchor = None;
            drain_text_input();
            return true;
        }
    }
    if !txd.search_active {
        return false;
    }
    if is_key_pressed(KeyCode::Escape) {
        txd.search_active = false;
        return true;
    }
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let mut changed = false;
    if is_key_pressed(KeyCode::Backspace) {
        if delete_text_selection(
            &mut txd.search,
            &mut txd.search_cursor,
            &mut txd.search_anchor,
        ) {
            changed = true;
        } else if txd.search_cursor > 0 {
            let previous = if ctrl {
                prev_word_boundary(&txd.search, txd.search_cursor)
            } else {
                prev_char_boundary(&txd.search, txd.search_cursor)
            };
            txd.search.replace_range(previous..txd.search_cursor, "");
            txd.search_cursor = previous;
            changed = true;
        }
    }
    if is_key_pressed(KeyCode::Delete) {
        if delete_text_selection(
            &mut txd.search,
            &mut txd.search_cursor,
            &mut txd.search_anchor,
        ) {
            changed = true;
        } else if txd.search_cursor < txd.search.len() {
            let next = next_char_boundary(&txd.search, txd.search_cursor);
            txd.search.replace_range(txd.search_cursor..next, "");
            changed = true;
        }
    }
    while let Some(ch) = get_char_pressed() {
        if !ch.is_control() {
            insert_text_at_cursor(
                &mut txd.search,
                &mut txd.search_cursor,
                &mut txd.search_anchor,
                &ch.to_string(),
            );
            changed = true;
        }
    }
    if changed {
        txd.scroll = 0.0;
        txd.selected = editing_txd_filtered_indices(txd, &app.material_classes)
            .first()
            .copied()
            .unwrap_or(0);
        editing_update_txd_preview(app);
    }
    !is_mouse_button_pressed(MouseButton::Left)
        && !is_mouse_button_down(MouseButton::Left)
        && !is_mouse_button_pressed(MouseButton::Right)
        && safe_mouse_wheel().1 == 0.0
}

fn adaptive_occlusion_tolerance(depth: f32) -> f32 {
    (depth.max(0.0) * 0.03).clamp(0.015, 0.35)
}

pub(super) fn editing_nearest_col_vertex_screen(
    app: &AppState,
    col: &EditingColState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    let ray = viewport_ray(app, viewport, mouse);
    let mut best: Option<(usize, usize, f32, f32)> = None;
    for (face_idx, face) in col.mesh.faces.iter().enumerate() {
        for (slot, idx) in [face.a, face.b, face.c].into_iter().enumerate() {
            let Some(vertex) = col.mesh.vertices.get(idx as usize) else {
                continue;
            };
            let Some(screen) = world_to_screen(app, viewport, to_mq(*vertex)) else {
                continue;
            };
            let distance = screen.distance(mouse);
            if distance > EDIT_VERTEX_PICK_RADIUS {
                continue;
            }
            let vertex_depth = ray.map_or(f32::MAX, |(origin, dir)| {
                ray_depth_to_point(origin, dir, to_mq(*vertex))
            });
            if let Some((origin, dir)) = ray {
                if vertex_depth > 0.0
                    && col_mesh_occludes_vertex(&col.mesh, origin, dir, idx as usize, vertex_depth)
                {
                    continue;
                }
            }
            let better = match best {
                Some((_, _, best_distance, best_depth)) => {
                    let tol = adaptive_occlusion_tolerance(best_depth.min(vertex_depth));
                    if (vertex_depth - best_depth).abs() > tol {
                        vertex_depth < best_depth
                    } else {
                        distance < best_distance
                    }
                }
                None => true,
            };
            if better {
                best = Some((face_idx, slot, distance, vertex_depth));
            }
        }
    }
    best.map(|(face, slot, _, _)| (face, slot))
}

pub(super) fn editing_hover_col_face_vertex(
    app: &AppState,
    col: &EditingColState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    editing_nearest_col_vertex_screen(app, col, viewport, mouse)
}

pub(super) fn editing_pick_col_face(
    app: &AppState,
    col: &EditingColState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<usize> {
    let (origin, dir) = viewport_ray(app, viewport, mouse)?;
    ray_collision_triangles(origin, dir, &col.mesh).map(|(face, _)| face)
}

// Ray-pick the front-most native or rotated COL box face.
pub(crate) fn editing_pick_col_box_face(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<ColBoxFacePick> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return None;
    };
    let (ro, rd) = viewport_ray(app, viewport, mouse)?;
    let mut best: Option<(f32, ColBoxFacePick)> = None;
    let mut test = |primitive: CollisionPrimitiveSelection,
                    center: Vec3,
                    half_extents: Vec3,
                    rotation_value: V3| {
        let rotation = cuboid_rotation_matrix(rotation_value);
        let inverse = rotation.transpose();
        let local_ro = inverse.transform_vector3(ro - center);
        let local_rd = inverse.transform_vector3(rd);
        for axis in 0..3 {
            for side_is_max in [false, true] {
                let side = if side_is_max { 1.0 } else { -1.0 };
                let denom = local_rd[axis];
                if denom.abs() < 1.0e-6 {
                    continue;
                }
                let t = (side * half_extents[axis] - local_ro[axis]) / denom;
                if t <= 0.0 {
                    continue;
                }
                let hit = local_ro + local_rd * t;
                let inside = (0..3).filter(|other| *other != axis).all(|other| {
                    let pad = half_extents[other] * 0.02 + 0.05;
                    hit[other] >= -half_extents[other] - pad
                        && hit[other] <= half_extents[other] + pad
                });
                if !inside || best.as_ref().is_some_and(|(best_t, _)| t >= *best_t) {
                    continue;
                }
                let mut local_axis = Vec3::ZERO;
                local_axis[axis] = 1.0;
                let axis_dir = rotation.transform_vector3(local_axis).normalize_or_zero();
                best = Some((
                    t,
                    ColBoxFacePick {
                        primitive,
                        axis,
                        side_is_max,
                        center,
                        half_extents,
                        axis_dir,
                        face_origin: center + axis_dir * (side * half_extents[axis]),
                    },
                ));
            }
        }
    };
    for (box_index, col_box) in col.mesh.boxes.iter().enumerate() {
        let a = to_mq(col_box.min);
        let b = to_mq(col_box.max);
        let lo = vec3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let hi = vec3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        test(
            CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Box,
                index: box_index,
            },
            (lo + hi) * 0.5,
            (hi - lo) * 0.5,
            V3::default(),
        );
    }
    for (cuboid_index, cuboid) in col.cuboids.iter().enumerate() {
        test(
            CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Cuboid,
                index: cuboid_index,
            },
            to_mq(cuboid.center),
            to_mq(cuboid.half_extents),
            cuboid.rotation,
        );
    }
    best.map(|(_, pick)| pick)
}

pub(super) fn editing_pick_col_edge(
    app: &AppState,
    col: &EditingColState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    let mut best: Option<((usize, usize), f32)> = None;
    for face in &col.mesh.faces {
        for edge in col_face_edge_vertices(face) {
            let (Some(a), Some(b)) = (col.mesh.vertices.get(edge.0), col.mesh.vertices.get(edge.1))
            else {
                continue;
            };
            let Some((sa, sb, _, _, _, _)) =
                project_world_segment_to_screen(app, viewport, to_mq(*a), to_mq(*b))
            else {
                continue;
            };
            let dist = dist_to_segment(mouse, sa, sb);
            if dist <= EDIT_EDGE_PICK_RADIUS && best.is_none_or(|(_, best_dist)| dist < best_dist)
            {
                best = Some((edge, dist));
            }
        }
    }
    best.map(|(edge, _)| edge)
}

pub(super) fn editing_nearest_dff_vertex_screen(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    let ray = viewport_ray(app, viewport, mouse);
    let mut best: Option<(usize, usize, f32, f32)> = None;
    for (face_idx, tri) in dff.raw.triangles.iter().enumerate() {
        for vertex_idx in [tri.a as usize, tri.b as usize, tri.c as usize] {
            let Some(vertex) = dff.raw.vertices.get(vertex_idx) else {
                continue;
            };
            let Some(screen) = world_to_screen(app, viewport, to_mq(*vertex)) else {
                continue;
            };
            let distance = screen.distance(mouse);
            if distance > DFF_VERTEX_PICK_RADIUS {
                continue;
            }
            let vertex_depth = ray.map_or(f32::MAX, |(origin, dir)| {
                ray_depth_to_point(origin, dir, to_mq(*vertex))
            });
            if let Some((origin, dir)) = ray {
                if vertex_depth > 0.0
                    && raw_mesh_occludes_vertex(&dff.raw, origin, dir, vertex_idx, vertex_depth)
                {
                    continue;
                }
            }
            let better = match best {
                Some((_, _, best_distance, best_depth)) => {
                    let tol = adaptive_occlusion_tolerance(best_depth.min(vertex_depth));
                    if (vertex_depth - best_depth).abs() > tol {
                        vertex_depth < best_depth
                    } else {
                        distance < best_distance
                    }
                }
                None => true,
            };
            if better {
                best = Some((face_idx, vertex_idx, distance, vertex_depth));
            }
        }
    }
    best.map(|(face, vertex, _, _)| (face, vertex))
}

pub(super) fn editing_hover_dff_face_vertex(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    editing_nearest_dff_vertex_screen(app, dff, viewport, mouse)
}

pub(super) fn editing_pick_dff_face(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<usize> {
    editing_pick_dff_face_hit(app, dff, viewport, mouse).map(|(face, _)| face)
}

pub(super) fn editing_pick_dff_face_hit(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, f32)> {
    editing_pick_raw_dff_face_hit(app, &dff.raw, viewport, mouse)
}

pub(super) fn editing_pick_raw_dff_face_hit(
    app: &AppState,
    raw: &RawMesh,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, f32)> {
    let (origin, dir) = viewport_ray(app, viewport, mouse)?;
    let mut best_front: Option<(usize, f32)> = None;
    let mut best_back: Option<(usize, f32)> = None;
    for (face_idx, tri) in raw.triangles.iter().enumerate() {
        let (a, b, c) = (tri.a as usize, tri.b as usize, tri.c as usize);
        let (Some(a), Some(b), Some(c)) = (
            raw.vertices.get(a).map(|v| to_mq(*v)),
            raw.vertices.get(b).map(|v| to_mq(*v)),
            raw.vertices.get(c).map(|v| to_mq(*v)),
        ) else {
            continue;
        };
        if let Some((t, front_facing)) = ray_triangle_with_facing(origin, dir, a, b, c) {
            if front_facing {
                if best_front.is_none_or(|(_, best_t)| t < best_t) {
                    best_front = Some((face_idx, t));
                }
            } else if best_back.is_none_or(|(_, best_t)| t < best_t) {
                best_back = Some((face_idx, t));
            }
        }
    }
    best_front.or(best_back)
}

pub(super) fn editing_pick_open_dff_model(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<usize> {
    dff.open_models
        .iter()
        .enumerate()
        .filter_map(|(index, model)| {
            let raw = if index == dff.active_open_model {
                &dff.raw
            } else {
                &model.raw
            };
            editing_pick_raw_dff_face_hit(app, raw, viewport, mouse)
                .map(|(_, depth)| (index, depth))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

pub(super) fn editing_pick_dff_edge(
    app: &AppState,
    dff: &EditingDffState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(usize, usize)> {
    let ray = viewport_ray(app, viewport, mouse);
    let face_hit = editing_pick_dff_face_hit(app, dff, viewport, mouse);
    let hovered_face = face_hit.map(|(face, _)| face);
    let front_depth = face_hit.map(|(_, depth)| depth);
    let mut visited = BTreeSet::new();
    // Prefer an edge belonging to the surface directly under the pointer,
    // then rank by screen distance and depth. This prevents back-side edges
    // projected through a dense mesh from stealing the click.
    let mut best: Option<((usize, usize), bool, f32, f32)> = None;
    for (face_idx, tri) in dff.raw.triangles.iter().enumerate() {
        for edge in dff_triangle_edge_vertices(tri) {
            if !visited.insert(edge) {
                continue;
            }
            let (Some(a), Some(b)) = (dff.raw.vertices.get(edge.0), dff.raw.vertices.get(edge.1))
            else {
                continue;
            };
            let Some((sa, sb, t0, t1, wa, wb)) =
                project_world_segment_to_screen(app, viewport, to_mq(*a), to_mq(*b))
            else {
                continue;
            };
            let dist = dist_to_segment(mouse, sa, sb);
            if dist > EDIT_EDGE_PICK_RADIUS {
                continue;
            }
            let segment_t = closest_segment_parameter(mouse, sa, sb);
            let world_t = perspective_correct_segment_t(segment_t, t0, t1, wa, wb);
            let point = to_mq(*a).lerp(to_mq(*b), world_t);
            let depth = ray.map_or(f32::MAX, |(origin, dir)| {
                ray_depth_to_point(origin, dir, point)
            });
            let near_clip = camera_near_clip_for_tab(app.active_tab);
            if depth < -near_clip {
                continue;
            }
            if front_depth.is_some_and(|front| {
                let tol = adaptive_occlusion_tolerance(front);
                front + tol < depth && !on_dff_face_edge(dff, hovered_face, edge)
            }) {
                continue;
            }
            let on_hovered_face =
                hovered_face == Some(face_idx) || on_dff_face_edge(dff, hovered_face, edge);
            let better = best.is_none_or(|(_, best_on_face, best_dist, best_depth)| {
                (on_hovered_face && !best_on_face)
                    || (on_hovered_face == best_on_face
                        && (dist < best_dist
                            || ((dist - best_dist).abs() < 0.25 && depth < best_depth)))
            });
            if better {
                best = Some((edge, on_hovered_face, dist, depth));
            }
        }
    }
    best.map(|(edge, _, _, _)| edge)
}

pub(super) fn on_dff_face_edge(
    dff: &EditingDffState,
    face: Option<usize>,
    edge: (usize, usize),
) -> bool {
    face.and_then(|face| dff.raw.triangles.get(face))
        .is_some_and(|tri| dff_triangle_edge_vertices(tri).contains(&edge))
}

pub(super) fn closest_segment_parameter(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let segment = b - a;
    let length_squared = segment.length_squared();
    if length_squared <= f32::EPSILON {
        0.0
    } else {
        ((point - a).dot(segment) / length_squared).clamp(0.0, 1.0)
    }
}

pub(super) fn dff_face_for_vertex(dff: &EditingDffState, vertex: usize) -> Option<usize> {
    dff.raw.triangles.iter().position(|tri| {
        tri.a as usize == vertex || tri.b as usize == vertex || tri.c as usize == vertex
    })
}

pub(super) fn col_face_slot_for_vertex(
    col: &EditingColState,
    vertex: usize,
) -> Option<(usize, usize)> {
    col.mesh
        .faces
        .iter()
        .enumerate()
        .find_map(|(face_idx, face)| {
            [face.a, face.b, face.c]
                .into_iter()
                .position(|idx| idx as usize == vertex)
                .map(|slot| (face_idx, slot))
        })
}

pub(super) fn ray_depth_to_point(origin: Vec3, dir: Vec3, point: Vec3) -> f32 {
    (point - origin).dot(dir)
}

struct LoopMeshTopology {
    node_of: Vec<usize>,
    node_pos: Vec<Vec3>,
    node_vertices: Vec<Vec<usize>>,
    edge_to_raw_edges: HashMap<(usize, usize), Vec<(usize, usize)>>,
    edge_tris: HashMap<(usize, usize), Vec<usize>>,
    node_neighbors: Vec<BTreeSet<usize>>,
    tri_nodes: Vec<[usize; 3]>,
    tri_normals: Vec<Vec3>,
}

fn canonical_pair(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

impl LoopMeshTopology {
    fn build(vertices: &[V3], triangles: &[[usize; 3]]) -> Self {
        let mut key_to_node: HashMap<[i32; 3], usize> = HashMap::new();
        let mut node_of = vec![0usize; vertices.len()];
        let mut node_pos: Vec<Vec3> = Vec::new();
        let mut node_vertices: Vec<Vec<usize>> = Vec::new();

        for (idx, v) in vertices.iter().enumerate() {
            let node = if let Ok(key) = linked_selection_position_key(*v) {
                if let Some(&existing) = key_to_node.get(&key) {
                    existing
                } else {
                    let id = node_pos.len();
                    key_to_node.insert(key, id);
                    node_pos.push(to_mq(*v));
                    node_vertices.push(Vec::new());
                    id
                }
            } else {
                let id = node_pos.len();
                node_pos.push(to_mq(*v));
                node_vertices.push(Vec::new());
                id
            };
            node_of[idx] = node;
            node_vertices[node].push(idx);
        }

        let mut node_neighbors = vec![BTreeSet::new(); node_pos.len()];
        let mut edge_to_raw_edges: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
        let mut edge_tris: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        let mut tri_nodes = Vec::with_capacity(triangles.len());
        let mut tri_normals = Vec::with_capacity(triangles.len());

        for (tri_idx, &[a, b, c]) in triangles.iter().enumerate() {
            if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
                tri_nodes.push([0, 0, 0]);
                tri_normals.push(Vec3::ZERO);
                continue;
            }
            let na = node_of[a];
            let nb = node_of[b];
            let nc = node_of[c];
            tri_nodes.push([na, nb, nc]);
            let normal = (node_pos[nb] - node_pos[na])
                .cross(node_pos[nc] - node_pos[na])
                .normalize_or_zero();
            tri_normals.push(normal);

            for (raw_u, raw_v) in [(a, b), (b, c), (c, a)] {
                let nu = node_of[raw_u];
                let nv = node_of[raw_v];
                if nu == nv {
                    continue;
                }
                let w_edge = canonical_pair(nu, nv);
                node_neighbors[nu].insert(nv);
                node_neighbors[nv].insert(nu);
                let raw_edge = canonical_pair(raw_u, raw_v);
                let raw_list = edge_to_raw_edges.entry(w_edge).or_default();
                if !raw_list.contains(&raw_edge) {
                    raw_list.push(raw_edge);
                }
                let tris = edge_tris.entry(w_edge).or_default();
                if !tris.contains(&tri_idx) {
                    tris.push(tri_idx);
                }
            }
        }

        Self {
            node_of,
            node_pos,
            node_vertices,
            edge_to_raw_edges,
            edge_tris,
            node_neighbors,
            tri_nodes,
            tri_normals,
        }
    }

    fn walk_welded_edge_loop(&self, seed_edge: (usize, usize)) -> BTreeSet<(usize, usize)> {
        let mut walked = BTreeSet::new();
        if seed_edge.0 >= self.node_of.len() || seed_edge.1 >= self.node_of.len() {
            return walked;
        }
        let n0 = self.node_of[seed_edge.0];
        let n1 = self.node_of[seed_edge.1];
        if n0 == n1 {
            return walked;
        }
        walked.insert(canonical_pair(n0, n1));

        for (start_prev, start_curr) in [(n0, n1), (n1, n0)] {
            let mut prev = start_prev;
            let mut curr = start_curr;
            let max_steps = self.edge_tris.len().max(1);
            for _ in 0..max_steps {
                let cur_edge = canonical_pair(prev, curr);
                let cur_tris = self
                    .edge_tris
                    .get(&cur_edge)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                let is_boundary = cur_tris.len() == 1;
                let in_dir = (self.node_pos[curr] - self.node_pos[prev]).normalize_or_zero();

                let next_node = if is_boundary {
                    let mut best: Option<(usize, f32)> = None;
                    for &cand in &self.node_neighbors[curr] {
                        if cand == prev {
                            continue;
                        }
                        let cand_edge = canonical_pair(curr, cand);
                        if self.edge_tris.get(&cand_edge).is_some_and(|t| t.len() == 1) {
                            let out_dir =
                                (self.node_pos[cand] - self.node_pos[curr]).normalize_or_zero();
                            let score = in_dir.dot(out_dir);
                            if best.is_none_or(|(_, best_score)| score > best_score) {
                                best = Some((cand, score));
                            }
                        }
                    }
                    best.map(|(node, _)| node)
                } else {
                    // Exclude edges that share a triangle with `cur_edge` and
                    // stop at mesh boundaries (an interior edge loop must not
                    // turn onto the outer border).
                    let mut opposite_candidates = Vec::new();
                    for &cand in &self.node_neighbors[curr] {
                        if cand == prev {
                            continue;
                        }
                        let cand_edge = canonical_pair(curr, cand);
                        if self.edge_tris.get(&cand_edge).is_some_and(|t| t.len() == 1) {
                            continue;
                        }
                        let shares_tri = cur_tris.iter().any(|&tri_idx| {
                            let tn = self.tri_nodes[tri_idx];
                            tn[0] == cand || tn[1] == cand || tn[2] == cand
                        });
                        if !shares_tri {
                            let out_dir =
                                (self.node_pos[cand] - self.node_pos[curr]).normalize_or_zero();
                            opposite_candidates.push((cand, in_dir.dot(out_dir)));
                        }
                    }
                    if opposite_candidates.len() == 1 {
                        let (cand, dot) = opposite_candidates[0];
                        (dot >= -0.05).then_some(cand)
                    } else {
                        opposite_candidates
                            .into_iter()
                            .max_by(|(_, a), (_, b)| a.total_cmp(b))
                            .and_then(|(cand, dot)| (dot >= 0.45).then_some(cand))
                    }
                };

                let Some(next) = next_node else {
                    break;
                };
                let next_edge = canonical_pair(curr, next);
                if !walked.insert(next_edge) {
                    break;
                }
                prev = curr;
                curr = next;
            }
        }
        walked
    }

    fn edge_loop_raw_edges(&self, seed_edge: (usize, usize)) -> BTreeSet<(usize, usize)> {
        let mut out = BTreeSet::new();
        out.insert(canonical_pair(seed_edge.0, seed_edge.1));
        for w_edge in self.walk_welded_edge_loop(seed_edge) {
            if let Some(raw_edges) = self.edge_to_raw_edges.get(&w_edge) {
                for &raw in raw_edges {
                    out.insert(raw);
                }
            }
        }
        out
    }

    fn vertex_loop_raw_vertices(&self, seed_edge: (usize, usize)) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for w_edge in self.walk_welded_edge_loop(seed_edge) {
            for node in [w_edge.0, w_edge.1] {
                if let Some(verts) = self.node_vertices.get(node) {
                    for &v in verts {
                        out.insert(v);
                    }
                }
            }
        }
        if out.is_empty() {
            out.insert(seed_edge.0);
            out.insert(seed_edge.1);
        }
        out
    }

    fn face_loop_triangles(&self, seed_face: usize, cross_edge: (usize, usize)) -> BTreeSet<usize> {
        let mut visited = BTreeSet::new();
        if seed_face >= self.tri_nodes.len()
            || cross_edge.0 >= self.node_of.len()
            || cross_edge.1 >= self.node_of.len()
        {
            return visited;
        }
        let seed_w_edge = canonical_pair(self.node_of[cross_edge.0], self.node_of[cross_edge.1]);
        if seed_w_edge.0 == seed_w_edge.1 {
            visited.insert(seed_face);
            return visited;
        }

        let walk_direction = |start_tri: usize,
                              start_in_edge: (usize, usize),
                              visited: &mut BTreeSet<usize>| {
            let mut cur_tri = start_tri;
            let mut in_edge = start_in_edge;
            let max_steps = self.tri_nodes.len().max(1);
            for _ in 0..max_steps {
                if !visited.insert(cur_tri) {
                    break;
                }
                let tn = self.tri_nodes[cur_tri];
                let Some(c) = tn
                    .into_iter()
                    .find(|&n| n != in_edge.0 && n != in_edge.1)
                else {
                    break;
                };
                let (a, b) = in_edge;
                let in_dir = (self.node_pos[b] - self.node_pos[a]).normalize_or_zero();
                let n_cur = self.tri_normals[cur_tri];
                let leg_ac = self.node_pos[a].distance(self.node_pos[c]);
                let leg_bc = self.node_pos[b].distance(self.node_pos[c]);

                // Find the quad-partner triangle across either leg `(a, c)` or `(b, c)`.
                let mut best_partner: Option<(usize, (usize, usize), f32)> = None;
                for (diag, diag_len, other_len) in [
                    (canonical_pair(a, c), leg_ac, leg_bc),
                    (canonical_pair(b, c), leg_bc, leg_ac),
                ] {
                    let Some(neighbors) = self.edge_tris.get(&diag) else {
                        continue;
                    };
                    for &other in neighbors {
                        if other == cur_tri || visited.contains(&other) {
                            continue;
                        }
                        let otn = self.tri_nodes[other];
                        let Some(d) = otn.into_iter().find(|&n| n != diag.0 && n != diag.1) else {
                            continue;
                        };
                        let normal_dot = n_cur.dot(self.tri_normals[other]);
                        if normal_dot < 0.35 {
                            continue;
                        }
                        let out_edge = canonical_pair(c, d);
                        let out_dir = (self.node_pos[d] - self.node_pos[c]).normalize_or_zero();
                        let parallelism = in_dir.dot(out_dir).abs();
                        let diag_bonus = if diag_len > other_len { 0.15 } else { 0.0 };
                        let score = parallelism + 0.25 * normal_dot + diag_bonus;
                        if best_partner.is_none_or(|(_, _, best_score)| score > best_score) {
                            best_partner = Some((other, out_edge, score));
                        }
                    }
                }

                let Some((partner, out_edge, _)) = best_partner else {
                    break;
                };
                visited.insert(partner);

                let next_tri = self
                    .edge_tris
                    .get(&out_edge)
                    .and_then(|tris| {
                        tris.iter()
                            .copied()
                            .find(|&t| t != partner && !visited.contains(&t))
                    });
                let Some(next_tri) = next_tri else {
                    break;
                };
                cur_tri = next_tri;
                in_edge = out_edge;
            }
        };

        walk_direction(seed_face, seed_w_edge, &mut visited);

        // Also walk across the opposite side of `seed_w_edge`.
        if let Some(opposite_start) = self.edge_tris.get(&seed_w_edge).and_then(|tris| {
            tris.iter()
                .copied()
                .find(|&t| t != seed_face && !visited.contains(&t))
        }) {
            walk_direction(opposite_start, seed_w_edge, &mut visited);
        }

        visited.insert(seed_face);
        visited
    }
}

pub(super) fn closest_face_edge_on_screen(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
    vertices: &[V3],
    face_verts: [usize; 3],
) -> Option<(usize, usize)> {
    let mut best: Option<((usize, usize), f32)> = None;
    for (u, v) in [
        (face_verts[0], face_verts[1]),
        (face_verts[1], face_verts[2]),
        (face_verts[2], face_verts[0]),
    ] {
        let (Some(a), Some(b)) = (vertices.get(u), vertices.get(v)) else {
            continue;
        };
        let Some((sa, sb, _, _, _, _)) =
            project_world_segment_to_screen(app, viewport, to_mq(*a), to_mq(*b))
        else {
            continue;
        };
        let dist = dist_to_segment(mouse, sa, sb);
        if best.is_none_or(|(_, best_dist)| dist < best_dist) {
            best = Some((canonical_pair(u, v), dist));
        }
    }
    best.map(|(edge, _)| edge)
}

pub(super) fn dff_edge_loop_edges(
    raw: &RawMesh,
    seed_edge: (usize, usize),
) -> BTreeSet<(usize, usize)> {
    let tris: Vec<[usize; 3]> = raw
        .triangles
        .iter()
        .map(|t| [t.a as usize, t.b as usize, t.c as usize])
        .collect();
    LoopMeshTopology::build(&raw.vertices, &tris).edge_loop_raw_edges(seed_edge)
}

pub(super) fn dff_vertex_loop_vertices(
    raw: &RawMesh,
    seed_edge: (usize, usize),
) -> BTreeSet<usize> {
    let tris: Vec<[usize; 3]> = raw
        .triangles
        .iter()
        .map(|t| [t.a as usize, t.b as usize, t.c as usize])
        .collect();
    LoopMeshTopology::build(&raw.vertices, &tris).vertex_loop_raw_vertices(seed_edge)
}

pub(super) fn dff_face_loop_faces(
    raw: &RawMesh,
    seed_face: usize,
    cross_edge: (usize, usize),
) -> BTreeSet<usize> {
    let tris: Vec<[usize; 3]> = raw
        .triangles
        .iter()
        .map(|t| [t.a as usize, t.b as usize, t.c as usize])
        .collect();
    LoopMeshTopology::build(&raw.vertices, &tris).face_loop_triangles(seed_face, cross_edge)
}

pub(super) fn col_edge_loop_edges(
    mesh: &CollisionMesh,
    seed_edge: (usize, usize),
) -> BTreeSet<(usize, usize)> {
    let tris: Vec<[usize; 3]> = mesh
        .faces
        .iter()
        .map(|f| [f.a as usize, f.b as usize, f.c as usize])
        .collect();
    LoopMeshTopology::build(&mesh.vertices, &tris).edge_loop_raw_edges(seed_edge)
}

pub(super) fn col_vertex_loop_vertices(
    mesh: &CollisionMesh,
    seed_edge: (usize, usize),
) -> BTreeSet<usize> {
    let tris: Vec<[usize; 3]> = mesh
        .faces
        .iter()
        .map(|f| [f.a as usize, f.b as usize, f.c as usize])
        .collect();
    LoopMeshTopology::build(&mesh.vertices, &tris).vertex_loop_raw_vertices(seed_edge)
}

pub(super) fn col_face_loop_faces(
    mesh: &CollisionMesh,
    seed_face: usize,
    cross_edge: (usize, usize),
) -> BTreeSet<usize> {
    let tris: Vec<[usize; 3]> = mesh
        .faces
        .iter()
        .map(|f| [f.a as usize, f.b as usize, f.c as usize])
        .collect();
    LoopMeshTopology::build(&mesh.vertices, &tris).face_loop_triangles(seed_face, cross_edge)
}

pub(super) fn raw_mesh_occludes_vertex(
    raw: &RawMesh,
    origin: Vec3,
    dir: Vec3,
    vertex_idx: usize,
    vertex_depth: f32,
) -> bool {
    let mut best = f32::MAX;
    for tri in &raw.triangles {
        if tri.a as usize == vertex_idx
            || tri.b as usize == vertex_idx
            || tri.c as usize == vertex_idx
        {
            continue;
        }
        let (a, b, c) = (tri.a as usize, tri.b as usize, tri.c as usize);
        let (Some(a), Some(b), Some(c)) = (
            raw.vertices.get(a).map(|v| to_mq(*v)),
            raw.vertices.get(b).map(|v| to_mq(*v)),
            raw.vertices.get(c).map(|v| to_mq(*v)),
        ) else {
            continue;
        };
        if let Some((t, front_facing)) = ray_triangle_with_facing(origin, dir, a, b, c)
            && front_facing
        {
            best = best.min(t);
        }
    }
    best + adaptive_occlusion_tolerance(vertex_depth) < vertex_depth
}

pub(super) fn col_mesh_occludes_vertex(
    mesh: &CollisionMesh,
    origin: Vec3,
    dir: Vec3,
    vertex_idx: usize,
    vertex_depth: f32,
) -> bool {
    let mut best = f32::MAX;
    for face in &mesh.faces {
        if face.a as usize == vertex_idx
            || face.b as usize == vertex_idx
            || face.c as usize == vertex_idx
        {
            continue;
        }
        let Some((a, b, c)) = collision_face_points(mesh, face) else {
            continue;
        };
        if let Some(t) = ray_triangle(origin, dir, a, b, c) {
            best = best.min(t);
        }
    }
    best + adaptive_occlusion_tolerance(vertex_depth) < vertex_depth
}

pub(super) fn camera_facing_vertex_order(
    camera_pos: Vec3,
    indices: &[usize],
    point_at: impl Fn(usize) -> Option<Vec3>,
) -> Option<Vec<usize>> {
    if indices.len() < 3 {
        return None;
    }
    let mut points = Vec::<(usize, Vec3)>::new();
    for idx in indices {
        points.push((*idx, point_at(*idx)?));
    }
    let centroid = points
        .iter()
        .fold(Vec3::ZERO, |sum, (_, point)| sum + *point)
        / points.len() as f32;
    let view_dir = (centroid - camera_pos).normalize_or_zero();
    let mut right = view_dir.cross(Vec3::Z).normalize_or_zero();
    if right.length_squared() < 0.0001 {
        right = Vec3::X;
    }
    let up = right.cross(view_dir).normalize_or_zero();
    points.sort_by(|(_, a), (_, b)| {
        let da = *a - centroid;
        let db = *b - centroid;
        let aa = da.dot(up).atan2(da.dot(right));
        let ab = db.dot(up).atan2(db.dot(right));
        aa.partial_cmp(&ab).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut ordered = points.iter().map(|(idx, _)| *idx).collect::<Vec<_>>();
    let p0 = point_at(ordered[0])?;
    let p1 = point_at(ordered[1])?;
    let p2 = point_at(ordered[2])?;
    let normal = (p1 - p0).cross(p2 - p0).normalize_or_zero();
    let to_camera = (camera_pos - centroid).normalize_or_zero();
    if normal.dot(to_camera) > 0.0 {
        ordered[1..].reverse();
    }
    Some(ordered)
}

pub(super) fn apply_box_selection_set<T: Ord + Copy>(
    current: &mut BTreeSet<T>,
    incoming: BTreeSet<T>,
    mode: BoxSelectMode,
) {
    match mode {
        BoxSelectMode::Add => current.extend(incoming),
        BoxSelectMode::Subtract => {
            for item in incoming {
                current.remove(&item);
            }
        }
        BoxSelectMode::Toggle => {
            for item in incoming {
                if !current.insert(item) {
                    current.remove(&item);
                }
            }
        }
    }
}

pub(crate) fn box_select_editing_vertices(app: &mut AppState, start: Vec2, end: Vec2) -> bool {
    if app.active_tab != AppTab::Editing {
        return false;
    }
    let viewport = editing_preview_rect(app);
    let rect = normalized_screen_rect(start, end);
    if rect.w < 4.0 || rect.h < 4.0 {
        return false;
    }
    let multi_dff = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.multi_select && dff.open_models.len() > 1
    );
    if multi_dff {
        let selections = {
            let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
                return false;
            };
            dff.open_models
                .iter()
                .map(|model| match dff.select_mode {
                    EditingSelectMode::Vertex => (
                        model
                            .raw
                            .vertices
                            .iter()
                            .enumerate()
                            .filter_map(|(index, vertex)| {
                                world_to_screen(app, viewport, to_mq(*vertex))
                                    .filter(|screen| rect.contains(*screen))
                                    .map(|_| index)
                            })
                            .collect::<BTreeSet<_>>(),
                        BTreeSet::new(),
                        BTreeSet::new(),
                    ),
                    EditingSelectMode::Face => (
                        BTreeSet::new(),
                        model
                            .raw
                            .triangles
                            .iter()
                            .enumerate()
                            .filter_map(|(index, triangle)| {
                                let a = model.raw.vertices.get(triangle.a as usize)?;
                                let b = model.raw.vertices.get(triangle.b as usize)?;
                                let c = model.raw.vertices.get(triangle.c as usize)?;
                                let center = to_mq(V3 {
                                    x: (a.x + b.x + c.x) / 3.0,
                                    y: (a.y + b.y + c.y) / 3.0,
                                    z: (a.z + b.z + c.z) / 3.0,
                                });
                                world_to_screen(app, viewport, center)
                                    .filter(|screen| rect.contains(*screen))
                                    .map(|_| index)
                            })
                            .collect::<BTreeSet<_>>(),
                        BTreeSet::new(),
                    ),
                    EditingSelectMode::Edge => (
                        BTreeSet::new(),
                        BTreeSet::new(),
                        model
                            .raw
                            .triangles
                            .iter()
                            .flat_map(dff_triangle_edge_vertices)
                            .filter_map(|edge| {
                                let a = model.raw.vertices.get(edge.0)?;
                                let b = model.raw.vertices.get(edge.1)?;
                                let center = to_mq(V3 {
                                    x: (a.x + b.x) * 0.5,
                                    y: (a.y + b.y) * 0.5,
                                    z: (a.z + b.z) * 0.5,
                                });
                                world_to_screen(app, viewport, center)
                                    .filter(|screen| rect.contains(*screen))
                                    .map(|_| edge)
                            })
                            .collect::<BTreeSet<_>>(),
                    ),
                })
                .collect::<Vec<_>>()
        };
        let hits = selections
            .iter()
            .map(|(vertices, faces, edges)| vertices.len() + faces.len() + edges.len())
            .sum::<usize>();
        let mode = app.box_select_mode;
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            for (model, (vertices, faces, edges)) in dff.open_models.iter_mut().zip(selections) {
                match dff.select_mode {
                    EditingSelectMode::Vertex => {
                        apply_box_selection_set(&mut model.selected_vertices, vertices, mode);
                        model.selected_vertex = model.selected_vertices.iter().next_back().copied();
                        model.selected_face = None;
                        model.selected_faces.clear();
                        model.selected_edges.clear();
                    }
                    EditingSelectMode::Face => {
                        apply_box_selection_set(&mut model.selected_faces, faces, mode);
                        model.selected_face = model.selected_faces.iter().next_back().copied();
                        model.selected_vertex = None;
                        model.selected_vertices.clear();
                        model.selected_edges.clear();
                    }
                    EditingSelectMode::Edge => {
                        apply_box_selection_set(&mut model.selected_edges, edges, mode);
                        model.selected_face = None;
                        model.selected_faces.clear();
                        model.selected_vertex = None;
                        model.selected_vertices.clear();
                    }
                }
            }
            if let Some(active) = dff.open_models.get(dff.active_open_model).cloned() {
                dff.selected_face = active.selected_face;
                dff.selected_faces = active.selected_faces;
                dff.selected_edges = active.selected_edges;
                dff.selected_vertex = active.selected_vertex;
                dff.selected_vertices = active.selected_vertices;
                if let Some(face) = dff
                    .selected_face
                    .and_then(|face| dff.raw.triangles.get(face))
                {
                    dff.selected_material = face.material as usize;
                }
            }
        }
        app.status_message = format!(
            "Box {} {} item(s) across the open DFF models",
            mode.verb(),
            hits
        );
        return true;
    }
    enum BoxSelection {
        Dff(BTreeSet<usize>),
        DffFaces(BTreeSet<usize>),
        DffEdges(BTreeSet<(usize, usize)>),
        Col(BTreeSet<usize>),
        ColFaces(BTreeSet<usize>),
        ColEdges(BTreeSet<(usize, usize)>),
        Unsupported,
    }
    let selection = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if dff.select_mode == EditingSelectMode::Edge => {
            BoxSelection::DffEdges(
                dff.raw
                    .triangles
                    .iter()
                    .flat_map(dff_triangle_edge_vertices)
                    .filter_map(|edge| {
                        let a = dff.raw.vertices.get(edge.0)?;
                        let b = dff.raw.vertices.get(edge.1)?;
                        let mid = to_mq(V3 {
                            x: (a.x + b.x) * 0.5,
                            y: (a.y + b.y) * 0.5,
                            z: (a.z + b.z) * 0.5,
                        });
                        let screen = world_to_screen(app, viewport, mid)?;
                        rect.contains(screen).then_some(edge)
                    })
                    .collect(),
            )
        }
        Some(EditingAsset::Dff(dff)) if dff.select_mode == EditingSelectMode::Face => {
            BoxSelection::DffFaces(
                dff.raw
                    .triangles
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, tri)| {
                        let a = dff.raw.vertices.get(tri.a as usize)?;
                        let b = dff.raw.vertices.get(tri.b as usize)?;
                        let c = dff.raw.vertices.get(tri.c as usize)?;
                        let centroid = to_mq(V3 {
                            x: (a.x + b.x + c.x) / 3.0,
                            y: (a.y + b.y + c.y) / 3.0,
                            z: (a.z + b.z + c.z) / 3.0,
                        });
                        let screen = world_to_screen(app, viewport, centroid)?;
                        rect.contains(screen).then_some(idx)
                    })
                    .collect(),
            )
        }
        Some(EditingAsset::Dff(dff)) => BoxSelection::Dff(
            dff.raw
                .vertices
                .iter()
                .enumerate()
                .filter_map(|(idx, vertex)| {
                    let screen = world_to_screen(app, viewport, to_mq(*vertex))?;
                    rect.contains(screen).then_some(idx)
                })
                .collect(),
        ),
        Some(EditingAsset::Col(col)) if col.select_mode == EditingSelectMode::Face => {
            BoxSelection::ColFaces(
                col.mesh
                    .faces
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, face)| {
                        if col_generated_primitive_for_face(col, idx).is_some() {
                            return None;
                        }
                        let a = col.mesh.vertices.get(face.a as usize)?;
                        let b = col.mesh.vertices.get(face.b as usize)?;
                        let c = col.mesh.vertices.get(face.c as usize)?;
                        let screen = world_to_screen(
                            app,
                            viewport,
                            to_mq(V3 {
                                x: (a.x + b.x + c.x) / 3.0,
                                y: (a.y + b.y + c.y) / 3.0,
                                z: (a.z + b.z + c.z) / 3.0,
                            }),
                        )?;
                        rect.contains(screen).then_some(idx)
                    })
                    .collect(),
            )
        }
        Some(EditingAsset::Col(col)) if col.select_mode == EditingSelectMode::Edge => {
            BoxSelection::ColEdges(
                col.mesh
                    .faces
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| col_generated_primitive_for_face(col, *idx).is_none())
                    .flat_map(|(_, face)| col_face_edge_vertices(face))
                    .filter_map(|edge| {
                        if col_vertices_touch_generated_primitive(col, [edge.0, edge.1]) {
                            return None;
                        }
                        let a = col.mesh.vertices.get(edge.0)?;
                        let b = col.mesh.vertices.get(edge.1)?;
                        let mid = to_mq(V3 {
                            x: (a.x + b.x) * 0.5,
                            y: (a.y + b.y) * 0.5,
                            z: (a.z + b.z) * 0.5,
                        });
                        let screen = world_to_screen(app, viewport, mid)?;
                        rect.contains(screen).then_some(edge)
                    })
                    .collect(),
            )
        }
        Some(EditingAsset::Col(col)) => BoxSelection::Col(
            col.mesh
                .vertices
                .iter()
                .enumerate()
                .filter_map(|(idx, vertex)| {
                    if col_generated_primitive_for_vertex(col, idx).is_some() {
                        return None;
                    }
                    let screen = world_to_screen(app, viewport, to_mq(*vertex))?;
                    rect.contains(screen).then_some(idx)
                })
                .collect(),
        ),
        _ => BoxSelection::Unsupported,
    };
    let mode = app.box_select_mode;
    match (selection, app.editing.asset.as_mut()) {
        (BoxSelection::Dff(selected), Some(EditingAsset::Dff(dff))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 DFF vertices".to_string();
                return true;
            }
            let active = selected.iter().next_back().copied();
            apply_box_selection_set(&mut dff.selected_vertices, selected, mode);
            dff.selected_faces.clear();
            dff.selected_edges.clear();
            dff.selected_vertex = dff.selected_vertices.iter().next_back().copied().or(active);
            dff.selected_face = dff
                .selected_vertex
                .and_then(|vertex| dff_face_for_vertex(dff, vertex));
            if let Some(face) = dff.selected_face.and_then(|idx| dff.raw.triangles.get(idx)) {
                dff.selected_material = face.material as usize;
            }
            app.status_message = format!(
                "Box {} DFF vertices; {} selected",
                mode.verb(),
                dff.selected_vertices.len()
            );
            true
        }
        (BoxSelection::DffFaces(selected), Some(EditingAsset::Dff(dff))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 DFF faces".to_string();
                return true;
            }
            apply_box_selection_set(&mut dff.selected_faces, selected, mode);
            dff.selected_face = dff.selected_faces.iter().next_back().copied();
            dff.selected_vertex = None;
            dff.selected_vertices.clear();
            dff.selected_edges.clear();
            if let Some(face) = dff.selected_face.and_then(|idx| dff.raw.triangles.get(idx)) {
                dff.selected_material = face.material as usize;
            }
            app.status_message = format!(
                "Box {} DFF faces; {} selected",
                mode.verb(),
                dff.selected_faces.len()
            );
            true
        }
        (BoxSelection::DffEdges(selected), Some(EditingAsset::Dff(dff))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 DFF edges".to_string();
                return true;
            }
            let active = selected.iter().next_back().copied();
            apply_box_selection_set(&mut dff.selected_edges, selected, mode);
            dff.selected_faces.clear();
            dff.selected_face = None;
            dff.selected_vertices.clear();
            dff.selected_vertex = None;
            if let Some(material) = active.and_then(|edge| dff_edge_material(&dff.raw, edge, None))
            {
                dff.selected_material = material as usize;
            }
            app.status_message = format!(
                "Box {} DFF edges; {} selected",
                mode.verb(),
                dff.selected_edges.len()
            );
            true
        }
        (BoxSelection::Col(selected), Some(EditingAsset::Col(col))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 COL vertices".to_string();
                return true;
            }
            let active = selected.iter().next_back().copied();
            apply_box_selection_set(&mut col.selected_vertices, selected, mode);
            col.selected_faces.clear();
            if let Some((face, slot)) = col
                .selected_vertices
                .iter()
                .next_back()
                .copied()
                .or(active)
                .and_then(|vertex| col_face_slot_for_vertex(col, vertex))
            {
                col.selected_face = face;
                col.selected_vertex = slot;
            }
            app.status_message = format!(
                "Box {} COL vertices; {} selected",
                mode.verb(),
                col.selected_vertices.len()
            );
            true
        }
        (BoxSelection::ColFaces(selected), Some(EditingAsset::Col(col))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 COL faces".to_string();
                return true;
            }
            apply_box_selection_set(&mut col.selected_faces, selected, mode);
            col.selected_face = col
                .selected_faces
                .iter()
                .next_back()
                .copied()
                .unwrap_or(usize::MAX);
            col.selected_vertex = 0;
            col.selected_vertices.clear();
            col.selected_primitive = None;
            app.status_message = format!(
                "Box {} COL faces; {} selected",
                mode.verb(),
                col.selected_faces.len()
            );
            true
        }
        (BoxSelection::ColEdges(selected), Some(EditingAsset::Col(col))) => {
            if selected.is_empty() {
                app.status_message = "Box selected 0 COL edges".to_string();
                return true;
            }
            apply_box_selection_set(&mut col.selected_edges, selected, mode);
            col.selected_faces.clear();
            col.selected_vertices.clear();
            col.selected_primitive = None;
            app.status_message = format!(
                "Box {} COL edges; {} selected",
                mode.verb(),
                col.selected_edges.len()
            );
            true
        }
        _ => false,
    }
}

pub(super) const LINKED_SELECTION_POSITION_SCALE: f32 = 1000.0;

pub(super) fn linked_selection_position_key(vertex: V3) -> Result<[i32; 3], String> {
    if !vertex.x.is_finite() || !vertex.y.is_finite() || !vertex.z.is_finite() {
        return Err("mesh contains a non-finite vertex".to_string());
    }
    let scaled = [
        vertex.x * LINKED_SELECTION_POSITION_SCALE,
        vertex.y * LINKED_SELECTION_POSITION_SCALE,
        vertex.z * LINKED_SELECTION_POSITION_SCALE,
    ];
    if scaled
        .iter()
        .any(|value| *value < i32::MIN as f32 || *value > i32::MAX as f32)
    {
        return Err("mesh vertex exceeds linked-selection coordinate limits".to_string());
    }
    Ok(scaled.map(|value| value.round() as i32))
}

pub(super) fn linked_face_component(
    face_positions: &[[[i32; 3]; 3]],
    seed_face: usize,
) -> Result<Vec<usize>, String> {
    if seed_face >= face_positions.len() {
        return Err("the hovered face no longer exists".to_string());
    }
    let mut faces_by_position = HashMap::<[i32; 3], Vec<usize>>::new();
    for (face_index, positions) in face_positions.iter().enumerate() {
        for (slot, position) in positions.iter().copied().enumerate() {
            if positions[..slot].contains(&position) {
                continue;
            }
            faces_by_position
                .entry(position)
                .or_default()
                .push(face_index);
        }
    }

    let mut visited = vec![false; face_positions.len()];
    let mut stack = vec![seed_face];
    visited[seed_face] = true;
    let mut linked = Vec::new();
    while let Some(face_index) = stack.pop() {
        linked.push(face_index);
        for position in face_positions[face_index] {
            let Some(neighbors) = faces_by_position.get(&position) else {
                continue;
            };
            for neighbor in neighbors.iter().copied() {
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
    }
    linked.sort_unstable();
    Ok(linked)
}

pub(super) fn request_editing_linked_selection(app: &mut AppState) {
    if app.editing.linked_selection_job.is_some() {
        app.status_message = "Linked selection is already running".to_string();
        return;
    }
    let (kind, asset_name, seed_face, face_count, clear_existing) = match app.editing.asset.as_ref()
    {
        Some(EditingAsset::Dff(dff)) => {
            if dff.fracture_preview_started_at.is_some() {
                app.status_message =
                    "Reset the fracture preview before selecting linked geometry".to_string();
                return;
            }
            let Some(seed_face) = dff.hovered_face else {
                app.status_message = "Hover a DFF face before pressing L".to_string();
                return;
            };
            (
                EditingLinkedAssetKind::Dff,
                dff.name.clone(),
                seed_face,
                dff.raw.triangles.len(),
                dff.select_mode != EditingSelectMode::Face,
            )
        }
        Some(EditingAsset::Col(col)) => {
            let Some(seed_face) = col.hovered_face else {
                app.status_message = "Hover a COL face before pressing L".to_string();
                return;
            };
            if col_generated_primitive_for_face(col, seed_face).is_some() {
                app.status_message =
                    "Linked selection does not edit generated primitive faces; select the capsule or rotated box instead"
                        .to_string();
                return;
            }
            (
                EditingLinkedAssetKind::Col,
                col.name.clone(),
                seed_face,
                col.mesh.faces.len(),
                col.select_mode != EditingSelectMode::Face,
            )
        }
        _ => return,
    };
    if seed_face >= face_count {
        app.status_message = "The hovered face no longer exists".to_string();
        return;
    }
    let deselect = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    app.editing.linked_selection_job = Some(EditingLinkedSelectionJob {
        kind,
        asset_name,
        seed_face,
        deselect,
        face_count,
        snapshot_index: 0,
        face_positions: Vec::new(),
        rx: None,
        result: None,
        apply_index: 0,
        apply_started: false,
        clear_existing,
        changed: 0,
        started_at: Instant::now(),
    });
    app.status_message = if deselect {
        "Preparing linked-island deselection...".to_string()
    } else {
        "Preparing linked-island selection...".to_string()
    };
}

pub(super) fn linked_selection_asset_is_current(
    app: &AppState,
    job: &EditingLinkedSelectionJob,
) -> bool {
    match (&app.editing.asset, job.kind) {
        (Some(EditingAsset::Dff(dff)), EditingLinkedAssetKind::Dff) => {
            editing_key(&dff.name) == editing_key(&job.asset_name)
                && dff.raw.triangles.len() == job.face_count
        }
        (Some(EditingAsset::Col(col)), EditingLinkedAssetKind::Col) => {
            editing_key(&col.name) == editing_key(&job.asset_name)
                && col.mesh.faces.len() == job.face_count
        }
        _ => false,
    }
}

pub(super) fn linked_selection_face_positions(
    app: &AppState,
    kind: EditingLinkedAssetKind,
    face_index: usize,
) -> Result<[[i32; 3]; 3], String> {
    let (vertices, indices): (&[V3], [usize; 3]) =
        match (&app.editing.asset, kind) {
            (Some(EditingAsset::Dff(dff)), EditingLinkedAssetKind::Dff) => {
                let tri =
                    dff.raw.triangles.get(face_index).ok_or_else(|| {
                        "DFF topology changed during linked selection".to_string()
                    })?;
                (
                    &dff.raw.vertices,
                    [tri.a as usize, tri.b as usize, tri.c as usize],
                )
            }
            (Some(EditingAsset::Col(col)), EditingLinkedAssetKind::Col) => {
                let face =
                    col.mesh.faces.get(face_index).ok_or_else(|| {
                        "COL topology changed during linked selection".to_string()
                    })?;
                (
                    &col.mesh.vertices,
                    [face.a as usize, face.b as usize, face.c as usize],
                )
            }
            _ => return Err("The edited asset changed during linked selection".to_string()),
        };
    let mut positions = [[0i32; 3]; 3];
    for (slot, vertex_index) in indices.into_iter().enumerate() {
        let vertex = vertices
            .get(vertex_index)
            .copied()
            .ok_or_else(|| format!("face {face_index} references an invalid vertex"))?;
        positions[slot] = linked_selection_position_key(vertex)?;
    }
    Ok(positions)
}

pub(crate) fn update_editing_linked_selection_job(app: &mut AppState) {
    const SNAPSHOT_BATCH_LIMIT: usize = 2048;
    const APPLY_BATCH_LIMIT: usize = 2048;
    const FRAME_BUDGET: Duration = Duration::from_millis(4);

    let Some(mut job) = app.editing.linked_selection_job.take() else {
        return;
    };
    if !linked_selection_asset_is_current(app, &job) {
        app.status_message =
            "Linked selection cancelled because the edited mesh changed".to_string();
        return;
    }

    if job.rx.is_none() && job.result.is_none() {
        let started = Instant::now();
        let mut processed = 0usize;
        while job.snapshot_index < job.face_count
            && processed < SNAPSHOT_BATCH_LIMIT
            && started.elapsed() < FRAME_BUDGET
        {
            match linked_selection_face_positions(app, job.kind, job.snapshot_index) {
                Ok(positions) => job.face_positions.push(positions),
                Err(error) => {
                    app.status_message = format!("Linked selection failed: {error}");
                    return;
                }
            }
            job.snapshot_index += 1;
            processed += 1;
        }
        if job.snapshot_index < job.face_count {
            app.status_message = format!(
                "Preparing linked selection... {}/{} faces",
                job.snapshot_index, job.face_count
            );
            app.editing.linked_selection_job = Some(job);
            return;
        }
        let face_positions = std::mem::take(&mut job.face_positions);
        let seed_face = job.seed_face;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result =
                std::panic::catch_unwind(|| linked_face_component(&face_positions, seed_face))
                    .map_err(|panic| {
                        panic
                            .downcast_ref::<&str>()
                            .map(|message| (*message).to_string())
                            .or_else(|| panic.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "unknown linked-selection worker panic".to_string())
                    })
                    .and_then(|result| result);
            let _ = tx.send(result);
        });
        job.rx = Some(rx);
        app.status_message = "Finding connected geometry in the background...".to_string();
        app.editing.linked_selection_job = Some(job);
        return;
    }

    if job.result.is_none() {
        let Some(rx) = job.rx.as_ref() else {
            app.status_message = "Linked-selection worker failed to start".to_string();
            return;
        };
        match rx.try_recv() {
            Ok(Ok(linked)) => job.result = Some(linked),
            Ok(Err(error)) => {
                app.status_message = format!("Linked selection failed: {error}");
                return;
            }
            Err(mpsc::TryRecvError::Empty) => {
                app.editing.linked_selection_job = Some(job);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                app.status_message =
                    "Linked-selection worker disconnected unexpectedly".to_string();
                return;
            }
        }
    }

    if !job.apply_started {
        match app.editing.asset.as_mut() {
            Some(EditingAsset::Dff(dff)) => {
                if job.clear_existing && !job.deselect {
                    dff.selected_faces.clear();
                    dff.selected_face = None;
                }
                dff.select_mode = EditingSelectMode::Face;
                dff.selected_edges.clear();
                dff.selected_vertex = None;
                dff.selected_vertices.clear();
            }
            Some(EditingAsset::Col(col)) => {
                if job.clear_existing && !job.deselect {
                    col.selected_faces.clear();
                    col.selected_face = usize::MAX;
                }
                col.select_mode = EditingSelectMode::Face;
                col.selected_edges.clear();
                col.selected_vertex = 0;
                col.selected_vertices.clear();
                col.selected_primitive = None;
            }
            _ => unreachable!("linked-selection asset was checked before applying"),
        }
        job.apply_started = true;
    }

    let linked = job
        .result
        .as_ref()
        .expect("linked-selection result exists while applying");
    let started = Instant::now();
    let mut processed = 0usize;
    while job.apply_index < linked.len()
        && processed < APPLY_BATCH_LIMIT
        && started.elapsed() < FRAME_BUDGET
    {
        let face = linked[job.apply_index];
        let changed = match app.editing.asset.as_mut() {
            Some(EditingAsset::Dff(dff)) => {
                if job.deselect {
                    dff.selected_faces.remove(&face)
                } else {
                    dff.selected_faces.insert(face)
                }
            }
            Some(EditingAsset::Col(col)) => {
                if job.deselect {
                    col.selected_faces.remove(&face)
                } else {
                    col.selected_faces.insert(face)
                }
            }
            _ => false,
        };
        job.changed += usize::from(changed);
        job.apply_index += 1;
        processed += 1;
    }
    if job.apply_index < linked.len() {
        app.status_message = format!(
            "Applying linked selection... {}/{} faces",
            job.apply_index,
            linked.len()
        );
        app.editing.linked_selection_job = Some(job);
        return;
    }

    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            dff.selected_face = if job.deselect {
                dff.selected_faces.iter().next_back().copied()
            } else {
                if let Some(tri) = dff.raw.triangles.get(job.seed_face) {
                    dff.selected_material = tri.material as usize;
                }
                Some(job.seed_face)
            };
        }
        Some(EditingAsset::Col(col)) => {
            col.selected_face = if job.deselect {
                col.selected_faces
                    .iter()
                    .next_back()
                    .copied()
                    .unwrap_or(usize::MAX)
            } else {
                job.seed_face
            };
        }
        _ => unreachable!("linked-selection asset was checked before finalizing"),
    }
    let action = if job.deselect {
        "Deselected"
    } else {
        "Selected"
    };
    app.status_message = format!(
        "{action} linked {} island: {} face{} changed ({:.1}s)",
        match job.kind {
            EditingLinkedAssetKind::Dff => "DFF",
            EditingLinkedAssetKind::Col => "COL",
        },
        job.changed,
        if job.changed == 1 { "" } else { "s" },
        job.started_at.elapsed().as_secs_f32()
    );
}
