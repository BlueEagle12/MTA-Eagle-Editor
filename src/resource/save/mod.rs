#![cfg_attr(windows, allow(unreachable_code))]

use super::super::*;

mod dff_repair;
mod maintenance;
mod pickers;
mod replacements;
mod session;
#[cfg(test)]
mod tests;

use crate::resource::eagle_scene::{
    EAGLE_SCENE_FILE, EagleSceneSectionUpdate, LegacySceneImport, PreparedEagleSceneMigration,
    SECTION_LIGHTS, SECTION_MATERIAL_CLASSES, SECTION_MATERIAL_EMITTERS, SECTION_SAFE_COLLISIONS,
    SECTION_SHADOW_CASTERS, eagle_scene_path, finalize_eagle_scene_migration,
    prepare_eagle_scene_migration, read_eagle_scene, read_eagle_scene_section,
    update_eagle_scene_sections,
};
pub(crate) use dff_repair::*;
pub(crate) use maintenance::*;
pub(crate) use pickers::*;
pub(crate) use replacements::*;
pub(crate) use session::*;

pub(crate) fn write_file_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    static NEXT_TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let seq = NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp_path = parent.join(format!(
        ".{file_name}.{}.{seq}.eagle_tmp",
        std::process::id()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(bytes.as_ref())?;
        if let Err(err) = file.sync_all()
            && err.kind() != std::io::ErrorKind::InvalidInput
            && err.kind() != std::io::ErrorKind::PermissionDenied
        {
            return Err(err);
        }
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        #[cfg(windows)]
        {
            if path.exists() {
                let _ = fs::remove_file(path);
                if fs::rename(&temp_path, path).is_ok() {
                    return Ok(());
                }
            }
        }
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    Ok(())
}

pub(crate) fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(crate) fn write_tag(tag: &str, attrs: &BTreeMap<String, String>) -> String {
    let mut out = format!("    <{tag}");
    for (key, value) in attrs {
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        out.push_str(&xml_escape(value));
        out.push('"');
    }
    if tag == "override" {
        out.push_str(" />\n");
        return out;
    }
    out.push_str(&format!("></{tag}>\n"));
    out
}

#[derive(Default)]
struct AssetCaseIndex {
    dff: HashMap<String, String>,
    col: HashMap<String, String>,
    txd: HashMap<String, String>,
}

impl AssetCaseIndex {
    fn build(root: &Path) -> Self {
        let mut index = Self::default();
        let mut img_files = collect_resource_img_files(root);
        img_files.sort();
        for path in img_files {
            for entry in parse_img(&path) {
                index.add_file_name(&entry.name);
            }
        }
        index.add_loose_assets(root);
        index.add_loose_assets(&wip_root_path(root));
        index
    }

    fn add_loose_assets(&mut self, root: &Path) {
        for dir in ["zones", "textures", "models"] {
            let path = root.join(dir);
            if !path.exists() {
                continue;
            }
            for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
                if entry.file_type().is_file() {
                    self.add_file_name(entry.file_name().to_string_lossy().as_ref());
                }
            }
        }
    }

    fn add_file_name(&mut self, name: &str) {
        let Some((stem, ext)) = split_asset_name(name) else {
            return;
        };
        let key = lower(&format!("{stem}.{ext}"));
        match ext.to_ascii_lowercase().as_str() {
            "dff" => {
                self.dff.entry(key).or_insert(stem);
            }
            "col" => {
                self.col.entry(key).or_insert(stem);
            }
            "txd" => {
                self.txd.entry(key).or_insert(stem);
            }
            _ => {}
        }
    }

    fn canonical_stem(&self, name: &str, ext: &str) -> Option<&str> {
        let key = asset_key(name, ext);
        match ext {
            ".dff" => self.dff.get(&key),
            ".col" => self.col.get(&key),
            ".txd" => self.txd.get(&key),
            _ => None,
        }
        .map(String::as_str)
    }
}

fn split_asset_name(name: &str) -> Option<(String, String)> {
    let trimmed = name.trim();
    let dot = trimmed.rfind('.')?;
    let stem = trimmed[..dot].trim();
    let ext = trimmed[dot + 1..].trim();
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some((stem.to_string(), ext.to_string()))
}

pub(crate) fn strip_legacy_light_mapper_stem(stem: &str) -> Option<String> {
    let stripped = stem.strip_prefix("lm_")?;
    let base = stripped
        .strip_suffix("_r")
        .or_else(|| stripped.strip_suffix("_u"))?;
    (!base.trim().is_empty()).then(|| base.to_string())
}

