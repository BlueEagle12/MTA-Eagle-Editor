use super::*;

pub(crate) fn open_editing_file(app: &mut AppState, path: PathBuf) {
    let target = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("another asset")
        .to_string();
    if request_discard_editing_context(app, ConfirmAction::OpenEditingFile(path.clone()), &target) {
        return;
    }
    open_editing_file_unchecked(app, path);
}

pub(crate) fn start_create_empty_dff(app: &mut AppState) {
    if editing_dirty(app) {
        app.status_message =
            "Save or discard the current Editing changes before creating a DFF".to_string();
        return;
    }
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return;
    }
    let default_path = app.root.join("new_model.dff");
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::EditingCreateDff,
            choose_create_dff_path(default_path),
        ));
    });
}

pub(crate) fn create_empty_dff_at_path(app: &mut AppState, mut path: PathBuf) -> bool {
    if editing_dirty(app) {
        app.status_message =
            "The new DFF was not created because Editing now has unsaved changes".to_string();
        return false;
    }
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dff"))
    {
        path.set_extension("dff");
    }
    let Some(name) = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
    else {
        app.status_message = "Choose a valid file name for the new DFF".to_string();
        return false;
    };
    let mut raw = RawMesh::default();
    ensure_dff_material_slots(&mut raw, 1);
    let entry = ImgEntry {
        img_path: path.clone(),
        name: name.clone(),
        offset: 0,
        size: 0,
    };
    app.editing.img_path = None;
    app.editing.rows = vec![EditingImgRow {
        entry,
        logical_size: 0,
    }];
    app.editing.selected_row = 0;
    app.editing.scroll = 0.0;
    app.editing.modified_entries.clear();
    app.editing.deleted_entries.clear();
    app.editing.added_entries.clear();
    clear_editing_history(app);
    app.editing.asset = Some(EditingAsset::Dff(EditingDffState {
        name: name.clone(),
        read_only: false,
        raw,
        preview_mesh: None,
        txd_context: None,
        txd_source_label: "No TXD paired".to_string(),
        material_thumbnails: vec![None],
        vehicle_preview: VehicleMaterialPreview::default(),
        vehicle_material_preset_picker_open: false,
        vehicle_dummy_preset_picker_open: false,
        selected_vehicle_frame: 0,
        vehicle_frame_scroll: 0.0,
        selected_internal_component: 0,
        internal_component_scroll: 0.0,
        vehicle_collision_override: None,
        uv_editor: DffUvEditorState::default(),
        selected_material: 0,
        selected_breakable_group: 0,
        fracture_preview_started_at: None,
        selected_face: None,
        selected_faces: BTreeSet::new(),
        emitter_targets_faces: false,
        selected_edges: BTreeSet::new(),
        select_mode: EditingSelectMode::Vertex,
        selected_vertex: None,
        selected_vertices: BTreeSet::new(),
        selected_2dfx: None,
        hovered_face: None,
        hovered_vertex: None,
        hovered_edge: None,
        show_normals: false,
        boolean_box: None,
        freeform_pivot: None,
        dirty: true,
        normalized_warning: false,
        normalized_rewrite_confirmed: true,
        material_scroll: 0.0,
        collision_material_picker_open: false,
        collision_material_picker_search: String::new(),
        collision_material_picker_scroll: 0.0,
        collision_material_picker_scope: CollisionMaterialAssignmentScope::GlobalName,
        texture_picker_open: false,
        texture_picker_edits_material: false,
        texture_picker_scroll: 0.0,
        texture_picker_search: String::new(),
        texture_picker_category: String::new(),
        texture_picker_entries: Vec::new(),
        uv_anim_picker_open: false,
        uv_anim_picker_search: String::new(),
        uv_anim_picker_scroll: 0.0,
        dff_2dfx_type_picker_open: false,
        dff_2dfx_type_picker_search: String::new(),
        dff_2dfx_type_picker_scroll: 0.0,
        dff_2dfx_pending_add_position: None,
        dff_2dfx_corona_preset_picker_open: false,
        dff_2dfx_payload_editor_open: false,
        dff_2dfx_payload_hex: String::new(),
        dff_2dfx_payload_fields: Vec::new(),
        dff_2dfx_payload_active_field: None,
        dff_2dfx_payload_field_scroll: 0.0,
        dff_2dfx_particle_picker_scroll: 0.0,
        panel_tab: 3,
        panel_scroll: 0.0,
        panel_collapsed: dff_default_collapsed(),
        open_models: Vec::new(),
        active_open_model: 0,
        multi_select: false,
    }));
    app.transform_mode = TransformMode::Select;
    app.editing.message = format!("Created new DFF {}", path.display());
    app.status_message =
        "Created an empty DFF; add vertices, make faces, then Write Asset".to_string();
    true
}

pub(crate) fn open_editing_file_unchecked(app: &mut AppState, path: PathBuf) {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "img" {
        open_editing_img_unchecked(app, path);
        return;
    }
    if !matches!(ext.as_str(), "txd" | "dff" | "col") {
        app.status_message = format!("{} is not an IMG, TXD, DFF, or COL file", path.display());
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
    let Ok(bytes) = fs::read(&path) else {
        app.status_message = format!("Could not read {}", path.display());
        return;
    };
    let logical_size = replacement_entry_len(&name, &bytes);
    let entry = ImgEntry {
        img_path: path.clone(),
        name: name.clone(),
        offset: 0,
        size: bytes.len().min(u32::MAX as usize) as u32,
    };
    app.editing.img_path = None;
    app.editing.rows = vec![EditingImgRow {
        entry,
        logical_size,
    }];
    app.editing.selected_row = 0;
    app.editing.scroll = 0.0;
    app.editing.modified_entries.clear();
    app.editing.deleted_entries.clear();
    app.editing.added_entries.clear();
    app.editing
        .modified_entries
        .insert(editing_key(&name), bytes);
    app.editing.asset = None;
    clear_editing_history(app);
    app.editing.message = format!("Opened loose asset {}", path.display());
    app.status_message = app.editing.message.clone();
    editing_open_selected_asset(app);
    // A loose DFF commonly ships beside a same-stem TXD. Index and select it
    // automatically so alpha-aware preview and face ordering work without a
    // manual pairing step.
    if ext == "dff" {
        let paired_txd = path.with_extension("txd");
        if paired_txd.is_file() {
            let txd_name = asset_key(
                paired_txd
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default(),
                ".txd",
            );
            index_standalone_txd_file(&paired_txd, &mut app.txd_textures);
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.txd_context = Some(txd_name.clone());
                dff.txd_source_label = format!("Paired TXD: {txd_name}");
                dff.collision_material_picker_scope = CollisionMaterialAssignmentScope::ExactTxd;
            }
            refresh_editing_dff_preview(app);
        }
    }
}

pub(crate) fn editing_open_selected_asset(app: &mut AppState) {
    let Some(row) = editing_selected_row(app).cloned() else {
        app.status_message = "Select an IMG entry first".to_string();
        return;
    };
    let active_asset_dirty = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if editing_dff_dirty(dff)
    ) || matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Col(col)) if col.dirty
    );
    if active_asset_dirty {
        let current = match app.editing.asset.as_ref() {
            Some(EditingAsset::Dff(dff)) => dff.name.as_str(),
            Some(EditingAsset::Col(col)) => col.name.as_str(),
            Some(EditingAsset::Txd(txd)) => txd.name.as_str(),
            None => "asset",
        };
        app.confirm_dialog = Some(ConfirmDialog {
            action: ConfirmAction::OpenEditingAsset(row),
            title: "Unstaged Editing Changes".to_string(),
            body: format!("Discard unstaged changes to {current}?"),
            detail: "Stage the current DFF/COL first to keep these edits.".to_string(),
            primary_label: "Discard and Open".to_string(),
            secondary_label: None,
            secondary_action: None,
        });
        return;
    }
    editing_open_asset_row(app, row);
}

pub(crate) fn editing_open_asset_row(app: &mut AppState, row: EditingImgRow) {
    let bytes = match editing_entry_bytes(app, &row) {
        Ok(bytes) => bytes,
        Err(err) => {
            app.status_message = err;
            return;
        }
    };
    let key = lower(&row.entry.name);
    app.editing.nested_scroll_focus = None;
    app.editing.scrollbar_drag = None;
    app.editing.texture_category_menu = None;
    app.col_box_face_drag = None;
    app.col_box_hovered_face = None;
    app.col_material_dropdown_open = false;
    app.inspector_edit = None;
    app.context_menu = None;
    if key.ends_with(".txd") {
        let textures = txd_entries_from_bytes(&row.entry.name, &bytes);
        clear_editing_history(app);
        app.editing.asset = Some(EditingAsset::Txd(EditingTxdState {
            name: row.entry.name.clone(),
            textures,
            selected: 0,
            scroll: 0.0,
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
    } else if key.ends_with(".dff") {
        let raw = parse_dff_mesh(&bytes);
        if raw.vertices.is_empty() {
            app.status_message = format!("{} did not parse as a usable DFF", row.entry.name);
            return;
        }
        let bounds = bounds_from_vertices(&raw.vertices);
        let (txd_context, txd_source_label) = resolve_editing_dff_txd_context(app, &row.entry.name);
        let material_thumbnails =
            editing_dff_material_thumbnails(app, &raw, txd_context.as_deref());
        let vehicle_preview = VehicleMaterialPreview::default();
        let preview_mesh = build_editing_dff_preview(
            app,
            &raw,
            txd_context.as_deref(),
            dff_looks_like_vehicle(&raw).then_some(vehicle_preview),
        );
        let collision_material_picker_scope = if txd_context.is_some() {
            CollisionMaterialAssignmentScope::ExactTxd
        } else {
            CollisionMaterialAssignmentScope::GlobalName
        };
        clear_editing_history(app);
        app.editing.asset = Some(EditingAsset::Dff(EditingDffState {
            name: row.entry.name.clone(),
            read_only: false,
            raw,
            preview_mesh,
            txd_context,
            txd_source_label,
            material_thumbnails,
            vehicle_preview,
            vehicle_material_preset_picker_open: false,
            vehicle_dummy_preset_picker_open: false,
            selected_vehicle_frame: 0,
            vehicle_frame_scroll: 0.0,
            selected_internal_component: 0,
            internal_component_scroll: 0.0,
            vehicle_collision_override: None,
            uv_editor: DffUvEditorState::default(),
            selected_material: 0,
            selected_breakable_group: 0,
            fracture_preview_started_at: None,
            selected_face: None,
            selected_faces: BTreeSet::new(),
            emitter_targets_faces: false,
            selected_edges: BTreeSet::new(),
            select_mode: EditingSelectMode::Vertex,
            selected_vertex: None,
            selected_vertices: BTreeSet::new(),
            selected_2dfx: None,
            hovered_face: None,
            hovered_vertex: None,
            hovered_edge: None,
            show_normals: false,
            boolean_box: None,
            freeform_pivot: None,
            dirty: false,
            normalized_warning: true,
            normalized_rewrite_confirmed: false,
            material_scroll: 0.0,
            collision_material_picker_open: false,
            collision_material_picker_search: String::new(),
            collision_material_picker_scroll: 0.0,
            collision_material_picker_scope,
            texture_picker_open: false,
            texture_picker_edits_material: false,
            texture_picker_scroll: 0.0,
            texture_picker_search: String::new(),
            texture_picker_category: String::new(),
            texture_picker_entries: Vec::new(),
            uv_anim_picker_open: false,
            uv_anim_picker_search: String::new(),
            uv_anim_picker_scroll: 0.0,
            dff_2dfx_type_picker_open: false,
            dff_2dfx_type_picker_search: String::new(),
            dff_2dfx_type_picker_scroll: 0.0,
            dff_2dfx_pending_add_position: None,
            dff_2dfx_corona_preset_picker_open: false,
            dff_2dfx_payload_editor_open: false,
            dff_2dfx_payload_hex: String::new(),
            dff_2dfx_payload_fields: Vec::new(),
            dff_2dfx_payload_active_field: None,
            dff_2dfx_payload_field_scroll: 0.0,
            dff_2dfx_particle_picker_scroll: 0.0,
            panel_tab: 0,
            panel_scroll: 0.0,
            panel_collapsed: dff_default_collapsed(),
            open_models: Vec::new(),
            active_open_model: 0,
            multi_select: false,
        }));
        frame_editing_camera(app, bounds);
        // A DFF whose textures cannot be resolved renders untextured and its
        // material list is useless, so offer to pair a TXD straight away rather
        // than letting the user discover the problem in the viewport.
        maybe_prompt_dff_txd_pairing(app);
    } else if key.ends_with(".col") {
        let mut local = row.entry.clone();
        local.offset = 0;
        local.size = bytes.len().min(u32::MAX as usize) as u32;
        if let Some((mut mesh, source_model)) = parse_col_mesh_with_identity(&bytes, &local) {
            let mut capsules = valid_capsules_for_mesh(
                &mut mesh,
                load_collision_capsules(&app.root, &row.entry.name),
            );
            let mut cuboids = valid_cuboids_for_mesh(
                &mut mesh,
                load_collision_cuboids(&app.root, &row.entry.name),
            );
            let _ = sync_generated_primitive_face_ranges(&mesh, &mut capsules, &mut cuboids);
            clear_editing_history(app);
            app.editing.asset = Some(EditingAsset::Col(EditingColState {
                name: row.entry.name.clone(),
                mesh,
                bytes,
                source_model,
                embedded_vehicle_dff: false,
                embedded_source_dff_bytes: None,
                dff_overlay: None,
                dff_overlay_name: None,
                dff_overlay_visible: true,
                editing_shadow: false,
                selected_face: 0,
                selected_faces: BTreeSet::new(),
                selected_edges: BTreeSet::new(),
                select_mode: EditingSelectMode::Vertex,
                face_scroll: 0.0,
                primitive_scroll: 0.0,
                selected_vertex: 0,
                selected_primitive: None,
                capsules,
                cuboids,
                box_pick_enabled: true,
                selected_vertices: BTreeSet::new(),
                hovered_face: None,
                hovered_vertex: None,
                dirty: false,
                panel_scroll: 0.0,
                panel_collapsed: col_default_collapsed(),
            }));
            refresh_editing_col_dff_overlay(app);
            if let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() {
                frame_editing_camera(app, col.mesh.bounds);
            }
            start_editing_col_cuboid_audit(app);
        } else {
            app.status_message = format!("{} did not parse as a supported COL", row.entry.name);
        }
    } else {
        app.status_message = format!("{} is not a supported editor type", row.entry.name);
    }
}

pub(crate) fn editing_update_txd_preview(app: &mut AppState) {
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() else {
        return;
    };
    txd.preview_texture = txd
        .textures
        .get(txd.selected)
        .and_then(|entry| entry.thumbnail.clone());
    txd.preview_zoom = 1.0;
    txd.preview_pan = Vec2::ZERO;
    txd.preview_dragging = false;
}

pub(crate) fn update_editing_txd_preview_input(
    app: &mut AppState,
    mouse: Vec2,
    wheel_y: f32,
) -> bool {
    let preview = editing_txd_preview_rect();
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() else {
        return false;
    };
    if txd.preview_texture.is_none() {
        txd.preview_dragging = false;
        return false;
    }

    let over_preview = preview.contains(mouse);
    if over_preview && wheel_y.abs() > f32::EPSILON {
        let old_zoom = txd.preview_zoom;
        let new_zoom = (old_zoom * 1.15_f32.powf(wheel_y)).clamp(0.1, 32.0);
        let center = preview.center() + txd.preview_pan;
        let ratio = new_zoom / old_zoom;
        txd.preview_pan += (mouse - center) * (1.0 - ratio);
        txd.preview_zoom = new_zoom;
        return true;
    }

    let pan_button_down =
        is_mouse_button_down(MouseButton::Left) || is_mouse_button_down(MouseButton::Middle);
    let pan_button_pressed =
        is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Middle);
    if over_preview && pan_button_pressed {
        txd.preview_dragging = true;
        txd.preview_drag_last = mouse;
        return true;
    }
    if txd.preview_dragging {
        if pan_button_down {
            txd.preview_pan += mouse - txd.preview_drag_last;
            txd.preview_drag_last = mouse;
            return true;
        }
        txd.preview_dragging = false;
    }
    false
}

pub(super) fn material_face_count(raw: &RawMesh, material: usize) -> usize {
    raw.triangles
        .iter()
        .filter(|tri| tri.material as usize == material)
        .count()
}

pub(super) fn dff_face_indices_with_material(raw: &RawMesh, material: usize) -> BTreeSet<usize> {
    raw.triangles
        .iter()
        .enumerate()
        .filter_map(|(face, triangle)| (triangle.material as usize == material).then_some(face))
        .collect()
}

pub(crate) fn editing_select_all_dff_material_faces(
    app: &mut AppState,
    dff_name: &str,
    material: usize,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if !dff.name.eq_ignore_ascii_case(dff_name) || material >= dff_material_slot_count(&dff.raw) {
        app.status_message = "The selected DFF material is no longer available".to_string();
        return false;
    }
    let faces = dff_face_indices_with_material(&dff.raw, material);
    dff.selected_material = material;
    dff.select_mode = EditingSelectMode::Face;
    dff.selected_face = faces.iter().next_back().copied();
    dff.selected_faces = faces;
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.selected_2dfx = None;
    sync_dff_uv_editor_material(dff);
    app.transform_mode = TransformMode::Select;
    let count = dff.selected_faces.len();
    app.status_message = format!(
        "Selected all {count} face{} using material #{material:02}",
        if count == 1 { "" } else { "s" }
    );
    count > 0
}

pub(super) fn raw_face_area_sums(raw: &RawMesh) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; raw.vertices.len()];
    for tri in &raw.triangles {
        let a = tri.a as usize;
        let b = tri.b as usize;
        let c = tri.c as usize;
        if a >= raw.vertices.len() || b >= raw.vertices.len() || c >= raw.vertices.len() {
            continue;
        }
        let pa = to_mq(raw.vertices[a]);
        let pb = to_mq(raw.vertices[b]);
        let pc = to_mq(raw.vertices[c]);
        // RawMesh triangles use RenderWare's clockwise front-face order.
        // Match the importer and normalized writer so topology edits do not
        // regenerate every authored normal toward the back face.
        // Keep the cross product unnormalised: its magnitude is twice the
        // triangle area, matching Blender's face-area weighted normal average.
        let normal = (pc - pa).cross(pb - pa);
        sums[a] += normal;
        sums[b] += normal;
        sums[c] += normal;
    }
    sums
}

pub(super) fn normalized_v3(normal: Vec3) -> V3 {
    let normal = normal.normalize_or_zero();
    V3 {
        x: normal.x,
        y: normal.y,
        z: normal.z,
    }
}

// RenderWare stores authored normals per vertex rather than carrying a
// Blender-style sharp-edge flag.  A sharp edge in a stock DFF is therefore a
// pair of coincident split vertices whose normals differ.  Use a small spatial
// quantisation so normal-compressed/round-tripped LC, VC and SA meshes still
// identify their matching split vertices without joining genuinely separate
// nearby geometry.
pub(super) const DFF_SMOOTH_NORMAL_DOT: f32 = 0.999;
pub(super) const DFF_NORMAL_POSITION_SCALE: f32 = 100_000.0;

pub(super) type DffNormalPositionKey = (i32, i32, i32);

pub(super) fn dff_normal_position_key(vertex: V3) -> DffNormalPositionKey {
    (
        (vertex.x * DFF_NORMAL_POSITION_SCALE).round() as i32,
        (vertex.y * DFF_NORMAL_POSITION_SCALE).round() as i32,
        (vertex.z * DFF_NORMAL_POSITION_SCALE).round() as i32,
    )
}

