use super::*;

#[cfg(test)]
pub(super) fn shift_raw_mesh_pivot(raw: &mut RawMesh, pivot: V3) {
    transform_raw_mesh_pivot(
        raw,
        DffFreeformPivot {
            position: pivot,
            rotation: V3::default(),
        },
    );
}

pub(super) fn compensated_dff_pivot_placement(
    placement: &Placement,
    pivot: DffFreeformPivot,
) -> (V3, V3) {
    let position = placement_matrix(placement).transform_point3(to_mq(pivot.position));
    let rotation = matrix_rotation_degrees(
        placement_rotation_matrix(placement) * dff_pivot_rotation_matrix(pivot.rotation),
    );
    (from_mq(position), rotation)
}

pub(super) fn dff_component_face_range(
    raw: &RawMesh,
    index: usize,
) -> Option<std::ops::Range<usize>> {
    let component = raw.components.get(index)?;
    let start = component.tri_start.min(raw.triangles.len());
    let end = component.tri_end.min(raw.triangles.len());
    (start < end).then_some(start..end)
}

pub(super) fn selected_dff_internal_component(dff: &EditingDffState) -> Option<usize> {
    selected_vehicle_component_index(dff).or_else(|| {
        (dff.selected_internal_component < dff.raw.components.len())
            .then_some(dff.selected_internal_component)
    })
}

pub(super) fn dff_internal_component_pivot(raw: &RawMesh, index: usize) -> Option<V3> {
    let range = dff_component_face_range(raw, index)?;
    let vertices = raw.triangles[range]
        .iter()
        .flat_map(|triangle| [triangle.a, triangle.b, triangle.c])
        .filter_map(|vertex| raw.vertices.get(vertex as usize).copied())
        .collect::<Vec<_>>();
    (!vertices.is_empty()).then(|| {
        let bounds = bounds_from_vertices(&vertices);
        from_mq((bounds.min + bounds.max) * 0.5)
    })
}

pub(super) fn ensure_dff_internal_component_frame(
    dff: &mut EditingDffState,
    index: usize,
) -> Option<usize> {
    if let Some(frame) = dff
        .raw
        .components
        .get(index)
        .and_then(|component| component.frame_index)
        .filter(|frame| *frame < dff.raw.frames.len())
    {
        return Some(frame);
    }
    let root = ensure_vehicle_root_frame(dff);
    let component = dff.raw.components.get(index)?;
    let name = if component.name.trim().is_empty() {
        format!("element_{:02}", index + 1)
    } else {
        component.name.clone()
    };
    let pivot = dff_internal_component_pivot(&dff.raw, index).unwrap_or_default();
    dff.raw
        .frames
        .push(identity_vehicle_frame(name, root as i32, pivot));
    let frame = dff.raw.frames.len() - 1;
    dff.raw.components[index].frame_index = Some(frame);
    Some(frame)
}

pub(super) fn sanitize_internal_element_name(value: &str) -> String {
    let mut out = String::new();
    for character in value.trim().chars() {
        let next = if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
            character
        } else if character.is_whitespace() {
            '_'
        } else {
            continue;
        };
        if out.len() + next.len_utf8() > 23 {
            break;
        }
        out.push(next);
    }
    out
}

pub(super) struct InternalElementSeparation {
    pub(super) component_index: usize,
    pub(super) frame_index: usize,
    pub(super) faces: std::ops::Range<usize>,
}

pub(super) fn separate_raw_internal_element(
    raw: &mut RawMesh,
    selected: &BTreeSet<usize>,
    name: &str,
    root_name: &str,
) -> Result<InternalElementSeparation, String> {
    if selected.is_empty() {
        return Err("Select faces to separate into an internal element".to_string());
    }
    if raw.components.is_empty() && !raw.triangles.is_empty() {
        let root = raw
            .frames
            .iter()
            .position(|frame| frame.parent < 0)
            .unwrap_or_else(|| {
                raw.frames.push(identity_vehicle_frame(
                    root_name.to_string(),
                    -1,
                    V3::default(),
                ));
                raw.frames.len() - 1
            });
        raw.components.push(RawMeshComponent {
            name: root_name.to_string(),
            frame_index: Some(root),
            vertex_start: 0,
            vertex_end: raw.vertices.len(),
            tri_start: 0,
            tri_end: raw.triangles.len(),
            breakable: None,
        });
    }
    if raw
        .components
        .iter()
        .any(|component| component.name.eq_ignore_ascii_case(name))
        || raw
            .frames
            .iter()
            .any(|frame| frame.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("An internal element named {name} already exists"));
    }
    let Some(component_index) = raw.components.iter().position(|component| {
        let start = component.tri_start.min(raw.triangles.len());
        let end = component.tri_end.min(raw.triangles.len());
        selected.iter().all(|face| *face >= start && *face < end)
    }) else {
        return Err("Selected faces must belong to one existing internal element".to_string());
    };
    let range = dff_component_face_range(raw, component_index).unwrap();
    if selected.len() >= range.len() {
        return Err("Leave at least one face in the source internal element".to_string());
    }
    let pivot_vertices = selected
        .iter()
        .filter_map(|face| raw.triangles.get(*face))
        .flat_map(|triangle| [triangle.a, triangle.b, triangle.c])
        .filter_map(|vertex| raw.vertices.get(vertex as usize).copied())
        .collect::<Vec<_>>();
    let pivot = if pivot_vertices.is_empty() {
        V3::default()
    } else {
        let bounds = bounds_from_vertices(&pivot_vertices);
        from_mq((bounds.min + bounds.max) * 0.5)
    };
    let source_frame = raw.components[component_index]
        .frame_index
        .filter(|frame| *frame < raw.frames.len());
    let parent = source_frame
        .map(|frame| frame as i32)
        .or_else(|| {
            raw.frames
                .iter()
                .position(|frame| frame.parent < 0)
                .map(|root| root as i32)
        })
        .unwrap_or(-1);
    let mut remaining = Vec::with_capacity(range.len() - selected.len());
    let mut separated = Vec::with_capacity(selected.len());
    for face in range.clone() {
        if selected.contains(&face) {
            separated.push(raw.triangles[face]);
        } else {
            remaining.push(raw.triangles[face]);
        }
    }
    let internal_start = range.start + remaining.len();
    let internal_end = internal_start + separated.len();
    raw.triangles
        .splice(range, remaining.into_iter().chain(separated));
    raw.components[component_index].tri_end = internal_start;
    let source_vertices = raw.triangles[raw.components[component_index]
        .tri_start
        .min(raw.triangles.len())..internal_start]
        .iter()
        .flat_map(|triangle| [triangle.a, triangle.b, triangle.c])
        .map(|vertex| vertex as usize)
        .collect::<Vec<_>>();
    raw.components[component_index].vertex_start =
        source_vertices.iter().copied().min().unwrap_or(0);
    raw.components[component_index].vertex_end = source_vertices
        .iter()
        .copied()
        .max()
        .map(|vertex| vertex + 1)
        .unwrap_or(0);
    if let Some(breakable) = raw.components[component_index].breakable.as_mut() {
        breakable.stale = true;
    }
    raw.frames
        .push(identity_vehicle_frame(name.to_string(), parent, pivot));
    let frame_index = raw.frames.len() - 1;
    let vertices = raw.triangles[internal_start..internal_end]
        .iter()
        .flat_map(|triangle| [triangle.a, triangle.b, triangle.c])
        .map(|vertex| vertex as usize)
        .collect::<Vec<_>>();
    raw.components.insert(
        component_index + 1,
        RawMeshComponent {
            name: name.to_string(),
            frame_index: Some(frame_index),
            vertex_start: vertices.iter().copied().min().unwrap_or(0),
            vertex_end: vertices
                .iter()
                .copied()
                .max()
                .map(|vertex| vertex + 1)
                .unwrap_or(0),
            tri_start: internal_start,
            tri_end: internal_end,
            breakable: None,
        },
    );
    Ok(InternalElementSeparation {
        component_index: component_index + 1,
        frame_index,
        faces: internal_start..internal_end,
    })
}

pub(crate) fn separate_selected_dff_internal_element(app: &mut AppState, name: &str) -> bool {
    let name = sanitize_internal_element_name(name);
    if name.is_empty() {
        app.status_message = "Enter a valid internal element name".to_string();
        return false;
    }
    let before = editing_history_snapshot(app);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected = dff_selected_face_set(dff);
    let root_name = dff_name_stem(&dff.name).to_string();
    let separation = match separate_raw_internal_element(&mut dff.raw, &selected, &name, &root_name)
    {
        Ok(separation) => separation,
        Err(error) => {
            app.status_message = error;
            return false;
        }
    };
    dff.selected_internal_component = separation.component_index;
    dff.internal_component_scroll = dff.raw.components.len().saturating_sub(6) as f32;
    dff.selected_vehicle_frame = separation.frame_index;
    dff.selected_faces = separation.faces.collect();
    dff.selected_face = dff.selected_faces.iter().next_back().copied();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.dirty = true;
    app.status_message = format!(
        "Separated {} face{} into internal element {name}",
        selected.len(),
        if selected.len() == 1 { "" } else { "s" }
    );
    commit_editing_history(app, "Separate Internal Element", before);
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn open_dff_internal_element_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    if dff_selected_face_set(dff).is_empty() {
        app.status_message = "Select faces to separate into an internal element".to_string();
        return false;
    }
    let source = dff.name.clone();
    let base = format!("element_{:02}", dff.raw.components.len() + 1);
    drain_text_input();
    app.dff_texture_duplicate_dialog = Some(DffTextureDuplicateDialog {
        action: DffTextureNameAction::SeparateInternalElement,
        material: 0,
        source_texture: source,
        cursor: base.len(),
        selection_anchor: Some(0),
        buffer: base,
    });
    true
}

pub(super) fn select_dff_internal_component(app: &mut AppState, index: usize) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(range) = dff_component_face_range(&dff.raw, index) else {
        return false;
    };
    dff.selected_internal_component = index;
    dff.select_mode = EditingSelectMode::Face;
    dff.selected_faces = range.collect();
    dff.selected_face = dff.selected_faces.iter().next_back().copied();
    dff.selected_edges.clear();
    dff.selected_vertex = None;
    dff.selected_vertices.clear();
    dff.selected_2dfx = None;
    app.status_message = format!(
        "Selected internal element {}",
        dff.raw.components[index].name
    );
    true
}

#[derive(Clone, Copy)]
pub(super) enum InternalPivotTarget {
    Selection,
    Bounds,
    Origin,
}

pub(super) fn set_dff_internal_pivot(app: &mut AppState, target: InternalPivotTarget) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(component) = selected_dff_internal_component(dff) else {
        app.status_message = "Select an internal element first".to_string();
        return false;
    };
    let position = match target {
        InternalPivotTarget::Selection => selected_dff_geometry_pivot(dff),
        InternalPivotTarget::Bounds => dff_internal_component_pivot(&dff.raw, component),
        InternalPivotTarget::Origin => Some(V3::default()),
    };
    let Some(position) = position else {
        app.status_message = "The internal element has no geometry for a pivot".to_string();
        return false;
    };
    let Some(frame) = ensure_dff_internal_component_frame(dff, component) else {
        return false;
    };
    dff.raw.frames[frame].pos = position;
    dff.selected_vehicle_frame = frame;
    dff.dirty = true;
    app.status_message = format!(
        "Moved {} pivot to {:.3}, {:.3}, {:.3} without moving its geometry",
        dff.raw.components[component].name, position.x, position.y, position.z
    );
    true
}

pub(super) fn rotate_dff_internal_pivot(app: &mut AppState, axis: usize, positive: bool) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(component) = selected_dff_internal_component(dff) else {
        app.status_message = "Select an internal element first".to_string();
        return false;
    };
    let Some(frame_index) = ensure_dff_internal_component_frame(dff, component) else {
        return false;
    };
    let frame = &mut dff.raw.frames[frame_index];
    let (right, up, at) = (frame.right, frame.up, frame.at);
    let neg = |value: V3| V3 {
        x: -value.x,
        y: -value.y,
        z: -value.z,
    };
    match (axis, positive) {
        (0, true) => {
            frame.up = at;
            frame.at = neg(up);
        }
        (0, false) => {
            frame.up = neg(at);
            frame.at = up;
        }
        (1, true) => {
            frame.right = neg(at);
            frame.at = right;
        }
        (1, false) => {
            frame.right = at;
            frame.at = neg(right);
        }
        (2, true) => {
            frame.right = up;
            frame.up = neg(right);
        }
        (2, false) => {
            frame.right = neg(up);
            frame.up = right;
        }
        _ => return false,
    }
    dff.selected_vehicle_frame = frame_index;
    dff.dirty = true;
    app.status_message = format!(
        "Rotated {} pivot {}90° around {} without moving its geometry",
        dff.raw.components[component].name,
        if positive { "+" } else { "-" },
        ["X", "Y", "Z"][axis]
    );
    true
}

pub(super) fn split_raw_mesh_faces(
    source: &RawMesh,
    selected_faces: &BTreeSet<usize>,
) -> Result<(RawMesh, RawMesh), String> {
    if selected_faces.is_empty() {
        return Err("Select one or more DFF faces to separate".to_string());
    }
    if selected_faces.len() >= source.triangles.len() {
        return Err("Leave at least one face in the original object".to_string());
    }
    if selected_faces
        .iter()
        .any(|index| *index >= source.triangles.len())
    {
        return Err("The selected DFF faces changed before separation".to_string());
    }

    let mut separated = source.clone();
    separated.triangles = source
        .triangles
        .iter()
        .enumerate()
        .filter(|(index, _)| selected_faces.contains(index))
        .map(|(_, triangle)| *triangle)
        .collect();
    // 2DFX effects belong to the source object's authored frame rather than
    // to an individual triangle, so do not silently duplicate them.
    separated.effects_2dfx.clear();
    compact_raw_vertices(&mut separated);
    recalc_raw_normals(&mut separated);

    let mut remaining = source.clone();
    remaining.triangles = source
        .triangles
        .iter()
        .enumerate()
        .filter(|(index, _)| !selected_faces.contains(index))
        .map(|(_, triangle)| *triangle)
        .collect();
    compact_raw_vertices(&mut remaining);
    recalc_raw_normals(&mut remaining);
    Ok((remaining, separated))
}

pub(super) fn split_raw_mesh_by_material_limit(source: &RawMesh) -> Result<Vec<RawMesh>, String> {
    let mut source = source.clone();
    compact_unused_dff_material_slots(&mut source);
    let material_count = dff_material_slot_count(&source);
    if material_count <= GTA_DFF_MATERIAL_LIMIT {
        return Ok(vec![source]);
    }
    if source.components.len() > 1 {
        return Err(
            "automatic material splitting currently requires a single-geometry DFF".to_string(),
        );
    }
    if source
        .components
        .iter()
        .any(|component| component.breakable.is_some())
    {
        return Err(
            "automatic material splitting cannot preserve breakable fragment data".to_string(),
        );
    }

    let group_count = material_count.div_ceil(GTA_DFF_MATERIAL_LIMIT);
    let mut groups = Vec::with_capacity(group_count);
    for group in 0..group_count {
        let first_material = group * GTA_DFF_MATERIAL_LIMIT;
        let last_material = ((group + 1) * GTA_DFF_MATERIAL_LIMIT).min(material_count);
        let mut raw = source.clone();
        raw.triangles.retain(|triangle| {
            let material = triangle.material as usize;
            material >= first_material && material < last_material
        });
        if raw.triangles.is_empty() {
            continue;
        }
        if group > 0 {
            // These entries belong to the source object's authored frame and
            // must not be duplicated across every co-located render element.
            raw.effects_2dfx.clear();
        }
        compact_raw_vertices(&mut raw);
        compact_unused_dff_material_slots(&mut raw);
        if let Some(component) = raw.components.first_mut() {
            component.vertex_start = 0;
            component.vertex_end = raw.vertices.len();
            component.tri_start = 0;
            component.tri_end = raw.triangles.len();
        }
        if dff_material_slot_count(&raw) > GTA_DFF_MATERIAL_LIMIT {
            return Err("material split produced an unsafe DFF chunk".to_string());
        }
        groups.push(raw);
    }
    Ok(groups)
}

