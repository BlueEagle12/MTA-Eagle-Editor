use super::*;

pub(super) fn collision_mesh_from_dff_snapshot(
    name: &str,
    parts: Vec<Vec<Vertex>>,
) -> CollisionMesh {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for part in parts {
        for triangle in part.chunks_exact(3) {
            let first = vertices.len();
            vertices.extend([triangle[0].pos, triangle[1].pos, triangle[2].pos]);
            if let Ok(face) = generated_shadow_face(first, first + 1, first + 2) {
                faces.push(face);
            }
        }
    }
    let bounds = bounds_from_vertices(&vertices);
    CollisionMesh {
        name: name.to_string(),
        spheres: Vec::new(),
        boxes: Vec::new(),
        vertices,
        faces,
        bounds,
        shadow_vertices: Vec::new(),
        shadow_faces: Vec::new(),
    }
}

pub(crate) fn request_editing_shadow_mesh_generation(app: &mut AppState) {
    if collision_generation_writer_active(app) {
        app.status_message =
            "Shadow generation cannot start while another asset writer is running.".to_string();
        return;
    }
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return;
    };
    let target_name = col.name.clone();
    let (source, source_label) = if let Some(overlay) = col.dff_overlay.as_ref() {
        let overlay_name = col
            .dff_overlay_name
            .as_deref()
            .unwrap_or(&target_name)
            .to_string();
        let parts = overlay
            .parts
            .iter()
            .map(|part| {
                let mut included = Vec::with_capacity(part.cpu_vertices.len());
                for (triangle_index, triangle) in part.cpu_vertices.chunks_exact(3).enumerate() {
                    let face = part
                        .face_indices
                        .get(triangle_index)
                        .copied()
                        .unwrap_or(triangle_index);
                    if dff_face_casts_shadow_from_parts(
                        &app.shadow_casting,
                        &overlay_name,
                        face,
                        part.material_index,
                        &part.texture_name,
                    ) {
                        included.extend_from_slice(triangle);
                    }
                }
                included
            })
            .filter(|part| !part.is_empty())
            .collect();
        (
            ShadowMeshSourceSnapshot::Dff {
                name: target_name.clone(),
                // Snapshot only thread-safe CPU data. Index reconstruction,
                // welding and skin closure all happen on the worker.
                parts,
            },
            col.dff_overlay_name
                .as_deref()
                .map(|name| format!("DFF overlay {name}"))
                .unwrap_or_else(|| "DFF overlay".to_string()),
        )
    } else {
        (
            ShadowMeshSourceSnapshot::Collision(normalized_editing_col_mesh(col)),
            "regular collision mesh".to_string(),
        )
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            let source = match source {
                ShadowMeshSourceSnapshot::Collision(mesh) => mesh,
                ShadowMeshSourceSnapshot::Dff { name, parts } => {
                    collision_mesh_from_dff_snapshot(&name, parts)
                }
            };
            generate_closed_shadow_skin(source)
        })
        .unwrap_or_else(|_| Err("Shadow mesh generation worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.shadow_mesh_generation_job = Some(ShadowMeshGenerationJob {
        rx,
        target_name,
        source_label: source_label.clone(),
        started_at: Instant::now(),
    });
    app.status_message = format!("Generating closed shadow skin from {source_label}...");
}

pub(crate) fn update_shadow_mesh_generation_job(app: &mut AppState) {
    let Some(job) = app.shadow_mesh_generation_job.take() else {
        return;
    };
    let result = match job.rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => {
            app.shadow_mesh_generation_job = Some(job);
            return;
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "Shadow mesh generation worker disconnected".to_string();
            return;
        }
    };
    let elapsed = job.started_at.elapsed().as_secs_f32();
    let generated = match result {
        Ok(generated) => generated,
        Err(err) => {
            app.status_message = format!("Could not generate shadow mesh: {err}");
            return;
        }
    };
    let editing_target = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Col(col)) if col.name.eq_ignore_ascii_case(&job.target_name)
    );
    if !editing_target {
        app.status_message = format!(
            "Generated shadow mesh for {}, but that COL is no longer open",
            job.target_name
        );
        return;
    }
    let before = editing_history_snapshot(app);
    let welded_vertices = generated.welded_vertices;
    let closed_borders = generated.closed_borders;
    let closed_components = generated.closed_components;
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col.editing_shadow {
        col.mesh.vertices = generated.vertices;
        col.mesh.faces = generated.faces;
        col.mesh.bounds = bounds_from_vertices(&col.mesh.vertices);
    } else {
        col.mesh.shadow_vertices = generated.vertices;
        col.mesh.shadow_faces = generated.faces;
        swap_editing_col_mesh_layer(col);
    }
    col.dirty = true;
    col.selected_face = 0;
    col_clear_selection(col);
    let vertex_count = col.mesh.vertices.len();
    let face_count = col.mesh.faces.len();
    commit_editing_history(app, "Generate Shadow Mesh", before);
    app.status_message = format!(
        "Generated shadow skin from {} in {:.2}s: {} vertices, {} faces; welded {}, closed {} border edges, oriented {} closed shells",
        job.source_label,
        elapsed,
        vertex_count,
        face_count,
        welded_vertices,
        closed_borders,
        closed_components
    );
}

pub(super) fn collision_generation_source_materials(
    classes: &TextureMaterialClasses,
    txd_textures: &TxdTextureIndex,
    txd_name: Option<&str>,
    raw: &RawMesh,
    fallback: u8,
) -> (Vec<Option<u8>>, BTreeSet<u16>) {
    let mut source_materials = Vec::with_capacity(raw.material_textures.len());
    let mut excluded = BTreeSet::new();
    for (index, texture) in raw.material_textures.iter().enumerate() {
        let fingerprint = texture_content_fingerprint(txd_textures, texture, txd_name);
        let resolved = classes.resolve_with_content(txd_name, texture, fingerprint, fallback);
        source_materials.push(Some(resolved.material));
        if resolved.no_collision
            && let Ok(index) = u16::try_from(index)
        {
            excluded.insert(index);
        }
    }
    (source_materials, excluded)
}

pub(super) fn empty_collision_mesh(name: &str, bounds: Bounds) -> CollisionMesh {
    CollisionMesh {
        name: name.to_string(),
        spheres: Vec::new(),
        boxes: Vec::new(),
        vertices: Vec::new(),
        faces: Vec::new(),
        bounds,
        shadow_vertices: Vec::new(),
        shadow_faces: Vec::new(),
    }
}

pub(super) fn serialize_generated_collision(
    source: &CollisionGenerationSource,
    mesh: CollisionMesh,
    template_bytes: &[u8],
) -> Result<GeneratedCollisionAsset, String> {
    let template = col_regeneration_template(template_bytes, &source.col_name);
    let header_bounds = mesh.bounds;
    let mut bytes = write_col_mesh_from_template_with_bounds(&template, &mesh, Some(header_bounds))
        .map_err(|err| {
            format!(
                "{}: could not serialize regenerated COL: {err}",
                source.col_name
            )
        })?;
    set_col_model_names_from_entry(&mut bytes, &source.col_name);
    let issues = validate_col_for_game_load(&source.col_name, &bytes);
    if col_validation_has_errors(&issues) {
        return Err(format!(
            "{}: regenerated COL failed game-load validation",
            source.col_name
        ));
    }
    Ok(GeneratedCollisionAsset {
        col_name: source.col_name.clone(),
        mesh,
        bytes,
        definition_ids_to_assign: source.definition_ids_to_assign.clone(),
    })
}

pub(super) fn index_collision_generation_entries(
    context: &CollisionGenerationContext,
) -> CollisionGenerationEntryIndex {
    let wanted_dffs = context
        .sources
        .iter()
        .filter(|source| source.raw_override.is_none())
        .map(|source| asset_key(&source.dff_name, ".dff"))
        .filter(|key| !context.byte_overrides.contains_key(key))
        .collect::<HashSet<_>>();
    let wanted_cols = context
        .sources
        .iter()
        .map(|source| asset_key(&source.col_name, ".col"))
        .filter(|key| !context.byte_overrides.contains_key(key))
        .collect::<HashSet<_>>();

    // Match find_dff_entry/find_col_entry precedence, but parse every archive
    // directory only once for the entire generation run. The old per-source
    // lookup made a global regeneration scan all IMG directories tens of
    // thousands of times.
    let mut paths = vec![
        wip_root_path(&context.root)
            .join("imgs")
            .join(REPLACEMENT_IMG),
        context.root.join("imgs").join(REPLACEMENT_IMG),
    ];
    paths.extend(collect_resource_img_files(&context.root));
    paths.extend(gta_sa_img_files(&load_gta_sa_dir_preference()));
    let mut seen_paths = HashSet::new();
    paths.retain(|path| seen_paths.insert(path.clone()));

    let mut dffs = HashMap::with_capacity(wanted_dffs.len());
    let mut cols = HashMap::with_capacity(wanted_cols.len());
    for path in paths {
        for entry in parse_img(&path) {
            let lower_name = lower(&entry.name);
            if lower_name.ends_with(".dff") {
                let key = asset_key(&entry.name, ".dff");
                if wanted_dffs.contains(&key) {
                    dffs.entry(key).or_insert(entry);
                }
            } else if lower_name.ends_with(".col") {
                let key = asset_key(&entry.name, ".col");
                if wanted_cols.contains(&key) {
                    cols.entry(key).or_insert(entry);
                }
            }
        }
        if dffs.len() == wanted_dffs.len() && cols.len() == wanted_cols.len() {
            break;
        }
    }
    CollisionGenerationEntryIndex { dffs, cols }
}

pub(super) fn collision_generation_worker_count(total: usize) -> usize {
    let available = thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1);
    available
        .saturating_sub(1)
        .max(1)
        .min(COLLISION_GENERATION_MAX_WORKERS)
        .min(total.max(1))
}

pub(super) fn read_collision_generation_entry(
    entry: &ImgEntry,
    files: &mut HashMap<PathBuf, fs::File>,
) -> Vec<u8> {
    if !files.contains_key(&entry.img_path) {
        let Ok(file) = fs::File::open(&entry.img_path) else {
            return Vec::new();
        };
        files.insert(entry.img_path.clone(), file);
    }
    files
        .get_mut(&entry.img_path)
        .map(|file| read_img_entry_from(file, entry))
        .unwrap_or_default()
}

pub(super) fn generate_collision_source(
    context: &CollisionGenerationContext,
    entries: &CollisionGenerationEntryIndex,
    source: &CollisionGenerationSource,
    files: &mut HashMap<PathBuf, fs::File>,
) -> CollisionGenerationSourceResult {
    let mut errors = Vec::new();
    let raw = match source.raw_override.as_ref() {
        Some(raw) => Some(raw.clone()),
        None => {
            let key = asset_key(&source.dff_name, ".dff");
            let bytes = context
                .byte_overrides
                .get(&key)
                .map(|(_, bytes)| bytes.clone())
                .or_else(|| {
                    entries
                        .dffs
                        .get(&key)
                        .map(|entry| read_collision_generation_entry(entry, files))
                });
            if bytes.is_none() {
                errors.push(format!("{}: DFF source was not found", source.dff_name));
            }
            bytes.map(|bytes| parse_dff_mesh(&bytes))
        }
    };
    let mut discarded_backed_flat_components = 0;
    let mesh = match raw {
        Some(raw) if !raw.vertices.is_empty() && !raw.triangles.is_empty() => {
            let (source_materials, excluded_source_materials) =
                collision_generation_source_materials(
                    &context.material_classes,
                    &context.txd_textures,
                    source.txd_name.as_deref(),
                    &raw,
                    context.fallback_material,
                );
            let settings = CollisionGenerationSettings::for_preset(
                context.preset,
                context.fallback_material,
                source_materials,
            )
            .with_excluded_source_materials(excluded_source_materials)
            .with_empty_collision(source.lod_only);
            match generate_collision(&raw, &source.col_name, &settings) {
                Ok(result) => {
                    discarded_backed_flat_components =
                        result.stats.discarded_backed_flat_components;
                    result.mesh
                }
                Err(err) => {
                    errors.push(format!(
                        "{}: {err}; old referenced collision was cleared",
                        source.dff_name
                    ));
                    empty_collision_mesh(&source.col_name, bounds_from_vertices(&raw.vertices))
                }
            }
        }
        Some(raw) => {
            errors.push(format!(
                "{}: DFF has no usable geometry; old referenced collision was cleared",
                source.dff_name
            ));
            empty_collision_mesh(&source.col_name, bounds_from_vertices(&raw.vertices))
        }
        None => empty_collision_mesh(
            &source.col_name,
            Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
        ),
    };
    let col_key = asset_key(&source.col_name, ".col");
    let template_bytes = context
        .byte_overrides
        .get(&col_key)
        .map(|(_, bytes)| bytes.clone())
        .or_else(|| {
            entries
                .cols
                .get(&col_key)
                .map(|entry| read_collision_generation_entry(entry, files))
        })
        .unwrap_or_default();
    let was_empty = mesh.faces.is_empty() && mesh.boxes.is_empty() && mesh.spheres.is_empty();
    let dff_bounds = mesh.bounds;
    let generated = match serialize_generated_collision(source, mesh, &template_bytes) {
        Ok(asset) => Some(asset),
        Err(err) => {
            errors.push(err);
            if was_empty {
                None
            } else {
                match serialize_generated_collision(
                    source,
                    empty_collision_mesh(&source.col_name, dff_bounds),
                    &template_bytes,
                ) {
                    Ok(asset) => {
                        errors.push(format!(
                            "{}: old referenced collision was cleared after regeneration failed",
                            source.col_name
                        ));
                        Some(asset)
                    }
                    Err(empty_err) => {
                        errors.push(empty_err);
                        None
                    }
                }
            }
        }
    };
    CollisionGenerationSourceResult {
        generated,
        discarded_backed_flat_components,
        errors,
    }
}

pub(super) fn run_collision_generation(
    context: CollisionGenerationContext,
    progress: &mpsc::Sender<String>,
) -> CollisionGenerationBatchResult {
    let mut target_keys = context
        .sources
        .iter()
        .map(|source| asset_key(&source.col_name, ".col"))
        .collect::<Vec<_>>();
    target_keys.sort();
    target_keys.dedup();
    let total = context.sources.len();
    let _ = progress.send(format!(
        "Collision generation: indexing source archives for {total} target(s)..."
    ));
    let entries = index_collision_generation_entries(&context);
    let workers = collision_generation_worker_count(total);
    let _ = progress.send(format!(
        "Collision generation: processing {total} target(s) with {workers} worker(s)"
    ));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let completed = std::sync::atomic::AtomicUsize::new(0);
    let (result_tx, result_rx) = mpsc::channel();
    thread::scope(|scope| {
        for _ in 0..workers {
            let result_tx = result_tx.clone();
            let next = &next;
            let completed = &completed;
            let context = &context;
            let entries = &entries;
            scope.spawn(move || {
                let mut files = HashMap::new();
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(source) = context.sources.get(index) else {
                        break;
                    };
                    let result = generate_collision_source(context, entries, source, &mut files);
                    let done = completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if done == total || done % COLLISION_GENERATION_PROGRESS_BATCH_SIZE == 0 {
                        let _ = progress.send(format!(
                            "Collision generation: completed {done}/{total} ({} workers; latest {})",
                            workers, source.dff_name
                        ));
                    }
                    if result_tx.send((index, result)).is_err() {
                        break;
                    }
                }
            });
        }
    });
    drop(result_tx);
    let mut source_results = result_rx.into_iter().collect::<BTreeMap<_, _>>();
    let mut generated = Vec::new();
    let mut discarded_backed_flat_components = 0usize;
    let mut errors = Vec::new();
    for (_, result) in source_results.iter_mut() {
        discarded_backed_flat_components += result.discarded_backed_flat_components;
        if let Some(asset) = result.generated.take() {
            generated.push(asset);
        }
        errors.append(&mut result.errors);
    }
    generated.sort_by(|a, b| lower(&a.col_name).cmp(&lower(&b.col_name)));
    let generated_keys = generated
        .iter()
        .map(|asset| asset_key(&asset.col_name, ".col"))
        .collect::<HashSet<_>>();
    let delete_keys = target_keys
        .into_iter()
        .filter(|key| !generated_keys.contains(key))
        .collect();
    CollisionGenerationBatchResult {
        generated,
        delete_keys,
        discarded_backed_flat_components,
        errors,
    }
}

impl CollisionGenerationJob {
    pub(super) fn new(
        context: CollisionGenerationContext,
        scope: CollisionGenerationScope,
        safe_skipped: usize,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        thread::spawn(move || {
            let result =
                std::panic::catch_unwind(|| run_collision_generation(context, &progress_tx))
                    .unwrap_or_else(|panic| {
                        let detail = panic
                            .downcast_ref::<&str>()
                            .map(|value| (*value).to_string())
                            .or_else(|| panic.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "unknown collision generation panic".to_string());
                        CollisionGenerationBatchResult {
                            generated: Vec::new(),
                            delete_keys: Vec::new(),
                            discarded_backed_flat_components: 0,
                            errors: vec![format!("Collision generation worker crashed: {detail}")],
                        }
                    });
            let _ = tx.send(result);
        });
        Self {
            rx,
            progress_rx,
            result: None,
            apply_index: 0,
            generated_total: 0,
            delete_total: 0,
            updated_definition_total: 0,
            scope,
            safe_skipped,
            global_reset_done: false,
            started_at: Instant::now(),
        }
    }

    pub(super) fn step(&mut self, app: &mut AppState) -> bool {
        if let Some(message) = self.progress_rx.try_iter().last() {
            app.status_message = message;
        }
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(result) => {
                    self.generated_total = result.generated.len();
                    self.delete_total = result.delete_keys.len();
                    self.result = Some(result);
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.status_message = "Collision generation worker disconnected".to_string();
                    return true;
                }
            }
        }
        if self.scope == CollisionGenerationScope::Global && !self.global_reset_done {
            // These byte-offset edits point into the old COL payloads and are
            // invalid after full regeneration.
            app.pending_col_writes.clear();
            app.selected_col_face = None;
            app.selected_col_vertex = 0;
            app.hovered_col_face = None;
            app.hovered_col_vertex = None;
            self.global_reset_done = true;
        }
        let refresh_started = Instant::now();
        let mut refreshed_this_frame = 0usize;
        loop {
            let asset = self
                .result
                .as_mut()
                .and_then(|result| result.generated.pop());
            if let Some(asset) = asset {
                let col_key = asset_key(&asset.col_name, ".col");
                self.updated_definition_total += assign_generated_col_to_definitions(
                    app,
                    &asset.definition_ids_to_assign,
                    &asset.col_name,
                );
                if self.scope == CollisionGenerationScope::Global {
                    clear_staged_collision_replacement(app, &col_key);
                }
                let editing_this_col = matches!(
                    app.editing.asset.as_ref(),
                    Some(EditingAsset::Col(col)) if editing_key(&col.name) == col_key
                );
                if self.scope == CollisionGenerationScope::Editing {
                    if editing_this_col {
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            let current = normalized_editing_col_mesh(col);
                            let mut replacement = asset.mesh.clone();
                            replacement.shadow_vertices = current.shadow_vertices;
                            replacement.shadow_faces = current.shadow_faces;
                            col.mesh = replacement;
                            col.editing_shadow = false;
                            col_clear_selection(col);
                            col.selected_face = 0;
                            col.face_scroll = 0.0;
                            col.primitive_scroll = 0.0;
                            col.dirty = true;
                        }
                    } else {
                        if generated_col_stages_in_open_archive(
                            &app.root,
                            &app.editing,
                            &asset.col_name,
                        ) {
                            let fallback_img_path = app.root.join("imgs").join(REPLACEMENT_IMG);
                            app.pending_replacement_assets.remove(&col_key);
                            editing_stage_added_entry(
                                &mut app.editing,
                                fallback_img_path,
                                &asset.col_name,
                                asset.bytes.clone(),
                            );
                        } else {
                            // Keep the generated asset in project-level staging so normal Save
                            // routes it into the existing COL archive. Adding it to the currently
                            // open DFF/TXD archive would make "Save IMG" commit it to the wrong
                            // archive.
                            if app.editing.added_entries.remove(&col_key) {
                                app.editing.modified_entries.remove(&col_key);
                                app.editing.deleted_entries.remove(&col_key);
                                app.editing
                                    .rows
                                    .retain(|row| editing_key(&row.entry.name) != col_key);
                            }
                            app.pending_replacement_assets.insert(
                                col_key.clone(),
                                (asset.col_name.clone(), asset.bytes.clone()),
                            );
                        }
                        if asset.mesh.faces.is_empty()
                            && asset.mesh.boxes.is_empty()
                            && asset.mesh.spheres.is_empty()
                        {
                            invalidate_collision_render_cache(app, &col_key);
                            app.collisions.remove(&col_key);
                        } else {
                            invalidate_collision_render_cache(app, &col_key);
                            app.collisions.insert(col_key.clone(), asset.mesh);
                        }
                    }
                } else {
                    if editing_this_col {
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            col.mesh = asset.mesh.clone();
                            col.bytes = asset.bytes.clone();
                            col.editing_shadow = false;
                            col_clear_selection(col);
                            col.dirty = false;
                        }
                    }
                    if asset.mesh.faces.is_empty()
                        && asset.mesh.boxes.is_empty()
                        && asset.mesh.spheres.is_empty()
                    {
                        invalidate_collision_render_cache(app, &col_key);
                        app.collisions.remove(&col_key);
                    } else {
                        invalidate_collision_render_cache(app, &col_key);
                        app.collisions.insert(col_key.clone(), asset.mesh);
                    }
                    app.pending_replacement_assets
                        .insert(col_key, (asset.col_name, asset.bytes));
                }
            } else if self.scope == CollisionGenerationScope::Global
                && let Some(col_key) = self
                    .result
                    .as_mut()
                    .and_then(|result| result.delete_keys.pop())
            {
                clear_staged_collision_replacement(app, &col_key);
                invalidate_collision_render_cache(app, &col_key);
                app.collisions.remove(&col_key);
                app.pending_asset_deletes.insert(col_key);
            } else {
                break;
            }
            self.apply_index += 1;
            refreshed_this_frame += 1;
            app.loaded_wip = true;
            if self.scope == CollisionGenerationScope::Editing
                || refreshed_this_frame >= LIVE_RESOURCE_REFRESH_BATCH_LIMIT
                || refresh_started.elapsed() >= LIVE_RESOURCE_REFRESH_FRAME_BUDGET
            {
                break;
            }
        }
        if refreshed_this_frame > 0 {
            let refresh_total = self.generated_total + self.delete_total;
            app.status_message = format!("Refreshing COLs: {}/{}", self.apply_index, refresh_total);
            if self.apply_index < refresh_total {
                return false;
            }
        }
        invalidate_validation_cache(app);
        let changed_anything = self.generated_total + self.delete_total > 0;
        if changed_anything {
            clear_history_for_external_change(app);
        }
        let elapsed = self.started_at.elapsed().as_secs_f32();
        let safe_suffix = if self.safe_skipped > 0 {
            format!("; skipped {} Safe target(s)", self.safe_skipped)
        } else {
            String::new()
        };
        let definition_suffix = if self.updated_definition_total > 0 {
            format!("; updated {} definition(s)", self.updated_definition_total)
        } else {
            String::new()
        };
        let result = self
            .result
            .as_ref()
            .expect("collision generation result is set");
        let flat_detail_suffix = if result.discarded_backed_flat_components > 0 {
            format!(
                "; removed {} backed flat detail component(s)",
                result.discarded_backed_flat_components
            )
        } else {
            String::new()
        };
        app.status_message = if result.errors.is_empty() {
            format!(
                "Regenerated {} collision asset(s) in {elapsed:.1}s{flat_detail_suffix}{safe_suffix}{definition_suffix}. Save to apply.{}",
                self.generated_total,
                if changed_anything {
                    " Undo history cleared."
                } else {
                    ""
                }
            )
        } else {
            format!(
                "Regenerated {} collision asset(s) in {elapsed:.1}s with {} issue(s){flat_detail_suffix}{safe_suffix}{definition_suffix}. Click status for details.{}",
                self.generated_total,
                result.errors.len(),
                if changed_anything {
                    " Undo history cleared."
                } else {
                    ""
                }
            )
        };
        if !result.errors.is_empty() {
            let mut log = vec![app.status_message.clone()];
            log.extend(result.errors.clone());
            app.save_log = log;
            app.save_log_open = true;
            app.save_log_follow_tail = true;
            app.save_log_scroll = f32::MAX;
        }
        true
    }
}

pub(super) fn collision_generation_byte_overrides(
    app: &AppState,
) -> BTreeMap<String, (String, Vec<u8>)> {
    let mut overrides = app.pending_replacement_assets.clone();
    for (key, bytes) in &app.editing.modified_entries {
        if app.editing.deleted_entries.contains(key) {
            continue;
        }
        let name = app
            .editing
            .rows
            .iter()
            .find(|row| lower(&row.entry.name) == *key)
            .map(|row| row.entry.name.clone())
            .unwrap_or_else(|| key.clone());
        overrides.insert(key.clone(), (name, bytes.clone()));
    }
    overrides
}

pub(super) fn definition_uses_dff(definition: &Definition, dff_name: &str) -> bool {
    let definition_dff = definition
        .attrs
        .get("dff")
        .or_else(|| definition.attrs.get("model"))
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(&definition.id);
    asset_key(definition_dff, ".dff") == asset_key(dff_name, ".dff")
}

pub(crate) fn ensure_traffic_native_model_for_dff(app: &mut AppState, dff_name: &str) -> String {
    let matching_ids = app
        .definitions
        .values()
        .filter(|definition| definition_uses_dff(definition, dff_name))
        .map(|definition| definition.id.clone())
        .collect::<Vec<_>>();
    let [definition_id] = matching_ids.as_slice() else {
        return if matching_ids.is_empty() {
            "no matching definition was found; set Native Behavior Model to 1352 manually"
                .to_string()
        } else {
            "multiple definitions share this DFF; set one Native Behavior Model to 1352 manually"
                .to_string()
        };
    };
    if app.readonly_definition_ids.contains(definition_id) {
        return format!(
            "definition {definition_id} is read-only; create an override with Native Behavior Model 1352"
        );
    }
    let Some(definition) = app.definitions.get_mut(definition_id) else {
        return "set Native Behavior Model to 1352 manually".to_string();
    };
    if let Some(existing) = definition
        .attrs
        .get("nativeModel")
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return format!("Native Behavior Model {existing} is already assigned");
    }
    definition
        .attrs
        .insert("nativeModel".to_string(), "1352".to_string());
    mark_definition_override_attr(definition, "nativeModel");
    "assigned Native Behavior Model 1352; save and reload the map".to_string()
}

pub(super) fn collision_name_from_dff(dff_name: &str) -> String {
    let trimmed = dff_name.trim();
    let stem = if lower(trimmed).ends_with(".dff") {
        &trimmed[..trimmed.len() - ".dff".len()]
    } else {
        trimmed
    };
    with_ext(stem, ".col")
}

pub(super) fn collision_name_from_reference(col_name: &str) -> String {
    let trimmed = col_name.trim();
    let lowered = lower(trimmed);
    if lowered.ends_with(".dff.col") {
        with_ext(&trimmed[..trimmed.len() - ".dff.col".len()], ".col")
    } else if lowered.ends_with(".dff") {
        collision_name_from_dff(trimmed)
    } else {
        with_ext(trimmed, ".col")
    }
}

