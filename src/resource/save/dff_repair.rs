use super::*;

pub(crate) fn dff_geometry_issue_summary(bytes: &[u8]) -> (bool, Vec<String>) {
    fn scan_geometry_extension(
        bytes: &[u8],
        start: usize,
        end: usize,
        vertex_count: Option<usize>,
        issues: &mut Vec<String>,
    ) {
        let mut o = start;
        let mut has_bin_mesh = false;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                issues.push("invalid geometry extension chunk".to_string());
                break;
            }
            if id == 0x050e {
                has_bin_mesh = true;
                if size < 12 {
                    issues.push("short bin mesh plugin".to_string());
                }
            } else if id == 0x0253_f2f8 {
                if size < 4 {
                    issues.push("short 2DFX plugin".to_string());
                } else {
                    let count = rd32(bytes, cs) as usize;
                    let mut effect = cs + 4;
                    for _ in 0..count {
                        if effect + 20 > ce {
                            issues.push("truncated 2DFX record".to_string());
                            break;
                        }
                        let payload_size = rd32(bytes, effect + 16) as usize;
                        effect = effect.saturating_add(20).saturating_add(payload_size);
                        if effect > ce {
                            issues.push("truncated 2DFX payload".to_string());
                            break;
                        }
                    }
                    if effect < ce {
                        issues.push("unexpected trailing 2DFX data".to_string());
                    }
                }
            } else if id == 0x0253_f2f9 {
                if size < 4 {
                    issues.push("short night prelight plugin".to_string());
                } else if rd32(bytes, cs) != 0
                    && vertex_count.is_some_and(|count| {
                        count
                            .checked_mul(4)
                            .and_then(|colors| colors.checked_add(4))
                            .is_none_or(|required| required > size)
                    })
                {
                    issues.push("truncated night prelight stream".to_string());
                }
            } else if id == BREAKABLE_PLUGIN_ID && parse_breakable_plugin(&bytes[cs..ce]).is_err() {
                issues.push("invalid breakable geometry plugin".to_string());
            }
            // Unknown RenderWare/GTA extension chunks are valid opaque data.
            // The repair pass must preserve them, not call them corruption and
            // trigger a normalized rewrite that silently drops their payloads.
            o = ce;
        }
        if o != end {
            issues.push("invalid geometry extension padding".to_string());
        }
        if !has_bin_mesh {
            issues.push("missing bin mesh plugin".to_string());
        }
    }

    fn scan_geometry(bytes: &[u8], start: usize, end: usize, issues: &mut Vec<String>) {
        let mut o = start;
        let mut saw_struct = false;
        let mut vertex_count = None;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                issues.push("invalid geometry chunk".to_string());
                break;
            }
            if id == 0x01 {
                saw_struct = true;
                if size < 16 {
                    issues.push("short geometry struct".to_string());
                } else {
                    let flags = rd32(bytes, cs);
                    let tri_count = rd32(bytes, cs + 4);
                    let vert_count = rd32(bytes, cs + 8);
                    vertex_count = Some(vert_count as usize);
                    if tri_count == 0 || vert_count == 0 {
                        issues.push("empty geometry".to_string());
                    }
                    let _ = flags;
                }
            } else if id == 0x03 {
                scan_geometry_extension(bytes, cs, ce, vertex_count, issues);
            }
            o = ce;
        }
        if !saw_struct {
            issues.push("missing geometry struct".to_string());
        }
    }

    fn scan(bytes: &[u8], start: usize, end: usize, issues: &mut Vec<String>) -> (usize, usize) {
        let mut geometry_count = 0usize;
        let mut clump_count = 0usize;
        let mut o = start;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                issues.push(format!("invalid chunk 0x{id:08x}"));
                break;
            }
            if id == 0x10 {
                clump_count += 1;
            }
            if id == 0x0f {
                geometry_count += 1;
                scan_geometry(bytes, cs, ce, issues);
            }
            if matches!(id, 0x10 | 0x0e | 0x1a | 0x0f | 0x08 | 0x07 | 0x06 | 0x03) {
                let (child_geometry_count, child_clump_count) = scan(bytes, cs, ce, issues);
                geometry_count += child_geometry_count;
                clump_count += child_clump_count;
            }
            o = ce;
        }
        (geometry_count, clump_count)
    }

    let len = dff_chunk_len(bytes);
    let mut issues = Vec::new();
    let (geometry_count, clump_count) = scan(bytes, 0, len, &mut issues);
    if clump_count == 0 {
        issues.push("not a RenderWare clump".to_string());
    }
    if geometry_count == 0 {
        issues.push("no geometry chunks".to_string());
    }
    issues.sort();
    issues.dedup();
    (!issues.is_empty(), issues)
}

