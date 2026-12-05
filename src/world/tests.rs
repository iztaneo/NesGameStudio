use std::collections::{BTreeMap, BTreeSet};

use crate::levels::{
    CellCollisionKind, LayerDefinition, LayerKind, LevelBounds, LevelDefinition, LevelTopology,
    MetatileDefinition, SpawnPoint, TileSubRef,
};
use crate::world::commands::{
    add_level_spawn, add_node_port, add_node_spawn, attach_level, bind_script, connect_nodes,
    create_node, delete_node, move_node, register_gameplay_profile, register_level,
    register_script, rename_node, set_node_gameplay_override, WorldCommandError,
};
use crate::world::ids::{
    BindingId, GameplayProfileId, GraphicAssetId, HandlerId, LevelId, MetatileId, NodeId, PortId,
    ScriptId, SpawnId, TransitionId,
};
use crate::world::model::{
    ActivationKind, CameraMode, GameplayProfile, NodeKind, OwnerRef, PortDefinition,
    ScriptDocumentRef, ScriptEvent, ScriptHandlerSig, ScriptValueType, SourceEvidence,
    TransitionGuard, WorldDocument, WorldNode,
};
use crate::world::validation::{validate_world_document, ValidationErrorKind};

fn make_basic_level(id: &str, name: &str, profile: &str, spawn_id: &str) -> LevelDefinition {
    let mut lv = LevelDefinition::new(
        id,
        name,
        LevelTopology::ContinuousMap,
        profile,
        LevelBounds::new(64, 30, 16, 8), // 1024x240 logical map
    );
    lv.layers
        .push(LayerDefinition::new("lyr_bg", "Background", LayerKind::Background, 0));
    lv.spawns.insert(
        SpawnId::new(spawn_id),
        SpawnPoint {
            id: SpawnId::new(spawn_id),
            display_name: spawn_id.to_string(),
            x_px: 32.0,
            y_px: 180.0,
        },
    );
    lv
}

/// T01 — WorldGraph: Juego con 3 mundos / 6 niveles -> IDs únicos, jerarquía válida.
#[test]
fn t01_three_worlds_six_levels_unique_ids_and_valid_hierarchy() {
    let mut doc = WorldDocument::new_minimal("prj_t01", "Hybrid Quest");
    let root = doc.root_node.clone();

    let world_specs = [
        ("w_forest", "Green Kingdom", [("n_lv1", "lv_1", "Forest 1"), ("n_lv2", "lv_2", "Forest 2")]),
        ("w_desert", "Sun Dunes", [("n_lv3", "lv_3", "Oasis"), ("n_lv4", "lv_4", "Pyramid")]),
        ("w_space", "Outer Orbit", [("n_lv5", "lv_5", "Star Dock"), ("n_lv6", "lv_6", "Core Run")]),
    ];

    let mut seen_nodes = BTreeSet::new();
    seen_nodes.insert(root.clone());

    for (w_id, w_name, levels) in world_specs {
        let wid = create_node(&mut doc, NodeId::new(w_id), root.clone(), NodeKind::World, w_name)
            .expect("create world");
        assert!(seen_nodes.insert(wid.clone()));

        for (n_id, lv_id, lv_name) in levels {
            let nid = create_node(&mut doc, NodeId::new(n_id), wid.clone(), NodeKind::Level, lv_name)
                .expect("create level node");
            assert!(seen_nodes.insert(nid.clone()));

            let lv = make_basic_level(lv_id, lv_name, "gp_side_scroll", "sp_start");
            register_level(&mut doc, lv).expect("register level");
            attach_level(&mut doc, &nid, LevelId::new(lv_id)).expect("attach level");
        }
    }

    assert_eq!(doc.nodes.len(), 1 + 3 + 6);
    assert_eq!(doc.levels.len(), 6);
    validate_world_document(&doc).expect("3 worlds / 6 levels hierarchy must validate");
}

