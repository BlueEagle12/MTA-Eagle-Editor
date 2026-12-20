#![cfg_attr(windows, allow(unreachable_code))]

use super::*;

pub(crate) fn run_folder_picker_command(mut command: Command) -> Result<Option<PathBuf>, String> {
    let output = command
        .output()
        .map_err(|err| format!("Could not open folder picker: {err}"))?;
    if output.status.success() {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            Ok(None)
        } else {
            Ok(Some(PathBuf::from(path)))
        }
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Ok(None)
        } else {
            Err(stderr)
        }
    }
}

#[cfg(windows)]
pub(crate) fn windows_pick_folder(title: &str, start: &Path) -> Result<Option<PathBuf>, String> {
    Ok(rfd::FileDialog::new()
        .set_title(title)
        .set_directory(start)
        .pick_folder())
}

#[cfg(windows)]
pub(super) fn windows_pick_file(
    title: &str,
    start: &Path,
    filter_name: &str,
    extensions: &[&str],
) -> Result<Option<PathBuf>, String> {
    let directory = if start.is_dir() {
        start
    } else {
        start.parent().unwrap_or_else(|| Path::new("."))
    };
    Ok(rfd::FileDialog::new()
        .set_title(title)
        .set_directory(directory)
        .add_filter(filter_name, extensions)
        .pick_file())
}

#[cfg(windows)]
pub(super) fn windows_save_file(
    title: &str,
    default_path: &Path,
    filter_name: &str,
    extensions: &[&str],
) -> Result<Option<PathBuf>, String> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter_name, extensions);
    if let Some(parent) = default_path.parent() {
        dialog = dialog.set_directory(parent);
    }
    if let Some(name) = default_path.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    Ok(dialog.save_file())
}

pub(crate) fn choose_resource_folder() -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_folder("Load Eagle Resource", Path::new(BROWSE_ROOT));

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Load Eagle Resource")
        .arg("--getexistingdirectory")
        .arg(BROWSE_ROOT);
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--directory")
                .arg("--title=Load Eagle Resource")
                .arg(format!("--filename={BROWSE_ROOT}/"));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_txd_source_folder(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_folder("Generate TXD from Folder", &start_dir);

    let start = if start_dir.is_dir() {
        start_dir.to_string_lossy().to_string()
    } else {
        BROWSE_ROOT.to_string()
    };
    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Generate TXD from Folder")
        .arg("--getexistingdirectory")
        .arg(&start);
    match run_folder_picker_command(kdialog) {
        Ok(result) => Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--directory")
                .arg("--title=Generate TXD from Folder")
                .arg(format!("--filename={start}/"));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn open_generate_txd_folder_picker(app: &mut AppState) {
    drain_text_input();
    if app.options.launch_mode != LaunchMode::Project {
        app.status_message = "Generate TXD from folder requires an open project".to_string();
        return;
    }
    if app.dff_picker_rx.is_some() {
        app.status_message = "An asset file browser is already open".to_string();
        return;
    }
    let txd_build = app.root.join("txd_build");
    let start_dir = if txd_build.is_dir() {
        txd_build
    } else if app.root.is_dir() {
        app.root.clone()
    } else {
        PathBuf::from(BROWSE_ROOT)
    };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = "Choose a folder of PNG textures...".to_string();
    thread::spawn(move || {
        let result = choose_txd_source_folder(start_dir);
        let _ = tx.send((DffPickerKind::GenerateTxdFolder, result));
    });
}

pub(super) fn project_txd_img_path(root: &Path) -> Option<PathBuf> {
    let mut img_files = Vec::new();
    collect_img_files_from_dir(&root.join("imgs"), &mut img_files);
    img_files.into_iter().find(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("txd.img"))
    })
}

pub(super) fn source_folder_has_direct_png(source_dir: &Path) -> bool {
    fs::read_dir(source_dir).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
    })
}

pub(super) fn source_folder_has_png(source_dir: &Path) -> bool {
    WalkDir::new(source_dir)
        .into_iter()
        .filter_map(Result::ok)
        .any(|entry| {
            entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
}

/// A folder with PNGs directly in it is one TXD source. A container such as
/// `txd_build/`, with no direct PNGs, produces one TXD for each child folder.
pub(super) fn txd_source_folders(source_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !source_dir.is_dir() {
        return Err(format!("{} is not a readable folder", source_dir.display()));
    }
    if source_folder_has_direct_png(source_dir) {
        return Ok(vec![source_dir.to_path_buf()]);
    }
    let mut folders = fs::read_dir(source_dir)
        .map_err(|err| format!("Could not read {}: {err}", source_dir.display()))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            entry
                .file_type()
                .ok()
                .filter(|kind| kind.is_dir())
                .map(|_| entry.path())
        })
        .filter(|path| source_folder_has_png(path))
        .collect::<Vec<_>>();
    folders.sort();
    if folders.is_empty() {
        return Err(format!(
            "{} does not contain any PNG textures",
            source_dir.display()
        ));
    }
    let mut names = HashSet::new();
    for folder in &folders {
        let name = txd_name_from_folder(folder)?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!(
                "Multiple source folders produce the TXD name '{name}'; rename one and try again"
            ));
        }
    }
    Ok(folders)
}

pub(super) fn generate_txds_into_project_img(
    project_root: &Path,
    staging_root: &Path,
    source_dirs: &[PathBuf],
) -> Result<PathBuf, String> {
    let mut generated = Vec::with_capacity(source_dirs.len());
    for source_dir in source_dirs {
        let (txd_name, txd_bytes) = build_txd_from_folder(source_dir)?;
        if txd_name.as_bytes().len() > IMG_RUNTIME_SAFE_ENTRY_NAME_BYTES {
            return Err(format!(
                "{txd_name}: TXD names must leave room for a terminator in the 24-byte IMG directory field"
            ));
        }
        generated.push((txd_name, txd_bytes));
    }
    let img_path = project_txd_img_path(project_root)
        .unwrap_or_else(|| project_root.join("imgs").join("txd.img"));
    if img_path.is_file() {
        let header = fs::read(&img_path)
            .map_err(|err| format!("Could not read {}: {err}", img_path.display()))?;
        if header.len() < 8 || &header[..4] != b"VER2" {
            return Err(format!(
                "{} is not a supported VER2 IMG archive",
                img_path.display()
            ));
        }
    }
    upsert_replacement_assets(staging_root, &generated)?;
    Ok(img_path)
}