pub(super) fn unique_material_split_stem(
    source_stem: &str,
    part: usize,
    reserved: &mut HashSet<String>,
) -> String {
    let max_stem_len = IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES - ".dff".len();
    for attempt in 1usize.. {
        let suffix = if attempt == 1 {
            format!("_m{part}")
        } else {
            format!("_m{part}_{attempt}")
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

pub(crate) fn start_dff_material_limit_split(app: &mut AppState) -> bool {
    if app.dff_geometry_job.is_some() || other_dff_asset_writer_active(app) {
        app.status_message =
            "Wait for the current background asset operation to finish".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    if dff.read_only {
        app.status_message = "This GTA:SA DFF preview is read-only".to_string();
        return false;
    }
    let material_count = dff_material_slot_count(&dff.raw);
    if material_count <= GTA_DFF_MATERIAL_LIMIT {
        app.status_message = format!(
            "This DFF uses {material_count} material(s), within GTA:SA's {GTA_DFF_MATERIAL_LIMIT}-material limit"
        );
        return false;
    }

    let source_name = asset_key(&dff.name, ".dff");
    let source_key = asset_key(&source_name, ".dff");
    let source_stem = dff_name_stem(&source_name).to_string();
    let source_raw = dff.raw.clone();
    let options = dff_write_options_for_asset(app, &source_name);
    let root = app.root.clone();
    let placements = app.placements.clone();
    let element_states = app.element_states.clone();
    let definitions = app.definitions.clone();
    let mut reserved_asset_names = app
        .pending_replacement_assets
        .keys()
        .chain(app.editing.modified_entries.keys())
        .chain(app.editing.rows.iter().map(|row| &row.entry.name))
        .map(|name| asset_key(name, ".dff"))
        .collect::<HashSet<_>>();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(move || {
            let mut groups = split_raw_mesh_by_material_limit(&source_raw)?;
            let source_raw = groups.remove(0);
            let source_bytes =
                write_normalized_dff_with_options(&source_raw, &source_stem, options)?;

            let mut new_assets = Vec::with_capacity(groups.len());
            for (index, raw) in groups.into_iter().enumerate() {
                let stem = loop {
                    let candidate = unique_material_split_stem(
                        &source_stem,
                        index + 2,
                        &mut reserved_asset_names,
                    );
                    if find_dff_entry(&root, &candidate).is_none() {
                        break candidate;
                    }
                };
                let name = format!("{stem}.dff");
                let bytes = write_normalized_dff_with_options(&raw, &stem, options)?;
                new_assets.push((name, raw, bytes));
            }

            let mut reserved_ids = definitions.keys().cloned().collect::<HashSet<_>>();
            reserved_ids.extend(placements.iter().map(|placement| placement.id.clone()));
            let mut new_definitions = Vec::new();
            let mut placement_changes = Vec::new();
            for (asset_index, (name, _, _)) in new_assets.iter().enumerate() {
                let stem = dff_name_stem(name);
                let mut definition_ids = HashMap::<String, String>::new();
                for (placement_index, placement) in placements.iter().enumerate() {
                    if placement_dff_key(placement, &definitions) != source_key {
                        continue;
                    }
                    let next_id = if let Some(existing) = definition_ids.get(&placement.id) {
                        existing.clone()
                    } else {
                        let id = unique_separated_definition_id(
                            &mut reserved_ids,
                            stem,
                            &placement.id,
                            asset_index == 0 && definition_ids.is_empty(),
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
                        definition.attrs.insert("dff".to_string(), stem.to_string());
                        // The original element retains the full collision. The
                        // render-only siblings must not duplicate that COL.
                        definition.attrs.remove("col");
                        new_definitions.push((id.clone(), definition));
                        definition_ids.insert(placement.id.clone(), id.clone());
                        id
                    };
                    let mut clone = placement.clone();
                    clone.id = next_id;
                    clone.dff = stem.to_string();
                    sync_placement_attrs(&mut clone);
                    placement_changes.push(DffGeometryPlacementChange::Add {
                        placement: clone,
                        state: element_states
                            .get(placement_index)
                            .copied()
                            .unwrap_or_default(),
                    });
                }
            }
            if !new_assets.is_empty() && placement_changes.is_empty() {
                return Err(format!(
                    "No map placements reference {source_name}; open the DFF from a placed object"
                ));
            }
            Ok(DffGeometryResult {
                kind: DffGeometryOperationKind::SplitMaterialLimits,
                source_name,
                source_raw,
                source_bytes,
                new_assets,
                definitions: new_definitions,
                placement_changes,
                face_count: 0,
                pivot: None,
                pivot_rotation: None,
                pivot_cols: Vec::new(),
            })
        })
        .unwrap_or_else(|_| Err("DFF material-limit split worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.dff_geometry_job = Some(DffGeometryJob {
        rx,
        result: None,
        base_applied: false,
        placement_index: 0,
        refresh_index: 0,
        scene_rebuilt: false,
        started_at: Instant::now(),
    });
    app.status_message =
        format!("Splitting {material_count} materials into GTA-safe DFF elements...");
    true
}

pub(crate) fn request_automatic_dff_material_limit_repair(app: &mut AppState) {
    if app.dff_material_limit_repair_job.is_some() {
        app.status_message = "Automatic DFF material repair is already running".to_string();
        return;
    }
    if let Some(conflict) = validation_operation_conflict(app) {
        app.status_message = format!("Wait for the background {conflict} to finish first.");
        return;
    }

    let entries = collect_resource_dff_entries(&app.root);
    // Match Validation's definition-based reference inventory. Placement::dff
    // is a derived cache and can lag behind definitions after a bulk import.
    let active_ids = app
        .placements
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            !app.element_states
                .get(*index)
                .is_some_and(|state| state.deleted)
        })
        .map(|(_, placement)| placement.id.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    let referenced = app
        .definitions
        .values()
        .filter(|definition| active_ids.contains(&definition.id.to_ascii_lowercase()))
        .map(|definition| asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff"))
        .collect::<BTreeSet<_>>();
    let mut targets = Vec::new();
    for name in &referenced {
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
        let Some(bytes) = bytes else {
            continue;
        };
        if max_dff_geometry_material_count(&bytes).is_ok_and(|count| count > GTA_DFF_MATERIAL_LIMIT)
        {
            targets.push(DffMaterialLimitRepairTarget {
                name: name.clone(),
                bytes,
                options: dff_write_options_for_asset(app, name),
            });
        }
    }
    if targets.is_empty() {
        app.status_message = "No referenced DFF exceeds GTA:SA's material limit".to_string();
        return;
    }

    let scanned = referenced.len();
    let unsafe_count = targets.len();
    let placements = app.placements.clone();
    let element_states = app.element_states.clone();
    let definitions = app.definitions.clone();
    let mut reserved_assets = entries.keys().cloned().collect::<HashSet<_>>();
    reserved_assets.extend(app.pending_replacement_assets.keys().cloned());
    reserved_assets.extend(app.editing.modified_entries.keys().cloned());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut result = DffMaterialLimitRepairResult {
            scanned,
            unsafe_count,
            repaired: 0,
            assets: Vec::new(),
            definitions: Vec::new(),
            placements: Vec::new(),
            errors: Vec::new(),
        };
        let mut reserved_ids = definitions.keys().cloned().collect::<HashSet<_>>();
        reserved_ids.extend(placements.iter().map(|placement| placement.id.clone()));

        for target in targets {
            let repair = (|| -> Result<(), String> {
                let mut target_assets = Vec::new();
                let mut target_definitions = Vec::new();
                let mut target_placements = Vec::new();
                let source_key = asset_key(&target.name, ".dff");
                let source_stem = dff_name_stem(&target.name).to_string();
                let source = parse_dff_mesh(&target.bytes);
                if source.vertices.is_empty() || source.triangles.is_empty() {
                    return Err("DFF has no readable geometry".to_string());
                }
                let mut groups = split_raw_mesh_by_material_limit(&source)?;
                let source_raw = groups.remove(0);
                let source_bytes =
                    write_normalized_dff_with_options(&source_raw, &source_stem, target.options)?;
                target_assets.push((target.name.clone(), source_bytes));

                for (group_index, raw) in groups.into_iter().enumerate() {
                    let stem = unique_material_split_stem(
                        &source_stem,
                        group_index + 2,
                        &mut reserved_assets,
                    );
                    let name = format!("{stem}.dff");
                    let bytes = write_normalized_dff_with_options(&raw, &stem, target.options)?;
                    target_assets.push((name, bytes));

                    let mut definition_ids = HashMap::<String, String>::new();
                    for (placement_index, placement) in placements.iter().enumerate() {
                        if placement_dff_key(placement, &definitions) != source_key {
                            continue;
                        }
                        let next_id = if let Some(id) = definition_ids.get(&placement.id) {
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
                            target_definitions.push((id.clone(), definition));
                            definition_ids.insert(placement.id.clone(), id.clone());
                            id
                        };
                        let mut clone = placement.clone();
                        clone.id = next_id;
                        clone.dff = stem.clone();
                        sync_placement_attrs(&mut clone);
                        target_placements.push((
                            clone,
                            element_states
                                .get(placement_index)
                                .copied()
                                .unwrap_or_default(),
                        ));
                    }
                }
                result.assets.extend(target_assets);
                result.definitions.extend(target_definitions);
                result.placements.extend(target_placements);
                result.repaired += 1;
                Ok(())
            })();
            if let Err(error) = repair {
                result.errors.push(format!("{}: {error}", target.name));
            }
        }
        let _ = tx.send(result);
    });
    app.dff_material_limit_repair_job = Some(DffMaterialLimitRepairJob {
        rx,
        result: None,
        definitions_applied: false,
        asset_index: 0,
        placement_index: 0,
        scene_rebuilt: false,
        started_at: Instant::now(),
    });
    app.status_message =
        format!("Automatically repairing {unsafe_count} material-unsafe DFF(s)...");
}

pub(super) fn other_dff_asset_writer_active(app: &AppState) -> bool {
    app.editing.save_rx.is_some()
        || app.dff_repair_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.corona_generation_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
        || app.instance_lod_removal_job.is_some()
        || app.dff_material_limit_repair_job.is_some()
        || app.oversized_chunk_job.is_some()
}

pub(super) fn start_dff_separation_worker(
    app: &mut AppState,
    new_name: String,
    new_stem: String,
) -> bool {
    if app.dff_geometry_job.is_some() || other_dff_asset_writer_active(app) {
        app.status_message =
            "Wait for the current background asset operation to finish".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let selected_faces = dff_selected_face_set(dff);
    if selected_faces.is_empty() {
        app.status_message = "Select one or more DFF faces to separate".to_string();
        return false;
    }
    if selected_faces.len() >= dff.raw.triangles.len() {
        app.status_message =
            "Leave at least one face in the original object when separating".to_string();
        return false;
    }
    let source_name = asset_key(&dff.name, ".dff");
    let source_key = asset_key(&source_name, ".dff");
    let source_raw = dff.raw.clone();
    let options = dff_write_options_for_asset(app, &source_name);
    let root = app.root.clone();
    let placements = app.placements.clone();
    let element_states = app.element_states.clone();
    let definitions = app.definitions.clone();
    let reserved_asset_names = app
        .pending_replacement_assets
        .keys()
        .chain(app.editing.modified_entries.keys())
        .chain(app.editing.rows.iter().map(|row| &row.entry.name))
        .map(|name| asset_key(name, ".dff"))
        .collect::<HashSet<_>>();
    let status_name = new_name.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            let new_key = asset_key(&new_name, ".dff");
            if new_key == source_key
                || reserved_asset_names.contains(&new_key)
                || find_dff_entry(&root, &new_name).is_some()
            {
                return Err(format!("A DFF named {new_name} already exists"));
            }

            let (remaining, separated) = split_raw_mesh_faces(&source_raw, &selected_faces)?;

            let source_bytes = write_normalized_dff_with_options(
                &remaining,
                dff_name_stem(&source_name),
                options,
            )?;
            let new_bytes = write_normalized_dff_with_options(&separated, &new_stem, options)?;

            let mut reserved_ids = definitions.keys().cloned().collect::<HashSet<_>>();
            reserved_ids.extend(placements.iter().map(|placement| placement.id.clone()));
            let mut definition_ids = HashMap::<String, String>::new();
            let mut new_definitions = Vec::new();
            let mut placement_changes = Vec::new();
            for (index, placement) in placements.iter().enumerate() {
                if placement_dff_key(placement, &definitions) != source_key {
                    continue;
                }
                let next_id = if let Some(existing) = definition_ids.get(&placement.id) {
                    existing.clone()
                } else {
                    let id = unique_separated_definition_id(
                        &mut reserved_ids,
                        &new_stem,
                        &placement.id,
                        definition_ids.is_empty(),
                    );
                    let mut definition =
                        definitions
                            .get(&placement.id)
                            .cloned()
                            .unwrap_or_else(|| Definition {
                                id: placement.id.clone(),
                                zone: placement.zone.clone(),
                                attrs: BTreeMap::new(),
                            });
                    definition.id = id.clone();
                    definition.attrs.insert("id".to_string(), id.clone());
                    definition.attrs.insert("dff".to_string(), new_stem.clone());
                    // The source COL describes the unsplit object. Reusing it on
                    // the separated object would duplicate the full collision.
                    definition.attrs.remove("col");
                    new_definitions.push((id.clone(), definition));
                    definition_ids.insert(placement.id.clone(), id.clone());
                    id
                };
                let mut clone = placement.clone();
                clone.id = next_id;
                clone.dff = new_stem.clone();
                sync_placement_attrs(&mut clone);
                placement_changes.push(DffGeometryPlacementChange::Add {
                    placement: clone,
                    state: element_states.get(index).copied().unwrap_or_default(),
                });
            }
            if placement_changes.is_empty() {
                return Err(format!(
                    "No map placements reference {}; open the DFF from a placed object",
                    source_name
                ));
            }
            Ok(DffGeometryResult {
                kind: DffGeometryOperationKind::Separate,
                source_name,
                source_raw: remaining,
                source_bytes,
                new_assets: vec![(new_name, separated, new_bytes)],
                definitions: new_definitions,
                placement_changes,
                face_count: selected_faces.len(),
                pivot: None,
                pivot_rotation: None,
                pivot_cols: Vec::new(),
            })
        })
        .unwrap_or_else(|_| Err("DFF separation worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.dff_geometry_job = Some(DffGeometryJob {
        rx,
        result: None,
        base_applied: false,
        placement_index: 0,
        refresh_index: 0,
        scene_rebuilt: false,
        started_at: Instant::now(),
    });
    app.status_message = format!("Separating selected geometry into {status_name}...");
    true
}

pub(super) fn dff_pivot_col_sources(
    app: &AppState,
    source_dff_key: &str,
    source_name: &str,
) -> Vec<(String, Vec<u8>)> {
    let mut names = BTreeSet::new();
    for placement in &app.placements {
        if placement_dff_key(placement, &app.definitions) != source_dff_key {
            continue;
        }
        let dff_stem = source_dff_key
            .strip_suffix(".dff")
            .unwrap_or(source_dff_key);
        let col = app
            .definitions
            .get(&placement.id)
            .map(|definition| asset_key_opt(definition.attrs.get("col"), dff_stem, ".col"))
            .unwrap_or_else(|| asset_key(dff_stem, ".col"));
        names.insert(col);
    }
    if names.is_empty() {
        names.insert(asset_key(dff_name_stem(source_name), ".col"));
    }

    names
        .into_iter()
        .filter_map(|name| {
            let key = editing_key(&name);
            let bytes = app
                .editing
                .modified_entries
                .get(&key)
                .cloned()
                .or_else(|| {
                    app.pending_replacement_assets
                        .get(&key)
                        .map(|(_, bytes)| bytes.clone())
                })
                .or_else(|| {
                    app.editing
                        .rows
                        .iter()
                        .find(|row| row.entry.name.eq_ignore_ascii_case(&name))
                        .and_then(|row| editing_entry_bytes(app, row).ok())
                })
                .or_else(|| {
                    let entry = find_col_entry(&app.root, &name)?;
                    let bytes = read_img_entry(&entry);
                    (!bytes.is_empty()).then_some(bytes)
                })?;
            Some((name, bytes))
        })
        .collect()
}

pub(super) fn start_dff_pivot_worker(app: &mut AppState, pivot: DffFreeformPivot) -> bool {
    if app.dff_geometry_job.is_some() || other_dff_asset_writer_active(app) {
        app.status_message =
            "Wait for the current background asset operation to finish".to_string();
        return false;
    }
    if ![
        pivot.position.x,
        pivot.position.y,
        pivot.position.z,
        pivot.rotation.x,
        pivot.rotation.y,
        pivot.rotation.z,
    ]
    .into_iter()
    .all(f32::is_finite)
    {
        app.status_message = "Pivot position and rotation must be finite".to_string();
        return false;
    }
    if pivot.position.x.abs()
        + pivot.position.y.abs()
        + pivot.position.z.abs()
        + pivot.rotation.x.abs()
        + pivot.rotation.y.abs()
        + pivot.rotation.z.abs()
        <= 0.000001
    {
        app.status_message = "The chosen pivot is already at the object origin".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let source_name = asset_key(&dff.name, ".dff");
    let source_key = asset_key(&source_name, ".dff");
    let pivot_col_sources = dff_pivot_col_sources(app, &source_key, &source_name);
    let mut source_raw = dff.raw.clone();
    let options = dff_write_options_for_asset(app, &source_name);
    let placements = app.placements.clone();
    let definitions = app.definitions.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(move || {
            transform_raw_mesh_pivot(&mut source_raw, pivot);
            let source_bytes = write_normalized_dff_with_options(
                &source_raw,
                dff_name_stem(&source_name),
                options,
            )?;
            let mut pivot_cols = Vec::new();
            for (name, bytes) in pivot_col_sources {
                let entry = ImgEntry {
                    img_path: PathBuf::from(&name),
                    name: name.clone(),
                    offset: 0,
                    size: bytes.len().min(u32::MAX as usize) as u32,
                };
                let (mut mesh, identity) = parse_col_mesh_with_identity(&bytes, &entry)
                    .ok_or_else(|| format!("{name}: paired COL could not be parsed"))?;
                transform_collision_mesh_pivot(&mut mesh, pivot)
                    .map_err(|error| format!("{name}: {error}"))?;
                let updated = write_col_mesh_replacing_model(&bytes, &identity, &mesh)
                    .map_err(|error| format!("{name}: {error}"))?;
                let issues = validate_col_for_game_load(&name, &updated);
                if let Some(issue) = issues
                    .iter()
                    .find(|issue| issue.severity == ColLoadIssueSeverity::Error)
                {
                    return Err(format!("{name}: {}", issue.message));
                }
                pivot_cols.push(DffPivotColAsset {
                    name,
                    bytes: updated,
                });
            }
            let mut placement_changes = Vec::new();
            for (index, placement) in placements.iter().enumerate() {
                if placement_dff_key(placement, &definitions) != source_key {
                    continue;
                }
                let (position, rotation) = compensated_dff_pivot_placement(placement, pivot);
                placement_changes.push(DffGeometryPlacementChange::Transform {
                    index,
                    position,
                    rotation,
                });
            }
            Ok(DffGeometryResult {
                kind: DffGeometryOperationKind::Pivot,
                source_name,
                source_raw,
                source_bytes,
                new_assets: Vec::new(),
                definitions: Vec::new(),
                placement_changes,
                face_count: 0,
                pivot: Some(pivot.position),
                pivot_rotation: Some(pivot.rotation),
                pivot_cols,
            })
        })
        .unwrap_or_else(|_| Err("DFF pivot worker crashed".to_string()));
        let _ = tx.send(result);
    });
    app.dff_geometry_job = Some(DffGeometryJob {
        rx,
        result: None,
        base_applied: false,
        placement_index: 0,
        refresh_index: 0,
        scene_rebuilt: false,
        started_at: Instant::now(),
    });
    app.status_message = format!(
        "Adjusting DFF pivot to {:.3}, {:.3}, {:.3} / {:.1}°, {:.1}°, {:.1}°...",
        pivot.position.x,
        pivot.position.y,
        pivot.position.z,
        pivot.rotation.x,
        pivot.rotation.y,
        pivot.rotation.z
    );
    true
}

pub(crate) fn open_dff_separate_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    sync_active_open_dff_model(dff);
    let multi_selected = dff.multi_select
        && dff
            .open_models
            .iter()
            .filter(|model| model.selected_face.is_some() || !model.selected_faces.is_empty())
            .count()
            > 1;
    let selected_count = if multi_selected {
        dff.open_models
            .iter()
            .map(|model| {
                let mut faces = model.selected_faces.clone();
                faces.extend(model.selected_face);
                faces.len()
            })
            .sum()
    } else {
        dff_selected_face_set(dff).len()
    };
    if selected_count == 0 {
        app.status_message = "Select one or more DFF faces to separate".to_string();
        return false;
    }
    if !multi_selected && selected_count >= dff.raw.triangles.len() {
        app.status_message =
            "Leave at least one face in the original object when separating".to_string();
        return false;
    }
    let stem = dff_name_stem(&dff.name);
    let suffix = "_part";
    let keep = 24usize.saturating_sub(suffix.len() + ".dff".len());
    let buffer = format!("{}{}", &stem[..stem.len().min(keep)], suffix);
    let source_name = dff.name.clone();
    drain_text_input();
    app.dff_texture_duplicate_dialog = Some(DffTextureDuplicateDialog {
        action: DffTextureNameAction::SeparateGeometry,
        material: 0,
        source_texture: source_name,
        cursor: buffer.len(),
        selection_anchor: Some(0),
        buffer,
    });
    true
}