/// T02 — WorldGraph: A -> B -> A -> Ciclo de navegación permitido.
#[test]
fn t02_navigation_cycle_a_to_b_to_a_is_allowed() {
    let mut doc = WorldDocument::new_minimal("prj_t02", "Backtrack World");
    let root = doc.root_node.clone();

    let a = create_node(&mut doc, NodeId::new("lv_a"), root.clone(), NodeKind::Level, "Village")
        .expect("node A");
    let b = create_node(&mut doc, NodeId::new("lv_b"), root, NodeKind::Room, "Inn")
        .expect("node B");

    add_node_port(&mut doc, &a, PortId::new("door_inn"), "Inn Door").unwrap();
    add_node_spawn(
        &mut doc,
        &a,
        SpawnPoint {
            id: SpawnId::new("sp_outside_inn"),
            display_name: "Outside Inn".to_string(),
            x_px: 120.0,
            y_px: 160.0,
        },
    )
    .unwrap();

    add_node_port(&mut doc, &b, PortId::new("door_exit"), "Exit").unwrap();
    add_node_spawn(
        &mut doc,
        &b,
        SpawnPoint {
            id: SpawnId::new("sp_inside_inn"),
            display_name: "Inside Inn".to_string(),
            x_px: 64.0,
            y_px: 200.0,
        },
    )
    .unwrap();

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_a_to_b"),
        a.clone(),
        PortId::new("door_inn"),
        b.clone(),
        SpawnId::new("sp_inside_inn"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .expect("connect A -> B");

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_b_to_a"),
        b,
        PortId::new("door_exit"),
        a,
        SpawnId::new("sp_outside_inn"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .expect("connect B -> A");

    validate_world_document(&doc).expect("A -> B -> A navigation cycle must be legal");
}

/// T03 — WorldGraph: Mundo A contiene Mundo B que contiene A -> Ciclo jerárquico rechazado.
#[test]
fn t03_containment_cycle_is_rejected_by_command_and_validator() {
    let mut doc = WorldDocument::new_minimal("prj_t03", "Root");
    let root = doc.root_node.clone();

    let world_a = create_node(&mut doc, NodeId::new("world_a"), root, NodeKind::World, "World A")
        .expect("world A");
    let world_b = create_node(
        &mut doc,
        NodeId::new("world_b"),
        world_a.clone(),
        NodeKind::Region,
        "Region B",
    )
    .expect("world B");

    // 1. Command-level attempt to move World A inside World B must fail cleanly without corrupting doc.
    let err = move_node(&mut doc, &world_a, world_b.clone())
        .expect_err("moving ancestor under its own descendant must be rejected");
    match err {
        WorldCommandError::ValidationFailed(diags) => {
            assert!(diags
                .iter()
                .any(|d| matches!(d.kind, ValidationErrorKind::ContainmentCycle { .. })));
        }
        other => panic!("expected ContainmentCycle validation failure, got {other:?}"),
    }
    validate_world_document(&doc).expect("failed transactional move must keep document valid");

    // 2. Direct structural corruption (`A.parent = B`, `B.parent = A`) must also be caught by pure validator.
    doc.nodes.get_mut(&world_a).unwrap().parent_id = Some(world_b);
    let diags = validate_world_document(&doc).expect_err("corrupted A<->B containment cycle must fail");
    assert!(diags
        .iter()
        .any(|d| matches!(d.kind, ValidationErrorKind::ContainmentCycle { .. })));
}

/// T04 — WorldGraph: A -> B, A -> C secreto, C -> B -> Rutas alternativas modeladas.
#[test]
fn t04_branching_and_secret_routes_modeled_and_validated() {
    let mut doc = WorldDocument::new_minimal("prj_t04", "NonLinear");
    let root = doc.root_node.clone();

    let a = create_node(&mut doc, NodeId::new("lv_a"), root.clone(), NodeKind::Level, "Forest")
        .unwrap();
    let b = create_node(&mut doc, NodeId::new("lv_b"), root.clone(), NodeKind::Level, "Castle")
        .unwrap();
    let c = create_node(&mut doc, NodeId::new("lv_c"), root, NodeKind::Minigame, "Star Warp")
        .unwrap();

    add_node_port(&mut doc, &a, PortId::new("exit_main"), "Main East").unwrap();
    add_node_port(&mut doc, &a, PortId::new("exit_secret"), "Secret Vine").unwrap();
    add_node_port(&mut doc, &c, PortId::new("warp_clear"), "Clear Warp").unwrap();

    for (nid, sp) in [
        (&b, "sp_front_gate"),
        (&b, "sp_balcony"),
        (&c, "sp_warp_entry"),
    ] {
        add_node_spawn(
            &mut doc,
            nid,
            SpawnPoint {
                id: SpawnId::new(sp),
                display_name: sp.to_string(),
                x_px: 16.0,
                y_px: 16.0,
            },
        )
        .unwrap();
    }

    // Register a boolean NGScript guard for the secret portal.
    let mut handlers = BTreeMap::new();
    handlers.insert(
        HandlerId::new("on_request"),
        ScriptHandlerSig {
            id: HandlerId::new("on_request"),
            event: ScriptEvent::OnRequest,
            return_type: ScriptValueType::Bool,
        },
    );
    register_script(
        &mut doc,
        ScriptDocumentRef {
            id: ScriptId::new("scr_secret_gate"),
            rel_path: "scripts/SecretGate.ngscript".to_string(),
            handlers,
        },
    )
    .unwrap();

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_a_b"),
        a.clone(),
        PortId::new("exit_main"),
        b.clone(),
        SpawnId::new("sp_front_gate"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_a_c_secret"),
        a,
        PortId::new("exit_secret"),
        c.clone(),
        SpawnId::new("sp_warp_entry"),
        ActivationKind::Interact,
        TransitionGuard::ScriptHandler {
            script: ScriptId::new("scr_secret_gate"),
            handler: HandlerId::new("on_request"),
        },
    )
    .unwrap();

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_c_b"),
        c,
        PortId::new("warp_clear"),
        b,
        SpawnId::new("sp_balcony"),
        ActivationKind::AutoOnComplete,
        TransitionGuard::Always,
    )
    .unwrap();

    assert_eq!(doc.transitions.len(), 3);
    validate_world_document(&doc).expect("branching secret route must validate");
}

/// T05 — WorldGraph: Mover nodo de padre y renombrarlo -> `NodeId` y conexiones se mantienen intactos.
#[test]
fn t05_move_and_rename_node_preserves_stable_node_id_and_transitions() {
    let mut doc = WorldDocument::new_minimal("prj_t05", "Root");
    let root = doc.root_node.clone();

    let w1 = create_node(&mut doc, NodeId::new("w_1"), root.clone(), NodeKind::World, "World 1").unwrap();
    let w2 = create_node(&mut doc, NodeId::new("w_2"), root, NodeKind::World, "World 2").unwrap();

    let stage = create_node(&mut doc, NodeId::new("nd_stage_alpha"), w1.clone(), NodeKind::Level, "Old Name").unwrap();
    let hub = create_node(&mut doc, NodeId::new("nd_hub"), w1, NodeKind::Level, "Hub").unwrap();

    add_node_port(&mut doc, &hub, PortId::new("p_to_alpha"), "To Alpha").unwrap();
    add_node_spawn(
        &mut doc,
        &stage,
        SpawnPoint {
            id: SpawnId::new("sp_entry"),
            display_name: "Entry".to_string(),
            x_px: 0.0,
            y_px: 0.0,
        },
    )
    .unwrap();

    let tr_id = connect_nodes(
        &mut doc,
        TransitionId::new("tr_hub_alpha"),
        hub,
        PortId::new("p_to_alpha"),
        stage.clone(),
        SpawnId::new("sp_entry"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    move_node(&mut doc, &stage, w2.clone()).expect("move stage to World 2");
    rename_node(&mut doc, &stage, "Renamed Crystal Cavern").expect("rename stage");

    let updated = doc.nodes.get(&stage).expect("NodeId must remain identical");
    assert_eq!(updated.id, NodeId::new("nd_stage_alpha"));
    assert_eq!(updated.parent_id, Some(w2));
    assert_eq!(updated.display_name, "Renamed Crystal Cavern");
    assert_eq!(doc.transitions[&tr_id].to_node, stage);
    validate_world_document(&doc).expect("moved and renamed node must remain valid");
}

/// T06 — WorldGraph: Eliminar nodo destino de portal -> Rechazo transaccional Y diagnóstico de referencia rota.
#[test]
fn t06_deleting_portal_target_node_is_blocked_or_diagnosed() {
    let mut doc = WorldDocument::new_minimal("prj_t06", "Root");
    let root = doc.root_node.clone();

    let src = create_node(&mut doc, NodeId::new("n_src"), root.clone(), NodeKind::Level, "Source").unwrap();
    let dst = create_node(&mut doc, NodeId::new("n_dst"), root, NodeKind::Level, "Target").unwrap();

    add_node_port(&mut doc, &src, PortId::new("portal_out"), "Out").unwrap();
    add_node_spawn(
        &mut doc,
        &dst,
        SpawnPoint {
            id: SpawnId::new("sp_in"),
            display_name: "In".to_string(),
            x_px: 24.0,
            y_px: 24.0,
        },
    )
    .unwrap();

    let tr = connect_nodes(
        &mut doc,
        TransitionId::new("tr_portal"),
        src,
        PortId::new("portal_out"),
        dst.clone(),
        SpawnId::new("sp_in"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .unwrap();

    // 1. Transactional command rejects deleting `dst` while `tr_portal` points to it.
    let err = delete_node(&mut doc, &dst).expect_err("must reject deleting target of active portal");
    assert_eq!(
        err,
        WorldCommandError::NodeReferencedByTransition {
            node_id: dst.clone(),
            transition_id: tr.clone(),
        }
    );
    assert!(doc.nodes.contains_key(&dst), "transactional rejection must preserve target node");

    // 2. If an external document has a dangling `to_node`, the validator diagnoses it explicitly.
    doc.nodes.remove(&dst);
    let diags = validate_world_document(&doc).expect_err("dangling portal target must fail validation");
    assert!(diags.iter().any(|d| {
        d.kind
            == ValidationErrorKind::TransitionMissingTargetNode {
                transition_id: tr.clone(),
                to_node: dst.clone(),
            }
    }));
}

/// T07 — WorldGraph: Entrada a spawn inexistente -> Validador falla con ID concreto.
#[test]
fn t07_transition_to_missing_spawn_fails_with_concrete_spawn_id() {
    let mut doc = WorldDocument::new_minimal("prj_t07", "Root");
    let root = doc.root_node.clone();

    let a = create_node(&mut doc, NodeId::new("n_a"), root.clone(), NodeKind::Level, "A").unwrap();
    let b = create_node(&mut doc, NodeId::new("n_b"), root, NodeKind::Level, "B").unwrap();
    add_node_port(&mut doc, &a, PortId::new("p_east"), "East").unwrap();

    let lv_b = make_basic_level("lv_b", "Level B", "gp_side_scroll", "sp_real");
    register_level(&mut doc, lv_b).unwrap();
    attach_level(&mut doc, &b, LevelId::new("lv_b")).unwrap();

    let missing_spawn = SpawnId::new("sp_ghost_99");
    let err = connect_nodes(
        &mut doc,
        TransitionId::new("tr_bad_spawn"),
        a,
        PortId::new("p_east"),
        b.clone(),
        missing_spawn.clone(),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .expect_err("connecting to non-existent spawn must fail");

    match err {
        WorldCommandError::ValidationFailed(diags) => {
            assert!(diags.iter().any(|d| {
                d.kind
                    == ValidationErrorKind::TransitionMissingTargetSpawn {
                        transition_id: TransitionId::new("tr_bad_spawn"),
                        to_node: b.clone(),
                        to_spawn: missing_spawn.clone(),
                    }
            }));
        }
        other => panic!("expected TransitionMissingTargetSpawn diagnostic, got {other:?}"),
    }
}

/// T08 — Gameplay: Un mundo scrolling y otro top-down (+ shooter + room) -> Ambos perfiles aceptados en el mismo juego.
#[test]
fn t08_hybrid_game_combines_scrolling_topdown_room_and_shooter_profiles() {
    let mut doc = WorldDocument::new_minimal("prj_t08", "Hybrid Adventure");
    let root = doc.root_node.clone();

    let w_action = create_node(&mut doc, NodeId::new("w_action"), root.clone(), NodeKind::World, "Action Kingdom").unwrap();
    set_node_gameplay_override(&mut doc, &w_action, Some(GameplayProfileId::new("gp_side_scroll"))).unwrap();

    let lv_forest = create_node(&mut doc, NodeId::new("n_forest"), w_action, NodeKind::Level, "Forest Entry").unwrap();
    register_level(&mut doc, make_basic_level("lv_forest", "Forest", "gp_side_scroll", "sp_0")).unwrap();
    attach_level(&mut doc, &lv_forest, LevelId::new("lv_forest")).unwrap();

    let w_overworld = create_node(&mut doc, NodeId::new("w_town"), root.clone(), NodeKind::World, "Town Region").unwrap();
    set_node_gameplay_override(&mut doc, &w_overworld, Some(GameplayProfileId::new("gp_top_down"))).unwrap();

    let lv_village = create_node(&mut doc, NodeId::new("n_village"), w_overworld.clone(), NodeKind::Level, "Village").unwrap();
    register_level(&mut doc, make_basic_level("lv_village", "Village", "gp_top_down", "sp_west")).unwrap();
    attach_level(&mut doc, &lv_village, LevelId::new("lv_village")).unwrap();

    let rm_inn = create_node(&mut doc, NodeId::new("n_inn"), lv_village.clone(), NodeKind::Room, "Inn").unwrap();
    set_node_gameplay_override(&mut doc, &rm_inn, Some(GameplayProfileId::new("gp_static_room"))).unwrap();

    let mg_shooter = create_node(&mut doc, NodeId::new("n_star"), root, NodeKind::Minigame, "Star Run").unwrap();
    set_node_gameplay_override(&mut doc, &mg_shooter, Some(GameplayProfileId::new("gp_auto_shooter"))).unwrap();

    validate_world_document(&doc).expect("hybrid multi-genre project must validate");

    let p_forest = doc.resolve_effective_gameplay_profile(&lv_forest).unwrap();
    let p_village = doc.resolve_effective_gameplay_profile(&lv_village).unwrap();
    let p_inn = doc.resolve_effective_gameplay_profile(&rm_inn).unwrap();
    let p_shooter = doc.resolve_effective_gameplay_profile(&mg_shooter).unwrap();

    assert_eq!(doc.profiles[&p_forest].camera, CameraMode::SideScroll);
    assert_eq!(doc.profiles[&p_village].camera, CameraMode::TopDown);
    assert_eq!(doc.profiles[&p_inn].camera, CameraMode::StaticRoom);
    assert_eq!(doc.profiles[&p_shooter].camera, CameraMode::AutoScroll);
}

/// T09 — Gameplay: Sección override de cámara -> Resuelve herencia determinísticamente (`Root -> World -> Level -> Section`).
#[test]
fn t09_section_camera_override_resolves_deterministically() {
    let mut doc = WorldDocument::new_minimal("prj_t09", "Inheritance Test");
    let root = doc.root_node.clone();

    let custom_underwater = GameplayProfile {
        id: GameplayProfileId::new("gp_custom_autoscroll"),
        display_name: "Boss AutoScroll".to_string(),
        camera: CameraMode::AutoScroll,
        ..GameplayProfile::preset_side_scrolling("gp_custom_autoscroll")
    };
    register_gameplay_profile(&mut doc, custom_underwater).unwrap();

    let world = create_node(&mut doc, NodeId::new("w_1"), root, NodeKind::World, "World 1").unwrap();
    set_node_gameplay_override(&mut doc, &world, Some(GameplayProfileId::new("gp_top_down"))).unwrap();

    let level = create_node(&mut doc, NodeId::new("lv_1"), world.clone(), NodeKind::Level, "Hybrid Temple").unwrap();
    // Level has no node override yet -> inherits `gp_top_down` from `world`.
    let sec_normal = create_node(&mut doc, NodeId::new("sec_a"), level.clone(), NodeKind::Section, "Hallway A").unwrap();
    let sec_boss = create_node(&mut doc, NodeId::new("sec_b"), level.clone(), NodeKind::Section, "Boss Corridor").unwrap();
    set_node_gameplay_override(&mut doc, &sec_boss, Some(GameplayProfileId::new("gp_custom_autoscroll"))).unwrap();

    assert_eq!(
        doc.resolve_effective_gameplay_profile(&level),
        Some(GameplayProfileId::new("gp_top_down"))
    );
    assert_eq!(
        doc.resolve_effective_gameplay_profile(&sec_normal),
        Some(GameplayProfileId::new("gp_top_down"))
    );
    assert_eq!(
        doc.resolve_effective_gameplay_profile(&sec_boss),
        Some(GameplayProfileId::new("gp_custom_autoscroll"))
    );

    // Attaching a SideScroll level to `level` changes `sec_normal` (which inherits from `level`)
    // while `sec_boss` keeps its explicit section override!
    register_level(&mut doc, make_basic_level("lv_temple", "Temple", "gp_side_scroll", "sp_0")).unwrap();
    attach_level(&mut doc, &level, LevelId::new("lv_temple")).unwrap();

    assert_eq!(
        doc.resolve_effective_gameplay_profile(&sec_normal),
        Some(GameplayProfileId::new("gp_side_scroll"))
    );
    assert_eq!(
        doc.resolve_effective_gameplay_profile(&sec_boss),
        Some(GameplayProfileId::new("gp_custom_autoscroll"))
    );
    validate_world_document(&doc).unwrap();
}

/// T10 — WorldGraph: Dos niveles con nombre idéntico -> No se confunden al usar IDs estables;
/// además verifica metatile no contiguo y bindings tipados.
#[test]
fn t10_identical_display_names_do_not_collide_under_stable_ids() {
    let mut doc = WorldDocument::new_minimal("prj_t10", "Twin Towers");
    let root = doc.root_node.clone();

    let tower_north = create_node(
        &mut doc,
        NodeId::new("nd_tower_north"),
        root.clone(),
        NodeKind::Level,
        "Dark Tower",
    )
    .unwrap();
    let tower_south = create_node(
        &mut doc,
        NodeId::new("nd_tower_south"),
        root,
        NodeKind::Level,
        "Dark Tower",
    )
    .unwrap();
    assert_ne!(tower_north, tower_south);

    let mut lv_north = make_basic_level("lv_tower_north", "Dark Tower", "gp_side_scroll", "sp_bottom");
    // Explicit non-contiguous metatile (`T25` foundation in W1 model): tiles #03, #47, #112, #09
    lv_north.metatiles.insert(
        MetatileId::new("mt_brick_arch"),
        MetatileDefinition {
            id: MetatileId::new("mt_brick_arch"),
            display_name: "Brick Arch".to_string(),
            grid_width: 2,
            grid_height: 2,
            sub_tiles: vec![
                TileSubRef { asset_id: GraphicAssetId::new("chr_003"), flip_h: false, flip_v: false, palette_slot: 0 },
                TileSubRef { asset_id: GraphicAssetId::new("chr_047"), flip_h: true,  flip_v: false, palette_slot: 0 },
                TileSubRef { asset_id: GraphicAssetId::new("chr_112"), flip_h: false, flip_v: false, palette_slot: 1 },
                TileSubRef { asset_id: GraphicAssetId::new("chr_009"), flip_h: false, flip_v: true,  palette_slot: 1 },
            ],
            default_collision: CellCollisionKind::Solid,
        },
    );
    let lv_south = make_basic_level("lv_tower_south", "Dark Tower", "gp_top_down", "sp_bottom");

    register_level(&mut doc, lv_north).unwrap();
    register_level(&mut doc, lv_south).unwrap();
    attach_level(&mut doc, &tower_north, LevelId::new("lv_tower_north")).unwrap();
    attach_level(&mut doc, &tower_south, LevelId::new("lv_tower_south")).unwrap();

    add_node_port(&mut doc, &tower_north, PortId::new("bridge"), "Sky Bridge").unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_north_to_south"),
        tower_north.clone(),
        PortId::new("bridge"),
        tower_south.clone(),
        SpawnId::new("sp_bottom"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    // Also verify broken script binding detection (`T30` foundation in W1 validator).
    let bad_bind = bind_script(
        &mut doc,
        BindingId::new("bnd_missing"),
        OwnerRef::Node(tower_north.clone()),
        ScriptEvent::OnEnter,
        ScriptId::new("scr_nonexistent"),
        HandlerId::new("on_enter"),
    );
    assert!(bad_bind.is_err(), "binding to nonexistent script must be rejected");

    assert_eq!(doc.nodes[&tower_north].display_name, doc.nodes[&tower_south].display_name);
    assert_eq!(doc.nodes[&tower_north].level_id, Some(LevelId::new("lv_tower_north")));
    assert_eq!(doc.nodes[&tower_south].level_id, Some(LevelId::new("lv_tower_south")));

    // Exercise `add_level_spawn` and verify `NgsProject::default().world` integration is decoupled from `scenes`.
    add_level_spawn(
        &mut doc,
        &LevelId::new("lv_tower_south"),
        SpawnPoint {
            id: SpawnId::new("sp_rooftop"),
            display_name: "Rooftop".to_string(),
            x_px: 128.0,
            y_px: 32.0,
        },
    )
    .unwrap();
    validate_world_document(&doc).expect("identically named nodes with distinct StableIds must validate");

    let default_proj = crate::project::NgsProject::default();
    assert!(default_proj.scenes.is_empty(), "CapturedScene list starts empty and separate from WorldGraph");
    validate_world_document(&default_proj.world).expect("default NgsProject.world must be valid");

    let _: (&WorldNode, Option<&PortDefinition>) = (
        &doc.nodes[&tower_north],
        doc.nodes[&tower_north].ports.get(&PortId::new("bridge")),
    );
    let _ = SourceEvidence::unknown();
}