pub(super) fn generate_txds_into_textures(
    project_root: &Path,
    source_dirs: &[PathBuf],
) -> Result<PathBuf, String> {
    if let [source_dir] = source_dirs {
        return generate_txd_from_folder(project_root, source_dir).map(|output| {
            output
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| project_root.join("textures"))
        });
    }
    let generated = source_dirs
        .iter()
        .map(|source_dir| build_txd_from_folder(source_dir))
        .collect::<Result<Vec<_>, _>>()?;
    let texture_dir = project_root.join("textures");
    fs::create_dir_all(&texture_dir)
        .map_err(|err| format!("Could not create {}: {err}", texture_dir.display()))?;
    for (txd_name, txd_bytes) in generated {
        let output = texture_dir.join(&txd_name);
        let temporary = texture_dir.join(format!(".{txd_name}.{}.tmp", std::process::id()));
        fs::write(&temporary, txd_bytes)
            .map_err(|err| format!("Could not write {}: {err}", temporary.display()))?;
        if let Err(err) = fs::rename(&temporary, &output) {
            let _ = fs::remove_file(&temporary);
            return Err(format!("Could not write {}: {err}", output.display()));
        }
    }
    Ok(texture_dir)
}

pub(crate) fn start_generate_txd_from_folder(
    app: &mut AppState,
    source_dir: PathBuf,
    destination: TxdGenerationDestination,
) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_repair_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
    {
        app.status_message =
            "TXD generation cannot start while another asset writer is running.".to_string();
        return;
    }
    if app.dff_picker_rx.is_some() {
        app.status_message = "An asset operation is already running".to_string();
        return;
    }
    let project_root = app.root.clone();
    let staging_root = replacement_asset_root(app);
    let destination_label = match destination {
        TxdGenerationDestination::Textures => "textures/",
        TxdGenerationDestination::Img => "TXD.img",
    };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = format!(
        "Scanning {} and generating TXDs for {destination_label}...",
        source_dir.display()
    );
    thread::spawn(move || {
        let result = (|| {
            let source_dirs = txd_source_folders(&source_dir)?;
            let txd_names = source_dirs
                .iter()
                .map(|folder| txd_name_from_folder(folder))
                .collect::<Result<Vec<_>, _>>()?;
            let path = match destination {
                TxdGenerationDestination::Textures => {
                    generate_txds_into_textures(&project_root, &source_dirs)
                }
                TxdGenerationDestination::Img => {
                    generate_txds_into_project_img(&project_root, &staging_root, &source_dirs)
                }
            }?;
            Ok::<_, String>((txd_names, path))
        })();
        let message = match result {
            Ok((txd_names, path)) => (
                DffPickerKind::GenerateTxdBuild {
                    txd_names,
                    destination,
                },
                Ok(Some(path)),
            ),
            Err(err) => (
                DffPickerKind::GenerateTxdBuild {
                    txd_names: Vec::new(),
                    destination,
                },
                Err(err),
            ),
        };
        let _ = tx.send(message);
    });
}

pub(super) fn prompt_txd_generation_destination(app: &mut AppState, source_dir: PathBuf) {
    if project_txd_img_path(&app.root).is_some() {
        start_generate_txd_from_folder(app, source_dir, TxdGenerationDestination::Img);
        return;
    }
    let folder_name = source_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("selected folder");
    app.confirm_dialog = Some(ConfirmDialog {
        action: ConfirmAction::GenerateTxd {
            source_dir: source_dir.clone(),
            destination: TxdGenerationDestination::Img,
        },
        title: "Choose TXD Destination".to_string(),
        body: format!(
            "Where should TXDs generated from '{folder_name}' be stored? Folder discovery and PNG scanning run after confirmation."
        ),
        detail: "Eagle can stage the TXDs for a new imgs/txd.img, or generate loose files in textures/. Save applies staged IMG entries."
            .to_string(),
        primary_label: "Use TXD.img".to_string(),
        secondary_label: Some("Use textures/".to_string()),
        secondary_action: Some(ConfirmAction::GenerateTxd {
            source_dir,
            destination: TxdGenerationDestination::Textures,
        }),
    });
    app.status_message = "Choose TXD.img or textures/".to_string();
}

pub(super) fn ensure_project_meta_file_entry(root: &Path, src: &str) -> Result<(), String> {
    let path = root.join("meta.xml");
    let mut text = fs::read_to_string(&path).unwrap_or_else(|_| "<meta>\n</meta>\n".to_string());
    let marker = format!("src=\"{src}\"");
    if text.contains(&marker) {
        return Ok(());
    }
    let entry = format!("    <file src=\"{src}\" type=\"client\" />\n");
    if let Some(at) = text.rfind("</meta>") {
        text.insert_str(at, &entry);
    } else {
        text.push_str("\n<meta>\n");
        text.push_str(&entry);
        text.push_str("</meta>\n");
    }
    write_file_atomic(&path, text).map_err(|err| format!("{}: {err}", path.display()))
}

pub(super) fn project_meta_has_file_entry(root: &Path, src: &str) -> bool {
    fs::read_to_string(root.join("meta.xml"))
        .is_ok_and(|text| text.contains(&format!("src=\"{src}\"")))
}

