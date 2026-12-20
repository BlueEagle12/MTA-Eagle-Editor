use super::*;

pub(super) fn scroll_from_scrollbar(
    track: Rect,
    total: usize,
    visible: usize,
    mouse: Vec2,
) -> Option<f32> {
    // The visible bar stays compact, but it gets a forgiving hit target so it
    // remains practical to grab at any UI scale.
    let hit_area = scrollbar_hit_area(track);
    if !hit_area.contains(mouse) {
        return None;
    }
    let max_scroll = total.saturating_sub(visible) as f32;
    if max_scroll <= 0.0 {
        return Some(0.0);
    }
    let metrics = scrollbar_metrics(track, visible as f32, total as f32, 16.0, 0.0)?;
    let drag = scrollbar_begin_drag(metrics, mouse)?;
    Some(scrollbar_scroll_for_drag(metrics, drag, mouse))
}

pub(super) fn scroll_offset_from_scrollbar(
    track: Rect,
    max_scroll: f32,
    thumb_h: f32,
    mouse: Vec2,
) -> Option<f32> {
    let hit_area = scrollbar_hit_area(track);
    if !hit_area.contains(mouse) || max_scroll <= 0.0 {
        return None;
    }
    Some(scrollbar_scroll_from_pointer(
        track, thumb_h, max_scroll, mouse,
    ))
}

pub(super) fn scrollbar_position(track: Rect, thumb_h: f32, max_scroll: f32, mouse: Vec2) -> f32 {
    scrollbar_scroll_from_pointer(track, thumb_h, max_scroll, mouse)
}

pub(super) fn handle_editing_nested_scrollbar_drag(app: &mut AppState, mouse: Vec2) -> bool {
    if !editing_archive_visible()
        && app.editing.scrollbar_drag == Some(EditingScrollbarDrag::ImgArchive)
    {
        app.editing.scrollbar_drag = None;
        return false;
    }
    if !is_mouse_button_down(MouseButton::Left) {
        let captured = app.editing.scrollbar_drag.is_some();
        app.editing.scrollbar_drag = None;
        // Consume the release too, so controls beneath the pointer cannot act
        // when a scrollbar drag ends over them.
        return captured;
    }
    // A drag owns the pointer until release, even if it leaves the narrow rail.
    if let Some(drag) = app.editing.scrollbar_drag {
        if drag == EditingScrollbarDrag::ImgArchive {
            let left = editing_archive_rect();
            let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
            let total = editing_filtered_indices(app).len();
            let track = Rect::new(
                left.x + left.w - 6.0,
                left.y + 106.0,
                3.0,
                visible as f32 * EDIT_ROW_H,
            );
            let thumb = (track.h * visible as f32 / total.max(1) as f32).clamp(20.0, track.h);
            app.editing.scroll = scrollbar_scroll_for_drag(
                ScrollbarMetrics {
                    track,
                    thumb: Rect::new(track.x, track.y, track.w, thumb),
                    max_scroll: total.saturating_sub(visible) as f32,
                },
                ScrollbarDrag {
                    grab_offset_y: app.editing.scrollbar_drag_grab_offset_y,
                },
                mouse,
            );
            return true;
        }
        let selected_emitter = selected_material_emitter(app);
        let lighting_entry_count = match app.editing.asset.as_ref() {
            Some(EditingAsset::Dff(dff)) => dff_face_emitter_entry_count(app, &dff.name),
            _ => 0,
        };
        match (drag, app.editing.asset.as_mut()) {
            (EditingScrollbarDrag::DffMaterials, Some(EditingAsset::Dff(dff))) => {
                let layout = dff_panel_layout(dff, selected_emitter, lighting_entry_count);
                if let Some(list) = layout.material_list {
                    let total = dff_material_slot_count(&dff.raw);
                    let visible = layout.material_visible.max(1);
                    let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
                    let thumb =
                        (track.h * visible as f32 / total.max(1) as f32).clamp(16.0, track.h);
                    dff.material_scroll = scrollbar_position(
                        track,
                        thumb,
                        total.saturating_sub(visible) as f32,
                        mouse,
                    );
                }
            }
            (EditingScrollbarDrag::DffPanel, Some(EditingAsset::Dff(dff))) => {
                let layout = dff_panel_layout(dff, selected_emitter, lighting_entry_count);
                let max = dff_panel_max_scroll(&layout);
                let track = Rect::new(
                    layout.content.x + layout.content.w - 5.0,
                    layout.content.y + 2.0,
                    3.0,
                    layout.content.h - 4.0,
                );
                let thumb = (track.h * layout.content.h / layout.content_height.max(1.0))
                    .clamp(24.0, track.h);
                dff.panel_scroll = scrollbar_position(track, thumb, max, mouse);
            }
            (EditingScrollbarDrag::TxdTextures, Some(EditingAsset::Txd(txd))) => {
                let list = editing_txd_list_rect();
                let total = editing_txd_filtered_indices(txd, &app.material_classes).len();
                let visible = (list.h / 32.0).floor().max(1.0) as usize;
                let track = Rect::new(list.x + list.w - 5.0, list.y, 3.0, list.h - 4.0);
                let thumb = (track.h * visible as f32 / total.max(1) as f32).clamp(16.0, track.h);
                txd.scroll =
                    scrollbar_position(track, thumb, total.saturating_sub(visible) as f32, mouse);
            }
            (EditingScrollbarDrag::ColPrimitives, Some(EditingAsset::Col(col))) => {
                let layout = col_panel_layout(col);
                if let Some(list) = layout.primitive_list {
                    let total = col_primitive_selections(col).len();
                    let visible = layout.primitive_visible.max(1);
                    let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
                    let thumb =
                        (track.h * visible as f32 / total.max(1) as f32).clamp(16.0, track.h);
                    col.primitive_scroll = scrollbar_position(
                        track,
                        thumb,
                        total.saturating_sub(visible) as f32,
                        mouse,
                    );
                }
            }
            (EditingScrollbarDrag::ColFaces, Some(EditingAsset::Col(col))) => {
                let layout = col_panel_layout(col);
                if let Some(list) = layout.face_list {
                    let total = col.mesh.faces.len();
                    let visible = layout.face_visible.max(1);
                    let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
                    let thumb =
                        (track.h * visible as f32 / total.max(1) as f32).clamp(16.0, track.h);
                    col.face_scroll = scrollbar_position(
                        track,
                        thumb,
                        total.saturating_sub(visible) as f32,
                        mouse,
                    );
                }
            }
            (EditingScrollbarDrag::ColPanel, Some(EditingAsset::Col(col))) => {
                let layout = col_panel_layout(col);
                let max = col_panel_max_scroll(&layout);
                let track = Rect::new(
                    layout.content.x + layout.content.w - 5.0,
                    layout.content.y + 2.0,
                    3.0,
                    layout.content.h - 4.0,
                );
                let thumb = (track.h * layout.content.h / layout.content_height.max(1.0))
                    .clamp(24.0, track.h);
                col.panel_scroll = scrollbar_position(track, thumb, max, mouse);
            }
            _ => {}
        }
        return true;
    }
    if editing_archive_visible() {
        let left = editing_archive_rect();
        let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
        let total = editing_filtered_indices(app).len();
        let track = Rect::new(
            left.x + left.w - 6.0,
            left.y + 106.0,
            3.0,
            visible as f32 * EDIT_ROW_H,
        );
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            total as f32,
            20.0,
            app.editing.scroll,
        ) {
            if let Some(drag) = scrollbar_begin_drag(metrics, mouse) {
                app.editing.scroll = scrollbar_scroll_for_drag(metrics, drag, mouse);
                app.editing.scrollbar_drag = Some(EditingScrollbarDrag::ImgArchive);
                app.editing.scrollbar_drag_grab_offset_y = drag.grab_offset_y;
                return true;
            }
        }
    }
    if let Some((list, total, visible)) = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Txd(txd) => {
            let list = editing_txd_list_rect();
            Some((
                list,
                editing_txd_filtered_indices(txd, &app.material_classes).len(),
                (list.h / 32.0).floor().max(1.0) as usize,
            ))
        }
        _ => None,
    }) {
        let track = Rect::new(list.x + list.w - 5.0, list.y, 3.0, list.h - 4.0);
        if let Some(scroll) = scroll_from_scrollbar(track, total, visible, mouse) {
            if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
                txd.scroll = scroll;
            }
            app.editing.scrollbar_drag = Some(EditingScrollbarDrag::TxdTextures);
            return true;
        }
    }
    if let Some((list, total, visible)) = app.editing.asset.as_ref().and_then(|asset| match asset {
        EditingAsset::Dff(dff) => {
            let layout = dff_panel_layout(
                dff,
                selected_material_emitter(app),
                dff_face_emitter_entry_count(app, &dff.name),
            );
            layout.material_list.map(|list| {
                (
                    list,
                    dff_material_slot_count(&dff.raw),
                    layout.material_visible.max(1),
                )
            })
        }
        _ => None,
    }) {
        let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
        if let Some(scroll) = scroll_from_scrollbar(track, total, visible, mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.material_scroll = scroll;
            }
            app.editing.nested_scroll_focus = Some(EditingNestedScrollFocus::DffMaterials);
            app.editing.scrollbar_drag = Some(EditingScrollbarDrag::DffMaterials);
            return true;
        }
    }
    if let Some((track, max_scroll, thumb_h)) =
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => {
                let layout = dff_panel_layout(
                    dff,
                    selected_material_emitter(app),
                    dff_face_emitter_entry_count(app, &dff.name),
                );
                let max_scroll = dff_panel_max_scroll(&layout);
                (max_scroll > 0.0).then(|| {
                    let track = Rect::new(
                        layout.content.x + layout.content.w - 5.0,
                        layout.content.y + 2.0,
                        3.0,
                        layout.content.h - 4.0,
                    );
                    let thumb_h = (track.h * layout.content.h / layout.content_height.max(1.0))
                        .clamp(24.0, track.h);
                    (track, max_scroll, thumb_h)
                })
            }
            _ => None,
        })
    {
        if let Some(scroll) = scroll_offset_from_scrollbar(track, max_scroll, thumb_h, mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.panel_scroll = scroll;
            }
            app.editing.nested_scroll_focus = None;
            app.editing.scrollbar_drag = Some(EditingScrollbarDrag::DffPanel);
            return true;
        }
    }
    if let Some((list, total, visible, focus)) =
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Col(col) => {
                let layout = col_panel_layout(col);
                if let Some(list) = layout.primitive_list {
                    let total = col_primitive_selections(col).len();
                    let visible = layout.primitive_visible.max(1);
                    let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
                    if scrollbar_hit_area(track).contains(mouse) {
                        return Some((
                            list,
                            total,
                            visible,
                            EditingNestedScrollFocus::ColPrimitives,
                        ));
                    }
                }
                layout.face_list.map(|list| {
                    (
                        list,
                        col.mesh.faces.len(),
                        layout.face_visible.max(1),
                        EditingNestedScrollFocus::ColFaces,
                    )
                })
            }
            _ => None,
        })
    {
        let track = Rect::new(list.x + list.w - 4.0, list.y + 2.0, 3.0, list.h - 6.0);
        if let Some(scroll) = scroll_from_scrollbar(track, total, visible, mouse) {
            if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                match focus {
                    EditingNestedScrollFocus::ColPrimitives => col.primitive_scroll = scroll,
                    EditingNestedScrollFocus::ColFaces => col.face_scroll = scroll,
                    EditingNestedScrollFocus::DffMaterials => unreachable!(),
                }
            }
            app.editing.nested_scroll_focus = Some(focus);
            app.editing.scrollbar_drag = Some(match focus {
                EditingNestedScrollFocus::ColPrimitives => EditingScrollbarDrag::ColPrimitives,
                EditingNestedScrollFocus::ColFaces => EditingScrollbarDrag::ColFaces,
                EditingNestedScrollFocus::DffMaterials => unreachable!(),
            });
            return true;
        }
    }
    if let Some((track, max_scroll, thumb_h)) =
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Col(col) => {
                let layout = col_panel_layout(col);
                let max_scroll = col_panel_max_scroll(&layout);
                (max_scroll > 0.0).then(|| {
                    let track = Rect::new(
                        layout.content.x + layout.content.w - 5.0,
                        layout.content.y + 2.0,
                        3.0,
                        layout.content.h - 4.0,
                    );
                    let thumb_h = (track.h * layout.content.h / layout.content_height.max(1.0))
                        .clamp(24.0, track.h);
                    (track, max_scroll, thumb_h)
                })
            }
            _ => None,
        })
    {
        if let Some(scroll) = scroll_offset_from_scrollbar(track, max_scroll, thumb_h, mouse) {
            if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                col.panel_scroll = scroll;
            }
            app.editing.nested_scroll_focus = None;
            app.editing.scrollbar_drag = Some(EditingScrollbarDrag::ColPanel);
            return true;
        }
    }
    false
}

pub(super) fn clear_nested_scroll_focus_on_parent_click(app: &mut AppState, mouse: Vec2) {
    if !is_mouse_button_pressed(MouseButton::Left) {
        return;
    }
    let clicked_parent = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => {
            let layout = dff_panel_layout(
                dff,
                selected_material_emitter(app),
                dff_face_emitter_entry_count(app, &dff.name),
            );
            layout.content.contains(mouse)
                && !layout
                    .material_list
                    .is_some_and(|list| list.contains(mouse))
        }
        Some(EditingAsset::Col(col)) => {
            let layout = col_panel_layout(col);
            layout.content.contains(mouse)
                && !layout
                    .primitive_list
                    .is_some_and(|list| list.contains(mouse))
                && !layout.face_list.is_some_and(|list| list.contains(mouse))
        }
        _ => false,
    };
    if clicked_parent {
        app.editing.nested_scroll_focus = None;
    }
}

pub(super) fn handle_editing_2dfx_modal_click(app: &mut AppState, mouse: Vec2) -> bool {
    if !is_mouse_button_pressed(MouseButton::Left) {
        return false;
    }
    let vehicle_material_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.vehicle_material_preset_picker_open
    );
    if vehicle_material_open {
        if editing_vehicle_preset_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.vehicle_material_preset_picker_open = false;
            }
            return true;
        }
        for (index, preset) in VEHICLE_MATERIAL_PRESETS.iter().copied().enumerate() {
            if editing_vehicle_preset_option_rect(index, VEHICLE_MATERIAL_PRESETS.len())
                .contains(mouse)
            {
                let before = editing_history_snapshot(app);
                let color = V3 {
                    x: preset.rgb[0] as f32 / 255.0,
                    y: preset.rgb[1] as f32 / 255.0,
                    z: preset.rgb[2] as f32 / 255.0,
                };
                if editing_apply_dff_material_preset(app, Some(color), Some(1.0)) {
                    commit_editing_history(app, "Set Vehicle Material Preset", before);
                }
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.vehicle_material_preset_picker_open = false;
                }
                app.status_message = format!("Applied vehicle material preset {}", preset.label);
                return true;
            }
        }
        if !editing_vehicle_preset_dialog_rect().contains(mouse)
            && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        {
            dff.vehicle_material_preset_picker_open = false;
        }
        return true;
    }
    let vehicle_dummy_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.vehicle_dummy_preset_picker_open
    );
    if vehicle_dummy_open {
        if editing_vehicle_preset_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.vehicle_dummy_preset_picker_open = false;
            }
            return true;
        }
        for (index, preset) in VEHICLE_DUMMY_PRESETS.iter().copied().enumerate() {
            if editing_vehicle_preset_option_rect(index, VEHICLE_DUMMY_PRESETS.len())
                .contains(mouse)
            {
                let before = editing_history_snapshot(app);
                if add_vehicle_dummy_preset(app, preset) {
                    commit_editing_history(app, "Add Vehicle Dummy", before);
                }
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.vehicle_dummy_preset_picker_open = false;
                }
                return true;
            }
        }
        if !editing_vehicle_preset_dialog_rect().contains(mouse)
            && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        {
            dff.vehicle_dummy_preset_picker_open = false;
        }
        return true;
    }
    let corona_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_corona_preset_picker_open
    );
    if corona_open {
        let popup = editing_dff_2dfx_corona_preset_picker_rect();
        if editing_dff_2dfx_corona_preset_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_corona_preset_picker_open = false;
            }
            return true;
        }
        let list = editing_dff_2dfx_corona_preset_list_rect();
        if list.contains(mouse) {
            let row = ((mouse.y - list.y) / 42.0).floor() as usize;
            if row < DFF_CORONA_PRESETS.len() {
                let before = editing_history_snapshot(app);
                if add_dff_2dfx_corona_preset(app, row) {
                    commit_editing_history(app, "Add DFF Corona Preset", before);
                }
            }
        } else if !popup.contains(mouse)
            && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        {
            dff.dff_2dfx_corona_preset_picker_open = false;
        }
        return true;
    }

    let type_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_type_picker_open
    );
    if type_open {
        let popup = editing_dff_2dfx_type_picker_rect();
        if editing_dff_2dfx_type_picker_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_type_picker_open = false;
                dff.dff_2dfx_pending_add_position = None;
            }
            return true;
        }
        let list = editing_dff_2dfx_type_picker_list_rect();
        if list.contains(mouse) {
            let picked = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => {
                    let types = dff_2dfx_filtered_types(&dff.dff_2dfx_type_picker_search);
                    let visible = (list.h / 28.0).floor().max(1.0) as usize;
                    let max_start = types.len().saturating_sub(visible) as f32;
                    let start = dff
                        .dff_2dfx_type_picker_scroll
                        .floor()
                        .max(0.0)
                        .min(max_start) as usize;
                    let row = ((mouse.y - list.y) / 28.0).floor() as usize;
                    types.get(start + row).map(|(id, _)| *id)
                }
                _ => None,
            };
            if let Some(effect_id) = picked {
                let edits_selected = matches!(
                    app.editing.asset.as_ref(),
                    Some(EditingAsset::Dff(dff)) if dff.selected_2dfx.is_some()
                );
                let before = editing_history_snapshot(app);
                let changed = if edits_selected {
                    set_selected_dff_2dfx_type(app, effect_id)
                } else {
                    add_dff_2dfx_of_type(app, effect_id)
                };
                if changed {
                    commit_editing_history(
                        app,
                        if edits_selected {
                            "Set DFF 2DFX Type"
                        } else {
                            "Add DFF 2DFX"
                        },
                        before,
                    );
                }
            }
        } else if !popup.contains(mouse)
            && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        {
            dff.dff_2dfx_type_picker_open = false;
            dff.dff_2dfx_pending_add_position = None;
        }
        return true;
    }

    let payload_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_payload_editor_open
    );
    if !payload_open {
        return false;
    }
    let popup = editing_dff_2dfx_payload_editor_rect();
    if editing_dff_2dfx_payload_close_rect().contains(mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.dff_2dfx_payload_editor_open = false;
        }
        return true;
    }
    if editing_dff_2dfx_payload_apply_rect().contains(mouse) {
        let before = editing_history_snapshot(app);
        if apply_selected_dff_2dfx_payload_hex(app) {
            commit_editing_history(app, "Edit DFF 2DFX Payload", before);
        }
        return true;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        && selected_dff_2dfx_effect_id(dff) == Some(0)
    {
        for channel in 0..3 {
            let rect = editing_dff_2dfx_light_color_bar_rect(channel);
            if rect.contains(mouse) {
                let value = (((mouse.x - rect.x) / rect.w).clamp(0.0, 1.0) * 255.0).round() as u8;
                set_dff_2dfx_light_color_value(dff, channel, value);
                return true;
            }
        }
    }
    if let Some((field, value)) = dff_2dfx_choice_at_mouse(app, mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            && let Some(target) = dff.dff_2dfx_payload_fields.get_mut(field)
        {
            *target = value.to_string();
            dff.dff_2dfx_payload_active_field = None;
        }
        return true;
    }
    // A click outside an open choice list dismisses it. Continue below so a
    // property-row click can immediately activate a different field and a
    // click outside the payload popup can still close the whole editor.
    if matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff_2dfx_active_choice_info(dff).is_some()
    ) && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
    {
        dff.dff_2dfx_payload_active_field = None;
    }
    let particle_picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff_2dfx_active_payload_is_particle_name(dff)
    );
    if particle_picker_open {
        let picker = editing_dff_2dfx_particle_picker_rect();
        if picker.contains(mouse) {
            let picked = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => {
                    let names = dff_2dfx_particle_name_options(app, dff);
                    let visible = (picker.h / 26.0).floor().max(1.0) as usize;
                    let max_start = names.len().saturating_sub(visible) as f32;
                    let start = dff
                        .dff_2dfx_particle_picker_scroll
                        .floor()
                        .max(0.0)
                        .min(max_start) as usize;
                    let row = ((mouse.y - picker.y) / 26.0).floor() as usize;
                    names.get(start + row).cloned()
                }
                _ => None,
            };
            if let Some(name) = picked
                && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                && let Some(active) = dff.dff_2dfx_payload_active_field
                && let Some(value) = dff.dff_2dfx_payload_fields.get_mut(active)
            {
                *value = name;
            }
            return true;
        }
    }
    let list = editing_dff_2dfx_payload_text_rect();
    if list.contains(mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            let visible = (list.h / 34.0).floor().max(1.0) as usize;
            let max_start = dff.dff_2dfx_payload_fields.len().saturating_sub(visible) as f32;
            let start = dff
                .dff_2dfx_payload_field_scroll
                .floor()
                .max(0.0)
                .min(max_start) as usize;
            let idx = start + ((mouse.y - list.y) / 34.0).floor() as usize;
            if idx < dff.dff_2dfx_payload_fields.len() {
                dff.dff_2dfx_payload_active_field = Some(idx);
                dff.dff_2dfx_particle_picker_scroll = 0.0;
            }
        }
        return true;
    }
    if !popup.contains(mouse)
        && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
    {
        dff.dff_2dfx_payload_editor_open = false;
    }
    true
}

