use super::*;

pub(crate) fn scroll_editing_col_primitives(col: &mut EditingColState, wheel_y: f32) -> bool {
    let total = col_primitive_selections(col).len();
    let visible = total.min(COL_PRIM_VISIBLE_MAX);
    let max_scroll = total.saturating_sub(visible) as f32;
    let next = (col.primitive_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
    let changed = (next - col.primitive_scroll).abs() > f32::EPSILON;
    col.primitive_scroll = next;
    changed
}

pub(super) fn editing_key(name: &str) -> String {
    lower(name)
}

pub(crate) fn frame_editing_camera(app: &mut AppState, bounds: Bounds) {
    let center = (bounds.min + bounds.max) * 0.5;
    // Detail assets are commonly only a few world units across. Treating every
    // asset as at least eight units wide leaves vehicles and props tiny in the
    // viewport, so only retain a small floor for degenerate bounds.
    let radius = ((bounds.max - bounds.min).length() * 0.5).max(0.25);
    app.camera.pos = center + vec3(-radius * 0.90, -radius * 1.35, radius * 0.75);
    let dir = (center - app.camera.pos).normalize_or_zero();
    if dir.length_squared() > 0.0001 {
        app.camera.yaw = dir.x.atan2(dir.y);
        app.camera.pitch = dir.z.atan2(Vec2::new(dir.x, dir.y).length());
    }
    // Framing an asset establishes a useful optional orbit target, but the
    // default right-drag interaction in the editor is still free-look.
    app.camera_mode = CameraMode::Freeroam;
    app.camera_focus = Some(center);
    app.camera.looking = false;
    set_cursor_grab(false);
    show_mouse(true);
}

pub(super) fn editing_entry_type(name: &str) -> &'static str {
    let key = lower(name);
    if key.ends_with(".txd") {
        "TXD"
    } else if key.ends_with(".dff") {
        "DFF"
    } else if key.ends_with(".col") {
        "COL"
    } else {
        "FILE"
    }
}

pub(crate) fn editing_dirty(app: &AppState) -> bool {
    !app.editing.modified_entries.is_empty()
        || !app.editing.deleted_entries.is_empty()
        || matches!(app.editing.asset.as_ref(), Some(EditingAsset::Dff(dff)) if editing_dff_dirty(dff))
        || matches!(app.editing.asset.as_ref(), Some(EditingAsset::Col(col)) if col.dirty)
}

pub(super) fn editing_dff_dirty(dff: &EditingDffState) -> bool {
    dff.dirty || dff.open_models.iter().any(|model| model.dirty)
}

pub(super) fn editing_filtered_indices(app: &AppState) -> Vec<usize> {
    let query = lower(app.editing.search.trim());
    app.editing
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            !app.editing
                .deleted_entries
                .contains(&editing_key(&row.entry.name))
                && (query.is_empty() || lower(&row.entry.name).contains(&query))
        })
        .map(|(idx, _)| idx)
        .collect()
}

pub(super) const TEXTURE_CATEGORY_PRESETS: [&str; 10] = [
    "Nature",
    "Ground",
    "Road",
    "Architecture",
    "Vegetation",
    "Water",
    "Vehicle",
    "Effects",
    "UI",
    "Other",
];

pub(super) fn texture_matches_category(
    classes: &TextureMaterialClasses,
    txd_name: &str,
    texture_name: &str,
    filter: &str,
) -> bool {
    if filter.is_empty() {
        return true;
    }
    let category = classes.texture_category(txd_name, texture_name);
    if filter == "__uncategorized" {
        category.is_none()
    } else {
        category.is_some_and(|category| category.eq_ignore_ascii_case(filter))
    }
}

pub(super) fn texture_category_filter_label(filter: &str) -> &str {
    match filter {
        "" => "All categories",
        "__uncategorized" => "Uncategorized",
        value => value,
    }
}

pub(super) fn next_texture_category_filter(
    current: &str,
    classes: &TextureMaterialClasses,
) -> String {
    let mut choices = vec![String::new(), "__uncategorized".to_string()];
    for preset in TEXTURE_CATEGORY_PRESETS {
        if !choices
            .iter()
            .any(|value| value.eq_ignore_ascii_case(preset))
        {
            choices.push(preset.to_string());
        }
    }
    for category in classes.texture_category_names() {
        if !choices
            .iter()
            .any(|value| value.eq_ignore_ascii_case(&category))
        {
            choices.push(category);
        }
    }
    let current_index = choices
        .iter()
        .position(|value| value.eq_ignore_ascii_case(current))
        .unwrap_or(0);
    choices[(current_index + 1) % choices.len()].clone()
}

pub(super) fn editing_txd_filtered_indices(
    txd: &EditingTxdState,
    classes: &TextureMaterialClasses,
) -> Vec<usize> {
    let query = lower(txd.search.trim());
    txd.textures
        .iter()
        .enumerate()
        .filter(|(_, texture)| {
            (query.is_empty() || lower(&texture.name).contains(&query))
                && texture_matches_category(classes, &txd.name, &texture.name, &txd.category_filter)
        })
        .map(|(index, _)| index)
        .collect()
}

pub(super) fn editing_txd_scroll_value(
    current: f32,
    filtered_len: usize,
    list_height: f32,
    wheel_y: f32,
) -> f32 {
    let visible = (list_height / 32.0).floor().max(1.0) as usize;
    let max_scroll = filtered_len.saturating_sub(visible) as f32;
    (current - wheel_y * 3.0).clamp(0.0, max_scroll)
}

pub(crate) fn scroll_editing_txd_list(app: &mut AppState, mouse: Vec2, wheel_y: f32) -> bool {
    if wheel_y.abs() <= f32::EPSILON || !editing_txd_list_rect().contains(mouse) {
        return false;
    }
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() else {
        return false;
    };
    let filtered_len = editing_txd_filtered_indices(txd, &app.material_classes).len();
    txd.scroll =
        editing_txd_scroll_value(txd.scroll, filtered_len, editing_txd_list_rect().h, wheel_y);
    true
}

pub(super) fn editing_selected_index(app: &AppState) -> Option<usize> {
    let indices = editing_filtered_indices(app);
    indices
        .get(
            app.editing
                .selected_row
                .min(indices.len().saturating_sub(1)),
        )
        .copied()
}

pub(super) fn editing_selected_row(app: &AppState) -> Option<&EditingImgRow> {
    editing_selected_index(app).and_then(|idx| app.editing.rows.get(idx))
}

pub(super) fn checked_editing_entry_bytes(
    row: &EditingImgRow,
    bytes: Vec<u8>,
) -> Result<Vec<u8>, String> {
    let declared = row.entry.size as usize;
    if bytes.len() != declared {
        return Err(format!(
            "Could not read IMG entry {} completely: expected {declared} bytes, got {}",
            row.entry.name,
            bytes.len()
        ));
    }
    bytes
        .get(..row.logical_size.min(bytes.len()))
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("IMG entry {} has invalid bounds", row.entry.name))
}

pub(super) fn editing_entry_bytes(app: &AppState, row: &EditingImgRow) -> Result<Vec<u8>, String> {
    let key = editing_key(&row.entry.name);
    if let Some(bytes) = app.editing.modified_entries.get(&key) {
        return Ok(bytes.clone());
    }
    current_editing_entry_bytes(row)
}

pub(super) fn current_editing_entry_bytes(row: &EditingImgRow) -> Result<Vec<u8>, String> {
    // IMG rewrites can relocate every payload while the Editing tab still has
    // rows containing the old offsets. Resolve the entry again immediately
    // before reading it so a cached row never reads unrelated sector data.
    let current = parse_img(&row.entry.img_path)
        .into_iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(&row.entry.name))
        .ok_or_else(|| {
            format!(
                "IMG archive {} no longer contains {}",
                row.entry.img_path.display(),
                row.entry.name
            )
        })?;
    let bytes = read_img_entry(&current);
    let current_row = EditingImgRow {
        logical_size: replacement_entry_len(&current.name, &bytes),
        entry: current,
    };
    checked_editing_entry_bytes(&current_row, bytes)
}

pub(super) fn txd_entries_from_bytes(name: &str, bytes: &[u8]) -> Vec<TextureArchiveEntry> {
    let mut index = TxdTextureIndex::new();
    let txd_name = asset_key(name, ".txd");
    index_one_txd(
        bytes,
        0,
        bytes.len(),
        Path::new("<editing>"),
        &txd_name,
        &mut index,
    );
    let mut entries = Vec::new();
    for (texture_name, textures) in &index {
        for texture in textures {
            if !texture.txd_name.eq_ignore_ascii_case(&txd_name) {
                continue;
            }
            entries.push(TextureArchiveEntry {
                name: texture_name.clone(),
                width: texture.width,
                height: texture.height,
                format: texture.format,
                fingerprint: Some(texture.content_fingerprint),
                thumbnail: txd_texture_thumbnail_from_bytes(texture, bytes),
            });
        }
    }
    entries.sort_by(|a, b| lower(&a.name).cmp(&lower(&b.name)));
    entries
}

pub(super) fn txd_texture_thumbnail_from_bytes(
    texture: &TxdTexture,
    bytes: &[u8],
) -> Option<Texture2D> {
    let (width, height, rgba) = decode_txd_texture_from_bytes(texture, bytes)?;
    let thumb = Texture2D::from_rgba8(width as u16, height as u16, &rgba);
    thumb.set_filter(FilterMode::Nearest);
    Some(thumb)
}

pub(super) fn txd_assignment_key(value: &str) -> String {
    let trimmed = value.trim();
    let lowered = lower(trimmed);
    if let Some(stem) = lowered
        .strip_suffix(".txd")
        .or_else(|| lowered.strip_suffix(".dff"))
    {
        asset_key(stem, ".txd")
    } else {
        asset_key(trimmed, ".txd")
    }
}

pub(super) fn resolve_editing_dff_txd_context(
    app: &AppState,
    dff_name: &str,
) -> (Option<String>, String) {
    let dff_key = asset_key(dff_name, ".dff");
    for def in app.definitions.values() {
        let def_dff = def
            .attrs
            .get("dff")
            .or_else(|| def.attrs.get("model"))
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&def.id);
        if asset_key(def_dff, ".dff") != dff_key && asset_key(&def.id, ".dff") != dff_key {
            continue;
        }
        if let Some(txd) = definition_txd_name_from_attrs(def) {
            let txd_key = txd_assignment_key(txd);
            return (Some(txd_key.clone()), format!("Definition TXD: {txd_key}"));
        }
    }

    let same_name = asset_key(dff_name, ".txd");
    if app
        .editing
        .rows
        .iter()
        .any(|row| asset_key(&row.entry.name, ".txd") == same_name)
    {
        return (
            Some(same_name.clone()),
            format!("Same-name TXD: {same_name}"),
        );
    }

    (None, "Texture pool fallback".to_string())
}

pub(super) fn resolve_editing_col_dff_overlay_name(
    app: &AppState,
    col_name: &str,
) -> Option<String> {
    let col_key = asset_key(col_name, ".col");
    for def in app.definitions.values() {
        let def_col = def
            .attrs
            .get("col")
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&def.id);
        if asset_key(def_col, ".col") != col_key {
            continue;
        }
        let def_dff = def
            .attrs
            .get("dff")
            .or_else(|| def.attrs.get("model"))
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&def.id);
        return Some(asset_key(def_dff, ".dff"));
    }
    let dff_key = asset_key(col_name, ".dff");
    find_dff_entry_for_app(app, &dff_key).map(|entry| asset_key(&entry.name, ".dff"))
}

pub(super) fn editing_dff_material_thumbnails(
    app: &AppState,
    raw: &RawMesh,
    txd_context: Option<&str>,
) -> Vec<Option<Texture2D>> {
    let txd_key = txd_context.map(|txd| asset_key(txd, ".txd"));
    raw.material_textures
        .iter()
        .map(|texture| {
            let entries = app.txd_textures.get(&lower(texture.trim()))?;
            let chosen = if let Some(txd_key) = txd_key.as_ref() {
                entries
                    .iter()
                    .find(|entry| entry.txd_name.eq_ignore_ascii_case(txd_key))
            } else {
                entries.first()
            }?;
            txd_texture_thumbnail(chosen)
        })
        .collect()
}

pub(super) fn build_editing_dff_preview(
    app: &mut AppState,
    raw: &RawMesh,
    txd_context: Option<&str>,
    vehicle_preview: Option<VehicleMaterialPreview>,
) -> Option<RenderMesh> {
    let ambient_lift = scene_ambient_lift_from_timecyc(&app.timecyc);
    compile_render_mesh(
        raw.clone(),
        txd_context,
        None,
        vehicle_preview,
        &app.texture_files,
        &app.txd_textures,
        &mut app.textures,
        &mut app.textured_parts,
        app.options.textures,
        ambient_lift,
    )
}