pub(super) fn register_generated_txds(
    app: &mut AppState,
    output: PathBuf,
    txd_names: Vec<String>,
    destination: TxdGenerationDestination,
) {
    for txd_name in &txd_names {
        remove_txd_from_texture_index(app, txd_name);
        invalidate_cached_txd_textures(app, txd_name, None);
    }
    match destination {
        TxdGenerationDestination::Textures => {
            for txd_name in &txd_names {
                index_standalone_txd_file(&output.join(txd_name), &mut app.txd_textures);
            }
        }
        TxdGenerationDestination::Img => {
            let staged = replacement_asset_root(app)
                .join("imgs")
                .join(REPLACEMENT_IMG);
            app.txd_textures.retain(|_, entries| {
                entries.retain(|entry| entry.img_path != staged);
                !entries.is_empty()
            });
            index_txd_file(&staged, &mut app.txd_textures);
            app.pending_txd_writes
                .extend(txd_names.iter().map(|txd_name| asset_key(txd_name, ".txd")));
        }
    }
    let recompiled = txd_names
        .iter()
        .map(|txd_name| recompile_definitions_using_txd(app, txd_name))
        .sum::<usize>();
    app.validation_cache = None;
    let meta_result = match destination {
        TxdGenerationDestination::Textures => {
            if project_meta_has_file_entry(&app.root, "textures/*.txd") {
                Ok(())
            } else {
                ensure_project_meta_file_entry(&app.root, "textures/*.txd")
            }
        }
        TxdGenerationDestination::Img => {
            let exact = format!(
                "imgs/{}",
                output
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("txd.img")
            );
            if project_meta_has_file_entry(&app.root, "imgs/*.img")
                || project_meta_has_file_entry(&app.root, &exact)
            {
                Ok(())
            } else {
                ensure_project_meta_file_entry(&app.root, &exact)
            }
        }
    };
    let generated_label = match (destination, txd_names.len()) {
        (TxdGenerationDestination::Textures, 1) => {
            format!("Generated {}", output.join(&txd_names[0]).display())
        }
        (TxdGenerationDestination::Textures, count) => {
            format!("Generated {count} TXDs in {}", output.display())
        }
        (TxdGenerationDestination::Img, count) => {
            format!(
                "Staged {count} TXD(s) for {}; Save to apply",
                output.display()
            )
        }
    };
    app.status_message = match meta_result {
        Ok(()) => format!(
            "{generated_label}{}",
            if recompiled > 0 {
                format!(" and refreshed {recompiled} definition(s)")
            } else {
                String::new()
            }
        ),
        Err(err) => format!(
            "{generated_label}, but meta.xml could not be updated: {}",
            ellipsize(&err, 72)
        ),
    };
    let mut log = vec![app.status_message.clone()];
    log.extend(txd_names.into_iter().map(|name| format!("TXD: {name}")));
    set_save_log(app, "TXD Generation", log, false);
}