/// The texture chooser is drawn over the material controls, so it must own all
/// pointer input while it is visible. In particular, its rows overlap the
/// material colour sliders on shorter windows.
pub(super) fn handle_editing_dff_texture_picker(app: &mut AppState, mouse: Vec2) -> bool {
    let picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.texture_picker_open
    );
    if !picker_open {
        return false;
    }

    let popup = editing_dff_texture_picker_rect();
    let list = editing_dff_texture_picker_list_rect();
    let (_, wheel_y) = safe_mouse_wheel();
    if list.contains(mouse) && wheel_y.abs() > 0.0 {
        let names = editing_dff_picker_texture_names(app);
        let visible = (list.h / DFF_TEXTURE_PICKER_ROW_H).floor().max(1.0) as usize;
        let max_scroll = names.len().saturating_sub(visible) as f32;
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.texture_picker_scroll =
                (dff.texture_picker_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
        }
        return true;
    }

    if is_mouse_button_pressed(MouseButton::Right) && list.contains(mouse) {
        let (scroll, txd_name) = match app.editing.asset.as_ref() {
            Some(EditingAsset::Dff(dff)) => (
                dff.texture_picker_scroll,
                dff.txd_context.clone().unwrap_or_default(),
            ),
            _ => (0.0, String::new()),
        };
        let names = editing_dff_picker_texture_names(app);
        let visible = (list.h / DFF_TEXTURE_PICKER_ROW_H).floor().max(1.0) as usize;
        let start = scroll
            .floor()
            .max(0.0)
            .min(names.len().saturating_sub(visible) as f32) as usize;
        let row = ((mouse.y - list.y) / DFF_TEXTURE_PICKER_ROW_H).floor() as usize;
        if let Some(texture_name) = names.get(start + row).cloned() {
            app.context_menu = Some(ContextMenu {
                pos: mouse,
                target: ContextMenuTarget::EditingTexture {
                    txd_name,
                    texture_name,
                },
            });
        }
        return true;
    }

    if !is_mouse_button_pressed(MouseButton::Left) {
        return true;
    }
    if editing_dff_texture_picker_close_rect().contains(mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.texture_picker_open = false;
        }
        return true;
    }
    if editing_dff_texture_picker_category_rect().contains(mouse) {
        let current = app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) => Some(dff.texture_picker_category.clone()),
            _ => None,
        });
        if let Some(current) = current {
            let next = next_texture_category_filter(&current, &app.material_classes);
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.texture_picker_category = next;
                dff.texture_picker_scroll = 0.0;
            }
        }
        return true;
    }
    if editing_dff_texture_picker_search_rect().contains(mouse) {
        drain_text_input();
        return true;
    }
    if list.contains(mouse) {
        let (scroll, edits_material) = match app.editing.asset.as_ref() {
            Some(EditingAsset::Dff(dff)) => {
                (dff.texture_picker_scroll, dff.texture_picker_edits_material)
            }
            _ => (0.0, false),
        };
        let names = editing_dff_picker_texture_names(app);
        let visible = (list.h / DFF_TEXTURE_PICKER_ROW_H).floor().max(1.0) as usize;
        let max_start = names.len().saturating_sub(visible) as f32;
        let start = scroll.floor().max(0.0).min(max_start) as usize;
        let row = ((mouse.y - list.y) / DFF_TEXTURE_PICKER_ROW_H).floor() as usize;
        if let Some(name) = names.get(start + row).cloned() {
            let before = editing_history_snapshot(app);
            let changed = if edits_material {
                editing_set_selected_dff_material_texture(app, &name)
            } else {
                reassign_selected_dff_faces_texture(app, &name)
            };
            if changed {
                commit_editing_history(
                    app,
                    if edits_material {
                        "Set DFF Material Texture"
                    } else {
                        "Create DFF Material"
                    },
                    before,
                );
            }
        }
        return true;
    }
    if !popup.contains(mouse)
        && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
    {
        dff.texture_picker_open = false;
    }
    true
}

