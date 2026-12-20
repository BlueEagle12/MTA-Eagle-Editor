#![cfg_attr(windows, allow(unreachable_code))]

use super::*;

pub(crate) fn remove_replacement_archive_entries(
    root: &Path,
    keys: &HashSet<String>,
) -> Result<usize, String> {
    if keys.is_empty() {
        return Ok(0);
    }
    let img_path = root.join("imgs").join(REPLACEMENT_IMG);
    if !img_path.is_file() {
        return Ok(0);
    }
    let mut entries = Vec::<(String, Vec<u8>)>::new();
    let mut removed = 0usize;
    for entry in parse_img(&img_path) {
        let mut data = read_img_entry(&entry);
        let len = replacement_entry_len(&entry.name, &data);
        data.truncate(len);
        if keys.contains(&lower(&entry.name)) {
            removed += 1;
        } else {
            entries.push((entry.name, data));
        }
    }
    write_img_archive(&img_path, &entries)?;
    Ok(removed)
}

pub(crate) fn rename_replacement_archive_entry(
    root: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<bool, String> {
    let img_path = root.join("imgs").join(REPLACEMENT_IMG);
    if !img_path.is_file() {
        return Ok(false);
    }
    let old_name = normalize_legacy_light_mapper_asset_name(old_name);
    let new_name = normalize_legacy_light_mapper_asset_name(new_name);
    if lower(&old_name) == lower(&new_name) {
        return Ok(false);
    }
    let old_key = lower(&old_name);
    let new_key = lower(&new_name);
    let mut entries = Vec::<(String, Vec<u8>)>::new();
    let mut renamed = false;
    for entry in parse_img(&img_path) {
        let mut data = read_img_entry(&entry);
        let len = replacement_entry_len(&entry.name, &data);
        data.truncate(len);
        let entry_name = normalize_legacy_light_mapper_asset_name(&entry.name);
        let key = lower(&entry_name);
        if key == old_key {
            entries.push((new_name.clone(), data));
            renamed = true;
        } else if key != new_key {
            entries.push((entry_name, data));
        }
    }
    if renamed {
        write_img_archive(&img_path, &entries)?;
    }
    Ok(renamed)
}

pub(crate) fn copy_replacement_assets_to_wip(
    app: &AppState,
    wip_root: &Path,
) -> Result<usize, String> {
    let entries = pending_replacement_entries(app)?;
    if entries.is_empty() {
        return Ok(0);
    }
    let img_dir = wip_root.join("imgs");
    fs::create_dir_all(&img_dir).map_err(|err| format!("{}: {err}", img_dir.display()))?;
    write_img_archive(&img_dir.join(REPLACEMENT_IMG), &entries)?;
    Ok(entries.len())
}

pub(crate) fn replacement_archive_entries(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let img_path = root.join("imgs").join(REPLACEMENT_IMG);
    if !img_path.is_file() {
        return Ok(Vec::new());
    }
    let parsed = parse_img(&img_path);
    let mut file =
        fs::File::open(&img_path).map_err(|err| format!("{}: {err}", img_path.display()))?;
    let mut entries = Vec::new();
    for entry in parsed {
        let mut data = read_img_entry_from(&mut file, &entry);
        let len = replacement_entry_len(&entry.name, &data);
        data.truncate(len);
        entries.push((entry.name, data));
    }
    Ok(entries)
}

pub(super) fn pending_replacement_entries_for_root(
    root: &Path,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut by_key = BTreeMap::<String, (String, Vec<u8>)>::new();
    let wip_root = wip_root_path(root);
    for root in [root, wip_root.as_path()] {
        for (name, bytes) in replacement_archive_entries(root)? {
            let normalized = normalize_legacy_light_mapper_asset_name(&name);
            by_key.insert(lower(&normalized), (normalized, bytes));
        }
    }
    Ok(by_key.into_values().collect())
}

pub(crate) fn pending_replacement_entries(
    app: &AppState,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut by_key = pending_replacement_entries_for_root(&app.root)?
        .into_iter()
        .map(|(name, bytes)| (lower(&name), (name, bytes)))
        .collect::<BTreeMap<_, _>>();
    by_key.extend(app.pending_replacement_assets.clone());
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
        by_key.insert(lower(&normalized), (normalized, bytes.clone()));
    }
    Ok(by_key.into_values().collect())
}