pub(super) fn start_multi_dff_separation(
    app: &mut AppState,
    new_name: String,
    new_stem: String,
) -> bool {
    let before = world_editing_history_snapshot(app);
    let selected_models = {
        let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
            return false;
        };
        sync_active_open_dff_model(dff);
        dff.open_models
            .iter()
            .enumerate()
            .filter_map(|(index, model)| {
                let mut faces = model.selected_faces.clone();
                faces.extend(model.selected_face);
                (!faces.is_empty()).then(|| (index, model.clone(), faces))
            })
            .collect::<Vec<_>>()
    };
    if selected_models.len() <= 1 {
        return start_dff_separation_worker(app, new_name, new_stem);
    }
    let new_key = asset_key(&new_name, ".dff");
    if app.editing.modified_entries.contains_key(&new_key)
        || app
            .editing
            .rows
            .iter()
            .any(|row| editing_key(&row.entry.name) == new_key)
        || find_dff_entry(&app.root, &new_name).is_some()
    {
        app.status_message = format!("A DFF named {new_name} already exists");
        return false;
    }

    let anchor_model = selected_models[0].1.clone();
    let Some(anchor_placement) = app.placements.get(anchor_model.placement_index).cloned() else {
        app.status_message = "The separation anchor placement no longer exists".to_string();
        return false;
    };
    let mut chunks = Vec::new();
    let mut remaining = Vec::<(usize, RawMesh)>::new();
    let mut removed_models = Vec::new();
    let mut selected_face_count = 0usize;
    for (index, model, faces) in &selected_models {
        if faces.iter().any(|face| *face >= model.raw.triangles.len()) {
            app.status_message = format!("{} selection changed before separation", model.name);
            return false;
        }
        selected_face_count += faces.len();
        if faces.len() == model.raw.triangles.len() {
            chunks.push((model.name.clone(), model.raw.clone()));
            removed_models.push((*index, model.placement_index));
        } else {
            let Ok((rest, chunk)) = split_raw_mesh_faces(&model.raw, faces) else {
                app.status_message =
                    format!("Could not separate selected faces from {}", model.name);
                return false;
            };
            remaining.push((*index, rest));
            chunks.push((model.name.clone(), chunk));
        }
    }
    let mut chunks = chunks.into_iter();
    let Some((first_name, mut combined)) = chunks.next() else {
        return false;
    };
    let mut combined_name = first_name;
    for (name, chunk) in chunks {
        combined = match combine_editor_dff_chunks(&combined_name, combined, &name, chunk) {
            Ok(combined) => combined,
            Err(error) => {
                app.status_message = format!("Could not combine separated geometry: {error}");
                return false;
            }
        };
        combined_name = new_name.clone();
    }
    // The new placement inherits the anchor transform, so serialize the
    // workspace-space union back into that placement's local coordinates.
    let mut local_new = combined.clone();
    transform_editor_raw_mesh(&mut local_new, anchor_model.to_workspace.inverse());
    let options = dff_write_options_for_asset(app, &new_name);
    let bytes = match write_normalized_dff_with_options(&local_new, &new_stem, options) {
        Ok(bytes) => bytes,
        Err(error) => {
            app.status_message = format!("Could not write separated DFF: {error}");
            return false;
        }
    };

    let mut reserved_ids = app.definitions.keys().cloned().collect::<HashSet<_>>();
    reserved_ids.extend(app.placements.iter().map(|placement| placement.id.clone()));
    let new_id =
        unique_separated_definition_id(&mut reserved_ids, &new_stem, &anchor_placement.id, true);
    let mut definition = app
        .definitions
        .get(&anchor_placement.id)
        .cloned()
        .unwrap_or_else(|| Definition {
            id: new_id.clone(),
            zone: anchor_placement.zone.clone(),
            attrs: BTreeMap::new(),
        });
    definition.id = new_id.clone();
    definition.attrs.insert("id".to_string(), new_id.clone());
    definition.attrs.insert("dff".to_string(), new_stem.clone());
    definition.attrs.remove("col");
    app.definitions.insert(new_id.clone(), definition);
    let mut placement = anchor_placement;
    placement.id = new_id;
    placement.dff = new_stem;
    sync_placement_attrs(&mut placement);
    app.placements.push(placement);
    app.element_states.push(ElementState::default());
    app.outliner_labels.push(None);
    let new_placement_index = app.placements.len() - 1;

    let fallback_img = app.root.join("imgs").join(REPLACEMENT_IMG);
    editing_stage_added_entry(&mut app.editing, fallback_img, &new_name, bytes.clone());
    refresh_live_asset_from_editing_entry(app, &new_name, &bytes);
    for (_, placement_index) in &removed_models {
        if let Some(state) = app.element_states.get_mut(*placement_index) {
            state.deleted = true;
        }
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        for (index, raw) in remaining {
            if let Some(model) = dff.open_models.get_mut(index) {
                model.raw = raw;
                model.dirty = true;
                model.preview_mesh = None;
                model.selected_face = None;
                model.selected_faces.clear();
                model.selected_edges.clear();
                model.selected_vertex = None;
                model.selected_vertices.clear();
            }
        }
        for (index, _) in removed_models.iter().rev() {
            dff.open_models.remove(*index);
        }
        dff.open_models.push(EditingDffOpenModel {
            name: new_name.clone(),
            placement_index: new_placement_index,
            to_workspace: anchor_model.to_workspace,
            raw: combined.clone(),
            preview_mesh: None,
            txd_context: anchor_model.txd_context.clone(),
            txd_source_label: anchor_model.txd_source_label.clone(),
            vehicle_collision_override: None,
            dirty: false,
            selected_face: None,
            selected_faces: BTreeSet::new(),
            selected_edges: BTreeSet::new(),
            selected_vertex: None,
            selected_vertices: BTreeSet::new(),
        });
        let active = dff.open_models.len() - 1;
        dff.active_open_model = active;
        dff.name = new_name.clone();
        dff.raw = combined;
        dff.preview_mesh = None;
        dff.txd_context = anchor_model.txd_context;
        dff.txd_source_label = anchor_model.txd_source_label;
        dff.vehicle_collision_override = None;
        dff.dirty = false;
        dff.selected_face = None;
        dff.selected_faces.clear();
        dff.selected_edges.clear();
        dff.selected_vertex = None;
        dff.selected_vertices.clear();
    }
    app.selected = new_placement_index;
    app.selected_elements = BTreeSet::from([new_placement_index]);
    app.selected_element_order = vec![new_placement_index];
    invalidate_outliner_labels(app);
    invalidate_validation_cache(app);
    rebuild_render_cells(app);
    refresh_editing_dff_preview(app);
    commit_scoped_history(
        app,
        "Separate Multi-Model Selection",
        ScopedHistorySnapshot::WorldEditing(before),
    );
    app.status_message = format!(
        "Separated {selected_face_count} faces from {} models into {new_name}",
        selected_models.len()
    );
    true
}

pub(crate) fn start_dff_separation(app: &mut AppState, typed_name: &str) -> bool {
    let (new_name, new_stem) = match validate_separated_dff_name(typed_name) {
        Ok(name) => name,
        Err(err) => {
            app.status_message = err;
            return false;
        }
    };
    let multi = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.multi_select && editing_multi_selected_model_indices(dff).len() > 1
    );
    if multi {
        start_multi_dff_separation(app, new_name, new_stem)
    } else {
        start_dff_separation_worker(app, new_name, new_stem)
    }
}

pub(crate) fn editing_pivot_to_selection(app: &mut AppState) -> bool {
    let pivot = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => selected_dff_geometry_pivot(dff),
        _ => None,
    };
    let Some(pivot) = pivot else {
        app.status_message = "Select DFF vertices, edges, or faces for the new pivot".to_string();
        return false;
    };
    start_dff_pivot_worker(
        app,
        DffFreeformPivot {
            position: pivot,
            rotation: V3::default(),
        },
    )
}

pub(crate) fn editing_pivot_to_bounds(app: &mut AppState) -> bool {
    let pivot = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff_bounds_pivot(dff),
        _ => None,
    };
    let Some(pivot) = pivot else {
        app.status_message = "The DFF has no geometry for a bounds pivot".to_string();
        return false;
    };
    start_dff_pivot_worker(
        app,
        DffFreeformPivot {
            position: pivot,
            rotation: V3::default(),
        },
    )
}

pub(crate) fn editing_begin_freeform_pivot(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.read_only {
        app.status_message = "Preview-only GTA:SA DFFs cannot be edited".to_string();
        return false;
    }
    dff.freeform_pivot = Some(DffFreeformPivot::default());
    dff.boolean_box = None;
    dff.selected_2dfx = None;
    app.transform_mode = TransformMode::Move;
    app.transform_space = TransformSpace::Local;
    app.status_message =
        "Freeform pivot active: use Move/Rotate (2/3), then Apply Pivot".to_string();
    true
}

pub(crate) fn editing_cancel_freeform_pivot(app: &mut AppState) -> bool {
    if app.dff_geometry_job.is_some() {
        app.status_message = "Wait for the pivot operation to finish".to_string();
        return false;
    }
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    if dff.freeform_pivot.take().is_none() {
        return false;
    }
    app.gizmo_drag = None;
    app.hovered_gizmo = None;
    app.status_message = "Cancelled freeform pivot".to_string();
    true
}

pub(crate) fn editing_apply_freeform_pivot(app: &mut AppState) -> bool {
    let pivot = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff.freeform_pivot,
        _ => None,
    };
    let Some(pivot) = pivot else {
        return false;
    };
    start_dff_pivot_worker(app, pivot)
}

pub(crate) fn selected_editing_dff_freeform_pivot(app: &AppState) -> Option<DffFreeformPivot> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return None;
    };
    dff.freeform_pivot
}

pub(crate) fn set_editing_dff_freeform_pivot(app: &mut AppState, pivot: DffFreeformPivot) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let Some(current) = dff.freeform_pivot.as_mut() else {
        return false;
    };
    *current = pivot;
    true
}

impl DffGeometryJob {
    pub(super) fn refresh_entry(&self, index: usize) -> Option<(String, Vec<u8>)> {
        let Some(result) = self.result.as_ref() else {
            return None;
        };
        if index == 0 {
            return Some((result.source_name.clone(), result.source_bytes.clone()));
        }
        let index = index.saturating_sub(1);
        if let Some((name, _, bytes)) = result.new_assets.get(index) {
            return Some((name.clone(), bytes.clone()));
        }
        result
            .pivot_cols
            .get(index.saturating_sub(result.new_assets.len()))
            .map(|asset| (asset.name.clone(), asset.bytes.clone()))
    }

    pub(super) fn refresh_count(&self) -> usize {
        self.result
            .as_ref()
            .map(|result| 1 + result.new_assets.len() + result.pivot_cols.len())
            .unwrap_or(0)
    }

    pub(super) fn step(&mut self, app: &mut AppState) -> bool {
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(Ok(result)) => self.result = Some(result),
                Ok(Err(err)) => {
                    app.status_message = format!("DFF geometry operation failed: {err}");
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.status_message = "DFF geometry worker disconnected".to_string();
                    return true;
                }
            }
        }
        let result = self
            .result
            .as_ref()
            .expect("DFF geometry result must be available");
        if !self.base_applied {
            let source_key = editing_key(&result.source_name);
            app.editing
                .modified_entries
                .insert(source_key, result.source_bytes.clone());
            for (name, _, bytes) in &result.new_assets {
                let key = editing_key(name);
                app.editing
                    .modified_entries
                    .insert(key.clone(), bytes.clone());
                app.editing.added_entries.insert(key);
                if let Some(img_path) = app.editing.img_path.clone()
                    && !app
                        .editing
                        .rows
                        .iter()
                        .any(|row| row.entry.name.eq_ignore_ascii_case(name))
                {
                    app.editing.rows.push(EditingImgRow {
                        entry: ImgEntry {
                            img_path,
                            name: name.clone(),
                            offset: 0,
                            size: bytes.len().min(u32::MAX as usize) as u32,
                        },
                        logical_size: replacement_entry_len(name, bytes),
                    });
                }
            }
            for asset in &result.pivot_cols {
                let key = editing_key(&asset.name);
                if app
                    .editing
                    .rows
                    .iter()
                    .any(|row| row.entry.name.eq_ignore_ascii_case(&asset.name))
                {
                    app.editing
                        .modified_entries
                        .insert(key, asset.bytes.clone());
                } else {
                    app.pending_replacement_assets
                        .insert(key, (asset.name.clone(), asset.bytes.clone()));
                    app.loaded_wip = true;
                }
            }
            for (id, definition) in &result.definitions {
                app.definitions.insert(id.clone(), definition.clone());
            }
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                && asset_key(&dff.name, ".dff") == asset_key(&result.source_name, ".dff")
            {
                dff.raw = result.source_raw.clone();
                dff.selected_face = None;
                dff.selected_faces.clear();
                dff.selected_edges.clear();
                dff.selected_vertex = None;
                dff.selected_vertices.clear();
                if result.kind == DffGeometryOperationKind::Pivot {
                    dff.freeform_pivot = None;
                }
                dff.dirty = false;
                dff.normalized_warning = false;
                dff.normalized_rewrite_confirmed = true;
            }
            self.base_applied = true;
            app.status_message = "Applying DFF placement updates...".to_string();
            return false;
        }

        if self.placement_index < result.placement_changes.len() {
            let end = (self.placement_index + DFF_GEOMETRY_PLACEMENT_BATCH)
                .min(result.placement_changes.len());
            for change in &result.placement_changes[self.placement_index..end] {
                match change {
                    DffGeometryPlacementChange::Add { placement, state } => {
                        app.placements.push(placement.clone());
                        app.element_states.push(*state);
                        app.outliner_labels.push(None);
                    }
                    DffGeometryPlacementChange::Transform {
                        index,
                        position,
                        rotation,
                    } => {
                        if let Some(placement) = app.placements.get_mut(*index) {
                            placement.pos = *position;
                            placement.rot = *rotation;
                            sync_placement_attrs(placement);
                            invalidate_outliner_label(app, *index);
                        }
                    }
                }
            }
            self.placement_index = end;
            app.status_message = format!(
                "Applying DFF placement updates: {}/{}",
                self.placement_index,
                result.placement_changes.len()
            );
            return false;
        }

        if !self.scene_rebuilt {
            rebuild_outliner_filter(app);
            invalidate_validation_cache(app);
            self.scene_rebuilt = true;
            return false;
        }

        let refresh_count = self.refresh_count();
        if let Some((name, bytes)) = self.refresh_entry(self.refresh_index) {
            refresh_live_asset_from_editing_entry(app, &name, &bytes);
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref()
                && asset_key(&dff.name, ".dff") == asset_key(&name, ".dff")
            {
                let mesh_key = mesh_key_from_dff_txd(&name, dff.txd_context.as_deref());
                let preview = app.meshes.get(&mesh_key).cloned();
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.preview_mesh = preview;
                }
            }
            self.refresh_index += 1;
            app.status_message = format!("Refreshing DFF {}/{}", self.refresh_index, refresh_count);
            return false;
        }

        clear_history_for_external_change(app);
        let elapsed = self.started_at.elapsed().as_secs_f32();
        app.status_message = match result.kind {
            DffGeometryOperationKind::Separate => {
                let name = result
                    .new_assets
                    .first()
                    .map(|(name, _, _)| name.as_str())
                    .unwrap_or("new DFF");
                format!(
                    "Separated {} face(s) into {name}; created {} placement(s) in {elapsed:.1}s. Save to apply; undo history cleared.",
                    result.face_count,
                    result.placement_changes.len()
                )
            }
            DffGeometryOperationKind::SplitMaterialLimits => format!(
                "Repaired the unsafe DFF into {} GTA-safe render element(s) and created {} sibling placement(s) in {elapsed:.1}s. The original retains collision; Save to apply. Undo history cleared.",
                result.new_assets.len() + 1,
                result.placement_changes.len()
            ),
            DffGeometryOperationKind::Pivot => {
                let pivot = result.pivot.unwrap_or_default();
                let rotation = result.pivot_rotation.unwrap_or_default();
                format!(
                    "Set pivot to {:.3}, {:.3}, {:.3} / {:.1}°, {:.1}°, {:.1}°; updated {} paired COL asset(s) and compensated {} placement(s) in {elapsed:.1}s. Save to apply; undo history cleared.",
                    pivot.x,
                    pivot.y,
                    pivot.z,
                    rotation.x,
                    rotation.y,
                    rotation.z,
                    result.pivot_cols.len(),
                    result.placement_changes.len()
                )
            }
        };
        true
    }
}

