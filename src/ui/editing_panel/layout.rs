use super::*;

pub(super) const EDIT_ROW_H: f32 = 30.0;
pub(super) const EDIT_VERTEX_PICK_RADIUS: f32 = 10.0;
// DFF mesh points and one-pixel wireframe lines are difficult targets on a
// large viewport (and especially on high-DPI displays). Keep the visual
// markers compact, but give pointer picking a more forgiving screen target.
pub(super) const DFF_VERTEX_PICK_RADIUS: f32 = 12.0;
pub(super) const EDIT_EDGE_PICK_RADIUS: f32 = 12.0;
pub(super) const COLLISION_TAB_VERTEX_PICK_RADIUS: f32 = 7.0;
pub(super) const MERGE_BY_DISTANCE_DEFAULT: f32 = 0.0001;
/// The browser and asset inspector together otherwise leave too little room
/// for meaningful mesh work on common laptop displays.
pub(super) const EDITING_ARCHIVE_MIN_SCREEN_W: f32 = 1200.0;
/// Scene cameras farther than this from an element's world bounds are not
/// useful starting points for detail work in the standalone DFF editor.
pub(super) const DFF_SCENE_CAMERA_TRANSFER_MAX_DISTANCE: f32 = 750.0;

pub(super) fn editing_vehicle_preset_dialog_rect() -> Rect {
    let width = 900.0_f32.min(screen_width() - 60.0).max(540.0);
    let height = 590.0_f32.min(screen_height() - 60.0).max(420.0);
    Rect::new(
        (screen_width() - width) * 0.5,
        (screen_height() - height) * 0.5,
        width,
        height,
    )
}

pub(super) fn editing_vehicle_preset_option_rect(index: usize, count: usize) -> Rect {
    let dialog = editing_vehicle_preset_dialog_rect();
    let columns = 3usize;
    let rows = count.div_ceil(columns).max(1);
    let column = index / rows;
    let row = index % rows;
    let gap = 10.0;
    let width = (dialog.w - 48.0 - gap * (columns - 1) as f32) / columns as f32;
    Rect::new(
        dialog.x + 24.0 + column as f32 * (width + gap),
        dialog.y + 58.0 + row as f32 * 27.0,
        width,
        24.0,
    )
}

pub(super) fn editing_vehicle_preset_close_rect() -> Rect {
    let dialog = editing_vehicle_preset_dialog_rect();
    Rect::new(
        dialog.x + dialog.w - 112.0,
        dialog.y + dialog.h - 44.0,
        88.0,
        30.0,
    )
}

pub(crate) fn editing_archive_visible() -> bool {
    editing_archive_visible_at_width(screen_width())
}

pub(crate) fn editing_archive_visible_at_width(width: f32) -> bool {
    width >= EDITING_ARCHIVE_MIN_SCREEN_W
}

pub(crate) fn editing_panel_rect() -> Rect {
    Rect::new(14.0, TOP_H + 10.0, screen_width() - 28.0, 36.0)
}

pub(crate) fn editing_archive_rect() -> Rect {
    Rect::new(
        14.0,
        TOP_H + 54.0,
        (left_panel_width() - 23.0).max(1.0),
        screen_height() - TOP_H - STATUS_H - 66.0,
    )
}

pub(crate) fn editing_asset_rect() -> Rect {
    let w = right_panel_width() - 23.0;
    Rect::new(
        screen_width() - w - 14.0,
        TOP_H + 54.0,
        w,
        screen_height() - TOP_H - STATUS_H - 66.0,
    )
}

pub(crate) fn editing_center_rect() -> Rect {
    let right = editing_asset_rect();
    let left_edge = if editing_archive_visible() {
        let left = editing_archive_rect();
        left.x + left.w + 18.0
    } else {
        14.0
    };
    Rect::new(
        left_edge,
        TOP_H + 54.0,
        (right.x - left_edge - 18.0).max(1.0),
        screen_height() - TOP_H - STATUS_H - 66.0,
    )
}

pub(super) const DFF_UV_SPLITTER_H: f32 = 8.0;
pub(super) const DFF_UV_MIN_PANEL_H: f32 = 250.0;
pub(super) const DFF_UV_MIN_PREVIEW_H: f32 = 120.0;

pub(super) fn dff_uv_editor_panel_rect(editor: &DffUvEditorState) -> Rect {
    let center = editing_center_rect();
    let max_height =
        (center.h - DFF_UV_MIN_PREVIEW_H - DFF_UV_SPLITTER_H).max(DFF_UV_MIN_PANEL_H.min(center.h));
    let min_height = DFF_UV_MIN_PANEL_H.min(max_height);
    let height = (center.h * editor.split_fraction).clamp(min_height, max_height);
    Rect::new(center.x, center.y + center.h - height, center.w, height)
}

pub(super) fn dff_uv_editor_splitter_rect(editor: &DffUvEditorState) -> Rect {
    let panel = dff_uv_editor_panel_rect(editor);
    Rect::new(
        panel.x,
        panel.y - DFF_UV_SPLITTER_H,
        panel.w,
        DFF_UV_SPLITTER_H,
    )
}

/// The live model keeps the portion of the viewport above the resizable UV split.
pub(crate) fn editing_preview_rect(app: &AppState) -> Rect {
    let center = editing_center_rect();
    let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
        return center;
    };
    if !dff.uv_editor.open {
        return center;
    }
    let splitter = dff_uv_editor_splitter_rect(&dff.uv_editor);
    Rect::new(
        center.x,
        center.y,
        center.w,
        (splitter.y - center.y).max(1.0),
    )
}

pub(super) fn editing_dff_models_rect(dff: &EditingDffState) -> Rect {
    let center = editing_preview_rect_for_models();
    let rows = dff.open_models.len().min(7) as f32;
    Rect::new(
        center.x + 12.0,
        center.y + 60.0,
        440.0_f32.min(center.w - 24.0),
        48.0 + rows * 38.0,
    )
}

pub(super) fn editing_preview_rect_for_models() -> Rect {
    editing_center_rect()
}

pub(super) fn editing_dff_model_row_rect(dff: &EditingDffState, index: usize) -> Rect {
    let list = editing_dff_models_rect(dff);
    Rect::new(
        list.x + 8.0,
        list.y + 42.0 + index as f32 * 38.0,
        list.w - 16.0,
        32.0,
    )
}

pub(super) fn editing_dff_model_move_rect(dff: &EditingDffState, index: usize) -> Rect {
    let row = editing_dff_model_row_rect(dff, index);
    Rect::new(row.x + row.w - 98.0, row.y + 3.0, 94.0, row.h - 6.0)
}

pub(super) fn editing_dff_multi_select_rect(dff: &EditingDffState) -> Rect {
    let list = editing_dff_models_rect(dff);
    Rect::new(list.x + list.w - 116.0, list.y + 8.0, 104.0, 27.0)
}

pub(crate) fn editing_dff_hovered_open_model(app: &AppState) -> Option<usize> {
    let EditingAsset::Dff(dff) = app.editing.asset.as_ref()? else {
        return None;
    };
    if dff.open_models.len() <= 1 {
        return None;
    }
    let mouse: Vec2 = mouse_position().into();
    (0..dff.open_models.len().min(7))
        .find(|index| editing_dff_model_row_rect(dff, *index).contains(mouse))
}

pub(crate) fn editing_archive_picker_rect() -> Rect {
    let panel = editing_panel_rect();
    Rect::new(panel.x + 92.0, panel.y + 4.0, 200.0, 28.0)
}

pub(super) fn editing_archive_picker_option_rect(row: usize) -> Rect {
    let picker = editing_archive_picker_rect();
    Rect::new(
        picker.x,
        picker.y + picker.h + 4.0 + row as f32 * 30.0,
        picker.w,
        28.0,
    )
}

pub(super) fn editing_archive_picker_visible_rows(app: &AppState) -> usize {
    app.editing.img_paths.len().min(8)
}

pub(super) fn editing_archive_picker_browse_rect(app: &AppState) -> Option<Rect> {
    (app.editing.img_paths.len() > editing_archive_picker_visible_rows(app))
        .then(|| editing_archive_picker_option_rect(editing_archive_picker_visible_rows(app)))
}

pub(crate) fn editing_img_choose_rect() -> Rect {
    let panel = editing_panel_rect();
    Rect::new(panel.x + 302.0, panel.y + 4.0, 132.0, 28.0)
}

pub(crate) fn editing_img_open_archive_rect() -> Rect {
    let asset = editing_img_choose_rect();
    Rect::new(asset.x + asset.w + 8.0, asset.y, 156.0, asset.h)
}

pub(crate) fn editing_create_dff_rect() -> Rect {
    let archive = editing_img_open_archive_rect();
    Rect::new(archive.x + archive.w + 8.0, archive.y, 126.0, archive.h)
}

pub(crate) fn editing_img_save_rect() -> Rect {
    let panel = editing_panel_rect();
    Rect::new(panel.x + panel.w - 128.0, panel.y + 4.0, 112.0, 28.0)
}

pub(crate) fn editing_box_select_mode_rect() -> Rect {
    let face = editing_select_face_mode_rect();
    Rect::new(face.x + face.w + 52.0, face.y, 88.0, 28.0)
}

pub(crate) fn editing_box_select_minus_rect() -> Rect {
    let mode = editing_box_select_mode_rect();
    Rect::new(mode.x + mode.w + 8.0, mode.y, 28.0, 28.0)
}