/// Infer native DFF sharp edges from split-vertex normals. Boundary edges are
/// not treated as authored sharp edges, and duplicated UV/material seams stay
/// smooth when their normals agree.
pub(crate) fn inferred_dff_sharp_edges(raw: &RawMesh) -> Vec<(V3, V3)> {
    if raw.normals.len() != raw.vertices.len() {
        return Vec::new();
    }

    type EdgeKey = (DffNormalPositionKey, DffNormalPositionKey);
    let mut occurrences = HashMap::<EdgeKey, Vec<(Vec3, Vec3, V3, V3)>>::new();
    for tri in &raw.triangles {
        let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
        if indices
            .iter()
            .any(|index| *index >= raw.vertices.len() || *index >= raw.normals.len())
        {
            continue;
        }
        for (a, b) in [
            (indices[0], indices[1]),
            (indices[1], indices[2]),
            (indices[2], indices[0]),
        ] {
            let pa = raw.vertices[a];
            let pb = raw.vertices[b];
            let ka = dff_normal_position_key(pa);
            let kb = dff_normal_position_key(pb);
            let na = to_mq(raw.normals[a]).normalize_or_zero();
            let nb = to_mq(raw.normals[b]).normalize_or_zero();
            let (key, occurrence) = if ka <= kb {
                ((ka, kb), (na, nb, pa, pb))
            } else {
                ((kb, ka), (nb, na, pb, pa))
            };
            occurrences.entry(key).or_default().push(occurrence);
        }
    }

    occurrences
        .into_values()
        .filter_map(|sides| {
            if sides.len() < 2 {
                return None;
            }
            let sharp = sides.iter().enumerate().any(|(index, left)| {
                sides.iter().skip(index + 1).any(|right| {
                    left.0.length_squared() > 0.0001
                        && left.1.length_squared() > 0.0001
                        && right.0.length_squared() > 0.0001
                        && right.1.length_squared() > 0.0001
                        && (left.0.dot(right.0) < DFF_SMOOTH_NORMAL_DOT
                            || left.1.dot(right.1) < DFF_SMOOTH_NORMAL_DOT)
                })
            });
            sharp.then(|| (sides[0].2, sides[0].3))
        })
        .collect()
}

pub(super) fn mark_raw_breakables_stale(raw: &mut RawMesh) {
    // Fracture debris is an independent mesh whose source-face mapping and
    // positions no longer describe the intact mesh after a geometry edit.
    for breakable in raw
        .components
        .iter_mut()
        .filter_map(|component| component.breakable.as_mut())
    {
        breakable.stale = true;
    }
}

/// Rebuild using only vertex identity. Coincident split vertices remain
/// independent, so this is used when deliberately creating hard boundaries.
pub(super) fn recalc_raw_normals_topological(raw: &mut RawMesh) {
    raw.normals = raw_face_area_sums(raw)
        .into_iter()
        .map(normalized_v3)
        .collect();
    sync_single_dff_component_ranges(raw);
    mark_raw_breakables_stale(raw);
}

/// Area-weighted rebuild that preserves authored smoothing groups. Coincident
/// UV/split vertices with matching existing normals stay smooth together;
/// vertices whose authored normals differ remain a hard boundary.
pub(crate) fn recalc_raw_normals(raw: &mut RawMesh) {
    let face_sums = raw_face_area_sums(raw);
    let previous = (raw.normals.len() == raw.vertices.len()).then(|| raw.normals.clone());
    let mut positions = HashMap::<DffNormalPositionKey, Vec<usize>>::new();
    for (index, vertex) in raw.vertices.iter().enumerate() {
        positions
            .entry(dff_normal_position_key(*vertex))
            .or_default()
            .push(index);
    }
    let mut rebuilt = vec![V3::default(); raw.vertices.len()];
    for coincident in positions.values() {
        let mut clusters = Vec::<(Vec3, Vec<usize>)>::new();
        for index in coincident {
            let prior = previous
                .as_ref()
                .and_then(|normals| normals.get(*index))
                .map(|normal| to_mq(*normal).normalize_or_zero())
                .filter(|normal| normal.length_squared() > 0.0001);
            let target = if let Some(prior) = prior {
                clusters.iter().position(|(representative, _)| {
                    representative.length_squared() > 0.0001
                        && representative.dot(prior) >= DFF_SMOOTH_NORMAL_DOT
                })
            } else {
                clusters
                    .iter()
                    .position(|(representative, _)| representative.length_squared() <= 0.0001)
            };
            if let Some(target) = target {
                clusters[target].1.push(*index);
            } else {
                clusters.push((prior.unwrap_or(Vec3::ZERO), vec![*index]));
            }
        }
        if previous.is_none() && clusters.len() > 1 {
            let all = clusters
                .drain(..)
                .flat_map(|(_, indices)| indices)
                .collect::<Vec<_>>();
            clusters.push((Vec3::ZERO, all));
        }
        for (_, indices) in clusters {
            let sum = indices
                .iter()
                .fold(Vec3::ZERO, |sum, index| sum + face_sums[*index]);
            let normal = normalized_v3(sum);
            for index in indices {
                rebuilt[index] = normal;
            }
        }
    }
    raw.normals = rebuilt;
    sync_single_dff_component_ranges(raw);
    mark_raw_breakables_stale(raw);
}

pub(super) fn selected_dff_faces(dff: &EditingDffState) -> BTreeSet<usize> {
    dff_selected_face_set(dff)
        .into_iter()
        .filter(|face| *face < dff.raw.triangles.len())
        .collect()
}

pub(super) fn editing_multi_selected_model_indices(dff: &EditingDffState) -> Vec<usize> {
    dff.open_models
        .iter()
        .enumerate()
        .filter_map(|(index, model)| {
            let selected = match dff.select_mode {
                EditingSelectMode::Face => {
                    model.selected_face.is_some() || !model.selected_faces.is_empty()
                }
                EditingSelectMode::Edge => !model.selected_edges.is_empty(),
                EditingSelectMode::Vertex => {
                    model.selected_vertex.is_some() || !model.selected_vertices.is_empty()
                }
            };
            selected.then_some(index)
        })
        .collect()
}

pub(super) fn apply_dff_operation_to_multi_selection(
    app: &mut AppState,
    label: &str,
    operation: fn(&mut AppState) -> bool,
) -> Option<bool> {
    let (enabled, original, indices) = match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            sync_active_open_dff_model(dff);
            (
                dff.multi_select && dff.open_models.len() > 1,
                dff.active_open_model,
                editing_multi_selected_model_indices(dff),
            )
        }
        _ => return None,
    };
    if !enabled || indices.len() <= 1 {
        return None;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.multi_select = false;
    }
    let mut changed = 0usize;
    for index in indices.iter().copied() {
        let _ = activate_open_dff_model(app, index);
        if operation(app) {
            changed += 1;
        }
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            sync_active_open_dff_model(dff);
        }
    }
    let _ = activate_open_dff_model(app, original);
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.multi_select = true;
    }
    refresh_editing_dff_preview(app);
    app.status_message = format!("{label} across {changed} selected model(s)");
    Some(changed > 0)
}

pub(super) fn apply_dff_void_operation_to_multi_selection(
    app: &mut AppState,
    label: &str,
    operation: fn(&mut AppState),
) -> bool {
    let (enabled, original, indices) = match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            sync_active_open_dff_model(dff);
            (
                dff.multi_select && dff.open_models.len() > 1,
                dff.active_open_model,
                editing_multi_selected_model_indices(dff),
            )
        }
        _ => return false,
    };
    if !enabled || indices.len() <= 1 {
        return false;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.multi_select = false;
    }
    for index in indices.iter().copied() {
        let _ = activate_open_dff_model(app, index);
        operation(app);
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            sync_active_open_dff_model(dff);
        }
    }
    let _ = activate_open_dff_model(app, original);
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.multi_select = true;
    }
    refresh_editing_dff_preview(app);
    app.status_message = format!("{label} across {} selected model(s)", indices.len());
    true
}

/// Isolate selected face corners that are also used by unselected faces. DFF
/// stores one normal per vertex, so this is the loop-normal split required to
/// author selected normals without changing neighbouring faces.
pub(super) fn isolate_selected_normal_corners(raw: &mut RawMesh, selected: &BTreeSet<usize>) {
    let mut selected_use = BTreeSet::new();
    let mut unselected_use = BTreeSet::new();
    for (face, tri) in raw.triangles.iter().enumerate() {
        let target = if selected.contains(&face) {
            &mut selected_use
        } else {
            &mut unselected_use
        };
        target.extend([tri.a as usize, tri.b as usize, tri.c as usize]);
    }
    let shared = selected_use
        .intersection(&unselected_use)
        .copied()
        .collect::<Vec<_>>();
    let mut remap = BTreeMap::new();
    for vertex in shared {
        if vertex < raw.vertices.len() {
            let copy = raw_append_vertex_copy(raw, vertex);
            remap.insert(vertex, copy);
        }
    }
    for face in selected {
        let Some(tri) = raw.triangles.get_mut(*face) else {
            continue;
        };
        for corner in [&mut tri.a, &mut tri.b, &mut tri.c] {
            if let Some(copy) = remap.get(&(*corner as usize)) {
                *corner = *copy as u32;
            }
        }
    }
}

pub(super) fn author_selected_dff_normals(app: &mut AppState, area_weighted: bool) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = selected_dff_faces(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF face(s) to author normals".to_string();
        return false;
    }
    isolate_selected_normal_corners(&mut dff.raw, &selected);
    if dff.raw.normals.len() != dff.raw.vertices.len() {
        recalc_raw_normals(&mut dff.raw);
    }
    let mut sums = HashMap::<DffNormalPositionKey, Vec3>::new();
    let mut corners = Vec::new();
    for face in &selected {
        let Some(tri) = dff.raw.triangles.get(*face).copied() else {
            continue;
        };
        let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
        if indices.iter().any(|index| *index >= dff.raw.vertices.len()) {
            continue;
        }
        let pa = to_mq(dff.raw.vertices[indices[0]]);
        let pb = to_mq(dff.raw.vertices[indices[1]]);
        let pc = to_mq(dff.raw.vertices[indices[2]]);
        let cross = (pc - pa).cross(pb - pa);
        let contribution = if area_weighted {
            cross
        } else {
            cross.normalize_or_zero()
        };
        for index in indices {
            let key = dff_normal_position_key(dff.raw.vertices[index]);
            *sums.entry(key).or_default() += contribution;
            corners.push((index, key));
        }
    }
    for (index, key) in corners {
        let normal = sums
            .get(&key)
            .copied()
            .unwrap_or(Vec3::Z)
            .normalize_or_zero();
        dff.raw.normals[index] = from_mq(normal);
    }
    dff.dirty = true;
    app.status_message = format!(
        "Authored {} normals for {} selected face(s)",
        if area_weighted {
            "area-weighted"
        } else {
            "smooth"
        },
        selected.len()
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_shade_selected_dff_smooth(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Smoothed normals",
        editing_shade_selected_dff_smooth,
    ) {
        return changed;
    }
    author_selected_dff_normals(app, false)
}

pub(crate) fn editing_area_weight_selected_dff_normals(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Area-weighted normals",
        editing_area_weight_selected_dff_normals,
    ) {
        return changed;
    }
    author_selected_dff_normals(app, true)
}