pub(super) fn dff_looks_like_vehicle(raw: &RawMesh) -> bool {
    raw.materials
        .iter()
        .copied()
        .any(|material| vehicle_material_role(material).is_some())
        || raw.frames.iter().any(|frame| {
            let name = lower(frame.name.trim());
            name == "chassis_dummy"
                || name == "engine"
                || name.starts_with("wheel_")
                || name.starts_with("door_")
                || name.starts_with("bump_")
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VehicleValidationSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VehicleValidationIssue {
    pub(super) severity: VehicleValidationSeverity,
    pub(super) message: String,
}

pub(super) fn vehicle_frame_index(raw: &RawMesh, name: &str) -> Option<usize> {
    raw.frames
        .iter()
        .position(|frame| frame.name.eq_ignore_ascii_case(name))
}

pub(super) fn vehicle_frame_is_descendant_of(raw: &RawMesh, frame: usize, ancestor: usize) -> bool {
    let mut current = Some(frame);
    let mut visited = BTreeSet::new();
    while let Some(index) = current {
        if index == ancestor {
            return true;
        }
        if !visited.insert(index) {
            return false;
        }
        current = raw
            .frames
            .get(index)
            .and_then(|frame| (frame.parent >= 0).then_some(frame.parent as usize));
    }
    false
}

pub(super) fn vehicle_material_rgb(material: RawMaterial) -> [u8; 3] {
    [material.color.x, material.color.y, material.color.z]
        .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub(super) fn vehicle_validation_issues(raw: &RawMesh) -> Vec<VehicleValidationIssue> {
    let mut issues = Vec::new();
    let mut push = |severity, message: String| {
        issues.push(VehicleValidationIssue { severity, message });
    };
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        push(
            VehicleValidationSeverity::Error,
            "Vehicle has no renderable geometry".to_string(),
        );
    }
    let chassis_dummy = vehicle_frame_index(raw, "chassis_dummy");
    if chassis_dummy.is_none() {
        push(
            VehicleValidationSeverity::Error,
            "Missing chassis_dummy".to_string(),
        );
    }
    let chassis = raw.components.iter().find(|component| {
        let name = lower(component.name.trim());
        name == "chassis" || (name.starts_with("chassis") && !name.contains("_vlo"))
    });
    if chassis.is_none() {
        push(
            VehicleValidationSeverity::Error,
            "Missing high-detail chassis component".to_string(),
        );
    } else if let (Some(dummy), Some(frame)) = (
        chassis_dummy,
        chassis.and_then(|component| component.frame_index),
    ) && !vehicle_frame_is_descendant_of(raw, frame, dummy)
    {
        push(
            VehicleValidationSeverity::Warning,
            "Chassis geometry is not parented below chassis_dummy".to_string(),
        );
    }
    let car_wheels = [
        "wheel_lf_dummy",
        "wheel_rf_dummy",
        "wheel_lb_dummy",
        "wheel_rb_dummy",
    ];
    let bike_wheels = ["wheel_front", "wheel_rear"];
    if car_wheels
        .iter()
        .any(|name| vehicle_frame_index(raw, name).is_some())
    {
        for name in car_wheels {
            if vehicle_frame_index(raw, name).is_none() {
                push(VehicleValidationSeverity::Error, format!("Missing {name}"));
            }
        }
    } else if bike_wheels
        .iter()
        .any(|name| vehicle_frame_index(raw, name).is_some())
    {
        for name in bike_wheels {
            if vehicle_frame_index(raw, name).is_none() {
                push(VehicleValidationSeverity::Error, format!("Missing {name}"));
            }
        }
    } else {
        push(
            VehicleValidationSeverity::Warning,
            "No recognized car or bike wheel dummy layout".to_string(),
        );
    }
    for (index, frame) in raw.frames.iter().enumerate() {
        let name = lower(frame.name.trim());
        let expects_geometry = name.starts_with("wheel_")
            || name.starts_with("door_")
            || name.starts_with("bump_")
            || matches!(
                name.as_str(),
                "bonnet_dummy" | "boot_dummy" | "windscreen_dummy"
            );
        if expects_geometry
            && name.ends_with("_dummy")
            && !raw.components.iter().any(|component| {
                component.frame_index.is_some_and(|component_frame| {
                    vehicle_frame_is_descendant_of(raw, component_frame, index)
                })
            })
        {
            push(
                VehicleValidationSeverity::Warning,
                format!("{} has no child geometry", frame.name),
            );
        }
    }
    if !raw.components.iter().any(|component| {
        let name = lower(component.name.trim());
        name == "chassis_vlo" || name.ends_with("_vlo")
    }) {
        push(
            VehicleValidationSeverity::Warning,
            "Missing chassis_vlo vehicle low-detail model".to_string(),
        );
    }
    for (index, frame) in raw.frames.iter().enumerate() {
        if frame.parent >= raw.frames.len() as i32 {
            push(
                VehicleValidationSeverity::Error,
                format!("Frame {} has an invalid parent", frame.name),
            );
        } else if frame.parent >= 0
            && vehicle_frame_is_descendant_of(raw, frame.parent as usize, index)
        {
            push(
                VehicleValidationSeverity::Error,
                format!("Frame hierarchy cycle includes {}", frame.name),
            );
        }
    }
    if raw
        .components
        .iter()
        .any(|component| component.frame_index.is_none())
    {
        push(
            VehicleValidationSeverity::Warning,
            "One or more geometry components have no frame".to_string(),
        );
    }
    let markers = raw
        .materials
        .iter()
        .copied()
        .map(vehicle_material_rgb)
        .collect::<BTreeSet<_>>();
    if !markers.contains(&[60, 255, 0]) {
        push(
            VehicleValidationSeverity::Warning,
            "No primary vehicle paint material marker".to_string(),
        );
    }
    for (left, right, label) in [
        ([255, 175, 0], [0, 255, 200], "headlight"),
        ([185, 255, 0], [255, 60, 0], "taillight"),
    ] {
        if markers.contains(&left) != markers.contains(&right) {
            push(
                VehicleValidationSeverity::Warning,
                format!("{label} marker has only one side assigned"),
            );
        }
    }
    issues
}

pub(super) fn apply_editing_vehicle_body_color(app: &mut AppState, slot: usize) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    let (role, color) = if slot == 0 {
        (VehicleMaterialRole::BodyA, dff.vehicle_preview.body_a)
    } else {
        (VehicleMaterialRole::BodyB, dff.vehicle_preview.body_b)
    };
    let apply = |mesh: &mut RenderMesh| {
        for part in &mut mesh.parts {
            if part.vehicle_material_role != Some(role) {
                continue;
            }
            for vertex in &mut part.cpu_vertices {
                vertex.day_color = V3 {
                    x: vertex.base_day_color.x * color.x,
                    y: vertex.base_day_color.y * color.y,
                    z: vertex.base_day_color.z * color.z,
                };
                vertex.night_color = V3 {
                    x: vertex.base_night_color.x * color.x,
                    y: vertex.base_night_color.y * color.y,
                    z: vertex.base_night_color.z * color.z,
                };
                vertex.color = vertex.day_color;
            }
        }
    };
    if let Some(mesh) = dff.preview_mesh.as_mut() {
        apply(mesh);
    }
    for model in &mut dff.open_models {
        if let Some(mesh) = model.preview_mesh.as_mut() {
            apply(mesh);
        }
    }
}

pub(super) fn selected_vehicle_component_index(dff: &EditingDffState) -> Option<usize> {
    let face = dff
        .selected_face
        .or_else(|| dff.selected_faces.iter().next().copied())?;
    dff.raw.components.iter().position(|component| {
        face >= component.tri_start && face < component.tri_end.min(dff.raw.triangles.len())
    })
}

pub(super) fn identity_vehicle_frame(name: String, parent: i32, pos: V3) -> RawMeshFrame {
    RawMeshFrame {
        name,
        parent,
        right: V3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        },
        up: V3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        },
        at: V3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
        pos,
    }
}

pub(super) fn vehicle_component_pivot(raw: &RawMesh, component: &RawMeshComponent) -> V3 {
    let start = component.vertex_start.min(raw.vertices.len());
    let end = component.vertex_end.min(raw.vertices.len()).max(start);
    if start == end {
        return V3::default();
    }
    let bounds = bounds_from_vertices(&raw.vertices[start..end]);
    from_mq((bounds.min + bounds.max) * 0.5)
}

pub(super) fn ensure_vehicle_root_frame(dff: &mut EditingDffState) -> usize {
    if let Some(index) = dff.raw.frames.iter().position(|frame| frame.parent < 0) {
        return index;
    }
    let name = Path::new(&dff.name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("vehicle")
        .to_string();
    dff.raw
        .frames
        .push(identity_vehicle_frame(name, -1, V3::default()));
    dff.raw.frames.len() - 1
}

pub(super) fn vehicle_dummy_uses_chassis_parent(name: &str) -> bool {
    name.ends_with("_dummy") && name != "chassis_dummy" && !name.starts_with("wheel_")
}

pub(super) fn add_vehicle_dummy_preset(app: &mut AppState, preset: VehicleDummyPreset) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if let Some(index) = dff
        .raw
        .frames
        .iter()
        .position(|frame| frame.name.eq_ignore_ascii_case(preset.name))
    {
        dff.selected_vehicle_frame = index;
        app.status_message = format!("Selected existing vehicle dummy {}", preset.name);
        return false;
    }
    let root = ensure_vehicle_root_frame(dff);
    let parent = if vehicle_dummy_uses_chassis_parent(preset.name) {
        dff.raw
            .frames
            .iter()
            .position(|frame| frame.name.eq_ignore_ascii_case("chassis_dummy"))
            .unwrap_or(root)
    } else {
        root
    };
    let pivot = selected_dff_geometry_pivot(dff).unwrap_or_else(|| {
        if dff.raw.vertices.is_empty() {
            V3::default()
        } else {
            let bounds = bounds_from_vertices(&dff.raw.vertices);
            from_mq((bounds.min + bounds.max) * 0.5)
        }
    });
    dff.raw.frames.push(identity_vehicle_frame(
        preset.name.to_string(),
        parent as i32,
        pivot,
    ));
    dff.selected_vehicle_frame = dff.raw.frames.len() - 1;
    dff.vehicle_frame_scroll = dff.raw.frames.len().saturating_sub(8) as f32;
    dff.dirty = true;
    app.status_message = format!(
        "Added vehicle dummy {} at the current selection",
        preset.name
    );
    true
}

pub(super) fn parent_selected_component_to_vehicle_dummy(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(component_index) = selected_vehicle_component_index(dff) else {
        app.status_message = "Select a face on the component to parent first".to_string();
        return false;
    };
    let dummy_index = dff.selected_vehicle_frame;
    if dummy_index >= dff.raw.frames.len() {
        app.status_message = "Select a vehicle dummy first".to_string();
        return false;
    }
    let component_frame = dff.raw.components[component_index]
        .frame_index
        .filter(|index| *index < dff.raw.frames.len());
    let frame_index = if let Some(frame_index) = component_frame {
        frame_index
    } else {
        let component = &dff.raw.components[component_index];
        let name = if component.name.trim().is_empty() {
            format!("component_{component_index}")
        } else {
            component.name.clone()
        };
        let pos = vehicle_component_pivot(&dff.raw, component);
        dff.raw
            .frames
            .push(identity_vehicle_frame(name, dummy_index as i32, pos));
        let index = dff.raw.frames.len() - 1;
        dff.raw.components[component_index].frame_index = Some(index);
        index
    };
    if frame_index == dummy_index {
        app.status_message = "A component frame cannot be parented to itself".to_string();
        return false;
    }
    let mut ancestor = Some(dummy_index);
    while let Some(index) = ancestor {
        if index == frame_index {
            app.status_message = "That parenting would create a frame cycle".to_string();
            return false;
        }
        ancestor = dff
            .raw
            .frames
            .get(index)
            .and_then(|frame| (frame.parent >= 0).then_some(frame.parent as usize));
    }
    dff.raw.frames[frame_index].parent = dummy_index as i32;
    dff.dirty = true;
    app.status_message = format!(
        "Parented component {} to {}",
        dff.raw.components[component_index].name, dff.raw.frames[dummy_index].name
    );
    true
}

pub(super) fn position_selected_vehicle_dummy_from_selection(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(pivot) = selected_dff_geometry_pivot(dff) else {
        app.status_message = "Select vehicle geometry to position the dummy".to_string();
        return false;
    };
    let Some(frame) = dff.raw.frames.get_mut(dff.selected_vehicle_frame) else {
        app.status_message = "Select a vehicle dummy first".to_string();
        return false;
    };
    frame.pos = pivot;
    dff.dirty = true;
    app.status_message = format!("Moved {} to the selection center", frame.name);
    true
}

pub(super) fn convert_editing_dff_to_vehicle(app: &mut AppState) -> bool {
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff_looks_like_vehicle(&dff.raw) {
        app.status_message = "This DFF is already configured as a vehicle".to_string();
        return false;
    }
    let root = ensure_vehicle_root_frame(dff);
    let center = if dff.raw.vertices.is_empty() {
        V3::default()
    } else {
        from_mq({
            let bounds = bounds_from_vertices(&dff.raw.vertices);
            (bounds.min + bounds.max) * 0.5
        })
    };
    let chassis_dummy = dff.raw.frames.len();
    dff.raw.frames.push(identity_vehicle_frame(
        "chassis_dummy".to_string(),
        root as i32,
        V3::default(),
    ));
    if let Some((component_index, _)) = dff
        .raw
        .components
        .iter()
        .enumerate()
        .max_by_key(|(_, component)| component.tri_end.saturating_sub(component.tri_start))
    {
        let chassis_frame = dff.raw.frames.len();
        dff.raw.frames.push(identity_vehicle_frame(
            "chassis".to_string(),
            chassis_dummy as i32,
            center,
        ));
        dff.raw.components[component_index].name = "chassis".to_string();
        dff.raw.components[component_index].frame_index = Some(chassis_frame);
    }
    if !dff.raw.vertices.is_empty() {
        let bounds = bounds_from_vertices(&dff.raw.vertices);
        let z = bounds.min.z + (bounds.max.z - bounds.min.z) * 0.24;
        for (name, x, y) in [
            ("wheel_lf_dummy", bounds.max.x, bounds.max.y),
            ("wheel_rf_dummy", bounds.min.x, bounds.max.y),
            ("wheel_lb_dummy", bounds.max.x, bounds.min.y),
            ("wheel_rb_dummy", bounds.min.x, bounds.min.y),
        ] {
            dff.raw.frames.push(identity_vehicle_frame(
                name.to_string(),
                root as i32,
                V3 { x, y, z },
            ));
        }
    }
    dff.selected_vehicle_frame = chassis_dummy;
    dff.dirty = true;
    dff.panel_tab = 5;
    dff.panel_scroll = 0.0;
    app.status_message =
        "Converted DFF to a vehicle scaffold; review wheel positions and validator warnings"
            .to_string();
    commit_editing_history(app, "Convert DFF to Vehicle", before);
    refresh_editing_dff_preview(app);
    true
}