pub(crate) fn handle_editing_click(app: &mut AppState, mouse: Vec2) -> bool {
    if app.active_tab != AppTab::Editing {
        return false;
    }
    if handle_editing_texture_category_menu(app, mouse) {
        return true;
    }
    refresh_editing_img_paths(app);
    // The archive menu overlaps the viewport, so it must receive clicks before
    // scene selection and camera controls.
    if handle_editing_archive_picker(app, mouse) {
        return true;
    }
    // 2DFX popups are modal. They are drawn over the asset panel and viewport,
    // so they must claim the pointer before either surface can act on it.
    if handle_editing_2dfx_modal_click(app, mouse) {
        return true;
    }
    if handle_editing_dff_texture_picker(app, mouse) {
        return true;
    }
    let multi_select_toggle = is_mouse_button_pressed(MouseButton::Left)
        && app.editing.asset.as_ref().is_some_and(|asset| {
            matches!(asset, EditingAsset::Dff(dff) if dff.open_models.len() > 1 && editing_dff_multi_select_rect(dff).contains(mouse))
        });
    if multi_select_toggle {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.multi_select = !dff.multi_select;
            app.status_message = if dff.multi_select {
                "Multi Select enabled: selections are retained across open models".to_string()
            } else {
                "Multi Select disabled: mesh tools target only the active model".to_string()
            };
        }
        return true;
    }
    let model_click = if is_mouse_button_pressed(MouseButton::Left) {
        app.editing.asset.as_ref().and_then(|asset| match asset {
            EditingAsset::Dff(dff) if dff.open_models.len() > 1 => {
                (0..dff.open_models.len().min(7)).find_map(|index| {
                    if index != dff.active_open_model
                        && editing_dff_model_move_rect(dff, index).contains(mouse)
                    {
                        Some((index, true))
                    } else if editing_dff_model_row_rect(dff, index).contains(mouse) {
                        Some((index, false))
                    } else {
                        None
                    }
                })
            }
            _ => None,
        })
    } else {
        None
    };
    if let Some((index, move_chunk)) = model_click {
        if move_chunk {
            let _ = move_selected_dff_chunk_to_model(app, index);
        } else if activate_open_dff_model(app, index) {
            refresh_editing_dff_preview(app);
        }
        return true;
    }
    // The DFF category rail intentionally floats over the viewport rather than
    // living inside the asset panel. Claim it before any viewport, list, or
    // drag handler gets a chance to interpret the click.
    let clicked_dff_tab = is_mouse_button_pressed(MouseButton::Left)
        .then(|| {
            app.editing.asset.as_ref().and_then(|asset| match asset {
                EditingAsset::Dff(dff) => {
                    let layout = dff_panel_layout(
                        dff,
                        selected_material_emitter(app),
                        dff_face_emitter_entries(app, &dff.name).len(),
                    );
                    layout.tabs.iter().position(|rect| rect.contains(mouse))
                }
                _ => None,
            })
        })
        .flatten();
    if let Some(tab) = clicked_dff_tab {
        let uv_transform_active = matches!(
            app.editing.asset.as_ref(),
            Some(EditingAsset::Dff(dff)) if dff.uv_editor.transform.is_some()
        );
        if uv_transform_active {
            finish_dff_uv_edit(app, "Transform UVs");
        }
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.panel_tab = tab;
            dff.panel_scroll = 0.0;
        }
        return true;
    }
    // The UV canvas owns the center viewport, but not the DFF side-tab rail
    // above. This keeps every DFF category available while editing UVs.
    if handle_dff_uv_editor(app, mouse) {
        return true;
    }
    let read_only_dff = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.read_only
    );
    if read_only_dff && editing_asset_rect().contains(mouse) {
        if is_mouse_button_pressed(MouseButton::Left) {
            app.status_message = "This GTA:SA DFF preview is read-only".to_string();
        }
        return true;
    }
    if read_only_dff
        && editing_preview_rect(app).contains(mouse)
        && is_mouse_button_down(MouseButton::Left)
    {
        return true;
    }
    if handle_editing_nested_scrollbar_drag(app, mouse) {
        app.scrollbar_pointer_captured = is_mouse_button_down(MouseButton::Left);
        set_scrollbar_hover_suppressed(app.scrollbar_pointer_captured);
        return true;
    }
    clear_nested_scroll_focus_on_parent_click(app, mouse);
    if handle_editing_txd_material_picker(app, mouse) {
        return true;
    }
    if handle_editing_dff_material_picker(app, mouse) {
        return true;
    }
    if is_mouse_button_released(MouseButton::Left) && app.material_emitters_dirty {
        persist_material_emitter_edit(app, "Updated emitter RGB color");
    }
    refresh_editing_img_paths(app);
    let left = editing_archive_rect();
    if editing_archive_visible() && left.contains(mouse) {
        let (_x, wheel_y) = safe_mouse_wheel();
        if wheel_y.abs() > 0.0 {
            let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
            let max_scroll = editing_filtered_indices(app).len().saturating_sub(visible) as f32;
            app.editing.scroll = (app.editing.scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
            return true;
        }
    }
    if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
        let list = editing_txd_list_rect();
        let filtered = editing_txd_filtered_indices(txd, &app.material_classes);
        let visible = (list.h / 32.0).floor().max(1.0) as usize;
        if editing_asset_rect().contains(mouse) && is_key_pressed(KeyCode::Up) {
            let position = filtered
                .iter()
                .position(|index| *index == txd.selected)
                .unwrap_or(0)
                .saturating_sub(1);
            if let Some(index) = filtered.get(position) {
                txd.selected = *index;
                txd.scroll = txd.scroll.min(position as f32);
            }
            editing_update_txd_preview(app);
            return true;
        }
        if editing_asset_rect().contains(mouse) && is_key_pressed(KeyCode::Down) {
            let position = filtered
                .iter()
                .position(|index| *index == txd.selected)
                .unwrap_or(0);
            let next = (position + 1).min(filtered.len().saturating_sub(1));
            if let Some(index) = filtered.get(next) {
                txd.selected = *index;
                if next >= txd.scroll.floor() as usize + visible {
                    txd.scroll = (next + 1).saturating_sub(visible) as f32;
                }
            }
            editing_update_txd_preview(app);
            return true;
        }
    }
    if editing_archive_visible() && is_key_pressed(KeyCode::Up) {
        app.editing.selected_row = app.editing.selected_row.saturating_sub(1);
        app.editing.scroll = app.editing.scroll.min(app.editing.selected_row as f32);
        return true;
    }
    if editing_archive_visible() && is_key_pressed(KeyCode::Down) {
        let filtered_len = editing_filtered_indices(app).len();
        app.editing.selected_row =
            (app.editing.selected_row + 1).min(filtered_len.saturating_sub(1));
        let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
        if app.editing.selected_row >= app.editing.scroll as usize + visible {
            app.editing.scroll = (app.editing.selected_row + 1).saturating_sub(visible) as f32;
        }
        return true;
    }
    if matches!(app.editing.asset, Some(EditingAsset::Col(_))) {
        let center = editing_center_rect();
        let (hovered_face, hovered_vertex) =
            app.editing
                .asset
                .as_ref()
                .map_or((None, None), |asset| match asset {
                    EditingAsset::Col(col) if center.contains(mouse) => {
                        let vertex_hover = editing_hover_col_face_vertex(app, col, center, mouse);
                        let face_hover = vertex_hover
                            .map(|(face, _)| face)
                            .or_else(|| editing_pick_col_face(app, col, center, mouse));
                        (face_hover, vertex_hover.map(|(_, vertex)| vertex))
                    }
                    _ => (None, None),
                });
        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
            col.hovered_face = hovered_face;
            col.hovered_vertex = hovered_vertex;
        }
    }
    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
        let (_, wheel_y) = safe_mouse_wheel();
        if wheel_y.abs() > 0.0 {
            let layout = col_panel_layout(col);
            if layout.face_list.is_some_and(|list| list.contains(mouse))
                && app.editing.nested_scroll_focus == Some(EditingNestedScrollFocus::ColFaces)
            {
                scroll_editing_col_faces(col, wheel_y);
                return true;
            }
            if layout.content.contains(mouse) {
                col.panel_scroll =
                    (col.panel_scroll - wheel_y * 24.0).clamp(0.0, col_panel_max_scroll(&layout));
                return true;
            }
        }
    }
    if matches!(app.editing.asset, Some(EditingAsset::Dff(_))) {
        let (_, wheel_y) = safe_mouse_wheel();
        if wheel_y.abs() > 0.0 {
            let emitter = selected_material_emitter(app);
            let lighting_entry_count = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => dff_face_emitter_entry_count(app, &dff.name),
                _ => 0,
            };
            let material_list_focused =
                app.editing.nested_scroll_focus == Some(EditingNestedScrollFocus::DffMaterials);
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                let layout = dff_panel_layout(dff, emitter, lighting_entry_count);
                if layout
                    .internal_component_list
                    .is_some_and(|list| list.contains(mouse))
                {
                    let max_scroll = dff
                        .raw
                        .components
                        .len()
                        .saturating_sub(layout.internal_component_visible.max(1))
                        as f32;
                    dff.internal_component_scroll =
                        (dff.internal_component_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
                    return true;
                }
                if layout
                    .vehicle_frame_list
                    .is_some_and(|list| list.contains(mouse))
                {
                    let max_scroll = dff
                        .raw
                        .frames
                        .len()
                        .saturating_sub(layout.vehicle_frame_visible.max(1))
                        as f32;
                    dff.vehicle_frame_scroll =
                        (dff.vehicle_frame_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
                    return true;
                }
                if material_list_focused
                    && layout
                        .material_list
                        .is_some_and(|list| list.contains(mouse))
                {
                    let max_scroll = dff_material_slot_count(&dff.raw)
                        .saturating_sub(layout.material_visible.max(1))
                        as f32;
                    dff.material_scroll =
                        (dff.material_scroll - wheel_y * 3.0).clamp(0.0, max_scroll);
                    return true;
                }
                if layout.content.contains(mouse) {
                    dff.panel_scroll = (dff.panel_scroll - wheel_y * 24.0)
                        .clamp(0.0, dff_panel_max_scroll(&layout));
                    return true;
                }
            }
        }
    }
    if matches!(app.editing.asset, Some(EditingAsset::Dff(_))) {
        let center = editing_preview_rect(app);
        let (hovered_face, hovered_vertex, hovered_edge) =
            app.editing
                .asset
                .as_ref()
                .map_or((None, None, None), |asset| match asset {
                    EditingAsset::Dff(dff)
                        if center.contains(mouse) && dff.fracture_preview_started_at.is_none() =>
                    {
                        let vertex_hover = (dff.select_mode == EditingSelectMode::Vertex)
                            .then(|| editing_hover_dff_face_vertex(app, dff, center, mouse))
                            .flatten();
                        let edge_hover = (dff.select_mode == EditingSelectMode::Edge)
                            .then(|| editing_pick_dff_edge(app, dff, center, mouse))
                            .flatten();
                        let face_hover = vertex_hover
                            .map(|(face, _)| face)
                            .or_else(|| editing_pick_dff_face(app, dff, center, mouse));
                        (
                            face_hover,
                            vertex_hover.map(|(_, vertex)| vertex),
                            edge_hover,
                        )
                    }
                    _ => (None, None, None),
                });
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.hovered_face = hovered_face;
            dff.hovered_vertex = hovered_vertex;
            dff.hovered_edge = hovered_edge;
        }
    }
    if is_key_pressed(KeyCode::L)
        && !is_key_down(KeyCode::LeftControl)
        && !is_key_down(KeyCode::RightControl)
        && !is_key_down(KeyCode::LeftAlt)
        && !is_key_down(KeyCode::RightAlt)
        && editing_preview_rect(app).contains(mouse)
        && matches!(
            app.editing.asset,
            Some(EditingAsset::Dff(_) | EditingAsset::Col(_))
        )
    {
        request_editing_linked_selection(app);
        return true;
    }
    if is_mouse_button_down(MouseButton::Left)
        && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref()
        && !dff.uv_anim_picker_open
    {
        let emitter = selected_material_emitter(app);
        let layout = dff_panel_layout(dff, emitter, dff_face_emitter_entries(app, &dff.name).len());
        let slider_in_content = layout.content.contains(mouse);
        let vehicle_color_drag = slider_in_content.then(|| {
            layout.vehicle_preview_colors.and_then(|colors| {
                colors.iter().enumerate().find_map(|(slot, bars)| {
                    bars.iter().enumerate().find_map(|(channel, rect)| {
                        if !rect.contains(mouse) {
                            return None;
                        }
                        let slider_x = rect.x + 22.0;
                        let slider_w = (rect.w - 66.0).max(1.0);
                        Some((
                            slot,
                            channel,
                            ((mouse.x - slider_x) / slider_w).clamp(0.0, 1.0),
                        ))
                    })
                })
            })
        }).flatten();
        if let Some((slot, channel, value)) = vehicle_color_drag {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                let color = if slot == 0 {
                    &mut dff.vehicle_preview.body_a
                } else {
                    &mut dff.vehicle_preview.body_b
                };
                match channel {
                    0 => color.x = value,
                    1 => color.y = value,
                    _ => color.z = value,
                }
            }
            apply_editing_vehicle_body_color(app, slot);
            app.status_message = format!(
                "Vehicle Body {} {} {:.0}",
                if slot == 0 { "A" } else { "B" },
                ["red", "green", "blue"][channel],
                value * 255.0
            );
            return true;
        }
        // Resolve the drag against the material colour bars while `dff` is still
        // borrowed, then release it before touching `app` mutably below.
        let material_color_drag = slider_in_content.then(|| layout.material_color).flatten().and_then(|bars| {
            bars.iter().enumerate().find_map(|(channel, rect)| {
                if !rect.contains(mouse) {
                    return None;
                }
                let value = ((mouse.x - rect.x) / rect.w).clamp(0.0, 1.0);
                let mut color = dff
                    .raw
                    .materials
                    .get(dff.selected_material)
                    .map(|material| material.color)
                    .unwrap_or_else(neutral_vertex_color);
                Some(match channel {
                    0 => {
                        color.x = value;
                        (0usize, Some(color), None)
                    }
                    1 => {
                        color.y = value;
                        (1usize, Some(color), None)
                    }
                    2 => {
                        color.z = value;
                        (2usize, Some(color), None)
                    }
                    _ => (3usize, None, Some(value)),
                })
            })
        });
        if let Some((channel, color, alpha)) = material_color_drag {
            // Snapshot only on the frame the drag starts, so a whole drag
            // collapses into a single undo step.
            let before =
                is_mouse_button_pressed(MouseButton::Left).then(|| editing_history_snapshot(app));
            if editing_apply_dff_material_preset(app, color, alpha) {
                if let Some(before) = before {
                    commit_editing_history(app, "Set DFF Material Color", before);
                }
                let value = alpha.unwrap_or_else(|| match channel {
                    0 => color.map(|c| c.x).unwrap_or_default(),
                    1 => color.map(|c| c.y).unwrap_or_default(),
                    _ => color.map(|c| c.z).unwrap_or_default(),
                });
                app.status_message = format!(
                    "Material {} {:.0}",
                    ["red", "green", "blue", "alpha"][channel],
                    (value * 255.0).round()
                );
            }
            return true;
        }
        if slider_in_content && let Some(rect) = layout.emitter_temperature {
            if rect.contains(mouse) {
                let fraction = ((mouse.x - rect.x) / rect.w).clamp(0.0, 1.0);
                let temperature = ui_temperature_from_fraction(fraction, 1_000.0, 40_000.0).round();
                if update_selected_emitters(app, |emitter| {
                    emitter.use_material_color = false;
                    emitter.use_temperature = true;
                    emitter.temperature = temperature;
                }) {
                    app.material_emitters_dirty = true;
                    app.status_message = format!("Emitter temperature {temperature:.0} K");
                }
                return true;
            }
        }
        if slider_in_content && let Some(bars) = layout.emitter_color {
            for (channel, rect) in bars.iter().enumerate() {
                if rect.contains(mouse) {
                    let value = ((mouse.x - rect.x) / rect.w).clamp(0.0, 1.0);
                    let mut updated = selected_material_emitter(app);
                    if update_selected_emitters(app, |emitter| {
                        emitter.use_material_color = false;
                        emitter.use_temperature = false;
                        match channel {
                            0 => emitter.color.x = value,
                            1 => emitter.color.y = value,
                            _ => emitter.color.z = value,
                        }
                        updated = *emitter;
                    }) {
                        app.material_emitters_dirty = true;
                        app.status_message = format!(
                            "Emitter RGB {:.2}/{:.2}/{:.2}",
                            updated.color.x, updated.color.y, updated.color.z
                        );
                    }
                    return true;
                }
            }
        }
    }
    if is_mouse_button_pressed(MouseButton::Right) {
        let context_target = match app.editing.asset.as_ref() {
            Some(EditingAsset::Txd(txd)) => {
                let list = editing_txd_list_rect();
                if !list.contains(mouse) {
                    None
                } else {
                    let filtered = editing_txd_filtered_indices(txd, &app.material_classes);
                    let visible = (list.h / 32.0).floor().max(1.0) as usize;
                    let start =
                        (txd.scroll.floor() as usize).min(filtered.len().saturating_sub(visible));
                    let row = ((mouse.y - list.y) / 32.0).floor().max(0.0) as usize;
                    filtered
                        .get(start + row)
                        .and_then(|index| txd.textures.get(*index))
                        .map(|entry| ContextMenuTarget::EditingTexture {
                            txd_name: txd.name.clone(),
                            texture_name: entry.name.clone(),
                        })
                }
            }
            Some(EditingAsset::Dff(dff)) if !dff.uv_anim_picker_open => {
                let entries = dff_face_emitter_entries(app, &dff.name);
                let layout = dff_panel_layout(dff, selected_material_emitter(app), entries.len());
                if !layout.content.contains(mouse) {
                    None
                } else {
                    layout
                        .lighting_rows
                        .iter()
                        .position(|rect| rect.contains(mouse))
                        .and_then(|row| entries.get(row))
                        .map(
                            |(emitter_key, _, _)| ContextMenuTarget::EditingDffFaceLighting {
                                dff_name: dff.name.clone(),
                                emitter_key: emitter_key.clone(),
                            },
                        )
                        .or_else(|| {
                            let list = layout.material_list?;
                            if !list.contains(mouse) {
                                return None;
                            }
                            let total = dff_material_slot_count(&dff.raw);
                            let visible = layout.material_visible.max(1);
                            let max_start = total.saturating_sub(visible);
                            let start =
                                (dff.material_scroll.floor().max(0.0) as usize).min(max_start);
                            let row =
                                ((mouse.y - list.y) / DFF_MAT_ROW_H).floor().max(0.0) as usize;
                            let material = start + row;
                            (material < total).then(|| ContextMenuTarget::EditingDffMaterial {
                                dff_name: dff.name.clone(),
                                material,
                            })
                        })
                }
            }
            _ => None,
        };
        if let Some(target) = context_target {
            if let ContextMenuTarget::EditingDffMaterial { material, .. } = &target
                && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
            {
                dff.selected_material = *material;
                dff.selected_2dfx = None;
                sync_dff_uv_editor_material(dff);
                app.editing.nested_scroll_focus = Some(EditingNestedScrollFocus::DffMaterials);
            }
            app.camera.looking = false;
            set_cursor_grab(false);
            show_mouse(true);
            app.context_menu = Some(ContextMenu { pos: mouse, target });
            return true;
        }
    }
    if !is_mouse_button_pressed(MouseButton::Left) {
        return false;
    }
    let ctrl_down = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    let shift_down = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let alt_down = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
    if editing_box_select_mode_rect().contains(mouse) {
        app.box_select_mode = app.box_select_mode.next();
        app.status_message = format!("Box select mode: {}", app.box_select_mode.label());
        return true;
    }
    if editing_box_select_minus_rect().contains(mouse) {
        app.box_select_distance = (app.box_select_distance * 0.5).max(250.0);
        app.status_message = format!("Box select distance {:.0}", app.box_select_distance);
        return true;
    }
    if editing_box_select_plus_rect().contains(mouse) {
        app.box_select_distance = (app.box_select_distance * 2.0).min(64000.0);
        app.status_message = format!("Box select distance {:.0}", app.box_select_distance);
        return true;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() {
        let center = editing_preview_rect(app);
        if center.contains(mouse) {
            let multi_model_pick = dff
                .multi_select
                .then(|| editing_pick_open_dff_model(app, dff, center, mouse))
                .flatten();
            let active_model = dff.active_open_model;
            if let Some(model) = multi_model_pick
                && model != active_model
            {
                if activate_open_dff_model(app, model) {
                    refresh_editing_dff_preview(app);
                }
            }
            let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_ref() else {
                return true;
            };
            if dff.fracture_preview_started_at.is_some() {
                app.status_message =
                    "Reset the fracture preview before editing the intact mesh".to_string();
                return true;
            }
            if ctrl_down {
                return false;
            }
            if app.transform_mode != TransformMode::Select
                && gizmo_axis_direct_at(app, center, mouse).is_some()
            {
                return false;
            }
            if alt_down && dff.select_mode == EditingSelectMode::Vertex {
                let seed_edge = editing_pick_dff_edge(app, dff, center, mouse);
                if let Some(edge) = seed_edge {
                    let loop_vertices = dff_vertex_loop_vertices(&dff.raw, edge);
                    let material = dff_edge_material(&dff.raw, edge, dff.hovered_face);
                    let count = loop_vertices.len();
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.selected_edges.clear();
                        dff.selected_face = None;
                        dff.selected_faces.clear();
                        if shift_down {
                            if loop_vertices.iter().all(|v| dff.selected_vertices.contains(v)) {
                                for v in &loop_vertices {
                                    dff.selected_vertices.remove(v);
                                }
                            } else {
                                dff.selected_vertices.extend(loop_vertices.iter().copied());
                            }
                        } else {
                            dff.selected_vertices = loop_vertices;
                        }
                        dff.selected_vertex = dff.selected_vertices.iter().next().copied();
                        if let Some(material) = material {
                            dff.selected_material = material as usize;
                            sync_dff_uv_editor_material(dff);
                        }
                    }
                    app.status_message = format!("Selected DFF vertex loop ({count} vertices)");
                }
            } else if let Some((face, vertex)) = (dff.select_mode == EditingSelectMode::Vertex)
                .then(|| editing_hover_dff_face_vertex(app, dff, center, mouse))
                .flatten()
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff_set_single_face_selection(dff, face);
                    dff.selected_edges.clear();
                    dff.selected_vertex = Some(vertex);
                    if shift_down {
                        if !dff.selected_vertices.insert(vertex) {
                            dff.selected_vertices.remove(&vertex);
                        }
                    } else {
                        dff.selected_vertices.clear();
                        dff.selected_vertices.insert(vertex);
                    }
                    if let Some(tri) = dff.raw.triangles.get(face) {
                        dff.selected_material = tri.material as usize;
                        sync_dff_uv_editor_material(dff);
                    }
                }
                app.status_message = format!("Selected DFF face {face}, vertex {vertex}");
            } else if dff.select_mode == EditingSelectMode::Vertex {
                if editing_pick_dff_face(app, dff, center, mouse).is_none() && !shift_down {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.selected_face = None;
                        dff.selected_faces.clear();
                        dff.selected_edges.clear();
                        dff.selected_vertex = None;
                        dff.selected_vertices.clear();
                    }
                    app.status_message = "Deselected DFF selection".to_string();
                }
            } else if dff.select_mode == EditingSelectMode::Face {
                let picked_face = editing_pick_dff_face(app, dff, center, mouse);
                if let Some(face) = picked_face {
                    if alt_down {
                        let loop_faces = dff
                            .raw
                            .triangles
                            .get(face)
                            .and_then(|tri| {
                                closest_face_edge_on_screen(
                                    app,
                                    center,
                                    mouse,
                                    &dff.raw.vertices,
                                    [tri.a as usize, tri.b as usize, tri.c as usize],
                                )
                            })
                            .map(|cross_edge| dff_face_loop_faces(&dff.raw, face, cross_edge))
                            .unwrap_or_else(|| BTreeSet::from([face]));
                        let count = loop_faces.len();
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            if shift_down {
                                if loop_faces.iter().all(|f| dff.selected_faces.contains(f)) {
                                    for f in &loop_faces {
                                        dff.selected_faces.remove(f);
                                    }
                                } else {
                                    dff.selected_faces.extend(loop_faces.iter().copied());
                                }
                            } else {
                                dff.selected_faces = loop_faces;
                            }
                            dff.selected_face = if dff.selected_faces.contains(&face) {
                                Some(face)
                            } else {
                                dff.selected_faces.iter().next().copied()
                            };
                            dff.selected_edges.clear();
                            dff.selected_vertex = None;
                            if !shift_down {
                                dff.selected_vertices.clear();
                            }
                            if let Some(tri) = dff.raw.triangles.get(face) {
                                dff.selected_material = tri.material as usize;
                                sync_dff_uv_editor_material(dff);
                            }
                        }
                        app.status_message = format!("Selected DFF face loop ({count} faces)");
                    } else {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            if shift_down {
                                dff_toggle_face_selection(dff, face);
                            } else {
                                dff_set_single_face_selection(dff, face);
                            }
                            dff.selected_edges.clear();
                            dff.selected_vertex = None;
                            if let Some(tri) = dff.raw.triangles.get(face) {
                                dff.selected_material = tri.material as usize;
                                sync_dff_uv_editor_material(dff);
                            }
                            if !shift_down {
                                dff.selected_vertices.clear();
                            }
                        }
                        app.status_message = format!("Selected DFF face {face}");
                    }
                } else if !shift_down {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.selected_face = None;
                        dff.selected_faces.clear();
                        dff.selected_vertex = None;
                        dff.selected_vertices.clear();
                    }
                    app.status_message = "Deselected DFF selection".to_string();
                }
            } else if dff.select_mode == EditingSelectMode::Edge {
                if let Some(edge) = editing_pick_dff_edge(app, dff, center, mouse) {
                    let material = dff_edge_material(&dff.raw, edge, dff.hovered_face);
                    if alt_down {
                        let loop_edges = dff_edge_loop_edges(&dff.raw, edge);
                        let count = loop_edges.len();
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            if shift_down {
                                if loop_edges.iter().all(|e| dff.selected_edges.contains(e)) {
                                    for e in &loop_edges {
                                        dff.selected_edges.remove(e);
                                    }
                                } else {
                                    dff.selected_edges.extend(loop_edges.iter().copied());
                                }
                            } else {
                                dff.selected_edges = loop_edges;
                            }
                            dff.selected_vertex = None;
                            dff.selected_vertices.clear();
                            dff.selected_face = None;
                            dff.selected_faces.clear();
                            if let Some(material) = material {
                                dff.selected_material = material as usize;
                                sync_dff_uv_editor_material(dff);
                            }
                        }
                        app.status_message = format!("Selected DFF edge loop ({count} edges)");
                    } else {
                        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                            if shift_down {
                                toggle_edge_selection(&mut dff.selected_edges, edge);
                            } else {
                                dff.selected_edges.clear();
                                dff.selected_edges.insert(edge);
                            }
                            dff.selected_vertex = None;
                            dff.selected_vertices.clear();
                            dff.selected_face = None;
                            dff.selected_faces.clear();
                            if let Some(material) = material {
                                dff.selected_material = material as usize;
                                sync_dff_uv_editor_material(dff);
                            }
                        }
                        app.status_message = format!("Selected DFF edge v{}-v{}", edge.0, edge.1);
                    }
                } else if editing_pick_dff_face(app, dff, center, mouse).is_none() && !shift_down {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.selected_edges.clear();
                    }
                    app.status_message = "Deselected DFF edge selection".to_string();
                }
            }
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                sync_active_open_dff_model(dff);
            }
            return true;
        }
    }
    if let Some(EditingAsset::Col(_)) = app.editing.asset.as_ref() {
        if editing_col_generation_preset_rect().contains(mouse) {
            cycle_collision_generation_preset(app);
            return true;
        }
        if editing_col_shadow_layer_rect().contains(mouse) {
            toggle_editing_col_shadow_layer(app);
            return true;
        }
        if editing_col_generate_shadow_rect().contains(mouse) {
            request_editing_shadow_mesh_generation(app);
            return true;
        }
        if editing_col_overlay_toggle_rect().contains(mouse) {
            let has_overlay = app.editing.asset.as_ref().is_some_and(
                |asset| matches!(asset, EditingAsset::Col(col) if col.dff_overlay.is_some()),
            );
            if !has_overlay {
                refresh_editing_col_dff_overlay(app);
                if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                    col.dff_overlay_visible = col.dff_overlay.is_some();
                }
            } else if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                col.dff_overlay_visible = !col.dff_overlay_visible;
                app.status_message = if col.dff_overlay_visible {
                    "DFF overlay visible".to_string()
                } else {
                    "DFF overlay hidden".to_string()
                };
            }
            return true;
        }
        if editing_col_overlay_pick_rect().contains(mouse) {
            pick_selected_row_as_col_dff_overlay(app);
            return true;
        }
        if editing_col_overlay_match_rect().contains(mouse) {
            request_editing_collision_generation(
                app,
                app.collision_generation_preset,
                app.collision_generation_fallback_material,
            );
            return true;
        }
        if editing_col_overlay_clear_rect().contains(mouse) {
            if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                col.dff_overlay = None;
                col.dff_overlay_name = None;
                col.dff_overlay_visible = false;
            }
            app.status_message = "Cleared COL DFF overlay".to_string();
            return true;
        }
        if editing_col_safe_rect().contains(mouse) {
            let name = app.editing.asset.as_ref().and_then(|asset| {
                let EditingAsset::Col(col) = asset else {
                    return None;
                };
                Some(col.name.clone())
            });
            if let Some(name) = name {
                let safe = !app.safe_collisions.is_safe(&name);
                if app.safe_collisions.set_safe(&name, safe) {
                    app.safe_collisions_dirty = true;
                }
                app.status_message = if safe {
                    format!("{name} marked Safe; whole-scene regeneration will skip it")
                } else {
                    format!("{name} is no longer Safe")
                };
            }
            return true;
        }
        let center = editing_center_rect();
        if center.contains(mouse)
            && !ctrl_down
            && !(app.transform_mode != TransformMode::Select
                && gizmo_axis_direct_at(app, center, mouse).is_some())
        {
            // COL box face handles: clicking a box selects it; clicking a face of the
            // already-selected box starts a drag-resize of that face.
            let box_pick_enabled = app.editing.asset.as_ref().is_some_and(
                |asset| matches!(asset, EditingAsset::Col(col) if col.box_pick_enabled && !col.editing_shadow),
            );
            if let Some(pick) = box_pick_enabled
                .then(|| editing_pick_col_box_face(app, center, mouse))
                .flatten()
            {
                let already = matches!(
                    app.editing.asset.as_ref(),
                    Some(EditingAsset::Col(col))
                        if col.selected_primitive == Some(pick.primitive)
                );
                if already {
                    let before = editing_history_snapshot(app);
                    app.col_box_face_drag = Some(ColBoxFaceDrag {
                        primitive: pick.primitive,
                        axis: pick.axis,
                        side_is_max: pick.side_is_max,
                        center: pick.center,
                        half_extents: pick.half_extents,
                        axis_dir: pick.axis_dir,
                        face_origin: pick.face_origin,
                        start_mouse: mouse,
                        before,
                    });
                    app.camera.looking = false;
                    set_cursor_grab(false);
                    show_mouse(true);
                } else if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                    col.selected_primitive = Some(pick.primitive);
                    app.status_message = if pick.primitive.kind == CollisionPrimitiveKind::Cuboid {
                        format!("Selected rotated COL box {}", pick.primitive.index + 1)
                    } else {
                        format!("Selected COL box {}", pick.primitive.index + 1)
                    };
                }
                return true;
            }
        }
    }
    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_ref() {
        let center = editing_center_rect();
        if center.contains(mouse) {
            if ctrl_down {
                return false;
            }
            if app.transform_mode != TransformMode::Select
                && gizmo_axis_direct_at(app, center, mouse).is_some()
            {
                return false;
            }
            if let Some(face) = editing_pick_col_face(app, col, center, mouse)
                && let Some(primitive) = col_generated_primitive_for_face(col, face)
            {
                if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                    col.selected_primitive = Some(primitive);
                    col.selected_faces.clear();
                    col.selected_edges.clear();
                    col.selected_vertices.clear();
                }
                app.status_message = match primitive.kind {
                    CollisionPrimitiveKind::Capsule => {
                        format!("Selected COL capsule {}", primitive.index + 1)
                    }
                    CollisionPrimitiveKind::Cuboid => {
                        format!("Selected rotated COL box {}", primitive.index + 1)
                    }
                    _ => unreachable!(),
                };
                return true;
            }
            if alt_down && col.select_mode == EditingSelectMode::Vertex {
                if let Some(edge) = editing_pick_col_edge(app, col, center, mouse) {
                    let loop_vertices = col_vertex_loop_vertices(&col.mesh, edge);
                    let count = loop_vertices.len();
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        col.selected_edges.clear();
                        col.selected_faces.clear();
                        col.selected_primitive = None;
                        if shift_down {
                            if loop_vertices.iter().all(|v| col.selected_vertices.contains(v)) {
                                for v in &loop_vertices {
                                    col.selected_vertices.remove(v);
                                }
                            } else {
                                col.selected_vertices.extend(loop_vertices.iter().copied());
                            }
                        } else {
                            col.selected_vertices = loop_vertices;
                        }
                        if let Some(&first_v) = col.selected_vertices.iter().next()
                            && let Some((face, slot)) = col_face_slot_for_vertex(col, first_v)
                        {
                            col.selected_face = face;
                            col.selected_vertex = slot;
                        }
                    }
                    app.status_message = format!("Selected COL vertex loop ({count} vertices)");
                }
            } else if let Some((face, vertex)) = (col.select_mode == EditingSelectMode::Vertex)
                .then(|| editing_hover_col_face_vertex(app, col, center, mouse))
                .flatten()
            {
                if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                    col.selected_face = face;
                    col.selected_vertex = vertex;
                    col.selected_edges.clear();
                    col.selected_primitive = None;
                    if let Some(face_ref) = col.mesh.faces.get(face) {
                        let vertex_idx =
                            collision_selected_vertex_index_from_face(face_ref, vertex);
                        if shift_down {
                            if !col.selected_vertices.insert(vertex_idx) {
                                col.selected_vertices.remove(&vertex_idx);
                            }
                        } else {
                            col.selected_faces.clear();
                            col.selected_vertices.clear();
                            col.selected_vertices.insert(vertex_idx);
                        }
                    }
                }
                app.status_message = format!("Selected COL face {face}, vertex {}", vertex + 1);
            } else if col.select_mode == EditingSelectMode::Vertex {
                if editing_pick_col_face(app, col, center, mouse).is_none() && !shift_down {
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        col_clear_selection(col);
                    }
                    app.status_message = "Deselected COL selection".to_string();
                }
            } else if col.select_mode == EditingSelectMode::Face {
                let picked_face = editing_pick_col_face(app, col, center, mouse);
                if let Some(face) = picked_face {
                    if alt_down {
                        let loop_faces = col
                            .mesh
                            .faces
                            .get(face)
                            .and_then(|f| {
                                closest_face_edge_on_screen(
                                    app,
                                    center,
                                    mouse,
                                    &col.mesh.vertices,
                                    [f.a as usize, f.b as usize, f.c as usize],
                                )
                            })
                            .map(|cross_edge| col_face_loop_faces(&col.mesh, face, cross_edge))
                            .unwrap_or_else(|| BTreeSet::from([face]));
                        let count = loop_faces.len();
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            if shift_down {
                                if loop_faces.iter().all(|f| col.selected_faces.contains(f)) {
                                    for f in &loop_faces {
                                        col.selected_faces.remove(f);
                                    }
                                } else {
                                    col.selected_faces.extend(loop_faces.iter().copied());
                                }
                            } else {
                                col.selected_faces = loop_faces;
                            }
                            col.selected_face = if col.selected_faces.contains(&face) {
                                face
                            } else {
                                col.selected_faces.iter().next().copied().unwrap_or(0)
                            };
                            col.selected_edges.clear();
                            col.selected_vertex = 0;
                            col.selected_primitive = None;
                            if !shift_down {
                                col.selected_vertices.clear();
                            }
                        }
                        app.status_message = format!("Selected COL face loop ({count} faces)");
                    } else {
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            if shift_down {
                                col_toggle_face_selection(col, face);
                            } else {
                                col_set_single_face_selection(col, face);
                            }
                            col.selected_edges.clear();
                            col.selected_vertex = 0;
                            if !shift_down {
                                col.selected_vertices.clear();
                            }
                        }
                        app.status_message = format!("Selected COL face {face}");
                    }
                } else if !shift_down {
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        col_clear_selection(col);
                    }
                    app.status_message = "Deselected COL selection".to_string();
                }
            } else if col.select_mode == EditingSelectMode::Edge {
                if let Some(edge) = editing_pick_col_edge(app, col, center, mouse) {
                    if alt_down {
                        let loop_edges = col_edge_loop_edges(&col.mesh, edge);
                        let count = loop_edges.len();
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            if shift_down {
                                if loop_edges.iter().all(|e| col.selected_edges.contains(e)) {
                                    for e in &loop_edges {
                                        col.selected_edges.remove(e);
                                    }
                                } else {
                                    col.selected_edges.extend(loop_edges.iter().copied());
                                }
                            } else {
                                col.selected_edges = loop_edges;
                            }
                            col.selected_vertices.clear();
                            col.selected_faces.clear();
                            col.selected_primitive = None;
                        }
                        app.status_message = format!("Selected COL edge loop ({count} edges)");
                    } else {
                        if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                            if shift_down {
                                toggle_edge_selection(&mut col.selected_edges, edge);
                            } else {
                                col.selected_edges.clear();
                                col.selected_edges.insert(edge);
                            }
                            col.selected_vertices.clear();
                            col.selected_faces.clear();
                            col.selected_primitive = None;
                        }
                        app.status_message = format!("Selected COL edge v{}-v{}", edge.0, edge.1);
                    }
                } else if editing_pick_col_face(app, col, center, mouse).is_none() && !shift_down {
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        col.selected_edges.clear();
                    }
                    app.status_message = "Deselected COL edge selection".to_string();
                }
            }
            return true;
        }
    }
    if editing_img_choose_rect().contains(mouse) {
        open_editing_img_picker(app);
        return true;
    }
    if editing_img_open_archive_rect().contains(mouse) {
        open_external_editing_img_picker(app);
        return true;
    }
    if editing_create_dff_rect().contains(mouse) {
        start_create_empty_dff(app);
        return true;
    }
    if editing_img_save_rect().contains(mouse) {
        editing_save_img(app);
        return true;
    }
    if editing_archive_visible() && editing_merge_img_rect().contains(mouse) {
        open_editing_merge_img_picker(app);
        return true;
    }
    if editing_select_vertex_mode_rect().contains(mouse) {
        match app.editing.asset.as_mut() {
            Some(EditingAsset::Dff(dff)) => dff.select_mode = EditingSelectMode::Vertex,
            Some(EditingAsset::Col(col)) => col.select_mode = EditingSelectMode::Vertex,
            _ => return false,
        }
        app.status_message = "Editing selection mode: Vertex".to_string();
        return true;
    }
    if editing_select_edge_mode_rect().contains(mouse) {
        app.status_message = match app.editing.asset.as_mut() {
            Some(EditingAsset::Dff(dff)) => {
                dff.select_mode = EditingSelectMode::Edge;
                "Editing selection mode: Edge (authored sharp edges are magenta)".to_string()
            }
            Some(EditingAsset::Col(col)) => {
                col.select_mode = EditingSelectMode::Edge;
                "Editing selection mode: Edge".to_string()
            }
            _ => return false,
        };
        return true;
    }
    if editing_select_face_mode_rect().contains(mouse) {
        match app.editing.asset.as_mut() {
            Some(EditingAsset::Dff(dff)) => dff.select_mode = EditingSelectMode::Face,
            Some(EditingAsset::Col(col)) => col.select_mode = EditingSelectMode::Face,
            _ => return false,
        }
        app.status_message = "Editing selection mode: Face".to_string();
        return true;
    }
    let filtered = editing_filtered_indices(app);
    let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
    for row in 0..visible {
        if editing_archive_visible() && editing_row_rect(row).contains(mouse) {
            let idx = app.editing.scroll.floor() as usize + row;
            if idx < filtered.len() {
                app.editing.selected_row = idx;
            }
            return true;
        }
    }
    if editing_archive_visible() && editing_open_entry_rect().contains(mouse) {
        editing_open_selected_asset(app);
        return true;
    }
    if editing_archive_visible() && editing_add_entry_rect().contains(mouse) {
        open_editing_add_entry_picker(app);
        return true;
    }
    if editing_archive_visible() && editing_replace_entry_rect().contains(mouse) {
        open_editing_replace_entry_picker(app);
        return true;
    }
    if editing_archive_visible() && editing_delete_entry_rect().contains(mouse) {
        editing_delete_selected_entry(app);
        return true;
    }
    if editing_archive_visible() && editing_extract_entry_rect().contains(mouse) {
        open_editing_extract_entry_picker(app);
        return true;
    }
    if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
        let list = editing_txd_list_rect();
        let filtered = editing_txd_filtered_indices(txd, &app.material_classes);
        let visible = (list.h / 32.0).floor().max(1.0) as usize;
        let start = (txd.scroll.floor() as usize).min(filtered.len().saturating_sub(visible));
        for row in 0..visible {
            let rect = Rect::new(list.x, list.y + row as f32 * 32.0, list.w - 10.0, 28.0);
            if rect.contains(mouse) {
                if let Some(index) = filtered.get(start + row) {
                    txd.selected = *index;
                    editing_update_txd_preview(app);
                }
                return true;
            }
        }
        if editing_txd_add_rect().contains(mouse) {
            open_editing_txd_texture_picker(app, false);
            return true;
        }
        if editing_txd_import_folder_rect().contains(mouse) {
            open_editing_txd_folder_picker(app);
            return true;
        }
        if editing_txd_replace_rect().contains(mouse) {
            open_editing_txd_texture_picker(app, true);
            return true;
        }
        if editing_txd_rename_rect().contains(mouse) {
            open_txd_texture_rename_dialog(app);
            return true;
        }
        if editing_txd_export_all_rect().contains(mouse) {
            open_editing_txd_export_all_picker(app);
            return true;
        }
    }
    let uv_anim_picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.uv_anim_picker_open
    );
    let dff_2dfx_type_picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_type_picker_open
    );
    let dff_2dfx_corona_preset_picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_corona_preset_picker_open
    );
    if dff_2dfx_corona_preset_picker_open {
        let popup = editing_dff_2dfx_corona_preset_picker_rect();
        if editing_dff_2dfx_corona_preset_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_corona_preset_picker_open = false;
            }
            return true;
        }
        let list = editing_dff_2dfx_corona_preset_list_rect();
        if list.contains(mouse) {
            let row_h = 42.0;
            let row = ((mouse.y - list.y) / row_h).floor() as usize;
            if row < DFF_CORONA_PRESETS.len() {
                let before = editing_history_snapshot(app);
                if add_dff_2dfx_corona_preset(app, row) {
                    commit_editing_history(app, "Add DFF Corona Preset", before);
                }
            }
            return true;
        }
        if !popup.contains(mouse)
            && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
        {
            dff.dff_2dfx_corona_preset_picker_open = false;
        }
        return true;
    }
    if dff_2dfx_type_picker_open {
        let popup = editing_dff_2dfx_type_picker_rect();
        if editing_dff_2dfx_type_picker_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_type_picker_open = false;
                dff.dff_2dfx_pending_add_position = None;
            }
            return true;
        }
        let list = editing_dff_2dfx_type_picker_list_rect();
        if list.contains(mouse) {
            let picked = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => {
                    let types = dff_2dfx_filtered_types(&dff.dff_2dfx_type_picker_search);
                    let row_h = 28.0;
                    let visible = (list.h / row_h).floor().max(1.0) as usize;
                    let max_start = types.len().saturating_sub(visible) as f32;
                    let start = dff
                        .dff_2dfx_type_picker_scroll
                        .floor()
                        .max(0.0)
                        .min(max_start) as usize;
                    let row = ((mouse.y - list.y) / row_h).floor() as usize;
                    types.get(start + row).map(|(id, _)| *id)
                }
                _ => None,
            };
            if let Some(effect_id) = picked {
                let edits_selected_effect = matches!(
                    app.editing.asset.as_ref(),
                    Some(EditingAsset::Dff(dff)) if dff.selected_2dfx.is_some()
                );
                let before = editing_history_snapshot(app);
                let changed = if edits_selected_effect {
                    set_selected_dff_2dfx_type(app, effect_id)
                } else {
                    add_dff_2dfx_of_type(app, effect_id)
                };
                if changed {
                    commit_editing_history(
                        app,
                        if edits_selected_effect {
                            "Set DFF 2DFX Type"
                        } else {
                            "Add DFF 2DFX"
                        },
                        before,
                    );
                }
            }
            return true;
        }
        if !popup.contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_type_picker_open = false;
                dff.dff_2dfx_pending_add_position = None;
            }
        }
        return true;
    }
    let dff_2dfx_payload_editor_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.dff_2dfx_payload_editor_open
    );
    if dff_2dfx_payload_editor_open {
        let popup = editing_dff_2dfx_payload_editor_rect();
        if editing_dff_2dfx_payload_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_payload_editor_open = false;
            }
            return true;
        }
        if editing_dff_2dfx_payload_apply_rect().contains(mouse) {
            let before = editing_history_snapshot(app);
            if apply_selected_dff_2dfx_payload_hex(app) {
                commit_editing_history(app, "Edit DFF 2DFX Payload", before);
            }
            return true;
        }
        let particle_picker_open = matches!(
            app.editing.asset.as_ref(),
            Some(EditingAsset::Dff(dff)) if dff_2dfx_active_payload_is_particle_name(dff)
        );
        if particle_picker_open {
            let picker = editing_dff_2dfx_particle_picker_rect();
            if picker.contains(mouse) {
                let picked = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => {
                        let names = dff_2dfx_particle_name_options(app, dff);
                        let row_h = 26.0;
                        let visible = (picker.h / row_h).floor().max(1.0) as usize;
                        let max_start = names.len().saturating_sub(visible) as f32;
                        let start = dff
                            .dff_2dfx_particle_picker_scroll
                            .floor()
                            .max(0.0)
                            .min(max_start) as usize;
                        let row = ((mouse.y - picker.y) / row_h).floor() as usize;
                        names.get(start + row).cloned()
                    }
                    _ => None,
                };
                if let Some(name) = picked {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        if let Some(active) = dff.dff_2dfx_payload_active_field {
                            if let Some(value) = dff.dff_2dfx_payload_fields.get_mut(active) {
                                *value = name;
                            }
                        }
                    }
                }
                return true;
            }
        }
        let list = editing_dff_2dfx_payload_text_rect();
        if list.contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                let row_h = 34.0;
                let visible = (list.h / row_h).floor().max(1.0) as usize;
                let max_start = dff.dff_2dfx_payload_fields.len().saturating_sub(visible) as f32;
                let start = dff
                    .dff_2dfx_payload_field_scroll
                    .floor()
                    .max(0.0)
                    .min(max_start) as usize;
                let row = ((mouse.y - list.y) / row_h).floor() as usize;
                let idx = start + row;
                if idx < dff.dff_2dfx_payload_fields.len() {
                    dff.dff_2dfx_payload_active_field = Some(idx);
                    dff.dff_2dfx_particle_picker_scroll = 0.0;
                }
            }
            return true;
        }
        if !popup.contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.dff_2dfx_payload_editor_open = false;
            }
        }
        return true;
    }
    if uv_anim_picker_open {
        let popup = editing_dff_uv_anim_picker_rect();
        if editing_dff_uv_anim_picker_close_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_anim_picker_open = false;
            }
            return true;
        }
        if editing_dff_uv_anim_picker_apply_rect().contains(mouse) {
            let typed = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => dff.uv_anim_picker_search.clone(),
                _ => String::new(),
            };
            let before = editing_history_snapshot(app);
            if assign_selected_material_uv_animation(app, &typed) {
                commit_editing_history(app, "Assign UV Animation", before);
            }
            return true;
        }
        if editing_dff_uv_anim_picker_gif_rect().contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_anim_picker_open = false;
            }
            start_dff_gif_anim_browse(app);
            return true;
        }
        let list = editing_dff_uv_anim_picker_list_rect();
        if list.contains(mouse) {
            let picked = match app.editing.asset.as_ref() {
                Some(EditingAsset::Dff(dff)) => {
                    let names = editing_dff_filtered_uv_anim_options(dff);
                    let row_h = 26.0;
                    let visible = (list.h / row_h).floor().max(1.0) as usize;
                    let max_start = names.len().saturating_sub(visible) as f32;
                    let start = dff.uv_anim_picker_scroll.floor().max(0.0).min(max_start) as usize;
                    let row = ((mouse.y - list.y) / row_h).floor() as usize;
                    names.get(start + row).cloned()
                }
                _ => None,
            };
            if let Some(name) = picked {
                let before = editing_history_snapshot(app);
                if assign_selected_material_uv_animation(app, &name) {
                    commit_editing_history(app, "Assign UV Animation", before);
                }
            }
            return true;
        }
        if !popup.contains(mouse) {
            if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                dff.uv_anim_picker_open = false;
            }
        }
        return true;
    }
    let selected_emitter = selected_material_emitter(app);
    let lighting_entry_count = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => dff_face_emitter_entries(app, &dff.name).len(),
        _ => 0,
    };
    if let Some(layout) = match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(dff)) => Some(dff_panel_layout(
            dff,
            selected_emitter,
            lighting_entry_count,
        )),
        _ => None,
    } {
        // Pinned footer buttons.
        if layout.generate_collision.contains(mouse) {
            request_editing_collision_generation(
                app,
                app.collision_generation_preset,
                app.collision_generation_fallback_material,
            );
            return true;
        }
        if layout.flip_normals.contains(mouse) {
            let before = editing_history_snapshot(app);
            editing_flip_dff_normals(app);
            commit_editing_history(app, "Flip DFF Normals", before);
            return true;
        }
        if layout.stage.contains(mouse) {
            editing_confirm_normalized_rewrite_and_stage(app);
            return true;
        }
        if layout.content.contains(mouse) {
            // Section headers toggle collapse.
            for section in DFF_SECTIONS {
                let idx = section as usize;
                if layout.headers[idx].contains(mouse) {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.panel_collapsed[idx] = !dff.panel_collapsed[idx];
                        let max_scroll = dff_panel_max_scroll(&dff_panel_layout(
                            dff,
                            selected_emitter,
                            lighting_entry_count,
                        ));
                        dff.panel_scroll = dff.panel_scroll.min(max_scroll);
                    }
                    return true;
                }
            }
            // 2DFX rows.
            for (idx, rect) in layout.rows_2dfx.iter().enumerate() {
                if rect.contains(mouse) {
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        dff.selected_2dfx = Some(idx);
                        dff.selected_face = None;
                        dff.selected_faces.clear();
                        dff.selected_edges.clear();
                        dff.selected_vertex = None;
                        dff.selected_vertices.clear();
                    }
                    return true;
                }
            }
            if layout.add_2dfx.is_some_and(|rect| rect.contains(mouse)) {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.dff_2dfx_pending_add_position = dff
                        .selected_2dfx
                        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
                        .map(|effect| effect.position);
                    dff.selected_2dfx = None;
                    dff.dff_2dfx_type_picker_open = true;
                    dff.dff_2dfx_corona_preset_picker_open = false;
                    dff.dff_2dfx_type_picker_search.clear();
                    dff.dff_2dfx_type_picker_scroll = 0.0;
                    dff.dff_2dfx_payload_editor_open = false;
                }
                return true;
            }
            if layout
                .add_2dfx_corona_preset
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.dff_2dfx_corona_preset_picker_open = true;
                    dff.dff_2dfx_type_picker_open = false;
                    dff.dff_2dfx_payload_editor_open = false;
                }
                return true;
            }
            if layout.delete_2dfx.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                editing_delete_selected_dff_2dfx(app);
                commit_editing_history(app, "Delete DFF 2DFX", before);
                return true;
            }
            if layout.type_2dfx.is_some_and(|rect| rect.contains(mouse)) {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.dff_2dfx_pending_add_position = None;
                    dff.dff_2dfx_type_picker_open = true;
                    dff.dff_2dfx_corona_preset_picker_open = false;
                    dff.dff_2dfx_type_picker_search.clear();
                    dff.dff_2dfx_type_picker_scroll = 0.0;
                    dff.dff_2dfx_payload_editor_open = false;
                }
                return true;
            }
            if layout.payload_2dfx.is_some_and(|rect| rect.contains(mouse)) {
                open_selected_dff_2dfx_payload_editor(app);
                return true;
            }
            if layout
                .regenerate_2dfx_coronas
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if regenerate_dff_2dfx_coronas(app) {
                    commit_editing_history(app, "Regenerate DFF 2DFX Coronas", before);
                }
                return true;
            }
            for (group, rect) in layout.fracture_rows.iter().enumerate() {
                if rect.contains(mouse) {
                    select_editing_dff_fracture_zone(app, group);
                    return true;
                }
            }
            if layout
                .generate_fractures
                .is_some_and(|rect| rect.contains(mouse))
            {
                request_automatic_fracture_generation(app);
                return true;
            }
            if layout
                .manual_fracture_zone
                .is_some_and(|rect| rect.contains(mouse))
            {
                request_manual_fracture_zone(app);
                return true;
            }
            if layout
                .fracture_origin
                .is_some_and(|rect| rect.contains(mouse))
            {
                toggle_editing_dff_fracture_origin(app);
                return true;
            }
            if layout
                .clear_fractures
                .is_some_and(|rect| rect.contains(mouse))
            {
                clear_editing_dff_fractures(app);
                return true;
            }
            if layout
                .simulate_fractures
                .is_some_and(|rect| rect.contains(mouse))
            {
                toggle_editing_dff_fracture_preview(app);
                return true;
            }
            if layout.generate_lod.is_some_and(|rect| rect.contains(mouse)) {
                request_editing_dff_lod(app);
                return true;
            }
            if layout.optimize_dff.is_some_and(|rect| rect.contains(mouse)) {
                open_dff_optimize_dialog(app);
                return true;
            }
            if layout.pair_txd.is_some_and(|rect| rect.contains(mouse)) {
                start_editing_dff_txd_pair_browse(app);
                return true;
            }
            // Face-lighting rows select the complete linked face set.
            for (row, rect) in layout.lighting_rows.iter().enumerate() {
                if !rect.contains(mouse) {
                    continue;
                }
                let entry = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => {
                        dff_face_emitter_entries(app, &dff.name).get(row).cloned()
                    }
                    _ => None,
                };
                if let Some((_, faces, _)) = entry
                    && let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut()
                {
                    dff.select_mode = EditingSelectMode::Face;
                    dff.selected_faces = faces.iter().copied().collect();
                    dff.selected_face = faces.last().copied();
                    dff.selected_edges.clear();
                    dff.selected_vertex = None;
                    dff.selected_vertices.clear();
                    dff.selected_2dfx = None;
                    if let Some(material) = dff
                        .selected_face
                        .and_then(|face| dff.raw.triangles.get(face))
                        .map(|triangle| triangle.material as usize)
                    {
                        dff.selected_material = material;
                        sync_dff_uv_editor_material(dff);
                    }
                    app.status_message = format!(
                        "Selected face lighting {} ({} face{})",
                        row + 1,
                        faces.len(),
                        if faces.len() == 1 { "" } else { "s" }
                    );
                }
                return true;
            }
            // Material rows.
            if layout
                .vehicle_convert
                .is_some_and(|rect| rect.contains(mouse))
            {
                convert_editing_dff_to_vehicle(app);
                return true;
            }
            if layout
                .vehicle_validate
                .is_some_and(|rect| rect.contains(mouse))
            {
                let (issues, name, generated_collision) = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => (
                        vehicle_validation_issues(&dff.raw),
                        dff.name.clone(),
                        dff.vehicle_collision_override.is_some(),
                    ),
                    _ => return true,
                };
                let has_collision = generated_collision
                    || editing_dff_source_bytes(app, &name).is_some_and(|source| {
                        parse_embedded_vehicle_collision(&source, &name).is_some()
                    });
                let errors = issues
                    .iter()
                    .filter(|issue| issue.severity == VehicleValidationSeverity::Error)
                    .count();
                let warnings = issues.len().saturating_sub(errors) + usize::from(!has_collision);
                app.status_message = if errors == 0 && warnings == 0 {
                    "Vehicle validation passed with no issues".to_string()
                } else {
                    format!(
                        "Vehicle validation: {errors} error{}, {warnings} warning{}{}",
                        if errors == 1 { "" } else { "s" },
                        if warnings == 1 { "" } else { "s" },
                        if has_collision {
                            ""
                        } else {
                            " (embedded collision missing)"
                        }
                    )
                };
                return true;
            }
            if let Some(list) = layout.vehicle_frame_list
                && list.contains(mouse)
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    let visible = layout.vehicle_frame_visible.max(1);
                    let max_start = dff.raw.frames.len().saturating_sub(visible);
                    let start = (dff.vehicle_frame_scroll.floor().max(0.0) as usize).min(max_start);
                    let row = ((mouse.y - list.y) / DFF_LIGHT_ROW_H).floor().max(0.0) as usize;
                    if start + row < dff.raw.frames.len() {
                        dff.selected_vehicle_frame = start + row;
                    }
                }
                return true;
            }
            if layout
                .vehicle_add_dummy
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.vehicle_dummy_preset_picker_open = true;
                    dff.vehicle_material_preset_picker_open = false;
                }
                return true;
            }
            if layout
                .vehicle_parent_component
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if parent_selected_component_to_vehicle_dummy(app) {
                    commit_editing_history(app, "Parent Vehicle Component", before);
                    refresh_editing_dff_preview(app);
                }
                return true;
            }
            if layout
                .vehicle_position_dummy
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if position_selected_vehicle_dummy_from_selection(app) {
                    commit_editing_history(app, "Position Vehicle Dummy", before);
                    refresh_editing_dff_preview(app);
                }
                return true;
            }
            if layout
                .vehicle_generate_collision
                .is_some_and(|rect| rect.contains(mouse))
            {
                generate_editing_vehicle_collision(app);
                return true;
            }
            if layout
                .vehicle_generate_vlo
                .is_some_and(|rect| rect.contains(mouse))
            {
                generate_editing_vehicle_vlo(app);
                return true;
            }
            if layout
                .vehicle_preview_lights
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.vehicle_preview.lights_on = !dff.vehicle_preview.lights_on;
                }
                refresh_editing_dff_preview(app);
                app.status_message = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) if dff.vehicle_preview.lights_on => {
                        "Vehicle light preview enabled".to_string()
                    }
                    _ => "Vehicle light preview disabled".to_string(),
                };
                return true;
            }
            if layout
                .vehicle_material_preset
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.vehicle_material_preset_picker_open = true;
                    dff.vehicle_dummy_preset_picker_open = false;
                }
                return true;
            }
            if let Some(list) = layout.material_list {
                if list.contains(mouse) {
                    app.editing.nested_scroll_focus = Some(EditingNestedScrollFocus::DffMaterials);
                    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                        let total = dff_material_slot_count(&dff.raw);
                        let visible = layout.material_visible.max(1);
                        let max_start = total.saturating_sub(visible);
                        let start = (dff.material_scroll.floor().max(0.0) as usize).min(max_start);
                        let row = ((mouse.y - list.y) / DFF_MAT_ROW_H).floor().max(0.0) as usize;
                        let material = start + row;
                        if material < total {
                            dff.selected_material = material;
                            dff.selected_2dfx = None;
                            sync_dff_uv_editor_material(dff);
                        }
                    }
                    return true;
                }
            }
            if layout.view_texture.is_some_and(|rect| rect.contains(mouse)) {
                open_dff_texture_view_dialog(app);
                return true;
            }
            if layout
                .select_material_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let target = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => Some((dff.name.clone(), dff.selected_material)),
                    _ => None,
                };
                if let Some((dff_name, material)) = target {
                    editing_select_all_dff_material_faces(app, &dff_name, material);
                }
                return true;
            }
            if layout
                .rename_texture
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_texture_rename_dialog(app);
                return true;
            }
            if layout
                .duplicate_texture
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_texture_duplicate_dialog(app);
                return true;
            }
            if layout
                .set_material_texture_from_txd
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_material_texture_picker(app);
                return true;
            }
            if layout
                .set_material_texture_browse
                .is_some_and(|rect| rect.contains(mouse))
            {
                start_dff_material_texture_browse(app);
                return true;
            }
            if layout
                .new_material_for_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_create_material_for_selected_faces(app) {
                    commit_editing_history(app, "Create DFF Material", before);
                }
                return true;
            }
            if layout
                .assign_material_to_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_assign_selected_material_to_faces(app) {
                    commit_editing_history(app, "Assign DFF Material", before);
                }
                return true;
            }
            if layout
                .delete_unused_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot_with_material_sidecars(app);
                if editing_remove_unused_dff_materials(app) {
                    commit_editing_history(app, "Remove Unused DFF Materials", before);
                }
                return true;
            }
            if let Some(presets) = layout.material_color_presets {
                for (idx, rect) in presets.iter().enumerate() {
                    if rect.contains(mouse) {
                        let before = editing_history_snapshot(app);
                        if editing_apply_dff_material_preset(
                            app,
                            Some(DFF_MATERIAL_COLOR_PRESETS[idx]),
                            None,
                        ) {
                            commit_editing_history(app, "Set DFF Material Color", before);
                        }
                        return true;
                    }
                }
            }
            if let Some(presets) = layout.material_alpha_presets {
                for (idx, rect) in presets.iter().enumerate() {
                    if rect.contains(mouse) {
                        let before = editing_history_snapshot(app);
                        if editing_apply_dff_material_preset(
                            app,
                            None,
                            Some(DFF_MATERIAL_ALPHA_PRESETS[idx]),
                        ) {
                            commit_editing_history(app, "Set DFF Material Alpha", before);
                        }
                        return true;
                    }
                }
            }
            if layout
                .collision_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    let texture = dff
                        .raw
                        .material_textures
                        .get(dff.selected_material)
                        .map(String::as_str)
                        .unwrap_or("");
                    if texture.trim().is_empty() {
                        app.status_message =
                            "The selected DFF material has no texture to classify.".to_string();
                    } else {
                        dff.collision_material_picker_open = true;
                        dff.collision_material_picker_search.clear();
                        dff.collision_material_picker_scroll = 0.0;
                        if dff.txd_context.is_none() {
                            dff.collision_material_picker_scope =
                                CollisionMaterialAssignmentScope::GlobalName;
                        }
                        drain_text_input();
                    }
                }
                return true;
            }
            if layout
                .shadow_casting_toggle
                .is_some_and(|rect| rect.contains(mouse))
            {
                toggle_selected_shadow_casting(app);
                return true;
            }
            if layout
                .shadow_casting_scope
                .is_some_and(|rect| rect.contains(mouse))
            {
                toggle_selected_shadow_casting_scope(app);
                return true;
            }
            if layout
                .emitter_target
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.emitter_targets_faces = !dff.emitter_targets_faces;
                    app.status_message = if dff.emitter_targets_faces {
                        "Emitter controls now target the selected faces".to_string()
                    } else {
                        "Emitter controls now target the selected material or texture".to_string()
                    };
                }
                return true;
            }
            if layout
                .emitter_toggle
                .is_some_and(|rect| rect.contains(mouse))
            {
                let enabled = !selected_material_emitter(app).enabled;
                if update_selected_emitters(app, |emitter| emitter.enabled = enabled) {
                    persist_material_emitter_edit(app, "Updated material light emitter");
                }
                return true;
            }
            if layout
                .emitter_source
                .is_some_and(|rect| rect.contains(mouse))
            {
                if update_selected_emitters(app, |emitter| {
                    if emitter.use_material_color {
                        emitter.use_material_color = false;
                        emitter.use_temperature = false;
                    } else if !emitter.use_temperature {
                        emitter.use_temperature = true;
                    } else {
                        emitter.use_temperature = false;
                        emitter.use_material_color = true;
                    }
                }) {
                    persist_material_emitter_edit(app, "Updated emitter color source");
                }
                return true;
            }
            if layout
                .emitter_scope
                .is_some_and(|rect| rect.contains(mouse))
            {
                toggle_selected_material_emitter_scope(app);
                return true;
            }
            if layout
                .emitter_cast_mode
                .is_some_and(|rect| rect.contains(mouse))
            {
                let mode = match selected_material_emitter(app).cast_mode {
                    MaterialEmitterCastMode::Face => MaterialEmitterCastMode::Point,
                    MaterialEmitterCastMode::Point => MaterialEmitterCastMode::Face,
                };
                if update_selected_emitters(app, |emitter| emitter.cast_mode = mode) {
                    persist_material_emitter_edit(
                        app,
                        match mode {
                            MaterialEmitterCastMode::Face => "Emitter casting mode changed to Face",
                            MaterialEmitterCastMode::Point => {
                                "Emitter casting mode changed to Point"
                            }
                        },
                    );
                }
                return true;
            }
            if layout
                .emitter_casts_shadow
                .is_some_and(|rect| rect.contains(mouse))
            {
                let casts_shadow = !selected_material_emitter(app).casts_shadow;
                if update_selected_emitters(app, |emitter| emitter.casts_shadow = casts_shadow) {
                    persist_material_emitter_edit(
                        app,
                        if casts_shadow {
                            "Area emitter shadows enabled"
                        } else {
                            "Area emitter shadows disabled"
                        },
                    );
                }
                return true;
            }
            if layout.emitter_day.is_some_and(|rect| rect.contains(mouse)) {
                let enabled = !selected_material_emitter(app).day;
                if update_selected_emitters(app, |emitter| emitter.day = enabled) {
                    persist_material_emitter_edit(app, "Updated emitter day mode");
                }
                return true;
            }
            if layout
                .emitter_night
                .is_some_and(|rect| rect.contains(mouse))
            {
                let enabled = !selected_material_emitter(app).night;
                if update_selected_emitters(app, |emitter| emitter.night = enabled) {
                    persist_material_emitter_edit(app, "Updated emitter night mode");
                }
                return true;
            }
            if layout
                .emitter_inversed
                .is_some_and(|rect| rect.contains(mouse))
            {
                let inversed = !selected_material_emitter(app).emit_inversed;
                if update_selected_emitters(app, |emitter| emitter.emit_inversed = inversed) {
                    persist_material_emitter_edit(app, "Updated inversed emission");
                }
                return true;
            }
            // Face texture.
            if layout.tex_from_txd.is_some_and(|rect| rect.contains(mouse)) {
                open_dff_face_texture_picker(app);
                return true;
            }
            if layout.tex_browse.is_some_and(|rect| rect.contains(mouse)) {
                start_dff_face_texture_browse(app);
                return true;
            }
            // Material animation.
            if layout.anim_assign.is_some_and(|rect| rect.contains(mouse)) {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.uv_anim_picker_open = true;
                    dff.uv_anim_picker_search.clear();
                    dff.uv_anim_picker_scroll = 0.0;
                    dff.texture_picker_open = false;
                }
                return true;
            }
            if layout.anim_clear.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if clear_selected_material_uv_animation(app) {
                    commit_editing_history(app, "Clear UV Animation", before);
                }
                return true;
            }
            if layout
                .anim_continuous
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if toggle_selected_material_uv_animation_continuous(app) {
                    commit_editing_history(app, "Toggle Continuous UV Animation", before);
                }
                return true;
            }
            if let Some(speed) = layout.anim_speed {
                for (idx, rect) in speed.iter().enumerate() {
                    if rect.contains(mouse) {
                        let before = editing_history_snapshot(app);
                        if adjust_selected_material_uv_animation_speed(app, idx == 1) {
                            commit_editing_history(app, "Adjust UV Animation Speed", before);
                        }
                        return true;
                    }
                }
            }
            if let Some(motion) = layout.anim_motion {
                for (idx, rect) in motion.iter().enumerate() {
                    if rect.contains(mouse) {
                        let before = editing_history_snapshot(app);
                        if adjust_selected_material_uv_animation_motion(app, idx / 2, idx % 2 == 1)
                        {
                            commit_editing_history(app, "Adjust UV Animation", before);
                        }
                        return true;
                    }
                }
            }
            // UV tools.
            if layout
                .uv_editor_open
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_uv_editor(app);
                return true;
            }
            if let Some(nudge) = layout.uv_nudge {
                for (idx, rect) in nudge.iter().enumerate() {
                    if rect.contains(mouse) {
                        let sign = if idx % 2 == 1 { 0.05 } else { -0.05 };
                        let delta = if idx / 2 == 0 {
                            (sign, 0.0)
                        } else {
                            (0.0, sign)
                        };
                        let before = editing_history_snapshot(app);
                        if editing_nudge_selected_dff_uvs(app, delta.0, delta.1) {
                            commit_editing_history(app, "Nudge DFF UVs", before);
                        }
                        return true;
                    }
                }
            }
            if let Some(scale) = layout.uv_scale {
                for (idx, rect) in scale.iter().enumerate() {
                    if rect.contains(mouse) {
                        let factor = if idx == 0 { 1.0 / 1.1 } else { 1.1 };
                        let before = editing_history_snapshot(app);
                        if editing_transform_selected_dff_uvs(app, factor, 0.0) {
                            commit_editing_history(app, "Scale DFF UVs", before);
                        }
                        return true;
                    }
                }
            }
            if let Some(rotate) = layout.uv_rotate {
                for (idx, rect) in rotate.iter().enumerate() {
                    if rect.contains(mouse) {
                        let degrees = if idx == 0 { -15.0 } else { 15.0 };
                        let before = editing_history_snapshot(app);
                        if editing_transform_selected_dff_uvs(app, 1.0, degrees) {
                            commit_editing_history(app, "Rotate DFF UVs", before);
                        }
                        return true;
                    }
                }
            }
            if layout
                .uv_blend_neighbors
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_blend_selected_dff_uvs_with_neighbors(app) {
                    commit_editing_history(app, "Blend DFF UVs with neighbors", before);
                }
                return true;
            }
            if layout
                .uv_unwrap_face
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_unwrap_selected_dff_uvs(app, false) {
                    commit_editing_history(app, "Unwrap DFF UVs", before);
                }
                return true;
            }
            if layout
                .uv_unwrap_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_unwrap_selected_dff_uvs(app, true) {
                    commit_editing_history(app, "Unwrap DFF Material UVs", before);
                }
                return true;
            }
            if layout
                .uv_face_aligned_unwrap
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_face_aligned_unwrap_selected_dff_uvs(app) {
                    commit_editing_history(app, "Face-Aligned Unwrap DFF UVs", before);
                }
                return true;
            }
            if layout
                .uv_box_unwrap_face
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_box_unwrap_selected_dff_uvs(app, false) {
                    commit_editing_history(app, "Box Unwrap DFF UVs", before);
                }
                return true;
            }
            if layout
                .uv_box_unwrap_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_box_unwrap_selected_dff_uvs(app, true) {
                    commit_editing_history(app, "Box Unwrap DFF Material UVs", before);
                }
                return true;
            }
            if layout
                .uv_cliff_unwrap_face
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_cliff_wrap_unwrap_selected_dff_uvs(app, false) {
                    commit_editing_history(app, "Cliff-Wrap Unwrap DFF UVs", before);
                }
                return true;
            }
            if layout
                .uv_cliff_unwrap_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_cliff_wrap_unwrap_selected_dff_uvs(app, true) {
                    commit_editing_history(app, "Cliff-Wrap Unwrap DFF Material UVs", before);
                }
                return true;
            }
            // Mesh tools.
            if layout
                .mesh_import_set
                .is_some_and(|rect| rect.contains(mouse))
            {
                start_dff_face_texture_browse(app);
                return true;
            }
            if layout.make_face.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_make_face_from_selected_vertices(app) {
                    commit_editing_history(app, "Make DFF Face", before);
                }
                return true;
            }
            if layout.add_vertex.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_dff_vertex(app) {
                    commit_editing_history(app, "Add DFF Vertex", before);
                }
                return true;
            }
            if layout.add_plane.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_dff_primitive(app, DffPrimitiveKind::Plane) {
                    commit_editing_history(app, "Add DFF Plane", before);
                }
                return true;
            }
            if layout.add_cube.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_dff_primitive(app, DffPrimitiveKind::Cube) {
                    commit_editing_history(app, "Add DFF Cube", before);
                }
                return true;
            }
            if layout.delete_face.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                editing_delete_selected_dff_face(app);
                commit_editing_history(app, "Delete DFF Face", before);
                return true;
            }
            if layout
                .delete_vertex
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                editing_delete_selected_dff_vertex(app);
                commit_editing_history(app, "Delete DFF Vertex", before);
                return true;
            }
            if layout
                .delete_material_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                editing_delete_selected_material(app);
                commit_editing_history(app, "Delete Material Faces", before);
                return true;
            }
            if layout
                .extrude_selection
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_extrude_selected(app) {
                    commit_editing_history(app, "Extrude DFF Selection", before);
                }
                return true;
            }
            if layout
                .merge_selected
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_merge_choice_dialog(app);
                return true;
            }
            if layout
                .merge_distance
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_merge_vertices_by_distance(app, MERGE_BY_DISTANCE_DEFAULT) {
                    commit_editing_history(app, "Merge DFF By Distance", before);
                }
                return true;
            }
            if layout.subdivide.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_subdivide_selected_dff_faces(app) {
                    commit_editing_history(app, "Subdivide DFF Faces", before);
                }
                return true;
            }
            if layout.knife.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_knife_selected_dff_faces(app) {
                    commit_editing_history(app, "Knife Cut DFF Faces", before);
                }
                return true;
            }
            if layout
                .duplicate_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_duplicate_selected_dff_faces(app) {
                    commit_editing_history(app, "Duplicate DFF Faces", before);
                }
                return true;
            }
            if layout.shade_flat.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_shade_selected_dff_flat(app) {
                    commit_editing_history(app, "Shade DFF Faces Flat", before);
                }
                return true;
            }
            if layout.shade_smooth.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_shade_selected_dff_smooth(app) {
                    commit_editing_history(app, "Shade DFF Faces Smooth", before);
                }
                return true;
            }
            if layout
                .mark_edges_sharp
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_mark_selected_dff_edges_sharp(app) {
                    commit_editing_history(app, "Mark DFF Edges Sharp", before);
                }
                return true;
            }
            if layout
                .area_weighted_normals
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_area_weight_selected_dff_normals(app) {
                    commit_editing_history(app, "Area Weight DFF Normals", before);
                }
                return true;
            }
            if layout
                .flip_selected_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_flip_selected_dff_faces(app) {
                    commit_editing_history(app, "Flip Selected DFF Faces", before);
                }
                return true;
            }
            if layout.show_normals.is_some_and(|rect| rect.contains(mouse)) {
                editing_toggle_dff_normal_preview(app);
                return true;
            }
            if layout
                .duplicate_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot_with_material_sidecars(app);
                if editing_duplicate_selected_dff_material(app) {
                    commit_editing_history(app, "Duplicate DFF Material", before);
                }
                return true;
            }
            if let Some(list) = layout.internal_component_list
                && list.contains(mouse)
            {
                let selected = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => {
                        let visible = layout.internal_component_visible.max(1);
                        let start = (dff.internal_component_scroll.floor().max(0.0) as usize)
                            .min(dff.raw.components.len().saturating_sub(visible));
                        let row = ((mouse.y - list.y) / DFF_LIGHT_ROW_H).floor() as usize;
                        (start + row < dff.raw.components.len()).then_some(start + row)
                    }
                    _ => None,
                };
                if let Some(index) = selected {
                    select_dff_internal_component(app, index);
                }
                return true;
            }
            if layout
                .select_internal_element
                .is_some_and(|rect| rect.contains(mouse))
            {
                let selected = match app.editing.asset.as_ref() {
                    Some(EditingAsset::Dff(dff)) => selected_dff_internal_component(dff),
                    _ => None,
                };
                if let Some(index) = selected {
                    select_dff_internal_component(app, index);
                } else {
                    app.status_message = "Select an internal element first".to_string();
                }
                return true;
            }
            if layout
                .separate_internal_element
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_internal_element_dialog(app);
                return true;
            }
            for (rect, target, label) in [
                (
                    layout.internal_pivot_selection,
                    InternalPivotTarget::Selection,
                    "Internal Pivot to Selection",
                ),
                (
                    layout.internal_pivot_bounds,
                    InternalPivotTarget::Bounds,
                    "Internal Pivot to Bounds",
                ),
                (
                    layout.internal_pivot_origin,
                    InternalPivotTarget::Origin,
                    "Internal Pivot to Origin",
                ),
            ] {
                if rect.is_some_and(|rect| rect.contains(mouse)) {
                    let before = editing_history_snapshot(app);
                    if set_dff_internal_pivot(app, target) {
                        commit_editing_history(app, label, before);
                        refresh_editing_dff_preview(app);
                    }
                    return true;
                }
            }
            if let Some(rotate) = layout.internal_pivot_rotate {
                for (index, rect) in rotate.into_iter().enumerate() {
                    if rect.contains(mouse) {
                        let before = editing_history_snapshot(app);
                        if rotate_dff_internal_pivot(app, index / 2, index % 2 == 1) {
                            commit_editing_history(app, "Rotate Internal Pivot", before);
                            refresh_editing_dff_preview(app);
                        }
                        return true;
                    }
                }
            }
            if layout
                .separate_faces
                .is_some_and(|rect| rect.contains(mouse))
            {
                open_dff_separate_dialog(app);
                return true;
            }
            if layout
                .split_material_limits
                .is_some_and(|rect| rect.contains(mouse))
            {
                start_dff_material_limit_split(app);
                return true;
            }
            if layout
                .pivot_to_selection
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_pivot_to_selection(app);
                return true;
            }
            if layout
                .pivot_to_bounds
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_pivot_to_bounds(app);
                return true;
            }
            if layout
                .freeform_pivot
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_begin_freeform_pivot(app);
                return true;
            }
            if layout
                .freeform_pivot_apply
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_apply_freeform_pivot(app);
                return true;
            }
            if layout
                .freeform_pivot_cancel
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_cancel_freeform_pivot(app);
                return true;
            }
            // Boolean cutter.
            if layout.cutter_add.is_some_and(|rect| rect.contains(mouse)) {
                editing_add_dff_boolean_box(app);
                return true;
            }
            if layout.cutter_clear.is_some_and(|rect| rect.contains(mouse)) {
                editing_clear_dff_boolean_box(app);
                return true;
            }
            if layout.cutter_apply.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_apply_dff_boolean_box(app) {
                    commit_editing_history(app, "Apply DFF Boolean Cutter", before);
                }
                return true;
            }
            if let Some(resize) = layout.cutter_resize {
                for (idx, rect) in resize.iter().enumerate() {
                    if rect.contains(mouse) {
                        let delta = if idx % 2 == 1 { 0.25 } else { -0.25 };
                        editing_resize_dff_boolean_box(app, idx / 2, delta);
                        return true;
                    }
                }
            }
        }
    }
    if let Some(layout) = match app.editing.asset.as_ref() {
        Some(EditingAsset::Col(col)) => Some(col_panel_layout(col)),
        _ => None,
    } {
        // Pinned footer button.
        if layout.stage.contains(mouse) {
            editing_stage_col_asset(app);
            return true;
        }
        if layout.content.contains(mouse) {
            // Section headers toggle collapse.
            for section in COL_SECTIONS {
                let idx = section as usize;
                if layout.headers[idx].contains(mouse) {
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        col.panel_collapsed[idx] = !col.panel_collapsed[idx];
                        let max_scroll = col_panel_max_scroll(&col_panel_layout(col));
                        col.panel_scroll = col.panel_scroll.min(max_scroll);
                    }
                    return true;
                }
            }
            // Primitive rows.
            for (row, rect) in layout.primitive_rows.iter().enumerate() {
                if rect.contains(mouse) {
                    app.editing.nested_scroll_focus = Some(EditingNestedScrollFocus::ColPrimitives);
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        let visible = layout.primitive_visible.max(1);
                        let primitives = col_primitive_selections(col);
                        let total = primitives.len();
                        let start = col
                            .primitive_scroll
                            .floor()
                            .max(0.0)
                            .min(total.saturating_sub(visible) as f32)
                            as usize;
                        let primitive_idx = start + row;
                        col.selected_primitive = primitives.get(primitive_idx).copied();
                        col.selected_vertices.clear();
                        col.selected_faces.clear();
                        app.status_message = "Selected COL primitive".to_string();
                    }
                    return true;
                }
            }
            // Face rows.
            if let Some(list) = layout.face_list {
                if list.contains(mouse) {
                    app.editing.nested_scroll_focus = Some(EditingNestedScrollFocus::ColFaces);
                    if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                        let visible = layout.face_visible.max(1);
                        let start = col
                            .face_scroll
                            .floor()
                            .max(0.0)
                            .min(col.mesh.faces.len().saturating_sub(visible) as f32)
                            as usize;
                        let row = ((mouse.y - list.y) / COL_FACE_ROW_H).floor().max(0.0) as usize;
                        let face_idx = start + row;
                        if face_idx < col.mesh.faces.len() {
                            if let Some(primitive) = col_generated_primitive_for_face(col, face_idx)
                            {
                                col.selected_primitive = Some(primitive);
                                col.selected_faces.clear();
                                col.selected_edges.clear();
                                col.selected_vertices.clear();
                            } else {
                                if shift_down {
                                    col_toggle_face_selection(col, face_idx);
                                } else {
                                    col_set_single_face_selection(col, face_idx);
                                }
                                col.selected_vertex = 0;
                                if !shift_down {
                                    col.selected_vertices.clear();
                                }
                            }
                        }
                    }
                    return true;
                }
            }
            if layout.add_sphere.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_col_sphere(app) {
                    commit_editing_history(app, "Add COL Sphere", before);
                }
                return true;
            }
            if layout.add_box.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_col_box(app) {
                    commit_editing_history(app, "Add COL Box", before);
                }
                return true;
            }
            if layout.add_capsule.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_add_col_capsule(app) {
                    commit_editing_history(app, "Add COL Capsule", before);
                }
                return true;
            }
            if layout
                .fit_box_to_object
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_fit_selected_col_box_to_object(app) {
                    commit_editing_history(app, "Fit COL Box to Object", before);
                }
                return true;
            }
            if layout
                .duplicate_primitive
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_duplicate_selected_col_primitive(app) {
                    commit_editing_history(app, "Duplicate COL Primitive", before);
                }
                return true;
            }
            if layout
                .select_same_material
                .is_some_and(|rect| rect.contains(mouse))
            {
                editing_select_all_with_selected_col_material(app);
                return true;
            }
            if layout
                .box_pick_toggle
                .is_some_and(|rect| rect.contains(mouse))
            {
                if let Some(EditingAsset::Col(col)) = app.editing.asset.as_mut() {
                    col.box_pick_enabled = !col.box_pick_enabled;
                    if !col.box_pick_enabled {
                        app.col_box_hovered_face = None;
                        app.col_box_face_drag = None;
                    }
                    app.status_message = if col.box_pick_enabled {
                        "COL box viewport picking enabled".to_string()
                    } else {
                        "COL box viewport picking disabled".to_string()
                    };
                }
                return true;
            }
            if layout
                .capsule_edges_toggle
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_toggle_selected_col_capsule_edges(app) {
                    commit_editing_history(app, "Toggle COL Capsule Edges", before);
                }
                return true;
            }
            if layout.delete_face.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                match app.editing.asset.as_ref() {
                    Some(EditingAsset::Col(col)) if col.selected_primitive.is_some() => {
                        if editing_delete_selected_col_primitive(app) {
                            commit_editing_history(app, "Delete COL Primitive", before);
                        }
                    }
                    Some(EditingAsset::Col(col))
                        if col.select_mode == EditingSelectMode::Vertex =>
                    {
                        editing_delete_selected_col_vertex(app);
                        commit_editing_history(app, "Delete COL Vertex", before);
                    }
                    Some(EditingAsset::Col(col)) if col.select_mode == EditingSelectMode::Edge => {
                        editing_delete_selected_col_edge(app);
                        commit_editing_history(app, "Delete COL Edge", before);
                    }
                    _ => {
                        editing_delete_selected_col_face(app);
                        commit_editing_history(app, "Delete COL Face", before);
                    }
                }
                return true;
            }
            if layout.make_face.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_make_face_from_selected_vertices(app) {
                    commit_editing_history(app, "Make COL Face", before);
                }
                return true;
            }
            if layout.flip_face.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                if editing_flip_selected_col_face(app) {
                    commit_editing_history(app, "Flip COL Face Normal", before);
                }
                return true;
            }
            if layout
                .merge_distance
                .is_some_and(|rect| rect.contains(mouse))
            {
                let before = editing_history_snapshot(app);
                if editing_merge_vertices_by_distance(app, MERGE_BY_DISTANCE_DEFAULT) {
                    commit_editing_history(app, "Merge COL By Distance", before);
                }
                return true;
            }
            if layout.optimize.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                editing_optimize_col_mesh(app);
                commit_editing_history(app, "Optimize COL", before);
                return true;
            }
            if layout.cleanup.is_some_and(|rect| rect.contains(mouse)) {
                let before = editing_history_snapshot(app);
                editing_cleanup_col_mesh(app);
                commit_editing_history(app, "Clean Up COL Planes", before);
                return true;
            }
            if layout.validate.is_some_and(|rect| rect.contains(mouse)) {
                editing_validate_col_mesh(app);
                return true;
            }
        }
    }
    editing_panel_rect().contains(mouse)
}

