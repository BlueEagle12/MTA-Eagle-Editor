use super::*;

pub(crate) fn missing_col_count(app: &AppState) -> usize {
    app.definitions
        .values()
        .filter(|def| !app.readonly_definition_ids.contains(&def.id))
        .filter(|def| {
            def.attrs
                .get("col")
                .is_none_or(|value| value.trim().is_empty())
        })
        .count()
}

pub(crate) fn assign_missing_cols_from_dff(app: &mut AppState) -> usize {
    let mut assigned = 0;
    for def in app.definitions.values_mut() {
        if app.readonly_definition_ids.contains(&def.id) {
            continue;
        }
        if def
            .attrs
            .get("col")
            .is_none_or(|value| value.trim().is_empty())
        {
            let col = def
                .attrs
                .get("dff")
                .cloned()
                .filter(|value| !value.trim().is_empty())
                .map(|value| normalize_legacy_light_mapper_asset_stem(&value))
                .unwrap_or_else(|| def.id.clone());
            def.attrs.insert("col".to_string(), col);
            assigned += 1;
        }
    }
    assigned
}

pub(crate) fn remove_loose_asset_file(root: &Path, key: &str) -> bool {
    for dir in [
        "imgs",
        "Imgs",
        "models",
        "Models",
        "textures",
        "Textures",
        "txd_build",
        "TXD_Build",
    ] {
        let path = root.join(dir);
        if !path.exists() {
            continue;
        }
        for entry in WalkDir::new(&path).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let Some(name) = entry.path().file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if lower(name) == key && fs::remove_file(entry.path()).is_ok() {
                return true;
            }
        }
    }
    false
}

pub(super) struct PurgeUnusedFileResult {
    pub(super) removed_wip_loose: usize,
    pub(super) pruned_wip_archive: usize,
    pub(super) errors: Vec<String>,
}

pub(crate) struct PurgeUnusedJob {
    rx: mpsc::Receiver<PurgeUnusedFileResult>,
    progress_rx: mpsc::Receiver<String>,
    unused_keys: Vec<String>,
    unused_definitions: Vec<String>,
    loose_count: usize,
    packed_count: usize,
    worker_result: Option<PurgeUnusedFileResult>,
    next_definition: usize,
    next_key: usize,
    removed_definitions: usize,
    started_at: Instant,
}

pub(crate) fn validation_operation_conflict(app: &AppState) -> Option<&'static str> {
    if let Some(conflict) = active_conflicting_save_job(app) {
        return Some(conflict);
    }
    if app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some() {
        Some("collision generation")
    } else if app.corona_generation_job.is_some() {
        Some("2DFX corona generation")
    } else if app.day_night_merge_job.is_some() {
        Some("day/night variant merge")
    } else if app.light_lod_job.is_some() || app.lod_generation_job.is_some() {
        Some("LOD generation")
    } else if app.fracture_generation_job.is_some() {
        Some("fracture generation")
    } else if app.dff_geometry_job.is_some() || app.dff_material_limit_repair_job.is_some() {
        Some("DFF geometry operation")
    } else if app.instance_lod_removal_job.is_some() {
        Some("instance LOD removal")
    } else {
        None
    }
}

pub(super) fn request_save_before_cleanup(
    app: &mut AppState,
    action: ConfirmAction,
    tool_name: &str,
) -> bool {
    if !has_unsaved_changes(app) && !editing_dirty(app) {
        return false;
    }
    app.confirm_dialog = Some(ConfirmDialog {
        action,
        title: "Save Before Cleanup".to_string(),
        body: format!("Save pending project changes before running {tool_name}?"),
        detail: format!(
            "{tool_name} analyzes and may rewrite project assets. Saving first promotes generated LODs and all other staged DFF, TXD, COL, definition, and map changes so the tool uses a consistent saved baseline. After Save succeeds, {tool_name} will continue automatically."
        ),
        primary_label: "Save".to_string(),
        secondary_label: None,
        secondary_action: None,
    });
    app.status_message = format!("Save pending changes before running {tool_name}.");
    true
}

pub(crate) fn request_purge_unused_assets(app: &mut AppState) {
    if app.purge_unused_job.is_some() {
        app.status_message = "Unused-asset purge is already running.".to_string();
        return;
    }
    if let Some(conflict) = validation_operation_conflict(app) {
        app.status_message =
            format!("Wait for the background {conflict} to finish before reviewing a purge.");
        return;
    }
    if request_save_before_cleanup(app, ConfirmAction::ReviewPurgeUnused, "unused-asset purge") {
        return;
    }
    ensure_validation_cache(app);
    let Some(summary) = app.validation_cache.as_ref() else {
        return;
    };
    let assets = summary.unused_dffs.len() + summary.unused_cols.len() + summary.unused_txds.len();
    let definitions = summary.unused_definitions.len();
    if assets == 0 && definitions == 0 {
        app.status_message = "Nothing to purge: all definitions and assets are in use.".to_string();
        return;
    }
    let loose = summary
        .unused_dffs
        .iter()
        .chain(summary.unused_cols.iter())
        .chain(summary.unused_txds.iter())
        .filter(|key| {
            summary.loose_dffs.contains(*key)
                || summary.loose_cols.contains(*key)
                || summary.loose_txds.contains(*key)
        })
        .count();
    let packed = summary
        .unused_dffs
        .iter()
        .chain(summary.unused_cols.iter())
        .chain(summary.unused_txds.iter())
        .filter(|key| {
            summary.img_dffs.contains(*key)
                || summary.img_cols.contains(*key)
                || summary.img_txds.contains(*key)
        })
        .count();
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::PurgeUnused,
        title: "Review Unused-Asset Purge".to_string(),
        body: format!(
            "Stage {assets} unused asset(s) and remove {definitions} unused definition(s)?"
        ),
        detail: format!(
            "{loose} loose and {packed} packed asset(s) are included. WIP loose files and WIP IMG entries are removed now; packed project IMG entries are removed on Resource Save. This external cleanup clears the entire undo and redo history."
        ),
        primary_label: "Purge and Clear History".to_string(),
        secondary_label: None,
        secondary_action: None,
    });
}

pub(super) fn purge_wip_files(
    root: PathBuf,
    unused_keys: HashSet<String>,
    progress_tx: mpsc::Sender<String>,
) -> PurgeUnusedFileResult {
    let wip_root = wip_root_path(&root);
    let mut removed_wip_loose = 0usize;
    let mut errors = Vec::new();
    let _ = progress_tx.send("Scanning WIP asset folders...".to_string());
    for dir in [
        "imgs",
        "Imgs",
        "models",
        "Models",
        "textures",
        "Textures",
        "txd_build",
        "TXD_Build",
    ] {
        let path = wip_root.join(dir);
        if !path.exists() {
            continue;
        }
        for entry in WalkDir::new(&path).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let Some(name) = entry.path().file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if unused_keys.contains(&lower(name)) {
                match fs::remove_file(entry.path()) {
                    Ok(()) => removed_wip_loose += 1,
                    Err(err) => errors.push(format!("{}: {err}", entry.path().display())),
                }
            }
        }
    }

    let _ = progress_tx.send("Pruning unused entries from the WIP IMG...".to_string());
    let mut pruned_wip_archive = 0usize;
    if !unused_keys.is_empty() {
        if !wip_root.join("imgs").join(REPLACEMENT_IMG).is_file()
            && let Err(err) = copy_replacement_archive(&root, &wip_root)
        {
            errors.push(format!("Could not prepare WIP IMG: {err}"));
        }
        match remove_replacement_archive_entries(&wip_root, &unused_keys) {
            Ok(count) => pruned_wip_archive = count,
            Err(err) => errors.push(format!("Could not prune WIP IMG: {err}")),
        }
    }
    PurgeUnusedFileResult {
        removed_wip_loose,
        pruned_wip_archive,
        errors,
    }
}

pub(crate) fn start_purge_unused_assets(app: &mut AppState) {
    if app.purge_unused_job.is_some() {
        return;
    }
    if let Some(conflict) = validation_operation_conflict(app) {
        app.status_message =
            format!("Wait for the background {conflict} to finish before purging.");
        return;
    }
    ensure_validation_cache(app);
    let Some(summary) = app.validation_cache.as_ref() else {
        return;
    };
    let unused_keys = summary
        .unused_dffs
        .iter()
        .chain(summary.unused_cols.iter())
        .chain(summary.unused_txds.iter())
        .cloned()
        .collect::<HashSet<_>>();
    let loose_count = unused_keys
        .iter()
        .filter(|key| {
            summary.loose_dffs.contains(*key)
                || summary.loose_cols.contains(*key)
                || summary.loose_txds.contains(*key)
        })
        .count();
    let packed_count = unused_keys
        .iter()
        .filter(|key| {
            summary.img_dffs.contains(*key)
                || summary.img_cols.contains(*key)
                || summary.img_txds.contains(*key)
        })
        .count();
    let unused_definitions = summary.unused_definitions.clone();
    if unused_keys.is_empty() && unused_definitions.is_empty() {
        app.status_message = "Nothing to purge: validation results changed.".to_string();
        return;
    }

    let root = app.root.clone();
    let worker_keys = unused_keys.clone();
    let (tx, rx) = mpsc::channel();
    let (progress_tx, progress_rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| purge_wip_files(root, worker_keys, progress_tx))
            .unwrap_or_else(|_| PurgeUnusedFileResult {
                removed_wip_loose: 0,
                pruned_wip_archive: 0,
                errors: vec![
                    "Unused-asset purge worker panicked; review the WIP files before saving."
                        .to_string(),
                ],
            });
        let _ = tx.send(result);
    });
    app.purge_unused_job = Some(PurgeUnusedJob {
        rx,
        progress_rx,
        unused_keys: unused_keys.into_iter().collect(),
        unused_definitions,
        loose_count,
        packed_count,
        worker_result: None,
        next_definition: 0,
        next_key: 0,
        removed_definitions: 0,
        started_at: Instant::now(),
    });
    app.status_message = "Purging unused WIP assets in the background...".to_string();
}

pub(crate) fn update_purge_unused_assets(app: &mut AppState) {
    let Some(mut job) = app.purge_unused_job.take() else {
        return;
    };
    while let Ok(progress) = job.progress_rx.try_recv() {
        app.status_message = progress;
    }
    if job.worker_result.is_none() {
        match job.rx.try_recv() {
            Ok(result) => job.worker_result = Some(result),
            Err(mpsc::TryRecvError::Empty) => {
                app.purge_unused_job = Some(job);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                app.status_message = "Unused-asset purge worker stopped unexpectedly.".to_string();
                set_save_log(
                    app,
                    "Unused-asset purge failed",
                    vec![app.status_message.clone()],
                    true,
                );
                return;
            }
        }
    }

    let frame_started = Instant::now();
    let mut applied = 0usize;
    while applied < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && frame_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET
    {
        if let Some(id) = job.unused_definitions.get(job.next_definition) {
            job.removed_definitions += usize::from(app.definitions.remove(id).is_some());
            app.readonly_definition_ids.remove(id);
            job.next_definition += 1;
            applied += 1;
            continue;
        }
        if let Some(key) = job.unused_keys.get(job.next_key) {
            app.pending_asset_deletes.insert(key.clone());
            job.next_key += 1;
            applied += 1;
            continue;
        }
        break;
    }
    if job.next_definition < job.unused_definitions.len() || job.next_key < job.unused_keys.len() {
        let total = job.unused_definitions.len() + job.unused_keys.len();
        let done = job.next_definition + job.next_key;
        app.status_message = format!("Applying purge results... {done}/{total}");
        app.purge_unused_job = Some(job);
        return;
    }

    let result = job.worker_result.take().unwrap();
    let changed = job.removed_definitions > 0 || !job.unused_keys.is_empty();
    if changed {
        clear_history_for_external_change(app);
        app.asset_browser.entries_cache_fingerprint = None;
    }
    if let Some(summary) = app.validation_cache.as_mut() {
        let keys = job.unused_keys.iter().cloned().collect::<HashSet<_>>();
        let definitions = job
            .unused_definitions
            .iter()
            .cloned()
            .collect::<HashSet<_>>();
        summary.unused_dffs.retain(|key| !keys.contains(key));
        summary.unused_cols.retain(|key| !keys.contains(key));
        summary.unused_txds.retain(|key| !keys.contains(key));
        summary
            .unused_definitions
            .retain(|id| !definitions.contains(id));
        summary.img_dffs.retain(|key| !keys.contains(key));
        summary.img_cols.retain(|key| !keys.contains(key));
        summary.img_txds.retain(|key| !keys.contains(key));
        summary.loose_dffs.retain(|key| !keys.contains(key));
        summary.loose_cols.retain(|key| !keys.contains(key));
        summary.loose_txds.retain(|key| !keys.contains(key));
        clamp_validation_list_scroll(app);
    }
    let elapsed = job.started_at.elapsed().as_secs_f32();
    app.status_message = format!(
        "Purge staged in {elapsed:.1}s: removed {} definition(s), staged {} asset(s) ({} loose, {} packed), deleted {} WIP loose file(s), and pruned {} WIP IMG entry(s). Packed project IMG entries are removed on Resource Save.{}",
        job.removed_definitions,
        job.unused_keys.len(),
        job.loose_count,
        job.packed_count,
        result.removed_wip_loose,
        result.pruned_wip_archive,
        if changed {
            " Undo and redo history cleared."
        } else {
            ""
        }
    );
    let mut log = vec![app.status_message.clone()];
    log.extend(result.errors.iter().cloned());
    set_save_log(
        app,
        if result.errors.is_empty() {
            "Unused-asset purge completed"
        } else {
            "Unused-asset purge completed with warnings"
        },
        log,
        !result.errors.is_empty(),
    );
}

pub(crate) fn request_fix_lods(app: &mut AppState) {
    if let Some(conflict) = validation_operation_conflict(app) {
        app.status_message =
            format!("Wait for the background {conflict} to finish before repairing LODs.");
        return;
    }
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::FixLods,
        title: "Review LOD Repairs".to_string(),
        body: "Apply all automatic LOD repairs to the loaded scene?".to_string(),
        detail: "This removes live orphan LOD placements, assigns matching uniqueID values to ambiguous repeated LOD pairs, matches each LOD's Building/Object type to its base element, and recalculates LOD/detail definition draw distances. The complete operation is recorded as one undo step.".to_string(),
        primary_label: "Apply LOD Repairs".to_string(),
        secondary_label: None,
        secondary_action: None,
    });
}

pub(crate) fn fix_lods_confirmed(app: &mut AppState) {
    let before = world_history_snapshot(app);
    let assigned = fix_repeated_lod_unique_ids(app);
    let removed = remove_orphan_lods(app);
    let typed = fix_lod_types(app);
    let (lod_distances, detail_distances) = fix_lod_distances(app);
    if removed > 0 || typed > 0 {
        invalidate_outliner_labels(app);
        rebuild_outliner_filter(app);
    }
    if assigned > 0 || removed > 0 || typed > 0 {
        rebuild_render_cells(app);
    }
    commit_world_history(app, "Fix LODs", before);
    app.status_message = format!(
        "LOD repairs complete: removed {removed} orphan LOD(s), paired {assigned} repeated LOD(s), matched {typed} LOD type(s) to their base elements, and updated draw distance on {lod_distances} LOD and {detail_distances} detail definition(s)."
    );
}

pub(super) fn texture_contents_equal(a: &TxdTextureContent, b: &TxdTextureContent) -> bool {
    a.width == b.width
        && a.height == b.height
        && a.sampler == b.sampler
        && a.has_alpha == b.has_alpha
        && a.rgba_len == b.rgba_len
        && a.fingerprint == b.fingerprint
}

pub(super) fn txd_content_match(
    a: &[TxdTextureContent],
    b: &[TxdTextureContent],
) -> Option<(bool, usize)> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let by_name_b = b
        .iter()
        .map(|texture| (texture.name.as_str(), texture))
        .collect::<HashMap<_, _>>();
    for texture in a {
        if let Some(other) = by_name_b.get(texture.name.as_str())
            && !texture_contents_equal(texture, other)
        {
            // A same-name/different-image collision is never safe to merge.
            return None;
        }
    }
    let mut matched_b = HashSet::new();
    let mut matches = 0usize;
    for texture in a {
        if let Some((idx, _)) = b
            .iter()
            .enumerate()
            .find(|(idx, other)| !matched_b.contains(idx) && texture_contents_equal(texture, other))
        {
            matched_b.insert(idx);
            matches += 1;
        }
    }
    let exact = matches == a.len() && matches == b.len();
    let mostly_matching = matches >= 2
        && matches.saturating_mul(4) >= a.len().saturating_mul(3)
        && matches.saturating_mul(4) >= b.len().saturating_mul(3);
    (exact || mostly_matching).then_some((exact, matches))
}

pub(super) fn merged_txd_content_set(
    retained: &[TxdTextureContent],
    donor: &[TxdTextureContent],
) -> Option<Vec<TxdTextureContent>> {
    txd_content_match(retained, donor)?;
    let mut merged = retained.to_vec();
    for texture in donor {
        if let Some(same_name) = merged.iter().find(|item| item.name == texture.name) {
            if !texture_contents_equal(same_name, texture) {
                return None;
            }
            continue;
        }
        if merged
            .iter()
            .any(|item| texture_contents_equal(item, texture))
        {
            continue;
        }
        merged.push(texture.clone());
    }
    merged.sort_by(|a, b| a.name.cmp(&b.name));
    Some(merged)
}

pub(super) fn stable_bytes_fingerprint(bytes: &[u8]) -> [u64; 2] {
    let mut a = 0xcbf2_9ce4_8422_2325u64;
    let mut b = 0x9e37_79b9_7f4a_7c15u64;
    for (idx, value) in bytes.iter().copied().enumerate() {
        a ^= value as u64;
        a = a.wrapping_mul(0x1000_0000_01b3);
        b ^= (value as u64).wrapping_add((idx as u64).rotate_left(17));
        b = b.rotate_left(9).wrapping_mul(0x9ddf_ea08_eb38_2d69);
    }
    [a, b]
}