/// Returns source data that the normalized writer cannot represent exactly.
/// Structural repair may only rebuild a DFF when this list is empty; targeted
/// repairs (bounds, texture strings, prelighting, UV chunk order) do not use
/// this gate because they preserve unrelated chunks byte-for-byte.
pub(super) fn dff_normalized_rewrite_blockers(bytes: &[u8]) -> Vec<String> {
    fn plugin_supported(bytes: &[u8], parent: u32, id: u32, start: usize, end: usize) -> bool {
        match parent {
            // Geometry plug-ins represented by RawMesh and the normalized writer.
            0x0f => match id {
                0x050e | 0x1f | 0x0253_f2f8 | 0x0253_f2f9 => true,
                BREAKABLE_PLUGIN_ID => parse_breakable_plugin(&bytes[start..end]).is_ok(),
                _ => false,
            },
            // A single safe frame can retain its GTA frame name.
            0x0e => id == 0x0253_f2fe,
            // The writer represents UV animation material markers, but not
            // general MatFX/environment/specular/reflection material payloads.
            0x07 => {
                id == 0x0135
                    || (id == 0x0120
                        && end - start == 12
                        && rd32(bytes, start) == 5
                        && rd32(bytes, start + 4) == 5
                        && rd32(bytes, start + 8) == 0)
            }
            // Atomic MatFX enable marker emitted for UV-animated materials.
            0x14 => id == 0x0120 && end - start == 4 && rd32(bytes, start) == 1,
            _ => false,
        }
    }

    fn parent_label(id: u32) -> &'static str {
        match id {
            0x10 => "clump",
            0x0e => "frame",
            0x0f => "geometry",
            0x07 => "material",
            0x06 => "texture",
            0x14 => "atomic",
            _ => "RenderWare",
        }
    }

    fn scan_extension(
        bytes: &[u8],
        start: usize,
        end: usize,
        parent: u32,
        blockers: &mut Vec<String>,
    ) {
        let mut o = start;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                blockers.push(format!(
                    "invalid {} extension 0x{id:08x}",
                    parent_label(parent)
                ));
                return;
            }
            if !plugin_supported(bytes, parent, id, cs, ce) {
                blockers.push(format!("{} extension 0x{id:08x}", parent_label(parent)));
            }
            o = ce;
        }
        if o != end {
            blockers.push(format!(
                "invalid {} extension padding",
                parent_label(parent)
            ));
        }
    }

    fn scan_range(bytes: &[u8], start: usize, end: usize, parent: u32, blockers: &mut Vec<String>) {
        let mut o = start;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                blockers.push(format!("invalid RenderWare chunk 0x{id:08x}"));
                return;
            }
            if id == 0x03 {
                scan_extension(bytes, cs, ce, parent, blockers);
            } else if matches!(id, 0x10 | 0x0e | 0x1a | 0x0f | 0x08 | 0x07 | 0x06 | 0x14) {
                scan_range(bytes, cs, ce, id, blockers);
            }
            o = ce;
        }
        if o != end {
            blockers.push("invalid RenderWare chunk padding".to_string());
        }
    }

    let len = dff_chunk_len(bytes);
    let mut blockers = Vec::new();
    let mut top = 0usize;
    while top + 12 <= len {
        let id = rd32(bytes, top);
        let size = rd32(bytes, top + 4) as usize;
        let end = top.saturating_add(12).saturating_add(size);
        if end > len || end > bytes.len() {
            blockers.push(format!("invalid top-level RenderWare chunk 0x{id:08x}"));
            break;
        }
        if id == 0x10 {
            scan_range(bytes, top + 12, end, id, &mut blockers);
        } else if id != 0x2b {
            blockers.push(format!("top-level chunk 0x{id:08x}"));
        }
        top = end;
    }
    if top != len {
        blockers.push("invalid top-level RenderWare padding".to_string());
    }
    blockers.sort();
    blockers.dedup();
    blockers
}

pub(crate) fn dff_has_geometry_normals(bytes: &[u8]) -> bool {
    fn scan(bytes: &[u8], start: usize, end: usize) -> bool {
        let mut o = start;
        while o + 12 <= end {
            let id = rd32(bytes, o);
            let size = rd32(bytes, o + 4) as usize;
            let cs = o + 12;
            let ce = cs.saturating_add(size);
            if ce > end || ce > bytes.len() {
                return false;
            }
            if id == 0x0f {
                let mut child = cs;
                while child + 12 <= ce {
                    let child_id = rd32(bytes, child);
                    let child_size = rd32(bytes, child + 4) as usize;
                    let child_start = child + 12;
                    let child_end = child_start.saturating_add(child_size);
                    if child_end > ce || child_end > bytes.len() {
                        return false;
                    }
                    if child_id == 0x01 && child_size >= 16 && rd32(bytes, child_start) & 0x10 != 0
                    {
                        return true;
                    }
                    child = child_end;
                }
            } else if matches!(id, 0x10 | 0x0e | 0x1a) && scan(bytes, cs, ce) {
                return true;
            }
            o = ce;
        }
        false
    }
    scan(bytes, 0, dff_chunk_len(bytes))
}

