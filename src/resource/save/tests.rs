use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_resource_root(name: &str) -> PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("eagle_editor_{name}_{}_{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("zones").join("test")).unwrap();
        fs::write(root.join("eagleZones.txt"), "test\n").unwrap();
        fs::write(
            root.join("zones").join("test").join("test.map"),
            "<map>\n</map>\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn scene_save_moves_definition_to_majority_zone_and_clears_previous_file() {
        let root = temp_resource_root("definition_majority");
        let zones = vec!["test".to_string(), "other".to_string()];
        let definition = Definition {
            id: "lamp".into(),
            zone: "test".into(),
            attrs: BTreeMap::from([
                ("id".into(), "lamp".into()),
                ("zone".into(), "test".into()),
                ("dff".into(), "lamp".into()),
            ]),
        };
        let definitions = HashMap::from([("lamp".into(), definition)]);
        let placements: Vec<_> = ["test", "other", "other"]
            .into_iter()
            .map(|zone| Placement {
                id: "lamp".into(),
                dff: "lamp".into(),
                zone: zone.into(),
                tag: "object".into(),
                attrs: BTreeMap::from([("id".into(), "lamp".into())]),
                pos: V3::default(),
                rot: V3::default(),
            })
            .collect();
        write_scene_files_data(
            &zones,
            &[],
            EagleZoneOffsets::default(),
            &placements,
            &definitions,
            &HashSet::new(),
            &[],
            &root,
        )
        .unwrap();
        let old = root.join("zones/test/test.definition");
        let new = root.join("zones/other/other.definition");
        assert!(!fs::read_to_string(&old).unwrap().contains("id=\"lamp\""));
        let text = fs::read_to_string(&new).unwrap();
        assert_eq!(text.matches("<definition ").count(), 1);
        assert!(text.contains("zone=\"other\""));
        let attrs = Regex::new(r#"([A-Za-z_][A-Za-z0-9_]*)="([^"]*)""#).unwrap();
        let loaded = parse_definitions(&root, &zones, &attrs);
        assert_eq!(loaded["lamp"].zone, "other");
        let states = vec![
            ElementState::default(),
            ElementState {
                deleted: true,
                hidden: false,
            },
            ElementState {
                deleted: true,
                hidden: false,
            },
        ];
        write_scene_files_data(
            &zones,
            &[],
            EagleZoneOffsets::default(),
            &placements,
            &loaded,
            &HashSet::new(),
            &states,
            &root,
        )
        .unwrap();
        assert!(fs::read_to_string(old).unwrap().contains("zone=\"test\""));
        assert!(!fs::read_to_string(new).unwrap().contains("id=\"lamp\""));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn standard_maps_save_separately_and_restore_deleted_only_wip() {
        use crate::resource::mta_maps::{MapDocument, map_zone, placements as map_placements};
        let root = temp_resource_root("standard_maps");
        let doc = MapDocument {
            path: "maps/main.map".into(),
            text:
                "<map><object id=\"lamp\" model=\"1337\" posX=\"1\"/><vehicle model=\"411\"/></map>"
                    .into(),
        };
        let placements = map_placements(&doc, &HashMap::new());
        let zones = vec!["test".to_string(), map_zone(&doc.path)];
        write_scene_files_data(
            &zones,
            std::slice::from_ref(&doc),
            EagleZoneOffsets::default(),
            &placements,
            &HashMap::new(),
            &HashSet::new(),
            &[],
            &root,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("eagleZones.txt")).unwrap(),
            "test\n"
        );
        assert!(root.join("maps/main.map").is_file());
        assert!(root.join("zones/test/test.map").is_file());
        let wip = wip_root_path(&root);
        write_scene_files_data(
            &[map_zone(&doc.path)],
            std::slice::from_ref(&doc),
            EagleZoneOffsets::default(),
            &placements,
            &HashMap::new(),
            &HashSet::new(),
            &[ElementState {
                deleted: true,
                hidden: false,
            }],
            &wip,
        )
        .unwrap();
        assert!(!wip.join("zones").exists());
        let attrs = Regex::new(r#"([A-Za-z_][A-Za-z0-9_]*)="([^"]*)""#).unwrap();
        let (loaded_zones, _, _, loaded, _, _, loaded_wip) =
            load_scene_source_with_source(&root, &attrs, LoadSceneSource::Saved);
        assert!(loaded_wip);
        assert_eq!(loaded_zones, vec![map_zone(&doc.path)]);
        assert!(loaded.is_empty());
        assert!(
            fs::read_to_string(wip.join(&doc.path))
                .unwrap()
                .contains("<vehicle")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn standard_map_save_as_keeps_meta_declarations_and_dimensions() {
        let root = temp_resource_root("standard_map_meta");
        let meta = "<meta><info type=\"map\" gamemodes=\"race\"/><map src=\"maps/main.map\" dimension=\"7\"/><script src=\"loader.lua\" type=\"server\"/></meta>";
        fs::write(root.join("meta.xml"), meta).unwrap();
        fs::write(
            root.join(crate::resource::mta_maps::REGISTRY),
            "[\"maps/main.map\"]",
        )
        .unwrap();
        update_save_as_meta_root(&root).unwrap();
        assert_eq!(fs::read_to_string(root.join("meta.xml")).unwrap(), meta);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unsaved_changes_prompt_requires_resource_save_for_pending_col_writes() {
        let dialog =
            unsaved_changes_dialog(ConfirmAction::Quit, UnsavedChangesDestination::Exit, true);

        assert_eq!(dialog.primary_label, "Save");
        assert_eq!(dialog.body, "Save the resource before exiting?");
        assert!(dialog.detail.contains("pending COL byte edits"));
        assert!(matches!(dialog.action, ConfirmAction::Quit));
    }

    #[test]
    fn unsaved_changes_prompt_keeps_wip_option_without_pending_col_writes() {
        let target = PathBuf::from("another-resource");
        let dialog = unsaved_changes_dialog(
            ConfirmAction::Load(target.clone()),
            UnsavedChangesDestination::LoadAnotherResource,
            false,
        );

        assert_eq!(dialog.primary_label, "Save WIP");
        assert_eq!(
            dialog.body,
            "Save a WIP snapshot before loading another resource?"
        );
        assert!(matches!(dialog.action, ConfirmAction::Load(path) if path == target));
    }

    #[test]
    fn img_write_refuses_an_entry_that_overflows_the_directory_size_field() {
        let root = temp_resource_root("img_entry_overflow");
        let path = root.join("imgs").join("txd.img");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // One sector past the 16-bit streaming-size field. Writing it used to
        // wrap the sector count, which silently truncated the asset on the next
        // read and dropped every texture past the wrap point.
        let oversized = vec![0u8; (u16::MAX as usize + 1) * 2048];

        let error = write_img_archive(&path, &[("world_lod.txd".to_string(), oversized)])
            .expect_err("an oversized entry must be refused");

        assert!(error.contains("world_lod.txd"), "{error}");
        assert!(!path.exists(), "the archive must not be written");
        let _ = fs::remove_dir_all(root);
    }

    fn empty_manual_save_snapshot(root: PathBuf) -> ManualSaveWriteSnapshot {
        ManualSaveWriteSnapshot {
            mode: ManualSaveMode::Resource,
            source_root: root,
            zones: vec!["test".to_string()],
            map_documents: Vec::new(),
            eagle_zone_offsets: EagleZoneOffsets::default(),
            placements: Vec::new(),
            definitions: HashMap::new(),
            readonly_definition_ids: HashSet::new(),
            element_states: Vec::new(),
            lights: Vec::new(),
            material_emitters: HashMap::new(),
            material_classes: TextureMaterialClasses::default(),
            safe_collisions: SafeCollisions::default(),
            shadow_casting: HashMap::new(),
            water_planes: Vec::new(),
            cull_zones: Vec::new(),
            race_loaded: false,
            race_tracks: Vec::new(),
            race_radar_path: String::new(),
            race_world_size: 6000.0,
            race_world_center_x: 0.0,
            race_world_center_y: 0.0,
            replacement_assets: BTreeMap::new(),
            asset_deletes: HashSet::new(),
            vertex_meshes: Vec::new(),
            col_writes: HashMap::new(),
        }
    }

    #[test]
    fn imported_level_asset_stages_definition_and_placement_in_real_zone_files() {
        let root = temp_resource_root("imported_level_asset");
        fs::write(
            root.join("zones/test/test.definition"),
            "<zoneDefinitions>\n</zoneDefinitions>\n",
        )
        .unwrap();
        let definition = Definition {
            id: "tower_asset".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("id".to_string(), "tower_asset".to_string()),
                ("dff".to_string(), "tower_model".to_string()),
                ("txd".to_string(), "tower_model".to_string()),
            ]),
        };
        let mut placement = Placement {
            id: definition.id.clone(),
            dff: "tower_model".to_string(),
            zone: definition.zone.clone(),
            tag: "object".to_string(),
            attrs: BTreeMap::new(),
            pos: V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            rot: V3::default(),
        };
        sync_placement_attrs(&mut placement);

        stage_imported_level_asset(&root, &definition, Some(&placement)).unwrap();

        let definitions = fs::read_to_string(root.join("zones/test/test.definition")).unwrap();
        assert!(definitions.contains("id=\"tower_asset\""));
        assert!(definitions.contains("dff=\"tower_model\""));
        assert!(definitions.contains("txd=\"tower_model\""));
        let map = fs::read_to_string(root.join("zones/test/test.map")).unwrap();
        assert!(map.contains("<object"));
        assert!(map.contains("id=\"tower_asset\""));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn picker_import_stages_definition_without_touching_map() {
        let root = temp_resource_root("picker_import_definition_only");
        fs::write(
            root.join("zones/test/test.definition"),
            "<zoneDefinitions>\n</zoneDefinitions>\n",
        )
        .unwrap();
        let map_path = root.join("zones/test/test.map");
        let original_map = fs::read(&map_path).unwrap();
        let definition = Definition {
            id: "picker_asset".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("id".to_string(), "picker_asset".to_string()),
                ("dff".to_string(), "picker_model".to_string()),
            ]),
        };

        stage_imported_level_asset(&root, &definition, None).unwrap();

        let definitions = fs::read_to_string(root.join("zones/test/test.definition")).unwrap();
        assert!(definitions.contains("id=\"picker_asset\""));
        assert_eq!(fs::read(map_path).unwrap(), original_map);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imported_hierarchical_dff_payload_stays_byte_exact() {
        let root = temp_resource_root("imported_hierarchy_exact");
        let original = include_bytes!("../../../assets/player_vehicle/player_1.dff");
        upsert_replacement_dff(&root, "player_1.dff", original).unwrap();
        let entries = replacement_archive_entries(&root).unwrap();
        let (_, staged) = entries
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("player_1.dff"))
            .unwrap();
        assert_eq!(staged.as_slice(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manual_save_worker_executes_off_the_calling_thread() {
        let root = temp_resource_root("async_manual_save");
        let caller = thread::current().id();
        let rx = spawn_manual_save_worker(empty_manual_save_snapshot(root.clone()));

        let result = loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                ManualSaveMessage::Progress(_) => continue,
                ManualSaveMessage::Finished(result) => break result,
            }
        };

        assert_ne!(result.worker_thread, caller);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(root.join(EAGLE_SCENE_FILE).is_file());
        assert!(
            read_eagle_scene_section(&root, SECTION_LIGHTS)
                .unwrap()
                .is_some()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manual_save_is_mutually_exclusive_with_other_save_writers() {
        assert_eq!(
            primary_save_writer_conflict(true, false, false),
            Some("manual save")
        );
        assert_eq!(
            primary_save_writer_conflict(false, true, false),
            Some("Editing IMG save")
        );
        assert_eq!(
            primary_save_writer_conflict(false, false, true),
            Some("autosave")
        );
        assert_eq!(primary_save_writer_conflict(false, false, false), None);
    }

    #[test]
    fn save_reconciliation_keeps_values_changed_after_capture() {
        let captured = HashMap::from([("saved".to_string(), 1u8), ("changed".to_string(), 1u8)]);
        let mut current = HashMap::from([
            ("saved".to_string(), 1u8),
            ("changed".to_string(), 2u8),
            ("new".to_string(), 3u8),
        ]);

        reconcile_hash_map(&mut current, &captured);

        assert!(!current.contains_key("saved"));
        assert_eq!(current.get("changed"), Some(&2));
        assert_eq!(current.get("new"), Some(&3));
    }

    #[test]
    fn resource_save_snapshot_does_not_mark_editing_deletions_persisted() {
        let previous_deleted = BTreeSet::from(["old.dff".to_string()]);
        let current_deleted =
            BTreeSet::from(["old.dff".to_string(), "newly_deleted.dff".to_string()]);
        let baseline = saved_editing_deleted_baseline(Some(&previous_deleted));

        assert_ne!(baseline, current_deleted);
        assert_eq!(baseline, previous_deleted);
    }

    #[test]
    fn scene_save_writes_eagle_zone_offsets_before_zone_names() {
        let root = temp_resource_root("zone_offsets");
        let zones = vec!["test".to_string(), "second".to_string()];
        let offsets = EagleZoneOffsets {
            offset: Some(V3 {
                x: 1.25,
                y: -2.0,
                z: 3.0,
            }),
            water_offset: Some(V3 {
                x: 4.0,
                y: 5.5,
                z: 6.0,
            }),
        };

        write_scene_files_data(
            &zones,
            &[],
            offsets,
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &[],
            &root,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(root.join("eagleZones.txt")).unwrap(),
            "#offset 1.25,-2,3\n#waterOffset 4,5.5,6\ntest\nsecond\n"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scene_save_rejects_zone_path_traversal_before_writing() {
        let root = temp_resource_root("zone_traversal");
        let escaped = root.join("escaped");
        let original_zone_list = fs::read_to_string(root.join("eagleZones.txt")).unwrap();

        let errors = write_scene_files_data(
            &["../escaped".to_string()],
            &[],
            EagleZoneOffsets::default(),
            &[],
            &HashMap::new(),
            &HashSet::new(),
            &[],
            &root,
        )
        .unwrap_err();

        assert!(errors.iter().any(|error| error.contains("unsafe zone")));
        assert!(!escaped.exists());
        assert_eq!(
            fs::read_to_string(root.join("eagleZones.txt")).unwrap(),
            original_zone_list
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scene_save_keeps_global_and_per_object_physics_in_separate_files() {
        let root = temp_resource_root("physics_scopes");
        let mut placement_attrs = BTreeMap::new();
        placement_attrs.insert("posX".to_string(), "1".to_string());
        placement_attrs.insert("posY".to_string(), "2".to_string());
        placement_attrs.insert("posZ".to_string(), "3".to_string());
        placement_attrs.insert("physicsRoot".to_string(), "1238".to_string());
        placement_attrs.insert("mass".to_string(), "25".to_string());
        placement_attrs.insert("elasticity".to_string(), "0.2".to_string());
        let placement = Placement {
            id: "physics_crate".to_string(),
            dff: "physics_crate".to_string(),
            zone: "test".to_string(),
            tag: "object".to_string(),
            attrs: placement_attrs,
            pos: V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            rot: V3::default(),
        };

        let mut definition_attrs = BTreeMap::new();
        definition_attrs.insert("dff".to_string(), "physics_crate".to_string());
        definition_attrs.insert("physicsRoot".to_string(), "1224".to_string());
        definition_attrs.insert("simulated".to_string(), "true".to_string());
        definition_attrs.insert("mass".to_string(), "100".to_string());
        definition_attrs.insert("airResistance".to_string(), "0.98".to_string());
        let definition = Definition {
            id: "physics_crate".to_string(),
            zone: "test".to_string(),
            attrs: definition_attrs,
        };
        let definitions = HashMap::from([("physics_crate".to_string(), definition)]);

        write_scene_files_data(
            &["test".to_string()],
            &[],
            EagleZoneOffsets::default(),
            &[placement],
            &definitions,
            &HashSet::new(),
            &[ElementState::default()],
            &root,
        )
        .unwrap();

        let map = fs::read_to_string(root.join("zones/test/test.map")).unwrap();
        assert!(map.contains("physicsRoot=\"1238\""));
        assert!(map.contains("mass=\"25\""));
        assert!(map.contains("elasticity=\"0.2\""));
        assert!(!map.contains("airResistance=\"0.98\""));

        let definitions = fs::read_to_string(root.join("zones/test/test.definition")).unwrap();
        assert!(definitions.contains("physicsRoot=\"1224\""));
        assert!(!definitions.contains("physicsRoot=\"1238\""));
        assert!(definitions.contains("simulated=\"true\""));
        assert!(definitions.contains("mass=\"100\""));
        assert!(definitions.contains("airResistance=\"0.98\""));
        assert!(!definitions.contains("elasticity=\"0.2\""));
        fs::remove_dir_all(root).unwrap();
    }

    fn test_col_bytes(payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"COL2");
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn validation_requires_exact_dff_bounds_in_col_header() {
        let dff_bounds = Bounds {
            min: vec3(-1.0, -2.0, -3.0),
            max: vec3(4.0, 5.0, 6.0),
        };
        let mut bytes = vec![0u8; 72];
        bytes[0..4].copy_from_slice(b"COL2");
        for (offset, value) in [
            (32usize, -1.0f32),
            (36, -2.0),
            (40, -3.0),
            (44, 4.0),
            (48, 5.0),
            (52, 6.0),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert!(col_header_matches_bounds(&bytes, dff_bounds));

        bytes[44..48].copy_from_slice(&10.0f32.to_le_bytes());
        assert!(!col_header_matches_bounds(&bytes, dff_bounds));
    }

    fn bounds_fix_test_context(
        root: &Path,
        definitions: Vec<Definition>,
    ) -> GeometryOptimizationContext {
        GeometryOptimizationContext {
            root: root.to_path_buf(),
            gta_sa_dir: root.join("gta"),
            loaded_definition_ids: definitions
                .iter()
                .map(|definition| definition.id.clone())
                .collect(),
            definitions,
            building_dffs: HashSet::new(),
            opaque_materials_by_dff: BTreeMap::new(),
            transparent_materials_by_dff: BTreeMap::new(),
        }
    }

    #[test]
    fn live_collision_refresh_uses_bounded_batches() {
        let total = LIVE_RESOURCE_REFRESH_BATCH_LIMIT + 17;
        let bounds = Bounds {
            min: vec3(-1.0, -1.0, -1.0),
            max: vec3(1.0, 1.0, 1.0),
        };
        let mut pending = (0..total)
            .map(|index| {
                (
                    format!("batch_{index}.col"),
                    CollisionMesh {
                        name: format!("batch_{index}"),
                        spheres: Vec::new(),
                        boxes: Vec::new(),
                        vertices: Vec::new(),
                        faces: Vec::new(),
                        bounds,
                        shadow_vertices: Vec::new(),
                        shadow_faces: Vec::new(),
                    },
                )
            })
            .collect::<Vec<_>>();
        let mut collisions = HashMap::new();

        let first_batch = refresh_collision_mesh_batch(&mut collisions, &mut pending);

        assert!(first_batch > 0);
        assert!(first_batch <= LIVE_RESOURCE_REFRESH_BATCH_LIMIT);
        assert!(!pending.is_empty());
        while !pending.is_empty() {
            let refreshed = refresh_collision_mesh_batch(&mut collisions, &mut pending);
            assert!(refreshed > 0);
            assert!(refreshed <= LIVE_RESOURCE_REFRESH_BATCH_LIMIT);
        }
        assert_eq!(collisions.len(), total);
    }

    #[test]
    fn object_bounds_fix_generates_and_assigns_missing_bounds_only_col() {
        let root = temp_resource_root("fix_missing_object_bounds");
        let raw = test_raw_dff_mesh();
        let dff = write_normalized_dff(&raw, "bounds_model").unwrap();
        upsert_replacement_assets(
            &wip_root_path(&root),
            &[("bounds_model.dff".to_string(), dff)],
        )
        .unwrap();
        let definition = Definition {
            id: "bounds_definition".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([("dff".to_string(), "bounds_model".to_string())]),
        };

        let result = run_object_bounds_fix(
            bounds_fix_test_context(&root, vec![definition]),
            HashSet::new(),
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.generated_cols, 1);
        assert_eq!(
            result.assignments,
            vec![("bounds_definition".to_string(), "bounds_model".to_string())]
        );
        let (_, col) = result
            .staged_assets
            .iter()
            .find(|(name, _)| name == "bounds_model.col")
            .unwrap();
        assert!(col_header_matches_bounds(
            col,
            bounds_from_vertices(&raw.vertices)
        ));
        let (_, mesh) = result
            .collision_meshes
            .iter()
            .find(|(name, _)| name == "bounds_model.col")
            .unwrap();
        assert!(mesh.faces.is_empty());
        assert!(mesh.boxes.is_empty());
        assert!(mesh.spheres.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn object_bounds_fix_unions_dff_and_existing_collision_geometry() {
        let root = temp_resource_root("fix_combined_object_bounds");
        let raw = test_raw_dff_mesh();
        let dff = write_normalized_dff(&raw, "combined_model").unwrap();
        let dff_bounds = bounds_from_vertices(&raw.vertices);
        let mut mesh = CollisionMesh {
            name: "combined_model".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: dff_bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        mesh.boxes.push(CollisionBox {
            min: V3 {
                x: -4.0,
                y: -3.0,
                z: -2.0,
            },
            max: V3 {
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
            surface: CollisionSurface {
                material: 0,
                flags: 0,
                brightness: 0,
                light: 0,
            },
        });
        let template = col_regeneration_template(&[], "combined_model.col");
        let mut col =
            write_col_mesh_from_template_with_bounds(&template, &mesh, Some(dff_bounds)).unwrap();
        set_col_model_names_from_entry(&mut col, "combined_model.col");
        upsert_replacement_assets(
            &wip_root_path(&root),
            &[
                ("combined_model.dff".to_string(), dff),
                ("combined_model.col".to_string(), col),
            ],
        )
        .unwrap();
        let definition = Definition {
            id: "combined_definition".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "combined_model".to_string()),
                ("col".to_string(), "combined_model".to_string()),
            ]),
        };

        let result = run_object_bounds_fix(
            bounds_fix_test_context(&root, vec![definition]),
            HashSet::new(),
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.repaired_cols, 1);
        let expected = union_bounds(
            dff_bounds,
            Bounds {
                min: vec3(-4.0, -3.0, -2.0),
                max: vec3(0.5, 0.5, 0.5),
            },
        );
        let (_, repaired) = result
            .staged_assets
            .iter()
            .find(|(name, _)| name == "combined_model.col")
            .unwrap();
        assert!(col_header_matches_bounds(repaired, expected));
        fs::remove_dir_all(root).unwrap();
    }

    fn test_raw_dff_mesh() -> RawMesh {
        RawMesh {
            vertices: vec![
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
            ],
            normals: vec![
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                };
                3
            ],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
            ],
            prelit_colors: vec![
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                };
                3
            ],
            material_textures: vec!["test_texture".to_string()],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            ..RawMesh::default()
        }
    }

    #[test]
    fn autosave_serializes_the_active_dirty_dff_snapshot() {
        let mut raw = test_raw_dff_mesh();
        raw.vertices[0].x = 37.5;
        let asset = AutosaveEditingAsset::Dff {
            name: "autosave_active.dff".to_string(),
            raw,
            boolean_box: None,
        };

        let (name, bytes) = serialize_autosave_editing_asset(asset).unwrap();
        let reparsed = parse_dff_mesh(&bytes);

        assert_eq!(name, "autosave_active.dff");
        assert!((reparsed.vertices[0].x - 37.5).abs() < 1.0e-6);
    }

    #[test]
    fn autosave_preserves_a_valid_single_frame_with_an_authored_name() {
        let mut raw = test_raw_dff_mesh();
        raw.frames = vec![RawMeshFrame {
            // DFF exporters commonly retain the authored object name instead
            // of renaming the only frame to match the output file stem.
            name: "logo_mesh".to_string(),
            parent: -1,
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
            pos: V3::default(),
        }];
        raw.components = vec![RawMeshComponent {
            name: "logo_mesh".to_string(),
            frame_index: Some(0),
            vertex_start: 0,
            vertex_end: raw.vertices.len(),
            tri_start: 0,
            tri_end: raw.triangles.len(),
            breakable: None,
        }];
        let asset = AutosaveEditingAsset::Dff {
            name: "logo.dff".to_string(),
            raw,
            boolean_box: None,
        };

        let (_, bytes) = serialize_autosave_editing_asset(asset).unwrap();
        let reparsed = parse_dff_mesh(&bytes);

        assert_eq!(reparsed.frames.len(), 1);
        assert_eq!(reparsed.frames[0].name, "logo_mesh");
        assert_eq!(reparsed.frames[0].parent, -1);
        assert_eq!(reparsed.components.len(), 1);
        assert_eq!(reparsed.components[0].frame_index, Some(0));
    }

    fn contains_dff_chunk(bytes: &[u8], target: u32) -> bool {
        fn scan(bytes: &[u8], start: usize, end: usize, target: u32) -> bool {
            let mut o = start;
            while o + 12 <= end {
                let id = rd32(bytes, o);
                let size = rd32(bytes, o + 4) as usize;
                let cs = o + 12;
                let ce = cs.saturating_add(size);
                if ce > end || ce > bytes.len() {
                    return false;
                }
                if id == target || scan(bytes, cs, ce, target) {
                    return true;
                }
                o = ce;
            }
            false
        }
        scan(bytes, 0, dff_chunk_len(bytes), target)
    }

    fn remove_dff_chunk(bytes: &[u8], target: u32) -> Vec<u8> {
        fn rebuild(bytes: &[u8], start: usize, end: usize, target: u32) -> Option<Vec<u8>> {
            let mut o = start;
            let mut out = Vec::with_capacity(end.saturating_sub(start));
            let mut changed = false;
            while o + 12 <= end {
                let id = rd32(bytes, o);
                let size = rd32(bytes, o + 4) as usize;
                let version = rd32(bytes, o + 8);
                let cs = o + 12;
                let ce = cs.saturating_add(size);
                if ce > end || ce > bytes.len() {
                    return None;
                }
                if id == target {
                    changed = true;
                } else if let Some(payload) = rebuild(bytes, cs, ce, target) {
                    out.extend_from_slice(&id.to_le_bytes());
                    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                    out.extend_from_slice(&version.to_le_bytes());
                    out.extend_from_slice(&payload);
                    changed = true;
                } else {
                    out.extend_from_slice(&bytes[o..ce]);
                }
                o = ce;
            }
            if o != end {
                return None;
            }
            changed.then_some(out)
        }
        let len = dff_chunk_len(bytes);
        let mut out = rebuild(bytes, 0, len, target).unwrap_or_else(|| bytes[..len].to_vec());
        if len < bytes.len() {
            out.extend_from_slice(&bytes[len..]);
        }
        out
    }

    fn remove_day_prelight_stream(bytes: &[u8]) -> Vec<u8> {
        fn rebuild(bytes: &[u8], start: usize, end: usize) -> Option<Vec<u8>> {
            let mut o = start;
            let mut out = Vec::with_capacity(end.saturating_sub(start));
            let mut changed = false;
            while o + 12 <= end {
                let id = rd32(bytes, o);
                let size = rd32(bytes, o + 4) as usize;
                let version = rd32(bytes, o + 8);
                let cs = o + 12;
                let ce = cs.saturating_add(size);
                if ce > end || ce > bytes.len() {
                    return None;
                }
                if id == 0x01 && size >= 16 {
                    let flags = rd32(bytes, cs);
                    let vert_count = rd32(bytes, cs + 8) as usize;
                    let colors_start = cs + 16;
                    let colors_end = colors_start.saturating_add(vert_count * 4);
                    if flags & 0x08 != 0 && colors_end <= ce {
                        let mut payload = bytes[cs..ce].to_vec();
                        payload[0..4].copy_from_slice(&(flags & !0x08).to_le_bytes());
                        payload.drain(16..16 + vert_count * 4);
                        out.extend_from_slice(&id.to_le_bytes());
                        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                        out.extend_from_slice(&version.to_le_bytes());
                        out.extend_from_slice(&payload);
                        changed = true;
                    } else {
                        out.extend_from_slice(&bytes[o..ce]);
                    }
                } else if let Some(payload) = rebuild(bytes, cs, ce) {
                    out.extend_from_slice(&id.to_le_bytes());
                    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                    out.extend_from_slice(&version.to_le_bytes());
                    out.extend_from_slice(&payload);
                    changed = true;
                } else {
                    out.extend_from_slice(&bytes[o..ce]);
                }
                o = ce;
            }
            if o != end {
                return None;
            }
            changed.then_some(out)
        }
        let len = dff_chunk_len(bytes);
        let mut out = rebuild(bytes, 0, len).unwrap_or_else(|| bytes[..len].to_vec());
        if len < bytes.len() {
            out.extend_from_slice(&bytes[len..]);
        }
        out
    }

    fn append_geometry_extension_chunk(bytes: &[u8], plugin: &[u8]) -> Vec<u8> {
        fn rebuild(
            bytes: &[u8],
            start: usize,
            end: usize,
            parent: u32,
            plugin: &[u8],
        ) -> Option<Vec<u8>> {
            let mut o = start;
            let mut out = Vec::with_capacity(end.saturating_sub(start) + plugin.len());
            let mut changed = false;
            while o + 12 <= end {
                let id = rd32(bytes, o);
                let size = rd32(bytes, o + 4) as usize;
                let version = rd32(bytes, o + 8);
                let cs = o + 12;
                let ce = cs.saturating_add(size);
                if ce > end || ce > bytes.len() {
                    return None;
                }
                if id == 0x03 && parent == 0x0f {
                    let mut payload = bytes[cs..ce].to_vec();
                    payload.extend_from_slice(plugin);
                    out.extend_from_slice(&id.to_le_bytes());
                    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                    out.extend_from_slice(&version.to_le_bytes());
                    out.extend_from_slice(&payload);
                    changed = true;
                } else if matches!(id, 0x10 | 0x0e | 0x1a | 0x0f | 0x08 | 0x07 | 0x06 | 0x14)
                    && let Some(payload) = rebuild(bytes, cs, ce, id, plugin)
                {
                    out.extend_from_slice(&id.to_le_bytes());
                    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                    out.extend_from_slice(&version.to_le_bytes());
                    out.extend_from_slice(&payload);
                    changed = true;
                } else {
                    out.extend_from_slice(&bytes[o..ce]);
                }
                o = ce;
            }
            if o != end {
                return None;
            }
            changed.then_some(out)
        }

        let len = dff_chunk_len(bytes);
        let mut out = rebuild(bytes, 0, len, 0, plugin).unwrap_or_else(|| bytes[..len].to_vec());
        out.extend_from_slice(&bytes[len..]);
        out
    }

    fn dff_chunk_payloads(bytes: &[u8], target: u32) -> Vec<Vec<u8>> {
        fn scan(bytes: &[u8], start: usize, end: usize, target: u32, out: &mut Vec<Vec<u8>>) {
            let mut o = start;
            while o + 12 <= end {
                let id = rd32(bytes, o);
                let size = rd32(bytes, o + 4) as usize;
                let cs = o + 12;
                let ce = cs.saturating_add(size);
                if ce > end || ce > bytes.len() {
                    return;
                }
                if id == target {
                    out.push(bytes[cs..ce].to_vec());
                } else if matches!(
                    id,
                    0x10 | 0x0e | 0x1a | 0x0f | 0x08 | 0x07 | 0x06 | 0x14 | 0x03
                ) {
                    scan(bytes, cs, ce, target, out);
                }
                o = ce;
            }
        }
        let mut out = Vec::new();
        scan(bytes, 0, dff_chunk_len(bytes), target, &mut out);
        out
    }

    #[test]
    fn autosave_restore_only_when_autosave_is_newer() {
        let root = temp_resource_root("autosave_newer");
        assert!(!autosave_is_newer_than_saved(&root));

        let autosave_root = autosave_root_path(&root);
        fs::create_dir_all(autosave_root.join("zones").join("test")).unwrap();
        fs::write(autosave_root.join("eagleZones.txt"), "test\n").unwrap();
        fs::write(
            autosave_root.join("zones").join("test").join("test.map"),
            "<map>\n</map>\n",
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap();
        fs::write(
            autosave_meta_path(&root),
            format!("unix_millis={}\n", now.as_millis()),
        )
        .unwrap();
        assert!(autosave_is_newer_than_saved(&root));

        std::thread::sleep(Duration::from_millis(1200));
        fs::write(root.join("Light_List.xml"), "<lights />\n").unwrap();
        assert!(!autosave_is_newer_than_saved(&root));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn successful_resource_save_invalidates_the_autosave_commit_marker() {
        let root = temp_resource_root("autosave_invalidated_by_save");
        let autosave_root = autosave_root_path(&root);
        fs::create_dir_all(autosave_root.join("zones").join("test")).unwrap();
        fs::write(autosave_root.join("eagleZones.txt"), "test\n").unwrap();
        fs::write(
            autosave_root.join("zones").join("test").join("test.map"),
            "<map>\n</map>\n",
        )
        .unwrap();
        fs::write(autosave_meta_path(&root), "unix_millis=9999999999999\n").unwrap();

        assert!(autosave_is_newer_than_saved(&root));
        assert!(invalidate_autosave_after_resource_save(&root).unwrap());
        assert!(!autosave_is_newer_than_saved(&root));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn incomplete_autosave_without_commit_marker_is_not_restorable() {
        let root = temp_resource_root("autosave_incomplete");
        let autosave_root = autosave_root_path(&root);
        fs::create_dir_all(autosave_root.join("zones").join("test")).unwrap();
        fs::write(autosave_root.join("eagleZones.txt"), "test\n").unwrap();
        fs::write(
            autosave_root.join("zones").join("test").join("test.map"),
            "<map>\n</map>\n",
        )
        .unwrap();

        assert!(!autosave_meta_path(&root).exists());
        assert!(!autosave_is_newer_than_saved(&root));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn autosave_cleanup_removes_only_the_autosave_directory() {
        let root = temp_resource_root("autosave_cleanup");
        let autosave_root = autosave_root_path(&root);
        fs::create_dir_all(autosave_root.join("zones").join("test")).unwrap();
        fs::write(autosave_root.join("autosave.txt"), "snapshot\n").unwrap();
        let saved_map = root.join("zones").join("test").join("test.map");

        assert_eq!(cleanup_autosaves(&root), Ok(true));
        assert!(!root.join(".eagle_autosave").exists());
        assert!(saved_map.is_file());
        assert_eq!(cleanup_autosaves(&root), Ok(false));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn definition_asset_names_are_canonicalized_to_real_asset_case() {
        let mut index = AssetCaseIndex::default();
        index.add_file_name("com_landnew25.dff");
        index.add_file_name("com_landnew25.col");
        index.add_file_name("lcsageneric.txd");

        let def = Definition {
            id: "Com_Landnew25".to_string(),
            zone: "comnbtm".to_string(),
            attrs: BTreeMap::from([("txd".to_string(), "LCSAgeneric".to_string())]),
        };
        let mut attrs = def.attrs.clone();

        canonicalize_definition_asset_attrs(&def, &mut attrs, &index);

        assert_eq!(attrs.get("dff"), None);
        assert_eq!(attrs.get("col").map(String::as_str), Some("com_landnew25"));
        assert_eq!(attrs.get("txd").map(String::as_str), Some("lcsageneric"));
    }

    #[test]
    fn definition_dff_override_is_preserved_when_different_from_id() {
        let mut index = AssetCaseIndex::default();
        index.add_file_name("custom_mesh.dff");

        let def = Definition {
            id: "building_a".to_string(),
            zone: "comnbtm".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "custom_mesh".to_string()),
                ("nativeModel".to_string(), "1352".to_string()),
            ]),
        };
        let mut attrs = def.attrs.clone();

        canonicalize_definition_asset_attrs(&def, &mut attrs, &index);

        assert_eq!(attrs.get("dff").map(String::as_str), Some("custom_mesh"));
        assert_eq!(attrs.get("nativeModel").map(String::as_str), Some("1352"));
    }

    #[test]
    fn replacement_archive_entry_can_be_renamed() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_replacement_rename_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let img_path = img_dir.join(REPLACEMENT_IMG);
        write_img_archive(
            &img_path,
            &[
                ("old_model.dff".to_string(), vec![1, 2, 3, 4]),
                ("other_model.col".to_string(), vec![5, 6, 7, 8]),
            ],
        )
        .unwrap();

        assert!(rename_replacement_archive_entry(&root, "old_model.dff", "new_model.dff").unwrap());

        let names: Vec<String> = parse_img(&img_path)
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(names, vec!["new_model.dff", "other_model.col"]);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_col_replacement_is_pending() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_replacement_pending_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let col_bytes = test_col_bytes(b"COL replacement bytes");
        upsert_replacement_asset(&root, "example.col", &col_bytes).unwrap();

        let entries = pending_replacement_entries_for_root(&root).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "example.col");
        assert_eq!(entries[0].1, col_bytes);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn replacement_promotion_moves_live_and_wip_entries_then_clears_staging_only() {
        let root = temp_resource_root("replacement_promotion_cleanup");
        let wip_root = wip_root_path(&root);
        let live_staging = root.join("imgs").join(REPLACEMENT_IMG);
        let wip_staging = wip_root.join("imgs").join(REPLACEMENT_IMG);
        let live_backup = root
            .join("imgs")
            .join(format!("{REPLACEMENT_IMG}.eagle_backup_1"));
        let wip_backup = wip_root
            .join("imgs")
            .join(format!("{REPLACEMENT_IMG}.eagle_backup_2"));
        fs::create_dir_all(live_staging.parent().unwrap()).unwrap();
        fs::create_dir_all(wip_staging.parent().unwrap()).unwrap();
        write_img_archive(
            &live_staging,
            &[("live.col".to_string(), test_col_bytes(b"live replacement"))],
        )
        .unwrap();
        write_img_archive(
            &wip_staging,
            &[("wip.col".to_string(), test_col_bytes(b"wip replacement"))],
        )
        .unwrap();
        fs::write(&live_backup, b"live backup").unwrap();
        fs::write(&wip_backup, b"wip backup").unwrap();

        assert_eq!(
            promote_wip_replacement_assets_from_roots(&root, &root).unwrap(),
            2
        );

        let names = parse_img(&root.join("imgs/col.img"))
            .into_iter()
            .map(|entry| entry.name)
            .collect::<BTreeSet<_>>();
        assert_eq!(
            names,
            BTreeSet::from(["live.col".to_string(), "wip.col".to_string()])
        );
        assert!(!live_staging.exists());
        assert!(!wip_staging.exists());
        assert_eq!(fs::read(live_backup).unwrap(), b"live backup");
        assert_eq!(fs::read(wip_backup).unwrap(), b"wip backup");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replacement_promotion_clears_an_empty_staging_archive() {
        let root = temp_resource_root("empty_replacement_cleanup");
        let staging = root.join("imgs").join(REPLACEMENT_IMG);
        fs::create_dir_all(staging.parent().unwrap()).unwrap();
        write_img_archive(&staging, &[]).unwrap();

        assert_eq!(
            merge_replacement_entries_into_root(&root, &root, Vec::new()).unwrap(),
            0
        );
        assert!(!staging.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dedicated_dff_archive_names_accept_plain_and_numbered_variants() {
        for asset in ["dff", "txd"] {
            for suffix in ["", "1", "_1", "27", "_27"] {
                let stem = format!("{asset}{suffix}");
                assert!(is_numbered_asset_archive_stem(&stem, asset), "{stem}");
            }
        }
        for stem in ["dff_", "dff_level", "my_dff", "blender_dff", "dff1_extra"] {
            assert!(!is_numbered_asset_archive_stem(stem, "dff"), "{stem}");
        }
    }

    #[test]
    fn new_imports_choose_existing_numbered_dff_and_txd_archives() {
        let root = temp_resource_root("numbered_import_archives");
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let dff_img = img_dir.join("dff_2.img");
        let txd_img = img_dir.join("txd2.img");
        write_img_archive(&dff_img, &[]).unwrap();
        write_img_archive(&txd_img, &[]).unwrap();

        let destinations = ReplacementDestinationIndex::build(&root);
        assert_eq!(destinations.archive_path("new_model.dff").unwrap(), dff_img);
        assert_eq!(destinations.archive_path("new_model.txd").unwrap(), txd_img);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn col_replacement_overwrites_existing_col_archive_entry() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_col_merge_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let col_img = img_dir.join("col.img");
        write_img_archive(
            &col_img,
            &[("example.col".to_string(), test_col_bytes(b"old col bytes"))],
        )
        .unwrap();
        let new_col_bytes = test_col_bytes(b"new col bytes");

        let destinations = ReplacementDestinationIndex::build(&root);
        assert_eq!(destinations.archive_path("example.col").unwrap(), col_img);
        assert_eq!(
            upsert_img_archive_entries_owned(
                &col_img,
                vec![("example.col".to_string(), new_col_bytes.clone())],
                true,
            )
            .unwrap(),
            1
        );

        let entry = parse_img(&col_img)
            .into_iter()
            .find(|entry| entry.name == "example.col")
            .unwrap();
        let mut bytes = read_img_entry(&entry);
        bytes.truncate(new_col_bytes.len());
        assert_eq!(bytes, new_col_bytes);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_preserves_valid_normals_in_building_dffs() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_building_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let dff_bytes = write_normalized_dff(&test_raw_dff_mesh(), "building").unwrap();
        assert!(dff_has_geometry_normals(&dff_bytes));
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("building.dff".to_string(), dff_bytes)]).unwrap();

        let result = repair_dffs_in_root_with_buildings(
            &root,
            HashSet::from([asset_key("building.dff", ".dff")]),
        );

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.repaired, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "building.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        assert!(dff_has_geometry_normals(&repaired));
        assert!(contains_dff_chunk(&repaired, 0x050e));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn validation_dff_repair_sanitizes_unambiguous_txd_texture_mismatch() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_dff_texture_name_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.material_textures = vec!["new road".to_string()];
        let dff_bytes = write_normalized_dff(&raw, "starisland_road1").unwrap();
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("starisland_road1.dff".to_string(), dff_bytes)]).unwrap();

        let texture_context = DffTextureSanitizeContext {
            scopes_by_dff: HashMap::from([(
                "starisland_road1.dff".to_string(),
                BTreeSet::from(["starroad.txd".to_string()]),
            )]),
            textures_by_txd: HashMap::from([(
                "starroad.txd".to_string(),
                HashSet::from(["new_road".to_string()]),
            )]),
        };
        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            texture_context,
            DffRepairScope {
                dff_issues: false,
                prelighting: false,
                texture_names: true,
            },
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.sanitized_texture_names, 1);
        assert_eq!(result.sanitized_texture_references, 1);
        assert!(result.repaired_entries.iter().any(|line| {
            line.contains("starisland_road1.dff") && line.contains("new road -> new_road")
        }));
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "starisland_road1.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        assert_eq!(
            parse_dff_mesh(&repaired).material_textures,
            vec!["new_road".to_string()]
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dff_repair_scope_can_skip_texture_name_changes() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_dff_issue_only_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.material_textures = vec!["new road".to_string()];
        let dff_img = img_dir.join("dff.img");
        write_img_archive(
            &dff_img,
            &[(
                "starisland_road1.dff".to_string(),
                write_normalized_dff(&raw, "starisland_road1").unwrap(),
            )],
        )
        .unwrap();
        let texture_context = DffTextureSanitizeContext {
            scopes_by_dff: HashMap::from([(
                "starisland_road1.dff".to_string(),
                BTreeSet::from(["starroad.txd".to_string()]),
            )]),
            textures_by_txd: HashMap::from([(
                "starroad.txd".to_string(),
                HashSet::from(["new_road".to_string()]),
            )]),
        };

        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            texture_context,
            DffRepairScope {
                dff_issues: true,
                prelighting: false,
                texture_names: false,
            },
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.sanitized_texture_names, 0);
        assert_eq!(result.sanitized_texture_references, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "starisland_road1.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        assert_eq!(
            parse_dff_mesh(&repaired).material_textures,
            vec!["new road".to_string()]
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dff_texture_name_repair_skips_ambiguous_shared_txd_scopes() {
        let mut raw = test_raw_dff_mesh();
        raw.material_textures = vec!["new road".to_string()];
        let dff = write_normalized_dff(&raw, "shared_road").unwrap();
        let context = DffTextureSanitizeContext {
            scopes_by_dff: HashMap::from([(
                "shared_road.dff".to_string(),
                BTreeSet::from(["starroad.txd".to_string(), "legacyroad.txd".to_string()]),
            )]),
            textures_by_txd: HashMap::from([
                (
                    "starroad.txd".to_string(),
                    HashSet::from(["new_road".to_string()]),
                ),
                (
                    "legacyroad.txd".to_string(),
                    HashSet::from(["new road".to_string()]),
                ),
            ]),
        };

        let repaired = sanitize_dff_texture_references("shared_road.dff", &dff, &context).unwrap();

        assert!(repaired.is_none());
    }

    #[test]
    fn repair_fills_missing_night_prelight_stream() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_missing_night_prelight_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.prelit_colors = vec![
            V3 {
                x: 0.2,
                y: 0.4,
                z: 0.6,
            };
            3
        ];
        let dff_bytes = remove_dff_chunk(
            &write_normalized_dff(&raw, "day_only").unwrap(),
            0x0253_f2f9,
        );
        assert!(!contains_dff_chunk(&dff_bytes, 0x0253_f2f9));
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("day_only.dff".to_string(), dff_bytes)]).unwrap();

        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            DffTextureSanitizeContext::default(),
            DffRepairScope {
                dff_issues: false,
                prelighting: true,
                texture_names: false,
            },
        );

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.prelighting_fixed, 1);
        assert_eq!(result.normalized, 0);
        assert!(
            result
                .repaired_entries
                .iter()
                .any(|line| line.contains("day_only.dff")
                    && line.contains("filled missing day/night prelight stream"))
        );
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "day_only.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        let reparsed = parse_dff_mesh(&repaired);
        assert!(contains_dff_chunk(&repaired, 0x0253_f2f9));
        assert_eq!(reparsed.prelit_colors, reparsed.night_prelit_colors);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn surgical_prelight_repair_preserves_2dfx_and_unknown_plugins_byte_exactly() {
        let mut raw = test_raw_dff_mesh();
        raw.effects_2dfx.push(Dff2dEffect {
            position: V3 {
                x: 12.5,
                y: -3.25,
                z: 8.0,
            },
            effect_id: 0,
            payload: (0..80).map(|value| value as u8).collect(),
        });
        let unknown_id = 0x0bad_c0de;
        let unknown_payload = b"vice-city-extension-must-survive".to_vec();
        let with_unknown = append_geometry_extension_chunk(
            &write_normalized_dff(&raw, "vc_effects").unwrap(),
            &rw_chunk(unknown_id, unknown_payload.clone()),
        );
        let day_only = remove_dff_chunk(&with_unknown, 0x0253_f2f9);
        let effects_before = dff_chunk_payloads(&day_only, 0x0253_f2f8);
        let unknown_before = dff_chunk_payloads(&day_only, unknown_id);

        let repaired = repair_dff_missing_prelight_streams(&day_only)
            .unwrap()
            .expect("missing night stream should be inserted");

        assert_eq!(dff_chunk_payloads(&repaired, 0x0253_f2f8), effects_before);
        assert_eq!(dff_chunk_payloads(&repaired, unknown_id), unknown_before);
        assert_eq!(unknown_before, vec![unknown_payload]);
        assert!(contains_dff_chunk(&repaired, 0x0253_f2f9));
        assert!(parse_dff_mesh(&repaired).effects_2dfx == parse_dff_mesh(&day_only).effects_2dfx);
        let (invalid, issues) = dff_geometry_issue_summary(&repaired);
        assert!(!invalid, "{issues:?}");
    }

    #[test]
    fn normalized_structure_repair_refuses_to_discard_unknown_vc_plugins() {
        let unknown_id = 0x0bad_c0de;
        let with_unknown = append_geometry_extension_chunk(
            &write_normalized_dff(&test_raw_dff_mesh(), "vc_unknown").unwrap(),
            &rw_chunk(unknown_id, b"opaque-vc-data".to_vec()),
        );
        let missing_bin_mesh = remove_dff_chunk(&with_unknown, 0x050e);
        let (invalid, issues) = dff_geometry_issue_summary(&missing_bin_mesh);
        assert!(invalid);
        assert!(
            issues
                .iter()
                .any(|issue| issue == "missing bin mesh plugin")
        );

        let err = normalize_dff_entry("vc_unknown.dff", &missing_bin_mesh, true).unwrap_err();

        assert!(err.contains("would discard VC/RenderWare data"), "{err}");
        assert!(err.contains("0x0badc0de"), "{err}");
    }

    #[test]
    fn normalized_structure_repair_round_trips_supported_2dfx() {
        let mut raw = test_raw_dff_mesh();
        raw.effects_2dfx.push(Dff2dEffect {
            position: V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            effect_id: 7,
            payload: vec![0xde, 0xad, 0xbe, 0xef],
        });
        let source = remove_dff_chunk(
            &write_normalized_dff(&raw, "supported_2dfx").unwrap(),
            0x050e,
        );

        let repaired = normalize_dff_entry("supported_2dfx.dff", &source, true).unwrap();

        assert!(parse_dff_mesh(&repaired).effects_2dfx == parse_dff_mesh(&source).effects_2dfx);
        let (invalid, issues) = dff_geometry_issue_summary(&repaired);
        assert!(!invalid, "{issues:?}");
    }

    /// Read-only integration audit for a real Vice City DFF archive.
    ///
    /// Run with:
    /// `EAGLE_VC_DFF_IMG=/path/to/dff.img cargo test vc_archive_dff_repair_audit -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn vc_archive_dff_repair_audit() {
        let path = PathBuf::from(
            std::env::var("EAGLE_VC_DFF_IMG").expect("EAGLE_VC_DFF_IMG must name a VC IMG"),
        );
        let entries = parse_img(&path);
        assert!(!entries.is_empty(), "{} has no IMG entries", path.display());
        let preserved_plugin_ids = [
            0x0105,
            0x0110,
            0x011e,
            0x0120,
            0x0135,
            0x0253_f2f6,
            0x0253_f2f8,
            0x0253_f2fc,
            0x0253_f2fd,
            0x0253_f2fe,
            0x001f,
        ];
        let mut scanned = 0usize;
        let mut prelight_candidates = 0usize;
        let mut structural_errors = Vec::new();
        for entry in entries
            .iter()
            .filter(|entry| entry.name.to_ascii_lowercase().ends_with(".dff"))
        {
            scanned += 1;
            let mut bytes = read_img_entry(entry);
            bytes.truncate(dff_chunk_len(&bytes));
            let (invalid, issues) = dff_geometry_issue_summary(&bytes);
            if invalid {
                structural_errors.push(format!("{}: {}", entry.name, issues.join(", ")));
            }
            if let Some(repaired) = repair_dff_missing_prelight_streams(&bytes)
                .unwrap_or_else(|err| panic!("{} failed prelight dry-run: {err}", entry.name))
            {
                prelight_candidates += 1;
                for id in preserved_plugin_ids {
                    assert_eq!(
                        dff_chunk_payloads(&repaired, id),
                        dff_chunk_payloads(&bytes, id),
                        "{} changed plugin 0x{id:08x}",
                        entry.name
                    );
                }
                let (invalid, issues) = dff_geometry_issue_summary(&repaired);
                assert!(!invalid, "{} after prelight repair: {issues:?}", entry.name);
            }
        }
        assert!(
            structural_errors.is_empty(),
            "VC structural errors:\n{}",
            structural_errors.join("\n")
        );
        eprintln!(
            "VC DFF audit: scanned {scanned}, structurally valid {scanned}, prelight repair candidates {prelight_candidates}, preserved all inventoried FX/plugin payloads"
        );
    }

    /// Full background-repair integration pass against a temporary copy of a
    /// real VC archive. The source archive is never modified.
    #[test]
    #[ignore]
    fn vc_archive_full_repair_copy_audit() {
        let source = PathBuf::from(
            std::env::var("EAGLE_VC_DFF_IMG").expect("EAGLE_VC_DFF_IMG must name a VC IMG"),
        );
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_vc_full_dff_audit_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let imgs = root.join("imgs");
        fs::create_dir_all(&imgs).unwrap();
        let target = imgs.join("dff.img");
        fs::copy(&source, &target).unwrap();

        let source_entries = parse_img(&source)
            .into_iter()
            .filter(|entry| entry.name.to_ascii_lowercase().ends_with(".dff"))
            .map(|entry| (lower(&entry.name), entry))
            .collect::<HashMap<_, _>>();
        let expected_prelight_repairs = source_entries
            .values()
            .filter(|entry| {
                let mut bytes = read_img_entry(entry);
                bytes.truncate(dff_chunk_len(&bytes));
                repair_dff_missing_prelight_streams(&bytes)
                    .expect("source prelight audit should parse")
                    .is_some()
            })
            .count();
        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            DffTextureSanitizeContext::default(),
            DffRepairScope {
                dff_issues: true,
                prelighting: true,
                texture_names: false,
            },
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.scanned, source_entries.len());
        assert_eq!(result.prelighting_fixed, expected_prelight_repairs);
        assert_eq!(result.normalized, 0);

        let preserved_plugin_ids = [
            0x001f,
            0x0105,
            0x0110,
            0x011e,
            0x0120,
            0x0135,
            0x050e,
            0x0253_f2f6,
            0x0253_f2f8,
            0x0253_f2fc,
            0x0253_f2fd,
            0x0253_f2fe,
        ];
        for repaired_entry in parse_img(&target)
            .into_iter()
            .filter(|entry| entry.name.to_ascii_lowercase().ends_with(".dff"))
        {
            let source_entry = &source_entries[&lower(&repaired_entry.name)];
            let mut before = read_img_entry(source_entry);
            before.truncate(dff_chunk_len(&before));
            let mut after = read_img_entry(&repaired_entry);
            after.truncate(dff_chunk_len(&after));
            for id in preserved_plugin_ids {
                let mut remaining = dff_chunk_payloads(&after, id);
                for payload in dff_chunk_payloads(&before, id) {
                    let Some(index) = remaining.iter().position(|candidate| *candidate == payload)
                    else {
                        panic!("{} lost or changed plugin 0x{id:08x}", repaired_entry.name);
                    };
                    remaining.remove(index);
                }
            }
        }
        eprintln!(
            "VC full repair copy: scanned {}, repaired {}, prelight {}, bounds {}, UV pipeline {}, normalized {}; all original FX/plugin payloads survived",
            result.scanned,
            result.repaired,
            result.prelighting_fixed,
            result.bounds_fixed,
            result.uv_anim_pipeline_fixed,
            result.normalized
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn repair_matches_prelight_ranges_before_normal_seams_are_preserved() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_prelight_before_weld_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.vertices.push(raw.vertices[0]);
        raw.normals.push(V3 {
            x: 0.01,
            y: 0.0,
            z: 0.99995,
        });
        raw.uvs.push(raw.uvs[0]);
        raw.prelit_colors.push(raw.prelit_colors[0]);
        raw.triangles.push(Tri {
            a: 3,
            b: 2,
            c: 1,
            material: 0,
        });
        let day_only = remove_dff_chunk(
            &write_normalized_dff(&raw, "duplicate_vertices").unwrap(),
            0x0253_f2f9,
        );
        assert_eq!(
            parse_dff_mesh_preserving_topology(&day_only).vertices.len(),
            4
        );
        // Coincident positions with different authored normals form a real
        // shading seam and are intentionally not welded by the editor parser.
        assert_eq!(parse_dff_mesh(&day_only).vertices.len(), 4);
        let dff_img = img_dir.join("dff.img");
        write_img_archive(
            &dff_img,
            &[("duplicate_vertices.dff".to_string(), day_only)],
        )
        .unwrap();

        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            DffTextureSanitizeContext::default(),
            DffRepairScope {
                dff_issues: false,
                prelighting: true,
                texture_names: false,
            },
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.prelighting_fixed, 1);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "duplicate_vertices.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        let reparsed = parse_dff_mesh(&repaired);
        assert!(contains_dff_chunk(&repaired, 0x0253_f2f9));
        assert_eq!(reparsed.prelit_colors, reparsed.night_prelit_colors);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dff_repair_scope_can_skip_missing_prelighting() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_skip_missing_prelighting_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let day_only = remove_dff_chunk(
            &write_normalized_dff(&test_raw_dff_mesh(), "day_only").unwrap(),
            0x0253_f2f9,
        );
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("day_only.dff".to_string(), day_only)]).unwrap();

        let result = repair_dffs_in_root_with_context(
            &root,
            HashSet::new(),
            DffTextureSanitizeContext::default(),
            DffRepairScope {
                dff_issues: false,
                prelighting: false,
                texture_names: true,
            },
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.prelighting_fixed, 0);
        assert_eq!(result.repaired, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "day_only.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        assert!(!contains_dff_chunk(&repaired, 0x0253_f2f9));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_fills_missing_day_prelight_stream_from_night() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_missing_day_prelight_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.prelit_colors = vec![
            V3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            };
            3
        ];
        raw.night_prelit_colors = vec![
            V3 {
                x: 0.1,
                y: 0.2,
                z: 0.3,
            };
            3
        ];
        let night_only =
            remove_day_prelight_stream(&write_normalized_dff(&raw, "night_only").unwrap());
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("night_only.dff".to_string(), night_only)]).unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.prelighting_fixed, 1);
        assert_eq!(result.normalized, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "night_only.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        let reparsed = parse_dff_mesh(&repaired);
        assert_eq!(reparsed.prelit_colors, reparsed.night_prelit_colors);
        assert_ne!(reparsed.prelit_colors, raw.prelit_colors);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_preserves_existing_distinct_day_and_night_prelight_streams() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_distinct_prelight_preserve_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.prelit_colors = vec![
            V3 {
                x: 0.9,
                y: 0.7,
                z: 0.5,
            };
            3
        ];
        raw.night_prelit_colors = vec![
            V3 {
                x: 0.1,
                y: 0.2,
                z: 0.3,
            };
            3
        ];
        let dff_bytes = write_normalized_dff(&raw, "painted").unwrap();
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("painted.dff".to_string(), dff_bytes.clone())]).unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.repaired, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "painted.dff")
            .unwrap();
        let mut actual = read_img_entry(&entry);
        actual.truncate(dff_chunk_len(&actual));
        assert_eq!(actual, dff_bytes);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_missing_prelight_preserves_uv_animations_and_2dfx() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_prelight_repair_sidecar_preserve_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.material_animations = vec![DffMaterialAnim {
            names: vec!["scroll_sign".to_string()],
        }];
        raw.uv_animations.push(DffUvAnimation {
            name: "scroll_sign".to_string(),
            type_id: 0x1c1,
            flags: 0,
            duration: 1.0,
            node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
            frames: vec![
                DffUvAnimFrame {
                    time: 0.0,
                    uv: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                    prev: -1,
                },
                DffUvAnimFrame {
                    time: 1.0,
                    uv: [1.0, 0.0, 0.25, 0.0, 1.0, 0.0],
                    prev: 0,
                },
            ],
        });
        raw.effects_2dfx.push(Dff2dEffect {
            position: V3 {
                x: 1.5,
                y: 2.5,
                z: 3.5,
            },
            effect_id: 1,
            payload: b"steam\0".to_vec(),
        });
        let day_only = remove_dff_chunk(
            &write_normalized_dff(&raw, "animated_effected").unwrap(),
            0x0253_f2f9,
        );
        assert!(contains_dff_chunk(&day_only, 0x0135));
        assert!(contains_dff_chunk(&day_only, 0x1f));
        assert!(contains_dff_chunk(&day_only, 0x0253_f2f8));
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("animated_effected.dff".to_string(), day_only)]).unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.normalized, 0);
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "animated_effected.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        let reparsed = parse_dff_mesh(&repaired);
        assert!(contains_dff_chunk(&repaired, 0x0135));
        assert!(contains_dff_chunk(&repaired, 0x1f));
        assert!(contains_dff_chunk(&repaired, 0x0253_f2f8));
        assert!(contains_dff_chunk(&repaired, 0x0253_f2f9));
        assert_eq!(
            reparsed
                .material_animations
                .first()
                .map(|animation| animation.names.as_slice()),
            Some(&["scroll_sign".to_string()][..])
        );
        assert_eq!(reparsed.uv_animations.len(), 1);
        assert_eq!(reparsed.uv_animations[0].name, "scroll_sign");
        assert_eq!(reparsed.uv_animations[0].frames.len(), 2);
        assert_eq!(reparsed.uv_animations[0].frames[1].uv[2], 0.25);
        assert_eq!(reparsed.effects_2dfx.len(), 1);
        assert_eq!(reparsed.effects_2dfx[0].effect_id, 1);
        assert_eq!(reparsed.effects_2dfx[0].position.x, 1.5);
        assert_eq!(reparsed.effects_2dfx[0].payload, b"steam\0");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_adds_uv_anim_right_to_render_pipeline() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_uv_anim_pipeline_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.material_animations = vec![DffMaterialAnim {
            names: vec!["scroll_sign".to_string()],
        }];
        raw.uv_animations.push(DffUvAnimation {
            name: "scroll_sign".to_string(),
            type_id: 0x1c1,
            flags: 0,
            duration: 1.0,
            node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
            frames: vec![DffUvAnimFrame {
                time: 0.0,
                uv: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                prev: -1,
            }],
        });
        let dff_bytes = write_normalized_dff(&raw, "animated").unwrap();
        assert!(contains_dff_chunk(&dff_bytes, 0x0135));
        assert!(contains_dff_chunk(&dff_bytes, 0x1f));
        let broken = remove_dff_chunk(&dff_bytes, 0x1f);
        assert!(contains_dff_chunk(&broken, 0x0135));
        assert!(!contains_dff_chunk(&broken, 0x1f));
        let dff_img = img_dir.join("dff.img");
        write_img_archive(&dff_img, &[("animated.dff".to_string(), broken)]).unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.uv_anim_pipeline_fixed, 1);
        assert!(
            result
                .repaired_entries
                .iter()
                .any(|line| line.contains("animated.dff")
                    && line.contains("added UV animation Right to Render pipeline marker"))
        );
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "animated.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        assert!(contains_dff_chunk(&repaired, 0x0135));
        assert!(contains_dff_chunk(&repaired, 0x1f));

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_scan_accepts_uv_anim_dictionary_before_clump() {
        let mut raw = test_raw_dff_mesh();
        raw.material_animations = vec![DffMaterialAnim {
            names: vec!["scroll_sign".to_string()],
        }];
        raw.uv_animations.push(DffUvAnimation {
            name: "scroll_sign".to_string(),
            type_id: 0x1c1,
            flags: 0,
            duration: 1.0,
            node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
            frames: vec![DffUvAnimFrame {
                time: 0.0,
                uv: [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
                prev: -1,
            }],
        });
        let dff_bytes = write_normalized_dff(&raw, "animated").unwrap();

        let (needs_normalize, issues) = dff_geometry_issue_summary(&dff_bytes);

        assert!(
            !issues.iter().any(|issue| issue == "not a RenderWare clump"),
            "{issues:?}"
        );
        assert!(!needs_normalize, "{issues:?}");
    }

    #[test]
    fn repair_does_not_log_failed_normalize_as_repaired() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_failed_dff_repair_log_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let dff_img = img_dir.join("dff.img");
        let broken = b"not a renderware clump".to_vec();
        write_img_archive(&dff_img, &[("broken.dff".to_string(), broken.clone())]).unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.repaired, 0);
        assert_eq!(result.skipped, 1);
        assert!(result.repaired_entries.is_empty());
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("broken.dff"));
        assert!(result.errors[0].contains("invalid RenderWare chunk boundaries"));
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "broken.dff")
            .unwrap();
        let mut actual = read_img_entry(&entry);
        actual.truncate(broken.len());
        assert_eq!(actual, broken);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repair_converts_legacy_uv_anim_basis_frames() {
        let root = std::env::temp_dir().join(format!(
            "eagle_editor_uv_anim_legacy_slots_repair_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let img_dir = root.join("imgs");
        fs::create_dir_all(&img_dir).unwrap();
        let mut raw = test_raw_dff_mesh();
        raw.material_animations = vec![DffMaterialAnim {
            names: vec!["atlas_gif".to_string()],
        }];
        raw.uv_animations.push(DffUvAnimation {
            name: "atlas_gif".to_string(),
            type_id: 0x1c1,
            flags: 0,
            duration: 0.2,
            node_to_uv: [0, 1, 0, 0, 0, 0, 0, 0],
            frames: vec![
                DffUvAnimFrame {
                    time: 0.0,
                    uv: [0.5, 0.0, 0.0, 0.5, -0.0, -0.0],
                    prev: -1,
                },
                DffUvAnimFrame {
                    time: 0.1,
                    uv: [0.5, 0.0, 0.0, 0.5, -0.5, -0.0],
                    prev: 0,
                },
            ],
        });
        let dff_img = img_dir.join("dff.img");
        write_img_archive(
            &dff_img,
            &[(
                "animated.dff".to_string(),
                write_normalized_dff(&raw, "animated").unwrap(),
            )],
        )
        .unwrap();

        let result = repair_dffs_in_root(&root);

        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.uv_anim_legacy_slots_fixed, 1);
        assert!(
            result
                .repaired_entries
                .iter()
                .any(|line| line.contains("animated.dff")
                    && line.contains("converted legacy Eagle UV animation slots"))
        );
        let entry = parse_img(&dff_img)
            .into_iter()
            .find(|entry| entry.name == "animated.dff")
            .unwrap();
        let mut repaired = read_img_entry(&entry);
        repaired.truncate(dff_chunk_len(&repaired));
        let parsed = parse_dff_mesh(&repaired);
        for expected in &raw.uvs {
            assert!(
                parsed
                    .uvs
                    .iter()
                    .any(|uv| (uv.u - expected.u).abs() < 0.0001
                        && (uv.v - expected.v).abs() < 0.0001)
            );
        }
        let animation = parsed
            .uv_animations
            .iter()
            .find(|animation| animation.name == "atlas_gif")
            .unwrap();
        assert_eq!(animation.frames[0].uv, [0.0, 0.5, 0.5, 0.0, 0.0, 0.5]);
        assert_eq!(animation.frames[1].uv, [0.0, 0.5, 0.5, 0.0, 0.5, 0.5]);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn generated_txd_is_staged_for_the_dedicated_img() {
        let root = temp_resource_root("generated_txd_img");
        let first = root.join("sources").join("roads");
        fs::create_dir_all(&first).unwrap();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([100, 110, 120, 255]))
            .save(first.join("asphalt.png"))
            .unwrap();

        let target = generate_txds_into_project_img(&root, &root, &[first]).unwrap();
        assert_eq!(target, root.join("imgs/txd.img"));
        assert!(!target.exists());
        let staged = root.join("imgs").join(REPLACEMENT_IMG);
        assert_eq!(
            parse_img(&staged)
                .into_iter()
                .map(|entry| entry.name)
                .collect::<Vec<_>>(),
            vec!["roads.txd"]
        );

        let uppercase = root.join("imgs/TXD.IMG");
        write_img_archive(
            &uppercase,
            &[("existing.txd".to_string(), vec![1, 2, 3, 4])],
        )
        .unwrap();
        let second = root.join("sources").join("windows");
        fs::create_dir_all(&second).unwrap();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([40, 80, 120, 128]))
            .save(second.join("glass.png"))
            .unwrap();

        let target = generate_txds_into_project_img(&root, &root, &[second]).unwrap();
        assert_eq!(target, uppercase);
        assert_eq!(
            parse_img(&uppercase)
                .into_iter()
                .map(|entry| entry.name)
                .collect::<Vec<_>>(),
            vec!["existing.txd"]
        );
        let entries = parse_img(&staged);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec!["roads.txd", "windows.txd"]
        );
        let roads = entries
            .iter()
            .find(|entry| entry.name == "roads.txd")
            .unwrap();
        assert!(txd_contains_texture_native(
            &read_img_entry(roads),
            "asphalt"
        ));

        let staged_entries = replacement_archive_entries(&root).unwrap();
        assert_eq!(
            merge_replacement_entries_into_root(&root, &root, staged_entries).unwrap(),
            2
        );
        assert_eq!(
            parse_img(&uppercase)
                .into_iter()
                .map(|entry| entry.name)
                .collect::<Vec<_>>(),
            vec!["existing.txd", "roads.txd", "windows.txd"]
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn txd_build_container_uses_each_child_folder_as_a_txd_source() {
        let root = temp_resource_root("txd_build_sources");
        let build = root.join("txd_build");
        for (folder, texture) in [("roads", "asphalt"), ("windows", "glass")] {
            let source = build.join(folder);
            fs::create_dir_all(&source).unwrap();
            image::RgbaImage::from_pixel(4, 4, image::Rgba([80, 100, 120, 255]))
                .save(source.join(format!("{texture}.png")))
                .unwrap();
        }

        let sources = txd_source_folders(&build).unwrap();
        let names = sources
            .iter()
            .map(|source| txd_name_from_folder(source).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["roads.txd", "windows.txd"]);
        let output = generate_txds_into_textures(&root, &sources).unwrap();
        for name in names {
            assert!(output.join(name).is_file());
        }

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn loaded_mesh_reference_check_uses_dff_part_of_composite_key() {
        let referenced = BTreeSet::from(["building.dff".to_string()]);

        assert!(loaded_mesh_is_required(
            "building.dff|city.txd",
            &referenced
        ));
        assert!(!loaded_mesh_is_required("unused.dff|city.txd", &referenced));
    }

    #[test]
    fn loaded_mesh_reference_check_preserves_simulation_meshes() {
        let referenced = BTreeSet::new();

        assert!(loaded_mesh_is_required(SIM_PLAYER_DFF, &referenced));
        assert!(loaded_mesh_is_required(SIM_VEHICLE_DFF, &referenced));
    }

    #[test]
    fn asset_optimization_scan_can_run_off_render_thread() {
        let root = temp_resource_root("async_asset_scan");
        let mut generated_lod = test_raw_dff_mesh();
        generated_lod.material_textures = vec!["lod_house_atlas".to_string()];
        let generated_lod = Arc::new(
            write_normalized_dff(&generated_lod, "lod_house")
                .expect("generated LOD test DFF should serialize"),
        );
        let mut job = TxdCleanupJob {
            root: root.clone(),
            wip_root: wip_root_path(&root),
            gta_sa_dir: root.join("gta"),
            img_files: Vec::new(),
            img_index: 0,
            dff_map: HashMap::new(),
            txd_map: HashMap::new(),
            definitions: vec![TxdCleanupDefinition {
                dff_name: "lod_house.dff".to_string(),
                txd_name: "world_lod.txd".to_string(),
                dff_bytes: Some(generated_lod),
            }],
            definition_index: 0,
            used_by_txd: HashMap::new(),
            dffs_by_txd: HashMap::new(),
            txd_names: Vec::new(),
            txd_index: 0,
            targets: Vec::new(),
            prepared_txds: BTreeMap::new(),
            source_fingerprints: BTreeMap::new(),
            excluded_assets: HashSet::new(),
            deep_optimize: true,
            scope: AssetOptimizationScope::default(),
            profile: TxdOptimizationProfile::lossless(),
            skipped: 0,
            errors: Vec::new(),
            phase: TxdCleanupPhase::DiscoverArchives,
            status: String::new(),
            started_at: Instant::now(),
        };

        assert!(!job.step_scan_dffs());
        assert_eq!(
            job.used_by_txd.get("world_lod.txd"),
            Some(&HashSet::from(["lod_house_atlas".to_string()])),
            "cleanup must retain atlas references from a generated DFF that only exists in memory"
        );

        let plan = std::thread::spawn(move || job.run_to_completion())
            .join()
            .expect("background TXD scan must not call render-thread-only APIs");

        assert!(plan.targets.is_empty());
        assert!(plan.errors.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn asset_optimization_apply_runs_off_thread_and_streams_progress() {
        let root = temp_resource_root("async_asset_apply");
        let context = GeometryOptimizationContext {
            root: root.clone(),
            gta_sa_dir: root.join("gta"),
            definitions: Vec::new(),
            loaded_definition_ids: HashSet::new(),
            building_dffs: HashSet::new(),
            opaque_materials_by_dff: BTreeMap::new(),
            transparent_materials_by_dff: BTreeMap::new(),
        };
        let plan = TxdCleanupPlan {
            targets: Vec::new(),
            consolidations: Vec::new(),
            deep_optimize: true,
            scope: AssetOptimizationScope::default(),
            profile: TxdOptimizationProfile::lossless(),
            profile_bytes_saved: 0,
            purge_count: 0,
            purge_bytes: 0,
            format_fix_count: 0,
            format_fixes: Vec::new(),
            texture_rename_count: 0,
            skipped: 0,
            errors: Vec::new(),
            warnings: Vec::new(),
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let (progress_tx, progress_rx) = mpsc::channel();

        let result = std::thread::spawn(move || {
            run_asset_optimization(
                context,
                HashSet::new(),
                plan,
                &worker_cancelled,
                &progress_tx,
            )
        })
        .join()
        .expect("asset apply worker must not call render-thread-only APIs")
        .expect("empty asset optimization should complete");

        assert!(result.geometry.errors.is_empty());
        let messages = progress_rx.try_iter().collect::<Vec<_>>();
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("TXD phase:"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("Geometry phase:"))
        );
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("Archive phase:"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn txd_cleanup_apply_runs_off_thread_without_geometry_optimization() {
        let root = temp_resource_root("async_txd_cleanup_apply");
        let context = GeometryOptimizationContext {
            root: root.clone(),
            gta_sa_dir: root.join("gta"),
            definitions: Vec::new(),
            loaded_definition_ids: HashSet::new(),
            building_dffs: HashSet::new(),
            opaque_materials_by_dff: BTreeMap::new(),
            transparent_materials_by_dff: BTreeMap::new(),
        };
        let plan = TxdCleanupPlan {
            targets: Vec::new(),
            consolidations: Vec::new(),
            deep_optimize: false,
            scope: AssetOptimizationScope {
                textures: true,
                dffs: false,
                cols: false,
            },
            profile: TxdOptimizationProfile::lossless(),
            profile_bytes_saved: 0,
            purge_count: 0,
            purge_bytes: 0,
            format_fix_count: 0,
            format_fixes: Vec::new(),
            texture_rename_count: 0,
            skipped: 0,
            errors: Vec::new(),
            warnings: Vec::new(),
        };
        let cancelled = AtomicBool::new(false);
        let (progress_tx, progress_rx) = mpsc::channel();

        let result = std::thread::spawn(move || {
            run_asset_optimization(context, HashSet::new(), plan, &cancelled, &progress_tx)
        })
        .join()
        .expect("TXD cleanup worker should not panic")
        .expect("empty TXD cleanup should complete");

        assert_eq!(result.geometry.dffs_scanned, 0);
        assert_eq!(result.geometry.cols_scanned, 0);
        assert!(result.geometry.errors.is_empty());
        assert!(
            progress_rx
                .try_iter()
                .all(|message| !message.starts_with("Geometry phase:"))
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn asset_optimization_scope_can_run_col_only() {
        let root = temp_resource_root("col_only_asset_optimization");
        let raw = test_raw_dff_mesh();
        let dff_bounds = bounds_from_vertices(&raw.vertices);
        let dff = write_normalized_dff(&raw, "scope_model").unwrap();
        let mut mesh = CollisionMesh {
            name: "scope_model".to_string(),
            spheres: Vec::new(),
            boxes: vec![CollisionBox {
                min: V3 {
                    x: dff_bounds.min.x,
                    y: dff_bounds.min.y,
                    z: dff_bounds.min.z,
                },
                max: V3 {
                    x: dff_bounds.max.x,
                    y: dff_bounds.max.y,
                    z: dff_bounds.max.z,
                },
                surface: CollisionSurface {
                    material: 0,
                    flags: 0,
                    brightness: 0,
                    light: 0,
                },
            }],
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: dff_bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
        let template = col_regeneration_template(&[], "scope_model.col");
        let mut col =
            write_col_mesh_from_template_with_bounds(&template, &mesh, Some(dff_bounds)).unwrap();
        set_col_model_names_from_entry(&mut col, "scope_model.col");
        upsert_replacement_assets(
            &wip_root_path(&root),
            &[
                ("scope_model.dff".to_string(), dff),
                ("scope_model.col".to_string(), col),
            ],
        )
        .unwrap();
        let definition = Definition {
            id: "scope_definition".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "scope_model".to_string()),
                ("col".to_string(), "scope_model".to_string()),
            ]),
        };
        let plan = TxdCleanupPlan {
            targets: Vec::new(),
            consolidations: Vec::new(),
            deep_optimize: true,
            scope: AssetOptimizationScope {
                textures: false,
                dffs: false,
                cols: true,
            },
            profile: TxdOptimizationProfile::lossless(),
            profile_bytes_saved: 0,
            purge_count: 0,
            purge_bytes: 0,
            format_fix_count: 0,
            format_fixes: Vec::new(),
            texture_rename_count: 0,
            skipped: 0,
            errors: vec!["texture scan result must be ignored".to_string()],
            warnings: vec!["texture warning must be ignored".to_string()],
        };
        let cancelled = AtomicBool::new(false);
        let (progress_tx, _) = mpsc::channel();

        let result = run_asset_optimization(
            bounds_fix_test_context(&root, vec![definition]),
            HashSet::new(),
            plan,
            &cancelled,
            &progress_tx,
        )
        .unwrap();

        assert_eq!(result.geometry.dffs_scanned, 0);
        assert_eq!(result.geometry.cols_scanned, 1);
        assert!(result.txd.errors.is_empty());
        assert!(result.txd.warnings.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn col_optimization_keeps_collision_geometry_inside_header_bounds() {
        let root = temp_resource_root("optimize_oversized_col_bounds");
        let raw = test_raw_dff_mesh();
        let dff_bounds = bounds_from_vertices(&raw.vertices);
        let dff = write_normalized_dff(&raw, "oversized_road").unwrap();
        let mesh = CollisionMesh {
            name: "oversized_road".to_string(),
            spheres: Vec::new(),
            boxes: vec![CollisionBox {
                min: V3 {
                    x: -8.0,
                    y: -6.0,
                    z: -1.0,
                },
                max: V3 {
                    x: 8.0,
                    y: 6.0,
                    z: 1.0,
                },
                surface: CollisionSurface {
                    material: 0,
                    flags: 0,
                    brightness: 0,
                    light: 0,
                },
            }],
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: dff_bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        let expected_bounds = union_bounds(
            dff_bounds,
            collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes),
        );
        let template = col_regeneration_template(&[], "oversized_road.col");
        // Reproduce the bad state emitted by the old optimizer: the collision
        // extends outside the DFF, but the broad-phase header contains only the
        // DFF bounds.
        let mut col =
            write_col_mesh_from_template_with_bounds(&template, &mesh, Some(dff_bounds)).unwrap();
        set_col_model_names_from_entry(&mut col, "oversized_road.col");
        upsert_replacement_assets(
            &wip_root_path(&root),
            &[
                ("oversized_road.dff".to_string(), dff),
                ("oversized_road.col".to_string(), col),
            ],
        )
        .unwrap();
        let definition = Definition {
            id: "oversized_road_definition".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "oversized_road".to_string()),
                ("col".to_string(), "oversized_road".to_string()),
            ]),
        };

        let result = apply_geometry_cleanup_filtered(
            &bounds_fix_test_context(&root, vec![definition]),
            &BTreeSet::new(),
            &BTreeSet::from(["oversized_road.col".to_string()]),
            &AtomicBool::new(false),
            &|_| {},
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let (_, repaired) = result
            .staged_assets
            .iter()
            .find(|(name, _)| name == "oversized_road.col")
            .expect("optimizer should repair the undersized broad-phase header");
        assert!(col_header_matches_bounds(repaired, expected_bounds));
        fs::remove_dir_all(root).unwrap();
    }

    fn stage_bounds_only_optimization_pair(
        root: &Path,
        stem: &str,
        noncanonical_empty_offsets: bool,
    ) -> Definition {
        let raw = test_raw_dff_mesh();
        let bounds = bounds_from_vertices(&raw.vertices);
        let dff = write_normalized_dff(&raw, stem).unwrap();
        let mesh = CollisionMesh {
            name: stem.to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        let col_name = format!("{stem}.col");
        let template = col_regeneration_template(&[], &col_name);
        let mut col =
            write_col_mesh_from_template_with_bounds(&template, &mesh, Some(bounds)).unwrap();
        set_col_model_names_from_entry(&mut col, &col_name);
        if noncanonical_empty_offsets {
            assert!(col.len() >= 104);
            col[96..100].copy_from_slice(&1u32.to_le_bytes());
            col[100..104].copy_from_slice(&1u32.to_le_bytes());
        }
        upsert_replacement_assets(
            &wip_root_path(root),
            &[(format!("{stem}.dff"), dff), (col_name, col)],
        )
        .unwrap();
        Definition {
            id: format!("{stem}_definition"),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), stem.to_string()),
                ("col".to_string(), stem.to_string()),
            ]),
        }
    }

    #[test]
    fn col_optimization_accepts_canonical_bounds_only_col() {
        let root = temp_resource_root("optimize_bounds_only_col");
        let definition = stage_bounds_only_optimization_pair(&root, "empty_lod", false);
        let progress = std::cell::RefCell::new(Vec::new());

        let result = apply_geometry_cleanup_filtered(
            &bounds_fix_test_context(&root, vec![definition]),
            &BTreeSet::new(),
            &BTreeSet::from(["empty_lod.col".to_string()]),
            &AtomicBool::new(false),
            &|message| progress.borrow_mut().push(message),
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.cols_scanned, 1);
        assert_eq!(result.cols_repaired, 0);
        assert!(result.staged_assets.is_empty());
        assert!(
            progress
                .borrow()
                .iter()
                .any(|message| message.contains("valid; no editable collision geometry"))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn col_optimization_canonicalizes_repairable_bounds_only_col() {
        let root = temp_resource_root("repair_bounds_only_col_offsets");
        let definition = stage_bounds_only_optimization_pair(&root, "repairable_lod", true);

        let result = apply_geometry_cleanup_filtered(
            &bounds_fix_test_context(&root, vec![definition]),
            &BTreeSet::new(),
            &BTreeSet::from(["repairable_lod.col".to_string()]),
            &AtomicBool::new(false),
            &|_| {},
        );

        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(result.cols_scanned, 1);
        assert_eq!(result.cols_repaired, 1);
        let (_, repaired) = result
            .staged_assets
            .iter()
            .find(|(name, _)| name == "repairable_lod.col")
            .unwrap();
        assert_eq!(rd32(repaired, 96), 0);
        assert_eq!(rd32(repaired, 100), 0);
        assert!(!col_validation_has_errors(&validate_col_for_game_load(
            "repairable_lod.col",
            repaired
        )));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn col_optimization_still_rejects_invalid_empty_col_with_reason() {
        let root = temp_resource_root("reject_invalid_empty_col");
        let definition = stage_bounds_only_optimization_pair(&root, "invalid_lod", false);
        let entry = replacement_img_entry(&wip_root_path(&root), "invalid_lod.col").unwrap();
        let mut invalid = read_img_entry(&entry);
        let declared_size = invalid.len() as u32 + 256;
        invalid[4..8].copy_from_slice(&declared_size.to_le_bytes());
        upsert_replacement_assets(
            &wip_root_path(&root),
            &[("invalid_lod.col".to_string(), invalid)],
        )
        .unwrap();

        let result = apply_geometry_cleanup_filtered(
            &bounds_fix_test_context(&root, vec![definition]),
            &BTreeSet::new(),
            &BTreeSet::from(["invalid_lod.col".to_string()]),
            &AtomicBool::new(false),
            &|_| {},
        );

        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("failed game-load validation"));
        assert!(result.errors[0].contains("declares"));
        fs::remove_dir_all(root).unwrap();
    }

    fn consolidation_test_txd(textures: &[(&str, [u8; 4])]) -> Vec<u8> {
        let mut children = vec![rw_chunk(
            0x01,
            (textures.len() as u16).to_le_bytes().to_vec(),
        )];
        for (name, color) in textures {
            let rgba = color.repeat(16);
            children.push(texture_native_from_rgba(&rgba, 4, 4, name));
        }
        rw_chunk(0x16, children.concat())
    }

    #[test]
    fn txd_consolidation_is_deterministic_and_rejects_name_conflicts() {
        let exact_a =
            consolidation_test_txd(&[("brick", [10, 20, 30, 255]), ("roof", [40, 50, 60, 255])]);
        let exact_b = exact_a.clone();
        let conflicting =
            consolidation_test_txd(&[("brick", [200, 20, 30, 255]), ("roof", [40, 50, 60, 255])]);
        let prepared = BTreeMap::from([
            (
                "a.txd".to_string(),
                parse_txd_texture_contents(&exact_a).unwrap(),
            ),
            (
                "b.txd".to_string(),
                parse_txd_texture_contents(&exact_b).unwrap(),
            ),
            (
                "conflict.txd".to_string(),
                parse_txd_texture_contents(&conflicting).unwrap(),
            ),
        ]);
        let referenced = prepared.keys().cloned().collect::<HashSet<_>>();
        let mut warnings = Vec::new();

        let fingerprints = prepared
            .keys()
            .map(|name| (name.clone(), [0, 0]))
            .collect::<BTreeMap<_, _>>();
        let plans = plan_txd_consolidations(&prepared, &fingerprints, &referenced, &mut warnings);

        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].retained, "a.txd");
        assert_eq!(plans[0].donors, vec!["b.txd"]);
        assert!(plans[0].exact);
        assert_eq!(
            plans[0]
                .source_fingerprints
                .keys()
                .cloned()
                .collect::<Vec<_>>(),
            vec!["a.txd", "b.txd"]
        );
        assert!(warnings.is_empty());
    }

    #[test]
    fn txd_consolidation_preserves_native_alpha_semantics() {
        let rgba = [30, 80, 120, 96].repeat(16);
        let mut opaque_native = texture_native_from_rgba(&rgba, 4, 4, "road");
        let transparent_native = opaque_native.clone();
        // D3D texture-native struct byte 87 is the RenderWare raster flag:
        // 8 is opaque and 9 enables the stored alpha channel.
        opaque_native[24 + 87] = 8;
        let dictionary = |native: Vec<u8>| {
            rw_chunk(
                0x16,
                [rw_chunk(0x01, 1u16.to_le_bytes().to_vec()), native].concat(),
            )
        };
        let prepared = BTreeMap::from([
            (
                "opaque.txd".to_string(),
                parse_txd_texture_contents(&dictionary(opaque_native)).unwrap(),
            ),
            (
                "transparent.txd".to_string(),
                parse_txd_texture_contents(&dictionary(transparent_native)).unwrap(),
            ),
        ]);
        let referenced = prepared.keys().cloned().collect::<HashSet<_>>();
        let mut warnings = Vec::new();

        let fingerprints = prepared
            .keys()
            .map(|name| (name.clone(), [0, 0]))
            .collect::<BTreeMap<_, _>>();
        let plans = plan_txd_consolidations(&prepared, &fingerprints, &referenced, &mut warnings);

        assert!(plans.is_empty());
    }

    #[test]
    fn txd_merge_adds_unique_textures_and_culls_same_image_aliases() {
        let retained = consolidation_test_txd(&[
            ("a", [10, 10, 10, 255]),
            ("b", [20, 20, 20, 255]),
            ("c", [30, 30, 30, 255]),
            ("d", [40, 40, 40, 255]),
        ]);
        let donor = consolidation_test_txd(&[
            ("a", [10, 10, 10, 255]),
            ("b", [20, 20, 20, 255]),
            ("c_alias", [30, 30, 30, 255]),
            ("unique", [90, 90, 90, 255]),
        ]);

        let (merged, renames, added) = merge_txd_bytes(retained, &donor).unwrap();
        let names = parse_txd_texture_contents(&merged)
            .unwrap()
            .into_iter()
            .map(|texture| texture.name)
            .collect::<Vec<_>>();

        assert_eq!(added, 1);
        assert_eq!(renames.get("c_alias").map(String::as_str), Some("c"));
        assert_eq!(names, vec!["a", "b", "c", "d", "unique"]);
    }

    #[test]
    fn txd_scan_keeps_compact_fingerprints_until_merge_is_applied() {
        let txd = consolidation_test_txd(&[("large", [10, 20, 30, 255])]);

        let scanned = parse_txd_texture_contents(&txd).unwrap();
        let applying = parse_txd_texture_contents_with_natives(&txd).unwrap();

        assert!(scanned[0].native.is_empty());
        assert!(!applying[0].native.is_empty());
        assert_eq!(scanned[0].fingerprint, applying[0].fingerprint);
    }

    #[test]
    fn valid_dff_optimization_is_idempotent() {
        let bytes = write_normalized_dff(&test_raw_dff_mesh(), "valid").unwrap();

        let first = optimize_dff_bytes(
            "valid.dff",
            &bytes,
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .unwrap();
        let second = optimize_dff_bytes(
            "valid.dff",
            &first.bytes,
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .unwrap();

        assert_eq!(first.bytes, bytes);
        assert_eq!(second.bytes, first.bytes);
        assert!(first.reasons.is_empty());
        assert!(second.reasons.is_empty());
    }

    #[test]
    fn dff_optimization_stages_transparent_faces_after_opaque_faces() {
        let mut raw = test_raw_dff_mesh();
        raw.vertices.extend([
            V3 {
                x: 2.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 3.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 2.0,
                y: 1.0,
                z: 0.0,
            },
        ]);
        raw.normals.extend(
            [V3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }; 3],
        );
        raw.uvs.extend([V2 { u: 0.0, v: 0.0 }; 3]);
        raw.materials = vec![
            RawMaterial {
                alpha: 0.5,
                ..RawMaterial::default()
            },
            RawMaterial {
                alpha: 1.0,
                ..RawMaterial::default()
            },
        ];
        raw.material_textures = vec!["glass".to_string(), "wall".to_string()];
        raw.triangles = vec![
            Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            },
            Tri {
                a: 3,
                b: 4,
                c: 5,
                material: 1,
            },
        ];
        let source = write_normalized_dff(&raw, "glass_wall").unwrap();

        let output = optimize_dff_bytes(
            "glass_wall.dff",
            &source,
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .unwrap();
        let reparsed = parse_dff_mesh_preserving_topology(&output.bytes);

        assert_eq!(output.transparent_faces_reordered, 2);
        assert_eq!(
            reparsed
                .triangles
                .iter()
                .map(|triangle| triangle.material)
                .collect::<Vec<_>>(),
            vec![1, 0]
        );
    }

    #[test]
    fn col_alignment_uses_geometry_and_cleanup_is_repeatable() {
        let dff_vertices = vec![
            V3 {
                x: -1.0,
                y: -2.0,
                z: 0.0,
            },
            V3 {
                x: 1.0,
                y: -2.0,
                z: 0.0,
            },
            V3 {
                x: 1.0,
                y: 2.0,
                z: 0.0,
            },
            V3 {
                x: -1.0,
                y: 2.0,
                z: 0.0,
            },
        ];
        let col_vertices = dff_vertices
            .iter()
            .map(|vertex| V3 {
                x: vertex.y * 3.0 + 100.0,
                y: -vertex.x * 3.0 - 50.0,
                z: vertex.z * 3.0 + 25.0,
            })
            .collect::<Vec<_>>();
        let face = |a, b, c| CollisionFace {
            a,
            b,
            c,
            material: 1,
            light: 2,
            img_path: PathBuf::new(),
            material_file_offset: 0,
            light_file_offset: 0,
        };
        let mut mesh = CollisionMesh {
            name: "aligned".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices: col_vertices,
            faces: vec![face(0, 1, 2), face(2, 1, 0), face(0, 0, 1)],
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let alignment = detect_col_alignment(&mesh, &dff_vertices).unwrap();
        apply_col_alignment(&mut mesh, alignment);
        let first = clean_collision_mesh(&mut mesh);
        let second = clean_collision_mesh(&mut mesh);

        assert_eq!(first.0, 2);
        assert_eq!(second, (0, 0));
        let bounds = bounds_from_vertices(&mesh.vertices);
        let expected = bounds_from_vertices(&dff_vertices);
        assert!((bounds.min - expected.min).length() < 0.001);
        assert!((bounds.max - expected.max).length() < 0.001);
    }
}

#[cfg(test)]
mod default_world_save_tests {
    use super::*;
    #[test]
    fn untouched_world_instances_are_not_exported_as_placements() {
        let root = std::env::temp_dir().join(format!(
            "eagle_default_world_save_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = Placement {
            id: "1337".into(),
            dff: "bin".into(),
            zone: "sa_zone".into(),
            tag: "building".into(),
            attrs: BTreeMap::from([
                ("saIpl".into(), "sa_zone".into()),
                ("saInstance".into(), "0".into()),
            ]),
            pos: V3::default(),
            rot: V3::default(),
        };
        write_scene_files_data(
            &["sa_zone".into()],
            &[],
            EagleZoneOffsets::default(),
            &[p],
            &HashMap::new(),
            &HashSet::new(),
            &[],
            &root,
        )
        .unwrap();
        assert!(!root.join("zones/sa_zone/sa_zone.map").exists());
        assert_eq!(fs::read_to_string(root.join("eagleZones.txt")).unwrap(), "");
        fs::remove_dir_all(root).unwrap();
    }
}