pub(super) fn plan_txd_consolidations(
    prepared: &BTreeMap<String, Vec<TxdTextureContent>>,
    source_fingerprints: &BTreeMap<String, [u64; 2]>,
    referenced: &HashSet<String>,
    _warnings: &mut Vec<String>,
) -> Vec<TxdConsolidation> {
    let contents = prepared
        .iter()
        .filter(|(name, _)| referenced.contains(*name))
        .map(|(name, textures)| (name.clone(), textures.clone()))
        .collect::<BTreeMap<_, _>>();
    let names = contents.keys().cloned().collect::<Vec<_>>();
    let mut assigned = HashSet::<String>::new();
    let mut plans = Vec::new();
    for retained in &names {
        if assigned.contains(retained) {
            continue;
        }
        let Some(initial) = contents.get(retained) else {
            continue;
        };
        let mut merged = initial.clone();
        let mut donors = Vec::new();
        let mut all_exact = true;
        for donor in names.iter().filter(|name| *name > retained) {
            if assigned.contains(donor) {
                continue;
            }
            let Some(donor_contents) = contents.get(donor) else {
                continue;
            };
            let Some((exact, _)) = txd_content_match(&merged, donor_contents) else {
                continue;
            };
            let Some(next) = merged_txd_content_set(&merged, donor_contents) else {
                continue;
            };
            merged = next;
            all_exact &= exact;
            donors.push(donor.clone());
            assigned.insert(donor.clone());
        }
        if !donors.is_empty() {
            let group_names = std::iter::once(retained)
                .chain(donors.iter())
                .cloned()
                .collect::<Vec<_>>();
            plans.push(TxdConsolidation {
                retained: retained.clone(),
                donors,
                exact: all_exact,
                source_fingerprints: group_names
                    .into_iter()
                    .filter_map(|name| {
                        source_fingerprints
                            .get(&name)
                            .copied()
                            .map(|fingerprint| (name, fingerprint))
                    })
                    .collect(),
            });
        }
    }
    plans
}

pub(super) fn merge_txd_bytes(
    mut retained_bytes: Vec<u8>,
    donor_bytes: &[u8],
) -> Result<(Vec<u8>, HashMap<String, String>, usize), String> {
    let mut retained = parse_txd_texture_contents(&retained_bytes)?;
    let donor = parse_txd_texture_contents_with_natives(donor_bytes)?;
    txd_content_match(&retained, &donor).ok_or_else(|| {
        "TXDs are no longer sufficiently similar or contain a name conflict".to_string()
    })?;
    let mut renames = HashMap::new();
    let mut added = 0usize;
    for texture in donor {
        if let Some(existing) = retained.iter().find(|item| item.name == texture.name) {
            if !texture_contents_equal(existing, &texture) {
                return Err(format!(
                    "{} has meaningfully different image data in both TXDs",
                    texture.name
                ));
            }
            continue;
        }
        if let Some(existing) = retained
            .iter()
            .find(|item| texture_contents_equal(item, &texture))
        {
            renames.insert(texture.name.clone(), existing.name.clone());
            continue;
        }
        retained_bytes =
            append_texture_native_to_txd(retained_bytes, &texture.native, &texture.name)?;
        retained.push(texture);
        added += 1;
    }
    Ok((retained_bytes, renames, added))
}

impl TxdCleanupJob {
    const FRAME_BUDGET: Duration = Duration::from_millis(6);

    fn new(app: &AppState, deep_optimize: bool, profile: TxdOptimizationProfile) -> Self {
        let mut definitions = Vec::new();
        let mut live_dff_bytes = HashMap::<String, Arc<Vec<u8>>>::new();
        for def in app.definitions.values() {
            let Some(txd_name) = definition_txd_name_from_attrs(def) else {
                continue;
            };
            let dff_name = asset_key_opt(def.attrs.get("dff"), &def.id, ".dff");
            let dff_bytes = live_dff_bytes
                .get(&dff_name)
                .cloned()
                .or_else(|| {
                    app.editing
                        .modified_entries
                        .get(&dff_name)
                        .filter(|_| !app.editing.deleted_entries.contains(&dff_name))
                        .map(|bytes| Arc::new(bytes.clone()))
                })
                .or_else(|| {
                    app.pending_replacement_assets
                        .get(&dff_name)
                        .map(|(_, bytes)| Arc::new(bytes.clone()))
                });
            if let Some(bytes) = &dff_bytes {
                live_dff_bytes.insert(dff_name.clone(), Arc::clone(bytes));
            }
            definitions.push(TxdCleanupDefinition {
                dff_name,
                txd_name: asset_key(txd_name, ".txd"),
                dff_bytes,
            });
        }
        definitions.sort_by(|a, b| {
            a.txd_name
                .cmp(&b.txd_name)
                .then_with(|| a.dff_name.cmp(&b.dff_name))
        });
        definitions.dedup_by(|a, b| a.dff_name == b.dff_name && a.txd_name == b.txd_name);

        Self {
            root: app.root.clone(),
            wip_root: wip_root_path(&app.root),
            gta_sa_dir: app.gta_sa_dir.clone(),
            img_files: Vec::new(),
            img_index: 0,
            dff_map: HashMap::new(),
            txd_map: HashMap::new(),
            definitions,
            definition_index: 0,
            used_by_txd: HashMap::new(),
            dffs_by_txd: HashMap::new(),
            txd_names: Vec::new(),
            txd_index: 0,
            targets: Vec::new(),
            prepared_txds: BTreeMap::new(),
            source_fingerprints: BTreeMap::new(),
            excluded_assets: app.pending_asset_deletes.clone(),
            deep_optimize,
            scope: if deep_optimize {
                app.asset_optimization_scope
            } else {
                AssetOptimizationScope {
                    textures: true,
                    dffs: false,
                    cols: false,
                }
            },
            profile,
            skipped: 0,
            errors: Vec::new(),
            phase: TxdCleanupPhase::DiscoverArchives,
            status: "TXD cleanup: discovering archives".to_string(),
            started_at: Instant::now(),
        }
    }

    fn step(&mut self) -> Option<TxdCleanupPlan> {
        // Every caller runs this job on a worker. The small budget remains
        // useful for progress/status granularity and deterministic tests.
        let started = Instant::now();
        loop {
            let done = match self.phase {
                TxdCleanupPhase::DiscoverArchives => self.step_discover_archives(),
                TxdCleanupPhase::IndexArchives => self.step_index_archives(),
                TxdCleanupPhase::ScanDffs => self.step_scan_dffs(),
                TxdCleanupPhase::ScanTxds => self.step_scan_txds(),
            };
            if done {
                let mut purge_count = self.targets.iter().map(|target| target.purge_count).sum();
                let mut purge_bytes = self.targets.iter().map(|target| target.purge_bytes).sum();
                let mut format_fix_count = self
                    .targets
                    .iter()
                    .map(|target| target.format_fix_count)
                    .sum();
                let mut texture_rename_count = self
                    .targets
                    .iter()
                    .map(|target| target.texture_renames.len())
                    .sum();
                let mut profile_bytes_saved = self
                    .targets
                    .iter()
                    .map(|target| target.profile_bytes_saved)
                    .sum();
                let mut format_fixes: Vec<String> = self
                    .targets
                    .iter()
                    .flat_map(|target| {
                        target
                            .format_fixes
                            .iter()
                            .map(|fix| format!("{}: {fix}", target.txd_name))
                    })
                    .collect();
                let mut warnings: Vec<String> = self
                    .targets
                    .iter()
                    .flat_map(|target| {
                        target
                            .warnings
                            .iter()
                            .map(|warning| format!("{}: {warning}", target.txd_name))
                    })
                    .collect();
                let mut consolidations = if self.deep_optimize {
                    let referenced = self.used_by_txd.keys().cloned().collect::<HashSet<_>>();
                    plan_txd_consolidations(
                        &self.prepared_txds,
                        &self.source_fingerprints,
                        &referenced,
                        &mut warnings,
                    )
                } else {
                    Vec::new()
                };
                warnings.sort();
                warnings.dedup();
                let targets = if self.scope.textures {
                    std::mem::take(&mut self.targets)
                } else {
                    purge_count = 0;
                    purge_bytes = 0;
                    format_fix_count = 0;
                    texture_rename_count = 0;
                    profile_bytes_saved = 0;
                    format_fixes.clear();
                    consolidations.clear();
                    warnings.clear();
                    self.errors.clear();
                    Vec::new()
                };
                return Some(TxdCleanupPlan {
                    targets,
                    consolidations,
                    deep_optimize: self.deep_optimize,
                    scope: self.scope,
                    profile: self.profile,
                    profile_bytes_saved,
                    purge_count,
                    purge_bytes,
                    format_fix_count,
                    format_fixes,
                    texture_rename_count,
                    skipped: self.skipped,
                    errors: std::mem::take(&mut self.errors),
                    warnings,
                });
            }
            if started.elapsed() >= Self::FRAME_BUDGET {
                return None;
            }
        }
    }

    pub(super) fn run_to_completion(mut self) -> TxdCleanupPlan {
        loop {
            if let Some(plan) = self.step() {
                return plan;
            }
        }
    }

    fn step_discover_archives(&mut self) -> bool {
        self.img_files = collect_resource_img_files(&self.root);
        self.img_files.extend(gta_sa_img_files(&self.gta_sa_dir));
        self.img_files.sort();
        self.img_files.dedup();
        self.phase = TxdCleanupPhase::IndexArchives;
        self.status = format!("TXD cleanup: indexing {} archive(s)", self.img_files.len());
        false
    }

    fn step_index_archives(&mut self) -> bool {
        if self.img_index < self.img_files.len() {
            let path = self.img_files[self.img_index].clone();
            self.img_index += 1;
            let is_project = path.starts_with(&self.root);
            let is_wip = path.starts_with(&self.wip_root);
            for entry in parse_img(&path) {
                let entry_name = lower(&entry.name);
                if self.excluded_assets.contains(&entry_name) {
                    continue;
                }
                if entry_name.ends_with(".dff") {
                    if is_project || !self.dff_map.contains_key(&entry_name) {
                        self.dff_map.insert(entry_name, entry);
                    }
                } else if entry_name.ends_with(".txd") {
                    if is_wip || (is_project && !self.txd_map.contains_key(&entry_name)) {
                        self.txd_map.insert(entry_name, entry);
                    }
                }
            }
            self.status = format!(
                "TXD cleanup: indexing archives ({}/{})",
                self.img_index,
                self.img_files.len()
            );
            return false;
        }
        for path in collect_resource_txd_files(&self.root) {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let entry_name = asset_key(name, ".txd");
            if self.excluded_assets.contains(&entry_name) {
                continue;
            }
            let is_wip = path.starts_with(&self.wip_root);
            if is_wip || !self.txd_map.contains_key(&entry_name) {
                if let Some(entry) = loose_txd_entry(&path) {
                    self.txd_map.insert(entry_name, entry);
                }
            }
        }
        self.phase = TxdCleanupPhase::ScanDffs;
        self.status = "TXD cleanup: scanning DFF material textures".to_string();
        false
    }

    pub(super) fn step_scan_dffs(&mut self) -> bool {
        if self.definition_index < self.definitions.len() {
            let def = &self.definitions[self.definition_index];
            self.definition_index += 1;
            let raw = if let Some(bytes) = &def.dff_bytes {
                parse_dff_mesh(bytes)
            } else {
                let Some(entry) = self.dff_map.get(&def.dff_name) else {
                    return false;
                };
                parse_dff_mesh(&read_img_entry(entry))
            };
            let used = self.used_by_txd.entry(def.txd_name.clone()).or_default();
            self.dffs_by_txd
                .entry(def.txd_name.clone())
                .or_default()
                .insert(def.dff_name.clone());
            for texture in raw.material_textures {
                let texture = lower(texture.trim());
                if !texture.is_empty() {
                    used.insert(texture);
                }
            }
            self.status = format!(
                "TXD cleanup: scanning DFFs ({}/{})",
                self.definition_index,
                self.definitions.len()
            );
            return false;
        }
        self.txd_names = self.txd_map.keys().cloned().collect();
        self.txd_names.sort();
        self.phase = TxdCleanupPhase::ScanTxds;
        self.status = "TXD cleanup: comparing TXDs".to_string();
        false
    }

    fn step_scan_txds(&mut self) -> bool {
        if self.txd_index < self.txd_names.len() {
            let txd_name = self.txd_names[self.txd_index].clone();
            self.txd_index += 1;
            let Some(entry) = self.txd_map.get(&txd_name) else {
                self.skipped += 1;
                return false;
            };
            let bytes = read_txd_entry_bytes(entry);
            let source_fingerprint = stable_bytes_fingerprint(&bytes);
            self.source_fingerprints
                .insert(txd_name.clone(), source_fingerprint);
            let used_textures = self.used_by_txd.get(&txd_name).cloned();
            let purge_unused = used_textures.is_some();
            let used_textures = used_textures.unwrap_or_default();
            let purge_result = if purge_unused {
                purge_unused_texture_natives_from_txd(bytes, &used_textures)
            } else {
                Ok((bytes, 0, 0))
            };
            match purge_result {
                Ok((purged, removed, removed_bytes)) => {
                    let (name_fixed, texture_renames) =
                        match shorten_overlong_txd_texture_names(purged) {
                            Ok(result) => result,
                            Err(err) => {
                                self.errors.push(format!("{txd_name}: {err}"));
                                return false;
                            }
                        };
                    let optimized =
                        match optimize_txd_texture_formats_with_profile(name_fixed, self.profile) {
                            Ok(result) => result,
                            Err(err) => {
                                self.errors.push(format!("{txd_name}: {err}"));
                                return false;
                            }
                        };
                    let format_fixed = optimized.bytes;
                    let profile_reports = optimized.textures;
                    let warnings = optimized.warnings;
                    let profile_bytes_saved = profile_reports
                        .iter()
                        .map(|report| report.bytes_saved)
                        .sum();
                    let format_fixes = profile_reports
                        .iter()
                        .flat_map(|report| report.details.iter().cloned())
                        .collect::<Vec<_>>();
                    match parse_txd_texture_contents(&format_fixed) {
                        Ok(contents) => {
                            self.prepared_txds.insert(txd_name.clone(), contents);
                        }
                        Err(err) if self.deep_optimize => self
                            .errors
                            .push(format!("{txd_name}: consolidation scan skipped: {err}")),
                        Err(_) => {}
                    }
                    let format_fix_count = profile_reports.len();
                    if removed > 0
                        || format_fix_count > 0
                        || !texture_renames.is_empty()
                        || !warnings.is_empty()
                    {
                        let mut dff_names = self
                            .dffs_by_txd
                            .get(&txd_name)
                            .map(|names| names.iter().cloned().collect::<Vec<_>>())
                            .unwrap_or_default();
                        dff_names.sort();
                        self.targets.push(TxdCleanupTarget {
                            txd_name,
                            source_fingerprint,
                            prepared_bytes: format_fixed,
                            dff_names,
                            purge_count: removed,
                            purge_bytes: removed_bytes,
                            format_fix_count,
                            format_fixes,
                            profile_reports,
                            profile_bytes_saved,
                            texture_renames,
                            warnings,
                        });
                    }
                }
                Err(err) => self.errors.push(format!("{txd_name}: {err}")),
            }
            self.status = format!(
                "TXD cleanup: comparing TXDs ({}/{})",
                self.txd_index,
                self.txd_names.len()
            );
            return false;
        }
        true
    }
}

#[allow(dead_code)]
#[derive(Default)]
pub(super) struct TxdConsolidationResult {
    pub(super) groups: usize,
    pub(super) removed_txds: usize,
    pub(super) added_textures: usize,
    pub(super) renamed_materials: usize,
    pub(super) redirected_definitions: usize,
    pub(super) rewritten_dffs: usize,
    pub(super) errors: Vec<String>,
    pub(super) warnings: Vec<String>,
}

#[derive(Default)]
pub(super) struct GeometryCleanupResult {
    pub(super) dffs_scanned: usize,
    pub(super) dffs_repaired: usize,
    pub(super) dff_vertices_removed: usize,
    pub(super) dff_triangles_removed: usize,
    pub(super) dff_materials_removed: usize,
    pub(super) dff_triangles_reordered: usize,
    pub(super) dff_transparent_faces_reordered: usize,
    pub(super) cols_scanned: usize,
    pub(super) cols_repaired: usize,
    pub(super) col_faces_removed: usize,
    pub(super) col_vertices_removed: usize,
    pub(super) col_coplanar_faces_removed: usize,
    pub(super) col_winding_meshes_repaired: usize,
    pub(super) col_faces_reoriented: usize,
    pub(super) col_face_groups_generated: usize,
    pub(super) col_faces_spatially_reordered: usize,
    pub(super) col_alignments: usize,
    pub(super) errors: Vec<String>,
    pub(super) warnings: Vec<String>,
    pub(super) staged_assets: Vec<(String, Vec<u8>)>,
    pub(super) recompile_ids: BTreeSet<String>,
    pub(super) collision_meshes: Vec<(String, CollisionMesh)>,
    pub(super) referenced_dffs: BTreeSet<String>,
    pub(super) referenced_cols: BTreeSet<String>,
}

#[derive(Clone)]
pub(super) struct GeometryOptimizationContext {
    pub(super) root: PathBuf,
    pub(super) gta_sa_dir: PathBuf,
    pub(super) definitions: Vec<Definition>,
    pub(super) loaded_definition_ids: HashSet<String>,
    pub(super) building_dffs: HashSet<String>,
    pub(super) opaque_materials_by_dff: BTreeMap<String, BTreeSet<u16>>,
    pub(super) transparent_materials_by_dff: BTreeMap<String, BTreeSet<u16>>,
}