pub(crate) fn editing_shade_selected_dff_flat(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Flat shaded faces",
        editing_shade_selected_dff_flat,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = selected_dff_faces(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF face(s) to shade flat".to_string();
        return false;
    }
    let source = dff.raw.triangles.clone();
    let mut use_counts = vec![0usize; dff.raw.vertices.len()];
    for triangle in &source {
        for index in [
            triangle.a as usize,
            triangle.b as usize,
            triangle.c as usize,
        ] {
            if let Some(count) = use_counts.get_mut(index) {
                *count += 1;
            }
        }
    }
    for face in &selected {
        let Some(tri) = source.get(*face).copied() else {
            continue;
        };
        let src = [tri.a as usize, tri.b as usize, tri.c as usize];
        if src.iter().any(|index| *index >= dff.raw.vertices.len()) {
            continue;
        }
        let dst = src.map(|index| {
            if use_counts[index] > 1 {
                raw_append_vertex_copy(&mut dff.raw, index) as u32
            } else {
                index as u32
            }
        });
        dff.raw.triangles[*face].a = dst[0];
        dff.raw.triangles[*face].b = dst[1];
        dff.raw.triangles[*face].c = dst[2];
    }
    if dff.raw.components.len() <= 1 {
        compact_raw_vertices(&mut dff.raw);
    }
    recalc_raw_normals_topological(&mut dff.raw);
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!("Shaded {} selected DFF face(s) flat", selected.len());
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_mark_selected_dff_edges_sharp(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Marked sharp edges",
        editing_mark_selected_dff_edges_sharp,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = dff_selected_edge_set(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF edge(s) to mark sharp".to_string();
        return false;
    }
    let source = dff.raw.triangles.clone();
    let mut face_vertices = BTreeSet::<(usize, usize)>::new();
    for edge in &selected {
        let incident = source
            .iter()
            .enumerate()
            .filter_map(|(face, tri)| {
                dff_triangle_edge_vertices(tri)
                    .contains(edge)
                    .then_some(face)
            })
            .collect::<Vec<_>>();
        for face in incident.into_iter().skip(1) {
            face_vertices.insert((face, edge.0));
            face_vertices.insert((face, edge.1));
        }
    }
    if face_vertices.is_empty() {
        app.status_message = "Selected DFF edges are boundary edges or no longer exist".to_string();
        return false;
    }
    let mut copies = BTreeMap::new();
    for &(face, vertex) in &face_vertices {
        if vertex < dff.raw.vertices.len() {
            copies.insert((face, vertex), raw_append_vertex_copy(&mut dff.raw, vertex));
        }
    }
    for (face, vertex) in face_vertices {
        let Some(tri) = dff.raw.triangles.get_mut(face) else {
            continue;
        };
        let Some(copy) = copies.get(&(face, vertex)).copied() else {
            continue;
        };
        for corner in [&mut tri.a, &mut tri.b, &mut tri.c] {
            if *corner as usize == vertex {
                *corner = copy as u32;
            }
        }
    }
    recalc_raw_normals_topological(&mut dff.raw);
    dff.selected_edges.clear();
    dff.dirty = true;
    app.status_message = format!("Marked {} DFF edge(s) sharp", selected.len());
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_flip_selected_dff_faces(app: &mut AppState) -> bool {
    if let Some(changed) = apply_dff_operation_to_multi_selection(
        app,
        "Flipped faces",
        editing_flip_selected_dff_faces,
    ) {
        return changed;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = selected_dff_faces(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF face(s) to flip".to_string();
        return false;
    }
    for face in &selected {
        if let Some(triangle) = dff.raw.triangles.get_mut(*face) {
            std::mem::swap(&mut triangle.b, &mut triangle.c);
        }
    }
    recalc_raw_normals(&mut dff.raw);
    dff.dirty = true;
    app.status_message = format!(
        "Flipped winding and normals for {} selected DFF face(s)",
        selected.len()
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn editing_toggle_dff_normal_preview(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    dff.show_normals = !dff.show_normals;
    app.status_message = if dff.show_normals {
        "DFF normal preview enabled"
    } else {
        "DFF normal preview disabled"
    }
    .to_string();
    true
}

pub(super) fn ensure_raw_uvs(raw: &mut RawMesh) {
    if raw.uvs.len() == raw.vertices.len() {
        return;
    }
    if raw.vertices.is_empty() {
        raw.uvs.clear();
        return;
    }
    let bounds = bounds_from_vertices(&raw.vertices);
    let size = bounds.max - bounds.min;
    let sx = size.x.abs().max(0.001);
    let sy = size.y.abs().max(0.001);
    raw.uvs = raw
        .vertices
        .iter()
        .map(|vertex| V2 {
            u: (vertex.x - bounds.min.x) / sx,
            v: (vertex.y - bounds.min.y) / sy,
        })
        .collect();
}

#[allow(dead_code)]
pub(super) fn planar_unwrap_raw_vertices(raw: &mut RawMesh, vertices: &BTreeSet<usize>) -> usize {
    if vertices.is_empty() {
        return 0;
    }
    ensure_raw_uvs(raw);
    let mut min = V3 {
        x: f32::INFINITY,
        y: f32::INFINITY,
        z: f32::INFINITY,
    };
    let mut max = V3 {
        x: f32::NEG_INFINITY,
        y: f32::NEG_INFINITY,
        z: f32::NEG_INFINITY,
    };
    for idx in vertices {
        let Some(vertex) = raw.vertices.get(*idx) else {
            continue;
        };
        min.x = min.x.min(vertex.x);
        min.y = min.y.min(vertex.y);
        min.z = min.z.min(vertex.z);
        max.x = max.x.max(vertex.x);
        max.y = max.y.max(vertex.y);
        max.z = max.z.max(vertex.z);
    }
    let extent = V3 {
        x: max.x - min.x,
        y: max.y - min.y,
        z: max.z - min.z,
    };
    let (u_axis, v_axis) = if extent.x <= extent.y && extent.x <= extent.z {
        (1usize, 2usize)
    } else if extent.y <= extent.x && extent.y <= extent.z {
        (0usize, 2usize)
    } else {
        (0usize, 1usize)
    };
    let axis_value = |vertex: V3, axis: usize| match axis {
        0 => vertex.x,
        1 => vertex.y,
        _ => vertex.z,
    };
    let axis_min = |axis: usize| match axis {
        0 => min.x,
        1 => min.y,
        _ => min.z,
    };
    let axis_extent = |axis: usize| match axis {
        0 => extent.x.abs().max(0.001),
        1 => extent.y.abs().max(0.001),
        _ => extent.z.abs().max(0.001),
    };
    let mut changed = 0usize;
    for idx in vertices {
        let Some(vertex) = raw.vertices.get(*idx).copied() else {
            continue;
        };
        if let Some(uv) = raw.uvs.get_mut(*idx) {
            uv.u = (axis_value(vertex, u_axis) - axis_min(u_axis)) / axis_extent(u_axis);
            uv.v = (axis_value(vertex, v_axis) - axis_min(v_axis)) / axis_extent(v_axis);
            changed += 1;
        }
    }
    changed
}

pub(super) fn uv_v3_sub(a: V3, b: V3) -> V3 {
    V3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

pub(super) fn uv_v3_dot(a: V3, b: V3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub(super) fn uv_v3_cross(a: V3, b: V3) -> V3 {
    V3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

pub(super) fn uv_v3_scale(value: V3, scale: f32) -> V3 {
    V3 {
        x: value.x * scale,
        y: value.y * scale,
        z: value.z * scale,
    }
}

pub(super) fn uv_v3_normalized(value: V3) -> Option<V3> {
    let length = uv_v3_dot(value, value).sqrt();
    (length > 0.00001).then(|| uv_v3_scale(value, 1.0 / length))
}

/// Continue the UV mapping of the closest existing face onto vertices which
/// did not belong to geometry before this fill. Boundary vertices already
/// carry the exact UVs of the surrounding road/terrain and must not move.
pub(super) fn contextualize_created_face_uvs(
    raw: &mut RawMesh,
    polygon: &[usize],
    first_created_face: usize,
    material: u16,
) -> usize {
    let referenced_before = raw.triangles[..first_created_face]
        .iter()
        .flat_map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .collect::<BTreeSet<_>>();
    let targets = polygon
        .iter()
        .copied()
        .filter(|index| !referenced_before.contains(index))
        .collect::<BTreeSet<_>>();
    if targets.is_empty() {
        // Filling a hole reuses its boundary vertex records, so its UV border
        // is already an exact continuation of every adjacent face.
        return 0;
    }
    ensure_raw_uvs(raw);
    let centroid = polygon
        .iter()
        .filter_map(|index| raw.vertices.get(*index).copied())
        .fold(Vec3::ZERO, |sum, point| sum + to_mq(point))
        / polygon.len().max(1) as f32;
    let polygon_normal = polygon
        .iter()
        .enumerate()
        .fold(Vec3::ZERO, |mut normal, (slot, index)| {
            let Some(current) = raw.vertices.get(*index).map(|point| to_mq(*point)) else {
                return normal;
            };
            let Some(next) = raw
                .vertices
                .get(polygon[(slot + 1) % polygon.len()])
                .map(|point| to_mq(*point))
            else {
                return normal;
            };
            normal.x += (current.y - next.y) * (current.z + next.z);
            normal.y += (current.z - next.z) * (current.x + next.x);
            normal.z += (current.x - next.x) * (current.y + next.y);
            normal
        })
        .normalize_or_zero();

    let has_matching_material = raw.triangles[..first_created_face]
        .iter()
        .any(|triangle| triangle.material == material);
    let source = raw.triangles[..first_created_face]
        .iter()
        .filter(|triangle| !has_matching_material || triangle.material == material)
        .filter_map(|triangle| {
            let indices = [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ];
            if indices
                .iter()
                .any(|index| *index >= raw.vertices.len() || *index >= raw.uvs.len())
            {
                return None;
            }
            let points = indices.map(|index| to_mq(raw.vertices[index]));
            let face_normal = (points[1] - points[0])
                .cross(points[2] - points[0])
                .normalize_or_zero();
            if face_normal.length_squared() <= 0.000001 {
                return None;
            }
            let face_center = (points[0] + points[1] + points[2]) / 3.0;
            let alignment = face_normal.dot(polygon_normal).abs();
            let score = face_center.distance_squared(centroid) * (2.0 - alignment);
            Some((score, indices, points))
        })
        .min_by(|(a, ..), (b, ..)| a.total_cmp(b));
    let Some((_, source_indices, source_points)) = source else {
        return 0;
    };
    let edge_u = source_points[1] - source_points[0];
    let edge_v = source_points[2] - source_points[0];
    let uu = edge_u.dot(edge_u);
    let uv = edge_u.dot(edge_v);
    let vv = edge_v.dot(edge_v);
    let determinant = uu * vv - uv * uv;
    if determinant.abs() <= 0.00000001 {
        return 0;
    }
    let coefficients = |point: Vec3| {
        let delta = point - source_points[0];
        let du = delta.dot(edge_u);
        let dv = delta.dot(edge_v);
        (
            (du * vv - dv * uv) / determinant,
            (dv * uu - du * uv) / determinant,
        )
    };
    let source_primary = source_indices.map(|index| raw.uvs[index]);
    for target in &targets {
        let Some(point) = raw.vertices.get(*target).map(|point| to_mq(*point)) else {
            continue;
        };
        let (a, b) = coefficients(point);
        raw.uvs[*target] = V2 {
            u: source_primary[0].u
                + a * (source_primary[1].u - source_primary[0].u)
                + b * (source_primary[2].u - source_primary[0].u),
            v: source_primary[0].v
                + a * (source_primary[1].v - source_primary[0].v)
                + b * (source_primary[2].v - source_primary[0].v),
        };
        for set in &mut raw.secondary_uvs {
            if set.len() != raw.vertices.len() {
                continue;
            }
            let source_uvs = source_indices.map(|index| set[index]);
            set[*target] = V2 {
                u: source_uvs[0].u
                    + a * (source_uvs[1].u - source_uvs[0].u)
                    + b * (source_uvs[2].u - source_uvs[0].u),
                v: source_uvs[0].v
                    + a * (source_uvs[1].v - source_uvs[0].v)
                    + b * (source_uvs[2].v - source_uvs[0].v),
            };
        }
    }
    targets.len()
}

/// Projects a selected polygon in its own orientation. The least-vertical boundary
/// edges are treated as its bottom/top edges; averaging their directions keeps a
/// slightly tapered or imperfectly modeled face upright instead of favoring just
/// one triangle edge.
pub(super) fn face_aligned_unwrap_raw_vertices(
    raw: &mut RawMesh,
    vertices: &BTreeSet<usize>,
    faces: &BTreeSet<usize>,
) -> usize {
    if vertices.is_empty() || faces.is_empty() {
        return 0;
    }

    let mut boundary_edges_by_position = BTreeMap::<([i32; 3], [i32; 3]), (usize, V3, V3)>::new();
    let mut normal_sum = V3::default();
    let mut reference_normal = None;
    for face_idx in faces {
        let Some(indices) = raw_triangle_indices(raw, *face_idx) else {
            continue;
        };
        let a = raw.vertices[indices[0]];
        let ab = uv_v3_sub(raw.vertices[indices[1]], a);
        let ac = uv_v3_sub(raw.vertices[indices[2]], a);
        let mut normal = uv_v3_cross(ab, ac);
        if uv_v3_dot(normal, normal) <= 0.00000001 {
            continue;
        }
        if let Some(reference) = reference_normal {
            if uv_v3_dot(normal, reference) < 0.0 {
                normal = uv_v3_scale(normal, -1.0);
            }
        } else {
            reference_normal = Some(normal);
        }
        normal_sum.x += normal.x;
        normal_sum.y += normal.y;
        normal_sum.z += normal.z;
        for (a_idx, b_idx) in [
            (indices[0], indices[1]),
            (indices[1], indices[2]),
            (indices[2], indices[0]),
        ] {
            let a = raw.vertices[a_idx];
            let b = raw.vertices[b_idx];
            let (Ok(a_key), Ok(b_key)) = (
                linked_selection_position_key(a),
                linked_selection_position_key(b),
            ) else {
                continue;
            };
            let key = if a_key <= b_key {
                (a_key, b_key)
            } else {
                (b_key, a_key)
            };
            let entry = boundary_edges_by_position.entry(key).or_insert((0, a, b));
            entry.0 += 1;
        }
    }
    let Some(normal) =
        uv_v3_normalized(normal_sum).or_else(|| reference_normal.and_then(uv_v3_normalized))
    else {
        return 0;
    };

    let world_up = V3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };
    let projected_up = uv_v3_sub(world_up, uv_v3_scale(normal, uv_v3_dot(world_up, normal)));
    let up_hint = uv_v3_normalized(projected_up);

    let mut boundary_edges = Vec::<(V3, f32)>::new();
    for (_, (count, a, b)) in boundary_edges_by_position {
        if count != 1 {
            continue;
        }
        let edge = uv_v3_sub(b, a);
        let length = uv_v3_dot(edge, edge).sqrt();
        if let Some(direction) = uv_v3_normalized(edge) {
            boundary_edges.push((direction, length));
        }
    }
    if boundary_edges.is_empty() {
        return 0;
    }

    let seed = if let Some(up) = up_hint {
        boundary_edges
            .iter()
            .min_by(|(a_dir, a_len), (b_dir, b_len)| {
                uv_v3_dot(*a_dir, up)
                    .abs()
                    .total_cmp(&uv_v3_dot(*b_dir, up).abs())
                    .then_with(|| b_len.total_cmp(a_len))
            })
            .map(|(direction, _)| *direction)
    } else {
        boundary_edges
            .iter()
            .max_by(|(_, a_len), (_, b_len)| a_len.total_cmp(b_len))
            .map(|(direction, _)| *direction)
    };
    let Some(mut seed) = seed else {
        return 0;
    };

    let orientation_reference = up_hint
        .and_then(|up| uv_v3_normalized(uv_v3_cross(up, normal)))
        .or_else(|| {
            let world_x = V3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            };
            uv_v3_normalized(uv_v3_sub(
                world_x,
                uv_v3_scale(normal, uv_v3_dot(world_x, normal)),
            ))
        });
    if orientation_reference.is_some_and(|reference| uv_v3_dot(seed, reference) < 0.0) {
        seed = uv_v3_scale(seed, -1.0);
    }

    let mut averaged = V3::default();
    for (mut direction, length) in boundary_edges {
        let alignment = uv_v3_dot(direction, seed);
        if alignment.abs() < 0.5 {
            continue;
        }
        if alignment < 0.0 {
            direction = uv_v3_scale(direction, -1.0);
        }
        averaged.x += direction.x * length;
        averaged.y += direction.y * length;
        averaged.z += direction.z * length;
    }
    let Some(u_axis) = uv_v3_normalized(averaged) else {
        return 0;
    };
    let Some(mut v_axis) = uv_v3_normalized(uv_v3_cross(normal, u_axis)) else {
        return 0;
    };
    if up_hint.is_some_and(|up| uv_v3_dot(v_axis, up) < 0.0) {
        v_axis = uv_v3_scale(v_axis, -1.0);
    }

    let mut projected = Vec::<(usize, f32, f32)>::new();
    let (mut min_u, mut max_u) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_v, mut max_v) = (f32::INFINITY, f32::NEG_INFINITY);
    for idx in vertices {
        let Some(vertex) = raw.vertices.get(*idx).copied() else {
            continue;
        };
        let u = uv_v3_dot(vertex, u_axis);
        let v = uv_v3_dot(vertex, v_axis);
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
        projected.push((*idx, u, v));
    }
    let width = max_u - min_u;
    let height = max_v - min_v;
    let scale = width.max(height);
    if projected.is_empty() || !scale.is_finite() || scale <= 0.00001 {
        return 0;
    }

    ensure_raw_uvs(raw);
    let u_padding = (1.0 - width / scale) * 0.5;
    let v_padding = (1.0 - height / scale) * 0.5;
    let mut changed = 0;
    for (idx, u, v) in projected {
        if let Some(uv) = raw.uvs.get_mut(idx) {
            uv.u = u_padding + (u - min_u) / scale;
            uv.v = v_padding + (v - min_v) / scale;
            changed += 1;
        }
    }
    changed
}

pub(super) fn box_unwrap_raw_vertices(
    raw: &mut RawMesh,
    vertices: &BTreeSet<usize>,
    faces: &BTreeSet<usize>,
) -> usize {
    if vertices.is_empty() {
        return 0;
    }
    ensure_raw_uvs(raw);

    let mut min = V3 {
        x: f32::INFINITY,
        y: f32::INFINITY,
        z: f32::INFINITY,
    };
    let mut max = V3 {
        x: f32::NEG_INFINITY,
        y: f32::NEG_INFINITY,
        z: f32::NEG_INFINITY,
    };
    for idx in vertices {
        let Some(vertex) = raw.vertices.get(*idx) else {
            continue;
        };
        min.x = min.x.min(vertex.x);
        min.y = min.y.min(vertex.y);
        min.z = min.z.min(vertex.z);
        max.x = max.x.max(vertex.x);
        max.y = max.y.max(vertex.y);
        max.z = max.z.max(vertex.z);
    }
    if !min.x.is_finite() {
        return 0;
    }

    let extent = V3 {
        x: (max.x - min.x).abs().max(0.001),
        y: (max.y - min.y).abs().max(0.001),
        z: (max.z - min.z).abs().max(0.001),
    };
    let fallback_axis = if extent.x <= extent.y && extent.x <= extent.z {
        0
    } else if extent.y <= extent.x && extent.y <= extent.z {
        1
    } else {
        2
    };
    let mut normal_sums = vec![V3::default(); raw.vertices.len()];
    for (face_idx, tri) in raw.triangles.iter().enumerate() {
        if !faces.is_empty() && !faces.contains(&face_idx) {
            continue;
        }
        let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
        if !indices.iter().any(|idx| vertices.contains(idx))
            || indices.iter().any(|idx| *idx >= raw.vertices.len())
        {
            continue;
        }
        let a = raw.vertices[indices[0]];
        let b = raw.vertices[indices[1]];
        let c = raw.vertices[indices[2]];
        let ab = V3 {
            x: b.x - a.x,
            y: b.y - a.y,
            z: b.z - a.z,
        };
        let ac = V3 {
            x: c.x - a.x,
            y: c.y - a.y,
            z: c.z - a.z,
        };
        let normal = V3 {
            x: ab.y * ac.z - ab.z * ac.y,
            y: ab.z * ac.x - ab.x * ac.z,
            z: ab.x * ac.y - ab.y * ac.x,
        };
        for idx in indices {
            if vertices.contains(&idx) {
                normal_sums[idx].x += normal.x;
                normal_sums[idx].y += normal.y;
                normal_sums[idx].z += normal.z;
            }
        }
    }

    let mut changed = 0usize;
    for idx in vertices {
        let Some(vertex) = raw.vertices.get(*idx).copied() else {
            continue;
        };
        let mut normal = normal_sums.get(*idx).copied().unwrap_or_default();
        if normal.x.abs() + normal.y.abs() + normal.z.abs() <= f32::EPSILON {
            normal = raw.normals.get(*idx).copied().unwrap_or_default();
        }
        let abs = [normal.x.abs(), normal.y.abs(), normal.z.abs()];
        let axis = if abs[0] + abs[1] + abs[2] <= f32::EPSILON {
            fallback_axis
        } else if abs[0] >= abs[1] && abs[0] >= abs[2] {
            0
        } else if abs[1] >= abs[2] {
            1
        } else {
            2
        };
        let (u, v) = match axis {
            0 => ((vertex.z - min.z) / extent.z, (vertex.y - min.y) / extent.y),
            1 => ((vertex.x - min.x) / extent.x, (vertex.z - min.z) / extent.z),
            _ => ((vertex.x - min.x) / extent.x, (vertex.y - min.y) / extent.y),
        };
        if let Some(uv) = raw.uvs.get_mut(*idx) {
            uv.u = u;
            uv.v = v;
            changed += 1;
        }
    }
    changed
}

/// Box-project one material without normalizing it to the model bounds. UVs
/// are derived from the selected placement's transformed coordinates, so the
/// same multiplier produces the same texel density on differently sized
/// world objects.
pub(super) fn world_uv_hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^ (value >> 16)
}

pub(super) fn world_uv_noise_corner(x: i32, y: i32, z: i32, seed: u32) -> Vec3 {
    let value = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add((z as u32).wrapping_mul(0xcb1a_b31f))
        .wrapping_add(seed);
    let signed = |salt| {
        let bits = world_uv_hash(value ^ salt) >> 8;
        bits as f32 * (2.0 / 16_777_215.0) - 1.0
    };
    vec3(
        signed(0xa511_e9b3),
        signed(0x63d8_35a7),
        signed(0xc2b2_ae35),
    )
}

/// Smooth, deterministic vector noise. Unlike a repeating sine pattern, the
/// hashed lattice does not introduce another obvious direction or period into
/// large grass and terrain surfaces.
pub(super) fn world_uv_noise(world: Vec3, cell_size: f32, seed: u32) -> Vec3 {
    let position = world / cell_size;
    let base = position.floor();
    let fraction = position - base;
    // Quintic interpolation has zero first and second derivatives at cell
    // boundaries, so adjacent DFFs meet without a kink in the UV direction.
    let fade = fraction * fraction * fraction * (fraction * (fraction * 6.0 - 15.0) + 10.0);
    let x = base.x as i32;
    let y = base.y as i32;
    let z = base.z as i32;
    let lerp_x = |y_offset, z_offset| {
        world_uv_noise_corner(x, y + y_offset, z + z_offset, seed).lerp(
            world_uv_noise_corner(x + 1, y + y_offset, z + z_offset, seed),
            fade.x,
        )
    };
    let low = lerp_x(0, 0).lerp(lerp_x(1, 0), fade.y);
    let high = lerp_x(0, 1).lerp(lerp_x(1, 1), fade.y);
    low.lerp(high, fade.z)
}

pub(super) fn varied_world_uv_position(world: Vec3) -> Vec3 {
    // Two differently seeded scales disrupt both broad repetition and the
    // smaller grid visible in tiled grass. The mapping depends only on world
    // position, so a point shared by separate DFFs still receives exactly the
    // same UV and cannot open a texture seam.
    let broad = world_uv_noise(world, 72.0, 0x9e37_79b9);
    let local = world_uv_noise(world, 23.0, 0x243f_6a88);
    world + broad * 5.5 + local * 1.75
}

pub(super) fn world_scale_box_unwrap_material(
    raw: &mut RawMesh,
    material: usize,
    placement: &Placement,
    multiplier: f32,
    variation: bool,
) -> usize {
    if raw.vertices.is_empty() || !multiplier.is_finite() || multiplier <= 0.0 {
        return 0;
    }
    let faces = raw
        .triangles
        .iter()
        .enumerate()
        .filter_map(|(index, triangle)| (triangle.material as usize == material).then_some(index))
        .collect::<BTreeSet<_>>();
    if faces.is_empty() {
        return 0;
    }
    ensure_raw_uvs(raw);

    let transform = placement_matrix(placement);
    // Pick the projection plane per face rather than per vertex. A vertex on
    // the crease where a slope meets flat ground is shared by faces that
    // belong to different planes, and averaging their normals gave that
    // vertex a plane neither of its faces uses - so a face could end up with
    // corners measured on two planes at once and collapse into the smeared
    // triangles seen on hillsides.
    let mut faces_by_axis = [
        BTreeSet::<usize>::new(),
        BTreeSet::<usize>::new(),
        BTreeSet::<usize>::new(),
    ];
    for face in &faces {
        let Some([a, b, c]) = raw_triangle_indices(raw, *face) else {
            continue;
        };
        let points = [a, b, c].map(|index| transform.transform_point3(to_mq(raw.vertices[index])));
        let abs = (points[1] - points[0]).cross(points[2] - points[0]).abs();
        let axis = if abs.x >= abs.y && abs.x >= abs.z {
            0
        } else if abs.y >= abs.z {
            1
        } else {
            2
        };
        faces_by_axis[axis].insert(*face);
    }

    let mut changed = 0usize;
    for (axis, group) in faces_by_axis.iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        // Detach the group boundary first. A DFF vertex owns one UV, so
        // changing a vertex shared with another material - or with a face on
        // another projection plane - would also distort that neighbour.
        auto_split_unwrap_faces(raw, group);
        let vertices = dff_uv_face_vertices(raw, group);
        ensure_raw_uvs(raw);
        for index in vertices {
            let Some(vertex) = raw.vertices.get(index).copied() else {
                continue;
            };
            let mut world = transform.transform_point3(to_mq(vertex));
            if variation {
                world = varied_world_uv_position(world);
            }
            let (u, v) = match axis {
                0 => (world.y, world.z),
                1 => (world.x, world.z),
                // Horizontal terrain/grass uses the global X/Y plane. Keeping
                // the world origin in the coordinates also aligns adjacent
                // geometry.
                _ => (world.x, world.y),
            };
            if let Some(uv) = raw.uvs.get_mut(index) {
                *uv = V2 {
                    u: u * multiplier,
                    v: v * multiplier,
                };
                changed += 1;
            }
        }
    }
    changed
}

pub(super) fn preview_world_uv_source_raw(
    source: WaterTextureDffSource,
) -> Result<RawMesh, String> {
    let raw = match source {
        WaterTextureDffSource::Raw(raw) => *raw,
        WaterTextureDffSource::Bytes(bytes) => parse_dff_mesh(&bytes),
        WaterTextureDffSource::Entry(entry) => parse_dff_mesh(&read_img_entry(&entry)),
        WaterTextureDffSource::Archive {
            root,
            gta_sa_dir,
            dff_name,
        } => parse_dff_mesh(&water_texture_source_bytes(&root, &gta_sa_dir, &dff_name)?),
    };
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        Err("DFF has no readable geometry".to_string())
    } else {
        Ok(raw)
    }
}

pub(super) fn rewrite_preview_world_uv_target(
    target: PreviewWorldUvWorkerTarget,
    multiplier: f32,
    variation: bool,
) -> Option<PreviewWorldUvRewrite> {
    let mut raw = preview_world_uv_source_raw(target.source).ok()?;
    let frame = Path::new(&target.dff_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("model");
    validate_normalized_dff_stage(&raw, frame).ok()?;
    let mut changed = 0usize;
    let mut changed_materials = 0usize;
    for material in target.materials {
        let material_changed = world_scale_box_unwrap_material(
            &mut raw,
            material,
            &target.placement,
            multiplier,
            variation,
        );
        changed += material_changed;
        changed_materials += usize::from(material_changed > 0);
    }
    (changed > 0).then_some(())?;
    let bytes = write_normalized_dff_with_options(&raw, frame, target.write_options).ok()?;
    Some(PreviewWorldUvRewrite {
        dff_key: asset_key(&target.dff_name, ".dff"),
        dff_name: target.dff_name,
        raw,
        bytes,
        materials: changed_materials,
        uvs: changed,
    })
}

pub(super) fn index_preview_world_uv_archive_sources(targets: &mut [PreviewWorldUvWorkerTarget]) {
    let Some((root, gta_sa_dir)) = targets.iter().find_map(|target| match &target.source {
        WaterTextureDffSource::Archive {
            root, gta_sa_dir, ..
        } => Some((root.clone(), gta_sa_dir.clone())),
        _ => None,
    }) else {
        return;
    };
    let requested = targets
        .iter()
        .filter_map(|target| match &target.source {
            WaterTextureDffSource::Archive { dff_name, .. } => Some(asset_key(dff_name, ".dff")),
            _ => None,
        })
        .collect::<HashSet<_>>();
    let mut resolved = HashMap::<String, ImgEntry>::new();
    let replacement_paths = [
        wip_root_path(&root).join("imgs").join(REPLACEMENT_IMG),
        root.join("imgs").join(REPLACEMENT_IMG),
    ];
    let paths = replacement_paths
        .into_iter()
        .chain(collect_resource_img_files(&root))
        .chain(gta_sa_img_files(&gta_sa_dir));
    for path in paths {
        for entry in parse_img(&path) {
            let key = asset_key(&entry.name, ".dff");
            if requested.contains(&key) {
                resolved.entry(key).or_insert(entry);
            }
        }
        if resolved.len() == requested.len() {
            break;
        }
    }
    for target in targets {
        let key = asset_key(&target.dff_name, ".dff");
        if matches!(&target.source, WaterTextureDffSource::Archive { .. })
            && let Some(entry) = resolved.get(&key)
        {
            target.source = WaterTextureDffSource::Entry(entry.clone());
        }
    }
}

pub(super) fn rewrite_preview_world_uv_targets(
    mut targets: Vec<PreviewWorldUvWorkerTarget>,
    multiplier: f32,
    variation: bool,
) -> Result<PreviewWorldUvWorkerResult, String> {
    index_preview_world_uv_archive_sources(&mut targets);
    let target_count = targets.len();
    let worker_count = thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .clamp(1, 8)
        .min(target_count.max(1));
    let mut buckets = (0..worker_count).map(|_| Vec::new()).collect::<Vec<_>>();
    for (index, target) in targets.into_iter().enumerate() {
        buckets[index % worker_count].push(target);
    }
    let mut rewrites = thread::scope(|scope| {
        let handles = buckets
            .into_iter()
            .map(|bucket| {
                scope.spawn(move || {
                    bucket
                        .into_iter()
                        .filter_map(|target| {
                            rewrite_preview_world_uv_target(target, multiplier, variation)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        let mut rewrites = Vec::new();
        for handle in handles {
            rewrites.extend(handle.join().map_err(|_| "world UV worker panicked")?);
        }
        Ok::<_, &'static str>(rewrites)
    })
    .map_err(str::to_string)?;
    rewrites.sort_unstable_by(|left, right| left.dff_key.cmp(&right.dff_key));
    let skipped_assets = target_count.saturating_sub(rewrites.len());
    Ok(PreviewWorldUvWorkerResult {
        rewrites: rewrites.into(),
        skipped_assets,
    })
}

pub(super) fn clear_preview_world_scale_uv_visual(app: &mut AppState) -> bool {
    let Some(preview) = app.preview_world_uv_visual.take() else {
        return false;
    };
    refresh_live_dff_uvs_from_raw(app, &preview.dff_name, &preview.original_raw);
    rebuild_world_cells_for_dff_keys(app, &HashSet::from([asset_key(&preview.dff_name, ".dff")]));
    true
}

pub(crate) fn refresh_preview_world_scale_uv_visual(app: &mut AppState) -> bool {
    let Some(preview) = app.preview_world_uv_visual.as_ref() else {
        return false;
    };
    let Some(placement) = app.placements.get(preview.placement_index).cloned() else {
        clear_preview_world_scale_uv_visual(app);
        return false;
    };
    let mut raw = preview.original_raw.clone();
    let changed = world_scale_box_unwrap_material(
        &mut raw,
        preview.material,
        &placement,
        app.preview_world_uv_scale.clamp(0.001, 1024.0),
        app.preview_world_uv_variation,
    );
    if changed == 0 {
        app.status_message = "The selected material has no faces to preview".to_string();
        return false;
    }
    let dff_name = preview.dff_name.clone();
    if !refresh_live_dff_uvs_from_raw(app, &dff_name, &raw) {
        app.status_message = "Could not compile the world-scale UV preview".to_string();
        return false;
    }
    rebuild_world_cells_for_dff_keys(app, &HashSet::from([asset_key(&dff_name, ".dff")]));
    app.status_message = format!(
        "Previewing {changed} world-scale UV(s) at {}x; no files changed",
        fmt_f32(app.preview_world_uv_scale, 3)
    );
    true
}

pub(crate) fn toggle_preview_world_scale_uv_visual(app: &mut AppState) -> bool {
    if app.preview_world_uv_visual.is_some() {
        clear_preview_world_scale_uv_visual(app);
        app.status_message = "World-scale UV preview cleared".to_string();
        return true;
    }
    let Some((placement_index, material)) = app.preview_selected_material else {
        app.status_message = "Select a texture material before previewing".to_string();
        return false;
    };
    if placement_index != app.selected {
        app.status_message = "Select a texture material on the current element first".to_string();
        return false;
    }
    let Some(placement) = app.placements.get(placement_index) else {
        app.status_message = "The selected element no longer exists".to_string();
        return false;
    };
    let dff_name = placement_dff_key(placement, &app.definitions);
    let source = water_texture_source_for_app(app, &dff_name);
    let original_raw = match preview_world_uv_source_raw(source) {
        Ok(raw) => raw,
        Err(error) => {
            app.status_message = format!("Could not prepare UV preview: {error}");
            return false;
        }
    };
    app.preview_world_uv_visual = Some(PreviewWorldUvVisual {
        dff_name,
        placement_index,
        material,
        original_raw,
    });
    refresh_preview_world_scale_uv_visual(app)
}

pub(super) fn stage_preview_world_uv_without_refresh(
    app: &mut AppState,
    name: &str,
    bytes: Vec<u8>,
) {
    let key = editing_key(name);
    app.editing.modified_entries.insert(key.clone(), bytes);
    if let Some(row) = app
        .editing
        .rows
        .iter_mut()
        .find(|row| editing_key(&row.entry.name) == key)
    {
        row.logical_size = app
            .editing
            .modified_entries
            .get(&key)
            .map(|bytes| replacement_entry_len(name, bytes))
            .unwrap_or(row.logical_size);
    }
}

pub(crate) fn apply_preview_world_scale_uv(app: &mut AppState) -> bool {
    if app.preview_world_uv_job.is_some() {
        app.status_message = "World-scale UV processing is already running".to_string();
        return false;
    }
    clear_preview_world_scale_uv_visual(app);
    if app.manual_save_job.is_some()
        || app.autosave_rx.is_some()
        || app.editing.save_rx.is_some()
        || app.bake_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_job.is_some()
        || app.dff_geometry_job.is_some()
        || app.collision_generation_job.is_some()
        || app.lod_generation_job.is_some()
        || app.water_texture_conversion_job.is_some()
    {
        app.status_message =
            "Wait for the active asset-writing job before world-scale unwrapping".to_string();
        return false;
    }
    let Some((placement_index, material)) = app.preview_selected_material else {
        app.status_message = "Select a texture material before world-scale unwrapping".to_string();
        return false;
    };
    if placement_index != app.selected {
        app.status_message = "Select a texture material on the current element first".to_string();
        return false;
    }
    let Some(placement) = app.placements.get(placement_index).cloned() else {
        app.status_message = "The selected element no longer exists".to_string();
        return false;
    };
    let Some(selected_entry) = preview_material_entry(app, placement_index, material) else {
        app.status_message = "The selected texture material is no longer available".to_string();
        return false;
    };
    if selected_entry.texture_name.trim().is_empty() {
        app.status_message = "The selected material has no texture to match".to_string();
        return false;
    }

    let all_dffs = app.preview_world_uv_all_dffs;
    if !all_dffs && selected_definition_is_readonly(app) {
        app.status_message = "GTA:SA fallback DFFs are read-only".to_string();
        return false;
    }
    let mut targets_by_dff = BTreeMap::new();
    if !all_dffs {
        targets_by_dff.insert(
            placement_dff_key(&placement, &app.definitions),
            (placement, BTreeSet::from([material])),
        );
    }
    app.preview_world_uv_job = Some(PreviewWorldUvJob {
        texture_name: selected_entry.texture_name.clone(),
        multiplier: app.preview_world_uv_scale.clamp(0.001, 1024.0),
        variation: app.preview_world_uv_variation,
        all_dffs,
        snapshot_index: if all_dffs { 0 } else { app.placements.len() },
        targets_by_dff,
        targets: Vec::new(),
        source_index: 0,
        worker_targets: Vec::new(),
        skipped_readonly: 0,
        rx: None,
        result: None,
        staged_dffs: 0,
        staged_materials: 0,
        staged_uvs: 0,
    });
    app.status_message = if all_dffs {
        format!(
            "Finding world DFFs using '{}'...",
            selected_entry.texture_name
        )
    } else {
        "Preparing object world-scale UV unwrap...".to_string()
    };
    true
}

pub(crate) fn update_preview_world_uv_job(app: &mut AppState) {
    const SNAPSHOT_BATCH_MAX: usize = 2048;
    const SNAPSHOT_BUDGET: Duration = Duration::from_millis(4);
    const SOURCE_BATCH_MIN: usize = 16;
    const SOURCE_BATCH_MAX: usize = 128;
    const SOURCE_BUDGET: Duration = Duration::from_millis(5);
    let Some(mut job) = app.preview_world_uv_job.take() else {
        return;
    };

    if job.all_dffs && job.snapshot_index < app.placements.len() {
        let started = Instant::now();
        let start = job.snapshot_index;
        while job.snapshot_index < app.placements.len()
            && job.snapshot_index - start < SNAPSHOT_BATCH_MAX
            && (job.snapshot_index == start || started.elapsed() < SNAPSHOT_BUDGET)
        {
            let index = job.snapshot_index;
            job.snapshot_index += 1;
            if !is_live_element(app, index) {
                continue;
            }
            let placement = &app.placements[index];
            let materials = preview_material_entries(app, index)
                .into_iter()
                .filter(|entry| entry.texture_name.eq_ignore_ascii_case(&job.texture_name))
                .map(|entry| entry.material_index)
                .collect::<BTreeSet<_>>();
            if materials.is_empty() {
                continue;
            }
            if app.readonly_definition_ids.contains(&placement.id) {
                job.skipped_readonly += 1;
                continue;
            }
            let dff_name = placement_dff_key(placement, &app.definitions);
            let target = job
                .targets_by_dff
                .entry(dff_name)
                .or_insert_with(|| (placement.clone(), BTreeSet::new()));
            target.1.extend(materials);
        }
        app.status_message = format!(
            "Finding world texture targets... {}/{} elements",
            job.snapshot_index,
            app.placements.len()
        );
        app.preview_world_uv_job = Some(job);
        return;
    }

    if job.targets.is_empty() && job.source_index == 0 && job.worker_targets.is_empty() {
        job.targets = std::mem::take(&mut job.targets_by_dff)
            .into_iter()
            .map(|(name, (placement, materials))| (name, placement, materials))
            .collect();
        if job.targets.is_empty() {
            app.status_message = format!("No editable world DFFs use '{}'", job.texture_name);
            return;
        }
    }

    if job.rx.is_none() && job.result.is_none() && job.source_index < job.targets.len() {
        let started = Instant::now();
        let start = job.source_index;
        while job.source_index < job.targets.len()
            && job.source_index - start < SOURCE_BATCH_MAX
            && (job.source_index - start < SOURCE_BATCH_MIN || started.elapsed() < SOURCE_BUDGET)
        {
            let index = job.source_index;
            job.source_index += 1;
            let (dff_name, placement, materials) = &job.targets[index];
            let dff_key = asset_key(dff_name, ".dff");
            if app.editing.deleted_entries.contains(&dff_key) {
                continue;
            }
            job.worker_targets.push(PreviewWorldUvWorkerTarget {
                dff_name: dff_name.clone(),
                placement: placement.clone(),
                materials: materials.clone(),
                source: water_texture_source_for_app(app, dff_name),
                write_options: dff_write_options_for_asset(app, dff_name),
            });
        }
        app.status_message = format!(
            "Preparing world texture assets... {}/{} DFFs",
            job.source_index,
            job.targets.len()
        );
        app.preview_world_uv_job = Some(job);
        return;
    }

    if job.rx.is_none() && job.result.is_none() {
        if job.worker_targets.is_empty() {
            app.status_message = "No matching DFF could be prepared for UV processing".to_string();
            return;
        }
        let targets = std::mem::take(&mut job.worker_targets);
        let multiplier = job.multiplier;
        let variation = job.variation;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = std::panic::catch_unwind(|| {
                rewrite_preview_world_uv_targets(targets, multiplier, variation)
            })
            .map_err(|_| "world UV worker crashed".to_string())
            .and_then(|result| result);
            let _ = tx.send(result);
        });
        job.rx = Some(rx);
        app.status_message = "World-scale UVs are processing in the background...".to_string();
        app.preview_world_uv_job = Some(job);
        return;
    }

    if job.result.is_none() {
        match job
            .rx
            .as_ref()
            .expect("world UV worker receiver")
            .try_recv()
        {
            Ok(Ok(result)) => job.result = Some(result),
            Ok(Err(error)) => {
                app.status_message = format!("World-scale UV processing failed: {error}");
                return;
            }
            Err(mpsc::TryRecvError::Empty) => {
                app.preview_world_uv_job = Some(job);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                app.status_message = "World-scale UV worker disconnected".to_string();
                return;
            }
        }
    }

    // The worker already produced final DFF bytes, so bulk application only
    // updates staging maps. Recompiling every world RenderMesh here was the
    // dominant cost and made large maps take hours. The lightweight UV-only
    // refresh below updates every affected live mesh without re-resolving its
    // textures, materials, bounds, normals, or topology.
    const APPLY_MIN_PER_FRAME: usize = 32;
    const APPLY_MAX_PER_FRAME: usize = 256;
    const APPLY_FRAME_BUDGET: Duration = Duration::from_millis(6);
    let apply_started = Instant::now();
    let mut applied = 0usize;
    let mut refreshed_dff_keys = HashSet::new();
    while applied < APPLY_MAX_PER_FRAME
        && (applied < APPLY_MIN_PER_FRAME || apply_started.elapsed() < APPLY_FRAME_BUDGET)
    {
        let Some(rewrite) = job
            .result
            .as_mut()
            .expect("world UV result")
            .rewrites
            .pop_front()
        else {
            break;
        };
        stage_preview_world_uv_without_refresh(app, &rewrite.dff_name, rewrite.bytes);
        refresh_live_dff_uvs_from_raw(app, &rewrite.dff_name, &rewrite.raw);
        refreshed_dff_keys.insert(rewrite.dff_key.clone());
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && asset_key(&dff.name, ".dff") == rewrite.dff_key
        {
            dff.raw = rewrite.raw;
            dff.dirty = false;
            dff.normalized_warning = false;
            dff.normalized_rewrite_confirmed = true;
        }
        job.staged_dffs += 1;
        job.staged_materials += rewrite.materials;
        job.staged_uvs += rewrite.uvs;
        applied += 1;
    }
    if applied > 0 {
        rebuild_world_cells_for_dff_keys(app, &refreshed_dff_keys);
    }
    if applied > 0
        && !job
            .result
            .as_ref()
            .expect("world UV result")
            .rewrites
            .is_empty()
    {
        app.status_message = format!(
            "Staging world-scale UVs... {} DFF(s), {} UV(s) ({} this frame)",
            job.staged_dffs, job.staged_uvs, applied
        );
        app.preview_world_uv_job = Some(job);
        return;
    }

    let skipped =
        job.skipped_readonly + job.result.as_ref().expect("world UV result").skipped_assets;
    if job.staged_dffs == 0 {
        app.status_message = "No matching DFF could be safely world-scale unwrapped".to_string();
        return;
    }
    refresh_editing_dff_preview(app);
    app.loaded_wip = true;
    invalidate_validation_cache(app);
    clear_history_for_external_change(app);
    let scope = if job.all_dffs {
        format!(
            "World-scale unwrapped '{}' across {} DFF(s), {} material(s), and {} UV(s) at {}x",
            job.texture_name,
            job.staged_dffs,
            job.staged_materials,
            job.staged_uvs,
            fmt_f32(job.multiplier, 3)
        )
    } else {
        format!(
            "World-scale unwrapped {} UV(s) on this object at {}x",
            job.staged_uvs,
            fmt_f32(job.multiplier, 3)
        )
    };
    app.status_message = if skipped == 0 {
        scope
    } else {
        format!("{scope}; skipped {skipped} read-only or unsupported target(s)")
    };
}

/// Unrolls a connected, upright surface band (for example a cliff wall) into
/// one continuous strip. U follows the band around Z, while V follows shortest
/// surface distance between its upper and lower boundary loops. Using surface
/// distance instead of Z alone keeps intermediate rows evenly spaced on sloped
/// and irregular walls.
pub(super) fn cliff_wrap_unwrap_raw_vertices(
    raw: &mut RawMesh,
    faces: &BTreeSet<usize>,
) -> (usize, usize) {
    if faces.is_empty() {
        return (0, 0);
    }

    let mut position_nodes = BTreeMap::<[i32; 3], usize>::new();
    let mut node_positions = Vec::<V3>::new();
    let mut vertex_nodes = BTreeMap::<usize, usize>::new();
    let mut selected_vertices = BTreeSet::<usize>::new();
    for face_idx in faces {
        let Some(indices) = raw_triangle_indices(raw, *face_idx) else {
            continue;
        };
        for index in indices {
            selected_vertices.insert(index);
            let vertex = raw.vertices[index];
            let node = match linked_selection_position_key(vertex) {
                Ok(key) => *position_nodes.entry(key).or_insert_with(|| {
                    let node = node_positions.len();
                    node_positions.push(vertex);
                    node
                }),
                Err(_) => {
                    let node = node_positions.len();
                    node_positions.push(vertex);
                    node
                }
            };
            vertex_nodes.insert(index, node);
        }
    }
    if node_positions.len() < 3 {
        return (0, 0);
    }

    let mut edge_counts = BTreeMap::<(usize, usize), usize>::new();
    let mut graph = vec![BTreeMap::<usize, f32>::new(); node_positions.len()];
    for face_idx in faces {
        let Some(indices) = raw_triangle_indices(raw, *face_idx) else {
            continue;
        };
        let Some(nodes) = indices
            .iter()
            .map(|index| vertex_nodes.get(index).copied())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        for pair in [
            (nodes[0], nodes[1]),
            (nodes[1], nodes[2]),
            (nodes[2], nodes[0]),
        ] {
            if pair.0 == pair.1 {
                continue;
            }
            let edge = if pair.0 < pair.1 {
                pair
            } else {
                (pair.1, pair.0)
            };
            *edge_counts.entry(edge).or_default() += 1;
            let delta = uv_v3_sub(node_positions[pair.0], node_positions[pair.1]);
            let length = uv_v3_dot(delta, delta).sqrt().max(0.00001);
            graph[pair.0]
                .entry(pair.1)
                .and_modify(|old| *old = old.min(length))
                .or_insert(length);
            graph[pair.1]
                .entry(pair.0)
                .and_modify(|old| *old = old.min(length))
                .or_insert(length);
        }
    }

    let boundary_edges = edge_counts
        .iter()
        .filter_map(|(edge, count)| (*count == 1).then_some(*edge))
        .collect::<Vec<_>>();
    if boundary_edges.is_empty() {
        return (0, 0);
    }
    let boundary_nodes = boundary_edges
        .iter()
        .flat_map(|(a, b)| [*a, *b])
        .collect::<BTreeSet<_>>();
    let mut boundary_graph = BTreeMap::<usize, BTreeSet<usize>>::new();
    for (a, b) in boundary_edges {
        boundary_graph.entry(a).or_default().insert(b);
        boundary_graph.entry(b).or_default().insert(a);
    }

    let mut unseen = boundary_nodes.clone();
    let mut boundary_components = Vec::<BTreeSet<usize>>::new();
    while let Some(start) = unseen.iter().next().copied() {
        let mut component = BTreeSet::new();
        let mut stack = vec![start];
        unseen.remove(&start);
        while let Some(node) = stack.pop() {
            component.insert(node);
            for neighbor in boundary_graph.get(&node).into_iter().flatten() {
                if unseen.remove(neighbor) {
                    stack.push(*neighbor);
                }
            }
        }
        boundary_components.push(component);
    }

    let average_z = |component: &BTreeSet<usize>| {
        component
            .iter()
            .map(|node| node_positions[*node].z)
            .sum::<f32>()
            / component.len().max(1) as f32
    };
    let (top_seeds, bottom_seeds) = if boundary_components.len() >= 2 {
        let top = boundary_components
            .iter()
            .max_by(|a, b| average_z(a).total_cmp(&average_z(b)))
            .cloned()
            .unwrap_or_default();
        let bottom = boundary_components
            .iter()
            .min_by(|a, b| average_z(a).total_cmp(&average_z(b)))
            .cloned()
            .unwrap_or_default();
        (top, bottom)
    } else {
        let min_z = boundary_nodes
            .iter()
            .map(|node| node_positions[*node].z)
            .fold(f32::INFINITY, f32::min);
        let max_z = boundary_nodes
            .iter()
            .map(|node| node_positions[*node].z)
            .fold(f32::NEG_INFINITY, f32::max);
        let tolerance = ((max_z - min_z) * 0.02).max(0.0001);
        (
            boundary_nodes
                .iter()
                .copied()
                .filter(|node| node_positions[*node].z >= max_z - tolerance)
                .collect(),
            boundary_nodes
                .iter()
                .copied()
                .filter(|node| node_positions[*node].z <= min_z + tolerance)
                .collect(),
        )
    };
    if top_seeds.is_empty()
        || bottom_seeds.is_empty()
        || top_seeds == bottom_seeds
        || average_z(&top_seeds) <= average_z(&bottom_seeds) + 0.00001
    {
        return (0, 0);
    }

    let surface_distances = |seeds: &BTreeSet<usize>| {
        let mut distances = vec![f32::INFINITY; graph.len()];
        let mut visited = vec![false; graph.len()];
        for seed in seeds {
            distances[*seed] = 0.0;
        }
        for _ in 0..graph.len() {
            let next = (0..graph.len())
                .filter(|node| !visited[*node])
                .min_by(|a, b| distances[*a].total_cmp(&distances[*b]));
            let Some(node) = next else { break };
            if !distances[node].is_finite() {
                break;
            }
            visited[node] = true;
            for (neighbor, length) in &graph[node] {
                distances[*neighbor] = distances[*neighbor].min(distances[node] + *length);
            }
        }
        distances
    };
    let distance_from_top = surface_distances(&top_seeds);
    let distance_from_bottom = surface_distances(&bottom_seeds);
    if distance_from_top
        .iter()
        .any(|distance| !distance.is_finite())
        || distance_from_bottom
            .iter()
            .any(|distance| !distance.is_finite())
    {
        // A single unwrap must be one island; otherwise separate islands could
        // silently collapse onto the default UV coordinate.
        return (0, 0);
    }

    let center_x =
        node_positions.iter().map(|point| point.x).sum::<f32>() / node_positions.len() as f32;
    let center_y =
        node_positions.iter().map(|point| point.y).sum::<f32>() / node_positions.len() as f32;
    let mut angles = node_positions
        .iter()
        .enumerate()
        .map(|(node, point)| {
            let angle = (point.y - center_y)
                .atan2(point.x - center_x)
                .rem_euclid(std::f32::consts::TAU);
            (node, angle)
        })
        .collect::<Vec<_>>();
    angles.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut largest_gap = -1.0_f32;
    let mut seam_angle = angles[0].1;
    for index in 0..angles.len() {
        let current = angles[index].1;
        let next = if index + 1 < angles.len() {
            angles[index + 1].1
        } else {
            angles[0].1 + std::f32::consts::TAU
        };
        if next - current > largest_gap {
            largest_gap = next - current;
            seam_angle = next.rem_euclid(std::f32::consts::TAU);
        }
    }
    let u_span = (std::f32::consts::TAU - largest_gap).max(0.00001);
    let mut node_uvs = vec![V2::default(); node_positions.len()];
    for (node, angle) in angles {
        let top = distance_from_top[node];
        let bottom = distance_from_bottom[node];
        if !top.is_finite() || !bottom.is_finite() || top + bottom <= 0.00001 {
            continue;
        }
        node_uvs[node] = V2 {
            u: ((angle - seam_angle).rem_euclid(std::f32::consts::TAU) / u_span).clamp(0.0, 1.0),
            // RenderWare V=0 is the top of the texture.
            v: (top / (top + bottom)).clamp(0.0, 1.0),
        };
    }

    ensure_raw_uvs(raw);
    for index in &selected_vertices {
        if let (Some(node), Some(uv)) = (vertex_nodes.get(index), raw.uvs.get_mut(*index)) {
            *uv = node_uvs[*node];
        }
    }

    // Closed bands need one UV seam even though their geometry remains closed.
    // Duplicate only the low-U side of triangles crossing the chosen seam.
    let mut seam_copies = BTreeMap::<usize, usize>::new();
    for face_idx in faces {
        let Some(indices) = raw_triangle_indices(raw, *face_idx) else {
            continue;
        };
        let us = indices.map(|index| raw.uvs[index].u);
        if us.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - us.iter().copied().fold(f32::INFINITY, f32::min)
            <= 0.5
        {
            continue;
        }
        let mut replacements = Vec::new();
        for index in indices {
            if raw.uvs[index].u < 0.5 {
                let copy = if let Some(copy) = seam_copies.get(&index) {
                    *copy
                } else {
                    let copy = raw_append_vertex_copy(raw, index);
                    raw.uvs[copy].u += 1.0;
                    seam_copies.insert(index, copy);
                    copy
                };
                replacements.push((index, copy));
            }
        }
        if let Some(triangle) = raw.triangles.get_mut(*face_idx) {
            for (original, copy) in replacements {
                for corner in [&mut triangle.a, &mut triangle.b, &mut triangle.c] {
                    if *corner as usize == original {
                        *corner = copy as u32;
                    }
                }
            }
        }
    }

    (
        selected_vertices.len() + seam_copies.len(),
        seam_copies.len(),
    )
}

pub(super) fn raw_triangle_indices(raw: &RawMesh, face_idx: usize) -> Option<[usize; 3]> {
    let tri = raw.triangles.get(face_idx)?;
    let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
    indices
        .iter()
        .all(|idx| *idx < raw.vertices.len())
        .then_some(indices)
}

pub(super) fn dff_selected_vertex_index(dff: &EditingDffState) -> Option<usize> {
    if let Some(vertex) = dff.selected_vertex {
        return (vertex < dff.raw.vertices.len()).then_some(vertex);
    }
    if let Some(vertex) = dff
        .selected_vertices
        .iter()
        .copied()
        .find(|idx| *idx < dff.raw.vertices.len())
    {
        return Some(vertex);
    }
    if let Some((a, _)) = dff_selected_edge_set(dff).iter().next().copied() {
        return Some(a);
    }
    let face = dff.selected_face?;
    raw_triangle_indices(&dff.raw, face).map(|indices| indices[0])
}

pub(super) fn dff_selected_vertex_set(dff: &EditingDffState) -> BTreeSet<usize> {
    let mut selected = dff
        .selected_vertices
        .iter()
        .copied()
        .filter(|idx| *idx < dff.raw.vertices.len())
        .collect::<BTreeSet<_>>();
    if let Some(vertex) = dff
        .selected_vertex
        .filter(|idx| *idx < dff.raw.vertices.len())
    {
        selected.insert(vertex);
    }
    if selected.is_empty() && dff.select_mode == EditingSelectMode::Face {
        for face_idx in dff_selected_face_set(dff) {
            if let Some(indices) = raw_triangle_indices(&dff.raw, face_idx) {
                selected.extend(indices);
            }
        }
    }
    if selected.is_empty() {
        for (a, b) in dff_selected_edge_set(dff) {
            selected.insert(a);
            selected.insert(b);
        }
    }
    if selected.is_empty() {
        if let Some(vertex) = dff_selected_vertex_index(dff) {
            selected.insert(vertex);
        }
    }
    selected
}

pub(super) fn unique_raw_vertex_positions(
    raw: &RawMesh,
    selected: &BTreeSet<usize>,
    preferred: Option<usize>,
) -> BTreeSet<usize> {
    let mut ordered = Vec::with_capacity(selected.len());
    if let Some(active) = preferred.filter(|index| selected.contains(index)) {
        ordered.push(active);
    }
    ordered.extend(
        selected
            .iter()
            .copied()
            .filter(|index| Some(*index) != preferred),
    );

    let mut positions = BTreeSet::new();
    let mut unique = BTreeSet::new();
    for index in ordered {
        let Some(vertex) = raw.vertices.get(index).copied() else {
            continue;
        };
        match linked_selection_position_key(vertex) {
            Ok(position) if positions.insert(position) => {
                unique.insert(index);
            }
            Err(_) => {
                unique.insert(index);
            }
            _ => {}
        }
    }
    unique
}

pub(super) fn dff_selected_vertex_positions(dff: &EditingDffState) -> BTreeSet<usize> {
    unique_raw_vertex_positions(&dff.raw, &dff_selected_vertex_set(dff), dff.selected_vertex)
}

pub(super) fn dff_explicit_selected_vertex_set(dff: &EditingDffState) -> BTreeSet<usize> {
    let mut selected = dff
        .selected_vertices
        .iter()
        .copied()
        .filter(|idx| *idx < dff.raw.vertices.len())
        .collect::<BTreeSet<_>>();
    if let Some(vertex) = dff
        .selected_vertex
        .filter(|idx| *idx < dff.raw.vertices.len())
    {
        selected.insert(vertex);
    }
    selected
}

pub(crate) fn dff_selected_face_set(dff: &EditingDffState) -> BTreeSet<usize> {
    let mut selected = dff
        .selected_faces
        .iter()
        .copied()
        .filter(|idx| *idx < dff.raw.triangles.len())
        .collect::<BTreeSet<_>>();
    if let Some(face) = dff
        .selected_face
        .filter(|idx| *idx < dff.raw.triangles.len())
    {
        selected.insert(face);
    }
    selected
}

pub(super) fn editing_edge_key(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

pub(super) fn dff_triangle_edge_vertices(tri: &Tri) -> [(usize, usize); 3] {
    [
        editing_edge_key(tri.a as usize, tri.b as usize),
        editing_edge_key(tri.b as usize, tri.c as usize),
        editing_edge_key(tri.c as usize, tri.a as usize),
    ]
}

pub(super) fn col_face_edge_vertices(face: &CollisionFace) -> [(usize, usize); 3] {
    [
        editing_edge_key(face.a as usize, face.b as usize),
        editing_edge_key(face.b as usize, face.c as usize),
        editing_edge_key(face.c as usize, face.a as usize),
    ]
}

pub(super) fn dff_selected_edge_set(dff: &EditingDffState) -> BTreeSet<(usize, usize)> {
    dff.selected_edges
        .iter()
        .copied()
        .filter(|(a, b)| *a < dff.raw.vertices.len() && *b < dff.raw.vertices.len() && a != b)
        .collect()
}

pub(super) fn dff_selected_vertex_boundary(
    raw: &RawMesh,
    selected: &BTreeSet<usize>,
) -> Option<Vec<usize>> {
    let edges = raw
        .triangles
        .iter()
        .flat_map(dff_triangle_edge_vertices)
        .filter(|(a, b)| selected.contains(a) && selected.contains(b))
        .collect::<BTreeSet<_>>();
    let components = selected_edge_components(&edges)?;
    match components.as_slice() {
        [(polygon, true)] if polygon.len() == selected.len() => Some(polygon.clone()),
        _ => None,
    }
}

pub(super) fn dff_edge_material(
    raw: &RawMesh,
    edge: (usize, usize),
    preferred_face: Option<usize>,
) -> Option<u16> {
    preferred_face
        .and_then(|face| raw.triangles.get(face))
        .filter(|triangle| dff_triangle_edge_vertices(triangle).contains(&edge))
        .or_else(|| {
            raw.triangles
                .iter()
                .find(|triangle| dff_triangle_edge_vertices(triangle).contains(&edge))
        })
        .map(|triangle| triangle.material)
}

pub(super) fn dff_topology_material(dff: &EditingDffState) -> u16 {
    let selected_face = match dff.select_mode {
        EditingSelectMode::Face => dff.selected_face,
        EditingSelectMode::Vertex => dff.selected_face.or_else(|| {
            dff.selected_vertex
                .and_then(|vertex| dff_face_for_vertex(dff, vertex))
        }),
        // Edge clicks copy their incident face's material into selected_material.
        EditingSelectMode::Edge => None,
    };
    selected_face
        .and_then(|face| dff.raw.triangles.get(face))
        .map(|triangle| triangle.material)
        .unwrap_or_else(|| {
            dff.selected_material
                .min(dff_material_slot_count(&dff.raw).saturating_sub(1)) as u16
        })
}

pub(super) fn col_selected_edge_set(col: &EditingColState) -> BTreeSet<(usize, usize)> {
    col.selected_edges
        .iter()
        .copied()
        .filter(|(a, b)| *a < col.mesh.vertices.len() && *b < col.mesh.vertices.len() && a != b)
        .collect()
}

pub(super) fn toggle_edge_selection(edges: &mut BTreeSet<(usize, usize)>, edge: (usize, usize)) {
    let edge = editing_edge_key(edge.0, edge.1);
    if !edges.insert(edge) {
        edges.remove(&edge);
    }
}

pub(super) fn bridge_edge_indices(
    camera_pos: Vec3,
    edge_a: (usize, usize),
    edge_b: (usize, usize),
    point_at: impl Fn(usize) -> Option<Vec3>,
) -> Option<[usize; 4]> {
    let a0 = point_at(edge_a.0)?;
    let a1 = point_at(edge_a.1)?;
    let b0 = point_at(edge_b.0)?;
    let b1 = point_at(edge_b.1)?;
    // Compare the total connector length, not the sum of squared lengths.
    // Squaring heavily penalizes a valid long/short pairing and can choose two
    // medium diagonals instead, producing a bow-tie bridge in the viewport.
    let direct = a0.distance(b0) + a1.distance(b1);
    let crossed = a0.distance(b1) + a1.distance(b0);
    let mut indices = if direct <= crossed {
        [edge_a.0, edge_a.1, edge_b.1, edge_b.0]
    } else {
        [edge_a.0, edge_a.1, edge_b.0, edge_b.1]
    };
    let p0 = point_at(indices[0])?;
    let p1 = point_at(indices[1])?;
    let p2 = point_at(indices[2])?;
    let centroid = (p0 + p1 + p2 + point_at(indices[3])?) * 0.25;
    let normal = (p1 - p0).cross(p2 - p0).normalize_or_zero();
    let to_camera = (camera_pos - centroid).normalize_or_zero();
    if normal.dot(to_camera) > 0.0 {
        indices.swap(1, 3);
    }
    Some(indices)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BridgeFace {
    Tri([usize; 3]),
    Quad([usize; 4]),
}

impl BridgeFace {
    pub(super) fn triangle_count(self) -> usize {
        match self {
            BridgeFace::Tri(_) => 1,
            BridgeFace::Quad(_) => 2,
        }
    }
}

pub(super) fn bridge_triangle_indices(
    camera_pos: Vec3,
    mut indices: [usize; 3],
    point_at: impl Fn(usize) -> Option<Vec3>,
) -> Option<[usize; 3]> {
    let p0 = point_at(indices[0])?;
    let p1 = point_at(indices[1])?;
    let p2 = point_at(indices[2])?;
    let centroid = (p0 + p1 + p2) / 3.0;
    let normal = (p1 - p0).cross(p2 - p0).normalize_or_zero();
    let to_camera = (camera_pos - centroid).normalize_or_zero();
    if normal.dot(to_camera) > 0.0 {
        indices.swap(1, 2);
    }
    Some(indices)
}

pub(super) fn bridge_chain_parameters(
    chain: &[usize],
    point_at: impl Fn(usize) -> Option<Vec3> + Copy,
) -> Option<Vec<f32>> {
    if chain.len() < 2 {
        return None;
    }
    let mut distances = vec![0.0f32; chain.len()];
    for i in 1..chain.len() {
        distances[i] = distances[i - 1] + point_at(chain[i - 1])?.distance(point_at(chain[i])?);
    }
    let total = *distances.last()?;
    if total > 0.0001 {
        for distance in &mut distances {
            *distance /= total;
        }
    } else {
        let denom = (chain.len() - 1) as f32;
        for (idx, distance) in distances.iter_mut().enumerate() {
            *distance = idx as f32 / denom;
        }
    }
    Some(distances)
}

pub(super) fn bridge_vertex_loop_indices(
    camera_pos: Vec3,
    indices: &[usize],
    point_at: impl Fn(usize) -> Option<Vec3> + Copy,
) -> Option<Vec<[usize; 4]>> {
    if indices.len() < 6 || indices.len() % 2 != 0 {
        return None;
    }
    let mut points = Vec::<(usize, Vec3)>::new();
    for idx in indices {
        points.push((*idx, point_at(*idx)?));
    }
    let min = points
        .iter()
        .fold(Vec3::splat(f32::MAX), |acc, (_, p)| acc.min(*p));
    let max = points
        .iter()
        .fold(Vec3::splat(f32::MIN), |acc, (_, p)| acc.max(*p));
    let span = max - min;
    let axis = if span.x >= span.y && span.x >= span.z {
        Vec3::X
    } else if span.y >= span.z {
        Vec3::Y
    } else {
        Vec3::Z
    };
    points.sort_by(|(_, a), (_, b)| {
        a.dot(axis)
            .partial_cmp(&b.dot(axis))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let half = points.len() / 2;
    let first = points[..half]
        .iter()
        .map(|(idx, _)| *idx)
        .collect::<Vec<_>>();
    let second = points[half..]
        .iter()
        .map(|(idx, _)| *idx)
        .collect::<Vec<_>>();
    let first = camera_facing_vertex_order(camera_pos, &first, point_at)?;
    let second = camera_facing_vertex_order(camera_pos, &second, point_at)?;
    let mut quads = Vec::new();
    for i in 0..half {
        let a0 = first[i];
        let a1 = first[(i + 1) % half];
        let b0 = second[i];
        let b1 = second[(i + 1) % half];
        quads.push(bridge_edge_indices(
            camera_pos,
            (a0, a1),
            (b0, b1),
            point_at,
        )?);
    }
    Some(quads)
}

pub(super) fn ordered_selected_edge_component(
    component_edges: &BTreeSet<(usize, usize)>,
) -> Option<(Vec<usize>, bool)> {
    let mut adjacency = BTreeMap::<usize, Vec<usize>>::new();
    for (a, b) in component_edges {
        adjacency.entry(*a).or_default().push(*b);
        adjacency.entry(*b).or_default().push(*a);
    }
    if adjacency.values().any(|neighbors| neighbors.len() > 2) {
        return None;
    }
    let endpoints = adjacency
        .iter()
        .filter_map(|(idx, neighbors)| (neighbors.len() == 1).then_some(*idx))
        .collect::<Vec<_>>();
    let closed = endpoints.is_empty();
    if !closed && endpoints.len() != 2 {
        return None;
    }
    let start = if closed {
        *adjacency.keys().next()?
    } else {
        endpoints[0]
    };
    let mut ordered = Vec::new();
    let mut previous = None;
    let mut current = start;
    loop {
        ordered.push(current);
        let neighbors = adjacency.get(&current)?;
        let next = neighbors.iter().copied().find(|neighbor| {
            Some(*neighbor) != previous
                && (closed || !ordered.contains(neighbor))
                && (closed || adjacency.get(neighbor).is_some_and(|list| !list.is_empty()))
        });
        let Some(next) = next else {
            break;
        };
        if closed && next == start {
            break;
        }
        previous = Some(current);
        current = next;
        if ordered.len() > adjacency.len() {
            return None;
        }
    }
    if ordered.len() != adjacency.len() {
        return None;
    }
    Some((ordered, closed))
}

pub(super) fn selected_edge_components(
    edges: &BTreeSet<(usize, usize)>,
) -> Option<Vec<(Vec<usize>, bool)>> {
    let mut remaining = edges.clone();
    let mut components = Vec::new();
    while let Some(first) = remaining.iter().next().copied() {
        let mut stack = vec![first.0, first.1];
        let mut vertices = BTreeSet::new();
        while let Some(vertex) = stack.pop() {
            if !vertices.insert(vertex) {
                continue;
            }
            for (a, b) in edges {
                if *a == vertex && !vertices.contains(b) {
                    stack.push(*b);
                }
                if *b == vertex && !vertices.contains(a) {
                    stack.push(*a);
                }
            }
        }
        let component_edges = remaining
            .iter()
            .copied()
            .filter(|(a, b)| vertices.contains(a) && vertices.contains(b))
            .collect::<BTreeSet<_>>();
        for edge in &component_edges {
            remaining.remove(edge);
        }
        components.push(ordered_selected_edge_component(&component_edges)?);
    }
    Some(components)
}

pub(super) fn orient_polygon_toward_camera(
    camera_pos: Vec3,
    mut polygon: Vec<usize>,
    point_at: impl Fn(usize) -> Option<Vec3>,
) -> Option<Vec<usize>> {
    if polygon.len() < 3 {
        return None;
    }
    let points = polygon
        .iter()
        .map(|index| point_at(*index))
        .collect::<Option<Vec<_>>>()?;
    let centroid = points.iter().copied().sum::<Vec3>() / points.len() as f32;
    let mut normal = Vec3::ZERO;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    if normal.length_squared() <= 0.00000001 {
        return None;
    }
    if normal.dot(camera_pos - centroid) > 0.0 {
        polygon[1..].reverse();
    }
    Some(polygon)
}

/// Triangulate a simple, approximately planar polygon. Ear clipping keeps a
/// concave hole inside its actual boundary instead of fanning across notches.
pub(super) fn triangulate_dff_polygon(
    polygon: &[usize],
    point_at: impl Fn(usize) -> Option<Vec3>,
) -> Option<Vec<[usize; 3]>> {
    if polygon.len() < 3 {
        return None;
    }
    let points = polygon
        .iter()
        .map(|index| point_at(*index))
        .collect::<Option<Vec<_>>>()?;
    let mut normal = Vec3::ZERO;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    let axis = {
        let absolute = normal.abs();
        if absolute.x >= absolute.y && absolute.x >= absolute.z {
            0
        } else if absolute.y >= absolute.z {
            1
        } else {
            2
        }
    };
    let project = |point: Vec3| match axis {
        0 => Vec2::new(point.y, point.z),
        1 => Vec2::new(point.x, point.z),
        _ => Vec2::new(point.x, point.y),
    };
    let projected = points.iter().copied().map(project).collect::<Vec<_>>();
    let signed_area = (0..projected.len())
        .map(|index| {
            let a = projected[index];
            let b = projected[(index + 1) % projected.len()];
            a.x * b.y - b.x * a.y
        })
        .sum::<f32>();
    if signed_area.abs() <= 0.00000001 {
        return None;
    }
    let winding = signed_area.signum();
    let cross = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
    let contains = |point: Vec2, a: Vec2, b: Vec2, c: Vec2| {
        let ab = cross(a, b, point) * winding;
        let bc = cross(b, c, point) * winding;
        let ca = cross(c, a, point) * winding;
        ab >= -0.000001 && bc >= -0.000001 && ca >= -0.000001
    };
    let mut remaining = (0..polygon.len()).collect::<Vec<_>>();
    let mut triangles = Vec::with_capacity(polygon.len() - 2);
    while remaining.len() > 3 {
        let mut ear = None;
        for slot in 0..remaining.len() {
            let previous = remaining[(slot + remaining.len() - 1) % remaining.len()];
            let current = remaining[slot];
            let next = remaining[(slot + 1) % remaining.len()];
            if cross(projected[previous], projected[current], projected[next]) * winding <= 0.000001
            {
                continue;
            }
            if remaining.iter().copied().any(|candidate| {
                candidate != previous
                    && candidate != current
                    && candidate != next
                    && contains(
                        projected[candidate],
                        projected[previous],
                        projected[current],
                        projected[next],
                    )
            }) {
                continue;
            }
            ear = Some((slot, [polygon[previous], polygon[current], polygon[next]]));
            break;
        }
        let (slot, triangle) = ear?;
        triangles.push(triangle);
        remaining.remove(slot);
    }
    triangles.push([
        polygon[remaining[0]],
        polygon[remaining[1]],
        polygon[remaining[2]],
    ]);
    Some(triangles)
}

pub(super) fn append_dff_polygon_fill(
    raw: &mut RawMesh,
    polygon: &[usize],
    material: u16,
) -> Option<(usize, usize)> {
    let triangles = triangulate_dff_polygon(polygon, |index| {
        raw.vertices.get(index).map(|point| to_mq(*point))
    })?;
    ensure_raw_uvs(raw);
    let first = raw.triangles.len();
    let referenced_before = raw.triangles[..first]
        .iter()
        .flat_map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .collect::<BTreeSet<_>>();
    // RenderWare stores UVs on geometry vertices. Reusing an existing vertex
    // would also reuse whatever unrelated UV it had on the old face, which is
    // the usual cause of a newly made face becoming a stretched smear. Give
    // every reused polygon corner an independent record before projection so
    // the new face can have one coherent mapping without touching its
    // surroundings.
    let remap = polygon
        .iter()
        .copied()
        .filter(|index| referenced_before.contains(index))
        .map(|old| (old, raw_append_vertex_copy(raw, old)))
        .collect::<BTreeMap<_, _>>();
    let uv_polygon = polygon
        .iter()
        .map(|index| remap.get(index).copied().unwrap_or(*index))
        .collect::<Vec<_>>();
    for [a, b, c] in triangles {
        raw.triangles.push(Tri {
            a: remap.get(&a).copied().unwrap_or(a) as u32,
            b: remap.get(&b).copied().unwrap_or(b) as u32,
            c: remap.get(&c).copied().unwrap_or(c) as u32,
            material,
        });
    }
    if contextualize_created_face_uvs(raw, &uv_polygon, first, material) == 0 {
        let created_faces = (first..raw.triangles.len()).collect::<BTreeSet<_>>();
        face_aligned_unwrap_raw_vertices(
            raw,
            &uv_polygon.iter().copied().collect(),
            &created_faces,
        );
    }
    Some((first, raw.triangles.len() - first))
}

pub(super) fn align_bridge_loop(
    first: &[usize],
    second: &[usize],
    closed: bool,
    point_at: impl Fn(usize) -> Option<Vec3> + Copy,
) -> Option<Vec<usize>> {
    if first.len() < 2 || second.len() < 2 {
        return None;
    }
    if !closed {
        let first_start = point_at(*first.first()?)?;
        let first_end = point_at(*first.last()?)?;
        let second_start = point_at(*second.first()?)?;
        let second_end = point_at(*second.last()?)?;
        let direct =
            first_start.distance_squared(second_start) + first_end.distance_squared(second_end);
        let crossed =
            first_start.distance_squared(second_end) + first_end.distance_squared(second_start);
        let mut aligned = second.to_vec();
        if crossed < direct {
            aligned.reverse();
        }
        return Some(aligned);
    }
    let mut best = None::<(Vec<usize>, f32)>;
    for reversed in [false, true] {
        let mut candidate = second.to_vec();
        if reversed {
            candidate.reverse();
        }
        let rotations = if closed { candidate.len() } else { 1 };
        for rotate in 0..rotations {
            let mut rotated = candidate.clone();
            rotated.rotate_left(rotate);
            let mut score = 0.0;
            for (a, b) in first.iter().zip(rotated.iter()) {
                score += point_at(*a)?.distance_squared(point_at(*b)?);
            }
            if best
                .as_ref()
                .is_none_or(|(_, best_score)| score < *best_score)
            {
                best = Some((rotated, score));
            }
        }
    }
    best.map(|(indices, _)| indices)
}

pub(super) fn bridge_selected_edge_loops(
    camera_pos: Vec3,
    edges: &BTreeSet<(usize, usize)>,
    point_at: impl Fn(usize) -> Option<Vec3> + Copy,
) -> Option<Vec<BridgeFace>> {
    let components = selected_edge_components(edges)?;
    if components.len() != 2 {
        return None;
    }
    let (first, first_closed) = &components[0];
    let (second, second_closed) = &components[1];
    if first_closed != second_closed {
        return None;
    }
    let second = align_bridge_loop(first, second, *first_closed, point_at)?;
    if !*first_closed && first.len() != second.len() {
        let first_t = bridge_chain_parameters(first, point_at)?;
        let second_t = bridge_chain_parameters(&second, point_at)?;
        let mut faces = Vec::new();
        let mut i = 0usize;
        let mut j = 0usize;
        const PARAM_EPSILON: f32 = 0.0001;
        while i + 1 < first.len() || j + 1 < second.len() {
            let next_first = first_t.get(i + 1).copied().unwrap_or(f32::INFINITY);
            let next_second = second_t.get(j + 1).copied().unwrap_or(f32::INFINITY);
            if i + 1 < first.len()
                && j + 1 < second.len()
                && (next_first - next_second).abs() <= PARAM_EPSILON
            {
                faces.push(BridgeFace::Quad(bridge_edge_indices(
                    camera_pos,
                    (first[i], first[i + 1]),
                    (second[j], second[j + 1]),
                    point_at,
                )?));
                i += 1;
                j += 1;
            } else if i + 1 < first.len() && (j + 1 >= second.len() || next_first < next_second) {
                faces.push(BridgeFace::Tri(bridge_triangle_indices(
                    camera_pos,
                    [first[i], first[i + 1], second[j]],
                    point_at,
                )?));
                i += 1;
            } else if j + 1 < second.len() {
                faces.push(BridgeFace::Tri(bridge_triangle_indices(
                    camera_pos,
                    [first[i], second[j + 1], second[j]],
                    point_at,
                )?));
                j += 1;
            } else {
                break;
            }
        }
        return Some(faces);
    }
    if first.len() != second.len() {
        return None;
    }
    let segment_count = if *first_closed {
        first.len()
    } else {
        first.len().saturating_sub(1)
    };
    let mut faces = Vec::new();
    for i in 0..segment_count {
        let next = (i + 1) % first.len();
        faces.push(BridgeFace::Quad(bridge_edge_indices(
            camera_pos,
            (first[i], first[next]),
            (second[i], second[next]),
            point_at,
        )?));
    }
    Some(faces)
}

pub(super) fn bridge_face_triangle_count(faces: &[BridgeFace]) -> usize {
    faces.iter().copied().map(BridgeFace::triangle_count).sum()
}

pub(super) fn push_dff_bridge_faces(raw: &mut RawMesh, faces: &[BridgeFace], material: u16) {
    for face in faces {
        match *face {
            BridgeFace::Tri(indices) => raw.triangles.push(Tri {
                a: indices[0] as u32,
                b: indices[1] as u32,
                c: indices[2] as u32,
                material,
            }),
            BridgeFace::Quad(indices) => {
                raw.triangles.push(Tri {
                    a: indices[0] as u32,
                    b: indices[1] as u32,
                    c: indices[2] as u32,
                    material,
                });
                raw.triangles.push(Tri {
                    a: indices[0] as u32,
                    b: indices[2] as u32,
                    c: indices[3] as u32,
                    material,
                });
            }
        }
    }
}

pub(super) fn bridge_faces_fit_col(faces: &[BridgeFace]) -> bool {
    faces.iter().all(|face| match *face {
        BridgeFace::Tri(indices) => indices.iter().all(|idx| *idx <= u16::MAX as usize),
        BridgeFace::Quad(indices) => indices.iter().all(|idx| *idx <= u16::MAX as usize),
    })
}

pub(super) fn push_col_bridge_faces(
    mesh: &mut CollisionMesh,
    faces: &[BridgeFace],
    material: u8,
    light: u8,
    img_path: &Path,
) {
    for face in faces {
        let mut push = |a: usize, b: usize, c: usize| {
            mesh.faces.push(CollisionFace {
                a: a as u16,
                b: b as u16,
                c: c as u16,
                material,
                light,
                img_path: img_path.to_path_buf(),
                material_file_offset: 0,
                light_file_offset: 0,
            });
        };
        match *face {
            BridgeFace::Tri(indices) => push(indices[0], indices[1], indices[2]),
            BridgeFace::Quad(indices) => {
                push(indices[0], indices[1], indices[2]);
                push(indices[0], indices[2], indices[3]);
            }
        }
    }
}

pub(super) fn dff_set_single_face_selection(dff: &mut EditingDffState, face: usize) {
    dff.selected_face = Some(face);
    dff.selected_faces.clear();
    dff.selected_faces.insert(face);
}

pub(super) fn dff_toggle_face_selection(dff: &mut EditingDffState, face: usize) {
    if face >= dff.raw.triangles.len() {
        return;
    }
    dff.selected_face = Some(face);
    if !dff.selected_faces.insert(face) {
        dff.selected_faces.remove(&face);
        if dff.selected_faces.is_empty() {
            dff.selected_faces.insert(face);
        }
    }
}

pub(super) fn dff_boolean_box_for_raw(raw: &RawMesh) -> DffBooleanBox {
    let bounds = bounds_from_vertices(&raw.vertices);
    let center = (bounds.min + bounds.max) * 0.5;
    let size = (bounds.max - bounds.min).length().max(16.0) * 0.08;
    DffBooleanBox {
        center: from_mq(center),
        half_extents: V3 {
            x: size,
            y: size,
            z: size,
        },
    }
}

/// Split a polygon against one of the six half-spaces defining the cutter.
/// Negative distances are inside the box. The same interpolated vertex is
/// shared by both halves so the resulting cut has a clean, editable boundary.
pub(super) fn dff_split_polygon_at_cutter_plane(
    raw: &mut RawMesh,
    polygon: &[usize],
    axis: usize,
    sign: f32,
    limit: f32,
) -> (Vec<usize>, Vec<usize>) {
    let distance = |point: V3| match axis {
        0 => sign * point.x - limit,
        1 => sign * point.y - limit,
        _ => sign * point.z - limit,
    };
    let mut inside = Vec::new();
    let mut outside = Vec::new();
    for edge in 0..polygon.len() {
        let a = polygon[edge];
        let b = polygon[(edge + 1) % polygon.len()];
        let da = distance(raw.vertices[a]);
        let db = distance(raw.vertices[b]);
        let a_inside = da <= 1.0e-5;
        if a_inside {
            inside.push(a);
        } else {
            outside.push(a);
        }
        if a_inside != (db <= 1.0e-5) {
            let t = (da / (da - db)).clamp(0.0, 1.0);
            let cut = raw_append_vertex_lerp(raw, a, b, t);
            inside.push(cut);
            outside.push(cut);
        }
    }
    (inside, outside)
}

pub(super) fn dff_triangulate_polygon(output: &mut Vec<Tri>, polygon: &[usize], material: u16) {
    for index in 1..polygon.len().saturating_sub(1) {
        output.push(Tri {
            a: polygon[0] as u32,
            b: polygon[index] as u32,
            c: polygon[index + 1] as u32,
            material,
        });
    }
}

/// Subtract an axis-aligned box from the mesh. Intersected triangles are
/// clipped at all six box planes; only the portion inside the cutter is
/// discarded. The return value is the number of source faces that changed.
pub(crate) fn apply_dff_boolean_box(raw: &mut RawMesh, cutter: DffBooleanBox) -> usize {
    let source = raw.triangles.clone();
    let planes = [
        (0, 1.0, cutter.center.x + cutter.half_extents.x),
        (0, -1.0, -cutter.center.x + cutter.half_extents.x),
        (1, 1.0, cutter.center.y + cutter.half_extents.y),
        (1, -1.0, -cutter.center.y + cutter.half_extents.y),
        (2, 1.0, cutter.center.z + cutter.half_extents.z),
        (2, -1.0, -cutter.center.z + cutter.half_extents.z),
    ];
    let mut output = Vec::with_capacity(source.len());
    let mut changed = 0usize;
    for tri in source {
        let original = [tri.a as usize, tri.b as usize, tri.c as usize];
        if original.iter().any(|index| *index >= raw.vertices.len()) {
            output.push(tri);
            continue;
        }
        let mut candidates = vec![original.to_vec()];
        let mut retained = Vec::<Vec<usize>>::new();
        for (axis, sign, limit) in planes {
            let mut next = Vec::new();
            for polygon in candidates {
                let (inside, outside) =
                    dff_split_polygon_at_cutter_plane(raw, &polygon, axis, sign, limit);
                if outside.len() >= 3 {
                    retained.push(outside);
                }
                if inside.len() >= 3 {
                    next.push(inside);
                }
            }
            candidates = next;
            if candidates.is_empty() {
                break;
            }
        }
        // Polygons still in `candidates` lie inside every cutter plane and are
        // intentionally discarded. A lone retained original triangle means
        // this face never intersected the cutter.
        let unchanged =
            candidates.is_empty() && retained.len() == 1 && retained[0].as_slice() == original;
        if !unchanged {
            changed += 1;
        }
        for polygon in retained {
            dff_triangulate_polygon(&mut output, &polygon, tri.material);
        }
    }
    raw.triangles = output;
    changed
}

pub(crate) fn compact_raw_vertices(raw: &mut RawMesh) {
    let mut used = vec![false; raw.vertices.len()];
    for tri in &raw.triangles {
        for idx in [tri.a, tri.b, tri.c] {
            if let Some(slot) = used.get_mut(idx as usize) {
                *slot = true;
            }
        }
    }
    let mut remap = vec![0usize; raw.vertices.len()];
    let mut next = 0usize;
    for (idx, is_used) in used.iter().copied().enumerate() {
        if is_used {
            remap[idx] = next;
            next += 1;
        }
    }
    let take_used_v3 = |values: &mut Vec<V3>| {
        if values.len() == used.len() {
            *values = values
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| used[idx].then_some(value))
                .collect();
        }
    };
    take_used_v3(&mut raw.vertices);
    take_used_v3(&mut raw.normals);
    take_used_v3(&mut raw.prelit_colors);
    take_used_v3(&mut raw.night_prelit_colors);
    let take_used_f32 = |values: &mut Vec<f32>| {
        if values.len() == used.len() {
            *values = values
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| used[idx].then_some(value))
                .collect();
        }
    };
    take_used_f32(&mut raw.prelit_alphas);
    take_used_f32(&mut raw.night_prelit_alphas);
    if raw.uvs.len() == used.len() {
        raw.uvs = raw
            .uvs
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(idx, value)| used[idx].then_some(value))
            .collect();
    }
    for uvs in &mut raw.secondary_uvs {
        if uvs.len() == used.len() {
            *uvs = uvs
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| used[idx].then_some(value))
                .collect();
        }
    }
    if raw.light_flags.len() == used.len() {
        raw.light_flags = raw
            .light_flags
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(idx, value)| used[idx].then_some(value))
            .collect();
    }
    for tri in &mut raw.triangles {
        tri.a = remap[tri.a as usize] as u32;
        tri.b = remap[tri.b as usize] as u32;
        tri.c = remap[tri.c as usize] as u32;
    }
}

pub(super) fn compact_col_mesh_vertices(mesh: &mut CollisionMesh) {
    let mut used = vec![false; mesh.vertices.len()];
    for face in &mesh.faces {
        for idx in [face.a, face.b, face.c] {
            if let Some(slot) = used.get_mut(idx as usize) {
                *slot = true;
            }
        }
    }
    let mut remap = vec![0usize; mesh.vertices.len()];
    let mut next = 0usize;
    for (idx, is_used) in used.iter().copied().enumerate() {
        if is_used {
            remap[idx] = next;
            next += 1;
        }
    }
    mesh.vertices = mesh
        .vertices
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(idx, value)| used[idx].then_some(value))
        .collect();
    for face in &mut mesh.faces {
        face.a = remap[face.a as usize] as u16;
        face.b = remap[face.b as usize] as u16;
        face.c = remap[face.c as usize] as u16;
    }
    mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
}

pub(super) fn remove_raw_vertices(raw: &mut RawMesh, selected: &BTreeSet<usize>) -> (usize, usize) {
    if selected.is_empty() {
        return (0, 0);
    }
    let original_len = raw.vertices.len();
    let mut keep = vec![true; original_len];
    for idx in selected {
        if let Some(slot) = keep.get_mut(*idx) {
            *slot = false;
        }
    }
    let mut remap = vec![usize::MAX; original_len];
    let mut next = 0usize;
    for (idx, should_keep) in keep.iter().copied().enumerate() {
        if should_keep {
            remap[idx] = next;
            next += 1;
        }
    }
    let before_faces = raw.triangles.len();
    raw.triangles.retain_mut(|tri| {
        let indices = [tri.a as usize, tri.b as usize, tri.c as usize];
        if indices
            .iter()
            .any(|idx| *idx >= original_len || !keep[*idx])
        {
            return false;
        }
        tri.a = remap[tri.a as usize] as u32;
        tri.b = remap[tri.b as usize] as u32;
        tri.c = remap[tri.c as usize] as u32;
        true
    });
    let take_kept_v3 = |values: &mut Vec<V3>| {
        if values.len() == original_len {
            *values = values
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| keep[idx].then_some(value))
                .collect();
        }
    };
    take_kept_v3(&mut raw.vertices);
    take_kept_v3(&mut raw.normals);
    take_kept_v3(&mut raw.prelit_colors);
    take_kept_v3(&mut raw.night_prelit_colors);
    let take_kept_f32 = |values: &mut Vec<f32>| {
        if values.len() == original_len {
            *values = values
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| keep[idx].then_some(value))
                .collect();
        }
    };
    take_kept_f32(&mut raw.prelit_alphas);
    take_kept_f32(&mut raw.night_prelit_alphas);
    if raw.uvs.len() == original_len {
        raw.uvs = raw
            .uvs
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(idx, value)| keep[idx].then_some(value))
            .collect();
    }
    for uvs in &mut raw.secondary_uvs {
        if uvs.len() == original_len {
            *uvs = uvs
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(idx, value)| keep[idx].then_some(value))
                .collect();
        }
    }
    if raw.light_flags.len() == original_len {
        raw.light_flags = raw
            .light_flags
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(idx, value)| keep[idx].then_some(value))
            .collect();
    }
    let removed_vertices = original_len.saturating_sub(raw.vertices.len());
    let removed_faces = before_faces.saturating_sub(raw.triangles.len());
    (removed_vertices, removed_faces)
}