pub(super) fn handle_editing_txd_material_picker(app: &mut AppState, mouse: Vec2) -> bool {
    let is_txd = matches!(app.editing.asset, Some(EditingAsset::Txd(_)));
    if !is_txd {
        return false;
    }
    let picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Txd(txd)) if txd.material_picker_open
    );
    if !picker_open {
        if is_mouse_button_pressed(MouseButton::Left)
            && editing_txd_material_button_rect().contains(mouse)
        {
            if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
                if txd.textures.get(txd.selected).is_none() {
                    app.status_message = "Select a TXD texture first".to_string();
                } else {
                    txd.material_picker_open = true;
                    txd.material_picker_search.clear();
                    txd.material_picker_scroll = 0.0;
                    drain_text_input();
                }
            }
            return true;
        }
        return false;
    }
    if is_key_pressed(KeyCode::Escape) {
        if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
            txd.material_picker_open = false;
        }
        return true;
    }
    if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
        let mut changed_search = false;
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() {
                txd.material_picker_search.push(ch);
                changed_search = true;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            txd.material_picker_search.pop();
            changed_search = true;
        }
        if changed_search {
            txd.material_picker_scroll = 0.0;
        }
        if is_mouse_button_down(MouseButton::Left)
            && let Some(scroll) =
                editing_txd_material_scroll_from_mouse(&txd.material_picker_search, mouse)
        {
            txd.material_picker_scroll = scroll;
            return true;
        }
        let (_, wheel) = safe_mouse_wheel();
        if wheel.abs() > 0.0 && editing_txd_material_list_rect().contains(mouse) {
            let visible = (editing_txd_material_list_rect().h / 26.0).floor().max(1.0) as usize;
            let max_scroll = editing_txd_material_filtered(&txd.material_picker_search)
                .len()
                .saturating_sub(visible) as f32;
            txd.material_picker_scroll =
                (txd.material_picker_scroll - wheel * 3.0).clamp(0.0, max_scroll);
            return true;
        }
        let page = (editing_txd_material_list_rect().h / 26.0).floor().max(1.0);
        let max_scroll = editing_txd_material_filtered(&txd.material_picker_search)
            .len()
            .saturating_sub(page as usize) as f32;
        if is_key_pressed(KeyCode::Down) {
            txd.material_picker_scroll = (txd.material_picker_scroll + 1.0).min(max_scroll);
            return true;
        }
        if is_key_pressed(KeyCode::Up) {
            txd.material_picker_scroll = (txd.material_picker_scroll - 1.0).max(0.0);
            return true;
        }
        if is_key_pressed(KeyCode::PageDown) {
            txd.material_picker_scroll = (txd.material_picker_scroll + page).min(max_scroll);
            return true;
        }
        if is_key_pressed(KeyCode::PageUp) {
            txd.material_picker_scroll = (txd.material_picker_scroll - page).max(0.0);
            return true;
        }
    }
    if !is_mouse_button_pressed(MouseButton::Left) {
        return true;
    }
    for scope in CollisionMaterialAssignmentScope::ALL {
        if editing_txd_material_scope_rect(scope).contains(mouse) {
            if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
                let fingerprint = txd
                    .textures
                    .get(txd.selected)
                    .and_then(|entry| entry.fingerprint);
                if collision_material_scope_available(scope, Some(&txd.name), fingerprint) {
                    txd.material_picker_scope = scope;
                }
            }
            return true;
        }
    }
    let picked = app.editing.asset.as_ref().and_then(|asset| {
        let EditingAsset::Txd(txd) = asset else {
            return None;
        };
        let entry = txd.textures.get(txd.selected)?;
        let texture = entry.name.clone();
        let options = editing_txd_material_filtered(&txd.material_picker_search);
        let list = editing_txd_material_list_rect();
        if !list.contains(mouse) {
            return None;
        }
        let visible = (list.h / 26.0).floor().max(1.0) as usize;
        let start = txd
            .material_picker_scroll
            .floor()
            .max(0.0)
            .min(options.len().saturating_sub(visible) as f32) as usize;
        let row = ((mouse.y - list.y) / 26.0).floor().max(0.0) as usize;
        options.get(start + row).map(|(material, _)| {
            (
                txd.name.clone(),
                texture,
                entry.fingerprint,
                txd.material_picker_scope,
                *material,
            )
        })
    });
    if let Some((txd_name, texture, fingerprint, scope, material)) = picked {
        apply_texture_collision_material_class(
            app,
            Some(&txd_name),
            &texture,
            fingerprint,
            scope,
            material,
        );
        return true;
    }
    if !editing_txd_material_picker_rect().contains(mouse) {
        if let Some(EditingAsset::Txd(txd)) = app.editing.asset.as_mut() {
            txd.material_picker_open = false;
        }
    }
    true
}