impl GeometryOptimizationContext {
    fn new(app: &AppState) -> Self {
        let loaded_definition_ids = app
            .placements
            .iter()
            .map(|placement| placement.id.clone())
            .collect::<HashSet<_>>();
        let mut opaque_materials_by_dff = BTreeMap::<String, BTreeSet<u16>>::new();
        let mut transparent_materials_by_dff = BTreeMap::<String, BTreeSet<u16>>::new();
        let mut seen_mesh_scopes = HashSet::<String>::new();
        for placement in &app.placements {
            if !loaded_definition_ids.contains(&placement.id) {
                continue;
            }
            let dff_name = app
                .definitions
                .get(&placement.id)
                .map(|definition| {
                    asset_key_opt(definition.attrs.get("dff"), &placement.dff, ".dff")
                })
                .unwrap_or_else(|| asset_key(&placement.dff, ".dff"));
            let mesh_key = placement_mesh_key(placement, &app.definitions);
            if !seen_mesh_scopes.insert(mesh_key.clone()) {
                continue;
            }
            let Some(mesh) = app.meshes.get(&mesh_key) else {
                continue;
            };
            let opaque = mesh
                .parts
                .iter()
                .filter(|part| {
                    part.transparency == TransparencyMode::Opaque
                        && (part.texture_name.trim().is_empty()
                            || (app.options.textures && part.texture != 0 && !part.texture_missing))
                })
                .map(|part| part.material_index as u16)
                .collect::<BTreeSet<_>>();
            opaque_materials_by_dff
                .entry(dff_name.clone())
                .and_modify(|known| known.retain(|material| opaque.contains(material)))
                .or_insert(opaque);
            let transparent = mesh
                .parts
                .iter()
                .filter(|part| part.transparency == TransparencyMode::Blend)
                .map(|part| part.material_index as u16)
                .collect::<BTreeSet<_>>();
            transparent_materials_by_dff
                .entry(dff_name)
                .and_modify(|known| known.retain(|material| transparent.contains(material)))
                .or_insert(transparent);
        }
        Self {
            root: app.root.clone(),
            gta_sa_dir: app.gta_sa_dir.clone(),
            definitions: app.definitions.values().cloned().collect(),
            loaded_definition_ids,
            building_dffs: building_dff_set(app),
            opaque_materials_by_dff,
            transparent_materials_by_dff,
        }
    }

    fn referenced_assets(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let mut dffs = BTreeSet::new();
        let mut cols = BTreeSet::new();
        for def in self
            .definitions
            .iter()
            .filter(|def| self.loaded_definition_ids.contains(&def.id))
        {
            dffs.insert(asset_key_opt(def.attrs.get("dff"), &def.id, ".dff"));
            let col = def
                .attrs
                .get("col")
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(|value| asset_key(value, ".col"))
                .unwrap_or_else(|| asset_key_opt(def.attrs.get("dff"), &def.id, ".col"));
            cols.insert(col);
        }
        (dffs, cols)
    }
}

pub(super) fn find_dff_entry_for_geometry(
    context: &GeometryOptimizationContext,
    dff_name: &str,
) -> Option<ImgEntry> {
    let target = asset_key(dff_name, ".dff");
    if let Some(entry) = replacement_img_entry(&wip_root_path(&context.root), &target) {
        return Some(entry);
    }
    if let Some(entry) = replacement_img_entry(&context.root, &target) {
        return Some(entry);
    }
    for path in collect_resource_img_files(&context.root)
        .into_iter()
        .chain(gta_sa_img_files(&context.gta_sa_dir))
    {
        for entry in parse_img(&path) {
            if lower(&entry.name) == target {
                return Some(entry);
            }
        }
    }
    None
}

pub(super) fn find_txd_entry_for_geometry(
    context: &GeometryOptimizationContext,
    txd_name: &str,
) -> Option<ImgEntry> {
    let target = asset_key(txd_name, ".txd");
    if let Some(entry) = replacement_img_entry(&wip_root_path(&context.root), &target) {
        return Some(entry);
    }
    if let Some(entry) = replacement_img_entry(&context.root, &target) {
        return Some(entry);
    }
    for path in collect_resource_txd_files(&context.root) {
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| asset_key(name, ".txd") == target)
        {
            return loose_txd_entry(&path);
        }
    }
    for path in collect_resource_img_files(&context.root)
        .into_iter()
        .chain(gta_sa_img_files(&context.gta_sa_dir))
    {
        for entry in parse_img(&path) {
            if lower(&entry.name) == target {
                return Some(entry);
            }
        }
    }
    None
}

pub(super) fn refresh_collision_mesh_batch(
    collisions: &mut HashMap<String, CollisionMesh>,
    pending: &mut Vec<(String, CollisionMesh)>,
) -> usize {
    let started = Instant::now();
    let mut refreshed = 0usize;
    while refreshed < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && (refreshed == 0 || started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET)
    {
        let Some((name, mesh)) = pending.pop() else {
            break;
        };
        collisions.insert(name, mesh);
        refreshed += 1;
    }
    refreshed
}

#[derive(Default)]
pub(super) struct ObjectBoundsFixResult {
    pub(super) staged_assets: Vec<(String, Vec<u8>)>,
    pub(super) collision_meshes: Vec<(String, CollisionMesh)>,
    pub(super) assignments: Vec<(String, String)>,
    pub(super) generated_cols: usize,
    pub(super) repaired_cols: usize,
    pub(super) unchanged_cols: usize,
    pub(super) errors: Vec<String>,
}

pub(crate) struct ObjectBoundsFixJob {
    rx: mpsc::Receiver<ObjectBoundsFixResult>,
    result: Option<ObjectBoundsFixResult>,
    asset_index: usize,
    collision_index: usize,
    assignment_index: usize,
    started_at: Instant,
}

pub(super) fn bounds_fix_col_value(col_name: &str) -> String {
    normalize_legacy_light_mapper_asset_stem(
        Path::new(col_name)
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or(col_name),
    )
}

pub(super) fn run_object_bounds_fix(
    context: GeometryOptimizationContext,
    readonly_definition_ids: HashSet<String>,
) -> ObjectBoundsFixResult {
    let mut result = ObjectBoundsFixResult::default();
    let mut by_col = BTreeMap::<String, (BTreeSet<String>, Vec<String>)>::new();
    for definition in &context.definitions {
        if readonly_definition_ids.contains(&definition.id) {
            continue;
        }
        let dff_name = asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff");
        let col_name = definition
            .attrs
            .get("col")
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| asset_key(value, ".col"))
            .unwrap_or_else(|| asset_key_opt(definition.attrs.get("dff"), &definition.id, ".col"));
        let group = by_col.entry(col_name).or_default();
        group.0.insert(dff_name);
        group.1.push(definition.id.clone());
    }

    let existing_cols = collect_resource_col_entries(&context.root);
    for (col_name, (dff_names, definition_ids)) in by_col {
        let mut combined_dff_bounds = None::<Bounds>;
        let mut missing_dff = false;
        for dff_name in &dff_names {
            let Some(entry) = find_dff_entry_for_geometry(&context, dff_name) else {
                result
                    .errors
                    .push(format!("{col_name}: paired DFF {dff_name} is unavailable"));
                missing_dff = true;
                continue;
            };
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(dff_chunk_len(&bytes));
            let raw = parse_dff_mesh(&bytes);
            if raw.vertices.is_empty() {
                result
                    .errors
                    .push(format!("{col_name}: paired DFF {dff_name} has no geometry"));
                missing_dff = true;
                continue;
            }
            let bounds = bounds_from_vertices(&raw.vertices);
            combined_dff_bounds =
                Some(combined_dff_bounds.map_or(bounds, |current| union_bounds(current, bounds)));
        }
        let Some(dff_bounds) = combined_dff_bounds else {
            continue;
        };
        if missing_dff {
            result.errors.push(format!(
                "{col_name}: skipped because not every paired DFF could be measured"
            ));
            continue;
        }

        let existing = existing_cols.get(&col_name);
        let (mut mesh, source, generated) = if let Some(entry) = existing {
            let source = read_col_entry_bytes(entry);
            let model_names = collect_col_model_names(&source);
            if model_names.len() > 1 {
                result.errors.push(format!(
                    "{col_name}: contains multiple internal COL models and was left unchanged"
                ));
                continue;
            }
            let mesh = if let Some(mesh) = parse_col_mesh(&source, entry) {
                mesh
            } else if !col_validation_has_errors(&validate_col_for_game_load(&col_name, &source)) {
                CollisionMesh {
                    name: bounds_fix_col_value(&col_name),
                    spheres: Vec::new(),
                    boxes: Vec::new(),
                    vertices: Vec::new(),
                    faces: Vec::new(),
                    bounds: dff_bounds,
                    shadow_vertices: Vec::new(),
                    shadow_faces: Vec::new(),
                }
            } else {
                result
                    .errors
                    .push(format!("{col_name}: existing COL could not be parsed"));
                continue;
            };
            (mesh, source, false)
        } else {
            (
                CollisionMesh {
                    name: bounds_fix_col_value(&col_name),
                    spheres: Vec::new(),
                    boxes: Vec::new(),
                    vertices: Vec::new(),
                    faces: Vec::new(),
                    bounds: dff_bounds,
                    shadow_vertices: Vec::new(),
                    shadow_faces: Vec::new(),
                },
                col_regeneration_template(&[], &col_name),
                true,
            )
        };
        let has_collision_geometry =
            !mesh.vertices.is_empty() || !mesh.spheres.is_empty() || !mesh.boxes.is_empty();
        let header_bounds = if has_collision_geometry {
            union_bounds(
                dff_bounds,
                collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes),
            )
        } else {
            dff_bounds
        };
        mesh.bounds = header_bounds;
        let mut updated =
            match write_col_mesh_from_template_with_bounds(&source, &mesh, Some(header_bounds)) {
                Ok(bytes) => bytes,
                Err(error) => {
                    result
                        .errors
                        .push(format!("{col_name}: bounds rewrite failed: {error}"));
                    continue;
                }
            };
        if generated {
            set_col_model_names_from_entry(&mut updated, &col_name);
        }
        let issues = validate_col_for_game_load(&col_name, &updated);
        if col_validation_has_errors(&issues) {
            result.errors.push(format!(
                "{col_name}: bounds-fixed COL failed game-load validation"
            ));
            continue;
        }
        if generated || updated != source {
            result
                .staged_assets
                .push((col_name.clone(), updated.clone()));
            if generated {
                result.generated_cols += 1;
            } else {
                result.repaired_cols += 1;
            }
        } else {
            result.unchanged_cols += 1;
        }
        result.collision_meshes.push((col_name.clone(), mesh));
        let col_value = bounds_fix_col_value(&col_name);
        result
            .assignments
            .extend(definition_ids.into_iter().map(|id| (id, col_value.clone())));
    }

    result.staged_assets.sort_by(|a, b| a.0.cmp(&b.0));
    result.collision_meshes.sort_by(|a, b| a.0.cmp(&b.0));
    result.assignments.sort();
    if let Err(error) =
        upsert_replacement_assets(&wip_root_path(&context.root), &result.staged_assets)
    {
        result
            .errors
            .push(format!("Could not stage bounds-fixed COL assets: {error}"));
        result.staged_assets.clear();
        result.collision_meshes.clear();
        result.assignments.clear();
    }
    result
}

pub(crate) fn request_object_bounds_fix(app: &mut AppState) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
    {
        app.status_message =
            "Object bounds repair cannot start while another asset writer is running.".to_string();
        return;
    }
    let context = GeometryOptimizationContext::new(app);
    let readonly = app.readonly_definition_ids.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| run_object_bounds_fix(context, readonly))
            .unwrap_or_else(|panic| {
                let detail = panic
                    .downcast_ref::<&str>()
                    .map(|message| (*message).to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown object bounds repair panic".to_string());
                ObjectBoundsFixResult {
                    errors: vec![format!("Object bounds worker crashed: {detail}")],
                    ..Default::default()
                }
            });
        let _ = tx.send(result);
    });
    app.object_bounds_fix_job = Some(ObjectBoundsFixJob {
        rx,
        result: None,
        asset_index: 0,
        collision_index: 0,
        assignment_index: 0,
        started_at: Instant::now(),
    });
    app.status_message =
        "Fix Object Bounds: checking definition DFF/COL pairings in background...".to_string();
}

pub(crate) fn update_object_bounds_fix(app: &mut AppState) {
    let Some(mut job) = app.object_bounds_fix_job.take() else {
        return;
    };
    if job.result.is_none() {
        match job.rx.try_recv() {
            Ok(result) => job.result = Some(result),
            Err(mpsc::TryRecvError::Empty) => {
                app.object_bounds_fix_job = Some(job);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                app.status_message =
                    "Fix Object Bounds worker disconnected unexpectedly.".to_string();
                return;
            }
        }
    }
    let asset_total = job
        .result
        .as_ref()
        .expect("bounds fix result exists")
        .staged_assets
        .len();
    let asset_started = Instant::now();
    let mut assets_applied = 0usize;
    while job.asset_index < asset_total
        && assets_applied < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && (assets_applied == 0 || asset_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET)
    {
        let (name, bytes) = job
            .result
            .as_ref()
            .and_then(|result| result.staged_assets.get(job.asset_index))
            .expect("bounds fix staged asset index is valid");
        app.pending_replacement_assets
            .insert(asset_key(name, ".col"), (name.clone(), bytes.clone()));
        job.asset_index += 1;
        assets_applied += 1;
    }
    if assets_applied > 0 {
        app.status_message = format!(
            "Fix Object Bounds: staging COL assets ({}/{})...",
            job.asset_index, asset_total
        );
        app.object_bounds_fix_job = Some(job);
        return;
    }

    let collision_total = job.collision_index
        + job
            .result
            .as_ref()
            .expect("bounds fix result exists")
            .collision_meshes
            .len();
    if job
        .result
        .as_ref()
        .is_some_and(|result| !result.collision_meshes.is_empty())
    {
        clear_collision_render_cache(app);
    }
    let collisions_refreshed = refresh_collision_mesh_batch(
        &mut app.collisions,
        &mut job
            .result
            .as_mut()
            .expect("bounds fix result exists")
            .collision_meshes,
    );
    if collisions_refreshed > 0 {
        job.collision_index += collisions_refreshed;
        app.status_message = format!(
            "Fix Object Bounds: refreshing collisions ({}/{})...",
            job.collision_index, collision_total
        );
        app.object_bounds_fix_job = Some(job);
        return;
    }

    let assignment_total = job
        .result
        .as_ref()
        .expect("bounds fix result exists")
        .assignments
        .len();
    let assignment_started = Instant::now();
    let mut assignments_applied = 0usize;
    while job.assignment_index < assignment_total
        && assignments_applied < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
        && (assignments_applied == 0
            || assignment_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET)
    {
        let (id, col_value) = job
            .result
            .as_ref()
            .and_then(|result| result.assignments.get(job.assignment_index))
            .expect("bounds fix assignment index is valid");
        job.assignment_index += 1;
        if let Some(definition) = app.definitions.get_mut(id) {
            definition
                .attrs
                .insert("col".to_string(), col_value.clone());
            mark_definition_override_attr(definition, "col");
        }
        assignments_applied += 1;
    }
    if assignments_applied > 0 {
        app.status_message = format!(
            "Fix Object Bounds: assigning definition pairings ({}/{})...",
            job.assignment_index, assignment_total
        );
        app.object_bounds_fix_job = Some(job);
        return;
    }

    let result = job.result.as_ref().expect("bounds fix result exists");
    clear_history_for_external_change(app);
    invalidate_validation_cache(app);
    rebuild_render_cells(app);
    app.autosave_next_at = 0.0;
    let elapsed = job.started_at.elapsed().as_secs_f32();
    app.status_message = if result.errors.is_empty() {
        format!(
            "Fix Object Bounds finished in {elapsed:.1}s: generated {} missing COL(s), repaired {} COL bound header(s), verified {} unchanged COL(s), and assigned {} definition pairing(s). Save to apply. Undo history cleared.",
            result.generated_cols,
            result.repaired_cols,
            result.unchanged_cols,
            result.assignments.len()
        )
    } else {
        format!(
            "Fix Object Bounds finished in {elapsed:.1}s with {} issue(s): generated {}, repaired {}, verified {}, assigned {}. Click status for details.",
            result.errors.len(),
            result.generated_cols,
            result.repaired_cols,
            result.unchanged_cols,
            result.assignments.len()
        )
    };
    if !result.errors.is_empty() {
        let mut log = vec![app.status_message.clone()];
        log.extend(result.errors.iter().cloned());
        set_save_log(app, "Fix Object Bounds", log, true);
    }
}

#[derive(Default)]
pub(super) struct BackgroundTxdCleanupResult {
    pub(super) cleaned_txds: usize,
    pub(super) removed_textures: usize,
    pub(super) removed_bytes: usize,
    pub(super) fixed_textures: usize,
    pub(super) renamed_textures: usize,
    pub(super) fixed_dffs: usize,
    pub(super) consolidation: TxdConsolidationResult,
    pub(super) definition_redirects: Vec<(String, String)>,
    pub(super) pending_txd_writes: BTreeSet<String>,
    pub(super) pending_asset_deletes: BTreeSet<String>,
    pub(super) warnings: Vec<String>,
    pub(super) errors: Vec<String>,
}

#[derive(Default)]
pub(super) struct AssetOptimizationWorkerResult {
    pub(super) txd: BackgroundTxdCleanupResult,
    pub(super) geometry: GeometryCleanupResult,
    pub(super) staged_txd_index: TxdTextureIndex,
}

pub(super) fn merge_staged_txd_index(
    app: &mut AppState,
    staged: TxdTextureIndex,
    remove_txds: &BTreeSet<String>,
) {
    let mut staged_txds = staged
        .values()
        .flatten()
        .map(|texture| texture.txd_name.clone())
        .collect::<HashSet<_>>();
    staged_txds.extend(remove_txds.iter().cloned());
    app.txd_textures.retain(|_, entries| {
        entries.retain(|entry| !staged_txds.contains(&entry.txd_name));
        !entries.is_empty()
    });
    for (texture_name, mut entries) in staged {
        app.txd_textures
            .entry(texture_name)
            .or_default()
            .append(&mut entries);
    }
}

pub(crate) struct AssetOptimizationJob {
    rx: mpsc::Receiver<Result<AssetOptimizationWorkerResult, String>>,
    progress_rx: mpsc::Receiver<String>,
    cancelled: Arc<AtomicBool>,
    recompile_ids: Vec<String>,
    recompile_index: usize,
    collision_meshes: Vec<(String, CollisionMesh)>,
    collision_total: usize,
    result: Option<AssetOptimizationWorkerResult>,
    deep_optimize: bool,
    scope: AssetOptimizationScope,
    txd_profile: TxdOptimizationProfile,
    txd_bytes_saved: i64,
    started_at: Instant,
    progress_disconnected: bool,
    worker_succeeded: bool,
}