pub(super) fn normalize_dff_entry(
    name: &str,
    bytes: &[u8],
    include_normals: bool,
) -> Result<Vec<u8>, String> {
    let raw = parse_dff_mesh_preserving_topology(bytes);
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        return Err("DFF has no readable geometry".to_string());
    }
    let frame_name = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("dff_repair");
    if !raw_mesh_is_safe_for_hierarchy_rewrite(&raw, frame_name) {
        return Err(
            "normalized rewrite cannot preserve this frame/component hierarchy".to_string(),
        );
    }
    let blockers = dff_normalized_rewrite_blockers(bytes);
    if !blockers.is_empty() {
        return Err(format!(
            "normalized rewrite would discard VC/RenderWare data: {}",
            blockers.join(", ")
        ));
    }
    let candidate = write_normalized_dff_with_options(
        &raw,
        frame_name,
        DffWriteOptions {
            include_normals,
            include_bin_mesh: true,
        },
    )?;
    let reparsed = parse_dff_mesh_preserving_topology(&candidate);
    let mut mismatches = Vec::new();
    macro_rules! compare_field {
        ($field:ident) => {
            if raw.$field != reparsed.$field {
                mismatches.push(stringify!($field));
            }
        };
    }
    compare_field!(vertices);
    compare_field!(normals);
    compare_field!(uvs);
    compare_field!(secondary_uvs);
    compare_field!(prelit_colors);
    compare_field!(prelit_alphas);
    compare_field!(night_prelit_colors);
    compare_field!(night_prelit_alphas);
    compare_field!(light_flags);
    let triangles_match = raw.triangles.len() == reparsed.triangles.len()
        && raw
            .triangles
            .iter()
            .zip(&reparsed.triangles)
            .all(|(before, after)| {
                before.material == after.material
                    && ((before.a == after.a && before.b == after.b && before.c == after.c)
                        || (before.a == after.b && before.b == after.c && before.c == after.a)
                        || (before.a == after.c && before.b == after.a && before.c == after.b))
            });
    if !triangles_match {
        mismatches.push("triangles");
    }
    compare_field!(material_textures);
    compare_field!(materials);
    compare_field!(material_animations);
    compare_field!(uv_animations);
    compare_field!(effects_2dfx);
    compare_field!(components);
    compare_field!(frames);
    if !mismatches.is_empty() {
        return Err(format!(
            "normalized rewrite failed semantic round-trip validation ({})",
            mismatches.join(", ")
        ));
    }
    Ok(candidate)
}

pub(super) fn uv_anim_legacy_basis_scale(animation: &DffUvAnimation) -> Option<(f32, f32)> {
    let first = animation.frames.first()?;
    let sx = first.uv[0];
    let sy = first.uv[3];
    if !sx.is_finite() || !sy.is_finite() || sx <= 0.0001 || sy <= 0.0001 {
        return None;
    }
    for frame in &animation.frames {
        if (frame.uv[0] - sx).abs() > 0.0001
            || frame.uv[1].abs() > 0.0001
            || frame.uv[2].abs() > 0.0001
            || (frame.uv[3] - sy).abs() > 0.0001
        {
            return None;
        }
    }
    Some((sx, sy))
}

pub(super) fn repair_dff_uv_anim_legacy_basis(
    name: &str,
    bytes: &[u8],
    include_normals: bool,
) -> Result<Option<Vec<u8>>, String> {
    let mut raw = parse_dff_mesh_preserving_topology(bytes);
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        return Ok(None);
    }
    let mut animation_scales = HashMap::<String, (f32, f32)>::new();
    for animation in &raw.uv_animations {
        if let Some(scale) = uv_anim_legacy_basis_scale(animation) {
            animation_scales.insert(lower(&animation.name), scale);
        }
    }
    if animation_scales.is_empty() {
        return Ok(None);
    }

    for animation in &mut raw.uv_animations {
        if let Some((sx, sy)) = animation_scales.get(&lower(&animation.name)).copied() {
            for frame in &mut animation.frames {
                frame.uv[0] = 0.0;
                frame.uv[1] = sx;
                frame.uv[2] = sy;
                frame.uv[3] = 0.0;
                frame.uv[4] = -frame.uv[4];
                frame.uv[5] = 1.0 - (-frame.uv[5] + sy);
            }
        }
    }

    let frame_name = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("dff_repair");
    if !raw_mesh_is_safe_for_normalized_rewrite(&raw, frame_name) {
        return Err(
            "UV animation conversion would flatten a meaningful frame/component hierarchy"
                .to_string(),
        );
    }
    let blockers = dff_normalized_rewrite_blockers(bytes);
    if !blockers.is_empty() {
        return Err(format!(
            "UV animation conversion would discard VC/RenderWare data: {}",
            blockers.join(", ")
        ));
    }
    write_normalized_dff_with_options(
        &raw,
        frame_name,
        DffWriteOptions {
            include_normals,
            include_bin_mesh: true,
        },
    )
    .map(Some)
}

pub(super) struct DffOptimizeOutput {
    pub(super) bytes: Vec<u8>,
    pub(super) reasons: Vec<String>,
    pub(super) warnings: Vec<String>,
    pub(super) compaction: DffLosslessCompactionStats,
    pub(super) transparent_faces_reordered: usize,
}