pub(crate) fn choose_export_dff_path(default_path: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_save_file("Export DFF", &default_path, "DFF files", &["dff"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Export DFF")
        .arg("--getsavefilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("*.dff|DFF files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg("--title=Export DFF")
                .arg(format!("--filename={}", default_path.to_string_lossy()))
                .arg("--file-filter=DFF files | *.dff");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_create_dff_path(default_path: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_save_file("Create New DFF", &default_path, "DFF files", &["dff"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Create New DFF")
        .arg("--getsavefilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("*.dff|DFF files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg("--title=Create New DFF")
                .arg(format!("--filename={}", default_path.to_string_lossy()))
                .arg("--file-filter=DFF files | *.dff");
            run_folder_picker_command(zenity).map_err(|zenity_err| {
                format!(
                    "Could not open DFF creation dialog (kdialog: {kdialog_err}; zenity: {zenity_err})"
                )
            })
        }
    }
}

pub(crate) fn choose_export_col_path(default_path: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_save_file("Export COL", &default_path, "COL files", &["col"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Export COL")
        .arg("--getsavefilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("*.col|COL files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg("--title=Export COL")
                .arg(format!("--filename={}", default_path.to_string_lossy()))
                .arg("--file-filter=COL files | *.col");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_replace_dff_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Replace DFF", &start_dir, "DFF files", &["dff"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Replace DFF")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.dff|DFF files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Replace DFF")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=DFF files | *.dff");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn open_import_new_asset_picker(app: &mut AppState) {
    if app.dff_picker_rx.is_some() {
        app.status_message = "An asset file browser is already open".to_string();
        return;
    }
    let start = if app.root.is_dir() {
        app.root.clone()
    } else {
        PathBuf::from(BROWSE_ROOT)
    };
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    app.status_message = "Choose the DFF to import...".to_string();
    thread::spawn(move || {
        let result = choose_replace_dff_path(start);
        let _ = tx.send((DffPickerKind::ImportNewAssetDff, result));
    });
}

pub(crate) fn open_import_asset_texture_folder_picker(app: &mut AppState) {
    if app.dff_picker_rx.is_some() {
        return;
    }
    let start = app
        .import_asset_dialog
        .as_ref()
        .map(|dialog| dialog.texture_dir.clone())
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| app.root.clone());
    let (tx, rx) = mpsc::channel();
    app.dff_picker_rx = Some(rx);
    thread::spawn(move || {
        let result = choose_txd_source_folder(start);
        let _ = tx.send((DffPickerKind::ImportNewAssetTextures, result));
    });
}

pub(crate) fn choose_import_prelight_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file(
        "Import Lighting From DFF",
        &start_dir,
        "DFF files and IMG archives",
        &["dff", "img"],
    );

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Import Lighting From DFF")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.dff *.img|DFF files and IMG archives");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Import Lighting From DFF")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=DFF files and IMG archives | *.dff *.img");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_blend_scene_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file(
        "Import Blender Scene",
        &start_dir,
        "Blender scenes",
        &["blend"],
    );

    let start = if start_dir.is_dir() {
        start_dir
    } else {
        start_dir
            .parent()
            .unwrap_or(Path::new(BROWSE_ROOT))
            .to_path_buf()
    };
    let default_path = start.join("scene.blend");
    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Import Blender Scene")
        .arg("--getopenfilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("Blender scenes (*.blend)");
    match run_folder_picker_command(kdialog) {
        Ok(result) => Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--title=Import Blender Scene")
                .arg("--file-filter=Blender scenes | *.blend")
                .arg(format!("--filename={}", default_path.to_string_lossy()));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_replace_col_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Replace COL", &start_dir, "COL files", &["col"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Replace COL")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.col|COL files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Replace COL")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=COL files | *.col");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_export_png_path(default_path: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_save_file("Export Texture", &default_path, "PNG images", &["png"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Export Texture")
        .arg("--getsavefilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("*.png|PNG images");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg("--title=Export Texture")
                .arg(format!("--filename={}", default_path.to_string_lossy()))
                .arg("--file-filter=PNG images | *.png");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

/// Write a decoded RGBA texture out as a PNG (used by the vehicle texture
/// preview's Export button).
pub(crate) fn export_texture_png_to_path(
    app: &mut AppState,
    texture_name: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    mut path: PathBuf,
) {
    if path
        .extension()
        .map(|ext| !ext.eq_ignore_ascii_case("png"))
        .unwrap_or(true)
    {
        path.set_extension("png");
    }
    if let Some(parent) = path.parent() {
        save_last_dff_export_dir(parent);
    }
    let expected = (width as usize) * (height as usize) * 4;
    if width == 0 || height == 0 || rgba.len() < expected {
        app.status_message = format!("Texture {texture_name} could not be exported (bad data)");
        return;
    }
    match image::save_buffer(
        &path,
        &rgba[..expected],
        width,
        height,
        image::ColorType::Rgba8,
    ) {
        Ok(()) => app.status_message = format!("Exported {texture_name} to {}", path.display()),
        Err(err) => app.status_message = format!("Texture export failed: {err}"),
    }
}

pub(crate) fn export_texture_pngs_to_dir(
    app: &mut AppState,
    textures: Vec<(String, u32, u32, Vec<u8>)>,
    dir: PathBuf,
) {
    if let Err(err) = fs::create_dir_all(&dir) {
        app.status_message = format!("Could not create {}: {err}", dir.display());
        return;
    }
    save_last_dff_export_dir(&dir);
    let mut exported = 0usize;
    let mut failed = 0usize;
    let mut used_names = HashSet::new();
    for (texture_name, width, height, rgba) in textures {
        let expected = (width as usize) * (height as usize) * 4;
        if width == 0 || height == 0 || rgba.len() < expected {
            failed += 1;
            continue;
        }
        let path = unique_export_texture_path(&dir, &texture_name, &mut used_names);
        match image::save_buffer(
            path,
            &rgba[..expected],
            width,
            height,
            image::ColorType::Rgba8,
        ) {
            Ok(()) => exported += 1,
            Err(_) => failed += 1,
        }
    }
    app.status_message = if failed == 0 {
        format!("Exported {exported} texture(s) to {}", dir.display())
    } else {
        format!(
            "Exported {exported} texture(s) to {}; {failed} failed",
            dir.display()
        )
    };
}

pub(crate) fn choose_texture_image_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Choose Texture", &start_dir, "PNG images", &["png"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Choose Texture")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.png|PNG images");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Choose Texture")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=PNG images | *.png");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_texture_image_paths(
    start_dir: PathBuf,
) -> Result<Option<Vec<PathBuf>>, String> {
    #[cfg(windows)]
    return Ok(rfd::FileDialog::new()
        .set_title("Add Textures")
        .set_directory(&start_dir)
        .add_filter("PNG images", &["png"])
        .pick_files());

    #[cfg(not(windows))]
    {
        fn paths_from_command(mut command: Command) -> Result<Option<Vec<PathBuf>>, String> {
            let output = command
                .output()
                .map_err(|err| format!("Could not open texture picker: {err}"))?;
            if output.status.success() {
                let paths = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(PathBuf::from)
                    .collect::<Vec<_>>();
                Ok((!paths.is_empty()).then_some(paths))
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if stderr.is_empty() {
                    Ok(None)
                } else {
                    Err(stderr)
                }
            }
        }

        let mut kdialog = Command::new("kdialog");
        kdialog
            .arg("--title")
            .arg("Add Textures")
            .arg("--getopenfilename")
            .arg(start_dir.to_string_lossy().to_string())
            .arg("*.png|PNG images")
            .arg("--multiple")
            .arg("--separate-output");
        match paths_from_command(kdialog) {
            Ok(result) => Ok(result),
            Err(kdialog_err) => {
                let filename = if start_dir.is_dir() {
                    format!("{}/", start_dir.to_string_lossy())
                } else {
                    start_dir.to_string_lossy().to_string()
                };
                let mut zenity = Command::new("zenity");
                zenity
                    .arg("--file-selection")
                    .arg("--multiple")
                    .arg("--separator=\n")
                    .arg("--title=Add Textures")
                    .arg(format!("--filename={filename}"))
                    .arg("--file-filter=PNG images | *.png");
                paths_from_command(zenity)
                    .map_err(|zenity_err| format!("{kdialog_err}; {zenity_err}"))
            }
        }
    }
}

pub(crate) fn choose_editing_texture_folder(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_folder("Import Texture Folder", &start_dir);

    #[cfg(not(windows))]
    {
        let start = if start_dir.is_dir() {
            start_dir.to_string_lossy().to_string()
        } else {
            BROWSE_ROOT.to_string()
        };
        let mut kdialog = Command::new("kdialog");
        kdialog
            .arg("--title")
            .arg("Import Texture Folder")
            .arg("--getexistingdirectory")
            .arg(&start);
        match run_folder_picker_command(kdialog) {
            Ok(result) => Ok(result),
            Err(kdialog_err) => {
                let mut zenity = Command::new("zenity");
                zenity
                    .arg("--file-selection")
                    .arg("--directory")
                    .arg("--title=Import Texture Folder")
                    .arg(format!("--filename={start}/"));
                run_folder_picker_command(zenity)
                    .map_err(|zenity_err| format!("{kdialog_err}; {zenity_err}"))
            }
        }
    }
}

pub(crate) fn choose_gif_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Choose GIF", &start_dir, "GIF animations", &["gif"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Choose GIF")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.gif|GIF animations");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Choose GIF")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=GIF animations | *.gif");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_open_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file(
        "Open RenderWare Asset",
        &start_dir,
        "RenderWare assets",
        &["txd", "dff", "col"],
    );

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Open RenderWare Asset")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.txd *.dff *.col|RenderWare assets");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Open RenderWare Asset")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=RenderWare assets | *.txd *.dff *.col");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_img_open_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Open IMG Archive", &start_dir, "IMG archives", &["img"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Open IMG Archive")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.img|IMG archives");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Open IMG Archive")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=IMG archives | *.img");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_merge_img_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file("Import IMG to Merge", &start_dir, "IMG archives", &["img"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Import IMG to Merge")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.img|IMG archives");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Import IMG to Merge")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=IMG archives | *.img");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_asset_path(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_file(
        "Choose IMG Entry File",
        &start_dir,
        "RenderWare assets",
        &["dff", "txd", "col"],
    );

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Choose IMG Entry File")
        .arg("--getopenfilename")
        .arg(start_dir.to_string_lossy().to_string())
        .arg("*.dff *.txd *.col *|RenderWare assets");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--title=Choose IMG Entry File")
                .arg(format!("--filename={filename}"))
                .arg("--file-filter=RenderWare assets | *.dff *.txd *.col *");
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_export_textures_dir(
    start_dir: PathBuf,
) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_folder("Export TXD Textures", &start_dir);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Export TXD Textures")
        .arg("--getexistingdirectory")
        .arg(start_dir.to_string_lossy().to_string());
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            let filename = if start_dir.is_dir() {
                format!("{}/", start_dir.to_string_lossy())
            } else {
                start_dir.to_string_lossy().to_string()
            };
            zenity
                .arg("--file-selection")
                .arg("--directory")
                .arg("--title=Export TXD Textures")
                .arg(format!("--filename={filename}"));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn choose_editing_extract_path(
    default_path: PathBuf,
) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_save_file("Extract IMG Entry", &default_path, "All files", &["*"]);

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Extract IMG Entry")
        .arg("--getsavefilename")
        .arg(default_path.to_string_lossy().to_string())
        .arg("*|All files");
    match run_folder_picker_command(kdialog) {
        Ok(result) => return Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--save")
                .arg("--confirm-overwrite")
                .arg("--title=Extract IMG Entry")
                .arg(format!("--filename={}", default_path.to_string_lossy()));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn open_load_picker(app: &mut AppState) {
    drain_text_input();
    if app.load_picker_rx.is_some() {
        app.status_message = "Folder browser is already open".to_string();
        return;
    }
    let (tx, rx) = mpsc::channel();
    app.load_picker_rx = Some(rx);
    app.status_message = "Opening folder browser...".to_string();
    thread::spawn(move || {
        let _ = tx.send(choose_resource_folder());
    });
}

pub(crate) fn poll_load_picker(app: &mut AppState) {
    let Some(rx) = app.load_picker_rx.as_ref() else {
        return;
    };
    let result = match rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.load_picker_rx = None;
            app.status_message = "Folder browser closed unexpectedly".to_string();
            return;
        }
    };
    app.load_picker_rx = None;
    match result {
        Ok(Some(path)) => start_load_resource(app, path),
        Ok(None) => app.status_message = "Load cancelled".to_string(),
        Err(err) => {
            app.status_message = format!("Folder browser failed: {}", ellipsize(&err, 72));
            open_load_dialog(app);
        }
    }
}