pub(super) fn remove_vehicle_components_matching(
    raw: &mut RawMesh,
    mut remove_component: impl FnMut(&str) -> bool,
) {
    let removed_ranges = raw
        .components
        .iter()
        .filter(|component| remove_component(&lower(component.name.trim())))
        .map(|component| {
            (
                component.tri_start.min(raw.triangles.len()),
                component.tri_end.min(raw.triangles.len()),
            )
        })
        .collect::<Vec<_>>();
    if removed_ranges.is_empty() {
        return;
    }
    let removed = (0..raw.triangles.len())
        .map(|face| {
            removed_ranges
                .iter()
                .any(|(start, end)| face >= *start && face < *end)
        })
        .collect::<Vec<_>>();
    let removed_before = |position: usize| {
        removed
            .iter()
            .take(position.min(removed.len()))
            .filter(|remove| **remove)
            .count()
    };
    raw.triangles = raw
        .triangles
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(index, triangle)| (!removed[index]).then_some(triangle))
        .collect();
    raw.components.retain_mut(|component| {
        if remove_component(&lower(component.name.trim())) {
            return false;
        }
        let old_start = component.tri_start;
        let old_end = component.tri_end;
        component.tri_start = old_start.saturating_sub(removed_before(old_start));
        component.tri_end = old_end.saturating_sub(removed_before(old_end));
        true
    });
    compact_raw_vertices(raw);
    for component in &mut raw.components {
        let vertices = raw.triangles[component.tri_start.min(raw.triangles.len())
            ..component.tri_end.min(raw.triangles.len())]
            .iter()
            .flat_map(|triangle| [triangle.a, triangle.b, triangle.c])
            .map(|index| index as usize)
            .collect::<Vec<_>>();
        component.vertex_start = vertices.iter().copied().min().unwrap_or(0);
        component.vertex_end = vertices
            .iter()
            .copied()
            .max()
            .map(|index| index + 1)
            .unwrap_or(component.vertex_start);
    }
}

pub(super) fn remove_existing_vehicle_vlo(raw: &mut RawMesh) {
    remove_vehicle_components_matching(raw, |name| name.contains("_vlo"));
}

pub(super) fn append_vehicle_vlo_streams(raw: &mut RawMesh, vlo: &RawMesh) {
    let base_vertices = raw.vertices.len();
    let vlo_vertices = vlo.vertices.len();
    let append_v3 = |target: &mut Vec<V3>, source: &[V3], fallback: V3| {
        if target.len() == base_vertices {
            if source.len() == vlo_vertices {
                target.extend_from_slice(source);
            } else {
                target.resize(base_vertices + vlo_vertices, fallback);
            }
        }
    };
    append_v3(
        &mut raw.normals,
        &vlo.normals,
        V3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
    );
    append_v3(&mut raw.prelit_colors, &vlo.prelit_colors, V3::default());
    append_v3(
        &mut raw.night_prelit_colors,
        &vlo.night_prelit_colors,
        V3::default(),
    );
    let append_f32 = |target: &mut Vec<f32>, source: &[f32], fallback: f32| {
        if target.len() == base_vertices {
            if source.len() == vlo_vertices {
                target.extend_from_slice(source);
            } else {
                target.resize(base_vertices + vlo_vertices, fallback);
            }
        }
    };
    append_f32(&mut raw.prelit_alphas, &vlo.prelit_alphas, 1.0);
    append_f32(&mut raw.night_prelit_alphas, &vlo.night_prelit_alphas, 1.0);
    if raw.uvs.len() == base_vertices {
        if vlo.uvs.len() == vlo_vertices {
            raw.uvs.extend_from_slice(&vlo.uvs);
        } else {
            raw.uvs.resize(base_vertices + vlo_vertices, V2::default());
        }
    }
    for (index, target) in raw.secondary_uvs.iter_mut().enumerate() {
        if target.len() != base_vertices {
            continue;
        }
        if let Some(source) = vlo.secondary_uvs.get(index)
            && source.len() == vlo_vertices
        {
            target.extend_from_slice(source);
        } else {
            target.resize(base_vertices + vlo_vertices, V2::default());
        }
    }
    if raw.light_flags.len() == base_vertices {
        if vlo.light_flags.len() == vlo_vertices {
            raw.light_flags.extend_from_slice(&vlo.light_flags);
        } else {
            raw.light_flags.resize(base_vertices + vlo_vertices, false);
        }
    }
    raw.vertices.extend_from_slice(&vlo.vertices);
}

pub(super) fn install_vehicle_vlo(raw: &mut RawMesh, vlo: &RawMesh) -> usize {
    let root = raw
        .frames
        .iter()
        .position(|frame| frame.parent < 0)
        .unwrap_or_else(|| {
            raw.frames.push(identity_vehicle_frame(
                "vehicle".to_string(),
                -1,
                V3::default(),
            ));
            raw.frames.len() - 1
        });
    let frame_index = vehicle_frame_index(raw, "chassis_vlo").unwrap_or_else(|| {
        raw.frames.push(identity_vehicle_frame(
            "chassis_vlo".to_string(),
            root as i32,
            V3::default(),
        ));
        raw.frames.len() - 1
    });
    let vertex_start = raw.vertices.len();
    let tri_start = raw.triangles.len();
    append_vehicle_vlo_streams(raw, vlo);
    raw.triangles
        .extend(vlo.triangles.iter().map(|triangle| Tri {
            a: triangle.a + vertex_start as u32,
            b: triangle.b + vertex_start as u32,
            c: triangle.c + vertex_start as u32,
            material: triangle.material,
        }));
    raw.components.push(RawMeshComponent {
        name: "chassis_vlo".to_string(),
        frame_index: Some(frame_index),
        vertex_start,
        vertex_end: raw.vertices.len(),
        tri_start,
        tri_end: raw.triangles.len(),
        breakable: None,
    });
    frame_index
}

pub(super) fn generate_editing_vehicle_vlo(app: &mut AppState) -> bool {
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let mut base = dff.raw.clone();
    remove_existing_vehicle_vlo(&mut base);
    let mut source = base.clone();
    remove_vehicle_components_matching(&mut source, |name| {
        name.ends_with("_dam") || name.starts_with("ug_")
    });
    source.components.clear();
    source.frames.clear();
    let vlo = match simplify_vehicle_vlo_mesh(&source) {
        Ok(vlo) => vlo,
        Err(error) => {
            app.status_message = format!("Could not generate chassis_vlo: {error}");
            return false;
        }
    };
    dff.raw = base;
    let frame_index = install_vehicle_vlo(&mut dff.raw, &vlo);
    dff.selected_vehicle_frame = frame_index;
    dff.dirty = true;
    app.status_message = format!(
        "Generated chassis_vlo with {} faces from {} high-detail faces",
        vlo.triangles.len(),
        source.triangles.len()
    );
    commit_editing_history(app, "Generate Vehicle chassis_vlo", before);
    refresh_editing_dff_preview(app);
    true
}

pub(super) fn editing_dff_source_bytes(app: &AppState, name: &str) -> Option<Vec<u8>> {
    let key = editing_key(name);
    app.editing.modified_entries.get(&key).cloned().or_else(|| {
        app.editing
            .rows
            .iter()
            .find(|row| editing_key(&row.entry.name) == key)
            .map(|row| {
                read_img_entry(&row.entry)[..row.logical_size.min(row.entry.size as usize)].to_vec()
            })
    })
}

pub(super) fn generate_editing_vehicle_collision(app: &mut AppState) -> bool {
    let before = editing_history_snapshot(app);
    let Some((name, raw, pending_collision)) = app.editing.asset.as_ref().and_then(|asset| {
        let EditingAsset::Dff(dff) = asset else {
            return None;
        };
        Some((
            dff.name.clone(),
            dff.raw.clone(),
            dff.vehicle_collision_override.clone(),
        ))
    }) else {
        return false;
    };
    let stem = Path::new(&name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("vehicle");
    let mesh = match generate_stock_vehicle_collision(&raw, stem) {
        Ok(mesh) => mesh,
        Err(error) => {
            app.status_message = format!("Could not generate vehicle collision: {error}");
            return false;
        }
    };
    let existing = pending_collision.or_else(|| {
        editing_dff_source_bytes(app, &name)
            .and_then(|bytes| parse_embedded_vehicle_collision(&bytes, &name).map(|(_, col)| col))
    });
    let collision_bytes = if let Some(existing) = existing {
        if let Some(identity) = col_model_ranges(&existing)
            .first()
            .map(|range| range.identity.clone())
        {
            write_col_mesh_replacing_model(&existing, &identity, &mesh)
        } else {
            write_col_mesh_from_template(&minimal_col2_template(stem), &mesh)
        }
    } else {
        write_col_mesh_from_template(&minimal_col2_template(stem), &mesh)
    };
    let collision_bytes = match collision_bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            app.status_message = format!("Could not serialize vehicle collision: {error}");
            return false;
        }
    };
    if let Some(issue) = validate_col_for_game_load(&with_ext(&name, ".col"), &collision_bytes)
        .into_iter()
        .find(|issue| issue.severity == ColLoadIssueSeverity::Error)
    {
        app.status_message = format!("Generated vehicle collision is invalid: {}", issue.message);
        return false;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.vehicle_collision_override = Some(collision_bytes);
        dff.dirty = true;
    }
    app.status_message = format!(
        "Generated stock-style vehicle collision: {} spheres and {} shell faces",
        mesh.spheres.len(),
        mesh.faces.len()
    );
    commit_editing_history(app, "Generate Vehicle Collision", before);
    true
}

pub(super) fn build_editing_dff_overlay_from_entry(
    app: &mut AppState,
    entry: &ImgEntry,
) -> Option<RenderMesh> {
    let bytes = read_img_entry(entry);
    let raw = parse_dff_mesh(&bytes);
    if raw.vertices.is_empty() {
        return None;
    }
    let (txd_context, _) = resolve_editing_dff_txd_context(app, &entry.name);
    build_editing_dff_preview(app, &raw, txd_context.as_deref(), None)
}

pub(super) fn editing_set_col_dff_overlay_from_entry(app: &mut AppState, entry: ImgEntry) -> bool {
    let name = asset_key(&entry.name, ".dff");
    let Some(mesh) = build_editing_dff_overlay_from_entry(app, &entry) else {
        app.status_message = format!("{} did not parse as a usable DFF overlay", entry.name);
        return false;
    };
    let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() else {
        return false;
    };
    col.dff_overlay = Some(mesh);
    col.dff_overlay_name = Some(name.clone());
    col.dff_overlay_visible = true;
    app.status_message = format!("Using {name} as COL DFF overlay");
    true
}

pub(super) fn refresh_editing_col_dff_overlay(app: &mut AppState) {
    let Some(col_name) = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Col(col) => Some(col.name.clone()),
        _ => None,
    }) else {
        return;
    };
    let Some(dff_name) = resolve_editing_col_dff_overlay_name(app, &col_name) else {
        app.status_message =
            "No matching DFF overlay found. Select a DFF row and click Pick.".to_string();
        return;
    };
    let Some(entry) = find_dff_entry_for_app(app, &dff_name) else {
        app.status_message =
            format!("No DFF overlay entry found for {dff_name}. Select a DFF row and click Pick.");
        return;
    };
    let _ = editing_set_col_dff_overlay_from_entry(app, entry);
}

pub(super) fn pick_selected_row_as_col_dff_overlay(app: &mut AppState) {
    let Some(row) = editing_selected_row(app).cloned() else {
        app.status_message = "Select a DFF row to use as the COL overlay.".to_string();
        return;
    };
    if !lower(&row.entry.name).ends_with(".dff") {
        app.status_message = "Select a DFF row to use as the COL overlay.".to_string();
        return;
    }
    let _ = editing_set_col_dff_overlay_from_entry(app, row.entry);
}

pub(crate) fn refresh_editing_dff_preview(app: &mut AppState) {
    // Mesh/material/UV tools edit the active top-level DFF state first. Copy
    // that state into its workspace model before taking the preview snapshot;
    // otherwise a one- or multi-model workspace rebuilds the active preview
    // from the previous model.raw and appears unchanged until it is reopened.
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        sync_active_open_dff_model(dff);
    }
    let Some((raw, txd_context, vehicle_preview, active_model, open_models)) =
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => Some((
                dff.raw.clone(),
                dff.txd_context.clone(),
                dff.vehicle_preview,
                dff.active_open_model,
                dff.open_models
                    .iter()
                    .map(|model| (model.raw.clone(), model.txd_context.clone()))
                    .collect::<Vec<_>>(),
            )),
            _ => None,
        })
    else {
        return;
    };
    let thumbnails = editing_dff_material_thumbnails(app, &raw, txd_context.as_deref());
    let mut model_previews = open_models
        .iter()
        .map(|(raw, txd)| {
            build_editing_dff_preview(
                app,
                raw,
                txd.as_deref(),
                dff_looks_like_vehicle(raw).then_some(vehicle_preview),
            )
        })
        .collect::<Vec<_>>();
    let preview_mesh = if model_previews.is_empty() {
        build_editing_dff_preview(
            app,
            &raw,
            txd_context.as_deref(),
            dff_looks_like_vehicle(&raw).then_some(vehicle_preview),
        )
    } else {
        model_previews.get(active_model).cloned().flatten()
    };
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.preview_mesh = preview_mesh;
        dff.material_thumbnails = thumbnails;
        for (model, preview) in dff.open_models.iter_mut().zip(model_previews.drain(..)) {
            model.preview_mesh = preview;
        }
        if dff.uv_editor.open {
            dff.uv_editor.texture_aspect = dff_uv_texture_aspect(dff);
        }
    }
}

pub(super) fn transform_editor_raw_mesh(raw: &mut RawMesh, transform: Mat4) {
    let normal_transform = transform.inverse().transpose();
    for vertex in &mut raw.vertices {
        *vertex = from_mq(transform.transform_point3(to_mq(*vertex)));
    }
    for normal in &mut raw.normals {
        *normal = from_mq(
            normal_transform
                .transform_vector3(to_mq(*normal))
                .normalize_or_zero(),
        );
    }
    for effect in &mut raw.effects_2dfx {
        effect.position = from_mq(transform.transform_point3(to_mq(effect.position)));
    }
    for breakable in raw
        .components
        .iter_mut()
        .filter_map(|component| component.breakable.as_mut())
    {
        for vertex in &mut breakable.vertices {
            vertex.position = from_mq(transform.transform_point3(to_mq(vertex.position)));
        }
    }
}