pub(crate) fn editing_box_select_plus_rect() -> Rect {
    let minus = editing_box_select_minus_rect();
    Rect::new(minus.x + minus.w + 6.0, minus.y, 28.0, 28.0)
}

pub(crate) fn editing_search_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 12.0, left.y + 44.0, left.w - 24.0, 28.0)
}

pub(crate) fn editing_merge_img_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + left.w - 122.0, left.y + 7.0, 110.0, 28.0)
}

pub(crate) fn editing_row_rect(row: usize) -> Rect {
    let left = editing_archive_rect();
    Rect::new(
        left.x + 10.0,
        left.y + 108.0 + row as f32 * EDIT_ROW_H,
        left.w - 20.0,
        EDIT_ROW_H - 3.0,
    )
}

pub(crate) fn editing_open_entry_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 10.0, left.y + left.h - 36.0, 30.0, 28.0)
}

pub(crate) fn editing_add_entry_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 48.0, left.y + left.h - 36.0, 30.0, 28.0)
}

pub(crate) fn editing_replace_entry_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 86.0, left.y + left.h - 36.0, 30.0, 28.0)
}

pub(crate) fn editing_delete_entry_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 124.0, left.y + left.h - 36.0, 30.0, 28.0)
}

pub(crate) fn editing_extract_entry_rect() -> Rect {
    let left = editing_archive_rect();
    Rect::new(left.x + 162.0, left.y + left.h - 36.0, 30.0, 28.0)
}

pub(crate) fn editing_txd_add_rect() -> Rect {
    let right = editing_asset_rect();
    let w = (right.w - 52.0) / 5.0;
    Rect::new(right.x + 14.0, right.y + right.h - 38.0, w, 28.0)
}

pub(crate) fn editing_txd_import_folder_rect() -> Rect {
    let right = editing_asset_rect();
    let w = (right.w - 52.0) / 5.0;
    Rect::new(right.x + 20.0 + w, right.y + right.h - 38.0, w, 28.0)
}

pub(crate) fn editing_txd_replace_rect() -> Rect {
    let right = editing_asset_rect();
    let w = (right.w - 52.0) / 5.0;
    Rect::new(right.x + 26.0 + w * 2.0, right.y + right.h - 38.0, w, 28.0)
}

pub(crate) fn editing_txd_rename_rect() -> Rect {
    let right = editing_asset_rect();
    let w = (right.w - 52.0) / 5.0;
    Rect::new(right.x + 32.0 + w * 3.0, right.y + right.h - 38.0, w, 28.0)
}

pub(crate) fn editing_txd_export_all_rect() -> Rect {
    let right = editing_asset_rect();
    let w = (right.w - 52.0) / 5.0;
    Rect::new(right.x + 38.0 + w * 4.0, right.y + right.h - 38.0, w, 28.0)
}

pub(crate) fn editing_txd_search_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + 14.0, right.y + 74.0, right.w - 154.0, 28.0)
}

pub(crate) fn editing_txd_category_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + right.w - 132.0, right.y + 74.0, 118.0, 28.0)
}

pub(crate) fn editing_txd_list_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(
        right.x + 14.0,
        right.y + 110.0,
        right.w - 28.0,
        (right.h - 158.0).max(32.0),
    )
}

pub(crate) fn editing_txd_preview_rect() -> Rect {
    let center = editing_center_rect();
    Rect::new(
        center.x + 22.0,
        center.y + 52.0,
        center.w - 44.0,
        center.h - 110.0,
    )
}

pub(super) fn editing_txd_material_button_rect() -> Rect {
    let center = editing_center_rect();
    Rect::new(
        center.x + 22.0,
        center.y + center.h - 48.0,
        center.w - 44.0,
        30.0,
    )
}

pub(super) fn editing_txd_material_picker_rect() -> Rect {
    let center = editing_center_rect();
    let width = (center.w - 64.0).min(520.0);
    let height = (center.h - 86.0).min(420.0);
    Rect::new(
        center.x + (center.w - width) * 0.5,
        center.y + (center.h - height) * 0.5,
        width,
        height,
    )
}

pub(super) fn editing_txd_material_scope_rect(scope: CollisionMaterialAssignmentScope) -> Rect {
    let popup = editing_txd_material_picker_rect();
    let w = (popup.w - 56.0) / 3.0;
    let slot = match scope {
        CollisionMaterialAssignmentScope::ExactTxd => 0,
        CollisionMaterialAssignmentScope::IdenticalContent => 1,
        CollisionMaterialAssignmentScope::GlobalName => 2,
    };
    Rect::new(
        popup.x + 18.0 + slot as f32 * (w + 10.0),
        popup.y + 48.0,
        w,
        28.0,
    )
}

pub(super) fn editing_txd_material_search_rect() -> Rect {
    let popup = editing_txd_material_picker_rect();
    Rect::new(popup.x + 18.0, popup.y + 86.0, popup.w - 36.0, 28.0)
}

pub(super) fn editing_txd_material_list_rect() -> Rect {
    let popup = editing_txd_material_picker_rect();
    Rect::new(
        popup.x + 18.0,
        popup.y + 124.0,
        popup.w - 36.0,
        popup.h - 170.0,
    )
}

pub(super) fn editing_txd_material_scrollbar_rect() -> Rect {
    let list = editing_txd_material_list_rect();
    Rect::new(list.x + list.w - 8.0, list.y, 8.0, list.h)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CollisionMaterialPickerValue {
    NoCollision,
    Material(u8),
}

pub(super) fn editing_dff_material_texture_fingerprint(
    txd_textures: &TxdTextureIndex,
    dff: &EditingDffState,
    material_index: usize,
) -> Option<TextureContentFingerprint> {
    dff.preview_mesh
        .as_ref()
        .and_then(|mesh| {
            mesh.parts
                .iter()
                .find(|part| part.material_index == material_index)
                .and_then(|part| part.texture_fingerprint)
        })
        .or_else(|| {
            let texture = dff.raw.material_textures.get(material_index)?;
            texture_content_fingerprint(txd_textures, texture, dff.txd_context.as_deref())
        })
}

pub(super) fn editing_dff_texture_fingerprint(
    txd_textures: &TxdTextureIndex,
    dff: &EditingDffState,
) -> Option<TextureContentFingerprint> {
    editing_dff_material_texture_fingerprint(txd_textures, dff, dff.selected_material)
}

pub(super) fn collision_material_scope_available(
    scope: CollisionMaterialAssignmentScope,
    txd_name: Option<&str>,
    fingerprint: Option<TextureContentFingerprint>,
) -> bool {
    match scope {
        CollisionMaterialAssignmentScope::ExactTxd => txd_name.is_some(),
        CollisionMaterialAssignmentScope::IdenticalContent => fingerprint.is_some(),
        CollisionMaterialAssignmentScope::GlobalName => true,
    }
}

pub(super) fn editing_txd_material_filtered(
    search: &str,
) -> Vec<(CollisionMaterialPickerValue, &'static str)> {
    let needle = search.trim().to_ascii_lowercase();
    let mut matches = Vec::new();
    if needle.is_empty()
        || "no collision".contains(&needle)
        || "none".contains(&needle)
        || "exclude".contains(&needle)
        || "disabled".contains(&needle)
    {
        matches.push((CollisionMaterialPickerValue::NoCollision, "No Collision"));
    }
    matches.extend(
        GTA_SA_COL_MATERIALS
            .iter()
            .copied()
            .filter(|(id, name)| {
                needle.is_empty()
                    || name.to_ascii_lowercase().contains(&needle)
                    || id.to_string().contains(&needle)
            })
            .map(|(id, name)| (CollisionMaterialPickerValue::Material(id), name)),
    );
    matches
}

pub(super) fn editing_txd_material_scroll_from_mouse(search: &str, mouse: Vec2) -> Option<f32> {
    let track = editing_txd_material_scrollbar_rect();
    if !track.contains(mouse) {
        return None;
    }
    let list = editing_txd_material_list_rect();
    let row_h = 26.0;
    let visible = (list.h / row_h).floor().max(1.0) as usize;
    let count = editing_txd_material_filtered(search).len();
    let max_scroll = count.saturating_sub(visible) as f32;
    if max_scroll <= 0.0 {
        return Some(0.0);
    }
    let thumb_h = (track.h * visible as f32 / count as f32).clamp(24.0, track.h);
    let travel = (track.h - thumb_h).max(1.0);
    let position = (mouse.y - track.y - thumb_h * 0.5).clamp(0.0, travel);
    Some(position / travel * max_scroll)
}

// Shared DFF control geometry: two-column layout anchored to the panel bottom.
pub(super) fn dff_ctl_x0(right: Rect) -> f32 {
    right.x + 14.0
}
pub(super) fn dff_ctl_fullw(right: Rect) -> f32 {
    right.w - 28.0
}
pub(super) fn dff_ctl_halfw(right: Rect) -> f32 {
    (dff_ctl_fullw(right) - 10.0) * 0.5
}
pub(super) fn dff_ctl_x2(right: Rect) -> f32 {
    dff_ctl_x0(right) + dff_ctl_halfw(right) + 10.0
}

// ---------------------------------------------------------------------------
// DFF editing panel: collapsible-section layout.
//
// The panel is split into a fixed header (asset info), a scrollable stack of
// collapsible sections, and a pinned footer (Flip Normals / Stage DFF).
// `dff_panel_layout` computes every control rect once per frame; both the
// draw pass and the click/wheel handlers consume the same layout so hit
// testing always matches what is on screen.
// ---------------------------------------------------------------------------

pub(crate) const DFF_SECTION_COUNT: usize = 12;
pub(crate) const DFF_TAB_COUNT: usize = 6;

pub(super) const DFF_TAB_TITLES: [&str; DFF_TAB_COUNT] =
    ["Asset", "Material", "UV", "Mesh", "Tools", "Vehicle"];
pub(super) const DFF_TAB_RAIL_W: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DffSection {
    Effects = 0,
    Lighting = 1,
    Fractures = 2,
    VehicleSetup = 3,
    Materials = 4,
    FaceTexture = 5,
    MaterialAnim = 6,
    UvTools = 7,
    Mesh = 8,
    Cutter = 9,
    Lod = 10,
    Optimize = 11,
}

pub(crate) const DFF_SECTIONS: [DffSection; DFF_SECTION_COUNT] = [
    DffSection::Effects,
    DffSection::Lighting,
    DffSection::Fractures,
    DffSection::VehicleSetup,
    DffSection::Materials,
    DffSection::FaceTexture,
    DffSection::MaterialAnim,
    DffSection::UvTools,
    DffSection::Mesh,
    DffSection::Cutter,
    DffSection::Lod,
    DffSection::Optimize,
];

impl DffSection {
    pub(crate) fn title(self) -> &'static str {
        match self {
            DffSection::Effects => "2DFX Effects",
            DffSection::Lighting => "Face Lighting",
            DffSection::Fractures => "Breakable Fracture Zones",
            DffSection::VehicleSetup => "Vehicle Dummies & Collision",
            DffSection::Materials => "Materials",
            DffSection::FaceTexture => "Face Texture",
            DffSection::MaterialAnim => "Material Animation",
            DffSection::UvTools => "UV Tools",
            DffSection::Mesh => "Mesh Tools",
            DffSection::Cutter => "Boolean Cutter",
            DffSection::Lod => "LOD Generator",
            DffSection::Optimize => "Optimize & Repair",
        }
    }

    pub(crate) const fn tab(self) -> usize {
        match self {
            Self::Effects | Self::Lighting | Self::Fractures => 0,
            Self::Materials | Self::FaceTexture | Self::MaterialAnim => 1,
            Self::UvTools => 2,
            Self::Mesh | Self::Cutter => 3,
            Self::Lod | Self::Optimize => 4,
            Self::VehicleSetup => 5,
        }
    }
}

