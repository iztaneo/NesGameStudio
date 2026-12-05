use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::editors::object_actions::{
    BindingExecutionStatus, GenericObjectPreset, ObjectInspectorState,
};
use crate::levels::{
    ComponentData, LayerDefinition, LayerKind, LevelBounds, LevelDefinition, LevelTopology,
    PlacedObject, SpawnPoint, Transform2D,
};
use crate::project::NgsProject;
use crate::workspace::{
    create_workspace_for_new_game, load_workspace, save_workspace, WorkspaceTemplate,
};
use crate::world::commands::{
    add_node_port, attach_level, connect_nodes, create_node, register_level, register_script,
    set_node_gameplay_override,
};
use crate::world::ids::{
    BindingId, FlagId, GameplayProfileId, GraphicAssetId, HandlerId, LevelId, NodeId, ObjectId,
    PortId, ScriptId, SpawnId, TransitionId,
};
use crate::world::model::{
    ActivationKind, CameraMode, ControlAxes, FlagDefinition, NodeKind, ScriptDocumentRef,
    ScriptEvent, ScriptHandlerSig, ScriptValueType, TransitionGuard, WorldDocument,
};
use crate::world::validation::validate_world_document;

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir =
        std::env::temp_dir().join(format!("ngs_w5_{}_{}_{}", tag, std::process::id(), nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// T27 — Components: Portal con dos `SpawnId` válidos en el destino -> Cada objeto Portal selecciona
/// el `SpawnId` y coordenadas exactas correspondientes, y bloquea el borrado de un `PortId` referenciado.
#[test]
fn t27_portal_objects_select_correct_target_spawn_among_multiple_valid_spawns() {
    let mut world = WorldDocument::new_minimal("prj_t27", "Portal Spawns");
    let root = world.root_node.clone();

    let n_forest = create_node(&mut world, NodeId::new("nd_forest"), root.clone(), NodeKind::Level, "Forest")
        .unwrap();
    let n_dungeon = create_node(&mut world, NodeId::new("nd_dungeon"), root, NodeKind::Level, "Dungeon")
        .unwrap();

    let mut lv_forest = LevelDefinition::new(
        "LV_FOREST",
        "Forest",
        LevelTopology::ContinuousMap,
        "gp_side_scroll",
        LevelBounds::new(64, 30, 16, 8),
    );
    lv_forest
        .layers
        .push(LayerDefinition::new("lyr_bg", "BG", LayerKind::Background, 0));
    lv_forest.spawns.insert(
        SpawnId::new("sp_start"),
        SpawnPoint {
            id: SpawnId::new("sp_start"),
            display_name: "Start".to_string(),
            x_px: 16.0,
            y_px: 176.0,
        },
    );

    let mut lv_dungeon = LevelDefinition::new(
        "LV_DUNGEON",
        "Dungeon",
        LevelTopology::RoomGrid,
        "gp_static_room",
        LevelBounds::new(32, 30, 16, 8),
    );
    lv_dungeon
        .layers
        .push(LayerDefinition::new("lyr_bg", "BG", LayerKind::Background, 0));
    // Two distinct valid SpawnIds inside the same target level (`T27`):
    lv_dungeon.spawns.insert(
        SpawnId::new("sp_front_door"),
        SpawnPoint {
            id: SpawnId::new("sp_front_door"),
            display_name: "Front Door".to_string(),
            x_px: 40.0,
            y_px: 192.0,
        },
    );
    lv_dungeon.spawns.insert(
        SpawnId::new("sp_upper_ledge"),
        SpawnPoint {
            id: SpawnId::new("sp_upper_ledge"),
            display_name: "Upper Ledge".to_string(),
            x_px: 212.0,
            y_px: 48.0,
        },
    );

    register_level(&mut world, lv_forest).unwrap();
    register_level(&mut world, lv_dungeon).unwrap();
    attach_level(&mut world, &n_forest, LevelId::new("LV_FOREST")).unwrap();
    attach_level(&mut world, &n_dungeon, LevelId::new("LV_DUNGEON")).unwrap();

    add_node_port(&mut world, &n_forest, PortId::new("port_gate"), "Main Gate").unwrap();
    add_node_port(&mut world, &n_forest, PortId::new("port_chimney"), "Chimney Drop").unwrap();

    connect_nodes(
        &mut world,
        TransitionId::new("tr_gate"),
        n_forest.clone(),
        PortId::new("port_gate"),
        n_dungeon.clone(),
        SpawnId::new("sp_front_door"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut world,
        TransitionId::new("tr_chimney"),
        n_forest.clone(),
        PortId::new("port_chimney"),
        n_dungeon.clone(),
        SpawnId::new("sp_upper_ledge"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    let mut inspector = ObjectInspectorState::default();
    inspector
        .place_object(
            &mut world,
            &LevelId::new("LV_FOREST"),
            PlacedObject {
                id: ObjectId::new("obj_portal_gate"),
                display_name: "Gate Portal".to_string(),
                asset: None,
                transform: Transform2D { x: 480.0, y: 160.0, width: 16.0, height: 32.0 },
                tag: Some("Portal".to_string()),
                components: vec![
                    ComponentData::TriggerRegion { width: 16.0, height: 32.0, repeatable: true },
                    ComponentData::Portal { port_id: PortId::new("port_gate") },
                ],
                script_bindings: Vec::new(),
            },
        )
        .expect("place gate portal object");

    inspector
        .place_object(
            &mut world,
            &LevelId::new("LV_FOREST"),
            PlacedObject {
                id: ObjectId::new("obj_portal_chimney"),
                display_name: "Chimney Portal".to_string(),
                asset: None,
                transform: Transform2D { x: 560.0, y: 80.0, width: 16.0, height: 16.0 },
                tag: Some("Portal".to_string()),
                components: vec![
                    ComponentData::TriggerRegion { width: 16.0, height: 16.0, repeatable: true },
                    ComponentData::Portal { port_id: PortId::new("port_chimney") },
                ],
                script_bindings: Vec::new(),
            },
        )
        .expect("place chimney portal object");

    let resolved_gate = ObjectInspectorState::resolve_portal_object_destination(
        &world,
        &n_forest,
        &ObjectId::new("obj_portal_gate"),
    )
    .expect("resolve gate portal");
    let resolved_chimney = ObjectInspectorState::resolve_portal_object_destination(
        &world,
        &n_forest,
        &ObjectId::new("obj_portal_chimney"),
    )
    .expect("resolve chimney portal");

    assert_eq!(resolved_gate.to_spawn, SpawnId::new("sp_front_door"));
    assert!((resolved_gate.spawn_point.x_px - 40.0).abs() < 1e-4);
    assert_eq!(resolved_chimney.to_spawn, SpawnId::new("sp_upper_ledge"));
    assert!((resolved_chimney.spawn_point.x_px - 212.0).abs() < 1e-4);

    // Deleting a PortId referenced by an active portal object / transition must be rejected (`W5 #6`).
    let del_err = inspector.delete_node_port_checked(
        &mut world,
        &n_forest,
        &PortId::new("port_gate"),
    );
    assert!(del_err.is_err(), "cannot delete PortId while referenced by portal/transition");
    validate_world_document(&world).unwrap();
}

/// T28 — Components: Enemigo con `Movement`, `Collider`, `Health` -> Propiedades tipadas y persistidas en Workspace.
#[test]
fn t28_enemy_with_movement_collider_and_health_persists_typed_properties() {
    let tmp = make_temp_dir("t28");
    let ws_root = tmp.join("ComponentsRoundtrip_Workspace");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Components Roundtrip",
        WorkspaceTemplate::PlatformerAction,
        &ws_root,
        &mut proj,
    )
    .unwrap();

    let lv_id = LevelId::new("LV_STAGE_01");
    let mut inspector = ObjectInspectorState::default();

    let enemy_id = inspector
        .place_preset_object(
            &mut proj.world,
            &lv_id,
            ObjectId::new("obj_guard_sentinel"),
            "Sentinel Guard",
            GenericObjectPreset::Enemy,
            320.0,
            144.0,
        )
        .expect("place preset enemy");

    inspector
        .set_object_components(
            &mut proj.world,
            &lv_id,
            &enemy_id,
            vec![
                ComponentData::Renderer {
                    asset: GraphicAssetId::new("spr_sentinel"),
                    visible: true,
                },
                ComponentData::Movement {
                    max_speed_x: 2.25,
                    max_speed_y: 4.50,
                    gravity_scale: 0.85,
                },
                ComponentData::Collider {
                    solid: true,
                    offset_x: 2.0,
                    offset_y: 1.0,
                    width: 12.0,
                    height: 30.0,
                },
                ComponentData::Health {
                    current: 75,
                    max: 100,
                },
            ],
        )
        .expect("update typed enemy components");

    save_workspace(&proj, &ws_root).expect("save workspace with enemy components");

    let mut reopened = NgsProject::default();
    load_workspace(&ws_root, &mut reopened).expect("reopen workspace");

    let saved_enemy = &reopened.world.levels[&lv_id].objects[&enemy_id];
    assert_eq!(saved_enemy.display_name, "Sentinel Guard");
    assert_eq!(saved_enemy.components.len(), 4);
    assert!(saved_enemy.components.contains(&ComponentData::Movement {
        max_speed_x: 2.25,
        max_speed_y: 4.50,
        gravity_scale: 0.85,
    }));
    assert!(saved_enemy.components.contains(&ComponentData::Collider {
        solid: true,
        offset_x: 2.0,
        offset_y: 1.0,
        width: 12.0,
        height: 30.0,
    }));
    assert!(saved_enemy.components.contains(&ComponentData::Health {
        current: 75,
        max: 100,
    }));

    let _ = fs::remove_dir_all(&tmp);
}

/// T29 — Components: Nodo top-down desde scrolling -> El perfil de movimiento/cámara cambia sin destruir el estado global (flags e inventario).
#[test]
fn t29_transition_from_scrolling_to_topdown_switches_profile_while_preserving_global_state() {
    let mut world = WorldDocument::new_minimal("prj_t29", "Hybrid State");
    world.flags.insert(
        FlagId::new("flg_boss_defeated"),
        FlagDefinition {
            id: FlagId::new("flg_boss_defeated"),
            display_name: "Boss Defeated".to_string(),
            default_value: false,
        },
    );

    let root = world.root_node.clone();
    let n_scroll = create_node(&mut world, NodeId::new("nd_scroll"), root.clone(), NodeKind::Level, "Forest").unwrap();
    set_node_gameplay_override(&mut world, &n_scroll, Some(GameplayProfileId::new("gp_side_scroll"))).unwrap();

    let n_topdown = create_node(&mut world, NodeId::new("nd_town"), root, NodeKind::Level, "Town").unwrap();
    set_node_gameplay_override(&mut world, &n_topdown, Some(GameplayProfileId::new("gp_top_down"))).unwrap();

    let mut lv_scroll = LevelDefinition::new("LV_SCROLL", "Forest", LevelTopology::ContinuousMap, "gp_side_scroll", LevelBounds::new(64, 30, 16, 8));
    lv_scroll.spawns.insert(SpawnId::new("sp_0"), SpawnPoint { id: SpawnId::new("sp_0"), display_name: "Start".to_string(), x_px: 24.0, y_px: 176.0 });

    let mut lv_town = LevelDefinition::new("LV_TOWN", "Town", LevelTopology::OverworldMap, "gp_top_down", LevelBounds::new(32, 32, 16, 16));
    lv_town.spawns.insert(SpawnId::new("sp_west"), SpawnPoint { id: SpawnId::new("sp_west"), display_name: "West".to_string(), x_px: 64.0, y_px: 256.0 });

    register_level(&mut world, lv_scroll).unwrap();
    register_level(&mut world, lv_town).unwrap();
    attach_level(&mut world, &n_scroll, LevelId::new("LV_SCROLL")).unwrap();
    attach_level(&mut world, &n_topdown, LevelId::new("LV_TOWN")).unwrap();

    add_node_port(&mut world, &n_scroll, PortId::new("to_town"), "To Town").unwrap();
    let tr_id = connect_nodes(
        &mut world,
        TransitionId::new("tr_scroll_to_town"),
        n_scroll.clone(),
        PortId::new("to_town"),
        n_topdown.clone(),
        SpawnId::new("sp_west"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    let mut session =
        ObjectInspectorState::init_declarative_session(&world, &n_scroll, &SpawnId::new("sp_0"))
            .expect("init scrolling session");
    assert_eq!(session.active_profile.camera, CameraMode::SideScroll);
    assert_eq!(session.active_profile.controls, ControlAxes::HorizontalWithJump);

    // Mutate persistent global progress before transitioning
    session.global_flags.insert(FlagId::new("flg_boss_defeated"), true);
    session.inventory_items.insert("CopperKey".to_string());

    ObjectInspectorState::apply_declarative_transition(&world, &mut session, &tr_id)
        .expect("transition SideScroll -> TopDown");

    assert_eq!(session.current_node, n_topdown);
    assert_eq!(session.active_profile.camera, CameraMode::TopDown);
    assert_eq!(session.active_profile.controls, ControlAxes::FourWayTopDown);
    assert!((session.player_x - 64.0).abs() < 1e-4);
    assert!((session.player_y - 256.0).abs() < 1e-4);

    // Global state & inventory must survive intact!
    assert_eq!(session.global_flags.get(&FlagId::new("flg_boss_defeated")), Some(&true));
    assert!(session.inventory_items.contains("CopperKey"));
}

/// T30 — Components: Binding apunta a script inexistente -> Error visible en inspector, nunca callback inventado;
/// y cuando apunta a un script registrado informa honestamente `NOT EXECUTABLE YET` hasta W6/W7.
#[test]
fn t30_binding_to_missing_script_reports_visible_error_and_valid_binding_is_marked_not_executable_yet() {
    let mut world = WorldDocument::new_minimal("prj_t30", "Script Binding Honesty");
    let root = world.root_node.clone();
    let nd = create_node(&mut world, NodeId::new("nd_1"), root, NodeKind::Level, "Stage").unwrap();

    let mut lv = LevelDefinition::new("LV_1", "Stage", LevelTopology::ContinuousMap, "gp_side_scroll", LevelBounds::new(32, 30, 8, 8));
    lv.spawns.insert(SpawnId::new("sp_0"), SpawnPoint { id: SpawnId::new("sp_0"), display_name: "Start".to_string(), x_px: 16.0, y_px: 160.0 });
    register_level(&mut world, lv).unwrap();
    attach_level(&mut world, &nd, LevelId::new("LV_1")).unwrap();

    let mut inspector = ObjectInspectorState::default();
    let guard_obj = inspector
        .place_preset_object(
            &mut world,
            &LevelId::new("LV_1"),
            ObjectId::new("obj_guard"),
            "Guard",
            GenericObjectPreset::Enemy,
            128.0,
            144.0,
        )
        .unwrap();

    // 1. Binding to a nonexistent script MUST fail with a visible diagnostic and must NOT invent any script/callback.
    let err = inspector
        .bind_object_script_handler(
            &mut world,
            &LevelId::new("LV_1"),
            &guard_obj,
            BindingId::new("bnd_ghost"),
            ScriptEvent::OnUpdate,
            ScriptId::new("GhostScript"),
            HandlerId::new("on_update"),
        )
        .expect_err("binding to nonexistent script must be rejected");
    assert!(err.contains("GhostScript"));
    assert!(
        inspector
            .last_diagnostic
            .as_deref()
            .unwrap_or("")
            .contains("GhostScript"),
        "inspector must expose visible error message"
    );
    assert!(world.scripts.is_empty(), "must never auto-invent a missing script");
    assert!(world.bindings.is_empty(), "must never store an invalid binding");

    // 2. Registering a declarative script reference allows storing the binding, explicitly marked `NOT EXECUTABLE YET`.
    let mut handlers = BTreeMap::new();
    handlers.insert(
        HandlerId::new("on_update"),
        ScriptHandlerSig {
            id: HandlerId::new("on_update"),
            event: ScriptEvent::OnUpdate,
            return_type: ScriptValueType::Void,
        },
    );
    register_script(
        &mut world,
        ScriptDocumentRef {
            id: ScriptId::new("Guard"),
            rel_path: "scripts/Guard.ngscript".to_string(),
            handlers,
        },
    )
    .unwrap();

    let status = inspector
        .bind_object_script_handler(
            &mut world,
            &LevelId::new("LV_1"),
            &guard_obj,
            BindingId::new("bnd_guard_update"),
            ScriptEvent::OnUpdate,
            ScriptId::new("Guard"),
            HandlerId::new("on_update"),
        )
        .expect("valid declarative binding must succeed");
    assert_eq!(status, BindingExecutionStatus::NotExecutableYetUntilW6W7);
    assert!(status.banner_label().contains("NOT EXECUTABLE YET"));
    validate_world_document(&world).unwrap();
}