pub(super) fn remove_col_vertices(
    mesh: &mut CollisionMesh,
    selected: &BTreeSet<usize>,
) -> (usize, usize) {
    if selected.is_empty() {
        return (0, 0);
    }
    let original_len = mesh.vertices.len();
    let mut keep = vec![true; original_len];
    for idx in selected {
        if let Some(slot) = keep.get_mut(*idx) {
            *slot = false;
        }
    }
    let mut remap = vec![usize::MAX; original_len];
    let mut next = 0usize;
    for (idx, should_keep) in keep.iter().copied().enumerate() {
        if should_keep {
            remap[idx] = next;
            next += 1;
        }
    }
    let before_faces = mesh.faces.len();
    mesh.faces.retain_mut(|face| {
        let indices = [face.a as usize, face.b as usize, face.c as usize];
        if indices
            .iter()
            .any(|idx| *idx >= original_len || !keep[*idx])
        {
            return false;
        }
        face.a = remap[face.a as usize] as u16;
        face.b = remap[face.b as usize] as u16;
        face.c = remap[face.c as usize] as u16;
        true
    });
    mesh.vertices = mesh
        .vertices
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(idx, value)| keep[idx].then_some(value))
        .collect();
    mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
    let removed_vertices = original_len.saturating_sub(mesh.vertices.len());
    let removed_faces = before_faces.saturating_sub(mesh.faces.len());
    (removed_vertices, removed_faces)
}