pub(crate) fn update_dff_geometry_job(app: &mut AppState) {
    let Some(mut job) = app.dff_geometry_job.take() else {
        return;
    };
    if !job.step(app) {
        app.dff_geometry_job = Some(job);
    }
}

impl DffMaterialLimitRepairJob {
    pub(super) fn step(&mut self, app: &mut AppState) -> bool {
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(result) => self.result = Some(result),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.status_message =
                        "Automatic DFF material repair worker disconnected".to_string();
                    return true;
                }
            }
        }
        let result = self.result.as_ref().expect("repair result available");

        if !self.definitions_applied {
            for (id, definition) in &result.definitions {
                app.definitions.insert(id.clone(), definition.clone());
            }
            self.definitions_applied = true;
            return false;
        }

        // Add placements before compiling their DFFs. Live mesh keys include
        // the placement's resolved TXD scope; compiling a new sibling first
        // cached only an unscoped mesh, so the sibling existed but rendered as
        // missing until the project was reloaded.
        if self.placement_index < result.placements.len() {
            let end =
                (self.placement_index + DFF_GEOMETRY_PLACEMENT_BATCH).min(result.placements.len());
            for (placement, state) in &result.placements[self.placement_index..end] {
                app.placements.push(placement.clone());
                app.element_states.push(*state);
                app.outliner_labels.push(None);
            }
            self.placement_index = end;
            app.status_message = format!(
                "Creating material-safe sibling elements: {}/{}",
                self.placement_index,
                result.placements.len()
            );
            return false;
        }

        if self.asset_index < result.assets.len() {
            let end = (self.asset_index + 4).min(result.assets.len());
            for (name, bytes) in &result.assets[self.asset_index..end] {
                app.pending_replacement_assets
                    .insert(asset_key(name, ".dff"), (name.clone(), bytes.clone()));
                refresh_live_asset_from_editing_entry(app, name, bytes);
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                    && asset_key(&dff.name, ".dff") == asset_key(name, ".dff")
                {
                    dff.raw = parse_dff_mesh(bytes);
                    dff.dirty = false;
                    dff.normalized_warning = false;
                    dff.normalized_rewrite_confirmed = true;
                }
            }
            self.asset_index = end;
            app.status_message = format!(
                "Staging repaired DFF assets: {}/{}",
                self.asset_index,
                result.assets.len()
            );
            return false;
        }

        if !self.scene_rebuilt {
            rebuild_outliner_filter(app);
            rebuild_render_cells(app);
            invalidate_validation_cache(app);
            clear_history_for_external_change(app);
            self.scene_rebuilt = true;
            return false;
        }

        let elapsed = self.started_at.elapsed().as_secs_f32();
        app.status_message = if result.errors.is_empty() {
            format!(
                "Scanned {} referenced DFF(s) and repaired {}/{} unsafe DFF(s), creating {} sibling element(s), in {elapsed:.1}s. Save to apply.",
                result.scanned,
                result.repaired,
                result.unsafe_count,
                result.placements.len()
            )
        } else {
            let details = result
                .errors
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ");
            let more = result.errors.len().saturating_sub(3);
            format!(
                "Scanned {} referenced DFF(s), repaired {}/{} unsafe DFF(s); skipped {}: {}{}. Save to apply successful repairs.",
                result.scanned,
                result.repaired,
                result.unsafe_count,
                result.errors.len(),
                details,
                if more > 0 {
                    format!(" | and {more} more")
                } else {
                    String::new()
                }
            )
        };
        true
    }
}

pub(crate) fn update_dff_material_limit_repair_job(app: &mut AppState) {
    let Some(mut job) = app.dff_material_limit_repair_job.take() else {
        return;
    };
    if !job.step(app) {
        app.dff_material_limit_repair_job = Some(job);
    }
}

impl OversizedChunkJob {
    pub(super) fn step(&mut self, app: &mut AppState) -> bool {
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(result) => self.result = Some(result),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.status_message = "Oversized-element chunk worker disconnected".to_string();
                    return true;
                }
            }
        }
        let result = self.result.as_ref().expect("chunk result available");
        if !self.definitions_applied {
            for (id, definition) in &result.definitions {
                app.definitions.insert(id.clone(), definition.clone());
            }
            self.definitions_applied = true;
            return false;
        }
        if self.added_placement_index < result.added_placements.len() {
            let end = (self.added_placement_index + DFF_GEOMETRY_PLACEMENT_BATCH)
                .min(result.added_placements.len());
            for (placement, state) in &result.added_placements[self.added_placement_index..end] {
                app.placements.push(placement.clone());
                app.element_states.push(*state);
                app.outliner_labels.push(None);
            }
            self.added_placement_index = end;
            app.status_message = format!(
                "Creating chunk sibling elements: {}/{}",
                end,
                result.added_placements.len()
            );
            return false;
        }
        if self.asset_index < result.assets.len() {
            let end = (self.asset_index + 4).min(result.assets.len());
            for (name, bytes) in &result.assets[self.asset_index..end] {
                app.pending_replacement_assets
                    .insert(asset_key(name, ".dff"), (name.clone(), bytes.clone()));
                refresh_live_asset_from_editing_entry(app, name, bytes);
            }
            self.asset_index = end;
            app.status_message = format!(
                "Staging spatial DFF chunks: {}/{}",
                end,
                result.assets.len()
            );
            return false;
        }
        if !self.scene_rebuilt {
            rebuild_outliner_filter(app);
            rebuild_render_cells(app);
            invalidate_validation_cache(app);
            clear_history_for_external_change(app);
            app.autosave_next_at = 0.0;
            self.scene_rebuilt = true;
            return false;
        }
        let elapsed = self.started_at.elapsed().as_secs_f32();
        let status = format!(
            "Chunked {}/{} selected oversized DFF(s) from {} reviewed candidate(s), creating {} sibling element(s), in {elapsed:.1}s. Save to apply.",
            result.chunked,
            result.requested,
            result.scanned,
            result.added_placements.len()
        );
        app.status_message = if result.errors.is_empty() {
            status.clone()
        } else {
            format!(
                "{status} Skipped {} model(s); see the log.",
                result.errors.len()
            )
        };
        let mut log = vec![status];
        log.extend(result.errors.iter().cloned());
        set_save_log(
            app,
            if result.errors.is_empty() {
                "Oversized-element chunking completed"
            } else {
                "Oversized-element chunking completed with warnings"
            },
            log,
            !result.errors.is_empty(),
        );
        true
    }
}

pub(crate) fn update_oversized_chunk_job(app: &mut AppState) {
    let Some(mut job) = app.oversized_chunk_job.take() else {
        return;
    };
    if !job.step(app) {
        app.oversized_chunk_job = Some(job);
    }
}

pub(crate) fn open_dff_texture_duplicate_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let material = dff.selected_material;
    let Some(source_texture) = dff.raw.material_textures.get(material).cloned() else {
        app.status_message = "Select a DFF material first".to_string();
        return false;
    };
    if source_texture.trim().is_empty() {
        app.status_message = "The selected material has no texture to duplicate".to_string();
        return false;
    }
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message =
            "The selected DFF has no resolved TXD for duplicating its texture".to_string();
        return false;
    };
    let txd_key = asset_key(&txd_name, ".txd");
    let existing = app
        .txd_textures
        .iter()
        .filter(|(_, entries)| {
            entries
                .iter()
                .any(|entry| entry.txd_name.eq_ignore_ascii_case(&txd_key))
        })
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let buffer = suggested_duplicate_texture_name(&existing, source_texture.trim());
    drain_text_input();
    app.dff_texture_duplicate_dialog = Some(DffTextureDuplicateDialog {
        action: DffTextureNameAction::Duplicate,
        material,
        source_texture,
        cursor: buffer.len(),
        selection_anchor: Some(0),
        buffer,
    });
    true
}

pub(crate) fn open_dff_texture_rename_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let material = dff.selected_material;
    let Some(source_texture) = dff.raw.material_textures.get(material).cloned() else {
        app.status_message = "Select a DFF material first".to_string();
        return false;
    };
    if source_texture.trim().is_empty() {
        app.status_message = "The selected material has no texture to rename".to_string();
        return false;
    }
    if dff.txd_context.is_none() {
        app.status_message = "The selected DFF has no resolved TXD".to_string();
        return false;
    }
    let buffer = source_texture.clone();
    drain_text_input();
    app.dff_texture_duplicate_dialog = Some(DffTextureDuplicateDialog {
        action: DffTextureNameAction::RenameDff,
        material,
        source_texture,
        cursor: buffer.len(),
        selection_anchor: Some(0),
        buffer,
    });
    true
}

pub(crate) fn open_txd_texture_rename_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_ref() else {
        return false;
    };
    let Some(source_texture) = txd
        .textures
        .get(txd.selected)
        .map(|entry| entry.name.clone())
    else {
        app.status_message = "Select a TXD texture first".to_string();
        return false;
    };
    let buffer = source_texture.clone();
    drain_text_input();
    app.dff_texture_duplicate_dialog = Some(DffTextureDuplicateDialog {
        action: DffTextureNameAction::RenameTxd,
        material: txd.selected,
        source_texture,
        cursor: buffer.len(),
        selection_anchor: Some(0),
        buffer,
    });
    true
}

pub(super) fn decoded_dff_material_texture(
    app: &AppState,
    dff_name: &str,
    material: usize,
) -> Result<(String, String, u16, u16, Vec<u8>), String> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return Err("The DFF editor is no longer open".to_string());
    };
    if !dff.name.eq_ignore_ascii_case(dff_name) {
        return Err("The selected DFF changed".to_string());
    }
    let Some(texture_name) = dff
        .raw
        .material_textures
        .get(material)
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
    else {
        return Err("The selected material has no texture".to_string());
    };
    let txd_key = dff.txd_context.as_ref().map(|txd| asset_key(txd, ".txd"));
    let source = app
        .txd_textures
        .get(&lower(&texture_name))
        .and_then(|entries| {
            if let Some(txd_key) = txd_key.as_ref() {
                entries
                    .iter()
                    .find(|entry| entry.txd_name.eq_ignore_ascii_case(txd_key))
            } else {
                entries.first()
            }
        });
    let decoded = source
        .and_then(|source| {
            decode_txd_texture(source)
                .map(|(width, height, rgba)| (width, height, rgba, source.txd_name.clone()))
        })
        .or_else(|| {
            let path = app.texture_files.get(&lower(&texture_name))?;
            let bytes = fs::read(path).ok()?;
            let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
            let (width, height) = image.dimensions();
            Some((width, height, image.into_raw(), "Loose PNG".to_string()))
        });
    let Some((width, height, rgba, source_label)) = decoded else {
        return Err(if let Some(txd_key) = txd_key {
            format!("Could not decode texture '{texture_name}' from {txd_key}")
        } else {
            format!("Could not decode texture '{texture_name}'")
        });
    };
    let Ok(width_u16) = u16::try_from(width) else {
        return Err(format!("Texture '{texture_name}' is too wide to preview"));
    };
    let Ok(height_u16) = u16::try_from(height) else {
        return Err(format!("Texture '{texture_name}' is too tall to preview"));
    };
    Ok((texture_name, source_label, width_u16, height_u16, rgba))
}

pub(crate) fn open_dff_material_texture_view_dialog(
    app: &mut AppState,
    dff_name: &str,
    material: usize,
) -> bool {
    let (texture_name, source_label, width_u16, height_u16, rgba) =
        match decoded_dff_material_texture(app, dff_name, material) {
            Ok(decoded) => decoded,
            Err(error) => {
                app.status_message = error;
                return false;
            }
        };
    let texture = Texture2D::from_rgba8(width_u16, height_u16, &rgba);
    texture.set_filter(FilterMode::Nearest);
    app.dff_texture_view_dialog = Some(DffTextureViewDialog {
        texture_name,
        txd_name: source_label,
        width: width_u16,
        height: height_u16,
        texture: Some(texture),
        raw_texture: 0,
        rgba: Some(rgba),
    });
    true
}

pub(crate) fn open_dff_texture_view_dialog(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    let dff_name = dff.name.clone();
    let material = dff.selected_material;
    open_dff_material_texture_view_dialog(app, &dff_name, material)
}

pub(crate) fn open_dff_material_texture_export_picker(
    app: &mut AppState,
    dff_name: &str,
    material: usize,
) -> bool {
    let (texture_name, _, width, height, rgba) =
        match decoded_dff_material_texture(app, dff_name, material) {
            Ok(decoded) => decoded,
            Err(error) => {
                app.status_message = error;
                return false;
            }
        };
    drain_text_input();
    if app.dff_picker_rx.is_some() {
        app.status_message = "File browser is already open".to_string();
        return false;
    }
    let default_path = load_last_dff_export_dir().join(format!("{}.png", lower(&texture_name)));
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = format!("Opening texture export browser for {texture_name}...");
    thread::spawn(move || {
        let _ = tx.send((
            DffPickerKind::ExportTexturePng {
                texture_name,
                width: width as u32,
                height: height as u32,
                rgba,
            },
            choose_export_png_path(default_path),
        ));
    });
    true
}

pub(super) fn suggested_duplicate_texture_name(existing: &[String], source: &str) -> String {
    let stem = sanitize_texture_name(source);
    for number in 1usize.. {
        let suffix = if number == 1 {
            "_copy".to_string()
        } else {
            format!("_copy{number}")
        };
        let keep = GTA_SA_TEXTURE_NAME_MAX.saturating_sub(suffix.len());
        let candidate = format!("{}{}", &stem[..stem.len().min(keep)], suffix);
        if !existing
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
    }
    unreachable!()
}

pub(crate) fn editing_duplicate_selected_dff_texture(
    app: &mut AppState,
    material: usize,
    new_texture_name: &str,
) -> bool {
    let new_texture_name = sanitize_texture_name(new_texture_name);
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return false;
    };
    if material >= dff.raw.material_textures.len() {
        app.status_message = "The selected DFF material no longer exists".to_string();
        return false;
    }
    let source_texture = dff.raw.material_textures[material].clone();
    if new_texture_name.eq_ignore_ascii_case(&source_texture) {
        app.status_message =
            format!("Texture name '{new_texture_name}' must differ from the source");
        return false;
    }
    let Some(txd_name) = dff.txd_context.clone() else {
        app.status_message = "The selected DFF has no resolved TXD".to_string();
        return false;
    };
    let txd_key = asset_key(&txd_name, ".txd");
    if app
        .txd_textures
        .get(&lower(&new_texture_name))
        .is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry.txd_name.eq_ignore_ascii_case(&txd_key))
        })
    {
        app.status_message = format!("Texture '{new_texture_name}' already exists in {txd_key}");
        return false;
    }
    let native = match source_texture_native(app, &source_texture, &txd_name) {
        Ok(native) => native,
        Err(err) => {
            app.status_message = format!("Could not duplicate texture: {err}");
            return false;
        }
    };
    if let Err(err) = stage_texture_native_into_txd(app, &txd_name, &new_texture_name, &native) {
        app.status_message = format!("Could not duplicate texture: {err}");
        return false;
    }
    app.status_message = format!(
        "Duplicated texture '{source_texture}' as '{new_texture_name}' in {txd_key}; materials unchanged"
    );
    true
}