pub(super) fn optimize_dff_bytes(
    name: &str,
    source: &[u8],
    _is_building: bool,
    opaque_materials: &BTreeSet<u16>,
    transparent_materials: &BTreeSet<u16>,
) -> Result<DffOptimizeOutput, String> {
    let mut bytes = source[..dff_chunk_len(source).min(source.len())].to_vec();
    let original = bytes.clone();
    let raw = parse_dff_mesh(&bytes);
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        return Err("DFF has no readable geometry".to_string());
    }
    let frame_name = Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("dff_optimized");
    let include_normals = dff_has_geometry_normals(&bytes);
    let mut compacted = raw.clone();
    // Triangle/vertex remapping would invalidate the separate debris mesh and
    // its editor face mapping. Preserve authored fracture geometry exactly;
    // users can regenerate zones explicitly after topology edits.
    let mut transparent_faces_reordered = 0usize;
    let compaction = if raw
        .components
        .iter()
        .any(|component| component.breakable.is_some())
    {
        DffLosslessCompactionStats::default()
    } else {
        compact_raw_mesh_lossless(&mut compacted, opaque_materials)
    };
    if !raw
        .components
        .iter()
        .any(|component| component.breakable.is_some())
    {
        let mut transparent = dff_transparent_material_set(&compacted, |_| false);
        transparent.extend(
            transparent_materials
                .iter()
                .map(|material| *material as usize),
        );
        transparent_faces_reordered =
            dff_reorder_transparent_faces(&mut compacted, &transparent, false);
    }
    let compaction_changed = compaction.vertices_removed != 0
        || compaction.invalid_triangles_removed != 0
        || compaction.degenerate_triangles_removed != 0
        || compaction.duplicate_triangles_removed != 0
        || compaction.materials_removed != 0
        || compaction.triangles_reordered != 0
        || transparent_faces_reordered != 0;
    let mut warnings = Vec::new();
    let mut reasons = Vec::new();
    let mut applied_compaction = DffLosslessCompactionStats::default();
    if compaction_changed {
        if compacted.vertices.is_empty() || compacted.triangles.is_empty() {
            return Err("DFF compaction removed all usable geometry".to_string());
        }
        if raw_mesh_is_safe_for_hierarchy_rewrite(&compacted, frame_name) {
            let candidate = write_normalized_dff_with_options(
                &compacted,
                frame_name,
                DffWriteOptions {
                    include_normals,
                    include_bin_mesh: true,
                },
            )?;
            let reparsed = parse_dff_mesh(&candidate);
            if reparsed.vertices.len() != compacted.vertices.len()
                || reparsed.triangles.len() != compacted.triangles.len()
                || reparsed.material_textures != compacted.material_textures
                || reparsed.materials != compacted.materials
                || reparsed.material_animations != compacted.material_animations
                || reparsed.uv_animations != compacted.uv_animations
                || reparsed.effects_2dfx != compacted.effects_2dfx
                || reparsed.components != compacted.components
                || reparsed.frames != compacted.frames
            {
                return Err(
                    "DFF compaction candidate failed semantic round-trip validation".to_string(),
                );
            }
            bytes = candidate;
            applied_compaction = compaction;
            reasons.push(format!(
                "lossless compaction removed {} vertex/vertices, {} triangle(s), and {} material slot(s); reordered {} opaque triangle position(s) and {} transparent face(s)",
                compaction.vertices_removed,
                compaction.invalid_triangles_removed
                    + compaction.degenerate_triangles_removed
                    + compaction.duplicate_triangles_removed,
                compaction.materials_removed,
                compaction.triangles_reordered,
                transparent_faces_reordered,
            ));
        } else {
            warnings.push(
                "lossless topology compaction skipped because the DFF has an invalid or unsupported frame/component hierarchy"
                    .to_string(),
            );
        }
    }
    let bounds_vertices = if applied_compaction == DffLosslessCompactionStats::default() {
        raw.vertices
            .iter()
            .copied()
            .filter(|vertex| vertex.x.is_finite() && vertex.y.is_finite() && vertex.z.is_finite())
            .collect::<Vec<_>>()
    } else {
        compacted.vertices.clone()
    };
    if bounds_vertices.is_empty() {
        return Err("DFF has no finite geometry bounds".to_string());
    }
    let bounds = bounds_from_vertices(&bounds_vertices);
    let size = bounds.max - bounds.min;
    if size.max_element() > 100_000.0 {
        warnings.push(format!(
            "model bounds are unusually large ({:.1} x {:.1} x {:.1}); preserved for review",
            size.x, size.y, size.z
        ));
    }
    if raw.vertices.len() > 1_000_000 || raw.triangles.len() > 1_000_000 {
        warnings.push(format!(
            "model is unusually dense ({} vertices, {} triangles); preserved for review",
            raw.vertices.len(),
            raw.triangles.len()
        ));
    }

    if let Some(reordered) = repair_dff_uv_anim_dictionary_order(&bytes) {
        bytes = reordered;
        reasons.push("moved UV animation dictionary before clump".to_string());
    }
    if let Some(fixed) = repair_dff_uv_anim_right_to_render(&bytes) {
        bytes = fixed;
        reasons.push("added UV animation Right to Render pipeline marker".to_string());
    }
    let repaired_bounds = repair_dff_bounds_spheres(&mut bytes);
    if repaired_bounds != 0 {
        reasons.push(format!(
            "repaired {repaired_bounds} geometry bounds sphere(s)"
        ));
    }
    let (needs_normalize, issues) = dff_geometry_issue_summary(&bytes);
    // Normals affect visible lighting. Deep optimization preserves them even
    // for building-tagged models; the separate explicit DFF repair command can
    // still apply the legacy building-normal policy when requested.
    let include_normals = dff_has_geometry_normals(&bytes);
    if let Some(fixed) = repair_dff_missing_prelight_streams(&bytes)? {
        bytes = fixed;
        reasons.push("filled missing day/night prelight stream".to_string());
    }
    if let Some(fixed) = repair_dff_uv_anim_legacy_basis(name, &bytes, include_normals)? {
        bytes = fixed;
        reasons.push("converted legacy Eagle UV animation slots to DragonFF layout".to_string());
    }
    if needs_normalize {
        bytes = normalize_dff_entry(name, &bytes, include_normals)?;
        if needs_normalize {
            reasons.push(if issues.is_empty() {
                "normalized malformed DFF geometry".to_string()
            } else {
                format!("normalized DFF geometry ({})", issues.join(", "))
            });
        }
    }
    let (invalid, remaining) = dff_geometry_issue_summary(&bytes);
    if invalid {
        return Err(format!(
            "DFF remains structurally invalid after repair: {}",
            remaining.join(", ")
        ));
    }
    if bytes == original {
        reasons.clear();
    }
    Ok(DffOptimizeOutput {
        bytes,
        reasons,
        warnings,
        compaction: applied_compaction,
        transparent_faces_reordered,
    })
}