pub(super) fn collision_definition_ids_for_dff(app: &AppState, dff_name: &str) -> Vec<String> {
    let mut ids = app
        .definitions
        .values()
        .filter(|definition| definition_uses_dff(definition, dff_name))
        .map(|definition| definition.id.clone())
        .collect::<Vec<_>>();
    ids.sort_by_key(|id| lower(id));
    ids.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    ids
}

pub(super) fn generated_col_matches_definition_dff(
    definition: &Definition,
    col_name: &str,
) -> bool {
    let dff_name = definition
        .attrs
        .get("dff")
        .or_else(|| definition.attrs.get("model"))
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(&definition.id);
    lower(&normalize_legacy_light_mapper_asset_stem(dff_name))
        == lower(&normalize_legacy_light_mapper_asset_stem(col_name))
}

pub(super) fn clear_redundant_definition_col(definition: &mut Definition) -> bool {
    let removed_value = definition.attrs.remove("col").is_some();
    if !is_override_definition(definition) {
        return removed_value;
    }
    let mut explicit_attrs = definition
        .attrs
        .get("__overrideAttrs")
        .map(|attrs| {
            attrs
                .split(',')
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(ToOwned::to_owned)
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();
    let removed_marker = explicit_attrs.remove("col");
    if removed_marker {
        definition.attrs.insert(
            "__overrideAttrs".to_string(),
            explicit_attrs.into_iter().collect::<Vec<_>>().join(","),
        );
    }
    removed_value || removed_marker
}

pub(super) fn assign_generated_col_to_definition(
    definition: &mut Definition,
    col_value: &str,
) -> bool {
    let value_changed = definition.attrs.get("col").map(String::as_str) != Some(col_value);
    let needs_override_marker = is_override_definition(definition)
        && !definition
            .attrs
            .get("__overrideAttrs")
            .is_some_and(|attrs| attrs.split(',').any(|key| key.trim() == "col"));
    if !value_changed && !needs_override_marker {
        return false;
    }
    if value_changed {
        definition
            .attrs
            .insert("col".to_string(), col_value.to_string());
    }
    mark_definition_override_attr(definition, "col");
    true
}

pub(super) fn assign_generated_col_to_definitions(
    app: &mut AppState,
    definition_ids: &[String],
    col_name: &str,
) -> usize {
    let col_value = normalize_legacy_light_mapper_asset_stem(col_name);
    let mut updated = 0usize;
    for id in definition_ids {
        let Some(names_match) = app
            .definitions
            .get(id)
            .map(|definition| generated_col_matches_definition_dff(definition, &col_value))
        else {
            continue;
        };
        if names_match {
            if app.readonly_definition_ids.contains(id) {
                continue;
            }
            let Some(definition) = app.definitions.get_mut(id) else {
                continue;
            };
            updated += usize::from(clear_redundant_definition_col(definition));
            continue;
        }
        if app.readonly_definition_ids.contains(id) {
            let Some(zone) = app
                .definitions
                .get(id)
                .map(|definition| definition.zone.clone())
            else {
                continue;
            };
            make_definition_override_writable(app, id, zone);
        }
        let Some(definition) = app.definitions.get_mut(id) else {
            continue;
        };
        updated += usize::from(assign_generated_col_to_definition(definition, &col_value));
    }
    updated
}

pub(super) fn collision_targets_for_dff(app: &AppState, dff_name: &str) -> BTreeSet<String> {
    collision_definition_ids_for_dff(app, dff_name)
        .into_iter()
        .filter_map(|id| {
            app.definitions.get(&id).map(|definition| {
                definition
                    .attrs
                    .get("col")
                    .map(String::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .map(|value| asset_key(&collision_name_from_reference(value), ".col"))
                    .unwrap_or_else(|| asset_key(&collision_name_from_dff(dff_name), ".col"))
            })
        })
        .collect()
}

pub(super) fn collision_generation_placement_dff_name(
    app: &AppState,
    placement: &Placement,
) -> String {
    app.definitions
        .get(&placement.id)
        .and_then(|definition| {
            definition
                .attrs
                .get("dff")
                .or_else(|| definition.attrs.get("model"))
        })
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| placement.dff.clone())
}

/// A shared DFF remains full collision if any live detail placement uses it.
/// This avoids degrading a detail object when a resource intentionally reuses
/// one visual for both roles.
pub(super) fn collision_generation_dff_is_lod_only_in_scene(
    dff_name: &str,
    placements: &[Placement],
    definitions: &HashMap<String, Definition>,
    lod_ids: &HashSet<String>,
    element_states: &[ElementState],
) -> bool {
    let target = asset_key(dff_name, ".dff");
    let mut matched = false;
    let mut all_lod = true;
    for (index, placement) in placements.iter().enumerate() {
        if element_states.get(index).is_some_and(|state| state.deleted) {
            continue;
        }
        let placement_dff = definitions
            .get(&placement.id)
            .and_then(|definition| {
                definition
                    .attrs
                    .get("dff")
                    .or_else(|| definition.attrs.get("model"))
            })
            .filter(|value| !value.trim().is_empty())
            .map(String::as_str)
            .unwrap_or(&placement.dff);
        if asset_key(placement_dff, ".dff") != target {
            continue;
        }
        matched = true;
        all_lod &= placement_is_lod(placement, lod_ids);
    }
    if matched {
        all_lod
    } else {
        is_lod_name(dff_name, dff_name)
    }
}

pub(super) fn collision_generation_dff_is_lod_only(app: &AppState, dff_name: &str) -> bool {
    collision_generation_dff_is_lod_only_in_scene(
        dff_name,
        &app.placements,
        &app.definitions,
        &app.lod_ids,
        &app.element_states,
    )
}

pub(crate) fn request_editing_collision_generation(
    app: &mut AppState,
    preset: CollisionGenerationPreset,
    fallback_material: u8,
) -> bool {
    if collision_generation_writer_active(app) {
        app.status_message =
            "Collision generation cannot start while another asset writer is running.".to_string();
        return false;
    }
    let source = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => {
            let targets = collision_targets_for_dff(app, &dff.name);
            let definition_ids_to_assign = collision_definition_ids_for_dff(app, &dff.name);
            if targets.len() > 1 {
                app.status_message = format!(
                    "{} maps to multiple COL assets. Open the intended COL and generate from its DFF overlay.",
                    dff.name
                );
                return false;
            }
            CollisionGenerationSource {
                dff_name: dff.name.clone(),
                col_name: targets
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| collision_name_from_dff(&dff.name)),
                txd_name: dff.txd_context.clone(),
                raw_override: Some(dff.raw.clone()),
                lod_only: collision_generation_dff_is_lod_only(app, &dff.name),
                definition_ids_to_assign,
            }
        }
        Some(EditingAsset::Col(col)) => {
            let dff_name = col
                .dff_overlay_name
                .clone()
                .or_else(|| resolve_editing_col_dff_overlay_name(app, &col.name));
            let Some(dff_name) = dff_name else {
                app.status_message = "No matching DFF found. Pick a DFF overlay first.".to_string();
                return false;
            };
            let (txd_name, _) = resolve_editing_dff_txd_context(app, &dff_name);
            let lod_only = collision_generation_dff_is_lod_only(app, &dff_name);
            CollisionGenerationSource {
                dff_name,
                col_name: col.name.clone(),
                txd_name,
                raw_override: None,
                lod_only,
                definition_ids_to_assign: Vec::new(),
            }
        }
        _ => {
            app.status_message = "Open a DFF or COL before generating collision.".to_string();
            return false;
        }
    };
    if app.safe_collisions.is_safe(&source.col_name) {
        app.status_message = format!(
            "{} is marked Safe and was not regenerated",
            asset_key(&source.col_name, ".col")
        );
        return false;
    }
    let context = CollisionGenerationContext {
        root: app.root.clone(),
        sources: vec![source],
        byte_overrides: collision_generation_byte_overrides(app),
        material_classes: app.material_classes.clone(),
        txd_textures: app.txd_textures.clone(),
        preset,
        fallback_material,
    };
    app.collision_generation_job = Some(CollisionGenerationJob::new(
        context,
        CollisionGenerationScope::Editing,
        0,
    ));
    app.status_message = "Collision generation started in background...".to_string();
    true
}

pub(crate) fn request_global_collision_generation(
    app: &mut AppState,
    preset: CollisionGenerationPreset,
    fallback_material: u8,
) -> bool {
    if collision_generation_writer_active(app) {
        app.status_message =
            "Collision generation cannot start while another asset writer is running.".to_string();
        return false;
    }
    // A COL is the actual output unit. Keying by target means a DFF that is
    // intentionally referenced through multiple COL names gets every target,
    // while a shared COL is generated only once.
    let mut sources = BTreeMap::<String, CollisionGenerationSource>::new();
    for (index, placement) in app.placements.iter().enumerate() {
        if !is_live_element(app, index) {
            continue;
        }
        let lod_only = placement_is_app_lod(app, placement);
        let definition = app.definitions.get(&placement.id);
        let dff_name = collision_generation_placement_dff_name(app, placement);
        let dff_key = asset_key(&dff_name, ".dff");
        let col_name = definition
            .and_then(|def| def.attrs.get("col"))
            .filter(|value| !value.trim().is_empty())
            .map(|value| collision_name_from_reference(value))
            .unwrap_or_else(|| collision_name_from_dff(&dff_name));
        let txd_name = definition
            .and_then(definition_txd_name_from_attrs)
            .map(|value| asset_key(value, ".txd"));
        let col_key = asset_key(&col_name, ".col");
        match sources.entry(col_key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(CollisionGenerationSource {
                    dff_name,
                    col_name,
                    txd_name,
                    raw_override: None,
                    lod_only,
                    definition_ids_to_assign: definition
                        .map(|definition| vec![definition.id.clone()])
                        .unwrap_or_default(),
                });
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let existing_dff_key = asset_key(&entry.get().dff_name, ".dff");
                let existing_lod_only = entry.get().lod_only;
                // A shared output referenced through multiple TXDs or DFFs
                // cannot safely use an exact-TXD material override.
                if existing_dff_key != dff_key || entry.get().txd_name != txd_name {
                    entry.get_mut().txd_name = None;
                }
                // If different visuals share one COL target, choose the
                // lexicographically first DFF deterministically rather than
                // generating the same output twice and relying on last-write.
                let prefer_current = existing_lod_only && !lod_only
                    || existing_lod_only == lod_only && dff_key < existing_dff_key;
                if prefer_current {
                    let source = entry.get_mut();
                    source.dff_name = dff_name;
                    source.col_name = col_name;
                    source.raw_override = None;
                }
                // A COL target used by any detail placement must remain full
                // collision even if it is also referenced by an LOD.
                entry.get_mut().lod_only = existing_lod_only && lod_only;
                if let Some(definition) = definition
                    && !entry
                        .get()
                        .definition_ids_to_assign
                        .iter()
                        .any(|id| id.eq_ignore_ascii_case(&definition.id))
                {
                    entry
                        .get_mut()
                        .definition_ids_to_assign
                        .push(definition.id.clone());
                }
            }
        }
    }
    let safe_skipped = remove_safe_collision_sources(&mut sources, &app.safe_collisions);
    if sources.is_empty() {
        app.status_message = if safe_skipped > 0 {
            format!(
                "No collision targets regenerated; all {safe_skipped} referenced target(s) are marked Safe."
            )
        } else {
            "No referenced DFFs are eligible for collision regeneration.".to_string()
        };
        return false;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref()
        && dff.dirty
    {
        let dff_key = asset_key(&dff.name, ".dff");
        for source in sources
            .values_mut()
            .filter(|source| asset_key(&source.dff_name, ".dff") == dff_key)
        {
            source.raw_override = Some(dff.raw.clone());
        }
    }
    let source_count = sources.len();
    let context = CollisionGenerationContext {
        root: app.root.clone(),
        sources: sources.into_values().collect(),
        byte_overrides: collision_generation_byte_overrides(app),
        material_classes: app.material_classes.clone(),
        txd_textures: app.txd_textures.clone(),
        preset,
        fallback_material,
    };
    app.collision_generation_job = Some(CollisionGenerationJob::new(
        context,
        CollisionGenerationScope::Global,
        safe_skipped,
    ));
    app.status_message = format!(
        "Global collision regeneration started for {source_count} COL target(s); skipped {safe_skipped} Safe target(s); old referenced collision geometry will be replaced..."
    );
    true
}

pub(super) fn remove_safe_collision_sources(
    sources: &mut BTreeMap<String, CollisionGenerationSource>,
    safe_collisions: &SafeCollisions,
) -> usize {
    let before = sources.len();
    sources.retain(|col_key, _| !safe_collisions.is_safe(col_key));
    before - sources.len()
}

pub(crate) fn update_collision_generation_job(app: &mut AppState) {
    let Some(mut job) = app.collision_generation_job.take() else {
        return;
    };
    if !job.step(app) {
        app.collision_generation_job = Some(job);
    }
}

pub(super) const DFF_2DFX_TYPES: [(u32, &str); 9] = [
    (0, "Light"),
    (1, "Particle / Smoke"),
    (3, "Ped Attractor"),
    (4, "Sun Glare"),
    (6, "Enter/Exit"),
    (7, "Road Sign"),
    (8, "Trigger"),
    (9, "Cover"),
    (10, "Escalator"),
];

pub(crate) fn dff_2dfx_label(effect_id: u32) -> &'static str {
    match effect_id {
        0 => "Light",
        1 => "Particle",
        3 => "Ped Attractor",
        4 => "Sun Glare",
        6 => "Enter/Exit",
        7 => "Road Sign",
        8 => "Trigger",
        9 => "Cover",
        10 => "Escalator",
        _ => "Unknown",
    }
}

pub(super) fn dff_2dfx_default_payload(effect_id: u32) -> Vec<u8> {
    match effect_id {
        0 => dff_2dfx_default_light_payload(),
        1 => {
            let mut payload = [0u8; 24];
            payload[..5].copy_from_slice(b"smoke");
            payload.to_vec()
        }
        3 => {
            let mut payload = Vec::new();
            payload.extend_from_slice(&0u32.to_le_bytes());
            for _ in 0..9 {
                payload.extend_from_slice(&0.0f32.to_le_bytes());
            }
            let mut script = [0u8; 8];
            script[..4].copy_from_slice(b"none");
            payload.extend_from_slice(&script);
            payload.extend_from_slice(&0u32.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes());
            payload
        }
        4 => Vec::new(),
        6 => {
            let mut payload = Vec::new();
            for value in [0.0f32, 2.0, 2.0, 0.0, 0.0, 0.0, 0.0] {
                payload.extend_from_slice(&value.to_le_bytes());
            }
            payload.extend_from_slice(&0u16.to_le_bytes());
            payload.extend_from_slice(&[0, 0]);
            payload.extend_from_slice(&[0; 8]);
            payload.extend_from_slice(&[0, 24, 0, 0]);
            payload
        }
        7 => {
            let mut payload = Vec::new();
            for value in [1.0f32, 1.0, 0.0, 0.0, 0.0] {
                payload.extend_from_slice(&value.to_le_bytes());
            }
            payload.extend_from_slice(&0u16.to_le_bytes());
            // SA reads all 16 character cells in each line; '_' is its blank
            // glyph. NUL padding can index outside the roadsign font atlas.
            payload.extend_from_slice(&[b'_'; 64]);
            payload.extend_from_slice(&[0; 2]);
            payload
        }
        8 => 0u32.to_le_bytes().to_vec(),
        9 => {
            let mut payload = Vec::new();
            payload.extend_from_slice(&0.0f32.to_le_bytes());
            payload.extend_from_slice(&0.0f32.to_le_bytes());
            payload.extend_from_slice(&0u32.to_le_bytes());
            payload
        }
        10 => {
            let mut payload = Vec::new();
            for _ in 0..9 {
                payload.extend_from_slice(&0.0f32.to_le_bytes());
            }
            payload.extend_from_slice(&0u32.to_le_bytes());
            payload
        }
        _ => Vec::new(),
    }
}

pub(crate) fn dff_2dfx_filtered_types(query: &str) -> Vec<(u32, &'static str)> {
    let query = lower(query.trim());
    DFF_2DFX_TYPES
        .into_iter()
        .filter(|(id, label)| {
            query.is_empty()
                || lower(label).contains(&query)
                || id.to_string().contains(query.as_str())
        })
        .collect()
}

pub(super) fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn parse_hex_bytes(value: &str) -> Result<Vec<u8>, String> {
    let compact = value
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != ',')
        .collect::<String>();
    if compact.len() % 2 != 0 {
        return Err("Hex payload needs an even number of digits".to_string());
    }
    let mut out = Vec::with_capacity(compact.len() / 2);
    for idx in (0..compact.len()).step_by(2) {
        let byte = u8::from_str_radix(&compact[idx..idx + 2], 16)
            .map_err(|_| "Hex payload contains a non-hex digit".to_string())?;
        out.push(byte);
    }
    Ok(out)
}

#[derive(Clone, Copy)]
pub(super) enum Dff2dfxPropKind {
    PosX,
    PosY,
    PosZ,
    F32(usize),
    U8(usize),
    U32(usize),
    I16(usize),
    I32(usize),
    Str(usize, usize),
    RoadSignStr(usize),
    RoadSignLines,
    RoadSignLetters,
    RoadSignPalette,
    RawHex,
}

#[derive(Clone, Copy)]
pub(super) struct Dff2dfxPropSpec {
    pub(super) label: &'static str,
    pub(super) kind: Dff2dfxPropKind,
}

pub(super) fn dff_2dfx_prop_specs(effect_id: u32) -> Vec<Dff2dfxPropSpec> {
    let mut specs = vec![
        Dff2dfxPropSpec {
            label: "Position X",
            kind: Dff2dfxPropKind::PosX,
        },
        Dff2dfxPropSpec {
            label: "Position Y",
            kind: Dff2dfxPropKind::PosY,
        },
        Dff2dfxPropSpec {
            label: "Position Z",
            kind: Dff2dfxPropKind::PosZ,
        },
    ];
    match effect_id {
        0 => specs.extend([
            Dff2dfxPropSpec {
                label: "Color R",
                kind: Dff2dfxPropKind::U8(0),
            },
            Dff2dfxPropSpec {
                label: "Color G",
                kind: Dff2dfxPropKind::U8(1),
            },
            Dff2dfxPropSpec {
                label: "Color B",
                kind: Dff2dfxPropKind::U8(2),
            },
            Dff2dfxPropSpec {
                label: "Color A",
                kind: Dff2dfxPropKind::U8(3),
            },
            Dff2dfxPropSpec {
                label: "Corona Far Clip",
                kind: Dff2dfxPropKind::F32(4),
            },
            Dff2dfxPropSpec {
                label: "Pointlight Range",
                kind: Dff2dfxPropKind::F32(8),
            },
            Dff2dfxPropSpec {
                label: "Corona Size",
                kind: Dff2dfxPropKind::F32(12),
            },
            Dff2dfxPropSpec {
                label: "Shadow Size",
                kind: Dff2dfxPropKind::F32(16),
            },
            Dff2dfxPropSpec {
                label: "Corona Show Mode",
                kind: Dff2dfxPropKind::U8(20),
            },
            Dff2dfxPropSpec {
                label: "Reflection",
                kind: Dff2dfxPropKind::U8(21),
            },
            Dff2dfxPropSpec {
                label: "Flare Type",
                kind: Dff2dfxPropKind::U8(22),
            },
            Dff2dfxPropSpec {
                label: "Shadow Mult",
                kind: Dff2dfxPropKind::U8(23),
            },
            Dff2dfxPropSpec {
                label: "Flags 1",
                kind: Dff2dfxPropKind::U8(24),
            },
            Dff2dfxPropSpec {
                label: "Corona Texture",
                kind: Dff2dfxPropKind::Str(25, 24),
            },
            Dff2dfxPropSpec {
                label: "Shadow Texture",
                kind: Dff2dfxPropKind::Str(49, 24),
            },
            Dff2dfxPropSpec {
                label: "Shadow Z Dist",
                kind: Dff2dfxPropKind::U8(73),
            },
            Dff2dfxPropSpec {
                label: "Flags 2",
                kind: Dff2dfxPropKind::U8(74),
            },
            Dff2dfxPropSpec {
                label: "Look Dir X",
                kind: Dff2dfxPropKind::U8(75),
            },
            Dff2dfxPropSpec {
                label: "Look Dir Y",
                kind: Dff2dfxPropKind::U8(76),
            },
            Dff2dfxPropSpec {
                label: "Look Dir Z",
                kind: Dff2dfxPropKind::U8(77),
            },
        ]),
        1 => specs.push(Dff2dfxPropSpec {
            label: "Particle Name",
            kind: Dff2dfxPropKind::Str(0, 24),
        }),
        3 => specs.extend([
            Dff2dfxPropSpec {
                label: "Attractor Type",
                kind: Dff2dfxPropKind::I32(0),
            },
            Dff2dfxPropSpec {
                label: "Queue Dir X",
                kind: Dff2dfxPropKind::F32(4),
            },
            Dff2dfxPropSpec {
                label: "Queue Dir Y",
                kind: Dff2dfxPropKind::F32(8),
            },
            Dff2dfxPropSpec {
                label: "Queue Dir Z",
                kind: Dff2dfxPropKind::F32(12),
            },
            Dff2dfxPropSpec {
                label: "Use Dir X",
                kind: Dff2dfxPropKind::F32(16),
            },
            Dff2dfxPropSpec {
                label: "Use Dir Y",
                kind: Dff2dfxPropKind::F32(20),
            },
            Dff2dfxPropSpec {
                label: "Use Dir Z",
                kind: Dff2dfxPropKind::F32(24),
            },
            Dff2dfxPropSpec {
                label: "Forward Dir X",
                kind: Dff2dfxPropKind::F32(28),
            },
            Dff2dfxPropSpec {
                label: "Forward Dir Y",
                kind: Dff2dfxPropKind::F32(32),
            },
            Dff2dfxPropSpec {
                label: "Forward Dir Z",
                kind: Dff2dfxPropKind::F32(36),
            },
            Dff2dfxPropSpec {
                label: "Script Name",
                kind: Dff2dfxPropKind::Str(40, 8),
            },
            Dff2dfxPropSpec {
                label: "Ped Probability",
                kind: Dff2dfxPropKind::I32(48),
            },
            Dff2dfxPropSpec {
                label: "Unknown 1",
                kind: Dff2dfxPropKind::U8(52),
            },
            Dff2dfxPropSpec {
                label: "Not Used 1",
                kind: Dff2dfxPropKind::U8(53),
            },
            Dff2dfxPropSpec {
                label: "Unknown 2",
                kind: Dff2dfxPropKind::U8(54),
            },
            Dff2dfxPropSpec {
                label: "Not Used 2",
                kind: Dff2dfxPropKind::U8(55),
            },
        ]),
        4 => {}
        6 => specs.extend([
            Dff2dfxPropSpec {
                label: "Enter Rotation",
                kind: Dff2dfxPropKind::F32(0),
            },
            Dff2dfxPropSpec {
                label: "Radius X",
                kind: Dff2dfxPropKind::F32(4),
            },
            Dff2dfxPropSpec {
                label: "Radius Y",
                kind: Dff2dfxPropKind::F32(8),
            },
            Dff2dfxPropSpec {
                label: "Exit Offset X",
                kind: Dff2dfxPropKind::F32(12),
            },
            Dff2dfxPropSpec {
                label: "Exit Offset Y",
                kind: Dff2dfxPropKind::F32(16),
            },
            Dff2dfxPropSpec {
                label: "Exit Offset Z",
                kind: Dff2dfxPropKind::F32(20),
            },
            Dff2dfxPropSpec {
                label: "Exit Rotation",
                kind: Dff2dfxPropKind::F32(24),
            },
            Dff2dfxPropSpec {
                label: "Interior",
                kind: Dff2dfxPropKind::I16(28),
            },
            Dff2dfxPropSpec {
                label: "Flags",
                kind: Dff2dfxPropKind::I16(30),
            },
            Dff2dfxPropSpec {
                label: "Interior Name",
                kind: Dff2dfxPropKind::Str(32, 8),
            },
            Dff2dfxPropSpec {
                label: "Time On",
                kind: Dff2dfxPropKind::U8(40),
            },
            Dff2dfxPropSpec {
                label: "Time Off",
                kind: Dff2dfxPropKind::U8(41),
            },
            Dff2dfxPropSpec {
                label: "Sky Color",
                kind: Dff2dfxPropKind::U8(42),
            },
            Dff2dfxPropSpec {
                label: "Unknown",
                kind: Dff2dfxPropKind::U8(43),
            },
        ]),
        7 => {
            specs.extend([
                Dff2dfxPropSpec {
                    label: "Size X",
                    kind: Dff2dfxPropKind::F32(0),
                },
                Dff2dfxPropSpec {
                    label: "Size Y",
                    kind: Dff2dfxPropKind::F32(4),
                },
                Dff2dfxPropSpec {
                    label: "Rotation X",
                    kind: Dff2dfxPropKind::F32(8),
                },
                Dff2dfxPropSpec {
                    label: "Rotation Y",
                    kind: Dff2dfxPropKind::F32(12),
                },
                Dff2dfxPropSpec {
                    label: "Rotation Z",
                    kind: Dff2dfxPropKind::F32(16),
                },
                Dff2dfxPropSpec {
                    label: "Text Lines",
                    kind: Dff2dfxPropKind::RoadSignLines,
                },
                Dff2dfxPropSpec {
                    label: "Characters / Line",
                    kind: Dff2dfxPropKind::RoadSignLetters,
                },
                Dff2dfxPropSpec {
                    label: "Text Color",
                    kind: Dff2dfxPropKind::RoadSignPalette,
                },
            ]);
            for (idx, offset) in [22, 38, 54, 70].into_iter().enumerate() {
                specs.push(Dff2dfxPropSpec {
                    label: match idx {
                        0 => "Text Line 1",
                        1 => "Text Line 2",
                        2 => "Text Line 3",
                        _ => "Text Line 4",
                    },
                    kind: Dff2dfxPropKind::RoadSignStr(offset),
                });
            }
        }
        8 => specs.push(Dff2dfxPropSpec {
            label: "Point ID",
            kind: Dff2dfxPropKind::I32(0),
        }),
        9 => specs.extend([
            Dff2dfxPropSpec {
                label: "Direction X",
                kind: Dff2dfxPropKind::F32(0),
            },
            Dff2dfxPropSpec {
                label: "Direction Y",
                kind: Dff2dfxPropKind::F32(4),
            },
            Dff2dfxPropSpec {
                label: "Cover Type",
                kind: Dff2dfxPropKind::U32(8),
            },
        ]),
        10 => specs.extend([
            Dff2dfxPropSpec {
                label: "Bottom X",
                kind: Dff2dfxPropKind::F32(0),
            },
            Dff2dfxPropSpec {
                label: "Bottom Y",
                kind: Dff2dfxPropKind::F32(4),
            },
            Dff2dfxPropSpec {
                label: "Bottom Z",
                kind: Dff2dfxPropKind::F32(8),
            },
            Dff2dfxPropSpec {
                label: "Top X",
                kind: Dff2dfxPropKind::F32(12),
            },
            Dff2dfxPropSpec {
                label: "Top Y",
                kind: Dff2dfxPropKind::F32(16),
            },
            Dff2dfxPropSpec {
                label: "Top Z",
                kind: Dff2dfxPropKind::F32(20),
            },
            Dff2dfxPropSpec {
                label: "End X",
                kind: Dff2dfxPropKind::F32(24),
            },
            Dff2dfxPropSpec {
                label: "End Y",
                kind: Dff2dfxPropKind::F32(28),
            },
            Dff2dfxPropSpec {
                label: "End Z",
                kind: Dff2dfxPropKind::F32(32),
            },
            Dff2dfxPropSpec {
                label: "Direction",
                kind: Dff2dfxPropKind::U32(36),
            },
        ]),
        _ => specs.push(Dff2dfxPropSpec {
            label: "Payload Hex",
            kind: Dff2dfxPropKind::RawHex,
        }),
    }
    specs
}