pub(crate) fn dff_default_collapsed() -> [bool; DFF_SECTION_COUNT] {
    let mut collapsed = [false; DFF_SECTION_COUNT];
    collapsed[DffSection::MaterialAnim as usize] = true;
    collapsed[DffSection::UvTools as usize] = true;
    collapsed[DffSection::Cutter as usize] = true;
    collapsed
}

pub(crate) const DFF_BTN_H: f32 = 34.0;
pub(crate) const DFF_SMALL_BTN_H: f32 = 30.0;
pub(crate) const DFF_SEC_HEADER_H: f32 = 32.0;
/// Vertical breathing room between stacked buttons inside a section.
pub(crate) const DFF_ROW_GAP: f32 = 9.0;
/// `draw_input_box` paints its caption *above* the box, so every numeric row
/// needs this much clear space reserved before the box itself or the caption
/// lands on top of whatever control precedes it.
pub(crate) const DFF_FIELD_LABEL_H: f32 = 19.0;
pub(crate) const DFF_FIELD_H: f32 = 30.0;
/// Height of one R/G/B/A drag bar in the material colour editor.
pub(crate) const DFF_COLOR_BAR_H: f32 = 24.0;
/// Width reserved to the right of a colour bar for its numeric readout.
pub(crate) const DFF_COLOR_VALUE_W: f32 = 44.0;
/// Width reserved to the left of a colour bar for its channel letter.
pub(crate) const DFF_COLOR_LABEL_W: f32 = 22.0;
pub(crate) const DFF_MAT_ROW_H: f32 = 40.0;
pub(crate) const DFF_2DFX_ROW_H: f32 = 28.0;
pub(crate) const DFF_LIGHT_ROW_H: f32 = 32.0;
pub(crate) const DFF_MAT_VISIBLE_MAX: usize = 7;
pub(crate) const DFF_2DFX_VISIBLE_MAX: usize = 8;
pub(super) const DFF_MESH_CATEGORY_COUNT: usize = 6;
pub(super) const DFF_MESH_CATEGORY_H: f32 = 22.0;
pub(super) const DFF_MESH_CATEGORY_TITLES: [&str; DFF_MESH_CATEGORY_COUNT] = [
    "Import & Texture",
    "Faces",
    "Vertices",
    "Normals & Shading",
    "Materials",
    "Object & Pivot",
];

pub(crate) struct DffPanelLayout {
    pub(crate) content: Rect,
    pub(crate) content_height: f32,
    pub(crate) tabs: [Rect; DFF_TAB_COUNT],
    pub(crate) headers: [Rect; DFF_SECTION_COUNT],
    pub(crate) rows_2dfx: Vec<Rect>,
    pub(crate) lighting_rows: Vec<Rect>,
    pub(crate) fracture_rows: Vec<Rect>,
    pub(crate) add_2dfx: Option<Rect>,
    pub(crate) delete_2dfx: Option<Rect>,
    pub(crate) type_2dfx: Option<Rect>,
    pub(crate) payload_2dfx: Option<Rect>,
    pub(crate) add_2dfx_corona_preset: Option<Rect>,
    pub(crate) regenerate_2dfx_coronas: Option<Rect>,
    pub(crate) generate_fractures: Option<Rect>,
    pub(crate) manual_fracture_zone: Option<Rect>,
    pub(crate) fracture_origin: Option<Rect>,
    pub(crate) clear_fractures: Option<Rect>,
    pub(crate) simulate_fractures: Option<Rect>,
    pub(crate) vehicle_frame_list: Option<Rect>,
    pub(crate) vehicle_frame_visible: usize,
    pub(crate) vehicle_convert: Option<Rect>,
    pub(crate) vehicle_validate: Option<Rect>,
    pub(crate) vehicle_validation_rows: Vec<Rect>,
    pub(crate) vehicle_add_dummy: Option<Rect>,
    pub(crate) vehicle_parent_component: Option<Rect>,
    pub(crate) vehicle_position_dummy: Option<Rect>,
    pub(crate) vehicle_generate_collision: Option<Rect>,
    pub(crate) vehicle_generate_vlo: Option<Rect>,
    pub(crate) material_list: Option<Rect>,
    pub(crate) vehicle_preview_colors: Option<[[Rect; 3]; 2]>,
    pub(crate) vehicle_preview_lights: Option<Rect>,
    pub(crate) vehicle_material_preset: Option<Rect>,
    pub(crate) material_visible: usize,
    pub(crate) select_material_faces: Option<Rect>,
    pub(crate) view_texture: Option<Rect>,
    pub(crate) rename_texture: Option<Rect>,
    pub(crate) duplicate_texture: Option<Rect>,
    pub(crate) set_material_texture_from_txd: Option<Rect>,
    pub(crate) set_material_texture_browse: Option<Rect>,
    pub(crate) new_material_for_faces: Option<Rect>,
    pub(crate) assign_material_to_faces: Option<Rect>,
    pub(crate) delete_unused_material: Option<Rect>,
    pub(crate) material_color: Option<[Rect; 4]>,
    pub(crate) material_color_presets: Option<[Rect; 9]>,
    pub(crate) material_alpha_presets: Option<[Rect; 5]>,
    pub(crate) material_color_swatch: Option<Rect>,
    pub(crate) material_surface: Option<[Rect; 3]>,
    pub(crate) collision_material: Option<Rect>,
    pub(crate) shadow_casting_toggle: Option<Rect>,
    pub(crate) shadow_casting_scope: Option<Rect>,
    pub(crate) emitter_target: Option<Rect>,
    pub(crate) emitter_toggle: Option<Rect>,
    pub(crate) emitter_source: Option<Rect>,
    pub(crate) emitter_scope: Option<Rect>,
    pub(crate) emitter_cast_mode: Option<Rect>,
    pub(crate) emitter_casts_shadow: Option<Rect>,
    pub(crate) emitter_max_grouping_size: Option<Rect>,
    pub(crate) emitter_point_up_strength: Option<Rect>,
    pub(crate) emitter_point_down_strength: Option<Rect>,
    pub(crate) emitter_point_sides_strength: Option<Rect>,
    pub(crate) emitter_day: Option<Rect>,
    pub(crate) emitter_night: Option<Rect>,
    pub(crate) emitter_inversed: Option<Rect>,
    pub(crate) emitter_strength: Option<Rect>,
    pub(crate) emitter_falloff: Option<Rect>,
    pub(crate) emitter_temperature: Option<Rect>,
    pub(crate) emitter_color: Option<[Rect; 3]>,
    pub(crate) tex_from_txd: Option<Rect>,
    pub(crate) tex_browse: Option<Rect>,
    pub(crate) anim_assign: Option<Rect>,
    pub(crate) anim_clear: Option<Rect>,
    pub(crate) anim_continuous: Option<Rect>,
    pub(crate) anim_speed: Option<[Rect; 2]>,
    pub(crate) anim_motion: Option<[Rect; 4]>,
    pub(crate) uv_nudge: Option<[Rect; 4]>,
    pub(crate) uv_scale: Option<[Rect; 2]>,
    pub(crate) uv_rotate: Option<[Rect; 2]>,
    pub(crate) uv_blend_neighbors: Option<Rect>,
    pub(crate) uv_editor_open: Option<Rect>,
    pub(crate) uv_unwrap_face: Option<Rect>,
    pub(crate) uv_unwrap_material: Option<Rect>,
    pub(crate) uv_face_aligned_unwrap: Option<Rect>,
    pub(crate) uv_box_unwrap_face: Option<Rect>,
    pub(crate) uv_box_unwrap_material: Option<Rect>,
    pub(crate) uv_cliff_unwrap_face: Option<Rect>,
    pub(crate) uv_cliff_unwrap_material: Option<Rect>,
    pub(crate) mesh_category_headers: [Option<Rect>; DFF_MESH_CATEGORY_COUNT],
    pub(crate) mesh_import_set: Option<Rect>,
    pub(crate) add_vertex: Option<Rect>,
    pub(crate) add_plane: Option<Rect>,
    pub(crate) add_cube: Option<Rect>,
    pub(crate) make_face: Option<Rect>,
    pub(crate) delete_face: Option<Rect>,
    pub(crate) delete_vertex: Option<Rect>,
    pub(crate) delete_material_faces: Option<Rect>,
    pub(crate) extrude_selection: Option<Rect>,
    pub(crate) merge_selected: Option<Rect>,
    pub(crate) merge_distance: Option<Rect>,
    pub(crate) subdivide: Option<Rect>,
    pub(crate) knife: Option<Rect>,
    pub(crate) duplicate_faces: Option<Rect>,
    pub(crate) shade_flat: Option<Rect>,
    pub(crate) shade_smooth: Option<Rect>,
    pub(crate) mark_edges_sharp: Option<Rect>,
    pub(crate) area_weighted_normals: Option<Rect>,
    pub(crate) flip_selected_faces: Option<Rect>,
    pub(crate) show_normals: Option<Rect>,
    pub(crate) duplicate_material: Option<Rect>,
    pub(crate) separate_faces: Option<Rect>,
    pub(crate) internal_component_list: Option<Rect>,
    pub(crate) internal_component_visible: usize,
    pub(crate) separate_internal_element: Option<Rect>,
    pub(crate) select_internal_element: Option<Rect>,
    pub(crate) internal_pivot_selection: Option<Rect>,
    pub(crate) internal_pivot_bounds: Option<Rect>,
    pub(crate) internal_pivot_origin: Option<Rect>,
    pub(crate) internal_pivot_rotate: Option<[Rect; 6]>,
    pub(crate) split_material_limits: Option<Rect>,
    pub(crate) pivot_to_selection: Option<Rect>,
    pub(crate) pivot_to_bounds: Option<Rect>,
    pub(crate) freeform_pivot: Option<Rect>,
    pub(crate) freeform_pivot_apply: Option<Rect>,
    pub(crate) freeform_pivot_cancel: Option<Rect>,
    pub(crate) cutter_add: Option<Rect>,
    pub(crate) cutter_apply: Option<Rect>,
    pub(crate) cutter_clear: Option<Rect>,
    pub(crate) cutter_resize: Option<[Rect; 6]>,
    pub(crate) generate_lod: Option<Rect>,
    pub(crate) optimize_dff: Option<Rect>,
    pub(crate) pair_txd: Option<Rect>,
    pub(crate) generate_collision: Rect,
    pub(crate) flip_normals: Rect,
    pub(crate) stage: Rect,
}