impl AssetOptimizationJob {
    fn new(app: &AppState, plan: TxdCleanupPlan) -> Self {
        let deep_optimize = plan.deep_optimize;
        let scope = plan.scope;
        let txd_profile = plan.profile;
        let txd_bytes_saved = plan.profile_bytes_saved;
        let context = GeometryOptimizationContext::new(app);
        let (tx, rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let readonly_definition_ids = app.readonly_definition_ids.clone();
        thread::spawn(move || {
            let result = std::panic::catch_unwind(|| {
                run_asset_optimization(
                    context,
                    readonly_definition_ids,
                    plan,
                    &worker_cancelled,
                    &progress_tx,
                )
            })
            .map_err(|panic| {
                panic
                    .downcast_ref::<&str>()
                    .map(|message| (*message).to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown asset optimization panic".to_string())
            })
            .and_then(|result| result);
            let _ = tx.send(result);
        });
        Self {
            rx,
            progress_rx,
            cancelled,
            recompile_ids: Vec::new(),
            recompile_index: 0,
            collision_meshes: Vec::new(),
            collision_total: 0,
            result: None,
            deep_optimize,
            scope,
            txd_profile,
            txd_bytes_saved,
            started_at: Instant::now(),
            progress_disconnected: false,
            worker_succeeded: false,
        }
    }

    fn step(&mut self, app: &mut AppState) -> bool {
        let mut latest_progress = None;
        for _ in 0..64 {
            match self.progress_rx.try_recv() {
                Ok(message) => {
                    append_activity_entry(app, message.clone());
                    latest_progress = Some(message);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.progress_disconnected = true;
                    break;
                }
            }
        }
        if let Some(message) = latest_progress.as_ref() {
            app.status_message = message.clone();
            app.activity_last_status = message.clone();
        }
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(Ok(mut result)) => {
                    self.worker_succeeded = true;
                    for (id, retained_txd) in &result.txd.definition_redirects {
                        if let Some(definition) = app.definitions.get_mut(id) {
                            definition
                                .attrs
                                .insert("txd".to_string(), retained_txd.clone());
                        }
                    }
                    app.pending_txd_writes
                        .extend(result.txd.pending_txd_writes.iter().cloned());
                    for donor in &result.txd.pending_asset_deletes {
                        app.pending_txd_writes.remove(donor);
                        app.pending_asset_deletes.insert(donor.clone());
                    }
                    let remove_txds = result
                        .txd
                        .pending_txd_writes
                        .iter()
                        .chain(result.txd.pending_asset_deletes.iter())
                        .cloned()
                        .collect::<BTreeSet<_>>();
                    merge_staged_txd_index(
                        app,
                        std::mem::take(&mut result.staged_txd_index),
                        &remove_txds,
                    );
                    self.recompile_ids = result
                        .geometry
                        .recompile_ids
                        .iter()
                        .cloned()
                        .chain(
                            result
                                .txd
                                .definition_redirects
                                .iter()
                                .map(|(id, _)| id.clone()),
                        )
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    self.collision_meshes = std::mem::take(&mut result.geometry.collision_meshes);
                    self.collision_total = self.collision_meshes.len();
                    self.result = Some(result);
                }
                Ok(Err(err)) => {
                    let mut result = AssetOptimizationWorkerResult::default();
                    result.geometry.errors.push(err);
                    self.result = Some(result);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if latest_progress.is_none() {
                        app.status_message = format!(
                            "{} ({}): worker running in background...",
                            if self.deep_optimize {
                                "Asset optimization"
                            } else {
                                "TXD cleanup"
                            },
                            txd_profile_label(self.txd_profile)
                        );
                    }
                    return false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let mut result = AssetOptimizationWorkerResult::default();
                    result
                        .geometry
                        .errors
                        .push("Geometry optimization worker disconnected".to_string());
                    self.result = Some(result);
                }
            }
        }
        let collisions_refreshed =
            refresh_collision_mesh_batch(&mut app.collisions, &mut self.collision_meshes);
        if collisions_refreshed > 0 {
            let completed = self.collision_total - self.collision_meshes.len();
            app.status_message = format!(
                "{} ({}): refreshing collisions ({}/{})",
                if self.deep_optimize {
                    "Asset optimization"
                } else {
                    "TXD cleanup"
                },
                txd_profile_label(self.txd_profile),
                completed,
                self.collision_total
            );
            return false;
        }
        let mesh_refresh_started = Instant::now();
        let mut meshes_refreshed = 0usize;
        while self.recompile_index < self.recompile_ids.len()
            && meshes_refreshed < LIVE_RESOURCE_REFRESH_BATCH_LIMIT
            && (meshes_refreshed == 0
                || mesh_refresh_started.elapsed() < LIVE_RESOURCE_REFRESH_FRAME_BUDGET)
        {
            let id = self.recompile_ids[self.recompile_index].clone();
            self.recompile_index += 1;
            let _ = recompile_definition_mesh(app, &id);
            meshes_refreshed += 1;
        }
        if meshes_refreshed > 0 {
            app.status_message = format!(
                "{} ({}): refreshing meshes ({}/{})",
                if self.deep_optimize {
                    "Asset optimization"
                } else {
                    "TXD cleanup"
                },
                txd_profile_label(self.txd_profile),
                self.recompile_index,
                self.recompile_ids.len()
            );
            return false;
        }
        if !self.progress_disconnected {
            return false;
        }
        let result = self.result.as_mut().expect("optimization result is set");
        if self.worker_succeeded && self.deep_optimize {
            let mut rebuild_needed = result.geometry.dffs_repaired > 0
                || result.geometry.cols_repaired > 0
                || !result.txd.definition_redirects.is_empty();
            let before_meshes = app.meshes.len();
            let before_collisions = app.collisions.len();
            if self.scope.dffs {
                app.meshes.retain(|key, _| {
                    loaded_mesh_is_required(key, &result.geometry.referenced_dffs)
                });
            }
            if self.scope.cols {
                clear_collision_render_cache(app);
                app.collisions
                    .retain(|key, _| result.geometry.referenced_cols.contains(key));
            }
            if app.meshes.len() != before_meshes || app.collisions.len() != before_collisions {
                rebuild_needed = true;
            }
            if rebuild_needed {
                rebuild_render_cells(app);
            }
        }
        invalidate_validation_cache(app);
        result.geometry.warnings.sort();
        result.geometry.warnings.dedup();
        result.geometry.errors.sort();
        result.geometry.errors.dedup();
        let elapsed = self.started_at.elapsed().as_secs_f32();
        app.status_message = if !self.deep_optimize
            && result.geometry.errors.is_empty()
            && result.txd.errors.is_empty()
        {
            format!(
                "TXD cleanup ({}) finished in {elapsed:.1}s: staged {} TXD(s), removed {} unused texture(s) ({}), repaired {} texture payload(s), renamed {} texture(s), and updated {} DFF texture reference(s). Save promotes staged changes.",
                txd_profile_label(self.txd_profile),
                result.txd.cleaned_txds,
                result.txd.removed_textures,
                format_bytes(result.txd.removed_bytes),
                result.txd.fixed_textures,
                result.txd.renamed_textures,
                result.txd.fixed_dffs,
            )
        } else if result.geometry.errors.is_empty() && result.txd.errors.is_empty() {
            format!(
                "Asset optimization ({}) finished in {elapsed:.1}s: TXD policy {}, staged {} TXD(s), removed {} unused texture(s) ({}), consolidated {} group(s) and {} donor TXD(s), repaired {} texture payload(s), renamed {} texture(s), and updated {} texture-reference DFF(s); repaired {}/{} DFF(s), removing {} vertex/vertices, {} triangle(s), and {} material slot(s), reordering {} opaque triangle position(s), and moving {} transparent face(s) after opaque geometry; repaired {}/{} COL(s), removed {} collision face(s) ({} by coplanar reduction) and {} redundant collision vertex/vertices, reoriented {} face(s) across {} inverted ground mesh(es), generated {} spatial face group(s) with {} face reorder(s), and corrected {} COL alignment(s). Save promotes staged changes.",
                txd_profile_label(self.txd_profile),
                signed_texture_savings(self.txd_bytes_saved),
                result.txd.cleaned_txds,
                result.txd.removed_textures,
                format_bytes(result.txd.removed_bytes),
                result.txd.consolidation.groups,
                result.txd.consolidation.removed_txds,
                result.txd.fixed_textures,
                result.txd.renamed_textures,
                result.txd.fixed_dffs,
                result.geometry.dffs_repaired,
                result.geometry.dffs_scanned,
                result.geometry.dff_vertices_removed,
                result.geometry.dff_triangles_removed,
                result.geometry.dff_materials_removed,
                result.geometry.dff_triangles_reordered,
                result.geometry.dff_transparent_faces_reordered,
                result.geometry.cols_repaired,
                result.geometry.cols_scanned,
                result.geometry.col_faces_removed,
                result.geometry.col_coplanar_faces_removed,
                result.geometry.col_vertices_removed,
                result.geometry.col_faces_reoriented,
                result.geometry.col_winding_meshes_repaired,
                result.geometry.col_face_groups_generated,
                result.geometry.col_faces_spatially_reordered,
                result.geometry.col_alignments,
            )
        } else if self.deep_optimize {
            format!(
                "Asset optimization ({}) finished in {elapsed:.1}s with {} issue(s); TXD texture policy {}; repaired {} DFF(s) and {} COL(s). Click status for details.",
                txd_profile_label(self.txd_profile),
                result.geometry.errors.len() + result.txd.errors.len(),
                signed_texture_savings(self.txd_bytes_saved),
                result.geometry.dffs_repaired,
                result.geometry.cols_repaired,
            )
        } else {
            format!(
                "TXD cleanup ({}) finished in {elapsed:.1}s with {} issue(s). Click status for details.",
                txd_profile_label(self.txd_profile),
                result.geometry.errors.len() + result.txd.errors.len(),
            )
        };
        append_activity_entry(app, app.status_message.clone());
        app.activity_last_status = app.status_message.clone();
        let mut log = vec![app.status_message.clone()];
        log.extend(result.txd.warnings.iter().take(100).cloned());
        log.extend(result.geometry.warnings.iter().take(100).cloned());
        log.extend(result.txd.errors.iter().cloned());
        log.extend(result.geometry.errors.iter().cloned());
        if log.len() > 1 {
            set_save_log(
                app,
                if self.deep_optimize {
                    "Asset Optimization"
                } else {
                    "TXD Cleanup"
                },
                log,
                !result.geometry.errors.is_empty() || !result.txd.errors.is_empty(),
            );
        }
        if self.worker_succeeded {
            // Persist matching XML definitions and staged assets together on
            // the next frame, minimizing the recovery window after TXD
            // reference redirects.
            app.autosave_next_at = 0.0;
        }
        true
    }
}

impl Drop for AssetOptimizationJob {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub(super) fn run_asset_optimization(
    mut context: GeometryOptimizationContext,
    readonly_definition_ids: HashSet<String>,
    plan: TxdCleanupPlan,
    cancelled: &AtomicBool,
    progress_tx: &mpsc::Sender<String>,
) -> Result<AssetOptimizationWorkerResult, String> {
    let deep_optimize = plan.deep_optimize;
    let scope = plan.scope;
    fn missing_dff_texture_names(bytes: &[u8], renames: &HashMap<String, String>) -> Vec<String> {
        let present = parse_dff_mesh(bytes)
            .material_textures
            .into_iter()
            .map(|name| lower(name.trim()))
            .filter(|name| !name.is_empty())
            .collect::<HashSet<_>>();
        renames
            .keys()
            .filter(|name| !present.contains(lower(name).as_str()))
            .cloned()
            .collect()
    }

    let progress = |message: String| {
        let _ = progress_tx.send(message);
    };
    let mut txd_result = if scope.textures {
        BackgroundTxdCleanupResult {
            warnings: plan.warnings.clone(),
            errors: plan.errors.clone(),
            ..Default::default()
        }
    } else {
        BackgroundTxdCleanupResult::default()
    };
    let mut txd_updates = BTreeMap::<String, Vec<u8>>::new();
    let mut dff_renames = BTreeMap::<String, HashMap<String, String>>::new();
    let mut required_dff_renames = BTreeMap::<String, HashMap<String, String>>::new();
    let targets = if scope.textures {
        plan.targets
    } else {
        Vec::new()
    };
    let target_count = targets.len();

    progress(format!(
        "TXD phase: validating and preparing {target_count} archive(s)"
    ));
    for (index, target) in targets.into_iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Asset optimization was cancelled".to_string());
        }
        let Some(entry) = find_txd_entry_for_geometry(&context, &target.txd_name) else {
            let message = format!("TXD {}: unavailable; skipped", target.txd_name);
            progress(message.clone());
            txd_result.errors.push(message);
            continue;
        };
        let current = read_txd_entry_bytes(&entry);
        if stable_bytes_fingerprint(&current) != target.source_fingerprint {
            let message = format!("TXD {}: changed since scan; skipped", target.txd_name);
            progress(message.clone());
            txd_result.errors.push(message);
            continue;
        }
        if target.purge_count == 0
            && target.format_fix_count == 0
            && target.texture_renames.is_empty()
        {
            progress(format!(
                "TXD {}/{} {}: already optimal",
                index + 1,
                target_count,
                target.txd_name
            ));
            continue;
        }
        txd_result.cleaned_txds += 1;
        txd_result.removed_textures += target.purge_count;
        txd_result.removed_bytes += target.purge_bytes;
        txd_result.fixed_textures += target.format_fix_count;
        txd_result.renamed_textures += target.texture_renames.len();
        txd_result
            .pending_txd_writes
            .insert(target.txd_name.clone());
        for dff_name in target.dff_names {
            dff_renames
                .entry(dff_name)
                .or_default()
                .extend(target.texture_renames.clone());
        }
        txd_updates.insert(target.txd_name.clone(), target.prepared_bytes);
        progress(format!(
            "TXD {}/{} {}: prepared ({} texture(s) removed, {} repaired, {})",
            index + 1,
            target_count,
            target.txd_name,
            target.purge_count,
            target.format_fix_count,
            format_bytes(target.purge_bytes)
        ));
    }

    let consolidations = if scope.textures {
        plan.consolidations
    } else {
        Vec::new()
    };
    let consolidation_count = consolidations.len();
    for (index, consolidation) in consolidations.into_iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Asset optimization was cancelled".to_string());
        }
        let retained_name = consolidation.retained.clone();
        let expected_group_size = consolidation.donors.len() + 1;
        if consolidation.source_fingerprints.len() != expected_group_size {
            let error = format!(
                "{retained_name}: consolidation has incomplete source fingerprints; skipped"
            );
            progress(error.clone());
            txd_result.errors.push(error);
            continue;
        }
        let mut stale_source = None;
        for (name, expected) in &consolidation.source_fingerprints {
            let Some(entry) = find_txd_entry_for_geometry(&context, name) else {
                stale_source = Some(format!("{name}: consolidation source is unavailable"));
                break;
            };
            if stable_bytes_fingerprint(&read_txd_entry_bytes(&entry)) != *expected {
                stale_source = Some(format!("{name}: changed since consolidation scan"));
                break;
            }
        }
        if let Some(error) = stale_source {
            progress(format!(
                "TXD {retained_name}: consolidation skipped: {error}"
            ));
            txd_result.errors.push(error);
            continue;
        }
        let mut merged = if let Some(bytes) = txd_updates.get(&retained_name) {
            bytes.clone()
        } else {
            let Some(entry) = find_txd_entry_for_geometry(&context, &retained_name) else {
                let message = format!("TXD {retained_name}: consolidation source unavailable");
                progress(message.clone());
                txd_result.errors.push(message);
                continue;
            };
            read_txd_entry_bytes(&entry)
        };
        let mut donor_renames = BTreeMap::<String, HashMap<String, String>>::new();
        let mut added = 0usize;
        let mut group_error = None;
        for donor in &consolidation.donors {
            let donor_bytes = if let Some(bytes) = txd_updates.get(donor) {
                bytes.clone()
            } else {
                let Some(entry) = find_txd_entry_for_geometry(&context, donor) else {
                    group_error = Some(format!("{donor}: donor TXD is unavailable"));
                    break;
                };
                read_txd_entry_bytes(&entry)
            };
            match merge_txd_bytes(std::mem::take(&mut merged), &donor_bytes) {
                Ok((next, renames, count)) => {
                    merged = next;
                    donor_renames.insert(donor.clone(), renames);
                    added += count;
                }
                Err(err) => {
                    group_error = Some(format!(
                        "{retained_name} + {donor}: consolidation revalidation failed: {err}"
                    ));
                    break;
                }
            }
        }
        if let Some(error) = group_error {
            progress(format!(
                "TXD {retained_name}: consolidation skipped: {error}"
            ));
            txd_result.errors.push(error);
            continue;
        }
        if let Err(error) = parse_txd_texture_contents(&merged) {
            let error = format!("{retained_name}: merged TXD failed validation: {error}");
            progress(error.clone());
            txd_result.errors.push(error);
            continue;
        }

        let donor_set = consolidation.donors.iter().cloned().collect::<HashSet<_>>();
        let affected = context
            .definitions
            .iter()
            .filter_map(|definition| {
                let current = definition_txd_name_from_attrs(definition)?;
                let key = asset_key(current, ".txd");
                donor_set.contains(&key).then_some((
                    definition.id.clone(),
                    asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff"),
                    key,
                ))
            })
            .collect::<Vec<_>>();
        if affected
            .iter()
            .any(|(id, _, _)| readonly_definition_ids.contains(id))
        {
            let warning = format!(
                "{retained_name}: consolidation skipped because a donor is referenced by a read-only definition"
            );
            progress(warning.clone());
            txd_result.warnings.push(warning);
            continue;
        }
        let mut group_dff_renames = BTreeMap::<String, HashMap<String, String>>::new();
        let mut group_error = None;
        for (_, dff_name, donor) in &affected {
            let Some(renames) = donor_renames.get(donor) else {
                continue;
            };
            let target = group_dff_renames.entry(dff_name.clone()).or_default();
            for (old, new) in renames {
                let conflicts_with_group = target.get(old).is_some_and(|existing| existing != new);
                let conflicts_with_existing = dff_renames
                    .get(dff_name)
                    .and_then(|existing| existing.get(old))
                    .is_some_and(|existing| existing != new);
                if conflicts_with_group || conflicts_with_existing {
                    group_error = Some(format!(
                        "{dff_name}: texture {old} maps to multiple retained names"
                    ));
                    break;
                }
                target.insert(old.clone(), new.clone());
            }
        }
        if let Some(error) = group_error {
            progress(error.clone());
            txd_result.errors.push(error);
            continue;
        }

        // A consolidation is all-or-nothing: prove that every required DFF
        // texture reference can be rewritten before recording redirects or
        // donor deletions.
        for (dff_name, renames) in &group_dff_renames {
            let Some(entry) = find_dff_entry_for_geometry(&context, dff_name) else {
                group_error = Some(format!(
                    "{dff_name}: required DFF is unavailable; consolidation cancelled"
                ));
                break;
            };
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(dff_chunk_len(&bytes));
            let missing = missing_dff_texture_names(&bytes, renames);
            if !missing.is_empty() {
                group_error = Some(format!(
                    "{dff_name}: required texture reference(s) {} are missing; consolidation cancelled",
                    missing.join(", ")
                ));
                break;
            }
        }
        if let Some(error) = group_error {
            progress(error.clone());
            txd_result.errors.push(error);
            continue;
        }

        for (dff_name, renames) in group_dff_renames {
            required_dff_renames
                .entry(dff_name.clone())
                .or_default()
                .extend(renames.clone());
            dff_renames.entry(dff_name).or_default().extend(renames);
        }
        let retained_stem = txd_stem(&retained_name);
        for (id, _, _) in &affected {
            if let Some(definition) = context
                .definitions
                .iter_mut()
                .find(|definition| definition.id == *id)
            {
                definition
                    .attrs
                    .insert("txd".to_string(), retained_stem.clone());
                txd_result
                    .definition_redirects
                    .push((id.clone(), retained_stem.clone()));
            }
        }
        txd_updates.insert(retained_name.clone(), merged);
        txd_result.pending_txd_writes.insert(retained_name.clone());
        for donor in &consolidation.donors {
            txd_updates.remove(donor);
            txd_result.pending_txd_writes.remove(donor);
            txd_result.pending_asset_deletes.insert(donor.clone());
        }
        txd_result.consolidation.groups += 1;
        txd_result.consolidation.removed_txds += consolidation.donors.len();
        txd_result.consolidation.added_textures += added;
        txd_result.consolidation.redirected_definitions += affected.len();
        if !consolidation.exact {
            txd_result.warnings.push(format!(
                "{retained_name}: merged unique textures from {} similar TXD(s)",
                consolidation.donors.len()
            ));
        }
        progress(format!(
            "TXD merge {}/{} {}: consolidated {} donor(s), added {} unique texture(s)",
            index + 1,
            consolidation_count,
            retained_name,
            consolidation.donors.len(),
            added
        ));
    }

    let mut geometry = if deep_optimize {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Asset optimization was cancelled before geometry cleanup".to_string());
        }
        let (mut dffs, mut cols) = context.referenced_assets();
        if !scope.dffs {
            dffs.clear();
        }
        if !scope.cols {
            cols.clear();
        }
        progress(format!(
            "Geometry phase: optimizing {} DFF(s) and {} COL(s)",
            dffs.len(),
            cols.len()
        ));
        apply_geometry_cleanup_filtered(&context, &dffs, &cols, cancelled, &progress)
    } else {
        GeometryCleanupResult::default()
    };
    if cancelled.load(Ordering::Relaxed) {
        return Err("Asset optimization was cancelled before staging".to_string());
    }

    let mut staged_assets = geometry
        .staged_assets
        .drain(..)
        .collect::<BTreeMap<String, Vec<u8>>>();
    for (dff_name, renames) in dff_renames {
        if renames.is_empty() {
            continue;
        }
        let geometry_staged = staged_assets.contains_key(&dff_name);
        let mut bytes = if let Some(bytes) = staged_assets.remove(&dff_name) {
            bytes
        } else {
            let Some(entry) = find_dff_entry_for_geometry(&context, &dff_name) else {
                let error = format!("{dff_name}: DFF is unavailable for texture redirection");
                progress(error.clone());
                if required_dff_renames.contains_key(&dff_name) {
                    return Err(error);
                }
                txd_result.errors.push(error);
                continue;
            };
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(dff_chunk_len(&bytes));
            bytes
        };
        if let Some(required) = required_dff_renames.get(&dff_name) {
            let missing = missing_dff_texture_names(&bytes, required);
            if !missing.is_empty() {
                return Err(format!(
                    "{dff_name}: required consolidation texture reference(s) {} disappeared during DFF cleanup",
                    missing.join(", ")
                ));
            }
        }
        let changed = rename_dff_material_textures(&mut bytes, &renames);
        if changed == 0 {
            txd_result.warnings.push(format!(
                "{dff_name}: no matching material reference found for renamed texture(s)"
            ));
        } else {
            txd_result.fixed_dffs += 1;
            txd_result.consolidation.renamed_materials += changed;
            for definition in &context.definitions {
                if context.loaded_definition_ids.contains(&definition.id)
                    && asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff")
                        == dff_name
                {
                    geometry.recompile_ids.insert(definition.id.clone());
                }
            }
            progress(format!(
                "DFF {dff_name}: redirected {changed} texture reference(s)"
            ));
        }
        if geometry_staged || changed > 0 {
            staged_assets.insert(dff_name, bytes);
        }
    }
    for (name, bytes) in txd_updates {
        staged_assets.insert(name, bytes);
    }

    progress(format!(
        "Archive phase: atomically staging {} optimized asset(s)",
        staged_assets.len()
    ));
    upsert_replacement_assets(
        &wip_root_path(&context.root),
        &staged_assets.into_iter().collect::<Vec<_>>(),
    )?;

    let mut staged_txd_index = TxdTextureIndex::new();
    let replacement_img = wip_root_path(&context.root)
        .join("imgs")
        .join(REPLACEMENT_IMG);
    if replacement_img.is_file() {
        index_txd_file(&replacement_img, &mut staged_txd_index);
    }
    txd_result.warnings.sort();
    txd_result.warnings.dedup();
    txd_result.errors.sort();
    txd_result.errors.dedup();
    progress("Archive phase: staged archive validated; applying editor state".to_string());
    Ok(AssetOptimizationWorkerResult {
        txd: txd_result,
        geometry,
        staged_txd_index,
    })
}