pub(super) fn apply_texture_collision_material_class(
    app: &mut AppState,
    txd_name: Option<&str>,
    texture: &str,
    fingerprint: Option<TextureContentFingerprint>,
    scope: CollisionMaterialAssignmentScope,
    choice: CollisionMaterialPickerValue,
) {
    if choice == CollisionMaterialPickerValue::NoCollision {
        let previous = match scope {
            CollisionMaterialAssignmentScope::ExactTxd => {
                txd_name.is_some_and(|txd| app.material_classes.txd_is_no_collision(txd, texture))
            }
            CollisionMaterialAssignmentScope::IdenticalContent => {
                fingerprint.is_some_and(|fingerprint| {
                    app.material_classes.content_is_no_collision(fingerprint)
                })
            }
            CollisionMaterialAssignmentScope::GlobalName => {
                app.material_classes.global_is_no_collision(texture)
            }
        };
        let enabled = !previous;
        let cleared_stale = enabled
            && clear_stale_texture_collision_material_scopes(
                &mut app.material_classes,
                &app.txd_textures,
                txd_name,
                texture,
                fingerprint,
                scope,
            );
        let changed = match scope {
            CollisionMaterialAssignmentScope::ExactTxd => {
                let Some(txd) = txd_name else {
                    app.status_message =
                        "This DFF has no resolved TXD; choose another assignment scope."
                            .to_string();
                    return;
                };
                app.material_classes
                    .set_txd_no_collision(txd, texture, enabled)
            }
            CollisionMaterialAssignmentScope::IdenticalContent => {
                let Some(fingerprint) = fingerprint else {
                    app.status_message =
                        "The selected texture could not be fingerprinted.".to_string();
                    return;
                };
                app.material_classes
                    .set_content_no_collision(fingerprint, enabled)
            }
            CollisionMaterialAssignmentScope::GlobalName => app
                .material_classes
                .set_global_no_collision(texture, enabled),
        };
        if changed || cleared_stale {
            app.material_classes_dirty = true;
        }
        app.status_message = if enabled {
            format!(
                "Excluded {texture} from generated collision ({})",
                scope.label()
            )
        } else {
            format!("Cleared {} no-collision flag for {texture}", scope.label())
        };
        return;
    }
    let CollisionMaterialPickerValue::Material(material) = choice else {
        unreachable!();
    };
    let previous = match scope {
        CollisionMaterialAssignmentScope::ExactTxd => {
            txd_name.and_then(|txd| app.material_classes.txd_material(txd, texture))
        }
        CollisionMaterialAssignmentScope::IdenticalContent => {
            fingerprint.and_then(|fingerprint| app.material_classes.content_material(fingerprint))
        }
        CollisionMaterialAssignmentScope::GlobalName => {
            app.material_classes.global_material(texture)
        }
    };
    let next = (previous != Some(material)).then_some(material);
    let cleared_stale = next.is_some()
        && clear_stale_texture_collision_material_scopes(
            &mut app.material_classes,
            &app.txd_textures,
            txd_name,
            texture,
            fingerprint,
            scope,
        );
    let changed = match scope {
        CollisionMaterialAssignmentScope::ExactTxd => {
            let Some(txd) = txd_name else {
                app.status_message =
                    "This DFF has no resolved TXD; choose another assignment scope.".to_string();
                return;
            };
            app.material_classes.set_txd(txd, texture, next)
        }
        CollisionMaterialAssignmentScope::IdenticalContent => {
            let Some(fingerprint) = fingerprint else {
                app.status_message = "The selected texture could not be fingerprinted.".to_string();
                return;
            };
            app.material_classes.set_content(fingerprint, next)
        }
        CollisionMaterialAssignmentScope::GlobalName => {
            app.material_classes.set_global(texture, next)
        }
    };
    if changed || cleared_stale {
        app.material_classes_dirty = true;
    }
    app.status_message = match next {
        Some(material) => format!(
            "Classified {texture} as {} ({})",
            col_material_label(material),
            scope.label()
        ),
        None => format!("Cleared {} collision material for {texture}", scope.label()),
    };
}