pub(super) fn dff_names_using_txd(app: &AppState, txd_name: &str) -> BTreeSet<String> {
    let txd_key = asset_key(txd_name, ".txd");
    let mut names = app
        .definitions
        .values()
        .filter(|definition| {
            definition_txd_name_from_attrs(definition)
                .is_some_and(|txd| asset_key(txd, ".txd") == txd_key)
        })
        .map(|definition| {
            let dff = definition
                .attrs
                .get("dff")
                .or_else(|| definition.attrs.get("model"))
                .map(String::as_str)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(&definition.id);
            asset_key(dff, ".dff")
        })
        .collect::<BTreeSet<_>>();
    for placement in &app.placements {
        if definition_txd_name(&app.definitions, &placement.id)
            .is_some_and(|txd| asset_key(txd, ".txd") == txd_key)
        {
            names.insert(asset_key(&placement.dff, ".dff"));
        }
    }
    let same_name_dff = asset_key(txd_name, ".dff");
    if app
        .editing
        .rows
        .iter()
        .any(|row| asset_key(&row.entry.name, ".dff") == same_name_dff)
        || find_dff_entry_for_app(app, &same_name_dff).is_some()
    {
        names.insert(same_name_dff);
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref()
        && dff
            .txd_context
            .as_ref()
            .is_some_and(|txd| asset_key(txd, ".txd") == txd_key)
    {
        names.insert(asset_key(&dff.name, ".dff"));
    }
    names
}

pub(crate) fn editing_rename_selected_dff_texture(
    app: &mut AppState,
    material: usize,
    new_texture_name: &str,
) -> bool {
    let new_texture_name = sanitize_texture_name(new_texture_name);
    let Some((source_texture, txd_name, current_dff_name)) =
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => {
                dff.raw
                    .material_textures
                    .get(material)
                    .cloned()
                    .and_then(|source| {
                        dff.txd_context
                            .clone()
                            .map(|txd| (source, txd, Some(asset_key(&dff.name, ".dff"))))
                    })
            }
            EditingAsset::Txd(txd) => txd
                .textures
                .get(material)
                .map(|texture| (texture.name.clone(), txd.name.clone(), None)),
            EditingAsset::Col(_) => None,
        })
    else {
        app.status_message = "The selected texture no longer exists".to_string();
        return false;
    };
    if new_texture_name.eq_ignore_ascii_case(&source_texture) {
        app.status_message = format!("Texture is already named '{new_texture_name}'");
        return false;
    }
    let txd_key = asset_key(&txd_name, ".txd");
    let txd_bytes = app
        .editing
        .modified_entries
        .get(&editing_key(&txd_key))
        .cloned()
        .or_else(|| {
            find_txd_entry_for_app(app, &txd_key).map(|entry| read_txd_entry_bytes(&entry))
        });
    let Some(txd_bytes) = txd_bytes else {
        app.status_message = format!("Could not locate {txd_key}");
        return false;
    };
    let updated_txd =
        match rename_texture_native_in_txd(txd_bytes, &source_texture, &new_texture_name) {
            Ok(bytes) => bytes,
            Err(err) => {
                app.status_message = format!("Could not rename texture: {err}");
                return false;
            }
        };

    let mut dff_names = dff_names_using_txd(app, &txd_key);
    if let Some(name) = current_dff_name.as_ref() {
        dff_names.insert(name.clone());
    }
    let rename = HashMap::from([(lower(&source_texture), new_texture_name.clone())]);
    let mut dff_updates = Vec::<(String, Vec<u8>, usize)>::new();
    for dff_name in dff_names {
        let result = if current_dff_name
            .as_ref()
            .is_some_and(|current| dff_name == *current)
        {
            let Some(EditingAsset::Dff(current)) = app.editing.asset.as_ref() else {
                continue;
            };
            let mut raw = current.raw.clone();
            let mut changed = raw
                .material_textures
                .iter_mut()
                .filter(|name| name.eq_ignore_ascii_case(&source_texture))
                .map(|name| {
                    *name = new_texture_name.clone();
                })
                .count();
            for group in raw
                .components
                .iter_mut()
                .filter_map(|component| component.breakable.as_mut())
                .flat_map(|breakable| breakable.groups.iter_mut())
            {
                if group.texture.eq_ignore_ascii_case(&source_texture) {
                    group.texture = new_texture_name.clone();
                    changed += 1;
                }
                if group.mask.eq_ignore_ascii_case(&source_texture) {
                    group.mask = new_texture_name.clone();
                    changed += 1;
                }
            }
            if changed == 0 {
                continue;
            }
            let frame = Path::new(&current.name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("model");
            write_normalized_dff(&raw, frame).map(|bytes| (bytes, changed))
        } else {
            let source = app
                .editing
                .modified_entries
                .get(&editing_key(&dff_name))
                .cloned()
                .or_else(|| {
                    app.pending_replacement_assets
                        .get(&editing_key(&dff_name))
                        .map(|(_, bytes)| bytes.clone())
                })
                .or_else(|| {
                    find_dff_entry_for_app(app, &dff_name).map(|entry| {
                        let mut bytes = read_img_entry(&entry);
                        bytes.truncate(dff_chunk_len(&bytes));
                        bytes
                    })
                })
                .ok_or_else(|| format!("Could not locate referenced DFF {dff_name}"));
            source.and_then(|bytes| rewrite_dff_material_textures(&bytes, &rename))
        };
        match result {
            Ok((bytes, changed)) if changed > 0 => {
                dff_updates.push((dff_name, bytes, changed));
            }
            Ok(_) => {}
            Err(err) => {
                app.status_message =
                    format!("Texture rename was not staged because {dff_name} failed: {err}");
                return false;
            }
        }
    }

    let mut replacements = Vec::with_capacity(dff_updates.len() + 1);
    replacements.push((txd_key.clone(), updated_txd.clone()));
    replacements.extend(
        dff_updates
            .iter()
            .map(|(name, bytes, _)| (name.clone(), bytes.clone())),
    );
    let wip_root = wip_root_path(&app.root);
    if let Err(err) = upsert_replacement_assets(&wip_root, &replacements) {
        app.status_message = format!("Could not stage texture rename: {err}");
        return false;
    }

    editing_stage_modified_entry(app, &txd_key, updated_txd.clone());
    for (name, bytes, _) in &dff_updates {
        editing_stage_modified_entry(app, name, bytes.clone());
    }
    if let Some(EditingAsset::Dff(current)) = app.editing.asset.as_mut() {
        for name in &mut current.raw.material_textures {
            if name.eq_ignore_ascii_case(&source_texture) {
                *name = new_texture_name.clone();
            }
        }
        for group in current
            .raw
            .components
            .iter_mut()
            .filter_map(|component| component.breakable.as_mut())
            .flat_map(|breakable| breakable.groups.iter_mut())
        {
            if group.texture.eq_ignore_ascii_case(&source_texture) {
                group.texture = new_texture_name.clone();
            }
            if group.mask.eq_ignore_ascii_case(&source_texture) {
                group.mask = new_texture_name.clone();
            }
        }
        current.dirty = false;
    }
    if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut()
        && asset_key(&txd.name, ".txd") == txd_key
    {
        let textures = txd_entries_from_bytes(&txd.name, &updated_txd);
        txd.selected = textures
            .iter()
            .position(|entry| entry.name.eq_ignore_ascii_case(&new_texture_name))
            .unwrap_or(0);
        txd.textures = textures;
        txd.scroll = 0.0;
        if !editing_txd_filtered_indices(txd, &app.material_classes).contains(&txd.selected) {
            txd.search.clear();
            txd.search_cursor = 0;
            txd.search_anchor = None;
        }
    }
    app.pending_txd_writes.insert(txd_key.clone());
    app.loaded_wip = true;
    reindex_staged_txd(app, &txd_key);
    invalidate_cached_txd_textures(app, &txd_key, None);
    let recompiled = recompile_definitions_using_txd(app, &txd_key);
    invalidate_validation_cache(app);
    editing_update_txd_preview(app);
    refresh_editing_dff_preview(app);

    let material_refs = dff_updates
        .iter()
        .map(|(_, _, changed)| *changed)
        .sum::<usize>();
    app.status_message = format!(
        "Renamed '{source_texture}' to '{new_texture_name}' in {txd_key}; updated {} DFF(s), {material_refs} material reference(s), and recompiled {recompiled} definition(s)",
        dff_updates.len()
    );
    true
}

pub(crate) fn editing_rename_selected_txd_texture(
    app: &mut AppState,
    texture: usize,
    new_texture_name: &str,
) -> bool {
    editing_rename_selected_dff_texture(app, texture, new_texture_name)
}

/// Duplicate the selected material (texture, surface properties, and
/// animation) together with all of its faces, assigning the copies to the new
/// material slot.
pub(crate) fn editing_duplicate_selected_dff_material(app: &mut AppState) -> bool {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let material = dff.selected_material;
    let dff_name = dff.name.clone();
    let material_count = dff_material_slot_count(&dff.raw);
    if material >= material_count {
        app.status_message = "Select a DFF material first".to_string();
        return false;
    }
    let new_material = match append_dff_material_slot(&mut dff.raw, material, None, true) {
        Ok(material) => material,
        Err(error) => {
            app.status_message = error;
            return false;
        }
    };
    let tris = dff
        .raw
        .triangles
        .iter()
        .copied()
        .filter(|tri| tri.material as usize == material)
        .collect::<Vec<_>>();
    let mut remap = BTreeMap::<usize, usize>::new();
    let mut duplicated = 0usize;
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
        dff.raw.triangles.push(Tri {
            a: dst[0],
            b: dst[1],
            c: dst[2],
            material: new_material as u16,
        });
        duplicated += 1;
    }
    dff.selected_material = new_material;
    dff.selected_2dfx = None;
    dff.material_scroll = new_material as f32;
    sync_dff_uv_editor_material(dff);
    dff.dirty = true;
    let source_key = material_emitter_key(&dff_name, material);
    if let Some(emitter) = app.material_emitters.get(&source_key).copied() {
        let target_key = material_emitter_key(&dff_name, new_material);
        app.material_emitters.insert(target_key, emitter);
    }
    if let Some(casts_shadow) = app.shadow_casting.get(&source_key).copied() {
        let target_key = material_emitter_key(&dff_name, new_material);
        app.shadow_casting.insert(target_key, casts_shadow);
    }
    app.status_message = format!(
        "Duplicated material #{material:02} to #{new_material:02} with {duplicated} face(s)"
    );
    refresh_editing_dff_preview(app);
    true
}

pub(crate) fn set_selected_editing_dff_boolean_box_position(
    app: &mut AppState,
    position: V3,
) -> Result<(), String> {
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return Err("Open a DFF in Editing first".to_string());
    };
    let Some(cutter) = dff.boolean_box.as_mut() else {
        return Err("Add a boolean cutter first".to_string());
    };
    cutter.center = position;
    app.status_message = "Moved DFF boolean cutter".to_string();
    Ok(())
}

pub(crate) fn set_selected_editing_dff_2dfx_position(
    app: &mut AppState,
    position: V3,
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
    effect.position = position;
    dff.dirty = true;
    app.status_message = format!("Moved DFF 2DFX {}", idx + 1);
    Ok(())
}

