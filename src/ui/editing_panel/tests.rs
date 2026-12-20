use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicle_customization_is_offered_only_for_marker_materials() {
        let ordinary = RawMesh {
            materials: vec![RawMaterial {
                color: neutral_vertex_color(),
                ..default_dff_material()
            }],
            ..RawMesh::default()
        };
        let vehicle = RawMesh {
            materials: vec![RawMaterial {
                color: V3 {
                    x: 60.0 / 255.0,
                    y: 1.0,
                    z: 0.0,
                },
                ..default_dff_material()
            }],
            ..RawMesh::default()
        };

        assert!(!dff_looks_like_vehicle(&ordinary));
        assert!(dff_looks_like_vehicle(&vehicle));
    }

    #[test]
    fn vehicle_customization_recognizes_stock_frame_hierarchies() {
        let raw = RawMesh {
            frames: vec![identity_vehicle_frame(
                "wheel_rf_dummy".to_string(),
                -1,
                V3::default(),
            )],
            ..RawMesh::default()
        };

        assert!(dff_looks_like_vehicle(&raw));
    }

    #[test]
    fn vehicle_material_presets_keep_distinct_sa_light_markers() {
        let marker = |label: &str| {
            VEHICLE_MATERIAL_PRESETS
                .iter()
                .find(|preset| preset.label == label)
                .expect("vehicle material preset")
                .rgb
        };

        assert_eq!(marker("Headlight Front Left"), [255, 175, 0]);
        assert_eq!(marker("Headlight Front Right"), [0, 255, 200]);
        assert_eq!(marker("Taillight Rear Left"), [185, 255, 0]);
        assert_eq!(marker("Taillight Rear Right"), [255, 60, 0]);
        assert_ne!(marker("Indicator Front Left"), marker("Brake Left"));
        assert_eq!(marker("Night Only Light"), [0, 16, 255]);
    }

    #[test]
    fn vehicle_dummy_presets_cover_core_car_hierarchy() {
        let names = VEHICLE_DUMMY_PRESETS
            .iter()
            .map(|preset| preset.name)
            .collect::<BTreeSet<_>>();

        for expected in [
            "chassis_dummy",
            "wheel_lf_dummy",
            "wheel_rf_dummy",
            "wheel_lb_dummy",
            "wheel_rb_dummy",
            "door_lf_dummy",
            "door_rf_dummy",
            "bump_front_dummy",
            "bump_rear_dummy",
            "bonnet_dummy",
            "boot_dummy",
            "engine",
            "headlights",
            "taillights",
        ] {
            assert!(names.contains(expected), "missing {expected}");
        }
        assert!(vehicle_dummy_uses_chassis_parent("door_lf_dummy"));
        assert!(!vehicle_dummy_uses_chassis_parent("wheel_lf_dummy"));
    }

    #[test]
    fn vehicle_tools_live_on_the_dedicated_sixth_tab() {
        assert_eq!(DFF_TAB_TITLES[5], "Vehicle");
        assert_eq!(DffSection::VehicleSetup.tab(), 5);
        assert_ne!(DffSection::Materials.tab(), DffSection::VehicleSetup.tab());
    }

    #[test]
    fn vehicle_validator_reports_required_car_frames_and_vlo() {
        let issues = vehicle_validation_issues(&RawMesh::default());
        let messages = issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>();

        assert!(messages.contains(&"Missing chassis_dummy"));
        assert!(messages.contains(&"No recognized car or bike wheel dummy layout"));
        assert!(messages.contains(&"Missing chassis_vlo vehicle low-detail model"));
    }

    #[test]
    fn vehicle_validator_accepts_a_complete_core_hierarchy() {
        let frame = |name: &str, parent: i32| {
            identity_vehicle_frame(name.to_string(), parent, V3::default())
        };
        let raw = RawMesh {
            vertices: vec![
                V3::default(),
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
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            materials: vec![RawMaterial {
                color: V3 {
                    x: 60.0 / 255.0,
                    y: 1.0,
                    z: 0.0,
                },
                ..RawMaterial::default()
            }],
            frames: vec![
                frame("testcar", -1),
                frame("chassis_dummy", 0),
                frame("chassis", 1),
                frame("wheel_lf_dummy", 0),
                frame("wheel_rf_dummy", 0),
                frame("wheel_lb_dummy", 0),
                frame("wheel_rb_dummy", 0),
                frame("chassis_vlo", 0),
            ],
            components: vec![
                RawMeshComponent {
                    name: "chassis".to_string(),
                    frame_index: Some(2),
                    vertex_start: 0,
                    vertex_end: 3,
                    tri_start: 0,
                    tri_end: 1,
                    breakable: None,
                },
                RawMeshComponent {
                    name: "chassis_vlo".to_string(),
                    frame_index: Some(7),
                    vertex_start: 0,
                    vertex_end: 3,
                    tri_start: 0,
                    tri_end: 1,
                    breakable: None,
                },
            ],
            ..RawMesh::default()
        };

        assert!(
            vehicle_validation_issues(&raw)
                .iter()
                .all(|issue| issue.severity != VehicleValidationSeverity::Error)
        );
    }

    #[test]
    fn replacing_vehicle_vlo_keeps_high_detail_component_ranges_valid() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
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
            ],
            triangles: vec![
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
                    material: 0,
                },
            ],
            components: vec![
                RawMeshComponent {
                    name: "chassis".to_string(),
                    vertex_start: 0,
                    vertex_end: 3,
                    tri_start: 0,
                    tri_end: 1,
                    ..RawMeshComponent::default()
                },
                RawMeshComponent {
                    name: "chassis_vlo".to_string(),
                    vertex_start: 3,
                    vertex_end: 6,
                    tri_start: 1,
                    tri_end: 2,
                    ..RawMeshComponent::default()
                },
            ],
            ..RawMesh::default()
        };

        remove_existing_vehicle_vlo(&mut raw);

        assert_eq!(raw.triangles.len(), 1);
        assert_eq!(raw.vertices.len(), 3);
        assert_eq!(raw.components.len(), 1);
        assert_eq!(raw.components[0].tri_start, 0);
        assert_eq!(raw.components[0].tri_end, 1);
        assert_eq!(raw.components[0].vertex_start, 0);
        assert_eq!(raw.components[0].vertex_end, 3);
    }

    #[test]
    fn installed_chassis_vlo_round_trips_as_an_embedded_vehicle_component() {
        let triangle = Tri {
            a: 0,
            b: 1,
            c: 2,
            material: 0,
        };
        let vertices = vec![
            V3::default(),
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
        ];
        let mut raw = RawMesh {
            vertices: vertices.clone(),
            triangles: vec![triangle],
            frames: vec![
                identity_vehicle_frame("testcar".to_string(), -1, V3::default()),
                identity_vehicle_frame("chassis_dummy".to_string(), 0, V3::default()),
                identity_vehicle_frame("chassis".to_string(), 1, V3::default()),
            ],
            components: vec![RawMeshComponent {
                name: "chassis".to_string(),
                frame_index: Some(2),
                vertex_start: 0,
                vertex_end: 3,
                tri_start: 0,
                tri_end: 1,
                breakable: None,
            }],
            ..RawMesh::default()
        };
        let vlo = RawMesh {
            vertices,
            triangles: vec![triangle],
            ..RawMesh::default()
        };

        install_vehicle_vlo(&mut raw, &vlo);
        let reparsed = parse_dff_mesh(&write_normalized_dff(&raw, "testcar").unwrap());

        let component = reparsed
            .components
            .iter()
            .find(|component| component.name == "chassis_vlo")
            .expect("chassis_vlo component");
        let frame = component
            .frame_index
            .and_then(|index| reparsed.frames.get(index))
            .expect("chassis_vlo frame");
        assert_eq!(frame.name, "chassis_vlo");
        assert_eq!(frame.parent, 0);
    }

    #[test]
    fn selected_faces_separate_into_a_same_dff_internal_element() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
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
                V3 {
                    x: 3.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 3.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            triangles: vec![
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
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        let result =
            separate_raw_internal_element(&mut raw, &BTreeSet::from([1]), "wheel_rf", "testcar")
                .unwrap();

        assert_eq!(raw.components.len(), 2);
        assert_eq!(raw.components[0].tri_start..raw.components[0].tri_end, 0..1);
        assert_eq!(raw.components[1].tri_start..raw.components[1].tri_end, 1..2);
        assert_eq!(raw.components[1].name, "wheel_rf");
        assert_eq!(result.component_index, 1);
        assert_eq!(result.faces, 1..2);
        assert_eq!(raw.frames[result.frame_index].parent, 0);
        assert!((raw.frames[result.frame_index].pos.x - 3.5).abs() < 0.001);
    }

    #[test]
    fn internal_pivot_position_and_axes_round_trip_without_moving_geometry() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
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
                V3 {
                    x: 3.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 3.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            triangles: vec![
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
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };
        let expected = raw.vertices.clone();
        let result =
            separate_raw_internal_element(&mut raw, &BTreeSet::from([1]), "wheel_rf", "testcar")
                .unwrap();
        let frame = &mut raw.frames[result.frame_index];
        frame.pos = V3 {
            x: 9.0,
            y: -2.0,
            z: 1.0,
        };
        frame.right = V3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        };
        frame.up = V3 {
            x: -1.0,
            y: 0.0,
            z: 0.0,
        };
        frame.at = V3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };

        let parsed = parse_dff_mesh(&write_normalized_dff(&raw, "testcar").unwrap());

        for vertex in expected {
            assert!(parsed.vertices.iter().any(|candidate| {
                (candidate.x - vertex.x).abs() < 0.001
                    && (candidate.y - vertex.y).abs() < 0.001
                    && (candidate.z - vertex.z).abs() < 0.001
            }));
        }
        assert!(
            parsed
                .components
                .iter()
                .any(|component| component.name == "wheel_rf")
        );
    }

    #[test]
    fn internal_element_names_are_renderware_safe() {
        assert_eq!(
            sanitize_internal_element_name(" Front Right Wheel! "),
            "Front_Right_Wheel"
        );
        assert!(sanitize_internal_element_name("abcdefghijklmnopqrstuvwxyz").len() <= 23);
    }

    #[test]
    fn two_edge_bridge_uses_shortest_total_connectors_without_a_bow_tie() {
        let points = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(6.0, 3.0, 0.0),
            Vec3::new(7.4, 3.0, 0.0),
            Vec3::new(10.5, 0.0, 0.0),
        ];

        let indices = bridge_edge_indices(Vec3::new(5.0, 1.0, 10.0), (0, 1), (2, 3), |index| {
            points.get(index).copied()
        })
        .unwrap();
        let boundary = (0..4)
            .map(|index| editing_edge_key(indices[index], indices[(index + 1) % 4]))
            .collect::<BTreeSet<_>>();

        assert!(boundary.contains(&editing_edge_key(0, 3)));
        assert!(boundary.contains(&editing_edge_key(1, 2)));
        assert!(!boundary.contains(&editing_edge_key(0, 2)));
        assert!(!boundary.contains(&editing_edge_key(1, 3)));
    }

    #[test]
    fn make_face_collapses_uv_seam_records_at_the_same_visible_position() {
        let raw = RawMesh {
            vertices: vec![
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            ..RawMesh::default()
        };
        let selected = BTreeSet::from([0, 1, 2, 3]);

        assert_eq!(
            unique_raw_vertex_positions(&raw, &selected, Some(2)),
            BTreeSet::from([0, 2, 3])
        );
    }

    #[test]
    fn make_face_triangulates_a_concave_five_vertex_boundary() {
        let points = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(3.0, 3.0, 0.0),
            Vec3::new(1.5, 1.0, 0.0),
            Vec3::new(0.0, 3.0, 0.0),
        ];
        let triangles =
            triangulate_dff_polygon(&[0, 1, 2, 3, 4], |index| points.get(index).copied()).unwrap();

        assert_eq!(triangles.len(), 3);
        assert_eq!(
            triangles.iter().flatten().copied().collect::<BTreeSet<_>>(),
            BTreeSet::from([0, 1, 2, 3, 4])
        );
    }

    #[test]
    fn created_face_uvs_continue_the_closest_matching_surface() {
        let mut raw = RawMesh {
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
                    x: 3.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 1.5,
                    y: 0.5,
                    z: 0.0,
                },
            ],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2::default(),
                V2::default(),
                V2::default(),
                V2::default(),
                V2::default(),
            ],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 4,
            }],
            ..RawMesh::default()
        };

        let (_, count) = append_dff_polygon_fill(&mut raw, &[3, 4, 5, 6, 7], 4).unwrap();

        assert_eq!(count, 3);
        for index in 3..8 {
            assert!((raw.uvs[index].u - raw.vertices[index].x).abs() < 0.0001);
            assert!((raw.uvs[index].v - raw.vertices[index].y).abs() < 0.0001);
        }
    }

    #[test]
    fn created_face_gets_independent_coherent_uvs_when_reusing_vertices() {
        let mut raw = RawMesh {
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
                V3 {
                    x: 4.0,
                    y: 0.0,
                    z: 0.0,
                },
            ],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 20.0, v: -8.0 },
                V2 { u: -12.0, v: 15.0 },
                V2 { u: 30.0, v: 30.0 },
                V2 { u: 7.0, v: 7.0 },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 4,
                },
                Tri {
                    a: 3,
                    b: 4,
                    c: 6,
                    material: 5,
                },
                Tri {
                    a: 3,
                    b: 6,
                    c: 5,
                    material: 5,
                },
            ],
            ..RawMesh::default()
        };
        let old_uvs = raw.uvs.clone();
        let old_vertex_count = raw.vertices.len();

        let (first, count) = append_dff_polygon_fill(&mut raw, &[3, 4, 5], 4).unwrap();

        assert_eq!(count, 1);
        assert_eq!(&raw.uvs[..old_vertex_count], old_uvs.as_slice());
        let created = raw_triangle_indices(&raw, first).unwrap();
        assert!(created.iter().all(|index| *index >= old_vertex_count));
        for index in created {
            assert!((raw.uvs[index].u - raw.vertices[index].x).abs() < 0.0001);
            assert!((raw.uvs[index].v - raw.vertices[index].y).abs() < 0.0001);
        }
    }

    #[test]
    fn validation_slicer_defaults_to_200_units() {
        assert_eq!(default_oversized_chunk_size(), "200");
    }

    #[test]
    fn ensuring_a_minimum_material_slot_count_never_discards_later_materials() {
        let textures = [
            "trava02", "1skprec3", "1skala4", "1prechod", "1silnice", "betzed1",
        ]
        .map(str::to_string)
        .to_vec();
        let mut raw = RawMesh {
            material_textures: textures.clone(),
            materials: vec![RawMaterial::default(); textures.len()],
            material_animations: vec![DffMaterialAnim::default(); textures.len()],
            ..RawMesh::default()
        };

        ensure_dff_material_slots(&mut raw, 1);

        assert_eq!(raw.material_textures, textures);
        assert_eq!(raw.materials.len(), 6);
        assert_eq!(raw.material_animations.len(), 6);
    }

    #[test]
    fn selected_edge_inherits_the_material_from_its_picked_face() {
        let raw = RawMesh {
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 2,
                },
                Tri {
                    a: 1,
                    b: 0,
                    c: 3,
                    material: 5,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(dff_edge_material(&raw, (0, 1), Some(1)), Some(5));
        assert_eq!(dff_edge_material(&raw, (0, 1), Some(0)), Some(2));
    }

    fn boolean_test_triangle() -> RawMesh {
        RawMesh {
            vertices: vec![
                V3 {
                    x: -2.0,
                    y: -1.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: -1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 0.0,
                },
            ],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.5, v: 1.0 },
            ],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 7,
            }],
            ..RawMesh::default()
        }
    }

    #[test]
    fn boolean_box_clips_faces_and_interpolates_vertex_streams() {
        let mut raw = boolean_test_triangle();
        let cutter = DffBooleanBox {
            center: V3::default(),
            half_extents: V3 {
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
        };

        assert_eq!(apply_dff_boolean_box(&mut raw, cutter), 1);
        assert!(raw.triangles.len() > 1);
        assert!(raw.vertices.len() > 3);
        assert!(
            raw.vertices
                .iter()
                .skip(3)
                .any(|vertex| (vertex.x.abs() - 0.5).abs() < 0.0001)
        );
        for (vertex, uv) in raw.vertices.iter().zip(&raw.uvs) {
            assert!((uv.u - (vertex.x + 2.0) / 4.0).abs() < 0.0001);
        }
        assert!(raw.triangles.iter().all(|triangle| triangle.material == 7));
    }

    #[test]
    fn boolean_box_leaves_non_intersecting_faces_untouched() {
        let mut raw = boolean_test_triangle();
        let original = raw.clone();
        let cutter = DffBooleanBox {
            center: V3 {
                x: 10.0,
                y: 10.0,
                z: 10.0,
            },
            half_extents: V3 {
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
        };

        assert_eq!(apply_dff_boolean_box(&mut raw, cutter), 0);
        assert!(raw == original);
    }

    #[test]
    fn edge_pick_segment_parameter_clamps_to_the_visible_line() {
        let a = vec2(10.0, 20.0);
        let b = vec2(30.0, 20.0);

        assert_eq!(closest_segment_parameter(vec2(0.0, 20.0), a, b), 0.0);
        assert_eq!(closest_segment_parameter(vec2(40.0, 20.0), a, b), 1.0);
        assert!((closest_segment_parameter(vec2(15.0, 28.0), a, b) - 0.25).abs() < 0.0001);
        assert_eq!(closest_segment_parameter(vec2(12.0, 22.0), a, a), 0.0);
    }

    #[test]
    fn uv_editor_screen_transform_round_trips_with_zoom_and_pan() {
        let editor = DffUvEditorState {
            zoom: 2.5,
            pan: vec2(31.0, -17.0),
            texture_aspect: 2.0,
            ..DffUvEditorState::default()
        };
        let view = Rect::new(100.0, 50.0, 640.0, 480.0);
        let source = V2 {
            u: 0.375,
            v: 0.8125,
        };

        let screen = dff_uv_to_screen(view, &editor, source);
        let restored = dff_uv_from_screen(view, &editor, screen);

        assert!((source.u - restored.u).abs() < 0.00001);
        assert!((source.v - restored.v).abs() < 0.00001);
        let size = dff_uv_editor_base_size(view, editor.texture_aspect);
        assert!((size.x / size.y - 2.0).abs() < 0.00001);
    }

    #[test]
    fn uv_editor_scroll_zoom_keeps_uv_under_cursor() {
        let mut editor = DffUvEditorState::default();
        let view = Rect::new(100.0, 50.0, 640.0, 480.0);
        let cursor = vec2(317.0, 221.0);
        let before = dff_uv_from_screen(view, &editor, cursor);

        zoom_dff_uv_editor(&mut editor, view, cursor, 1.15);

        let after = dff_uv_from_screen(view, &editor, cursor);
        assert!(editor.zoom > 1.0);
        let anchored = dff_uv_to_screen(view, &editor, before);
        assert!(anchored.distance(cursor) <= 1.0);
        assert!((before.u - after.u).abs() < 0.005);
        assert!((before.v - after.v).abs() < 0.005);
    }

    #[test]
    fn uv_editor_edge_commands_snap_to_material_bounds() {
        let source = vec![
            V2 { u: 0.2, v: 0.3 },
            V2 { u: 0.8, v: 0.9 },
            V2 { u: 2.0, v: 2.0 },
        ];
        let selected = BTreeSet::from([0, 1]);
        for (edge, expected) in [
            (DffUvAlignEdge::Left, 0.0),
            (DffUvAlignEdge::Right, 1.0),
            (DffUvAlignEdge::Top, 0.0),
            (DffUvAlignEdge::Bottom, 1.0),
        ] {
            let mut raw = RawMesh {
                uvs: source.clone(),
                ..RawMesh::default()
            };
            assert_eq!(
                snap_raw_uv_selection_to_material_edge(&mut raw, &selected, edge),
                2
            );
            for index in &selected {
                let value = match edge {
                    DffUvAlignEdge::Left | DffUvAlignEdge::Right => raw.uvs[*index].u,
                    DffUvAlignEdge::Top | DffUvAlignEdge::Bottom => raw.uvs[*index].v,
                };
                assert_eq!(value, expected);
            }
            assert_eq!(raw.uvs[2], source[2]);
        }
    }

    #[test]
    fn uv_editor_merge_places_every_selected_point_at_average() {
        let mut raw = RawMesh {
            uvs: vec![
                V2 { u: 0.0, v: 0.25 },
                V2 { u: 1.0, v: 0.75 },
                V2 { u: 9.0, v: 9.0 },
            ],
            ..RawMesh::default()
        };

        assert_eq!(merge_raw_uv_selection(&mut raw, &BTreeSet::from([0, 1])), 2);
        assert_eq!(raw.uvs[0], V2 { u: 0.5, v: 0.5 });
        assert_eq!(raw.uvs[1], V2 { u: 0.5, v: 0.5 });
        assert_eq!(raw.uvs[2], V2 { u: 9.0, v: 9.0 });
    }

    #[test]
    fn uv_editor_blend_averages_connected_neighbors_simultaneously() {
        let mut raw = RawMesh {
            uvs: vec![
                V2 { u: 9.0, v: 9.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 1.0, v: 1.0 },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 3,
                    c: 2,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(
            blend_raw_uv_selection_with_neighbors(
                &mut raw,
                &BTreeSet::from([0]),
                &BTreeSet::from([0, 1]),
            ),
            2
        );
        assert_eq!(raw.uvs[0], V2 { u: 0.5, v: 0.5 });
        // Vertex 1 uses the original UV of selected vertex 0 and never the
        // just-blended value, making multi-point smoothing deterministic.
        assert_eq!(raw.uvs[1], V2 { u: 4.5, v: 5.0 });
        assert_eq!(raw.uvs[2], V2 { u: 0.0, v: 1.0 });
    }

    #[test]
    fn uv_editor_blend_ignores_neighbors_on_hidden_faces() {
        let mut raw = RawMesh {
            uvs: vec![
                V2 { u: 4.0, v: 4.0 },
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 100.0, v: 100.0 },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 0,
                    b: 2,
                    c: 3,
                    material: 1,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(
            blend_raw_uv_selection_with_neighbors(
                &mut raw,
                &BTreeSet::from([0]),
                &BTreeSet::from([0]),
            ),
            1
        );
        assert_eq!(raw.uvs[0], V2 { u: 0.5, v: 0.0 });
    }

    #[test]
    fn uv_face_blend_detaches_shared_corners_and_preserves_other_faces() {
        let mut raw = RawMesh {
            vertices: vec![V3::default(); 4],
            uvs: vec![
                V2 { u: 9.0, v: 9.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 1.0, v: 1.0 },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 3,
                    c: 2,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };
        let untouched_uvs = raw.uvs.clone();

        let (changed, split_count, selected) =
            blend_raw_uv_faces_with_neighbors(&mut raw, &BTreeSet::from([0]));

        assert_eq!(changed, 3);
        assert_eq!(split_count, 2);
        assert_eq!(selected.len(), 3);
        assert_eq!(
            [raw.triangles[1].a, raw.triangles[1].b, raw.triangles[1].c],
            [1, 3, 2]
        );
        assert_eq!(raw.uvs[1], untouched_uvs[1]);
        assert_eq!(raw.uvs[2], untouched_uvs[2]);
        assert_eq!(raw.uvs[3], untouched_uvs[3]);
    }

    #[test]
    fn uv_editor_quick_transforms_use_selection_center() {
        let source = vec![
            V2 { u: 0.0, v: 0.0 },
            V2 { u: 2.0, v: 0.0 },
            V2 { u: 2.0, v: 1.0 },
            V2 { u: 0.0, v: 1.0 },
            V2 { u: 9.0, v: 9.0 },
        ];
        let selected = BTreeSet::from([0, 1, 2, 3]);

        let mut rotated = RawMesh {
            uvs: source.clone(),
            ..RawMesh::default()
        };
        assert_eq!(
            quick_transform_raw_uv_selection(
                &mut rotated,
                &selected,
                DffUvQuickTransform::Rotate90,
            ),
            4
        );
        assert_eq!(rotated.uvs[0], V2 { u: 1.5, v: -0.5 });
        assert_eq!(rotated.uvs[2], V2 { u: 0.5, v: 1.5 });

        let mut mirrored_x = RawMesh {
            uvs: source.clone(),
            ..RawMesh::default()
        };
        quick_transform_raw_uv_selection(&mut mirrored_x, &selected, DffUvQuickTransform::MirrorX);
        assert_eq!(mirrored_x.uvs[0], source[1]);
        assert_eq!(mirrored_x.uvs[2], source[3]);

        let mut mirrored_y = RawMesh {
            uvs: source.clone(),
            ..RawMesh::default()
        };
        quick_transform_raw_uv_selection(&mut mirrored_y, &selected, DffUvQuickTransform::MirrorY);
        assert_eq!(mirrored_y.uvs[0], source[3]);
        assert_eq!(mirrored_y.uvs[2], source[1]);
        assert_eq!(mirrored_y.uvs[4], source[4]);
    }

    #[test]
    fn uv_editor_numeric_scale_accepts_integer_decimal_and_fractional_values() {
        let mut typed = String::new();
        assert!(!append_dff_uv_numeric_char(&mut typed, 'y'));
        assert!(append_dff_uv_numeric_char(&mut typed, '2'));
        assert!(append_dff_uv_numeric_char(&mut typed, '.'));
        assert!(append_dff_uv_numeric_char(&mut typed, '5'));
        assert!(!append_dff_uv_numeric_char(&mut typed, '.'));
        assert_eq!(typed, "2.5");

        assert_eq!(dff_uv_scale_multiplier("2"), Some(2.0));
        assert_eq!(dff_uv_scale_multiplier("2.3"), Some(2.3));
        assert_eq!(dff_uv_scale_multiplier("0.5"), Some(0.5));
        assert_eq!(dff_uv_scale_multiplier(".5"), Some(0.5));
        assert_eq!(dff_uv_scale_multiplier("-1"), Some(-1.0));
        assert_eq!(dff_uv_scale_multiplier(""), None);
        assert_eq!(dff_uv_scale_multiplier("."), None);

        let start = V2 { u: 0.25, v: 0.25 };
        let center = V2 { u: 0.5, v: 0.5 };
        assert_eq!(
            scale_dff_uv_from_center(start, center, 2.0, DffUvAxis::V),
            V2 { u: 0.25, v: 0.0 }
        );
        assert_eq!(
            scale_dff_uv_from_center(start, center, 0.5, DffUvAxis::U),
            V2 { u: 0.375, v: 0.25 }
        );
    }

    #[test]
    fn uv_editor_y_split_shortcut_yields_to_an_active_transform() {
        assert!(dff_uv_split_shortcut_available(false));
        assert!(!dff_uv_split_shortcut_available(true));
    }

    #[test]
    fn uv_editor_split_duplicates_attributes_and_only_redirects_selected_faces() {
        let mut raw = RawMesh {
            vertices: vec![V3::default(); 4],
            normals: vec![V3::default(); 4],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 1.0, v: 1.0 },
            ],
            secondary_uvs: vec![vec![V2::default(); 4]],
            prelit_colors: vec![V3::default(); 4],
            prelit_alphas: vec![1.0; 4],
            night_prelit_colors: vec![V3::default(); 4],
            night_prelit_alphas: vec![1.0; 4],
            light_flags: vec![false; 4],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 3,
                    c: 2,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        let selected =
            split_raw_uv_selection(&mut raw, &BTreeSet::from([0]), &BTreeSet::from([1, 2]));

        assert_eq!(raw.vertices.len(), 6);
        assert_eq!(raw.normals.len(), 6);
        assert_eq!(raw.uvs.len(), 6);
        assert_eq!(raw.secondary_uvs[0].len(), 6);
        assert_eq!(raw.triangles[0].a, 0);
        assert_eq!([raw.triangles[0].b, raw.triangles[0].c], [4, 5]);
        assert_eq!([raw.triangles[1].a, raw.triangles[1].c], [1, 2]);
        assert_eq!(selected, BTreeSet::from([4, 5]));
        assert_eq!(raw.uvs[4], raw.uvs[1]);
        assert_eq!(raw.uvs[5], raw.uvs[2]);
    }

    #[test]
    fn uv_editor_hit_testing_distinguishes_edges_and_faces() {
        let a = vec2(0.0, 0.0);
        let b = vec2(100.0, 0.0);
        let c = vec2(0.0, 100.0);

        assert!(dff_uv_point_segment_distance(vec2(50.0, 4.0), a, b) < 5.0);
        assert!(dff_uv_point_in_triangle(vec2(25.0, 25.0), a, b, c));
        assert!(!dff_uv_point_in_triangle(vec2(80.0, 80.0), a, b, c));
    }

    #[test]
    fn uv_editor_gizmo_hit_testing_selects_move_axes_and_rotation() {
        let center = vec2(100.0, 100.0);

        assert_eq!(
            dff_uv_gizmo_hit(center, center),
            Some(DffUvGizmoHit::MoveFree)
        );
        assert_eq!(
            dff_uv_gizmo_hit(center, center + vec2(60.0, 2.0)),
            Some(DffUvGizmoHit::MoveU)
        );
        assert_eq!(
            dff_uv_gizmo_hit(center, center + vec2(2.0, 60.0)),
            Some(DffUvGizmoHit::MoveV)
        );
        assert_eq!(
            dff_uv_gizmo_hit(center, center + vec2(-42.0, 0.0)),
            Some(DffUvGizmoHit::Rotate)
        );
        assert_eq!(dff_uv_gizmo_hit(center, center + vec2(90.0, 90.0)), None);
    }

    #[test]
    fn uv_editor_repeat_preview_covers_visible_integer_tiles() {
        let view = Rect::new(100.0, 50.0, 640.0, 480.0);
        let mut editor = DffUvEditorState::default();
        assert_eq!(dff_uv_visible_texture_tiles(view, &editor), (0, 0, 0, 0));

        editor.repeat_texture = true;
        assert_eq!(dff_uv_visible_texture_tiles(view, &editor), (-1, 1, 0, 0));
    }

    #[test]
    fn uv_editor_material_scope_excludes_other_material_vertices() {
        let raw = RawMesh {
            vertices: vec![V3::default(); 6],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 4,
                    material: 1,
                },
                Tri {
                    a: 3,
                    b: 4,
                    c: 5,
                    material: 1,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(dff_uv_material_vertices(&raw, 0), BTreeSet::from([0, 1, 2]));
        assert_eq!(
            dff_uv_material_vertices(&raw, 1),
            BTreeSet::from([2, 3, 4, 5])
        );
    }

    #[test]
    fn uv_editor_face_scope_excludes_unselected_faces_of_same_material() {
        let raw = RawMesh {
            vertices: vec![V3::default(); 6],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 4,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 4,
                    c: 5,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(
            dff_uv_face_vertices(&raw, &BTreeSet::from([1])),
            BTreeSet::from([2, 3, 4])
        );
        assert_eq!(
            dff_uv_face_vertices(&raw, &BTreeSet::from([0, 2])),
            BTreeSet::from([0, 1, 2, 4, 5])
        );
    }

    #[test]
    fn uv_editor_linked_selection_stays_on_seed_island_and_material() {
        let raw = RawMesh {
            vertices: vec![V3::default(); 9],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 0,
                    material: 0,
                },
                Tri {
                    a: 4,
                    b: 5,
                    c: 6,
                    material: 0,
                },
                Tri {
                    a: 3,
                    b: 7,
                    c: 8,
                    material: 1,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(
            dff_uv_linked_vertices_in_faces(&raw, &BTreeSet::from([0, 1, 2]), &BTreeSet::from([1])),
            BTreeSet::from([0, 1, 2, 3])
        );
        assert_eq!(
            dff_uv_linked_vertices_in_faces(&raw, &BTreeSet::from([0, 1, 2]), &BTreeSet::from([5])),
            BTreeSet::from([4, 5, 6])
        );
    }

    #[test]
    fn dff_mesh_tooltips_cover_every_action() {
        for label in [
            "Import + Set Texture",
            "Add Vertex",
            "Add Plane",
            "Add Cube",
            "Make Face",
            "Delete Face",
            "Extrude Selection",
            "Subdivide",
            "Knife",
            "Duplicate Faces",
            "Shade Flat",
            "Shade Smooth",
            "Mark Sharp",
            "Area Average",
            "Flip Selected",
            "Show Normals",
            "Delete Vertex",
            "Merge Selected",
            "Merge by Distance",
            "Duplicate Material",
            "Delete Mat Faces",
            "Select Internal Element",
            "Separate Internal Element",
            "Pivot: Selection",
            "Pivot: Element",
            "Pivot: Origin",
            "Rotate Internal Pivot",
            "Separate from Object",
            "Split Material Limit",
            "Pivot to Selection",
            "Pivot to Bounds",
        ] {
            assert!(
                !dff_mesh_tooltip(label).is_empty(),
                "missing tooltip for {label}"
            );
        }
    }

    #[test]
    fn dff_normal_rebuild_weights_faces_by_surface_area() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 0,
                    b: 3,
                    c: 4,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        recalc_raw_normals(&mut raw);

        let shared = raw.normals[0];
        assert!(shared.z < -0.9, "large face should dominate: {shared:?}");
        assert!(
            shared.x < -0.2,
            "small face should still contribute: {shared:?}"
        );
    }

    fn split_normal_test_mesh(normals: [V3; 2]) -> RawMesh {
        RawMesh {
            vertices: vec![
                V3::default(),
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3::default(),
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
            ],
            normals: vec![
                normals[0], normals[0], normals[0], normals[1], normals[1], normals[1],
            ],
            triangles: vec![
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
                    material: 0,
                },
            ],
            ..RawMesh::default()
        }
    }

    fn split_edge_test_mesh(normals: [V3; 2]) -> RawMesh {
        RawMesh {
            // The two faces share geometric edge A-B but use independent DFF
            // vertices, as stock assets do for UV seams and hard normals.
            vertices: vec![
                V3::default(),
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3::default(),
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
            ],
            normals: vec![
                normals[0], normals[0], normals[0], normals[1], normals[1], normals[1],
            ],
            uvs: vec![V2::default(); 6],
            triangles: vec![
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
                    material: 0,
                },
            ],
            ..RawMesh::default()
        }
    }

    #[test]
    fn inferred_sharp_edges_detect_split_authored_normals() {
        let raw = split_edge_test_mesh([
            V3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            V3 {
                x: -1.0,
                y: 0.0,
                z: 0.0,
            },
        ]);

        assert_eq!(inferred_dff_sharp_edges(&raw).len(), 1);
    }

    #[test]
    fn inferred_sharp_edges_ignore_smooth_uv_seams() {
        let smooth = V3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        let raw = split_edge_test_mesh([smooth, smooth]);

        assert!(inferred_dff_sharp_edges(&raw).is_empty());
    }

    #[test]
    fn standard_dff_sharp_edge_survives_round_trip_and_normal_rebuild() {
        let raw = split_edge_test_mesh([
            V3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            V3 {
                x: -1.0,
                y: 0.0,
                z: 0.0,
            },
        ]);
        let bytes = write_normalized_dff(&raw, "stock_split_normals").unwrap();
        let mut imported = parse_dff_mesh(&bytes);

        assert_eq!(inferred_dff_sharp_edges(&imported).len(), 1);
        recalc_raw_normals(&mut imported);
        assert_eq!(inferred_dff_sharp_edges(&imported).len(), 1);
    }

    #[test]
    fn normal_rebuild_keeps_matching_split_normals_smooth() {
        let smooth = V3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let mut raw = split_normal_test_mesh([smooth, smooth]);

        recalc_raw_normals(&mut raw);

        assert_eq!(raw.normals[0], raw.normals[3]);
        assert!(raw.normals[0].z < -0.9);
        assert!(raw.normals[0].x < -0.2);
    }

    #[test]
    fn normal_rebuild_preserves_authored_hard_split() {
        let mut raw = split_normal_test_mesh([
            V3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            V3 {
                x: -1.0,
                y: 0.0,
                z: 0.0,
            },
        ]);

        recalc_raw_normals(&mut raw);

        assert!(raw.normals[0].z < -0.99);
        assert!(raw.normals[0].x.abs() < 0.01);
        assert!(raw.normals[3].x < -0.99);
        assert!(raw.normals[3].z.abs() < 0.01);
    }

    #[test]
    fn first_authored_vertex_does_not_create_black_prelight_streams() {
        let mut raw = RawMesh::default();

        let index = raw_append_vertex_average(&mut raw, &[]);

        assert_eq!(index, 0);
        assert_eq!(raw.vertices.len(), 1);
        assert_eq!(raw.normals.len(), 1);
        assert_eq!(raw.uvs.len(), 1);
        assert!(raw.prelit_colors.is_empty());
        assert!(raw.prelit_alphas.is_empty());
        assert!(raw.night_prelit_colors.is_empty());
        assert!(raw.night_prelit_alphas.is_empty());
        assert!(raw.light_flags.is_empty());
    }

    #[test]
    fn source_less_vertex_in_existing_prelight_streams_is_visible() {
        let mut raw = RawMesh {
            vertices: vec![V3::default()],
            normals: vec![V3::default()],
            uvs: vec![V2::default()],
            prelit_colors: vec![V3::default()],
            prelit_alphas: vec![0.25],
            night_prelit_colors: vec![V3::default()],
            night_prelit_alphas: vec![0.5],
            light_flags: vec![true],
            ..RawMesh::default()
        };

        let index = raw_append_vertex_average(&mut raw, &[]);

        assert_eq!(index, 1);
        assert_eq!(raw.prelit_colors[index], neutral_vertex_color());
        assert_eq!(raw.prelit_alphas[index], 1.0);
        assert_eq!(raw.night_prelit_colors[index], neutral_vertex_color());
        assert_eq!(raw.night_prelit_alphas[index], 1.0);
        assert!(!raw.light_flags[index]);
    }

    #[test]
    fn dff_and_col_editor_tooltips_cover_every_control() {
        for key in [
            "select.vertex",
            "select.edge",
            "select.face",
            "select.box_mode",
            "select.box_distance",
            "dff.add_2dfx",
            "dff.delete_2dfx",
            "dff.2dfx_type",
            "dff.2dfx_payload",
            "dff.corona_preset",
            "dff.regenerate_coronas",
            "dff.generate_fractures",
            "dff.manual_fracture",
            "dff.fracture_origin",
            "dff.clear_fractures",
            "dff.simulate_fractures",
            "dff.texture_preview",
            "dff.texture_rename",
            "dff.texture_duplicate",
            "dff.material_use_txd",
            "dff.material_import",
            "dff.material_select_faces",
            "dff.material_new_faces",
            "dff.material_assign_faces",
            "dff.material_remove_unused",
            "dff.material_color",
            "dff.material_color_preset",
            "dff.material_alpha_preset",
            "dff.material_surface",
            "dff.collision_material",
            "dff.shadow_toggle",
            "dff.shadow_scope",
            "dff.emitter_toggle",
            "dff.emitter_source",
            "dff.emitter_scope",
            "dff.emitter_cast_mode",
            "dff.emitter_shadows",
            "dff.emitter_grouping",
            "dff.emitter_direction",
            "dff.emitter_day",
            "dff.emitter_night",
            "dff.emitter_inversed",
            "dff.emitter_brightness",
            "dff.emitter_falloff",
            "dff.emitter_temperature",
            "dff.emitter_color",
            "dff.face_texture_txd",
            "dff.face_texture_import",
            "dff.anim_assign",
            "dff.anim_clear",
            "dff.anim_continuous",
            "dff.anim_speed",
            "dff.anim_motion",
            "dff.uv_editor",
            "dff.uv_close",
            "dff.uv_select_all",
            "dff.uv_grid_snap",
            "dff.uv_vertex_snap",
            "dff.uv_snap_less",
            "dff.uv_snap_more",
            "dff.uv_zoom_out",
            "dff.uv_zoom_in",
            "dff.uv_align_left",
            "dff.uv_align_right",
            "dff.uv_align_top",
            "dff.uv_align_bottom",
            "dff.uv_fit",
            "dff.uv_repeat",
            "dff.uv_nudge",
            "dff.uv_scale",
            "dff.uv_rotate",
            "dff.uv_blend_neighbors",
            "dff.uv_unwrap_face",
            "dff.uv_unwrap_material",
            "dff.uv_face_aligned",
            "dff.uv_box_face",
            "dff.uv_box_material",
            "dff.uv_cliff_face",
            "dff.uv_cliff_material",
            "dff.cutter_add",
            "dff.cutter_apply",
            "dff.cutter_clear",
            "dff.cutter_resize",
            "dff.generate_lod",
            "dff.vehicle_convert",
            "dff.vehicle_validate",
            "dff.vehicle_dummy",
            "dff.vehicle_collision",
            "dff.vehicle_vlo",
            "dff.vehicle_material",
            "dff.optimize",
            "dff.pair_txd",
            "dff.generate_collision",
            "dff.flip_normals",
            "dff.stage",
            "col.overlay_toggle",
            "col.overlay_pick",
            "col.overlay_regenerate",
            "col.overlay_clear",
            "col.safe",
            "col.generation_mode",
            "col.layer",
            "col.generate_shadow",
            "col.add_sphere",
            "col.add_box",
            "col.fit_box_to_object",
            "col.add_capsule",
            "col.duplicate_primitive",
            "col.box_pick",
            "col.capsule_edges",
            "col.material",
            "col.light",
            "col.select_material",
            "col.primitive_size",
            "col.primitive_rotation",
            "col.vertex_position",
            "col.delete",
            "col.make_face",
            "col.flip_face",
            "col.merge_distance",
            "col.optimize",
            "col.cleanup",
            "col.validate",
            "col.stage",
        ] {
            assert!(!editor_tooltip(key).is_empty(), "missing tooltip for {key}");
        }
    }

    #[test]
    fn face_aligned_unwrap_averages_rotated_top_and_bottom_edges() {
        let angle = 35.0_f32.to_radians();
        let along = V3 {
            x: angle.cos(),
            y: angle.sin(),
            z: 0.0,
        };
        let point = |across: f32, height: f32| V3 {
            x: along.x * across,
            y: along.y * across,
            z: height,
        };
        let mut raw = RawMesh {
            // The lower and upper edges lean by equal amounts in opposite
            // directions. Their average direction is the rotated `along` axis.
            vertices: vec![
                point(-1.0, 0.0),
                point(1.0, 0.2),
                point(1.0, 2.0),
                point(-1.0, 2.2),
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 0,
                    b: 2,
                    c: 3,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };
        let vertices = BTreeSet::from([0, 1, 2, 3]);
        let faces = BTreeSet::from([0, 1]);

        assert_eq!(
            face_aligned_unwrap_raw_vertices(&mut raw, &vertices, &faces),
            4
        );
        assert!((raw.uvs[0].u - raw.uvs[3].u).abs() < 0.0001);
        assert!((raw.uvs[1].u - raw.uvs[2].u).abs() < 0.0001);

        let uv_width = raw
            .uvs
            .iter()
            .map(|uv| uv.u)
            .fold(f32::NEG_INFINITY, f32::max)
            - raw.uvs.iter().map(|uv| uv.u).fold(f32::INFINITY, f32::min);
        let uv_height = raw
            .uvs
            .iter()
            .map(|uv| uv.v)
            .fold(f32::NEG_INFINITY, f32::max)
            - raw.uvs.iter().map(|uv| uv.v).fold(f32::INFINITY, f32::min);
        assert!((uv_width / uv_height - 2.0 / 2.2).abs() < 0.0001);
        assert!(
            raw.uvs
                .iter()
                .all(|uv| (0.0..=1.0).contains(&uv.u) && (0.0..=1.0).contains(&uv.v))
        );
    }

    #[test]
    fn planar_unwrap_selected_faces_rejoins_authored_uv_seam_bounds() {
        let mut raw = RawMesh {
            // The triangles form one rectangle, but each side of their shared
            // diagonal has independently authored vertex records and UV bounds.
            vertices: vec![
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            uvs: vec![
                V2 { u: -8.0, v: 0.0 },
                V2 { u: -4.0, v: 0.0 },
                V2 { u: -4.0, v: 1.0 },
                V2 { u: 10.0, v: 0.0 },
                V2 { u: 14.0, v: 1.0 },
                V2 { u: 10.0, v: 1.0 },
            ],
            triangles: vec![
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
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };
        let faces = BTreeSet::from([0, 1]);
        let vertices = planar_unwrap_scope_vertices(&raw, &faces, &BTreeSet::new(), 0, false);

        assert_eq!(vertices, BTreeSet::from([0, 1, 2, 3, 4, 5]));
        assert_eq!(planar_unwrap_raw_vertices(&mut raw, &vertices), 6);
        assert_eq!(raw.uvs[0], raw.uvs[3]);
        assert_eq!(raw.uvs[2], raw.uvs[4]);
        assert_eq!(raw.uvs[0], V2 { u: 0.0, v: 0.0 });
        assert_eq!(raw.uvs[4], V2 { u: 1.0, v: 1.0 });
    }

    #[test]
    fn face_unwrap_auto_splits_shared_boundary_vertices() {
        let mut raw = RawMesh {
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
                V3 {
                    x: 1.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 1.0, v: 1.0 },
            ],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 3,
                    c: 2,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(auto_split_unwrap_faces(&mut raw, &BTreeSet::from([0])), 2);
        assert_eq!(raw.vertices.len(), 6);
        assert_eq!([raw.triangles[0].b, raw.triangles[0].c], [4, 5]);
        assert_eq!([raw.triangles[1].a, raw.triangles[1].c], [1, 2]);
        let surrounding_uvs = [raw.uvs[1], raw.uvs[2]];
        let selected = dff_uv_face_vertices(&raw, &BTreeSet::from([0]));
        assert_eq!(planar_unwrap_raw_vertices(&mut raw, &selected), 3);
        assert_eq!([raw.uvs[1], raw.uvs[2]], surrounding_uvs);
    }

    #[test]
    fn box_unwrap_projects_faces_along_their_dominant_axis() {
        let mut raw = RawMesh {
            vertices: vec![
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 2.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 2.0,
                },
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 2.0,
                },
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 2.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 2.0,
                },
            ],
            triangles: vec![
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
                    material: 0,
                },
                Tri {
                    a: 6,
                    b: 7,
                    c: 8,
                    material: 0,
                },
            ],
            ..RawMesh::default()
        };
        let vertices = (0..raw.vertices.len()).collect();
        let faces = (0..raw.triangles.len()).collect();

        assert_eq!(box_unwrap_raw_vertices(&mut raw, &vertices, &faces), 9);
        assert_eq!(raw.uvs[1], V2 { u: 0.0, v: 1.0 });
        assert_eq!(raw.uvs[4], V2 { u: 1.0, v: 0.0 });
        assert_eq!(raw.uvs[7], V2 { u: 1.0, v: 0.0 });
        assert!(
            raw.uvs
                .iter()
                .all(|uv| (0.0..=1.0).contains(&uv.u) && (0.0..=1.0).contains(&uv.v))
        );
    }

    #[test]
    fn cliff_wrap_pins_rims_and_surface_spaces_middle_ring() {
        let ring_points = 8usize;
        let heights = [0.0_f32, 1.0, 3.0];
        let mut raw = RawMesh::default();
        for height in heights {
            for point in 0..ring_points {
                let angle = std::f32::consts::TAU * point as f32 / ring_points as f32;
                raw.vertices.push(V3 {
                    x: angle.cos() * 4.0,
                    y: angle.sin() * 4.0,
                    z: height,
                });
            }
        }
        for ring in 0..heights.len() - 1 {
            for point in 0..ring_points {
                let next = (point + 1) % ring_points;
                let lower = ring * ring_points;
                let upper = (ring + 1) * ring_points;
                raw.triangles.extend([
                    Tri {
                        a: (lower + point) as u32,
                        b: (lower + next) as u32,
                        c: (upper + next) as u32,
                        material: 0,
                    },
                    Tri {
                        a: (lower + point) as u32,
                        b: (upper + next) as u32,
                        c: (upper + point) as u32,
                        material: 0,
                    },
                ]);
            }
        }
        let faces = (0..raw.triangles.len()).collect::<BTreeSet<_>>();
        let (changed, seam_splits) = cliff_wrap_unwrap_raw_vertices(&mut raw, &faces);

        assert!(changed >= ring_points * heights.len());
        assert!(seam_splits > 0, "a closed ring needs an automatic UV seam");
        for point in 0..ring_points {
            assert!((raw.uvs[point].v - 1.0).abs() < 0.0001);
            assert!((raw.uvs[ring_points + point].v - 2.0 / 3.0).abs() < 0.0001);
            assert!(raw.uvs[ring_points * 2 + point].v.abs() < 0.0001);
        }
        for face_idx in faces {
            let indices = raw_triangle_indices(&raw, face_idx).unwrap();
            let min_u = indices
                .iter()
                .map(|index| raw.uvs[*index].u)
                .fold(f32::INFINITY, f32::min);
            let max_u = indices
                .iter()
                .map(|index| raw.uvs[*index].u)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(max_u - min_u <= 0.5, "face {face_idx} crosses the UV seam");
        }
    }

    #[test]
    fn dff_material_face_selection_returns_every_matching_face_only() {
        let raw = RawMesh {
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 3,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 0,
                    material: 1,
                },
                Tri {
                    a: 4,
                    b: 5,
                    c: 6,
                    material: 3,
                },
            ],
            ..RawMesh::default()
        };

        assert_eq!(
            dff_face_indices_with_material(&raw, 3),
            BTreeSet::from([0, 2])
        );
        assert!(dff_face_indices_with_material(&raw, 9).is_empty());
    }

    fn unique_test_img_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "eagle_{label}_{}_{}.img",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn img_merge_scan_reads_entries_and_finds_case_insensitive_matches() {
        let path = unique_test_img_path("merge_scan");
        let mut col = Vec::from(&b"COLL"[..]);
        col.extend_from_slice(&8u32.to_le_bytes());
        col.extend_from_slice(&[7; 8]);
        write_img_archive(
            &path,
            &[
                ("MATCH.COL".to_string(), col.clone()),
                ("new.dat".to_string(), vec![3; 9]),
            ],
        )
        .unwrap();

        let plan =
            load_editing_img_merge_plan(path.clone(), BTreeSet::from(["match.col".to_string()]))
                .unwrap();

        assert_eq!(plan.matching_entries, 1);
        assert_eq!(plan.entries.len(), 2);
        assert!(plan.entries[0].matches_existing);
        assert_eq!(plan.entries[0].bytes, col);
        assert!(!plan.entries[1].matches_existing);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn img_merge_staging_replaces_matches_and_marks_only_new_rows_added() {
        let target = PathBuf::from("target.img");
        let mut editing = EditingState {
            img_path: Some(target.clone()),
            rows: vec![EditingImgRow {
                entry: ImgEntry {
                    img_path: target.clone(),
                    name: "keep.dff".to_string(),
                    offset: 2048,
                    size: 2048,
                },
                logical_size: 12,
            }],
            ..EditingState::default()
        };

        editing_stage_added_entry(&mut editing, target.clone(), "KEEP.DFF", vec![9; 17]);
        editing_stage_added_entry(&mut editing, target, "new.txd", vec![4; 23]);

        assert_eq!(editing.rows.len(), 2);
        assert_eq!(editing.modified_entries["keep.dff"], vec![9; 17]);
        assert!(!editing.added_entries.contains("keep.dff"));
        assert!(editing.added_entries.contains("new.txd"));
    }

    #[test]
    fn truncated_img_entry_read_returns_an_error_instead_of_slicing_past_input() {
        let row = EditingImgRow {
            entry: ImgEntry {
                img_path: PathBuf::from("truncated.img"),
                name: "broken.dff".to_string(),
                offset: 0,
                size: 16,
            },
            logical_size: 12,
        };

        let error = checked_editing_entry_bytes(&row, vec![0; 7]).unwrap_err();

        assert!(error.contains("expected 16 bytes, got 7"));
    }

    #[test]
    fn complete_img_entry_read_is_trimmed_to_its_logical_size() {
        let row = EditingImgRow {
            entry: ImgEntry {
                img_path: PathBuf::from("complete.img"),
                name: "model.dff".to_string(),
                offset: 0,
                size: 16,
            },
            logical_size: 9,
        };

        let bytes = checked_editing_entry_bytes(&row, (0u8..16).collect()).unwrap();

        assert_eq!(bytes, (0u8..9).collect::<Vec<_>>());
    }

    #[test]
    fn editing_entry_read_refreshes_offsets_after_img_rewrite() {
        let path = unique_test_img_path("refreshed_entry_offset");
        write_img_archive(
            &path,
            &[
                ("target.dat".to_string(), vec![1; 33]),
                ("tail.dat".to_string(), vec![2; 17]),
            ],
        )
        .unwrap();
        let stale_row = load_editing_img_rows(&path)
            .unwrap()
            .into_iter()
            .find(|row| row.entry.name == "target.dat")
            .unwrap();

        write_img_archive(
            &path,
            &[
                ("padding.dat".to_string(), vec![9; 4096]),
                ("target.dat".to_string(), vec![7; 33]),
                ("tail.dat".to_string(), vec![2; 17]),
            ],
        )
        .unwrap();

        assert_eq!(read_img_entry(&stale_row.entry)[0], 9);
        let refreshed = current_editing_entry_bytes(&stale_row).unwrap();
        assert_eq!(&refreshed[..33], &[7; 33]);
        fs::remove_file(path).unwrap();
    }

    fn test_clockwise_triangle_raw() -> RawMesh {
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
    fn recalculated_normals_match_normalized_writer_clockwise_winding() {
        let mut raw = test_clockwise_triangle_raw();
        let expected = normalized_normals(&raw);

        recalc_raw_normals(&mut raw);

        assert_eq!(raw.normals.len(), expected.len());
        for (actual, expected) in raw.normals.iter().zip(expected) {
            assert!((actual.x - expected.x).abs() < 1.0e-6);
            assert!((actual.y - expected.y).abs() < 1.0e-6);
            assert!((actual.z - expected.z).abs() < 1.0e-6);
        }
    }

    #[test]
    fn geometry_recalculation_marks_breakable_data_stale() {
        let mut raw = test_clockwise_triangle_raw();
        raw.components.push(RawMeshComponent {
            name: "model".to_string(),
            frame_index: None,
            vertex_start: 0,
            vertex_end: raw.vertices.len(),
            tri_start: 0,
            tri_end: raw.triangles.len(),
            breakable: Some(BreakableGeometry::default()),
        });

        recalc_raw_normals(&mut raw);

        assert!(
            raw.components[0]
                .breakable
                .as_ref()
                .is_some_and(|breakable| breakable.stale)
        );
    }

    #[test]
    fn normalized_stage_rejects_hierarchy_without_requiring_fractures() {
        let mut raw = test_clockwise_triangle_raw();
        raw.components = vec![
            RawMeshComponent {
                name: "body".to_string(),
                frame_index: None,
                vertex_start: 0,
                vertex_end: raw.vertices.len(),
                tri_start: 0,
                tri_end: raw.triangles.len(),
                breakable: None,
            },
            RawMeshComponent {
                name: "dummy".to_string(),
                ..RawMeshComponent::default()
            },
        ];

        let error = validate_normalized_dff_stage(&raw, "model").unwrap_err();

        assert!(error.contains("frame/component hierarchy"));
    }

    #[test]
    fn normalized_stage_accepts_a_single_static_geometry() {
        let raw = test_clockwise_triangle_raw();
        assert!(validate_normalized_dff_stage(&raw, "model").is_ok());
    }

    fn empty_test_collision_mesh() -> CollisionMesh {
        CollisionMesh {
            name: "test".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        }
    }

    #[test]
    fn cuboid_audit_recovers_a_rotated_closed_six_plane_box() {
        let mut mesh = empty_test_collision_mesh();
        append_cuboid_artifacts(
            &mut mesh,
            V3 {
                x: 2.0,
                y: -3.0,
                z: 4.0,
            },
            V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            V3 {
                x: 17.0,
                y: -21.0,
                z: 38.0,
            },
            CollisionSurface {
                material: 7,
                flags: 0,
                brightness: 0,
                light: 123,
            },
        )
        .unwrap();

        let result = audit_collision_cuboids(mesh, Vec::new(), Vec::new()).unwrap();

        assert_eq!(result.native_boxes, 0);
        assert_eq!(result.rotated_boxes, 1);
        assert_eq!(result.cuboids.len(), 1);
        assert_eq!(result.mesh.vertices.len(), COL_CUBOID_VERTEX_COUNT);
        assert_eq!(result.mesh.faces.len(), COL_CUBOID_FACE_COUNT);
        assert_eq!(result.cuboids[0].surface.material, 7);
        assert!((result.cuboids[0].center.x - 2.0).abs() < 0.001);
        assert!((result.cuboids[0].center.y + 3.0).abs() < 0.001);
        assert!((result.cuboids[0].center.z - 4.0).abs() < 0.001);
    }

    #[test]
    fn cuboid_audit_reinstates_axis_aligned_mesh_as_native_box() {
        let mut mesh = empty_test_collision_mesh();
        append_cuboid_artifacts(
            &mut mesh,
            V3 {
                x: 3.0,
                y: 4.0,
                z: 5.0,
            },
            V3 {
                x: 1.0,
                y: 2.0,
                z: 0.5,
            },
            V3::default(),
            CollisionSurface {
                material: 2,
                flags: 0,
                brightness: 0,
                light: 200,
            },
        )
        .unwrap();

        let result = audit_collision_cuboids(mesh, Vec::new(), Vec::new()).unwrap();

        assert_eq!(result.native_boxes, 1);
        assert_eq!(result.rotated_boxes, 0);
        assert!(result.cuboids.is_empty());
        assert!(result.mesh.vertices.is_empty());
        assert!(result.mesh.faces.is_empty());
        assert_eq!(result.mesh.boxes.len(), 1);
        assert_eq!(
            result.mesh.boxes[0].min,
            V3 {
                x: 2.0,
                y: 2.0,
                z: 4.5
            }
        );
        assert_eq!(
            result.mesh.boxes[0].max,
            V3 {
                x: 4.0,
                y: 6.0,
                z: 5.5
            }
        );
    }

    fn test_dff_material(seed: f32) -> RawMaterial {
        RawMaterial {
            color: V3 {
                x: seed,
                y: seed + 0.1,
                z: seed + 0.2,
            },
            alpha: seed + 0.3,
            ambient: seed + 1.0,
            diffuse: seed + 2.0,
            specular: seed + 3.0,
        }
    }

    #[test]
    fn create_material_keeps_slots_aligned_and_assigns_only_selected_faces() {
        let source = test_dff_material(0.1);
        let mut raw = RawMesh {
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 0,
                    material: 0,
                },
                Tri {
                    a: 4,
                    b: 5,
                    c: 6,
                    material: 0,
                },
            ],
            material_textures: vec!["brick".to_string()],
            materials: vec![source],
            material_animations: vec![DffMaterialAnim {
                names: vec!["scroll".to_string()],
            }],
            ..RawMesh::default()
        };
        let selected = BTreeSet::from([0usize, 2]);
        let triangle_count = raw.triangles.len();
        let vertex_count = raw.vertices.len();

        let material = append_dff_material_slot(&mut raw, 0, Some("brick"), false).unwrap();
        let changed = assign_dff_faces_to_material(&mut raw, &selected, material);

        assert_eq!(material, 1);
        assert_eq!(changed, 2);
        assert_eq!(raw.triangles[0].material, 1);
        assert_eq!(raw.triangles[1].material, 0);
        assert_eq!(raw.triangles[2].material, 1);
        assert_eq!(raw.triangles.len(), triangle_count);
        assert_eq!(raw.vertices.len(), vertex_count);
        assert_eq!(raw.material_textures, ["brick", "brick"]);
        assert_eq!(raw.materials, [source, source]);
        assert!(raw.material_animations[1].names.is_empty());
        assert_eq!(raw.material_textures.len(), raw.materials.len());
        assert_eq!(raw.materials.len(), raw.material_animations.len());
    }

    #[test]
    fn assigning_existing_material_does_not_append_slots() {
        let mut raw = RawMesh {
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 0,
                    material: 1,
                },
            ],
            material_textures: vec!["a".to_string(), "b".to_string()],
            materials: vec![test_dff_material(0.1), test_dff_material(0.2)],
            material_animations: vec![DffMaterialAnim::default(); 2],
            ..RawMesh::default()
        };
        let lengths = (
            raw.material_textures.len(),
            raw.materials.len(),
            raw.material_animations.len(),
        );

        let changed = assign_dff_faces_to_material(&mut raw, &BTreeSet::from([0, 1]), 1);

        assert_eq!(changed, 1);
        assert!(raw.triangles.iter().all(|triangle| triangle.material == 1));
        assert_eq!(
            lengths,
            (
                raw.material_textures.len(),
                raw.materials.len(),
                raw.material_animations.len()
            )
        );
    }

    #[test]
    fn appending_material_repairs_sparse_parallel_arrays() {
        let mut raw = RawMesh {
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 1,
            }],
            material_textures: vec!["a".to_string(), "b".to_string()],
            materials: vec![test_dff_material(0.1)],
            ..RawMesh::default()
        };

        let material = append_dff_material_slot(&mut raw, 1, Some("c"), false).unwrap();

        assert_eq!(material, 2);
        assert_eq!(raw.material_textures.len(), 3);
        assert_eq!(raw.materials.len(), 3);
        assert_eq!(raw.material_animations.len(), 3);
        assert_eq!(raw.materials[1], default_dff_material());
        assert_eq!(raw.materials[2], default_dff_material());
    }

    #[test]
    fn duplicate_material_slot_clones_surface_and_animation() {
        let source = test_dff_material(0.25);
        let animation = DffMaterialAnim {
            names: vec!["water_scroll".to_string()],
        };
        let mut raw = RawMesh {
            material_textures: vec!["water".to_string()],
            materials: vec![source],
            material_animations: vec![animation.clone()],
            ..RawMesh::default()
        };

        let material = append_dff_material_slot(&mut raw, 0, None, true).unwrap();

        assert_eq!(material, 1);
        assert_eq!(raw.material_textures[1], "water");
        assert_eq!(raw.materials[1], source);
        assert_eq!(raw.material_animations[1], animation);
    }

    #[test]
    fn set_material_texture_changes_only_the_target_slot() {
        let materials = vec![test_dff_material(0.1), test_dff_material(0.2)];
        let animations = vec![
            DffMaterialAnim {
                names: vec!["first".to_string()],
            },
            DffMaterialAnim {
                names: vec!["second".to_string()],
            },
        ];
        let triangles = vec![Tri {
            a: 0,
            b: 1,
            c: 2,
            material: 1,
        }];
        let mut raw = RawMesh {
            triangles: triangles.clone(),
            material_textures: vec!["brick".to_string(), "glass".to_string()],
            materials: materials.clone(),
            material_animations: animations.clone(),
            ..RawMesh::default()
        };

        assert_eq!(set_dff_material_texture(&mut raw, 1, "metal"), Ok(true));
        assert_eq!(raw.material_textures, ["brick", "metal"]);
        assert_eq!(raw.materials, materials);
        assert_eq!(raw.material_animations, animations);
        assert_eq!(raw.triangles, triangles);
        assert_eq!(set_dff_material_texture(&mut raw, 1, "METAL"), Ok(false));
        assert!(set_dff_material_texture(&mut raw, 2, "missing").is_err());
        assert!(set_dff_material_texture(&mut raw, 0, " ").is_err());
    }

    #[test]
    fn compact_unused_materials_stably_remaps_parallel_slots_and_faces() {
        let materials = (0..4)
            .map(|index| test_dff_material(index as f32 * 0.1))
            .collect::<Vec<_>>();
        let animations = (0..4)
            .map(|index| DffMaterialAnim {
                names: vec![format!("anim{index}")],
            })
            .collect::<Vec<_>>();
        let mut raw = RawMesh {
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 2,
                },
                Tri {
                    a: 2,
                    b: 3,
                    c: 0,
                    material: 0,
                },
                Tri {
                    a: 4,
                    b: 5,
                    c: 6,
                    material: 3,
                },
            ],
            material_textures: ["a", "unused", "c", "d"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            materials: materials.clone(),
            material_animations: animations.clone(),
            ..RawMesh::default()
        };
        let triangle_count = raw.triangles.len();

        let remap = compact_unused_dff_material_slots(&mut raw);

        assert_eq!(
            remap,
            DffMaterialRemap {
                old_to_new: vec![Some(0), None, Some(1), Some(2)],
                removed: 1,
            }
        );
        assert_eq!(raw.material_textures, ["a", "c", "d"]);
        assert_eq!(raw.materials, [materials[0], materials[2], materials[3]]);
        assert_eq!(
            raw.material_animations,
            [
                animations[0].clone(),
                animations[2].clone(),
                animations[3].clone()
            ]
        );
        assert_eq!(
            raw.triangles
                .iter()
                .map(|triangle| triangle.material)
                .collect::<Vec<_>>(),
            [1, 0, 2]
        );
        assert_eq!(raw.triangles.len(), triangle_count);
    }

    #[test]
    fn material_sidecar_remap_preserves_other_scopes_and_dffs() {
        let mut values = HashMap::from([
            (material_emitter_key("target.dff", 0), 10),
            (material_emitter_key("target.dff", 1), 11),
            (material_emitter_key("target.dff", 2), 12),
            (material_emitter_key("other.dff", 2), 20),
            (material_emitter_face_key("target.dff", 4), 30),
            ("face-group|target.dff|1,2".to_string(), 31),
            ("texture|brick".to_string(), 32),
        ]);

        remap_dff_material_sidecar_keys(&mut values, "target.dff", &[Some(0), None, Some(1)]);

        assert_eq!(
            values.get(&material_emitter_key("target.dff", 0)),
            Some(&10)
        );
        assert_eq!(
            values.get(&material_emitter_key("target.dff", 1)),
            Some(&12)
        );
        assert!(!values.contains_key(&material_emitter_key("target.dff", 2)));
        assert_eq!(values.get(&material_emitter_key("other.dff", 2)), Some(&20));
        assert_eq!(
            values.get(&material_emitter_face_key("target.dff", 4)),
            Some(&30)
        );
        assert_eq!(values.get("face-group|target.dff|1,2"), Some(&31));
        assert_eq!(values.get("texture|brick"), Some(&32));
    }

    #[test]
    fn material_presets_change_only_requested_rgba_components() {
        let mut material = test_dff_material(0.2);
        let original_alpha = material.alpha;
        let original_surface = (material.ambient, material.diffuse, material.specular);

        assert!(apply_dff_material_preset(
            &mut material,
            Some(DFF_MATERIAL_COLOR_PRESETS[3]),
            None
        ));
        assert_eq!(material.color, DFF_MATERIAL_COLOR_PRESETS[3]);
        assert_eq!(material.alpha, original_alpha);
        assert!(apply_dff_material_preset(&mut material, None, Some(-1.0)));
        assert_eq!(material.color, DFF_MATERIAL_COLOR_PRESETS[3]);
        assert_eq!(material.alpha, 0.0);
        assert_eq!(
            (material.ambient, material.diffuse, material.specular),
            original_surface
        );
    }

    #[test]
    fn linked_face_component_selects_only_the_seed_island() {
        let faces = [
            [[0, 0, 0], [1000, 0, 0], [0, 1000, 0]],
            [[1000, 0, 0], [1000, 1000, 0], [0, 1000, 0]],
            [[5000, 0, 0], [6000, 0, 0], [5000, 1000, 0]],
        ];

        assert_eq!(linked_face_component(&faces, 0).unwrap(), vec![0, 1]);
        assert_eq!(linked_face_component(&faces, 2).unwrap(), vec![2]);
    }

    #[test]
    fn linked_face_component_crosses_coincident_vertex_seams() {
        // DFF geometry can duplicate vertex indices at UV or material seams.
        // The linked-selection snapshot contains positions, so coincident seam
        // vertices still join the same physical island.
        let first = [
            linked_selection_position_key(V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            })
            .unwrap(),
            linked_selection_position_key(V3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            })
            .unwrap(),
            linked_selection_position_key(V3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            })
            .unwrap(),
        ];
        let across_seam = [
            linked_selection_position_key(V3 {
                x: 1.0004,
                y: 0.0,
                z: 0.0,
            })
            .unwrap(),
            linked_selection_position_key(V3 {
                x: 2.0,
                y: 0.0,
                z: 0.0,
            })
            .unwrap(),
            linked_selection_position_key(V3 {
                x: 1.0,
                y: 1.0,
                z: 0.0,
            })
            .unwrap(),
        ];

        assert_eq!(
            linked_face_component(&[first, across_seam], 0).unwrap(),
            vec![0, 1]
        );
    }

    #[test]
    fn linked_face_component_rejects_a_stale_seed() {
        let faces = [[[0, 0, 0], [1000, 0, 0], [0, 1000, 0]]];

        assert!(linked_face_component(&faces, 1).is_err());
    }

    #[test]
    fn img_save_aborts_when_an_unchanged_source_entry_cannot_be_read() {
        let missing = std::env::temp_dir().join(format!(
            "eagle_missing_img_entry_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let rows = vec![EditingImgRow {
            entry: ImgEntry {
                img_path: missing,
                name: "keep.dff".to_string(),
                offset: 2048,
                size: 2048,
            },
            logical_size: 128,
        }];

        let result = editing_img_save_entries(rows, &BTreeMap::new(), &BTreeSet::new());

        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .contains("Could not read source IMG entry keep.dff completely")
        );
    }

    #[test]
    fn img_save_collapses_shadowed_duplicate_names_to_the_first_effective_entry() {
        let missing = PathBuf::from("unused-because-both-entries-are-modified.img");
        let row = |name: &str, offset| EditingImgRow {
            entry: ImgEntry {
                img_path: missing.clone(),
                name: name.to_string(),
                offset,
                size: 2048,
            },
            logical_size: 128,
        };
        let rows = vec![row("duplicate.dff", 2048), row("DUPLICATE.DFF", 4096)];
        let modified = BTreeMap::from([("duplicate.dff".to_string(), vec![7, 8, 9])]);

        let entries = editing_img_save_entries(rows, &modified, &BTreeSet::new()).unwrap();

        assert_eq!(entries, vec![("duplicate.dff".to_string(), vec![7, 8, 9])]);
    }

    #[test]
    fn img_save_duplicate_confirmation_groups_names_case_insensitively() {
        let row = |name: &str| EditingImgRow {
            entry: ImgEntry {
                img_path: PathBuf::from("unused.img"),
                name: name.to_string(),
                offset: 0,
                size: 2048,
            },
            logical_size: 128,
        };
        let rows = vec![
            row("first.dff"),
            row("FIRST.DFF"),
            row("first.dff"),
            row("unique.dff"),
        ];

        assert_eq!(
            editing_img_duplicate_names(&rows),
            vec![("first.dff".to_string(), 3)]
        );
    }

    fn lod_test_placement(id: &str, dff: &str, lod_parent: Option<&str>) -> Placement {
        let mut attrs = BTreeMap::new();
        if let Some(lod_parent) = lod_parent {
            attrs.insert("lodParent".to_string(), lod_parent.to_string());
        }
        Placement {
            id: id.to_string(),
            dff: dff.to_string(),
            zone: "test".to_string(),
            tag: "object".to_string(),
            attrs,
            pos: V3::default(),
            rot: V3::default(),
        }
    }

    #[test]
    fn scene_camera_transfer_preserves_view_relative_to_placement() {
        let placement = Placement {
            attrs: BTreeMap::from([("scale".to_string(), "2".to_string())]),
            pos: V3 {
                x: 120.0,
                y: -40.0,
                z: 15.0,
            },
            rot: V3 {
                x: 12.0,
                y: -18.0,
                z: 67.0,
            },
            ..lod_test_placement("test", "test", None)
        };
        let local_pos = vec3(-14.0, 9.0, 22.0);
        let local_forward = vec3(0.25, 0.83, -0.31).normalize();
        let model = placement_matrix(&placement);
        let world_pos = model.transform_point3(local_pos);
        let world_forward = model.transform_vector3(local_forward).normalize();
        let camera = CameraState {
            pos: world_pos,
            yaw: world_forward.x.atan2(world_forward.y),
            pitch: world_forward
                .z
                .atan2(Vec2::new(world_forward.x, world_forward.y).length()),
            last_mouse: Vec2::ZERO,
            looking: true,
        };

        let transferred = scene_camera_relative_to_placement(camera, &placement).unwrap();
        let (transferred_forward, _) = camera_vectors(&transferred);
        assert!(transferred.pos.distance(local_pos) < 0.0001);
        assert!(transferred_forward.distance(local_forward) < 0.0001);
        assert!(!transferred.looking);
    }

    #[test]
    fn scene_camera_transfer_rejects_non_finite_placement() {
        let placement = Placement {
            rot: V3 {
                x: f32::NAN,
                ..V3::default()
            },
            ..lod_test_placement("test", "test", None)
        };
        let camera = CameraState {
            pos: vec3(10.0, 20.0, 30.0),
            yaw: 0.0,
            pitch: 0.0,
            last_mouse: Vec2::ZERO,
            looking: false,
        };

        assert!(scene_camera_relative_to_placement(camera, &placement).is_none());
    }

    #[test]
    fn collision_generation_recognizes_assigned_lod_dff() {
        let placements = vec![
            lod_test_placement("detail_house", "house", Some("lod_house")),
            lod_test_placement("lod_house", "house_lod", None),
        ];
        let lod_ids = collect_lod_ids(&placements);
        let states = vec![ElementState::default(); placements.len()];

        assert!(collision_generation_dff_is_lod_only_in_scene(
            "house_lod.dff",
            &placements,
            &HashMap::new(),
            &lod_ids,
            &states,
        ));
        assert!(!collision_generation_dff_is_lod_only_in_scene(
            "house.dff",
            &placements,
            &HashMap::new(),
            &lod_ids,
            &states,
        ));
    }

    #[test]
    fn shared_detail_and_lod_dff_keeps_full_collision() {
        let placements = vec![
            lod_test_placement("detail_house", "shared_house", Some("lod_house")),
            lod_test_placement("lod_house", "shared_house", None),
        ];
        let lod_ids = collect_lod_ids(&placements);
        let states = vec![ElementState::default(); placements.len()];

        assert!(!collision_generation_dff_is_lod_only_in_scene(
            "shared_house.dff",
            &placements,
            &HashMap::new(),
            &lod_ids,
            &states,
        ));
    }

    #[test]
    fn generated_col_assignment_matches_dff_and_marks_definition_override() {
        let mut definition = Definition {
            id: "physics_prop".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "physics_visual.dff".to_string()),
                ("__override".to_string(), "true".to_string()),
                ("__overrideAttrs".to_string(), "dff".to_string()),
            ]),
        };

        assert!(definition_uses_dff(&definition, "PHYSICS_VISUAL"));
        assert!(assign_generated_col_to_definition(
            &mut definition,
            "physics_crate"
        ));
        assert_eq!(
            definition.attrs.get("col").map(String::as_str),
            Some("physics_crate")
        );
        assert_eq!(
            definition.attrs.get("__overrideAttrs").map(String::as_str),
            Some("col,dff")
        );
        assert!(!assign_generated_col_to_definition(
            &mut definition,
            "physics_crate"
        ));

        let mut inherited_override = definition.clone();
        inherited_override
            .attrs
            .insert("__overrideAttrs".to_string(), "dff".to_string());
        assert!(assign_generated_col_to_definition(
            &mut inherited_override,
            "physics_crate"
        ));
        assert_eq!(
            inherited_override
                .attrs
                .get("__overrideAttrs")
                .map(String::as_str),
            Some("col,dff")
        );
    }

    #[test]
    fn matching_dff_and_col_names_use_implicit_definition_collision() {
        let mut definition = Definition {
            id: "fence_definition".to_string(),
            zone: "test".to_string(),
            attrs: BTreeMap::from([
                ("dff".to_string(), "d3b0890001_fence_A.dff".to_string()),
                ("col".to_string(), "d3b0890001_fence_A".to_string()),
                ("__override".to_string(), "true".to_string()),
                ("__overrideAttrs".to_string(), "col,dff".to_string()),
            ]),
        };

        assert!(generated_col_matches_definition_dff(
            &definition,
            "D3B0890001_FENCE_A.col"
        ));
        assert!(clear_redundant_definition_col(&mut definition));
        assert!(!definition.attrs.contains_key("col"));
        assert_eq!(
            definition.attrs.get("__overrideAttrs").map(String::as_str),
            Some("dff")
        );
        assert!(!clear_redundant_definition_col(&mut definition));
    }

    #[test]
    fn generated_col_name_replaces_dff_extension() {
        assert_eq!(
            collision_name_from_dff("d3b0890001_fence_b.dff"),
            "d3b0890001_fence_b.col"
        );
        assert_eq!(collision_name_from_dff("CRATE.DFF"), "CRATE.col");
        assert_eq!(collision_name_from_dff("barrel"), "barrel.col");
        assert_eq!(
            collision_name_from_reference("d3b0890001_fence_b.dff"),
            "d3b0890001_fence_b.col"
        );
        assert_eq!(
            collision_name_from_reference("d3b0890001_fence_b.col"),
            "d3b0890001_fence_b.col"
        );
        assert_eq!(
            collision_name_from_reference("d3b0890001_fence_b.dff.col"),
            "d3b0890001_fence_b.col"
        );
    }

    #[test]
    fn generated_col_is_added_to_editor_archive_index() {
        let mut editing = EditingState::default();
        let bytes = vec![1, 2, 3, 4];

        editing_stage_added_entry(
            &mut editing,
            PathBuf::from("imgs/light_mapper_replacements.img"),
            "d3b0890001_fence_A.col",
            bytes.clone(),
        );

        assert_eq!(editing.rows.len(), 1);
        assert_eq!(editing.rows[0].entry.name, "d3b0890001_fence_A.col");
        assert_eq!(
            editing.modified_entries.get("d3b0890001_fence_a.col"),
            Some(&bytes)
        );
        assert!(editing.added_entries.contains("d3b0890001_fence_a.col"));
        assert!(!editing.deleted_entries.contains("d3b0890001_fence_a.col"));
    }

    #[test]
    fn generated_col_uses_project_staging_when_a_col_archive_exists() {
        let root = std::env::temp_dir().join(format!(
            "eagle_generated_col_archive_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let imgs = root.join("imgs");
        fs::create_dir_all(&imgs).unwrap();
        let dff_archive = imgs.join("dff.img");
        let col_archive = imgs.join("col.img");
        write_img_archive(
            &dff_archive,
            &[("building.dff".to_string(), vec![1, 2, 3, 4])],
        )
        .unwrap();
        write_img_archive(
            &col_archive,
            &[("existing.col".to_string(), vec![5, 6, 7, 8])],
        )
        .unwrap();
        let editing = EditingState {
            img_path: Some(dff_archive),
            ..EditingState::default()
        };

        assert_eq!(
            existing_col_archive(&root, "generated.col"),
            Some(col_archive)
        );
        assert!(!generated_col_stages_in_open_archive(
            &root,
            &editing,
            "generated.col"
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn global_regeneration_clears_old_target_when_dff_is_missing() {
        let context = CollisionGenerationContext {
            root: std::env::temp_dir().join(format!(
                "eagle_missing_collision_source_{}",
                std::process::id()
            )),
            sources: vec![CollisionGenerationSource {
                dff_name: "missing_model.dff".to_string(),
                col_name: "referenced_target.col".to_string(),
                txd_name: None,
                raw_override: None,
                lod_only: false,
                definition_ids_to_assign: Vec::new(),
            }],
            byte_overrides: BTreeMap::new(),
            material_classes: TextureMaterialClasses::default(),
            txd_textures: TxdTextureIndex::new(),
            preset: CollisionGenerationPreset::Auto,
            fallback_material: 0,
        };
        let (progress, _) = mpsc::channel();
        let result = run_collision_generation(context, &progress);

        assert_eq!(result.generated.len(), 1);
        assert_eq!(result.errors.len(), 1);
        let generated = &result.generated[0];
        assert!(generated.mesh.faces.is_empty());
        assert!(generated.mesh.boxes.is_empty());
        assert!(generated.mesh.spheres.is_empty());
        assert_eq!(
            collect_col_model_names(&generated.bytes),
            vec!["referenced_target.col".to_string()]
        );
    }

    #[test]
    fn empty_generated_col_serializes_dff_bounds() {
        let raw = RawMesh {
            vertices: vec![
                V3 {
                    x: -4.0,
                    y: -5.0,
                    z: -6.0,
                },
                V3 {
                    x: 7.0,
                    y: 8.0,
                    z: 9.0,
                },
            ],
            ..RawMesh::default()
        };
        let context = CollisionGenerationContext {
            root: PathBuf::new(),
            sources: vec![CollisionGenerationSource {
                dff_name: "vegetation.dff".to_string(),
                col_name: "vegetation.col".to_string(),
                txd_name: None,
                raw_override: Some(raw),
                lod_only: false,
                definition_ids_to_assign: Vec::new(),
            }],
            byte_overrides: BTreeMap::new(),
            material_classes: TextureMaterialClasses::default(),
            txd_textures: TxdTextureIndex::new(),
            preset: CollisionGenerationPreset::Auto,
            fallback_material: 0,
        };
        let (progress, _) = mpsc::channel();

        let result = run_collision_generation(context, &progress);

        assert_eq!(result.generated.len(), 1);
        let generated = &result.generated[0];
        assert!(generated.mesh.faces.is_empty());
        assert!(generated.mesh.boxes.is_empty());
        assert!(generated.mesh.spheres.is_empty());
        assert_eq!(rdf32(&generated.bytes, 32), -4.0);
        assert_eq!(rdf32(&generated.bytes, 36), -5.0);
        assert_eq!(rdf32(&generated.bytes, 40), -6.0);
        assert_eq!(rdf32(&generated.bytes, 44), 7.0);
        assert_eq!(rdf32(&generated.bytes, 48), 8.0);
        assert_eq!(rdf32(&generated.bytes, 52), 9.0);
    }

    #[test]
    fn safe_collision_targets_are_excluded_from_regeneration() {
        let source = |name: &str| CollisionGenerationSource {
            dff_name: format!("{name}.dff"),
            col_name: format!("{name}.col"),
            txd_name: None,
            raw_override: None,
            lod_only: false,
            definition_ids_to_assign: Vec::new(),
        };
        let mut sources = BTreeMap::from([
            ("protected.col".to_string(), source("protected")),
            ("replace_me.col".to_string(), source("replace_me")),
        ]);
        let mut safe = SafeCollisions::default();
        safe.set_safe("PROTECTED", true);

        assert_eq!(remove_safe_collision_sources(&mut sources, &safe), 1);
        assert_eq!(
            sources.keys().cloned().collect::<Vec<_>>(),
            vec!["replace_me.col".to_string()]
        );
    }

    #[test]
    fn collision_material_picker_filters_by_name_id_and_no_collision() {
        let grass = editing_txd_material_filtered("grass");
        assert!(!grass.is_empty());
        assert!(
            grass
                .iter()
                .all(|(_, name)| name.to_ascii_lowercase().contains("grass"))
        );

        let material_id = GTA_SA_COL_MATERIALS[7].0;
        let by_id = editing_txd_material_filtered(&material_id.to_string());
        assert!(
            by_id
                .iter()
                .any(|(choice, _)| *choice == CollisionMaterialPickerValue::Material(material_id))
        );

        assert_eq!(
            editing_txd_material_filtered("exclude"),
            vec![(CollisionMaterialPickerValue::NoCollision, "No Collision")]
        );
    }

    fn indexed_material_texture(
        txd_name: &str,
        fingerprint: TextureContentFingerprint,
    ) -> TxdTexture {
        TxdTexture {
            txd_name: txd_name.to_string(),
            img_path: PathBuf::new(),
            native_offset: 0,
            native_size: 0,
            data_offset: 0,
            data_size: 0,
            palette_offset: 0,
            width: 64,
            height: 64,
            format: TxFormat::Dxt1,
            has_alpha: false,
            content_fingerprint: fingerprint,
        }
    }

    #[test]
    fn global_material_scope_clears_older_content_assignments_for_texture() {
        let first = [0x1111, 0xaaaa];
        let second = [0x2222, 0xbbbb];
        let unrelated = [0x3333, 0xcccc];
        let mut index = TxdTextureIndex::new();
        index.insert(
            "road".to_string(),
            vec![
                indexed_material_texture("city.txd", first),
                indexed_material_texture("country.txd", second),
            ],
        );
        let mut classes = TextureMaterialClasses::default();
        classes.set_content(first, Some(4));
        classes.set_content_no_collision(second, true);
        classes.set_content(unrelated, Some(7));
        classes.set_txd("city", "road", Some(2));
        classes.set_txd_no_collision("country", "road", true);

        assert!(clear_stale_texture_collision_material_scopes(
            &mut classes,
            &index,
            Some("city"),
            "Road",
            Some(second),
            CollisionMaterialAssignmentScope::GlobalName,
        ));
        assert_eq!(classes.content_material(first), None);
        assert!(!classes.content_is_no_collision(second));
        assert_eq!(classes.content_material(unrelated), Some(7));
        assert_eq!(classes.txd_material("city", "road"), None);
        assert!(!classes.txd_is_no_collision("country", "road"));

        classes.set_global("road", Some(9));
        assert_eq!(
            classes
                .resolve_with_content(Some("city"), "road", Some(first), 0)
                .material,
            9
        );
        assert_eq!(
            classes
                .resolve_with_content(Some("country"), "road", Some(second), 0)
                .material,
            9
        );
    }

    #[test]
    fn identical_material_scope_clears_older_global_assignment_for_texture() {
        let fingerprint = [0x1111, 0xaaaa];
        let mut index = TxdTextureIndex::new();
        index.insert(
            "road".to_string(),
            vec![indexed_material_texture("city.txd", fingerprint)],
        );
        index.insert(
            "road_alias".to_string(),
            vec![indexed_material_texture("country.txd", fingerprint)],
        );
        let mut classes = TextureMaterialClasses::default();
        classes.set_global_no_collision("road", true);
        classes.set_txd("city", "road", Some(2));
        classes.set_txd_no_collision("country", "road_alias", true);

        assert!(clear_stale_texture_collision_material_scopes(
            &mut classes,
            &index,
            Some("city"),
            "ROAD",
            Some(fingerprint),
            CollisionMaterialAssignmentScope::IdenticalContent,
        ));
        assert!(!classes.global_is_no_collision("road"));
        assert_eq!(classes.txd_material("city", "road"), None);
        assert!(!classes.txd_is_no_collision("country", "road_alias"));

        classes.set_content(fingerprint, Some(4));
        assert_eq!(
            classes
                .resolve_with_content(Some("city"), "road", Some(fingerprint), 0)
                .material,
            4
        );
    }

    fn test_face(a: u16, b: u16, c: u16, material: u8, light: u8) -> CollisionFace {
        CollisionFace {
            a,
            b,
            c,
            material,
            light,
            img_path: PathBuf::from("test.col"),
            material_file_offset: 0,
            light_file_offset: 0,
        }
    }

    fn stacked_wall_mesh(materials: &[u8]) -> CollisionMesh {
        let mut vertices = Vec::new();
        for z in 0..=materials.len() {
            vertices.push(V3 {
                x: 0.0,
                y: 0.0,
                z: z as f32,
            });
            vertices.push(V3 {
                x: 10.0,
                y: 0.0,
                z: z as f32,
            });
        }
        let mut faces = Vec::new();
        for (band, material) in materials.iter().copied().enumerate() {
            let lb = (band * 2) as u16;
            let rb = lb + 1;
            let lt = lb + 2;
            let rt = lb + 3;
            faces.push(test_face(lb, rb, rt, material, 130));
            faces.push(test_face(lb, rt, lt, material, 130));
        }
        let bounds = bounds_from_vertices(&vertices);
        CollisionMesh {
            name: "wall".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces,
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        }
    }

    #[test]
    fn generated_corona_payload_matches_source_color_and_time() {
        let effect = dff_2dfx_generated_corona(PointEmitterCoronaSource {
            position: V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            color: V3 {
                x: 0.25,
                y: 0.5,
                z: 1.0,
            },
            day: true,
            night: false,
            range: 512.0,
            height_above_model_base: 3.0,
        });

        assert_eq!(&effect.payload[..4], &[201, 219, 255, 255]);
        assert_eq!(&effect.payload[4..8], &100.0f32.to_le_bytes());
        assert_eq!(effect.payload[DFF_2DFX_LIGHT_FLAGS_1_OFFSET], 0x02 | 0x20);
        let expected_range = 3.0 * DFF_GENERATED_POINTLIGHT_HEIGHT_MULTIPLIER
            + DFF_GENERATED_POINTLIGHT_RANGE_ADDITIVE;
        assert_eq!(&effect.payload[8..12], &expected_range.to_le_bytes());
        assert_eq!(
            &effect.payload[12..16],
            &DFF_GENERATED_CORONA_SIZE.to_le_bytes()
        );
        assert_eq!(
            &effect.payload[16..20],
            &DFF_GENERATED_SHADOW_SIZE.to_le_bytes()
        );
        assert_eq!(effect.payload[23], 80);
        assert_eq!(
            &effect.payload
                [DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET..DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET + 8],
            b"shad_exp"
        );
        assert_eq!(effect.payload[DFF_2DFX_LIGHT_FLAGS_2_OFFSET], 0x04);
        assert_eq!(
            &effect.payload[DFF_2DFX_LIGHT_SHADOW_TEXTURE_TAIL_MARKER_OFFSET
                ..DFF_2DFX_LIGHT_SHADOW_TEXTURE_TAIL_MARKER_OFFSET
                    + DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER.len()],
            DFF_GENERATED_CORONA_TEXTURE_TAIL_MARKER
        );
        assert_eq!(
            &effect.payload
                [DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET..DFF_2DFX_LIGHT_LOOK_DIRECTION_OFFSET + 3],
            &[0, 0, 100]
        );
        assert!(dff_2dfx_is_generated_corona(&effect));
    }

    #[test]
    fn corona_presets_write_complete_stock_light_payloads() {
        for preset in DFF_CORONA_PRESETS {
            let payload = dff_2dfx_corona_preset_payload(preset);
            assert_eq!(payload.len(), 80, "{}", preset.label);
            assert_eq!(&payload[0..4], &preset.color, "{}", preset.label);
            assert_eq!(payload[20], preset.show_mode, "{}", preset.label);
            assert_eq!(payload[21], preset.reflection, "{}", preset.label);
            assert_eq!(payload[22], preset.flare_type, "{}", preset.label);
            assert_eq!(payload[23], preset.shadow_multiplier, "{}", preset.label);
            assert_eq!(payload[24], preset.flags1, "{}", preset.label);
            assert_ne!(
                payload[24] & 0x60,
                0,
                "{} must be enabled during day, night, or both",
                preset.label
            );
            assert_eq!(fixed_string(&payload, 25, 24), "coronastar");
            assert_eq!(fixed_string(&payload, 49, 24), "shad_exp");
            assert_eq!(payload[73], preset.shadow_z_distance);
            assert_eq!(payload[74], preset.flags2);
            assert_eq!(&payload[75..78], &preset.look_direction);
            assert_eq!(
                dff_2dfx_corona_preset(&Dff2dEffect {
                    position: V3::default(),
                    effect_id: 0,
                    payload,
                }),
                Some(preset)
            );
        }
    }

    #[test]
    fn new_2dfx_prefers_selected_effect_position_over_selected_face() {
        let selected_position = V3 {
            x: 12.5,
            y: -3.0,
            z: 7.25,
        };
        let raw = RawMesh {
            vertices: vec![
                V3::default(),
                V3 {
                    x: 3.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 3.0,
                    z: 0.0,
                },
            ],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            effects_2dfx: vec![Dff2dEffect {
                position: selected_position,
                effect_id: 0,
                payload: Vec::new(),
            }],
            ..RawMesh::default()
        };

        assert_eq!(
            dff_2dfx_spawn_position(&raw, Some(0), Some(0)),
            selected_position
        );
    }

    #[test]
    fn road_sign_fields_encode_font_blanks_and_attribute_bits() {
        let mut payload = dff_2dfx_default_payload(7);
        assert_eq!(payload.len(), 88);
        assert!(payload[22..86].iter().all(|byte| *byte == b'_'));

        let specs = dff_2dfx_prop_specs(7);
        let mut position = V3::default();
        for (label, value) in [
            ("Text Lines", "2"),
            ("Characters / Line", "8"),
            ("Text Color", "3"),
            ("Text Line 1", "Downtown ^"),
        ] {
            let spec = *specs.iter().find(|spec| spec.label == label).unwrap();
            apply_dff_2dfx_field_value(7, &mut payload, &mut position, spec, value).unwrap();
        }

        assert_eq!(
            u16::from_le_bytes([payload[20], payload[21]]) & 0x3f,
            0b11_11_10
        );
        assert_eq!(&payload[22..34], b"Downtown_^__");
        assert_eq!(road_sign_string(&payload, 22), "Downtown ^");
    }

    #[test]
    fn road_sign_rotation_round_trips_through_gizmo_payload_helpers() {
        let mut effect = Dff2dEffect {
            position: V3::default(),
            effect_id: 7,
            payload: dff_2dfx_default_payload(7),
        };
        let rotation = V3 {
            x: 24.5,
            y: -90.0,
            z: 12.25,
        };
        assert!(set_dff_2dfx_effect_rotation(&mut effect, rotation));
        assert_eq!(dff_2dfx_effect_rotation(&effect), Some(rotation));

        let mut light = Dff2dEffect {
            position: V3::default(),
            effect_id: 0,
            payload: dff_2dfx_default_payload(0),
        };
        assert!(!set_dff_2dfx_effect_rotation(&mut light, rotation));
        assert_eq!(dff_2dfx_effect_rotation(&light), None);
    }

    #[test]
    fn new_coronas_use_compact_default_sizes() {
        let default = dff_2dfx_default_light_payload();
        assert_eq!(f32::from_le_bytes(read_payload(&default, 12)), 0.75);
        assert!(
            DFF_CORONA_PRESETS
                .iter()
                .all(|preset| preset.corona_size <= 1.25)
        );
        assert_eq!(DFF_GENERATED_CORONA_SIZE, 0.40);
    }

    #[test]
    fn traffic_corona_presets_have_all_three_native_states() {
        let traffic = &DFF_CORONA_PRESETS[..3];
        assert!(traffic.iter().all(|preset| preset.show_mode == 7));
        assert_eq!(traffic[0].color[..3], [255, 0, 0]);
        assert!(traffic[1].color[0] > 200 && traffic[1].color[1] > 100);
        assert!(traffic[2].color[0] <= 200);
        assert!(traffic.iter().all(|preset| preset.pointlight_range == 18.0));
    }

    #[test]
    fn traffic_coronas_are_labeled_by_head_and_state_after_payload_edits() {
        let positions = [
            V3 {
                x: 0.00603,
                y: 0.30,
                z: 3.38062,
            },
            V3 {
                x: 0.00603,
                y: 0.30,
                z: 3.09296,
            },
            V3 {
                x: 0.00603,
                y: 0.30,
                z: 2.79663,
            },
            V3 {
                x: 0.14476,
                y: 0.04,
                z: 1.39783,
            },
            V3 {
                x: 0.14476,
                y: 0.04,
                z: 1.19415,
            },
            V3 {
                x: 0.14476,
                y: 0.04,
                z: 0.99310,
            },
        ];
        let preset_indices = [0usize, 1, 2, 0, 1, 2];
        let mut effects = positions
            .into_iter()
            .zip(preset_indices)
            .map(|(position, preset_index)| Dff2dEffect {
                position,
                effect_id: 0,
                payload: dff_2dfx_corona_preset_payload(DFF_CORONA_PRESETS[preset_index]),
            })
            .collect::<Vec<_>>();

        // Changing a size/flag makes this no longer byte-identical to a preset,
        // but the semantic label must remain intact.
        effects[4].payload[12..16].copy_from_slice(&0.25f32.to_le_bytes());
        effects[4].payload[24] = 0x60;

        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 0),
            "Upper Traffic Light — Red"
        );
        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 1),
            "Upper Traffic Light — Amber"
        );
        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 2),
            "Upper Traffic Light — Green"
        );
        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 3),
            "Lower Traffic Light — Red"
        );
        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 4),
            "Lower Traffic Light — Amber"
        );
        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 5),
            "Lower Traffic Light — Green"
        );
    }

    #[test]
    fn edited_common_coronas_keep_semantic_labels() {
        let mut warm = dff_2dfx_corona_preset_payload(DFF_CORONA_PRESETS[3]);
        warm[12..16].copy_from_slice(&0.75f32.to_le_bytes());
        let effects = vec![Dff2dEffect {
            position: V3::default(),
            effect_id: 0,
            payload: warm,
        }];

        assert_eq!(
            dff_2dfx_effect_display_name(&effects, 0),
            "Street / Path Light — Warm"
        );
    }

    #[test]
    fn specialized_corona_presets_apply_stock_show_modes() {
        assert_eq!(DFF_CORONA_PRESETS[6].show_mode, 6);
        assert_eq!(DFF_CORONA_PRESETS[7].show_mode, 8);
        assert_eq!(DFF_CORONA_PRESETS[8].show_mode, 3);
        assert_eq!(DFF_CORONA_PRESETS[9].show_mode, 1);
    }

    #[test]
    fn generated_corona_pointlight_reaches_nice_street_level() {
        let effect = dff_2dfx_generated_corona(PointEmitterCoronaSource {
            position: V3 {
                x: 0.0,
                y: 0.0,
                z: 9.705,
            },
            color: neutral_vertex_color(),
            day: false,
            night: true,
            range: 64.0,
            height_above_model_base: 9.705,
        });

        let expected = 9.705 * DFF_GENERATED_POINTLIGHT_HEIGHT_MULTIPLIER
            + DFF_GENERATED_POINTLIGHT_RANGE_ADDITIVE;
        assert_eq!(&effect.payload[8..12], &expected.to_le_bytes());
    }

    #[test]
    fn only_marker_tagged_lights_are_generated_coronas() {
        let manual = Dff2dEffect {
            effect_id: 0,
            payload: dff_2dfx_default_light_payload(),
            ..Dff2dEffect::default()
        };
        assert!(!dff_2dfx_is_generated_corona(&manual));

        let generated = dff_2dfx_generated_corona(PointEmitterCoronaSource {
            position: V3::default(),
            color: neutral_vertex_color(),
            day: true,
            night: true,
            range: 16.0,
            height_above_model_base: 0.0,
        });
        assert_eq!(
            generated.payload[DFF_2DFX_LIGHT_FLAGS_1_OFFSET],
            0x02 | 0x20 | 0x40
        );
        assert!(dff_2dfx_is_generated_corona(&generated));

        let mut flags_marker_legacy = Dff2dEffect {
            effect_id: 0,
            payload: dff_2dfx_default_light_payload(),
            ..Dff2dEffect::default()
        };
        flags_marker_legacy.payload[DFF_2DFX_LIGHT_FLAGS_2_OFFSET] =
            0x04 | DFF_GENERATED_CORONA_FLAGS2_MARKER;
        assert!(dff_2dfx_is_generated_corona(&flags_marker_legacy));

        let mut legacy = Dff2dEffect {
            effect_id: 0,
            payload: dff_2dfx_default_light_payload(),
            ..Dff2dEffect::default()
        };
        legacy.payload[DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET
            ..DFF_2DFX_LIGHT_SHADOW_TEXTURE_OFFSET + DFF_GENERATED_CORONA_MARKER.len()]
            .copy_from_slice(DFF_GENERATED_CORONA_MARKER);
        assert!(dff_2dfx_is_generated_corona(&legacy));
    }

    #[test]
    fn regeneration_replaces_only_tagged_coronas() {
        let manual = Dff2dEffect {
            effect_id: 0,
            payload: dff_2dfx_default_light_payload(),
            ..Dff2dEffect::default()
        };
        let old_generated = dff_2dfx_generated_corona(PointEmitterCoronaSource {
            position: V3::default(),
            color: neutral_vertex_color(),
            day: false,
            night: true,
            range: 12.0,
            height_above_model_base: 0.0,
        });
        let new_generated = dff_2dfx_generated_corona(PointEmitterCoronaSource {
            position: V3 {
                x: 4.0,
                y: 5.0,
                z: 6.0,
            },
            color: V3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            day: true,
            night: false,
            range: 32.0,
            height_above_model_base: 6.0,
        });
        let mut raw = RawMesh {
            effects_2dfx: vec![manual.clone(), old_generated],
            ..RawMesh::default()
        };

        assert_eq!(
            replace_generated_coronas(&mut raw, vec![new_generated.clone()]),
            (1, 1)
        );
        assert!(raw.effects_2dfx == vec![manual, new_generated]);
    }

    #[test]
    fn global_corona_worker_processes_raw_dff_override() {
        let root = std::env::temp_dir().join(format!(
            "eagle_corona_worker_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let raw = RawMesh {
            vertices: vec![
                V3::default(),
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
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            material_textures: vec!["lamp".to_string()],
            materials: vec![RawMaterial {
                color: V3 {
                    x: 0.2,
                    y: 0.4,
                    z: 0.8,
                },
                ..RawMaterial::default()
            }],
            ..RawMesh::default()
        };
        let emitter = MaterialEmitter {
            enabled: true,
            cast_mode: MaterialEmitterCastMode::Point,
            falloff_distance: 36.0,
            day: false,
            night: true,
            use_material_color: false,
            ..MaterialEmitter::default()
        };
        let day_color = V3 {
            x: 0.2,
            y: 0.3,
            z: 0.4,
        };
        let night_color = V3 {
            x: 0.1,
            y: 0.15,
            z: 0.2,
        };
        let runtime_mesh = RenderMesh {
            parts: vec![RenderPart {
                list: 0,
                vbo: 0,
                vertices: 3,
                material_index: 0,
                component: 0,
                texture: 0,
                lightmap_texture: 0,
                texture_width: 0,
                texture_height: 0,
                texture_name: "lamp".to_string(),
                texture_fingerprint: None,
                texture_missing: false,
                transparency: TransparencyMode::Opaque,
                alpha: 1.0,
                material_color: neutral_vertex_color(),
                material_ambient: 1.0,
                use_lighting: false,
                vehicle_material_role: None,
                emissive: false,
                cpu_vertices: [
                    V3::default(),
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
                ]
                .into_iter()
                .map(|pos| Vertex {
                    pos,
                    normal: V3 {
                        x: 0.0,
                        y: 0.0,
                        z: 1.0,
                    },
                    uv: V2::default(),
                    lightmap_uv: V2::default(),
                    color: day_color,
                    day_color,
                    night_color,
                    base_day_color: neutral_vertex_color(),
                    base_night_color: neutral_vertex_color(),
                    day_alpha: 1.0,
                    night_alpha: 1.0,
                    alpha: 1.0,
                })
                .collect(),
                face_indices: vec![0],
            }],
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ONE,
            },
            material_animations: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            component_pivots: Vec::new(),
        };
        let dirty_mesh_key = "lamp.dff|test.txd".to_string();
        let context = CoronaGenerationContext {
            root,
            emitters: HashMap::from([(material_emitter_key("lamp.dff", 0), emitter)]),
            byte_overrides: BTreeMap::new(),
            raw_overrides: BTreeMap::from([(
                asset_key("lamp.dff", ".dff"),
                ("lamp.dff".to_string(), raw),
            )]),
            vertex_mesh_overrides: BTreeMap::from([(
                asset_key("lamp.dff", ".dff"),
                vec![(dirty_mesh_key.clone(), runtime_mesh)],
            )]),
            deleted_assets: HashSet::new(),
            building_dffs: HashSet::new(),
        };
        let (progress, _) = mpsc::channel();

        let result = generate_all_dff_2dfx_coronas(context, &progress).unwrap();

        assert_eq!(result.scanned, 1);
        assert_eq!(result.created, 1);
        assert_eq!(result.replacements.len(), 1);
        assert_eq!(
            result.replacements[0].preserved_vertex_mesh_keys,
            vec![dirty_mesh_key]
        );
        let reparsed = parse_dff_mesh(&result.replacements[0].bytes);
        assert_eq!(reparsed.effects_2dfx.len(), 1);
        assert!(
            reparsed
                .prelit_colors
                .iter()
                .all(|color| to_mq(*color).distance(to_mq(day_color)) < 0.01)
        );
        assert!(
            reparsed
                .night_prelit_colors
                .iter()
                .all(|color| to_mq(*color).distance(to_mq(night_color)) < 0.01)
        );
        assert_eq!(
            &reparsed.effects_2dfx[0].payload[8..12],
            &DFF_GENERATED_POINTLIGHT_RANGE_ADDITIVE.to_le_bytes()
        );
        assert_eq!(
            reparsed.effects_2dfx[0].payload[3],
            DFF_GENERATED_CORONA_ALPHA
        );
        assert_eq!(
            &reparsed.effects_2dfx[0].payload[12..16],
            &DFF_GENERATED_CORONA_SIZE.to_le_bytes()
        );
        assert_eq!(
            reparsed.effects_2dfx[0].payload[DFF_2DFX_LIGHT_FLAGS_1_OFFSET],
            0x02 | 0x40
        );
        assert_eq!(
            reparsed.effects_2dfx[0].payload[DFF_2DFX_LIGHT_FLAGS_2_OFFSET],
            0x04
        );
        assert!(dff_2dfx_is_generated_corona(&reparsed.effects_2dfx[0]));
    }

    #[test]
    fn collision_material_selection_finds_matching_faces_and_vertices() {
        let vertices = vec![V3::default(); 7];
        let bounds = bounds_from_vertices(&vertices);
        let mesh = CollisionMesh {
            name: "materials".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![
                test_face(0, 1, 2, 4, 130),
                test_face(2, 3, 4, 9, 130),
                test_face(2, 5, 6, 4, 130),
            ],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        assert_eq!(
            col_face_indices_with_material(&mesh, 4),
            [0, 2].into_iter().collect()
        );
        assert_eq!(
            col_vertex_indices_with_material(&mesh, 4),
            [0, 1, 2, 5, 6].into_iter().collect()
        );
    }

    #[test]
    fn optimize_merges_coplanar_stacked_rectangles_when_material_matches() {
        let mut mesh = stacked_wall_mesh(&[1, 1, 1, 1]);

        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(removed, 6);
        assert_eq!(mesh.faces.len(), 2);
        assert!(mesh.faces.iter().all(|face| face.material == 1));
    }

    #[test]
    fn optimize_merges_coplanar_rectangles_with_mixed_winding() {
        let mut mesh = stacked_wall_mesh(&[1, 1, 1]);
        mesh.faces[2] = test_face(mesh.faces[2].a, mesh.faces[2].c, mesh.faces[2].b, 1, 130);

        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(removed, 4);
        assert_eq!(mesh.faces.len(), 2);
        assert!(mesh.faces.iter().all(|face| face.material == 1));
    }

    #[test]
    fn cleanup_welds_duplicate_seams_before_merging_planes() {
        let vertices = vec![
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 10.0,
            },
        ];
        let bounds = bounds_from_vertices(&vertices);
        let mut mesh = CollisionMesh {
            name: "seamed_plane".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![
                test_face(0, 1, 3, 1, 130),
                test_face(0, 3, 2, 1, 130),
                test_face(4, 5, 7, 1, 130),
                test_face(4, 7, 6, 1, 130),
            ],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let welded = merge_col_vertices_by_distance(&mut mesh, MERGE_BY_DISTANCE_DEFAULT);
        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(welded, 2);
        assert_eq!(removed, 2);
        assert_eq!(mesh.faces.len(), 2);
    }

    #[test]
    fn optimize_merges_coplanar_plane_with_t_junction_boundary() {
        let vertices = vec![
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 20.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 20.0,
            },
        ];
        let bounds = bounds_from_vertices(&vertices);
        let mut mesh = CollisionMesh {
            name: "t_junction_plane".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![
                test_face(0, 1, 4, 1, 130),
                test_face(0, 4, 3, 1, 130),
                test_face(1, 2, 5, 1, 130),
                test_face(1, 5, 4, 1, 130),
                test_face(3, 4, 7, 1, 130),
                test_face(3, 7, 6, 1, 130),
                test_face(4, 5, 7, 1, 130),
            ],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(removed, 5);
        assert_eq!(mesh.faces.len(), 2);
    }

    #[test]
    fn selected_cleanup_merges_non_manifold_coplanar_patch() {
        let vertices = vec![
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 10.0,
            },
        ];
        let bounds = bounds_from_vertices(&vertices);
        let mut mesh = CollisionMesh {
            name: "non_manifold_patch".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![
                test_face(0, 1, 4, 1, 130),
                test_face(0, 4, 3, 1, 130),
                test_face(1, 2, 5, 1, 130),
                test_face(1, 5, 4, 1, 130),
                test_face(1, 4, 5, 1, 130),
            ],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        let selected = (0..mesh.faces.len()).collect::<BTreeSet<_>>();

        let removed = simplify_selected_col_faces(&mut mesh, &selected);

        assert_eq!(removed, 3);
        assert_eq!(mesh.faces.len(), 2);
    }

    #[test]
    fn global_cleanup_finds_projected_touching_coplanar_patch() {
        let vertices = vec![
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 10.0,
            },
            V3 {
                x: 20.0,
                y: 0.0,
                z: 10.0,
            },
        ];
        let bounds = bounds_from_vertices(&vertices);
        let mut mesh = CollisionMesh {
            name: "projected_touch_patch".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![
                test_face(0, 1, 4, 1, 130),
                test_face(0, 4, 3, 1, 130),
                test_face(1, 2, 5, 1, 130),
                test_face(1, 5, 4, 1, 130),
                test_face(1, 4, 5, 1, 130),
            ],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(removed, 3);
        assert_eq!(mesh.faces.len(), 2);
    }

    #[test]
    fn optimize_keeps_material_boundaries() {
        let mut mesh = stacked_wall_mesh(&[1, 1, 2, 2]);

        let removed = simplify_col_coplanar_faces(&mut mesh);

        assert_eq!(removed, 4);
        assert_eq!(mesh.faces.len(), 4);
        assert_eq!(
            mesh.faces.iter().filter(|face| face.material == 1).count(),
            2
        );
        assert_eq!(
            mesh.faces.iter().filter(|face| face.material == 2).count(),
            2
        );
    }

    #[test]
    fn merge_raw_vertices_by_distance_preserves_sidecar_streams() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
                V3 {
                    x: 0.00005,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 1.0,
                    y: 0.0,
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
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
            ],
            secondary_uvs: vec![vec![
                V2 { u: 0.25, v: 0.75 },
                V2 { u: 0.25, v: 0.75 },
                V2 { u: 0.75, v: 0.25 },
            ]],
            prelit_colors: vec![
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
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
            ],
            prelit_alphas: vec![0.25, 0.5, 0.75],
            night_prelit_colors: Vec::new(),
            night_prelit_alphas: vec![0.125, 0.625, 0.875],
            light_flags: vec![true, false, true],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            material_textures: Vec::new(),
            materials: Vec::new(),
            material_animations: Vec::new(),
            uv_anim_dictionaries: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            frames: Vec::new(),
        };

        let merged = merge_raw_vertices_by_distance(&mut raw, MERGE_BY_DISTANCE_DEFAULT);

        assert_eq!(merged, 1);
        assert_eq!(raw.vertices.len(), 2);
        assert_eq!(raw.uvs.len(), 2);
        assert_eq!(
            raw.secondary_uvs,
            vec![vec![V2 { u: 0.25, v: 0.75 }, V2 { u: 0.75, v: 0.25 },]]
        );
        assert_eq!(raw.prelit_colors[0].x, 1.0);
        assert_eq!(raw.prelit_alphas, vec![0.25, 0.75]);
        assert_eq!(raw.night_prelit_alphas, vec![0.125, 0.875]);
        assert_eq!(raw.light_flags, vec![true, true]);
        assert!(raw.triangles.is_empty());
    }

    #[test]
    fn merge_raw_vertices_by_distance_keeps_uv_seams() {
        // Two co-located vertices with different UVs (a texture seam) must not weld.
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
                V3::default(),
                V3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
            ],
            normals: Vec::new(),
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.5, v: 1.0 },
            ],
            secondary_uvs: Vec::new(),
            prelit_colors: Vec::new(),
            prelit_alphas: Vec::new(),
            night_prelit_colors: Vec::new(),
            night_prelit_alphas: Vec::new(),
            light_flags: Vec::new(),
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            material_textures: Vec::new(),
            materials: Vec::new(),
            material_animations: Vec::new(),
            uv_anim_dictionaries: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            frames: Vec::new(),
        };

        let merged = merge_raw_vertices_by_distance(&mut raw, MERGE_BY_DISTANCE_DEFAULT);

        assert_eq!(merged, 0);
        assert_eq!(raw.vertices.len(), 3);
        assert_eq!(raw.uvs.len(), 3);
        assert_eq!(raw.triangles.len(), 1);
    }

    #[test]
    fn merge_selected_dff_vertices_preserves_uv_seams() {
        let mut raw = RawMesh {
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
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            normals: Vec::new(),
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 0.0, v: 1.0 },
            ],
            secondary_uvs: Vec::new(),
            prelit_colors: Vec::new(),
            prelit_alphas: Vec::new(),
            night_prelit_colors: Vec::new(),
            night_prelit_alphas: Vec::new(),
            light_flags: Vec::new(),
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 4,
                    b: 3,
                    c: 5,
                    material: 0,
                },
            ],
            material_textures: Vec::new(),
            materials: Vec::new(),
            material_animations: Vec::new(),
            uv_anim_dictionaries: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            frames: Vec::new(),
        };
        let selected = [1usize, 4usize].into_iter().collect::<BTreeSet<_>>();

        let (_, uv_groups) = merge_selected_raw_vertices_preserving_uvs(
            &mut raw,
            &selected,
            Some(4),
            DffMergeTarget::Center,
        )
        .unwrap();
        compact_raw_vertices(&mut raw);

        assert_eq!(uv_groups, 2);
        assert_eq!(raw.vertices.len(), 6);
        assert_eq!(raw.uvs.len(), 6);
        assert_eq!(raw.triangles.len(), 2);
        let merged = raw
            .vertices
            .iter()
            .enumerate()
            .filter_map(|(idx, vertex)| {
                ((vertex.x - 1.0).abs() < f32::EPSILON
                    && vertex.y.abs() < f32::EPSILON
                    && vertex.z.abs() < f32::EPSILON)
                    .then_some(raw.uvs[idx])
            })
            .collect::<Vec<_>>();
        assert!(merged.contains(&V2 { u: 1.0, v: 0.0 }));
        assert!(merged.contains(&V2 { u: 0.0, v: 0.0 }));
    }

    #[test]
    fn merge_selected_dff_vertices_can_use_last_position() {
        let mut raw = RawMesh {
            vertices: vec![
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 4.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 2.0,
                    z: 0.0,
                },
                V3 {
                    x: 5.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 5.0,
                    y: 1.0,
                    z: 0.0,
                },
            ],
            normals: Vec::new(),
            uvs: vec![
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 0.0, v: 0.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 1.0, v: 1.0 },
                V2 { u: 1.0, v: 0.0 },
                V2 { u: 1.0, v: 1.0 },
            ],
            secondary_uvs: Vec::new(),
            prelit_colors: Vec::new(),
            prelit_alphas: Vec::new(),
            night_prelit_colors: Vec::new(),
            night_prelit_alphas: Vec::new(),
            light_flags: Vec::new(),
            triangles: vec![
                Tri {
                    a: 0,
                    b: 2,
                    c: 3,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 4,
                    c: 5,
                    material: 0,
                },
            ],
            material_textures: Vec::new(),
            materials: Vec::new(),
            material_animations: Vec::new(),
            uv_anim_dictionaries: Vec::new(),
            uv_animations: Vec::new(),
            effects_2dfx: Vec::new(),
            components: Vec::new(),
            frames: Vec::new(),
        };
        let selected = [0usize, 1usize].into_iter().collect::<BTreeSet<_>>();

        let (position, uv_groups) = merge_selected_raw_vertices_preserving_uvs(
            &mut raw,
            &selected,
            Some(1),
            DffMergeTarget::Last,
        )
        .unwrap();
        compact_raw_vertices(&mut raw);

        assert_eq!(position.x, 4.0);
        assert_eq!(uv_groups, 1);
        assert_eq!(raw.vertices[0].x, 4.0);
    }

    #[test]
    fn gif_flipbook_uses_dragonff_uv_anim_slots() {
        let fb = GifFlipbook {
            rgba: Vec::new(),
            width: 128,
            height: 64,
            cols: 2,
            rows: 2,
            frame_count: 4,
            frame_starts: vec![0.0, 0.1, 0.2, 0.3],
            duration: 0.4,
        };
        let animation = build_gif_uv_animation("atlas_gif", &fb);

        assert_eq!(animation.frames[0].uv, [0.0, 0.5, 0.5, 0.0, 0.0, 0.5]);
        assert_eq!(animation.frames[2].uv, [0.0, 0.5, 0.5, 0.0, 0.5, 0.5]);
        assert_eq!(animation.frames[4].uv, [0.0, 0.5, 0.5, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn default_uv_scroll_ends_on_a_seamless_wrapped_tile() {
        let animation = default_dff_uv_animation("continuous_scroll");
        let first = animation.frames.first().unwrap();
        let last = animation.frames.last().unwrap();

        assert_eq!(last.uv[4] - first.uv[4], -1.0);
        assert_eq!(last.uv[5] - first.uv[5], 0.0);
        assert_eq!((last.uv[4] - first.uv[4]).fract(), 0.0);
    }

    #[test]
    fn merge_col_vertices_by_distance_remaps_faces() {
        let vertices = vec![
            V3::default(),
            V3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 1.00005,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
        ];
        let bounds = bounds_from_vertices(&vertices);
        let mut mesh = CollisionMesh {
            name: "merge".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices,
            faces: vec![test_face(0, 1, 3, 1, 130), test_face(0, 2, 3, 1, 130)],
            bounds,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let merged = merge_col_vertices_by_distance(&mut mesh, MERGE_BY_DISTANCE_DEFAULT);

        assert_eq!(merged, 1);
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.faces.len(), 2);
        assert_eq!(mesh.faces[1].b, mesh.faces[0].b);
    }

    fn assert_closed_shadow_edges(mesh: &GeneratedShadowMesh) {
        let mut edges = HashMap::<(u16, u16), usize>::new();
        for face in &mesh.faces {
            for (a, b) in [(face.a, face.b), (face.b, face.c), (face.c, face.a)] {
                let edge = if a < b { (a, b) } else { (b, a) };
                *edges.entry(edge).or_default() += 1;
            }
        }
        assert!(
            edges.values().all(|uses| *uses == 2),
            "generated skin contains non-closed edges: {edges:?}"
        );
    }

    fn signed_shadow_volume(mesh: &GeneratedShadowMesh, faces: &[usize]) -> f64 {
        faces.iter().fold(0.0, |volume, face_index| {
            let face = &mesh.faces[*face_index];
            let a = mesh.vertices[face.a as usize];
            let b = mesh.vertices[face.b as usize];
            let c = mesh.vertices[face.c as usize];
            volume
                + (a.x as f64 * (b.y as f64 * c.z as f64 - b.z as f64 * c.y as f64)
                    + a.y as f64 * (b.z as f64 * c.x as f64 - b.x as f64 * c.z as f64)
                    + a.z as f64 * (b.x as f64 * c.y as f64 - b.y as f64 * c.x as f64))
                    / 6.0
        })
    }

    #[test]
    fn shadow_skin_closes_an_open_triangle() {
        let vertices = vec![
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 10.0,
                z: 0.0,
            },
        ];
        let source = CollisionMesh {
            name: "open".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            bounds: bounds_from_vertices(&vertices),
            vertices,
            faces: vec![test_face(0, 1, 2, 0, 0)],
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let shadow = generate_closed_shadow_skin(source).unwrap();

        assert_eq!(shadow.vertices.len(), 6);
        assert_eq!(shadow.faces.len(), 8);
        assert_eq!(shadow.closed_borders, 3);
        assert_eq!(shadow.closed_components, 1);
        assert_closed_shadow_edges(&shadow);
        assert!(signed_shadow_volume(&shadow, &(0..shadow.faces.len()).collect::<Vec<_>>()) < 0.0);
        assert!(
            shadow
                .faces
                .iter()
                .all(|face| face.material == 0 && face.light == 255)
        );
    }

    #[test]
    fn shadow_skin_converts_collision_primitives_to_closed_triangles() {
        let source = CollisionMesh {
            name: "box".to_string(),
            spheres: Vec::new(),
            boxes: vec![CollisionBox {
                min: V3 {
                    x: -1.0,
                    y: -2.0,
                    z: -3.0,
                },
                max: V3 {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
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
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let shadow = generate_closed_shadow_skin(source).unwrap();

        assert_eq!(shadow.vertices.len(), 8);
        assert_eq!(shadow.faces.len(), 12);
        assert_eq!(shadow.closed_borders, 0);
        assert_eq!(shadow.closed_components, 1);
        assert_closed_shadow_edges(&shadow);
    }

    #[test]
    fn shadow_skin_orients_disconnected_closed_components_for_gta() {
        let vertices = vec![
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
            V3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            V3 {
                x: 3.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 3.0,
                y: 1.0,
                z: 0.0,
            },
            V3 {
                x: 3.0,
                y: 0.0,
                z: 1.0,
            },
        ];
        // The first tetrahedron has positive signed volume and the second has
        // negative signed volume, reproducing d3_h59's mixed component winding.
        let faces = vec![
            test_face(1, 2, 3, 7, 0),
            test_face(0, 3, 2, 7, 0),
            test_face(0, 1, 3, 7, 0),
            test_face(0, 2, 1, 7, 0),
            test_face(5, 7, 6, 9, 0),
            test_face(4, 6, 7, 9, 0),
            test_face(4, 7, 5, 9, 0),
            test_face(4, 5, 6, 9, 0),
        ];
        let source = CollisionMesh {
            name: "mixed_shells".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            bounds: bounds_from_vertices(&vertices),
            vertices,
            faces,
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };

        let shadow = generate_closed_shadow_skin(source).unwrap();

        assert_eq!(shadow.closed_components, 2);
        assert_eq!(shadow.closed_borders, 0);
        assert_closed_shadow_edges(&shadow);
        assert!(signed_shadow_volume(&shadow, &[0, 1, 2, 3]) < 0.0);
        assert!(signed_shadow_volume(&shadow, &[4, 5, 6, 7]) < 0.0);
        assert!(
            shadow
                .faces
                .iter()
                .all(|face| face.material == 0 && face.light == 255)
        );
    }

    #[test]
    fn shadow_border_uses_non_degenerate_diagonal_after_quantization() {
        let vertices = vec![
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
            V3 {
                x: 2.0,
                y: 0.0,
                z: 0.0,
            },
        ];
        let mut faces = Vec::new();

        append_closed_shadow_border_faces(&vertices, &mut faces, 0, 1, 2).unwrap();

        assert_eq!(faces.len(), 2);
        assert_eq!((faces[0].a, faces[0].b, faces[0].c), (0, 1, 2));
        assert_eq!((faces[1].a, faces[1].b, faces[1].c), (1, 3, 2));
        assert!(faces.iter().all(|face| shadow_triangle_has_area(
            &vertices,
            face.a as usize,
            face.b as usize,
            face.c as usize
        )));
    }

    #[test]
    fn shadow_border_grid_fallback_cannot_run_parallel_to_an_edge() {
        let source = vec![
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
        ];
        let boundary = vec![(0, 1)];

        let vertices = grid_safe_shadow_offset_vertices(&source, &boundary).unwrap();
        let mut faces = Vec::new();
        append_closed_shadow_border_faces(&vertices, &mut faces, 0, 1, source.len()).unwrap();

        assert_eq!(faces.len(), 2);
        assert!(faces.iter().all(|face| shadow_triangle_has_area(
            &vertices,
            face.a as usize,
            face.b as usize,
            face.c as usize
        )));
    }

    #[test]
    fn shadow_border_accepts_d3_h59_minimum_grid_triangle() {
        // Exact fixed-point coordinates captured from NICE's d3_h59 border.
        // Its valid area squared is no larger than f32::EPSILON, which must
        // never be treated as a geometric zero threshold.
        let vertices = vec![
            V3 {
                x: 6.0 / 128.0,
                y: -1.0 / 128.0,
                z: 168.0 / 128.0,
            },
            V3 {
                x: 6.0 / 128.0,
                y: -3.0 / 128.0,
                z: 166.0 / 128.0,
            },
            V3 {
                x: 8.0 / 128.0,
                y: 1.0 / 128.0,
                z: 170.0 / 128.0,
            },
            V3 {
                x: 8.0 / 128.0,
                y: -1.0 / 128.0,
                z: 168.0 / 128.0,
            },
        ];
        let area_squared = (to_mq(vertices[1]) - to_mq(vertices[0]))
            .cross(to_mq(vertices[3]) - to_mq(vertices[0]))
            .length_squared();
        assert!(area_squared > 0.0);
        assert!(area_squared <= f32::EPSILON);

        let mut faces = Vec::new();
        append_closed_shadow_border_faces(&vertices, &mut faces, 0, 1, 2).unwrap();

        assert_eq!(faces.len(), 2);
        assert!(faces.iter().all(|face| shadow_triangle_has_area(
            &vertices,
            face.a as usize,
            face.b as usize,
            face.c as usize
        )));
    }

    #[test]
    fn duplicate_texture_suggestion_keeps_suffix_with_long_texture_names() {
        let source = "abcdefghijklmnopqrstuvwxyz123456";
        let first = suggested_duplicate_texture_name(&[source.to_string()], source);
        assert_eq!(first.len(), GTA_SA_TEXTURE_NAME_MAX);
        assert!(first.ends_with("_copy"));
        let second = suggested_duplicate_texture_name(&[source.to_string(), first.clone()], source);
        assert_eq!(second.len(), GTA_SA_TEXTURE_NAME_MAX);
        assert!(second.ends_with("_copy2"));
        assert_ne!(first, second);
    }

    #[test]
    fn txd_texture_search_is_case_insensitive_and_preserves_source_indices() {
        let entry = |name: &str| TextureArchiveEntry {
            name: name.to_string(),
            width: 16,
            height: 16,
            format: TxFormat::Dxt1,
            fingerprint: None,
            thumbnail: None,
        };
        let txd = EditingTxdState {
            name: "city.txd".to_string(),
            textures: vec![entry("brick"), entry("Road_Main"), entry("road_markings")],
            selected: 0,
            scroll: 0.0,
            search: "ROAD".to_string(),
            search_cursor: 4,
            search_anchor: None,
            search_active: true,
            category_filter: String::new(),
            preview_texture: None,
            preview_zoom: 1.0,
            preview_pan: Vec2::ZERO,
            preview_dragging: false,
            preview_drag_last: Vec2::ZERO,
            material_picker_open: false,
            material_picker_search: String::new(),
            material_picker_scroll: 0.0,
            material_picker_scope: CollisionMaterialAssignmentScope::ExactTxd,
        };

        assert_eq!(
            editing_txd_filtered_indices(&txd, &TextureMaterialClasses::default()),
            vec![1, 2]
        );

        let mut classes = TextureMaterialClasses::default();
        classes.set_texture_category("city", "Road_Main", Some("Road"));
        classes.set_texture_category("city", "road_markings", Some("UI"));
        let mut categorized = txd.clone();
        categorized.category_filter = "Road".to_string();
        assert_eq!(
            editing_txd_filtered_indices(&categorized, &classes),
            vec![1]
        );
        categorized.category_filter = "__uncategorized".to_string();
        assert!(editing_txd_filtered_indices(&categorized, &classes).is_empty());
    }

    #[test]
    fn txd_texture_wheel_scrolls_and_clamps_to_visible_rows() {
        assert_eq!(editing_txd_scroll_value(0.0, 38, 672.0, -1.0), 3.0);
        assert_eq!(editing_txd_scroll_value(15.0, 38, 672.0, -1.0), 17.0);
        assert_eq!(editing_txd_scroll_value(1.0, 38, 672.0, 2.0), 0.0);
    }

    #[test]
    fn txd_texture_wheel_does_not_scroll_when_every_row_is_visible() {
        assert_eq!(editing_txd_scroll_value(5.0, 8, 672.0, -4.0), 0.0);
    }

    #[test]
    fn separation_moves_only_selected_faces_and_compacts_vertex_streams() {
        let mut raw = RawMesh {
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
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
            ],
            uvs: vec![V2::default(); 4],
            prelit_colors: vec![neutral_vertex_color(); 4],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 1,
                    c: 2,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 3,
                    c: 2,
                    material: 1,
                },
            ],
            effects_2dfx: vec![Dff2dEffect::default()],
            ..RawMesh::default()
        };
        recalc_raw_normals(&mut raw);

        let (remaining, separated) = split_raw_mesh_faces(&raw, &BTreeSet::from([1usize])).unwrap();

        assert_eq!(remaining.triangles.len(), 1);
        assert_eq!(remaining.triangles[0].material, 0);
        assert_eq!(remaining.vertices.len(), 3);
        assert_eq!(remaining.uvs.len(), 3);
        assert_eq!(remaining.prelit_colors.len(), 3);
        assert_eq!(remaining.effects_2dfx.len(), 1);
        assert_eq!(separated.triangles.len(), 1);
        assert_eq!(separated.triangles[0].material, 1);
        assert_eq!(separated.vertices.len(), 3);
        assert_eq!(separated.uvs.len(), 3);
        assert_eq!(separated.prelit_colors.len(), 3);
        assert!(separated.effects_2dfx.is_empty());
    }

    #[test]
    fn imported_dff_material_limit_split_creates_safe_complete_groups() {
        let material_count = GTA_DFF_MATERIAL_LIMIT * 2 + 1;
        let raw = RawMesh {
            vertices: (0..material_count)
                .flat_map(|material| {
                    let x = material as f32 * 2.0;
                    [
                        V3 { x, y: 0.0, z: 0.0 },
                        V3 {
                            x: x + 1.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        V3 { x, y: 1.0, z: 0.0 },
                    ]
                })
                .collect(),
            triangles: (0..material_count)
                .map(|material| Tri {
                    a: (material * 3) as u32,
                    b: (material * 3 + 1) as u32,
                    c: (material * 3 + 2) as u32,
                    material: material as u16,
                })
                .collect(),
            material_textures: (0..material_count)
                .map(|material| format!("material_{material}"))
                .collect(),
            materials: vec![RawMaterial::default(); material_count],
            material_animations: vec![DffMaterialAnim::default(); material_count],
            effects_2dfx: vec![Dff2dEffect {
                position: V3::default(),
                effect_id: 0,
                payload: Vec::new(),
            }],
            ..RawMesh::default()
        };

        let groups = split_raw_mesh_by_material_limit(&raw).unwrap();
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups
                .iter()
                .map(dff_material_slot_count)
                .collect::<Vec<_>>(),
            [152, 152, 1]
        );
        assert_eq!(
            groups
                .iter()
                .map(|group| group.triangles.len())
                .sum::<usize>(),
            material_count
        );
        assert_eq!(groups[0].effects_2dfx.len(), 1);
        assert!(
            groups[1..]
                .iter()
                .all(|group| group.effects_2dfx.is_empty())
        );
        assert_eq!(groups[1].material_textures[0], "material_152");
        for (index, group) in groups.iter().enumerate() {
            let bytes = write_normalized_dff(group, &format!("group_{index}")).unwrap();
            assert!(max_dff_geometry_material_count(&bytes).unwrap() <= GTA_DFF_MATERIAL_LIMIT);
        }
    }

    #[test]
    fn imported_dff_material_repair_compacts_unused_declared_slots() {
        let mut raw = RawMesh {
            vertices: vec![
                V3::default(),
                V3 {
                    x: 1.0,
                    ..V3::default()
                },
                V3 {
                    y: 1.0,
                    ..V3::default()
                },
            ],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 152,
            }],
            material_textures: vec![String::new(); 153],
            materials: vec![RawMaterial::default(); 153],
            material_animations: vec![DffMaterialAnim::default(); 153],
            ..RawMesh::default()
        };
        raw.material_textures[152] = "used".to_string();

        let groups = split_raw_mesh_by_material_limit(&raw).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(dff_material_slot_count(&groups[0]), 1);
        assert_eq!(groups[0].material_textures, ["used"]);
        assert_eq!(groups[0].triangles[0].material, 0);
    }

    #[test]
    fn pivot_shift_and_placement_compensation_preserve_world_position() {
        let pivot = V3 {
            x: 1.0,
            y: 0.5,
            z: -0.25,
        };
        let original_vertex = V3 {
            x: 4.0,
            y: 2.0,
            z: 1.0,
        };
        let mut raw = RawMesh {
            vertices: vec![original_vertex],
            effects_2dfx: vec![Dff2dEffect {
                position: original_vertex,
                ..Dff2dEffect::default()
            }],
            ..RawMesh::default()
        };
        let placement = Placement {
            id: "source".to_string(),
            dff: "source".to_string(),
            zone: "zone".to_string(),
            tag: "object".to_string(),
            attrs: BTreeMap::from([("scale".to_string(), "2".to_string())]),
            pos: V3 {
                x: 10.0,
                y: 20.0,
                z: 30.0,
            },
            rot: V3 {
                x: 10.0,
                y: -20.0,
                z: 90.0,
            },
        };
        let original_matrix = placement_matrix(&placement);
        let before = original_matrix.transform_point3(to_mq(original_vertex));

        shift_raw_mesh_pivot(&mut raw, pivot);
        let offset = original_matrix.transform_vector3(to_mq(pivot));
        let mut compensated = placement.clone();
        compensated.pos = from_mq(to_mq(compensated.pos) + offset);
        let after = placement_matrix(&compensated).transform_point3(to_mq(raw.vertices[0]));

        assert!(before.distance(after) < 0.0001);
        assert_eq!(
            raw.effects_2dfx[0].position,
            V3 {
                x: 3.0,
                y: 1.5,
                z: 1.25
            }
        );
    }

    #[test]
    fn rotated_freeform_pivot_preserves_mesh_world_transform_and_bakes_geometry() {
        let pivot = DffFreeformPivot {
            position: V3 {
                x: 1.25,
                y: -0.75,
                z: 2.0,
            },
            rotation: V3 {
                x: 21.0,
                y: -34.0,
                z: 57.0,
            },
        };
        let vertex = V3 {
            x: 5.0,
            y: 2.0,
            z: -1.0,
        };
        let normal = V3 {
            x: 0.2,
            y: 0.7,
            z: 0.4,
        };
        let frame_pos = V3 {
            x: -2.0,
            y: 1.0,
            z: 3.0,
        };
        let mut raw = RawMesh {
            vertices: vec![vertex],
            normals: vec![normal],
            effects_2dfx: vec![Dff2dEffect {
                position: vertex,
                ..Dff2dEffect::default()
            }],
            frames: vec![RawMeshFrame {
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
                pos: frame_pos,
                ..RawMeshFrame::default()
            }],
            ..RawMesh::default()
        };
        let placement = Placement {
            id: "source".to_string(),
            dff: "source".to_string(),
            zone: "zone".to_string(),
            tag: "object".to_string(),
            attrs: BTreeMap::from([("scale".to_string(), "1.75".to_string())]),
            pos: V3 {
                x: 10.0,
                y: -20.0,
                z: 30.0,
            },
            rot: V3 {
                x: -11.0,
                y: 28.0,
                z: 73.0,
            },
        };
        let original_matrix = placement_matrix(&placement);
        let original_rotation = placement_rotation_matrix(&placement);
        let before_vertex = original_matrix.transform_point3(to_mq(vertex));
        let before_normal = original_rotation.transform_vector3(to_mq(normal).normalize());

        transform_raw_mesh_pivot(&mut raw, pivot);
        let (position, rotation) = compensated_dff_pivot_placement(&placement, pivot);
        let mut compensated = placement.clone();
        compensated.pos = position;
        compensated.rot = rotation;
        let compensated_matrix = placement_matrix(&compensated);
        let compensated_rotation = placement_rotation_matrix(&compensated);

        assert!(
            before_vertex.distance(compensated_matrix.transform_point3(to_mq(raw.vertices[0])))
                < 0.0002
        );
        assert!(
            before_vertex
                .distance(compensated_matrix.transform_point3(to_mq(raw.effects_2dfx[0].position)))
                < 0.0002
        );
        assert_eq!(raw.frames[0].pos, frame_pos);
        assert!(
            before_normal.distance(compensated_rotation.transform_vector3(to_mq(raw.normals[0])))
                < 0.0002
        );
    }

    #[test]
    fn pivot_rewrite_round_trip_keeps_entity_root_centered_and_moves_geometry() {
        let frame = RawMeshFrame {
            name: "atomic".to_string(),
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
            // GTA replaces a clump's root matrix with the entity matrix. DFF
            // imports therefore normalize this frame to the entity origin.
            pos: V3::default(),
        };
        let mut raw = RawMesh {
            vertices: vec![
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
            ],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 0,
            }],
            material_textures: vec![String::new()],
            materials: vec![RawMaterial::default()],
            material_animations: vec![DffMaterialAnim::default()],
            components: vec![RawMeshComponent {
                name: "atomic".to_string(),
                frame_index: Some(0),
                vertex_start: 0,
                vertex_end: 3,
                tri_start: 0,
                tri_end: 1,
                breakable: None,
            }],
            frames: vec![frame.clone()],
            ..RawMesh::default()
        };
        transform_raw_mesh_pivot(
            &mut raw,
            DffFreeformPivot {
                position: V3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                rotation: V3::default(),
            },
        );
        let bytes = write_normalized_dff(&raw, "pivoted").unwrap();
        let reparsed = parse_dff_mesh(&bytes);

        assert_eq!(reparsed.frames[0].pos, frame.pos);
        assert!((reparsed.vertices[0].x - 1.0).abs() < 0.0001);
        assert!((reparsed.vertices[1].x - 2.0).abs() < 0.0001);
    }

    #[test]
    fn freeform_pivot_transforms_col_and_materializes_rotated_native_boxes() {
        let surface = CollisionSurface {
            material: 4,
            flags: 1,
            brightness: 2,
            light: 3,
        };
        let mut mesh = CollisionMesh {
            name: "pivot.col".to_string(),
            spheres: vec![CollisionSphere {
                center: V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                radius: 0.5,
                surface: surface.clone(),
            }],
            boxes: vec![CollisionBox {
                min: V3 {
                    x: 1.0,
                    y: -1.0,
                    z: -1.0,
                },
                max: V3 {
                    x: 3.0,
                    y: 1.0,
                    z: 1.0,
                },
                surface,
            }],
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: Bounds {
                min: Vec3::new(1.0, -1.0, -1.0),
                max: Vec3::new(3.0, 1.0, 1.0),
            },
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        };
        transform_collision_mesh_pivot(
            &mut mesh,
            DffFreeformPivot {
                position: V3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                rotation: V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 45.0,
                },
            },
        )
        .unwrap();

        assert!(mesh.boxes.is_empty());
        assert_eq!(mesh.vertices.len(), COL_CUBOID_VERTEX_COUNT);
        assert_eq!(mesh.faces.len(), COL_CUBOID_FACE_COUNT);
        assert!((mesh.spheres[0].center.x - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.0001);
        assert!((mesh.spheres[0].center.y + std::f32::consts::FRAC_1_SQRT_2).abs() < 0.0001);

        let template = col_regeneration_template(&[], "pivot.col");
        let bytes = write_col_mesh_from_template(&template, &mesh).unwrap();
        assert!(!col_validation_has_errors(&validate_col_for_game_load(
            "pivot.col",
            &bytes
        )));
    }

    #[test]
    fn separated_dff_names_enforce_img_constraints() {
        assert_eq!(
            validate_separated_dff_name("lamp_part").unwrap(),
            ("lamp_part.dff".to_string(), "lamp_part".to_string())
        );
        assert!(validate_separated_dff_name("../lamp").is_err());
        assert!(validate_separated_dff_name("lamp part").is_err());
        assert!(validate_separated_dff_name("1234567890123456789").is_ok());
        assert!(validate_separated_dff_name("12345678901234567890").is_err());
        assert!(validate_separated_dff_name("this_name_is_far_too_long_for_an_img_entry").is_err());
    }

    #[test]
    fn direct_img_save_clears_only_matching_global_staging() {
        let mut replacements = BTreeMap::from([
            (
                "saved.txd".to_string(),
                ("saved.txd".to_string(), vec![1, 2, 3]),
            ),
            (
                "newer.txd".to_string(),
                ("newer.txd".to_string(), vec![9, 9, 9]),
            ),
        ]);
        let mut txd_writes = HashSet::from(["saved.txd".to_string(), "newer.txd".to_string()]);

        reconcile_saved_global_asset_staging(
            &mut replacements,
            &mut txd_writes,
            "saved.txd",
            &[1, 2, 3],
        );
        reconcile_saved_global_asset_staging(
            &mut replacements,
            &mut txd_writes,
            "newer.txd",
            &[1, 2, 3],
        );

        assert!(!replacements.contains_key("saved.txd"));
        assert!(!txd_writes.contains("saved.txd"));
        assert_eq!(replacements["newer.txd"].1, vec![9, 9, 9]);
        assert!(txd_writes.contains("newer.txd"));
    }

    fn empty_capsule_test_mesh() -> CollisionMesh {
        CollisionMesh {
            name: "capsule_test".to_string(),
            spheres: Vec::new(),
            boxes: Vec::new(),
            vertices: Vec::new(),
            faces: Vec::new(),
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
            shadow_vertices: Vec::new(),
            shadow_faces: Vec::new(),
        }
    }

    fn test_editing_col_state(
        mesh: CollisionMesh,
        capsules: Vec<CollisionCapsule>,
        cuboids: Vec<CollisionCuboid>,
    ) -> EditingColState {
        EditingColState {
            name: "capsule_test.col".to_string(),
            mesh,
            bytes: minimal_col2_template("capsule_test"),
            source_model: ColModelIdentity {
                index: 0,
                name: "capsule_test".to_string(),
                magic: *b"COL2",
            },
            embedded_vehicle_dff: false,
            embedded_source_dff_bytes: None,
            dff_overlay: None,
            dff_overlay_name: None,
            dff_overlay_visible: false,
            editing_shadow: false,
            selected_face: 0,
            selected_faces: BTreeSet::new(),
            selected_edges: BTreeSet::new(),
            select_mode: EditingSelectMode::Vertex,
            face_scroll: 0.0,
            primitive_scroll: 0.0,
            selected_vertex: 0,
            selected_primitive: None,
            capsules,
            cuboids,
            box_pick_enabled: true,
            selected_vertices: BTreeSet::new(),
            hovered_face: None,
            hovered_vertex: None,
            dirty: false,
            panel_scroll: 0.0,
            panel_collapsed: col_default_collapsed(),
        }
    }

    #[test]
    fn selected_col_box_fits_exactly_to_object_bounds() {
        let mut mesh = empty_capsule_test_mesh();
        mesh.boxes.push(CollisionBox {
            min: V3 {
                x: -1.0,
                y: -1.0,
                z: -1.0,
            },
            max: V3 {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
            surface: CollisionSurface {
                material: 4,
                flags: 0,
                brightness: 0,
                light: 255,
            },
        });
        let mut col = test_editing_col_state(mesh, Vec::new(), Vec::new());
        col.selected_primitive = Some(CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Box,
            index: 0,
        });
        let object_bounds = Bounds {
            min: vec3(-7.5, 2.25, -0.125),
            max: vec3(14.0, 3.75, 9.5),
        };

        fit_selected_col_box_to_bounds(&mut col, object_bounds).unwrap();

        assert_eq!(col.mesh.boxes[0].min, from_mq(object_bounds.min));
        assert_eq!(col.mesh.boxes[0].max, from_mq(object_bounds.max));
        assert!(col.mesh.bounds == object_bounds);
        assert!(col.dirty);
    }

    #[test]
    fn rotated_col_box_fit_resets_rotation_and_matches_object_bounds() {
        let mut mesh = empty_capsule_test_mesh();
        let surface = CollisionSurface {
            material: 4,
            flags: 0,
            brightness: 0,
            light: 255,
        };
        let cuboid = append_cuboid_artifacts(
            &mut mesh,
            V3::default(),
            V3 {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 35.0,
            },
            surface,
        )
        .unwrap();
        let mut col = test_editing_col_state(mesh, Vec::new(), vec![cuboid]);
        col.selected_primitive = Some(CollisionPrimitiveSelection {
            kind: CollisionPrimitiveKind::Cuboid,
            index: 0,
        });
        let object_bounds = Bounds {
            min: vec3(-4.0, -2.0, 1.0),
            max: vec3(8.0, 6.0, 5.0),
        };

        fit_selected_col_box_to_bounds(&mut col, object_bounds).unwrap();

        assert_eq!(
            col.cuboids[0].center,
            V3 {
                x: 2.0,
                y: 2.0,
                z: 3.0
            }
        );
        assert_eq!(
            col.cuboids[0].half_extents,
            V3 {
                x: 6.0,
                y: 4.0,
                z: 2.0
            }
        );
        assert_eq!(col.cuboids[0].rotation, V3::default());
        assert!(col.mesh.bounds == object_bounds);
    }

    #[test]
    fn generated_primitive_ownership_covers_capsule_and_cuboid_but_not_shadow_layer() {
        let mut mesh = empty_capsule_test_mesh();
        let surface = CollisionSurface {
            material: 7,
            flags: 1,
            brightness: 2,
            light: 200,
        };
        let capsule = append_capsule_artifacts(
            &mut mesh,
            V3::default(),
            V3 {
                x: 0.0,
                y: 0.0,
                z: 3.0,
            },
            0.5,
            true,
            surface.clone(),
        )
        .unwrap();
        let cuboid = append_cuboid_artifacts(
            &mut mesh,
            V3 {
                x: 4.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 30.0,
            },
            surface,
        )
        .unwrap();
        let capsule_face = capsule.face_start;
        let capsule_vertex = capsule.vertex_start;
        let cuboid_face = cuboid.face_start;
        let cuboid_vertex = cuboid.vertex_start;
        let mut col = test_editing_col_state(mesh, vec![capsule], vec![cuboid]);

        assert!(
            col_generated_primitive_for_face(&col, capsule_face).is_some_and(|selection| {
                selection.kind == CollisionPrimitiveKind::Capsule && selection.index == 0
            })
        );
        assert!(
            col_generated_primitive_for_vertex(&col, cuboid_vertex).is_some_and(|selection| {
                selection.kind == CollisionPrimitiveKind::Cuboid && selection.index == 0
            })
        );
        assert!(col_faces_touch_generated_primitive(
            &col,
            [capsule_face, cuboid_face]
        ));
        assert!(col_vertices_touch_generated_primitive(
            &col,
            [capsule_vertex, cuboid_vertex]
        ));
        assert!(col_regular_topology_has_editable_primitives(&col));

        col.editing_shadow = true;
        assert!(col_generated_primitive_for_face(&col, capsule_face).is_none());
        assert!(col_generated_primitive_for_vertex(&col, cuboid_vertex).is_none());
        assert!(!col_regular_topology_has_editable_primitives(&col));
    }

    #[test]
    fn current_col_validation_serializes_the_edited_mesh() {
        let mut mesh = empty_capsule_test_mesh();
        mesh.vertices = vec![
            V3 {
                x: 300.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 301.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 300.0,
                y: 1.0,
                z: 0.0,
            },
        ];
        mesh.faces.push(capsule_generated_face(
            0,
            1,
            2,
            &CollisionSurface {
                material: 0,
                flags: 0,
                brightness: 0,
                light: 255,
            },
        ));
        let col = test_editing_col_state(mesh, Vec::new(), Vec::new());

        let error = current_editing_col_bytes(&col).unwrap_err();
        assert!(error.contains("signed 16-bit fixed-point range"));
    }

    #[test]
    fn capsule_materializes_two_spheres_and_editable_cylinder_extents() {
        let mut mesh = empty_capsule_test_mesh();
        let surface = CollisionSurface {
            material: 7,
            flags: 1,
            brightness: 2,
            light: 200,
        };
        let mut capsule = append_capsule_artifacts(
            &mut mesh,
            V3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: 0.0,
                y: 0.0,
                z: 4.0,
            },
            1.0,
            true,
            surface,
        )
        .unwrap();

        assert_eq!(mesh.spheres.len(), 2);
        assert_eq!(mesh.vertices.len(), COL_CAPSULE_VERTEX_COUNT);
        assert_eq!(mesh.faces.len(), COL_CAPSULE_FACE_COUNT);
        assert!(
            mesh.vertices[..COL_CAPSULE_SIDES]
                .iter()
                .all(|vertex| vertex.z.abs() < 0.0001)
        );
        assert!(
            mesh.vertices[COL_CAPSULE_SIDES..COL_CAPSULE_SIDES * 2]
                .iter()
                .all(|vertex| (vertex.z - 4.0).abs() < 0.0001)
        );

        capsule.round_edges = false;
        write_capsule_artifacts(&mut mesh, &mut capsule).unwrap();
        assert!(
            mesh.vertices[..COL_CAPSULE_SIDES]
                .iter()
                .all(|vertex| (vertex.z + 1.0).abs() < 0.0001)
        );
        assert!(
            mesh.vertices[COL_CAPSULE_SIDES..COL_CAPSULE_SIDES * 2]
                .iter()
                .all(|vertex| (vertex.z - 5.0).abs() < 0.0001)
        );
        assert!(
            mesh.faces
                .iter()
                .all(|face| face.material == 7 && face.light == 200)
        );
    }

    #[test]
    fn capsule_face_ranges_recover_after_col_face_reordering() {
        let mut mesh = empty_capsule_test_mesh();
        mesh.vertices.extend([
            V3 {
                x: -2.0,
                y: 0.0,
                z: 0.0,
            },
            V3 {
                x: -2.0,
                y: 1.0,
                z: 0.0,
            },
            V3 {
                x: -2.0,
                y: 0.0,
                z: 1.0,
            },
        ]);
        mesh.faces.push(capsule_generated_face(
            0,
            1,
            2,
            &CollisionSurface {
                material: 3,
                flags: 0,
                brightness: 0,
                light: 255,
            },
        ));
        let capsule = append_capsule_artifacts(
            &mut mesh,
            V3::default(),
            V3 {
                x: 0.0,
                y: 0.0,
                z: 3.0,
            },
            0.5,
            true,
            CollisionSurface {
                material: 5,
                flags: 0,
                brightness: 0,
                light: 255,
            },
        )
        .unwrap();
        mesh.faces.rotate_left(17);

        let valid = valid_capsules_for_mesh(&mut mesh, vec![capsule]);
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].face_start, 1);
        assert_eq!(mesh.faces.len(), 1 + COL_CAPSULE_FACE_COUNT);
        assert_eq!(mesh.faces[0].material, 3);
    }

    #[test]
    fn materialized_capsule_round_trips_as_game_loadable_native_col() {
        let mut mesh = empty_capsule_test_mesh();
        let capsule = append_capsule_artifacts(
            &mut mesh,
            V3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            V3 {
                x: 4.0,
                y: 6.0,
                z: 8.0,
            },
            0.75,
            true,
            CollisionSurface {
                material: 4,
                flags: 0,
                brightness: 0,
                light: 255,
            },
        )
        .unwrap();
        mesh.bounds = collision_mesh_bounds(&mesh.vertices, &mesh.spheres, &mesh.boxes);
        let source = CollisionGenerationSource {
            dff_name: "capsule_test.dff".to_string(),
            col_name: "capsule_test.col".to_string(),
            txd_name: None,
            raw_override: None,
            lod_only: false,
            definition_ids_to_assign: Vec::new(),
        };
        let generated = serialize_generated_collision(&source, mesh, &[]).unwrap();
        assert!(!col_validation_has_errors(&validate_col_for_game_load(
            "capsule_test.col",
            &generated.bytes
        )));
        let entry = ImgEntry {
            img_path: PathBuf::from("capsule_test.col"),
            name: "capsule_test.col".to_string(),
            offset: 0,
            size: generated.bytes.len() as u32,
        };
        let mut reparsed = parse_col_mesh(&generated.bytes, &entry).unwrap();
        let recovered = valid_capsules_for_mesh(&mut reparsed, vec![capsule]);
        assert_eq!(reparsed.spheres.len(), 2);
        assert_eq!(reparsed.faces.len(), COL_CAPSULE_FACE_COUNT);
        assert_eq!(recovered.len(), 1);
    }

    #[test]
    fn collision_shadow_face_resolution_prefers_face_over_material_and_texture() {
        let mut overrides = HashMap::new();
        overrides.insert(material_emitter_texture_key("wall"), false);
        overrides.insert(material_emitter_key("tower.dff", 2), true);
        overrides.insert(material_emitter_face_key("tower.dff", 9), false);

        assert!(!dff_face_casts_shadow_from_parts(
            &overrides,
            "tower.dff",
            9,
            2,
            "wall"
        ));
        assert!(dff_face_casts_shadow_from_parts(
            &overrides,
            "tower.dff",
            8,
            2,
            "wall"
        ));
        assert!(!dff_face_casts_shadow_from_parts(
            &overrides,
            "other.dff",
            8,
            2,
            "wall"
        ));
    }

    #[test]
    fn world_scale_uv_uses_transformed_world_distance_and_multiplier() {
        let mut raw = RawMesh {
            vertices: vec![
                V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 2.0,
                    y: 0.0,
                    z: 0.0,
                },
                V3 {
                    x: 0.0,
                    y: 3.0,
                    z: 0.0,
                },
            ],
            uvs: vec![V2::default(); 3],
            triangles: vec![Tri {
                a: 0,
                b: 1,
                c: 2,
                material: 4,
            }],
            ..RawMesh::default()
        };
        let mut attrs = BTreeMap::new();
        attrs.insert("scale".to_string(), "2".to_string());
        let placement = Placement {
            id: "grass_patch".to_string(),
            dff: "grass_patch".to_string(),
            zone: "test".to_string(),
            tag: "object".to_string(),
            attrs,
            pos: V3 {
                x: 10.0,
                y: 20.0,
                z: 0.0,
            },
            rot: V3::default(),
        };

        assert_eq!(
            world_scale_box_unwrap_material(&mut raw, 4, &placement, 0.5, false),
            3
        );
        assert_eq!(raw.uvs[0], V2 { u: 5.0, v: 10.0 });
        assert_eq!(raw.uvs[1], V2 { u: 7.0, v: 10.0 });
        assert_eq!(raw.uvs[2], V2 { u: 5.0, v: 13.0 });
    }

    #[test]
    fn world_uv_variation_is_identical_at_shared_world_seams() {
        let shared = vec3(412.25, -88.5, 17.0);
        let from_left_dff = varied_world_uv_position(shared);
        let from_right_dff = varied_world_uv_position(shared);
        assert_eq!(from_left_dff, from_right_dff);

        let nearby = varied_world_uv_position(shared + vec3(0.001, 0.0, 0.0));
        assert!(nearby.distance(from_left_dff) < 0.002);
        assert_ne!(from_left_dff, shared);
    }

    #[test]
    fn world_uv_variation_breaks_up_repeating_ground_directions() {
        let edge_at = |origin: Vec3| {
            varied_world_uv_position(origin + vec3(8.0, 0.0, 0.0))
                - varied_world_uv_position(origin)
        };
        let first = edge_at(vec3(0.0, 0.0, 0.0));
        let later = edge_at(vec3(24.0, 0.0, 0.0));
        assert!(first.distance(later) > 0.5);

        // The old single sine octave repeated every 96 world units. Hashed
        // noise must not recreate that regularity on a large grass plane.
        let start = vec3(250.0, -110.0, 4.0);
        let repeated = start + vec3(96.0, 0.0, 0.0);
        let start_offset = varied_world_uv_position(start) - start;
        let repeated_offset = varied_world_uv_position(repeated) - repeated;
        assert!(start_offset.distance(repeated_offset) > 0.5);
    }

    fn world_unwrap_placement() -> Placement {
        Placement {
            id: "terrain".to_string(),
            dff: "terrain".to_string(),
            zone: "test".to_string(),
            tag: "object".to_string(),
            attrs: BTreeMap::new(),
            pos: V3::default(),
            rot: V3::default(),
        }
    }

    fn world_unwrap_v3(x: f32, y: f32, z: f32) -> V3 {
        V3 { x, y, z }
    }

    /// Flat ground running into a tall steep wall. The two vertices on the
    /// crease belong to both, so their averaged normal leans toward the wall
    /// while the ground faces sharing them stay horizontal.
    fn world_unwrap_ridge_mesh() -> RawMesh {
        RawMesh {
            vertices: vec![
                world_unwrap_v3(0.0, 0.0, 0.0),
                world_unwrap_v3(0.0, 5.0, 0.0),
                world_unwrap_v3(10.0, 0.0, 0.0),
                world_unwrap_v3(10.0, 5.0, 0.0),
                world_unwrap_v3(12.0, 0.0, 30.0),
                world_unwrap_v3(12.0, 5.0, 30.0),
            ],
            uvs: vec![V2::default(); 6],
            triangles: vec![
                Tri {
                    a: 0,
                    b: 2,
                    c: 1,
                    material: 0,
                },
                Tri {
                    a: 1,
                    b: 2,
                    c: 3,
                    material: 0,
                },
                Tri {
                    a: 2,
                    b: 4,
                    c: 3,
                    material: 1,
                },
                Tri {
                    a: 3,
                    b: 4,
                    c: 5,
                    material: 1,
                },
            ],
            material_textures: vec!["grass".to_string(), "rock".to_string()],
            ..RawMesh::default()
        }
    }

    fn world_unwrap_uv_area(raw: &RawMesh, face: usize) -> f32 {
        let tri = &raw.triangles[face];
        let uv = |index: u32| {
            let value = raw.uvs[index as usize];
            Vec2::new(value.u, value.v)
        };
        ((uv(tri.b) - uv(tri.a)).perp_dot(uv(tri.c) - uv(tri.a)) * 0.5).abs()
    }

    fn world_unwrap_face_area(raw: &RawMesh, face: usize) -> f32 {
        let tri = &raw.triangles[face];
        let point = |index: u32| to_mq(raw.vertices[index as usize]);
        (point(tri.b) - point(tri.a))
            .cross(point(tri.c) - point(tri.a))
            .length()
            * 0.5
    }

    fn world_unwrap_face_uvs(raw: &RawMesh) -> Vec<[(f32, f32); 3]> {
        raw.triangles
            .iter()
            .map(|tri| {
                // A bin-mesh round trip may rotate a triangle's corner order,
                // so compare each face as an unordered corner set.
                let mut corners = [tri.a, tri.b, tri.c].map(|index| {
                    let uv = raw.uvs[index as usize];
                    (uv.u, uv.v)
                });
                corners.sort_by(|left, right| left.partial_cmp(right).expect("finite UV"));
                corners
            })
            .collect()
    }

    /// Mirrors `update_preview_world_uv_job`, which resolves the materials to
    /// unwrap by texture name and hands those indices to the worker.
    fn world_unwrap_materials_named(raw: &RawMesh, texture: &str) -> Vec<usize> {
        raw.material_textures
            .iter()
            .enumerate()
            .filter(|(_, name)| name.eq_ignore_ascii_case(texture))
            .map(|(index, _)| index)
            .collect()
    }

    #[test]
    fn world_unwrap_keeps_every_face_on_a_single_projection_plane() {
        let mut raw = world_unwrap_ridge_mesh();
        let placement = world_unwrap_placement();
        assert!(world_scale_box_unwrap_material(&mut raw, 0, &placement, 1.0, false) > 0);
        assert!(world_scale_box_unwrap_material(&mut raw, 1, &placement, 1.0, false) > 0);

        for face in 0..raw.triangles.len() {
            let uv_area = world_unwrap_uv_area(&raw, face);
            let face_area = world_unwrap_face_area(&raw, face);
            // Box-projecting at 1x shrinks a face by the cosine between its
            // normal and the projection axis, which stays above 1/sqrt(3) once
            // the axis is chosen per face. Corners taken from two different
            // planes collapse the face far below that.
            assert!(
                uv_area >= face_area * 0.5,
                "face {face} projected to {uv_area} UV area for {face_area} world area"
            );
        }
    }

    #[test]
    fn world_unwrap_repeats_without_changing_the_result() {
        let placement = world_unwrap_placement();
        // The editor always works from a parsed DFF, so start from a real
        // round trip rather than a hand-built RawMesh.
        let seed = write_normalized_dff(&world_unwrap_ridge_mesh(), "terrain").expect("seed write");

        let mut current = parse_dff_mesh(&seed);
        let mut passes = Vec::new();
        for _ in 0..3 {
            for material in world_unwrap_materials_named(&current, "grass") {
                world_scale_box_unwrap_material(&mut current, material, &placement, 1.0, false);
            }
            current = parse_dff_mesh(&write_normalized_dff(&current, "terrain").expect("write"));
            passes.push((
                current.material_textures.clone(),
                world_unwrap_face_uvs(&current),
            ));
        }

        for (index, pass) in passes.iter().enumerate().skip(1) {
            assert_eq!(
                *pass,
                passes[0],
                "world unwrap pass {} diverged from the first pass",
                index + 1
            );
        }
    }

    #[test]
    fn multi_atomic_dff_round_trip_keeps_one_material_table() {
        let mut raw = world_unwrap_ridge_mesh();
        raw.frames = ["ground", "wall"]
            .into_iter()
            .map(|name| RawMeshFrame {
                name: name.to_string(),
                parent: -1,
                right: world_unwrap_v3(1.0, 0.0, 0.0),
                up: world_unwrap_v3(0.0, 1.0, 0.0),
                at: world_unwrap_v3(0.0, 0.0, 1.0),
                pos: V3::default(),
            })
            .collect();
        raw.components = vec![
            RawMeshComponent {
                name: "ground".to_string(),
                frame_index: Some(0),
                vertex_start: 0,
                vertex_end: 6,
                tri_start: 0,
                tri_end: 2,
                breakable: None,
            },
            RawMeshComponent {
                name: "wall".to_string(),
                frame_index: Some(1),
                vertex_start: 0,
                vertex_end: 6,
                tri_start: 2,
                tri_end: 4,
                breakable: None,
            },
        ];

        // Each atomic carries the whole model's material list, so appending
        // them unconditionally used to double the table on every rewrite and
        // move the index that identifies a texture.
        let mut current = raw;
        for pass in 1..=3 {
            current = parse_dff_mesh(&write_normalized_dff(&current, "terrain").expect("write"));
            assert_eq!(
                current.material_textures,
                ["grass".to_string(), "rock".to_string()],
                "material table grew on rewrite {pass}"
            );
            assert_eq!(
                current
                    .triangles
                    .iter()
                    .map(|tri| tri.material)
                    .collect::<Vec<_>>(),
                [0, 0, 1, 1],
                "triangle material indices moved on rewrite {pass}"
            );
        }
    }

    fn triangulated_quad_grid(cols: usize, rows: usize) -> RawMesh {
        let mut vertices = Vec::new();
        for r in 0..=rows {
            for c in 0..=cols {
                vertices.push(V3 {
                    x: c as f32,
                    y: r as f32,
                    z: 0.0,
                });
            }
        }
        let mut triangles = Vec::new();
        let stride = cols + 1;
        for r in 0..rows {
            for c in 0..cols {
                let v00 = (r * stride + c) as u32;
                let v10 = (r * stride + c + 1) as u32;
                let v01 = ((r + 1) * stride + c) as u32;
                let v11 = ((r + 1) * stride + c + 1) as u32;
                triangles.push(Tri {
                    a: v00,
                    b: v10,
                    c: v11,
                    material: 0,
                });
                triangles.push(Tri {
                    a: v00,
                    b: v11,
                    c: v01,
                    material: 0,
                });
            }
        }
        RawMesh {
            vertices,
            triangles,
            ..RawMesh::default()
        }
    }

    #[test]
    fn close_range_editing_projection_picks_vertices_and_near_clipped_edges() {
        let camera = CameraState {
            pos: vec3(0.0, 0.0, 0.35),
            yaw: 0.0,
            pitch: -std::f32::consts::FRAC_PI_2 + 0.01,
            looking: false,
            last_mouse: Vec2::ZERO,
        };
        let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);

        // A vertex 0.35 units in front of the camera must project onto screen in Editing tab.
        let vp = view_projection_for_camera(&camera, AppTab::Editing, viewport);
        let clip = vp * vec4(0.0, 0.0, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(
            (-1.0..=1.0).contains(&ndc.z),
            "close vertex within 0.05..1.0 should project in Editing tab"
        );
        let screen = vec2(
            viewport.x + (ndc.x + 1.0) * 0.5 * viewport.w,
            viewport.y + (1.0 - ndc.y) * 0.5 * viewport.h,
        );
        assert!(viewport.contains(screen));

        // A ray aimed at that screen point must hit a triangle at z = 0.0.
        let (origin, dir) =
            viewport_ray_for_camera(&camera, AppTab::Editing, viewport, screen).expect("close ray");
        let hit = ray_triangle(
            origin,
            dir,
            vec3(-1.0, -1.0, 0.0),
            vec3(1.0, -1.0, 0.0),
            vec3(0.0, 1.0, 0.0),
        );
        assert!(hit.is_some(), "close face within 0.05..1.0 must be pickable");

        // An edge with one endpoint behind the camera (z = 1.0 > camera.z) and
        // one endpoint in front (z = 0.0) must still project via near-plane clipping.
        let seg = project_world_segment_for_camera(
            &camera,
            AppTab::Editing,
            viewport,
            vec3(0.0, 0.0, 1.0),
            vec3(0.0, 0.0, 0.0),
        );
        assert!(
            seg.is_some(),
            "edge crossing the camera near plane must remain pickable"
        );
        let (_, _, t0, t1, wa, wb) = seg.unwrap();
        assert!(t0 > 0.0 && t0 < 1.0 && (t1 - 1.0).abs() < 1e-4);
        assert!(wa > 0.0 && wb > 0.0);

        // Perspective-correct interpolation must not use linear screen-space t
        // when one endpoint is very close and the other is far.
        let world_t = perspective_correct_segment_t(0.5, 0.0, 1.0, 0.1, 5.0);
        assert!(
            world_t < 0.05,
            "expected foreshortened perspective-correct t near 0.02, got {world_t}"
        );

        // CW triangle facing camera (+Z -> -Z) is front-facing; reversed is back-facing.
        let (_, cw_front) = ray_triangle_with_facing(
            vec3(0.25, 0.25, 1.0),
            vec3(0.0, 0.0, -1.0),
            vec3(0.0, 1.0, 0.0),
            vec3(1.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
        )
        .expect("cw hit");
        let (_, ccw_front) = ray_triangle_with_facing(
            vec3(0.25, 0.25, 1.0),
            vec3(0.0, 0.0, -1.0),
            vec3(0.0, 0.0, 0.0),
            vec3(1.0, 0.0, 0.0),
            vec3(0.0, 1.0, 0.0),
        )
        .expect("ccw hit");
        assert!(cw_front && !ccw_front);
    }

    #[test]
    fn edge_and_face_loop_select_walks_triangulated_quad_grid() {
        let raw = triangulated_quad_grid(4, 2);
        // Interior horizontal line at row = 1: vertices 5-6-7-8-9.
        let edge_loop = dff_edge_loop_edges(&raw, (6, 7));
        assert_eq!(
            edge_loop,
            BTreeSet::from([(5, 6), (6, 7), (7, 8), (8, 9)]),
            "edge loop should walk all 4 interior horizontal segments"
        );

        let vert_loop = dff_vertex_loop_vertices(&raw, (6, 7));
        assert_eq!(
            vert_loop,
            BTreeSet::from([5, 6, 7, 8, 9]),
            "vertex loop should include every vertex along the edge loop"
        );

        // Face loop crossing vertical edge (1, 6) in row 0 should select all 8
        // triangles (4 quads) along row 0.
        let face_loop = dff_face_loop_faces(&raw, 0, (1, 6));
        assert_eq!(
            face_loop,
            (0..8).collect::<BTreeSet<_>>(),
            "face loop should select the entire horizontal quad strip"
        );
    }
}