pub(super) fn read_payload<const N: usize>(payload: &[u8], offset: usize) -> [u8; N] {
    let mut bytes = [0u8; N];
    if let Some(slice) = payload.get(offset..offset + N) {
        bytes.copy_from_slice(slice);
    }
    bytes
}

pub(super) fn fixed_string(payload: &[u8], offset: usize, len: usize) -> String {
    payload
        .get(offset..offset + len)
        .unwrap_or(&[])
        .iter()
        .copied()
        .take_while(|byte| *byte != 0)
        .map(char::from)
        .collect()
}

pub(super) fn road_sign_string(payload: &[u8], offset: usize) -> String {
    payload
        .get(offset..offset + 16)
        .unwrap_or(&[])
        .iter()
        .copied()
        .take_while(|byte| *byte != 0)
        .map(|byte| if byte == b'_' { ' ' } else { char::from(byte) })
        .collect::<String>()
        .trim_end()
        .to_string()
}

pub(super) fn dff_2dfx_prop_value(effect: &Dff2dEffect, kind: Dff2dfxPropKind) -> String {
    match kind {
        Dff2dfxPropKind::PosX => format!("{:.4}", effect.position.x),
        Dff2dfxPropKind::PosY => format!("{:.4}", effect.position.y),
        Dff2dfxPropKind::PosZ => format!("{:.4}", effect.position.z),
        Dff2dfxPropKind::F32(offset) => {
            format!(
                "{:.4}",
                f32::from_le_bytes(read_payload(&effect.payload, offset))
            )
        }
        Dff2dfxPropKind::U8(offset) => effect.payload.get(offset).copied().unwrap_or(0).to_string(),
        Dff2dfxPropKind::U32(offset) => {
            u32::from_le_bytes(read_payload(&effect.payload, offset)).to_string()
        }
        Dff2dfxPropKind::I16(offset) => {
            i16::from_le_bytes(read_payload(&effect.payload, offset)).to_string()
        }
        Dff2dfxPropKind::I32(offset) => {
            i32::from_le_bytes(read_payload(&effect.payload, offset)).to_string()
        }
        Dff2dfxPropKind::Str(offset, len) => fixed_string(&effect.payload, offset, len),
        Dff2dfxPropKind::RoadSignStr(offset) => road_sign_string(&effect.payload, offset),
        Dff2dfxPropKind::RoadSignLines => {
            let encoded = u16::from_le_bytes(read_payload(&effect.payload, 20)) & 0x3;
            if encoded == 0 { 4 } else { encoded }.to_string()
        }
        Dff2dfxPropKind::RoadSignLetters => {
            match (u16::from_le_bytes(read_payload(&effect.payload, 20)) >> 2) & 0x3 {
                1 => 2,
                2 => 4,
                3 => 8,
                _ => 16,
            }
            .to_string()
        }
        Dff2dfxPropKind::RoadSignPalette => {
            ((u16::from_le_bytes(read_payload(&effect.payload, 20)) >> 4) & 0x3).to_string()
        }
        Dff2dfxPropKind::RawHex => bytes_to_hex(&effect.payload),
    }
}

pub(crate) fn dff_2dfx_active_payload_is_particle_name(dff: &EditingDffState) -> bool {
    let Some(idx) = dff.selected_2dfx else {
        return false;
    };
    let Some(effect) = dff.raw.effects_2dfx.get(idx) else {
        return false;
    };
    if effect.effect_id != 1 {
        return false;
    }
    let Some(active) = dff.dff_2dfx_payload_active_field else {
        return false;
    };
    matches!(
        dff_2dfx_prop_specs(effect.effect_id)
            .get(active)
            .map(|spec| spec.kind),
        Some(Dff2dfxPropKind::Str(0, 24))
    )
}

pub(super) const DFF_2DFX_BOOLEAN_CHOICES: [(&str, &str); 2] =
    [("0", "Disabled"), ("1", "Enabled")];
pub(super) const DFF_2DFX_SHOW_MODE_CHOICES: [(&str, &str); 8] = [
    ("0", "Constant / standard"),
    ("1", "Random flash"),
    ("3", "Once per second"),
    ("4", "Twice per second"),
    ("5", "Five times per second"),
    ("6", "Alternating flasher"),
    ("7", "Traffic light"),
    ("8", "Rail crossing"),
];
pub(super) const DFF_2DFX_ROAD_LINES_CHOICES: [(&str, &str); 4] = [
    ("1", "1 line"),
    ("2", "2 lines"),
    ("3", "3 lines"),
    ("4", "4 lines"),
];
pub(super) const DFF_2DFX_ROAD_LETTERS_CHOICES: [(&str, &str); 4] = [
    ("2", "2 characters"),
    ("4", "4 characters"),
    ("8", "8 characters"),
    ("16", "16 characters"),
];
pub(super) const DFF_2DFX_ROAD_PALETTE_CHOICES: [(&str, &str); 4] =
    [("0", "White"), ("1", "Black"), ("2", "Green"), ("3", "Red")];
pub(super) const DFF_2DFX_COVER_CHOICES: [(&str, &str); 2] =
    [("0", "Low cover"), ("1", "High cover")];
pub(super) const DFF_2DFX_ESCALATOR_CHOICES: [(&str, &str); 2] = [("0", "Up"), ("1", "Down")];

pub(super) fn dff_2dfx_prop_choices(
    effect_id: u32,
    spec: Dff2dfxPropSpec,
) -> &'static [(&'static str, &'static str)] {
    match (effect_id, spec.label) {
        (0, "Corona Show Mode") => &DFF_2DFX_SHOW_MODE_CHOICES,
        (0, "Reflection") => &DFF_2DFX_BOOLEAN_CHOICES,
        (7, "Text Lines") => &DFF_2DFX_ROAD_LINES_CHOICES,
        (7, "Characters / Line") => &DFF_2DFX_ROAD_LETTERS_CHOICES,
        (7, "Text Color") => &DFF_2DFX_ROAD_PALETTE_CHOICES,
        (9, "Cover Type") => &DFF_2DFX_COVER_CHOICES,
        (10, "Direction") => &DFF_2DFX_ESCALATOR_CHOICES,
        _ => &[],
    }
}

pub(super) fn dff_2dfx_prop_help(effect_id: u32, spec: Dff2dfxPropSpec) -> &'static str {
    match (effect_id, spec.label) {
        (0, "Corona Far Clip") => "Maximum distance at which the corona sprite remains visible.",
        (0, "Pointlight Range") => "Radius of the dynamic light cast on nearby objects.",
        (0, "Corona Size") => "Diameter of the visible glow sprite; smaller values look tighter.",
        (0, "Shadow Size") => "Size of the projected ground-light texture; 0 disables it.",
        (0, "Corona Show Mode") => {
            "Controls steady, flashing, traffic-light, and crossing behavior."
        }
        (0, "Reflection") => "Allows the light to contribute a reflected corona on wet roads.",
        (0, "Flags 1") => {
            "Runtime light flags (day/night, fog, and view behavior); edit with care."
        }
        (0, "Flags 2") => "Additional runtime blink and view flags; edit with care.",
        (1, "Particle Name") => {
            "Name of an effect defined by effects.fxp; choose a known entry below."
        }
        (7, "Text Lines") => "Number of roadsign text rows rendered by San Andreas.",
        (7, "Characters / Line") => "Font grid width. Shorter rows use larger glyphs.",
        (7, "Text Color") => "Selects one of the four built-in roadsign font palettes.",
        (7, "Text Line 1" | "Text Line 2" | "Text Line 3" | "Text Line 4") => {
            "Spaces are saved as GTA's '_' blank glyph; '^' can be used for the arrow glyph."
        }
        (9, "Cover Type") => "Chooses whether pedestrians treat this as low or high cover.",
        (10, "Direction") => "Direction in which the escalator carries pedestrians.",
        _ => "Edit the value, then Apply to write it into the DFF 2DFX payload.",
    }
}

pub(super) fn dff_2dfx_active_choice_info(
    dff: &EditingDffState,
) -> Option<(usize, &'static [(&'static str, &'static str)])> {
    let field = dff.dff_2dfx_payload_active_field?;
    let effect_id = selected_dff_2dfx_effect_id(dff)?;
    let specs = dff_2dfx_prop_specs(effect_id);
    let choices = dff_2dfx_prop_choices(effect_id, *specs.get(field)?);
    (!choices.is_empty()).then_some((field, choices))
}

pub(super) fn editing_dff_2dfx_choice_picker_rect(choice_count: usize) -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    let height = choice_count as f32 * 26.0 + 8.0;
    Rect::new(
        popup.x + 138.0,
        popup.y + popup.h - 46.0 - height,
        popup.w - 150.0,
        height,
    )
}

pub(super) fn dff_2dfx_choice_at_mouse(
    app: &AppState,
    mouse: Vec2,
) -> Option<(usize, &'static str)> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    let (field, choices) = dff_2dfx_active_choice_info(dff)?;
    let picker = editing_dff_2dfx_choice_picker_rect(choices.len());
    if !picker.contains(mouse) {
        return None;
    }
    let row = ((mouse.y - picker.y - 4.0) / 26.0).floor().max(0.0) as usize;
    choices.get(row).map(|(value, _)| (field, *value))
}

pub(crate) fn dff_2dfx_particle_name_options(app: &AppState, dff: &EditingDffState) -> Vec<String> {
    let query = dff
        .dff_2dfx_payload_active_field
        .and_then(|idx| dff.dff_2dfx_payload_fields.get(idx))
        .map(|value| lower(value.trim()))
        .unwrap_or_default();
    app.particle_effects
        .iter()
        .filter(|effect| {
            query.is_empty()
                || lower(&effect.name).contains(&query)
                || effect
                    .textures
                    .iter()
                    .any(|texture| lower(texture).contains(&query))
        })
        .map(|effect| effect.name.clone())
        .collect()
}

pub(super) fn selected_dff_2dfx_effect_id(dff: &EditingDffState) -> Option<u32> {
    dff.selected_2dfx
        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
        .map(|effect| effect.effect_id)
}

pub(super) fn dff_2dfx_payload_field_index(dff: &EditingDffState, label: &str) -> Option<usize> {
    let effect_id = selected_dff_2dfx_effect_id(dff)?;
    dff_2dfx_prop_specs(effect_id)
        .iter()
        .position(|spec| spec.label == label)
}

pub(super) fn dff_2dfx_light_color_value(dff: &EditingDffState, channel: usize) -> u8 {
    let label = match channel {
        0 => "Color R",
        1 => "Color G",
        2 => "Color B",
        _ => return 0,
    };
    dff_2dfx_payload_field_index(dff, label)
        .and_then(|idx| dff.dff_2dfx_payload_fields.get(idx))
        .and_then(|value| value.trim().parse::<u8>().ok())
        .unwrap_or(0)
}

pub(super) fn set_dff_2dfx_light_color_value(dff: &mut EditingDffState, channel: usize, value: u8) {
    let label = match channel {
        0 => "Color R",
        1 => "Color G",
        2 => "Color B",
        _ => return,
    };
    if let Some(idx) = dff_2dfx_payload_field_index(dff, label) {
        if let Some(field) = dff.dff_2dfx_payload_fields.get_mut(idx) {
            *field = value.to_string();
            dff.dff_2dfx_payload_active_field = Some(idx);
        }
    }
}

pub(super) fn dff_2dfx_payload_len(effect_id: u32, current_len: usize) -> usize {
    match effect_id {
        0 => current_len.max(80),
        1 => 24,
        3 => 56,
        4 => 0,
        6 => 44,
        7 => 88,
        8 => 4,
        9 => 12,
        10 => 40,
        _ => current_len,
    }
}

pub(super) fn parse_intish<T>(value: &str, label: &str) -> Result<T, String>
where
    T: TryFrom<i64>,
{
    let trimmed = value.trim();
    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16)
    } else {
        trimmed.parse::<i64>()
    }
    .map_err(|_| format!("{label} must be a whole number"))?;
    T::try_from(parsed).map_err(|_| format!("{label} is out of range"))
}

pub(super) fn write_fixed_string(payload: &mut [u8], offset: usize, len: usize, value: &str) {
    if let Some(slice) = payload.get_mut(offset..offset + len) {
        slice.fill(0);
        for (dst, src) in slice.iter_mut().zip(value.as_bytes().iter().copied()) {
            *dst = src;
        }
    }
}

pub(super) fn write_road_sign_string(payload: &mut [u8], offset: usize, value: &str) {
    let Some(slice) = payload.get_mut(offset..offset + 16) else {
        return;
    };
    slice.fill(b'_');
    for (dst, src) in slice.iter_mut().zip(value.bytes()) {
        *dst = if src == b' ' || src == 0 { b'_' } else { src };
    }
}

pub(super) fn write_road_sign_flag_bits(payload: &mut [u8], shift: u16, value: u16) {
    let Some(slice) = payload.get_mut(20..22) else {
        return;
    };
    let mut flags = u16::from_le_bytes([slice[0], slice[1]]);
    flags = (flags & !(0x3 << shift)) | ((value & 0x3) << shift);
    slice.copy_from_slice(&flags.to_le_bytes());
}

pub(super) fn apply_dff_2dfx_field_value(
    effect_id: u32,
    payload: &mut Vec<u8>,
    position: &mut V3,
    spec: Dff2dfxPropSpec,
    value: &str,
) -> Result<(), String> {
    match spec.kind {
        Dff2dfxPropKind::PosX => {
            position.x = value
                .trim()
                .parse()
                .map_err(|_| "Position X must be a number".to_string())?;
        }
        Dff2dfxPropKind::PosY => {
            position.y = value
                .trim()
                .parse()
                .map_err(|_| "Position Y must be a number".to_string())?;
        }
        Dff2dfxPropKind::PosZ => {
            position.z = value
                .trim()
                .parse()
                .map_err(|_| "Position Z must be a number".to_string())?;
        }
        Dff2dfxPropKind::F32(offset) => {
            let parsed: f32 = value
                .trim()
                .parse()
                .map_err(|_| format!("{} must be a number", spec.label))?;
            if let Some(slice) = payload.get_mut(offset..offset + 4) {
                slice.copy_from_slice(&parsed.to_le_bytes());
            }
        }
        Dff2dfxPropKind::U8(offset) => {
            let parsed: u8 = parse_intish(value, spec.label)?;
            if let Some(byte) = payload.get_mut(offset) {
                *byte = parsed;
            }
        }
        Dff2dfxPropKind::U32(offset) => {
            let parsed: u32 = parse_intish(value, spec.label)?;
            if let Some(slice) = payload.get_mut(offset..offset + 4) {
                slice.copy_from_slice(&parsed.to_le_bytes());
            }
        }
        Dff2dfxPropKind::I16(offset) => {
            let parsed: i16 = parse_intish(value, spec.label)?;
            if let Some(slice) = payload.get_mut(offset..offset + 2) {
                slice.copy_from_slice(&parsed.to_le_bytes());
            }
        }
        Dff2dfxPropKind::I32(offset) => {
            let parsed: i32 = parse_intish(value, spec.label)?;
            if let Some(slice) = payload.get_mut(offset..offset + 4) {
                slice.copy_from_slice(&parsed.to_le_bytes());
            }
        }
        Dff2dfxPropKind::Str(offset, len) => write_fixed_string(payload, offset, len, value),
        Dff2dfxPropKind::RoadSignStr(offset) => write_road_sign_string(payload, offset, value),
        Dff2dfxPropKind::RoadSignLines => {
            let value: u16 = parse_intish(value, spec.label)?;
            let encoded = match value {
                1..=3 => value,
                4 => 0,
                _ => return Err("Text Lines must be 1, 2, 3, or 4".to_string()),
            };
            write_road_sign_flag_bits(payload, 0, encoded);
        }
        Dff2dfxPropKind::RoadSignLetters => {
            let value: u16 = parse_intish(value, spec.label)?;
            let encoded = match value {
                2 => 1,
                4 => 2,
                8 => 3,
                16 => 0,
                _ => return Err("Characters / Line must be 2, 4, 8, or 16".to_string()),
            };
            write_road_sign_flag_bits(payload, 2, encoded);
        }
        Dff2dfxPropKind::RoadSignPalette => {
            let value: u16 = parse_intish(value, spec.label)?;
            if value > 3 {
                return Err("Text Color must be White, Black, Green, or Red".to_string());
            }
            write_road_sign_flag_bits(payload, 4, value);
        }
        Dff2dfxPropKind::RawHex => {
            *payload = parse_hex_bytes(value)?;
            if effect_id != 4 && payload.is_empty() {
                return Err("Payload cannot be empty for this unknown type".to_string());
            }
        }
    }
    Ok(())
}

pub(crate) fn set_selected_dff_2dfx_type(app: &mut AppState, effect_id: u32) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(idx) = dff.selected_2dfx else {
        app.status_message = "Select a DFF 2DFX entry first".to_string();
        return false;
    };
    let Some(effect) = dff.raw.effects_2dfx.get_mut(idx) else {
        app.status_message = "Selected DFF 2DFX entry no longer exists".to_string();
        return false;
    };
    effect.effect_id = effect_id;
    effect.payload = dff_2dfx_default_payload(effect_id);
    dff.dff_2dfx_type_picker_open = false;
    dff.dff_2dfx_corona_preset_picker_open = false;
    dff.dff_2dfx_type_picker_search.clear();
    dff.dff_2dfx_type_picker_scroll = 0.0;
    dff.dff_2dfx_payload_hex = bytes_to_hex(&effect.payload);
    dff.dirty = true;
    app.status_message = format!("Changed DFF 2DFX to {}", dff_2dfx_label(effect_id));
    true
}

pub(super) fn dff_2dfx_spawn_position(
    raw: &RawMesh,
    selected_2dfx: Option<usize>,
    selected_face: Option<usize>,
) -> V3 {
    selected_2dfx
        .and_then(|idx| raw.effects_2dfx.get(idx))
        .map(|effect| effect.position)
        .or_else(|| {
            selected_face
                .and_then(|face| raw_triangle_indices(raw, face))
                .map(|indices| {
                    let mut center = V3::default();
                    for idx in indices {
                        if let Some(vertex) = raw.vertices.get(idx) {
                            center.x += vertex.x;
                            center.y += vertex.y;
                            center.z += vertex.z;
                        }
                    }
                    center.x /= 3.0;
                    center.y /= 3.0;
                    center.z /= 3.0;
                    center
                })
        })
        .unwrap_or_else(|| {
            let bounds = bounds_from_vertices(&raw.vertices);
            V3 {
                x: (bounds.min.x + bounds.max.x) * 0.5,
                y: (bounds.min.y + bounds.max.y) * 0.5,
                z: (bounds.min.z + bounds.max.z) * 0.5,
            }
        })
}

pub(super) fn dff_2dfx_default_position(dff: &EditingDffState) -> V3 {
    dff_2dfx_spawn_position(&dff.raw, dff.selected_2dfx, dff.selected_face)
}

pub(crate) fn add_dff_2dfx_of_type(app: &mut AppState, effect_id: u32) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let pending_add_position = dff.dff_2dfx_pending_add_position.take();
    let position = pending_add_position.unwrap_or_else(|| dff_2dfx_default_position(dff));
    dff.raw.effects_2dfx.push(Dff2dEffect {
        position,
        effect_id,
        payload: dff_2dfx_default_payload(effect_id),
    });
    dff.selected_2dfx = dff.raw.effects_2dfx.len().checked_sub(1);
    dff.dff_2dfx_type_picker_open = false;
    dff.dff_2dfx_corona_preset_picker_open = false;
    dff.dff_2dfx_type_picker_search.clear();
    dff.dff_2dfx_type_picker_scroll = 0.0;
    dff.dirty = true;
    app.status_message = format!("Added DFF 2DFX {}", dff_2dfx_label(effect_id));
    true
}

pub(crate) fn open_selected_dff_2dfx_payload_editor(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(idx) = dff.selected_2dfx else {
        app.status_message = "Select a DFF 2DFX entry first".to_string();
        return false;
    };
    let Some(effect) = dff.raw.effects_2dfx.get(idx) else {
        app.status_message = "Selected DFF 2DFX entry no longer exists".to_string();
        return false;
    };
    dff.dff_2dfx_payload_hex = bytes_to_hex(&effect.payload);
    dff.dff_2dfx_payload_fields = dff_2dfx_prop_specs(effect.effect_id)
        .into_iter()
        .map(|spec| dff_2dfx_prop_value(effect, spec.kind))
        .collect();
    dff.dff_2dfx_payload_active_field = None;
    dff.dff_2dfx_payload_field_scroll = 0.0;
    dff.dff_2dfx_payload_editor_open = true;
    dff.dff_2dfx_type_picker_open = false;
    dff.dff_2dfx_corona_preset_picker_open = false;
    true
}

pub(crate) fn apply_selected_dff_2dfx_payload_hex(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(idx) = dff.selected_2dfx else {
        app.status_message = "Select a DFF 2DFX entry first".to_string();
        return false;
    };
    let Some(effect) = dff.raw.effects_2dfx.get(idx) else {
        app.status_message = "Selected DFF 2DFX entry no longer exists".to_string();
        return false;
    };
    let specs = dff_2dfx_prop_specs(effect.effect_id);
    let mut payload = if matches!(
        specs.last().map(|spec| spec.kind),
        Some(Dff2dfxPropKind::RawHex)
    ) {
        effect.payload.clone()
    } else {
        let mut payload = dff_2dfx_default_payload(effect.effect_id);
        payload.resize(
            dff_2dfx_payload_len(effect.effect_id, effect.payload.len()),
            0,
        );
        payload
    };
    let mut position = effect.position;
    let values = dff.dff_2dfx_payload_fields.clone();
    for (spec, value) in specs.iter().copied().zip(values.iter()) {
        if let Err(err) =
            apply_dff_2dfx_field_value(effect.effect_id, &mut payload, &mut position, spec, value)
        {
            app.status_message = err;
            return false;
        }
    }
    let Some(effect) = dff.raw.effects_2dfx.get_mut(idx) else {
        app.status_message = "Selected DFF 2DFX entry no longer exists".to_string();
        return false;
    };
    effect.position = position;
    effect.payload = payload;
    dff.dff_2dfx_payload_hex = bytes_to_hex(&effect.payload);
    dff.dff_2dfx_payload_editor_open = false;
    dff.dff_2dfx_payload_active_field = None;
    dff.dirty = true;
    app.status_message = format!("Updated DFF 2DFX properties for entry {}", idx + 1);
    true
}

/// Builds the selected effect as it currently appears in the payload editor.
/// The renderer uses this copy so roadsign text and other visual properties
/// preview while the user is typing, without committing history until Apply.
pub(crate) fn editing_dff_2dfx_draft_effect(dff: &EditingDffState) -> Option<(usize, Dff2dEffect)> {
    if !dff.dff_2dfx_payload_editor_open {
        return None;
    }
    let index = dff.selected_2dfx?;
    let effect = dff.raw.effects_2dfx.get(index)?;
    let specs = dff_2dfx_prop_specs(effect.effect_id);
    if specs.len() != dff.dff_2dfx_payload_fields.len() {
        return None;
    }
    let mut draft = effect.clone();
    let mut payload = if matches!(
        specs.last().map(|spec| spec.kind),
        Some(Dff2dfxPropKind::RawHex)
    ) {
        effect.payload.clone()
    } else {
        let mut payload = dff_2dfx_default_payload(effect.effect_id);
        payload.resize(
            dff_2dfx_payload_len(effect.effect_id, effect.payload.len()),
            0,
        );
        payload
    };
    let mut position = effect.position;
    for (spec, value) in specs
        .iter()
        .copied()
        .zip(dff.dff_2dfx_payload_fields.iter())
    {
        apply_dff_2dfx_field_value(effect.effect_id, &mut payload, &mut position, spec, value)
            .ok()?;
    }
    draft.position = position;
    draft.payload = payload;
    Some((index, draft))
}

pub(crate) fn editing_delete_selected_dff_2dfx(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    let Some(idx) = dff.selected_2dfx else {
        app.status_message = "Select a DFF 2DFX entry first".to_string();
        return;
    };
    if idx >= dff.raw.effects_2dfx.len() {
        dff.selected_2dfx = None;
        app.status_message = "Selected DFF 2DFX entry no longer exists".to_string();
        return;
    }
    dff.raw.effects_2dfx.remove(idx);
    dff.selected_2dfx = if dff.raw.effects_2dfx.is_empty() {
        None
    } else {
        Some(idx.min(dff.raw.effects_2dfx.len() - 1))
    };
    dff.dirty = true;
    app.status_message = "Deleted DFF 2DFX entry".to_string();
}

pub(crate) fn editing_add_dff_boolean_box(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    dff.boolean_box = Some(dff_boolean_box_for_raw(&dff.raw));
    app.transform_mode = TransformMode::Move;
    app.status_message =
        "Added DFF boolean cutter; move it with the gizmo, then press Apply".to_string();
}

pub(crate) fn editing_apply_dff_boolean_box(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(cutter) = dff.boolean_box else {
        app.status_message = "Add a boolean cutter first".to_string();
        return false;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Boolean Apply is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return false;
    }
    let changed = apply_dff_boolean_box(&mut dff.raw, cutter);
    if changed == 0 {
        app.status_message = "Boolean cutter does not intersect the DFF mesh".to_string();
        return false;
    }
    compact_raw_vertices(&mut dff.raw);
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
    dff.boolean_box = None;
    dff.selected_face = None;
    dff.selected_faces.clear();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!("Applied boolean cut across {changed} DFF face(s)");
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_clear_dff_boolean_box(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    dff.boolean_box = None;
    app.status_message = "Cleared DFF boolean cutter".to_string();
}

pub(crate) fn editing_resize_dff_boolean_box(app: &mut AppState, axis: usize, delta: f32) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    let Some(cutter) = dff.boolean_box.as_mut() else {
        app.status_message = "Add a boolean cutter first".to_string();
        return;
    };
    let value = match axis {
        0 => &mut cutter.half_extents.x,
        1 => &mut cutter.half_extents.y,
        _ => &mut cutter.half_extents.z,
    };
    *value = (*value + delta).max(0.05);
    app.status_message = format!(
        "Boolean cutter size {:.2}, {:.2}, {:.2}",
        cutter.half_extents.x * 2.0,
        cutter.half_extents.y * 2.0,
        cutter.half_extents.z * 2.0
    );
}