pub(crate) fn choose_vehicle_folder(start_dir: PathBuf) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    return windows_pick_folder("Add Custom Vehicle Dictionary", &start_dir);

    let start = if start_dir.is_dir() {
        start_dir.to_string_lossy().to_string()
    } else {
        BROWSE_ROOT.to_string()
    };
    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--title")
        .arg("Add Custom Vehicle Dictionary")
        .arg("--getexistingdirectory")
        .arg(&start);
    match run_folder_picker_command(kdialog) {
        Ok(result) => Ok(result),
        Err(kdialog_err) => {
            let mut zenity = Command::new("zenity");
            zenity
                .arg("--file-selection")
                .arg("--directory")
                .arg("--title=Add Custom Vehicle Dictionary")
                .arg(format!("--filename={start}/"));
            match run_folder_picker_command(zenity) {
                Ok(result) => Ok(result),
                Err(zenity_err) => Err(format!("{kdialog_err}; {zenity_err}")),
            }
        }
    }
}

pub(crate) fn open_vehicle_folder_picker(app: &mut AppState) {
    drain_text_input();
    if app.vehicle_dictionary_scan_rx.is_some() {
        app.status_message =
            "Wait for the current custom vehicle dictionary scan to finish".to_string();
        return;
    }
    if app.vehicle_folder_picker_rx.is_some() {
        app.status_message = "Folder browser is already open".to_string();
        return;
    }
    let start_dir = app
        .custom_vehicle_dictionaries
        .last()
        .cloned()
        .unwrap_or_else(|| PathBuf::from(BROWSE_ROOT));
    let (tx, rx) = mpsc::channel();
    app.vehicle_folder_picker_rx = Some(rx);
    app.status_message = "Opening custom vehicle dictionary browser...".to_string();
    thread::spawn(move || {
        let _ = tx.send(choose_vehicle_folder(start_dir));
    });
}

pub(crate) fn start_custom_vehicle_dictionary_scan(app: &mut AppState) {
    if app.vehicle_dictionary_scan_rx.is_some() {
        app.status_message = "A custom vehicle dictionary scan is already running".to_string();
        return;
    }
    let root = app.root.clone();
    let gta_sa_dir = app.gta_sa_dir.clone();
    let dictionaries = app.custom_vehicle_dictionaries.clone();
    let dictionary_count = dictionaries.len();
    let (tx, rx) = mpsc::channel();
    app.vehicle_dictionary_scan_rx = Some(rx);
    app.status_message = if dictionary_count == 0 {
        "Refreshing the vehicle list...".to_string()
    } else {
        format!(
            "Scanning {dictionary_count} custom vehicle dictionar{}...",
            if dictionary_count == 1 { "y" } else { "ies" }
        )
    };
    thread::spawn(move || {
        let mut by_id = load_vehicle_assets(&root, &gta_sa_dir, &[])
            .into_iter()
            .map(|vehicle| (lower(&vehicle.id), vehicle))
            .collect::<BTreeMap<_, _>>();
        for (idx, dictionary) in dictionaries.iter().enumerate() {
            for vehicle in custom_vehicle_dictionary_assets(dictionary) {
                by_id.insert(lower(&vehicle.id), vehicle);
            }
            if tx
                .send(VehicleDictionaryScanUpdate::Progress {
                    scanned: idx + 1,
                    total: dictionary_count,
                })
                .is_err()
            {
                return;
            }
        }
        let _ = tx.send(VehicleDictionaryScanUpdate::Complete(
            by_id.into_values().collect(),
        ));
    });
}

pub(crate) fn add_custom_vehicle_dictionary(app: &mut AppState, dir: PathBuf) {
    if app
        .custom_vehicle_dictionaries
        .iter()
        .any(|existing| same_resource_path(existing, &dir))
    {
        app.status_message = "That custom vehicle dictionary has already been added".to_string();
        return;
    }
    app.custom_vehicle_dictionaries.push(dir);
    save_custom_vehicle_dictionary_preferences(&app.custom_vehicle_dictionaries);
    app.vehicle_browser.show_custom = true;
    start_custom_vehicle_dictionary_scan(app);
}