#[derive(Default)]
pub(super) struct DffTextureSanitizeContext {
    pub(super) scopes_by_dff: HashMap<String, BTreeSet<String>>,
    pub(super) textures_by_txd: HashMap<String, HashSet<String>>,
}

pub(super) fn dff_texture_sanitize_context(app: &AppState) -> DffTextureSanitizeContext {
    let mut context = DffTextureSanitizeContext::default();
    for definition in app.definitions.values() {
        let Some(txd) = definition_txd_name_from_attrs(definition) else {
            continue;
        };
        let dff = asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff");
        context
            .scopes_by_dff
            .entry(dff)
            .or_default()
            .insert(asset_key(txd, ".txd"));
    }
    for (texture_name, entries) in &app.txd_textures {
        for entry in entries {
            context
                .textures_by_txd
                .entry(asset_key(&entry.txd_name, ".txd"))
                .or_default()
                .insert(lower(texture_name));
        }
    }
    context
}

pub(super) fn sanitize_dff_texture_references(
    dff_name: &str,
    bytes: &[u8],
    context: &DffTextureSanitizeContext,
) -> Result<Option<(Vec<u8>, usize, usize, Vec<String>)>, String> {
    let Some(txd_scopes) = context.scopes_by_dff.get(&asset_key(dff_name, ".dff")) else {
        return Ok(None);
    };
    if txd_scopes.is_empty() {
        return Ok(None);
    }
    let raw = parse_dff_mesh(bytes);
    if raw.vertices.is_empty() || raw.triangles.is_empty() {
        return Ok(None);
    }
    let source_names = raw.material_textures.clone();

    let mut renames = HashMap::<String, String>::new();
    for source_name in source_names {
        let source = lower(source_name.trim());
        if source.is_empty() || renames.contains_key(&source) {
            continue;
        }
        let sanitized = sanitize_texture_name(&source);
        if sanitized == source {
            continue;
        }
        // Only repair an unambiguous missing-name mismatch. Every TXD scope
        // used by this DFF must contain the sanitized name and omit the legacy
        // name, otherwise a global DFF rewrite could change or break another
        // definition that shares the model.
        let unambiguous = txd_scopes.iter().all(|txd| {
            context.textures_by_txd.get(txd).is_some_and(|textures| {
                !textures.contains(&source) && textures.contains(&sanitized)
            })
        });
        if unambiguous {
            renames.insert(source, sanitized);
        }
    }
    if renames.is_empty() {
        return Ok(None);
    }

    let (updated, references) = rewrite_dff_material_textures(bytes, &renames)?;
    if references == 0 {
        return Err(
            "sanitized texture names were detected but no DFF references were rewritten"
                .to_string(),
        );
    }
    let reparsed = parse_dff_mesh(&updated);
    for (source, sanitized) in &renames {
        if reparsed
            .material_textures
            .iter()
            .any(|name| lower(name.trim()) == *source)
            || !reparsed
                .material_textures
                .iter()
                .any(|name| lower(name.trim()) == *sanitized)
        {
            return Err(format!(
                "texture reference '{source}' -> '{sanitized}' failed semantic verification"
            ));
        }
    }
    let mut descriptions = renames
        .iter()
        .map(|(source, sanitized)| format!("{source} -> {sanitized}"))
        .collect::<Vec<_>>();
    descriptions.sort();
    Ok(Some((updated, renames.len(), references, descriptions)))
}