/// Max UV distance for two co-located vertices to be considered weldable.
/// Vertices on opposite sides of a texture seam carry different UVs and must
/// stay separate, otherwise the texture smears across the seam.
pub(super) const MERGE_UV_EPSILON: f32 = 1.0 / 1024.0;

pub(super) fn merge_points_by_distance(
    vertices: &[V3],
    uv_sets: &[&[V2]],
    distance: f32,
) -> (Vec<usize>, usize) {
    let threshold = distance.max(0.0);
    if threshold <= 0.0 {
        return ((0..vertices.len()).collect(), 0);
    }
    let threshold2 = threshold * threshold;
    let uv_eps2 = MERGE_UV_EPSILON * MERGE_UV_EPSILON;
    let cell = threshold;
    let mut remap = vec![usize::MAX; vertices.len()];
    let mut representatives = Vec::<usize>::new();
    let mut grid = HashMap::<[i32; 3], Vec<usize>>::new();
    for (idx, vertex) in vertices.iter().enumerate() {
        let key = [
            (vertex.x / cell).floor() as i32,
            (vertex.y / cell).floor() as i32,
            (vertex.z / cell).floor() as i32,
        ];
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let neighbor = [key[0] + dx, key[1] + dy, key[2] + dz];
                    let Some(candidates) = grid.get(&neighbor) else {
                        continue;
                    };
                    for rep_slot in candidates {
                        let rep_idx = representatives[*rep_slot];
                        let rep = vertices[rep_idx];
                        let d2 = (vertex.x - rep.x).powi(2)
                            + (vertex.y - rep.y).powi(2)
                            + (vertex.z - rep.z).powi(2);
                        if d2 > threshold2 {
                            continue;
                        }
                        let mut uv_compatible = true;
                        for uvs in uv_sets {
                            let (a, b) = (uvs[idx], uvs[rep_idx]);
                            let uv_d2 = (a.u - b.u).powi(2) + (a.v - b.v).powi(2);
                            if uv_d2 > uv_eps2 {
                                uv_compatible = false;
                                break;
                            }
                        }
                        if !uv_compatible {
                            continue;
                        }
                        found = Some(*rep_slot);
                        break 'search;
                    }
                }
            }
        }
        let rep_slot = if let Some(rep_slot) = found {
            rep_slot
        } else {
            let rep_slot = representatives.len();
            representatives.push(idx);
            grid.entry(key).or_default().push(rep_slot);
            rep_slot
        };
        remap[idx] = rep_slot;
    }
    let merged = vertices.len().saturating_sub(representatives.len());
    (remap, merged)
}

