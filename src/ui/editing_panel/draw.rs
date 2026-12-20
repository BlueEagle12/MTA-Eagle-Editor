use super::*;

pub(super) fn draw_dff_collision_material_picker(app: &AppState, dff: &EditingDffState) {
    if !dff.collision_material_picker_open {
        return;
    }
    let texture = dff
        .raw
        .material_textures
        .get(dff.selected_material)
        .map(String::as_str)
        .unwrap_or("");
    let fingerprint = editing_dff_texture_fingerprint(&app.txd_textures, dff);
    draw_collision_material_picker(
        app,
        texture,
        dff.txd_context.as_deref(),
        fingerprint,
        dff.collision_material_picker_scope,
        &dff.collision_material_picker_search,
        dff.collision_material_picker_scroll,
    );
}

pub(super) fn draw_collision_material_picker(
    app: &AppState,
    texture: &str,
    txd_name: Option<&str>,
    fingerprint: Option<TextureContentFingerprint>,
    scope: CollisionMaterialAssignmentScope,
    search_text: &str,
    scroll: f32,
) {
    let popup = editing_txd_material_picker_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        8.0,
        1.0,
        Color::new(0.035, 0.043, 0.054, 0.99),
        ui_accent(),
    );
    ui_text_bold(
        &format!("Collision Material: {}", ellipsize(texture, 34)),
        popup.x + 18.0,
        popup.y + 28.0,
        17,
        WHITE,
    );
    let identical_count = fingerprint.map(|fingerprint| {
        app.txd_textures
            .values()
            .flatten()
            .filter(|entry| entry.content_fingerprint == fingerprint)
            .count()
    });
    for option in CollisionMaterialAssignmentScope::ALL {
        let available = collision_material_scope_available(option, txd_name, fingerprint);
        let label = match option {
            CollisionMaterialAssignmentScope::ExactTxd => txd_name
                .map(|txd| format!("Exact: {}", ellipsize(txd, 12)))
                .unwrap_or_else(|| "Exact unavailable".to_string()),
            CollisionMaterialAssignmentScope::IdenticalContent => identical_count
                .map(|count| format!("Identical ({count})"))
                .unwrap_or_else(|| "Identical unavailable".to_string()),
            CollisionMaterialAssignmentScope::GlobalName => "Global name".to_string(),
        };
        text_button(
            &app.ui_font,
            editing_txd_material_scope_rect(option),
            &label,
            scope == option && available,
        );
    }
    let search = editing_txd_material_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        6.0,
        1.0,
        Color::new(0.055, 0.064, 0.078, 1.0),
        ui_accent(),
    );
    ui_text(
        &app.ui_font,
        if search_text.is_empty() {
            "Search material name or ID..."
        } else {
            search_text
        },
        search.x + 9.0,
        search.y + 20.0,
        if search_text.is_empty() {
            ui_muted()
        } else {
            WHITE
        },
    );
    let list = editing_txd_material_list_rect();
    let options = editing_txd_material_filtered(search_text);
    let row_h = 26.0;
    let visible = (list.h / row_h).floor().max(1.0) as usize;
    let start = scroll
        .floor()
        .max(0.0)
        .min(options.len().saturating_sub(visible) as f32) as usize;
    let assigned = match scope {
        CollisionMaterialAssignmentScope::ExactTxd => txd_name.and_then(|txd| {
            if app.material_classes.txd_is_no_collision(txd, texture) {
                Some(CollisionMaterialPickerValue::NoCollision)
            } else {
                app.material_classes
                    .txd_material(txd, texture)
                    .map(CollisionMaterialPickerValue::Material)
            }
        }),
        CollisionMaterialAssignmentScope::IdenticalContent => fingerprint.and_then(|fingerprint| {
            if app.material_classes.content_is_no_collision(fingerprint) {
                Some(CollisionMaterialPickerValue::NoCollision)
            } else {
                app.material_classes
                    .content_material(fingerprint)
                    .map(CollisionMaterialPickerValue::Material)
            }
        }),
        CollisionMaterialAssignmentScope::GlobalName => {
            if app.material_classes.global_is_no_collision(texture) {
                Some(CollisionMaterialPickerValue::NoCollision)
            } else {
                app.material_classes
                    .global_material(texture)
                    .map(CollisionMaterialPickerValue::Material)
            }
        }
    };
    begin_ui_clip(list);
    for row in 0..visible {
        let Some((choice, name)) = options.get(start + row).copied() else {
            break;
        };
        let rect = Rect::new(list.x, list.y + row as f32 * row_h, list.w, row_h - 2.0);
        let selected = assigned == Some(choice);
        if selected || rect.contains(mouse_position().into()) {
            draw_rrect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        let swatch = match choice {
            CollisionMaterialPickerValue::NoCollision => [0.70, 0.12, 0.12, 1.0],
            CollisionMaterialPickerValue::Material(id) => collision_material_color(id, 1.0),
        };
        draw_rrect(
            rect.x + 6.0,
            rect.y + 5.0,
            14.0,
            14.0,
            3.0,
            Color::new(swatch[0], swatch[1], swatch[2], 1.0),
        );
        ui_text_size(
            &app.ui_font,
            &match choice {
                CollisionMaterialPickerValue::NoCollision => {
                    "No Collision — exclude these faces".to_string()
                }
                CollisionMaterialPickerValue::Material(id) => {
                    format!("{name} ({id})")
                }
            },
            rect.x + 28.0,
            rect.y + 18.0,
            14,
            if selected { ui_accent() } else { LIGHTGRAY },
        );
    }
    end_ui_clip();
    let track = editing_txd_material_scrollbar_rect();
    let max_scroll = options.len().saturating_sub(visible) as f32;
    if max_scroll > 0.0 {
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            options.len() as f32,
            24.0,
            start as f32,
        ) {
            let state = if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
    ui_text_size(
        &app.ui_font,
        "Click the selected material again to clear it. Esc closes.",
        popup.x + 18.0,
        popup.y + popup.h - 16.0,
        13,
        ui_muted(),
    );
}

pub(super) fn draw_archive_browser(app: &AppState) {
    let left = editing_archive_rect();
    draw_panel_rect(&app.ui_font, left, Some("IMG Browser"));
    text_button(
        &app.ui_font,
        editing_merge_img_rect(),
        "Merge IMG",
        app.editing.merge_rx.is_some() || app.editing.merge_apply_job.is_some(),
    );
    let search = editing_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        5.0,
        1.0,
        Color::new(0.045, 0.052, 0.064, 1.0),
        if app.editing.search_active {
            ui_accent()
        } else {
            ui_border()
        },
    );
    ui_text(
        &app.ui_font,
        if app.editing.search.is_empty() {
            "Filter entries..."
        } else {
            &app.editing.search
        },
        search.x + 9.0,
        search.y + 20.0,
        if app.editing.search.is_empty() {
            ui_muted()
        } else {
            WHITE
        },
    );

    ui_text(
        &app.ui_font,
        "Name",
        left.x + 14.0,
        left.y + 94.0,
        ui_muted(),
    );
    ui_text(
        &app.ui_font,
        "Type",
        left.x + left.w - 164.0,
        left.y + 94.0,
        ui_muted(),
    );
    ui_text(
        &app.ui_font,
        "Size",
        left.x + left.w - 88.0,
        left.y + 94.0,
        ui_muted(),
    );
    let filtered = editing_filtered_indices(app);
    let visible = ((left.h - 154.0) / EDIT_ROW_H).floor().max(1.0) as usize;
    let start = app.editing.scroll.floor() as usize;
    for row_slot in 0..visible {
        let Some(idx) = filtered.get(start + row_slot).copied() else {
            break;
        };
        let Some(row) = app.editing.rows.get(idx) else {
            continue;
        };
        let row_rect = editing_row_rect(row_slot);
        let selected = app.editing.selected_row == start + row_slot;
        let key = editing_key(&row.entry.name);
        let staged = app.editing.modified_entries.contains_key(&key);
        if selected || (!scrollbar_hover_suppressed() && row_rect.contains(mouse_position().into()))
        {
            draw_rrect(
                row_rect.x,
                row_rect.y,
                row_rect.w,
                row_rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        ui_text(
            &app.ui_font,
            &ellipsize_width(&row.entry.name, 16, row_rect.w - 185.0),
            row_rect.x + 8.0,
            row_rect.y + 20.0,
            if selected { ui_accent() } else { WHITE },
        );
        ui_text(
            &app.ui_font,
            editing_entry_type(&row.entry.name),
            left.x + left.w - 164.0,
            row_rect.y + 20.0,
            if staged { YELLOW } else { ui_dim() },
        );
        ui_text(
            &app.ui_font,
            &format_bytes(row.logical_size),
            left.x + left.w - 88.0,
            row_rect.y + 20.0,
            ui_muted(),
        );
    }
    let max_scroll = filtered.len().saturating_sub(visible) as f32;
    if max_scroll > 0.0 {
        let track = Rect::new(
            left.x + left.w - 6.0,
            left.y + 106.0,
            3.0,
            visible as f32 * EDIT_ROW_H,
        );
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            filtered.len() as f32,
            20.0,
            app.editing.scroll,
        ) {
            let state = if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::ImgArchive) {
                ScrollbarVisualState::Dragging
            } else if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
    icon_button(
        &app.ui_font,
        editing_open_entry_rect(),
        &app.icons.select,
        false,
        true,
        "Open selected asset",
    );
    icon_button(
        &app.ui_font,
        editing_add_entry_rect(),
        &app.icons.duplicate,
        false,
        true,
        "Add file to IMG",
    );
    icon_button(
        &app.ui_font,
        editing_replace_entry_rect(),
        &app.icons.redo,
        false,
        true,
        "Replace selected entry",
    );
    icon_button(
        &app.ui_font,
        editing_delete_entry_rect(),
        &app.icons.delete,
        false,
        true,
        "Delete selected entry",
    );
    icon_button(
        &app.ui_font,
        editing_extract_entry_rect(),
        &app.icons.save,
        false,
        true,
        "Extract selected entry",
    );
}

pub(super) fn draw_active_asset_editor(app: &AppState) {
    let right = editing_asset_rect();
    draw_panel_rect(&app.ui_font, right, None);
    match app.editing.asset.as_ref() {
        Some(EditingAsset::Txd(txd)) => draw_txd_asset(app, right, txd),
        Some(EditingAsset::Dff(dff)) => draw_dff_asset(app, right, dff),
        Some(EditingAsset::Col(col)) => draw_col_asset(app, right, col),
        None => {
            ui_text(
                &app.ui_font,
                "Open a .txd, .dff, or .col entry from the archive list.",
                right.x + 16.0,
                right.y + 62.0,
                ui_dim(),
            );
            ui_text(
                &app.ui_font,
                &app.editing.message,
                right.x + 16.0,
                right.y + 90.0,
                ui_muted(),
            );
        }
    }
    draw_texture_category_menu(app);
}

pub(super) fn texture_category_menu_rect(menu: &TextureCategoryMenu) -> Rect {
    let width = 220.0;
    let height = 42.0 + (TEXTURE_CATEGORY_PRESETS.len() as f32 + 1.0) * 26.0;
    Rect::new(
        menu.position.x.min(screen_width() - width - 8.0).max(8.0),
        menu.position
            .y
            .min(screen_height() - height - STATUS_H - 8.0)
            .max(TOP_H + 8.0),
        width,
        height,
    )
}

pub(super) fn draw_texture_category_menu(app: &AppState) {
    let Some(menu) = app.editing.texture_category_menu.as_ref() else {
        return;
    };
    clear_pending_ui_tooltip();
    let rect = texture_category_menu_rect(menu);
    draw_rrect_bordered(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        8.0,
        1.0,
        Color::new(0.045, 0.052, 0.064, 0.99),
        ui_accent(),
    );
    ui_text_bold(
        &format!("Categorize {}", ellipsize(&menu.texture_name, 18)),
        rect.x + 12.0,
        rect.y + 27.0,
        16,
        WHITE,
    );
    let current = app
        .material_classes
        .texture_category(&menu.txd_name, &menu.texture_name);
    let mouse: Vec2 = mouse_position().into();
    for row in 0..=TEXTURE_CATEGORY_PRESETS.len() {
        let label = if row == 0 {
            "Uncategorized"
        } else {
            TEXTURE_CATEGORY_PRESETS[row - 1]
        };
        let row_rect = Rect::new(
            rect.x + 6.0,
            rect.y + 38.0 + row as f32 * 26.0,
            rect.w - 12.0,
            24.0,
        );
        let selected = if row == 0 {
            current.is_none()
        } else {
            current.is_some_and(|category| category.eq_ignore_ascii_case(label))
        };
        if selected || row_rect.contains(mouse) {
            draw_rrect(
                row_rect.x,
                row_rect.y,
                row_rect.w,
                row_rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        ui_text(
            &app.ui_font,
            label,
            row_rect.x + 8.0,
            row_rect.y + 17.0,
            if selected { ui_accent() } else { WHITE },
        );
    }
}

pub(super) fn handle_editing_texture_category_menu(app: &mut AppState, mouse: Vec2) -> bool {
    let Some(menu) = app.editing.texture_category_menu.clone() else {
        return false;
    };
    if is_key_pressed(KeyCode::Escape) || is_mouse_button_pressed(MouseButton::Right) {
        app.editing.texture_category_menu = None;
        return true;
    }
    if !is_mouse_button_pressed(MouseButton::Left) {
        return true;
    }
    let rect = texture_category_menu_rect(&menu);
    if rect.contains(mouse) && mouse.y >= rect.y + 38.0 {
        let row = ((mouse.y - rect.y - 38.0) / 26.0).floor() as usize;
        if row <= TEXTURE_CATEGORY_PRESETS.len() {
            let category = (row > 0).then(|| TEXTURE_CATEGORY_PRESETS[row - 1]);
            if app.material_classes.set_texture_category(
                &menu.txd_name,
                &menu.texture_name,
                category,
            ) {
                app.material_classes_dirty = true;
            }
            app.status_message = match category {
                Some(category) => format!(
                    "Categorized {} as {}. Save to keep this EagleScene change.",
                    menu.texture_name, category
                ),
                None => format!(
                    "Cleared the category for {}. Save to keep this EagleScene change.",
                    menu.texture_name
                ),
            };
        }
    }
    app.editing.texture_category_menu = None;
    true
}

pub(super) fn draw_txd_asset(app: &AppState, right: Rect, txd: &EditingTxdState) {
    ui_text_bold(&txd.name, right.x + 16.0, right.y + 30.0, 18, WHITE);
    let filtered = editing_txd_filtered_indices(txd, &app.material_classes);
    ui_text(
        &app.ui_font,
        &if txd.search.trim().is_empty() && txd.category_filter.is_empty() {
            format!("{} texture(s)", txd.textures.len())
        } else {
            format!("{} of {} texture(s)", filtered.len(), txd.textures.len())
        },
        right.x + 16.0,
        right.y + 60.0,
        ui_dim(),
    );

    let search = editing_txd_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        5.0,
        1.0,
        Color::new(0.045, 0.052, 0.064, 1.0),
        if txd.search_active {
            ui_accent()
        } else {
            ui_border()
        },
    );
    let search_text = if txd.search.is_empty() {
        "Search textures...".to_string()
    } else {
        ellipsize_width(&txd.search, 16, search.w - 20.0)
    };
    ui_text(
        &app.ui_font,
        &search_text,
        search.x + 9.0,
        search.y + 20.0,
        if txd.search.is_empty() {
            ui_muted()
        } else {
            WHITE
        },
    );
    if txd.search_active && (get_time() * 2.0) as i32 % 2 == 0 {
        let caret_x =
            (search.x + 9.0 + ui_text_width(&search_text, 16)).min(search.x + search.w - 8.0);
        draw_line(
            caret_x,
            search.y + 6.0,
            caret_x,
            search.y + 22.0,
            1.0,
            WHITE,
        );
    }
    text_button(
        &app.ui_font,
        editing_txd_category_rect(),
        &ellipsize(texture_category_filter_label(&txd.category_filter), 16),
        !txd.category_filter.is_empty(),
    );

    let list = editing_txd_list_rect();
    let visible = (list.h / 32.0).floor().max(1.0) as usize;
    let max_start = filtered.len().saturating_sub(visible);
    let start = (txd.scroll.floor() as usize).min(max_start);
    for row in 0..visible {
        let Some(idx) = filtered.get(start + row).copied() else {
            break;
        };
        let Some(entry) = txd.textures.get(idx) else {
            break;
        };
        let rect = Rect::new(list.x, list.y + row as f32 * 32.0, list.w - 10.0, 28.0);
        let selected = idx == txd.selected;
        if selected || rect.contains(mouse_position().into()) {
            draw_rrect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        let thumb_rect = Rect::new(rect.x + 5.0, rect.y + 3.0, 22.0, 22.0);
        draw_rrect_bordered(
            thumb_rect.x,
            thumb_rect.y,
            thumb_rect.w,
            thumb_rect.h,
            4.0,
            1.0,
            Color::new(0.035, 0.040, 0.050, 1.0),
            ui_border(),
        );
        if let Some(thumbnail) = entry.thumbnail.as_ref() {
            draw_texture_ex(
                thumbnail,
                thumb_rect.x + 2.0,
                thumb_rect.y + 2.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(thumb_rect.w - 4.0, thumb_rect.h - 4.0)),
                    ..Default::default()
                },
            );
        }
        ui_text(
            &app.ui_font,
            &ellipsize_width(&entry.name, 16, rect.w - 158.0),
            rect.x + 34.0,
            rect.y + 20.0,
            if selected { ui_accent() } else { WHITE },
        );
        if let Some(category) = app
            .material_classes
            .texture_category(&txd.name, &entry.name)
        {
            let badge_w = (ui_text_width(category, 12) + 12.0).min(86.0);
            let badge = Rect::new(
                rect.x + rect.w - 130.0 - badge_w,
                rect.y + 5.0,
                badge_w,
                18.0,
            );
            draw_rrect(badge.x, badge.y, badge.w, badge.h, 7.0, ui_surface_active());
            ui_text_size(
                &app.ui_font,
                &ellipsize(category, 12),
                badge.x + 6.0,
                badge.y + 13.0,
                12,
                ui_accent(),
            );
        }
        ui_text(
            &app.ui_font,
            &format!(
                "{}x{} {}",
                entry.width,
                entry.height,
                tx_format_label(entry.format)
            ),
            rect.x + rect.w - 124.0,
            rect.y + 20.0,
            ui_muted(),
        );
    }
    if filtered.is_empty() {
        ui_text(
            &app.ui_font,
            "No matching textures",
            list.x + 8.0,
            list.y + 22.0,
            ui_muted(),
        );
    } else if max_start > 0 {
        let track = Rect::new(
            list.x + list.w - 5.0,
            list.y,
            3.0,
            visible as f32 * 32.0 - 4.0,
        );
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            filtered.len() as f32,
            24.0,
            start as f32,
        ) {
            let state = if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::TxdTextures) {
                ScrollbarVisualState::Dragging
            } else if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
    text_button(&app.ui_font, editing_txd_add_rect(), "Add Textures", false);
    text_button(
        &app.ui_font,
        editing_txd_import_folder_rect(),
        "Import Folder",
        false,
    );
    text_button(&app.ui_font, editing_txd_replace_rect(), "Replace", false);
    text_button(&app.ui_font, editing_txd_rename_rect(), "Rename", false);
    text_button(
        &app.ui_font,
        editing_txd_export_all_rect(),
        "Export All",
        false,
    );
}

pub(super) fn editing_action_button(
    font: &Font,
    rect: Rect,
    icon: &Texture2D,
    label: &str,
    active: bool,
    danger: bool,
) {
    let mouse: Vec2 = mouse_position().into();
    let hovered = !scrollbar_hover_suppressed() && rect.contains(mouse);
    let bg = if active {
        ui_surface_active()
    } else if danger && hovered {
        Color::new(0.30, 0.12, 0.13, 1.0)
    } else if hovered {
        ui_surface_hover()
    } else {
        ui_surface()
    };
    let border = if active {
        ui_accent()
    } else if danger && hovered {
        Color::new(0.82, 0.34, 0.34, 1.0)
    } else if hovered {
        Color::new(0.34, 0.36, 0.40, 1.0)
    } else {
        ui_border()
    };
    draw_rrect(
        rect.x + 1.0,
        rect.y + 2.0,
        rect.w,
        rect.h,
        8.0,
        Color::new(0.0, 0.0, 0.0, 0.20),
    );
    draw_rrect_bordered(rect.x, rect.y, rect.w, rect.h, 8.0, 1.0, bg, border);
    draw_texture_ex(
        icon,
        rect.x + 7.0,
        rect.y + (rect.h - 18.0) * 0.5,
        if danger {
            Color::new(1.0, 0.72, 0.72, 1.0)
        } else {
            WHITE
        },
        DrawTextureParams {
            dest_size: Some(vec2(18.0, 18.0)),
            ..Default::default()
        },
    );
    let text_x = rect.x + 31.0;
    let visible = ellipsize_width(label, 16, rect.w - 38.0);
    ui_text(font, &visible, text_x, rect.y + rect.h * 0.5 + 6.0, WHITE);
    if hovered && visible != label {
        let tip_w = (label.len() as f32 * 7.5 + 18.0).max(42.0);
        draw_rrect_bordered(
            rect.x,
            rect.y - 30.0,
            tip_w,
            24.0,
            6.0,
            1.0,
            Color::new(0.025, 0.035, 0.050, 0.98),
            Color::new(0.25, 0.27, 0.30, 1.0),
        );
        ui_text(font, label, rect.x + 9.0, rect.y - 14.0, LIGHTGRAY);
    }
}

pub(super) fn draw_dff_mesh_category(rect: Rect, title: &str) {
    ui_text_bold(title, rect.x + 2.0, rect.y + 16.0, 13, ui_dim());
    let title_w = ui_text_width(title, 13);
    let line_x = rect.x + title_w + 12.0;
    draw_rrect(
        line_x,
        rect.y + 10.0,
        (rect.x + rect.w - line_x).max(0.0),
        1.0,
        0.5,
        ui_border(),
    );
}

pub(super) fn dff_mesh_tooltip(label: &str) -> &'static str {
    match label {
        "Import + Set Texture" => {
            "Import an image into the paired TXD and assign it to the selected DFF faces."
        }
        "Make Face" => {
            "Fill a selected vertex polygon or closed edge boundary with contextual UVs."
        }
        "Add Vertex" => {
            "Add a vertex at the origin or selection center, select it, and enter Move mode."
        }
        "Add Plane" => {
            "Add a two-face plane at the origin or selection center and enter Move mode."
        }
        "Add Cube" => {
            "Add a flat-shaded cube at the origin or selection center and enter Move mode."
        }
        "Delete Face" => "Delete the selected faces and clean up vertices they no longer use.",
        "Extrude Selection" => {
            "Extrude the selected vertices or edges, creating connected geometry to move outward."
        }
        "Subdivide" => "Split each selected face into smaller faces.",
        "Duplicate Faces" => "Copy the selected faces and their vertices inside this object.",
        "Shade Flat" => "Split selected face corners and assign one normal per face.",
        "Shade Smooth" => "Average selected face normals across matching corner positions.",
        "Mark Sharp" => {
            "Split the selected edges into hard normal boundaries that persist in the DFF."
        }
        "Area Average" => {
            "Average selected normals with each face weighted by its surface area, like Blender."
        }
        "Flip Selected" => {
            "Reverse the winding and visible normal direction of the selected faces only."
        }
        "Show Normals" => {
            "Toggle viewport lines that show the currently authored vertex-normal directions."
        }
        "Delete Vertex" => "Delete the selected vertices and any faces connected to them.",
        "Merge Selected" => {
            "Weld the selected vertices together. You will be asked how to handle UV seams."
        }
        "Merge by Distance" => {
            "Weld vertices that are within the editor's small default distance threshold."
        }
        "Knife" => {
            "Cut selected edges at their midpoints; in face mode, cut the longest edge of each selected face."
        }
        "Duplicate Material" => {
            "Duplicate the selected material, its properties, and all faces that use it."
        }
        "Delete Mat Faces" => "Delete every face that uses the currently selected material.",
        "Separate from Object" => {
            "Move the selected faces into a new DFF while leaving the remaining faces here."
        }
        "Select Internal Element" => {
            "Select every face belonging to the highlighted same-DFF component."
        }
        "Separate Internal Element" => {
            "Keep the selected faces in this DFF but give them an independent atomic, frame, and pivot."
        }
        "Pivot: Selection" => {
            "Move only the internal element's pivot to the current geometry selection without moving its vertices."
        }
        "Pivot: Element" => {
            "Move only the internal element's pivot to its own bounds center without moving its vertices."
        }
        "Pivot: Origin" => {
            "Move only the internal element's pivot to object origin without moving its vertices."
        }
        "Rotate Internal Pivot" => {
            "Rotate the internal element's local pivot axes by 90 degrees without moving its geometry."
        }
        "Split Material Limit" => {
            "Split this DFF into co-located elements with at most 152 materials each, preserving collision on the original."
        }
        "Pivot to Selection" => {
            "Move the object's pivot to the selected geometry, transform its paired COL, and update placements."
        }
        "Pivot to Bounds" => {
            "Move the object's pivot to its bounds center, transform its paired COL, and update placements."
        }
        "Freeform Pivot" => {
            "Place and rotate the object's pivot interactively with the viewport gimbal."
        }
        "Apply Pivot" => {
            "Bake the pivot into the DFF and paired COL, then compensate every referencing placement."
        }
        "Cancel Pivot" => "Discard the pending freeform pivot without changing the DFF.",
        _ => "",
    }
}

pub(super) fn draw_dff_mesh_tooltip(font: &Font, rect: Rect, label: &str) {
    let mouse: Vec2 = mouse_position().into();
    if !scrollbar_hover_suppressed() && rect.contains(mouse) {
        draw_text_tooltip(font, rect, dff_mesh_tooltip(label));
    }
}

pub(super) fn editor_tooltip(key: &str) -> &'static str {
    match key {
        "select.vertex" => "Select and edit individual vertices in the 3D preview.",
        "select.edge" => "Select and edit edges between connected vertices in the 3D preview.",
        "select.face" => "Select and edit complete triangle faces in the 3D preview.",
        "select.box_mode" => "Cycle whether box selection adds, removes, or toggles items.",
        "select.box_distance" => "Decrease or increase the box-selection depth tolerance.",
        "dff.add_2dfx" => "Add a new GTA 2DFX effect entry to this object.",
        "dff.delete_2dfx" => "Permanently remove the selected 2DFX effect entry.",
        "dff.2dfx_type" => "Choose the native GTA 2DFX effect type for the selected entry.",
        "dff.2dfx_payload" => "Inspect and edit the selected effect's native payload properties.",
        "dff.corona_preset" => "Add a configured GTA-compatible light corona preset.",
        "dff.regenerate_coronas" => {
            "Rebuild generated 2DFX coronas from the object's enabled light-emitter groups."
        }
        "dff.generate_fractures" => "Automatically build breakable fracture zones for this DFF.",
        "dff.manual_fracture" => "Create a breakable fracture zone from the selected faces.",
        "dff.fracture_origin" => {
            "Choose whether fracture pieces originate from the object or its collision geometry."
        }
        "dff.clear_fractures" => "Remove all authored breakable fracture zones from this DFF.",
        "dff.simulate_fractures" => "Preview or reset the object's break-apart animation.",
        "dff.texture_preview" => "Open a larger preview of the selected material texture.",
        "dff.texture_rename" => "Rename the selected texture and update references that use it.",
        "dff.texture_duplicate" => "Duplicate the selected texture under a new name.",
        "dff.material_use_txd" => {
            "Assign an existing texture from the paired TXD to this material."
        }
        "dff.material_import" => {
            "Import an image into the paired TXD and assign it to this material."
        }
        "dff.material_select_faces" => {
            "Select every face that uses the currently selected material."
        }
        "dff.material_new_faces" => {
            "Create a new material for the selected faces by copying their current material."
        }
        "dff.material_assign_faces" => "Assign the selected faces to the selected material slot.",
        "dff.material_remove_unused" => "Remove the selected material if no faces use it.",
        "dff.material_color" => {
            "Drag to adjust the selected material's red, green, blue, or alpha value."
        }
        "dff.material_color_preset" => "Apply this color preset to the selected material.",
        "dff.material_alpha_preset" => "Set the selected material's opacity to this percentage.",
        "dff.material_surface" => {
            "Adjust how strongly ambient, diffuse, or specular lighting affects this material."
        }
        "dff.collision_material" => {
            "Choose the collision surface class generated for this material's faces."
        }
        "dff.shadow_toggle" => {
            "Include or exclude this material, or the selected faces, from generated collision shadows."
        }
        "dff.shadow_scope" => {
            "Apply the collision-shadow setting to this DFF material or every use of its texture."
        }
        "dff.emitter_toggle" => {
            "Mark this material or the selected faces as a light-emitting surface."
        }
        "dff.emitter_source" => {
            "Choose whether emitted light uses material color, temperature, or a custom color."
        }
        "dff.emitter_scope" => {
            "Apply emitter settings to this material or every use of its texture."
        }
        "dff.emitter_cast_mode" => {
            "Switch between area light emitted by faces and grouped point lights."
        }
        "dff.emitter_shadows" => {
            "Toggle scene shadows for this face emitter. Disabling them reduces GPU shadow passes."
        }
        "dff.emitter_grouping" => {
            "Limit how far apart faces may be when grouped into one point light."
        }
        "dff.emitter_direction" => "Set the point light strength emitted in this direction.",
        "dff.emitter_day" => "Enable this emitter during the daytime lighting cycle.",
        "dff.emitter_night" => "Enable this emitter during the nighttime lighting cycle.",
        "dff.emitter_inversed" => "Also emit light from the reverse side of the selected faces.",
        "dff.emitter_brightness" => "Set the emitted light intensity multiplier.",
        "dff.emitter_falloff" => "Set the distance over which emitted light fades out.",
        "dff.emitter_temperature" => {
            "Drag to choose the emitted light's color temperature in kelvin."
        }
        "dff.emitter_color" => "Drag to adjust a custom emitted-light color channel.",
        "dff.face_texture_txd" => {
            "Create a new material for selected faces using a texture from the paired TXD."
        }
        "dff.face_texture_import" => {
            "Import an image and create a new textured material for selected faces."
        }
        "dff.anim_assign" => "Assign a UV animation from the paired TXD to the selected material.",
        "dff.anim_clear" => "Remove the UV animation assigned to the selected material.",
        "dff.anim_continuous" => {
            "Toggle seamless looping. Continuous mode uses whole wrapped texture tiles; disabling it allows fractional motion that visibly resets each loop."
        }
        "dff.anim_speed" => "Change the loop duration to make the UV scroll slower or faster.",
        "dff.anim_motion" => {
            "Scroll one whole texture tile per loop along U or V. Whole-tile motion loops continuously without snapping."
        }
        "dff.uv_editor" => "Open the detailed UV editor for the selected material.",
        "dff.uv_close" => "Close the UV editor and return to the 3D preview.",
        "dff.uv_select_all" => "Select all UV points belonging to the current material.",
        "dff.uv_grid_snap" => "Toggle snapping moved UV points to the visible grid.",
        "dff.uv_vertex_snap" => "Toggle snapping moved UV points onto nearby UV vertices.",
        "dff.uv_snap_less" => "Use a finer grid increment for UV snapping and arrow nudging.",
        "dff.uv_snap_more" => "Use a coarser grid increment for UV snapping and arrow nudging.",
        "dff.uv_zoom_out" => {
            "Zoom out from the center of the UV view. The mouse wheel zooms at the cursor."
        }
        "dff.uv_zoom_in" => {
            "Zoom in toward the center of the UV view. The mouse wheel zooms at the cursor."
        }
        "dff.uv_align_left" => {
            "Flatten selected UV vertices, edges, or faces against their leftmost U coordinate."
        }
        "dff.uv_align_right" => {
            "Flatten selected UV vertices, edges, or faces against their rightmost U coordinate."
        }
        "dff.uv_align_top" => {
            "Flatten selected UV vertices, edges, or faces against their topmost V coordinate."
        }
        "dff.uv_align_bottom" => {
            "Flatten selected UV vertices, edges, or faces against their bottommost V coordinate."
        }
        "dff.uv_fit" => {
            "Fit selected UVs, or the current material when none are selected, into the view."
        }
        "dff.uv_repeat" => {
            "Repeat the texture through visible UV tiles without changing authored UVs."
        }
        "dff.uv_nudge" => "Move selected UV coordinates a small step along the U or V axis.",
        "dff.uv_scale" => "Scale selected UV coordinates inward or outward around their center.",
        "dff.uv_rotate" => "Rotate selected UV coordinates by 15 degrees.",
        "dff.uv_blend_neighbors" => {
            "Blend only the selected face UVs. Shared corners are detached first so neighboring faces keep their existing UVs."
        }
        "dff.uv_unwrap_face" => "Planar-unwrap the selected faces into UV space.",
        "dff.uv_unwrap_material" => "Planar-unwrap every face using the selected material.",
        "dff.uv_face_aligned" => {
            "Project selected faces in their own plane, averaging the top and bottom edge angles so rotated geometry stays upright."
        }
        "dff.uv_box_face" => {
            "Box-project UVs for the selected faces using their dominant directions."
        }
        "dff.uv_box_material" => "Box-project UVs for every face using the selected material.",
        "dff.uv_cliff_face" => {
            "Unroll selected cliff-wall faces around Z. The upper and lower rims pin to the texture edges, and middle rows use surface-distance spacing."
        }
        "dff.uv_cliff_material" => {
            "Cliff-wrap every face using the selected material into a continuous, vertically pinned strip."
        }
        "dff.cutter_add" => "Add a movable box cutter without changing the mesh yet.",
        "dff.cutter_apply" => {
            "Apply the cutter now, splitting intersected faces at its boundary and removing only the geometry inside."
        }
        "dff.cutter_clear" => "Remove the active boolean cutter without changing more geometry.",
        "dff.cutter_resize" => "Resize the cutter along this axis.",
        "dff.generate_lod" => "Generate a lower-detail model from this DFF.",
        "dff.vehicle_convert" => {
            "Create a GTA:SA vehicle frame scaffold from this ordinary DFF, including chassis and wheel dummies."
        }
        "dff.vehicle_validate" => {
            "Check required vehicle frames, hierarchy, chassis geometry, chassis_vlo, and paired light markers."
        }
        "dff.vehicle_dummy" => {
            "Add, select, position, or parent geometry to a stock GTA:SA vehicle frame."
        }
        "dff.vehicle_collision" => {
            "Generate stock-style embedded vehicle collision using a curved shell and component-marked spheres."
        }
        "dff.vehicle_vlo" => {
            "Generate or replace the embedded chassis_vlo low-detail vehicle component."
        }
        "dff.vehicle_material" => {
            "Assign a stock GTA:SA vehicle paint, side-specific light, timed light, or strobe marker to this material."
        }
        "dff.optimize" => {
            "Open repair and optimization options for the DFF geometry and materials."
        }
        "dff.pair_txd" => "Choose the TXD used for texture previews, assignment, and imports.",
        "dff.generate_collision" => {
            "Generate collision geometry from this DFF using the current preset."
        }
        "dff.flip_normals" => "Reverse all face normals, changing which side faces outward.",
        "dff.stage" => "Stage this edited DFF so it is written on the next project save.",
        "col.overlay_toggle" => "Show or hide the paired DFF as a visual alignment overlay.",
        "col.overlay_pick" => "Choose a DFF to display over this collision model.",
        "col.overlay_regenerate" => {
            "Regenerate collision geometry from the paired DFF using the current preset."
        }
        "col.overlay_clear" => "Remove the paired DFF overlay from this editor session.",
        "col.safe" => "Mark whether this collision is trusted for automatic project processing.",
        "col.generation_mode" => {
            "Choose the collision-generation strategy used by regeneration tools."
        }
        "col.layer" => "Switch editing between regular collision and the shadow mesh layer.",
        "col.generate_shadow" => "Generate a closed shadow-casting mesh from the paired DFF.",
        "col.add_sphere" => "Add a collision sphere primitive.",
        "col.add_box" => "Add an axis-aligned collision box primitive.",
        "col.fit_box_to_object" => {
            "Set the selected collision box to the exact bounds of the paired DFF object."
        }
        "col.add_capsule" => "Add a capsule made from two spheres and a connecting cylinder.",
        "col.duplicate_primitive" => "Duplicate the selected collision primitive.",
        "col.box_pick" => "Choose whether viewport picking can select collision boxes.",
        "col.capsule_edges" => {
            "Switch the selected capsule between rounded and flat end transitions."
        }
        "col.material" => {
            "Choose the collision surface material for the selected face or primitive."
        }
        "col.light" => "Set the GTA collision lighting value for the selected face or primitive.",
        "col.select_material" => {
            "Select every collision face using the same material as the current face."
        }
        "col.primitive_size" => "Edit the selected primitive's radius or dimensions.",
        "col.primitive_rotation" => "Rotate the selected collision box around this axis.",
        "col.vertex_position" => "Edit the selected collision vertex coordinate on this axis.",
        "col.delete" => {
            "Delete the selected vertices, edges, or faces and connected invalid geometry."
        }
        "col.make_face" => {
            "Create a triangle or quad from the selected collision vertices or edges."
        }
        "col.flip_face" => {
            "Reverse the selected collision faces so their normals point the other way."
        }
        "col.merge_distance" => {
            "Weld collision vertices within the editor's small default distance threshold."
        }
        "col.optimize" => {
            "Simplify and optimize collision geometry while preserving its overall shape."
        }
        "col.cleanup" => "Remove invalid, degenerate, or unused collision geometry.",
        "col.validate" => {
            "Check the collision model for structural and game-compatibility problems."
        }
        "col.stage" => "Stage this edited COL so it is written on the next project save.",
        _ => "",
    }
}