pub(super) fn repair_dff_img_archive(
    path: &Path,
    _building_dffs: &HashSet<String>,
    texture_context: &DffTextureSanitizeContext,
    repair_scope: DffRepairScope,
    result: &mut DffRepairResult,
) -> Result<(), String> {
    let img_entries = parse_img(path);
    if img_entries.is_empty() {
        return Ok(());
    }
    let mut changed = false;
    let mut packed = Vec::<(String, Vec<u8>)>::new();
    let mut written_entries = Vec::<(String, Vec<u8>)>::new();
    for entry in img_entries {
        let mut bytes = read_img_entry(&entry);
        let len = replacement_entry_len(&entry.name, &bytes);
        bytes.truncate(len.min(bytes.len()));
        let original_bytes = bytes.clone();
        if asset_ext(&entry.name).is_some_and(|ext| ext.eq_ignore_ascii_case("dff")) {
            result.scanned += 1;
            let mut prelighting_fixed = false;
            let mut uv_reordered = false;
            let mut uv_pipeline_fixed = false;
            let mut uv_legacy_slots_fixed = false;
            let mut normalized_entry = false;
            let mut bin_mesh_batches_removed = 0usize;
            let mut lighting_flags_fixed = 0usize;
            let mut reasons = Vec::<String>::new();
            let mut bounds_fixed = 0usize;
            if repair_scope.prelighting {
                // Run this independently before broader normalization. Otherwise a
                // structural rewrite can synthesize the absent stream first and hide
                // which DFF actually needed the dedicated prelighting repair.
                match repair_dff_missing_prelight_streams(&bytes) {
                    Ok(Some(fixed)) => {
                        bytes = fixed;
                        prelighting_fixed = true;
                        reasons.push("filled missing day/night prelight stream".to_string());
                    }
                    Ok(None) => {}
                    Err(err) => {
                        result.skipped += 1;
                        result
                            .errors
                            .push(format!("{}:{}: {}", path.display(), entry.name, err));
                        packed.push((entry.name, original_bytes));
                        continue;
                    }
                }
            }
            if repair_scope.dff_issues {
                match canonicalize_dff_bin_mesh_batches(&bytes) {
                    Ok(Some((fixed, removed))) => {
                        bytes = fixed;
                        bin_mesh_batches_removed = removed;
                        reasons.push(format!(
                            "collapsed {removed} redundant BinMesh material batch(es)"
                        ));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        result.skipped += 1;
                        result.errors.push(format!(
                            "{}:{}: BinMesh repair failed: {err}",
                            path.display(),
                            entry.name
                        ));
                        packed.push((entry.name, original_bytes));
                        continue;
                    }
                }
                match repair_dff_normal_less_lighting_flags(&mut bytes) {
                    Ok(fixed) => {
                        lighting_flags_fixed = fixed;
                        if fixed != 0 {
                            reasons.push(format!(
                                "cleared lighting on {fixed} normal-less geometry section(s)"
                            ));
                        }
                    }
                    Err(err) => {
                        result.skipped += 1;
                        result.errors.push(format!(
                            "{}:{}: geometry lighting-flag repair failed: {err}",
                            path.display(),
                            entry.name
                        ));
                        packed.push((entry.name, original_bytes));
                        continue;
                    }
                }
                if let Some(reordered) = repair_dff_uv_anim_dictionary_order(&bytes) {
                    bytes = reordered;
                    uv_reordered = true;
                    reasons.push("moved UV animation dictionary before clump".to_string());
                }
                if let Some(fixed) = repair_dff_uv_anim_right_to_render(&bytes) {
                    bytes = fixed;
                    uv_pipeline_fixed = true;
                    reasons.push("added UV animation Right to Render pipeline marker".to_string());
                }
                bounds_fixed = repair_dff_bounds_spheres(&mut bytes);
                if bounds_fixed != 0 {
                    reasons.push(format!("repaired {bounds_fixed} geometry bounds sphere(s)"));
                }
                let (needs_normalize, issues) = dff_geometry_issue_summary(&bytes);
                // Authored normals are valid RenderWare data in Vice City and
                // affect runtime lighting. Structural validation must not
                // remove them merely because an IDE entry is a building.
                let include_normals = dff_has_geometry_normals(&bytes);
                match repair_dff_uv_anim_legacy_basis(&entry.name, &bytes, include_normals) {
                    Ok(Some(fixed)) => {
                        bytes = fixed;
                        uv_legacy_slots_fixed = true;
                        normalized_entry = true;
                        reasons.push(
                            "converted legacy Eagle UV animation slots to DragonFF layout"
                                .to_string(),
                        );
                    }
                    Ok(None) => {}
                    Err(err) => {
                        result.skipped += 1;
                        result
                            .errors
                            .push(format!("{}:{}: {}", path.display(), entry.name, err));
                        packed.push((entry.name, original_bytes));
                        continue;
                    }
                }
                if needs_normalize {
                    match normalize_dff_entry(&entry.name, &bytes, include_normals) {
                        Ok(normalized) => {
                            bytes = normalized;
                            normalized_entry = true;
                            if needs_normalize && !issues.is_empty() {
                                reasons.push(format!(
                                    "normalized DFF geometry ({})",
                                    issues.join(", ")
                                ));
                            } else if needs_normalize {
                                reasons.push("normalized DFF geometry".to_string());
                            }
                        }
                        Err(err) => {
                            result.skipped += 1;
                            result.errors.push(format!(
                                "{}:{}: {} ({})",
                                path.display(),
                                entry.name,
                                err,
                                issues.join(", ")
                            ));
                            bytes = original_bytes;
                            packed.push((entry.name, bytes));
                            continue;
                        }
                    }
                }
            }
            if repair_scope.texture_names {
                match sanitize_dff_texture_references(&entry.name, &bytes, texture_context) {
                    Ok(Some((updated, names, references, renames))) => {
                        bytes = updated;
                        result.sanitized_texture_names += names;
                        result.sanitized_texture_references += references;
                        reasons.push(format!(
                            "sanitized {references} texture reference(s) ({})",
                            renames.join(", ")
                        ));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        result.skipped += 1;
                        result.errors.push(format!(
                            "{}:{}: texture-name repair failed: {err}",
                            path.display(),
                            entry.name
                        ));
                        bytes = original_bytes;
                        packed.push((entry.name, bytes));
                        continue;
                    }
                }
            }
            if bytes != original_bytes {
                result.prelighting_fixed += usize::from(prelighting_fixed);
                result.uv_anim_reordered += usize::from(uv_reordered);
                result.uv_anim_pipeline_fixed += usize::from(uv_pipeline_fixed);
                result.uv_anim_legacy_slots_fixed += usize::from(uv_legacy_slots_fixed);
                result.normalized += usize::from(normalized_entry);
                result.bin_mesh_batches_removed += bin_mesh_batches_removed;
                result.lighting_flags_fixed += lighting_flags_fixed;
                result.bounds_fixed += bounds_fixed;
                result.repaired += 1;
                changed = true;
                result
                    .repaired_dff_names
                    .push(asset_key(&entry.name, ".dff"));
                result.repaired_entries.push(format!(
                    "{}:{} - {}",
                    path.display(),
                    entry.name,
                    reasons.join("; ")
                ));
                written_entries.push((entry.name.clone(), bytes.clone()));
            } else if !reasons.is_empty() {
                bytes = original_bytes;
            }
        }
        packed.push((entry.name, bytes));
    }
    if changed {
        write_img_archive(path, &packed)?;
        let verified_entries = parse_img(path);
        for (name, expected) in written_entries {
            let Some(entry) = verified_entries
                .iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(&name))
            else {
                return Err(format!(
                    "{}:{name}: repair was not written to IMG",
                    path.display()
                ));
            };
            let mut actual = read_img_entry(entry);
            let expected_len = replacement_entry_len(&name, &expected);
            let actual_len = replacement_entry_len(&entry.name, &actual);
            let expected = &expected[..expected_len.min(expected.len())];
            actual.truncate(actual_len.min(actual.len()));
            if actual != expected {
                return Err(format!(
                    "{}:{name}: repair did not verify after IMG write (expected {} bytes, found {} bytes)",
                    path.display(),
                    expected.len(),
                    actual.len()
                ));
            }
        }
    }
    Ok(())
}