pub(super) fn v3_component(value: V3, axis: usize) -> f32 {
    match axis {
        0 => value.x,
        1 => value.y,
        _ => value.z,
    }
}

pub(super) fn oriented_v3(value: V3, permutation: [usize; 3], signs: [f32; 3]) -> V3 {
    V3 {
        x: v3_component(value, permutation[0]) * signs[0],
        y: v3_component(value, permutation[1]) * signs[1],
        z: v3_component(value, permutation[2]) * signs[2],
    }
}

pub(super) fn transform_v3_uniform(
    value: V3,
    permutation: [usize; 3],
    signs: [f32; 3],
    scale: f32,
    offset: V3,
) -> V3 {
    let value = oriented_v3(value, permutation, signs);
    V3 {
        x: value.x * scale + offset.x,
        y: value.y * scale + offset.y,
        z: value.z * scale + offset.z,
    }
}

pub(super) fn collision_geometry_points(mesh: &CollisionMesh) -> Vec<V3> {
    let mut out = mesh.vertices.clone();
    for sphere in &mesh.spheres {
        let r = sphere.radius.abs();
        out.extend([
            V3 {
                x: sphere.center.x - r,
                ..sphere.center
            },
            V3 {
                x: sphere.center.x + r,
                ..sphere.center
            },
            V3 {
                y: sphere.center.y - r,
                ..sphere.center
            },
            V3 {
                y: sphere.center.y + r,
                ..sphere.center
            },
            V3 {
                z: sphere.center.z - r,
                ..sphere.center
            },
            V3 {
                z: sphere.center.z + r,
                ..sphere.center
            },
        ]);
    }
    for col_box in &mesh.boxes {
        for x in [col_box.min.x, col_box.max.x] {
            for y in [col_box.min.y, col_box.max.y] {
                for z in [col_box.min.z, col_box.max.z] {
                    out.push(V3 { x, y, z });
                }
            }
        }
    }
    out
}

pub(super) fn deterministic_sample(points: &[V3], limit: usize) -> Vec<V3> {
    if points.len() <= limit {
        return points.to_vec();
    }
    (0..limit)
        .map(|idx| points[idx.saturating_mul(points.len()) / limit])
        .collect()
}

pub(super) fn point_set_score(source: &[V3], target: &[V3], normalizer: f32) -> f32 {
    if source.is_empty() || target.is_empty() || normalizer <= 0.0001 {
        return f32::INFINITY;
    }
    let sum = source
        .iter()
        .map(|point| {
            target
                .iter()
                .map(|other| {
                    let dx = point.x - other.x;
                    let dy = point.y - other.y;
                    let dz = point.z - other.z;
                    dx * dx + dy * dy + dz * dz
                })
                .fold(f32::INFINITY, f32::min)
                .sqrt()
        })
        .sum::<f32>();
    sum / source.len() as f32 / normalizer
}

#[derive(Clone, Copy)]
pub(super) struct ColAlignment {
    pub(super) permutation: [usize; 3],
    pub(super) signs: [f32; 3],
    pub(super) scale: f32,
    pub(super) offset: V3,
    pub(super) score: f32,
}

pub(super) fn permutation_parity(permutation: [usize; 3]) -> f32 {
    let inversions = usize::from(permutation[0] > permutation[1])
        + usize::from(permutation[0] > permutation[2])
        + usize::from(permutation[1] > permutation[2]);
    if inversions % 2 == 0 { 1.0 } else { -1.0 }
}

pub(super) fn detect_col_alignment(
    mesh: &CollisionMesh,
    dff_vertices: &[V3],
) -> Option<ColAlignment> {
    let all_col_points = collision_geometry_points(mesh);
    if all_col_points.len() < 3 || dff_vertices.len() < 3 {
        return None;
    }
    let full_dff_bounds = bounds_from_vertices(dff_vertices);
    let full_col_bounds = bounds_from_vertices(&all_col_points);
    let full_dff_size = full_dff_bounds.max - full_dff_bounds.min;
    let full_dff_diag = full_dff_size.length();
    if full_dff_diag <= 0.001 {
        return None;
    }
    let center_delta = ((full_dff_bounds.min + full_dff_bounds.max)
        - (full_col_bounds.min + full_col_bounds.max))
        .length()
        * 0.5;
    let full_col_size = full_col_bounds.max - full_col_bounds.min;
    let axis_ratios = [
        full_col_size.x / full_dff_size.x.max(0.001),
        full_col_size.y / full_dff_size.y.max(0.001),
        full_col_size.z / full_dff_size.z.max(0.001),
    ];
    if center_delta <= full_dff_diag * 0.05
        && axis_ratios.iter().all(|ratio| (0.8..=1.25).contains(ratio))
    {
        return None;
    }
    // Candidate scoring is quadratic, so use a deterministic bounded sample.
    // The final transform and bounds still apply to the complete geometry.
    let col_points = deterministic_sample(&all_col_points, 64);
    let dff_points = deterministic_sample(dff_vertices, 64);
    if col_points.len() < 3 || dff_points.len() < 3 {
        return None;
    }
    let dff_bounds = bounds_from_vertices(&dff_points);
    let col_bounds = bounds_from_vertices(&col_points);
    let dff_size = dff_bounds.max - dff_bounds.min;
    let col_size = col_bounds.max - col_bounds.min;
    let dff_diag = dff_size.length();
    if dff_diag <= 0.001 {
        return None;
    }
    let dff_center = (dff_bounds.min + dff_bounds.max) * 0.5;
    let col_center = (col_bounds.min + col_bounds.max) * 0.5;
    let centered = (dff_center - col_center).length() <= dff_diag * 0.1;
    let ratios = [
        col_size.x / dff_size.x.max(0.001),
        col_size.y / dff_size.y.max(0.001),
        col_size.z / dff_size.z.max(0.001),
    ];
    // A centered but oversized collision is commonly intentional. Preserve it
    // rather than deriving a scale merely because its envelope is larger.
    if centered && ratios.iter().copied().fold(0.0f32, f32::max) > 2.5 {
        return None;
    }
    let identity_score = point_set_score(&col_points, &dff_points, dff_diag);
    let permutations = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut best = None::<ColAlignment>;
    for permutation in permutations {
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    let signs = [sx, sy, sz];
                    if permutation_parity(permutation) * sx * sy * sz < 0.0 {
                        continue;
                    }
                    let oriented = col_points
                        .iter()
                        .map(|point| oriented_v3(*point, permutation, signs))
                        .collect::<Vec<_>>();
                    let oriented_bounds = bounds_from_vertices(&oriented);
                    let size = oriented_bounds.max - oriented_bounds.min;
                    let mut scales = [
                        dff_size.x / size.x.max(0.001),
                        dff_size.y / size.y.max(0.001),
                        dff_size.z / size.z.max(0.001),
                    ];
                    scales.sort_by(f32::total_cmp);
                    let scale = scales[1];
                    if !scale.is_finite() || !(0.01..=100.0).contains(&scale) {
                        continue;
                    }
                    let center = (oriented_bounds.min + oriented_bounds.max) * 0.5;
                    let offset_mq = dff_center - center * scale;
                    let offset = V3 {
                        x: offset_mq.x,
                        y: offset_mq.y,
                        z: offset_mq.z,
                    };
                    let transformed = oriented
                        .iter()
                        .map(|point| V3 {
                            x: point.x * scale + offset.x,
                            y: point.y * scale + offset.y,
                            z: point.z * scale + offset.z,
                        })
                        .collect::<Vec<_>>();
                    let score = point_set_score(&transformed, &dff_points, dff_diag);
                    if best.is_none_or(|current| score < current.score) {
                        best = Some(ColAlignment {
                            permutation,
                            signs,
                            scale,
                            offset,
                            score,
                        });
                    }
                }
            }
        }
    }
    let best = best?;
    let identity_transform = best.permutation == [0, 1, 2]
        && best.signs == [1.0, 1.0, 1.0]
        && (best.scale - 1.0).abs() < 0.01
        && to_mq(best.offset).length() < dff_diag * 0.01;
    (!identity_transform && best.score < 0.12 && best.score < identity_score * 0.35).then_some(best)
}

pub(super) fn apply_col_alignment(mesh: &mut CollisionMesh, alignment: ColAlignment) {
    for vertex in &mut mesh.vertices {
        *vertex = transform_v3_uniform(
            *vertex,
            alignment.permutation,
            alignment.signs,
            alignment.scale,
            alignment.offset,
        );
    }
    for sphere in &mut mesh.spheres {
        sphere.center = transform_v3_uniform(
            sphere.center,
            alignment.permutation,
            alignment.signs,
            alignment.scale,
            alignment.offset,
        );
        sphere.radius = sphere.radius.abs() * alignment.scale.abs();
    }
    for col_box in &mut mesh.boxes {
        let mut corners = Vec::with_capacity(8);
        for x in [col_box.min.x, col_box.max.x] {
            for y in [col_box.min.y, col_box.max.y] {
                for z in [col_box.min.z, col_box.max.z] {
                    corners.push(transform_v3_uniform(
                        V3 { x, y, z },
                        alignment.permutation,
                        alignment.signs,
                        alignment.scale,
                        alignment.offset,
                    ));
                }
            }
        }
        let bounds = bounds_from_vertices(&corners);
        col_box.min = V3 {
            x: bounds.min.x,
            y: bounds.min.y,
            z: bounds.min.z,
        };
        col_box.max = V3 {
            x: bounds.max.x,
            y: bounds.max.y,
            z: bounds.max.z,
        };
    }
}

pub(super) fn clean_collision_mesh(mesh: &mut CollisionMesh) -> (usize, usize) {
    let original_vertex_count = mesh.vertices.len();
    let mut seen_spheres = HashSet::new();
    mesh.spheres.retain(|sphere| {
        let valid = sphere.center.x.is_finite()
            && sphere.center.y.is_finite()
            && sphere.center.z.is_finite()
            && sphere.radius.is_finite()
            && sphere.radius.abs() > 0.0001;
        valid
            && seen_spheres.insert((
                [
                    sphere.center.x.to_bits(),
                    sphere.center.y.to_bits(),
                    sphere.center.z.to_bits(),
                    sphere.radius.abs().to_bits(),
                ],
                [
                    sphere.surface.material,
                    sphere.surface.flags,
                    sphere.surface.brightness,
                    sphere.surface.light,
                ],
            ))
    });
    for sphere in &mut mesh.spheres {
        sphere.radius = sphere.radius.abs();
    }
    let mut seen_boxes = HashSet::new();
    mesh.boxes.retain_mut(|col_box| {
        let values = [
            col_box.min.x,
            col_box.min.y,
            col_box.min.z,
            col_box.max.x,
            col_box.max.y,
            col_box.max.z,
        ];
        if !values.into_iter().all(f32::is_finite) {
            return false;
        }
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
        let valid = (max.x - min.x).abs() + (max.y - min.y).abs() + (max.z - min.z).abs() > 0.0001;
        valid
            && seen_boxes.insert((
                [
                    min.x.to_bits(),
                    min.y.to_bits(),
                    min.z.to_bits(),
                    max.x.to_bits(),
                    max.y.to_bits(),
                    max.z.to_bits(),
                ],
                [
                    col_box.surface.material,
                    col_box.surface.flags,
                    col_box.surface.brightness,
                    col_box.surface.light,
                ],
            ))
    });
    let mut unique_vertices = Vec::<V3>::new();
    let mut unique_by_position = HashMap::<[u32; 3], u16>::new();
    let mut vertex_remap = Vec::<Option<u16>>::with_capacity(mesh.vertices.len());
    for vertex in &mesh.vertices {
        if !vertex.x.is_finite() || !vertex.y.is_finite() || !vertex.z.is_finite() {
            vertex_remap.push(None);
            continue;
        }
        let key = [vertex.x.to_bits(), vertex.y.to_bits(), vertex.z.to_bits()];
        let next = unique_vertices.len() as u16;
        let index = *unique_by_position.entry(key).or_insert_with(|| {
            unique_vertices.push(*vertex);
            next
        });
        vertex_remap.push(Some(index));
    }
    for face in &mut mesh.faces {
        face.a = vertex_remap
            .get(face.a as usize)
            .and_then(|index| *index)
            .unwrap_or(u16::MAX);
        face.b = vertex_remap
            .get(face.b as usize)
            .and_then(|index| *index)
            .unwrap_or(u16::MAX);
        face.c = vertex_remap
            .get(face.c as usize)
            .and_then(|index| *index)
            .unwrap_or(u16::MAX);
    }
    mesh.vertices = unique_vertices;
    let before_faces = mesh.faces.len();
    let mut seen_faces = HashSet::new();
    mesh.faces.retain(|face| {
        if face.a == face.b || face.b == face.c || face.c == face.a {
            return false;
        }
        let Some((a, b, c)) = mesh
            .vertices
            .get(face.a as usize)
            .zip(mesh.vertices.get(face.b as usize))
            .zip(mesh.vertices.get(face.c as usize))
            .map(|((a, b), c)| (a, b, c))
        else {
            return false;
        };
        let area = (to_mq(*b) - to_mq(*a))
            .cross(to_mq(*c) - to_mq(*a))
            .length_squared();
        let mut indices = [face.a, face.b, face.c];
        indices.sort_unstable();
        area > 0.0000001 && seen_faces.insert((indices, face.material, face.light))
    });
    let mut used = BTreeSet::new();
    for face in &mesh.faces {
        used.extend([face.a as usize, face.b as usize, face.c as usize]);
    }
    let mut remap = HashMap::new();
    let mut vertices = Vec::with_capacity(used.len());
    for old in used {
        if let Some(vertex) = mesh.vertices.get(old).copied() {
            remap.insert(old, vertices.len() as u16);
            vertices.push(vertex);
        }
    }
    for face in &mut mesh.faces {
        face.a = remap[&(face.a as usize)];
        face.b = remap[&(face.b as usize)];
        face.c = remap[&(face.c as usize)];
    }
    mesh.vertices = vertices;
    mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
    (
        before_faces.saturating_sub(mesh.faces.len()),
        original_vertex_count.saturating_sub(mesh.vertices.len()),
    )
}