pub(super) fn clear_stale_texture_collision_material_scopes(
    classes: &mut TextureMaterialClasses,
    txd_textures: &TxdTextureIndex,
    txd_name: Option<&str>,
    texture: &str,
    fingerprint: Option<TextureContentFingerprint>,
    scope: CollisionMaterialAssignmentScope,
) -> bool {
    match scope {
        CollisionMaterialAssignmentScope::ExactTxd => false,
        CollisionMaterialAssignmentScope::IdenticalContent => {
            let Some(fingerprint) = fingerprint else {
                return false;
            };
            let mut exact_keys = classes
                .txd_entries()
                .map(|(txd, texture, _)| (txd.to_string(), texture.to_string()))
                .chain(
                    classes
                        .txd_no_collision_entries()
                        .map(|(txd, texture)| (txd.to_string(), texture.to_string())),
                )
                .filter(|(txd, texture)| {
                    texture_content_fingerprint(txd_textures, texture, Some(txd))
                        == Some(fingerprint)
                })
                .collect::<BTreeSet<_>>();
            if let Some(txd) = txd_name {
                exact_keys.insert((txd.to_string(), texture.to_string()));
            }
            let cleared_exact = exact_keys
                .into_iter()
                .fold(false, |changed, (txd, texture)| {
                    classes.clear_txd(&txd, &texture) || changed
                });
            classes.clear_global(texture) || cleared_exact
        }
        CollisionMaterialAssignmentScope::GlobalName => {
            let exact_keys = classes
                .txd_entries()
                .map(|(txd, assigned_texture, _)| (txd.to_string(), assigned_texture.to_string()))
                .chain(
                    classes
                        .txd_no_collision_entries()
                        .map(|(txd, assigned_texture)| {
                            (txd.to_string(), assigned_texture.to_string())
                        }),
                )
                .filter(|(_, assigned_texture)| assigned_texture.eq_ignore_ascii_case(texture))
                .collect::<BTreeSet<_>>();
            let cleared_exact = exact_keys
                .into_iter()
                .fold(false, |changed, (txd, texture)| {
                    classes.clear_txd(&txd, &texture) || changed
                });
            let mut fingerprints = BTreeSet::new();
            if let Some(fingerprint) = fingerprint {
                fingerprints.insert(fingerprint);
            }
            let texture_key = texture.trim().to_ascii_lowercase();
            if let Some(entries) = txd_textures.get(&texture_key) {
                fingerprints.extend(entries.iter().map(|entry| entry.content_fingerprint));
            }
            fingerprints
                .into_iter()
                .fold(cleared_exact, |changed, fingerprint| {
                    classes.clear_content(fingerprint) || changed
                })
        }
    }
}