pub(crate) fn dff_panel_header_height(dff: &EditingDffState) -> f32 {
    if dff.normalized_warning { 182.0 } else { 144.0 }
}

pub(super) fn dff_tab_rail_rect(panel: Rect) -> Rect {
    let tab_h = 36.0;
    let gaps = (DFF_TAB_COUNT - 1) as f32 * 5.0;
    Rect::new(
        panel.x - DFF_TAB_RAIL_W - 10.0,
        panel.y + 8.0,
        DFF_TAB_RAIL_W,
        DFF_TAB_COUNT as f32 * tab_h + gaps + 16.0,
    )
}

pub(crate) fn dff_panel_layout(
    dff: &EditingDffState,
    emitter: MaterialEmitter,
    lighting_entries: usize,
) -> DffPanelLayout {
    let panel = editing_asset_rect();
    let x0 = dff_ctl_x0(panel);
    let fullw = dff_ctl_fullw(panel);
    let halfw = dff_ctl_halfw(panel);
    let x2 = dff_ctl_x2(panel);
    let thirdw = (fullw - 20.0) / 3.0;
    let header_h = dff_panel_header_height(dff);
    let footer_h = DFF_BTN_H + 24.0;
    let content = Rect::new(
        panel.x + 1.0,
        panel.y + header_h,
        panel.w - 2.0,
        (panel.h - header_h - footer_h).max(40.0),
    );
    let gap = 10.0;
    let zero = Rect::new(0.0, 0.0, 0.0, 0.0);
    let rail = dff_tab_rail_rect(panel);
    let tab_x = rail.x + 6.0;
    let tab_y = rail.y + 8.0;
    let mut tabs = [zero; DFF_TAB_COUNT];
    let mut tab_offset = 0.0;
    for tab in &mut tabs {
        let tab_h = 36.0;
        *tab = Rect::new(tab_x, tab_y + tab_offset, rail.w - 12.0, tab_h);
        tab_offset += tab_h + 5.0;
    }
    let mut layout = DffPanelLayout {
        content,
        content_height: 0.0,
        tabs,
        headers: [zero; DFF_SECTION_COUNT],
        rows_2dfx: Vec::new(),
        lighting_rows: Vec::new(),
        fracture_rows: Vec::new(),
        add_2dfx: None,
        delete_2dfx: None,
        type_2dfx: None,
        payload_2dfx: None,
        add_2dfx_corona_preset: None,
        regenerate_2dfx_coronas: None,
        generate_fractures: None,
        manual_fracture_zone: None,
        fracture_origin: None,
        clear_fractures: None,
        simulate_fractures: None,
        vehicle_frame_list: None,
        vehicle_frame_visible: 0,
        vehicle_convert: None,
        vehicle_validate: None,
        vehicle_validation_rows: Vec::new(),
        vehicle_add_dummy: None,
        vehicle_parent_component: None,
        vehicle_position_dummy: None,
        vehicle_generate_collision: None,
        vehicle_generate_vlo: None,
        material_list: None,
        vehicle_preview_colors: None,
        vehicle_preview_lights: None,
        vehicle_material_preset: None,
        material_visible: 0,
        select_material_faces: None,
        view_texture: None,
        rename_texture: None,
        duplicate_texture: None,
        set_material_texture_from_txd: None,
        set_material_texture_browse: None,
        new_material_for_faces: None,
        assign_material_to_faces: None,
        delete_unused_material: None,
        material_color: None,
        material_color_presets: None,
        material_alpha_presets: None,
        material_color_swatch: None,
        material_surface: None,
        collision_material: None,
        shadow_casting_toggle: None,
        shadow_casting_scope: None,
        emitter_target: None,
        emitter_toggle: None,
        emitter_source: None,
        emitter_scope: None,
        emitter_cast_mode: None,
        emitter_casts_shadow: None,
        emitter_max_grouping_size: None,
        emitter_point_up_strength: None,
        emitter_point_down_strength: None,
        emitter_point_sides_strength: None,
        emitter_day: None,
        emitter_night: None,
        emitter_inversed: None,
        emitter_strength: None,
        emitter_falloff: None,
        emitter_temperature: None,
        emitter_color: None,
        tex_from_txd: None,
        tex_browse: None,
        anim_assign: None,
        anim_clear: None,
        anim_continuous: None,
        anim_speed: None,
        anim_motion: None,
        uv_nudge: None,
        uv_scale: None,
        uv_rotate: None,
        uv_blend_neighbors: None,
        uv_editor_open: None,
        uv_unwrap_face: None,
        uv_unwrap_material: None,
        uv_face_aligned_unwrap: None,
        uv_box_unwrap_face: None,
        uv_box_unwrap_material: None,
        uv_cliff_unwrap_face: None,
        uv_cliff_unwrap_material: None,
        mesh_category_headers: [None; DFF_MESH_CATEGORY_COUNT],
        mesh_import_set: None,
        add_vertex: None,
        add_plane: None,
        add_cube: None,
        make_face: None,
        delete_face: None,
        delete_vertex: None,
        delete_material_faces: None,
        extrude_selection: None,
        merge_selected: None,
        merge_distance: None,
        subdivide: None,
        knife: None,
        duplicate_faces: None,
        shade_flat: None,
        shade_smooth: None,
        mark_edges_sharp: None,
        area_weighted_normals: None,
        flip_selected_faces: None,
        show_normals: None,
        duplicate_material: None,
        separate_faces: None,
        internal_component_list: None,
        internal_component_visible: 0,
        separate_internal_element: None,
        select_internal_element: None,
        internal_pivot_selection: None,
        internal_pivot_bounds: None,
        internal_pivot_origin: None,
        internal_pivot_rotate: None,
        split_material_limits: None,
        pivot_to_selection: None,
        pivot_to_bounds: None,
        freeform_pivot: None,
        freeform_pivot_apply: None,
        freeform_pivot_cancel: None,
        cutter_add: None,
        cutter_apply: None,
        cutter_clear: None,
        cutter_resize: None,
        generate_lod: None,
        optimize_dff: None,
        pair_txd: None,
        generate_collision: Rect::new(x0, panel.y + panel.h - DFF_BTN_H - 12.0, thirdw, DFF_BTN_H),
        flip_normals: Rect::new(
            x0 + thirdw + 10.0,
            panel.y + panel.h - DFF_BTN_H - 12.0,
            thirdw,
            DFF_BTN_H,
        ),
        stage: Rect::new(
            x0 + (thirdw + 10.0) * 2.0,
            panel.y + panel.h - DFF_BTN_H - 12.0,
            thirdw,
            DFF_BTN_H,
        ),
    };
    let mut y = content.y + 4.0 - dff.panel_scroll;
    for section in DFF_SECTIONS {
        let idx = section as usize;
        if section.tab() != dff.panel_tab.min(DFF_TAB_COUNT - 1) {
            continue;
        }
        layout.headers[idx] = Rect::new(x0, y, fullw, DFF_SEC_HEADER_H);
        y += DFF_SEC_HEADER_H + 6.0;
        if dff.panel_collapsed[idx] {
            y += gap - 6.0;
            continue;
        }
        match section {
            DffSection::Effects => {
                let count = dff.raw.effects_2dfx.len().min(DFF_2DFX_VISIBLE_MAX);
                for _ in 0..count {
                    layout
                        .rows_2dfx
                        .push(Rect::new(x0, y, fullw, DFF_2DFX_ROW_H - 3.0));
                    y += DFF_2DFX_ROW_H;
                }
                if count > 0 {
                    y += 4.0;
                }
                layout.add_2dfx = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                if dff.selected_2dfx.is_some() {
                    layout.delete_2dfx = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                    y += DFF_BTN_H + 6.0;
                    layout.type_2dfx = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                    layout.payload_2dfx = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                }
                y += DFF_BTN_H + 6.0;
                layout.add_2dfx_corona_preset = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.regenerate_2dfx_coronas = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::Lighting => {
                for _ in 0..lighting_entries {
                    layout
                        .lighting_rows
                        .push(Rect::new(x0, y, fullw, DFF_LIGHT_ROW_H - 3.0));
                    y += DFF_LIGHT_ROW_H;
                }
                if lighting_entries == 0 {
                    y += 24.0;
                } else {
                    y += 4.0;
                }
            }
            DffSection::Fractures => {
                let zone_count = fracture_component_for_dff(dff)
                    .ok()
                    .and_then(|index| dff.raw.components.get(index))
                    .and_then(|component| component.breakable.as_ref())
                    .map(|breakable| breakable.groups.len())
                    .unwrap_or(0);
                for _ in 0..zone_count {
                    layout
                        .fracture_rows
                        .push(Rect::new(x0, y, fullw, DFF_LIGHT_ROW_H - 3.0));
                    y += DFF_LIGHT_ROW_H;
                }
                if zone_count > 0 {
                    y += 4.0;
                } else {
                    y += 24.0;
                }
                layout.generate_fractures = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.manual_fracture_zone = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.fracture_origin = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.clear_fractures = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.simulate_fractures = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::VehicleSetup => {
                if !dff_looks_like_vehicle(&dff.raw) {
                    layout.vehicle_convert = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + gap;
                    continue;
                }
                layout.vehicle_validate = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                for _ in vehicle_validation_issues(&dff.raw).iter().take(8) {
                    layout
                        .vehicle_validation_rows
                        .push(Rect::new(x0, y, fullw, DFF_LIGHT_ROW_H));
                    y += DFF_LIGHT_ROW_H;
                }
                y += DFF_ROW_GAP;
                let visible = dff.raw.frames.len().max(1).min(8);
                layout.vehicle_frame_visible = visible;
                layout.vehicle_frame_list =
                    Some(Rect::new(x0, y, fullw, visible as f32 * DFF_LIGHT_ROW_H));
                y += visible as f32 * DFF_LIGHT_ROW_H + DFF_ROW_GAP;
                layout.vehicle_add_dummy = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.vehicle_parent_component = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.vehicle_position_dummy = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.vehicle_generate_collision = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.vehicle_generate_vlo = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                let mut colors = [[zero; 3]; 2];
                for slot in 0..2 {
                    y += DFF_FIELD_LABEL_H;
                    for channel in 0..3 {
                        colors[slot][channel] = Rect::new(x0, y, fullw, DFF_COLOR_BAR_H);
                        y += DFF_COLOR_BAR_H + 7.0;
                    }
                    y += 5.0;
                }
                layout.vehicle_preview_colors = Some(colors);
                layout.vehicle_preview_lights = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.vehicle_material_preset = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::Materials => {
                let total = dff_material_slot_count(&dff.raw);
                let visible = total.min(DFF_MAT_VISIBLE_MAX);
                layout.material_visible = visible;
                layout.material_list =
                    Some(Rect::new(x0, y, fullw, visible as f32 * DFF_MAT_ROW_H));
                y += visible as f32 * DFF_MAT_ROW_H + 6.0;
                layout.select_material_faces = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.view_texture = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.rename_texture = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.duplicate_texture = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.set_material_texture_from_txd = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.set_material_texture_browse = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.new_material_for_faces = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.assign_material_to_faces = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.delete_unused_material = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                // "Color" caption, then the four RGBA drag bars.
                y += DFF_BTN_H + 20.0 + DFF_FIELD_LABEL_H;
                let bar_x = x0 + DFF_COLOR_LABEL_W;
                let bar_w = (fullw - DFF_COLOR_LABEL_W - DFF_COLOR_VALUE_W).max(80.0);
                let mut color = [zero; 4];
                for rect in &mut color {
                    *rect = Rect::new(bar_x, y, bar_w, DFF_COLOR_BAR_H);
                    y += DFF_COLOR_BAR_H + 10.0;
                }
                layout.material_color = Some(color);
                y += 6.0;
                layout.material_color_swatch = Some(Rect::new(x0, y, 44.0, 58.0));
                let preset_x = x0 + 54.0;
                let preset_w = (fullw - 54.0 - 8.0 * 4.0) / 9.0;
                let mut color_presets = [zero; 9];
                for (idx, rect) in color_presets.iter_mut().enumerate() {
                    *rect = Rect::new(preset_x + idx as f32 * (preset_w + 4.0), y, preset_w, 24.0);
                }
                layout.material_color_presets = Some(color_presets);
                let alpha_w = (fullw - 54.0 - 4.0 * 4.0) / 5.0;
                let mut alpha_presets = [zero; 5];
                for (idx, rect) in alpha_presets.iter_mut().enumerate() {
                    *rect = Rect::new(
                        preset_x + idx as f32 * (alpha_w + 4.0),
                        y + 34.0,
                        alpha_w,
                        24.0,
                    );
                }
                layout.material_alpha_presets = Some(alpha_presets);
                y += 58.0 + gap;
                let mut surface = [zero; 3];
                for rect in &mut surface {
                    y += DFF_FIELD_LABEL_H;
                    *rect = Rect::new(x0, y, fullw, DFF_FIELD_H);
                    y += DFF_FIELD_H + DFF_ROW_GAP;
                }
                layout.material_surface = Some(surface);
                y += 4.0;
                layout.collision_material = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.shadow_casting_toggle = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                if !dff_has_selected_faces(dff) {
                    layout.shadow_casting_scope = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                }
                if dff_has_selected_faces(dff) {
                    layout.emitter_target = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                }
                layout.emitter_toggle = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
                if emitter.enabled {
                    layout.emitter_source = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                    if !selected_dff_faces_are_emitter_target(dff) {
                        layout.emitter_scope = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                        y += DFF_BTN_H + DFF_ROW_GAP;
                    }
                    layout.emitter_cast_mode = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                    if emitter.cast_mode == MaterialEmitterCastMode::Point {
                        for slot in [
                            &mut layout.emitter_max_grouping_size,
                            &mut layout.emitter_point_up_strength,
                            &mut layout.emitter_point_down_strength,
                            &mut layout.emitter_point_sides_strength,
                        ] {
                            y += DFF_FIELD_LABEL_H;
                            *slot = Some(Rect::new(x0, y, fullw, DFF_FIELD_H));
                            y += DFF_FIELD_H + DFF_ROW_GAP;
                        }
                    } else {
                        layout.emitter_casts_shadow = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                        y += DFF_BTN_H + DFF_ROW_GAP;
                    }
                    layout.emitter_day = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                    layout.emitter_night = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                    layout.emitter_inversed = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + DFF_ROW_GAP;
                    for slot in [&mut layout.emitter_strength, &mut layout.emitter_falloff] {
                        y += DFF_FIELD_LABEL_H;
                        *slot = Some(Rect::new(x0, y, fullw, DFF_FIELD_H));
                        y += DFF_FIELD_H + DFF_ROW_GAP;
                    }
                    if emitter.use_temperature {
                        y += DFF_FIELD_LABEL_H;
                        layout.emitter_temperature = Some(Rect::new(x0, y, fullw, DFF_FIELD_H));
                        y += DFF_FIELD_H + DFF_ROW_GAP;
                    } else if !emitter.use_material_color {
                        let mut color = [zero; 3];
                        for rect in &mut color {
                            *rect = Rect::new(x0 + 28.0, y, fullw - 28.0, 24.0);
                            y += 24.0 + 9.0;
                        }
                        layout.emitter_color = Some(color);
                        y += 2.0;
                    }
                }
            }
            DffSection::FaceTexture => {
                layout.tex_from_txd = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.tex_browse = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::MaterialAnim => {
                layout.anim_assign = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.anim_clear = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.anim_continuous = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.anim_speed = Some([
                    Rect::new(x0, y, halfw, DFF_SMALL_BTN_H),
                    Rect::new(x2, y, halfw, DFF_SMALL_BTN_H),
                ]);
                y += DFF_SMALL_BTN_H + 6.0;
                let bw = ((fullw - 18.0) / 4.0).min(64.0);
                let mut motion = [zero; 4];
                for (i, slot) in motion.iter_mut().enumerate() {
                    *slot = Rect::new(x0 + i as f32 * (bw + 6.0), y, bw, DFF_SMALL_BTN_H);
                }
                layout.anim_motion = Some(motion);
                y += DFF_SMALL_BTN_H + gap;
            }
            DffSection::UvTools => {
                layout.uv_editor_open = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                let bw = ((fullw - 18.0) / 4.0).min(64.0);
                let mut nudge = [zero; 4];
                for (i, slot) in nudge.iter_mut().enumerate() {
                    *slot = Rect::new(x0 + i as f32 * (bw + 6.0), y, bw, DFF_SMALL_BTN_H);
                }
                layout.uv_nudge = Some(nudge);
                y += DFF_SMALL_BTN_H + 6.0;
                layout.uv_scale = Some([
                    Rect::new(x0, y, halfw, DFF_BTN_H),
                    Rect::new(x2, y, halfw, DFF_BTN_H),
                ]);
                y += DFF_BTN_H + 6.0;
                layout.uv_rotate = Some([
                    Rect::new(x0, y, halfw, DFF_BTN_H),
                    Rect::new(x2, y, halfw, DFF_BTN_H),
                ]);
                y += DFF_BTN_H + 6.0;
                layout.uv_blend_neighbors = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.uv_unwrap_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.uv_unwrap_material = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.uv_face_aligned_unwrap = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.uv_box_unwrap_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.uv_box_unwrap_material = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.uv_cliff_unwrap_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.uv_cliff_unwrap_material = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::Mesh => {
                let category = |layout: &mut DffPanelLayout, index: usize, y: &mut f32| {
                    layout.mesh_category_headers[index] =
                        Some(Rect::new(x0, *y, fullw, DFF_MESH_CATEGORY_H));
                    *y += DFF_MESH_CATEGORY_H + 4.0;
                };

                category(&mut layout, 0, &mut y);
                layout.mesh_import_set = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;

                category(&mut layout, 1, &mut y);
                layout.make_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.delete_face = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.extrude_selection = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.subdivide = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.knife = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;
                layout.duplicate_faces = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;

                category(&mut layout, 2, &mut y);
                layout.add_vertex = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.add_plane = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.add_cube = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.delete_vertex = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.merge_selected = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.merge_distance = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;

                category(&mut layout, 3, &mut y);
                layout.shade_flat = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.shade_smooth = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.mark_edges_sharp = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.area_weighted_normals = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.flip_selected_faces = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.show_normals = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;

                category(&mut layout, 4, &mut y);
                layout.duplicate_material = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.delete_material_faces = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 9.0;

                category(&mut layout, 5, &mut y);
                let visible = dff.raw.components.len().max(1).min(6);
                layout.internal_component_visible = visible;
                layout.internal_component_list =
                    Some(Rect::new(x0, y, fullw, visible as f32 * DFF_LIGHT_ROW_H));
                y += visible as f32 * DFF_LIGHT_ROW_H + 6.0;
                layout.select_internal_element = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.separate_internal_element = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.internal_pivot_selection = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.internal_pivot_bounds = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.internal_pivot_origin = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                let rotate_w = (fullw - 5.0 * 6.0) / 6.0;
                let mut rotate = [zero; 6];
                for (index, rect) in rotate.iter_mut().enumerate() {
                    *rect = Rect::new(
                        x0 + index as f32 * (rotate_w + 6.0),
                        y,
                        rotate_w,
                        DFF_SMALL_BTN_H,
                    );
                }
                layout.internal_pivot_rotate = Some(rotate);
                y += DFF_SMALL_BTN_H + 9.0;
                layout.separate_faces = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.split_material_limits = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.pivot_to_selection = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.pivot_to_bounds = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                if dff.freeform_pivot.is_some() {
                    layout.freeform_pivot_apply = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                    layout.freeform_pivot_cancel = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                } else {
                    layout.freeform_pivot = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                }
                y += DFF_BTN_H + gap;
            }
            DffSection::Cutter => {
                layout.cutter_add = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.cutter_clear = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                let bw = (fullw - 30.0) / 6.0;
                let mut resize = [zero; 6];
                for (i, slot) in resize.iter_mut().enumerate() {
                    *slot = Rect::new(x0 + i as f32 * (bw + 6.0), y, bw, DFF_SMALL_BTN_H);
                }
                layout.cutter_resize = Some(resize);
                y += DFF_SMALL_BTN_H + 6.0;
                layout.cutter_apply = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::Lod => {
                layout.generate_lod = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
            DffSection::Optimize => {
                layout.optimize_dff = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + DFF_ROW_GAP;
                layout.pair_txd = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
        }
    }
    // `y` includes the scroll translation, so compensate for it here. The
    // scroll range must describe the full unscrolled content, not shrink as
    // the user moves down the panel.
    layout.content_height = (y + dff.panel_scroll) - (content.y + 4.0) + 8.0;
    layout
}

pub(crate) fn dff_panel_max_scroll(layout: &DffPanelLayout) -> f32 {
    (layout.content_height - layout.content.h).max(0.0)
}

pub(crate) fn editing_dff_2dfx_type_picker_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + 18.0, right.y + 148.0, right.w - 36.0, 318.0)
}

pub(crate) fn editing_dff_2dfx_type_picker_search_rect() -> Rect {
    let popup = editing_dff_2dfx_type_picker_rect();
    Rect::new(popup.x + 12.0, popup.y + 48.0, popup.w - 24.0, 30.0)
}

pub(crate) fn editing_dff_2dfx_type_picker_close_rect() -> Rect {
    let popup = editing_dff_2dfx_type_picker_rect();
    Rect::new(popup.x + popup.w - 82.0, popup.y + 12.0, 68.0, 28.0)
}

pub(crate) fn editing_dff_2dfx_type_picker_list_rect() -> Rect {
    let popup = editing_dff_2dfx_type_picker_rect();
    Rect::new(
        popup.x + 12.0,
        popup.y + 88.0,
        popup.w - 24.0,
        popup.h - 100.0,
    )
}

pub(crate) fn editing_dff_2dfx_corona_preset_picker_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + 18.0, right.y + 104.0, right.w - 36.0, 500.0)
}

pub(crate) fn editing_dff_2dfx_corona_preset_close_rect() -> Rect {
    let popup = editing_dff_2dfx_corona_preset_picker_rect();
    Rect::new(popup.x + popup.w - 82.0, popup.y + 12.0, 68.0, 28.0)
}

pub(crate) fn editing_dff_2dfx_corona_preset_list_rect() -> Rect {
    let popup = editing_dff_2dfx_corona_preset_picker_rect();
    Rect::new(
        popup.x + 12.0,
        popup.y + 58.0,
        popup.w - 24.0,
        popup.h - 70.0,
    )
}

pub(crate) fn editing_dff_2dfx_payload_editor_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + 18.0, right.y + 120.0, right.w - 36.0, 430.0)
}

pub(crate) fn editing_dff_2dfx_payload_close_rect() -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(popup.x + popup.w - 82.0, popup.y + 12.0, 68.0, 28.0)
}

pub(crate) fn editing_dff_2dfx_payload_apply_rect() -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(popup.x + 12.0, popup.y + popup.h - 40.0, 116.0, 28.0)
}