pub(super) fn pending_replacement_entries_from_parts(
    root: &Path,
    staged: &BTreeMap<String, (String, Vec<u8>)>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut by_key = pending_replacement_entries_for_root(root)?
        .into_iter()
        .map(|(name, bytes)| (lower(&name), (name, bytes)))
        .collect::<BTreeMap<_, _>>();
    by_key.extend(staged.clone());
    Ok(by_key.into_values().collect())
}

pub(super) fn clear_saved_editing_replacements(app: &mut AppState) {
    app.editing
        .modified_entries
        .retain(|key, _| asset_ext(key).is_none());
    app.editing
        .added_entries
        .retain(|key| asset_ext(key).is_none());
}

pub(crate) fn pending_replacement_asset_count(app: &AppState) -> usize {
    let mut keys = HashSet::new();
    let wip_root = wip_root_path(&app.root);
    for root in [&app.root, &wip_root] {
        let img_path = root.join("imgs").join(REPLACEMENT_IMG);
        for entry in parse_img(&img_path) {
            keys.insert(lower(&normalize_legacy_light_mapper_asset_name(
                &entry.name,
            )));
        }
    }
    keys.extend(
        app.pending_replacement_assets
            .values()
            .map(|(name, _)| lower(&normalize_legacy_light_mapper_asset_name(name))),
    );
    for key in app.editing.modified_entries.keys() {
        if !app.editing.deleted_entries.contains(key) && asset_ext(key).is_some() {
            keys.insert(lower(&normalize_legacy_light_mapper_asset_name(key)));
        }
    }
    keys.len()
}

pub(super) fn project_img_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_img_files_from_dir(&root.join("imgs"), &mut files);
    files.retain(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.eq_ignore_ascii_case(REPLACEMENT_IMG))
    });
    files.sort();
    files
}

pub(super) fn asset_ext(name: &str) -> Option<&'static str> {
    let key = lower(name);
    if key.ends_with(".dff") {
        Some("dff")
    } else if key.ends_with(".col") {
        Some("col")
    } else if key.ends_with(".txd") {
        Some("txd")
    } else {
        None
    }
}

pub(super) fn is_numbered_asset_archive_stem(stem: &str, asset: &str) -> bool {
    let Some(suffix) = stem.strip_prefix(asset) else {
        return false;
    };
    if suffix.is_empty() {
        return true;
    }
    let digits = suffix.strip_prefix('_').unwrap_or(suffix);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) struct ReplacementDestinationIndex {
    pub(super) loose_by_name: HashMap<String, PathBuf>,
    pub(super) archive_by_name: HashMap<String, PathBuf>,
    pub(super) hinted_archive_by_ext: HashMap<&'static str, PathBuf>,
    pub(super) populated_archive_by_ext: HashMap<&'static str, PathBuf>,
    pub(super) img_dir: PathBuf,
}

impl ReplacementDestinationIndex {
    pub(super) fn build(root: &Path) -> Self {
        let mut loose_by_name = HashMap::new();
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
            for entry in WalkDir::new(path).into_iter().filter_map(Result::ok) {
                if !entry.file_type().is_file() {
                    continue;
                }
                let Some(name) = entry.path().file_name().and_then(|value| value.to_str()) else {
                    continue;
                };
                if name.eq_ignore_ascii_case(REPLACEMENT_IMG) {
                    continue;
                }
                loose_by_name
                    .entry(lower(name))
                    .or_insert_with(|| entry.path().to_path_buf());
            }
        }