pub(super) fn handle_editing_dff_material_picker(app: &mut AppState, mouse: Vec2) -> bool {
    let picker_open = matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.collision_material_picker_open
    );
    if !picker_open {
        return false;
    }
    if is_key_pressed(KeyCode::Escape) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.collision_material_picker_open = false;
        }
        return true;
    }
    if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
        let mut changed_search = false;
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() {
                dff.collision_material_picker_search.push(ch);
                changed_search = true;
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            dff.collision_material_picker_search.pop();
            changed_search = true;
        }
        if changed_search {
            dff.collision_material_picker_scroll = 0.0;
        }
        if is_mouse_button_down(MouseButton::Left)
            && let Some(scroll) =
                editing_txd_material_scroll_from_mouse(&dff.collision_material_picker_search, mouse)
        {
            dff.collision_material_picker_scroll = scroll;
            return true;
        }
        let (_, wheel) = safe_mouse_wheel();
        if wheel.abs() > 0.0 && editing_txd_material_list_rect().contains(mouse) {
            let visible = (editing_txd_material_list_rect().h / 26.0).floor().max(1.0) as usize;
            let max_scroll = editing_txd_material_filtered(&dff.collision_material_picker_search)
                .len()
                .saturating_sub(visible) as f32;
            dff.collision_material_picker_scroll =
                (dff.collision_material_picker_scroll - wheel * 3.0).clamp(0.0, max_scroll);
            return true;
        }
        let page = (editing_txd_material_list_rect().h / 26.0).floor().max(1.0);
        let max_scroll = editing_txd_material_filtered(&dff.collision_material_picker_search)
            .len()
            .saturating_sub(page as usize) as f32;
        if is_key_pressed(KeyCode::Down) {
            dff.collision_material_picker_scroll =
                (dff.collision_material_picker_scroll + 1.0).min(max_scroll);
            return true;
        }
        if is_key_pressed(KeyCode::Up) {
            dff.collision_material_picker_scroll =
                (dff.collision_material_picker_scroll - 1.0).max(0.0);
            return true;
        }
        if is_key_pressed(KeyCode::PageDown) {
            dff.collision_material_picker_scroll =
                (dff.collision_material_picker_scroll + page).min(max_scroll);
            return true;
        }
        if is_key_pressed(KeyCode::PageUp) {
            dff.collision_material_picker_scroll =
                (dff.collision_material_picker_scroll - page).max(0.0);
            return true;
        }
    }
    if !is_mouse_button_pressed(MouseButton::Left) {
        return true;
    }
    for scope in CollisionMaterialAssignmentScope::ALL {
        if editing_txd_material_scope_rect(scope).contains(mouse) {
            let availability = app.editing.asset.as_ref().and_then(|asset| {
                let EditingAsset::Dff(dff) = asset else {
                    return None;
                };
                Some((
                    dff.txd_context.is_some(),
                    editing_dff_texture_fingerprint(&app.txd_textures, dff).is_some(),
                ))
            });
            let available = availability.is_some_and(|(has_txd, has_fingerprint)| match scope {
                CollisionMaterialAssignmentScope::ExactTxd => has_txd,
                CollisionMaterialAssignmentScope::IdenticalContent => has_fingerprint,
                CollisionMaterialAssignmentScope::GlobalName => true,
            });
            if available {
                if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
                    dff.collision_material_picker_scope = scope;
                }
            } else {
                app.status_message = match scope {
                    CollisionMaterialAssignmentScope::ExactTxd => {
                        "This DFF has no resolved TXD; choose another assignment scope.".to_string()
                    }
                    CollisionMaterialAssignmentScope::IdenticalContent => {
                        "The selected texture could not be fingerprinted.".to_string()
                    }
                    CollisionMaterialAssignmentScope::GlobalName => String::new(),
                };
            }
            return true;
        }
    }
    let picked = app.editing.asset.as_ref().and_then(|asset| {
        let EditingAsset::Dff(dff) = asset else {
            return None;
        };
        let texture = dff
            .raw
            .material_textures
            .get(dff.selected_material)?
            .clone();
        let fingerprint = editing_dff_texture_fingerprint(&app.txd_textures, dff);
        let options = editing_txd_material_filtered(&dff.collision_material_picker_search);
        let list = editing_txd_material_list_rect();
        if !list.contains(mouse) {
            return None;
        }
        let visible = (list.h / 26.0).floor().max(1.0) as usize;
        let start = dff
            .collision_material_picker_scroll
            .floor()
            .max(0.0)
            .min(options.len().saturating_sub(visible) as f32) as usize;
        let row = ((mouse.y - list.y) / 26.0).floor().max(0.0) as usize;
        options.get(start + row).map(|(material, _)| {
            (
                dff.txd_context.clone(),
                texture,
                fingerprint,
                dff.collision_material_picker_scope,
                *material,
            )
        })
    });
    if let Some((txd_name, texture, fingerprint, scope, material)) = picked {
        apply_texture_collision_material_class(
            app,
            txd_name.as_deref(),
            &texture,
            fingerprint,
            scope,
            material,
        );
        return true;
    }
    if !editing_txd_material_picker_rect().contains(mouse) {
        if let Some(EditingAsset::Dff(dff)) = app.editing.asset.as_mut() {
            dff.collision_material_picker_open = false;
        }
    }
    true
}

pub(crate) fn handle_open_editing_material_picker_input(app: &mut AppState, mouse: Vec2) -> bool {
    handle_editing_txd_material_picker(app, mouse) || handle_editing_dff_material_picker(app, mouse)
}

pub(crate) fn editing_material_picker_is_open(app: &AppState) -> bool {
    matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Txd(txd)) if txd.material_picker_open
    ) || matches!(
        app.editing.asset.as_ref(),
        Some(EditingAsset::Dff(dff)) if dff.collision_material_picker_open
    )
}

pub(crate) fn editing_delete_selected_entry(app: &mut AppState) {
    let Some(entry_name) = editing_selected_row(app).map(|row| row.entry.name.clone()) else {
        return;
    };
    let key = editing_key(&entry_name);
    app.editing.deleted_entries.insert(key.clone());
    app.editing.modified_entries.remove(&key);
    app.editing.message = format!("Staged delete for {entry_name}");
}

pub(super) fn editing_img_save_entries(
    rows: Vec<EditingImgRow>,
    modified_entries: &BTreeMap<String, Vec<u8>>,
    deleted_entries: &BTreeSet<String>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut entries = Vec::with_capacity(rows.len());
    let mut retained_names = HashSet::new();
    for row in rows {
        let key = editing_key(&row.entry.name);
        if deleted_entries.contains(&key) {
            continue;
        }
        // Some legacy archives contain repeated directory names. All editor
        // lookups resolve the first matching entry, so later copies are
        // shadowed and cannot be addressed independently. Preserve that same
        // effective asset while sanitizing the archive for a safe rewrite.
        if !retained_names.insert(key.clone()) {
            continue;
        }
        let bytes = if let Some(bytes) = modified_entries.get(&key) {
            bytes.clone()
        } else {
            let bytes = read_img_entry(&row.entry);
            if bytes.len() != row.entry.size as usize {
                return Err(format!(
                    "Could not read source IMG entry {} completely; save aborted",
                    row.entry.name
                ));
            }
            bytes[..row.logical_size.min(bytes.len())].to_vec()
        };
        entries.push((row.entry.name, bytes));
    }
    Ok(entries)
}

pub(super) fn editing_img_duplicate_names(rows: &[EditingImgRow]) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::<String, (String, usize)>::new();
    for row in rows {
        let key = editing_key(&row.entry.name);
        let entry = counts
            .entry(key)
            .or_insert_with(|| (row.entry.name.clone(), 0));
        entry.1 += 1;
    }
    counts
        .into_values()
        .filter(|(_, count)| *count > 1)
        .collect()
}

pub(super) fn reconcile_saved_global_asset_staging(
    pending_replacements: &mut BTreeMap<String, (String, Vec<u8>)>,
    pending_txd_writes: &mut HashSet<String>,
    key: &str,
    saved_bytes: &[u8],
) {
    if pending_replacements
        .get(key)
        .is_some_and(|(_, pending_bytes)| pending_bytes == saved_bytes)
    {
        pending_replacements.remove(key);
        pending_txd_writes.remove(key);
    }
}

pub(crate) fn editing_save_img(app: &mut AppState) {
    editing_save_img_impl(app, false);
}

pub(crate) fn editing_save_img_after_duplicate_confirmation(app: &mut AppState) {
    editing_save_img_impl(app, true);
}

pub(super) fn editing_save_img_impl(app: &mut AppState, duplicate_cleanup_confirmed: bool) {
    if app.manual_save_job.is_some()
        || app.editing.save_rx.is_some()
        || app.editing.merge_rx.is_some()
        || app.editing.merge_apply_job.is_some()
        || app.editing.txd_import_rx.is_some()
        || app.editing.dff_texture_replace_rx.is_some()
        || app.editing.txd_refresh_job.is_some()
        || app.autosave_rx.is_some()
        || app.autosave_cleanup_rx.is_some()
        || app.dff_repair_rx.is_some()
        || app.txd_cleanup_job.is_some()
        || app.asset_optimization_scan_rx.is_some()
        || app.asset_optimization_job.is_some()
        || app.object_bounds_fix_job.is_some()
        || app.corona_generation_job.is_some()
        || app.fracture_generation_job.is_some()
        || app.dff_geometry_job.is_some()
        || app.collision_generation_job.is_some()
        || app.shadow_mesh_generation_job.is_some()
        || app.lod_generation_job.is_some()
        || app.instance_lod_removal_job.is_some()
    {
        app.status_message =
            "IMG save cannot start while another asset writer is running".to_string();
        return;
    }
    if app.editing.img_path.is_none() {
        editing_save_loose_asset(app);
        return;
    }
    let Some(path) = app.editing.img_path.clone() else {
        app.status_message = "Open an IMG archive before saving".to_string();
        return;
    };
    if !editing_stage_active_asset_for_save(app) {
        return;
    }
    let duplicate_names = editing_img_duplicate_names(&app.editing.rows);
    if !duplicate_cleanup_confirmed && !duplicate_names.is_empty() {
        let duplicate_entry_count = duplicate_names
            .iter()
            .map(|(_, count)| count.saturating_sub(1))
            .sum::<usize>();
        let mut listed = duplicate_names
            .iter()
            .take(8)
            .map(|(name, count)| format!("{name} ({count} copies)"))
            .collect::<Vec<_>>();
        if duplicate_names.len() > listed.len() {
            listed.push(format!(
                "and {} more duplicate name(s)",
                duplicate_names.len() - listed.len()
            ));
        }
        app.confirm_dialog = Some(ConfirmDialog {
            action: ConfirmAction::SaveEditingImgWithDuplicateCleanup,
            title: "Duplicate IMG Entries".to_string(),
            body: format!(
                "This archive contains {duplicate_entry_count} shadowed duplicate entr{} across {} name(s). Remove them and continue saving?",
                if duplicate_entry_count == 1 {
                    "y"
                } else {
                    "ies"
                },
                duplicate_names.len(),
            ),
            detail: format!(
                "The first entry for each name is the asset currently resolved by Eagle and will be retained. Later entries cannot be addressed independently.\n{}",
                listed.join(", ")
            ),
            primary_label: "Remove Duplicates & Save".to_string(),
            secondary_label: None,
            secondary_action: None,
        });
        app.status_message = "Confirm duplicate IMG cleanup before saving".to_string();
        return;
    }
    let camera = app.camera;
    let selected_row = app.editing.selected_row;
    let selected_name = editing_selected_row(app).map(|row| row.entry.name.clone());
    let active_asset_name = app.editing.asset.as_ref().map(|asset| match asset {
        EditingAsset::Txd(txd) => txd.name.clone(),
        EditingAsset::Dff(dff) => dff.name.clone(),
        EditingAsset::Col(col) => col.name.clone(),
    });
    let rows = app.editing.rows.clone();
    let modified_entries = app.editing.modified_entries.clone();
    let deleted_entries = app.editing.deleted_entries.clone();
    let added_entries = app.editing.added_entries.clone();
    let (tx, rx) = mpsc::channel();
    app.editing.save_rx = Some(rx);
    app.status_message = format!("Saving {} in the background...", path.display());
    thread::spawn(move || {
        let result = (|| {
            let entries = editing_img_save_entries(rows, &modified_entries, &deleted_entries)?;
            let backup = safe_write_img_archive(&path, &entries)?;
            let refreshed_rows = load_editing_img_rows(&path)?;
            let mut txd_index = TxdTextureIndex::new();
            let refreshed_entries = refreshed_rows
                .iter()
                .map(|row| row.entry.clone())
                .collect::<Vec<_>>();
            index_txd_entries(&path, &refreshed_entries, &mut txd_index);
            Ok(EditingImgSaveOutcome {
                path,
                backup,
                rows: refreshed_rows,
                txd_index,
                camera,
                selected_row,
                selected_name,
                active_asset_name,
                saved_modified_entries: modified_entries,
                saved_deleted_entries: deleted_entries,
                saved_added_entries: added_entries,
            })
        })();
        let _ = tx.send(result);
    });
}

pub(crate) fn poll_editing_img_save(app: &mut AppState) {
    let Some(rx) = app.editing.save_rx.as_ref() else {
        return;
    };
    let result = match rx.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => return,
        Err(mpsc::TryRecvError::Disconnected) => {
            app.editing.save_rx = None;
            app.status_message = "IMG save worker stopped unexpectedly".to_string();
            return;
        }
    };
    app.editing.save_rx = None;
    match result {
        Ok(mut outcome) => {
            // The preview texture cache can keep an already uploaded model
            // looking correct after an IMG rewrite, while thumbnail decoding
            // reads the now-stale TXD offsets and marks every material missing.
            // Atomically replace this archive's index before another DFF can be
            // opened from the refreshed row list.
            install_txd_archive_index(
                &outcome.path,
                std::mem::take(&mut outcome.txd_index),
                &mut app.txd_textures,
            );
            let modified_entry_keys = outcome
                .saved_modified_entries
                .keys()
                .cloned()
                .collect::<Vec<_>>();
            for (key, saved_bytes) in &outcome.saved_modified_entries {
                if app.editing.modified_entries.get(key) == Some(saved_bytes) {
                    app.editing.modified_entries.remove(key);
                }
                reconcile_saved_global_asset_staging(
                    &mut app.pending_replacement_assets,
                    &mut app.pending_txd_writes,
                    key,
                    saved_bytes,
                );
            }
            for key in &outcome.saved_deleted_entries {
                app.editing.deleted_entries.remove(key);
                app.pending_asset_deletes.remove(key);
            }
            // Once a DFF deletion is committed to the IMG there is no source
            // asset left for queued prelight writeback. Keeping its old live
            // mesh in these queues makes the next Save resolve an unrelated
            // fallback DFF (or fail topology validation) and can block the
            // entire transaction.
            app.pending_vertex_light_meshes.retain(|mesh_key| {
                let dff_name = mesh_key.split('|').next().unwrap_or(mesh_key);
                !outcome
                    .saved_deleted_entries
                    .contains(&asset_key(dff_name, ".dff"))
            });
            app.vertex_paint_dirty_meshes.retain(|mesh_key| {
                let dff_name = mesh_key.split('|').next().unwrap_or(mesh_key);
                !outcome
                    .saved_deleted_entries
                    .contains(&asset_key(dff_name, ".dff"))
            });
            for key in &outcome.saved_added_entries {
                app.editing.added_entries.remove(key);
            }
            app.editing.img_path = Some(outcome.path);
            app.editing.rows = outcome.rows;
            if app.active_tab == AppTab::Editing {
                app.editing.camera = Some(app.camera);
            } else {
                app.editing.camera = Some(outcome.camera);
            }
            if let Some(name) = outcome.selected_name {
                if let Some(row_idx) = app
                    .editing
                    .rows
                    .iter()
                    .position(|row| row.entry.name.eq_ignore_ascii_case(&name))
                {
                    app.editing.selected_row = row_idx;
                    app.editing.scroll = row_idx.saturating_sub(4) as f32;
                }
            } else {
                app.editing.selected_row = outcome
                    .selected_row
                    .min(app.editing.rows.len().saturating_sub(1));
            }
            if outcome.active_asset_name.is_some_and(|name| {
                !app.editing
                    .rows
                    .iter()
                    .any(|row| row.entry.name.eq_ignore_ascii_case(&name))
            }) {
                app.editing.asset = None;
            }
            if app.editing.modified_entries.is_empty()
                && app.editing.deleted_entries.is_empty()
                && app.editing.added_entries.is_empty()
            {
                mark_editing_img_saved(app, &modified_entry_keys);
            }
            app.status_message = format!("Saved IMG safely. Backup: {}", outcome.backup.display());
        }
        Err(err) => app.status_message = format!("IMG save failed: {err}"),
    }
}

pub(super) fn editing_stage_active_asset_for_save(app: &mut AppState) -> bool {
    let active = app.editing.asset.as_ref().map(|asset| match asset {
        EditingAsset::Txd(txd) => (txd.name.clone(), false),
        EditingAsset::Dff(dff) => (dff.name.clone(), editing_dff_dirty(dff)),
        EditingAsset::Col(col) => (col.name.clone(), col.dirty),
    });
    let Some((name, dirty)) = active else {
        return true;
    };
    if !dirty {
        return true;
    }
    if editing_dff_needs_rewrite_confirmation(app) {
        app.status_message =
            "Review the DFF rewrite warning, then use Confirm Rewrite & Stage before writing"
                .to_string();
        return false;
    }
    match app.editing.asset.as_ref() {
        Some(EditingAsset::Dff(_)) => editing_stage_dff_asset(app),
        Some(EditingAsset::Col(_)) => {
            editing_stage_col_asset(app);
            if matches!(app.editing.asset.as_ref(), Some(EditingAsset::Col(col)) if col.dirty) {
                return false;
            }
            app.editing
                .modified_entries
                .contains_key(&editing_key(&name))
        }
        _ => app
            .editing
            .modified_entries
            .contains_key(&editing_key(&name)),
    }
}

pub(super) fn editing_save_loose_asset(app: &mut AppState) {
    if !editing_stage_active_asset_for_save(app) {
        return;
    }
    let Some(row) = editing_selected_row(app).cloned() else {
        app.status_message = "Open an asset before saving".to_string();
        return;
    };
    let key = editing_key(&row.entry.name);
    let bytes = match app.editing.modified_entries.get(&key).cloned() {
        Some(bytes) => bytes,
        None => match editing_entry_bytes(app, &row) {
            Ok(bytes) => bytes,
            Err(err) => {
                app.status_message = err;
                return;
            }
        },
    };
    let path = row.entry.img_path.clone();
    let backup = path.with_extension(format!(
        "{}bak",
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| format!("{ext}."))
            .unwrap_or_default()
    ));
    if path.exists() {
        let _ = fs::copy(&path, &backup);
    }
    match fs::write(&path, &bytes) {
        Ok(()) => {
            app.editing.modified_entries.remove(&key);
            app.editing.deleted_entries.remove(&key);
            if let Some(row) = app
                .editing
                .rows
                .iter_mut()
                .find(|row| row.entry.name.eq_ignore_ascii_case(&key))
            {
                row.entry.size = bytes.len().min(u32::MAX as usize) as u32;
                row.logical_size = replacement_entry_len(&row.entry.name, &bytes);
            }
            app.status_message = if backup.exists() {
                format!("Saved asset. Backup: {}", backup.display())
            } else {
                format!("Saved asset {}", path.display())
            };
        }
        Err(err) => app.status_message = format!("Asset save failed: {err}"),
    }
}

pub(crate) fn draw_editing_panel(app: &AppState) {
    let panel = editing_panel_rect();
    draw_rrect_bordered(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        7.0,
        1.0,
        Color::new(0.055, 0.065, 0.078, 0.94),
        ui_border(),
    );
    let dirty = editing_dirty(app);
    ui_text_bold("Editing", panel.x + 14.0, panel.y + 24.0, 18, WHITE);
    text_button(&app.ui_font, editing_img_choose_rect(), "Open Asset", false);
    text_button(
        &app.ui_font,
        editing_img_open_archive_rect(),
        "Open IMG Archive",
        false,
    );
    text_button(
        &app.ui_font,
        editing_create_dff_rect(),
        "Create new DFF",
        false,
    );
    text_button(
        &app.ui_font,
        editing_img_save_rect(),
        if app.editing.img_path.is_some() {
            if dirty { "Write IMG *" } else { "Write IMG" }
        } else if dirty {
            "Write Asset *"
        } else {
            "Write Asset"
        },
        dirty,
    );
    draw_editing_box_select_controls(app);

    draw_editing_center_overlay(app);
    if editing_archive_visible() {
        draw_archive_browser(app);
    }
    draw_active_asset_editor(app);
    // This menu intentionally renders after every Editing surface because its
    // options overlap the archive browser, viewport, and asset inspector.
    draw_editing_archive_picker(app);
}