pub(crate) fn remove_custom_vehicle_dictionary(app: &mut AppState, index: usize) {
    if index >= app.custom_vehicle_dictionaries.len() {
        return;
    }
    app.custom_vehicle_dictionaries.remove(index);
    save_custom_vehicle_dictionary_preferences(&app.custom_vehicle_dictionaries);
    // Dropping the receiver invalidates any older scan. Its worker will stop
    // when the next progress send observes that the channel is disconnected.
    app.vehicle_dictionary_scan_rx = None;
    start_custom_vehicle_dictionary_scan(app);
}

pub(crate) fn poll_vehicle_folder_picker(app: &mut AppState) {
    let Some(rx) = app.vehicle_folder_picker_rx.as_ref() else {
        return;
    };
    let result = match rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.vehicle_folder_picker_rx = None;
            app.status_message = "Folder browser closed unexpectedly".to_string();
            return;
        }
    };
    app.vehicle_folder_picker_rx = None;
    match result {
        Ok(Some(path)) => add_custom_vehicle_dictionary(app, path),
        Ok(None) => app.status_message = "Add custom vehicle dictionary cancelled".to_string(),
        Err(err) => {
            app.status_message = format!("Folder browser failed: {}", ellipsize(&err, 72));
        }
    }
}

pub(crate) fn poll_custom_vehicle_dictionary_scan(app: &mut AppState) {
    let Some(rx) = app.vehicle_dictionary_scan_rx.as_ref() else {
        return;
    };
    let update = match rx.try_recv() {
        Ok(update) => update,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.vehicle_dictionary_scan_rx = None;
            app.status_message = "Custom vehicle dictionary scan stopped unexpectedly".to_string();
            return;
        }
    };
    let vehicles = match update {
        VehicleDictionaryScanUpdate::Progress { scanned, total } => {
            app.status_message = format!(
                "Scanned {scanned} / {total} custom vehicle dictionar{}...",
                if total == 1 { "y" } else { "ies" }
            );
            return;
        }
        VehicleDictionaryScanUpdate::Complete(vehicles) => vehicles,
    };
    app.vehicle_dictionary_scan_rx = None;
    let selected_id = selected_vehicle(app).map(|vehicle| lower(&vehicle.id));
    clear_vehicle_preview_mesh(app);
    app.vehicles = vehicles;
    app.vehicle_browser.selected = selected_id
        .as_deref()
        .and_then(|id| {
            app.vehicles
                .iter()
                .position(|vehicle| lower(&vehicle.id) == id)
        })
        .unwrap_or(0);
    app.vehicle_browser.scroll = 0.0;
    app.vehicle_browser.preview_key.clear();
    let custom_count = app
        .vehicles
        .iter()
        .filter(|vehicle| vehicle.source == "custom dictionary")
        .count();
    let dictionary_count = app.custom_vehicle_dictionaries.len();
    app.status_message = format!(
        "Loaded {custom_count} matched DFF/TXD vehicle pair(s) from {dictionary_count} dictionar{}",
        if dictionary_count == 1 { "y" } else { "ies" }
    );
}