pub(super) fn draw_editor_tooltip(font: &Font, rect: Rect, key: &str) {
    let mouse: Vec2 = mouse_position().into();
    if !scrollbar_hover_suppressed() && rect.contains(mouse) {
        draw_text_tooltip(font, rect, editor_tooltip(key));
    }
}

pub(super) fn draw_optional_editor_tooltip(font: &Font, rect: Option<Rect>, key: &str) {
    if let Some(rect) = rect {
        draw_editor_tooltip(font, rect, key);
    }
}

pub(super) fn draw_editor_tooltips_for_rects(font: &Font, rects: Option<&[Rect]>, key: &str) {
    if let Some(rects) = rects {
        for rect in rects {
            draw_editor_tooltip(font, *rect, key);
        }
    }
}

pub(super) fn draw_selection_mode_tooltips(font: &Font) {
    draw_editor_tooltip(font, editing_select_vertex_mode_rect(), "select.vertex");
    draw_editor_tooltip(font, editing_select_edge_mode_rect(), "select.edge");
    draw_editor_tooltip(font, editing_select_face_mode_rect(), "select.face");
    draw_editor_tooltip(font, editing_box_select_mode_rect(), "select.box_mode");
    draw_editor_tooltip(font, editing_box_select_minus_rect(), "select.box_distance");
    draw_editor_tooltip(font, editing_box_select_plus_rect(), "select.box_distance");
}