pub(super) fn activate_open_dff_model(app: &mut AppState, index: usize) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if index >= dff.open_models.len() || index == dff.active_open_model {
        return false;
    }
    if let Some(transform) = dff.uv_editor.transform.take() {
        for (index, uv) in transform.start_uvs {
            if let Some(dst) = dff.raw.uvs.get_mut(index) {
                *dst = uv;
            }
        }
    }
    dff.uv_editor.before_uvs = None;
    dff.uv_editor.box_start = None;
    dff.boolean_box = None;
    dff.freeform_pivot = None;
    dff.fracture_preview_started_at = None;
    if let Some(current) = dff.open_models.get_mut(dff.active_open_model) {
        current.raw = dff.raw.clone();
        current.preview_mesh = dff.preview_mesh.clone();
        current.txd_context = dff.txd_context.clone();
        current.txd_source_label = dff.txd_source_label.clone();
        current.vehicle_collision_override = dff.vehicle_collision_override.clone();
        current.dirty |= dff.dirty;
        current.selected_face = dff.selected_face;
        current.selected_faces = dff.selected_faces.clone();
        current.selected_edges = dff.selected_edges.clone();
        current.selected_vertex = dff.selected_vertex;
        current.selected_vertices = dff.selected_vertices.clone();
    }
    let next = dff.open_models[index].clone();
    dff.active_open_model = index;
    dff.name = next.name;
    dff.raw = next.raw;
    dff.preview_mesh = next.preview_mesh;
    dff.txd_context = next.txd_context;
    dff.txd_source_label = next.txd_source_label;
    dff.vehicle_collision_override = next.vehicle_collision_override;
    dff.dirty = next.dirty;
    dff.selected_face = next.selected_face;
    dff.selected_faces = next.selected_faces;
    dff.selected_edges = next.selected_edges;
    dff.selected_vertex = next.selected_vertex;
    dff.selected_vertices = next.selected_vertices;
    dff.selected_2dfx = None;
    dff.hovered_face = None;
    dff.hovered_vertex = None;
    dff.hovered_edge = None;
    dff.uv_editor.selected.clear();
    dff.uv_editor.hovered = None;
    dff.selected_material = 0;
    dff.selected_vehicle_frame = 0;
    dff.vehicle_frame_scroll = 0.0;
    dff.selected_internal_component = 0;
    dff.internal_component_scroll = 0.0;
    app.status_message = format!("Editing {} in the multi-model workspace", dff.name);
    true
}

pub(crate) fn sync_active_open_dff_model(dff: &mut EditingDffState) {
    let Some(model) = dff.open_models.get_mut(dff.active_open_model) else {
        return;
    };
    model.raw = dff.raw.clone();
    model.preview_mesh = dff.preview_mesh.clone();
    model.txd_context = dff.txd_context.clone();
    model.txd_source_label = dff.txd_source_label.clone();
    model.vehicle_collision_override = dff.vehicle_collision_override.clone();
    model.dirty |= dff.dirty;
    model.selected_face = dff.selected_face;
    model.selected_faces = dff.selected_faces.clone();
    model.selected_edges = dff.selected_edges.clone();
    model.selected_vertex = dff.selected_vertex;
    model.selected_vertices = dff.selected_vertices.clone();
}

pub(super) fn move_selected_dff_chunk_to_model(app: &mut AppState, target: usize) -> bool {
    let before = world_editing_history_snapshot(app);
    let result = (|| -> Result<(String, String, usize, bool), String> {
        let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
            return Err("Open a DFF workspace first".to_string());
        };
        let source = dff.active_open_model;
        if target >= dff.open_models.len() || target == source {
            return Err("Choose another open model as the destination".to_string());
        }
        let selected = dff_selected_face_set(dff);
        if selected.is_empty() {
            return Err("Select one or more faces from the chunk to move".to_string());
        }
        if dff
            .raw
            .components
            .iter()
            .any(|component| component.breakable.is_some())
            || dff.open_models[target]
                .raw
                .components
                .iter()
                .any(|component| component.breakable.is_some())
        {
            return Err("Move Chunk cannot rewrite breakable component data yet".to_string());
        }
        let moves_entire_model = selected.len() == dff.raw.triangles.len();
        let (remaining, chunk) = if moves_entire_model {
            (None, dff.raw.clone())
        } else {
            let (remaining, chunk) = split_raw_mesh_faces(&dff.raw, &selected)?;
            (Some(remaining), chunk)
        };
        let source_name = dff.name.clone();
        let target_name = dff.open_models[target].name.clone();
        let destination = dff.open_models[target].raw.clone();
        let combined = combine_editor_dff_chunks(&target_name, destination, &source_name, chunk)?;
        if let Some(model) = dff.open_models.get_mut(target) {
            model.raw = combined;
            model.dirty = true;
            model.preview_mesh = None;
        }
        if let Some(remaining) = remaining {
            dff.raw = remaining;
            dff.dirty = true;
            if let Some(model) = dff.open_models.get_mut(source) {
                model.raw = dff.raw.clone();
                model.dirty = true;
            }
        } else {
            let placement_index = dff.open_models[source].placement_index;
            if let Some(state) = app.element_states.get_mut(placement_index) {
                state.deleted = true;
            }
            dff.open_models.remove(source);
            let target = if target > source { target - 1 } else { target };
            let next = dff.open_models[target].clone();
            dff.active_open_model = target;
            dff.name = next.name;
            dff.raw = next.raw;
            dff.preview_mesh = next.preview_mesh;
            dff.txd_context = next.txd_context;
            dff.txd_source_label = next.txd_source_label;
            dff.dirty = true;
            app.selected = next.placement_index;
            app.selected_elements.clear();
            app.selected_elements.insert(next.placement_index);
            app.selected_element_order = vec![next.placement_index];
        }
        dff.selected_face = None;
        dff.selected_faces.clear();
        dff.selected_edges.clear();
        dff.selected_vertex = None;
        dff.selected_vertices.clear();
        Ok((source_name, target_name, selected.len(), moves_entire_model))
    })();
    match result {
        Ok((source, target_name, count, moved_entire_model)) => {
            refresh_editing_dff_preview(app);
            if moved_entire_model {
                rebuild_render_cells(app);
                invalidate_validation_cache(app);
            }
            commit_scoped_history(
                app,
                "Move DFF Chunk Between Models",
                ScopedHistorySnapshot::WorldEditing(before),
            );
            app.status_message = if moved_entire_model {
                format!(
                    "Moved all {count} faces from {source} to {target_name} and removed the source placement"
                )
            } else {
                format!(
                    "Moved {count} face{} from {source} to {target_name}",
                    if count == 1 { "" } else { "s" }
                )
            };
            true
        }
        Err(error) => {
            app.status_message = error;
            false
        }
    }
}

pub(super) fn dff_uv_editor_view_rect(editor: &DffUvEditorState) -> Rect {
    let center = dff_uv_editor_panel_rect(editor);
    Rect::new(
        center.x + 12.0,
        center.y + 52.0,
        center.w - 24.0,
        (center.h - 92.0).max(80.0),
    )
}

/// True while the UV canvas owns a middle-mouse interaction. Camera input is
/// updated before panel input each frame, so it also needs this read-only hit
/// test to avoid panning the 3D viewport underneath the UV editor.
pub(crate) fn dff_uv_editor_owns_middle_mouse(app: &AppState, mouse: Vec2) -> bool {
    matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff))
            if dff.uv_editor.open
                && (dff.uv_editor.panning || dff_uv_editor_view_rect(&dff.uv_editor).contains(mouse))
    )
}

pub(super) fn dff_uv_editor_toolbar_rect(editor: &DffUvEditorState, index: usize) -> Rect {
    let center = dff_uv_editor_panel_rect(editor);
    let widths = [72.0, 96.0, 82.0, 86.0, 88.0, 98.0];
    let gap = 5.0;
    let x = center.x + 12.0 + widths[..index].iter().map(|width| width + gap).sum::<f32>();
    Rect::new(x, center.y + 11.0, widths[index], 30.0)
}

pub(super) fn dff_uv_editor_menu_rect(button: Rect, item_count: usize) -> Rect {
    let h = item_count as f32 * 29.0 + 8.0;
    let max_bottom = screen_height() - STATUS_H - 4.0;
    let y = (button.y + button.h + 3.0).min((max_bottom - h).max(TOP_H + 4.0));
    Rect::new(button.x, y, 190.0, h)
}

pub(super) fn dff_uv_editor_menu_item_rect(menu: Rect, index: usize) -> Rect {
    Rect::new(
        menu.x + 4.0,
        menu.y + 4.0 + index as f32 * 29.0,
        menu.w - 8.0,
        27.0,
    )
}

pub(super) fn dff_uv_editor_base_size(view: Rect, texture_aspect: f32) -> Vec2 {
    let aspect = if texture_aspect.is_finite() {
        texture_aspect.clamp(0.01, 100.0)
    } else {
        1.0
    };
    if aspect >= 1.0 {
        let width = view.w.min(view.h * aspect).max(1.0);
        vec2(width, width / aspect)
    } else {
        let height = view.h.min(view.w / aspect).max(1.0);
        vec2(height * aspect, height)
    }
}

pub(super) fn dff_uv_editor_transform(view: Rect, editor: &DffUvEditorState) -> (Vec2, Vec2) {
    // Pixel-aligned bounds keep the texture and UV overlay on the same raster
    // coordinates. Fractional centered bounds made the wireframe look subtly
    // offset from texels, especially with nearest-filtered small textures.
    let raw_size = dff_uv_editor_base_size(view, editor.texture_aspect) * editor.zoom;
    let size = vec2(raw_size.x.round().max(1.0), raw_size.y.round().max(1.0));
    let origin = (view.center() + editor.pan - size * 0.5).round();
    (origin, size)
}

pub(super) fn dff_uv_to_screen(view: Rect, editor: &DffUvEditorState, uv: V2) -> Vec2 {
    let (origin, size) = dff_uv_editor_transform(view, editor);
    origin + vec2(uv.u * size.x, uv.v * size.y)
}

pub(super) fn dff_uv_from_screen(view: Rect, editor: &DffUvEditorState, point: Vec2) -> V2 {
    let (origin, size) = dff_uv_editor_transform(view, editor);
    V2 {
        u: (point.x - origin.x) / size.x,
        v: (point.y - origin.y) / size.y,
    }
}

pub(super) fn zoom_dff_uv_editor(
    editor: &mut DffUvEditorState,
    view: Rect,
    focus: Vec2,
    factor: f32,
) {
    let focus_uv = dff_uv_from_screen(view, editor, focus);
    editor.zoom = (editor.zoom * factor).clamp(0.1, 64.0);
    let shifted_focus = dff_uv_to_screen(view, editor, focus_uv);
    editor.pan += focus - shifted_focus;
}