pub(crate) fn editing_flip_dff_normals(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    for normal in &mut dff.raw.normals {
        normal.x = -normal.x;
        normal.y = -normal.y;
        normal.z = -normal.z;
    }
    for tri in &mut dff.raw.triangles {
        std::mem::swap(&mut tri.b, &mut tri.c);
    }
    dff.dirty = true;
    app.status_message = "Flipped DFF normals and triangle winding".to_string();
    refresh_editing_dff_preview(app);
}

pub(super) fn validate_normalized_dff_stage(raw: &RawMesh, frame: &str) -> Result<(), String> {
    if raw_mesh_is_safe_for_hierarchy_rewrite(raw, frame) {
        Ok(())
    } else {
        Err("the model has an invalid or unsupported frame/component hierarchy".to_string())
    }
}

pub(super) fn editing_dff_needs_rewrite_confirmation(app: &AppState) -> bool {
    matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.normalized_warning && !dff.normalized_rewrite_confirmed
    )
}

pub(super) fn editing_confirm_normalized_rewrite_and_stage(app: &mut AppState) -> bool {
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        && dff.normalized_warning
        && !dff.normalized_rewrite_confirmed
    {
        dff.normalized_rewrite_confirmed = true;
    }
    editing_stage_dff_asset(app)
}

pub(crate) fn editing_stage_dff_asset(app: &mut AppState) -> bool {
    if matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(dff)) if dff.read_only) {
        app.status_message = "This GTA:SA DFF preview is read-only".to_string();
        return false;
    }
    if matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(dff)) if dff.boolean_box.is_some())
    {
        app.status_message =
            "Apply or clear the active boolean cutter before staging the DFF".to_string();
        return false;
    }
    let multi_model_count = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff.open_models.len(),
        _ => 0,
    };
    if multi_model_count > 0 {
        let models = {
            let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
                return false;
            };
            if let Some(active) = dff.open_models.get_mut(dff.active_open_model) {
                active.raw = dff.raw.clone();
                active.dirty |= dff.dirty;
                active.vehicle_collision_override = dff.vehicle_collision_override.clone();
            }
            dff.open_models.clone()
        };
        let mut staged = Vec::new();
        for model in &models {
            if !model.dirty {
                continue;
            }
            let mut local_raw = model.raw.clone();
            transform_editor_raw_mesh(&mut local_raw, model.to_workspace.inverse());
            let frame = Path::new(&model.name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("model");
            if let Err(error) = validate_normalized_dff_stage(&local_raw, frame) {
                app.status_message = format!("Could not write DFF {}: {error}", model.name);
                return false;
            }
            match write_normalized_dff(&local_raw, frame) {
                Ok(mut bytes) => {
                    if let Some(collision) =
                        model.vehicle_collision_override.clone().or_else(|| {
                            editing_dff_source_bytes(app, &model.name).and_then(|source| {
                                parse_embedded_vehicle_collision(&source, &model.name)
                                    .map(|(_, col)| col)
                            })
                        })
                    {
                        match upsert_embedded_vehicle_collision(&bytes, &collision) {
                            Ok(updated) => bytes = updated,
                            Err(error) => {
                                app.status_message = format!(
                                    "Could not preserve embedded collision for {}: {error}",
                                    model.name
                                );
                                return false;
                            }
                        }
                    }
                    staged.push((model.name.clone(), bytes));
                }
                Err(error) => {
                    app.status_message = format!("Could not write DFF {}: {error}", model.name);
                    return false;
                }
            }
        }
        for (name, bytes) in &staged {
            editing_stage_modified_entry(app, name, bytes.clone());
        }
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            for model in &mut dff.open_models {
                model.dirty = false;
                model.vehicle_collision_override = None;
            }
            dff.dirty = false;
            dff.vehicle_collision_override = None;
            dff.normalized_warning = false;
            dff.normalized_rewrite_confirmed = true;
        }
        app.status_message = format!(
            "Staged {} changed DFF model{} from the shared workspace",
            staged.len(),
            if staged.len() == 1 { "" } else { "s" }
        );
        return true;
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
    let source_bytes = app.editing.asset.as_ref().and_then(|asset| {
        let EditingAsset::Dff(dff) = asset else {
            return None;
        };
        editing_dff_source_bytes(app, &dff.name)
    });
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let frame = Path::new(&dff.name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("model");
    if let Err(error) = validate_normalized_dff_stage(&dff.raw, frame) {
        if let Some(source_bytes) = source_bytes.as_deref() {
            let source_raw = parse_dff_mesh(source_bytes);
            match rewrite_dff_bin_mesh_face_order(source_bytes, &source_raw, &dff.raw) {
                Ok(Some(bytes)) => {
                    let refresh_name = dff.name.clone();
                    let entry_key = editing_key(&refresh_name);
                    app.editing.deleted_entries.remove(&entry_key);
                    app.editing
                        .modified_entries
                        .insert(entry_key, bytes.clone());
                    dff.dirty = false;
                    dff.normalized_warning = false;
                    dff.normalized_rewrite_confirmed = true;
                    app.status_message = format!(
                        "Staged hierarchy-preserving DFF face order for {}",
                        dff.name
                    );
                    refresh_live_asset_from_editing_entry(app, &refresh_name, &bytes);
                    return true;
                }
                Ok(None) => {}
                Err(rewrite_error) => {
                    app.status_message = format!(
                        "Could not preserve the DFF hierarchy while writing {}: {rewrite_error}",
                        dff.name
                    );
                    return false;
                }
            }
        }
        app.status_message = format!("Could not write DFF {}: {error}", dff.name);
        return false;
    }
    let raw = dff.raw.clone();
    let collision_payload = dff.vehicle_collision_override.clone().or_else(|| {
        source_bytes.as_deref().and_then(|source| {
            parse_embedded_vehicle_collision(source, &dff.name).map(|(_, collision)| collision)
        })
    });
    match write_normalized_dff(&raw, frame) {
        Ok(mut bytes) => {
            if let Some(collision) = collision_payload {
                bytes = match upsert_embedded_vehicle_collision(&bytes, &collision) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        app.status_message =
                            format!("Could not embed vehicle collision in {}: {error}", dff.name);
                        return false;
                    }
                };
            }
            let refresh_name = dff.name.clone();
            let refresh_bytes = bytes.clone();
            let entry_key = editing_key(&refresh_name);
            app.editing.deleted_entries.remove(&entry_key);
            app.editing
                .modified_entries
                .insert(entry_key, bytes);
            dff.dirty = false;
            dff.normalized_warning = false;
            dff.normalized_rewrite_confirmed = true;
            dff.vehicle_collision_override = None;
            app.status_message = format!("Staged normalized DFF {}", dff.name);
            refresh_live_asset_from_editing_entry(app, &refresh_name, &refresh_bytes);
            if let Some(dff_name) = traffic_dff_name.as_deref() {
                let binding = ensure_traffic_native_model_for_dff(app, dff_name);
                app.status_message.push_str("; ");
                app.status_message.push_str(&binding);
            }
            true
        }
        Err(err) => {
            app.status_message = format!("Could not write DFF: {err}");
            false
        }
    }
}

pub(crate) fn editing_stage_col_asset(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return;
    };
    let editing_shadow = col.editing_shadow;
    let mut mesh = normalized_editing_col_mesh(col);
    let mut capsules = valid_capsules_for_mesh(&mut mesh, col.capsules.clone());
    if capsules.len() != col.capsules.len() {
        app.status_message =
            "Could not stage COL: capsule metadata no longer matches generated geometry"
                .to_string();
        return;
    }
    let mut cuboids = valid_cuboids_for_mesh(&mut mesh, col.cuboids.clone());
    if cuboids.len() != col.cuboids.len() {
        app.status_message =
            "Could not stage COL: rotated-box metadata no longer matches generated geometry"
                .to_string();
        return;
    }
    if let Err(error) = sync_generated_primitive_face_ranges(&mesh, &mut capsules, &mut cuboids) {
        app.status_message = format!("Could not stage COL: {error}");
        return;
    }
    let source_bytes = col.bytes.clone();
    let source_model = col.source_model.clone();
    let name = col.name.clone();
    let resource_root = app.root.clone();
    let embedded_vehicle_dff = col.embedded_vehicle_dff;
    if editing_shadow && !mesh.shadow_faces.is_empty() {
        if let Err(err) =
            snap_shadow_vertices_to_col_grid(&mut mesh.shadow_vertices).and_then(|_| {
                orient_closed_shadow_components(&mesh.shadow_vertices, &mut mesh.shadow_faces)
                    .map(|_| ())
            })
        {
            app.status_message = format!("Could not stage shadow mesh for {name}: {err}");
            return;
        }
    }
    let staged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        write_col_mesh_replacing_model(&source_bytes, &source_model, &mesh)
    }));
    match staged {
        Ok(Ok(bytes)) => {
            let Some(staged_model) = col_model_ranges(&bytes)
                .into_iter()
                .nth(source_model.index)
                .map(|range| range.identity)
            else {
                app.status_message =
                    format!("Could not stage COL {name}: rewritten model disappeared");
                return;
            };
            let entry = ImgEntry {
                img_path: PathBuf::from(&name),
                name: name.clone(),
                offset: 0,
                size: bytes.len().min(u32::MAX as usize) as u32,
            };
            if parse_col_mesh_for_identity(&bytes, &entry, &staged_model).is_none() {
                app.status_message =
                    format!("Could not stage COL {name}: rewritten bytes failed validation");
                return;
            }
            let load_issues = validate_col_for_game_load(&name, &bytes);
            if col_validation_has_errors(&load_issues) {
                let reason = load_issues
                    .iter()
                    .find(|issue| issue.severity == ColLoadIssueSeverity::Error)
                    .map(|issue| issue.message.as_str())
                    .unwrap_or("game-load validation failed");
                app.status_message = format!("Could not stage COL {name}: {reason}");
                return;
            }
            let entry_bytes = if embedded_vehicle_dff {
                let Some(dff_bytes) = app.editing.asset.as_ref().and_then(|asset| match asset {
                    EditingAsset::Col(col) => col.embedded_source_dff_bytes.clone(),
                    _ => None,
                }) else {
                    app.status_message =
                        format!("Could not stage embedded COL {name}: source DFF is unavailable");
                    return;
                };
                match replace_embedded_vehicle_collision(&dff_bytes, &bytes) {
                    Ok(dff_bytes) => dff_bytes,
                    Err(err) => {
                        app.status_message = format!("Could not stage embedded COL {name}: {err}");
                        return;
                    }
                }
            } else {
                bytes.clone()
            };
            if let Err(err) = save_collision_capsules(&resource_root, &name, &capsules) {
                app.status_message = format!("Could not stage capsule metadata for {name}: {err}");
                return;
            }
            if let Err(err) = save_collision_cuboids(&resource_root, &name, &cuboids) {
                app.status_message =
                    format!("Could not stage rotated-box metadata for {name}: {err}");
                return;
            }
            let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
                return;
            };
            col.bytes = bytes.clone();
            col.source_model = staged_model;
            if embedded_vehicle_dff {
                col.embedded_source_dff_bytes = Some(entry_bytes.clone());
            }
            col.mesh = mesh;
            col.capsules = capsules;
            col.cuboids = cuboids;
            if col.editing_shadow {
                // Keep the editor on the same layer after staging while the
                // stored/serialized mesh remains in canonical collision-first
                // order.
                std::mem::swap(&mut col.mesh.vertices, &mut col.mesh.shadow_vertices);
                std::mem::swap(&mut col.mesh.faces, &mut col.mesh.shadow_faces);
                col.mesh.bounds = bounds_from_vertices(&col.mesh.vertices);
            }
            app.editing
                .modified_entries
                .insert(editing_key(&name), entry_bytes.clone());
            col.dirty = false;
            if embedded_vehicle_dff {
                app.vehicle_browser.preview_key.clear();
                app.vehicle_browser.embedded_collision = None;
            }
            refresh_live_asset_from_editing_entry(app, &name, &entry_bytes);
            let warnings = load_issues.len();
            app.status_message = if embedded_vehicle_dff && warnings == 0 {
                format!("Staged rewritten embedded COL in {name}")
            } else if embedded_vehicle_dff {
                format!(
                    "Staged rewritten embedded COL in {name} with {warnings} game-load warning(s)"
                )
            } else if warnings == 0 {
                format!("Staged rewritten COL {name}")
            } else {
                format!("Staged rewritten COL {name} with {warnings} game-load warning(s)")
            };
        }
        Ok(Err(err)) => app.status_message = format!("Could not write COL {name}: {err}"),
        Err(_) => app.status_message = format!("Could not write COL {name}: serializer crashed"),
    }
}

pub(crate) fn collision_selected_vertex_index_from_face(
    face: &CollisionFace,
    selected_vertex: usize,
) -> usize {
    match selected_vertex % 3 {
        0 => face.a as usize,
        1 => face.b as usize,
        _ => face.c as usize,
    }
}

pub(crate) fn selected_collision_tab_vertex_position(app: &AppState) -> Option<Vec3> {
    let selected = app.selected_col_face?;
    let placement = app.placements.get(selected.placement)?;
    let key = element_collision_key(app, placement);
    let mesh = app.collisions.get(&key)?;
    let face = mesh.faces.get(selected.face)?;
    let vertex_idx = collision_selected_vertex_index_from_face(face, app.selected_col_vertex);
    let vertex = mesh.vertices.get(vertex_idx)?;
    Some(placement_matrix(placement).transform_point3(to_mq(*vertex)))
}

pub(crate) fn nearest_collision_tab_face_vertex(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
    selected: SelectedCollisionFace,
) -> usize {
    let Some(placement) = app.placements.get(selected.placement) else {
        return 0;
    };
    let key = element_collision_key(app, placement);
    let Some(mesh) = app.collisions.get(&key) else {
        return 0;
    };
    let Some(face) = mesh.faces.get(selected.face) else {
        return 0;
    };
    let model = placement_matrix(placement);
    [face.a, face.b, face.c]
        .into_iter()
        .enumerate()
        .filter_map(|(slot, idx)| {
            let vertex = mesh.vertices.get(idx as usize)?;
            let screen = world_to_screen(app, viewport, model.transform_point3(to_mq(*vertex)))?;
            Some((slot, screen.distance(mouse)))
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(slot, _)| slot)
        .unwrap_or(0)
}

pub(super) fn collision_tab_candidate_indices(app: &AppState) -> Vec<usize> {
    let mut candidates = selected_live_indices(app);
    if let Some(selected) = app.selected_col_face {
        candidates.push(selected.placement);
    }
    candidates.sort_unstable();
    candidates.dedup();
    candidates
}

pub(crate) fn nearest_selected_collision_tab_screen_vertex(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<(SelectedCollisionFace, usize)> {
    let candidates = collision_tab_candidate_indices(app);
    if candidates.is_empty() {
        return None;
    }
    nearest_collision_tab_screen_vertex_in(app, viewport, mouse, &candidates)
}

pub(super) fn nearest_collision_tab_screen_vertex_in(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
    candidates: &[usize],
) -> Option<(SelectedCollisionFace, usize)> {
    let ray = viewport_ray(app, viewport, mouse);
    let mut best: Option<(SelectedCollisionFace, usize, f32)> = None;
    for placement_idx in candidates.iter().copied() {
        if app
            .element_states
            .get(placement_idx)
            .is_some_and(|state| state.deleted || state.hidden)
        {
            continue;
        }
        let Some(placement) = app.placements.get(placement_idx) else {
            continue;
        };
        if !app.lod_selectable && placement_is_app_lod(app, placement) {
            continue;
        }
        let Some(mesh) = element_collision_mesh(app, placement) else {
            continue;
        };
        let model = placement_matrix(placement);
        let local_ray = ray.map(|(origin, dir)| {
            let inv = model.inverse().to_cols_array();
            let local_origin = transform_point_gl(&inv, from_mq(origin));
            let local_far = transform_point_gl(&inv, from_mq(origin + dir));
            let local_dir = (local_far - local_origin).normalize_or_zero();
            (local_origin, local_dir)
        });
        for (face_idx, face) in mesh.faces.iter().enumerate() {
            for (slot, vertex_idx) in [face.a, face.b, face.c].into_iter().enumerate() {
                let Some(vertex) = mesh.vertices.get(vertex_idx as usize) else {
                    continue;
                };
                let world = model.transform_point3(to_mq(*vertex));
                let Some(screen) = world_to_screen(app, viewport, world) else {
                    continue;
                };
                let distance = screen.distance(mouse);
                if distance > COLLISION_TAB_VERTEX_PICK_RADIUS {
                    continue;
                }
                if let Some((origin, dir)) = local_ray {
                    if dir.length_squared() > 0.0001 {
                        let vertex_depth = ray_depth_to_point(origin, dir, to_mq(*vertex));
                        if vertex_depth > 0.0
                            && col_mesh_occludes_vertex(
                                mesh,
                                origin,
                                dir,
                                vertex_idx as usize,
                                vertex_depth,
                            )
                        {
                            continue;
                        }
                    }
                }
                if match best {
                    Some((_, _, best_distance)) => distance < best_distance,
                    None => true,
                } {
                    best = Some((
                        SelectedCollisionFace {
                            placement: placement_idx,
                            face: face_idx,
                        },
                        slot,
                        distance,
                    ));
                }
            }
        }
    }
    best.map(|(face, slot, _)| (face, slot))
}

pub(crate) fn pick_selected_collision_face(
    app: &AppState,
    viewport: Rect,
    mouse: Vec2,
) -> Option<SelectedCollisionFace> {
    let candidates = collision_tab_candidate_indices(app);
    if candidates.is_empty() {
        return None;
    }
    let (origin, dir) = viewport_ray(app, viewport, mouse)?;
    let mut best = None;
    let mut best_t = f32::MAX;
    for idx in candidates {
        if app
            .element_states
            .get(idx)
            .is_some_and(|state| state.deleted || state.hidden)
        {
            continue;
        }
        let Some(placement) = app.placements.get(idx) else {
            continue;
        };
        let Some(mesh) = element_collision_mesh(app, placement) else {
            continue;
        };
        let inv = placement_matrix(placement).inverse().to_cols_array();
        let local_origin = transform_point_gl(&inv, from_mq(origin));
        let local_far = transform_point_gl(&inv, from_mq(origin + dir));
        let local_dir = local_far - local_origin;
        if local_dir.length_squared() < 0.0001 {
            continue;
        }
        let local_dir = local_dir.normalize();
        if ray_aabb(local_origin, local_dir, mesh.bounds.min, mesh.bounds.max).is_none() {
            continue;
        }
        if let Some((face, t)) = ray_collision_triangles(local_origin, local_dir, mesh) {
            if t < best_t {
                best_t = t;
                best = Some(SelectedCollisionFace {
                    placement: idx,
                    face,
                });
            }
        }
    }
    best
}

pub(crate) fn stage_collision_tab_col_replacement(
    app: &mut AppState,
    col_key: &str,
) -> Result<(), String> {
    let mesh = app
        .collisions
        .get(col_key)
        .ok_or_else(|| format!("{col_key}: COL mesh is not loaded"))?;
    let entry = find_col_entry(&app.root, col_key)
        .ok_or_else(|| format!("{col_key}: source COL entry was not found"))?;
    let bytes = read_img_entry(&entry);
    if bytes.is_empty() {
        return Err(format!("{col_key}: source COL bytes could not be read"));
    }
    let mut updated = write_col_mesh_from_template(&bytes, mesh)?;
    set_col_model_names_from_entry(&mut updated, col_key);
    let normalized = normalize_legacy_light_mapper_asset_name(col_key);
    app.pending_replacement_assets
        .insert(lower(&normalized), (normalized, updated));
    app.loaded_wip = true;
    invalidate_validation_cache(app);
    Ok(())
}

pub(crate) fn set_selected_collision_tab_material(
    app: &mut AppState,
    material: u8,
) -> Result<(), String> {
    let selected = app
        .selected_col_face
        .ok_or_else(|| "Pick a collision face first".to_string())?;
    let placement = app
        .placements
        .get(selected.placement)
        .ok_or_else(|| "Selected collision placement no longer exists".to_string())?
        .clone();
    let key = element_collision_key(app, &placement);
    let mesh = app
        .collisions
        .get_mut(&key)
        .ok_or_else(|| "Selected element has no parsed COL mesh".to_string())?;
    let face = mesh
        .faces
        .get_mut(selected.face)
        .ok_or_else(|| "Selected collision face no longer exists".to_string())?;
    face.material = material;
    invalidate_collision_render_cache(app, &key);
    stage_collision_tab_col_replacement(app, &key)?;
    app.status_message = format!(
        "COL face material set to {}; replacement staged",
        col_material_label(material)
    );
    Ok(())
}

pub(super) fn selected_collision_tab_col_key(app: &AppState) -> Result<String, String> {
    let selected = app
        .selected_col_face
        .ok_or_else(|| "Pick a collision face first".to_string())?;
    let placement = app
        .placements
        .get(selected.placement)
        .ok_or_else(|| "Selected collision placement no longer exists".to_string())?;
    Ok(element_collision_key(app, placement))
}

pub(crate) fn stage_selected_collision_tab_col(app: &mut AppState) -> Result<(), String> {
    let key = selected_collision_tab_col_key(app)?;
    stage_collision_tab_col_replacement(app, &key)?;
    app.status_message = format!("Staged COL replacement for {key}");
    Ok(())
}

pub(crate) fn set_selected_collision_tab_vertex_position_live(
    app: &mut AppState,
    world_position: Vec3,
) -> Result<(), String> {
    let selected = app
        .selected_col_face
        .ok_or_else(|| "Pick a collision face first".to_string())?;
    let placement = app
        .placements
        .get(selected.placement)
        .ok_or_else(|| "Selected collision placement no longer exists".to_string())?
        .clone();
    let key = element_collision_key(app, &placement);
    let inv = placement_matrix(&placement).inverse();
    let local = from_mq(inv.transform_point3(world_position));
    let mesh = app
        .collisions
        .get_mut(&key)
        .ok_or_else(|| "Selected element has no parsed COL mesh".to_string())?;
    let face = mesh
        .faces
        .get(selected.face)
        .ok_or_else(|| "Selected collision face no longer exists".to_string())?;
    let vertex_idx = collision_selected_vertex_index_from_face(face, app.selected_col_vertex);
    let vertex = mesh
        .vertices
        .get_mut(vertex_idx)
        .ok_or_else(|| "Selected collision vertex no longer exists".to_string())?;
    *vertex = local;
    mesh.bounds = bounds_from_vertices(&mesh.vertices);
    invalidate_collision_render_cache(app, &key);
    app.status_message = format!("Moved COL vertex {vertex_idx}");
    Ok(())
}

pub(crate) fn set_selected_collision_tab_vertex_position(
    app: &mut AppState,
    world_position: Vec3,
) -> Result<(), String> {
    set_selected_collision_tab_vertex_position_live(app, world_position)?;
    stage_selected_collision_tab_col(app)?;
    Ok(())
}

pub(super) fn selected_col_vertex_index(col: &EditingColState) -> Option<usize> {
    if col.selected_primitive.is_some() {
        return None;
    }
    let face = col.mesh.faces.get(col.selected_face)?;
    let vertex = match col.selected_vertex % 3 {
        0 => face.a,
        1 => face.b,
        _ => face.c,
    };
    Some(vertex as usize).filter(|idx| *idx < col.mesh.vertices.len())
}

pub(super) fn col_selected_vertex_set(col: &EditingColState) -> BTreeSet<usize> {
    let mut selected = col
        .selected_vertices
        .iter()
        .copied()
        .filter(|idx| *idx < col.mesh.vertices.len())
        .collect::<BTreeSet<_>>();
    if selected.is_empty() && col.select_mode == EditingSelectMode::Face {
        for face_idx in &col.selected_faces {
            if let Some(face) = col.mesh.faces.get(*face_idx) {
                selected.insert(face.a as usize);
                selected.insert(face.b as usize);
                selected.insert(face.c as usize);
            }
        }
    }
    if selected.is_empty() {
        for (a, b) in col_selected_edge_set(col) {
            selected.insert(a);
            selected.insert(b);
        }
    }
    if selected.is_empty() {
        if let Some(vertex) = selected_col_vertex_index(col) {
            selected.insert(vertex);
        }
    }
    selected
}

pub(super) fn col_explicit_selected_vertex_set(col: &EditingColState) -> BTreeSet<usize> {
    col.selected_vertices
        .iter()
        .copied()
        .filter(|idx| *idx < col.mesh.vertices.len())
        .collect()
}

pub(super) fn col_selected_face_set(col: &EditingColState) -> BTreeSet<usize> {
    let mut selected = col
        .selected_faces
        .iter()
        .copied()
        .filter(|idx| *idx < col.mesh.faces.len())
        .collect::<BTreeSet<_>>();
    if col.selected_primitive.is_none() && col.selected_face < col.mesh.faces.len() {
        selected.insert(col.selected_face);
    }
    selected
}

pub(super) fn col_face_indices_with_material(
    mesh: &CollisionMesh,
    material: u8,
) -> BTreeSet<usize> {
    mesh.faces
        .iter()
        .enumerate()
        .filter_map(|(idx, face)| (face.material == material).then_some(idx))
        .collect()
}

pub(super) fn col_vertex_indices_with_material(
    mesh: &CollisionMesh,
    material: u8,
) -> BTreeSet<usize> {
    mesh.faces
        .iter()
        .filter(|face| face.material == material)
        .flat_map(|face| [face.a as usize, face.b as usize, face.c as usize])
        .filter(|idx| *idx < mesh.vertices.len())
        .collect()
}

pub(crate) fn editing_select_all_with_selected_col_material(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    if col.selected_primitive.is_some() {
        return false;
    }
    let Some(material) = col
        .mesh
        .faces
        .get(col.selected_face)
        .map(|face| face.material)
    else {
        return false;
    };

    col.selected_primitive = None;
    col.selected_edges.clear();
    match col.select_mode {
        EditingSelectMode::Face => {
            col.selected_faces = col_face_indices_with_material(&col.mesh, material)
                .into_iter()
                .filter(|face| col_generated_primitive_for_face(col, *face).is_none())
                .collect();
            col.selected_vertices.clear();
            let count = col.selected_faces.len();
            app.status_message = format!(
                "Selected {count} COL face(s) with material {}",
                col_material_label(material)
            );
        }
        EditingSelectMode::Vertex => {
            col.selected_vertices = col_vertex_indices_with_material(&col.mesh, material)
                .into_iter()
                .filter(|vertex| col_generated_primitive_for_vertex(col, *vertex).is_none())
                .collect();
            col.selected_faces.clear();
            let count = col.selected_vertices.len();
            app.status_message = format!(
                "Selected {count} COL vertices on faces with material {}",
                col_material_label(material)
            );
        }
        EditingSelectMode::Edge => return false,
    }
    true
}

pub(super) fn col_clear_selection(col: &mut EditingColState) {
    col.selected_face = usize::MAX;
    col.selected_vertex = 0;
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.selected_vertices.clear();
    col.selected_primitive = None;
    col.hovered_face = None;
    col.hovered_vertex = None;
}

pub(super) fn swap_editing_col_mesh_layer(col: &mut EditingColState) {
    std::mem::swap(&mut col.mesh.vertices, &mut col.mesh.shadow_vertices);
    std::mem::swap(&mut col.mesh.faces, &mut col.mesh.shadow_faces);
    col.editing_shadow = !col.editing_shadow;
    col.mesh.bounds = if col.editing_shadow {
        bounds_from_vertices(&col.mesh.vertices)
    } else {
        collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes)
    };
    col.face_scroll = 0.0;
    col.primitive_scroll = 0.0;
    col_clear_selection(col);
    col.selected_face = 0;
}

pub(super) fn normalized_editing_col_mesh(col: &EditingColState) -> CollisionMesh {
    let mut mesh = col.mesh.clone();
    if col.editing_shadow {
        std::mem::swap(&mut mesh.vertices, &mut mesh.shadow_vertices);
        std::mem::swap(&mut mesh.faces, &mut mesh.shadow_faces);
    }
    if !mesh.vertices.is_empty()
        || !mesh.faces.is_empty()
        || !mesh.spheres.is_empty()
        || !mesh.boxes.is_empty()
    {
        mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
    }
    mesh
}

pub(crate) fn toggle_editing_col_shadow_layer(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    swap_editing_col_mesh_layer(col);
    app.col_box_face_drag = None;
    app.col_box_hovered_face = None;
    app.status_message = if col.editing_shadow {
        if col.mesh.faces.is_empty() {
            "Editing shadow mesh (empty); generate a closed skin or create faces manually"
                .to_string()
        } else {
            format!(
                "Editing shadow mesh: {} vertices, {} faces",
                col.mesh.vertices.len(),
                col.mesh.faces.len()
            )
        }
    } else {
        "Editing regular collision mesh".to_string()
    };
}

pub(super) fn col_set_single_face_selection(col: &mut EditingColState, face: usize) {
    col.selected_face = face.min(col.mesh.faces.len().saturating_sub(1));
    col.selected_faces.clear();
    if col.selected_face < col.mesh.faces.len() {
        col.selected_faces.insert(col.selected_face);
    }
    col.selected_primitive = None;
}

pub(super) fn col_toggle_face_selection(col: &mut EditingColState, face: usize) {
    if face >= col.mesh.faces.len() {
        return;
    }
    col.selected_face = face;
    col.selected_primitive = None;
    if !col.selected_faces.insert(face) {
        col.selected_faces.remove(&face);
        if col.selected_faces.is_empty() {
            col.selected_faces.insert(face);
        }
    }
}

pub(crate) fn set_selected_editing_col_vertex_position(
    app: &mut AppState,
    position: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    let selected = col_selected_vertex_set(col);
    if selected.is_empty() {
        return Err("Pick a COL vertex or edge first".to_string());
    }
    if col_vertices_touch_generated_primitive(col, selected.iter().copied()) {
        return Err(
            "Select the capsule or rotated box primitive to transform its generated vertices"
                .to_string(),
        );
    }
    let mut start = V3::default();
    let mut count = 0.0f32;
    for idx in &selected {
        if let Some(vertex) = col.mesh.vertices.get(*idx) {
            start.x += vertex.x;
            start.y += vertex.y;
            start.z += vertex.z;
            count += 1.0;
        }
    }
    if count <= 0.0 {
        return Err("Selected COL vertex no longer exists".to_string());
    }
    start.x /= count;
    start.y /= count;
    start.z /= count;
    let delta = V3 {
        x: position.x - start.x,
        y: position.y - start.y,
        z: position.z - start.z,
    };
    for idx in selected {
        if let Some(vertex) = col.mesh.vertices.get_mut(idx) {
            vertex.x += delta.x;
            vertex.y += delta.y;
            vertex.z += delta.z;
        }
    }
    refresh_editing_col_bounds(col);
    col.dirty = true;
    Ok(())
}

pub(crate) fn selected_editing_col_vertex_position(app: &AppState) -> Option<Vec3> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return None;
    };
    let selected = col_selected_vertex_set(col);
    if selected.is_empty() {
        return None;
    }
    let mut sum = Vec3::ZERO;
    let mut count = 0.0f32;
    for idx in selected {
        if let Some(vertex) = col.mesh.vertices.get(idx) {
            sum += to_mq(*vertex);
            count += 1.0;
        }
    }
    (count > 0.0).then_some(sum / count)
}