pub(super) fn draw_dff_editor_tooltips(font: &Font, layout: &DffPanelLayout) {
    macro_rules! tip {
        ($field:ident, $key:literal) => {
            draw_optional_editor_tooltip(font, layout.$field, $key)
        };
    }
    macro_rules! tips {
        ($field:ident, $key:literal) => {
            draw_editor_tooltips_for_rects(
                font,
                layout.$field.as_ref().map(|rects| rects.as_slice()),
                $key,
            )
        };
    }

    draw_selection_mode_tooltips(font);
    tip!(add_2dfx, "dff.add_2dfx");
    tip!(delete_2dfx, "dff.delete_2dfx");
    tip!(type_2dfx, "dff.2dfx_type");
    tip!(payload_2dfx, "dff.2dfx_payload");
    tip!(add_2dfx_corona_preset, "dff.corona_preset");
    tip!(regenerate_2dfx_coronas, "dff.regenerate_coronas");
    tip!(generate_fractures, "dff.generate_fractures");
    tip!(manual_fracture_zone, "dff.manual_fracture");
    tip!(fracture_origin, "dff.fracture_origin");
    tip!(clear_fractures, "dff.clear_fractures");
    tip!(simulate_fractures, "dff.simulate_fractures");
    tip!(view_texture, "dff.texture_preview");
    tip!(rename_texture, "dff.texture_rename");
    tip!(duplicate_texture, "dff.texture_duplicate");
    tip!(set_material_texture_from_txd, "dff.material_use_txd");
    tip!(set_material_texture_browse, "dff.material_import");
    tip!(select_material_faces, "dff.material_select_faces");
    tip!(new_material_for_faces, "dff.material_new_faces");
    tip!(assign_material_to_faces, "dff.material_assign_faces");
    tip!(delete_unused_material, "dff.material_remove_unused");
    tips!(material_color, "dff.material_color");
    tips!(material_color_presets, "dff.material_color_preset");
    tips!(material_alpha_presets, "dff.material_alpha_preset");
    tips!(material_surface, "dff.material_surface");
    tip!(collision_material, "dff.collision_material");
    tip!(shadow_casting_toggle, "dff.shadow_toggle");
    tip!(shadow_casting_scope, "dff.shadow_scope");
    tip!(emitter_toggle, "dff.emitter_toggle");
    tip!(emitter_source, "dff.emitter_source");
    tip!(emitter_scope, "dff.emitter_scope");
    tip!(emitter_cast_mode, "dff.emitter_cast_mode");
    tip!(emitter_casts_shadow, "dff.emitter_shadows");
    tip!(emitter_max_grouping_size, "dff.emitter_grouping");
    tip!(emitter_point_up_strength, "dff.emitter_direction");
    tip!(emitter_point_down_strength, "dff.emitter_direction");
    tip!(emitter_point_sides_strength, "dff.emitter_direction");
    tip!(emitter_day, "dff.emitter_day");
    tip!(emitter_night, "dff.emitter_night");
    tip!(emitter_inversed, "dff.emitter_inversed");
    tip!(emitter_strength, "dff.emitter_brightness");
    tip!(emitter_falloff, "dff.emitter_falloff");
    tip!(emitter_temperature, "dff.emitter_temperature");
    tips!(emitter_color, "dff.emitter_color");
    tip!(tex_from_txd, "dff.face_texture_txd");
    tip!(tex_browse, "dff.face_texture_import");
    tip!(anim_assign, "dff.anim_assign");
    tip!(anim_clear, "dff.anim_clear");
    tip!(anim_continuous, "dff.anim_continuous");
    tips!(anim_speed, "dff.anim_speed");
    tips!(anim_motion, "dff.anim_motion");
    tip!(uv_editor_open, "dff.uv_editor");
    tips!(uv_nudge, "dff.uv_nudge");
    tips!(uv_scale, "dff.uv_scale");
    tips!(uv_rotate, "dff.uv_rotate");
    tip!(uv_blend_neighbors, "dff.uv_blend_neighbors");
    tip!(uv_unwrap_face, "dff.uv_unwrap_face");
    tip!(uv_unwrap_material, "dff.uv_unwrap_material");
    tip!(uv_face_aligned_unwrap, "dff.uv_face_aligned");
    tip!(uv_box_unwrap_face, "dff.uv_box_face");
    tip!(uv_box_unwrap_material, "dff.uv_box_material");
    tip!(uv_cliff_unwrap_face, "dff.uv_cliff_face");
    tip!(uv_cliff_unwrap_material, "dff.uv_cliff_material");
    tip!(cutter_add, "dff.cutter_add");
    tip!(cutter_apply, "dff.cutter_apply");
    tip!(cutter_clear, "dff.cutter_clear");
    tips!(cutter_resize, "dff.cutter_resize");
    tip!(generate_lod, "dff.generate_lod");
    tip!(vehicle_convert, "dff.vehicle_convert");
    tip!(vehicle_validate, "dff.vehicle_validate");
    tip!(vehicle_add_dummy, "dff.vehicle_dummy");
    tip!(vehicle_parent_component, "dff.vehicle_dummy");
    tip!(vehicle_position_dummy, "dff.vehicle_dummy");
    tip!(vehicle_generate_collision, "dff.vehicle_collision");
    tip!(vehicle_generate_vlo, "dff.vehicle_vlo");
    tip!(vehicle_material_preset, "dff.vehicle_material");
    tip!(optimize_dff, "dff.optimize");
    tip!(pair_txd, "dff.pair_txd");
    draw_editor_tooltip(font, layout.generate_collision, "dff.generate_collision");
    draw_editor_tooltip(font, layout.flip_normals, "dff.flip_normals");
    draw_editor_tooltip(font, layout.stage, "dff.stage");
}

pub(super) fn draw_col_editor_tooltips(font: &Font, layout: &ColPanelLayout) {
    macro_rules! tip {
        ($field:ident, $key:literal) => {
            draw_optional_editor_tooltip(font, layout.$field, $key)
        };
    }
    macro_rules! tips {
        ($field:ident, $key:literal) => {
            draw_editor_tooltips_for_rects(
                font,
                layout.$field.as_ref().map(|rects| rects.as_slice()),
                $key,
            )
        };
    }

    draw_selection_mode_tooltips(font);
    draw_editor_tooltip(
        font,
        editing_col_overlay_toggle_rect(),
        "col.overlay_toggle",
    );
    draw_editor_tooltip(font, editing_col_overlay_pick_rect(), "col.overlay_pick");
    draw_editor_tooltip(
        font,
        editing_col_overlay_match_rect(),
        "col.overlay_regenerate",
    );
    draw_editor_tooltip(font, editing_col_overlay_clear_rect(), "col.overlay_clear");
    draw_editor_tooltip(font, editing_col_safe_rect(), "col.safe");
    draw_editor_tooltip(
        font,
        editing_col_generation_preset_rect(),
        "col.generation_mode",
    );
    draw_editor_tooltip(font, editing_col_shadow_layer_rect(), "col.layer");
    draw_editor_tooltip(
        font,
        editing_col_generate_shadow_rect(),
        "col.generate_shadow",
    );
    tip!(add_sphere, "col.add_sphere");
    tip!(add_box, "col.add_box");
    tip!(fit_box_to_object, "col.fit_box_to_object");
    tip!(add_capsule, "col.add_capsule");
    tip!(duplicate_primitive, "col.duplicate_primitive");
    tip!(box_pick_toggle, "col.box_pick");
    tip!(capsule_edges_toggle, "col.capsule_edges");
    tip!(material, "col.material");
    tip!(light, "col.light");
    tip!(select_same_material, "col.select_material");
    tips!(prim_size, "col.primitive_size");
    tips!(prim_rotation, "col.primitive_rotation");
    tips!(vertex, "col.vertex_position");
    tip!(delete_face, "col.delete");
    tip!(make_face, "col.make_face");
    tip!(flip_face, "col.flip_face");
    tip!(merge_distance, "col.merge_distance");
    tip!(optimize, "col.optimize");
    tip!(cleanup, "col.cleanup");
    tip!(validate, "col.validate");
    draw_editor_tooltip(font, layout.stage, "col.stage");
}

pub(super) fn draw_editing_select_mode_toggle(app: &AppState, mode: EditingSelectMode) {
    editing_action_button(
        &app.ui_font,
        editing_select_vertex_mode_rect(),
        &app.icons.vertex,
        "Vertex",
        mode == EditingSelectMode::Vertex,
        false,
    );
    editing_action_button(
        &app.ui_font,
        editing_select_edge_mode_rect(),
        &app.icons.edge,
        "Edge",
        mode == EditingSelectMode::Edge,
        false,
    );
    editing_action_button(
        &app.ui_font,
        editing_select_face_mode_rect(),
        &app.icons.face,
        "Face",
        mode == EditingSelectMode::Face,
        false,
    );
}

pub(super) fn draw_editing_box_select_controls(app: &AppState) {
    let mode = editing_box_select_mode_rect();
    let minus = editing_box_select_minus_rect();
    let plus = editing_box_select_plus_rect();
    let label_w = ui_text_width("Box", 14);
    ui_text(
        &app.ui_font,
        "Box",
        mode.x - label_w - 8.0,
        mode.y + 19.0,
        ui_dim(),
    );
    text_button(
        &app.ui_font,
        mode,
        app.box_select_mode.label(),
        app.box_select_mode != BoxSelectMode::Add,
    );
    text_button(&app.ui_font, minus, "-", false);
    text_button(&app.ui_font, plus, "+", false);
    ui_text(
        &app.ui_font,
        &format!("{:.0}", app.box_select_distance),
        plus.x + plus.w + 8.0,
        plus.y + 19.0,
        LIGHTGRAY,
    );
}

pub(crate) fn dff_section_header_button(
    font: &Font,
    rect: Rect,
    expanded: bool,
    title: &str,
    hint: &str,
) {
    let mouse: Vec2 = mouse_position().into();
    let hovered = !scrollbar_hover_suppressed() && rect.contains(mouse);
    // Headers deliberately use a cooler, lighter surface than the controls
    // inside them. This keeps grouped editor sections readable at a glance,
    // even when their child controls use the standard neutral surface.
    let section_surface = Color::new(0.125, 0.142, 0.170, 1.0);
    let section_hover = Color::new(0.165, 0.190, 0.230, 1.0);
    let bg = if hovered {
        section_hover
    } else {
        section_surface
    };
    let border = if hovered {
        Color::new(0.38, 0.48, 0.60, 1.0)
    } else {
        Color::new(0.255, 0.305, 0.375, 1.0)
    };
    draw_rrect_bordered(rect.x, rect.y, rect.w, rect.h, 8.0, 1.0, bg, border);
    ui_text_size(
        font,
        if expanded { "v" } else { ">" },
        rect.x + 10.0,
        rect.y + 21.0,
        14,
        ui_accent(),
    );
    ui_text_bold(
        title,
        rect.x + 26.0,
        rect.y + 22.0,
        16,
        if expanded { WHITE } else { LIGHTGRAY },
    );
    if !hint.is_empty() {
        let hint_w = ui_text_width(hint, 14);
        ui_text_size(
            font,
            hint,
            rect.x + rect.w - hint_w - 10.0,
            rect.y + 21.0,
            14,
            ui_dim(),
        );
    }
}

/// Draw a compact Blender-style icon tab. Rotated text is difficult to read
/// with the editor font, so category names are surfaced in a hover tooltip.
pub(super) fn dff_side_tab_button(
    rect: Rect,
    icon: &Texture2D,
    active: bool,
    available: bool,
) -> bool {
    let mouse: Vec2 = mouse_position().into();
    let hovered = !scrollbar_hover_suppressed() && rect.contains(mouse);
    let bg = if !available {
        Color::new(0.035, 0.040, 0.046, 0.96)
    } else if active {
        ui_surface_active()
    } else if hovered {
        ui_surface_hover()
    } else {
        ui_surface()
    };
    let border = if active && available {
        ui_accent()
    } else {
        ui_border()
    };
    draw_rrect_bordered(rect.x, rect.y, rect.w, rect.h, 6.0, 1.0, bg, border);
    draw_texture_ex(
        icon,
        rect.x + (rect.w - 18.0) * 0.5,
        rect.y + (rect.h - 18.0) * 0.5,
        if active && available {
            WHITE
        } else if available {
            ui_dim()
        } else {
            Color::new(0.25, 0.28, 0.31, 1.0)
        },
        DrawTextureParams {
            dest_size: Some(vec2(18.0, 18.0)),
            ..Default::default()
        },
    );
    hovered
}