pub(crate) fn editing_dff_2dfx_payload_text_rect() -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(
        popup.x + 12.0,
        popup.y + 132.0,
        popup.w - 24.0,
        popup.h - 204.0,
    )
}

pub(crate) fn editing_dff_2dfx_light_color_bar_rect(channel: usize) -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(
        popup.x + 58.0,
        popup.y + 62.0 + channel as f32 * 22.0,
        popup.w - 164.0,
        15.0,
    )
}

pub(crate) fn editing_dff_2dfx_light_color_swatch_rect() -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(popup.x + popup.w - 82.0, popup.y + 62.0, 46.0, 59.0)
}

pub(crate) fn editing_dff_2dfx_particle_picker_rect() -> Rect {
    let popup = editing_dff_2dfx_payload_editor_rect();
    Rect::new(
        popup.x + 12.0,
        popup.y + popup.h - 180.0,
        popup.w - 24.0,
        134.0,
    )
}

pub(crate) fn editing_select_vertex_mode_rect() -> Rect {
    let panel = editing_panel_rect();
    let btn_w = 92.0;
    let gap = 10.0;
    let total = btn_w * 3.0 + gap * 2.0;
    let start_x = panel.x + (panel.w - total) * 0.5;
    Rect::new(start_x, panel.y + 4.0, btn_w, 28.0)
}