pub(super) const COL_CAPSULE_SIDES: usize = 16;
pub(super) const COL_CAPSULE_VERTEX_COUNT: usize = COL_CAPSULE_SIDES * 2 + 2;
pub(super) const COL_CAPSULE_FACE_COUNT: usize = COL_CAPSULE_SIDES * 4;
pub(super) const COL_CUBOID_VERTEX_COUNT: usize = 8;
pub(super) const COL_CUBOID_FACE_COUNT: usize = 12;

pub(super) fn cuboid_rotation_matrix(rotation: V3) -> Mat4 {
    Mat4::from_rotation_z(rotation.z.to_radians())
        * Mat4::from_rotation_y(rotation.y.to_radians())
        * Mat4::from_rotation_x(rotation.x.to_radians())
}

pub(super) fn cuboid_local_corners(half_extents: V3) -> [Vec3; COL_CUBOID_VERTEX_COUNT] {
    let half = to_mq(half_extents);
    [
        vec3(-half.x, -half.y, -half.z),
        vec3(half.x, -half.y, -half.z),
        vec3(half.x, half.y, -half.z),
        vec3(-half.x, half.y, -half.z),
        vec3(-half.x, -half.y, half.z),
        vec3(half.x, -half.y, half.z),
        vec3(half.x, half.y, half.z),
        vec3(-half.x, half.y, half.z),
    ]
}

pub(super) fn cuboid_triangle_indices() -> [[usize; 3]; COL_CUBOID_FACE_COUNT] {
    [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ]
}

pub(super) fn write_cuboid_artifacts(
    mesh: &mut CollisionMesh,
    cuboid: &mut CollisionCuboid,
) -> Result<(), String> {
    if cuboid.vertex_start + cuboid.vertex_count > mesh.vertices.len()
        || cuboid.face_start + cuboid.face_count > mesh.faces.len()
        || cuboid.vertex_count != COL_CUBOID_VERTEX_COUNT
        || cuboid.face_count != COL_CUBOID_FACE_COUNT
    {
        return Err("Rotated box mesh representation is missing".to_string());
    }
    cuboid.half_extents.x = cuboid.half_extents.x.abs().max(0.005);
    cuboid.half_extents.y = cuboid.half_extents.y.abs().max(0.005);
    cuboid.half_extents.z = cuboid.half_extents.z.abs().max(0.005);
    let center = to_mq(cuboid.center);
    let rotation = cuboid_rotation_matrix(cuboid.rotation);
    for (slot, local) in cuboid_local_corners(cuboid.half_extents)
        .into_iter()
        .enumerate()
    {
        mesh.vertices[cuboid.vertex_start + slot] =
            from_mq(center + rotation.transform_vector3(local));
    }
    for (slot, indices) in cuboid_triangle_indices().into_iter().enumerate() {
        mesh.faces[cuboid.face_start + slot] = capsule_generated_face(
            cuboid.vertex_start + indices[0],
            cuboid.vertex_start + indices[1],
            cuboid.vertex_start + indices[2],
            &cuboid.surface,
        );
    }
    Ok(())
}

pub(super) fn append_cuboid_artifacts(
    mesh: &mut CollisionMesh,
    center: V3,
    half_extents: V3,
    rotation: V3,
    surface: CollisionSurface,
) -> Result<CollisionCuboid, String> {
    if mesh.vertices.len() + COL_CUBOID_VERTEX_COUNT > u16::MAX as usize {
        return Err("Rotated box would exceed the COL 16-bit vertex limit".to_string());
    }
    if mesh.faces.len() + COL_CUBOID_FACE_COUNT > u16::MAX as usize {
        return Err("Rotated box would exceed the COL 16-bit face limit".to_string());
    }
    let vertex_start = mesh.vertices.len();
    mesh.vertices
        .resize(vertex_start + COL_CUBOID_VERTEX_COUNT, V3::default());
    let face_start = mesh.faces.len();
    mesh.faces
        .resize_with(face_start + COL_CUBOID_FACE_COUNT, || {
            capsule_generated_face(0, 0, 0, &surface)
        });
    let mut cuboid = CollisionCuboid {
        center,
        half_extents,
        rotation,
        surface,
        vertex_start,
        vertex_count: COL_CUBOID_VERTEX_COUNT,
        face_start,
        face_count: COL_CUBOID_FACE_COUNT,
    };
    write_cuboid_artifacts(mesh, &mut cuboid)?;
    Ok(cuboid)
}

pub(crate) fn valid_capsules_for_mesh(
    mesh: &mut CollisionMesh,
    capsules: Vec<CollisionCapsule>,
) -> Vec<CollisionCapsule> {
    let mut used_spheres = BTreeSet::new();
    let mut used_vertices = BTreeSet::new();
    let mut capsules = capsules
        .into_iter()
        .filter(|capsule| {
            let structurally_valid = capsule.vertex_count == COL_CAPSULE_VERTEX_COUNT
                && capsule.face_count == COL_CAPSULE_FACE_COUNT
                && capsule
                    .sphere_indices
                    .iter()
                    .all(|index| *index < mesh.spheres.len() && !used_spheres.contains(index))
                && (capsule.vertex_start..capsule.vertex_start + capsule.vertex_count)
                    .all(|index| index < mesh.vertices.len() && !used_vertices.contains(&index));
            if structurally_valid {
                used_spheres.extend(capsule.sphere_indices);
                used_vertices
                    .extend(capsule.vertex_start..capsule.vertex_start + capsule.vertex_count);
            }
            structurally_valid
        })
        .collect::<Vec<_>>();

    // COL face-group serialization may reorder triangle faces. Recover each
    // capsule cylinder by its dedicated vertex range, then append those faces
    // contiguously again so subsequent in-place edits remain bounded.
    let mut capsule_faces = vec![Vec::<CollisionFace>::new(); capsules.len()];
    let mut ordinary_faces = Vec::with_capacity(mesh.faces.len());
    for face in mesh.faces.drain(..) {
        let indices = [face.a as usize, face.b as usize, face.c as usize];
        let owner = capsules.iter().position(|capsule| {
            indices.iter().all(|index| {
                *index >= capsule.vertex_start
                    && *index < capsule.vertex_start + capsule.vertex_count
            })
        });
        if let Some(owner) = owner {
            capsule_faces[owner].push(face);
        } else {
            ordinary_faces.push(face);
        }
    }
    let mut valid = Vec::with_capacity(capsules.len());
    mesh.faces = ordinary_faces;
    for (mut capsule, faces) in capsules.drain(..).zip(capsule_faces) {
        if faces.len() != COL_CAPSULE_FACE_COUNT {
            mesh.faces.extend(faces);
            continue;
        }
        capsule.face_start = mesh.faces.len();
        capsule.face_count = faces.len();
        mesh.faces.extend(faces);
        valid.push(capsule);
    }
    valid
}

pub(crate) fn valid_cuboids_for_mesh(
    mesh: &mut CollisionMesh,
    cuboids: Vec<CollisionCuboid>,
) -> Vec<CollisionCuboid> {
    let mut used_vertices = BTreeSet::new();
    let mut cuboids = cuboids
        .into_iter()
        .filter(|cuboid| {
            let valid = cuboid.vertex_count == COL_CUBOID_VERTEX_COUNT
                && cuboid.face_count == COL_CUBOID_FACE_COUNT
                && (cuboid.vertex_start..cuboid.vertex_start + cuboid.vertex_count)
                    .all(|index| index < mesh.vertices.len() && !used_vertices.contains(&index));
            if valid {
                used_vertices
                    .extend(cuboid.vertex_start..cuboid.vertex_start + cuboid.vertex_count);
            }
            valid
        })
        .collect::<Vec<_>>();
    let mut cuboid_faces = vec![Vec::<CollisionFace>::new(); cuboids.len()];
    let mut ordinary_faces = Vec::with_capacity(mesh.faces.len());
    for face in mesh.faces.drain(..) {
        let indices = [face.a as usize, face.b as usize, face.c as usize];
        let owner = cuboids.iter().position(|cuboid| {
            indices.iter().all(|index| {
                *index >= cuboid.vertex_start && *index < cuboid.vertex_start + cuboid.vertex_count
            })
        });
        if let Some(owner) = owner {
            cuboid_faces[owner].push(face);
        } else {
            ordinary_faces.push(face);
        }
    }
    mesh.faces = ordinary_faces;
    let mut valid = Vec::with_capacity(cuboids.len());
    for (mut cuboid, faces) in cuboids.drain(..).zip(cuboid_faces) {
        if faces.len() != COL_CUBOID_FACE_COUNT {
            mesh.faces.extend(faces);
            continue;
        }
        cuboid.face_start = mesh.faces.len();
        cuboid.face_count = faces.len();
        mesh.faces.extend(faces);
        valid.push(cuboid);
    }
    valid
}

pub(crate) fn sync_generated_primitive_face_ranges(
    mesh: &CollisionMesh,
    capsules: &mut [CollisionCapsule],
    cuboids: &mut [CollisionCuboid],
) -> Result<(), String> {
    let sync_range = |vertex_start: usize,
                      vertex_count: usize,
                      expected_faces: usize|
     -> Result<usize, String> {
        let indices = mesh
            .faces
            .iter()
            .enumerate()
            .filter_map(|(face_index, face)| {
                [face.a as usize, face.b as usize, face.c as usize]
                    .iter()
                    .all(|index| *index >= vertex_start && *index < vertex_start + vertex_count)
                    .then_some(face_index)
            })
            .collect::<Vec<_>>();
        if indices.len() != expected_faces
            || indices
                .windows(2)
                .any(|pair| pair[1] != pair[0].saturating_add(1))
        {
            return Err("Generated primitive faces are missing or non-contiguous".to_string());
        }
        indices
            .first()
            .copied()
            .ok_or_else(|| "Generated primitive has no faces".to_string())
    };
    for capsule in capsules {
        capsule.face_start = sync_range(
            capsule.vertex_start,
            capsule.vertex_count,
            capsule.face_count,
        )?;
    }
    for cuboid in cuboids {
        cuboid.face_start =
            sync_range(cuboid.vertex_start, cuboid.vertex_count, cuboid.face_count)?;
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct AuditedCuboid {
    pub(super) faces: Vec<usize>,
    pub(super) vertices: Vec<usize>,
    pub(super) center: V3,
    pub(super) half_extents: V3,
    pub(super) rotation: V3,
    pub(super) surface: CollisionSurface,
    pub(super) axis_aligned: bool,
}

pub(super) fn canonical_plane_axis(mut axis: Vec3) -> Vec3 {
    let largest = if axis.x.abs() >= axis.y.abs() && axis.x.abs() >= axis.z.abs() {
        axis.x
    } else if axis.y.abs() >= axis.z.abs() {
        axis.y
    } else {
        axis.z
    };
    if largest < 0.0 {
        axis = -axis;
    }
    axis
}

pub(super) fn cuboid_euler_from_axes(x_axis: Vec3, y_axis: Vec3, z_axis: Vec3) -> V3 {
    let sy = (-x_axis.z).clamp(-1.0, 1.0);
    let y = sy.asin();
    let cy = y.cos();
    let (x, z) = if cy.abs() > 1.0e-5 {
        (y_axis.z.atan2(z_axis.z), x_axis.y.atan2(x_axis.x))
    } else {
        (0.0, (-y_axis.x).atan2(y_axis.y))
    };
    normalize_cuboid_rotation(V3 {
        x: x.to_degrees(),
        y: y.to_degrees(),
        z: z.to_degrees(),
    })
}

pub(super) fn audit_cuboid_component(
    mesh: &CollisionMesh,
    component: &[usize],
    vertex_faces: &[Vec<usize>],
) -> Option<AuditedCuboid> {
    if component.len() != COL_CUBOID_FACE_COUNT {
        return None;
    }
    let component_set = component.iter().copied().collect::<HashSet<_>>();
    let mut vertex_set = BTreeSet::new();
    let first = mesh.faces.get(component[0])?;
    for &face_index in component {
        let face = mesh.faces.get(face_index)?;
        if face.material != first.material || face.light != first.light {
            return None;
        }
        vertex_set.extend([face.a as usize, face.b as usize, face.c as usize]);
    }
    if vertex_set.len() != COL_CUBOID_VERTEX_COUNT
        || vertex_set.iter().any(|vertex| {
            vertex_faces
                .get(*vertex)
                .is_none_or(|faces| faces.iter().any(|face| !component_set.contains(face)))
        })
    {
        return None;
    }

    let mut component_edges = HashMap::<(u16, u16), usize>::new();
    let mut normal_groups = Vec::<(Vec3, usize)>::new();
    for &face_index in component {
        let face = &mesh.faces[face_index];
        for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
            *component_edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
        let a = to_mq(mesh.vertices[face.a as usize]);
        let b = to_mq(mesh.vertices[face.b as usize]);
        let c = to_mq(mesh.vertices[face.c as usize]);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        if normal.length_squared() < 0.99 {
            return None;
        }
        let normal = canonical_plane_axis(normal);
        if let Some((_, count)) = normal_groups
            .iter_mut()
            .find(|(axis, _)| axis.dot(normal) > 0.999)
        {
            *count += 1;
        } else {
            normal_groups.push((normal, 1));
        }
    }
    if component_edges.values().any(|count| *count != 2)
        || normal_groups.len() != 3
        || normal_groups.iter().any(|(_, count)| *count != 4)
    {
        return None;
    }
    let normals = [normal_groups[0].0, normal_groups[1].0, normal_groups[2].0];
    if normals[0].dot(normals[1]).abs() > 0.002
        || normals[0].dot(normals[2]).abs() > 0.002
        || normals[1].dot(normals[2]).abs() > 0.002
    {
        return None;
    }

    let world = [Vec3::X, Vec3::Y, Vec3::Z];
    let permutations = [
        [0usize, 1usize, 2usize],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let assignment = permutations.into_iter().max_by(|a, b| {
        let score = |permutation: &[usize; 3]| {
            (0..3)
                .map(|axis| normals[permutation[axis]].dot(world[axis]).abs())
                .sum::<f32>()
        };
        score(a).total_cmp(&score(b))
    })?;
    let mut axes = [
        normals[assignment[0]],
        normals[assignment[1]],
        normals[assignment[2]],
    ];
    for axis in 0..3 {
        if axes[axis].dot(world[axis]) < 0.0 {
            axes[axis] = -axes[axis];
        }
    }
    if axes[0].cross(axes[1]).dot(axes[2]) < 0.0 {
        axes[2] = -axes[2];
    }

    let vertices = vertex_set.into_iter().collect::<Vec<_>>();
    let center = vertices
        .iter()
        .map(|index| to_mq(mesh.vertices[*index]))
        .fold(Vec3::ZERO, |sum, point| sum + point)
        / vertices.len() as f32;
    let mut half = Vec3::ZERO;
    for index in &vertices {
        let point = to_mq(mesh.vertices[*index]) - center;
        half.x = half.x.max(point.dot(axes[0]).abs());
        half.y = half.y.max(point.dot(axes[1]).abs());
        half.z = half.z.max(point.dot(axes[2]).abs());
    }
    if half.min_element() <= 0.0001 {
        return None;
    }
    let tolerance = half.max_element() * 0.002 + 0.0002;
    for index in &vertices {
        let point = to_mq(mesh.vertices[*index]) - center;
        for axis in 0..3 {
            if (point.dot(axes[axis]).abs() - half[axis]).abs() > tolerance {
                return None;
            }
        }
    }
    let rotation = cuboid_euler_from_axes(axes[0], axes[1], axes[2]);
    let axis_aligned =
        rotation.x.abs() < 0.01 && rotation.y.abs() < 0.01 && rotation.z.abs() < 0.01;
    Some(AuditedCuboid {
        faces: component.to_vec(),
        vertices,
        center: from_mq(center),
        half_extents: from_mq(half),
        rotation,
        surface: CollisionSurface {
            material: first.material,
            flags: 0,
            brightness: 0,
            light: first.light,
        },
        axis_aligned,
    })
}

pub(super) fn audit_collision_cuboids(
    mut mesh: CollisionMesh,
    mut capsules: Vec<CollisionCapsule>,
    mut cuboids: Vec<CollisionCuboid>,
) -> Result<CollisionCuboidAuditResult, String> {
    let excluded_ranges = capsules
        .iter()
        .map(|capsule| capsule.vertex_start..capsule.vertex_start + capsule.vertex_count)
        .chain(
            cuboids
                .iter()
                .map(|cuboid| cuboid.vertex_start..cuboid.vertex_start + cuboid.vertex_count),
        )
        .collect::<Vec<_>>();
    let eligible = mesh
        .faces
        .iter()
        .map(|face| {
            let indices = [face.a as usize, face.b as usize, face.c as usize];
            !excluded_ranges
                .iter()
                .any(|range| indices.iter().all(|index| range.contains(index)))
        })
        .collect::<Vec<_>>();
    let mut edge_faces = HashMap::<(u16, u16), Vec<usize>>::new();
    let mut vertex_faces = vec![Vec::<usize>::new(); mesh.vertices.len()];
    for (face_index, face) in mesh.faces.iter().enumerate() {
        for index in [face.a as usize, face.b as usize, face.c as usize] {
            if let Some(faces) = vertex_faces.get_mut(index) {
                faces.push(face_index);
            }
        }
        if !eligible[face_index] {
            continue;
        }
        for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
            edge_faces
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(face_index);
        }
    }
    let mut seen = vec![false; mesh.faces.len()];
    let mut audited = Vec::new();
    for start in 0..mesh.faces.len() {
        if !eligible[start] || seen[start] {
            continue;
        }
        let mut stack = vec![start];
        let mut component = Vec::new();
        seen[start] = true;
        while let Some(face_index) = stack.pop() {
            component.push(face_index);
            let face = &mesh.faces[face_index];
            for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
                if let Some(neighbors) = edge_faces.get(&(a.min(b), a.max(b))) {
                    for &neighbor in neighbors {
                        if eligible[neighbor] && !seen[neighbor] {
                            seen[neighbor] = true;
                            stack.push(neighbor);
                        }
                    }
                }
            }
        }
        if let Some(candidate) = audit_cuboid_component(&mesh, &component, &vertex_faces) {
            audited.push(candidate);
        }
    }
    if audited.is_empty() {
        return Ok(CollisionCuboidAuditResult {
            mesh,
            capsules,
            cuboids,
            native_boxes: 0,
            rotated_boxes: 0,
        });
    }

    let removed_faces = audited
        .iter()
        .flat_map(|candidate| candidate.faces.iter().copied())
        .collect::<HashSet<_>>();
    let removed_vertices = audited
        .iter()
        .flat_map(|candidate| candidate.vertices.iter().copied())
        .collect::<HashSet<_>>();
    let mut vertex_map = vec![None; mesh.vertices.len()];
    let mut vertices = Vec::with_capacity(mesh.vertices.len() - removed_vertices.len());
    for (old, vertex) in mesh.vertices.drain(..).enumerate() {
        if !removed_vertices.contains(&old) {
            vertex_map[old] = Some(vertices.len());
            vertices.push(vertex);
        }
    }
    let mut faces = Vec::with_capacity(mesh.faces.len() - removed_faces.len());
    for (face_index, mut face) in mesh.faces.drain(..).enumerate() {
        if removed_faces.contains(&face_index) {
            continue;
        }
        face.a = u16::try_from(
            vertex_map[face.a as usize]
                .ok_or("Cuboid audit encountered a retained face using a removed vertex")?,
        )
        .map_err(|_| "Cuboid audit vertex remap exceeded 16-bit indices")?;
        face.b = u16::try_from(
            vertex_map[face.b as usize]
                .ok_or("Cuboid audit encountered a retained face using a removed vertex")?,
        )
        .map_err(|_| "Cuboid audit vertex remap exceeded 16-bit indices")?;
        face.c = u16::try_from(
            vertex_map[face.c as usize]
                .ok_or("Cuboid audit encountered a retained face using a removed vertex")?,
        )
        .map_err(|_| "Cuboid audit vertex remap exceeded 16-bit indices")?;
        faces.push(face);
    }
    mesh.vertices = vertices;
    mesh.faces = faces;
    for capsule in &mut capsules {
        capsule.vertex_start = vertex_map
            .get(capsule.vertex_start)
            .and_then(|value| *value)
            .ok_or("Cuboid audit invalidated capsule vertex metadata")?;
    }
    for cuboid in &mut cuboids {
        cuboid.vertex_start = vertex_map
            .get(cuboid.vertex_start)
            .and_then(|value| *value)
            .ok_or("Cuboid audit invalidated rotated-box vertex metadata")?;
    }
    capsules = valid_capsules_for_mesh(&mut mesh, capsules);
    cuboids = valid_cuboids_for_mesh(&mut mesh, cuboids);
    sync_generated_primitive_face_ranges(&mesh, &mut capsules, &mut cuboids)?;

    let mut native_boxes = 0;
    let mut rotated_boxes = 0;
    for candidate in audited {
        if candidate.axis_aligned {
            let center = to_mq(candidate.center);
            let half = to_mq(candidate.half_extents);
            mesh.boxes.push(CollisionBox {
                min: from_mq(center - half),
                max: from_mq(center + half),
                surface: candidate.surface,
            });
            native_boxes += 1;
        } else {
            cuboids.push(append_cuboid_artifacts(
                &mut mesh,
                candidate.center,
                candidate.half_extents,
                candidate.rotation,
                candidate.surface,
            )?);
            rotated_boxes += 1;
        }
    }
    Ok(CollisionCuboidAuditResult {
        mesh,
        capsules,
        cuboids,
        native_boxes,
        rotated_boxes,
    })
}

pub(crate) fn start_editing_col_cuboid_audit(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return;
    };
    if col.editing_shadow {
        return;
    }
    let target_name = col.name.clone();
    let mesh = col.mesh.clone();
    let capsules = col.capsules.clone();
    let cuboids = col.cuboids.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| audit_collision_cuboids(mesh, capsules, cuboids))
            .unwrap_or_else(|_| Err("Collision cuboid audit worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.collision_cuboid_audit_job = Some(CollisionCuboidAuditJob { rx, target_name });
}

pub(crate) fn update_collision_cuboid_audit_job(app: &mut AppState) {
    let Some(job) = app.collision_cuboid_audit_job.take() else {
        return;
    };
    let result = match job.rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => {
            app.collision_cuboid_audit_job = Some(job);
            return;
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "Collision cuboid audit worker disconnected".to_string();
            return;
        }
    };
    let result = match result {
        Ok(result) => result,
        Err(error) => {
            app.status_message = format!("Could not audit collision cuboids: {error}");
            return;
        }
    };
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if !col.name.eq_ignore_ascii_case(&job.target_name) || col.dirty {
        return;
    }
    if result.native_boxes == 0 && result.rotated_boxes == 0 {
        return;
    }
    col.mesh = result.mesh;
    col.capsules = result.capsules;
    col.cuboids = result.cuboids;
    col.selected_primitive = None;
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.selected_vertices.clear();
    col.dirty = true;
    app.status_message = format!(
        "Cuboid audit recovered {} native and {} rotated editable box(es)",
        result.native_boxes, result.rotated_boxes
    );
}

pub(super) fn capsule_axis(capsule: &CollisionCapsule) -> Vec3 {
    let delta = to_mq(capsule.end) - to_mq(capsule.start);
    if delta.length_squared() > 1.0e-8 {
        delta.normalize()
    } else {
        Vec3::Z
    }
}