pub(super) fn draw_dff_asset(app: &AppState, right: Rect, dff: &EditingDffState) {
    draw_editing_select_mode_toggle(app, dff.select_mode);
    let mouse: Vec2 = mouse_position().into();
    let emitter = selected_material_emitter(app);
    let layout = dff_panel_layout(dff, emitter, dff_face_emitter_entries(app, &dff.name).len());
    let active_breakable = fracture_component_for_dff(dff)
        .ok()
        .and_then(|index| dff.raw.components.get(index))
        .and_then(|component| component.breakable.as_ref());
    let header_x = right.x + 16.0;
    let header_w = right.w - 32.0;

    // Fixed header.
    ui_text_bold(
        &dff.name,
        header_x,
        right.y + 30.0,
        18,
        if dff.dirty { YELLOW } else { WHITE },
    );
    if dff.read_only {
        ui_text_size(
            &app.ui_font,
            "READ-ONLY GTA:SA PREVIEW",
            header_x,
            right.y + 49.0,
            12,
            ORANGE,
        );
    }
    let animated_materials = dff
        .raw
        .material_animations
        .iter()
        .filter(|animation| animation.names.iter().any(|name| !name.trim().is_empty()))
        .count();
    let asset_counts = if animated_materials > 0 || !dff.raw.uv_anim_dictionaries.is_empty() {
        format!(
            "Vertices {}   Faces {}   Materials {}   Animated {}   Dictionaries {}",
            dff.raw.vertices.len(),
            dff.raw.triangles.len(),
            dff.raw.material_textures.len(),
            animated_materials,
            dff.raw.uv_anim_dictionaries.len()
        )
    } else {
        format!(
            "Vertices {}   Faces {}   Materials {}",
            dff.raw.vertices.len(),
            dff.raw.triangles.len(),
            dff.raw.material_textures.len()
        )
    };
    ui_text_size(
        &app.ui_font,
        &ellipsize_width(&asset_counts, 15, header_w),
        header_x,
        right.y + 56.0,
        15,
        ui_dim(),
    );
    ui_text(
        &app.ui_font,
        &ellipsize_width(&dff.txd_source_label, 16, header_w),
        header_x,
        right.y + 78.0,
        if dff.txd_context.is_some() {
            ui_accent()
        } else {
            YELLOW
        },
    );
    let selected_label = if let Some(idx) = dff.selected_2dfx {
        if dff.raw.effects_2dfx.get(idx).is_some() {
            format!(
                "Selected 2DFX {} ({})",
                idx + 1,
                dff_2dfx_effect_display_name(&dff.raw.effects_2dfx, idx)
            )
        } else {
            "No face selected".to_string()
        }
    } else {
        match (dff.selected_face, dff_selected_vertex_index(dff)) {
            (Some(face), Some(vertex)) => format!(
                "Selected face {face}, vertex {vertex}   {} selected",
                dff_selected_vertex_set(dff).len()
            ),
            (Some(face), None) => format!("Selected face {face}"),
            _ => "No face selected".to_string(),
        }
    };
    ui_text(
        &app.ui_font,
        &ellipsize_width(&selected_label, 16, header_w),
        header_x,
        right.y + 100.0,
        LIGHTGRAY,
    );
    let mut hover_line = String::new();
    if let Some(vertex) = dff.hovered_vertex.and_then(|idx| dff.raw.vertices.get(idx)) {
        hover_line = format!(
            "Hover vertex {}   {:.3}, {:.3}, {:.3}",
            dff.hovered_vertex.unwrap_or(0),
            vertex.x,
            vertex.y,
            vertex.z
        );
    }
    if let Some(cutter) = dff.boolean_box {
        if !hover_line.is_empty() {
            hover_line.push_str("   ");
        }
        hover_line.push_str(&format!(
            "Cutter {:.1} x {:.1} x {:.1}",
            cutter.half_extents.x * 2.0,
            cutter.half_extents.y * 2.0,
            cutter.half_extents.z * 2.0
        ));
    }
    if !hover_line.is_empty() && !dff.normalized_warning {
        ui_text_size(
            &app.ui_font,
            &ellipsize_width(&hover_line, 14, header_w),
            header_x,
            right.y + 122.0,
            14,
            ui_accent(),
        );
    }
    if dff.normalized_warning {
        let warning = Rect::new(header_x, right.y + 116.0, header_w, 56.0);
        draw_ui_warning_alert(
            &app.ui_font,
            warning,
            "Rewrite confirmation required",
            "Staging may discard unsupported RenderWare extensions.",
        );
        ui_text_size(
            &app.ui_font,
            "Use Confirm & Stage below to continue.",
            warning.x + 32.0,
            warning.y + 51.0,
            13,
            ui_dim(),
        );
    }

    // Blender-style category rail. Tabs describe what is selected; action
    // availability never uses this selected styling.
    let rail = dff_tab_rail_rect(right);
    draw_rrect_bordered(
        rail.x,
        rail.y,
        rail.w,
        rail.h,
        9.0,
        1.0,
        Color::new(0.035, 0.043, 0.054, 0.98),
        ui_border(),
    );
    let mut hovered_tab = None;
    for (index, rect) in layout.tabs.iter().enumerate() {
        let icon = match index {
            0 => &app.icons.cube,
            1 => &app.icons.texture,
            2 => &app.icons.vertex,
            3 => &app.icons.face,
            5 => &app.icons.cube,
            _ => &app.icons.tool,
        };
        let available = index != 5 || dff_looks_like_vehicle(&dff.raw);
        if dff_side_tab_button(
            *rect,
            icon,
            dff.panel_tab.min(DFF_TAB_COUNT - 1) == index,
            available,
        ) {
            hovered_tab = Some((
                *rect,
                if index == 5 && !available {
                    "Vehicle · Click to convert this DFF"
                } else {
                    DFF_TAB_TITLES[index]
                },
            ));
        }
    }

    // Scrollable section stack for the active category.
    begin_ui_clip(layout.content);
    for section in DFF_SECTIONS {
        let idx = section as usize;
        if section.tab() != dff.panel_tab.min(DFF_TAB_COUNT - 1) {
            continue;
        }
        let hint = match section {
            DffSection::Effects => format!("{}", dff.raw.effects_2dfx.len()),
            DffSection::Lighting => format!("{}", layout.lighting_rows.len()),
            DffSection::Fractures => active_breakable
                .map(|breakable| {
                    if breakable.stale {
                        format!("{} · STALE", breakable.groups.len())
                    } else {
                        format!("{}", breakable.groups.len())
                    }
                })
                .unwrap_or_default(),
            DffSection::Materials => format!("{}", dff.raw.material_textures.len()),
            DffSection::MaterialAnim => {
                if animated_materials > 0 {
                    format!("{animated_materials} animated")
                } else {
                    String::new()
                }
            }
            DffSection::Cutter => {
                if dff.boolean_box.is_some() {
                    "active".to_string()
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };
        dff_section_header_button(
            &app.ui_font,
            layout.headers[idx],
            !dff.panel_collapsed[idx],
            section.title(),
            &hint,
        );
    }

    // 2DFX rows.
    for (idx, rect) in layout.rows_2dfx.iter().enumerate() {
        let Some(effect) = dff.raw.effects_2dfx.get(idx) else {
            break;
        };
        let selected = Some(idx) == dff.selected_2dfx;
        if selected || rect.contains(mouse) {
            draw_rrect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                if selected {
                    Color::new(0.22, 0.18, 0.10, 1.0)
                } else {
                    Color::new(0.10, 0.13, 0.16, 1.0)
                },
            );
        }
        ui_text(
            &app.ui_font,
            &ellipsize_width(
                &format!(
                    "#{:02} {}",
                    idx + 1,
                    dff_2dfx_effect_display_name(&dff.raw.effects_2dfx, idx)
                ),
                16,
                rect.w - 168.0,
            ),
            rect.x + 8.0,
            rect.y + 18.0,
            if selected { YELLOW } else { WHITE },
        );
        let coords = format!(
            "{:.1}, {:.1}, {:.1}",
            effect.position.x, effect.position.y, effect.position.z
        );
        let coords_w = ui_text_width(&coords, 14);
        ui_text_size(
            &app.ui_font,
            &coords,
            rect.x + rect.w - coords_w - 8.0,
            rect.y + 18.0,
            14,
            ui_muted(),
        );
    }
    if let Some(rect) = layout.add_2dfx {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Add 2DFX",
            false,
            false,
        );
    }
    if let Some(rect) = layout.delete_2dfx {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Delete 2DFX",
            false,
            true,
        );
    }
    if let Some(rect) = layout.type_2dfx {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "2DFX Type",
            dff.dff_2dfx_type_picker_open,
            false,
        );
    }
    if let Some(rect) = layout.payload_2dfx {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Payload Hex",
            dff.dff_2dfx_payload_editor_open,
            false,
        );
    }
    if let Some(rect) = layout.add_2dfx_corona_preset {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Add Corona Preset  v",
            dff.dff_2dfx_corona_preset_picker_open,
            false,
        );
    }
    if let Some(rect) = layout.regenerate_2dfx_coronas {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Regenerate 2DFX Coronas",
            false,
            false,
        );
    }
    if let Some(rect) = layout.generate_lod {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            if app.lod_generation_job.is_some() {
                "Generating LOD..."
            } else {
                "Generate LOD"
            },
            false,
            false,
        );
    }
    if let Some(rect) = layout.optimize_dff {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            "Optimize / Repair DFF...",
            app.dff_optimize_dialog.is_some(),
            false,
        );
    }
    if let Some(rect) = layout.pair_txd {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            &match dff.txd_context.as_deref() {
                Some(txd) => format!("Paired TXD: {} (change...)", ellipsize(txd, 24)),
                None => "Pair External TXD...".to_string(),
            },
            false,
            false,
        );
    }

    // Breakable PLG fracture zones. Selecting a row maps the native debris
    // group back onto intact faces, giving an immediate colored/highlighted
    // manual editing workflow without pretending the debris is render mesh.
    if let Some(breakable) = active_breakable {
        for (idx, rect) in layout.fracture_rows.iter().enumerate() {
            let Some(group) = breakable.groups.get(idx) else {
                break;
            };
            let selected = idx == dff.selected_breakable_group;
            if selected || rect.contains(mouse) {
                draw_rrect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    5.0,
                    if selected {
                        Color::new(0.23, 0.15, 0.32, 1.0)
                    } else {
                        Color::new(0.10, 0.13, 0.16, 1.0)
                    },
                );
            }
            let color = Color::new(
                0.35 + ((idx * 47 % 100) as f32 / 250.0),
                0.28 + ((idx * 71 % 100) as f32 / 300.0),
                0.45 + ((idx * 29 % 100) as f32 / 250.0),
                1.0,
            );
            draw_rrect(rect.x + 7.0, rect.y + 6.0, 14.0, 14.0, 3.0, color);
            let face_count = breakable
                .triangles
                .iter()
                .filter(|triangle| triangle.group as usize == idx)
                .count();
            ui_text(
                &app.ui_font,
                &ellipsize_width(
                    &format!(
                        "Zone {} · {} face(s) · {}",
                        idx + 1,
                        face_count,
                        group.texture
                    ),
                    15,
                    rect.w - 38.0,
                ),
                rect.x + 29.0,
                rect.y + 20.0,
                if selected {
                    Color::new(0.90, 0.72, 1.0, 1.0)
                } else {
                    WHITE
                },
            );
        }
    } else if let Some(header) = layout.headers.get(DffSection::Fractures as usize)
        && !dff.panel_collapsed[DffSection::Fractures as usize]
    {
        ui_text_size(
            &app.ui_font,
            "No fragment mesh. Generate zones or select faces for a manual zone.",
            header.x + 10.0,
            header.y + DFF_SEC_HEADER_H + 20.0,
            14,
            ui_muted(),
        );
    }
    if let Some(rect) = layout.generate_fractures {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            if app.fracture_generation_job.is_some() {
                "Generating..."
            } else {
                "Auto Generate"
            },
            false,
            false,
        );
    }
    if let Some(rect) = layout.manual_fracture_zone {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Zone from Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.fracture_origin {
        let origin = active_breakable
            .map(|breakable| match breakable.origin {
                BreakableOrigin::Object => "Origin: Object",
                BreakableOrigin::Collision => "Origin: Collision",
            })
            .unwrap_or("Origin: Collision");
        editing_action_button(&app.ui_font, rect, &app.icons.select, origin, false, false);
    }
    if let Some(rect) = layout.clear_fractures {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Clear Zones",
            false,
            true,
        );
    }
    if let Some(rect) = layout.simulate_fractures {
        let preview_label = match dff.fracture_preview_started_at {
            Some(started_at) if get_time() - started_at >= FRACTURE_PREVIEW_DURATION_SECONDS => {
                "Replay Break"
            }
            Some(_) => "Reset Preview",
            None => "Simulate Break",
        };
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            preview_label,
            dff.fracture_preview_started_at.is_some(),
            false,
        );
    }

    // Linked face-lighting entries. Clicking one selects every face in it.
    let lighting_entries = dff_face_emitter_entries(app, &dff.name);
    let selected_faces = dff_selected_face_set(dff);
    for (idx, rect) in layout.lighting_rows.iter().enumerate() {
        let Some((_, faces, entry)) = lighting_entries.get(idx) else {
            break;
        };
        let selected = selected_faces.len() == faces.len()
            && faces.iter().all(|face| selected_faces.contains(face));
        if selected || rect.contains(mouse) {
            draw_rrect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        let label = if faces.len() == 1 {
            format!("Face {}", faces[0])
        } else {
            format!("Group {}  ·  {} faces", idx + 1, faces.len())
        };
        ui_text(
            &app.ui_font,
            &ellipsize_width(&label, 16, rect.w - 100.0),
            rect.x + 9.0,
            rect.y + 20.0,
            if selected { ui_accent() } else { WHITE },
        );
        let status = if entry.enabled { "Enabled" } else { "Disabled" };
        let status_w = ui_text_width(status, 14);
        ui_text_size(
            &app.ui_font,
            status,
            rect.x + rect.w - status_w - 9.0,
            rect.y + 20.0,
            14,
            if entry.enabled { GREEN } else { ui_muted() },
        );
    }
    if layout.lighting_rows.is_empty()
        && let Some(header) = layout.headers.get(DffSection::Lighting as usize)
        && !dff.panel_collapsed[DffSection::Lighting as usize]
    {
        ui_text_size(
            &app.ui_font,
            "No face lighting assigned",
            header.x + 10.0,
            header.y + DFF_SEC_HEADER_H + 20.0,
            14,
            ui_muted(),
        );
    }

    if let Some(rect) = layout.vehicle_convert {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Convert This DFF to a Vehicle",
            false,
            false,
        );
    }
    if let Some(rect) = layout.vehicle_validate {
        let issues = vehicle_validation_issues(&dff.raw);
        let errors = issues
            .iter()
            .filter(|issue| issue.severity == VehicleValidationSeverity::Error)
            .count();
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            if issues.is_empty() {
                "Validate Vehicle · Passed"
            } else if errors > 0 {
                "Validate Vehicle · Errors"
            } else {
                "Validate Vehicle · Warnings"
            },
            issues.is_empty(),
            false,
        );
        for (issue, row) in issues.iter().zip(&layout.vehicle_validation_rows) {
            let color = match issue.severity {
                VehicleValidationSeverity::Error => RED,
                VehicleValidationSeverity::Warning => ORANGE,
            };
            draw_rrect(row.x, row.y, row.w, row.h - 3.0, 5.0, ui_surface());
            ui_text_size(
                &app.ui_font,
                match issue.severity {
                    VehicleValidationSeverity::Error => "ERROR",
                    VehicleValidationSeverity::Warning => "WARN",
                },
                row.x + 8.0,
                row.y + 20.0,
                12,
                color,
            );
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(&issue.message, 14, row.w - 64.0),
                row.x + 58.0,
                row.y + 20.0,
                14,
                WHITE,
            );
        }
    }

    if let Some(list) = layout.vehicle_frame_list {
        let visible = layout.vehicle_frame_visible.max(1);
        let max_start = dff.raw.frames.len().saturating_sub(visible);
        let start = (dff.vehicle_frame_scroll.floor().max(0.0) as usize).min(max_start);
        if dff.raw.frames.is_empty() {
            ui_text_size(
                &app.ui_font,
                "No frames yet — add a preset dummy to create the hierarchy.",
                list.x + 8.0,
                list.y + 21.0,
                14,
                ui_muted(),
            );
        }
        for row in 0..visible.min(dff.raw.frames.len()) {
            let index = start + row;
            let Some(frame) = dff.raw.frames.get(index) else {
                break;
            };
            let rect = Rect::new(
                list.x,
                list.y + row as f32 * DFF_LIGHT_ROW_H,
                list.w,
                DFF_LIGHT_ROW_H - 3.0,
            );
            let selected = index == dff.selected_vehicle_frame;
            if selected || rect.contains(mouse) {
                draw_rrect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    5.0,
                    if selected {
                        ui_surface_active()
                    } else {
                        ui_surface_hover()
                    },
                );
            }
            let parent = (frame.parent >= 0)
                .then(|| dff.raw.frames.get(frame.parent as usize))
                .flatten()
                .map(|parent| parent.name.as_str())
                .unwrap_or("root");
            ui_text(
                &app.ui_font,
                &ellipsize_width(&frame.name, 15, rect.w - 170.0),
                rect.x + 8.0,
                rect.y + 20.0,
                if selected { ui_accent() } else { WHITE },
            );
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(&format!("parent: {parent}"), 13, 150.0),
                rect.x + rect.w - 156.0,
                rect.y + 20.0,
                13,
                ui_muted(),
            );
        }
    }
    if let Some(rect) = layout.vehicle_add_dummy {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Add Preset Dummy...",
            dff.vehicle_dummy_preset_picker_open,
            false,
        );
    }
    if let Some(rect) = layout.vehicle_parent_component {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Parent Component",
            false,
            false,
        );
    }
    if let Some(rect) = layout.vehicle_position_dummy {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.move_tool,
            "Move Selected Dummy to Geometry Selection",
            false,
            false,
        );
    }
    if let Some(rect) = layout.vehicle_generate_collision {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            if dff.vehicle_collision_override.is_some() {
                "Regenerate Stock-Style Vehicle Collision"
            } else {
                "Generate Stock-Style Vehicle Collision"
            },
            dff.vehicle_collision_override.is_some(),
            false,
        );
    }
    if let Some(rect) = layout.vehicle_generate_vlo {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            if dff
                .raw
                .components
                .iter()
                .any(|component| lower(&component.name).contains("_vlo"))
            {
                "Regenerate chassis_vlo Vehicle LOD"
            } else {
                "Generate chassis_vlo Vehicle LOD"
            },
            false,
            false,
        );
    }

    // Vehicle paint is a preview override: keep the GTA marker materials in
    // the DFF while showing the colors players will actually see in game.
    if let Some(colors) = layout.vehicle_preview_colors {
        for (slot, bars) in colors.iter().enumerate() {
            let color = if slot == 0 {
                dff.vehicle_preview.body_a
            } else {
                dff.vehicle_preview.body_b
            };
            ui_text_size(
                &app.ui_font,
                if slot == 0 {
                    "Vehicle Body A"
                } else {
                    "Vehicle Body B"
                },
                bars[0].x,
                bars[0].y - 8.0,
                14,
                ui_dim(),
            );
            for (channel, (label, tint, value)) in [
                ("R", RED, color.x),
                ("G", GREEN, color.y),
                ("B", BLUE, color.z),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = bars[channel];
                ui_text(
                    &app.ui_font,
                    label,
                    rect.x + 5.0,
                    rect.y + rect.h - 6.0,
                    WHITE,
                );
                let slider = Rect::new(rect.x + 22.0, rect.y, rect.w - 66.0, rect.h);
                draw_color_channel_slider(slider, tint, value.clamp(0.0, 1.0), 1.0);
                ui_text_size(
                    &app.ui_font,
                    &format!("{:.0}", value.clamp(0.0, 1.0) * 255.0),
                    rect.x + rect.w - 36.0,
                    rect.y + rect.h - 6.0,
                    14,
                    ui_muted(),
                );
            }
        }
    }
    if let Some(rect) = layout.vehicle_preview_lights {
        text_button(
            &app.ui_font,
            rect,
            if dff.vehicle_preview.lights_on {
                "Vehicle Lights: On"
            } else {
                "Vehicle Lights: Off"
            },
            dff.vehicle_preview.lights_on,
        );
    }
    if let Some(rect) = layout.vehicle_material_preset {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.texture,
            "Set Vehicle / Light Material Preset...",
            dff.vehicle_material_preset_picker_open,
            false,
        );
    }

    // Material rows.
    if let Some(list) = layout.material_list {
        let total = dff_material_slot_count(&dff.raw);
        let visible = layout.material_visible.max(1);
        let max_start = total.saturating_sub(visible);
        let start = (dff.material_scroll.floor().max(0.0) as usize).min(max_start);
        for row in 0..visible.min(total) {
            let material = start + row;
            if material >= total {
                break;
            }
            let rect = Rect::new(
                list.x,
                list.y + row as f32 * DFF_MAT_ROW_H,
                list.w,
                DFF_MAT_ROW_H - 4.0,
            );
            let selected = material == dff.selected_material;
            let face_count = material_face_count(&dff.raw, material);
            let texture = dff
                .raw
                .material_textures
                .get(material)
                .map(String::as_str)
                .unwrap_or("");
            let anim_label = dff
                .raw
                .material_animations
                .get(material)
                .and_then(|animation| {
                    let names = animation
                        .names
                        .iter()
                        .filter(|name| !name.trim().is_empty())
                        .map(|name| name.trim())
                        .collect::<Vec<_>>();
                    (!names.is_empty()).then(|| format!("Anim {}", names.join(", ")))
                });
            let category = dff
                .txd_context
                .as_deref()
                .and_then(|txd_name| app.material_classes.texture_category(txd_name, texture));
            let secondary_label = match (anim_label.as_deref(), category) {
                (Some(animation), Some(category)) => {
                    Some(format!("{animation}  ·  Category: {category}"))
                }
                (Some(animation), None) => Some(animation.to_string()),
                (None, Some(category)) => Some(format!("Category: {category}")),
                (None, None) => None,
            };
            let thumbnail = dff
                .material_thumbnails
                .get(material)
                .and_then(Option::as_ref);
            if selected || rect.contains(mouse) {
                draw_rrect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    5.0,
                    if selected {
                        ui_surface_active()
                    } else {
                        ui_surface_hover()
                    },
                );
            }
            let thumb_rect = Rect::new(rect.x + 4.0, rect.y + 2.0, 32.0, 32.0);
            draw_rrect_bordered(
                thumb_rect.x,
                thumb_rect.y,
                thumb_rect.w,
                thumb_rect.h,
                4.0,
                1.0,
                Color::new(0.035, 0.040, 0.050, 1.0),
                if thumbnail.is_some() {
                    ui_border()
                } else {
                    Color::new(0.48, 0.16, 0.16, 1.0)
                },
            );
            if let Some(thumbnail) = thumbnail {
                draw_texture_ex(
                    thumbnail,
                    thumb_rect.x + 2.0,
                    thumb_rect.y + 2.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(thumb_rect.w - 4.0, thumb_rect.h - 4.0)),
                        ..Default::default()
                    },
                );
            }
            ui_text(
                &app.ui_font,
                &format!("#{material:02}"),
                rect.x + 44.0,
                rect.y + 23.0,
                if selected { ui_accent() } else { ui_dim() },
            );
            let fingerprint =
                editing_dff_material_texture_fingerprint(&app.txd_textures, dff, material);
            let collision_material = app.material_classes.resolve_with_content(
                dff.txd_context.as_deref(),
                texture,
                fingerprint,
                app.collision_generation_fallback_material,
            );
            let emitter_enabled = dff_material_emitter(app, &dff.name, material).enabled;
            let mut face_label = if collision_material.no_collision {
                format!("{face_count} face(s) · NO COL")
            } else {
                format!("{face_count} face(s) · COL {}", collision_material.material)
            };
            if emitter_enabled {
                face_label.push_str(" · LIGHT");
            }
            let face_w = ui_text_width(&face_label, 14);
            ui_text(
                &app.ui_font,
                &ellipsize_width(
                    if texture.is_empty() {
                        "<empty material>"
                    } else {
                        texture
                    },
                    16,
                    rect.w - 190.0,
                ),
                rect.x + 84.0,
                if secondary_label.is_some() {
                    rect.y + 17.0
                } else {
                    rect.y + 23.0
                },
                if texture.is_empty() || face_count == 0 || thumbnail.is_none() {
                    RED
                } else {
                    WHITE
                },
            );
            if let Some(secondary_label) = secondary_label {
                ui_text_size(
                    &app.ui_font,
                    &ellipsize_width(&secondary_label, 13, rect.w - 190.0),
                    rect.x + 84.0,
                    rect.y + 31.0,
                    13,
                    if category.is_some() {
                        ui_accent()
                    } else {
                        GREEN
                    },
                );
            }
            ui_text_size(
                &app.ui_font,
                &face_label,
                rect.x + rect.w - face_w - 14.0,
                rect.y + 23.0,
                14,
                ui_muted(),
            );
        }
        if total > visible {
            let track_x = list.x + list.w - 4.0;
            let track_h = list.h - 6.0;
            let track = Rect::new(track_x, list.y + 2.0, 3.0, track_h);
            if let Some(metrics) = scrollbar_metrics(
                track,
                visible as f32,
                total as f32,
                16.0,
                dff.material_scroll,
            ) {
                let state =
                    if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::DffMaterials) {
                        ScrollbarVisualState::Dragging
                    } else if scrollbar_hit_area(track).contains(mouse) {
                        ScrollbarVisualState::Hovered
                    } else {
                        ScrollbarVisualState::Idle
                    };
                draw_scrollbar(metrics, state);
            }
        }
    }

    if let Some(rect) = layout.view_texture {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Preview",
            false,
            false,
        );
    }
    if let Some(rect) = layout.select_material_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Select All Material Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.rename_texture {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Rename",
            false,
            false,
        );
    }
    if let Some(rect) = layout.duplicate_texture {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Duplicate",
            false,
            false,
        );
    }
    if let Some(rect) = layout.set_material_texture_from_txd {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Use TXD",
            dff.texture_picker_open && dff.texture_picker_edits_material,
            false,
        );
    }
    if let Some(rect) = layout.set_material_texture_browse {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Import + Set",
            false,
            false,
        );
    }
    if let Some(rect) = layout.new_material_for_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "New from Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.assign_material_to_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Assign Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.delete_unused_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Remove Unused",
            false,
            true,
        );
    }
    let material_properties = dff
        .raw
        .materials
        .get(dff.selected_material)
        .copied()
        .unwrap_or_else(default_dff_material);
    if let Some(bars) = layout.material_color {
        // Same drag-bar treatment as the vertex lighting editor's RGB picker so
        // the two colour controls behave identically.
        ui_text_size(
            &app.ui_font,
            "Color · drag to adjust",
            bars[0].x - DFF_COLOR_LABEL_W,
            bars[0].y - 10.0,
            14,
            ui_dim(),
        );
        let channels = [
            ("R", RED, material_properties.color.x),
            ("G", GREEN, material_properties.color.y),
            ("B", BLUE, material_properties.color.z),
            ("A", LIGHTGRAY, material_properties.alpha),
        ];
        for (idx, (label, color, value)) in channels.into_iter().enumerate() {
            let rect = bars[idx];
            let value = value.clamp(0.0, 1.0);
            ui_text(
                &app.ui_font,
                label,
                rect.x - DFF_COLOR_LABEL_W + 4.0,
                rect.y + rect.h - 7.0,
                LIGHTGRAY,
            );
            draw_color_channel_slider(rect, color, value, 1.0);
            ui_text_size(
                &app.ui_font,
                &format!("{:.0}", (value * 255.0).round()),
                rect.x + rect.w + 8.0,
                rect.y + rect.h - 7.0,
                14,
                ui_muted(),
            );
        }
    }
    if let Some(swatch) = layout.material_color_swatch {
        let cell = swatch.w / 4.0;
        for y in 0..6 {
            for x in 0..4 {
                let shade = if (x + y) % 2 == 0 { 0.72 } else { 0.38 };
                draw_rectangle(
                    swatch.x + x as f32 * cell,
                    swatch.y + y as f32 * (swatch.h / 6.0),
                    cell,
                    swatch.h / 6.0,
                    Color::new(shade, shade, shade, 1.0),
                );
            }
        }
        draw_rrect_bordered(
            swatch.x,
            swatch.y,
            swatch.w,
            swatch.h,
            5.0,
            1.0,
            Color::new(
                material_properties.color.x,
                material_properties.color.y,
                material_properties.color.z,
                material_properties.alpha,
            ),
            ui_border(),
        );
    }
    if let Some(presets) = layout.material_color_presets {
        for (rect, color) in presets.into_iter().zip(DFF_MATERIAL_COLOR_PRESETS) {
            draw_rrect_bordered(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                4.0,
                1.0,
                Color::new(color.x, color.y, color.z, 1.0),
                ui_border(),
            );
        }
    }
    if let Some(presets) = layout.material_alpha_presets {
        for (idx, rect) in presets.into_iter().enumerate() {
            let alpha = DFF_MATERIAL_ALPHA_PRESETS[idx];
            text_button(
                &app.ui_font,
                rect,
                &format!("{:.0}%", alpha * 100.0),
                (material_properties.alpha - alpha).abs() < 0.01,
            );
        }
    }
    if layout.material_surface.is_some() {
        draw_input_box(app, InspectorField::DffMaterialAmbient, "Ambient");
        draw_input_box(app, InspectorField::DffMaterialDiffuse, "Diffuse");
        draw_input_box(app, InspectorField::DffMaterialSpecular, "Specular");
    }
    if let Some(rect) = layout.collision_material {
        let texture = dff
            .raw
            .material_textures
            .get(dff.selected_material)
            .map(String::as_str)
            .unwrap_or("");
        let fingerprint = editing_dff_texture_fingerprint(&app.txd_textures, dff);
        let resolved = app.material_classes.resolve_with_content(
            dff.txd_context.as_deref(),
            texture,
            fingerprint,
            app.collision_generation_fallback_material,
        );
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            &if resolved.no_collision {
                "Collision Material: No Collision".to_string()
            } else if resolved.source == MaterialClassSource::Fallback {
                format!(
                    "Collision Material: Fallback ({})",
                    col_material_label(resolved.material)
                )
            } else {
                format!(
                    "Collision Material: {}",
                    col_material_label(resolved.material)
                )
            },
            dff.collision_material_picker_open,
            false,
        );
    }

    let casts_shadow = selected_shadow_casting(app);
    let shadow_scope_global = selected_shadow_casting_is_global(app);
    let face_shadow_target = dff_has_selected_faces(dff);
    let shadow_face_count = if face_shadow_target {
        dff_selected_face_set(dff).len()
    } else {
        0
    };
    let shadow_faces_mixed = if face_shadow_target {
        let states: Vec<_> = dff_selected_face_set(dff)
            .into_iter()
            .map(|face| editing_dff_face_casts_shadow(app, dff, face))
            .collect();
        states.iter().any(|state| *state) && states.iter().any(|state| !*state)
    } else {
        false
    };
    if let Some(rect) = layout.shadow_casting_toggle {
        text_button(
            &app.ui_font,
            rect,
            if shadow_faces_mixed {
                "Collision Shadow: Mixed Face Inclusion"
            } else if face_shadow_target && shadow_face_count > 1 {
                if casts_shadow {
                    "Collision Shadow: Include Selected Faces"
                } else {
                    "Collision Shadow: Exclude Selected Faces"
                }
            } else if face_shadow_target {
                if casts_shadow {
                    "Collision Shadow: Include Selected Face"
                } else {
                    "Collision Shadow: Exclude Selected Face"
                }
            } else if casts_shadow {
                "Shadow Casting: Enabled"
            } else {
                "Shadow Casting: Disabled"
            },
            !casts_shadow,
        );
    }
    if let Some(rect) = layout.shadow_casting_scope {
        text_button(
            &app.ui_font,
            rect,
            if shadow_scope_global {
                "Shadow Scope: Global Texture"
            } else {
                "Shadow Scope: This DFF Material"
            },
            shadow_scope_global,
        );
    }

    let emitter = selected_material_emitter(app);
    let emitter_is_global = selected_material_emitter_is_global(app);
    let face_emitter = selected_dff_faces_are_emitter_target(dff);
    let face_count = if face_emitter {
        dff_selected_face_set(dff).len()
    } else {
        0
    };
    if let Some(rect) = layout.emitter_target {
        text_button(
            &app.ui_font,
            rect,
            if face_emitter {
                "Emitter Target: Selected Faces"
            } else {
                "Emitter Target: Material / Texture"
            },
            face_emitter,
        );
    }
    if let Some(rect) = layout.emitter_toggle {
        text_button(
            &app.ui_font,
            rect,
            if emitter.enabled && face_emitter {
                "Selected Face Emitter: Enabled"
            } else if emitter.enabled {
                "Light Emitter: Enabled"
            } else if face_emitter && face_count > 1 {
                "Mark Selected Faces as Light Emitters"
            } else if face_emitter {
                "Mark Selected Face as Light Emitter"
            } else {
                "Mark as Light Emitter"
            },
            emitter.enabled,
        );
    }
    if let Some(rect) = layout.emitter_source {
        text_button(
            &app.ui_font,
            rect,
            if emitter.use_temperature {
                "Color Source: Temperature"
            } else if emitter.use_material_color {
                "Color Source: Base Material"
            } else {
                "Color Source: Custom"
            },
            !emitter.use_material_color || emitter.use_temperature,
        );
        let swatch = Rect::new(rect.x + rect.w - 38.0, rect.y + 6.0, 28.0, rect.h - 12.0);
        let resolved_material = if face_emitter {
            dff.selected_face
                .and_then(|face| dff.raw.triangles.get(face))
                .map(|triangle| triangle.material as usize)
                .unwrap_or(dff.selected_material)
        } else {
            dff.selected_material
        };
        let resolved = if emitter.use_temperature {
            color_from_temperature(emitter.temperature)
        } else if emitter.use_material_color {
            dff.raw
                .materials
                .get(resolved_material)
                .map(|material| material.color)
                .unwrap_or_else(neutral_vertex_color)
        } else {
            emitter.color
        };
        draw_rrect_bordered(
            swatch.x,
            swatch.y,
            swatch.w,
            swatch.h,
            5.0,
            1.0,
            Color::new(resolved.x, resolved.y, resolved.z, 1.0),
            WHITE,
        );
    }
    if let Some(rect) = layout.emitter_scope {
        text_button(
            &app.ui_font,
            rect,
            if emitter_is_global {
                "Scope: Global Texture"
            } else {
                "Scope: This DFF Material"
            },
            emitter_is_global,
        );
    }
    if let Some(rect) = layout.emitter_cast_mode {
        text_button(
            &app.ui_font,
            rect,
            match emitter.cast_mode {
                MaterialEmitterCastMode::Face => "Casting Mode: Face",
                MaterialEmitterCastMode::Point => "Casting Mode: Point",
            },
            emitter.cast_mode == MaterialEmitterCastMode::Point,
        );
    }
    if let Some(rect) = layout.emitter_casts_shadow {
        text_button(
            &app.ui_font,
            rect,
            if emitter.casts_shadow {
                "Area Shadows: On"
            } else {
                "Area Shadows: Off"
            },
            emitter.casts_shadow,
        );
    }
    if layout.emitter_max_grouping_size.is_some() {
        draw_input_box(
            app,
            InspectorField::DffEmitterMaxGroupingSize,
            "Maximum Grouping Size",
        );
    }
    if layout.emitter_point_up_strength.is_some() {
        draw_input_box(
            app,
            InspectorField::DffEmitterPointUpStrength,
            "Up Strength",
        );
    }
    if layout.emitter_point_down_strength.is_some() {
        draw_input_box(
            app,
            InspectorField::DffEmitterPointDownStrength,
            "Down Strength",
        );
    }
    if layout.emitter_point_sides_strength.is_some() {
        draw_input_box(
            app,
            InspectorField::DffEmitterPointSidesStrength,
            "Sides Strength",
        );
    }
    if let Some(rect) = layout.emitter_day {
        text_button(&app.ui_font, rect, "Day", emitter.day);
    }
    if let Some(rect) = layout.emitter_night {
        text_button(&app.ui_font, rect, "Night", emitter.night);
    }
    if let Some(rect) = layout.emitter_inversed {
        text_button(&app.ui_font, rect, "Emit inversed", emitter.emit_inversed);
    }
    if let Some(strength) = layout.emitter_strength {
        let _ = strength;
        draw_input_box(app, InspectorField::DffEmitterStrength, "Brightness");
    }
    if let Some(falloff) = layout.emitter_falloff {
        let _ = falloff;
        draw_input_box(app, InspectorField::DffEmitterFalloff, "Falloff Distance");
    }
    if let Some(temperature) = layout.emitter_temperature {
        ui_text_size(
            &app.ui_font,
            &format!("Temperature  {:.0} K", emitter.temperature),
            temperature.x,
            temperature.y - 7.0,
            14,
            ui_dim(),
        );
        draw_temperature_channel_slider(temperature, emitter.temperature, 1_000.0, 40_000.0, 1.0);
    }
    if let Some(color) = layout.emitter_color {
        for (idx, rect) in color.iter().enumerate() {
            let (channel, tint, value) = match idx {
                0 => ("R", RED, emitter.color.x),
                1 => ("G", GREEN, emitter.color.y),
                _ => ("B", BLUE, emitter.color.z),
            };
            ui_text(&app.ui_font, channel, rect.x - 25.0, rect.y + 17.0, tint);
            draw_color_channel_slider(*rect, tint, value, 1.0);
            ui_text_size(
                &app.ui_font,
                &format!("{value:.2}"),
                rect.x + rect.w - 39.0,
                rect.y + 17.0,
                13,
                WHITE,
            );
        }
    }

    // Face texture.
    if let Some(rect) = layout.tex_from_txd {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "New from TXD",
            dff.texture_picker_open && !dff.texture_picker_edits_material,
            false,
        );
    }
    if let Some(rect) = layout.tex_browse {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Import + Set",
            false,
            false,
        );
    }

    // Material animation.
    if let Some(rect) = layout.anim_assign {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Assign Anim",
            dff.uv_anim_picker_open,
            false,
        );
    }
    if let Some(rect) = layout.anim_clear {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Clear Anim",
            false,
            true,
        );
    }
    let selected_animation = selected_dff_uv_animation(dff);
    if let Some(rect) = layout.anim_continuous {
        let continuous = selected_animation.is_some_and(dff_uv_animation_is_continuous);
        let duration = selected_animation
            .map(|animation| animation.duration.max(0.05))
            .unwrap_or(1.0);
        text_button(
            &app.ui_font,
            rect,
            &format!("Continuous Loop  •  {duration:.2}s"),
            continuous,
        );
    }
    if let Some(speed) = layout.anim_speed {
        text_button(&app.ui_font, speed[0], "Slower", false);
        text_button(&app.ui_font, speed[1], "Faster", false);
    }
    if let Some(motion) = layout.anim_motion {
        for (idx, rect) in motion.iter().enumerate() {
            let axis = if idx / 2 == 0 { "U" } else { "V" };
            let sign = if idx % 2 == 1 { "+" } else { "-" };
            text_button(&app.ui_font, *rect, &format!("{axis}{sign}"), false);
        }
    }

    // UV tools.
    if let Some(rect) = layout.uv_editor_open {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Open UV Editor",
            dff.uv_editor.open,
            false,
        );
    }
    if let Some(nudge) = layout.uv_nudge {
        for (idx, rect) in nudge.iter().enumerate() {
            let axis = if idx / 2 == 0 { "U" } else { "V" };
            let sign = if idx % 2 == 1 { "+" } else { "-" };
            text_button(&app.ui_font, *rect, &format!("{axis}{sign}"), false);
        }
    }
    if let Some(scale) = layout.uv_scale {
        text_button(&app.ui_font, scale[0], "Scale -", false);
        text_button(&app.ui_font, scale[1], "Scale +", false);
    }
    if let Some(rotate) = layout.uv_rotate {
        text_button(&app.ui_font, rotate[0], "Rotate -15", false);
        text_button(&app.ui_font, rotate[1], "Rotate +15", false);
    }
    if let Some(rect) = layout.uv_blend_neighbors {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Blend with neighbors",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_unwrap_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Unwrap Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_unwrap_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Unwrap Material",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_face_aligned_unwrap {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Face-Aligned Unwrap",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_box_unwrap_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Box Unwrap Face",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_box_unwrap_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Box Unwrap Material",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_cliff_unwrap_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Cliff Wrap Faces",
            false,
            false,
        );
    }
    if let Some(rect) = layout.uv_cliff_unwrap_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Cliff Wrap Material",
            false,
            false,
        );
    }

    // Mesh tools.
    for (rect, title) in layout
        .mesh_category_headers
        .iter()
        .zip(DFF_MESH_CATEGORY_TITLES)
    {
        if let Some(rect) = rect {
            draw_dff_mesh_category(*rect, title);
        }
    }
    if let Some(rect) = layout.mesh_import_set {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Import + Set Texture",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Import + Set Texture");
    }
    if let Some(rect) = layout.make_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Make Face",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Make Face");
    }
    if let Some(rect) = layout.add_vertex {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Add Vertex",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Add Vertex");
    }
    if let Some(rect) = layout.add_plane {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Add Plane",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Add Plane");
    }
    if let Some(rect) = layout.add_cube {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Add Cube",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Add Cube");
    }
    if let Some(rect) = layout.delete_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Delete Face",
            false,
            true,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Delete Face");
    }
    if let Some(rect) = layout.delete_vertex {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Delete Vertex",
            false,
            true,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Delete Vertex");
    }
    if let Some(rect) = layout.delete_material_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Delete Mat Faces",
            false,
            true,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Delete Mat Faces");
    }
    if let Some(rect) = layout.extrude_selection {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Extrude Selection",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Extrude Selection");
    }
    if let Some(rect) = layout.merge_selected {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Merge Selected",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Merge Selected");
    }
    if let Some(rect) = layout.merge_distance {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Merge by Distance",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Merge by Distance");
    }
    if let Some(rect) = layout.subdivide {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Subdivide",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Subdivide");
    }
    if let Some(rect) = layout.knife {
        editing_action_button(&app.ui_font, rect, &app.icons.face, "Knife", false, false);
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Knife");
    }
    if let Some(rect) = layout.duplicate_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Duplicate Faces",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Duplicate Faces");
    }
    if let Some(rect) = layout.shade_flat {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Shade Flat",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Shade Flat");
    }
    if let Some(rect) = layout.shade_smooth {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Shade Smooth",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Shade Smooth");
    }
    if let Some(rect) = layout.mark_edges_sharp {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.edge,
            "Mark Sharp",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Mark Sharp");
    }
    if let Some(rect) = layout.area_weighted_normals {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Area Average",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Area Average");
    }
    if let Some(rect) = layout.flip_selected_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.face,
            "Flip Selected",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Flip Selected");
    }
    if let Some(rect) = layout.show_normals {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Show Normals",
            dff.show_normals,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Show Normals");
    }
    if let Some(rect) = layout.duplicate_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Duplicate Material",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Duplicate Material");
    }
    if let Some(list) = layout.internal_component_list {
        let visible = layout.internal_component_visible.max(1);
        let start = (dff.internal_component_scroll.floor().max(0.0) as usize)
            .min(dff.raw.components.len().saturating_sub(visible));
        if dff.raw.components.is_empty() {
            ui_text_size(
                &app.ui_font,
                "No internal elements yet",
                list.x + 8.0,
                list.y + 21.0,
                14,
                ui_muted(),
            );
        }
        for row in 0..visible.min(dff.raw.components.len()) {
            let index = start + row;
            let component = &dff.raw.components[index];
            let rect = Rect::new(
                list.x,
                list.y + row as f32 * DFF_LIGHT_ROW_H,
                list.w,
                DFF_LIGHT_ROW_H - 3.0,
            );
            let selected = Some(index) == selected_dff_internal_component(dff);
            if selected || rect.contains(mouse_position().into()) {
                draw_rrect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    5.0,
                    if selected {
                        ui_surface_active()
                    } else {
                        ui_surface_hover()
                    },
                );
            }
            let frame = component
                .frame_index
                .and_then(|frame| dff.raw.frames.get(frame))
                .map(|frame| frame.name.as_str())
                .unwrap_or("unframed");
            ui_text(
                &app.ui_font,
                &ellipsize_width(&component.name, 15, rect.w - 128.0),
                rect.x + 8.0,
                rect.y + 20.0,
                if selected { ui_accent() } else { WHITE },
            );
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(
                    &format!(
                        "{} faces · {frame}",
                        component.tri_end.saturating_sub(component.tri_start)
                    ),
                    12,
                    120.0,
                ),
                rect.x + rect.w - 124.0,
                rect.y + 20.0,
                12,
                ui_muted(),
            );
        }
    }
    if let Some(rect) = layout.select_internal_element {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Select Element",
            false,
            dff.raw.components.is_empty(),
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Select Internal Element");
    }
    if let Some(rect) = layout.separate_internal_element {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Separate Internal",
            false,
            dff_selected_face_set(dff).is_empty(),
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Separate Internal Element");
    }
    for (rect, label) in [
        (layout.internal_pivot_selection, "Pivot: Selection"),
        (layout.internal_pivot_bounds, "Pivot: Element"),
        (layout.internal_pivot_origin, "Pivot: Origin"),
    ] {
        if let Some(rect) = rect {
            editing_action_button(
                &app.ui_font,
                rect,
                &app.icons.move_tool,
                label,
                false,
                dff.raw.components.is_empty(),
            );
            draw_dff_mesh_tooltip(&app.ui_font, rect, label);
        }
    }
    if let Some(rotate) = layout.internal_pivot_rotate {
        for (index, rect) in rotate.into_iter().enumerate() {
            let label = ["X−", "X+", "Y−", "Y+", "Z−", "Z+"][index];
            text_button(&app.ui_font, rect, label, false);
            draw_dff_mesh_tooltip(&app.ui_font, rect, "Rotate Internal Pivot");
        }
    }
    if let Some(rect) = layout.separate_faces {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Separate from Object",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Separate from Object");
    }
    if let Some(rect) = layout.split_material_limits {
        let material_count = dff_material_slot_count(&dff.raw);
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            &format!("Split Material Limit ({material_count})"),
            false,
            material_count <= GTA_DFF_MATERIAL_LIMIT,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Split Material Limit");
    }
    if let Some(rect) = layout.pivot_to_selection {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Pivot to Selection",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Pivot to Selection");
    }
    if let Some(rect) = layout.pivot_to_bounds {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            "Pivot to Bounds",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Pivot to Bounds");
    }
    if let Some(rect) = layout.freeform_pivot {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.move_tool,
            "Freeform Pivot",
            false,
            false,
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Freeform Pivot");
    }
    if let Some(rect) = layout.freeform_pivot_apply {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.save,
            "Apply Pivot",
            true,
            app.dff_geometry_job.is_some(),
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Apply Pivot");
    }
    if let Some(rect) = layout.freeform_pivot_cancel {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            "Cancel Pivot",
            false,
            app.dff_geometry_job.is_some(),
        );
        draw_dff_mesh_tooltip(&app.ui_font, rect, "Cancel Pivot");
    }

    // Boolean cutter.
    if let Some(rect) = layout.cutter_add {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            "Add Cutter",
            dff.boolean_box.is_some(),
            false,
        );
    }
    if let Some(rect) = layout.cutter_clear {
        editing_action_button(&app.ui_font, rect, &app.icons.delete, "Clear", false, true);
    }
    if let Some(resize) = layout.cutter_resize {
        for (idx, rect) in resize.iter().enumerate() {
            let axis = ["X", "Y", "Z"][idx / 2];
            let sign = if idx % 2 == 1 { "+" } else { "-" };
            text_button(&app.ui_font, *rect, &format!("{axis}{sign}"), false);
        }
    }
    if let Some(rect) = layout.cutter_apply {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Apply Boolean",
            false,
            false,
        );
    }
    end_ui_clip();

    // Panel scrollbar.
    let max_scroll = dff_panel_max_scroll(&layout);
    if max_scroll > 0.0 {
        let track_x = layout.content.x + layout.content.w - 5.0;
        let track_y = layout.content.y + 2.0;
        let track_h = layout.content.h - 4.0;
        let track = Rect::new(track_x, track_y, 3.0, track_h);
        if let Some(metrics) = scrollbar_metrics(
            track,
            layout.content.h,
            layout.content_height,
            24.0,
            dff.panel_scroll,
        ) {
            let state = if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::DffPanel) {
                ScrollbarVisualState::Dragging
            } else if scrollbar_hit_area(track).contains(mouse) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }

    // Pinned footer.
    draw_rrect(
        right.x + 1.0,
        layout.flip_normals.y - 8.0,
        right.w - 2.0,
        1.0,
        0.5,
        ui_border(),
    );
    editing_action_button(
        &app.ui_font,
        layout.generate_collision,
        &app.icons.cube,
        &format!(
            "COL {}",
            collision_generation_preset_label(app.collision_generation_preset)
        ),
        app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some(),
        false,
    );
    editing_action_button(
        &app.ui_font,
        layout.flip_normals,
        &app.icons.rotate,
        "Flip Normals",
        false,
        false,
    );
    editing_action_button(
        &app.ui_font,
        layout.stage,
        &app.icons.save,
        if dff.read_only {
            "Read-only preview"
        } else if dff.normalized_warning && !dff.normalized_rewrite_confirmed {
            "Confirm"
        } else if dff.dirty {
            "Stage for Project Save *"
        } else {
            "Stage for Project Save"
        },
        dff.dirty,
        false,
    );
    let panel_popup_open = dff.texture_picker_open
        || dff.uv_anim_picker_open
        || dff.dff_2dfx_type_picker_open
        || dff.dff_2dfx_corona_preset_picker_open
        || dff.dff_2dfx_payload_editor_open
        || dff.vehicle_material_preset_picker_open
        || dff.vehicle_dummy_preset_picker_open
        || dff.collision_material_picker_open;
    if !panel_popup_open && layout.content.contains(mouse_position().into()) {
        draw_dff_editor_tooltips(&app.ui_font, &layout);
    }
    draw_dff_texture_picker_popup(app, dff);
    draw_dff_uv_anim_picker_popup(app, dff);
    draw_dff_2dfx_type_picker_popup(app, dff);
    draw_dff_2dfx_corona_preset_popup(app, dff);
    draw_dff_2dfx_payload_editor_popup(app, dff);
    draw_dff_collision_material_picker(app, dff);
    draw_dff_vehicle_preset_popup(app, dff);
    if let Some((rect, label)) = hovered_tab {
        draw_text_tooltip(&app.ui_font, rect, label);
    }
}