pub(crate) fn poll_dff_picker(app: &mut AppState) {
    let Some(rx) = app.dff_picker_rx.as_ref() else {
        return;
    };
    let (kind, result) = match rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.dff_picker_rx = None;
            app.status_message = "Asset file browser closed unexpectedly".to_string();
            return;
        }
    };
    app.dff_picker_rx = None;
    match (kind, result) {
        (DffPickerKind::ImportNewAssetDff, Ok(Some(path))) => open_import_asset_dialog(app, path),
        (DffPickerKind::ImportNewAssetTextures, Ok(Some(path))) => {
            if let Some(dialog) = app.import_asset_dialog.as_mut() {
                dialog.texture_dir = path;
            }
        }
        (DffPickerKind::ImportBlender, Ok(Some(path))) => start_blender_import(app, path),
        (DffPickerKind::GenerateTxdFolder, Ok(Some(path))) => {
            prompt_txd_generation_destination(app, path)
        }
        (
            DffPickerKind::GenerateTxdBuild {
                txd_names,
                destination,
            },
            Ok(Some(path)),
        ) => register_generated_txds(app, path, txd_names, destination),
        (DffPickerKind::Export, Ok(Some(path))) => start_export_dff(app, path),
        (DffPickerKind::ExportCol, Ok(Some(path))) => start_export_col(app, path),
        (
            DffPickerKind::ExportNamedDff {
                dff_name,
                vehicle_txd,
            },
            Ok(Some(path)),
        ) => start_export_named_dff(app, dff_name, vehicle_txd, path),
        (
            DffPickerKind::ExportLooseFile {
                source_path,
                asset_name,
                vehicle_txd,
            },
            Ok(Some(path)),
        ) => export_loose_file_to_path(app, source_path, asset_name, vehicle_txd, path),
        (
            DffPickerKind::ExportTexturePng {
                texture_name,
                width,
                height,
                rgba,
            },
            Ok(Some(path)),
        ) => export_texture_png_to_path(app, texture_name, width, height, rgba, path),
        (DffPickerKind::ExportTexturePngs { textures }, Ok(Some(path))) => {
            export_texture_pngs_to_dir(app, textures, path)
        }
        (DffPickerKind::ExportTexturePng { .. }, Ok(None)) => {
            app.status_message = "Export texture cancelled".to_string()
        }
        (DffPickerKind::ExportTexturePngs { .. }, Ok(None)) => {
            app.status_message = "Export textures cancelled".to_string()
        }
        (DffPickerKind::VehicleTextureReplace(request), Ok(Some(path))) => {
            start_vehicle_texture_replace(app, request, path)
        }
        (DffPickerKind::VehicleTextureReplace(_), Ok(None)) => {
            app.status_message = "Replace vehicle material cancelled".to_string()
        }
        (DffPickerKind::Replace, Ok(Some(path))) => {
            start_replace_asset_choice(app, path, ReplacementAssetKind::Dff)
        }
        (DffPickerKind::ReplaceCol, Ok(Some(path))) => {
            start_replace_asset_choice(app, path, ReplacementAssetKind::Col)
        }
        (DffPickerKind::ImportPrelight, Ok(Some(path))) => {
            start_import_prelight_from_path(app, path)
        }
        (
            DffPickerKind::TextureAdd {
                definition_id,
                txd_name,
            },
            Ok(Some(path)),
        ) => add_texture_to_archive(app, definition_id, txd_name, path),
        (
            DffPickerKind::TextureReplace {
                definition_id,
                txd_name,
                texture_name,
            },
            Ok(Some(path)),
        ) => replace_texture_in_archive(app, definition_id, txd_name, texture_name, path),
        (DffPickerKind::EditingOpenFile, Ok(Some(path))) => open_editing_file(app, path),
        (DffPickerKind::EditingOpenImg, Ok(Some(path))) => open_editing_img(app, path),
        (DffPickerKind::EditingCreateDff, Ok(Some(path))) => {
            create_empty_dff_at_path(app, path);
        }
        (DffPickerKind::EditingPairTxd, Ok(Some(path))) => editing_pair_dff_txd(app, path),
        (DffPickerKind::EditingPairTxd, Ok(None)) => {
            app.status_message = "TXD pairing cancelled".to_string();
        }
        (DffPickerKind::EditingMergeImg, Ok(Some(path))) => start_editing_img_merge_scan(app, path),
        (DffPickerKind::EditingAddEntry, Ok(Some(path))) => editing_add_entry_from_path(app, path),
        (DffPickerKind::EditingReplaceEntry { entry_name }, Ok(Some(path))) => {
            editing_replace_entry_from_path(app, entry_name, path)
        }
        (DffPickerKind::EditingExtractEntry { entry_name }, Ok(Some(path))) => {
            editing_extract_entry_to_path(app, entry_name, path)
        }
        (
            DffPickerKind::EditingTextureReplace {
                entry_name,
                texture_name,
            },
            Ok(Some(path)),
        ) => editing_import_texture_from_path(app, entry_name, Some(texture_name), path),
        (DffPickerKind::EditingTextureExportAll { entry_name }, Ok(Some(path))) => {
            editing_export_all_txd_textures(app, entry_name, path)
        }
        (DffPickerKind::EditingFaceTextureImport { txd_name }, Ok(Some(path))) => {
            editing_import_face_texture_from_path(app, txd_name, path)
        }
        (DffPickerKind::EditingFaceTextureImport { .. }, Ok(None)) => {
            app.status_message = "Assign face texture cancelled".to_string()
        }
        (
            DffPickerKind::EditingMaterialTextureImport {
                txd_name,
                dff_name,
                material,
            },
            Ok(Some(path)),
        ) => editing_import_material_texture_from_path(app, txd_name, dff_name, material, path),
        (DffPickerKind::EditingMaterialTextureImport { .. }, Ok(None)) => {
            app.status_message = "Set material texture cancelled".to_string()
        }
        (
            DffPickerKind::EditingMaterialTextureReplace {
                txd_name,
                dff_name,
                material,
                texture_name,
            },
            Ok(Some(path)),
        ) => editing_replace_material_texture_from_path(
            app,
            txd_name,
            dff_name,
            material,
            texture_name,
            path,
        ),
        (DffPickerKind::EditingMaterialTextureReplace { .. }, Ok(None)) => {
            app.status_message = "Replace material texture cancelled".to_string()
        }
        (DffPickerKind::EditingGifAnimImport { txd_name }, Ok(Some(path))) => {
            editing_import_gif_anim_from_path(app, txd_name, path)
        }
        (DffPickerKind::EditingGifAnimImport { .. }, Ok(None)) => {
            app.status_message = "GIF animation setup cancelled".to_string()
        }
        (DffPickerKind::Export, Ok(None)) => {
            app.status_message = "Export DFF cancelled".to_string()
        }
        (DffPickerKind::ExportCol, Ok(None)) => {
            app.status_message = "Export COL cancelled".to_string()
        }
        (DffPickerKind::ExportNamedDff { .. }, Ok(None)) => {
            app.status_message = "Export DFF cancelled".to_string()
        }
        (DffPickerKind::ExportLooseFile { .. }, Ok(None)) => {
            app.status_message = "Export cancelled".to_string()
        }
        (DffPickerKind::Replace, Ok(None)) => {
            app.status_message = "Replace DFF cancelled".to_string()
        }
        (DffPickerKind::ReplaceCol, Ok(None)) => {
            app.status_message = "Replace COL cancelled".to_string()
        }
        (DffPickerKind::ImportPrelight, Ok(None)) => {
            app.status_message = "Import lighting cancelled".to_string()
        }
        (DffPickerKind::ImportBlender, Ok(None)) => {
            app.status_message = "Import Blender cancelled".to_string()
        }
        (DffPickerKind::ImportNewAssetDff, Ok(None)) => {
            app.status_message = "Import asset cancelled".to_string()
        }
        (DffPickerKind::ImportNewAssetTextures, Ok(None)) => {
            app.status_message = "Texture folder selection cancelled".to_string()
        }
        (DffPickerKind::GenerateTxdFolder | DffPickerKind::GenerateTxdBuild { .. }, Ok(None)) => {
            app.status_message = "Generate TXD cancelled".to_string()
        }
        (DffPickerKind::TextureAdd { .. }, Ok(None)) => {
            app.status_message = "Add texture cancelled".to_string()
        }
        (DffPickerKind::TextureReplace { .. }, Ok(None)) => {
            app.status_message = "Replace texture cancelled".to_string()
        }
        (DffPickerKind::EditingOpenFile, Ok(None)) => {
            app.status_message = "Open file cancelled".to_string()
        }
        (DffPickerKind::EditingOpenImg, Ok(None)) => {
            app.status_message = "Open IMG archive cancelled".to_string()
        }
        (DffPickerKind::EditingCreateDff, Ok(None)) => {
            app.status_message = "Create DFF cancelled".to_string()
        }
        (DffPickerKind::EditingMergeImg, Ok(None)) => {
            app.status_message = "Merge IMG cancelled".to_string()
        }
        (DffPickerKind::EditingAddEntry, Ok(None)) => {
            app.status_message = "Add IMG entry cancelled".to_string()
        }
        (DffPickerKind::EditingReplaceEntry { .. }, Ok(None)) => {
            app.status_message = "Replace IMG entry cancelled".to_string()
        }
        (DffPickerKind::EditingExtractEntry { .. }, Ok(None)) => {
            app.status_message = "Extract IMG entry cancelled".to_string()
        }
        (DffPickerKind::EditingTextureReplace { .. }, Ok(None)) => {
            app.status_message = "Replace texture cancelled".to_string()
        }
        (DffPickerKind::EditingTextureExportAll { .. }, Ok(None)) => {
            app.status_message = "Export textures cancelled".to_string()
        }
        (DffPickerKind::RaceRadar, Ok(Some(path))) => set_race_radar_from_path(app, path),
        (DffPickerKind::RaceRadar, Ok(None)) => {
            app.status_message = "Radar image selection cancelled".to_string()
        }
        (DffPickerKind::GenerateTxdFolder | DffPickerKind::GenerateTxdBuild { .. }, Err(err)) => {
            record_txd_generation_failure(app, err);
        }
        (_, Err(err)) => {
            app.status_message = format!("Asset file browser failed: {}", ellipsize(&err, 72));
        }
    }
}