pub(super) fn union_bounds(a: Bounds, b: Bounds) -> Bounds {
    Bounds {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    }
}

pub(super) fn optimized_col_header_bounds(
    mesh: &CollisionMesh,
    dff_bounds: Option<Bounds>,
) -> Option<Bounds> {
    let has_collision_geometry =
        !mesh.vertices.is_empty() || !mesh.spheres.is_empty() || !mesh.boxes.is_empty();
    let collision_bounds = has_collision_geometry
        .then(|| collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes));
    match (dff_bounds, collision_bounds) {
        (Some(dff), Some(collision)) => Some(union_bounds(dff, collision)),
        (Some(dff), None) => Some(dff),
        (None, Some(collision)) => Some(collision),
        (None, None) => None,
    }
}

pub(super) fn col_header_matches_bounds(bytes: &[u8], bounds: Bounds) -> bool {
    if bytes.len() < 72 || !matches!(&bytes[0..4], b"COL2" | b"COL3" | b"COL4") {
        return false;
    }
    let min = vec3(rdf32(bytes, 32), rdf32(bytes, 36), rdf32(bytes, 40));
    let max = vec3(rdf32(bytes, 44), rdf32(bytes, 48), rdf32(bytes, 52));
    [min.x, min.y, min.z, max.x, max.y, max.z]
        .into_iter()
        .all(f32::is_finite)
        && (min.x - bounds.min.x).abs() <= 0.001
        && (min.y - bounds.min.y).abs() <= 0.001
        && (min.z - bounds.min.z).abs() <= 0.001
        && (max.x - bounds.max.x).abs() <= 0.001
        && (max.y - bounds.max.y).abs() <= 0.001
        && (max.z - bounds.max.z).abs() <= 0.001
}

pub(super) fn apply_geometry_cleanup_filtered(
    context: &GeometryOptimizationContext,
    dff_filter: &BTreeSet<String>,
    col_filter: &BTreeSet<String>,
    cancelled: &AtomicBool,
    progress: &impl Fn(String),
) -> GeometryCleanupResult {
    let mut result = GeometryCleanupResult::default();
    result.referenced_dffs = dff_filter.clone();
    result.referenced_cols = col_filter.clone();
    let wip_root = wip_root_path(&context.root);
    let mut staged_assets = Vec::<(String, Vec<u8>)>::new();
    let mut recompile_ids = BTreeSet::<String>::new();
    let mut staged_collision_meshes = Vec::<(String, CollisionMesh)>::new();
    let mut dff_to_definition_ids = BTreeMap::<String, Vec<String>>::new();
    for def in &context.definitions {
        if !context.loaded_definition_ids.contains(&def.id) {
            continue;
        }
        let dff_name = asset_key_opt(def.attrs.get("dff"), &def.id, ".dff");
        if !dff_filter.contains(&dff_name) {
            continue;
        }
        dff_to_definition_ids
            .entry(dff_name)
            .or_default()
            .push(def.id.clone());
    }
    let mut dff_meshes = BTreeMap::<String, RawMesh>::new();
    let dff_count = dff_to_definition_ids.len();
    for (dff_index, (dff_name, definition_ids)) in dff_to_definition_ids.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            result.errors.push("DFF optimization cancelled".to_string());
            break;
        }
        let Some(entry) = find_dff_entry_for_geometry(context, dff_name) else {
            result
                .errors
                .push(format!("{dff_name}: referenced DFF is unavailable"));
            progress(format!(
                "DFF {}/{} {}: unavailable",
                dff_index + 1,
                dff_count,
                dff_name
            ));
            continue;
        };
        result.dffs_scanned += 1;
        let mut source = read_img_entry(&entry);
        source.truncate(dff_chunk_len(&source));
        let opaque_materials = context
            .opaque_materials_by_dff
            .get(dff_name)
            .cloned()
            .unwrap_or_default();
        let transparent_materials = context
            .transparent_materials_by_dff
            .get(dff_name)
            .cloned()
            .unwrap_or_default();
        match optimize_dff_bytes(
            dff_name,
            &source,
            context.building_dffs.contains(dff_name),
            &opaque_materials,
            &transparent_materials,
        ) {
            Ok(output) => {
                result.dff_vertices_removed += output.compaction.vertices_removed;
                result.dff_triangles_removed += output.compaction.invalid_triangles_removed
                    + output.compaction.degenerate_triangles_removed
                    + output.compaction.duplicate_triangles_removed;
                result.dff_materials_removed += output.compaction.materials_removed;
                result.dff_triangles_reordered += output.compaction.triangles_reordered;
                result.dff_transparent_faces_reordered += output.transparent_faces_reordered;
                let raw = parse_dff_mesh(&output.bytes);
                if output.bytes != source {
                    staged_assets.push((dff_name.clone(), output.bytes.clone()));
                    result.dffs_repaired += 1;
                    if !output.reasons.is_empty() {
                        result
                            .warnings
                            .push(format!("{dff_name}: {}", output.reasons.join("; ")));
                    }
                    for id in definition_ids {
                        recompile_ids.insert(id.clone());
                    }
                    progress(format!(
                        "DFF {}/{} {}: optimized ({} vertices, {} triangles, {} materials removed)",
                        dff_index + 1,
                        dff_count,
                        dff_name,
                        output.compaction.vertices_removed,
                        output.compaction.invalid_triangles_removed
                            + output.compaction.degenerate_triangles_removed
                            + output.compaction.duplicate_triangles_removed,
                        output.compaction.materials_removed
                    ));
                } else {
                    progress(format!(
                        "DFF {}/{} {}: valid; no rewrite",
                        dff_index + 1,
                        dff_count,
                        dff_name
                    ));
                }
                result.warnings.extend(
                    output
                        .warnings
                        .into_iter()
                        .map(|warning| format!("{dff_name}: {warning}")),
                );
                dff_meshes.insert(dff_name.clone(), raw);
            }
            Err(err) => {
                progress(format!(
                    "DFF {}/{} {}: error: {}",
                    dff_index + 1,
                    dff_count,
                    dff_name,
                    err
                ));
                result.errors.push(format!("{dff_name}: {err}"));
            }
        }
    }

    let mut col_to_dffs = BTreeMap::<String, BTreeSet<String>>::new();
    for def in &context.definitions {
        if !context.loaded_definition_ids.contains(&def.id) {
            continue;
        }
        let dff_name = asset_key_opt(def.attrs.get("dff"), &def.id, ".dff");
        let col_name = def
            .attrs
            .get("col")
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| asset_key(value, ".col"))
            .unwrap_or_else(|| asset_key_opt(def.attrs.get("dff"), &def.id, ".col"));
        if !col_filter.contains(&col_name) {
            continue;
        }
        col_to_dffs.entry(col_name).or_default().insert(dff_name);
    }
    let entries = collect_resource_col_entries(&context.root);
    let col_count = col_to_dffs.len();
    for (col_index, (col_name, dff_names)) in col_to_dffs.into_iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            result.errors.push("COL optimization cancelled".to_string());
            break;
        }
        let Some(entry) = entries.get(&col_name) else {
            result
                .errors
                .push(format!("{col_name}: referenced COL is unavailable"));
            progress(format!(
                "COL {}/{} {}: unavailable",
                col_index + 1,
                col_count,
                col_name
            ));
            continue;
        };
        result.cols_scanned += 1;
        let source = read_col_entry_bytes(entry);
        let before_issues = validate_col_for_game_load(&col_name, &source);
        let model_names = collect_col_model_names(&source);
        if model_names.len() > 1 {
            result.warnings.push(format!(
                "{col_name}: contains {} internal COL models; validated but left unchanged because a single definition-level alignment would be ambiguous",
                model_names.len()
            ));
            progress(format!(
                "COL {}/{} {}: multi-model; validated without rewrite",
                col_index + 1,
                col_count,
                col_name
            ));
            continue;
        }
        // Bounds-only models are now editable, so canonicalize their empty
        // section offsets before parsing instead of relying on parse failure
        // to identify this repairable legacy layout.
        if let Some(updated) = repair_zero_count_col_offsets(&source) {
            let issues = validate_col_for_game_load(&col_name, &updated);
            if !col_validation_has_errors(&issues) {
                staged_assets.push((col_name.clone(), updated));
                result.cols_repaired += 1;
                result
                    .warnings
                    .extend(issues.iter().map(|issue| issue.label(&col_name)));
                progress(format!(
                    "COL {}/{} {}: canonicalized empty section offsets",
                    col_index + 1,
                    col_count,
                    col_name
                ));
                continue;
            }
        }
        let Some(mut mesh) = parse_col_mesh(&source, entry) else {
            if !col_validation_has_errors(&before_issues) {
                result
                    .warnings
                    .extend(before_issues.iter().map(|issue| issue.label(&col_name)));
                progress(format!(
                    "COL {}/{} {}: valid; no editable collision geometry",
                    col_index + 1,
                    col_count,
                    col_name
                ));
                continue;
            }
            let details = before_issues
                .iter()
                .filter(|issue| issue.severity == ColLoadIssueSeverity::Error)
                .take(4)
                .map(|issue| {
                    if issue.model.trim().is_empty() {
                        issue.message.clone()
                    } else {
                        format!("{}: {}", issue.model, issue.message)
                    }
                })
                .collect::<Vec<_>>()
                .join("; ");
            result.errors.push(format!(
                "{col_name}: COL failed game-load validation: {details}"
            ));
            progress(format!(
                "COL {}/{} {}: failed game-load validation",
                col_index + 1,
                col_count,
                col_name
            ));
            continue;
        };
        if mesh.vertices.is_empty()
            && mesh.faces.is_empty()
            && mesh.spheres.is_empty()
            && mesh.boxes.is_empty()
        {
            if !col_validation_has_errors(&before_issues) {
                result
                    .warnings
                    .extend(before_issues.iter().map(|issue| issue.label(&col_name)));
                progress(format!(
                    "COL {}/{} {}: valid; no editable collision geometry",
                    col_index + 1,
                    col_count,
                    col_name
                ));
                continue;
            }
            let details = before_issues
                .iter()
                .filter(|issue| issue.severity == ColLoadIssueSeverity::Error)
                .take(4)
                .map(|issue| {
                    if issue.model.trim().is_empty() {
                        issue.message.clone()
                    } else {
                        format!("{}: {}", issue.model, issue.message)
                    }
                })
                .collect::<Vec<_>>()
                .join("; ");
            result.errors.push(format!(
                "{col_name}: COL failed game-load validation: {details}"
            ));
            progress(format!(
                "COL {}/{} {}: failed game-load validation",
                col_index + 1,
                col_count,
                col_name
            ));
            continue;
        }
        let mut dff_vertices = Vec::new();
        let mut dff_bounds = None::<Bounds>;
        for dff_name in &dff_names {
            let fallback_raw = if dff_meshes.contains_key(dff_name) {
                None
            } else {
                find_dff_entry_for_geometry(context, dff_name).map(|entry| {
                    let mut bytes = read_img_entry(&entry);
                    bytes.truncate(dff_chunk_len(&bytes));
                    parse_dff_mesh(&bytes)
                })
            };
            let Some(raw) = dff_meshes.get(dff_name).or(fallback_raw.as_ref()) else {
                result.warnings.push(format!(
                    "{col_name}: could not compare alignment with unavailable {dff_name}"
                ));
                continue;
            };
            if raw.vertices.is_empty() {
                continue;
            }
            let bounds = bounds_from_vertices(&raw.vertices);
            dff_bounds = Some(dff_bounds.map_or(bounds, |current| union_bounds(current, bounds)));
            dff_vertices.extend_from_slice(&raw.vertices);
        }
        let original_mesh = mesh.clone();
        let (removed_faces, removed_vertices) = clean_collision_mesh(&mut mesh);
        let winding = if dff_names
            .iter()
            .any(|dff_name| context.building_dffs.contains(dff_name))
        {
            repair_inverted_ground_winding(&mut mesh)
        } else {
            ColWindingRepairStats::default()
        };
        let coplanar = merge_connected_coplanar_faces(&mut mesh);
        let (post_merge_faces, post_merge_vertices) = clean_collision_mesh(&mut mesh);
        result.col_faces_removed += removed_faces + coplanar.faces_removed + post_merge_faces;
        result.col_vertices_removed += removed_vertices + post_merge_vertices;
        result.col_coplanar_faces_removed += coplanar.faces_removed;
        if winding.faces_reoriented != 0 {
            result.col_winding_meshes_repaired += 1;
            result.col_faces_reoriented += winding.faces_reoriented;
            result.warnings.push(format!(
                "{col_name}: reversed {} collision face(s) whose GTA plane normals pointed below the road",
                winding.faces_reoriented
            ));
        }

        let mut alignment_applied = false;
        if dff_names.len() == 1
            && let Some(alignment) = detect_col_alignment(&mesh, &dff_vertices)
        {
            apply_col_alignment(&mut mesh, alignment);
            alignment_applied = true;
            result.col_alignments += 1;
            result.warnings.push(format!(
                "{col_name}: corrected geometry-derived alignment (scale {:.5}, residual {:.4})",
                alignment.scale, alignment.score
            ));
        }
        if let Some(bounds) = dff_bounds {
            let col_bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
            let dff_size = bounds.max - bounds.min;
            let col_size = col_bounds.max - col_bounds.min;
            let dff_center = (bounds.min + bounds.max) * 0.5;
            let col_center = (col_bounds.min + col_bounds.max) * 0.5;
            let largest_ratio = [
                col_size.x / dff_size.x.max(0.001),
                col_size.y / dff_size.y.max(0.001),
                col_size.z / dff_size.z.max(0.001),
            ]
            .into_iter()
            .fold(0.0f32, f32::max);
            if largest_ratio > 2.5 && (col_center - dff_center).length() <= dff_size.length() * 0.1
            {
                result.warnings.push(format!(
                    "{col_name}: collision is intentionally-preserved oversized geometry ({largest_ratio:.2}x largest-axis ratio); review recommended"
                ));
            }
        }
        // The model header is the collision broad phase used by GTA/MTA. It
        // must enclose both the visual model and all collision primitives.
        // Using only the DFF bounds silently makes intentionally oversized COL
        // geometry unreachable even though its triangles remain intact.
        let header_bounds = optimized_col_header_bounds(&mesh, dff_bounds);
        let spatial_stats = col_spatial_group_stats(&mesh);
        let spatial_groups_need_rebuild = col_spatial_face_groups_need_rebuild(&source, &mesh);
        let needs_rewrite = !before_issues.is_empty()
            || mesh != original_mesh
            || alignment_applied
            || spatial_groups_need_rebuild
            || header_bounds.is_some_and(|bounds| !col_header_matches_bounds(&source, bounds));
        if !needs_rewrite {
            progress(format!(
                "COL {}/{} {}: valid; no rewrite",
                col_index + 1,
                col_count,
                col_name
            ));
            continue;
        }
        let template = col_write_template(&source, &col_name);
        let mut updated =
            match write_col_mesh_from_template_with_bounds(&template, &mesh, header_bounds) {
                Ok(bytes) => bytes,
                Err(err) => {
                    result.errors.push(format!("{col_name}: {err}"));
                    progress(format!(
                        "COL {}/{} {}: repair failed: {}",
                        col_index + 1,
                        col_count,
                        col_name,
                        err
                    ));
                    continue;
                }
            };
        set_col_model_names_from_entry(&mut updated, &col_name);
        let issues = validate_col_for_game_load(&col_name, &updated);
        if col_validation_has_errors(&issues) {
            result.errors.push(format!(
                "{col_name}: repaired COL still fails validation: {}",
                issues
                    .iter()
                    .map(|issue| issue.label(&col_name))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
            continue;
        }
        result
            .warnings
            .extend(issues.iter().map(|issue| issue.label(&col_name)));
        let changed = updated != source;
        if changed {
            staged_assets.push((col_name.clone(), updated.clone()));
            result.cols_repaired += 1;
            if spatial_groups_need_rebuild {
                result.col_face_groups_generated += spatial_stats.groups_generated;
                result.col_faces_spatially_reordered += spatial_stats.faces_reordered;
            }
            let replacement_entry = ImgEntry {
                img_path: wip_root.join("imgs").join(REPLACEMENT_IMG),
                name: col_name.clone(),
                offset: 0,
                size: updated.len() as u32,
            };
            if let Some(reparsed) = parse_col_mesh(&updated, &replacement_entry) {
                staged_collision_meshes.push((col_name.clone(), reparsed));
            }
            progress(format!(
                "COL {}/{} {}: optimized ({} faces, {} vertices removed{}{})",
                col_index + 1,
                col_count,
                col_name,
                removed_faces + coplanar.faces_removed + post_merge_faces,
                removed_vertices + post_merge_vertices,
                if winding.faces_reoriented != 0 {
                    format!(", {} faces reoriented", winding.faces_reoriented)
                } else {
                    String::new()
                },
                if alignment_applied {
                    ", alignment corrected"
                } else {
                    ""
                }
            ));
        } else {
            progress(format!(
                "COL {}/{} {}: validated; encoded bytes unchanged",
                col_index + 1,
                col_count,
                col_name
            ));
        }
    }
    result.staged_assets = staged_assets;
    result.recompile_ids = recompile_ids;
    result.collision_meshes = staged_collision_meshes;
    result.warnings.sort();
    result.warnings.dedup();
    result.errors.sort();
    result.errors.dedup();
    result
}