pub(super) fn capsule_generated_face(
    a: usize,
    b: usize,
    c: usize,
    surface: &CollisionSurface,
) -> CollisionFace {
    CollisionFace {
        a: a as u16,
        b: b as u16,
        c: c as u16,
        material: surface.material,
        light: surface.light,
        img_path: PathBuf::new(),
        material_file_offset: 0,
        light_file_offset: 0,
    }
}

pub(super) fn write_capsule_artifacts(
    mesh: &mut CollisionMesh,
    capsule: &mut CollisionCapsule,
) -> Result<(), String> {
    if capsule
        .sphere_indices
        .iter()
        .any(|index| *index >= mesh.spheres.len())
    {
        return Err("Capsule sphere representation is missing".to_string());
    }
    if capsule.vertex_start + capsule.vertex_count > mesh.vertices.len()
        || capsule.face_start + capsule.face_count > mesh.faces.len()
        || capsule.vertex_count != COL_CAPSULE_VERTEX_COUNT
        || capsule.face_count != COL_CAPSULE_FACE_COUNT
    {
        return Err("Capsule cylinder representation is missing".to_string());
    }
    capsule.radius = capsule.radius.abs().max(0.001);
    for (sphere_index, center) in capsule
        .sphere_indices
        .into_iter()
        .zip([capsule.start, capsule.end])
    {
        mesh.spheres[sphere_index] = CollisionSphere {
            center,
            radius: capsule.radius,
            surface: capsule.surface.clone(),
        };
    }

    let axis = capsule_axis(capsule);
    let helper = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
    let right = axis.cross(helper).normalize_or_zero();
    let up = right.cross(axis).normalize_or_zero();
    let radius = capsule.radius;
    let (ring_start, ring_end) = if capsule.round_edges {
        (to_mq(capsule.start), to_mq(capsule.end))
    } else {
        (
            to_mq(capsule.start) - axis * radius,
            to_mq(capsule.end) + axis * radius,
        )
    };
    for side in 0..COL_CAPSULE_SIDES {
        let angle = side as f32 / COL_CAPSULE_SIDES as f32 * std::f32::consts::TAU;
        let radial = (right * angle.cos() + up * angle.sin()) * radius;
        mesh.vertices[capsule.vertex_start + side] = from_mq(ring_start + radial);
        mesh.vertices[capsule.vertex_start + COL_CAPSULE_SIDES + side] = from_mq(ring_end + radial);
    }
    mesh.vertices[capsule.vertex_start + COL_CAPSULE_SIDES * 2] = from_mq(ring_start);
    mesh.vertices[capsule.vertex_start + COL_CAPSULE_SIDES * 2 + 1] = from_mq(ring_end);

    let mut output = capsule.face_start;
    let vertex = capsule.vertex_start;
    let start_center = vertex + COL_CAPSULE_SIDES * 2;
    let end_center = start_center + 1;
    for side in 0..COL_CAPSULE_SIDES {
        let next = (side + 1) % COL_CAPSULE_SIDES;
        let a = vertex + side;
        let b = vertex + next;
        let c = vertex + COL_CAPSULE_SIDES + next;
        let d = vertex + COL_CAPSULE_SIDES + side;
        for (fa, fb, fc) in [
            (a, c, b),
            (a, d, c),
            (start_center, b, a),
            (end_center, d, c),
        ] {
            mesh.faces[output] = capsule_generated_face(fa, fb, fc, &capsule.surface);
            output += 1;
        }
    }
    Ok(())
}

pub(super) fn append_capsule_artifacts(
    mesh: &mut CollisionMesh,
    start: V3,
    end: V3,
    radius: f32,
    round_edges: bool,
    surface: CollisionSurface,
) -> Result<CollisionCapsule, String> {
    if mesh.vertices.len() + COL_CAPSULE_VERTEX_COUNT > u16::MAX as usize {
        return Err("Capsule would exceed the COL 16-bit vertex limit".to_string());
    }
    if mesh.faces.len() + COL_CAPSULE_FACE_COUNT > u16::MAX as usize {
        return Err("Capsule would exceed the COL 16-bit face limit".to_string());
    }
    let sphere_start = mesh.spheres.len();
    mesh.spheres.extend([
        CollisionSphere {
            center: start,
            radius,
            surface: surface.clone(),
        },
        CollisionSphere {
            center: end,
            radius,
            surface: surface.clone(),
        },
    ]);
    let vertex_start = mesh.vertices.len();
    mesh.vertices
        .resize(vertex_start + COL_CAPSULE_VERTEX_COUNT, V3::default());
    let face_start = mesh.faces.len();
    mesh.faces
        .resize_with(face_start + COL_CAPSULE_FACE_COUNT, || {
            capsule_generated_face(0, 0, 0, &surface)
        });
    let mut capsule = CollisionCapsule {
        start,
        end,
        radius,
        round_edges,
        surface,
        sphere_indices: [sphere_start, sphere_start + 1],
        vertex_start,
        vertex_count: COL_CAPSULE_VERTEX_COUNT,
        face_start,
        face_count: COL_CAPSULE_FACE_COUNT,
    };
    write_capsule_artifacts(mesh, &mut capsule)?;
    Ok(capsule)
}

pub(super) fn refresh_capsule_artifacts(
    col: &mut EditingColState,
    capsule_index: usize,
) -> Result<(), String> {
    let capsules = valid_capsules_for_mesh(&mut col.mesh, col.capsules.clone());
    if capsules.len() != col.capsules.len() {
        return Err("Capsule metadata no longer matches its generated COL geometry".to_string());
    }
    col.capsules = capsules;
    sync_generated_primitive_face_ranges(&col.mesh, &mut col.capsules, &mut col.cuboids)?;
    let capsule = col
        .capsules
        .get_mut(capsule_index)
        .ok_or_else(|| "Selected COL capsule no longer exists".to_string())?;
    write_capsule_artifacts(&mut col.mesh, capsule)?;
    refresh_editing_col_bounds(col);
    Ok(())
}

pub(super) fn refresh_cuboid_artifacts(
    col: &mut EditingColState,
    cuboid_index: usize,
) -> Result<(), String> {
    let cuboids = valid_cuboids_for_mesh(&mut col.mesh, col.cuboids.clone());
    if cuboids.len() != col.cuboids.len() {
        return Err(
            "Rotated box metadata no longer matches its six-plane COL geometry".to_string(),
        );
    }
    col.cuboids = cuboids;
    sync_generated_primitive_face_ranges(&col.mesh, &mut col.capsules, &mut col.cuboids)?;
    let cuboid = col
        .cuboids
        .get_mut(cuboid_index)
        .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
    write_cuboid_artifacts(&mut col.mesh, cuboid)?;
    refresh_editing_col_bounds(col);
    Ok(())
}

pub(crate) fn selected_editing_col_primitive_position(app: &AppState) -> Option<Vec3> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return None;
    };
    let selected = col.selected_primitive?;
    match selected.kind {
        CollisionPrimitiveKind::Sphere => col
            .mesh
            .spheres
            .get(selected.index)
            .map(|sphere| to_mq(sphere.center)),
        CollisionPrimitiveKind::Box => col.mesh.boxes.get(selected.index).map(|col_box| {
            to_mq(V3 {
                x: (col_box.min.x + col_box.max.x) * 0.5,
                y: (col_box.min.y + col_box.max.y) * 0.5,
                z: (col_box.min.z + col_box.max.z) * 0.5,
            })
        }),
        CollisionPrimitiveKind::Cuboid => col
            .cuboids
            .get(selected.index)
            .map(|cuboid| to_mq(cuboid.center)),
        CollisionPrimitiveKind::Capsule => col
            .capsules
            .get(selected.index)
            .map(|capsule| (to_mq(capsule.start) + to_mq(capsule.end)) * 0.5),
    }
}

pub(crate) fn set_selected_editing_col_primitive_position(
    app: &mut AppState,
    position: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    let selected = col
        .selected_primitive
        .ok_or_else(|| "Select a COL sphere, box, or capsule first".to_string())?;
    match selected.kind {
        CollisionPrimitiveKind::Sphere => {
            let sphere = col
                .mesh
                .spheres
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL sphere no longer exists".to_string())?;
            sphere.center = position;
        }
        CollisionPrimitiveKind::Box => {
            let col_box = col
                .mesh
                .boxes
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL box no longer exists".to_string())?;
            let center = V3 {
                x: (col_box.min.x + col_box.max.x) * 0.5,
                y: (col_box.min.y + col_box.max.y) * 0.5,
                z: (col_box.min.z + col_box.max.z) * 0.5,
            };
            let delta = V3 {
                x: position.x - center.x,
                y: position.y - center.y,
                z: position.z - center.z,
            };
            col_box.min.x += delta.x;
            col_box.min.y += delta.y;
            col_box.min.z += delta.z;
            col_box.max.x += delta.x;
            col_box.max.y += delta.y;
            col_box.max.z += delta.z;
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboid = col
                .cuboids
                .get_mut(selected.index)
                .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
            cuboid.center = position;
            refresh_cuboid_artifacts(col, selected.index)?;
        }
        CollisionPrimitiveKind::Capsule => {
            let capsule = col
                .capsules
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL capsule no longer exists".to_string())?;
            let center = (to_mq(capsule.start) + to_mq(capsule.end)) * 0.5;
            let delta = to_mq(position) - center;
            capsule.start = from_mq(to_mq(capsule.start) + delta);
            capsule.end = from_mq(to_mq(capsule.end) + delta);
            refresh_capsule_artifacts(col, selected.index)?;
        }
    }
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    Ok(())
}

pub(crate) fn set_selected_editing_col_capsule_orientation(
    app: &mut AppState,
    center: V3,
    half_axis: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    let selected = col
        .selected_primitive
        .filter(|selected| selected.kind == CollisionPrimitiveKind::Capsule)
        .ok_or_else(|| "Select a COL capsule first".to_string())?;
    let capsule = col
        .capsules
        .get_mut(selected.index)
        .ok_or_else(|| "Selected COL capsule no longer exists".to_string())?;
    let half_axis = to_mq(half_axis);
    if half_axis.length_squared() <= 1.0e-8 {
        return Err("Capsule length must be greater than zero".to_string());
    }
    let center = to_mq(center);
    capsule.start = from_mq(center - half_axis);
    capsule.end = from_mq(center + half_axis);
    refresh_capsule_artifacts(col, selected.index)?;
    col.dirty = true;
    Ok(())
}

pub(super) fn normalize_cuboid_rotation(mut rotation: V3) -> V3 {
    let normalize = |value: f32| {
        let mut value = (value + 180.0).rem_euclid(360.0) - 180.0;
        if value.abs() < 0.0005 {
            value = 0.0;
        }
        value
    };
    rotation.x = normalize(rotation.x);
    rotation.y = normalize(rotation.y);
    rotation.z = normalize(rotation.z);
    rotation
}

pub(super) fn remove_generated_mesh_range(
    mesh: &mut CollisionMesh,
    vertex_start: usize,
    vertex_count: usize,
    face_start: usize,
    face_count: usize,
) {
    let vertex_end = vertex_start.saturating_add(vertex_count);
    let face_end = face_start.saturating_add(face_count);
    let mut remap = vec![usize::MAX; mesh.vertices.len()];
    let mut vertices = Vec::with_capacity(mesh.vertices.len().saturating_sub(vertex_count));
    for (old, vertex) in mesh.vertices.iter().copied().enumerate() {
        if old < vertex_start || old >= vertex_end {
            remap[old] = vertices.len();
            vertices.push(vertex);
        }
    }
    let mut faces = Vec::with_capacity(mesh.faces.len().saturating_sub(face_count));
    for (index, face) in mesh.faces.iter().enumerate() {
        if index >= face_start && index < face_end {
            continue;
        }
        let mapped = [
            remap.get(face.a as usize).copied().unwrap_or(usize::MAX),
            remap.get(face.b as usize).copied().unwrap_or(usize::MAX),
            remap.get(face.c as usize).copied().unwrap_or(usize::MAX),
        ];
        if mapped.iter().any(|index| *index == usize::MAX) {
            continue;
        }
        let mut face = face.clone();
        face.a = mapped[0] as u16;
        face.b = mapped[1] as u16;
        face.c = mapped[2] as u16;
        faces.push(face);
    }
    mesh.vertices = vertices;
    mesh.faces = faces;
}

pub(crate) fn selected_editing_col_primitive_rotation(app: &AppState) -> Option<V3> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return None;
    };
    let selected = col.selected_primitive?;
    match selected.kind {
        CollisionPrimitiveKind::Box => Some(V3::default()),
        CollisionPrimitiveKind::Cuboid => col
            .cuboids
            .get(selected.index)
            .map(|cuboid| cuboid.rotation),
        _ => None,
    }
}

pub(crate) fn set_selected_editing_col_box_rotation(
    app: &mut AppState,
    rotation: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    let selected = col
        .selected_primitive
        .ok_or_else(|| "Select a COL box first".to_string())?;
    let rotation = normalize_cuboid_rotation(rotation);
    let zero = rotation == V3::default();
    match selected.kind {
        CollisionPrimitiveKind::Box => {
            if zero {
                return Ok(());
            }
            let col_box = col
                .mesh
                .boxes
                .get(selected.index)
                .cloned()
                .ok_or_else(|| "Selected COL box no longer exists".to_string())?;
            let center = V3 {
                x: (col_box.min.x + col_box.max.x) * 0.5,
                y: (col_box.min.y + col_box.max.y) * 0.5,
                z: (col_box.min.z + col_box.max.z) * 0.5,
            };
            let half_extents = V3 {
                x: (col_box.max.x - col_box.min.x).abs() * 0.5,
                y: (col_box.max.y - col_box.min.y).abs() * 0.5,
                z: (col_box.max.z - col_box.min.z).abs() * 0.5,
            };
            let cuboid = append_cuboid_artifacts(
                &mut col.mesh,
                center,
                half_extents,
                rotation,
                col_box.surface,
            )?;
            col.mesh.boxes.remove(selected.index);
            col.cuboids.push(cuboid);
            col.selected_primitive = Some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Cuboid,
                index: col.cuboids.len() - 1,
            });
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboids = valid_cuboids_for_mesh(&mut col.mesh, col.cuboids.clone());
            if cuboids.len() != col.cuboids.len() {
                return Err(
                    "Rotated box metadata no longer matches its six-plane geometry".to_string(),
                );
            }
            col.cuboids = cuboids;
            sync_generated_primitive_face_ranges(&col.mesh, &mut col.capsules, &mut col.cuboids)?;
            if zero {
                let cuboid = col
                    .cuboids
                    .get(selected.index)
                    .cloned()
                    .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
                remove_generated_mesh_range(
                    &mut col.mesh,
                    cuboid.vertex_start,
                    cuboid.vertex_count,
                    cuboid.face_start,
                    cuboid.face_count,
                );
                col.cuboids.remove(selected.index);
                for other in &mut col.cuboids {
                    if other.vertex_start > cuboid.vertex_start {
                        other.vertex_start -= cuboid.vertex_count;
                    }
                }
                for capsule in &mut col.capsules {
                    if capsule.vertex_start > cuboid.vertex_start {
                        capsule.vertex_start -= cuboid.vertex_count;
                    }
                }
                sync_generated_primitive_face_ranges(
                    &col.mesh,
                    &mut col.capsules,
                    &mut col.cuboids,
                )?;
                let half = cuboid.half_extents;
                col.mesh.boxes.push(CollisionBox {
                    min: V3 {
                        x: cuboid.center.x - half.x,
                        y: cuboid.center.y - half.y,
                        z: cuboid.center.z - half.z,
                    },
                    max: V3 {
                        x: cuboid.center.x + half.x,
                        y: cuboid.center.y + half.y,
                        z: cuboid.center.z + half.z,
                    },
                    surface: cuboid.surface,
                });
                col.selected_primitive = Some(CollisionPrimitiveSelection {
                    kind: CollisionPrimitiveKind::Box,
                    index: col.mesh.boxes.len() - 1,
                });
            } else {
                let cuboid = col
                    .cuboids
                    .get_mut(selected.index)
                    .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
                cuboid.rotation = rotation;
                refresh_cuboid_artifacts(col, selected.index)?;
            }
        }
        _ => return Err("Select a COL box first".to_string()),
    }
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    Ok(())
}

pub(crate) fn resize_editing_col_box_primitive(
    app: &mut AppState,
    primitive: CollisionPrimitiveSelection,
    center: V3,
    half_extents: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    match primitive.kind {
        CollisionPrimitiveKind::Box => {
            let col_box = col
                .mesh
                .boxes
                .get_mut(primitive.index)
                .ok_or_else(|| "Selected COL box no longer exists".to_string())?;
            col_box.min = V3 {
                x: center.x - half_extents.x,
                y: center.y - half_extents.y,
                z: center.z - half_extents.z,
            };
            col_box.max = V3 {
                x: center.x + half_extents.x,
                y: center.y + half_extents.y,
                z: center.z + half_extents.z,
            };
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboid = col
                .cuboids
                .get_mut(primitive.index)
                .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
            cuboid.center = center;
            cuboid.half_extents = half_extents;
            refresh_cuboid_artifacts(col, primitive.index)?;
        }
        _ => return Err("Select a COL box face first".to_string()),
    }
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    Ok(())
}

pub(crate) fn selected_editing_col_primitive_size(app: &AppState) -> Option<V3> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return None;
    };
    let selected = col.selected_primitive?;
    match selected.kind {
        CollisionPrimitiveKind::Sphere => col.mesh.spheres.get(selected.index).map(|sphere| V3 {
            x: sphere.radius,
            y: sphere.radius,
            z: sphere.radius,
        }),
        CollisionPrimitiveKind::Box => col.mesh.boxes.get(selected.index).map(|col_box| V3 {
            x: (col_box.max.x - col_box.min.x).abs(),
            y: (col_box.max.y - col_box.min.y).abs(),
            z: (col_box.max.z - col_box.min.z).abs(),
        }),
        CollisionPrimitiveKind::Cuboid => col.cuboids.get(selected.index).map(|cuboid| V3 {
            x: cuboid.half_extents.x * 2.0,
            y: cuboid.half_extents.y * 2.0,
            z: cuboid.half_extents.z * 2.0,
        }),
        CollisionPrimitiveKind::Capsule => col.capsules.get(selected.index).map(|capsule| V3 {
            x: capsule.radius,
            y: capsule.radius,
            z: (to_mq(capsule.end) - to_mq(capsule.start)).length(),
        }),
    }
}

pub(crate) fn set_selected_editing_col_primitive_size(
    app: &mut AppState,
    size: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return Err("Open a COL in Editing first".to_string());
    };
    let selected = col
        .selected_primitive
        .ok_or_else(|| "Select a COL sphere, box, or capsule first".to_string())?;
    match selected.kind {
        CollisionPrimitiveKind::Sphere => {
            let sphere = col
                .mesh
                .spheres
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL sphere no longer exists".to_string())?;
            sphere.radius = size.x.abs().max(0.001);
        }
        CollisionPrimitiveKind::Box => {
            let col_box = col
                .mesh
                .boxes
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL box no longer exists".to_string())?;
            let center = V3 {
                x: (col_box.min.x + col_box.max.x) * 0.5,
                y: (col_box.min.y + col_box.max.y) * 0.5,
                z: (col_box.min.z + col_box.max.z) * 0.5,
            };
            let half = V3 {
                x: size.x.abs().max(0.001) * 0.5,
                y: size.y.abs().max(0.001) * 0.5,
                z: size.z.abs().max(0.001) * 0.5,
            };
            col_box.min = V3 {
                x: center.x - half.x,
                y: center.y - half.y,
                z: center.z - half.z,
            };
            col_box.max = V3 {
                x: center.x + half.x,
                y: center.y + half.y,
                z: center.z + half.z,
            };
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboid = col
                .cuboids
                .get_mut(selected.index)
                .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
            cuboid.half_extents = V3 {
                x: size.x.abs().max(0.01) * 0.5,
                y: size.y.abs().max(0.01) * 0.5,
                z: size.z.abs().max(0.01) * 0.5,
            };
            refresh_cuboid_artifacts(col, selected.index)?;
        }
        CollisionPrimitiveKind::Capsule => {
            let capsule = col
                .capsules
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL capsule no longer exists".to_string())?;
            let center = (to_mq(capsule.start) + to_mq(capsule.end)) * 0.5;
            let axis = capsule_axis(capsule);
            let half_length = size.z.abs().max(0.001) * 0.5;
            capsule.start = from_mq(center - axis * half_length);
            capsule.end = from_mq(center + axis * half_length);
            capsule.radius = size.x.abs().max(0.001);
            refresh_capsule_artifacts(col, selected.index)?;
        }
    }
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    Ok(())
}

pub(super) fn selected_col_primitive_surface_mut(
    col: &mut EditingColState,
) -> Option<&mut CollisionSurface> {
    let selected = col.selected_primitive?;
    match selected.kind {
        CollisionPrimitiveKind::Sphere => col
            .mesh
            .spheres
            .get_mut(selected.index)
            .map(|sphere| &mut sphere.surface),
        CollisionPrimitiveKind::Box => col
            .mesh
            .boxes
            .get_mut(selected.index)
            .map(|col_box| &mut col_box.surface),
        CollisionPrimitiveKind::Cuboid => col
            .cuboids
            .get_mut(selected.index)
            .map(|cuboid| &mut cuboid.surface),
        CollisionPrimitiveKind::Capsule => col
            .capsules
            .get_mut(selected.index)
            .map(|capsule| &mut capsule.surface),
    }
}

pub(crate) fn set_selected_editing_col_material(app: &mut AppState, material: u8) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let capsule_index = col
        .selected_primitive
        .filter(|selected| selected.kind == CollisionPrimitiveKind::Capsule)
        .map(|selected| selected.index);
    let cuboid_index = col
        .selected_primitive
        .filter(|selected| selected.kind == CollisionPrimitiveKind::Cuboid)
        .map(|selected| selected.index);
    if let Some(surface) = selected_col_primitive_surface_mut(col) {
        surface.material = material;
        if let Some(index) = capsule_index
            && let Err(err) = refresh_capsule_artifacts(col, index)
        {
            app.status_message = err;
            return false;
        }
        if let Some(index) = cuboid_index
            && let Err(err) = refresh_cuboid_artifacts(col, index)
        {
            app.status_message = err;
            return false;
        }
        col.dirty = true;
        app.status_message = format!(
            "Editing COL primitive material set to {}",
            col_material_label(material)
        );
        return true;
    }
    let selected = col_selected_face_set(col);
    if selected.is_empty() {
        return false;
    }
    if col_faces_touch_generated_primitive(col, selected.iter().copied()) {
        app.status_message =
            "Select the capsule or rotated box primitive to edit its surface".to_string();
        return false;
    }
    for face_idx in &selected {
        if let Some(face) = col.mesh.faces.get_mut(*face_idx) {
            face.material = material;
        }
    }
    col.dirty = true;
    app.status_message = format!(
        "Editing COL material set to {} on {} face(s)",
        col_material_label(material),
        selected.len()
    );
    true
}

pub(crate) fn set_selected_editing_col_light(app: &mut AppState, light: u8) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let capsule_index = col
        .selected_primitive
        .filter(|selected| selected.kind == CollisionPrimitiveKind::Capsule)
        .map(|selected| selected.index);
    let cuboid_index = col
        .selected_primitive
        .filter(|selected| selected.kind == CollisionPrimitiveKind::Cuboid)
        .map(|selected| selected.index);
    if let Some(surface) = selected_col_primitive_surface_mut(col) {
        surface.light = light;
        if let Some(index) = capsule_index
            && let Err(err) = refresh_capsule_artifacts(col, index)
        {
            app.status_message = err;
            return false;
        }
        if let Some(index) = cuboid_index
            && let Err(err) = refresh_cuboid_artifacts(col, index)
        {
            app.status_message = err;
            return false;
        }
        col.dirty = true;
        app.status_message = format!("Editing COL primitive light set to {light}");
        return true;
    }
    let selected = col_selected_face_set(col);
    if selected.is_empty() {
        return false;
    }
    if col_faces_touch_generated_primitive(col, selected.iter().copied()) {
        app.status_message =
            "Select the capsule or rotated box primitive to edit its surface".to_string();
        return false;
    }
    for face_idx in &selected {
        if let Some(face) = col.mesh.faces.get_mut(*face_idx) {
            face.light = light;
        }
    }
    col.dirty = true;
    app.status_message = format!(
        "Editing COL light set to {light} on {} face(s)",
        selected.len()
    );
    true
}

pub(super) fn selected_col_surface(col: &EditingColState) -> CollisionSurface {
    col.mesh
        .faces
        .get(col.selected_face)
        .map(|face| CollisionSurface {
            material: face.material,
            flags: 0,
            brightness: 0,
            light: face.light,
        })
        .or_else(|| {
            col.mesh
                .spheres
                .first()
                .map(|sphere| sphere.surface.clone())
        })
        .or_else(|| {
            col.mesh
                .boxes
                .first()
                .map(|col_box| col_box.surface.clone())
        })
        .unwrap_or(CollisionSurface {
            material: 0,
            flags: 0,
            brightness: 0,
            light: 255,
        })
}

pub(super) fn selected_col_insert_center(col: &EditingColState) -> V3 {
    if let Some(face) = col.mesh.faces.get(col.selected_face) {
        let mut sum = Vec3::ZERO;
        let mut count = 0.0f32;
        for idx in [face.a, face.b, face.c] {
            if let Some(vertex) = col.mesh.vertices.get(idx as usize) {
                sum += to_mq(*vertex);
                count += 1.0;
            }
        }
        if count > 0.0 {
            return from_mq(sum / count);
        }
    }
    from_mq((col.mesh.bounds.min + col.mesh.bounds.max) * 0.5)
}

pub(crate) fn editing_add_col_sphere(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let center = selected_col_insert_center(col);
    let radius = ((col.mesh.bounds.max - col.mesh.bounds.min).length() * 0.05).clamp(0.25, 8.0);
    col.mesh.spheres.push(CollisionSphere {
        center,
        radius,
        surface: selected_col_surface(col),
    });
    col.selected_primitive = Some(CollisionPrimitiveSelection {
        kind: CollisionPrimitiveKind::Sphere,
        index: col.mesh.spheres.len() - 1,
    });
    col.selected_vertices.clear();
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    app.status_message = format!("Added COL sphere {}", col.mesh.spheres.len());
    true
}

pub(crate) fn editing_add_col_box(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let center = selected_col_insert_center(col);
    let size = ((col.mesh.bounds.max - col.mesh.bounds.min).length() * 0.04).clamp(0.25, 8.0);
    let half = V3 {
        x: size,
        y: size,
        z: size,
    };
    col.mesh.boxes.push(CollisionBox {
        min: V3 {
            x: center.x - half.x,
            y: center.y - half.y,
            z: center.z - half.z,
        },
        max: V3 {
            x: center.x + half.x,
            y: center.y + half.y,
            z: center.z + half.z,
        },
        surface: selected_col_surface(col),
    });
    col.selected_primitive = Some(CollisionPrimitiveSelection {
        kind: CollisionPrimitiveKind::Box,
        index: col.mesh.boxes.len() - 1,
    });
    col.selected_vertices.clear();
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    app.status_message = format!("Added COL box {}", col.mesh.boxes.len());
    true
}