        let mut archive_by_name = HashMap::new();
        let mut hinted_archive_by_ext = HashMap::new();
        let mut populated_archive_by_ext = HashMap::new();
        for path in project_img_files(root) {
            let stem = path
                .file_stem()
                .and_then(|value| value.to_str())
                .map(lower)
                .unwrap_or_default();
            for ext in ["dff", "col", "txd"] {
                let hinted = if ext == "dff" || ext == "txd" {
                    // Level resources commonly split models across dff.img,
                    // dff1.img, dff_1.img (and the equivalent TXD names).
                    // Do not route imports into unrelated archives merely
                    // because their longer name happens to contain the type.
                    is_numbered_asset_archive_stem(&stem, ext)
                } else {
                    stem.contains(ext)
                };
                if hinted {
                    hinted_archive_by_ext
                        .entry(ext)
                        .or_insert_with(|| path.clone());
                }
            }
            for entry in parse_img(&path) {
                archive_by_name
                    .entry(lower(&entry.name))
                    .or_insert_with(|| path.clone());
                if let Some(ext) = asset_ext(&entry.name) {
                    populated_archive_by_ext
                        .entry(ext)
                        .or_insert_with(|| path.clone());
                }
            }
        }

        Self {
            loose_by_name,
            archive_by_name,
            hinted_archive_by_ext,
            populated_archive_by_ext,
            img_dir: root.join("imgs"),
        }
    }

    pub(super) fn loose_path(&self, asset_name: &str) -> Option<&Path> {
        self.loose_by_name
            .get(&lower(asset_name))
            .map(PathBuf::as_path)
    }

    pub(super) fn archive_path(&self, asset_name: &str) -> Result<PathBuf, String> {
        let Some(ext) = asset_ext(asset_name) else {
            return Err(format!(
                "{asset_name}: unsupported replacement asset extension"
            ));
        };
        if let Some(path) = self.archive_by_name.get(&lower(asset_name)) {
            return Ok(path.clone());
        }
        if let Some(path) = self.hinted_archive_by_ext.get(ext) {
            return Ok(path.clone());
        }
        if let Some(path) = self.populated_archive_by_ext.get(ext) {
            return Ok(path.clone());
        }
        Ok(self.img_dir.join(format!("{ext}.img")))
    }
}

pub(super) fn upsert_img_archive_entries_owned(
    archive_path: &Path,
    replacements: Vec<(String, Vec<u8>)>,
    repair_dff_bounds: bool,
) -> Result<usize, String> {
    let mut entries = Vec::<(String, Vec<u8>)>::new();
    let replacement_keys = replacements
        .iter()
        .map(|(name, _)| lower(name))
        .collect::<HashSet<_>>();
    let replacement_count = replacement_keys.len();
    let mut remaining: BTreeMap<String, (String, Vec<u8>)> = replacements
        .into_iter()
        .map(|(name, bytes)| (lower(&name), (name, bytes)))
        .collect();

    if archive_path.is_file() {
        let parsed = parse_img(archive_path);
        let mut source_file = fs::File::open(archive_path)
            .map_err(|err| format!("{}: {err}", archive_path.display()))?;
        for entry in parsed {
            let key = lower(&entry.name);
            if let Some((name, bytes)) = remaining.remove(&key) {
                entries.push((name, bytes));
            } else {
                let mut data = read_img_entry_from(&mut source_file, &entry);
                let len = replacement_entry_len(&entry.name, &data);
                data.truncate(len);
                entries.push((entry.name, data));
            }
        }
    }

    entries.extend(remaining.into_values());
    if repair_dff_bounds {
        for (name, bytes) in &mut entries {
            if asset_ext(name).is_some_and(|ext| ext.eq_ignore_ascii_case("dff")) {
                repair_dff_bounds_spheres(bytes);
            }
        }
    }
    if let Some(parent) = archive_path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    write_img_archive(archive_path, &entries)?;
    let mut written_by_key = HashMap::new();
    for entry in parse_img(archive_path) {
        written_by_key.entry(lower(&entry.name)).or_insert(entry);
    }
    let mut expected_by_key = HashMap::new();
    for (name, bytes) in &entries {
        let key = lower(name);
        if replacement_keys.contains(&key) {
            expected_by_key.entry(key).or_insert((name, bytes));
        }
    }
    let mut verification = Vec::with_capacity(expected_by_key.len());
    for (key, (name, expected)) in expected_by_key {
        let Some(entry) = written_by_key.get(&key) else {
            return Err(format!(
                "{}: replacement {name} was not written to IMG",
                archive_path.display()
            ));
        };
        verification.push((entry, name, expected));
    }
    verification.sort_by_key(|(entry, _, _)| entry.offset);
    let mut written_file =
        fs::File::open(archive_path).map_err(|err| format!("{}: {err}", archive_path.display()))?;
    for (entry, name, expected) in verification {
        let expected_len = replacement_entry_len(name, expected);
        let expected = &expected[..expected_len.min(expected.len())];
        let mut actual = read_img_entry_from(&mut written_file, entry);
        let actual_len = replacement_entry_len(&entry.name, &actual);
        actual.truncate(actual_len.min(actual.len()));
        if actual != expected {
            return Err(format!(
                "{}: replacement {name} did not verify after IMG write (expected {} bytes, found {} bytes)",
                archive_path.display(),
                expected.len(),
                actual.len()
            ));
        }
    }
    Ok(replacement_count)
}