pub(crate) fn handle_dff_uv_editor_wheel(app: &mut AppState, mouse: Vec2, wheel_y: f32) -> bool {
    if wheel_y.abs() <= f32::EPSILON {
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if !dff.uv_editor.open {
        return false;
    }
    let view = dff_uv_editor_view_rect(&dff.uv_editor);
    if !view.contains(mouse) {
        return false;
    }
    let focus = vec2(
        mouse.x.clamp(view.x, view.x + view.w),
        mouse.y.clamp(view.y, view.y + view.h),
    );
    zoom_dff_uv_editor(&mut dff.uv_editor, view, focus, 1.15_f32.powf(wheel_y));
    true
}

pub(super) fn dff_uv_visible_texture_tiles(
    view: Rect,
    editor: &DffUvEditorState,
) -> (i32, i32, i32, i32) {
    if !editor.repeat_texture {
        return (0, 0, 0, 0);
    }
    let min = dff_uv_from_screen(view, editor, vec2(view.x, view.y));
    let max = dff_uv_from_screen(view, editor, vec2(view.x + view.w, view.y + view.h));
    let min_u = min.u.floor() as i32;
    let min_v = min.v.floor() as i32;
    let max_u = ((max.u.ceil() as i32) - 1).max(min_u).min(min_u + 63);
    let max_v = ((max.v.ceil() as i32) - 1).max(min_v).min(min_v + 63);
    (min_u, max_u, min_v, max_v)
}

pub(super) fn dff_uv_selected_face_indices(dff: &EditingDffState) -> BTreeSet<usize> {
    dff.selected_faces
        .iter()
        .copied()
        .filter(|face| {
            dff.raw
                .triangles
                .get(*face)
                .is_some_and(|triangle| triangle.material as usize == dff.selected_material)
        })
        .collect()
}

#[cfg(test)]
pub(super) fn dff_uv_material_vertices(raw: &RawMesh, material: usize) -> BTreeSet<usize> {
    raw.triangles
        .iter()
        .filter(|triangle| triangle.material as usize == material)
        .flat_map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .filter(|index| *index < raw.vertices.len())
        .collect()
}

pub(super) fn dff_uv_selected_face_vertices(dff: &EditingDffState) -> BTreeSet<usize> {
    dff_uv_face_vertices(&dff.raw, &dff_uv_selected_face_indices(dff))
}

pub(super) fn dff_uv_face_vertices(raw: &RawMesh, faces: &BTreeSet<usize>) -> BTreeSet<usize> {
    faces
        .into_iter()
        .filter_map(|face| raw.triangles.get(*face))
        .flat_map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .filter(|index| *index < raw.vertices.len())
        .collect()
}

pub(super) fn dff_uv_texture_aspect(dff: &EditingDffState) -> f32 {
    dff.material_thumbnails
        .get(dff.selected_material)
        .and_then(Option::as_ref)
        .map(Texture2D::size)
        .filter(|size| size.x > 0.0 && size.y > 0.0)
        .map(|size| size.x / size.y)
        .unwrap_or(1.0)
}

pub(super) fn sync_dff_uv_editor_material(dff: &mut EditingDffState) {
    if !dff.uv_editor.open {
        return;
    }
    dff.uv_editor.selected = dff_uv_selected_face_vertices(dff);
    dff.uv_editor.hovered = None;
    dff.uv_editor.texture_aspect = dff_uv_texture_aspect(dff);
}

pub(super) fn dff_uv_linked_vertices_in_faces(
    raw: &RawMesh,
    visible_faces: &BTreeSet<usize>,
    seeds: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    let triangles = raw
        .triangles
        .iter()
        .enumerate()
        .filter(|(face, _)| visible_faces.contains(face))
        .map(|(_, triangle)| triangle)
        .map(|triangle| {
            [
                triangle.a as usize,
                triangle.b as usize,
                triangle.c as usize,
            ]
        })
        .filter(|indices| indices.iter().all(|index| *index < raw.vertices.len()))
        .collect::<Vec<_>>();
    let mut linked = seeds
        .iter()
        .copied()
        .filter(|index| *index < raw.vertices.len())
        .collect::<BTreeSet<_>>();
    let mut changed = true;
    while changed {
        changed = false;
        for indices in &triangles {
            if indices.iter().any(|index| linked.contains(index)) {
                for index in indices {
                    changed |= linked.insert(*index);
                }
            }
        }
    }
    linked
}

pub(super) fn dff_uv_linked_vertices(
    dff: &EditingDffState,
    seeds: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    dff_uv_linked_vertices_in_faces(&dff.raw, &dff_uv_selected_face_indices(dff), seeds)
}

pub(super) fn fit_dff_uv_editor_view(dff: &mut EditingDffState, view: Rect) {
    let visible = dff_uv_selected_face_vertices(dff);
    let scope = if dff.uv_editor.selected.is_empty() {
        &visible
    } else {
        &dff.uv_editor.selected
    };
    let points = scope
        .iter()
        .filter_map(|index| dff.raw.uvs.get(*index).copied())
        .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
        .collect::<Vec<_>>();
    if points.is_empty() {
        dff.uv_editor.zoom = 1.0;
        dff.uv_editor.pan = Vec2::ZERO;
        return;
    }
    let min_u = points.iter().map(|uv| uv.u).fold(f32::INFINITY, f32::min);
    let max_u = points
        .iter()
        .map(|uv| uv.u)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_v = points.iter().map(|uv| uv.v).fold(f32::INFINITY, f32::min);
    let max_v = points
        .iter()
        .map(|uv| uv.v)
        .fold(f32::NEG_INFINITY, f32::max);
    let base = dff_uv_editor_base_size(view, dff.uv_editor.texture_aspect);
    let extent_u = (max_u - min_u).abs().max(0.05);
    let extent_v = (max_v - min_v).abs().max(0.05);
    let padding = 36.0;
    dff.uv_editor.zoom = (((view.w - padding * 2.0).max(20.0) / (extent_u * base.x))
        .min((view.h - padding * 2.0).max(20.0) / (extent_v * base.y)))
    .clamp(0.1, 64.0);
    let size = base * dff.uv_editor.zoom;
    let center_uv = vec2((min_u + max_u) * 0.5, (min_v + max_v) * 0.5);
    dff.uv_editor.pan = size * 0.5 - center_uv * size;
}

pub(crate) fn open_dff_uv_editor(app: &mut AppState) {
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    let generated_uvs = dff.raw.uvs.len() != dff.raw.vertices.len();
    ensure_raw_uvs(&mut dff.raw);
    if generated_uvs {
        dff.dirty = true;
    }
    dff.uv_editor.open = true;
    dff.uv_editor.viewport_keyboard_focus = false;
    sync_dff_uv_editor_material(dff);
    dff.uv_editor.transform = None;
    dff.uv_editor.menu = None;
    dff.uv_editor.box_start = None;
    dff.uv_editor.zoom = 1.0;
    dff.uv_editor.pan = Vec2::ZERO;
    app.status_message =
        "UV Editor: drag the divider to resize · click empty space to deselect · Home fit"
            .to_string();
    if generated_uvs {
        commit_editing_history(app, "Create DFF UV coordinates", before);
        refresh_editing_dff_preview(app);
    }
}

pub(super) fn begin_dff_uv_edit(dff: &mut EditingDffState) {
    if dff.uv_editor.before_uvs.is_none() {
        dff.uv_editor.before_uvs = Some(dff.raw.uvs.clone());
        dff.uv_editor.before_dirty = dff.dirty;
    }
}

pub(super) fn finish_dff_uv_edit(app: &mut AppState, label: &str) {
    let before_values = match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => {
            dff.uv_editor.transform = None;
            dff.uv_editor
                .before_uvs
                .take()
                .map(|uvs| (uvs, dff.uv_editor.before_dirty))
        }
        _ => None,
    };
    let Some((before_uvs, before_dirty)) = before_values else {
        return;
    };
    let mut before = editing_history_snapshot(app);
    if let Some(EditingAsset::Dff(dff)) = before.asset.as_mut() {
        dff.raw.uvs = before_uvs;
        dff.dirty = before_dirty;
        dff.uv_editor.transform = None;
        dff.uv_editor.box_start = None;
    }
    commit_editing_history(app, label, before);
    refresh_editing_dff_preview(app);
}

pub(super) fn cancel_dff_uv_edit(app: &mut AppState) {
    let restored = match app.editing.asset.as_mut() {
        Some(EditingAsset::Dff(dff)) => dff.uv_editor.before_uvs.take().map(|uvs| {
            dff.raw.uvs = uvs;
            dff.dirty = dff.uv_editor.before_dirty;
            dff.uv_editor.transform = None;
            true
        }),
        _ => None,
    }
    .unwrap_or(false);
    if restored {
        refresh_editing_dff_preview(app);
        app.status_message = "Cancelled UV transform".to_string();
    }
}

pub(super) fn start_dff_uv_transform_on_axis(
    dff: &mut EditingDffState,
    mode: DffUvTransformMode,
    axis: DffUvAxis,
    mouse: Vec2,
) {
    if dff.uv_editor.selected.is_empty() {
        return;
    }
    begin_dff_uv_edit(dff);
    let start_uvs = dff
        .uv_editor
        .selected
        .iter()
        .filter_map(|index| {
            dff.raw
                .uvs
                .get(*index)
                .copied()
                .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
                .map(|uv| (*index, uv))
        })
        .collect();
    dff.uv_editor.transform = Some(DffUvTransform {
        mode,
        axis,
        start_mouse: mouse,
        start_uvs,
        numeric_input: String::new(),
    });
}

pub(super) fn dff_uv_scale_multiplier(input: &str) -> Option<f32> {
    input.parse::<f32>().ok().filter(|value| value.is_finite())
}

pub(super) fn append_dff_uv_numeric_char(input: &mut String, ch: char) -> bool {
    let decimal = ch == '.' && !input.contains('.');
    let sign = (ch == '-' || ch == '+') && input.is_empty();
    if ch.is_ascii_digit() || decimal || sign {
        input.push(ch);
        true
    } else {
        false
    }
}

/// Text input is normally drained by the main editor before pointer/shortcut
/// handling. Capture scale factors first so sequences such as `S 2`, `S X 2`,
/// and `S Y 0.5` reach the active UV transform.
pub(crate) fn capture_dff_uv_numeric_transform_input(app: &mut AppState) {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return;
    };
    let Some(transform) = dff.uv_editor.transform.as_mut() else {
        return;
    };
    if transform.mode != DffUvTransformMode::Scale {
        return;
    }
    while let Some(ch) = get_char_pressed() {
        append_dff_uv_numeric_char(&mut transform.numeric_input, ch);
    }
}

pub(super) fn dff_uv_split_shortcut_available(transform_active: bool) -> bool {
    !transform_active
}

pub(super) fn scale_dff_uv_from_center(start: V2, center: V2, factor: f32, axis: DffUvAxis) -> V2 {
    V2 {
        u: if axis == DffUvAxis::V {
            start.u
        } else {
            center.u + (start.u - center.u) * factor
        },
        v: if axis == DffUvAxis::U {
            start.v
        } else {
            center.v + (start.v - center.v) * factor
        },
    }
}

pub(super) fn start_dff_uv_transform(
    dff: &mut EditingDffState,
    mode: DffUvTransformMode,
    mouse: Vec2,
) {
    start_dff_uv_transform_on_axis(dff, mode, DffUvAxis::Free, mouse);
}