pub(crate) fn editing_select_edge_mode_rect() -> Rect {
    let vertex = editing_select_vertex_mode_rect();
    Rect::new(vertex.x + vertex.w + 10.0, vertex.y, vertex.w, vertex.h)
}

pub(crate) fn editing_select_face_mode_rect() -> Rect {
    let edge = editing_select_edge_mode_rect();
    Rect::new(edge.x + edge.w + 10.0, edge.y, edge.w, edge.h)
}

pub(crate) fn editing_dff_uv_anim_picker_rect() -> Rect {
    let right = editing_asset_rect();
    Rect::new(right.x + 18.0, right.y + 148.0, right.w - 36.0, 320.0)
}

pub(crate) fn editing_dff_uv_anim_picker_search_rect() -> Rect {
    let popup = editing_dff_uv_anim_picker_rect();
    Rect::new(popup.x + 12.0, popup.y + 48.0, popup.w - 24.0, 30.0)
}

pub(crate) fn editing_dff_uv_anim_picker_close_rect() -> Rect {
    let popup = editing_dff_uv_anim_picker_rect();
    Rect::new(popup.x + popup.w - 82.0, popup.y + 12.0, 68.0, 28.0)
}

pub(crate) fn editing_dff_uv_anim_picker_apply_rect() -> Rect {
    let popup = editing_dff_uv_anim_picker_rect();
    Rect::new(popup.x + 12.0, popup.y + popup.h - 40.0, 130.0, 28.0)
}