pub(super) fn draw_dff_vehicle_preset_popup(app: &AppState, dff: &EditingDffState) {
    let (title, material_mode, count) = if dff.vehicle_material_preset_picker_open {
        (
            "Vehicle Material Presets",
            true,
            VEHICLE_MATERIAL_PRESETS.len(),
        )
    } else if dff.vehicle_dummy_preset_picker_open {
        ("Vehicle Dummy Presets", false, VEHICLE_DUMMY_PRESETS.len())
    } else {
        return;
    };
    draw_rectangle(
        0.0,
        TOP_H,
        screen_width(),
        screen_height() - TOP_H - STATUS_H,
        Color::new(0.0, 0.0, 0.0, 0.42),
    );
    let popup = editing_vehicle_preset_dialog_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        10.0,
        1.0,
        Color::new(0.030, 0.036, 0.046, 0.99),
        ui_accent(),
    );
    ui_text_bold(title, popup.x + 24.0, popup.y + 34.0, 19, WHITE);
    let mouse: Vec2 = mouse_position().into();
    for index in 0..count {
        let rect = editing_vehicle_preset_option_rect(index, count);
        let hovered = rect.contains(mouse);
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if hovered {
                ui_surface_hover()
            } else {
                ui_surface()
            },
            if hovered { ui_accent() } else { ui_border() },
        );
        if material_mode {
            let preset = VEHICLE_MATERIAL_PRESETS[index];
            let swatch = Rect::new(rect.x + 5.0, rect.y + 5.0, 17.0, 17.0);
            draw_rrect_bordered(
                swatch.x,
                swatch.y,
                swatch.w,
                swatch.h,
                3.0,
                1.0,
                Color::from_rgba(preset.rgb[0], preset.rgb[1], preset.rgb[2], 255),
                WHITE,
            );
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(preset.label, 14, rect.w - 34.0),
                rect.x + 28.0,
                rect.y + 19.0,
                14,
                WHITE,
            );
        } else {
            let preset = VEHICLE_DUMMY_PRESETS[index];
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(preset.label, 14, rect.w * 0.48),
                rect.x + 8.0,
                rect.y + 19.0,
                14,
                WHITE,
            );
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(preset.name, 13, rect.w * 0.48),
                rect.x + rect.w * 0.52,
                rect.y + 19.0,
                13,
                ui_accent(),
            );
        }
    }
    text_button(
        &app.ui_font,
        editing_vehicle_preset_close_rect(),
        "Close",
        false,
    );
}