pub(super) fn take_representatives_v3(
    values: &mut Vec<V3>,
    representatives: &[usize],
    original_len: usize,
) {
    if values.len() == original_len {
        *values = representatives
            .iter()
            .filter_map(|idx| values.get(*idx).copied())
            .collect();
    }
}

pub(super) fn take_representatives_v2(
    values: &mut Vec<V2>,
    representatives: &[usize],
    original_len: usize,
) {
    if values.len() == original_len {
        *values = representatives
            .iter()
            .filter_map(|idx| values.get(*idx).copied())
            .collect();
    }
}

pub(super) fn take_representatives_f32(
    values: &mut Vec<f32>,
    representatives: &[usize],
    original_len: usize,
) {
    if values.len() == original_len {
        *values = representatives
            .iter()
            .filter_map(|idx| values.get(*idx).copied())
            .collect();
    }
}

pub(super) fn merge_raw_vertices_by_distance(raw: &mut RawMesh, distance: f32) -> usize {
    let original_len = raw.vertices.len();
    let mut uv_sets = Vec::new();
    if raw.uvs.len() == original_len {
        uv_sets.push(raw.uvs.as_slice());
    }
    uv_sets.extend(
        raw.secondary_uvs
            .iter()
            .filter(|uvs| uvs.len() == original_len)
            .map(Vec::as_slice),
    );
    let (remap, merged) = merge_points_by_distance(&raw.vertices, &uv_sets, distance);
    if merged == 0 {
        return 0;
    }
    let mut representatives = vec![usize::MAX; original_len - merged];
    for (idx, rep) in remap.iter().copied().enumerate() {
        representatives[rep] = representatives[rep].min(idx);
    }
    raw.vertices = representatives
        .iter()
        .filter_map(|idx| raw.vertices.get(*idx).copied())
        .collect();
    take_representatives_v3(&mut raw.normals, &representatives, original_len);
    take_representatives_v3(&mut raw.prelit_colors, &representatives, original_len);
    take_representatives_f32(&mut raw.prelit_alphas, &representatives, original_len);
    take_representatives_v3(&mut raw.night_prelit_colors, &representatives, original_len);
    take_representatives_f32(&mut raw.night_prelit_alphas, &representatives, original_len);
    take_representatives_v2(&mut raw.uvs, &representatives, original_len);
    for uvs in &mut raw.secondary_uvs {
        take_representatives_v2(uvs, &representatives, original_len);
    }
    if raw.light_flags.len() == original_len {
        raw.light_flags = representatives
            .iter()
            .filter_map(|idx| raw.light_flags.get(*idx).copied())
            .collect();
    }
    raw.triangles.retain_mut(|tri| {
        tri.a = remap[tri.a as usize] as u32;
        tri.b = remap[tri.b as usize] as u32;
        tri.c = remap[tri.c as usize] as u32;
        tri.a != tri.b && tri.b != tri.c && tri.c != tri.a
    });
    recalc_raw_normals(raw);
    merged
}