pub(crate) fn editing_dff_uv_anim_picker_gif_rect() -> Rect {
    let popup = editing_dff_uv_anim_picker_rect();
    Rect::new(popup.x + 150.0, popup.y + popup.h - 40.0, 150.0, 28.0)
}

pub(crate) fn editing_dff_uv_anim_picker_list_rect() -> Rect {
    let popup = editing_dff_uv_anim_picker_rect();
    Rect::new(
        popup.x + 12.0,
        popup.y + 88.0,
        popup.w - 24.0,
        popup.h - 140.0,
    )
}

pub(crate) fn editing_dff_texture_picker_rect() -> Rect {
    let right = editing_asset_rect();
    let w = right.w - 28.0;
    let h = (right.h - 120.0).max(160.0);
    Rect::new(right.x + 14.0, right.y + 60.0, w, h)
}

pub(crate) fn editing_dff_texture_picker_close_rect() -> Rect {
    let popup = editing_dff_texture_picker_rect();
    Rect::new(popup.x + popup.w - 84.0, popup.y + 8.0, 76.0, 26.0)
}

pub(crate) fn editing_dff_texture_picker_search_rect() -> Rect {
    let popup = editing_dff_texture_picker_rect();
    Rect::new(popup.x + 8.0, popup.y + 44.0, popup.w - 142.0, 28.0)
}

pub(crate) fn editing_dff_texture_picker_category_rect() -> Rect {
    let popup = editing_dff_texture_picker_rect();
    Rect::new(popup.x + popup.w - 126.0, popup.y + 44.0, 118.0, 28.0)
}

pub(crate) const DFF_TEXTURE_PICKER_ROW_H: f32 = 30.0;

pub(crate) fn editing_dff_texture_picker_list_rect() -> Rect {
    let popup = editing_dff_texture_picker_rect();
    Rect::new(
        popup.x + 8.0,
        popup.y + 80.0,
        popup.w - 16.0,
        popup.h - 88.0,
    )
}

pub(crate) const COL_SECTION_COUNT: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColSection {
    Primitives = 0,
    Faces = 1,
    Surface = 2,
    Vertex = 3,
    Mesh = 4,
}

pub(crate) const COL_SECTIONS: [ColSection; COL_SECTION_COUNT] = [
    ColSection::Primitives,
    ColSection::Faces,
    ColSection::Surface,
    ColSection::Vertex,
    ColSection::Mesh,
];

impl ColSection {
    pub(crate) fn title(self) -> &'static str {
        match self {
            ColSection::Primitives => "Primitives",
            ColSection::Faces => "Faces",
            ColSection::Surface => "Surface",
            ColSection::Vertex => "Vertex",
            ColSection::Mesh => "Mesh Tools",
        }
    }
}

pub(crate) fn col_default_collapsed() -> [bool; COL_SECTION_COUNT] {
    [false; COL_SECTION_COUNT]
}

pub(crate) const COL_FACE_ROW_H: f32 = 28.0;
pub(crate) const COL_PRIM_ROW_H: f32 = 28.0;
pub(crate) const COL_FACE_VISIBLE_MAX: usize = 12;
pub(crate) const COL_PRIM_VISIBLE_MAX: usize = 6;

pub(crate) struct ColPanelLayout {
    pub(crate) content: Rect,
    pub(crate) content_height: f32,
    pub(crate) headers: [Rect; COL_SECTION_COUNT],
    pub(crate) primitive_list: Option<Rect>,
    pub(crate) primitive_rows: Vec<Rect>,
    pub(crate) primitive_visible: usize,
    pub(crate) add_sphere: Option<Rect>,
    pub(crate) add_box: Option<Rect>,
    pub(crate) fit_box_to_object: Option<Rect>,
    pub(crate) add_capsule: Option<Rect>,
    pub(crate) duplicate_primitive: Option<Rect>,
    pub(crate) box_pick_toggle: Option<Rect>,
    pub(crate) capsule_edges_toggle: Option<Rect>,
    pub(crate) face_list: Option<Rect>,
    pub(crate) face_visible: usize,
    pub(crate) material: Option<Rect>,
    pub(crate) light: Option<Rect>,
    pub(crate) select_same_material: Option<Rect>,
    pub(crate) prim_size: Option<[Rect; 3]>,
    pub(crate) prim_rotation: Option<[Rect; 3]>,
    pub(crate) vertex: Option<[Rect; 3]>,
    pub(crate) delete_face: Option<Rect>,
    pub(crate) make_face: Option<Rect>,
    pub(crate) flip_face: Option<Rect>,
    pub(crate) merge_distance: Option<Rect>,
    pub(crate) optimize: Option<Rect>,
    pub(crate) cleanup: Option<Rect>,
    pub(crate) validate: Option<Rect>,
    pub(crate) stage: Rect,
}

pub(crate) const COL_PANEL_HEADER_H: f32 = 226.0;

pub(super) fn editing_col_header_action_rect(slot: usize) -> Rect {
    let right = editing_asset_rect();
    let gap = 7.0;
    let width = (right.w - 32.0 - gap * 4.0) / 5.0;
    Rect::new(
        right.x + 16.0 + slot as f32 * (width + gap),
        right.y + 150.0,
        width,
        26.0,
    )
}

pub(crate) fn editing_col_overlay_toggle_rect() -> Rect {
    editing_col_header_action_rect(0)
}

pub(crate) fn editing_col_overlay_pick_rect() -> Rect {
    editing_col_header_action_rect(1)
}

pub(crate) fn editing_col_overlay_match_rect() -> Rect {
    editing_col_header_action_rect(2)
}

pub(crate) fn editing_col_overlay_clear_rect() -> Rect {
    editing_col_header_action_rect(3)
}

pub(crate) fn editing_col_safe_rect() -> Rect {
    editing_col_header_action_rect(4)
}

pub(crate) fn editing_col_generation_preset_rect() -> Rect {
    let right = editing_asset_rect();
    let gap = 7.0;
    let width = (right.w - 32.0 - gap * 2.0) / 3.0;
    Rect::new(right.x + 16.0, right.y + 182.0, width, 26.0)
}

pub(crate) fn editing_col_shadow_layer_rect() -> Rect {
    let right = editing_asset_rect();
    let gap = 7.0;
    let width = (right.w - 32.0 - gap * 2.0) / 3.0;
    Rect::new(right.x + 16.0 + width + gap, right.y + 182.0, width, 26.0)
}

pub(crate) fn editing_col_generate_shadow_rect() -> Rect {
    let right = editing_asset_rect();
    let layer = editing_col_shadow_layer_rect();
    Rect::new(
        layer.x + layer.w + 7.0,
        layer.y,
        right.x + right.w - 16.0 - layer.x - layer.w - 7.0,
        layer.h,
    )
}

pub(super) fn col_primitive_selections(col: &EditingColState) -> Vec<CollisionPrimitiveSelection> {
    let capsule_spheres = col
        .capsules
        .iter()
        .flat_map(|capsule| capsule.sphere_indices)
        .collect::<BTreeSet<_>>();
    let mut selections = col
        .mesh
        .spheres
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            (!capsule_spheres.contains(&index)).then_some(CollisionPrimitiveSelection {
                kind: CollisionPrimitiveKind::Sphere,
                index,
            })
        })
        .collect::<Vec<_>>();
    selections.extend(col.mesh.boxes.iter().enumerate().map(|(index, _)| {
        CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Box,
            index,
        }
    }));
    selections.extend(col.cuboids.iter().enumerate().map(|(index, _)| {
        CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Cuboid,
            index,
        }
    }));
    selections.extend(col.capsules.iter().enumerate().map(|(index, _)| {
        CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Capsule,
            index,
        }
    }));
    selections
}

pub(super) fn col_generated_primitive_for_face(
    col: &EditingColState,
    face: usize,
) -> Option<CollisionPrimitiveSelection> {
    if col.editing_shadow {
        return None;
    }
    if let Some(index) = col.capsules.iter().position(|capsule| {
        face >= capsule.face_start && face < capsule.face_start + capsule.face_count
    }) {
        return Some(CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Capsule,
            index,
        });
    }
    col.cuboids
        .iter()
        .position(|cuboid| {
            face >= cuboid.face_start && face < cuboid.face_start + cuboid.face_count
        })
        .map(|index| CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Cuboid,
            index,
        })
}

pub(super) fn col_generated_primitive_for_vertex(
    col: &EditingColState,
    vertex: usize,
) -> Option<CollisionPrimitiveSelection> {
    if col.editing_shadow {
        return None;
    }
    if let Some(index) = col.capsules.iter().position(|capsule| {
        vertex >= capsule.vertex_start && vertex < capsule.vertex_start + capsule.vertex_count
    }) {
        return Some(CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Capsule,
            index,
        });
    }
    col.cuboids
        .iter()
        .position(|cuboid| {
            vertex >= cuboid.vertex_start && vertex < cuboid.vertex_start + cuboid.vertex_count
        })
        .map(|index| CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Cuboid,
            index,
        })
}