pub(super) fn dff_uv_selection_center_screen(dff: &EditingDffState, view: Rect) -> Option<Vec2> {
    let (sum, count) = dff
        .uv_editor
        .selected
        .iter()
        .filter_map(|index| dff.raw.uvs.get(*index))
        .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
        .fold((Vec2::ZERO, 0usize), |(sum, count), uv| {
            (sum + vec2(uv.u, uv.v), count + 1)
        });
    (count > 0).then(|| {
        let center = sum / count as f32;
        dff_uv_to_screen(
            view,
            &dff.uv_editor,
            V2 {
                u: center.x,
                v: center.y,
            },
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DffUvGizmoHit {
    MoveFree,
    MoveU,
    MoveV,
    Rotate,
}

pub(super) fn dff_uv_gizmo_hit(center: Vec2, mouse: Vec2) -> Option<DffUvGizmoHit> {
    if (mouse - center).abs().max_element() <= 8.0 {
        return Some(DffUvGizmoHit::MoveFree);
    }
    let u_end = center + vec2(64.0, 0.0);
    if dff_uv_point_segment_distance(mouse, center + vec2(9.0, 0.0), u_end) <= 6.0 {
        return Some(DffUvGizmoHit::MoveU);
    }
    let v_end = center + vec2(0.0, 64.0);
    if dff_uv_point_segment_distance(mouse, center + vec2(0.0, 9.0), v_end) <= 6.0 {
        return Some(DffUvGizmoHit::MoveV);
    }
    let radius = mouse.distance(center);
    ((radius - 42.0).abs() <= 5.0).then_some(DffUvGizmoHit::Rotate)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DffUvAlignEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl DffUvAlignEdge {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

pub(super) fn snap_raw_uv_selection_to_material_edge(
    raw: &mut RawMesh,
    selected: &BTreeSet<usize>,
    edge: DffUvAlignEdge,
) -> usize {
    let coordinate = match edge {
        DffUvAlignEdge::Left | DffUvAlignEdge::Top => 0.0,
        DffUvAlignEdge::Right | DffUvAlignEdge::Bottom => 1.0,
    };
    let mut changed = 0;
    for index in selected {
        let Some(uv) = raw.uvs.get_mut(*index) else {
            continue;
        };
        match edge {
            DffUvAlignEdge::Left | DffUvAlignEdge::Right => uv.u = coordinate,
            DffUvAlignEdge::Top | DffUvAlignEdge::Bottom => uv.v = coordinate,
        }
        changed += 1;
    }
    changed
}

pub(super) fn align_dff_uv_selection(app: &mut AppState, edge: DffUvAlignEdge) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.is_empty() {
        app.status_message = "Select UV points to snap to the material boundary".to_string();
        return false;
    }
    begin_dff_uv_edit(dff);
    let changed =
        snap_raw_uv_selection_to_material_edge(&mut dff.raw, &dff.uv_editor.selected, edge);
    if changed == 0 {
        dff.uv_editor.before_uvs = None;
        app.status_message = "Selected UV points do not have valid coordinates".to_string();
        return false;
    }
    dff.dirty = true;
    let label = format!("Snap UVs to material {}", edge.label());
    finish_dff_uv_edit(app, &label);
    app.status_message = format!(
        "Snapped {changed} UV point(s) to the material {} edge",
        edge.label()
    );
    true
}

pub(super) fn merge_raw_uv_selection(raw: &mut RawMesh, selected: &BTreeSet<usize>) -> usize {
    let points = selected
        .iter()
        .filter_map(|index| raw.uvs.get(*index).copied())
        .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
        .collect::<Vec<_>>();
    if points.len() < 2 {
        return 0;
    }
    let count = points.len() as f32;
    let average = V2 {
        u: points.iter().map(|uv| uv.u).sum::<f32>() / count,
        v: points.iter().map(|uv| uv.v).sum::<f32>() / count,
    };
    let mut changed = 0;
    for index in selected {
        if let Some(uv) = raw.uvs.get_mut(*index) {
            *uv = average;
            changed += 1;
        }
    }
    changed
}

pub(super) fn merge_dff_uv_selection(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.len() < 2 {
        app.status_message = "Select at least two UV points to merge".to_string();
        return false;
    }
    begin_dff_uv_edit(dff);
    let changed = merge_raw_uv_selection(&mut dff.raw, &dff.uv_editor.selected);
    if changed < 2 {
        dff.uv_editor.before_uvs = None;
        app.status_message = "Selected UV points do not have valid coordinates".to_string();
        return false;
    }
    dff.dirty = true;
    finish_dff_uv_edit(app, "Merge UVs");
    app.status_message = format!("Merged {changed} UV points at their average position");
    true
}

/// Smooth selected UV points against the points connected to them by a
/// triangle edge. Only the faces exposed in the UV workspace participate, so
/// a repair cannot accidentally borrow coordinates from another material or
/// from faces outside the current face selection.
pub(super) fn blend_raw_uv_selection_with_neighbors(
    raw: &mut RawMesh,
    visible_faces: &BTreeSet<usize>,
    selected: &BTreeSet<usize>,
) -> usize {
    let source_uvs = raw.uvs.clone();
    let mut neighbors = selected
        .iter()
        .copied()
        .filter(|index| *index < source_uvs.len())
        .map(|index| (index, BTreeSet::<usize>::new()))
        .collect::<BTreeMap<_, _>>();

    for face in visible_faces {
        let Some(triangle) = raw.triangles.get(*face) else {
            continue;
        };
        let indices = [
            triangle.a as usize,
            triangle.b as usize,
            triangle.c as usize,
        ];
        for index in indices {
            let Some(adjacent) = neighbors.get_mut(&index) else {
                continue;
            };
            adjacent.extend(
                indices
                    .iter()
                    .copied()
                    .filter(|neighbor| *neighbor != index && *neighbor < source_uvs.len()),
            );
        }
    }

    let blended = neighbors
        .into_iter()
        .filter_map(|(index, neighbors)| {
            let points = neighbors
                .into_iter()
                .filter_map(|neighbor| source_uvs.get(neighbor).copied())
                .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
                .collect::<Vec<_>>();
            if points.is_empty() {
                return None;
            }
            let count = points.len() as f32;
            Some((
                index,
                V2 {
                    u: points.iter().map(|uv| uv.u).sum::<f32>() / count,
                    v: points.iter().map(|uv| uv.v).sum::<f32>() / count,
                },
            ))
        })
        .collect::<Vec<_>>();

    for (index, uv) in &blended {
        raw.uvs[*index] = *uv;
    }
    blended.len()
}

pub(super) fn blend_dff_uv_selection_with_neighbors(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.is_empty() {
        app.status_message = "Select UV points to blend with their neighbors".to_string();
        return false;
    }
    let visible_faces = dff_uv_selected_face_indices(dff);
    begin_dff_uv_edit(dff);
    let changed = blend_raw_uv_selection_with_neighbors(
        &mut dff.raw,
        &visible_faces,
        &dff.uv_editor.selected,
    );
    if changed == 0 {
        dff.uv_editor.before_uvs = None;
        app.status_message = "Selected UV points have no connected UV neighbors".to_string();
        return false;
    }
    dff.dirty = true;
    finish_dff_uv_edit(app, "Blend UVs with neighbors");
    app.status_message = format!("Blended {changed} UV point(s) with their connected neighbors");
    true
}

pub(super) fn blend_raw_uv_faces_with_neighbors(
    raw: &mut RawMesh,
    faces: &BTreeSet<usize>,
) -> (usize, usize, BTreeSet<usize>) {
    let selected = dff_uv_face_vertices(raw, faces);
    let old_vertex_count = raw.vertices.len();
    let selected = split_raw_uv_selection(raw, faces, &selected);
    let split_count = raw.vertices.len() - old_vertex_count;
    let changed = blend_raw_uv_selection_with_neighbors(raw, faces, &selected);
    (changed, split_count, selected)
}

/// Main DFF UV Tools variant. RenderWare shares geometry and UV indices, so
/// detach any selected-face corners that are also used outside the selection
/// before changing them. This keeps every neighboring face's UVs untouched.
pub(crate) fn editing_blend_selected_dff_uvs_with_neighbors(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let faces = dff_selected_face_set(dff);
    if faces.is_empty() {
        app.status_message = "Select a DFF face before blending its UVs".to_string();
        return false;
    }
    let before_raw = dff.raw.clone();
    ensure_raw_uvs(&mut dff.raw);
    let (changed, split_count, selected) = blend_raw_uv_faces_with_neighbors(&mut dff.raw, &faces);
    if changed == 0 {
        dff.raw = before_raw;
        app.status_message = "Selected DFF face has no blendable UV corners".to_string();
        return false;
    }
    dff.selected_vertices = selected;
    dff.selected_vertex = dff.selected_vertices.iter().next_back().copied();
    dff.dirty = true;
    app.status_message = if split_count == 0 {
        format!("Blended {changed} UV corner(s) on the selected face(s)")
    } else {
        format!(
            "Blended {changed} UV corner(s) on the selected face(s); detached {split_count} shared corner(s)"
        )
    };
    refresh_editing_dff_preview(app);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DffUvQuickTransform {
    Rotate90,
    MirrorX,
    MirrorY,
}

impl DffUvQuickTransform {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Rotate90 => "Rotate UVs 90 degrees",
            Self::MirrorX => "Mirror UVs on X",
            Self::MirrorY => "Mirror UVs on Y",
        }
    }
}

pub(super) fn quick_transform_raw_uv_selection(
    raw: &mut RawMesh,
    selected: &BTreeSet<usize>,
    operation: DffUvQuickTransform,
) -> usize {
    let points = selected
        .iter()
        .filter_map(|index| raw.uvs.get(*index).copied())
        .filter(|uv| uv.u.is_finite() && uv.v.is_finite())
        .collect::<Vec<_>>();
    if points.is_empty() {
        return 0;
    }
    let count = points.len() as f32;
    let center = V2 {
        u: points.iter().map(|uv| uv.u).sum::<f32>() / count,
        v: points.iter().map(|uv| uv.v).sum::<f32>() / count,
    };
    let mut changed = 0;
    for index in selected {
        let Some(uv) = raw.uvs.get_mut(*index) else {
            continue;
        };
        let du = uv.u - center.u;
        let dv = uv.v - center.v;
        match operation {
            // V increases downward in the UV canvas, so this appears as a
            // clockwise quarter-turn to the user.
            DffUvQuickTransform::Rotate90 => {
                uv.u = center.u - dv;
                uv.v = center.v + du;
            }
            DffUvQuickTransform::MirrorX => uv.u = center.u - du,
            DffUvQuickTransform::MirrorY => uv.v = center.v - dv,
        }
        changed += 1;
    }
    changed
}

pub(super) fn quick_transform_dff_uv_selection(
    app: &mut AppState,
    operation: DffUvQuickTransform,
) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.is_empty() {
        app.status_message = "Select UV points to transform".to_string();
        return false;
    }
    begin_dff_uv_edit(dff);
    let changed =
        quick_transform_raw_uv_selection(&mut dff.raw, &dff.uv_editor.selected, operation);
    if changed == 0 {
        dff.uv_editor.before_uvs = None;
        app.status_message = "Selected UV points do not have valid coordinates".to_string();
        return false;
    }
    dff.dirty = true;
    finish_dff_uv_edit(app, operation.label());
    app.status_message = format!("{} ({changed} points)", operation.label());
    true
}

/// Detach selected UVs on the currently exposed faces from faces outside that
/// selection. RenderWare indexes geometry and UVs together, so a UV seam is an
/// exact duplicate of the mesh vertex with only the selected face corners
/// redirected to the copy.
pub(super) fn split_raw_uv_selection(
    raw: &mut RawMesh,
    faces: &BTreeSet<usize>,
    selected: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    let shared = selected
        .iter()
        .copied()
        .filter(|vertex| {
            let used_inside = raw.triangles.iter().enumerate().any(|(face, triangle)| {
                faces.contains(&face)
                    && [triangle.a, triangle.b, triangle.c].contains(&(*vertex as u32))
            });
            let used_outside = raw.triangles.iter().enumerate().any(|(face, triangle)| {
                !faces.contains(&face)
                    && [triangle.a, triangle.b, triangle.c].contains(&(*vertex as u32))
            });
            used_inside && used_outside
        })
        .collect::<Vec<_>>();
    let remap = shared
        .into_iter()
        .map(|old| (old, raw_append_vertex_copy(raw, old)))
        .collect::<BTreeMap<_, _>>();
    for face in faces {
        let Some(triangle) = raw.triangles.get_mut(*face) else {
            continue;
        };
        for corner in [&mut triangle.a, &mut triangle.b, &mut triangle.c] {
            if let Some(new) = remap.get(&(*corner as usize)) {
                *corner = *new as u32;
            }
        }
    }
    selected
        .iter()
        .map(|vertex| remap.get(vertex).copied().unwrap_or(*vertex))
        .collect()
}

pub(super) fn split_dff_uv_selection(app: &mut AppState) -> bool {
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.is_empty() {
        app.status_message = "Select UV points to split".to_string();
        return false;
    }
    let faces = dff_uv_selected_face_indices(dff);
    let old_vertex_count = dff.raw.vertices.len();
    dff.uv_editor.selected = split_raw_uv_selection(&mut dff.raw, &faces, &dff.uv_editor.selected);
    let split_count = dff.raw.vertices.len() - old_vertex_count;
    if split_count == 0 {
        app.status_message =
            "Selected UV points are already separate from surrounding faces".to_string();
        return false;
    }
    dff.uv_editor.hovered = None;
    dff.dirty = true;
    commit_editing_history(app, "Split UVs", before);
    refresh_editing_dff_preview(app);
    app.status_message = format!("Split {split_count} UV point(s) from surrounding faces");
    true
}

pub(super) fn dff_uv_point_segment_distance(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let denominator = ab.length_squared();
    if denominator <= f32::EPSILON {
        return point.distance(a);
    }
    let t = ((point - a).dot(ab) / denominator).clamp(0.0, 1.0);
    point.distance(a + ab * t)
}

pub(super) fn dff_uv_point_in_triangle(point: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let sign =
        |p: Vec2, v1: Vec2, v2: Vec2| (p.x - v2.x) * (v1.y - v2.y) - (v1.x - v2.x) * (p.y - v2.y);
    let d1 = sign(point, a, b);
    let d2 = sign(point, b, c);
    let d3 = sign(point, c, a);
    let has_negative = d1 < -0.001 || d2 < -0.001 || d3 < -0.001;
    let has_positive = d1 > 0.001 || d2 > 0.001 || d3 > 0.001;
    !has_negative || !has_positive
}

pub(super) fn dff_uv_component_at(
    dff: &EditingDffState,
    view: Rect,
    mouse: Vec2,
) -> Option<BTreeSet<usize>> {
    let mut closest_edge = None::<(f32, [usize; 2])>;
    let mut containing_face = None::<[usize; 3]>;
    for face in dff_uv_selected_face_indices(dff) {
        let Some(triangle) = dff.raw.triangles.get(face) else {
            continue;
        };
        let indices = [
            triangle.a as usize,
            triangle.b as usize,
            triangle.c as usize,
        ];
        let Some(points) = indices
            .map(|index| dff.raw.uvs.get(index).copied())
            .into_iter()
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if points
            .iter()
            .any(|uv| !uv.u.is_finite() || !uv.v.is_finite())
        {
            continue;
        }
        let screen = [
            dff_uv_to_screen(view, &dff.uv_editor, points[0]),
            dff_uv_to_screen(view, &dff.uv_editor, points[1]),
            dff_uv_to_screen(view, &dff.uv_editor, points[2]),
        ];
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let distance = dff_uv_point_segment_distance(mouse, screen[a], screen[b]);
            if distance <= 7.0 && closest_edge.is_none_or(|(closest, _)| distance < closest) {
                closest_edge = Some((distance, [indices[a], indices[b]]));
            }
        }
        if containing_face.is_none()
            && dff_uv_point_in_triangle(mouse, screen[0], screen[1], screen[2])
        {
            containing_face = Some(indices);
        }
    }
    closest_edge
        .map(|(_, indices)| indices.into_iter().collect())
        .or_else(|| containing_face.map(|indices| indices.into_iter().collect()))
}

pub(super) fn nudge_dff_uv_selection(app: &mut AppState, du: f32, dv: f32) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.uv_editor.selected.is_empty() {
        app.status_message = "Select UV points before nudging".to_string();
        return false;
    }
    begin_dff_uv_edit(dff);
    let mut changed = 0usize;
    for index in &dff.uv_editor.selected {
        if let Some(uv) = dff.raw.uvs.get_mut(*index) {
            uv.u += du;
            uv.v += dv;
            changed += 1;
        }
    }
    dff.dirty = true;
    finish_dff_uv_edit(app, "Nudge UVs");
    app.status_message = format!("Nudged {changed} UV point(s)");
    true
}

pub(super) fn handle_dff_uv_editor(app: &mut AppState, mouse: Vec2) -> bool {
    let is_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.uv_editor.open
    );
    if !is_open {
        return false;
    }
    let (panel, splitter, view) = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => (
            dff_uv_editor_panel_rect(&dff.uv_editor),
            dff_uv_editor_splitter_rect(&dff.uv_editor),
            dff_uv_editor_view_rect(&dff.uv_editor),
        ),
        _ => return false,
    };
    let center = editing_center_rect();
    let preview = editing_preview_rect(app);
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);

    if is_mouse_button_pressed(MouseButton::Left)
        || is_mouse_button_pressed(MouseButton::Right)
        || is_mouse_button_pressed(MouseButton::Middle)
    {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            if preview.contains(mouse) {
                dff.uv_editor.viewport_keyboard_focus = true;
            } else if panel.contains(mouse) || splitter.contains(mouse) {
                dff.uv_editor.viewport_keyboard_focus = false;
            }
        }
    }

    let resizing = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.uv_editor.resizing_split
    );
    if is_mouse_button_pressed(MouseButton::Left) && splitter.contains(mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.uv_editor.resizing_split = true;
            dff.uv_editor.menu = None;
        }
        return true;
    }
    if resizing {
        if is_mouse_button_down(MouseButton::Left) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.split_fraction =
                    ((center.y + center.h - mouse.y) / center.h.max(1.0)).clamp(0.0, 1.0);
            }
        }
        if is_mouse_button_released(MouseButton::Left) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.resizing_split = false;
            }
        }
        return true;
    }

    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        let visible = dff_uv_selected_face_vertices(dff);
        dff.uv_editor
            .selected
            .retain(|vertex| visible.contains(vertex));
        if dff
            .uv_editor
            .hovered
            .is_some_and(|vertex| !visible.contains(&vertex))
        {
            dff.uv_editor.hovered = None;
        }
    }

    let editor = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => &dff.uv_editor,
        _ => return false,
    };
    let close = dff_uv_editor_toolbar_rect(editor, 0);
    let menu_buttons = [
        (DffUvMenu::Select, dff_uv_editor_toolbar_rect(editor, 1)),
        (DffUvMenu::View, dff_uv_editor_toolbar_rect(editor, 2)),
        (DffUvMenu::Snap, dff_uv_editor_toolbar_rect(editor, 3)),
        (DffUvMenu::Align, dff_uv_editor_toolbar_rect(editor, 4)),
        (DffUvMenu::Display, dff_uv_editor_toolbar_rect(editor, 5)),
    ];

    if is_mouse_button_pressed(MouseButton::Left) {
        if close.contains(mouse) {
            cancel_dff_uv_edit(app);
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.open = false;
            }
            return true;
        }
        if let Some((menu, _)) = menu_buttons.iter().find(|(_, rect)| rect.contains(mouse)) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.menu = (dff.uv_editor.menu != Some(*menu)).then_some(*menu);
            }
            return true;
        }

        let open_menu = app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => dff.uv_editor.menu,
            _ => None,
        });
        if let Some(menu) = open_menu {
            let button = menu_buttons
                .iter()
                .find(|(candidate, _)| *candidate == menu)
                .map(|(_, rect)| *rect)
                .unwrap();
            let item_count = match menu {
                DffUvMenu::Select => 3,
                DffUvMenu::View => 3,
                DffUvMenu::Snap => 4,
                DffUvMenu::Align => 8,
                DffUvMenu::Display => 3,
            };
            let popup = dff_uv_editor_menu_rect(button, item_count);
            let item = (0..item_count)
                .find(|index| dff_uv_editor_menu_item_rect(popup, *index).contains(mouse));
            if let Some(item) = item {
                match (menu, item) {
                    (DffUvMenu::Select, 0) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.selected = dff_uv_selected_face_vertices(dff);
                        }
                    }
                    (DffUvMenu::Select, 1) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.selected.clear();
                        }
                    }
                    (DffUvMenu::Select, 2) => {
                        split_dff_uv_selection(app);
                    }
                    (DffUvMenu::View, 0) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            fit_dff_uv_editor_view(dff, view);
                        }
                    }
                    (DffUvMenu::View, 1 | 2) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            zoom_dff_uv_editor(
                                &mut dff.uv_editor,
                                view,
                                view.center(),
                                if item == 1 { 1.25 } else { 0.8 },
                            );
                        }
                    }
                    (DffUvMenu::Snap, 0) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.snap_grid = !dff.uv_editor.snap_grid;
                        }
                    }
                    (DffUvMenu::Snap, 1) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.snap_vertices = !dff.uv_editor.snap_vertices;
                        }
                    }
                    (DffUvMenu::Snap, 2 | 3) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.grid_step = if item == 2 {
                                (dff.uv_editor.grid_step * 0.5).max(1.0 / 1024.0)
                            } else {
                                (dff.uv_editor.grid_step * 2.0).min(1.0)
                            };
                            app.status_message =
                                format!("UV snap increment: {:.5}", dff.uv_editor.grid_step);
                        }
                    }
                    (DffUvMenu::Align, 0) => {
                        align_dff_uv_selection(app, DffUvAlignEdge::Left);
                    }
                    (DffUvMenu::Align, 1) => {
                        align_dff_uv_selection(app, DffUvAlignEdge::Right);
                    }
                    (DffUvMenu::Align, 2) => {
                        align_dff_uv_selection(app, DffUvAlignEdge::Top);
                    }
                    (DffUvMenu::Align, 3) => {
                        align_dff_uv_selection(app, DffUvAlignEdge::Bottom);
                    }
                    (DffUvMenu::Align, 4) => {
                        quick_transform_dff_uv_selection(app, DffUvQuickTransform::Rotate90);
                    }
                    (DffUvMenu::Align, 5) => {
                        quick_transform_dff_uv_selection(app, DffUvQuickTransform::MirrorX);
                    }
                    (DffUvMenu::Align, 6) => {
                        quick_transform_dff_uv_selection(app, DffUvQuickTransform::MirrorY);
                    }
                    (DffUvMenu::Align, 7) => {
                        blend_dff_uv_selection_with_neighbors(app);
                    }
                    (DffUvMenu::Display, 0) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.repeat_texture = !dff.uv_editor.repeat_texture;
                        }
                    }
                    (DffUvMenu::Display, 1) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.show_material_outlines =
                                !dff.uv_editor.show_material_outlines;
                        }
                    }
                    (DffUvMenu::Display, 2) => {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            dff.uv_editor.show_material_selection_outlines =
                                !dff.uv_editor.show_material_selection_outlines;
                        }
                    }
                    _ => {}
                }
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.uv_editor.menu = None;
                }
                return true;
            }
            if popup.contains(mouse) {
                return true;
            }
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.menu = None;
            }
        }
    }

    let viewport_keyboard_focus = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.uv_editor.viewport_keyboard_focus
    );
    let transform_active = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.uv_editor.transform.is_some()
    );

    if !viewport_keyboard_focus && is_key_pressed(KeyCode::Escape) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && dff.uv_editor.menu.take().is_some()
        {
            return true;
        }
        if transform_active {
            cancel_dff_uv_edit(app);
        } else if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && dff.uv_editor.box_start.take().is_some()
        {
            app.status_message = "Cancelled UV box select".to_string();
        } else if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.uv_editor.open = false;
        }
        return true;
    }

    if transform_active {
        if is_mouse_button_pressed(MouseButton::Right) {
            cancel_dff_uv_edit(app);
            return true;
        }
        if is_key_pressed(KeyCode::X) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                && let Some(transform) = dff.uv_editor.transform.as_mut()
            {
                transform.axis = DffUvAxis::U;
                app.status_message = "UV transform constrained to X".to_string();
            }
        }
        if is_key_pressed(KeyCode::Y) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                && let Some(transform) = dff.uv_editor.transform.as_mut()
            {
                transform.axis = DffUvAxis::V;
                app.status_message = "UV transform constrained to Y".to_string();
            }
        }
        let scale_transform_active = matches!(
            app.editing.asset.as_ref(),
            Some(EditingAsset::Dff(dff))
                if dff.uv_editor.transform.as_ref().is_some_and(|transform| {
                    transform.mode == DffUvTransformMode::Scale
                })
        );
        if scale_transform_active {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                && let Some(transform) = dff.uv_editor.transform.as_mut()
            {
                while let Some(ch) = get_char_pressed() {
                    append_dff_uv_numeric_char(&mut transform.numeric_input, ch);
                }
                if is_key_pressed(KeyCode::Backspace) {
                    transform.numeric_input.pop();
                }
                if !transform.numeric_input.is_empty() {
                    let axis = match transform.axis {
                        DffUvAxis::Free => "XY",
                        DffUvAxis::U => "X",
                        DffUvAxis::V => "Y",
                    };
                    app.status_message = format!(
                        "Scale {axis}: {}× · Enter to confirm",
                        transform.numeric_input
                    );
                }
            }
        }

        let mut preview_changed = false;
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && let Some(transform) = dff.uv_editor.transform.clone()
        {
            let (_, view_scale) = dff_uv_editor_transform(view, &dff.uv_editor);
            let delta = (mouse - transform.start_mouse) / view_scale;
            let center_uv = if transform.start_uvs.is_empty() {
                V2::default()
            } else {
                let count = transform.start_uvs.len() as f32;
                V2 {
                    u: transform.start_uvs.iter().map(|(_, uv)| uv.u).sum::<f32>() / count,
                    v: transform.start_uvs.iter().map(|(_, uv)| uv.v).sum::<f32>() / count,
                }
            };
            let center_screen = dff_uv_to_screen(view, &dff.uv_editor, center_uv);
            let start_vector = transform.start_mouse - center_screen;
            let current_vector = mouse - center_screen;
            let mouse_scale_factor = if start_vector.length() > 2.0 {
                (current_vector.length() / start_vector.length()).max(0.001)
            } else {
                (1.0 + delta.x + delta.y).max(0.001)
            };
            let scale_factor = if transform.numeric_input.is_empty() {
                mouse_scale_factor
            } else {
                dff_uv_scale_multiplier(&transform.numeric_input).unwrap_or(1.0)
            };
            let mut rotation_angle =
                current_vector.y.atan2(current_vector.x) - start_vector.y.atan2(start_vector.x);
            if ctrl {
                let increment = 15.0_f32.to_radians();
                rotation_angle = (rotation_angle / increment).round() * increment;
            }
            for (index, start) in &transform.start_uvs {
                let Some(uv) = dff.raw.uvs.get_mut(*index) else {
                    continue;
                };
                match transform.mode {
                    DffUvTransformMode::Grab => {
                        uv.u = start.u
                            + if transform.axis == DffUvAxis::V {
                                0.0
                            } else {
                                delta.x
                            };
                        uv.v = start.v
                            + if transform.axis == DffUvAxis::U {
                                0.0
                            } else {
                                delta.y
                            };
                    }
                    DffUvTransformMode::Scale => {
                        *uv = scale_dff_uv_from_center(
                            *start,
                            center_uv,
                            scale_factor,
                            transform.axis,
                        );
                    }
                    DffUvTransformMode::Rotate => {
                        let (sin, cos) = rotation_angle.sin_cos();
                        let du = start.u - center_uv.u;
                        let dv = start.v - center_uv.v;
                        uv.u = center_uv.u + du * cos - dv * sin;
                        uv.v = center_uv.v + du * sin + dv * cos;
                    }
                }
                if dff.uv_editor.snap_grid {
                    let step = dff.uv_editor.grid_step.max(1.0 / 1024.0);
                    if transform.axis != DffUvAxis::V {
                        uv.u = (uv.u / step).round() * step;
                    }
                    if transform.axis != DffUvAxis::U {
                        uv.v = (uv.v / step).round() * step;
                    }
                }
            }
            if dff.uv_editor.snap_vertices && transform.mode == DffUvTransformMode::Grab {
                let visible_vertices = dff_uv_selected_face_vertices(dff);
                let candidates = visible_vertices
                    .difference(&dff.uv_editor.selected)
                    .filter_map(|index| dff.raw.uvs.get(*index).copied())
                    .collect::<Vec<_>>();
                for (index, _) in &transform.start_uvs {
                    let Some(current) = dff.raw.uvs.get(*index).copied() else {
                        continue;
                    };
                    if let Some(target) = candidates.iter().copied().min_by(|a, b| {
                        let da = (a.u - current.u).powi(2) + (a.v - current.v).powi(2);
                        let db = (b.u - current.u).powi(2) + (b.v - current.v).powi(2);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    }) && vec2(
                        (target.u - current.u) * view_scale.x,
                        (target.v - current.v) * view_scale.y,
                    )
                    .length()
                        <= 10.0
                        && let Some(uv) = dff.raw.uvs.get_mut(*index)
                    {
                        *uv = target;
                    }
                }
            }
            let moved = transform.start_uvs.iter().any(|(index, start)| {
                dff.raw.uvs.get(*index).is_some_and(|uv| {
                    (uv.u - start.u).abs() > 1e-6 || (uv.v - start.v).abs() > 1e-6
                })
            });
            if moved {
                dff.dirty = true;
                preview_changed = true;
            }
        }
        if preview_changed {
            refresh_editing_dff_preview(app);
        }
        let uvs_changed = match app.editing.asset.as_ref() {
            Some(EditingAsset::Dff(dff)) => dff.uv_editor.transform.as_ref().is_some_and(|t| {
                t.start_uvs.iter().any(|(index, start)| {
                    dff.raw.uvs.get(*index).is_some_and(|uv| {
                        (uv.u - start.u).abs() > 1e-6 || (uv.v - start.v).abs() > 1e-6
                    })
                })
            }),
            _ => false,
        };
        if is_key_pressed(KeyCode::Enter) || is_mouse_button_pressed(MouseButton::Left) {
            if uvs_changed {
                finish_dff_uv_edit(app, "Transform UVs");
            } else {
                cancel_dff_uv_edit(app);
            }
            return true;
        }
        if is_mouse_button_released(MouseButton::Left) {
            if !uvs_changed {
                cancel_dff_uv_edit(app);
                return true;
            }
            let label = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => match dff
                    .uv_editor
                    .transform
                    .as_ref()
                    .map(|transform| transform.mode)
                {
                    Some(DffUvTransformMode::Rotate) => "Rotate UVs",
                    Some(DffUvTransformMode::Scale) => "Scale UVs",
                    _ => "Move UVs",
                },
                _ => "Transform UVs",
            };
            finish_dff_uv_edit(app, label);
            return true;
        }
        // An active transform owns keyboard input even if the cursor leaves
        // the UV panel, so numeric keys cannot fall through to global modes.
        return true;
    }

    if !viewport_keyboard_focus {
        if !ctrl && !alt && is_key_pressed(KeyCode::A) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                if shift {
                    dff.uv_editor.selected.clear();
                } else {
                    dff.uv_editor.selected = dff_uv_selected_face_vertices(dff);
                }
            }
            return true;
        }
        if alt && is_key_pressed(KeyCode::A) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.selected.clear();
            }
            return true;
        }
        if shift && is_key_pressed(KeyCode::Tab) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.snap_grid = !dff.uv_editor.snap_grid;
                app.status_message = if dff.uv_editor.snap_grid {
                    "UV grid snapping enabled"
                } else {
                    "UV grid snapping disabled"
                }
                .to_string();
            }
            return true;
        }
        if is_key_pressed(KeyCode::LeftBracket) || is_key_pressed(KeyCode::RightBracket) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                if is_key_pressed(KeyCode::LeftBracket) {
                    dff.uv_editor.grid_step = (dff.uv_editor.grid_step * 0.5).max(1.0 / 1024.0);
                } else {
                    dff.uv_editor.grid_step = (dff.uv_editor.grid_step * 2.0).min(1.0);
                }
                app.status_message = format!("UV snap increment: {:.5}", dff.uv_editor.grid_step);
            }
            return true;
        }
        if is_key_pressed(KeyCode::Home) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                fit_dff_uv_editor_view(dff, view);
            }
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::L) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                let mut seeds = BTreeSet::new();
                if let Some(hovered) = dff.uv_editor.hovered {
                    seeds.insert(hovered);
                } else {
                    seeds = dff.uv_editor.selected.clone();
                }
                let linked = dff_uv_linked_vertices(dff, &seeds);
                if linked.is_empty() {
                    app.status_message =
                        "Hover or select a UV point before selecting an island".to_string();
                } else if shift {
                    dff.uv_editor.selected = dff
                        .uv_editor
                        .selected
                        .difference(&linked)
                        .copied()
                        .collect();
                    app.status_message = format!("Deselected {} linked UV point(s)", linked.len());
                } else {
                    dff.uv_editor.selected.extend(linked.iter().copied());
                    app.status_message = format!("Selected {} linked UV point(s)", linked.len());
                }
            }
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::M) {
            merge_dff_uv_selection(app);
            return true;
        }
        if !ctrl
            && !alt
            && dff_uv_split_shortcut_available(false)
            && is_key_pressed(KeyCode::Y)
        {
            split_dff_uv_selection(app);
            return true;
        }
        let arrow_delta = if is_key_pressed(KeyCode::Left) {
            Some((-1.0, 0.0))
        } else if is_key_pressed(KeyCode::Right) {
            Some((1.0, 0.0))
        } else if is_key_pressed(KeyCode::Up) {
            Some((0.0, -1.0))
        } else if is_key_pressed(KeyCode::Down) {
            Some((0.0, 1.0))
        } else {
            None
        };
        if let Some((u_direction, v_direction)) = arrow_delta {
            let step = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) if dff.uv_editor.snap_grid => dff.uv_editor.grid_step,
                _ => 0.01,
            } * if shift { 10.0 } else { 1.0 };
            nudge_dff_uv_selection(app, u_direction * step, v_direction * step);
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::B) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_editor.box_start = Some(mouse);
            }
            app.status_message = "UV box select: drag, then release left mouse".to_string();
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::G) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                start_dff_uv_transform(dff, DffUvTransformMode::Grab, mouse);
            }
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::S) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                start_dff_uv_transform(dff, DffUvTransformMode::Scale, mouse);
            }
            return true;
        }
        if !ctrl && !alt && is_key_pressed(KeyCode::R) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                start_dff_uv_transform(dff, DffUvTransformMode::Rotate, mouse);
            }
            return true;
        }
    }

    let (_, wheel_y) = safe_mouse_wheel();
    if view.contains(mouse) && wheel_y.abs() > f32::EPSILON {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            zoom_dff_uv_editor(&mut dff.uv_editor, view, mouse, 1.15_f32.powf(wheel_y));
        }
        return true;
    }

    if view.contains(mouse) && is_mouse_button_pressed(MouseButton::Middle) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.uv_editor.panning = true;
            dff.uv_editor.pan_last = mouse;
        }
        return true;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        if dff.uv_editor.panning && is_mouse_button_down(MouseButton::Middle) {
            dff.uv_editor.pan += mouse - dff.uv_editor.pan_last;
            dff.uv_editor.pan_last = mouse;
            return true;
        }
        if is_mouse_button_released(MouseButton::Middle) {
            dff.uv_editor.panning = false;
        }
    }

    let gizmo_hit = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff) if view.contains(mouse) => dff_uv_selection_center_screen(dff, view)
            .and_then(|center| dff_uv_gizmo_hit(center, mouse)),
        _ => None,
    });
    if is_mouse_button_pressed(MouseButton::Left)
        && let Some(hit) = gizmo_hit
    {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            let (mode, axis, label) = match hit {
                DffUvGizmoHit::MoveFree => (DffUvTransformMode::Grab, DffUvAxis::Free, "Move UVs"),
                DffUvGizmoHit::MoveU => (DffUvTransformMode::Grab, DffUvAxis::U, "Move UVs on X"),
                DffUvGizmoHit::MoveV => (DffUvTransformMode::Grab, DffUvAxis::V, "Move UVs on Y"),
                DffUvGizmoHit::Rotate => {
                    (DffUvTransformMode::Rotate, DffUvAxis::Free, "Rotate UVs")
                }
            };
            start_dff_uv_transform_on_axis(dff, mode, axis, mouse);
            app.status_message = label.to_string();
        }
        return true;
    }

    let hovered = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff) if view.contains(mouse) => dff_uv_selected_face_vertices(dff)
            .into_iter()
            .filter_map(|index| {
                let point = dff.raw.uvs.get(index).copied()?;
                if !point.u.is_finite() || !point.v.is_finite() {
                    return None;
                }
                let distance = dff_uv_to_screen(view, &dff.uv_editor, point).distance(mouse);
                (distance <= 9.0).then_some((index, distance))
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(index, _)| index),
        _ => None,
    });
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        dff.uv_editor.hovered = hovered;
    }
    let hovered_component = if hovered.is_none() && view.contains(mouse) {
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => dff_uv_component_at(dff, view, mouse),
            _ => None,
        })
    } else {
        None
    };

    if view.contains(mouse) && is_mouse_button_pressed(MouseButton::Left) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && dff.uv_editor.box_start.is_some()
        {
            dff.uv_editor.box_start = Some(mouse);
            return true;
        }
        if let Some(index) = hovered {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                let hovered_point = dff.raw.uvs.get(index).copied();
                let stacked = hovered_point
                    .map(|point| dff_uv_to_screen(view, &dff.uv_editor, point))
                    .map(|screen_point| {
                        dff_uv_selected_face_vertices(dff)
                            .into_iter()
                            .filter(|candidate| {
                                dff.raw.uvs.get(*candidate).is_some_and(|uv| {
                                    dff_uv_to_screen(view, &dff.uv_editor, *uv)
                                        .distance(screen_point)
                                        <= 1.5
                                })
                            })
                            .collect::<BTreeSet<_>>()
                    })
                    .filter(|vertices| !vertices.is_empty())
                    .unwrap_or_else(|| BTreeSet::from([index]));
                if shift {
                    if stacked
                        .iter()
                        .all(|vertex| dff.uv_editor.selected.contains(vertex))
                    {
                        for vertex in stacked {
                            dff.uv_editor.selected.remove(&vertex);
                        }
                    } else {
                        dff.uv_editor.selected.extend(stacked);
                    }
                } else {
                    if !stacked
                        .iter()
                        .all(|vertex| dff.uv_editor.selected.contains(vertex))
                    {
                        dff.uv_editor.selected.clear();
                        dff.uv_editor.selected.extend(stacked);
                    }
                    start_dff_uv_transform(dff, DffUvTransformMode::Grab, mouse);
                }
            }
        } else if let Some(component) = hovered_component {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                if shift {
                    if component
                        .iter()
                        .all(|vertex| dff.uv_editor.selected.contains(vertex))
                    {
                        for vertex in component {
                            dff.uv_editor.selected.remove(&vertex);
                        }
                    } else {
                        dff.uv_editor.selected.extend(component);
                    }
                } else {
                    if !component
                        .iter()
                        .all(|vertex| dff.uv_editor.selected.contains(vertex))
                    {
                        dff.uv_editor.selected.clear();
                        dff.uv_editor.selected.extend(component);
                    }
                    start_dff_uv_transform(dff, DffUvTransformMode::Grab, mouse);
                }
            }
        } else if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.uv_editor.box_start = Some(mouse);
            if !shift {
                dff.uv_editor.selected.clear();
                app.status_message = "Deselected UV selection".to_string();
            }
        }
        return true;
    }
    let box_start = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff) => dff.uv_editor.box_start,
        _ => None,
    });
    if let Some(start) = box_start
        && is_mouse_button_released(MouseButton::Left)
    {
        let box_rect = Rect::new(
            start.x.min(mouse.x),
            start.y.min(mouse.y),
            (start.x - mouse.x).abs(),
            (start.y - mouse.y).abs(),
        );
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            for index in dff_uv_selected_face_vertices(dff) {
                if let Some(uv) = dff.raw.uvs.get(index).copied()
                    && box_rect.contains(dff_uv_to_screen(view, &dff.uv_editor, uv))
                {
                    dff.uv_editor.selected.insert(index);
                }
            }
            dff.uv_editor.box_start = None;
        }
        return true;
    }
    panel.contains(mouse) || splitter.contains(mouse)
}