/// Writes newly imported assets straight into the level's dedicated IMG
/// archives. Unlike the light-mapper replacement pipeline, imports are already
/// resource assets and must survive independently of WIP snapshots.
pub(crate) fn upsert_imported_resource_assets(
    root: &Path,
    replacements: &[(String, Vec<u8>)],
) -> Result<usize, String> {
    let destinations = ReplacementDestinationIndex::build(root);
    let mut written = 0usize;
    let mut archive_groups = BTreeMap::<PathBuf, Vec<(String, Vec<u8>)>>::new();
    for (name, bytes) in replacements {
        if let Some(path) = destinations.loose_path(name) {
            write_file_atomic(path, bytes).map_err(|err| format!("{}: {err}", path.display()))?;
            written += 1;
        } else {
            archive_groups
                .entry(destinations.archive_path(name)?)
                .or_default()
                .push((name.clone(), bytes.clone()));
        }
    }
    for (archive, entries) in archive_groups {
        // Preserve imported DFF bytes exactly; normalization belongs to an
        // explicit repair/optimization action, not asset import.
        written += upsert_img_archive_entries_owned(&archive, entries, false)?;
    }
    Ok(written)
}

/// Resolve the loose file or IMG archive that owns an imported resource asset.
/// Call this after `upsert_imported_resource_assets` so a newly-created archive
/// member is included in the destination index.
pub(crate) fn imported_resource_asset_path(
    root: &Path,
    asset_name: &str,
) -> Result<PathBuf, String> {
    let destinations = ReplacementDestinationIndex::build(root);
    destinations
        .loose_path(asset_name)
        .map(Path::to_path_buf)
        .map(Ok)
        .unwrap_or_else(|| destinations.archive_path(asset_name))
}