pub(super) fn raw_vertices_have_compatible_uvs(raw: &RawMesh, a: usize, b: usize) -> bool {
    let uv_eps2 = MERGE_UV_EPSILON * MERGE_UV_EPSILON;
    std::iter::once(&raw.uvs)
        .chain(raw.secondary_uvs.iter())
        .filter(|uvs| uvs.len() == raw.vertices.len())
        .all(|uvs| {
            let (Some(a), Some(b)) = (uvs.get(a), uvs.get(b)) else {
                return true;
            };
            (a.u - b.u).powi(2) + (a.v - b.v).powi(2) <= uv_eps2
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DffMergeTarget {
    Center,
    First,
    Last,
}

pub(super) fn merge_target_position(
    vertices: &[V3],
    selected: &[usize],
    active: Option<usize>,
    target: DffMergeTarget,
) -> Option<V3> {
    match target {
        DffMergeTarget::Center => {
            let mut centroid = V3::default();
            for idx in selected {
                let vertex = *vertices.get(*idx)?;
                centroid.x += vertex.x;
                centroid.y += vertex.y;
                centroid.z += vertex.z;
            }
            let count = selected.len() as f32;
            centroid.x /= count;
            centroid.y /= count;
            centroid.z /= count;
            Some(centroid)
        }
        DffMergeTarget::First => selected.first().and_then(|idx| vertices.get(*idx)).copied(),
        DffMergeTarget::Last => active
            .filter(|idx| selected.contains(idx))
            .or_else(|| selected.last().copied())
            .and_then(|idx| vertices.get(idx))
            .copied(),
    }
}

pub(super) fn merge_selected_raw_vertices_preserving_uvs(
    raw: &mut RawMesh,
    selected: &BTreeSet<usize>,
    active: Option<usize>,
    target: DffMergeTarget,
) -> Option<(V3, usize)> {
    let selected = selected
        .iter()
        .copied()
        .filter(|idx| *idx < raw.vertices.len())
        .collect::<Vec<_>>();
    if selected.len() < 2 {
        return None;
    }

    let position = merge_target_position(&raw.vertices, &selected, active, target)?;

    let mut groups = Vec::<Vec<usize>>::new();
    for idx in selected {
        if let Some(group) = groups.iter_mut().find(|group| {
            group
                .first()
                .is_some_and(|rep| raw_vertices_have_compatible_uvs(raw, *rep, idx))
        }) {
            group.push(idx);
        } else {
            groups.push(vec![idx]);
        }
    }

    let mut remap = (0..raw.vertices.len()).collect::<Vec<_>>();
    for group in &groups {
        let Some((&target, rest)) = group.split_first() else {
            continue;
        };
        if let Some(vertex) = raw.vertices.get_mut(target) {
            *vertex = position;
        }
        for idx in rest {
            remap[*idx] = target;
        }
    }

    raw.triangles.retain_mut(|tri| {
        for slot in [&mut tri.a, &mut tri.b, &mut tri.c] {
            if let Some(target) = remap.get(*slot as usize) {
                *slot = *target as u32;
            }
        }
        tri.a != tri.b && tri.b != tri.c && tri.c != tri.a
    });

    Some((position, groups.len()))
}

pub(super) fn merge_col_vertices_by_distance(mesh: &mut CollisionMesh, distance: f32) -> usize {
    let original_len = mesh.vertices.len();
    let (remap, merged) = merge_points_by_distance(&mesh.vertices, &[], distance);
    if merged == 0 {
        return 0;
    }
    let mut representatives = vec![usize::MAX; original_len - merged];
    for (idx, rep) in remap.iter().copied().enumerate() {
        representatives[rep] = representatives[rep].min(idx);
    }
    mesh.vertices = representatives
        .iter()
        .filter_map(|idx| mesh.vertices.get(*idx).copied())
        .collect();
    mesh.faces.retain_mut(|face| {
        face.a = remap[face.a as usize] as u16;
        face.b = remap[face.b as usize] as u16;
        face.c = remap[face.c as usize] as u16;
        face.a != face.b && face.b != face.c && face.c != face.a
    });
    mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
    merged
}

pub(crate) fn editing_delete_selected_material(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Material face deletion is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return;
    }
    let material = dff.selected_material;
    let before = dff.raw.triangles.len();
    dff.raw
        .triangles
        .retain(|tri| tri.material as usize != material);
    let removed = before.saturating_sub(dff.raw.triangles.len());
    if removed > 0 {
        recalc_raw_normals(&mut dff.raw);
        dff.dirty = true;
        dff.selected_face = None;
        dff.selected_faces.clear();
        dff.selected_edges.clear();
        dff.selected_vertex = None;
        dff.selected_vertices.clear();
        app.status_message = format!("Deleted {removed} face(s) using material {material}");
        refresh_editing_dff_preview(app);
    } else {
        app.status_message = "Selected material has no faces to delete".to_string();
    }
}

pub(crate) fn editing_delete_selected_dff_face(app: &mut AppState) {
    if apply_dff_void_operation_to_multi_selection(
        app,
        "Deleted faces",
        editing_delete_selected_dff_face,
    ) {
        return;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Face deletion is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return;
    }
    let selected = dff_selected_face_set(dff);
    if selected.is_empty() {
        app.status_message = "Pick a DFF face first".to_string();
        return;
    }
    dff.raw.triangles = dff
        .raw
        .triangles
        .iter()
        .enumerate()
        .filter(|(idx, _)| !selected.contains(idx))
        .map(|(_, tri)| *tri)
        .collect();
    compact_raw_vertices(&mut dff.raw);
    recalc_raw_normals(&mut dff.raw);
    dff.selected_face = None;
    dff.selected_faces.clear();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!("Deleted {} DFF face(s)", selected.len());
    refresh_editing_dff_preview(app);
}

pub(crate) fn editing_delete_selected_dff_vertex(app: &mut AppState) {
    if apply_dff_void_operation_to_multi_selection(
        app,
        "Deleted vertices",
        editing_delete_selected_dff_vertex,
    ) {
        return;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    if dff.raw.components.len() > 1 {
        app.status_message = "Vertex deletion is disabled for multi-geometry DFFs; separate the target geometry first".to_string();
        return;
    }
    let selected = dff_selected_vertex_set(dff);
    if selected.is_empty() {
        app.status_message = "Pick a DFF vertex first".to_string();
        return;
    }
    let (removed_vertices, removed_faces) = remove_raw_vertices(&mut dff.raw, &selected);
    if removed_vertices == 0 {
        app.status_message = "Selected DFF vertex no longer exists".to_string();
        return;
    }
    recalc_raw_normals(&mut dff.raw);
    dff.selected_face = None;
    dff.selected_faces.clear();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message =
        format!("Deleted {removed_vertices} DFF vertex(es) and {removed_faces} attached face(s)");
    refresh_editing_dff_preview(app);
}

pub(crate) fn editing_delete_selected_dff_edge(app: &mut AppState) {
    if apply_dff_void_operation_to_multi_selection(
        app,
        "Deleted edges",
        editing_delete_selected_dff_edge,
    ) {
        return;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    if dff.raw.components.len() > 1 {
        app.status_message =
            "Edge deletion is disabled for multi-geometry DFFs; separate the target geometry first"
                .to_string();
        return;
    }
    let selected = dff_selected_edge_set(dff);
    if selected.is_empty() {
        app.status_message = "Select DFF edge(s) first".to_string();
        return;
    }
    let before = dff.raw.triangles.len();
    dff.raw.triangles.retain(|tri| {
        !dff_triangle_edge_vertices(tri)
            .iter()
            .any(|edge| selected.contains(edge))
    });
    let removed = before.saturating_sub(dff.raw.triangles.len());
    if removed == 0 {
        app.status_message = "Selected DFF edge(s) have no attached faces".to_string();
        return;
    }
    compact_raw_vertices(&mut dff.raw);
    recalc_raw_normals(&mut dff.raw);
    dff.selected_face = None;
    dff.selected_faces.clear();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!(
        "Deleted {} DFF edge selection(s) and {removed} attached face(s)",
        selected.len()
    );
    refresh_editing_dff_preview(app);
}

pub(crate) fn selected_editing_dff_vertex_position(app: &AppState) -> Option<Vec3> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    let selected = dff_selected_vertex_set(dff);
    if selected.is_empty() {
        return None;
    }
    let mut sum = Vec3::ZERO;
    let mut count = 0.0f32;
    for idx in selected {
        if let Some(vertex) = dff.raw.vertices.get(idx) {
            sum += to_mq(*vertex);
            count += 1.0;
        }
    }
    (count > 0.0).then_some(sum / count)
}

pub(crate) fn selected_editing_dff_vertices(app: &AppState) -> Vec<(usize, V3)> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return Vec::new();
    };
    dff_selected_vertex_set(dff)
        .into_iter()
        .filter_map(|index| {
            dff.raw
                .vertices
                .get(index)
                .copied()
                .map(|vertex| (index, vertex))
        })
        .collect()
}

pub(crate) fn scale_selected_editing_dff_vertices_from(
    app: &mut AppState,
    start_vertices: &[(usize, V3)],
    pivot: V3,
    factors: Vec3,
) -> Result<usize, String> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return Err("Open a DFF in Editing first".to_string());
    };
    if start_vertices.is_empty() {
        return Err("Select DFF vertices, edges, or faces first".to_string());
    }
    let mut scaled = 0usize;
    for (index, start) in start_vertices {
        if let Some(vertex) = dff.raw.vertices.get_mut(*index) {
            vertex.x = pivot.x + (start.x - pivot.x) * factors.x;
            vertex.y = pivot.y + (start.y - pivot.y) * factors.y;
            vertex.z = pivot.z + (start.z - pivot.z) * factors.z;
            scaled += 1;
        }
    }
    if scaled == 0 {
        return Err("Selected DFF vertices no longer exist".to_string());
    }
    recalc_raw_normals(&mut dff.raw);
    dff.dirty = true;
    refresh_editing_dff_preview(app);
    Ok(scaled)
}

pub(crate) fn selected_editing_dff_boolean_box_position(app: &AppState) -> Option<Vec3> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    dff.boolean_box.map(|cutter| to_mq(cutter.center))
}

pub(crate) fn selected_editing_dff_2dfx_position(app: &AppState) -> Option<Vec3> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    let idx = dff.selected_2dfx?;
    dff.raw
        .effects_2dfx
        .get(idx)
        .map(|effect| to_mq(effect.position))
}

pub(super) fn dff_2dfx_effect_rotation(effect: &Dff2dEffect) -> Option<V3> {
    match effect.effect_id {
        // SA roadsigns store Euler degrees at payload offsets 8, 12, and 16.
        7 if effect.payload.len() >= 20 => Some(V3 {
            x: f32::from_le_bytes(read_payload(&effect.payload, 8)),
            y: f32::from_le_bytes(read_payload(&effect.payload, 12)),
            z: f32::from_le_bytes(read_payload(&effect.payload, 16)),
        }),
        _ => None,
    }
}

pub(crate) fn dff_2dfx_rotation_matrix(rotation: V3) -> Mat4 {
    // GTA:SA applies roadsign rotations in Y, X, Z order.
    Mat4::from_rotation_z(rotation.z.to_radians())
        * Mat4::from_rotation_x(rotation.x.to_radians())
        * Mat4::from_rotation_y(rotation.y.to_radians())
}

pub(crate) fn selected_editing_dff_2dfx_rotation(app: &AppState) -> Option<V3> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    let effect = dff.raw.effects_2dfx.get(dff.selected_2dfx?)?;
    dff_2dfx_effect_rotation(effect)
}