pub(super) fn txd_stem(name: &str) -> String {
    name.strip_suffix(".txd").unwrap_or(name).to_string()
}

#[allow(dead_code)]
pub(super) fn apply_txd_consolidations(
    app: &mut AppState,
    plans: Vec<TxdConsolidation>,
) -> TxdConsolidationResult {
    let mut result = TxdConsolidationResult::default();
    let wip_root = wip_root_path(&app.root);
    for plan in plans {
        let Some(retained_entry) = find_txd_entry_for_app(app, &plan.retained) else {
            result.errors.push(format!(
                "{}: retained TXD is no longer available",
                plan.retained
            ));
            continue;
        };
        let mut merged = read_txd_entry_bytes(&retained_entry);
        let mut donor_renames = BTreeMap::<String, HashMap<String, String>>::new();
        let mut added = 0usize;
        let mut group_error = None;
        for donor in &plan.donors {
            let Some(entry) = find_txd_entry_for_app(app, donor) else {
                group_error = Some(format!("{donor}: donor TXD is no longer available"));
                break;
            };
            match merge_txd_bytes(std::mem::take(&mut merged), &read_txd_entry_bytes(&entry)) {
                Ok((next, renames, count)) => {
                    merged = next;
                    donor_renames.insert(donor.clone(), renames);
                    added += count;
                }
                Err(err) => {
                    group_error = Some(format!(
                        "{} + {donor}: consolidation revalidation failed: {err}",
                        plan.retained
                    ));
                    break;
                }
            }
        }
        if let Some(err) = group_error {
            result.errors.push(err);
            continue;
        }

        let donor_set = plan.donors.iter().cloned().collect::<HashSet<_>>();
        let affected = app
            .definitions
            .iter()
            .filter_map(|(id, def)| {
                let current = definition_txd_name_from_attrs(def)?;
                let key = asset_key(current, ".txd");
                donor_set.contains(&key).then_some((
                    id.clone(),
                    asset_key_opt(def.attrs.get("dff"), &def.id, ".dff"),
                    key,
                ))
            })
            .collect::<Vec<_>>();
        if affected
            .iter()
            .any(|(id, _, _)| app.readonly_definition_ids.contains(id))
        {
            result.warnings.push(format!(
                "{}: consolidation skipped because a donor is referenced by a read-only definition",
                plan.retained
            ));
            continue;
        }
        let mut dff_renames = BTreeMap::<String, HashMap<String, String>>::new();
        let mut rename_conflict = None;
        for (_, dff_name, donor) in &affected {
            let Some(renames) = donor_renames.get(donor) else {
                continue;
            };
            let target = dff_renames.entry(dff_name.clone()).or_default();
            for (old, new) in renames {
                if target.get(old).is_some_and(|existing| existing != new) {
                    rename_conflict = Some(format!(
                        "{dff_name}: texture {old} maps to multiple retained names"
                    ));
                    break;
                }
                target.insert(old.clone(), new.clone());
            }
        }
        if let Some(err) = rename_conflict {
            result.errors.push(err);
            continue;
        }

        let mut rewritten = Vec::<(String, Vec<u8>, usize)>::new();
        for (dff_name, renames) in dff_renames {
            if renames.is_empty() {
                continue;
            }
            let Some(entry) = find_dff_entry_for_app(app, &dff_name) else {
                group_error = Some(format!("{dff_name}: referenced DFF is unavailable"));
                break;
            };
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(dff_chunk_len(&bytes));
            let changed = rename_dff_material_textures(&mut bytes, &renames);
            if changed < renames.len() {
                result.warnings.push(format!(
                    "{dff_name}: redirected {changed}/{} deduplicated texture name(s)",
                    renames.len()
                ));
            }
            rewritten.push((dff_name, bytes, changed));
        }
        if let Some(err) = group_error {
            result.errors.push(err);
            continue;
        }

        // Stage and verify the retained dictionary and every required DFF
        // rewrite before redirecting definitions or marking donors for delete.
        if let Err(err) = upsert_replacement_txd(&wip_root, &plan.retained, &merged) {
            result.errors.push(format!("{}: {err}", plan.retained));
            continue;
        }
        let mut write_failed = false;
        for (dff_name, bytes, _) in &rewritten {
            if let Err(err) = upsert_replacement_dff(&wip_root, dff_name, bytes) {
                result.errors.push(format!("{dff_name}: {err}"));
                write_failed = true;
            }
        }
        if write_failed {
            continue;
        }
        let Some(staged) = find_txd_entry_for_app(app, &plan.retained) else {
            result.errors.push(format!(
                "{}: staged consolidated TXD could not be re-indexed",
                plan.retained
            ));
            continue;
        };
        if let Err(err) = parse_txd_texture_contents(&read_txd_entry_bytes(&staged)) {
            result.errors.push(format!(
                "{}: staged consolidated TXD failed validation: {err}",
                plan.retained
            ));
            continue;
        }

        let definitions_before = app.definitions.clone();
        let retained_stem = txd_stem(&plan.retained);
        for (id, _, _) in &affected {
            if let Some(def) = app.definitions.get_mut(id) {
                def.attrs.insert("txd".to_string(), retained_stem.clone());
            }
        }
        let still_referenced = app.definitions.values().any(|def| {
            definition_txd_name_from_attrs(def)
                .map(|name| asset_key(name, ".txd"))
                .is_some_and(|name| donor_set.contains(&name))
        });
        if still_referenced {
            app.definitions = definitions_before;
            result.errors.push(format!(
                "{}: donor references remained after redirection; deletion cancelled",
                plan.retained
            ));
            continue;
        }
        app.pending_txd_writes.insert(plan.retained.clone());
        reindex_staged_txd(app, &plan.retained);
        for donor in &plan.donors {
            app.pending_txd_writes.remove(donor);
            app.pending_asset_deletes.insert(donor.clone());
        }
        let _ = recompile_definitions_using_txd(app, &plan.retained);
        clear_history_for_external_change(app);
        result.groups += 1;
        result.removed_txds += plan.donors.len();
        result.added_textures += added;
        result.redirected_definitions += affected.len();
        result.rewritten_dffs += rewritten.len();
        result.renamed_materials += rewritten.iter().map(|(_, _, count)| count).sum::<usize>();
        if !plan.exact {
            result.warnings.push(format!(
                "{}: merged unique textures from {} similar TXD(s)",
                plan.retained,
                plan.donors.len()
            ));
        }
    }
    result
}

pub(super) fn txd_profile_label(profile: TxdOptimizationProfile) -> &'static str {
    if profile == TxdOptimizationProfile::lossless() {
        "Lossless"
    } else {
        "Balanced"
    }
}

pub(super) fn signed_texture_savings(bytes_saved: i64) -> String {
    if bytes_saved >= 0 {
        format!("+{} saved", format_bytes(bytes_saved as usize))
    } else {
        format!(
            "-{} (size increase)",
            format_bytes(bytes_saved.unsigned_abs() as usize)
        )
    }
}

#[allow(dead_code)]
pub(super) fn txd_profile_log(plan: &TxdCleanupPlan) -> Vec<String> {
    let mut log = vec![format!(
        "TXD profile: {} (texture payload {}, unused-texture purge saves {})",
        txd_profile_label(plan.profile),
        signed_texture_savings(plan.profile_bytes_saved),
        format_bytes(plan.purge_bytes)
    )];
    for target in &plan.targets {
        for report in &target.profile_reports {
            log.push(format!(
                "{} / {}: {}x{} {} ({} mip{}) -> {}x{} {} ({} mip{}); {}",
                target.txd_name,
                report.texture_name,
                report.old_dimensions.0,
                report.old_dimensions.1,
                report.old_format,
                report.old_mip_count,
                if report.old_mip_count == 1 { "" } else { "s" },
                report.new_dimensions.0,
                report.new_dimensions.1,
                report.new_format,
                report.new_mip_count,
                if report.new_mip_count == 1 { "" } else { "s" },
                signed_texture_savings(report.bytes_saved)
            ));
            log.extend(report.warnings.iter().map(|warning| {
                format!("{} / {}: {warning}", target.txd_name, report.texture_name)
            }));
        }
    }
    log
}

#[allow(dead_code)]
pub(crate) fn apply_txd_cleanup_plan(app: &mut AppState, plan: TxdCleanupPlan) -> Vec<String> {
    struct PreparedTxdUpdate {
        name: String,
        bytes: Vec<u8>,
        dff_names: Vec<String>,
        removed: usize,
        bytes_saved: usize,
        fixed_count: usize,
        fixes: Vec<String>,
        renames: HashMap<String, String>,
    }
    let mut cleaned_txds = 0usize;
    let mut removed_textures = 0usize;
    let mut removed_bytes = 0usize;
    let mut fixed_textures = 0usize;
    let mut renamed_textures = 0usize;
    let mut fixed_dffs = 0usize;
    let mut fixed_txds = Vec::<String>::new();
    let mut dff_renames = HashMap::<String, HashMap<String, String>>::new();
    let consolidations = plan.consolidations.clone();
    let deep_optimize = plan.deep_optimize;
    let profile = plan.profile;
    let profile_bytes_saved = plan.profile_bytes_saved;
    let mut apply_log = txd_profile_log(&plan);
    let skipped = plan.skipped;
    let mut errors = plan.errors;
    let mut warnings = plan.warnings;
    let mut prepared_updates = Vec::<PreparedTxdUpdate>::new();
    for target in plan.targets {
        let Some(entry) = find_txd_entry_for_app(app, &target.txd_name) else {
            errors.push(format!("{}: TXD is no longer available", target.txd_name));
            continue;
        };
        let current = read_txd_entry_bytes(&entry);
        if stable_bytes_fingerprint(&current) != target.source_fingerprint {
            errors.push(format!(
                "{}: TXD changed after the background scan; run optimization again",
                target.txd_name
            ));
            continue;
        }
        if target.purge_count == 0
            && target.format_fix_count == 0
            && target.texture_renames.is_empty()
        {
            continue;
        }
        prepared_updates.push(PreparedTxdUpdate {
            name: target.txd_name,
            bytes: target.prepared_bytes,
            dff_names: target.dff_names,
            removed: target.purge_count,
            bytes_saved: target.purge_bytes,
            fixed_count: target.format_fix_count,
            fixes: target.format_fixes,
            renames: target.texture_renames,
        });
    }
    let wip_root = wip_root_path(&app.root);
    if !prepared_updates.is_empty() {
        let assets = prepared_updates
            .iter()
            .map(|update| (update.name.clone(), update.bytes.clone()))
            .collect::<Vec<_>>();
        match upsert_replacement_assets(&wip_root, &assets) {
            Ok(()) => {
                for update in prepared_updates {
                    app.pending_txd_writes.insert(update.name.clone());
                    reindex_staged_txd(app, &update.name);
                    cleaned_txds += 1;
                    removed_textures += update.removed;
                    removed_bytes += update.bytes_saved;
                    fixed_textures += update.fixed_count;
                    renamed_textures += update.renames.len();
                    for dff_name in update.dff_names {
                        dff_renames
                            .entry(dff_name)
                            .or_default()
                            .extend(update.renames.clone());
                    }
                    fixed_txds.extend(
                        update
                            .fixes
                            .into_iter()
                            .map(|fix| format!("{}: {fix}", update.name)),
                    );
                }
            }
            Err(err) => errors.push(format!("Could not stage cleaned TXD batch: {err}")),
        }
    }
    let mut staged_dff_renames = Vec::<(String, Vec<u8>)>::new();
    for (dff_name, renames) in dff_renames {
        let Some(entry) = find_dff_entry_for_app(app, &dff_name) else {
            errors.push(format!("{dff_name}: DFF is no longer available"));
            continue;
        };
        let mut bytes = read_img_entry(&entry);
        let changed = rename_dff_material_textures(&mut bytes, &renames);
        if changed == 0 {
            warnings.push(format!(
                "{dff_name}: no matching material reference found for renamed texture(s)"
            ));
            continue;
        }
        staged_dff_renames.push((dff_name, bytes));
    }
    if !staged_dff_renames.is_empty() {
        match upsert_replacement_assets(&wip_root, &staged_dff_renames) {
            Ok(()) => fixed_dffs = staged_dff_renames.len(),
            Err(err) => errors.push(format!("Could not stage TXD-reference DFF batch: {err}")),
        }
    }
    let consolidation = apply_txd_consolidations(app, consolidations);
    errors.extend(consolidation.errors.clone());
    warnings.extend(consolidation.warnings.clone());
    let geometry = GeometryCleanupResult::default();
    warnings.sort();
    warnings.dedup();
    refresh_validation_cache(app);
    let fixed_msg = if fixed_textures > 0 {
        let shown = fixed_txds.iter().take(6).cloned().collect::<Vec<_>>();
        let more = fixed_txds.len().saturating_sub(shown.len());
        let suffix = if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        };
        format!(
            " Fixed {fixed_textures} texture format/size issue(s): {}{}.",
            shown.join(" | "),
            suffix
        )
    } else {
        String::new()
    };
    let warning_msg = if warnings.is_empty() {
        String::new()
    } else {
        let shown = warnings.iter().take(5).cloned().collect::<Vec<_>>();
        let more = warnings.len().saturating_sub(shown.len());
        if more > 0 {
            format!(
                " Remaining warning(s) not fixed: {}; and {more} more.",
                shown.join(" | ")
            )
        } else {
            format!(" Remaining warning(s) not fixed: {}.", shown.join(" | "))
        }
    };
    if errors.is_empty() {
        app.status_message = format!(
            "{} ({}) staged {cleaned_txds} cleaned TXD(s) and {} consolidation group(s): texture policy {}, removed {removed_textures} unused texture(s), saving {}, added {} unique texture(s), redirected {} definition(s), staged {} duplicate TXD deletion(s), renamed {renamed_textures} overlong texture(s), repaired {}/{} DFF(s), repaired {}/{} COL(s) ({} faces and {} vertices culled, {} collision faces reoriented, {} alignment(s) corrected), and updated {} texture-reference DFF(s).{fixed_msg} Skipped {skipped} external or missing TXD(s). Save promotes staged cleanup.{warning_msg}",
            if deep_optimize {
                "Asset optimization"
            } else {
                "TXD cleanup"
            },
            txd_profile_label(profile),
            consolidation.groups,
            signed_texture_savings(profile_bytes_saved),
            format_bytes(removed_bytes),
            consolidation.added_textures,
            consolidation.redirected_definitions,
            consolidation.removed_txds,
            geometry.dffs_repaired,
            geometry.dffs_scanned,
            geometry.cols_repaired,
            geometry.cols_scanned,
            geometry.col_faces_removed,
            geometry.col_vertices_removed,
            geometry.col_faces_reoriented,
            geometry.col_alignments,
            fixed_dffs + consolidation.rewritten_dffs,
        );
    } else {
        app.status_message = format!(
            "TXD cleanup ({}) applied texture policy ({}), removed {removed_textures} texture(s), saving {}, fixed {fixed_textures} format/size issue(s), renamed {renamed_textures} overlong texture(s), updated {fixed_dffs} DFF(s), skipped {skipped}, and hit {} error(s): {}{warning_msg}",
            txd_profile_label(profile),
            signed_texture_savings(profile_bytes_saved),
            format_bytes(removed_bytes),
            errors.len(),
            errors.join(" | ")
        );
    }
    apply_log.push(app.status_message.clone());
    apply_log.extend(warnings);
    apply_log.extend(errors);
    apply_log
}

pub(crate) fn request_txd_cleanup(app: &mut AppState) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_picker_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.corona_generation_job.is_some()
        || app.day_night_merge_job.is_some()
        || app.light_lod_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
    {
        app.status_message =
            "TXD cleanup cannot start while another asset writer is running.".to_string();
        return;
    }
    if request_save_before_cleanup(app, ConfirmAction::RequestTxdCleanup, "TXD cleanup") {
        return;
    }
    let job = TxdCleanupJob::new(app, false, TxdOptimizationProfile::lossless());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| job.run_to_completion()).map_err(|panic| {
            panic
                .downcast_ref::<&str>()
                .map(|message| (*message).to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown TXD cleanup scan panic".to_string())
        });
        let _ = tx.send(result);
    });
    app.asset_optimization_scan_rx = Some(rx);
    app.status_message = "TXD cleanup scan running in background...".to_string();
}

pub(crate) fn start_loaded_asset_optimization(app: &mut AppState, plan: TxdCleanupPlan) {
    // Keep every CPU- and IO-heavy phase off the render thread. The worker
    // builds one deterministic replacement-archive transaction and streams
    // per-asset progress while the main loop remains responsive.
    let profile = plan.profile;
    let deep_optimize = plan.deep_optimize;
    let target_count = plan.targets.len();
    let consolidation_count = plan.consolidations.len();
    app.asset_optimization_job = Some(AssetOptimizationJob::new(app, plan));
    app.save_log_open = true;
    app.save_log_follow_tail = true;
    app.save_log_scroll = f32::MAX;
    app.status_message = format!(
        "{} ({}): background worker started for {} TXD update(s) and {} consolidation group(s)",
        if deep_optimize {
            "Asset optimization"
        } else {
            "TXD cleanup"
        },
        txd_profile_label(profile),
        target_count,
        consolidation_count
    );
    append_activity_entry(
        app,
        if deep_optimize {
            "── Asset Optimization ──"
        } else {
            "── TXD Cleanup ──"
        },
    );
    append_activity_entry(app, app.status_message.clone());
    app.activity_last_status = app.status_message.clone();
}