pub(crate) fn normalize_legacy_light_mapper_asset_name(name: &str) -> String {
    let Some((stem, ext)) = split_asset_name(name) else {
        return strip_legacy_light_mapper_stem(name).unwrap_or_else(|| name.to_string());
    };
    let stem = strip_legacy_light_mapper_stem(&stem).unwrap_or(stem);
    format!("{stem}.{ext}")
}

pub(crate) fn normalize_legacy_light_mapper_asset_stem(name: &str) -> String {
    let Some((stem, _)) = split_asset_name(name) else {
        return strip_legacy_light_mapper_stem(name).unwrap_or_else(|| name.to_string());
    };
    strip_legacy_light_mapper_stem(&stem).unwrap_or(stem)
}

pub(crate) fn dff_override_stem(def_id: &str, dff: Option<&str>) -> Option<String> {
    let current = dff.map(str::trim).filter(|value| !value.is_empty())?;
    let normalized = normalize_legacy_light_mapper_asset_stem(current);
    (asset_key(&normalized, ".dff") != asset_key(def_id, ".dff")).then_some(normalized)
}

fn canonicalize_asset_attr(
    attrs: &mut BTreeMap<String, String>,
    key: &str,
    fallback: &str,
    ext: &str,
    index: &AssetCaseIndex,
) {
    let current = attrs
        .get(key)
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback);
    let normalized = normalize_legacy_light_mapper_asset_stem(current);
    let current = normalized.as_str();
    let Some(canonical) = index.canonical_stem(current, ext) else {
        if attrs.get(key).is_some_and(|value| value.trim() != current) {
            attrs.insert(key.to_string(), current.to_string());
        }
        return;
    };
    if !attrs.contains_key(key) || canonical != current {
        attrs.insert(key.to_string(), canonical.to_string());
    }
}

fn canonicalize_txd_attr(attrs: &mut BTreeMap<String, String>, index: &AssetCaseIndex) {
    let Some(txd) = attrs.get("txd").cloned() else {
        return;
    };
    let canonical: Vec<_> = txd
        .split(',')
        .map(|name| {
            let trimmed = name.trim();
            index
                .canonical_stem(trimmed, ".txd")
                .unwrap_or(trimmed)
                .to_string()
        })
        .collect();
    attrs.insert("txd".to_string(), canonical.join(","));
}

fn canonicalize_definition_asset_attrs(
    def: &Definition,
    attrs: &mut BTreeMap<String, String>,
    index: &AssetCaseIndex,
) {
    let implicit_col_fallback = attrs
        .get("dff")
        .or_else(|| attrs.get("model"))
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(normalize_legacy_light_mapper_asset_stem)
        .unwrap_or_else(|| def.id.clone());
    if let Some(dff) = dff_override_stem(&def.id, attrs.get("dff").map(String::as_str)) {
        let canonical = index.canonical_stem(&dff, ".dff").unwrap_or(&dff);
        attrs.insert("dff".to_string(), canonical.to_string());
    } else {
        attrs.remove("dff");
    }
    canonicalize_asset_attr(attrs, "col", &implicit_col_fallback, ".col", index);
    canonicalize_txd_attr(attrs, index);
}