pub(super) fn set_dff_2dfx_effect_rotation(effect: &mut Dff2dEffect, rotation: V3) -> bool {
    if effect.effect_id != 7 {
        return false;
    }
    effect.payload.resize(effect.payload.len().max(88), 0);
    for (offset, value) in [(8, rotation.x), (12, rotation.y), (16, rotation.z)] {
        effect.payload[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    true
}

pub(crate) fn set_selected_editing_dff_2dfx_rotation(
    app: &mut AppState,
    rotation: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return Err("Open a DFF in Editing first".to_string());
    };
    let Some(idx) = dff.selected_2dfx else {
        return Err("Select a DFF 2DFX entry first".to_string());
    };
    let Some(effect) = dff.raw.effects_2dfx.get_mut(idx) else {
        return Err("Selected DFF 2DFX entry no longer exists".to_string());
    };
    if !set_dff_2dfx_effect_rotation(effect, rotation) {
        return Err(format!(
            "{} 2DFX effects do not expose an Euler rotation",
            dff_2dfx_label(effect.effect_id)
        ));
    }
    dff.dirty = true;
    app.status_message = format!("Rotated DFF road sign {}", idx + 1);
    Ok(())
}

pub(crate) fn set_selected_editing_dff_vertex_position(
    app: &mut AppState,
    position: V3,
) -> Result<(), String> {
    let multi_move = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.multi_select && editing_multi_selected_model_indices(dff).len() > 1
    );
    if multi_move {
        let moved = {
            let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
                return Err("Open a DFF in Editing first".to_string());
            };
            sync_active_open_dff_model(dff);
            let active = dff.active_open_model;
            let active_vertices = dff_selected_vertex_set(dff);
            let mut center = Vec3::ZERO;
            let mut center_count = 0.0f32;
            for index in &active_vertices {
                if let Some(vertex) = dff.raw.vertices.get(*index) {
                    center += to_mq(*vertex);
                    center_count += 1.0;
                }
            }
            if center_count <= 0.0 {
                return Err("Selected DFF vertex no longer exists".to_string());
            }
            let delta = to_mq(position) - center / center_count;
            let select_mode = dff.select_mode;
            let mut moved = 0usize;
            for model in &mut dff.open_models {
                let mut selected = model.selected_vertices.clone();
                selected.extend(model.selected_vertex);
                if selected.is_empty() && select_mode == EditingSelectMode::Face {
                    let mut faces = model.selected_faces.clone();
                    faces.extend(model.selected_face);
                    for face in faces {
                        if let Some(triangle) = model.raw.triangles.get(face) {
                            selected.extend([
                                triangle.a as usize,
                                triangle.b as usize,
                                triangle.c as usize,
                            ]);
                        }
                    }
                }
                if selected.is_empty() && select_mode == EditingSelectMode::Edge {
                    for (a, b) in &model.selected_edges {
                        selected.extend([*a, *b]);
                    }
                }
                let mut model_moved = false;
                for index in selected {
                    if let Some(vertex) = model.raw.vertices.get_mut(index) {
                        *vertex = from_mq(to_mq(*vertex) + delta);
                        moved += 1;
                        model_moved = true;
                    }
                }
                if model_moved {
                    recalc_raw_normals(&mut model.raw);
                    model.preview_mesh = None;
                    model.dirty = true;
                }
            }
            if let Some(active_model) = dff.open_models.get(active) {
                dff.raw = active_model.raw.clone();
                dff.dirty = active_model.dirty;
            }
            moved
        };
        refresh_editing_dff_preview(app);
        app.status_message = format!("Moved {moved} DFF vertices across selected models");
        return Ok(());
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return Err("Open a DFF in Editing first".to_string());
    };
    let selected = dff_selected_vertex_set(dff);
    if selected.is_empty() {
        return Err("Pick a DFF vertex or edge first".to_string());
    }
    let mut start = Vec3::ZERO;
    let mut count = 0.0f32;
    for idx in &selected {
        if let Some(vertex) = dff.raw.vertices.get(*idx) {
            start += to_mq(*vertex);
            count += 1.0;
        }
    }
    if count <= 0.0 {
        return Err("Selected DFF vertex no longer exists".to_string());
    }
    let start = from_mq(start / count);
    let delta = V3 {
        x: position.x - start.x,
        y: position.y - start.y,
        z: position.z - start.z,
    };
    for idx in selected {
        if let Some(vertex) = dff.raw.vertices.get_mut(idx) {
            vertex.x += delta.x;
            vertex.y += delta.y;
            vertex.z += delta.z;
        }
    }
    recalc_raw_normals(&mut dff.raw);
    dff.dirty = true;
    let count = dff_selected_vertex_set(dff).len().max(1);
    app.status_message = format!("Moved {count} DFF vertex(es)");
    refresh_editing_dff_preview(app);
    Ok(())
}

pub(crate) fn open_dff_merge_choice_dialog(app: &mut AppState) -> bool {
    let selected_count = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff_selected_vertex_set(dff).len(),
        Some(EditingAsset::Col(col)) => col_selected_vertex_set(col).len(),
        _ => return false,
    };
    if selected_count < 2 {
        app.status_message = "Select at least two vertices to merge".to_string();
        return true;
    }
    app.dff_merge_choice_dialog = Some(DffMergeChoiceDialog { selected_count });
    true
}

pub(crate) fn editing_merge_selected_vertices(app: &mut AppState, target: DffMergeTarget) -> bool {
    match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            if dff.raw.components.len() > 1 {
                app.status_message = "Vertex merging is disabled for multi-geometry DFFs; separate the target geometry first".to_string();
                return false;
            }
            let selected = dff_selected_vertex_set(dff);
            if selected.len() < 2 {
                app.status_message = "Select at least two DFF vertices to merge".to_string();
                return true;
            }
            let active = dff.selected_vertex;
            let Some((merge_position, uv_groups)) =
                merge_selected_raw_vertices_preserving_uvs(&mut dff.raw, &selected, active, target)
            else {
                app.status_message = "Selected DFF vertex no longer exists".to_string();
                return true;
            };
            compact_raw_vertices(&mut dff.raw);
            recalc_raw_normals(&mut dff.raw);
            let merged_indices = dff
                .raw
                .vertices
                .iter()
                .enumerate()
                .filter_map(|(idx, vertex)| {
                    let distance2 = to_mq(*vertex).distance_squared(to_mq(merge_position));
                    (distance2 <= 0.000001).then_some(idx)
                })
                .collect::<Vec<_>>();
            dff.selected_face = None;
            dff.selected_vertex = merged_indices.first().copied();
            dff.selected_vertices.clear();
            for vertex in merged_indices {
                dff.selected_vertices.insert(vertex);
            }
            dff.dirty = true;
            app.status_message = if uv_groups > 1 {
                format!(
                    "Merged {} DFF vertices into {uv_groups} UV seam groups",
                    selected.len()
                )
            } else {
                format!("Merged {} DFF vertices", selected.len())
            };
            refresh_editing_dff_preview(app);
            true
        }
        Some(EditingAsset::Col(col)) => {
            if col_regular_topology_has_editable_primitives(col) {
                app.status_message =
                    "Merge is disabled on the collision layer while editable capsules or rotated boxes are present"
                        .to_string();
                return false;
            }
            let selected = col_selected_vertex_set(col);
            if selected.len() < 2 {
                app.status_message = "Select at least two COL vertices to merge".to_string();
                return true;
            }
            let selected_vec = selected.iter().copied().collect::<Vec<_>>();
            let active = col
                .selected_vertices
                .iter()
                .next_back()
                .copied()
                .or_else(|| selected_vec.last().copied());
            let Some(merge_position) =
                merge_target_position(&col.mesh.vertices, &selected_vec, active, target)
            else {
                app.status_message = "Selected COL vertex no longer exists".to_string();
                return true;
            };
            let target = *selected.iter().next().unwrap();
            if let Some(vertex) = col.mesh.vertices.get_mut(target) {
                *vertex = merge_position;
            }
            col.mesh.faces.retain_mut(|face| {
                for slot in [&mut face.a, &mut face.b, &mut face.c] {
                    if selected.contains(&(*slot as usize)) {
                        *slot = target as u16;
                    }
                }
                face.a != face.b && face.b != face.c && face.c != face.a
            });
            compact_col_mesh_vertices(&mut col.mesh);
            let merged_idx = col
                .mesh
                .vertices
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let da = to_mq(**a).distance_squared(to_mq(merge_position));
                    let db = to_mq(**b).distance_squared(to_mq(merge_position));
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(idx, _)| idx);
            col.selected_face = col
                .selected_face
                .min(col.mesh.faces.len().saturating_sub(1));
            col.selected_vertex = 0;
            col.selected_vertices.clear();
            if let Some(vertex) = merged_idx {
                col.selected_vertices.insert(vertex);
            }
            refresh_editing_col_bounds(col);
            col.dirty = true;
            app.status_message = format!("Merged {} COL vertices", selected.len());
            true
        }
        _ => false,
    }
}

pub(crate) fn editing_merge_vertices_by_distance(app: &mut AppState, distance: f32) -> bool {
    let mut refresh_dff = false;
    let mut status = None;
    let changed = match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            if dff.raw.components.len() > 1 {
                status = Some("Merge by distance is disabled for multi-geometry DFFs; separate the target geometry first".to_string());
                false
            } else {
                let before_vertices = dff.raw.vertices.len();
                let before_faces = dff.raw.triangles.len();
                let merged = merge_raw_vertices_by_distance(&mut dff.raw, distance);
                if merged == 0 {
                    status = Some(format!(
                        "No DFF vertices within merge distance {:.6}",
                        distance
                    ));
                    false
                } else {
                    compact_raw_vertices(&mut dff.raw);
                    let after_vertices = dff.raw.vertices.len();
                    let after_faces = dff.raw.triangles.len();
                    dff.selected_face = None;
                    dff.selected_vertex = None;
                    dff.selected_vertices.clear();
                    dff.dirty = true;
                    refresh_dff = true;
                    status = Some(format!(
                        "Merged {merged} DFF vertex(es) by distance {:.6}; vertices {} -> {}, faces {} -> {}",
                        distance, before_vertices, after_vertices, before_faces, after_faces
                    ));
                    true
                }
            }
        }
        Some(EditingAsset::Col(col)) => {
            if col_regular_topology_has_editable_primitives(col) {
                status = Some(
                    "Merge by Distance is disabled while editable capsules or rotated boxes are present"
                        .to_string(),
                );
                false
            } else {
                let before_vertices = col.mesh.vertices.len();
                let before_faces = col.mesh.faces.len();
                let merged = merge_col_vertices_by_distance(&mut col.mesh, distance);
                if merged == 0 {
                    status = Some(format!(
                        "No COL vertices within merge distance {:.6}",
                        distance
                    ));
                    false
                } else {
                    compact_col_mesh_vertices(&mut col.mesh);
                    col.selected_face = col
                        .selected_face
                        .min(col.mesh.faces.len().saturating_sub(1));
                    col.selected_faces.clear();
                    col.selected_vertices.clear();
                    col.selected_vertex = 0;
                    refresh_editing_col_bounds(col);
                    col.dirty = true;
                    status = Some(format!(
                        "Merged {merged} COL vertex(es) by distance {:.6}; vertices {} -> {}, faces {} -> {}",
                        distance,
                        before_vertices,
                        col.mesh.vertices.len(),
                        before_faces,
                        col.mesh.faces.len()
                    ));
                    true
                }
            }
        }
        _ => false,
    };
    if refresh_dff {
        refresh_editing_dff_preview(app);
    }
    if let Some(status) = status {
        app.status_message = status;
    }
    changed
}

pub(crate) fn editing_dff_picker_texture_names(app: &AppState) -> Vec<String> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return Vec::new();
    };
    let Some(txd_name) = dff.txd_context.as_ref() else {
        return Vec::new();
    };
    let query = lower(dff.texture_picker_search.trim());
    dff.texture_picker_entries
        .iter()
        .filter(|entry| {
            (query.is_empty() || lower(&entry.name).contains(&query))
                && texture_matches_category(
                    &app.material_classes,
                    txd_name,
                    &entry.name,
                    &dff.texture_picker_category,
                )
        })
        .map(|entry| entry.name.clone())
        .collect()
}

pub(super) fn populate_dff_texture_picker(app: &mut AppState, edits_material: bool) -> bool {
    let Some(txd_name) = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff) => dff.txd_context.clone(),
        _ => None,
    }) else {
        return false;
    };
    let entries = txd_texture_entries(app, &txd_name);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    dff.texture_picker_edits_material = edits_material;
    dff.texture_picker_open = true;
    dff.texture_picker_scroll = 0.0;
    dff.texture_picker_search.clear();
    dff.texture_picker_category.clear();
    dff.texture_picker_entries = entries;
    drain_text_input();
    true
}

pub(crate) fn default_dff_material() -> RawMaterial {
    RawMaterial {
        color: neutral_vertex_color(),
        alpha: 1.0,
        ambient: 1.0,
        specular: 0.0,
        diffuse: 1.0,
    }
}

pub(super) const DFF_MATERIAL_COLOR_PRESETS: [V3; 9] = [
    V3 {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    },
    V3 {
        x: 0.5,
        y: 0.5,
        z: 0.5,
    },
    V3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    },
    V3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    },
    V3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    },
    V3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    },
    V3 {
        x: 1.0,
        y: 1.0,
        z: 0.0,
    },
    V3 {
        x: 0.0,
        y: 1.0,
        z: 1.0,
    },
    V3 {
        x: 1.0,
        y: 0.0,
        z: 1.0,
    },
];
pub(super) const DFF_MATERIAL_ALPHA_PRESETS: [f32; 5] = [1.0, 0.75, 0.5, 0.25, 0.0];

#[derive(Clone, Copy)]
pub(super) struct VehicleMaterialPreset {
    pub(super) label: &'static str,
    pub(super) rgb: [u8; 3],
}

pub(super) const VEHICLE_MATERIAL_PRESETS: &[VehicleMaterialPreset] = &[
    VehicleMaterialPreset {
        label: "Primary Paint",
        rgb: [60, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Secondary Paint",
        rgb: [255, 0, 175],
    },
    VehicleMaterialPreset {
        label: "Tertiary Paint",
        rgb: [0, 255, 255],
    },
    VehicleMaterialPreset {
        label: "Quaternary Paint",
        rgb: [255, 0, 255],
    },
    VehicleMaterialPreset {
        label: "Headlight Front Left",
        rgb: [255, 175, 0],
    },
    VehicleMaterialPreset {
        label: "Headlight Front Right",
        rgb: [0, 255, 200],
    },
    VehicleMaterialPreset {
        label: "Taillight Rear Left",
        rgb: [185, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Taillight Rear Right",
        rgb: [255, 60, 0],
    },
    VehicleMaterialPreset {
        label: "Brake Left",
        rgb: [184, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Brake Right",
        rgb: [255, 59, 0],
    },
    VehicleMaterialPreset {
        label: "Brake Left (NA)",
        rgb: [255, 200, 5],
    },
    VehicleMaterialPreset {
        label: "Brake Right (NA)",
        rgb: [255, 200, 6],
    },
    VehicleMaterialPreset {
        label: "Reverse Left",
        rgb: [255, 173, 0],
    },
    VehicleMaterialPreset {
        label: "Reverse Right",
        rgb: [0, 255, 198],
    },
    VehicleMaterialPreset {
        label: "Foglight Left",
        rgb: [255, 174, 0],
    },
    VehicleMaterialPreset {
        label: "Foglight Right",
        rgb: [0, 255, 199],
    },
    VehicleMaterialPreset {
        label: "Side Light Left",
        rgb: [255, 200, 1],
    },
    VehicleMaterialPreset {
        label: "Side Light Right",
        rgb: [255, 200, 2],
    },
    VehicleMaterialPreset {
        label: "Stop/Tail/Turn Left",
        rgb: [255, 200, 3],
    },
    VehicleMaterialPreset {
        label: "Stop/Tail/Turn Right",
        rgb: [255, 200, 4],
    },
    VehicleMaterialPreset {
        label: "Indicator Front Left",
        rgb: [183, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Indicator Front Right",
        rgb: [255, 58, 0],
    },
    VehicleMaterialPreset {
        label: "Indicator Middle Left",
        rgb: [182, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Indicator Middle Right",
        rgb: [255, 57, 0],
    },
    VehicleMaterialPreset {
        label: "Indicator Rear Left",
        rgb: [181, 255, 0],
    },
    VehicleMaterialPreset {
        label: "Indicator Rear Right",
        rgb: [255, 56, 0],
    },
    VehicleMaterialPreset {
        label: "Spotlight",
        rgb: [255, 200, 7],
    },
    VehicleMaterialPreset {
        label: "Always On Light",
        rgb: [0, 18, 255],
    },
    VehicleMaterialPreset {
        label: "Day Only Light",
        rgb: [0, 17, 255],
    },
    VehicleMaterialPreset {
        label: "Night Only Light",
        rgb: [0, 16, 255],
    },
    VehicleMaterialPreset {
        label: "Strobe 1",
        rgb: [255, 199, 1],
    },
    VehicleMaterialPreset {
        label: "Strobe 2",
        rgb: [255, 199, 2],
    },
    VehicleMaterialPreset {
        label: "Strobe 3",
        rgb: [255, 199, 3],
    },
    VehicleMaterialPreset {
        label: "Strobe 4",
        rgb: [255, 199, 4],
    },
    VehicleMaterialPreset {
        label: "Strobe 5",
        rgb: [255, 199, 5],
    },
    VehicleMaterialPreset {
        label: "Strobe 6",
        rgb: [255, 199, 6],
    },
    VehicleMaterialPreset {
        label: "Strobe 7",
        rgb: [255, 199, 7],
    },
    VehicleMaterialPreset {
        label: "Strobe 8",
        rgb: [255, 199, 8],
    },
];

#[derive(Clone, Copy)]
pub(super) struct VehicleDummyPreset {
    pub(super) label: &'static str,
    pub(super) name: &'static str,
}

pub(super) const VEHICLE_DUMMY_PRESETS: &[VehicleDummyPreset] = &[
    VehicleDummyPreset {
        label: "Chassis",
        name: "chassis_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Front Left",
        name: "wheel_lf_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Front Right",
        name: "wheel_rf_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Rear Left",
        name: "wheel_lb_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Rear Right",
        name: "wheel_rb_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Middle Left",
        name: "wheel_lm_dummy",
    },
    VehicleDummyPreset {
        label: "Wheel Middle Right",
        name: "wheel_rm_dummy",
    },
    VehicleDummyPreset {
        label: "Door Front Left",
        name: "door_lf_dummy",
    },
    VehicleDummyPreset {
        label: "Door Front Right",
        name: "door_rf_dummy",
    },
    VehicleDummyPreset {
        label: "Door Rear Left",
        name: "door_lr_dummy",
    },
    VehicleDummyPreset {
        label: "Door Rear Right",
        name: "door_rr_dummy",
    },
    VehicleDummyPreset {
        label: "Front Bumper",
        name: "bump_front_dummy",
    },
    VehicleDummyPreset {
        label: "Rear Bumper",
        name: "bump_rear_dummy",
    },
    VehicleDummyPreset {
        label: "Bonnet / Hood",
        name: "bonnet_dummy",
    },
    VehicleDummyPreset {
        label: "Boot / Trunk",
        name: "boot_dummy",
    },
    VehicleDummyPreset {
        label: "Windscreen",
        name: "windscreen_dummy",
    },
    VehicleDummyPreset {
        label: "Engine Marker",
        name: "engine",
    },
    VehicleDummyPreset {
        label: "Exhaust",
        name: "exhaust",
    },
    VehicleDummyPreset {
        label: "Headlights",
        name: "headlights",
    },
    VehicleDummyPreset {
        label: "Headlights 2",
        name: "headlights2",
    },
    VehicleDummyPreset {
        label: "Taillights",
        name: "taillights",
    },
    VehicleDummyPreset {
        label: "Taillights 2",
        name: "taillights2",
    },
    VehicleDummyPreset {
        label: "Front Seat",
        name: "ped_frontseat",
    },
    VehicleDummyPreset {
        label: "Rear Seat",
        name: "ped_backseat",
    },
    VehicleDummyPreset {
        label: "Driver Arm",
        name: "ped_arm",
    },
    VehicleDummyPreset {
        label: "Petrol Cap",
        name: "petrolcap",
    },
    VehicleDummyPreset {
        label: "Nitro Upgrade",
        name: "ug_nitro",
    },
    VehicleDummyPreset {
        label: "Spoiler Upgrade",
        name: "ug_spoiler",
    },
    VehicleDummyPreset {
        label: "Roof Upgrade",
        name: "ug_roof",
    },
    VehicleDummyPreset {
        label: "Light Upgrade",
        name: "ug_lights",
    },
    VehicleDummyPreset {
        label: "Bike Front Fork",
        name: "forks_front",
    },
    VehicleDummyPreset {
        label: "Bike Rear Fork",
        name: "forks_rear",
    },
    VehicleDummyPreset {
        label: "Bike Handlebars",
        name: "handlebars",
    },
    VehicleDummyPreset {
        label: "Bike Front Wheel",
        name: "wheel_front",
    },
    VehicleDummyPreset {
        label: "Bike Rear Wheel",
        name: "wheel_rear",
    },
    VehicleDummyPreset {
        label: "Trailer Attach",
        name: "trailer_attach",
    },
];

pub(crate) fn dff_material_slot_count(raw: &RawMesh) -> usize {
    let referenced = raw
        .triangles
        .iter()
        .map(|triangle| triangle.material as usize + 1)
        .max()
        .unwrap_or(0);
    raw.material_textures
        .len()
        .max(raw.materials.len())
        .max(raw.material_animations.len())
        .max(referenced)
        .max(1)
}

pub(crate) fn ensure_dff_material_slots(raw: &mut RawMesh, count: usize) {
    // This helper is used before topology operations that target the selected
    // material. `count` is therefore a minimum, not a requested new length:
    // shrinking here would discard every material after the selection.
    let count = count
        .max(raw.material_textures.len())
        .max(raw.materials.len())
        .max(raw.material_animations.len());
    raw.material_textures.resize(count, String::new());
    raw.materials.resize(count, default_dff_material());
    raw.material_animations
        .resize(count, DffMaterialAnim::default());
}