pub(crate) fn normalize_resource_path(path: &str) -> PathBuf {
    let trimmed = path.trim();
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        path
    } else {
        Path::new(BROWSE_ROOT).join(path)
    }
}

pub(crate) fn same_resource_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

pub(crate) fn start_load_resource(app: &mut AppState, path: PathBuf) {
    start_load_resource_from_source(app, path, LoadSceneSource::Saved, true);
}

pub(crate) fn start_load_resource_checked(
    app: &mut AppState,
    path: PathBuf,
    confirm_unsaved: bool,
) {
    start_load_resource_from_source(app, path, LoadSceneSource::Saved, confirm_unsaved);
}

#[derive(Clone, Copy)]
pub(crate) enum UnsavedChangesDestination {
    Exit,
    LoadAnotherResource,
}

pub(crate) fn scene_unsaved_changes_dialog(
    app: &AppState,
    action: ConfirmAction,
    destination: UnsavedChangesDestination,
) -> ConfirmDialog {
    if app.options.launch_mode == LaunchMode::DefaultMap {
        return ConfirmDialog {
            action,
            title: "Discard SA Map Changes?".to_string(),
            body: "Changes to the default SA map are temporary.".to_string(),
            detail: "Saving is not supported yet. Continue and discard these changes?".to_string(),
            primary_label: "Discard".to_string(),
            secondary_label: None,
            secondary_action: None,
        };
    }
    unsaved_changes_dialog(action, destination, !app.pending_col_writes.is_empty())
}

pub(crate) fn unsaved_changes_dialog(
    action: ConfirmAction,
    destination: UnsavedChangesDestination,
    has_pending_col_writes: bool,
) -> ConfirmDialog {
    let (body, detail, primary_label) = if has_pending_col_writes {
        let body = match destination {
            UnsavedChangesDestination::Exit => "Save the resource before exiting?",
            UnsavedChangesDestination::LoadAnotherResource => {
                "Save the resource before loading another resource?"
            }
        };
        (
            body,
            "Resource Save applies pending COL byte edits along with the other unsaved changes.",
            "Save",
        )
    } else {
        let body = match destination {
            UnsavedChangesDestination::Exit => "Save a WIP snapshot before exiting?",
            UnsavedChangesDestination::LoadAnotherResource => {
                "Save a WIP snapshot before loading another resource?"
            }
        };
        (
            body,
            "Save WIP keeps map/light XML outside the resource.",
            "Save WIP",
        )
    };
    ConfirmDialog {
        action,
        title: "Unsaved Changes".to_string(),
        body: body.to_string(),
        detail: detail.to_string(),
        primary_label: primary_label.to_string(),
        secondary_label: Some("Discard".to_string()),
        secondary_action: None,
    }
}

pub(crate) fn start_load_resource_from_source(
    app: &mut AppState,
    path: PathBuf,
    source: LoadSceneSource,
    confirm_unsaved: bool,
) {
    if path.as_os_str().is_empty() {
        app.status_message = "Load needs a resource path".to_string();
        return;
    }
    if !path.is_dir() {
        app.status_message = format!(
            "Resource path is not a directory: {}",
            ellipsize(path.to_string_lossy().as_ref(), 44)
        );
        return;
    }
    if !is_eagle_resource(&path) {
        app.status_message = format!(
            "Not a supported Eagle or MTA resource: {}",
            ellipsize(path.to_string_lossy().as_ref(), 48)
        );
        return;
    }
    if source == LoadSceneSource::Saved && same_resource_path(&path, &app.root) {
        app.status_message = format!(
            "Already loaded {}",
            ellipsize(path.to_string_lossy().as_ref(), 56)
        );
        return;
    }
    if confirm_unsaved && has_unsaved_changes(app) {
        app.confirm_dialog = Some(scene_unsaved_changes_dialog(
            app,
            ConfirmAction::Load(path),
            UnsavedChangesDestination::LoadAnotherResource,
        ));
        return;
    }
    app.pending_load_source = source;
    app.pending_load_root = Some(path);
}

pub(crate) fn start_save_as_output(app: &mut AppState, target: PathBuf) {
    if target.as_os_str().is_empty() {
        app.status_message = "Save As needs a target resource path".to_string();
        return;
    }
    let missing = missing_col_count(app);
    if missing > 0 {
        app.missing_col_dialog = Some(MissingColDialog { target, missing });
    } else {
        save_scene_as(app, target);
    }
}

pub(crate) fn selected_dff_name(app: &AppState) -> Option<String> {
    let placement = selected_placement(app)?;
    Some(with_ext(&placement.dff, ".dff"))
}

pub(crate) fn dff_used_by_building(app: &AppState, dff_name: &str) -> bool {
    let target = asset_key(dff_name, ".dff");
    app.placements.iter().any(|placement| {
        placement.tag.eq_ignore_ascii_case("building") && {
            let dff_ref = app
                .definitions
                .get(&placement.id)
                .and_then(|def| def.attrs.get("dff"))
                .filter(|value| !value.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| placement.dff.clone());
            asset_key(&dff_ref, ".dff") == target
        }
    })
}

pub(crate) fn dff_write_options_for_asset(app: &AppState, dff_name: &str) -> DffWriteOptions {
    DffWriteOptions {
        include_normals: !dff_used_by_building(app, dff_name),
        include_bin_mesh: true,
    }
}

pub(crate) fn selected_col_name(app: &AppState) -> Option<String> {
    let placement = selected_placement(app)?;
    let col_name = app
        .definitions
        .get(&placement.id)
        .and_then(|def| def.attrs.get("col"))
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| placement.dff.clone());
    Some(with_ext(&col_name, ".col"))
}