pub(super) fn draw_dff_2dfx_corona_preset_popup(app: &AppState, dff: &EditingDffState) {
    if !dff.dff_2dfx_corona_preset_picker_open {
        return;
    }
    let popup = editing_dff_2dfx_corona_preset_picker_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        7.0,
        1.0,
        Color::new(0.04, 0.047, 0.058, 1.0),
        ui_accent(),
    );
    ui_text_bold(
        "Add corona preset",
        popup.x + 12.0,
        popup.y + 26.0,
        18,
        WHITE,
    );
    text_button(
        &app.ui_font,
        editing_dff_2dfx_corona_preset_close_rect(),
        "Close",
        false,
    );
    ui_text_size(
        &app.ui_font,
        "GTA:SA-compatible textures, behavior, flags, and compact glow sizes",
        popup.x + 12.0,
        popup.y + 48.0,
        13,
        ui_muted(),
    );
    let list = editing_dff_2dfx_corona_preset_list_rect();
    let row_h = 42.0;
    let mouse: Vec2 = mouse_position().into();
    for (row, preset) in DFF_CORONA_PRESETS.iter().enumerate() {
        let rect = Rect::new(list.x, list.y + row as f32 * row_h, list.w, row_h - 4.0);
        let hovered = !scrollbar_hover_suppressed() && rect.contains(mouse);
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if hovered {
                ui_surface_hover()
            } else {
                Color::new(0.055, 0.064, 0.078, 1.0)
            },
            ui_border(),
        );
        let swatch = Rect::new(rect.x + 8.0, rect.y + 7.0, 24.0, 24.0);
        draw_rrect_bordered(
            swatch.x,
            swatch.y,
            swatch.w,
            swatch.h,
            5.0,
            1.0,
            Color::new(
                preset.color[0] as f32 / 255.0,
                preset.color[1] as f32 / 255.0,
                preset.color[2] as f32 / 255.0,
                1.0,
            ),
            ui_border(),
        );
        ui_text_size(
            &app.ui_font,
            preset.label,
            rect.x + 40.0,
            rect.y + 16.0,
            15,
            WHITE,
        );
        ui_text_size(
            &app.ui_font,
            &ellipsize_width(preset.detail, 12, rect.w - 52.0),
            rect.x + 40.0,
            rect.y + 31.0,
            12,
            ui_muted(),
        );
    }
}

pub(super) fn draw_dff_2dfx_type_picker_popup(app: &AppState, dff: &EditingDffState) {
    if !dff.dff_2dfx_type_picker_open {
        return;
    }
    let popup = editing_dff_2dfx_type_picker_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        7.0,
        1.0,
        Color::new(0.04, 0.047, 0.058, 1.0),
        ui_accent(),
    );
    ui_text_bold(
        "Choose 2DFX type",
        popup.x + 12.0,
        popup.y + 26.0,
        18,
        WHITE,
    );
    text_button(
        &app.ui_font,
        editing_dff_2dfx_type_picker_close_rect(),
        "Close",
        false,
    );
    let search = editing_dff_2dfx_type_picker_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        5.0,
        1.0,
        Color::new(0.025, 0.030, 0.038, 1.0),
        ui_border(),
    );
    ui_text(
        &app.ui_font,
        if dff.dff_2dfx_type_picker_search.is_empty() {
            "Search type or id"
        } else {
            &dff.dff_2dfx_type_picker_search
        },
        search.x + 10.0,
        search.y + 20.0,
        if dff.dff_2dfx_type_picker_search.is_empty() {
            ui_muted()
        } else {
            WHITE
        },
    );
    let types = dff_2dfx_filtered_types(&dff.dff_2dfx_type_picker_search);
    let list = editing_dff_2dfx_type_picker_list_rect();
    let row_h = 28.0;
    let visible = (list.h / row_h).floor().max(1.0) as usize;
    let max_start = types.len().saturating_sub(visible) as f32;
    let start = dff
        .dff_2dfx_type_picker_scroll
        .floor()
        .max(0.0)
        .min(max_start) as usize;
    let current = dff
        .selected_2dfx
        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
        .map(|effect| effect.effect_id);
    for row in 0..visible {
        let Some((id, label)) = types.get(start + row).copied() else {
            break;
        };
        let rect = Rect::new(list.x, list.y + row as f32 * row_h, list.w, row_h - 4.0);
        let selected = current == Some(id);
        let hovered = rect.contains(mouse_position().into());
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if selected {
                ui_surface_active()
            } else if hovered {
                ui_surface_hover()
            } else {
                Color::new(0.055, 0.064, 0.078, 1.0)
            },
            ui_border(),
        );
        ui_text(
            &app.ui_font,
            &format!("{id:>2}  {label}"),
            rect.x + 10.0,
            rect.y + 19.0,
            if selected { ui_accent() } else { WHITE },
        );
    }
}