pub(super) fn dff_2dfx_default_light_payload() -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&[255, 240, 190, 255]);
    for value in [60.0f32, 12.0, 0.75, 0.0] {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    payload.extend_from_slice(&[0, 1, 0, 0, 0x40]);
    let mut corona = [0u8; 24];
    let corona_name = b"coronastar";
    corona[..corona_name.len()].copy_from_slice(corona_name);
    payload.extend_from_slice(&corona);
    payload.extend_from_slice(&[0u8; 24]);
    payload.extend_from_slice(&[0, 0]);
    payload.push(0);
    payload
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DffCoronaPreset {
    pub(super) label: &'static str,
    pub(super) detail: &'static str,
    pub(super) color: [u8; 4],
    pub(super) far_clip: f32,
    pub(super) pointlight_range: f32,
    pub(super) corona_size: f32,
    pub(super) shadow_size: f32,
    pub(super) show_mode: u8,
    pub(super) reflection: u8,
    pub(super) flare_type: u8,
    pub(super) shadow_multiplier: u8,
    pub(super) flags1: u8,
    pub(super) shadow_z_distance: u8,
    pub(super) flags2: u8,
    pub(super) look_direction: [u8; 3],
}

pub(super) const DFF_CORONA_PRESETS: [DffCoronaPreset; 10] = [
    DffCoronaPreset {
        label: "Traffic Light — Red",
        detail: "Stock traffic state; pair with native traffic-light behavior",
        color: [255, 0, 0, 200],
        far_clip: 100.0,
        pointlight_range: 18.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 7,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Traffic Light — Amber",
        detail: "Stock traffic state; pair with native traffic-light behavior",
        color: [255, 210, 52, 200],
        far_clip: 100.0,
        pointlight_range: 18.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 7,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Traffic Light — Green",
        detail: "Stock traffic state; pair with native traffic-light behavior",
        color: [0, 255, 0, 200],
        far_clip: 100.0,
        pointlight_range: 18.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 7,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Street Lamp — Warm",
        detail: "Orange night lamp with point light and ground shadow",
        color: [249, 145, 34, 200],
        far_clip: 100.0,
        pointlight_range: 12.0,
        corona_size: 1.25,
        shadow_size: 8.0,
        show_mode: 0,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Street Lamp — White",
        detail: "White night lamp with point light and ground shadow",
        color: [255, 255, 255, 200],
        far_clip: 100.0,
        pointlight_range: 12.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 0,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Bollard / Path Light",
        detail: "Compact white night light for low fixtures",
        color: [255, 255, 255, 200],
        far_clip: 180.0,
        pointlight_range: 12.0,
        corona_size: 0.45,
        shadow_size: 6.0,
        show_mode: 0,
        reflection: 1,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0x04,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Warning Flasher — Amber",
        detail: "Alternating roadblock warning-light behavior",
        color: [255, 65, 28, 200],
        far_clip: 100.0,
        pointlight_range: 12.0,
        corona_size: 0.4,
        shadow_size: 0.0,
        show_mode: 6,
        reflection: 0,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x43,
        shadow_z_distance: 0,
        flags2: 0,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Rail Crossing — Red",
        detail: "Train-crossing controlled red warning light",
        color: [255, 0, 0, 200],
        far_clip: 100.0,
        pointlight_range: 18.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 8,
        reflection: 0,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x60,
        shadow_z_distance: 0,
        flags2: 0,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Airport Sequence — Red",
        detail: "Fast sequential flash for runway and obstruction lights",
        color: [148, 0, 0, 200],
        far_clip: 100.0,
        pointlight_range: 1.5,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 3,
        reflection: 0,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0,
        look_direction: [0, 0, 100],
    },
    DffCoronaPreset {
        label: "Decorative Lamp — Random",
        detail: "Soft decorative light with randomized flashing",
        color: [225, 185, 149, 200],
        far_clip: 62.0,
        pointlight_range: 5.0,
        corona_size: 0.6,
        shadow_size: 8.0,
        show_mode: 1,
        reflection: 0,
        flare_type: 0,
        shadow_multiplier: 40,
        flags1: 0x42,
        shadow_z_distance: 0,
        flags2: 0,
        look_direction: [0, 0, 100],
    },
];

pub(super) fn dff_2dfx_corona_preset_payload(preset: DffCoronaPreset) -> Vec<u8> {
    let mut payload = vec![0u8; 80];
    payload[0..4].copy_from_slice(&preset.color);
    for (offset, value) in [
        (4, preset.far_clip),
        (8, preset.pointlight_range),
        (12, preset.corona_size),
        (16, preset.shadow_size),
    ] {
        payload[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    payload[20] = preset.show_mode;
    payload[21] = preset.reflection;
    payload[22] = preset.flare_type;
    payload[23] = preset.shadow_multiplier;
    payload[24] = preset.flags1;
    write_fixed_string(&mut payload, 25, 24, "coronastar");
    write_fixed_string(&mut payload, 49, 24, "shad_exp");
    payload[73] = preset.shadow_z_distance;
    payload[74] = preset.flags2;
    payload[75..78].copy_from_slice(&preset.look_direction);
    payload
}

pub(super) fn dff_2dfx_corona_preset(effect: &Dff2dEffect) -> Option<DffCoronaPreset> {
    (effect.effect_id == 0).then_some(())?;
    DFF_CORONA_PRESETS
        .iter()
        .copied()
        .find(|preset| effect.payload == dff_2dfx_corona_preset_payload(*preset))
}

pub(super) fn dff_2dfx_traffic_color_label(effect: &Dff2dEffect) -> Option<&'static str> {
    if effect.effect_id != 0 || effect.payload.get(20).copied() != Some(7) {
        return None;
    }
    let red = effect.payload.first().copied().unwrap_or(0);
    let green = effect.payload.get(1).copied().unwrap_or(0);
    Some(if red > 200 {
        if green > 100 { "Amber" } else { "Red" }
    } else {
        "Green"
    })
}

pub(super) fn dff_2dfx_light_color_label(effect: &Dff2dEffect) -> String {
    let [red, green, blue] = [
        effect.payload.first().copied().unwrap_or(0),
        effect.payload.get(1).copied().unwrap_or(0),
        effect.payload.get(2).copied().unwrap_or(0),
    ];
    if red >= 235 && green >= 225 && blue >= 215 {
        "White".to_string()
    } else if red >= 210 && green >= 90 && green > blue.saturating_add(30) {
        "Warm".to_string()
    } else if red >= 180 && red > green.saturating_add(70) {
        "Red".to_string()
    } else if green >= 180 && green > red.saturating_add(40) {
        "Green".to_string()
    } else if blue >= 180 && blue > red.saturating_add(40) {
        "Blue".to_string()
    } else {
        format!("RGB {red}/{green}/{blue}")
    }
}

pub(super) fn dff_2dfx_traffic_groups(effects: &[Dff2dEffect]) -> Vec<Vec<usize>> {
    let mut groups = Vec::<Vec<usize>>::new();
    let mut current = Vec::<usize>::new();
    let mut seen = [false; 3];

    for (index, effect) in effects.iter().enumerate() {
        let Some(color) = dff_2dfx_traffic_color_label(effect) else {
            continue;
        };
        let color_index = match color {
            "Red" => 0,
            "Amber" => 1,
            _ => 2,
        };
        if seen[color_index] && !current.is_empty() {
            groups.push(std::mem::take(&mut current));
            seen = [false; 3];
        }
        current.push(index);
        seen[color_index] = true;
        if seen.into_iter().all(|present| present) {
            groups.push(std::mem::take(&mut current));
            seen = [false; 3];
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

pub(super) fn dff_2dfx_traffic_head_label(
    effects: &[Dff2dEffect],
    effect_index: usize,
) -> Option<String> {
    dff_2dfx_traffic_color_label(effects.get(effect_index)?)?;
    let groups = dff_2dfx_traffic_groups(effects);
    let target_group = groups
        .iter()
        .position(|group| group.contains(&effect_index))?;
    if groups.len() == 1 {
        return None;
    }

    let mut ordered = groups
        .iter()
        .enumerate()
        .map(|(group_index, group)| {
            let average_z = group
                .iter()
                .filter_map(|index| effects.get(*index))
                .map(|effect| effect.position.z)
                .sum::<f32>()
                / group.len().max(1) as f32;
            (group_index, average_z)
        })
        .collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        right
            .1
            .total_cmp(&left.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    let vertical_range = ordered
        .first()
        .zip(ordered.last())
        .map(|(top, bottom)| top.1 - bottom.1)
        .unwrap_or(0.0);
    let vertical_rank = ordered
        .iter()
        .position(|(group_index, _)| *group_index == target_group)
        .unwrap_or(target_group);

    if vertical_range >= 0.25 {
        return Some(match (groups.len(), vertical_rank) {
            (2, 0) => "Upper".to_string(),
            (2, _) => "Lower".to_string(),
            (3, 0) => "Upper".to_string(),
            (3, 1) => "Middle".to_string(),
            (3, _) => "Lower".to_string(),
            _ => format!("Head {}", vertical_rank + 1),
        });
    }
    Some(format!("Head {}", target_group + 1))
}

pub(super) fn dff_2dfx_effect_display_name(effects: &[Dff2dEffect], effect_index: usize) -> String {
    let Some(effect) = effects.get(effect_index) else {
        return "Unknown".to_string();
    };
    if effect.effect_id == 1 {
        let name = fixed_string(&effect.payload, 0, 24);
        return if name.is_empty() {
            "Particle".to_string()
        } else {
            format!("Particle — {name}")
        };
    }
    if let Some(color) = dff_2dfx_traffic_color_label(effect) {
        return match dff_2dfx_traffic_head_label(effects, effect_index) {
            Some(head) => format!("{head} Traffic Light — {color}"),
            None => format!("Traffic Light — {color}"),
        };
    }
    if let Some(preset) = dff_2dfx_corona_preset(effect) {
        return preset.label.to_string();
    }
    if effect.effect_id == 0 {
        if dff_2dfx_is_generated_corona(effect) {
            return format!("Generated Corona — {}", dff_2dfx_light_color_label(effect));
        }
        let kind = match effect.payload.get(20).copied().unwrap_or(0) {
            0 => "Street / Path Light",
            1 => "Decorative Lamp",
            3 => "Airport Sequence",
            6 => "Warning Flasher",
            8 => "Rail Crossing",
            _ => "Corona",
        };
        return format!("{kind} — {}", dff_2dfx_light_color_label(effect));
    }
    dff_2dfx_label(effect.effect_id).to_string()
}

pub(crate) fn add_dff_2dfx_corona_preset(app: &mut AppState, preset_index: usize) -> bool {
    let Some(preset) = DFF_CORONA_PRESETS.get(preset_index).copied() else {
        return false;
    };
    let (dff_name, used_selected_effect, used_selected_face) = {
        let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
            return false;
        };
        let used_selected_effect = dff
            .selected_2dfx
            .is_some_and(|idx| dff.raw.effects_2dfx.get(idx).is_some());
        let position = dff_2dfx_default_position(dff);
        let used_selected_face = !used_selected_effect && dff.selected_face.is_some();
        dff.raw.effects_2dfx.push(Dff2dEffect {
            position,
            effect_id: 0,
            payload: dff_2dfx_corona_preset_payload(preset),
        });
        dff.selected_2dfx = dff.raw.effects_2dfx.len().checked_sub(1);
        dff.dff_2dfx_corona_preset_picker_open = false;
        dff.dirty = true;
        (dff.name.clone(), used_selected_effect, used_selected_face)
    };
    let placement = if used_selected_effect {
        "selected 2DFX"
    } else if used_selected_face {
        "selected face"
    } else {
        "model center"
    };
    app.status_message = if preset.show_mode == 7 {
        let binding = ensure_traffic_native_model_for_dff(app, &dff_name);
        format!("Added {} at {placement}; {binding}", preset.label)
    } else {
        format!("Added {} at {placement}", preset.label)
    };
    true
}

pub(super) const DFF_GENERATED_CORONA_MARKER: &[u8] = b"eagle.generated.corona";
pub(super) const DFF_GENERATED_CORONA_LOOK_MARKER: &[u8; 3] = b"EGL";
pub(super) const DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER: &[u8; 6] = b"EGLGEN";
pub(super) const DFF_GENERATED_CORONA_FLAGS2_MARKER: u8 = 0xA0;
pub(super) const DFF_GENERATED_CORONA_FLAGS2_MARKER_MASK: u8 = 0xE0;
pub(super) const DFF_GENERATED_GAME_COLOR_LIFT: f32 = 0.72;
pub(super) const DFF_GENERATED_CORONA_ALPHA: u8 = 255;
pub(super) const DFF_GENERATED_CORONA_SIZE: f32 = 0.40;
pub(super) const DFF_GENERATED_SHADOW_SIZE: f32 = 14.0;
pub(super) const DFF_GENERATED_POINTLIGHT_HEIGHT_MULTIPLIER: f32 = 2.75;
pub(super) const DFF_GENERATED_POINTLIGHT_RANGE_ADDITIVE: f32 = 8.0;
pub(super) const DFF_GENERATED_POINTLIGHT_RANGE_MAX: f32 = 192.0;
pub(crate) const DFF_GENERATED_EDITOR_CORONA_SCALE: f32 = 0.12;
pub(crate) const DFF_GENERATED_EDITOR_POINTLIGHT_SCALE: f32 = 0.12;
pub(super) const DFF_2DFX_LIGHT_FLAGS_1_OFFSET: usize = 24;
pub(super) const DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET: usize = 49;
pub(super) const DFF_2DFX_LIGHT_TEXTURE_NAME_LEN: usize = 24;
pub(super) const DFF_2DFX_LIGHT_SHADOW_TEXTURE_TAIL_MARKER_OFFSET: usize =
    DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET + 9;
pub(super) const DFF_2DFX_LIGHT_FLAGS_2_OFFSET: usize = 74;
pub(super) const DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET: usize = 75;

pub(crate) fn dff_2dfx_is_generated_corona(effect: &Dff2dEffect) -> bool {
    effect.effect_id == 0
        && (effect
            .payload
            .get(
                DFF_2DFX_LIGHT_SHADOW_TEXTURE_TAIL_MARKER_OFFSET
                    ..DFF_2DFX_LIGHT_SHADOW_TEXTURE_TAIL_MARKER_OFFSET
                        + DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER.len(),
            )
            .is_some_and(|value| value == DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER)
            // Backward compatibility: versions that tagged Flags2 used bits
            // that SA interprets as blinking flags. Recognize those entries so
            // Regenerate removes the bad flags and rewrites a stock-safe light.
            || (effect
                .payload
                .get(DFF_2DFX_LIGHT_FLAGS_2_OFFSET)
                .copied()
                .unwrap_or(0)
                & DFF_GENERATED_CORONA_FLAGS2_MARKER_MASK)
                == DFF_GENERATED_CORONA_FLAGS2_MARKER
            || effect
            .payload
            .get(
                DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET
                    ..DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET
                        + DFF_GENERATED_CORONA_LOOK_MARKER.len(),
            )
            .is_some_and(|value| value == DFF_GENERATED_CORONA_LOOK_MARKER)
            // Backward compatibility: replace coronas generated by versions
            // that stored the marker in the shadow texture slot.
            || effect
                .payload
                .get(
                    DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET
                        ..DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET
                            + DFF_GENERATED_CORONA_MARKER.len(),
                )
                .is_some_and(|value| value == DFF_GENERATED_CORONA_MARKER))
}

pub(super) fn dff_2dfx_generated_corona(source: PointEmitterCoronaSource) -> Dff2dEffect {
    let mut payload = dff_2dfx_default_light_payload();
    for (channel, value) in [source.color.x, source.color.y, source.color.z]
        .into_iter()
        .enumerate()
    {
        // The game stores 2DFX color in only eight bits per channel, so a
        // conventional exposure multiplier has almost no effect on warm
        // streetlights whose red channel is already saturated. Lift every
        // channel toward white instead, preserving the authored hue while
        // giving both the corona and the point-light projection more energy.
        let value = value.clamp(0.0, 1.0);
        let lifted = value + (1.0 - value) * DFF_GENERATED_GAME_COLOR_LIFT;
        payload[channel] = (lifted * 255.0).round() as u8;
    }
    payload[3] = DFF_GENERATED_CORONA_ALPHA;
    payload[4..8].copy_from_slice(&100.0f32.to_le_bytes());
    payload[12..16].copy_from_slice(&DFF_GENERATED_CORONA_SIZE.to_le_bytes());
    // Match stock SA streetlights: the exponential shadow texture produces
    // the visible pool on roads while the pointlight range illuminates nearby
    // dynamic entities such as vehicles.
    payload[16..20].copy_from_slice(&DFF_GENERATED_SHADOW_SIZE.to_le_bytes());
    payload[23] = 80;
    // Editor emitter falloff is authored for the vertex-bake radius. SA keeps
    // full point-light strength only through the inner half of the runtime
    // radius, so infer a ground-reaching radius from the emitter's height over
    // the DFF base and add a small footprint margin. Vertex-bake falloff is a
    // separate authored distance and does not determine the compact 2DFX pool.
    let pointlight_range = if source.range <= 0.0 {
        0.0
    } else {
        let ground_reaching = source.height_above_model_base
            * DFF_GENERATED_POINTLIGHT_HEIGHT_MULTIPLIER
            + DFF_GENERATED_POINTLIGHT_RANGE_ADDITIVE;
        ground_reaching.clamp(4.0, DFF_GENERATED_POINTLIGHT_RANGE_MAX)
    };
    payload[8..12].copy_from_slice(&pointlight_range.to_le_bytes());
    payload[DFF_2DFX_LIGHT_FLAGS_1_OFFSET] =
        0x02 | if source.day { 0x20 } else { 0 } | if source.night { 0x40 } else { 0 };
    let marker_field = &mut payload[DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET
        ..DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET + DFF_2DFX_LIGHT_TEXTURE_NAME_LEN];
    marker_field.fill(0);
    marker_field[..8].copy_from_slice(b"shad_exp");
    // Keep the generated marker after shad_exp's null terminator. RenderWare
    // reads this field as a C string, so these tail bytes are ignored by SA.
    // Flags2 must stay exactly 0x04: 0x20 is the Blinking3 bit and causes the
    // point light to be disabled for 63 of every 64 frames.
    marker_field[9..9 + DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER.len()]
        .copy_from_slice(DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER);
    payload[DFF_2DFX_LIGHT_FLAGS_2_OFFSET] = 0x04;
    payload.resize(80, 0);
    payload[DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET] = 0;
    payload[DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET + 1] = 0;
    payload[DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET + 2] = 100;
    Dff2dEffect {
        position: source.position,
        effect_id: 0,
        payload,
    }
}

pub(super) fn generated_coronas_for_raw(
    emitters: &HashMap<String, MaterialEmitter>,
    dff_name: &str,
    raw: &RawMesh,
) -> Vec<Dff2dEffect> {
    dff_point_emitter_corona_sources(emitters, dff_name, raw)
        .into_iter()
        .map(dff_2dfx_generated_corona)
        .collect()
}

pub(super) fn replace_generated_coronas(
    raw: &mut RawMesh,
    generated: Vec<Dff2dEffect>,
) -> (usize, usize) {
    let previous = raw
        .effects_2dfx
        .iter()
        .filter(|effect| dff_2dfx_is_generated_corona(effect))
        .count();
    raw.effects_2dfx
        .retain(|effect| !dff_2dfx_is_generated_corona(effect));
    let created = generated.len();
    raw.effects_2dfx.extend(generated);
    (previous, created)
}

pub(crate) fn regenerate_dff_2dfx_coronas(app: &mut AppState) -> bool {
    let generated = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => {
            generated_coronas_for_raw(&app.material_emitters, &dff.name, &dff.raw)
        }
        _ => return false,
    };
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() else {
        return false;
    };
    let selected_manual = dff
        .selected_2dfx
        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
        .filter(|effect| !dff_2dfx_is_generated_corona(effect))
        .cloned();
    let (previous, created) = replace_generated_coronas(&mut dff.raw, generated);
    dff.selected_2dfx = selected_manual.as_ref().and_then(|selected| {
        dff.raw
            .effects_2dfx
            .iter()
            .position(|effect| effect == selected)
    });
    let changed = previous > 0 || created > 0;
    if changed {
        dff.dirty = true;
        app.status_message = format!(
            "Regenerated {created} 2DFX corona(s); replaced {previous} generated corona(s)"
        );
    } else {
        app.status_message = "No enabled point-light emitter groups found for this DFF".to_string();
    }
    changed
}

pub(super) struct CoronaGenerationContext {
    pub(super) root: PathBuf,
    pub(super) emitters: HashMap<String, MaterialEmitter>,
    pub(super) byte_overrides: BTreeMap<String, (String, Vec<u8>)>,
    pub(super) raw_overrides: BTreeMap<String, (String, RawMesh)>,
    pub(super) vertex_mesh_overrides: BTreeMap<String, Vec<(String, RenderMesh)>>,
    pub(super) deleted_assets: HashSet<String>,
    pub(super) building_dffs: HashSet<String>,
}

#[derive(Clone)]
pub(super) struct CoronaGenerationReplacement {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
    pub(super) raw: RawMesh,
    pub(super) preserved_vertex_mesh_keys: Vec<String>,
}

pub(super) struct CoronaGenerationResult {
    pub(super) replacements: Vec<CoronaGenerationReplacement>,
    pub(super) texture_files: HashMap<String, PathBuf>,
    pub(super) removed: usize,
    pub(super) created: usize,
    pub(super) scanned: usize,
}

pub(super) fn collect_global_corona_dff_sources(
    context: &CoronaGenerationContext,
) -> Result<BTreeMap<String, (String, Vec<u8>)>, String> {
    let mut sources = BTreeMap::<String, (String, Vec<u8>)>::new();
    for img_path in collect_resource_img_files(&context.root) {
        if img_path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(REPLACEMENT_IMG))
        {
            continue;
        }
        for entry in parse_img(&img_path) {
            if !lower(&entry.name).ends_with(".dff") {
                continue;
            }
            let key = asset_key(&entry.name, ".dff");
            if context.deleted_assets.contains(&key) {
                continue;
            }
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(replacement_entry_len(&entry.name, &bytes));
            sources.entry(key).or_insert((entry.name, bytes));
        }
    }
    for dir in ["models", "Models", "imgs", "Imgs"] {
        let path = context.root.join(dir);
        if !path.exists() {
            continue;
        }
        for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file()
                || !entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("dff"))
            {
                continue;
            }
            let Some(name) = entry.path().file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let key = asset_key(name, ".dff");
            if context.deleted_assets.contains(&key) {
                continue;
            }
            let bytes = fs::read(entry.path())
                .map_err(|err| format!("Could not read {}: {err}", entry.path().display()))?;
            sources.insert(key, (name.to_string(), bytes));
        }
    }
    for replacement_root in [&context.root, &wip_root_path(&context.root)] {
        let path = replacement_root.join("imgs").join(REPLACEMENT_IMG);
        for entry in parse_img(&path) {
            if !lower(&entry.name).ends_with(".dff") {
                continue;
            }
            let key = asset_key(&entry.name, ".dff");
            if context.deleted_assets.contains(&key) {
                continue;
            }
            let mut bytes = read_img_entry(&entry);
            bytes.truncate(replacement_entry_len(&entry.name, &bytes));
            sources.insert(key, (entry.name, bytes));
        }
    }
    for (key, (name, bytes)) in &context.byte_overrides {
        if lower(name).ends_with(".dff") && !context.deleted_assets.contains(key) {
            sources.insert(key.clone(), (name.clone(), bytes.clone()));
        }
    }
    Ok(sources)
}

pub(super) fn generate_all_dff_2dfx_coronas(
    context: CoronaGenerationContext,
    progress: &mpsc::Sender<String>,
) -> Result<CoronaGenerationResult, String> {
    // Texture discovery is shared by every live DFF refresh. Do it once on the
    // worker instead of rescanning the resource tree for each replacement on
    // the render thread.
    let _ = progress.send("2DFX corona generation: indexing textures".to_string());
    let texture_files = collect_texture_files(&context.root);
    let mut sources = collect_global_corona_dff_sources(&context)?;
    for key in context.raw_overrides.keys() {
        sources.remove(key);
    }
    let total = sources.len() + context.raw_overrides.len();
    let mut replacements = Vec::<CoronaGenerationReplacement>::new();
    let mut removed = 0usize;
    let mut created = 0usize;
    let mut scanned = 0usize;

    let mut process_raw = |name: String, mut raw: RawMesh| -> Result<(), String> {
        scanned += 1;
        if scanned == 1 || scanned % 16 == 0 || scanned == total {
            let _ = progress.send(format!(
                "2DFX corona generation: processing DFF {scanned}/{total}"
            ));
        }
        let key = asset_key(&name, ".dff");
        let mut preserved_vertex_mesh_keys = Vec::new();
        if let Some(runtime_meshes) = context.vertex_mesh_overrides.get(&key) {
            let mesh_refs = runtime_meshes
                .iter()
                .map(|(_, mesh)| mesh)
                .collect::<Vec<_>>();
            apply_runtime_vertex_meshes_to_raw(&mesh_refs, &mut raw).map_err(|err| {
                format!("Could not preserve unsaved vertex lighting for {name}: {err}")
            })?;
            preserved_vertex_mesh_keys
                .extend(runtime_meshes.iter().map(|(mesh_key, _)| mesh_key.clone()));
        }
        let generated = generated_coronas_for_raw(&context.emitters, &name, &raw);
        let (old_count, new_count) = replace_generated_coronas(&mut raw, generated);
        if old_count == 0 && new_count == 0 {
            return Ok(());
        }
        let frame = Path::new(&name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("model");
        let options = DffWriteOptions {
            include_normals: !context.building_dffs.contains(&asset_key(&name, ".dff")),
            include_bin_mesh: true,
        };
        let bytes = write_normalized_dff_with_options(&raw, frame, options)
            .map_err(|err| format!("Could not generate 2DFX coronas for {name}: {err}"))?;
        // Keep the exact normalized mesh represented by the staged bytes so
        // the batched live preview matches what Save will write.
        let raw = parse_dff_mesh(&bytes);
        removed += old_count;
        created += new_count;
        replacements.push(CoronaGenerationReplacement {
            name,
            bytes,
            raw,
            preserved_vertex_mesh_keys,
        });
        Ok(())
    };
    for (_, (name, bytes)) in sources {
        process_raw(name, parse_dff_mesh(&bytes))?;
    }
    for (_, (name, raw)) in context.raw_overrides {
        process_raw(name, raw)?;
    }
    Ok(CoronaGenerationResult {
        replacements,
        texture_files,
        removed,
        created,
        scanned,
    })
}

pub(crate) struct CoronaGenerationJob {
    pub(super) rx: mpsc::Receiver<Result<CoronaGenerationResult, String>>,
    pub(super) progress_rx: mpsc::Receiver<String>,
    pub(super) result: Option<CoronaGenerationResult>,
    pub(super) refresh_index: usize,
    pub(super) started_at: Instant,
}

pub(super) const CORONA_REFRESH_BATCH_MIN: usize = 2;
pub(super) const CORONA_REFRESH_BATCH_LIMIT: usize = 8;
pub(super) const CORONA_REFRESH_FRAME_BUDGET: Duration = Duration::from_millis(6);

impl CoronaGenerationJob {
    pub(super) fn new(context: CoronaGenerationContext) -> Self {
        let (tx, rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        thread::spawn(move || {
            let result =
                std::panic::catch_unwind(|| generate_all_dff_2dfx_coronas(context, &progress_tx))
                    .map_err(|panic| {
                        panic
                            .downcast_ref::<&str>()
                            .map(|message| (*message).to_string())
                            .or_else(|| panic.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "unknown 2DFX corona generation panic".to_string())
                    })
                    .and_then(|result| result);
            let _ = tx.send(result);
        });
        Self {
            rx,
            progress_rx,
            result: None,
            refresh_index: 0,
            started_at: Instant::now(),
        }
    }

    pub(super) fn step(&mut self, app: &mut AppState) -> bool {
        if let Some(message) = self.progress_rx.try_iter().last() {
            app.status_message = message;
        }
        if self.result.is_none() {
            match self.rx.try_recv() {
                Ok(Ok(result)) => {
                    self.result = Some(result);
                }
                Ok(Err(err)) => {
                    app.status_message = format!("2DFX corona generation failed: {err}");
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    app.status_message = "2DFX corona generation worker disconnected".to_string();
                    return true;
                }
            }
        }
        let result = self
            .result
            .as_ref()
            .expect("corona generation result is set");
        if self.refresh_index < result.replacements.len() {
            let refresh_started = Instant::now();
            let mut refreshed_this_frame = 0usize;
            let mut rebuilt_mesh = false;
            while let Some(replacement) = result.replacements.get(self.refresh_index) {
                let key = editing_key(&replacement.name);
                let open_dirty = matches!(
                    app.editing.asset.as_ref(),
                    Some(EditingAsset::Dff(dff))
                        if editing_key(&dff.name) == key && dff.dirty
                );
                if open_dirty || app.editing.modified_entries.contains_key(&key) {
                    app.editing
                        .modified_entries
                        .insert(key.clone(), replacement.bytes.clone());
                } else {
                    app.pending_replacement_assets.insert(
                        key.clone(),
                        (replacement.name.clone(), replacement.bytes.clone()),
                    );
                }
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                    && editing_key(&dff.name) == key
                {
                    dff.raw.effects_2dfx = replacement.raw.effects_2dfx.clone();
                    dff.raw.prelit_colors = replacement.raw.prelit_colors.clone();
                    dff.raw.night_prelit_colors = replacement.raw.night_prelit_colors.clone();
                    dff.selected_2dfx = None;
                    dff.dirty = false;
                }
                for mesh_key in &replacement.preserved_vertex_mesh_keys {
                    app.pending_vertex_light_meshes.remove(mesh_key);
                    app.vertex_paint_dirty_meshes.remove(mesh_key);
                }
                rebuilt_mesh |= refresh_live_dff_from_raw(
                    app,
                    &replacement.name,
                    &replacement.raw,
                    &result.texture_files,
                );
                self.refresh_index += 1;
                refreshed_this_frame += 1;
                if refreshed_this_frame >= CORONA_REFRESH_BATCH_LIMIT
                    || (refreshed_this_frame >= CORONA_REFRESH_BATCH_MIN
                        && refresh_started.elapsed() >= CORONA_REFRESH_FRAME_BUDGET)
                {
                    break;
                }
            }
            if rebuilt_mesh {
                // Rebuilding the spatial/render batches once per DFF dominated
                // large 2DFX jobs. All meshes refreshed above become visible in
                // a single scene rebuild for this bounded frame batch.
                rebuild_render_cells(app);
            }
            app.status_message = format!(
                "2DFX corona generation: refreshing DFFs {}/{}",
                self.refresh_index,
                result.replacements.len()
            );
            return false;
        }
        let elapsed = self.started_at.elapsed().as_secs_f32();
        if result.replacements.is_empty() {
            app.status_message = format!(
                "2DFX corona generation scanned {} DFF(s) in {elapsed:.1}s; no enabled point-light emitter groups found",
                result.scanned
            );
        } else {
            clear_history_for_external_change(app);
            app.status_message = format!(
                "Regenerated {} 2DFX corona light(s) across {} DFF(s) in {elapsed:.1}s; replaced {} generated light(s). Save to apply. Undo history cleared.",
                result.created,
                result.replacements.len(),
                result.removed
            );
        }
        true
    }
}

pub(crate) fn regenerate_all_dff_2dfx_coronas(app: &mut AppState) -> bool {
    if app.corona_generation_job.is_some()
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
            "2DFX corona generation cannot start while another asset writer is running."
                .to_string();
        return false;
    }
    let mut byte_overrides = app.pending_replacement_assets.clone();
    for (key, bytes) in &app.editing.modified_entries {
        if app.editing.deleted_entries.contains(key) || !key.ends_with(".dff") {
            continue;
        }
        let name = app
            .editing
            .rows
            .iter()
            .find(|row| lower(&row.entry.name) == *key)
            .map(|row| row.entry.name.clone())
            .unwrap_or_else(|| key.clone());
        byte_overrides.insert(key.clone(), (name, bytes.clone()));
    }
    let mut raw_overrides = BTreeMap::new();
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref()
        && dff.dirty
    {
        raw_overrides.insert(editing_key(&dff.name), (dff.name.clone(), dff.raw.clone()));
    }
    let mut vertex_mesh_overrides = BTreeMap::<String, Vec<(String, RenderMesh)>>::new();
    for mesh_key in &app.pending_vertex_light_meshes {
        let Some(mesh) = app.meshes.get(mesh_key) else {
            continue;
        };
        let dff_name = mesh_key.split('|').next().unwrap_or(mesh_key);
        vertex_mesh_overrides
            .entry(asset_key(dff_name, ".dff"))
            .or_default()
            .push((mesh_key.clone(), mesh.clone()));
    }
    let context = CoronaGenerationContext {
        root: app.root.clone(),
        emitters: app.material_emitters.clone(),
        byte_overrides,
        raw_overrides,
        vertex_mesh_overrides,
        deleted_assets: app.pending_asset_deletes.clone(),
        building_dffs: building_dff_set(app),
    };
    app.corona_generation_job = Some(CoronaGenerationJob::new(context));
    app.status_message = "2DFX corona generation started in background...".to_string();
    true
}

pub(crate) fn update_corona_generation_job(app: &mut AppState) {
    let Some(mut job) = app.corona_generation_job.take() else {
        return;
    };
    if !job.step(app) {
        app.corona_generation_job = Some(job);
    }
}

#[derive(Clone)]
pub(super) struct CollisionGenerationSource {
    pub(super) dff_name: String,
    pub(super) col_name: String,
    pub(super) txd_name: Option<String>,
    pub(super) raw_override: Option<RawMesh>,
    pub(super) lod_only: bool,
    pub(super) definition_ids_to_assign: Vec<String>,
}

#[derive(Clone)]
pub(super) struct CollisionGenerationContext {
    pub(super) root: PathBuf,
    pub(super) sources: Vec<CollisionGenerationSource>,
    pub(super) byte_overrides: BTreeMap<String, (String, Vec<u8>)>,
    pub(super) material_classes: TextureMaterialClasses,
    pub(super) txd_textures: TxdTextureIndex,
    pub(super) preset: CollisionGenerationPreset,
    pub(super) fallback_material: u8,
}

pub(super) struct GeneratedCollisionAsset {
    pub(super) col_name: String,
    pub(super) mesh: CollisionMesh,
    pub(super) bytes: Vec<u8>,
    pub(super) definition_ids_to_assign: Vec<String>,
}

pub(super) struct CollisionGenerationBatchResult {
    pub(super) generated: Vec<GeneratedCollisionAsset>,
    pub(super) delete_keys: Vec<String>,
    pub(super) discarded_backed_flat_components: usize,
    pub(super) errors: Vec<String>,
}

pub(super) struct CollisionGenerationEntryIndex {
    pub(super) dffs: HashMap<String, ImgEntry>,
    pub(super) cols: HashMap<String, ImgEntry>,
}

pub(super) struct CollisionGenerationSourceResult {
    pub(super) generated: Option<GeneratedCollisionAsset>,
    pub(super) discarded_backed_flat_components: usize,
    pub(super) errors: Vec<String>,
}

pub(super) const COLLISION_GENERATION_MAX_WORKERS: usize = 8;
pub(super) const COLLISION_GENERATION_PROGRESS_BATCH_SIZE: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CollisionGenerationScope {
    Editing,
    Global,
}

pub(crate) fn collision_generation_preset_label(preset: CollisionGenerationPreset) -> &'static str {
    match preset {
        CollisionGenerationPreset::Auto => "Auto",
        CollisionGenerationPreset::Architecture => "Architecture",
        CollisionGenerationPreset::Prop => "Prop",
        CollisionGenerationPreset::Shapes => "Shapes",
        CollisionGenerationPreset::Surface => "Surface",
    }
}

pub(crate) fn cycle_collision_generation_preset(app: &mut AppState) {
    app.collision_generation_preset = match app.collision_generation_preset {
        CollisionGenerationPreset::Auto => CollisionGenerationPreset::Architecture,
        CollisionGenerationPreset::Architecture => CollisionGenerationPreset::Prop,
        CollisionGenerationPreset::Prop => CollisionGenerationPreset::Shapes,
        CollisionGenerationPreset::Shapes => CollisionGenerationPreset::Surface,
        CollisionGenerationPreset::Surface => CollisionGenerationPreset::Auto,
    };
    app.status_message = format!(
        "Collision generation preset: {}",
        collision_generation_preset_label(app.collision_generation_preset)
    );
}

pub(crate) struct CollisionGenerationJob {
    pub(super) rx: mpsc::Receiver<CollisionGenerationBatchResult>,
    pub(super) progress_rx: mpsc::Receiver<String>,
    pub(super) result: Option<CollisionGenerationBatchResult>,
    pub(super) apply_index: usize,
    pub(super) generated_total: usize,
    pub(super) delete_total: usize,
    pub(super) updated_definition_total: usize,
    pub(super) scope: CollisionGenerationScope,
    pub(super) safe_skipped: usize,
    pub(super) global_reset_done: bool,
    pub(super) started_at: Instant,
}

pub(super) struct GeneratedShadowMesh {
    pub(super) vertices: Vec<V3>,
    pub(super) faces: Vec<CollisionFace>,
    pub(super) welded_vertices: usize,
    pub(super) closed_borders: usize,
    pub(super) closed_components: usize,
}

pub(super) enum ShadowMeshSourceSnapshot {
    Collision(CollisionMesh),
    Dff {
        name: String,
        parts: Vec<Vec<Vertex>>,
    },
}

pub(crate) struct ShadowMeshGenerationJob {
    pub(super) rx: mpsc::Receiver<Result<GeneratedShadowMesh, String>>,
    pub(super) target_name: String,
    pub(super) source_label: String,
    pub(super) started_at: Instant,
}

pub(super) fn clear_staged_collision_replacement(app: &mut AppState, col_key: &str) {
    app.pending_replacement_assets.remove(col_key);
    app.pending_asset_deletes.remove(col_key);
    app.editing.modified_entries.remove(col_key);
    app.editing.deleted_entries.remove(col_key);
    app.editing.added_entries.remove(col_key);
}

pub(super) fn collision_generation_writer_active(app: &AppState) -> bool {
    app.editing.save_rx.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.corona_generation_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.dff_geometry_job.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.dff_repair_rx.is_some()
        || app.lod_generation_job.is_some()
}

pub(super) fn generated_shadow_face(a: usize, b: usize, c: usize) -> Result<CollisionFace, String> {
    Ok(CollisionFace {
        a: u16::try_from(a)
            .map_err(|_| "Shadow mesh exceeds the 16-bit vertex-index limit".to_string())?,
        b: u16::try_from(b)
            .map_err(|_| "Shadow mesh exceeds the 16-bit vertex-index limit".to_string())?,
        c: u16::try_from(c)
            .map_err(|_| "Shadow mesh exceeds the 16-bit vertex-index limit".to_string())?,
        material: 0,
        light: 255,
        img_path: PathBuf::new(),
        material_file_offset: 0,
        light_file_offset: 0,
    })
}

pub(crate) fn snap_shadow_vertices_to_col_grid(vertices: &mut [V3]) -> Result<(), String> {
    let snap = |value: f32| {
        let scaled = (value * 128.0).round();
        if !scaled.is_finite() || scaled < i16::MIN as f32 || scaled > i16::MAX as f32 {
            Err("Shadow vertex is outside the COL fixed-point coordinate range".to_string())
        } else {
            Ok(scaled / 128.0)
        }
    };
    for vertex in vertices {
        vertex.x = snap(vertex.x)?;
        vertex.y = snap(vertex.y)?;
        vertex.z = snap(vertex.z)?;
    }
    Ok(())
}

/// Makes every connected closed shell consistently clockwise, matching the
/// winding convention used by GTA's stock shadow meshes.
pub(crate) fn orient_closed_shadow_components(
    vertices: &[V3],
    faces: &mut [CollisionFace],
) -> Result<usize, String> {
    type EdgeUse = (usize, u16, u16);
    let mut edges = HashMap::<(u16, u16), Vec<EdgeUse>>::new();
    for (face_index, face) in faces.iter().enumerate() {
        let indices = [face.a, face.b, face.c];
        if indices
            .iter()
            .any(|index| *index as usize >= vertices.len())
        {
            return Err(format!(
                "Shadow face {} references a missing vertex",
                face_index + 1
            ));
        }
        if face.a == face.b || face.b == face.c || face.c == face.a {
            return Err(format!(
                "Shadow face {} collapses to a line after COL quantization",
                face_index + 1
            ));
        }
        let a = to_mq(vertices[face.a as usize]);
        let b = to_mq(vertices[face.b as usize]);
        let c = to_mq(vertices[face.c as usize]);
        // Snapped COL coordinates are exact binary fractions. Test exact zero
        // here: f32::EPSILON is much larger than the squared area of the
        // smallest valid fixed-point triangles.
        if (b - a).cross(c - a).length_squared() == 0.0 {
            return Err(format!(
                "Shadow face {} has zero area after COL quantization",
                face_index + 1
            ));
        }
        for (from, to) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
            let key = if from < to { (from, to) } else { (to, from) };
            edges.entry(key).or_default().push((face_index, from, to));
        }
    }

    let mut adjacency = vec![Vec::<(usize, bool)>::new(); faces.len()];
    for (edge, uses) in edges {
        if uses.len() != 2 {
            return Err(format!(
                "Shadow mesh is not a closed skin at edge {}-{} (used by {} faces)",
                edge.0,
                edge.1,
                uses.len()
            ));
        }
        let (left_face, left_from, left_to) = uses[0];
        let (right_face, right_from, right_to) = uses[1];
        let same_direction = left_from == right_from && left_to == right_to;
        adjacency[left_face].push((right_face, same_direction));
        adjacency[right_face].push((left_face, same_direction));
    }

    let mut flip = vec![None; faces.len()];
    let mut components = Vec::<Vec<usize>>::new();
    for seed in 0..faces.len() {
        if flip[seed].is_some() {
            continue;
        }
        flip[seed] = Some(false);
        let mut queue = std::collections::VecDeque::from([seed]);
        let mut component = Vec::new();
        while let Some(face_index) = queue.pop_front() {
            component.push(face_index);
            let face_flip = flip[face_index].unwrap_or(false);
            for &(neighbor, same_direction) in &adjacency[face_index] {
                let neighbor_flip = face_flip ^ same_direction;
                match flip[neighbor] {
                    Some(existing) if existing != neighbor_flip => {
                        return Err(
                            "Shadow mesh contains a non-orientable closed component".to_string()
                        );
                    }
                    Some(_) => {}
                    None => {
                        flip[neighbor] = Some(neighbor_flip);
                        queue.push_back(neighbor);
                    }
                }
            }
        }
        components.push(component);
    }

    for (face, should_flip) in faces.iter_mut().zip(flip) {
        if should_flip.unwrap_or(false) {
            std::mem::swap(&mut face.b, &mut face.c);
        }
    }
    for component in &components {
        let signed_volume = component.iter().fold(0.0_f64, |volume, face_index| {
            let face = &faces[*face_index];
            let a = vertices[face.a as usize];
            let b = vertices[face.b as usize];
            let c = vertices[face.c as usize];
            volume
                + (a.x as f64 * (b.y as f64 * c.z as f64 - b.z as f64 * c.y as f64)
                    + a.y as f64 * (b.z as f64 * c.x as f64 - b.x as f64 * c.z as f64)
                    + a.z as f64 * (b.x as f64 * c.y as f64 - b.y as f64 * c.x as f64))
                    / 6.0
        });
        if signed_volume.abs() <= 1.0e-12 {
            return Err("Shadow mesh contains a closed component with zero volume".to_string());
        }
        if signed_volume > 0.0 {
            for face_index in component {
                std::mem::swap(&mut faces[*face_index].b, &mut faces[*face_index].c);
            }
        }
    }
    Ok(components.len())
}