fn write_scene_files_data(
    zones_source: &[String],
    map_documents: &[crate::resource::mta_maps::MapDocument],
    eagle_zone_offsets: EagleZoneOffsets,
    placements: &[Placement],
    definitions: &HashMap<String, Definition>,
    readonly_definition_ids: &HashSet<String>,
    element_states: &[ElementState],
    root: &Path,
) -> Result<(), Vec<String>> {
    let mut owned_definitions = definitions.clone();
    crate::resource::zones::rehome_definitions(
        &mut owned_definitions,
        readonly_definition_ids,
        placements,
        element_states,
    );
    let definitions = &owned_definitions;
    let mut zones: Vec<_> = zones_source
        .iter()
        .filter(|z| crate::resource::mta_maps::map_path(z).is_none())
        .filter(|z| {
            !placements
                .iter()
                .any(|p| p.zone == **z && is_default_world_placement(p))
                || placements
                    .iter()
                    .any(|p| p.zone == **z && !is_default_world_placement(p))
        })
        .cloned()
        .collect();
    let mut known_zones: HashSet<String> = zones.iter().cloned().collect();
    for placement in placements {
        if !is_default_world_placement(placement)
            && crate::resource::mta_maps::map_path(&placement.zone).is_none()
            && known_zones.insert(placement.zone.clone())
        {
            zones.push(placement.zone.clone());
        }
    }
    for def in definitions.values() {
        if readonly_definition_ids.contains(&def.id) {
            continue;
        }
        if crate::resource::mta_maps::map_path(&def.zone).is_some() {
            return Err(vec![format!(
                "Custom model definition {} needs an Eagle zone",
                def.id
            )]);
        }
        if known_zones.insert(def.zone.clone()) {
            zones.push(def.zone.clone());
        }
    }
    let invalid_zones = zones
        .iter()
        .filter(|zone| !is_safe_zone_name(zone))
        .cloned()
        .collect::<Vec<_>>();
    if !invalid_zones.is_empty() {
        return Err(invalid_zones
            .into_iter()
            .map(|zone| {
                format!(
                    "Refusing to save unsafe zone name {:?}; zone names must be one plain path component",
                    zone
                )
            })
            .collect());
    }
    for p in placements {
        if let Some(path) = crate::resource::mta_maps::map_path(&p.zone) {
            if !map_documents.iter().any(|d| d.path == path) {
                return Err(vec![format!(
                    "Placement destination {path} is not registered"
                )]);
            }
        }
    }
    fs::create_dir_all(root).map_err(|e| vec![e.to_string()])?;
    crate::resource::mta_maps::save_documents(root, map_documents, placements, element_states)?;
    let asset_case_index = AssetCaseIndex::build(root);

    // Build these indexes once. Monaco-sized resources can contain many zones;
    // scanning every placement and definition again for each zone made saves
    // quadratic in practice.
    let mut placements_by_zone: HashMap<&str, Vec<(usize, &Placement)>> = HashMap::new();
    for (idx, placement) in placements.iter().enumerate() {
        if is_default_world_placement(placement) {
            continue;
        }
        placements_by_zone
            .entry(placement.zone.as_str())
            .or_default()
            .push((idx, placement));
    }
    let mut definitions_by_zone: HashMap<&str, Vec<&Definition>> = HashMap::new();
    for def in definitions.values() {
        if !readonly_definition_ids.contains(&def.id) {
            definitions_by_zone
                .entry(def.zone.as_str())
                .or_default()
                .push(def);
        }
    }

    let mut errors = Vec::new();
    for zone in &zones {
        let zone_dir = root.join("zones").join(zone);
        if let Err(err) = fs::create_dir_all(&zone_dir) {
            errors.push(format!("{}: {err}", zone_dir.display()));
            continue;
        }

        let mut map = String::from("<map>\n");
        map.push_str("    <info name=\"MTA:SA Eagle Edit\" author=\"MTA:SA Eagle Edit\" version=\"1.0\"></info>\n");
        for &(idx, placement) in placements_by_zone
            .get(zone.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            if element_states.get(idx).is_some_and(|state| state.deleted) {
                continue;
            }
            let mut attrs = placement.attrs.clone();
            attrs.retain(|key, _| !key.starts_with("__map"));
            attrs.insert("id".to_string(), placement.id.clone());
            map.push_str(&write_tag(&placement.tag, &attrs));
        }
        map.push_str("</map>\n");
        let map_path = zone_dir.join(format!("{zone}.map"));
        if let Err(err) = write_file_atomic(&map_path, map) {
            errors.push(format!("{}: {err}", map_path.display()));
        }

        let mut defs = String::from("<zoneDefinitions>\n");
        let mut zone_defs = definitions_by_zone
            .get(zone.as_str())
            .cloned()
            .unwrap_or_default();
        zone_defs.sort_by(|a, b| a.id.cmp(&b.id));
        for def in zone_defs {
            let mut attrs = def.attrs.clone();
            attrs.insert("id".to_string(), def.id.clone());
            attrs.insert("zone".to_string(), def.zone.clone());
            if is_override_definition(def) {
                let explicit_keys: Vec<String> = attrs
                    .get("__overrideAttrs")
                    .map(|value| {
                        value
                            .split(',')
                            .map(str::trim)
                            .filter(|key| !key.is_empty())
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut override_attrs = BTreeMap::new();
                override_attrs.insert("id".to_string(), def.id.clone());
                for key in explicit_keys {
                    if let Some(value) = attrs.get(&key).cloned() {
                        override_attrs.insert(key, value);
                    }
                }
                defs.push_str(&write_tag("override", &override_attrs));
            } else {
                canonicalize_definition_asset_attrs(def, &mut attrs, &asset_case_index);
                attrs.remove("__override");
                attrs.remove("__overrideAttrs");
                defs.push_str(&write_tag("definition", &attrs));
            }
        }
        defs.push_str("</zoneDefinitions>\n");
        let def_path = zone_dir.join(format!("{zone}.definition"));
        if let Err(err) = write_file_atomic(&def_path, defs) {
            errors.push(format!("{}: {err}", def_path.display()));
        }
    }
    let mut zones_text = String::new();
    if let Some(offset) = eagle_zone_offsets.offset {
        zones_text.push_str(&format!("#offset {},{},{}\n", offset.x, offset.y, offset.z));
    }
    if let Some(offset) = eagle_zone_offsets.water_offset {
        zones_text.push_str(&format!(
            "#waterOffset {},{},{}\n",
            offset.x, offset.y, offset.z
        ));
    }
    if !zones.is_empty() {
        zones_text.push_str(&zones.join("\n"));
        zones_text.push('\n');
    }
    let zones_path = root.join("eagleZones.txt");
    if let Err(err) = write_file_atomic(&zones_path, zones_text) {
        errors.push(format!("{}: {err}", zones_path.display()));
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub(crate) fn write_scene_files(app: &AppState, root: &Path) -> Result<(), Vec<String>> {
    write_scene_files_data(
        &app.zones,
        &app.map_documents,
        app.eagle_zone_offsets,
        &app.placements,
        &app.definitions,
        &app.readonly_definition_ids,
        &app.element_states,
        root,
    )
}

fn insert_level_xml_entry(path: &Path, root_tag: &str, entry: &str) -> Result<(), String> {
    let closing = format!("</{root_tag}>");
    let mut document =
        fs::read_to_string(path).unwrap_or_else(|_| format!("<{root_tag}>\n{closing}\n"));
    let at = document
        .rfind(&closing)
        .ok_or_else(|| format!("{} has no {closing} closing tag", path.display()))?;
    document.insert_str(at, entry);
    write_file_atomic(path, document).map_err(|err| format!("{}: {err}", path.display()))
}

pub(crate) fn stage_imported_level_asset(
    root: &Path,
    definition: &Definition,
    placement: Option<&Placement>,
) -> Result<(), String> {
    if !is_safe_zone_name(&definition.zone) {
        return Err(format!("Unsafe level zone name {:?}", definition.zone));
    }
    let zone_dir = root.join("zones").join(&definition.zone);
    fs::create_dir_all(&zone_dir).map_err(|err| format!("{}: {err}", zone_dir.display()))?;

    let mut attrs = definition.attrs.clone();
    attrs.insert("id".to_string(), definition.id.clone());
    canonicalize_definition_asset_attrs(definition, &mut attrs, &AssetCaseIndex::build(root));
    let definition_entry = write_tag("definition", &attrs);
    insert_level_xml_entry(
        &zone_dir.join(format!("{}.definition", definition.zone)),
        "zoneDefinitions",
        &definition_entry,
    )?;

    if let Some(placement) = placement {
        let mut attrs = placement.attrs.clone();
        attrs.insert("id".to_string(), placement.id.clone());
        let map_entry = write_tag(&placement.tag, &attrs);
        insert_level_xml_entry(
            &zone_dir.join(format!("{}.map", definition.zone)),
            "map",
            &map_entry,
        )?;
    }

    let zones_path = root.join("eagleZones.txt");
    let mut zones = fs::read_to_string(&zones_path).unwrap_or_default();
    if !zones.lines().any(|line| line.trim() == definition.zone) {
        if !zones.is_empty() && !zones.ends_with('\n') {
            zones.push('\n');
        }
        zones.push_str(&definition.zone);
        zones.push('\n');
        write_file_atomic(&zones_path, zones)
            .map_err(|err| format!("{}: {err}", zones_path.display()))?;
    }
    Ok(())
}

pub(crate) fn replacement_asset_root(app: &AppState) -> PathBuf {
    if app.loaded_wip {
        wip_root_path(&app.root)
    } else {
        app.root.clone()
    }
}

pub(crate) fn copy_replacement_archive(src_root: &Path, dst_root: &Path) -> Result<usize, String> {
    let src = src_root.join("imgs").join(REPLACEMENT_IMG);
    if !src.is_file() {
        return Ok(0);
    }
    let dst_dir = dst_root.join("imgs");
    fs::create_dir_all(&dst_dir).map_err(|err| format!("{}: {err}", dst_dir.display()))?;
    let dst = dst_dir.join(REPLACEMENT_IMG);
    if src == dst {
        return Ok(1);
    }
    fs::copy(&src, &dst)
        .map(|_| 1)
        .map_err(|err| format!("{} -> {}: {err}", src.display(), dst.display()))
}

pub(crate) const RW_VERSION: u32 = 0x1803ffff;

pub(crate) fn rw_chunk(id: u32, data: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 12);
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&RW_VERSION.to_le_bytes());
    out.extend_from_slice(&data);
    out
}

pub(crate) fn rw_string(value: &str) -> Vec<u8> {
    let mut bytes = value.as_bytes().to_vec();
    bytes.push(0);
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes
}