pub(super) fn draw_dff_2dfx_payload_editor_popup(app: &AppState, dff: &EditingDffState) {
    if !dff.dff_2dfx_payload_editor_open {
        return;
    }
    let popup = editing_dff_2dfx_payload_editor_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        7.0,
        1.0,
        Color::new(0.04, 0.047, 0.058, 1.0),
        ui_accent(),
    );
    let title = dff
        .selected_2dfx
        .filter(|idx| dff.raw.effects_2dfx.get(*idx).is_some())
        .map(|idx| dff_2dfx_effect_display_name(&dff.raw.effects_2dfx, idx))
        .unwrap_or_else(|| "2DFX properties".to_string());
    ui_text_bold(&title, popup.x + 12.0, popup.y + 26.0, 18, WHITE);
    text_button(
        &app.ui_font,
        editing_dff_2dfx_payload_close_rect(),
        "Close",
        false,
    );
    if let Some(effect) = dff
        .selected_2dfx
        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
        .filter(|effect| effect.effect_id == 1)
    {
        let name = fixed_string(&effect.payload, 0, 24);
        let detail = app
            .particle_effects
            .iter()
            .find(|def| def.name.eq_ignore_ascii_case(&name))
            .map(|def| {
                let textures = if def.textures.is_empty() {
                    "no texture refs".to_string()
                } else {
                    def.textures.join(", ")
                };
                format!(
                    "FXP: {} prim(s), cull {:.1}, textures {}",
                    def.primitive_count, def.cull_distance, textures
                )
            })
            .unwrap_or_else(|| format!("FXP: {name} not found in effects.fxp"));
        ui_text(
            &app.ui_font,
            &ellipsize_width(&detail, 13, popup.w - 120.0),
            popup.x + 12.0,
            popup.y + 44.0,
            ui_muted(),
        );
    }
    if selected_dff_2dfx_effect_id(dff) == Some(0) {
        let r = dff_2dfx_light_color_value(dff, 0) as f32 / 255.0;
        let g = dff_2dfx_light_color_value(dff, 1) as f32 / 255.0;
        let b = dff_2dfx_light_color_value(dff, 2) as f32 / 255.0;
        let swatch = editing_dff_2dfx_light_color_swatch_rect();
        draw_rrect_bordered(
            swatch.x,
            swatch.y,
            swatch.w,
            swatch.h,
            6.0,
            1.0,
            Color::new(r, g, b, 1.0),
            ui_border(),
        );
        let channels = [("R", RED, r), ("G", GREEN, g), ("B", BLUE, b)];
        for (idx, (label, color, value)) in channels.into_iter().enumerate() {
            let rect = editing_dff_2dfx_light_color_bar_rect(idx);
            ui_text(&app.ui_font, label, rect.x - 28.0, rect.y + 13.0, LIGHTGRAY);
            draw_color_channel_slider(rect, color, value, 1.0);
        }
    }
    let text = editing_dff_2dfx_payload_text_rect();
    let specs = dff
        .selected_2dfx
        .and_then(|idx| dff.raw.effects_2dfx.get(idx))
        .map(|effect| dff_2dfx_prop_specs(effect.effect_id))
        .unwrap_or_default();
    let row_h = 34.0;
    let visible = (text.h / row_h).floor().max(1.0) as usize;
    let max_start = dff.dff_2dfx_payload_fields.len().saturating_sub(visible) as f32;
    let start = dff
        .dff_2dfx_payload_field_scroll
        .floor()
        .max(0.0)
        .min(max_start) as usize;
    for row in 0..visible {
        let idx = start + row;
        let Some(value) = dff.dff_2dfx_payload_fields.get(idx) else {
            break;
        };
        let spec_label = specs.get(idx).map(|spec| spec.label).unwrap_or("Property");
        let choices = specs
            .get(idx)
            .map(|spec| {
                dff_2dfx_prop_choices(selected_dff_2dfx_effect_id(dff).unwrap_or(u32::MAX), *spec)
            })
            .unwrap_or(&[]);
        let display_value = choices
            .iter()
            .find(|(stored, _)| *stored == value)
            .map(|(_, label)| format!("{label}  v"))
            .unwrap_or_else(|| value.clone());
        let rect = Rect::new(text.x, text.y + row as f32 * row_h, text.w, row_h - 4.0);
        let active = dff.dff_2dfx_payload_active_field == Some(idx);
        let hovered = rect.contains(mouse_position().into());
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if active {
                ui_surface_active()
            } else if hovered {
                ui_surface_hover()
            } else {
                Color::new(0.055, 0.064, 0.078, 1.0)
            },
            ui_border(),
        );
        ui_text(
            &app.ui_font,
            &ellipsize_width(spec_label, 14, 132.0),
            rect.x + 10.0,
            rect.y + 20.0,
            ui_muted(),
        );
        ui_text(
            &app.ui_font,
            &ellipsize_width(&display_value, 15, rect.w - 158.0),
            rect.x + 146.0,
            rect.y + 20.0,
            if active { WHITE } else { LIGHTGRAY },
        );
        if active && choices.is_empty() && (get_time() * 2.0) as i32 % 2 == 0 {
            let caret_x = rect.x + 146.0 + ui_text_width(value, 15).min(rect.w - 164.0);
            draw_line(
                caret_x,
                rect.y + 7.0,
                caret_x,
                rect.y + rect.h - 7.0,
                1.0,
                ui_accent(),
            );
        }
    }
    if dff.dff_2dfx_payload_fields.len() > visible {
        let track = Rect::new(text.x + text.w - 4.0, text.y, 3.0, text.h);
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            dff.dff_2dfx_payload_fields.len() as f32,
            16.0,
            dff.dff_2dfx_payload_field_scroll,
        ) {
            let state = if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
    if let Some(active) = dff.dff_2dfx_payload_active_field
        && let Some(spec) = specs.get(active).copied()
    {
        ui_text(
            &app.ui_font,
            &ellipsize_width(
                dff_2dfx_prop_help(selected_dff_2dfx_effect_id(dff).unwrap_or(u32::MAX), spec),
                12,
                popup.w - 36.0,
            ),
            popup.x + 12.0,
            popup.y + popup.h - 57.0,
            ui_muted(),
        );
    } else {
        ui_text(
            &app.ui_font,
            "Select a property for an explanation; fields marked v have common choices.",
            popup.x + 12.0,
            popup.y + popup.h - 57.0,
            ui_muted(),
        );
    }
    if let Some((_field, choices)) = dff_2dfx_active_choice_info(dff) {
        let picker = editing_dff_2dfx_choice_picker_rect(choices.len());
        draw_rrect_bordered(
            picker.x,
            picker.y,
            picker.w,
            picker.h,
            6.0,
            1.0,
            Color::new(0.030, 0.036, 0.046, 0.99),
            ui_accent(),
        );
        for (row, (_, label)) in choices.iter().enumerate() {
            let rect = Rect::new(
                picker.x + 4.0,
                picker.y + 4.0 + row as f32 * 26.0,
                picker.w - 8.0,
                22.0,
            );
            if rect.contains(mouse_position().into()) {
                draw_rrect(rect.x, rect.y, rect.w, rect.h, 4.0, ui_surface_hover());
            }
            ui_text(&app.ui_font, label, rect.x + 8.0, rect.y + 16.0, WHITE);
        }
    }
    if dff_2dfx_active_payload_is_particle_name(dff) {
        let picker = editing_dff_2dfx_particle_picker_rect();
        draw_rrect_bordered(
            picker.x,
            picker.y,
            picker.w,
            picker.h,
            6.0,
            1.0,
            Color::new(0.030, 0.036, 0.046, 0.98),
            ui_accent(),
        );
        let names = dff_2dfx_particle_name_options(app, dff);
        let row_h = 26.0;
        let visible = (picker.h / row_h).floor().max(1.0) as usize;
        let max_start = names.len().saturating_sub(visible) as f32;
        let start = dff
            .dff_2dfx_particle_picker_scroll
            .floor()
            .max(0.0)
            .min(max_start) as usize;
        if names.is_empty() {
            ui_text(
                &app.ui_font,
                "No parsed effects.fxp particle names match",
                picker.x + 10.0,
                picker.y + 22.0,
                ui_muted(),
            );
        }
        for row in 0..visible {
            let Some(name) = names.get(start + row) else {
                break;
            };
            let rect = Rect::new(
                picker.x + 4.0,
                picker.y + 4.0 + row as f32 * row_h,
                picker.w - 8.0,
                row_h - 4.0,
            );
            let hovered = rect.contains(mouse_position().into());
            if hovered {
                draw_rrect(rect.x, rect.y, rect.w, rect.h, 4.0, ui_surface_hover());
            }
            let detail = app
                .particle_effects
                .iter()
                .find(|effect| effect.name.eq_ignore_ascii_case(name))
                .map(|effect| {
                    if effect.textures.is_empty() {
                        format!(
                            "{} prim(s), cull {:.0}",
                            effect.primitive_count, effect.cull_distance
                        )
                    } else {
                        format!(
                            "{} prim(s), cull {:.0}, {}",
                            effect.primitive_count,
                            effect.cull_distance,
                            effect.textures.join(", ")
                        )
                    }
                })
                .unwrap_or_default();
            ui_text(
                &app.ui_font,
                &ellipsize_width(name, 15, 130.0),
                rect.x + 8.0,
                rect.y + 17.0,
                WHITE,
            );
            ui_text(
                &app.ui_font,
                &ellipsize_width(&detail, 12, rect.w - 150.0),
                rect.x + 146.0,
                rect.y + 17.0,
                ui_muted(),
            );
        }
    }
    text_button(
        &app.ui_font,
        editing_dff_2dfx_payload_apply_rect(),
        "Apply",
        dff.dff_2dfx_payload_fields.is_empty(),
    );
}

pub(super) fn draw_dff_uv_anim_picker_popup(app: &AppState, dff: &EditingDffState) {
    if !dff.uv_anim_picker_open {
        return;
    }
    let popup = editing_dff_uv_anim_picker_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        7.0,
        1.0,
        Color::new(0.04, 0.047, 0.058, 1.0),
        ui_accent(),
    );
    ui_text_bold(
        "Assign material animation",
        popup.x + 12.0,
        popup.y + 26.0,
        18,
        WHITE,
    );
    text_button(
        &app.ui_font,
        editing_dff_uv_anim_picker_close_rect(),
        "Close",
        false,
    );

    let search = editing_dff_uv_anim_picker_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        5.0,
        1.0,
        Color::new(0.025, 0.030, 0.038, 1.0),
        ui_border(),
    );
    if dff.uv_anim_picker_search.is_empty() {
        ui_text(
            &app.ui_font,
            "Search or type animation name",
            search.x + 10.0,
            search.y + 20.0,
            ui_muted(),
        );
    } else {
        ui_text(
            &app.ui_font,
            &ellipsize_width(&dff.uv_anim_picker_search, 16, search.w - 24.0),
            search.x + 10.0,
            search.y + 20.0,
            WHITE,
        );
    }
    if (get_time() * 2.0) as i32 % 2 == 0 {
        let caret_x =
            search.x + 10.0 + ui_text_width(&dff.uv_anim_picker_search, 16).min(search.w - 28.0);
        draw_line(
            caret_x,
            search.y + 7.0,
            caret_x,
            search.y + search.h - 7.0,
            1.0,
            ui_accent(),
        );
    }

    let names = editing_dff_filtered_uv_anim_options(dff);
    let list = editing_dff_uv_anim_picker_list_rect();
    let row_h = 26.0;
    let visible = (list.h / row_h).floor().max(1.0) as usize;
    let max_start = names.len().saturating_sub(visible) as f32;
    let start = dff.uv_anim_picker_scroll.floor().max(0.0).min(max_start) as usize;
    let current = dff
        .raw
        .material_animations
        .get(dff.selected_material)
        .and_then(|animation| animation.names.first())
        .cloned()
        .unwrap_or_default();
    if names.is_empty() {
        ui_text(
            &app.ui_font,
            "No matching UV animation refs; type a name and apply it.",
            list.x + 4.0,
            list.y + 22.0,
            ui_muted(),
        );
    }
    for row in 0..visible {
        let Some(name) = names.get(start + row) else {
            break;
        };
        let rect = Rect::new(list.x, list.y + row as f32 * row_h, list.w, row_h - 3.0);
        let hovered = rect.contains(mouse_position().into());
        let selected = name.eq_ignore_ascii_case(&current);
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if selected {
                ui_surface_active()
            } else if hovered {
                ui_surface_hover()
            } else {
                Color::new(0.055, 0.064, 0.078, 1.0)
            },
            ui_border(),
        );
        ui_text(
            &app.ui_font,
            &ellipsize_width(name, 16, rect.w - 20.0),
            rect.x + 10.0,
            rect.y + 18.0,
            if selected { ui_accent() } else { WHITE },
        );
    }
    if names.len() > visible {
        let track = Rect::new(list.x + list.w - 4.0, list.y, 3.0, list.h);
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            names.len() as f32,
            14.0,
            dff.uv_anim_picker_scroll,
        ) {
            let state = if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
    text_button(
        &app.ui_font,
        editing_dff_uv_anim_picker_apply_rect(),
        "Apply Typed",
        dff.uv_anim_picker_search.trim().is_empty(),
    );
    text_button(
        &app.ui_font,
        editing_dff_uv_anim_picker_gif_rect(),
        "From GIF...",
        false,
    );
}

pub(super) fn draw_dff_texture_picker_popup(app: &AppState, dff: &EditingDffState) {
    if !dff.texture_picker_open {
        return;
    }
    let panel = editing_asset_rect();
    draw_rectangle(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        Color::new(0.0, 0.0, 0.0, 0.58),
    );
    let popup = editing_dff_texture_picker_rect();
    draw_rrect_bordered(
        popup.x,
        popup.y,
        popup.w,
        popup.h,
        7.0,
        1.0,
        Color::new(0.04, 0.047, 0.058, 1.0),
        ui_accent(),
    );
    ui_text_bold(
        if dff.texture_picker_edits_material {
            "Set selected material texture"
        } else {
            "Create material from TXD texture"
        },
        popup.x + 12.0,
        popup.y + 26.0,
        18,
        WHITE,
    );
    let close = editing_dff_texture_picker_close_rect();
    text_button(&app.ui_font, close, "Close", false);

    let search = editing_dff_texture_picker_search_rect();
    draw_rrect_bordered(
        search.x,
        search.y,
        search.w,
        search.h,
        5.0,
        1.0,
        Color::new(0.055, 0.064, 0.078, 1.0),
        ui_accent(),
    );
    ui_text(
        &app.ui_font,
        if dff.texture_picker_search.is_empty() {
            "Search textures..."
        } else {
            &dff.texture_picker_search
        },
        search.x + 9.0,
        search.y + 20.0,
        if dff.texture_picker_search.is_empty() {
            ui_muted()
        } else {
            WHITE
        },
    );
    text_button(
        &app.ui_font,
        editing_dff_texture_picker_category_rect(),
        &ellipsize(
            texture_category_filter_label(&dff.texture_picker_category),
            16,
        ),
        !dff.texture_picker_category.is_empty(),
    );

    let names = editing_dff_picker_texture_names(app);
    let list = editing_dff_texture_picker_list_rect();
    let visible = (list.h / DFF_TEXTURE_PICKER_ROW_H).floor().max(1.0) as usize;
    let max_start = names.len().saturating_sub(visible) as f32;
    let start = dff.texture_picker_scroll.floor().max(0.0).min(max_start) as usize;
    if names.is_empty() {
        ui_text(
            &app.ui_font,
            "No textures found in this model's TXD",
            list.x + 4.0,
            list.y + 22.0,
            ui_muted(),
        );
    }
    let current = dff
        .raw
        .material_textures
        .get(dff.selected_material)
        .cloned()
        .unwrap_or_default();
    for row in 0..visible {
        let Some(name) = names.get(start + row) else {
            break;
        };
        let rect = Rect::new(
            list.x,
            list.y + row as f32 * DFF_TEXTURE_PICKER_ROW_H,
            list.w,
            DFF_TEXTURE_PICKER_ROW_H - 4.0,
        );
        let hovered = rect.contains(mouse_position().into());
        let selected = name.eq_ignore_ascii_case(&current);
        draw_rrect_bordered(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            5.0,
            1.0,
            if selected {
                ui_surface_active()
            } else if hovered {
                ui_surface_hover()
            } else {
                Color::new(0.055, 0.064, 0.078, 1.0)
            },
            ui_border(),
        );
        let entry = dff
            .texture_picker_entries
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name));
        let thumb_rect = Rect::new(rect.x + 5.0, rect.y + 3.0, 22.0, 22.0);
        draw_rrect_bordered(
            thumb_rect.x,
            thumb_rect.y,
            thumb_rect.w,
            thumb_rect.h,
            4.0,
            1.0,
            Color::new(0.035, 0.040, 0.050, 1.0),
            ui_border(),
        );
        if let Some(thumbnail) = entry.and_then(|entry| entry.thumbnail.as_ref()) {
            draw_texture_ex(
                thumbnail,
                thumb_rect.x + 2.0,
                thumb_rect.y + 2.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(thumb_rect.w - 4.0, thumb_rect.h - 4.0)),
                    ..Default::default()
                },
            );
        }
        ui_text(
            &app.ui_font,
            &ellipsize_width(name, 16, rect.w - 190.0),
            rect.x + 34.0,
            rect.y + 18.0,
            if selected { ui_accent() } else { WHITE },
        );
        if let Some(category) = dff
            .txd_context
            .as_deref()
            .and_then(|txd| app.material_classes.texture_category(txd, name))
        {
            ui_text_size(
                &app.ui_font,
                &ellipsize(category, 16),
                rect.x + rect.w - 132.0,
                rect.y + 18.0,
                12,
                ui_accent(),
            );
        }
        if let Some(entry) = entry {
            ui_text_size(
                &app.ui_font,
                &format!("{}x{}", entry.width, entry.height),
                rect.x + rect.w - 64.0,
                rect.y + 18.0,
                12,
                ui_muted(),
            );
        }
    }
    if names.len() > visible {
        let track = Rect::new(list.x + list.w - 4.0, list.y, 3.0, list.h);
        if let Some(metrics) = scrollbar_metrics(
            track,
            visible as f32,
            names.len() as f32,
            14.0,
            dff.texture_picker_scroll,
        ) {
            let state = if scrollbar_hit_area(track).contains(mouse_position().into()) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }
}