pub(super) fn finish_generated_shadow_mesh(
    mut vertices: Vec<V3>,
    mut faces: Vec<CollisionFace>,
    welded_vertices: usize,
    closed_borders: usize,
) -> Result<GeneratedShadowMesh, String> {
    snap_shadow_vertices_to_col_grid(&mut vertices)?;
    let closed_components = orient_closed_shadow_components(&vertices, &mut faces)?;
    for face in &mut faces {
        face.material = 0;
        face.light = 255;
    }
    Ok(GeneratedShadowMesh {
        vertices,
        faces,
        welded_vertices,
        closed_borders,
        closed_components,
    })
}

pub(super) fn shadow_triangle_has_area(vertices: &[V3], a: usize, b: usize, c: usize) -> bool {
    let (Some(a), Some(b), Some(c)) = (vertices.get(a), vertices.get(b), vertices.get(c)) else {
        return false;
    };
    (to_mq(*b) - to_mq(*a))
        .cross(to_mq(*c) - to_mq(*a))
        .length_squared()
        > 0.0
}

pub(super) fn append_closed_shadow_border_faces(
    vertices: &[V3],
    faces: &mut Vec<CollisionFace>,
    a: usize,
    b: usize,
    inner_offset: usize,
) -> Result<(), String> {
    let a_inner = a + inner_offset;
    let b_inner = b + inner_offset;
    let primary = [(a, b, b_inner), (a, b_inner, a_inner)];
    let alternate = [(a, b, a_inner), (b, b_inner, a_inner)];
    let triangles = if primary
        .iter()
        .all(|(a, b, c)| shadow_triangle_has_area(vertices, *a, *b, *c))
    {
        primary
    } else if alternate
        .iter()
        .all(|(a, b, c)| shadow_triangle_has_area(vertices, *a, *b, *c))
    {
        alternate
    } else {
        return Err(format!(
            "Shadow border edge {a}-{b} collapses after COL quantization"
        ));
    };
    for (a, b, c) in triangles {
        faces.push(generated_shadow_face(a, b, c)?);
    }
    Ok(())
}