pub(super) fn draw_editing_center_overlay(app: &AppState) {
    let center = editing_center_rect();
    match app.editing.asset.as_ref() {
        Some(EditingAsset::Txd(txd)) => {
            draw_rrect_bordered(
                center.x,
                center.y,
                center.w,
                center.h,
                8.0,
                1.0,
                Color::new(0.035, 0.040, 0.050, 0.76),
                ui_border(),
            );
            ui_text_bold(&txd.name, center.x + 16.0, center.y + 30.0, 18, WHITE);
            if let Some(texture) = txd.preview_texture.as_ref() {
                let preview = editing_txd_preview_rect();
                let size = texture.size();
                let scale =
                    (preview.w / size.x).min(preview.h / size.y).min(1.0) * txd.preview_zoom;
                let w = (size.x * scale).max(1.0);
                let h = (size.y * scale).max(1.0);
                begin_ui_clip(preview);
                draw_texture_ex(
                    texture,
                    preview.x + (preview.w - w) * 0.5 + txd.preview_pan.x,
                    preview.y + (preview.h - h) * 0.5 + txd.preview_pan.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(w, h)),
                        ..Default::default()
                    },
                );
                end_ui_clip();
                ui_text(
                    &app.ui_font,
                    &format!(
                        "Scroll to zoom · drag to pan · {}%",
                        (txd.preview_zoom * 100.0).round()
                    ),
                    preview.x,
                    preview.y + preview.h + 18.0,
                    ui_muted(),
                );
            } else {
                ui_text(
                    &app.ui_font,
                    "Select a texture to preview it here.",
                    center.x + 22.0,
                    center.y + 70.0,
                    ui_muted(),
                );
            }
            let selected_texture = txd.textures.get(txd.selected);
            let classification = selected_texture.map(|entry| {
                app.material_classes.resolve_with_content(
                    Some(&txd.name),
                    &entry.name,
                    entry.fingerprint,
                    app.collision_generation_fallback_material,
                )
            });
            text_button(
                &app.ui_font,
                editing_txd_material_button_rect(),
                &classification
                    .map(|resolved| {
                        if resolved.no_collision {
                            "Collision material: No Collision".to_string()
                        } else {
                            format!(
                                "Collision material: {}",
                                col_material_label(resolved.material)
                            )
                        }
                    })
                    .unwrap_or_else(|| "Collision material: select a texture".to_string()),
                txd.material_picker_open,
            );
            draw_editing_txd_material_picker(app, txd);
        }
        Some(EditingAsset::Dff(dff)) => {
            if dff.uv_editor.open {
                draw_dff_uv_editor(app, dff);
            } else {
                ui_text_bold(
                    &format!("DFF Preview: {}", ellipsize(&dff.name, 42)),
                    center.x + 14.0,
                    center.y + 24.0,
                    18,
                    WHITE,
                );
                ui_text(
                    &app.ui_font,
                    "Selected material is highlighted in yellow.",
                    center.x + 14.0,
                    center.y + 48.0,
                    ui_dim(),
                );
            }
            if dff.open_models.len() > 1 {
                let list = editing_dff_models_rect(dff);
                draw_rrect_bordered(
                    list.x,
                    list.y,
                    list.w,
                    list.h,
                    7.0,
                    1.0,
                    Color::new(0.035, 0.043, 0.054, 0.94),
                    ui_border(),
                );
                ui_text_bold(
                    &format!("OPEN MODELS  ·  {}", dff.open_models.len()),
                    list.x + 12.0,
                    list.y + 19.0,
                    14,
                    WHITE,
                );
                ui_text_size(
                    &app.ui_font,
                    "Hover to identify · click to edit",
                    list.x + 12.0,
                    list.y + 36.0,
                    12,
                    ui_dim(),
                );
                text_button(
                    &app.ui_font,
                    editing_dff_multi_select_rect(dff),
                    if dff.multi_select {
                        "Multi Select ✓"
                    } else {
                        "Multi Select"
                    },
                    dff.multi_select,
                );
                let mouse: Vec2 = mouse_position().into();
                for (index, model) in dff.open_models.iter().take(7).enumerate() {
                    let row = editing_dff_model_row_rect(dff, index);
                    let active = index == dff.active_open_model;
                    let hovered = row.contains(mouse);
                    draw_rrect_bordered(
                        row.x,
                        row.y,
                        row.w,
                        row.h,
                        5.0,
                        1.0,
                        if active || hovered {
                            ui_surface_active()
                        } else {
                            ui_surface()
                        },
                        if active || hovered {
                            ui_accent()
                        } else {
                            ui_border()
                        },
                    );
                    draw_circle(
                        row.x + 12.0,
                        row.y + row.h * 0.5,
                        3.5,
                        if active { ui_accent() } else { ui_dim() },
                    );
                    ui_text(
                        &app.ui_font,
                        &ellipsize_width(
                            &format!("{}{}", if active { "EDITING  ·  " } else { "" }, model.name),
                            14,
                            row.w - 124.0,
                        ),
                        row.x + 22.0,
                        row.y + 21.0,
                        if model.dirty { YELLOW } else { WHITE },
                    );
                    if !active {
                        text_button(
                            &app.ui_font,
                            editing_dff_model_move_rect(dff, index),
                            "Move Here",
                            false,
                        );
                    }
                }
            }
        }
        Some(EditingAsset::Col(col)) => {
            ui_text_bold(
                &format!("COL Preview: {}", ellipsize(&col.name, 42)),
                center.x + 14.0,
                center.y + 24.0,
                18,
                WHITE,
            );
            ui_text(
                &app.ui_font,
                "Selected face is highlighted in yellow.",
                center.x + 14.0,
                center.y + 48.0,
                ui_dim(),
            );
        }
        None => {
            draw_rrect_bordered(
                center.x,
                center.y,
                center.w,
                center.h,
                8.0,
                1.0,
                Color::new(0.035, 0.040, 0.050, 0.46),
                ui_border(),
            );
            ui_text_bold("No Asset Open", center.x + 20.0, center.y + 34.0, 20, WHITE);
            ui_text(
                &app.ui_font,
                "Open a DFF, COL, or TXD from the archive list.",
                center.x + 20.0,
                center.y + 64.0,
                ui_dim(),
            );
        }
    }
}

pub(super) fn draw_dff_uv_editor(app: &AppState, dff: &EditingDffState) {
    let center = dff_uv_editor_panel_rect(&dff.uv_editor);
    let splitter = dff_uv_editor_splitter_rect(&dff.uv_editor);
    let view = dff_uv_editor_view_rect(&dff.uv_editor);
    draw_rectangle(
        splitter.x,
        splitter.y,
        splitter.w,
        splitter.h,
        if dff.uv_editor.resizing_split {
            ui_accent()
        } else {
            Color::new(0.18, 0.19, 0.22, 1.0)
        },
    );
    draw_line(
        splitter.center().x - 24.0,
        splitter.center().y,
        splitter.center().x + 24.0,
        splitter.center().y,
        2.0,
        Color::new(0.72, 0.74, 0.78, 0.9),
    );
    draw_rrect_bordered(
        center.x,
        center.y,
        center.w,
        center.h,
        8.0,
        1.0,
        Color::new(0.025, 0.030, 0.038, 0.98),
        ui_border(),
    );
    let close = dff_uv_editor_toolbar_rect(&dff.uv_editor, 0);
    let menu_buttons = [
        (
            DffUvMenu::Select,
            dff_uv_editor_toolbar_rect(&dff.uv_editor, 1),
            "Select ▾",
        ),
        (
            DffUvMenu::View,
            dff_uv_editor_toolbar_rect(&dff.uv_editor, 2),
            "View ▾",
        ),
        (
            DffUvMenu::Snap,
            dff_uv_editor_toolbar_rect(&dff.uv_editor, 3),
            "Snap ▾",
        ),
        (
            DffUvMenu::Align,
            dff_uv_editor_toolbar_rect(&dff.uv_editor, 4),
            "Transform ▾",
        ),
        (
            DffUvMenu::Display,
            dff_uv_editor_toolbar_rect(&dff.uv_editor, 5),
            "Display ▾",
        ),
    ];
    text_button(&app.ui_font, close, "Close", false);
    for (menu, rect, label) in menu_buttons {
        text_button(&app.ui_font, rect, label, dff.uv_editor.menu == Some(menu));
    }

    draw_rectangle(
        view.x,
        view.y,
        view.w,
        view.h,
        Color::new(0.055, 0.060, 0.070, 1.0),
    );
    let (origin, size) = dff_uv_editor_transform(view, &dff.uv_editor);
    begin_ui_clip(view);
    let texture = dff
        .material_thumbnails
        .get(dff.selected_material)
        .and_then(Option::as_ref);
    let (min_u, max_u, min_v, max_v) = dff_uv_visible_texture_tiles(view, &dff.uv_editor);
    for tile_v in min_v..=max_v {
        for tile_u in min_u..=max_u {
            let tile_origin = origin + vec2(tile_u as f32 * size.x, tile_v as f32 * size.y);
            let checker = size / 8.0;
            if checker.x >= 1.0 && checker.y >= 1.0 {
                for y in 0..8 {
                    for x in 0..8 {
                        let shade = if (x + y) % 2 == 0 { 0.30 } else { 0.20 };
                        draw_rectangle(
                            tile_origin.x + x as f32 * checker.x,
                            tile_origin.y + y as f32 * checker.y,
                            checker.x,
                            checker.y,
                            Color::new(shade, shade, shade, 1.0),
                        );
                    }
                }
            } else {
                draw_rectangle(
                    tile_origin.x,
                    tile_origin.y,
                    size.x,
                    size.y,
                    Color::new(0.24, 0.24, 0.24, 1.0),
                );
            }
            if let Some(texture) = texture {
                draw_texture_ex(
                    texture,
                    tile_origin.x,
                    tile_origin.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(size),
                        ..Default::default()
                    },
                );
            }
            draw_rectangle_lines(
                tile_origin.x,
                tile_origin.y,
                size.x,
                size.y,
                1.0,
                Color::new(0.62, 0.64, 0.68, 0.42),
            );
        }
    }
    draw_rectangle_lines(
        origin.x,
        origin.y,
        size.x,
        size.y,
        2.0,
        Color::new(0.75, 0.75, 0.78, 0.8),
    );

    let mut step = dff.uv_editor.grid_step.max(1.0 / 1024.0);
    if dff.uv_editor.snap_grid {
        while size.min_element() * step < 12.0 && step < 4.0 {
            step *= 2.0;
        }
    }
    if dff.uv_editor.snap_grid || size.min_element() * step >= 18.0 {
        let uv_min = dff_uv_from_screen(view, &dff.uv_editor, vec2(view.x, view.y));
        let uv_max =
            dff_uv_from_screen(view, &dff.uv_editor, vec2(view.x + view.w, view.y + view.h));
        let mut u = (uv_min.u / step).floor() * step;
        while u <= uv_max.u && u.is_finite() {
            let x = origin.x + u * size.x;
            draw_line(
                x,
                view.y,
                x,
                view.y + view.h,
                1.0,
                Color::new(0.45, 0.48, 0.52, 0.25),
            );
            u += step;
        }
        let mut v = (uv_min.v / step).floor() * step;
        while v <= uv_max.v && v.is_finite() {
            let y = origin.y + v * size.y;
            draw_line(
                view.x,
                y,
                view.x + view.w,
                y,
                1.0,
                Color::new(0.45, 0.48, 0.52, 0.25),
            );
            v += step;
        }
    }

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
            .iter()
            .map(|index| dff.raw.uvs.get(*index).copied())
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
        let selected = indices
            .iter()
            .all(|index| dff.uv_editor.selected.contains(index));
        if !selected && !dff.uv_editor.show_material_outlines {
            continue;
        }
        let color = if selected {
            Color::new(1.0, 0.72, 0.10, 0.95)
        } else {
            Color::new(0.10, 0.85, 1.0, 0.22)
        };
        for edge in [(0, 1), (1, 2), (2, 0)] {
            let a = dff_uv_to_screen(view, &dff.uv_editor, points[edge.0]);
            let b = dff_uv_to_screen(view, &dff.uv_editor, points[edge.1]);
            draw_line(a.x, a.y, b.x, b.y, if selected { 2.2 } else { 1.3 }, color);
        }
    }
    for index in dff_uv_selected_face_vertices(dff) {
        let Some(uv) = dff.raw.uvs.get(index).copied() else {
            continue;
        };
        if !uv.u.is_finite() || !uv.v.is_finite() {
            continue;
        }
        let point = dff_uv_to_screen(view, &dff.uv_editor, uv);
        let selected = dff.uv_editor.selected.contains(&index);
        let hovered = dff.uv_editor.hovered == Some(index);
        if !selected && !hovered && !dff.uv_editor.show_material_outlines {
            continue;
        }
        draw_circle(
            point.x,
            point.y,
            if hovered {
                6.5
            } else if selected {
                5.0
            } else {
                3.8
            },
            if selected {
                YELLOW
            } else if hovered {
                WHITE
            } else {
                Color::new(0.10, 0.85, 1.0, 0.38)
            },
        );
        draw_circle_lines(
            point.x,
            point.y,
            if selected { 5.0 } else { 3.8 },
            1.0,
            Color::new(0.02, 0.03, 0.04, 1.0),
        );
    }
    if let Some(center) = dff_uv_selection_center_screen(dff, view) {
        let mouse: Vec2 = mouse_position().into();
        let hovered = dff_uv_gizmo_hit(center, mouse);
        let active = dff.uv_editor.transform.as_ref();
        let u_active = hovered == Some(DffUvGizmoHit::MoveU)
            || active.is_some_and(|transform| {
                transform.mode == DffUvTransformMode::Grab && transform.axis == DffUvAxis::U
            });
        let v_active = hovered == Some(DffUvGizmoHit::MoveV)
            || active.is_some_and(|transform| {
                transform.mode == DffUvTransformMode::Grab && transform.axis == DffUvAxis::V
            });
        let rotate_active = hovered == Some(DffUvGizmoHit::Rotate)
            || active.is_some_and(|transform| transform.mode == DffUvTransformMode::Rotate);
        let free_active = hovered == Some(DffUvGizmoHit::MoveFree)
            || active.is_some_and(|transform| {
                transform.mode == DffUvTransformMode::Grab && transform.axis == DffUvAxis::Free
            });
        let u_color = if u_active {
            Color::new(1.0, 0.65, 0.30, 1.0)
        } else {
            Color::new(0.95, 0.20, 0.20, 1.0)
        };
        let v_color = if v_active {
            Color::new(0.75, 1.0, 0.35, 1.0)
        } else {
            Color::new(0.25, 0.90, 0.35, 1.0)
        };
        let ring_color = if rotate_active {
            Color::new(1.0, 0.72, 0.15, 1.0)
        } else {
            Color::new(0.80, 0.82, 0.86, 0.82)
        };
        draw_circle_lines(
            center.x,
            center.y,
            42.0,
            if rotate_active { 3.0 } else { 1.5 },
            ring_color,
        );
        let u_end = center + vec2(64.0, 0.0);
        draw_line(center.x, center.y, u_end.x, u_end.y, 3.0, u_color);
        draw_triangle(
            u_end + vec2(7.0, 0.0),
            u_end + vec2(-5.0, -6.0),
            u_end + vec2(-5.0, 6.0),
            u_color,
        );
        let v_end = center + vec2(0.0, 64.0);
        draw_line(center.x, center.y, v_end.x, v_end.y, 3.0, v_color);
        draw_triangle(
            v_end + vec2(0.0, 7.0),
            v_end + vec2(-6.0, -5.0),
            v_end + vec2(6.0, -5.0),
            v_color,
        );
        draw_rectangle(
            center.x - 7.0,
            center.y - 7.0,
            14.0,
            14.0,
            if free_active {
                WHITE
            } else {
                Color::new(0.92, 0.92, 0.94, 1.0)
            },
        );
        draw_rectangle_lines(
            center.x - 7.0,
            center.y - 7.0,
            14.0,
            14.0,
            1.0,
            Color::new(0.03, 0.035, 0.045, 1.0),
        );
        ui_text_size(&app.ui_font, "X", u_end.x + 9.0, u_end.y + 5.0, 13, u_color);
        ui_text_size(
            &app.ui_font,
            "Y",
            v_end.x - 4.0,
            v_end.y + 18.0,
            13,
            v_color,
        );
    }
    if let Some(start) = dff.uv_editor.box_start {
        let mouse: Vec2 = mouse_position().into();
        draw_rectangle_lines(
            start.x.min(mouse.x),
            start.y.min(mouse.y),
            (start.x - mouse.x).abs(),
            (start.y - mouse.y).abs(),
            1.5,
            ui_accent(),
        );
    }
    end_ui_clip();
    let texture_name = dff
        .raw
        .material_textures
        .get(dff.selected_material)
        .map(String::as_str)
        .unwrap_or("<no texture>");
    let mode = dff
        .uv_editor
        .transform
        .as_ref()
        .map(|transform| {
            let axis = match transform.axis {
                DffUvAxis::Free => "XY",
                DffUvAxis::U => "X",
                DffUvAxis::V => "Y",
            };
            let numeric = (!transform.numeric_input.is_empty())
                .then(|| format!(" {}×", transform.numeric_input))
                .unwrap_or_default();
            format!(" · {:?} {axis}{numeric}", transform.mode)
        })
        .unwrap_or_default();
    let summary = format!(
        "{} · {} selected · zoom {:.0}%{}",
        ellipsize(texture_name, 22),
        dff.uv_editor.selected.len(),
        dff.uv_editor.zoom * 100.0,
        mode
    );
    ui_text_size(
        &app.ui_font,
        &ellipsize_width(&summary, 14, view.w - 8.0),
        view.x + 4.0,
        view.y + view.h + 17.0,
        14,
        ui_muted(),
    );
    ui_text_size(
        &app.ui_font,
        &ellipsize_width(
            "G move · S scale · R rotate · M merge · Y split · L island · arrows nudge · Home fit",
            13,
            view.w - 8.0,
        ),
        view.x + 4.0,
        view.y + view.h + 34.0,
        13,
        ui_muted(),
    );
    if let Some(menu) = dff.uv_editor.menu {
        let (button, labels, active): (Rect, &[&str], [bool; 8]) = match menu {
            DffUvMenu::Select => (
                dff_uv_editor_toolbar_rect(&dff.uv_editor, 1),
                &["Select All", "Deselect All", "Split Selected UVs"],
                [false; 8],
            ),
            DffUvMenu::View => (
                dff_uv_editor_toolbar_rect(&dff.uv_editor, 2),
                &["Fit View", "Zoom In", "Zoom Out"],
                [false; 8],
            ),
            DffUvMenu::Snap => (
                dff_uv_editor_toolbar_rect(&dff.uv_editor, 3),
                &[
                    "Grid Snap",
                    "Vertex Snap",
                    "Finer Increment",
                    "Coarser Increment",
                ],
                [
                    dff.uv_editor.snap_grid,
                    dff.uv_editor.snap_vertices,
                    false,
                    false,
                    false,
                    false,
                    false,
                    false,
                ],
            ),
            DffUvMenu::Align => (
                dff_uv_editor_toolbar_rect(&dff.uv_editor, 4),
                &[
                    "Snap to Left Edge",
                    "Snap to Right Edge",
                    "Snap to Top Edge",
                    "Snap to Bottom Edge",
                    "Rotate 90°",
                    "Mirror X",
                    "Mirror Y",
                    "Blend with neighbors",
                ],
                [false; 8],
            ),
            DffUvMenu::Display => (
                dff_uv_editor_toolbar_rect(&dff.uv_editor, 5),
                &["Repeat Texture", "Material Outlines", "Selection Outline"],
                [
                    dff.uv_editor.repeat_texture,
                    dff.uv_editor.show_material_outlines,
                    dff.uv_editor.show_material_selection_outlines,
                    false,
                    false,
                    false,
                    false,
                    false,
                ],
            ),
        };
        let popup = dff_uv_editor_menu_rect(button, labels.len());
        draw_rrect_bordered(
            popup.x,
            popup.y,
            popup.w,
            popup.h,
            5.0,
            1.0,
            Color::new(0.055, 0.060, 0.070, 1.0),
            ui_border(),
        );
        for (index, label) in labels.iter().enumerate() {
            text_button(
                &app.ui_font,
                dff_uv_editor_menu_item_rect(popup, index),
                label,
                active[index],
            );
        }
    }
    draw_editor_tooltip(&app.ui_font, close, "dff.uv_close");
}

pub(super) fn draw_editing_txd_material_picker(app: &AppState, txd: &EditingTxdState) {
    if !txd.material_picker_open {
        return;
    }
    let entry = txd.textures.get(txd.selected);
    let texture = entry.map(|entry| entry.name.as_str()).unwrap_or("");
    let fingerprint = entry.and_then(|entry| entry.fingerprint);
    draw_collision_material_picker(
        app,
        texture,
        Some(&txd.name),
        fingerprint,
        txd.material_picker_scope,
        &txd.material_picker_search,
        txd.material_picker_scroll,
    );
}