pub(super) fn draw_col_asset(app: &AppState, right: Rect, col: &EditingColState) {
    draw_editing_select_mode_toggle(app, col.select_mode);
    let mouse: Vec2 = mouse_position().into();
    let layout = col_panel_layout(col);
    let (collision_vertices, collision_faces, shadow_vertices, shadow_faces) = if col.editing_shadow
    {
        (
            col.mesh.shadow_vertices.len(),
            col.mesh.shadow_faces.len(),
            col.mesh.vertices.len(),
            col.mesh.faces.len(),
        )
    } else {
        (
            col.mesh.vertices.len(),
            col.mesh.faces.len(),
            col.mesh.shadow_vertices.len(),
            col.mesh.shadow_faces.len(),
        )
    };

    // Fixed header.
    ui_text_bold(
        &col.name,
        right.x + 16.0,
        right.y + 30.0,
        18,
        if col.dirty { YELLOW } else { WHITE },
    );
    ui_text_size(
        &app.ui_font,
        &ellipsize_width(
            &format!(
                "Collision v{} f{}   Shadow v{} f{}   Spheres {}   Boxes {}   Rotated {}   Capsules {}",
                collision_vertices,
                collision_faces,
                shadow_vertices,
                shadow_faces,
                col.mesh.spheres.len(),
                col.mesh.boxes.len(),
                col.cuboids.len(),
                col.capsules.len()
            ),
            15,
            right.w - 32.0,
        ),
        right.x + 16.0,
        right.y + 56.0,
        15,
        ui_dim(),
    );
    let selected_line = if let Some(selected) = col.selected_primitive {
        match selected.kind {
            CollisionPrimitiveKind::Sphere => col.mesh.spheres.get(selected.index).map(|sphere| {
                format!(
                    "Sphere {:03}   center {:.3}, {:.3}, {:.3}   radius {:.3}",
                    selected.index,
                    sphere.center.x,
                    sphere.center.y,
                    sphere.center.z,
                    sphere.radius
                )
            }),
            CollisionPrimitiveKind::Box => col.mesh.boxes.get(selected.index).map(|col_box| {
                let center = V3 {
                    x: (col_box.min.x + col_box.max.x) * 0.5,
                    y: (col_box.min.y + col_box.max.y) * 0.5,
                    z: (col_box.min.z + col_box.max.z) * 0.5,
                };
                format!(
                    "Box {:03}   center {:.3}, {:.3}, {:.3}",
                    selected.index, center.x, center.y, center.z
                )
            }),
            CollisionPrimitiveKind::Cuboid => col.cuboids.get(selected.index).map(|cuboid| {
                format!(
                    "Rotated Box {:03}   center {:.3}, {:.3}, {:.3}   rotation {:.1}, {:.1}, {:.1}",
                    selected.index,
                    cuboid.center.x,
                    cuboid.center.y,
                    cuboid.center.z,
                    cuboid.rotation.x,
                    cuboid.rotation.y,
                    cuboid.rotation.z
                )
            }),
            CollisionPrimitiveKind::Capsule => col.capsules.get(selected.index).map(|capsule| {
                let center = (to_mq(capsule.start) + to_mq(capsule.end)) * 0.5;
                format!(
                    "Capsule {:03}   center {:.3}, {:.3}, {:.3}   radius {:.3}   length {:.3}",
                    selected.index,
                    center.x,
                    center.y,
                    center.z,
                    capsule.radius,
                    (to_mq(capsule.end) - to_mq(capsule.start)).length()
                )
            }),
        }
    } else {
        selected_col_vertex_index(col).and_then(|vertex_idx| {
            col.mesh.vertices.get(vertex_idx).map(|vertex| {
                format!(
                    "Face {:04}   Vertex {}   {:.3}, {:.3}, {:.3}",
                    col.selected_face, vertex_idx, vertex.x, vertex.y, vertex.z
                )
            })
        })
    };
    ui_text(
        &app.ui_font,
        &ellipsize_width(
            selected_line
                .as_deref()
                .unwrap_or("Click a vertex or face in the preview to edit it."),
            16,
            right.w - 32.0,
        ),
        right.x + 16.0,
        right.y + 78.0,
        if selected_line.is_some() {
            LIGHTGRAY
        } else {
            ui_muted()
        },
    );
    ui_text(
        &app.ui_font,
        &format!(
            "{} selected face(s), {} selected vertices",
            col_selected_face_set(col).len(),
            col_selected_vertex_set(col).len()
        ),
        right.x + 16.0,
        right.y + 100.0,
        ui_muted(),
    );
    let hover_vertex_idx = col
        .hovered_face
        .and_then(|face_idx| col.mesh.faces.get(face_idx).map(|face| (face_idx, face)))
        .map(|(face_idx, face)| {
            (
                face_idx,
                collision_selected_vertex_index_from_face(face, col.hovered_vertex.unwrap_or(0)),
            )
        });
    if let Some((face, vertex_idx)) = hover_vertex_idx {
        if let Some(vertex) = col.mesh.vertices.get(vertex_idx) {
            ui_text_size(
                &app.ui_font,
                &format!(
                    "Hover face {face:04}   vertex {vertex_idx}   {:.3}, {:.3}, {:.3}",
                    vertex.x, vertex.y, vertex.z
                ),
                right.x + 16.0,
                right.y + 122.0,
                14,
                ui_accent(),
            );
        }
    }
    let overlay_label = col
        .dff_overlay_name
        .as_deref()
        .map(|name| format!("DFF overlay: {}", ellipsize(name, 26)))
        .unwrap_or_else(|| "DFF overlay: none".to_string());
    ui_text_size(
        &app.ui_font,
        &overlay_label,
        right.x + 16.0,
        right.y + 142.0,
        14,
        if col.dff_overlay.is_some() {
            LIGHTGRAY
        } else {
            ui_muted()
        },
    );
    text_button(
        &app.ui_font,
        editing_col_overlay_toggle_rect(),
        if col.dff_overlay_visible {
            "Hide"
        } else {
            "Show"
        },
        col.dff_overlay_visible,
    );
    text_button(
        &app.ui_font,
        editing_col_overlay_pick_rect(),
        "Pick DFF",
        false,
    );
    text_button(
        &app.ui_font,
        editing_col_overlay_match_rect(),
        &format!(
            "Regen {}",
            collision_generation_preset_label(app.collision_generation_preset)
        ),
        app.collision_generation_job.is_some() || app.shadow_mesh_generation_job.is_some(),
    );
    text_button(
        &app.ui_font,
        editing_col_overlay_clear_rect(),
        "Clear",
        false,
    );
    text_button(
        &app.ui_font,
        editing_col_safe_rect(),
        if app.safe_collisions.is_safe(&col.name) {
            "Safe"
        } else {
            "Unsafe"
        },
        app.safe_collisions.is_safe(&col.name),
    );
    text_button(
        &app.ui_font,
        editing_col_generation_preset_rect(),
        &format!(
            "Mode: {}",
            collision_generation_preset_label(app.collision_generation_preset)
        ),
        matches!(
            app.collision_generation_preset,
            CollisionGenerationPreset::Shapes
        ),
    );
    text_button(
        &app.ui_font,
        editing_col_shadow_layer_rect(),
        if col.editing_shadow {
            "Editing: Shadow"
        } else {
            "Editing: Collision"
        },
        col.editing_shadow,
    );
    text_button(
        &app.ui_font,
        editing_col_generate_shadow_rect(),
        if app.shadow_mesh_generation_job.is_some() {
            "Generating Shadow..."
        } else {
            "Generate Closed Shadow Skin"
        },
        app.shadow_mesh_generation_job.is_some(),
    );

    // Scrollable section stack.
    begin_ui_clip(layout.content);
    for section in COL_SECTIONS {
        let idx = section as usize;
        let hint = match section {
            ColSection::Primitives => {
                if col.editing_shadow {
                    "collision layer only".to_string()
                } else {
                    format!("{}", col_primitive_selections(col).len())
                }
            }
            ColSection::Faces => format!("{}", col.mesh.faces.len()),
            ColSection::Surface => if col.selected_primitive.is_some() {
                "primitive"
            } else {
                "face"
            }
            .to_string(),
            _ => String::new(),
        };
        dff_section_header_button(
            &app.ui_font,
            layout.headers[idx],
            !col.panel_collapsed[idx],
            section.title(),
            &hint,
        );
    }

    // Primitive rows.
    let primitive_visible = layout.primitive_visible.max(1);
    let primitives = col_primitive_selections(col);
    let primitive_total = primitives.len();
    let primitive_start =
        col.primitive_scroll
            .floor()
            .max(0.0)
            .min(primitive_total.saturating_sub(primitive_visible) as f32) as usize;
    for (row, rect) in layout.primitive_rows.iter().enumerate() {
        let primitive_idx = primitive_start + row;
        let Some(primitive) = primitives.get(primitive_idx).copied() else {
            break;
        };
        let (kind, index, label, material, light) = match primitive.kind {
            CollisionPrimitiveKind::Sphere => {
                let sphere = &col.mesh.spheres[primitive.index];
                (
                    primitive.kind,
                    primitive.index,
                    format!("Sphere {:03}  r {:.2}", primitive.index, sphere.radius),
                    sphere.surface.material,
                    sphere.surface.light,
                )
            }
            CollisionPrimitiveKind::Box => {
                let col_box = &col.mesh.boxes[primitive.index];
                (
                    primitive.kind,
                    primitive.index,
                    format!("Box {:03}", primitive.index),
                    col_box.surface.material,
                    col_box.surface.light,
                )
            }
            CollisionPrimitiveKind::Cuboid => {
                let cuboid = &col.cuboids[primitive.index];
                (
                    primitive.kind,
                    primitive.index,
                    format!("Box {:03}  Rotated", primitive.index),
                    cuboid.surface.material,
                    cuboid.surface.light,
                )
            }
            CollisionPrimitiveKind::Capsule => {
                let capsule = &col.capsules[primitive.index];
                (
                    primitive.kind,
                    primitive.index,
                    format!(
                        "Capsule {:03}  r {:.2}  {}",
                        primitive.index,
                        capsule.radius,
                        if capsule.round_edges { "Round" } else { "Flat" }
                    ),
                    capsule.surface.material,
                    capsule.surface.light,
                )
            }
        };
        let selected = col
            .selected_primitive
            .is_some_and(|value| value.kind == kind && value.index == index);
        if selected || rect.contains(mouse) {
            draw_rrect(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                5.0,
                if selected {
                    ui_surface_active()
                } else {
                    ui_surface_hover()
                },
            );
        }
        let swatch = collision_material_color(material, 1.0);
        draw_rrect_bordered(
            rect.x + 8.0,
            rect.y + 6.0,
            14.0,
            14.0,
            3.0,
            1.0,
            Color::new(swatch[0], swatch[1], swatch[2], 1.0),
            ui_border(),
        );
        ui_text(
            &app.ui_font,
            &label,
            rect.x + 30.0,
            rect.y + 18.0,
            if selected { ui_accent() } else { WHITE },
        );
        let surface_label = format!("{}  light {}", col_material_label(material), light);
        let surface_w = ui_text_width(&surface_label, 14).min(180.0);
        ui_text_size(
            &app.ui_font,
            &ellipsize_width(&surface_label, 14, 180.0),
            rect.x + rect.w - surface_w - 10.0,
            rect.y + 18.0,
            14,
            ui_muted(),
        );
    }
    if let Some(list) = layout.primitive_list {
        if primitive_total > primitive_visible {
            let track_x = list.x + list.w - 4.0;
            let track_h = list.h - 6.0;
            let track = Rect::new(track_x, list.y + 2.0, 3.0, track_h);
            if let Some(metrics) = scrollbar_metrics(
                track,
                primitive_visible as f32,
                primitive_total as f32,
                16.0,
                col.primitive_scroll,
            ) {
                let state =
                    if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::ColPrimitives) {
                        ScrollbarVisualState::Dragging
                    } else if scrollbar_hit_area(track).contains(mouse) {
                        ScrollbarVisualState::Hovered
                    } else {
                        ScrollbarVisualState::Idle
                    };
                draw_scrollbar(metrics, state);
            }
        }
    }
    if let Some(rect) = layout.add_sphere {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.sphere,
            "Add Sphere",
            false,
            false,
        );
    }
    if let Some(rect) = layout.add_box {
        editing_action_button(&app.ui_font, rect, &app.icons.cube, "Add Box", false, false);
    }
    if let Some(rect) = layout.add_capsule {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.sphere,
            "Add Capsule (2 Spheres + Cylinder)",
            false,
            false,
        );
    }
    if let Some(rect) = layout.fit_box_to_object {
        let box_selected = col.selected_primitive.is_some_and(|selected| {
            matches!(
                selected.kind,
                CollisionPrimitiveKind::Box | CollisionPrimitiveKind::Cuboid
            )
        });
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.cube,
            "Fit to Object",
            box_selected,
            false,
        );
    }
    if let Some(rect) = layout.duplicate_primitive {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Duplicate",
            col.selected_primitive.is_some(),
            false,
        );
    }
    if let Some(rect) = layout.box_pick_toggle {
        text_button(
            &app.ui_font,
            rect,
            if col.box_pick_enabled {
                "Pick Boxes"
            } else {
                "Ignore Boxes"
            },
            col.box_pick_enabled,
        );
    }
    if let Some(rect) = layout.capsule_edges_toggle {
        let round = col
            .selected_primitive
            .filter(|selected| selected.kind == CollisionPrimitiveKind::Capsule)
            .and_then(|selected| col.capsules.get(selected.index))
            .is_some_and(|capsule| capsule.round_edges);
        text_button(
            &app.ui_font,
            rect,
            if round { "Round Edges" } else { "Flat Edges" },
            round,
        );
    }

    // Face rows.
    if let Some(list) = layout.face_list {
        let visible = layout.face_visible.max(1);
        let start = col
            .face_scroll
            .floor()
            .max(0.0)
            .min(col.mesh.faces.len().saturating_sub(visible) as f32) as usize;
        for row in 0..visible {
            let idx = start + row;
            let Some(face) = col.mesh.faces.get(idx) else {
                break;
            };
            let rect = Rect::new(
                list.x,
                list.y + row as f32 * COL_FACE_ROW_H,
                list.w,
                COL_FACE_ROW_H - 3.0,
            );
            let selected = idx == col.selected_face || col.selected_faces.contains(&idx);
            if selected || rect.contains(mouse) {
                draw_rrect(
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    5.0,
                    if selected {
                        ui_surface_active()
                    } else {
                        ui_surface_hover()
                    },
                );
            }
            let swatch = collision_material_color(face.material, 1.0);
            draw_rrect_bordered(
                rect.x + 8.0,
                rect.y + 6.0,
                14.0,
                14.0,
                3.0,
                1.0,
                Color::new(swatch[0], swatch[1], swatch[2], 1.0),
                ui_border(),
            );
            ui_text(
                &app.ui_font,
                &ellipsize_width(
                    &format!("Face {idx:04}  v{} v{} v{}", face.a, face.b, face.c),
                    16,
                    rect.w - 220.0,
                ),
                rect.x + 30.0,
                rect.y + 18.0,
                if selected { ui_accent() } else { WHITE },
            );
            let surface_label = format!(
                "{}  light {}",
                col_material_label(face.material),
                face.light
            );
            let surface_w = ui_text_width(&surface_label, 14).min(180.0);
            ui_text_size(
                &app.ui_font,
                &ellipsize_width(&surface_label, 14, 180.0),
                rect.x + rect.w - surface_w - 14.0,
                rect.y + 18.0,
                14,
                ui_muted(),
            );
        }
        if col.mesh.faces.len() > visible {
            let track_x = list.x + list.w - 4.0;
            let track_h = list.h - 6.0;
            let track = Rect::new(track_x, list.y + 2.0, 3.0, track_h);
            if let Some(metrics) = scrollbar_metrics(
                track,
                visible as f32,
                col.mesh.faces.len() as f32,
                16.0,
                col.face_scroll,
            ) {
                let state = if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::ColFaces) {
                    ScrollbarVisualState::Dragging
                } else if scrollbar_hit_area(track).contains(mouse) {
                    ScrollbarVisualState::Hovered
                } else {
                    ScrollbarVisualState::Idle
                };
                draw_scrollbar(metrics, state);
            }
        }
    }

    // Surface inputs.
    if layout.material.is_some() {
        draw_col_material_dropdown(app);
        draw_input_box(app, InspectorField::CollisionFaceLight, "Light");
    }
    if let Some(rect) = layout.select_same_material {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.select,
            "Select all with selected material",
            false,
            false,
        );
    }
    if layout.prim_size.is_some() {
        if let Some(selected) = col.selected_primitive {
            match selected.kind {
                CollisionPrimitiveKind::Sphere => {
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeX, "Radius");
                }
                CollisionPrimitiveKind::Box | CollisionPrimitiveKind::Cuboid => {
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeX, "Size X");
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeY, "Size Y");
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeZ, "Size Z");
                }
                CollisionPrimitiveKind::Capsule => {
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeX, "Radius");
                    draw_input_box(app, InspectorField::CollisionPrimitiveSizeZ, "Length");
                }
            }
        }
    }
    if layout.prim_rotation.is_some() {
        draw_input_box(app, InspectorField::CollisionPrimitiveRotX, "Rot X");
        draw_input_box(app, InspectorField::CollisionPrimitiveRotY, "Rot Y");
        draw_input_box(app, InspectorField::CollisionPrimitiveRotZ, "Rot Z");
    }

    // Vertex inputs.
    if layout.vertex.is_some() {
        draw_input_box(app, InspectorField::CollisionVertexX, "Vertex X");
        draw_input_box(app, InspectorField::CollisionVertexY, "Vertex Y");
        draw_input_box(app, InspectorField::CollisionVertexZ, "Vertex Z");
    }

    // Mesh tools.
    if let Some(rect) = layout.delete_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.delete,
            match col.select_mode {
                EditingSelectMode::Vertex | EditingSelectMode::Edge | EditingSelectMode::Face => {
                    "Delete"
                }
            },
            false,
            true,
        );
    }
    if let Some(rect) = layout.make_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.duplicate,
            "Make Face",
            matches!(col_selected_vertex_set(col).len(), 3 | 4)
                || col_selected_edge_set(col).len() == 2,
            false,
        );
    }
    if let Some(rect) = layout.flip_face {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.rotate,
            "Flip Face",
            false,
            false,
        );
    }
    if let Some(rect) = layout.merge_distance {
        editing_action_button(
            &app.ui_font,
            rect,
            &app.icons.vertex,
            "Merge by Distance",
            false,
            false,
        );
    }
    if let Some(rect) = layout.optimize {
        text_button(&app.ui_font, rect, "Optimize", false);
    }
    if let Some(rect) = layout.cleanup {
        text_button(&app.ui_font, rect, "Cleanup", false);
    }
    if let Some(rect) = layout.validate {
        text_button(&app.ui_font, rect, "Validate", false);
    }
    end_ui_clip();

    // Panel scrollbar.
    let max_scroll = col_panel_max_scroll(&layout);
    if max_scroll > 0.0 {
        let track_x = layout.content.x + layout.content.w - 5.0;
        let track_y = layout.content.y + 2.0;
        let track_h = layout.content.h - 4.0;
        let track = Rect::new(track_x, track_y, 3.0, track_h);
        if let Some(metrics) = scrollbar_metrics(
            track,
            layout.content.h,
            layout.content_height,
            24.0,
            col.panel_scroll,
        ) {
            let state = if app.editing.scrollbar_drag == Some(EditingScrollbarDrag::ColPanel) {
                ScrollbarVisualState::Dragging
            } else if scrollbar_hit_area(track).contains(mouse) {
                ScrollbarVisualState::Hovered
            } else {
                ScrollbarVisualState::Idle
            };
            draw_scrollbar(metrics, state);
        }
    }

    // Pinned footer.
    draw_rrect(
        right.x + 1.0,
        layout.stage.y - 8.0,
        right.w - 2.0,
        1.0,
        0.5,
        ui_border(),
    );
    editing_action_button(
        &app.ui_font,
        layout.stage,
        &app.icons.save,
        if col.dirty {
            "Stage COL *"
        } else {
            "Stage COL"
        },
        col.dirty,
        false,
    );
    if !app.col_material_dropdown_open && layout.content.contains(mouse_position().into()) {
        draw_col_editor_tooltips(&app.ui_font, &layout);
    }
    // Draw the material dropdown's expanded list last so it overlays the buttons above.
    draw_col_material_dropdown_popup(app);
}