pub(super) fn build_closed_shadow_faces(
    vertices: &[V3],
    source_faces: &[CollisionFace],
    boundary_edges: &[(u16, u16)],
    vertex_count: usize,
) -> Result<Vec<CollisionFace>, String> {
    let mut faces =
        Vec::with_capacity(source_faces.len() * 2 + boundary_edges.len().saturating_mul(2));
    for face in source_faces {
        faces.push(generated_shadow_face(
            face.a as usize,
            face.b as usize,
            face.c as usize,
        )?);
        faces.push(generated_shadow_face(
            face.c as usize + vertex_count,
            face.b as usize + vertex_count,
            face.a as usize + vertex_count,
        )?);
    }
    for &(a, b) in boundary_edges {
        append_closed_shadow_border_faces(
            vertices,
            &mut faces,
            a as usize,
            b as usize,
            vertex_count,
        )?;
    }
    Ok(faces)
}

pub(super) fn grid_safe_shadow_offset_vertices(
    source_vertices: &[V3],
    boundary_edges: &[(u16, u16)],
) -> Result<Vec<V3>, String> {
    let mut selected = None;
    'magnitude: for magnitude in 1i32..=4 {
        for x in -magnitude..=magnitude {
            for y in -magnitude..=magnitude {
                for z in -magnitude..=magnitude {
                    if x.abs().max(y.abs()).max(z.abs()) != magnitude {
                        continue;
                    }
                    let offset = Vec3::new(x as f32, y as f32, z as f32);
                    if boundary_edges.iter().any(|&(a, b)| {
                        let edge =
                            to_mq(source_vertices[b as usize]) - to_mq(source_vertices[a as usize]);
                        edge.cross(offset).length_squared() == 0.0
                    }) {
                        continue;
                    }
                    let fits = source_vertices.iter().all(|vertex| {
                        [vertex.x, vertex.y, vertex.z]
                            .into_iter()
                            .zip([x, y, z])
                            .all(|(value, delta)| {
                                let fixed = (value * 128.0).round() as i32;
                                fixed + delta >= i16::MIN as i32
                                    && fixed + delta <= i16::MAX as i32
                                    && fixed - delta >= i16::MIN as i32
                                    && fixed - delta <= i16::MAX as i32
                            })
                    });
                    if fits {
                        selected = Some(V3 {
                            x: x as f32 / 128.0,
                            y: y as f32 / 128.0,
                            z: z as f32 / 128.0,
                        });
                        break 'magnitude;
                    }
                }
            }
        }
    }
    let offset = selected.ok_or_else(|| {
        "Could not find a COL-grid extrusion direction for all shadow border edges".to_string()
    })?;
    let mut vertices = Vec::with_capacity(source_vertices.len() * 2);
    for vertex in source_vertices {
        vertices.push(V3 {
            x: vertex.x + offset.x,
            y: vertex.y + offset.y,
            z: vertex.z + offset.z,
        });
    }
    for vertex in source_vertices {
        vertices.push(V3 {
            x: vertex.x - offset.x,
            y: vertex.y - offset.y,
            z: vertex.z - offset.z,
        });
    }
    Ok(vertices)
}

pub(super) fn sanitize_shadow_source_for_col(mesh: &mut CollisionMesh) -> Result<usize, String> {
    snap_shadow_vertices_to_col_grid(&mut mesh.vertices)?;
    // After snapping, distinct source points can occupy the same fixed-point
    // coordinate even when their original distance was just over the weld
    // threshold. A half-grid threshold merges only exact snapped matches.
    let merged = merge_col_vertices_by_distance(mesh, 1.0 / 256.0);
    let mut seen = HashSet::<[u16; 3]>::new();
    mesh.faces.retain(|face| {
        let mut canonical = [face.a, face.b, face.c];
        canonical.sort_unstable();
        (face.a as usize) < mesh.vertices.len()
            && (face.b as usize) < mesh.vertices.len()
            && (face.c as usize) < mesh.vertices.len()
            && shadow_triangle_has_area(
                &mesh.vertices,
                face.a as usize,
                face.b as usize,
                face.c as usize,
            )
            && seen.insert(canonical)
    });
    compact_col_mesh_vertices(mesh);
    if mesh.faces.is_empty() {
        return Err("Shadow source contained only triangles lost to COL quantization".to_string());
    }
    Ok(merged)
}

pub(super) fn append_shadow_source_box(
    vertices: &mut Vec<V3>,
    faces: &mut Vec<CollisionFace>,
    col_box: &CollisionBox,
) -> Result<(), String> {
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
    let first = vertices.len();
    vertices.extend([
        V3 {
            x: min.x,
            y: min.y,
            z: min.z,
        },
        V3 {
            x: max.x,
            y: min.y,
            z: min.z,
        },
        V3 {
            x: max.x,
            y: max.y,
            z: min.z,
        },
        V3 {
            x: min.x,
            y: max.y,
            z: min.z,
        },
        V3 {
            x: min.x,
            y: min.y,
            z: max.z,
        },
        V3 {
            x: max.x,
            y: min.y,
            z: max.z,
        },
        V3 {
            x: max.x,
            y: max.y,
            z: max.z,
        },
        V3 {
            x: min.x,
            y: max.y,
            z: max.z,
        },
    ]);
    for [a, b, c] in [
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
    ] {
        faces.push(generated_shadow_face(first + a, first + b, first + c)?);
    }
    Ok(())
}

pub(super) fn append_shadow_source_sphere(
    vertices: &mut Vec<V3>,
    faces: &mut Vec<CollisionFace>,
    sphere: &CollisionSphere,
) -> Result<(), String> {
    const RINGS: usize = 8;
    const SIDES: usize = 12;
    let radius = sphere.radius.abs();
    if radius <= 0.00001 {
        return Ok(());
    }
    let first = vertices.len();
    vertices.push(V3 {
        x: sphere.center.x,
        y: sphere.center.y,
        z: sphere.center.z + radius,
    });
    for ring in 1..RINGS {
        let phi = std::f32::consts::PI * ring as f32 / RINGS as f32;
        let ring_radius = radius * phi.sin();
        let z = sphere.center.z + radius * phi.cos();
        for side in 0..SIDES {
            let theta = std::f32::consts::TAU * side as f32 / SIDES as f32;
            vertices.push(V3 {
                x: sphere.center.x + ring_radius * theta.cos(),
                y: sphere.center.y + ring_radius * theta.sin(),
                z,
            });
        }
    }
    let bottom = vertices.len();
    vertices.push(V3 {
        x: sphere.center.x,
        y: sphere.center.y,
        z: sphere.center.z - radius,
    });
    let ring_index = |ring: usize, side: usize| first + 1 + ring * SIDES + side % SIDES;
    for side in 0..SIDES {
        faces.push(generated_shadow_face(
            first,
            ring_index(0, side + 1),
            ring_index(0, side),
        )?);
    }
    for ring in 0..RINGS - 2 {
        for side in 0..SIDES {
            let a = ring_index(ring, side);
            let b = ring_index(ring, side + 1);
            let c = ring_index(ring + 1, side + 1);
            let d = ring_index(ring + 1, side);
            faces.push(generated_shadow_face(a, b, c)?);
            faces.push(generated_shadow_face(a, c, d)?);
        }
    }
    for side in 0..SIDES {
        faces.push(generated_shadow_face(
            ring_index(RINGS - 2, side),
            ring_index(RINGS - 2, side + 1),
            bottom,
        )?);
    }
    Ok(())
}

pub(super) fn append_shadow_source_primitives(mesh: &mut CollisionMesh) -> Result<(), String> {
    for col_box in &mesh.boxes {
        append_shadow_source_box(&mut mesh.vertices, &mut mesh.faces, col_box)?;
    }
    for sphere in &mesh.spheres {
        append_shadow_source_sphere(&mut mesh.vertices, &mut mesh.faces, sphere)?;
    }
    Ok(())
}

pub(super) fn generate_closed_shadow_skin(
    mut source: CollisionMesh,
) -> Result<GeneratedShadowMesh, String> {
    append_shadow_source_primitives(&mut source)?;
    if source.faces.is_empty() {
        return Err("The DFF overlay and collision mesh contain no triangles or primitives".into());
    }
    // DFF previews duplicate vertices per triangle. COL coordinates quantize
    // to 1/128 units, so welding at that scale closes those representational
    // seams without erasing meaningful model detail.
    let mut welded_vertices = merge_col_vertices_by_distance(&mut source, 1.0 / 128.0);
    welded_vertices += sanitize_shadow_source_for_col(&mut source)?;
    if source.vertices.len() > u16::MAX as usize {
        return Err(format!(
            "Shadow source has {} welded vertices; the COL limit is {}",
            source.vertices.len(),
            u16::MAX
        ));
    }
    if source.faces.is_empty() {
        return Err("Shadow source contained only degenerate triangles".into());
    }

    let mut edges = HashMap::<(u16, u16), Vec<(u16, u16)>>::new();
    for face in &source.faces {
        for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
            let key = if a < b { (a, b) } else { (b, a) };
            edges.entry(key).or_default().push((a, b));
        }
    }
    let boundary_edges = edges
        .values()
        .filter_map(|uses| (uses.len() == 1).then_some(uses[0]))
        .collect::<Vec<_>>();
    if boundary_edges.is_empty() {
        return finish_generated_shadow_mesh(source.vertices, source.faces, welded_vertices, 0);
    }

    let mut normals = vec![Vec3::ZERO; source.vertices.len()];
    for face in &source.faces {
        let (a, b, c) = (
            source.vertices[face.a as usize],
            source.vertices[face.b as usize],
            source.vertices[face.c as usize],
        );
        let normal = (to_mq(b) - to_mq(a)).cross(to_mq(c) - to_mq(a));
        normals[face.a as usize] += normal;
        normals[face.b as usize] += normal;
        normals[face.c as usize] += normal;
    }
    let bounds = bounds_from_vertices(&source.vertices);
    let extent = bounds.max - bounds.min;
    let thickness = (extent.x.max(extent.y).max(extent.z) * 0.0025).clamp(1.0 / 64.0, 0.5);
    let center = (bounds.min + bounds.max) * 0.5;
    let vertex_count = source.vertices.len();
    if vertex_count.saturating_mul(2) > u16::MAX as usize {
        return Err(format!(
            "Closing the shadow skin needs {} vertices; the COL limit is {}",
            vertex_count * 2,
            u16::MAX
        ));
    }
    let mut vertices = Vec::with_capacity(vertex_count * 2);
    for (idx, vertex) in source.vertices.iter().enumerate() {
        let point = to_mq(*vertex);
        let fallback = (point - center).normalize_or_zero();
        let normal = if normals[idx].length_squared() > 0.000001 {
            normals[idx].normalize()
        } else if fallback.length_squared() > 0.000001 {
            fallback
        } else {
            Vec3::Z
        };
        vertices.push(from_mq(point + normal * (thickness * 0.5)));
    }
    for (idx, vertex) in source.vertices.iter().enumerate() {
        let point = to_mq(*vertex);
        let fallback = (point - center).normalize_or_zero();
        let normal = if normals[idx].length_squared() > 0.000001 {
            normals[idx].normalize()
        } else if fallback.length_squared() > 0.000001 {
            fallback
        } else {
            Vec3::Z
        };
        vertices.push(from_mq(point - normal * (thickness * 0.5)));
    }
    // Choose border triangulation using the exact fixed-point coordinates that
    // will be written. A valid quad can have one diagonal produce a collinear
    // triangle after COL quantization even though the other diagonal is safe.
    snap_shadow_vertices_to_col_grid(&mut vertices)?;
    let faces =
        match build_closed_shadow_faces(&vertices, &source.faces, &boundary_edges, vertex_count) {
            Ok(faces) => faces,
            Err(_) => {
                // Averaged vertex normals can become parallel to a particular
                // boundary edge. Fall back to a small integer-grid translation
                // selected to be non-parallel to every boundary edge.
                vertices = grid_safe_shadow_offset_vertices(&source.vertices, &boundary_edges)?;
                build_closed_shadow_faces(&vertices, &source.faces, &boundary_edges, vertex_count)?
            }
        };
    finish_generated_shadow_mesh(vertices, faces, welded_vertices, boundary_edges.len())
}