#[allow(dead_code)]
pub(crate) fn repair_dffs_in_root(root: &Path) -> DffRepairResult {
    repair_dffs_in_root_with_context(
        root,
        HashSet::new(),
        DffTextureSanitizeContext::default(),
        DffRepairScope::default(),
    )
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn repair_dffs_in_root_with_buildings(
    root: &Path,
    building_dffs: HashSet<String>,
) -> DffRepairResult {
    repair_dffs_in_root_with_context(
        root,
        building_dffs,
        DffTextureSanitizeContext::default(),
        DffRepairScope::default(),
    )
}

pub(super) fn repair_dffs_in_root_with_context(
    root: &Path,
    building_dffs: HashSet<String>,
    texture_context: DffTextureSanitizeContext,
    repair_scope: DffRepairScope,
) -> DffRepairResult {
    let started = Instant::now();
    let mut result = DffRepairResult {
        scope: repair_scope,
        scanned: 0,
        repaired: 0,
        prelighting_fixed: 0,
        sanitized_texture_names: 0,
        sanitized_texture_references: 0,
        normalized: 0,
        bin_mesh_batches_removed: 0,
        lighting_flags_fixed: 0,
        bounds_fixed: 0,
        uv_anim_reordered: 0,
        uv_anim_pipeline_fixed: 0,
        uv_anim_legacy_slots_fixed: 0,
        skipped: 0,
        repaired_dff_names: Vec::new(),
        repaired_entries: Vec::new(),
        errors: Vec::new(),
        elapsed: 0.0,
    };
    for path in project_img_files(root) {
        if let Err(err) = repair_dff_img_archive(
            &path,
            &building_dffs,
            &texture_context,
            repair_scope,
            &mut result,
        ) {
            result.errors.push(format!("{}: {err}", path.display()));
        }
    }
    result.repaired_dff_names.sort();
    result.repaired_dff_names.dedup();
    result.elapsed = started.elapsed().as_secs_f32();
    result
}

pub(crate) fn building_dff_set(app: &AppState) -> HashSet<String> {
    app.placements
        .iter()
        .filter(|placement| placement.tag.eq_ignore_ascii_case("building"))
        .map(|placement| {
            let dff_ref = app
                .definitions
                .get(&placement.id)
                .and_then(|def| def.attrs.get("dff"))
                .filter(|value| !value.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| placement.dff.clone());
            asset_key(&dff_ref, ".dff")
        })
        .collect()
}

pub(super) fn dff_repair_scope_label(scope: DffRepairScope) -> String {
    let mut labels = Vec::new();
    if scope.dff_issues {
        labels.push("DFF issues");
    }
    if scope.prelighting {
        labels.push("missing prelighting");
    }
    if scope.texture_names {
        labels.push("texture names");
    }
    if labels.is_empty() {
        "nothing selected".to_string()
    } else {
        labels.join(" + ")
    }
}

pub(crate) fn request_dff_repair(app: &mut AppState) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_picker_rx.is_some()
        || app.dff_repair_rx.is_some()
        || app.dff_repair_refresh.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.corona_generation_job.is_some()
        || app.day_night_merge_job.is_some()
        || app.light_lod_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.dff_geometry_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
    {
        app.status_message =
            "DFF repair cannot start while another asset writer is running.".to_string();
        return;
    }
    let root = app.root.clone();
    let building_dffs = building_dff_set(app);
    let repair_scope = app.dff_repair_scope;
    if !repair_scope.any() {
        app.status_message = "Select at least one Repair DFFs category first.".to_string();
        return;
    }
    let texture_context = if repair_scope.texture_names {
        dff_texture_sanitize_context(app)
    } else {
        DffTextureSanitizeContext::default()
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            repair_dffs_in_root_with_context(&root, building_dffs, texture_context, repair_scope)
        })
        .unwrap_or_else(|err| {
            let detail = err
                .downcast_ref::<&str>()
                .map(|value| (*value).to_string())
                .or_else(|| err.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            DffRepairResult {
                scope: repair_scope,
                scanned: 0,
                repaired: 0,
                prelighting_fixed: 0,
                sanitized_texture_names: 0,
                sanitized_texture_references: 0,
                normalized: 0,
                bin_mesh_batches_removed: 0,
                lighting_flags_fixed: 0,
                bounds_fixed: 0,
                uv_anim_reordered: 0,
                uv_anim_pipeline_fixed: 0,
                uv_anim_legacy_slots_fixed: 0,
                skipped: 0,
                repaired_dff_names: Vec::new(),
                repaired_entries: Vec::new(),
                errors: vec![format!("DFF repair worker crashed: {detail}")],
                elapsed: 0.0,
            }
        });
        let _ = tx.send(result);
    });
    app.dff_repair_rx = Some(rx);
    app.status_message = format!(
        "DFF repair ({}) scan started...",
        dff_repair_scope_label(repair_scope)
    );
}