pub(super) fn col_vertices_touch_generated_primitive(
    col: &EditingColState,
    vertices: impl IntoIterator<Item = usize>,
) -> bool {
    vertices
        .into_iter()
        .any(|vertex| col_generated_primitive_for_vertex(col, vertex).is_some())
}

pub(super) fn col_faces_touch_generated_primitive(
    col: &EditingColState,
    faces: impl IntoIterator<Item = usize>,
) -> bool {
    faces
        .into_iter()
        .any(|face| col_generated_primitive_for_face(col, face).is_some())
}

pub(super) fn col_regular_topology_has_editable_primitives(col: &EditingColState) -> bool {
    !col.editing_shadow && (!col.capsules.is_empty() || !col.cuboids.is_empty())
}

pub(super) fn refresh_editing_col_bounds(col: &mut EditingColState) {
    let has_regular_geometry = !col.mesh.vertices.is_empty()
        || !col.mesh.faces.is_empty()
        || !col.mesh.spheres.is_empty()
        || !col.mesh.boxes.is_empty();
    if !col.editing_shadow && !has_regular_geometry {
        // A bounds-only COL has no geometry from which to recompute bounds.
        // Retain the broad-phase volume parsed from its model header.
        return;
    }
    col.mesh.bounds = if col.editing_shadow {
        bounds_from_vertices(&col.mesh.vertices)
    } else {
        collision_mesh_bounds(&col.mesh.vertices, &col.mesh.spheres, &col.mesh.boxes)
    };
}

pub(crate) fn col_panel_layout(col: &EditingColState) -> ColPanelLayout {
    let panel = editing_asset_rect();
    let x0 = dff_ctl_x0(panel);
    let fullw = dff_ctl_fullw(panel);
    let halfw = dff_ctl_halfw(panel);
    let x2 = dff_ctl_x2(panel);
    let footer_h = DFF_BTN_H + 24.0;
    let content = Rect::new(
        panel.x + 1.0,
        panel.y + COL_PANEL_HEADER_H,
        panel.w - 2.0,
        (panel.h - COL_PANEL_HEADER_H - footer_h).max(40.0),
    );
    let gap = 10.0;
    let label_gap = 22.0;
    let input_h = 30.0;
    let zero = Rect::new(0.0, 0.0, 0.0, 0.0);
    let mut layout = ColPanelLayout {
        content,
        content_height: 0.0,
        headers: [zero; COL_SECTION_COUNT],
        primitive_list: None,
        primitive_rows: Vec::new(),
        primitive_visible: 0,
        add_sphere: None,
        add_box: None,
        fit_box_to_object: None,
        add_capsule: None,
        duplicate_primitive: None,
        box_pick_toggle: None,
        capsule_edges_toggle: None,
        face_list: None,
        face_visible: 0,
        material: None,
        light: None,
        select_same_material: None,
        prim_size: None,
        prim_rotation: None,
        vertex: None,
        delete_face: None,
        make_face: None,
        flip_face: None,
        merge_distance: None,
        optimize: None,
        cleanup: None,
        validate: None,
        stage: Rect::new(x0, panel.y + panel.h - DFF_BTN_H - 12.0, fullw, DFF_BTN_H),
    };
    let mut y = content.y + 4.0 - col.panel_scroll;
    for section in COL_SECTIONS {
        let idx = section as usize;
        layout.headers[idx] = Rect::new(x0, y, fullw, DFF_SEC_HEADER_H);
        y += DFF_SEC_HEADER_H + 6.0;
        if col.panel_collapsed[idx] {
            y += gap - 6.0;
            continue;
        }
        match section {
            ColSection::Primitives => {
                if col.editing_shadow {
                    y += gap;
                    continue;
                }
                let total = col_primitive_selections(col).len();
                let count = total.min(COL_PRIM_VISIBLE_MAX);
                layout.primitive_visible = count;
                if count > 0 {
                    layout.primitive_list =
                        Some(Rect::new(x0, y, fullw, count as f32 * COL_PRIM_ROW_H));
                }
                for _ in 0..count {
                    layout
                        .primitive_rows
                        .push(Rect::new(x0, y, fullw, COL_PRIM_ROW_H - 3.0));
                    y += COL_PRIM_ROW_H;
                }
                if count > 0 {
                    y += 4.0;
                }
                layout.add_sphere = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.add_box = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.add_capsule = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.fit_box_to_object = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.duplicate_primitive = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                if col
                    .selected_primitive
                    .is_some_and(|selected| selected.kind == CollisionPrimitiveKind::Capsule)
                {
                    layout.capsule_edges_toggle = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                } else {
                    layout.box_pick_toggle = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                }
                y += DFF_BTN_H + gap;
            }
            ColSection::Faces => {
                let total = col.mesh.faces.len().max(1);
                let visible = total.min(COL_FACE_VISIBLE_MAX);
                layout.face_visible = visible;
                layout.face_list = Some(Rect::new(x0, y, fullw, visible as f32 * COL_FACE_ROW_H));
                y += visible as f32 * COL_FACE_ROW_H + gap;
            }
            ColSection::Surface => {
                y += label_gap;
                layout.material = Some(Rect::new(x0, y, halfw, input_h));
                layout.light = Some(Rect::new(x2, y, halfw, input_h));
                y += input_h + 6.0;
                if col.selected_primitive.is_none()
                    && col.selected_face < col.mesh.faces.len()
                    && matches!(
                        col.select_mode,
                        EditingSelectMode::Vertex | EditingSelectMode::Face
                    )
                {
                    layout.select_same_material = Some(Rect::new(x0, y, fullw, DFF_BTN_H));
                    y += DFF_BTN_H + 6.0;
                }
                if col.selected_primitive.is_some() {
                    y += label_gap;
                    let w = (fullw - 20.0) / 3.0;
                    let mut size = [zero; 3];
                    for (i, slot) in size.iter_mut().enumerate() {
                        *slot = Rect::new(x0 + i as f32 * (w + 10.0), y, w, input_h);
                    }
                    layout.prim_size = Some(size);
                    y += input_h + 6.0;
                    if col.selected_primitive.is_some_and(|selected| {
                        matches!(
                            selected.kind,
                            CollisionPrimitiveKind::Box | CollisionPrimitiveKind::Cuboid
                        )
                    }) {
                        y += label_gap;
                        let mut rotation = [zero; 3];
                        for (i, slot) in rotation.iter_mut().enumerate() {
                            *slot = Rect::new(x0 + i as f32 * (w + 10.0), y, w, input_h);
                        }
                        layout.prim_rotation = Some(rotation);
                        y += input_h + 6.0;
                    }
                }
                y += gap - 6.0;
            }
            ColSection::Vertex => {
                y += label_gap;
                let w = (fullw - 20.0) / 3.0;
                let mut vertex = [zero; 3];
                for (i, slot) in vertex.iter_mut().enumerate() {
                    *slot = Rect::new(x0 + i as f32 * (w + 10.0), y, w, input_h);
                }
                layout.vertex = Some(vertex);
                y += input_h + gap;
            }
            ColSection::Mesh => {
                layout.delete_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.make_face = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                layout.flip_face = Some(Rect::new(x0, y, halfw, DFF_BTN_H));
                layout.merge_distance = Some(Rect::new(x2, y, halfw, DFF_BTN_H));
                y += DFF_BTN_H + 6.0;
                let w = (fullw - 12.0) / 3.0;
                layout.optimize = Some(Rect::new(x0, y, w, DFF_BTN_H));
                layout.cleanup = Some(Rect::new(x0 + w + 6.0, y, w, DFF_BTN_H));
                layout.validate = Some(Rect::new(x0 + (w + 6.0) * 2.0, y, w, DFF_BTN_H));
                y += DFF_BTN_H + gap;
            }
        }
    }
    layout.content_height = (y + col.panel_scroll) - (content.y + 4.0) + 8.0;
    // Input fields are edited through global inspector hit-testing that is not
    // clipped to the panel, so hide any field row that scrolled out of view.
    let fully_visible =
        |rect: &Rect| rect.y >= content.y && rect.y + rect.h <= content.y + content.h;
    if layout.material.as_ref().is_some_and(|r| !fully_visible(r)) {
        layout.material = None;
        layout.light = None;
    }
    if layout
        .prim_size
        .as_ref()
        .is_some_and(|rects| !fully_visible(&rects[0]))
    {
        layout.prim_size = None;
    }
    if layout
        .prim_rotation
        .as_ref()
        .is_some_and(|rects| !fully_visible(&rects[0]))
    {
        layout.prim_rotation = None;
    }
    if layout
        .vertex
        .as_ref()
        .is_some_and(|rects| !fully_visible(&rects[0]))
    {
        layout.vertex = None;
    }
    layout
}

pub(crate) fn col_panel_max_scroll(layout: &ColPanelLayout) -> f32 {
    (layout.content_height - layout.content.h).max(0.0)
}

pub(crate) fn scroll_editing_col_faces(col: &mut EditingColState, wheel_y: f32) -> bool {
    let visible = col.mesh.faces.len().max(1).min(COL_FACE_VISIBLE_MAX);
    let max_scroll = col.mesh.faces.len().saturating_sub(visible) as f32;
    let next = (col.face_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
    let changed = (next - col.face_scroll).abs() > f32::EPSILON;
    col.face_scroll = next;
    changed
}