pub(super) fn fit_selected_col_box_to_bounds(
    col: &mut EditingColState,
    bounds: Bounds,
) -> Result<(), String> {
    let selected = col
        .selected_primitive
        .ok_or_else(|| "Select a COL box first".to_string())?;
    match selected.kind {
        CollisionPrimitiveKind::Box => {
            let col_box = col
                .mesh
                .boxes
                .get_mut(selected.index)
                .ok_or_else(|| "Selected COL box no longer exists".to_string())?;
            col_box.min = from_mq(bounds.min);
            col_box.max = from_mq(bounds.max);
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboid = col
                .cuboids
                .get_mut(selected.index)
                .ok_or_else(|| "Selected rotated COL box no longer exists".to_string())?;
            cuboid.center = from_mq((bounds.min + bounds.max) * 0.5);
            cuboid.half_extents = from_mq((bounds.max - bounds.min) * 0.5);
            cuboid.rotation = V3::default();
            refresh_cuboid_artifacts(col, selected.index)?;
        }
        _ => return Err("Select a COL box first".to_string()),
    }
    refresh_editing_col_bounds(col);
    col.dirty = true;
    Ok(())
}

pub(super) fn editing_fit_selected_col_box_to_object(app: &mut AppState) -> bool {
    let needs_overlay =
        app.editing.asset.as_ref().is_some_and(
            |asset| matches!(asset, EditingAsset::Col(col) if col.dff_overlay.is_none()),
        );
    if needs_overlay {
        refresh_editing_col_dff_overlay(app);
    }
    let Some((bounds, overlay_name)) = app.editing.asset.as_ref().and_then(|asset| {
        let EditingAsset::Col(col) = asset else {
            return None;
        };
        Some((
            col.dff_overlay.as_ref()?.bounds,
            col.dff_overlay_name.clone(),
        ))
    }) else {
        app.status_message =
            "No DFF object is paired with this COL. Pick a DFF overlay first.".to_string();
        return false;
    };
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    if let Err(error) = fit_selected_col_box_to_bounds(col, bounds) {
        app.status_message = error;
        return false;
    }
    app.status_message = format!(
        "Fit selected COL box to {} bounds",
        overlay_name.as_deref().unwrap_or("DFF object")
    );
    true
}

pub(crate) fn editing_add_col_capsule(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let center = selected_col_insert_center(col);
    let scale = ((col.mesh.bounds.max - col.mesh.bounds.min).length() * 0.04).clamp(0.25, 8.0);
    let start = V3 {
        x: center.x,
        y: center.y,
        z: center.z - scale,
    };
    let end = V3 {
        x: center.x,
        y: center.y,
        z: center.z + scale,
    };
    let surface = selected_col_surface(col);
    let capsule = match append_capsule_artifacts(&mut col.mesh, start, end, scale, true, surface) {
        Ok(capsule) => capsule,
        Err(err) => {
            app.status_message = err;
            return false;
        }
    };
    col.capsules.push(capsule);
    col.selected_primitive = Some(CollisionPrimitiveSelection {
        kind: CollisionPrimitiveKind::Capsule,
        index: col.capsules.len() - 1,
    });
    col.selected_vertices.clear();
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    app.status_message = format!("Added editable COL capsule {}", col.capsules.len());
    true
}

pub(crate) fn editing_toggle_selected_col_capsule_edges(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(selected) = col.selected_primitive else {
        return false;
    };
    if selected.kind != CollisionPrimitiveKind::Capsule {
        return false;
    }
    let round_edges = {
        let Some(capsule) = col.capsules.get_mut(selected.index) else {
            return false;
        };
        capsule.round_edges = !capsule.round_edges;
        capsule.round_edges
    };
    if let Err(err) = refresh_capsule_artifacts(col, selected.index) {
        app.status_message = err;
        return false;
    }
    col.dirty = true;
    app.status_message = if round_edges {
        "Capsule edges set to Round; cylinder ends at the sphere centers".to_string()
    } else {
        "Capsule edges set to Flat; cylinder extends to the outer sphere ends".to_string()
    };
    true
}

pub(crate) fn editing_duplicate_selected_col_primitive(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(selected) = col.selected_primitive else {
        app.status_message =
            "Select a COL sphere, box, rotated box, or capsule to duplicate".to_string();
        return false;
    };
    match selected.kind {
        CollisionPrimitiveKind::Sphere => {
            let Some(sphere) = col.mesh.spheres.get(selected.index).cloned() else {
                app.status_message = "Selected COL sphere no longer exists".to_string();
                return false;
            };
            col.mesh.spheres.push(sphere);
            col.selected_primitive = Some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Sphere,
                index: col.mesh.spheres.len() - 1,
            });
            app.status_message = format!("Duplicated COL sphere {}", col.mesh.spheres.len());
        }
        CollisionPrimitiveKind::Box => {
            let Some(col_box) = col.mesh.boxes.get(selected.index).cloned() else {
                app.status_message = "Selected COL box no longer exists".to_string();
                return false;
            };
            col.mesh.boxes.push(col_box);
            col.selected_primitive = Some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Box,
                index: col.mesh.boxes.len() - 1,
            });
            app.status_message = format!("Duplicated COL box {}", col.mesh.boxes.len());
        }
        CollisionPrimitiveKind::Cuboid => {
            let Some(source) = col.cuboids.get(selected.index).cloned() else {
                app.status_message = "Selected rotated COL box no longer exists".to_string();
                return false;
            };
            let cuboid = match append_cuboid_artifacts(
                &mut col.mesh,
                source.center,
                source.half_extents,
                source.rotation,
                source.surface,
            ) {
                Ok(cuboid) => cuboid,
                Err(err) => {
                    app.status_message = err;
                    return false;
                }
            };
            col.cuboids.push(cuboid);
            col.selected_primitive = Some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Cuboid,
                index: col.cuboids.len() - 1,
            });
            app.status_message = format!("Duplicated rotated COL box {}", col.cuboids.len());
        }
        CollisionPrimitiveKind::Capsule => {
            let Some(source) = col.capsules.get(selected.index).cloned() else {
                app.status_message = "Selected COL capsule no longer exists".to_string();
                return false;
            };
            let capsule = match append_capsule_artifacts(
                &mut col.mesh,
                source.start,
                source.end,
                source.radius,
                source.round_edges,
                source.surface,
            ) {
                Ok(capsule) => capsule,
                Err(err) => {
                    app.status_message = err;
                    return false;
                }
            };
            col.capsules.push(capsule);
            col.selected_primitive = Some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Capsule,
                index: col.capsules.len() - 1,
            });
            app.status_message = format!("Duplicated COL capsule {}", col.capsules.len());
        }
    }
    col.selected_vertices.clear();
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    col.dirty = true;
    true
}

pub(crate) fn editing_delete_selected_col_primitive(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(selected) = col.selected_primitive else {
        app.status_message =
            "Select a COL sphere, box, rotated box, or capsule to delete".to_string();
        return false;
    };
    let deleted = match selected.kind {
        CollisionPrimitiveKind::Sphere => {
            if selected.index >= col.mesh.spheres.len() {
                app.status_message = "Selected COL sphere no longer exists".to_string();
                return false;
            }
            col.mesh.spheres.remove(selected.index);
            for capsule in &mut col.capsules {
                for sphere_index in &mut capsule.sphere_indices {
                    if *sphere_index > selected.index {
                        *sphere_index -= 1;
                    }
                }
            }
            "sphere"
        }
        CollisionPrimitiveKind::Box => {
            if selected.index >= col.mesh.boxes.len() {
                app.status_message = "Selected COL box no longer exists".to_string();
                return false;
            }
            col.mesh.boxes.remove(selected.index);
            "box"
        }
        CollisionPrimitiveKind::Cuboid => {
            let cuboids = valid_cuboids_for_mesh(&mut col.mesh, col.cuboids.clone());
            if cuboids.len() != col.cuboids.len() {
                app.status_message =
                    "Rotated box metadata no longer matches its six-plane geometry".to_string();
                return false;
            }
            col.cuboids = cuboids;
            if let Err(error) =
                sync_generated_primitive_face_ranges(&col.mesh, &mut col.capsules, &mut col.cuboids)
            {
                app.status_message = error;
                return false;
            }
            let Some(cuboid) = col.cuboids.get(selected.index).cloned() else {
                app.status_message = "Selected rotated COL box no longer exists".to_string();
                return false;
            };
            remove_generated_mesh_range(
                &mut col.mesh,
                cuboid.vertex_start,
                cuboid.vertex_count,
                cuboid.face_start,
                cuboid.face_count,
            );
            col.cuboids.remove(selected.index);
            for other in &mut col.cuboids {
                if other.vertex_start > cuboid.vertex_start {
                    other.vertex_start -= cuboid.vertex_count;
                }
            }
            for capsule in &mut col.capsules {
                if capsule.vertex_start > cuboid.vertex_start {
                    capsule.vertex_start -= cuboid.vertex_count;
                }
            }
            "rotated box"
        }
        CollisionPrimitiveKind::Capsule => {
            if selected.index >= col.capsules.len() {
                app.status_message = "Selected COL capsule no longer exists".to_string();
                return false;
            }
            let capsules = valid_capsules_for_mesh(&mut col.mesh, col.capsules.clone());
            if capsules.len() != col.capsules.len() {
                app.status_message =
                    "Capsule metadata no longer matches its generated COL geometry".to_string();
                return false;
            }
            col.capsules = capsules;
            // Rebuild all capsule artifacts after removing one so every stored
            // range remains contiguous and valid.
            let mut remaining = col.capsules.clone();
            remaining.remove(selected.index);
            let owned_spheres = col
                .capsules
                .iter()
                .flat_map(|capsule| capsule.sphere_indices)
                .collect::<BTreeSet<_>>();
            col.mesh.spheres = col
                .mesh
                .spheres
                .iter()
                .enumerate()
                .filter(|(index, _)| !owned_spheres.contains(index))
                .map(|(_, sphere)| sphere.clone())
                .collect();
            let owned_vertices = col
                .capsules
                .iter()
                .flat_map(|capsule| {
                    capsule.vertex_start..capsule.vertex_start + capsule.vertex_count
                })
                .collect::<BTreeSet<_>>();
            let owned_faces = col
                .capsules
                .iter()
                .flat_map(|capsule| capsule.face_start..capsule.face_start + capsule.face_count)
                .collect::<BTreeSet<_>>();
            let mut remap = vec![usize::MAX; col.mesh.vertices.len()];
            let mut vertices =
                Vec::with_capacity(col.mesh.vertices.len().saturating_sub(owned_vertices.len()));
            for (old, vertex) in col.mesh.vertices.iter().copied().enumerate() {
                if !owned_vertices.contains(&old) {
                    remap[old] = vertices.len();
                    vertices.push(vertex);
                }
            }
            let mut faces =
                Vec::with_capacity(col.mesh.faces.len().saturating_sub(owned_faces.len()));
            for (face_index, face) in col.mesh.faces.iter().enumerate() {
                if owned_faces.contains(&face_index) {
                    continue;
                }
                let mapped = [
                    remap.get(face.a as usize).copied().unwrap_or(usize::MAX),
                    remap.get(face.b as usize).copied().unwrap_or(usize::MAX),
                    remap.get(face.c as usize).copied().unwrap_or(usize::MAX),
                ];
                if mapped.iter().any(|index| *index == usize::MAX) {
                    continue;
                }
                let mut face = face.clone();
                face.a = mapped[0] as u16;
                face.b = mapped[1] as u16;
                face.c = mapped[2] as u16;
                faces.push(face);
            }
            col.mesh.vertices = vertices;
            col.mesh.faces = faces;
            for cuboid in &mut col.cuboids {
                let removed_before = owned_vertices.range(..cuboid.vertex_start).count();
                cuboid.vertex_start = cuboid.vertex_start.saturating_sub(removed_before);
            }
            col.capsules.clear();
            for source in remaining {
                let rebuilt = match append_capsule_artifacts(
                    &mut col.mesh,
                    source.start,
                    source.end,
                    source.radius,
                    source.round_edges,
                    source.surface,
                ) {
                    Ok(capsule) => capsule,
                    Err(err) => {
                        app.status_message = err;
                        return false;
                    }
                };
                col.capsules.push(rebuilt);
            }
            "capsule"
        }
    };
    if let Err(error) =
        sync_generated_primitive_face_ranges(&col.mesh, &mut col.capsules, &mut col.cuboids)
    {
        app.status_message = error;
        return false;
    }
    col.selected_primitive = None;
    col.selected_vertices.clear();
    col.selected_faces.clear();
    col.selected_edges.clear();
    col.mesh.bounds = collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes);
    let total = col_primitive_selections(col).len();
    let visible = total.min(COL_PRIM_VISIBLE_MAX);
    col.primitive_scroll = col
        .primitive_scroll
        .min(total.saturating_sub(visible) as f32);
    col.dirty = true;
    app.status_message = format!("Deleted COL {deleted}");
    true
}

pub(crate) fn editing_delete_selected_col_face(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col_regular_topology_has_editable_primitives(col) {
        app.status_message =
            "COL topology deletion is disabled while editable capsules or rotated boxes are present"
                .to_string();
        return;
    }
    let selected =
        if col.select_mode == EditingSelectMode::Vertex && !col.selected_vertices.is_empty() {
            let selected_vertices = col_selected_vertex_set(col);
            let faces = col
                .mesh
                .faces
                .iter()
                .enumerate()
                .filter_map(|(idx, face)| {
                    (selected_vertices.contains(&(face.a as usize))
                        || selected_vertices.contains(&(face.b as usize))
                        || selected_vertices.contains(&(face.c as usize)))
                    .then_some(idx)
                })
                .collect::<BTreeSet<_>>();
            if faces.is_empty() {
                app.status_message = "Selected COL vertices have no attached faces".to_string();
                return;
            }
            faces
        } else {
            col_selected_face_set(col)
        };
    if selected.is_empty() {
        app.status_message = "Pick a COL face first".to_string();
        return;
    }
    col.mesh.faces = col
        .mesh
        .faces
        .iter()
        .enumerate()
        .filter(|(idx, _)| !selected.contains(idx))
        .map(|(_, face)| face.clone())
        .collect();
    col.dirty = true;
    app.status_message = format!("Deleted {} selected COL face(s)", selected.len());
    editing_optimize_col_mesh(app);
    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
        col_clear_selection(col);
    }
}

pub(crate) fn editing_delete_selected_col_vertex(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col_regular_topology_has_editable_primitives(col) {
        app.status_message =
            "COL topology deletion is disabled while editable capsules or rotated boxes are present"
                .to_string();
        return;
    }
    let selected = col_selected_vertex_set(col);
    if selected.is_empty() {
        app.status_message = "Pick a COL vertex first".to_string();
        return;
    }
    let (removed_vertices, removed_faces) = remove_col_vertices(&mut col.mesh, &selected);
    if removed_vertices == 0 {
        app.status_message = "Selected COL vertex no longer exists".to_string();
        return;
    }
    refresh_editing_col_bounds(col);
    col_clear_selection(col);
    col.dirty = true;
    app.status_message =
        format!("Deleted {removed_vertices} COL vertex(es) and {removed_faces} attached face(s)");
}

pub(crate) fn editing_delete_selected_col_edge(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col_regular_topology_has_editable_primitives(col) {
        app.status_message =
            "COL topology deletion is disabled while editable capsules or rotated boxes are present"
                .to_string();
        return;
    }
    let selected = col_selected_edge_set(col);
    if selected.is_empty() {
        app.status_message = "Select COL edge(s) first".to_string();
        return;
    }
    let before = col.mesh.faces.len();
    col.mesh.faces.retain(|face| {
        !col_face_edge_vertices(face)
            .iter()
            .any(|edge| selected.contains(edge))
    });
    let removed = before.saturating_sub(col.mesh.faces.len());
    if removed == 0 {
        app.status_message = "Selected COL edge(s) have no attached faces".to_string();
        return;
    }
    col.dirty = true;
    app.status_message = format!(
        "Deleted {} COL edge selection(s) and {removed} attached face(s)",
        selected.len()
    );
    editing_optimize_col_mesh(app);
    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
        col_clear_selection(col);
    }
}

pub(crate) fn editing_flip_selected_col_face(app: &mut AppState) -> bool {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = col_selected_face_set(col);
    if selected.is_empty() {
        app.status_message = "Select a COL face before flipping normals".to_string();
        return false;
    }
    if col_faces_touch_generated_primitive(col, selected.iter().copied()) {
        app.status_message =
            "Generated capsule and rotated-box faces cannot be flipped independently".to_string();
        return false;
    }
    for face_idx in &selected {
        if let Some(face) = col.mesh.faces.get_mut(*face_idx) {
            std::mem::swap(&mut face.b, &mut face.c);
        }
    }
    col.selected_vertex = col.selected_vertex.min(2);
    col.dirty = true;
    app.status_message = format!("Flipped {} COL face normal(s)", selected.len());
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ColPlaneKey {
    pub(super) material: u8,
    pub(super) light: u8,
    pub(super) nx: i32,
    pub(super) ny: i32,
    pub(super) nz: i32,
    pub(super) d: i32,
}

pub(super) fn col_face_plane_key(
    mesh: &CollisionMesh,
    face: &CollisionFace,
) -> Option<(ColPlaneKey, Vec3)> {
    let (a, b, c) = collision_face_points(mesh, face)?;
    let mut normal = (b - a).cross(c - a).normalize_or_zero();
    if normal.length_squared() < 0.0001 {
        return None;
    }
    let mut d = normal.dot(a);
    let flip = normal.x < -0.0001
        || (normal.x.abs() <= 0.0001 && normal.y < -0.0001)
        || (normal.x.abs() <= 0.0001 && normal.y.abs() <= 0.0001 && normal.z < -0.0001);
    if flip {
        normal = -normal;
        d = -d;
    }
    Some((
        ColPlaneKey {
            material: face.material,
            light: face.light,
            nx: (normal.x * 96.0).round() as i32,
            ny: (normal.y * 96.0).round() as i32,
            nz: (normal.z * 96.0).round() as i32,
            d: (d * 16.0).round() as i32,
        },
        normal,
    ))
}

pub(super) fn col_edge_key(a: u16, b: u16) -> (u16, u16) {
    if a <= b { (a, b) } else { (b, a) }
}

pub(super) fn col_project_for_normal(point: Vec3, normal: Vec3) -> Vec2 {
    let ax = normal.x.abs();
    let ay = normal.y.abs();
    let az = normal.z.abs();
    if az >= ax && az >= ay {
        vec2(point.x, point.y)
    } else if ay >= ax {
        vec2(point.x, point.z)
    } else {
        vec2(point.y, point.z)
    }
}

pub(super) fn col_polygon_area(points: &[u16], vertices: &[V3], normal: Vec3) -> Option<f32> {
    if points.len() < 3 {
        return None;
    }
    let mut area = 0.0f32;
    for i in 0..points.len() {
        let a = col_project_for_normal(to_mq(*vertices.get(points[i] as usize)?), normal);
        let b = col_project_for_normal(
            to_mq(*vertices.get(points[(i + 1) % points.len()] as usize)?),
            normal,
        );
        area += a.x * b.y - b.x * a.y;
    }
    Some(area * 0.5)
}

pub(super) fn col_projected_area(points: &[Vec2]) -> f32 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0f32;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

pub(super) fn col_convex_hull_projected(mut points: Vec<(Vec2, u16)>) -> Vec<u16> {
    const HULL_EPSILON: f32 = 0.0005;
    points.sort_by(|(a, _), (b, _)| {
        a.x.partial_cmp(&b.x)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
    });
    points.dedup_by(|(a, _), (b, _)| a.distance_squared(*b) <= HULL_EPSILON * HULL_EPSILON);
    if points.len() <= 2 {
        return points.into_iter().map(|(_, idx)| idx).collect();
    }
    fn cross(o: Vec2, a: Vec2, b: Vec2) -> f32 {
        let oa = a - o;
        let ob = b - o;
        oa.x * ob.y - oa.y * ob.x
    }
    let mut lower = Vec::<(Vec2, u16)>::new();
    for point in &points {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2].0, lower[lower.len() - 1].0, point.0) <= HULL_EPSILON
        {
            lower.pop();
        }
        lower.push(*point);
    }
    let mut upper = Vec::<(Vec2, u16)>::new();
    for point in points.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2].0, upper[upper.len() - 1].0, point.0) <= HULL_EPSILON
        {
            upper.pop();
        }
        upper.push(*point);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower.into_iter().map(|(_, idx)| idx).collect()
}

pub(super) fn col_component_projected_area(
    mesh: &CollisionMesh,
    component: &[usize],
    normal: Vec3,
) -> f32 {
    let mut area = 0.0f32;
    for face_idx in component {
        let Some(face) = mesh.faces.get(*face_idx) else {
            continue;
        };
        let Some(a) = mesh
            .vertices
            .get(face.a as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            continue;
        };
        let Some(b) = mesh
            .vertices
            .get(face.b as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            continue;
        };
        let Some(c) = mesh
            .vertices
            .get(face.c as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            continue;
        };
        area += col_projected_area(&[a, b, c]).abs();
    }
    area
}

pub(super) fn col_projected_face_points(
    mesh: &CollisionMesh,
    face_idx: usize,
    normal: Vec3,
) -> Option<[Vec2; 3]> {
    let face = mesh.faces.get(face_idx)?;
    Some([
        col_project_for_normal(to_mq(*mesh.vertices.get(face.a as usize)?), normal),
        col_project_for_normal(to_mq(*mesh.vertices.get(face.b as usize)?), normal),
        col_project_for_normal(to_mq(*mesh.vertices.get(face.c as usize)?), normal),
    ])
}

pub(super) fn col_projected_bounds(points: &[Vec2; 3]) -> (Vec2, Vec2) {
    let mut min = points[0];
    let mut max = points[0];
    for point in &points[1..] {
        min = min.min(*point);
        max = max.max(*point);
    }
    (min, max)
}

pub(super) fn col_projected_bounds_touch(a: &[Vec2; 3], b: &[Vec2; 3], epsilon: f32) -> bool {
    let (amin, amax) = col_projected_bounds(a);
    let (bmin, bmax) = col_projected_bounds(b);
    amin.x <= bmax.x + epsilon
        && amax.x + epsilon >= bmin.x
        && amin.y <= bmax.y + epsilon
        && amax.y + epsilon >= bmin.y
}

pub(super) fn col_projected_orient(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let ab = b - a;
    let ac = c - a;
    ab.x * ac.y - ab.y * ac.x
}

pub(super) fn col_point_in_projected_tri(point: Vec2, tri: &[Vec2; 3], epsilon: f32) -> bool {
    let a = col_projected_orient(tri[0], tri[1], point);
    let b = col_projected_orient(tri[1], tri[2], point);
    let c = col_projected_orient(tri[2], tri[0], point);
    (a >= -epsilon && b >= -epsilon && c >= -epsilon)
        || (a <= epsilon && b <= epsilon && c <= epsilon)
}

pub(super) fn col_projected_segments_touch(
    a0: Vec2,
    a1: Vec2,
    b0: Vec2,
    b1: Vec2,
    epsilon: f32,
) -> bool {
    let oa = col_projected_orient(a0, a1, b0);
    let ob = col_projected_orient(a0, a1, b1);
    let oc = col_projected_orient(b0, b1, a0);
    let od = col_projected_orient(b0, b1, a1);
    if oa.abs() <= epsilon && ob.abs() <= epsilon && oc.abs() <= epsilon && od.abs() <= epsilon {
        let amin = a0.min(a1);
        let amax = a0.max(a1);
        let bmin = b0.min(b1);
        let bmax = b0.max(b1);
        return amin.x <= bmax.x + epsilon
            && amax.x + epsilon >= bmin.x
            && amin.y <= bmax.y + epsilon
            && amax.y + epsilon >= bmin.y;
    }
    oa * ob <= epsilon && oc * od <= epsilon
}

pub(super) fn col_projected_tris_touch(a: &[Vec2; 3], b: &[Vec2; 3]) -> bool {
    const TOUCH_EPSILON: f32 = 0.0025;
    if !col_projected_bounds_touch(a, b, TOUCH_EPSILON) {
        return false;
    }
    for point in a {
        if col_point_in_projected_tri(*point, b, TOUCH_EPSILON) {
            return true;
        }
    }
    for point in b {
        if col_point_in_projected_tri(*point, a, TOUCH_EPSILON) {
            return true;
        }
    }
    for i in 0..3 {
        let a0 = a[i];
        let a1 = a[(i + 1) % 3];
        for j in 0..3 {
            if col_projected_segments_touch(a0, a1, b[j], b[(j + 1) % 3], TOUCH_EPSILON) {
                return true;
            }
        }
    }
    false
}

pub(super) fn col_remove_collinear_boundary_vertices(
    points: &mut Vec<u16>,
    vertices: &[V3],
    normal: Vec3,
) {
    let eps = 0.0005f32;
    let mut changed = true;
    while changed && points.len() > 3 {
        changed = false;
        let len = points.len();
        for i in 0..len {
            let prev = points[(i + len - 1) % len];
            let cur = points[i];
            let next = points[(i + 1) % len];
            let Some(prev_p) = vertices
                .get(prev as usize)
                .map(|v| col_project_for_normal(to_mq(*v), normal))
            else {
                continue;
            };
            let Some(cur_p) = vertices
                .get(cur as usize)
                .map(|v| col_project_for_normal(to_mq(*v), normal))
            else {
                continue;
            };
            let Some(next_p) = vertices
                .get(next as usize)
                .map(|v| col_project_for_normal(to_mq(*v), normal))
            else {
                continue;
            };
            let a = cur_p - prev_p;
            let b = next_p - cur_p;
            let cross = a.x * b.y - a.y * b.x;
            if cross.abs() <= eps && a.dot(b) >= -eps {
                points.remove(i);
                changed = true;
                break;
            }
        }
    }
}