pub(crate) fn merge_replacement_entries_into_root(
    source_root: &Path,
    target_root: &Path,
    replacements: Vec<(String, Vec<u8>)>,
) -> Result<usize, String> {
    let mut merged = 0usize;
    let mut archive_groups = BTreeMap::<PathBuf, Vec<(String, Vec<u8>)>>::new();
    let destinations = ReplacementDestinationIndex::build(target_root);
    for (name, bytes) in replacements {
        if let Some(path) = destinations.loose_path(&name) {
            fs::write(&path, &bytes).map_err(|err| format!("{}: {err}", path.display()))?;
            merged += 1;
            continue;
        }
        let archive = destinations.archive_path(&name)?;
        archive_groups
            .entry(archive)
            .or_default()
            .push((name, bytes));
    }

    for (archive, entries) in archive_groups {
        merged += upsert_img_archive_entries_owned(&archive, entries, true)?;
    }

    let source_wip_root = wip_root_path(source_root);
    let target_wip_root = wip_root_path(target_root);
    for root in [
        source_root,
        source_wip_root.as_path(),
        target_root,
        target_wip_root.as_path(),
    ] {
        let path = root.join("imgs").join(REPLACEMENT_IMG);
        if path.is_file() {
            fs::remove_file(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        }
    }
    Ok(merged)
}

pub(crate) fn promote_wip_replacement_assets(app: &AppState) -> Result<usize, String> {
    promote_wip_replacement_assets_to_root(app, &app.root)
}

pub(super) fn promote_wip_replacement_assets_to_root(
    app: &AppState,
    target_root: &Path,
) -> Result<usize, String> {
    let replacements = pending_replacement_entries_for_root(&app.root)?;
    merge_replacement_entries_into_root(&app.root, target_root, replacements)
}

pub(crate) fn apply_pending_asset_deletes(app: &AppState, root: &Path) -> Result<usize, String> {
    let mut removed = 0usize;
    for key in &app.pending_asset_deletes {
        if remove_loose_asset_file(root, key) {
            removed += 1;
        }
    }
    removed += remove_packed_img_entries(root, &app.pending_asset_deletes)?;
    Ok(removed)
}

/// Rewrites every packed IMG archive under `<root>/imgs` to drop any entry whose
/// lowercased file name is staged for deletion. Loose files are handled separately
/// by `remove_loose_asset_file`; without this pass, "Purge Unused" never actually
/// removed assets that live inside dff.img / col.img / txd.img.
pub(crate) fn remove_packed_img_entries(
    root: &Path,
    keys: &HashSet<String>,
) -> Result<usize, String> {
    if keys.is_empty() {
        return Ok(0);
    }
    let mut img_paths = Vec::new();
    collect_img_files_from_dir(&root.join("imgs"), &mut img_paths);
    let mut removed = 0usize;
    for img_path in img_paths {
        let parsed = parse_img(&img_path);
        if parsed.is_empty() {
            continue;
        }
        let mut entries = Vec::<(String, Vec<u8>)>::new();
        let mut changed = false;
        for entry in parsed {
            if keys.contains(&lower(&entry.name)) {
                removed += 1;
                changed = true;
            } else {
                let mut data = read_img_entry(&entry);
                let len = replacement_entry_len(&entry.name, &data);
                data.truncate(len);
                entries.push((entry.name, data));
            }
        }
        if changed {
            write_img_archive(&img_path, &entries)?;
        }
    }
    Ok(removed)
}

pub(crate) fn find_dff_entry(root: &Path, dff_name: &str) -> Option<ImgEntry> {
    let target = lower(with_ext(dff_name, ".dff"));
    // An imported/replaced DFF remains staged in replacements.img until the
    // resource is saved. Export must use that exact payload rather than falling
    // back to the source IMG, whose data may no longer match the live asset.
    if let Some(entry) = find_staged_replacement_entry(root, &target) {
        return Some(entry);
    }
    let mut img_files = collect_resource_img_files(root);
    img_files.extend(gta_sa_img_files(&load_gta_sa_dir_preference()));
    for path in img_files {
        for img_entry in parse_img(&path) {
            if lower(&img_entry.name) == target {
                return Some(img_entry);
            }
        }
    }
    None
}

pub(crate) fn find_col_entry(root: &Path, col_name: &str) -> Option<ImgEntry> {
    let target = lower(with_ext(col_name, ".col"));
    if let Some(entry) = find_staged_replacement_entry(root, &target) {
        return Some(entry);
    }
    let mut img_files = collect_resource_img_files(root);
    img_files.extend(gta_sa_img_files(&load_gta_sa_dir_preference()));
    for path in img_files {
        for img_entry in parse_img(&path) {
            if lower(&img_entry.name) == target {
                return Some(img_entry);
            }
        }
    }
    None
}

pub(super) fn find_staged_replacement_entry(root: &Path, target: &str) -> Option<ImgEntry> {
    for replacement_root in [wip_root_path(root), root.to_path_buf()] {
        let img_path = replacement_root.join("imgs").join(REPLACEMENT_IMG);
        for entry in parse_img(&img_path) {
            if lower(&entry.name) == target {
                return Some(entry);
            }
        }
    }
    None
}

pub(crate) fn img_safe_replacement_name(
    app: &AppState,
    selected_idx: usize,
    make_unique: bool,
    ext: &str,
) -> String {
    let id = app
        .placements
        .get(selected_idx)
        .map(|placement| placement.id.as_str())
        .unwrap_or("replacement");
    let mut base: String = id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if base.is_empty() {
        base = "replacement".to_string();
    }
    let suffix = if make_unique { "_unique" } else { "" };
    let max_base_len = IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES.saturating_sub(suffix.len() + ext.len());
    base.truncate(max_base_len);
    format!("{base}{suffix}{ext}")
}

pub(crate) fn img_safe_col_name(app: &AppState, selected_idx: usize, make_unique: bool) -> String {
    img_safe_replacement_name(app, selected_idx, make_unique, ".col")
}

pub(crate) fn upsert_replacement_asset(
    root: &Path,
    asset_name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    upsert_replacement_assets(root, &[(asset_name.to_string(), bytes.to_vec())])
}

/// Updates a replacement archive in one pass. Vertex-light saves can touch
/// hundreds of DFFs; reading and rewriting the complete archive for every DFF
/// made the operation quadratic and kept the UI thread blocked for minutes.
pub(crate) fn upsert_replacement_assets(
    root: &Path,
    replacements: &[(String, Vec<u8>)],
) -> Result<(), String> {
    if replacements.is_empty() {
        return Ok(());
    }
    let replacements = replacements
        .iter()
        .map(|(name, bytes)| {
            let name = normalize_legacy_light_mapper_asset_name(name);
            (lower(&name), name, bytes)
        })
        .collect::<Vec<_>>();
    let replacement_keys = replacements
        .iter()
        .map(|(key, _, _)| key.as_str())
        .collect::<HashSet<_>>();
    let img_dir = root.join("imgs");
    fs::create_dir_all(&img_dir).map_err(|err| format!("Could not create imgs folder: {err}"))?;
    let img_path = img_dir.join(REPLACEMENT_IMG);
    let mut entries = Vec::<(String, Vec<u8>)>::new();
    if img_path.is_file() {
        for entry in parse_img(&img_path) {
            let mut data = read_img_entry(&entry);
            let len = replacement_entry_len(&entry.name, &data);
            data.truncate(len);
            let entry_name = normalize_legacy_light_mapper_asset_name(&entry.name);
            if !replacement_keys.contains(lower(&entry_name).as_str()) {
                entries.push((entry_name, data));
            }
        }
    }
    entries.extend(
        replacements
            .into_iter()
            .map(|(_, name, bytes)| (name, bytes.clone())),
    );
    atomic_write_replacement_archive(&img_path, &entries)
}

pub(super) fn atomic_write_replacement_archive(
    path: &Path,
    entries: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(REPLACEMENT_IMG);
    let temp_path = parent.join(format!(".{file_name}.tmp-{stamp}"));
    write_img_archive(&temp_path, entries)?;
    if parse_img(&temp_path).len() != entries.len() {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "Validation failed while writing temporary replacement IMG {}",
            temp_path.display()
        ));
    }
    if let Err(err) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "Could not atomically replace {}: {err}",
            path.display()
        ));
    }
    Ok(())
}