pub(crate) fn update_dff_repair_job(app: &mut AppState) {
    if let Some(mut refresh) = app.dff_repair_refresh.take() {
        let frame_started = Instant::now();
        let mut applied = 0usize;
        while refresh.next_definition < refresh.definition_ids.len()
            && applied < 8
            && frame_started.elapsed() < Duration::from_millis(4)
        {
            let definition_id = &refresh.definition_ids[refresh.next_definition];
            if recompile_definition_mesh(app, definition_id) {
                refresh.refreshed += 1;
            }
            refresh.next_definition += 1;
            applied += 1;
        }
        if refresh.next_definition < refresh.definition_ids.len() {
            app.status_message = format!(
                "DFF repair: refreshing preview {}/{}...",
                refresh.next_definition,
                refresh.definition_ids.len()
            );
            app.dff_repair_refresh = Some(refresh);
        } else {
            if refresh.refreshed > 0 {
                rebuild_render_cells(app);
            }
            finish_dff_repair(app, refresh.result, refresh.refreshed);
        }
        return;
    }

    let Some(rx) = app.dff_repair_rx.take() else {
        return;
    };
    match rx.try_recv() {
        Ok(result) => {
            let repaired = result
                .repaired_dff_names
                .iter()
                .cloned()
                .collect::<HashSet<_>>();
            let mut definition_ids = app
                .definitions
                .values()
                .filter_map(|definition| {
                    let dff = asset_key_opt(definition.attrs.get("dff"), &definition.id, ".dff");
                    repaired.contains(&dff).then(|| definition.id.clone())
                })
                .collect::<Vec<_>>();
            definition_ids.sort();
            definition_ids.dedup();
            if definition_ids.is_empty() {
                finish_dff_repair(app, result, 0);
            } else {
                app.dff_repair_refresh = Some(DffRepairRefresh {
                    result,
                    definition_ids,
                    next_definition: 0,
                    refreshed: 0,
                });
                app.status_message = "DFF repair scan finished; refreshing preview...".to_string();
            }
        }
        Err(mpsc::TryRecvError::Empty) => {
            app.status_message = "DFF repair scan running...".to_string();
            app.dff_repair_rx = Some(rx);
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.status_message = "DFF repair scan failed: worker disconnected".to_string();
        }
    }
}

pub(super) fn finish_dff_repair(app: &mut AppState, result: DffRepairResult, refreshed: usize) {
    invalidate_validation_cache(app);
    app.status_message = if result.errors.is_empty() {
        format!(
            "DFF repair ({}) finished in {:.1}s: scanned {}, repaired {}, fixed missing prelighting in {} DFF(s), removed {} redundant BinMesh batch(es), corrected {} normal-less lighting flag(s), sanitized {} texture name(s) across {} reference(s), refreshed {} preview definition(s) (normalized {}, bounds {}, uv-anim reordered {}, uv-anim pipeline {}, uv-anim legacy slots {}).",
            dff_repair_scope_label(result.scope),
            result.elapsed,
            result.scanned,
            result.repaired,
            result.prelighting_fixed,
            result.bin_mesh_batches_removed,
            result.lighting_flags_fixed,
            result.sanitized_texture_names,
            result.sanitized_texture_references,
            refreshed,
            result.normalized,
            result.bounds_fixed,
            result.uv_anim_reordered,
            result.uv_anim_pipeline_fixed,
            result.uv_anim_legacy_slots_fixed
        )
    } else {
        format!(
            "DFF repair ({}) finished with {} error(s). Scanned {}, repaired {}, sanitized {} texture name(s), skipped {}. Click status bar to view log.",
            dff_repair_scope_label(result.scope),
            result.errors.len(),
            result.scanned,
            result.repaired,
            result.sanitized_texture_names,
            result.skipped
        )
    };
    let mut log = vec![app.status_message.clone()];
    if result.repaired_entries.is_empty() {
        log.push("No DFF entries needed repair.".to_string());
    } else {
        log.push("Repaired DFF entries:".to_string());
        log.extend(result.repaired_entries);
    }
    let open_log = log.len() > 2 || !result.errors.is_empty();
    log.extend(result.errors);
    set_save_log(app, "DFF Repair + Texture Names", log, open_log);
}

pub(super) fn repair_dff_archive_bounds_in_root(root: &Path) -> Result<usize, String> {
    let mut repaired = 0usize;
    for img_path in collect_resource_img_files(root) {
        let entries: Vec<ImgEntry> = parse_img(&img_path)
            .into_iter()
            .filter(|entry| {
                asset_ext(&entry.name).is_some_and(|ext| ext.eq_ignore_ascii_case("dff"))
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        let mut bytes =
            fs::read(&img_path).map_err(|err| format!("{}: {err}", img_path.display()))?;
        let mut changed = false;
        for entry in entries {
            let start = entry.offset as usize;
            let end = start.saturating_add(entry.size as usize).min(bytes.len());
            if start >= end {
                continue;
            }
            let count = repair_dff_bounds_spheres(&mut bytes[start..end]);
            if count != 0 {
                repaired += count;
                changed = true;
            }
        }
        if changed {
            fs::write(&img_path, &bytes).map_err(|err| format!("{}: {err}", img_path.display()))?;
        }
    }
    Ok(repaired)
}