pub(crate) fn update_asset_optimization_job(app: &mut AppState) {
    let Some(mut job) = app.asset_optimization_job.take() else {
        return;
    };
    if !job.step(app) {
        app.asset_optimization_job = Some(job);
    }
}

pub(crate) fn show_asset_optimization_profile_choice(app: &mut AppState) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_picker_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.corona_generation_job.is_some()
        || app.day_night_merge_job.is_some()
        || app.light_lod_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
    {
        app.status_message =
            "Asset optimization cannot start while another asset writer is running.".to_string();
        return;
    }
    if !app.asset_optimization_scope.any() {
        app.status_message =
            "Select at least one Optimize Loaded Assets category first.".to_string();
        return;
    }
    if request_save_before_cleanup(
        app,
        ConfirmAction::ChooseAssetOptimizationProfile,
        "asset optimization",
    ) {
        return;
    }
    if !app.asset_optimization_scope.textures {
        request_loaded_asset_optimization(app, TxdOptimizationProfile::lossless());
        return;
    }
    let selected = [
        app.asset_optimization_scope.textures.then_some("textures"),
        app.asset_optimization_scope.dffs.then_some("DFF geometry"),
        app.asset_optimization_scope.cols.then_some("COL geometry"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::StartAssetOptimization(TxdOptimizationProfile::lossless()),
        title: "Choose Asset Optimization Profile".to_string(),
        body: format!(
            "Selected categories: {selected}. Lossless preserves existing valid compressed textures while cleaning invalid or wasteful data. Balanced can reduce file size further, but changes texture pixels."
        ),
        detail: "Balanced is lossy: it limits textures to 1024px, encodes opaque textures as DXT1 and alpha textures as DXT5, and generates full mip chains. Mipmaps improve runtime filtering and cache behavior, but may increase some small textures. Both profiles run in the background and stage changes for Save.".to_string(),
        primary_label: "Lossless".to_string(),
        secondary_label: Some("Balanced".to_string()),
        secondary_action: Some(ConfirmAction::StartAssetOptimization(
            TxdOptimizationProfile::balanced(1024, true),
        )),
    });
}

pub(crate) fn request_loaded_asset_optimization(
    app: &mut AppState,
    profile: TxdOptimizationProfile,
) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_picker_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.corona_generation_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
    {
        app.status_message =
            "Asset optimization cannot start while another asset writer is running.".to_string();
        return;
    }
    if request_save_before_cleanup(
        app,
        ConfirmAction::StartAssetOptimization(profile),
        "asset optimization",
    ) {
        return;
    }
    let profile_label = txd_profile_label(profile);
    let job = TxdCleanupJob::new(app, true, profile);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| job.run_to_completion()).map_err(|panic| {
            panic
                .downcast_ref::<&str>()
                .map(|message| (*message).to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown optimization scan panic".to_string())
        });
        let _ = tx.send(result);
    });
    app.asset_optimization_scan_rx = Some(rx);
    app.status_message =
        format!("Asset optimization ({profile_label}) scan running in background...");
}

pub(crate) fn update_asset_optimization_scan(app: &mut AppState) {
    let Some(rx) = app.asset_optimization_scan_rx.take() else {
        return;
    };
    match rx.try_recv() {
        Ok(Ok(plan)) => {
            let operation = if plan.deep_optimize {
                format!("Asset optimization ({})", txd_profile_label(plan.profile))
            } else {
                "TXD cleanup".to_string()
            };
            app.status_message = format!(
                "{operation} scan finished; texture policy {}.",
                signed_texture_savings(plan.profile_bytes_saved)
            );
            show_txd_cleanup_confirmation(app, plan);
        }
        Ok(Err(err)) => {
            app.status_message = format!("Asset scan failed: {err}");
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.asset_optimization_scan_rx = Some(rx);
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "Asset scan worker disconnected.".to_string();
        }
    }
}

pub(crate) fn show_txd_cleanup_confirmation(app: &mut AppState, plan: TxdCleanupPlan) {
    if !plan.deep_optimize
        && plan.purge_count == 0
        && plan.format_fix_count == 0
        && plan.texture_rename_count == 0
        && plan.consolidations.is_empty()
    {
        app.status_message = if plan.errors.is_empty() && plan.warnings.is_empty() {
            format!(
                "TXD cleanup found no unused textures, overlong names, or format/size fixes; skipped {} external or missing TXD(s).",
                plan.skipped
            )
        } else {
            let warnings = if plan.warnings.is_empty() {
                String::new()
            } else {
                format!(
                    "; {} warning(s) not fixed: {}",
                    plan.warnings.len(),
                    plan.warnings
                        .iter()
                        .take(5)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" | ")
                )
            };
            format!(
                "TXD cleanup found no fixable textures, skipped {}, and hit {} error(s): {}{}",
                plan.skipped,
                plan.errors.len(),
                plan.errors.join(" | "),
                warnings
            )
        };
        return;
    }
    let txd_count = plan
        .targets
        .iter()
        .filter(|target| {
            target.purge_count > 0
                || target.format_fix_count > 0
                || !target.texture_renames.is_empty()
        })
        .count();
    let mut body = format!(
        "{} will use the {} texture profile, purge {} unused texture(s), rename {} texture name(s) longer than {} characters, optimize {} texture(s) across {} TXD(s), and consolidate {} compatible TXD group(s). Texture policy {}; unused-texture purge saves about {}.",
        if plan.deep_optimize {
            "Asset optimization"
        } else {
            "TXD Cleanup"
        },
        txd_profile_label(plan.profile),
        plan.purge_count,
        plan.texture_rename_count,
        GTA_SA_TEXTURE_NAME_MAX,
        plan.format_fix_count,
        txd_count,
        plan.consolidations.len(),
        signed_texture_savings(plan.profile_bytes_saved),
        format_bytes(plan.purge_bytes)
    );
    if plan.skipped > 0 || !plan.errors.is_empty() || !plan.warnings.is_empty() {
        body.push_str(&format!(
            " Skipped {}; scan errors {}; warnings not fixed {}.",
            plan.skipped,
            plan.errors.len(),
            plan.warnings.len()
        ));
    }
    let mut fixed = plan
        .targets
        .iter()
        .filter(|target| target.purge_count > 0)
        .map(|target| format!("{}: purge {}", target.txd_name, target.purge_count))
        .collect::<Vec<_>>();
    fixed.extend(plan.targets.iter().flat_map(|target| {
        target.profile_reports.iter().map(|report| {
            format!(
                "{} / {}: {}x{} {} -> {}x{} {}, {}",
                target.txd_name,
                report.texture_name,
                report.old_dimensions.0,
                report.old_dimensions.1,
                report.old_format,
                report.new_dimensions.0,
                report.new_dimensions.1,
                report.new_format,
                signed_texture_savings(report.bytes_saved)
            )
        })
    }));
    fixed.extend(plan.format_fixes.iter().take(6).cloned());
    fixed.extend(plan.targets.iter().flat_map(|target| {
        target
            .texture_renames
            .iter()
            .map(|(old, new)| format!("{}: {old} -> {new}", target.txd_name))
    }));
    fixed.extend(
        plan.consolidations
            .iter()
            .map(|group| format!("{} <= {}", group.retained, group.donors.join(", "))),
    );
    fixed.truncate(6);
    let warnings = plan.warnings.iter().take(4).cloned().collect::<Vec<_>>();
    let mut detail = if plan.deep_optimize {
        if plan.profile == TxdOptimizationProfile::lossless() {
            String::from(
                "Lossless preserves existing valid DXT payloads. Confirm to stage TXD consolidation plus conservative validation and repair of every referenced DFF and COL. Donor TXDs are deleted on Save only after references are redirected and the retained assets validate.",
            )
        } else {
            String::from(
                "Balanced is lossy: textures above 1024px are downscaled, texture pixels may be recompressed, and full mip chains are generated. Mipmaps can increase some small textures. Confirm to stage these TXD changes plus conservative DFF/COL repair.",
            )
        }
    } else {
        String::from(
            "Confirm to stage the cleaned TXDs. Use Save to promote the staged TXD changes.",
        )
    };
    if !fixed.is_empty() {
        detail.push_str(&format!(" Planned fixes: {}.", fixed.join(" | ")));
    }
    if !warnings.is_empty() {
        detail.push_str(&format!(" Not fixed: {}.", warnings.join(" | ")));
    }
    let deep_optimize = plan.deep_optimize;
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::TxdCleanup(plan),
        title: if deep_optimize {
            "Confirm Asset Optimization".to_string()
        } else {
            "Confirm TXD Cleanup".to_string()
        },
        body,
        detail,
        primary_label: if deep_optimize {
            "Optimize".to_string()
        } else {
            "Purge".to_string()
        },
        secondary_label: None,
        secondary_action: None,
    });
}

pub(crate) fn update_txd_cleanup_job(app: &mut AppState) {
    let Some(mut job) = app.txd_cleanup_job.take() else {
        return;
    };
    let deep_optimize = job.deep_optimize;
    match job.step() {
        Some(plan) => {
            let elapsed = job.started_at.elapsed().as_secs_f32();
            app.status_message = format!(
                "{} scan finished in {elapsed:.1}s.",
                if deep_optimize {
                    "Asset optimization"
                } else {
                    "TXD cleanup"
                }
            );
            show_txd_cleanup_confirmation(app, plan);
        }
        None => {
            app.status_message = job.status.clone();
            app.txd_cleanup_job = Some(job);
        }
    }
}

pub(super) fn loaded_mesh_is_required(mesh_key: &str, referenced_dffs: &BTreeSet<String>) -> bool {
    let dff_key = mesh_key.split('|').next().unwrap_or(mesh_key);
    referenced_dffs.contains(dff_key) || is_simulation_mesh_key(mesh_key)
}

pub(crate) fn save_scene_as(app: &mut AppState, target: PathBuf) {
    let target = if target.is_absolute() {
        target
    } else {
        app.root
            .parent()
            .unwrap_or_else(|| Path::new(BROWSE_ROOT))
            .join(target)
    };
    let mode = if target == app.root {
        ManualSaveMode::Resource
    } else {
        ManualSaveMode::SaveAs(target)
    };
    let _ = start_manual_save(app, mode);
}

#[allow(dead_code)]
pub(super) fn save_scene_as_sync_legacy(app: &mut AppState, target: PathBuf) {
    if let Some(job) = active_conflicting_save_job(app) {
        app.status_message = format!("Wait for the background {job} to finish before Save As.");
        return;
    }
    if app.instance_lod_removal_job.is_some() {
        app.status_message =
            "Wait for background instance LOD removal to finish before Save As.".to_string();
        return;
    }
    if app.lod_generation_job.is_some() {
        app.status_message =
            "Wait for background LOD generation to finish before Save As.".to_string();
        return;
    }
    if app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some() {
        app.status_message =
            "Wait for background collision generation to finish before Save As.".to_string();
        return;
    }
    if app.corona_generation_job.is_some() {
        app.status_message =
            "Wait for background 2DFX corona generation to finish before Save As.".to_string();
        return;
    }
    if app.day_night_merge_job.is_some() {
        app.status_message =
            "Wait for the day/night variant merge to finish before Save As.".to_string();
        return;
    }
    if app.light_lod_job.is_some() {
        app.status_message = "Wait for Light LOD to finish before Save As.".to_string();
        return;
    }
    if app.fracture_generation_job.is_some() {
        app.status_message =
            "Wait for background fracture generation to finish before Save As.".to_string();
        return;
    }
    if app.dff_geometry_job.is_some() {
        app.status_message =
            "Wait for the background DFF geometry operation to finish before Save As.".to_string();
        return;
    }
    apply_pending_inspector_edit_for_save(app);
    let mut errors = Vec::new();
    if let Err(err) = apply_pending_editing_dff_for_save(app) {
        errors.push(err);
    }
    let target = if target.is_absolute() {
        target
    } else {
        app.root
            .parent()
            .unwrap_or_else(|| Path::new(BROWSE_ROOT))
            .join(target)
    };
    if target == app.root {
        save_scene(app);
        return;
    }
    let old_root = app.root.clone();
    if let Err(mut err) = copy_resource_shell(&app.root, &target) {
        errors.append(&mut err);
    }
    if let Err(mut err) = write_scene_files(app, &target) {
        errors.append(&mut err);
    }
    match live_scene_section_updates(
        &app.lights,
        &app.material_emitters,
        &app.material_classes,
        &app.safe_collisions,
        &app.shadow_casting,
    )
    .and_then(|updates| update_eagle_scene_sections(&target, &updates))
    {
        Ok(()) => {}
        Err(err) => errors.push(err),
    }
    if let Err(err) = save_water_dat(&water_dat_path(&target), &app.water_planes) {
        errors.push(err);
    }
    if let Err(err) = save_cull_system(&target, &app.cull_zones, true) {
        errors.push(err);
    }
    let mut saved_race_tracks = false;
    match save_race_tracks_for_root(app, &target) {
        Ok(saved) => saved_race_tracks = saved,
        Err(err) => errors.push(err),
    }
    if let Err(err) = update_save_as_meta(app, &target) {
        errors.push(err);
    }
    let wip_root = wip_root_path(&app.root);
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
    let mut merged_replacement_assets = 0usize;
    if errors.is_empty() {
        match promote_wip_replacement_assets_to_root(app, &target) {
            Ok(count) => merged_replacement_assets = count,
            Err(err) => errors.push(err),
        }
    }
    let mut col_writes = 0usize;
    match apply_pending_col_writes(app, &target) {
        Ok(written) => col_writes = written,
        Err(mut err) => errors.append(&mut err),
    }
    let mut deleted_assets = 0usize;
    if errors.is_empty() {
        match apply_pending_asset_deletes(app, &target) {
            Ok(count) => deleted_assets = count,
            Err(err) => errors.push(err),
        }
    }
    if errors.is_empty() {
        app.root = target.clone();
        app.pending_col_writes.clear();
        app.pending_replacement_assets.clear();
        app.pending_txd_writes.clear();
        app.pending_asset_deletes.clear();
        app.pending_vertex_light_meshes.clear();
        clear_saved_editing_replacements(app);
        app.loaded_autosave = false;
        app.loaded_wip = false;
        app.material_classes_dirty = false;
        app.safe_collisions_dirty = false;
        let _ = fs::remove_dir_all(wip_root_path(&old_root));
        let _ = fs::remove_dir_all(wip_root_path(&app.root));
        mark_saved_snapshot(app);
        let replacement_msg = if flushed_vertex_light_assets > 0 || merged_replacement_assets > 0 {
            format!(
                "{flushed_vertex_light_assets} vertex-light DFF(s) written, {merged_replacement_assets} staged asset(s) merged into resource files, "
            )
        } else {
            String::new()
        };
        app.status_message = format!(
            "Saved resource as {} with lights{}. Existing IMG files copied; {replacement_msg}{col_writes} COL byte edit(s) and {deleted_assets} staged asset delete(s) applied.",
            ellipsize(target.to_string_lossy().as_ref(), 52),
            if saved_race_tracks {
                " and race tracks"
            } else {
                ""
            }
        );
        set_save_log(
            app,
            "Save As completed",
            vec![app.status_message.clone()],
            false,
        );
    } else {
        app.status_message = format!(
            "Save As finished with {} error(s). Click status bar to view log.",
            errors.len()
        );
        set_save_log(app, "Save As failed", errors, true);
    }
}

pub(crate) fn default_save_as_path(app: &AppState) -> PathBuf {
    let parent = app.root.parent().unwrap_or_else(|| Path::new(BROWSE_ROOT));
    let name = app
        .root
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("eagle_resource");
    parent.join(format!("{name}_edited"))
}

pub(crate) fn open_save_as_dialog(app: &mut AppState) {
    if block_default_map_save(app) {
        return;
    }
    drain_text_input();
    let path = default_save_as_path(app).to_string_lossy().to_string();
    app.save_as_dialog = Some(SaveAsDialog {
        cursor: path.len(),
        selection_anchor: None,
        path,
    });
}

pub(crate) fn open_load_dialog(app: &mut AppState) {
    drain_text_input();
    let path = if app.root.as_os_str().is_empty() {
        BROWSE_ROOT.to_string()
    } else {
        app.root.to_string_lossy().to_string()
    };
    app.load_dialog = Some(LoadDialog {
        cursor: path.len(),
        selection_anchor: None,
        path,
    });
}

pub(crate) fn open_preferences_dialog(app: &mut AppState) {
    drain_text_input();
    let gta_sa_dir = app.gta_sa_dir.to_string_lossy().to_string();
    let blender_install_dir = load_blender_install_dir_preference()
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    let plugins = discover_material_plugins();
    let selected_plugin = (!plugins.is_empty()).then_some(0);
    app.preferences_dialog = Some(PreferencesDialog {
        tab: PreferencesTab::General,
        plugins,
        selected_plugin,
        plugin_scroll: 0.0,
        plugin_details_scroll: 0.0,
        error: None,
        cursor: gta_sa_dir.len(),
        selection_anchor: None,
        gta_sa_dir,
        blender_install_dir,
        blender_install_candidates: Vec::new(),
        blender_candidate_scroll: 0,
        blender_search_message: None,
        active_path_field: PreferencesPathField::GtaSa,
        gizmo_scale: clamp_gizmo_scale(app.gizmo_scale),
        camera_speed: clamp_camera_speed(app.camera_speed),
        vehicle_camera_speed: clamp_detail_camera_speed(app.vehicle_camera_speed),
        editing_camera_speed: clamp_editing_camera_speed(app.editing_camera_speed),
        camera_rotation_speed: clamp_camera_rotation_speed(app.camera_rotation_speed),
        // MSAA only takes effect at window creation, so the live value is the
        // saved preference rather than anything on AppState.
        msaa_samples: load_msaa_samples_preference(),
        msaa_samples_saved: load_msaa_samples_preference(),
        draw_distance_percent: app.options.draw_distance_percent,
        viewport_scroll: 0.0,
    });
}