pub(super) fn col_boundary_is_convex(points: &[u16], vertices: &[V3], normal: Vec3) -> bool {
    if points.len() < 3 {
        return false;
    }
    let mut sign = 0.0f32;
    let eps = 0.0005f32;
    for i in 0..points.len() {
        let Some(a) = vertices
            .get(points[i] as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            return false;
        };
        let Some(b) = vertices
            .get(points[(i + 1) % points.len()] as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            return false;
        };
        let Some(c) = vertices
            .get(points[(i + 2) % points.len()] as usize)
            .map(|v| col_project_for_normal(to_mq(*v), normal))
        else {
            return false;
        };
        let ab = b - a;
        let bc = c - b;
        let cross = ab.x * bc.y - ab.y * bc.x;
        if cross.abs() <= eps {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    sign != 0.0
}

pub(super) fn col_order_boundary_loop(boundary_edges: &[(u16, u16)]) -> Option<Vec<u16>> {
    let mut adjacency = HashMap::<u16, Vec<u16>>::new();
    for (a, b) in boundary_edges {
        adjacency.entry(*a).or_default().push(*b);
        adjacency.entry(*b).or_default().push(*a);
    }
    if adjacency.values().any(|neighbors| neighbors.len() != 2) {
        return None;
    }
    let start = *adjacency.keys().min()?;
    let mut ordered = vec![start];
    let mut prev = None;
    let mut current = start;
    for _ in 0..adjacency.len() {
        let neighbors = adjacency.get(&current)?;
        let next = if Some(neighbors[0]) == prev {
            neighbors[1]
        } else {
            neighbors[0]
        };
        if next == start {
            return (ordered.len() == adjacency.len()).then_some(ordered);
        }
        if ordered.contains(&next) {
            return None;
        }
        ordered.push(next);
        prev = Some(current);
        current = next;
    }
    None
}

pub(super) fn col_component_replacement_faces(
    mesh: &CollisionMesh,
    component: &[usize],
) -> Option<Vec<CollisionFace>> {
    if component.len() <= 2 {
        return None;
    }
    let first = mesh.faces.get(component[0])?.clone();
    let (_, target_normal) = col_face_plane_key(mesh, &first)?;
    let mut edge_counts = HashMap::<(u16, u16), usize>::new();
    for face_idx in component {
        let face = mesh.faces.get(*face_idx)?;
        for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
            *edge_counts.entry(col_edge_key(a, b)).or_default() += 1;
        }
    }
    let has_non_manifold_edges = edge_counts.values().any(|count| *count > 2);
    let boundary = edge_counts
        .iter()
        .filter_map(|(edge, count)| (*count == 1).then_some(*edge))
        .collect::<Vec<_>>();
    let mut loop_vertices = if !has_non_manifold_edges {
        col_order_boundary_loop(&boundary)
    } else {
        None
    };
    let mut loop_vertices = if let Some(loop_vertices) = loop_vertices.take() {
        loop_vertices
    } else {
        let mut points = Vec::<(Vec2, u16)>::new();
        for face_idx in component {
            let face = mesh.faces.get(*face_idx)?;
            for idx in [face.a, face.b, face.c] {
                let point =
                    col_project_for_normal(to_mq(*mesh.vertices.get(idx as usize)?), target_normal);
                points.push((point, idx));
            }
        }
        let hull = col_convex_hull_projected(points);
        if hull.len() < 3 {
            return None;
        }
        let hull_points = hull
            .iter()
            .filter_map(|idx| {
                mesh.vertices
                    .get(*idx as usize)
                    .map(|vertex| col_project_for_normal(to_mq(*vertex), target_normal))
            })
            .collect::<Vec<_>>();
        let hull_area = col_projected_area(&hull_points).abs();
        let component_area = col_component_projected_area(mesh, component, target_normal);
        if hull_area <= 0.0001 {
            return None;
        }
        let filled_extra = (hull_area - component_area).max(0.0);
        if filled_extra > hull_area * 0.025 {
            return None;
        }
        hull
    };
    col_remove_collinear_boundary_vertices(&mut loop_vertices, &mesh.vertices, target_normal);
    if loop_vertices.len() < 3
        || !col_boundary_is_convex(&loop_vertices, &mesh.vertices, target_normal)
    {
        return None;
    }
    let area = col_polygon_area(&loop_vertices, &mesh.vertices, target_normal)?;
    if area.abs() <= 0.0001 {
        return None;
    }
    let p0 = to_mq(*mesh.vertices.get(loop_vertices[0] as usize)?);
    let p1 = to_mq(*mesh.vertices.get(loop_vertices[1] as usize)?);
    let p2 = to_mq(*mesh.vertices.get(loop_vertices[2] as usize)?);
    if (p1 - p0)
        .cross(p2 - p0)
        .normalize_or_zero()
        .dot(target_normal)
        < 0.0
    {
        loop_vertices.reverse();
    }
    let replacement_count = loop_vertices.len().saturating_sub(2);
    if replacement_count >= component.len() {
        return None;
    }
    let mut faces = Vec::with_capacity(replacement_count);
    for i in 1..loop_vertices.len() - 1 {
        let mut face = first.clone();
        face.a = loop_vertices[0];
        face.b = loop_vertices[i];
        face.c = loop_vertices[i + 1];
        faces.push(face);
    }
    Some(faces)
}

pub(super) fn simplify_col_coplanar_faces(mesh: &mut CollisionMesh) -> usize {
    let mut groups = HashMap::<ColPlaneKey, Vec<usize>>::new();
    for (idx, face) in mesh.faces.iter().enumerate() {
        if let Some((key, _)) = col_face_plane_key(mesh, face) {
            groups.entry(key).or_default().push(idx);
        }
    }
    let mut replacements = HashMap::<usize, Vec<CollisionFace>>::new();
    let mut remove = BTreeSet::<usize>::new();
    for face_indices in groups.values() {
        if face_indices.len() <= 2 {
            continue;
        }
        let face_set = face_indices.iter().copied().collect::<HashSet<_>>();
        let target_normal = face_indices
            .iter()
            .find_map(|idx| {
                mesh.faces
                    .get(*idx)
                    .and_then(|face| col_face_plane_key(mesh, face).map(|(_, normal)| normal))
            })
            .unwrap_or(Vec3::Z);
        let mut edge_to_faces = HashMap::<(u16, u16), Vec<usize>>::new();
        for idx in face_indices {
            let Some(face) = mesh.faces.get(*idx) else {
                continue;
            };
            for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
                edge_to_faces
                    .entry(col_edge_key(a, b))
                    .or_default()
                    .push(*idx);
            }
        }
        let mut adjacency = HashMap::<usize, Vec<usize>>::new();
        for sharing in edge_to_faces.values() {
            if sharing.len() == 2
                && face_set.contains(&sharing[0])
                && face_set.contains(&sharing[1])
            {
                adjacency.entry(sharing[0]).or_default().push(sharing[1]);
                adjacency.entry(sharing[1]).or_default().push(sharing[0]);
            }
        }
        let projected = face_indices
            .iter()
            .filter_map(|idx| {
                col_projected_face_points(mesh, *idx, target_normal).map(|tri| (*idx, tri))
            })
            .collect::<Vec<_>>();
        for i in 0..projected.len() {
            for j in i + 1..projected.len() {
                if col_projected_tris_touch(&projected[i].1, &projected[j].1) {
                    adjacency
                        .entry(projected[i].0)
                        .or_default()
                        .push(projected[j].0);
                    adjacency
                        .entry(projected[j].0)
                        .or_default()
                        .push(projected[i].0);
                }
            }
        }
        let mut visited = HashSet::<usize>::new();
        for start in face_indices {
            if !visited.insert(*start) {
                continue;
            }
            let mut stack = vec![*start];
            let mut component = Vec::new();
            while let Some(idx) = stack.pop() {
                component.push(idx);
                if let Some(next) = adjacency.get(&idx) {
                    for other in next {
                        if visited.insert(*other) {
                            stack.push(*other);
                        }
                    }
                }
            }
            component.sort_unstable();
            let Some(new_faces) = col_component_replacement_faces(mesh, &component) else {
                continue;
            };
            if new_faces.len() >= component.len() {
                continue;
            }
            let anchor = component[0];
            replacements.insert(anchor, new_faces);
            for idx in component {
                remove.insert(idx);
            }
        }
    }
    if replacements.is_empty() {
        return 0;
    }
    let old_len = mesh.faces.len();
    let mut faces = Vec::with_capacity(mesh.faces.len());
    for (idx, face) in mesh.faces.iter().enumerate() {
        if let Some(replacement) = replacements.get(&idx) {
            faces.extend(replacement.iter().cloned());
        } else if !remove.contains(&idx) {
            faces.push(face.clone());
        }
    }
    mesh.faces = faces;
    old_len.saturating_sub(mesh.faces.len())
}

pub(super) fn simplify_selected_col_faces(
    mesh: &mut CollisionMesh,
    selected: &BTreeSet<usize>,
) -> usize {
    let component = selected
        .iter()
        .copied()
        .filter(|idx| *idx < mesh.faces.len())
        .collect::<Vec<_>>();
    if component.len() <= 2 {
        return 0;
    }
    let Some(first_face) = mesh.faces.get(component[0]) else {
        return 0;
    };
    let Some((first_key, _)) = col_face_plane_key(mesh, first_face) else {
        return 0;
    };
    if component.iter().any(|idx| {
        mesh.faces
            .get(*idx)
            .and_then(|face| col_face_plane_key(mesh, face).map(|(key, _)| key))
            != Some(first_key)
    }) {
        return 0;
    }
    let Some(new_faces) = col_component_replacement_faces(mesh, &component) else {
        return 0;
    };
    if new_faces.len() >= component.len() {
        return 0;
    }
    let old_len = mesh.faces.len();
    let selected = component.into_iter().collect::<BTreeSet<_>>();
    let mut faces = Vec::with_capacity(mesh.faces.len() - selected.len() + new_faces.len());
    let mut inserted = false;
    for (idx, face) in mesh.faces.iter().enumerate() {
        if selected.contains(&idx) {
            if !inserted {
                faces.extend(new_faces.iter().cloned());
                inserted = true;
            }
        } else {
            faces.push(face.clone());
        }
    }
    mesh.faces = faces;
    old_len.saturating_sub(mesh.faces.len())
}

pub(crate) fn editing_cleanup_col_mesh(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col_regular_topology_has_editable_primitives(col) {
        app.status_message =
            "Cleanup is disabled while editable capsules or rotated boxes are present".to_string();
        return;
    }
    let original_vertices = col.mesh.vertices.len();
    let original_faces = col.mesh.faces.len();
    let welded = merge_col_vertices_by_distance(&mut col.mesh, MERGE_BY_DISTANCE_DEFAULT);
    let mut total_simplified = 0usize;
    let selected = col_selected_face_set(col);
    if selected.len() > 2 {
        total_simplified += simplify_selected_col_faces(&mut col.mesh, &selected);
    }
    let mut passes = 0usize;
    loop {
        let before = col.mesh.faces.len();
        let simplified = simplify_col_coplanar_faces(&mut col.mesh);
        total_simplified += simplified;
        passes += 1;
        if simplified == 0 || col.mesh.faces.len() == before || passes >= 8 {
            break;
        }
    }
    compact_col_mesh_vertices(&mut col.mesh);
    refresh_editing_col_bounds(col);
    col.selected_face = col
        .selected_face
        .min(col.mesh.faces.len().saturating_sub(1));
    col.selected_faces = col
        .selected_faces
        .iter()
        .copied()
        .filter(|idx| *idx < col.mesh.faces.len())
        .collect();
    if col.selected_faces.is_empty() && col.selected_face < col.mesh.faces.len() {
        col.selected_faces.insert(col.selected_face);
    }
    col.selected_edges.clear();
    col.selected_vertices.clear();
    col.face_scroll = col
        .face_scroll
        .min(col.mesh.faces.len().saturating_sub(1) as f32);
    col.dirty = true;
    app.status_message = format!(
        "Cleaned COL planes: vertices {} -> {}, faces {} -> {} (welded {}, removed {} coplanar face(s))",
        original_vertices,
        col.mesh.vertices.len(),
        original_faces,
        col.mesh.faces.len(),
        welded,
        total_simplified
    );
}

pub(crate) fn editing_optimize_col_mesh(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return;
    };
    if col_regular_topology_has_editable_primitives(col) {
        app.status_message =
            "Optimize is disabled while editable capsules or rotated boxes are present".to_string();
        return;
    }
    let original_vertices = col.mesh.vertices.len();
    let original_faces = col.mesh.faces.len();
    let mut remap = HashMap::<[i32; 3], u16>::new();
    let mut vertices = Vec::<V3>::new();
    let mut face_remap = HashMap::<u16, u16>::new();
    for (idx, vertex) in col.mesh.vertices.iter().enumerate() {
        let key = [
            (vertex.x * 128.0).round() as i32,
            (vertex.y * 128.0).round() as i32,
            (vertex.z * 128.0).round() as i32,
        ];
        let mapped = *remap.entry(key).or_insert_with(|| {
            let next = vertices.len().min(u16::MAX as usize) as u16;
            vertices.push(*vertex);
            next
        });
        face_remap.insert(idx.min(u16::MAX as usize) as u16, mapped);
    }
    let mut faces = Vec::with_capacity(col.mesh.faces.len());
    for face in &col.mesh.faces {
        let Some(a) = face_remap.get(&face.a).copied() else {
            continue;
        };
        let Some(b) = face_remap.get(&face.b).copied() else {
            continue;
        };
        let Some(c) = face_remap.get(&face.c).copied() else {
            continue;
        };
        if a == b || b == c || c == a {
            continue;
        }
        faces.push(CollisionFace {
            a,
            b,
            c,
            material: face.material,
            light: face.light,
            img_path: face.img_path.clone(),
            material_file_offset: face.material_file_offset,
            light_file_offset: face.light_file_offset,
        });
    }
    col.mesh.vertices = vertices;
    col.mesh.faces = faces;
    let simplified_faces = simplify_col_coplanar_faces(&mut col.mesh);
    compact_col_mesh_vertices(&mut col.mesh);
    refresh_editing_col_bounds(col);
    col.selected_face = col
        .selected_face
        .min(col.mesh.faces.len().saturating_sub(1));
    col.selected_faces = col
        .selected_faces
        .iter()
        .copied()
        .filter(|idx| *idx < col.mesh.faces.len())
        .collect();
    if col.selected_faces.is_empty() && col.selected_face < col.mesh.faces.len() {
        col.selected_faces.insert(col.selected_face);
    }
    col.face_scroll = col
        .face_scroll
        .min(col.mesh.faces.len().saturating_sub(1) as f32);
    col.dirty = true;
    app.status_message = format!(
        "Optimized COL: vertices {} -> {}, faces {} -> {} (merged {} coplanar face(s))",
        original_vertices,
        col.mesh.vertices.len(),
        original_faces,
        col.mesh.faces.len(),
        simplified_faces
    );
}

pub(super) fn current_editing_col_bytes(col: &EditingColState) -> Result<Vec<u8>, String> {
    let mut mesh = normalized_editing_col_mesh(col);
    let mut capsules = valid_capsules_for_mesh(&mut mesh, col.capsules.clone());
    if capsules.len() != col.capsules.len() {
        return Err("capsule metadata no longer matches generated geometry".to_string());
    }
    let mut cuboids = valid_cuboids_for_mesh(&mut mesh, col.cuboids.clone());
    if cuboids.len() != col.cuboids.len() {
        return Err("rotated-box metadata no longer matches generated geometry".to_string());
    }
    sync_generated_primitive_face_ranges(&mesh, &mut capsules, &mut cuboids)?;
    if col.editing_shadow && !mesh.shadow_faces.is_empty() {
        snap_shadow_vertices_to_col_grid(&mut mesh.shadow_vertices)?;
        orient_closed_shadow_components(&mesh.shadow_vertices, &mut mesh.shadow_faces)?;
    }
    write_col_mesh_replacing_model(&col.bytes, &col.source_model, &mesh)
}

pub(crate) fn editing_validate_col_mesh(app: &mut AppState) {
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() else {
        return;
    };
    let mesh = normalized_editing_col_mesh(col);
    let mut invalid = 0usize;
    let mut degenerate = 0usize;
    let mut used = HashSet::<u16>::new();
    for face in &mesh.faces {
        let max = mesh.vertices.len();
        if face.a as usize >= max || face.b as usize >= max || face.c as usize >= max {
            invalid += 1;
            continue;
        }
        if face.a == face.b || face.b == face.c || face.c == face.a {
            degenerate += 1;
        }
        used.insert(face.a);
        used.insert(face.b);
        used.insert(face.c);
    }
    let orphan = mesh.vertices.len().saturating_sub(used.len());
    let bytes = match current_editing_col_bytes(col) {
        Ok(bytes) => bytes,
        Err(error) => {
            app.status_message = format!(
                "COL issues: current edited mesh cannot be staged: {error}; {invalid} invalid face(s), {degenerate} degenerate face(s), {orphan} orphan vertex/vertices"
            );
            return;
        }
    };
    let entry = ImgEntry {
        img_path: PathBuf::from(&col.name),
        name: col.name.clone(),
        offset: 0,
        size: bytes.len().min(u32::MAX as usize) as u32,
    };
    if parse_col_mesh(&bytes, &entry).is_none() {
        app.status_message =
            "COL issues: current edited mesh serialized but failed parser validation".to_string();
        return;
    }
    let load_issues = validate_col_for_game_load(&col.name, &bytes);
    let load_errors = load_issues
        .iter()
        .filter(|issue| issue.severity == ColLoadIssueSeverity::Error)
        .count();
    let load_warnings = load_issues.len().saturating_sub(load_errors);
    app.status_message = if invalid == 0 && degenerate == 0 && load_errors == 0 {
        format!(
            "COL valid: {} face(s), {} orphan vertex/vertices, {load_warnings} game-load warning(s)",
            mesh.faces.len(),
            orphan
        )
    } else {
        let first_load = load_issues
            .first()
            .map(|issue| format!("; {}", issue.message))
            .unwrap_or_default();
        format!(
            "COL issues: {invalid} invalid face(s), {degenerate} degenerate face(s), {orphan} orphan vertex/vertices, {load_errors} game-load error(s), {load_warnings} warning(s){first_load}"
        )
    };
}

pub(crate) fn editing_stage_modified_entry(app: &mut AppState, name: &str, bytes: Vec<u8>) {
    let key = editing_key(name);
    app.editing.deleted_entries.remove(&key);
    app.editing.modified_entries.insert(key, bytes);
    if let Some(row) = app
        .editing
        .rows
        .iter_mut()
        .find(|row| row.entry.name.eq_ignore_ascii_case(name))
    {
        row.logical_size = app
            .editing
            .modified_entries
            .get(&editing_key(name))
            .map(|bytes| replacement_entry_len(name, bytes))
            .unwrap_or(row.logical_size);
    }
    if let Some(bytes) = app
        .editing
        .modified_entries
        .get(&editing_key(name))
        .cloned()
    {
        refresh_live_asset_from_editing_entry(app, name, &bytes);
    }
}

pub(super) fn editing_stage_added_entry(
    editing: &mut EditingState,
    fallback_img_path: PathBuf,
    name: &str,
    bytes: Vec<u8>,
) {
    let key = editing_key(name);
    let logical_size = replacement_entry_len(name, &bytes);
    let byte_size = bytes.len().min(u32::MAX as usize) as u32;
    editing.modified_entries.insert(key.clone(), bytes);
    editing.deleted_entries.remove(&key);
    if let Some(row) = editing
        .rows
        .iter_mut()
        .find(|row| editing_key(&row.entry.name) == key)
    {
        row.logical_size = logical_size;
        return;
    }
    let img_path = editing
        .img_path
        .clone()
        .or_else(|| editing.rows.first().map(|row| row.entry.img_path.clone()))
        .unwrap_or(fallback_img_path);
    editing.rows.push(EditingImgRow {
        entry: ImgEntry {
            img_path,
            name: name.to_string(),
            offset: 0,
            size: byte_size,
        },
        logical_size,
    });
    editing.added_entries.insert(key);
}

pub(super) fn existing_col_archive(root: &Path, col_name: &str) -> Option<PathBuf> {
    let target = asset_key(col_name, ".col");
    let archives = collect_resource_img_files(root)
        .into_iter()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_none_or(|name| !name.eq_ignore_ascii_case(REPLACEMENT_IMG))
        })
        .collect::<Vec<_>>();
    let mut hinted = None;
    let mut populated = None;
    for path in archives {
        let entries = parse_img(&path);
        if entries
            .iter()
            .any(|entry| editing_key(&entry.name) == target)
        {
            return Some(path);
        }
        if hinted.is_none()
            && path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| lower(stem).contains("col"))
        {
            hinted = Some(path.clone());
        }
        if populated.is_none()
            && entries
                .iter()
                .any(|entry| lower(&entry.name).ends_with(".col"))
        {
            populated = Some(path);
        }
    }
    hinted.or(populated)
}

pub(super) fn generated_col_stages_in_open_archive(
    root: &Path,
    editing: &EditingState,
    col_name: &str,
) -> bool {
    existing_col_archive(root, col_name).is_none_or(|col_archive| {
        editing
            .img_path
            .as_ref()
            .is_some_and(|open_archive| *open_archive == col_archive)
    })
}

pub(super) fn refresh_live_asset_from_editing_entry(app: &mut AppState, name: &str, bytes: &[u8]) {
    let key = lower(name.trim());
    if key.ends_with(".col") {
        let entry = ImgEntry {
            img_path: app
                .editing
                .img_path
                .clone()
                .unwrap_or_else(|| PathBuf::from(name)),
            name: with_ext(name, ".col"),
            offset: 0,
            size: bytes.len().min(u32::MAX as usize) as u32,
        };
        if let Some(mesh) = parse_col_mesh(bytes, &entry) {
            let collision_key = lower(&entry.name);
            invalidate_collision_render_cache(app, &collision_key);
            app.collisions.insert(collision_key, mesh);
        } else if !col_validation_has_errors(&validate_col_for_game_load(&entry.name, bytes)) {
            let collision_key = lower(&entry.name);
            invalidate_collision_render_cache(app, &collision_key);
            app.collisions.remove(&collision_key);
        }
        return;
    }
    if !key.ends_with(".dff") {
        return;
    }
    let raw = parse_dff_mesh(bytes);
    if raw.vertices.is_empty() {
        return;
    }
    let texture_files = collect_texture_files(&app.root);
    if refresh_live_dff_from_raw(app, name, &raw, &texture_files) {
        rebuild_render_cells(app);
    }
}

pub(crate) fn refresh_live_dff_from_raw(
    app: &mut AppState,
    name: &str,
    raw: &RawMesh,
    texture_files: &HashMap<String, PathBuf>,
) -> bool {
    let dff_key = asset_key(name, ".dff");
    let mut txd_scopes = BTreeSet::<Option<String>>::new();
    for placement in &app.placements {
        // Definition::dff is authoritative; Placement::dff is only a cache
        // and can be stale after imports or definition edits. Refreshing from
        // the cache compiled the preview under the wrong mesh/TXD key, making
        // the Preview and optimized Apply paths appear to do nothing.
        if placement_dff_key(placement, &app.definitions) == dff_key {
            txd_scopes
                .insert(definition_txd_name(&app.definitions, &placement.id).map(str::to_owned));
        }
    }
    if txd_scopes.is_empty() {
        txd_scopes.insert(None);
    }
    let mut refreshed = false;
    for txd_scope in txd_scopes {
        refreshed |=
            refresh_live_dff_scope_from_raw(app, name, raw, texture_files, txd_scope.as_deref());
    }
    refreshed
}

/// Refresh only the primary UV stream of every loaded TXD-scoped instance of
/// a DFF. World-scale unwrap does not change triangle order or material slots,
/// so rebuilding texture resolution, bounds, normals, and every RenderPart is
/// unnecessary and dramatically slower on large maps.
pub(super) fn refresh_live_dff_uvs_from_raw(app: &mut AppState, name: &str, raw: &RawMesh) -> bool {
    if raw.uvs.len() != raw.vertices.len() {
        return false;
    }
    let dff_key = asset_key(name, ".dff");
    let mut txd_scopes = BTreeSet::<Option<String>>::new();
    for placement in &app.placements {
        if placement_dff_key(placement, &app.definitions) == dff_key {
            txd_scopes
                .insert(definition_txd_name(&app.definitions, &placement.id).map(str::to_owned));
        }
    }
    if txd_scopes.is_empty() {
        txd_scopes.insert(None);
    }
    let ambient_lift = scene_ambient_lift_from_timecyc(&app.timecyc);
    let mut refreshed = false;
    for txd_scope in txd_scopes {
        let mesh_key = mesh_key_from_dff_txd(&dff_key, txd_scope.as_deref());
        let Some(mesh) = app.meshes.get_mut(&mesh_key) else {
            continue;
        };
        let mut mesh_changed = false;
        for part in &mut mesh.parts {
            let mut part_changed = false;
            for (triangle_slot, face_index) in part.face_indices.iter().copied().enumerate() {
                let Some(triangle) = raw.triangles.get(face_index) else {
                    continue;
                };
                for (corner, vertex_index) in
                    [triangle.a, triangle.b, triangle.c].into_iter().enumerate()
                {
                    let Some(vertex) = part.cpu_vertices.get_mut(triangle_slot * 3 + corner) else {
                        continue;
                    };
                    let Some(uv) = raw.uvs.get(vertex_index as usize).copied() else {
                        continue;
                    };
                    vertex.uv = uv;
                    part_changed = true;
                }
            }
            if part_changed {
                rebuild_render_part_list_with_lift(part, ambient_lift);
                mesh_changed = true;
            }
        }
        refreshed |= mesh_changed;
    }
    refreshed
}

pub(super) fn rebuild_world_cells_for_dff_keys(app: &mut AppState, dff_keys: &HashSet<String>) {
    if dff_keys.is_empty() {
        return;
    }
    let before = PlacementTransformHistorySnapshot {
        placements: app
            .placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                dff_keys.contains(&placement_dff_key(placement, &app.definitions))
            })
            .map(|(index, placement)| (index, placement.clone()))
            .collect(),
    };
    rebuild_render_cells_for_placement_transforms(app, &before);
}

pub(crate) fn refresh_live_dff_scope_from_raw(
    app: &mut AppState,
    name: &str,
    raw: &RawMesh,
    texture_files: &HashMap<String, PathBuf>,
    txd_scope: Option<&str>,
) -> bool {
    let ambient_lift = scene_ambient_lift_from_timecyc(&app.timecyc);
    let dff_key = asset_key(name, ".dff");
    let mesh_key = mesh_key_from_dff_txd(&dff_key, txd_scope);
    if let Some(mut mesh) = compile_render_mesh(
        raw.clone(),
        txd_scope,
        None,
        None,
        texture_files,
        &app.txd_textures,
        &mut app.textures,
        &mut app.textured_parts,
        app.options.textures,
        ambient_lift,
    ) {
        // Compiled DFFs initialize their display color from the day prelight
        // stream. Preserve the user's current Bake-tab preview mode.
        apply_bake_light_mode_to_mesh(&mut mesh, app.bake_settings.light_mode);
        for part in &mut mesh.parts {
            rebuild_render_part_list_with_lift(part, ambient_lift);
        }
        replace_render_mesh(&mut app.meshes, mesh_key, mesh);
        true
    } else {
        false
    }
}

pub(crate) fn refresh_loaded_dff_scope_from_raw(
    app: &mut AppState,
    name: &str,
    raw: &RawMesh,
    txd_scope: Option<&str>,
) -> bool {
    let ambient_lift = scene_ambient_lift_from_timecyc(&app.timecyc);
    let mesh_key = mesh_key_from_dff_txd(&asset_key(name, ".dff"), txd_scope);
    let Some(mut mesh) = compile_render_mesh(
        raw.clone(),
        txd_scope,
        None,
        None,
        &app.texture_files,
        &app.txd_textures,
        &mut app.textures,
        &mut app.textured_parts,
        app.options.textures,
        ambient_lift,
    ) else {
        return false;
    };
    apply_bake_light_mode_to_mesh(&mut mesh, app.bake_settings.light_mode);
    for part in &mut mesh.parts {
        rebuild_render_part_list_with_lift(part, ambient_lift);
    }
    replace_render_mesh(&mut app.meshes, mesh_key, mesh);
    true
}

pub(crate) fn open_editing_img_picker(app: &mut AppState) {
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
            DffPickerKind::EditingOpenFile,
            choose_editing_open_path(start_dir),
        ));
    });
}