pub(crate) fn upsert_replacement_dff(
    root: &Path,
    dff_name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    upsert_replacement_asset(root, dff_name, bytes)
}

pub(crate) fn upsert_replacement_txd(
    root: &Path,
    txd_name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    upsert_replacement_asset(root, txd_name, bytes)
}

pub(crate) fn write_img_archive(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    let dir_len = 8usize.saturating_add(entries.len().saturating_mul(32));
    let mut offset_sector = dir_len.div_ceil(2048).max(1) as u32;
    let mut header = Vec::with_capacity(offset_sector as usize * 2048);
    header.extend_from_slice(b"VER2");
    header.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (name, bytes) in entries {
        let sectors = bytes.len().div_ceil(2048).max(1);
        // A VER2 directory stores the streaming size in 16 bits. Casting an
        // oversized entry would wrap the count and hand back a silently
        // truncated asset on the next read, so refuse the write instead.
        if sectors > u16::MAX as usize {
            return Err(format!(
                "{name} is {:.1} MB, above the {:.0} MB limit for a single IMG entry",
                bytes.len() as f64 / (1024.0 * 1024.0),
                u16::MAX as f64 * 2048.0 / (1024.0 * 1024.0)
            ));
        }
        header.extend_from_slice(&offset_sector.to_le_bytes());
        header.extend_from_slice(&(sectors as u16).to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        let mut raw_name = [0u8; 24];
        let name_bytes = name.as_bytes();
        let count = name_bytes.len().min(raw_name.len());
        raw_name[..count].copy_from_slice(&name_bytes[..count]);
        header.extend_from_slice(&raw_name);
        offset_sector = offset_sector.saturating_add(sectors as u32);
    }
    header.resize((dir_len.div_ceil(2048).max(1)) * 2048, 0);
    let file =
        fs::File::create(path).map_err(|err| format!("Could not write replacement IMG: {err}"))?;
    let mut writer = std::io::BufWriter::new(file);
    writer
        .write_all(&header)
        .map_err(|err| format!("Could not write replacement IMG: {err}"))?;
    let padding = [0u8; 2048];
    for (_, bytes) in entries {
        let sectors = bytes.len().div_ceil(2048).max(1);
        let expected_len = sectors * 2048;
        if bytes.len() > expected_len {
            return Err("IMG entry size overflow".to_string());
        }
        writer
            .write_all(bytes)
            .map_err(|err| format!("Could not write replacement IMG: {err}"))?;
        writer
            .write_all(&padding[..expected_len - bytes.len()])
            .map_err(|err| format!("Could not write replacement IMG: {err}"))?;
    }
    writer
        .flush()
        .map_err(|err| format!("Could not write replacement IMG: {err}"))
}

pub(crate) fn safe_write_img_archive(
    path: &Path,
    entries: &[(String, Vec<u8>)],
) -> Result<PathBuf, String> {
    if entries.is_empty() {
        return Err("Refusing to save an empty IMG archive".to_string());
    }
    let mut seen = HashSet::new();
    for (name, bytes) in entries {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("IMG entry names cannot be empty".to_string());
        }
        if trimmed.as_bytes().len() > IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES {
            return Err(format!(
                "{trimmed}: IMG entry names must leave room for a terminator in the 24-byte RenderWare directory field"
            ));
        }
        if !seen.insert(lower(trimmed)) {
            return Err(format!("{trimmed}: duplicate IMG entry name"));
        }
        let sectors = bytes.len().div_ceil(2048).max(1);
        if sectors > u16::MAX as usize {
            return Err(format!(
                "{trimmed}: entry is too large for a VER2 IMG directory"
            ));
        }
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    let stem = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("archive.img");
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let tmp_path = parent.join(format!("{stem}.eagle_tmp_{stamp}"));
    let backup_path = parent.join(format!("{stem}.eagle_backup_{stamp}"));
    if tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_img_archive(&tmp_path, entries)?;
    let parsed = parse_img(&tmp_path);
    if parsed.len() != entries.len() {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Validation failed after temp write: expected {} entries, parsed {}",
            entries.len(),
            parsed.len()
        ));
    }
    for ((expected_name, expected_bytes), parsed_entry) in entries.iter().zip(parsed.iter()) {
        if !parsed_entry.name.eq_ignore_ascii_case(expected_name) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Validation failed after temp write: expected {expected_name}, parsed {}",
                parsed_entry.name
            ));
        }
        let actual = read_img_entry(parsed_entry);
        let expected_len = replacement_entry_len(expected_name, expected_bytes);
        let actual_len = replacement_entry_len(expected_name, &actual);
        if actual_len != expected_len
            || actual.get(..actual_len) != expected_bytes.get(..expected_len)
        {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Validation failed after temp write: {expected_name} bytes differ"
            ));
        }
    }
    if path.exists() {
        fs::copy(path, &backup_path).map_err(|err| {
            format!(
                "Could not create IMG backup {}: {err}",
                backup_path.display()
            )
        })?;
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        if backup_path.exists() {
            let _ = fs::copy(&backup_path, path);
        }
        return Err(format!("Could not replace {}: {err}", path.display()));
    }
    let reparsed = parse_img(path);
    if reparsed.len() != entries.len() {
        if backup_path.exists() {
            let _ = fs::copy(&backup_path, path);
        }
        return Err(
            "Validation failed after archive replacement; backup restored if possible".to_string(),
        );
    }
    Ok(backup_path)
}