pub(crate) fn refresh_editing_img_paths(app: &mut AppState) {
    let selected = app
        .editing
        .img_paths
        .get(app.editing.selected_img_path)
        .cloned();
    app.editing.img_paths = collect_resource_img_files(&app.root);
    app.editing.img_paths.sort();
    if let Some(selected) = selected {
        if let Some(idx) = app
            .editing
            .img_paths
            .iter()
            .position(|path| *path == selected)
        {
            app.editing.selected_img_path = idx;
        }
    }
    app.editing.selected_img_path = app
        .editing
        .selected_img_path
        .min(app.editing.img_paths.len().saturating_sub(1));
}

pub(super) fn editing_archive_picker_label(app: &AppState) -> String {
    let Some(path) = app
        .editing
        .img_path
        .as_ref()
        .or_else(|| app.editing.img_paths.get(app.editing.selected_img_path))
    else {
        return "Choose project IMG".to_string();
    };
    path.strip_prefix(&app.root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

pub(super) fn draw_editing_archive_picker(app: &AppState) {
    let picker = editing_archive_picker_rect();
    let hovered = picker.contains(mouse_position().into());
    draw_rrect_bordered(
        picker.x,
        picker.y,
        picker.w,
        picker.h,
        7.0,
        1.0,
        ui_input_bg(),
        if app.editing.archive_picker_open || hovered {
            ui_accent()
        } else {
            ui_border()
        },
    );
    ui_text(
        &app.ui_font,
        &ellipsize_width(&editing_archive_picker_label(app), 16, picker.w - 30.0),
        picker.x + 10.0,
        picker.y + 20.0,
        WHITE,
    );
    ui_text(
        &app.ui_font,
        if app.editing.archive_picker_open {
            "^"
        } else {
            "v"
        },
        picker.x + picker.w - 20.0,
        picker.y + 20.0,
        ui_dim(),
    );

    if !app.editing.archive_picker_open {
        return;
    }
    for row in 0..editing_archive_picker_visible_rows(app) {
        let option = editing_archive_picker_option_rect(row);
        let selected = app.editing.img_paths.get(row) == app.editing.img_path.as_ref();
        let bg = if selected {
            ui_accent_soft()
        } else if option.contains(mouse_position().into()) {
            ui_surface_hover()
        } else {
            ui_surface()
        };
        draw_rrect_bordered(
            option.x,
            option.y,
            option.w,
            option.h,
            6.0,
            1.0,
            bg,
            ui_border(),
        );
        if let Some(path) = app.editing.img_paths.get(row) {
            let label = path
                .strip_prefix(&app.root)
                .unwrap_or(path)
                .to_string_lossy();
            ui_text(
                &app.ui_font,
                &ellipsize_width(&label, 16, option.w - 20.0),
                option.x + 10.0,
                option.y + 19.0,
                if selected { LIGHTGRAY } else { WHITE },
            );
        }
    }
    if let Some(option) = editing_archive_picker_browse_rect(app) {
        let hovered = option.contains(mouse_position().into());
        draw_rrect_bordered(
            option.x,
            option.y,
            option.w,
            option.h,
            6.0,
            1.0,
            if hovered {
                ui_surface_hover()
            } else {
                ui_surface()
            },
            ui_border(),
        );
        ui_text(
            &app.ui_font,
            "Browse all project archives…",
            option.x + 10.0,
            option.y + 19.0,
            ui_dim(),
        );
    }
}

pub(super) fn handle_editing_archive_picker(app: &mut AppState, mouse: Vec2) -> bool {
    let left_pressed = is_mouse_button_pressed(MouseButton::Left);
    let dismiss_pressed = left_pressed
        || is_mouse_button_pressed(MouseButton::Right)
        || is_mouse_button_pressed(MouseButton::Middle);
    if app.editing.archive_picker_open {
        // This handler runs every frame, not just on click frames. Keep the
        // popup open while the pointer travels from the button to an option,
        // and claim the interaction so controls underneath cannot activate.
        if !dismiss_pressed {
            return true;
        }
        if left_pressed {
            for row in 0..editing_archive_picker_visible_rows(app) {
                if editing_archive_picker_option_rect(row).contains(mouse) {
                    let path = app.editing.img_paths[row].clone();
                    app.editing.selected_img_path = row;
                    app.editing.archive_picker_open = false;
                    open_editing_img(app, path);
                    return true;
                }
            }
            if editing_archive_picker_browse_rect(app).is_some_and(|rect| rect.contains(mouse)) {
                app.editing.archive_picker_open = false;
                open_external_editing_img_picker(app);
                return true;
            }
        }
        // Any click that did not choose an option is a click-away dismissal.
        // Consume it so the control underneath is not activated as the popup
        // closes.
        app.editing.archive_picker_open = false;
        return true;
    }
    if left_pressed && editing_archive_picker_rect().contains(mouse) {
        app.editing.archive_picker_open = true;
        return true;
    }
    false
}

pub(crate) fn load_editing_img_rows(path: &Path) -> Result<Vec<EditingImgRow>, String> {
    let rows: Vec<EditingImgRow> = parse_img(path)
        .into_iter()
        .map(|entry| {
            let bytes = read_img_entry(&entry);
            let logical_size = replacement_entry_len(&entry.name, &bytes);
            EditingImgRow {
                entry,
                logical_size,
            }
        })
        .collect();
    if rows.is_empty()
        && fs::read(path)
            .map(|bytes| !bytes.starts_with(b"VER2"))
            .unwrap_or(true)
    {
        Err(format!(
            "{} is not a supported VER2 IMG archive",
            path.display()
        ))
    } else {
        Ok(rows)
    }
}

pub(crate) fn request_discard_editing_context(
    app: &mut AppState,
    action: ConfirmAction,
    target: &str,
) -> bool {
    if !editing_dirty(app) {
        return false;
    }
    app.confirm_dialog = Some(ConfirmDialog {
        action,
        title: "Unsaved Editing Changes".to_string(),
        body: format!("Discard unsaved Editing changes before opening {target}?"),
        detail:
            "This includes unstaged mesh edits and staged archive add, replace, or delete operations."
                .to_string(),
        primary_label: "Discard and Open".to_string(),
        secondary_label: None,
        secondary_action: None,
    });
    true
}

pub(super) fn request_discard_active_editing_asset(
    app: &mut AppState,
    action: ConfirmAction,
    target: &str,
) -> bool {
    let active_name = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) if editing_dff_dirty(dff) => Some(dff.name.as_str()),
        Some(EditingAsset::Col(col)) if col.dirty => Some(col.name.as_str()),
        _ => None,
    };
    let Some(active_name) = active_name else {
        return false;
    };
    app.confirm_dialog = Some(ConfirmDialog {
        action,
        title: "Unstaged Editing Changes".to_string(),
        body: format!("Discard unstaged changes to {active_name} and open {target}?"),
        detail: "Other staged archive add, replace, and delete operations will be retained."
            .to_string(),
        primary_label: "Discard and Open".to_string(),
        secondary_label: None,
        secondary_action: None,
    });
    true
}

pub(crate) fn open_editing_img(app: &mut AppState, path: PathBuf) {
    // Selecting the archive that is already open must be a no-op. Apart from
    // avoiding needless disk work, this prevents an incidental repeated
    // request (for example from the archive picker) from presenting a discard
    // prompt for edits that belong to that same archive.
    if app
        .editing
        .img_path
        .as_deref()
        .is_some_and(|current| same_resource_path(current, &path))
    {
        app.editing.archive_picker_open = false;
        return;
    }
    let target = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("another IMG")
        .to_string();
    if request_discard_editing_context(app, ConfirmAction::OpenEditingFile(path.clone()), &target) {
        return;
    }
    open_editing_img_unchecked(app, path);
}

pub(crate) fn open_editing_img_unchecked(app: &mut AppState, path: PathBuf) {
    let rows = match load_editing_img_rows(&path) {
        Ok(rows) => rows,
        Err(err) => {
            app.editing.message = err;
            app.status_message = app.editing.message.clone();
            return;
        }
    };
    app.editing.img_path = Some(path.clone());
    if let Some(index) = app
        .editing
        .img_paths
        .iter()
        .position(|candidate| candidate == &path)
    {
        app.editing.selected_img_path = index;
    }
    app.editing.rows = rows;
    app.editing.selected_row = 0;
    app.editing.scroll = 0.0;
    app.editing.modified_entries.clear();
    app.editing.deleted_entries.clear();
    app.editing.added_entries.clear();
    app.editing.asset = None;
    clear_editing_history(app);
    app.editing.message = format!("Opened {}", path.display());
    app.status_message = app.editing.message.clone();
}
