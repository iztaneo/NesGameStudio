use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::editors::world_actions::WorldEditorState;
use crate::project::NgsProject;
use crate::workspace::{
    create_workspace_for_new_game, load_workspace, save_workspace, WorkspaceTemplate,
};
use crate::world::ids::{PortId, SpawnId};
use crate::world::model::{
    ActivationKind, NodeKind, NodeVisualPos, TransitionGuard, WorldDocument,
};
use crate::world::validation::validate_world_document;

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir =
        std::env::temp_dir().join(format!("ngs_w3_{}_{}_{}", tag, std::process::id(), nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// T17 — World Studio: Crear, copiar, renombrar y mover nodos desde World Studio (+ renderizado real `egui`)
/// -> Jerarquía y aristas correctas, y doble clic en nodo con `LevelId` informa "Level Studio pendiente" sin datos ficticios.
#[test]
fn t17_world_studio_create_copy_move_nodes_and_headless_ui_pass() {
    let mut proj = NgsProject::default();
    proj.loaded = true;
    proj.world = WorldDocument::new_minimal("prj_t17", "Hybrid Studio Game");
    let root = proj.world.root_node.clone();

    let mut studio = WorldEditorState::default();

    let w_forest = studio
        .action_create_child_node(&mut proj.world, root.clone(), NodeKind::World, "Forest World")
        .expect("create Forest World");
    let w_castle = studio
        .action_create_child_node(&mut proj.world, root, NodeKind::World, "Castle World")
        .expect("create Castle World");

    let lv_entry = studio
        .action_create_child_node(&mut proj.world, w_forest.clone(), NodeKind::Level, "Entry Stage")
        .expect("create Entry Stage");
    let lv_id = studio
        .action_create_and_attach_level(&mut proj.world, &lv_entry)
        .expect("attach starter level");

    let copied_room = studio
        .action_copy_node(&mut proj.world, &lv_entry)
        .expect("copy node");
    assert_ne!(copied_room, lv_entry);
    studio
        .action_rename_node(&mut proj.world, &copied_room, "Bonus Stage")
        .expect("rename copied node");
    studio
        .action_move_node_parent(&mut proj.world, &copied_room, w_castle.clone())
        .expect("reparent copied node under Castle World");

    // Connect Entry Stage -> Bonus Stage
    studio
        .action_add_port(&mut proj.world, &lv_entry, PortId::new("exit_secret"), "Secret Exit")
        .unwrap();
    studio
        .action_add_spawn(&mut proj.world, &copied_room, SpawnId::new("sp_bonus"), 48.0, 140.0)
        .unwrap();
    let tr_id = studio
        .action_connect_portal(
            &mut proj.world,
            lv_entry.clone(),
            PortId::new("exit_secret"),
            copied_room.clone(),
            SpawnId::new("sp_bonus"),
            ActivationKind::Interact,
            TransitionGuard::Always,
        )
        .expect("connect Entry -> Bonus");

    assert_eq!(proj.world.nodes[&copied_room].parent_id, Some(w_castle));
    assert_eq!(proj.world.transitions[&tr_id].from_node, lv_entry);
    assert_eq!(proj.world.transitions[&tr_id].to_node, copied_room);
    validate_world_document(&proj.world).expect("edited WorldGraph must validate");

    // Double-clicking a node with `LevelId` must report Level Studio pending (W4) without inventing levels.
    let levels_count_before = proj.world.levels.len();
    studio.action_double_click_node(&proj.world, &lv_entry);
    let notice = studio
        .pending_level_studio_notice
        .clone()
        .expect("double-click notice must be populated");
    assert!(
        notice.contains("Level Studio pendiente") && notice.contains(lv_id.as_str()),
        "unexpected notice: {notice}"
    );
    assert_eq!(proj.world.levels.len(), levels_count_before);

    // Execute a real headless egui frame over `WorldEditorState::ui` to verify widget tree & canvas painting!
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            studio.ui(ctx, ui, &mut proj);
        });
    });
}

/// T18 — World Studio: Zoom/pan y reordenamiento de nodos en canvas -> NO altera jerarquía ni transiciones de juego.
#[test]
fn t18_canvas_zoom_pan_and_node_reordering_never_alter_game_transitions() {
    let mut world = WorldDocument::new_minimal("prj_t18", "Canvas Semantics");
    let root = world.root_node.clone();
    let mut studio = WorldEditorState::default();

    let n_a = studio
        .action_create_child_node(&mut world, root.clone(), NodeKind::Level, "Stage A")
        .unwrap();
    let n_b = studio
        .action_create_child_node(&mut world, root, NodeKind::Room, "Shop B")
        .unwrap();

    studio
        .action_add_port(&mut world, &n_a, PortId::new("door_shop"), "Shop Door")
        .unwrap();
    studio
        .action_add_spawn(&mut world, &n_b, SpawnId::new("sp_counter"), 64.0, 128.0)
        .unwrap();
    studio
        .action_connect_portal(
            &mut world,
            n_a.clone(),
            PortId::new("door_shop"),
            n_b.clone(),
            SpawnId::new("sp_counter"),
            ActivationKind::Interact,
            TransitionGuard::Always,
        )
        .unwrap();

    let snapshot_nodes = world.nodes.clone();
    let snapshot_transitions = world.transitions.clone();
    let snapshot_profiles = world.profiles.clone();

    studio.ensure_layout_seeded(&mut world);
    studio.action_pan_canvas(&mut world, 185.0, -92.5);
    studio.action_zoom_canvas(&mut world, 1.5);
    studio.action_set_node_visual_pos(&mut world, &n_a, 640.0, 420.0);
    studio.action_set_node_visual_pos(&mut world, &n_b, 120.0, 95.0);

    assert_eq!(world.nodes, snapshot_nodes, "visual layout must never mutate WorldNode data");
    assert_eq!(
        world.transitions, snapshot_transitions,
        "visual layout must never mutate WorldTransition data"
    );
    assert_eq!(world.profiles, snapshot_profiles);
    assert_eq!(
        world.view_layout.node_positions.get(&n_a),
        Some(&NodeVisualPos { x: 640.0, y: 420.0 })
    );
    assert!((world.view_layout.pan_x - 185.0).abs() < 1e-4);
    assert!((world.view_layout.zoom - 1.5).abs() < 1e-4);
}

/// T19 — World Studio: Crear 2 portales distintos con el mismo destino -> Ambos permanecen distintos y separables en el canvas.
#[test]
fn t19_two_portals_with_same_destination_remain_distinct() {
    let mut world = WorldDocument::new_minimal("prj_t19", "Dual Portals");
    let root = world.root_node.clone();
    let mut studio = WorldEditorState::default();

    let overworld = studio
        .action_create_child_node(&mut world, root.clone(), NodeKind::Level, "Village Plaza")
        .unwrap();
    let dungeon = studio
        .action_create_child_node(&mut world, root, NodeKind::Level, "Underground Vault")
        .unwrap();

    studio
        .action_add_port(&mut world, &overworld, PortId::new("well_entrance"), "Old Well")
        .unwrap();
    studio
        .action_add_port(
            &mut world,
            &overworld,
            PortId::new("statue_stairs"),
            "Hidden Statue Stairs",
        )
        .unwrap();
    studio
        .action_add_spawn(&mut world, &dungeon, SpawnId::new("sp_vault_main"), 80.0, 160.0)
        .unwrap();

    let portal_1 = studio
        .action_connect_portal(
            &mut world,
            overworld.clone(),
            PortId::new("well_entrance"),
            dungeon.clone(),
            SpawnId::new("sp_vault_main"),
            ActivationKind::Touch,
            TransitionGuard::Always,
        )
        .expect("create portal 1");

    let portal_2 = studio
        .action_connect_portal(
            &mut world,
            overworld,
            PortId::new("statue_stairs"),
            dungeon.clone(),
            SpawnId::new("sp_vault_main"),
            ActivationKind::Interact,
            TransitionGuard::Always,
        )
        .expect("create portal 2 to exact same destination");

    assert_ne!(portal_1, portal_2);
    assert_eq!(world.transitions.len(), 2);
    assert_eq!(world.transitions[&portal_1].to_node, dungeon);
    assert_eq!(world.transitions[&portal_2].to_node, dungeon);
    assert_eq!(
        world.transitions[&portal_1].to_spawn,
        world.transitions[&portal_2].to_spawn
    );

    // Parallel portals between the same pair of nodes receive distinct visual lane offsets in World Studio.
    let off_1 = WorldEditorState::parallel_portal_lane_offset(&world, &portal_1);
    let off_2 = WorldEditorState::parallel_portal_lane_offset(&world, &portal_2);
    assert!(
        (off_1 - off_2).abs() > 1.0,
        "parallel portals must have distinct visual lane offsets ({off_1} vs {off_2})"
    );
    validate_world_document(&world).unwrap();
}

/// T20 — World Studio: Guardar layout de grafos -> Persiste al cerrar y reabrir el Workspace.
#[test]
fn t20_world_graph_layout_persists_across_workspace_save_and_reopen() {
    let tmp = make_temp_dir("t20");
    let ws_root = tmp.join("LayoutPersist_Workspace");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Layout Persist",
        WorkspaceTemplate::TopDownAdventure,
        &ws_root,
        &mut proj,
    )
    .unwrap();

    let mut studio = WorldEditorState::default();
    let root = proj.world.root_node.clone();
    let shrine = studio
        .action_create_child_node(&mut proj.world, root, NodeKind::Room, "Ancient Shrine")
        .unwrap();

    studio.ensure_layout_seeded(&mut proj.world);
    studio.action_set_node_visual_pos(&mut proj.world, &shrine, 512.5, 288.0);
    studio.action_pan_canvas(&mut proj.world, -64.0, 42.0);
    studio.action_zoom_canvas(&mut proj.world, 1.35);

    save_workspace(&proj, &ws_root).expect("save workspace with updated graph layout");

    let mut reopened = NgsProject::default();
    load_workspace(&ws_root, &mut reopened).expect("reopen workspace");

    assert_eq!(
        reopened.world.view_layout.node_positions.get(&shrine),
        Some(&NodeVisualPos { x: 512.5, y: 288.0 })
    );
    assert!((reopened.world.view_layout.pan_x - (-64.0)).abs() < 1e-4);
    assert!((reopened.world.view_layout.pan_y - 42.0).abs() < 1e-4);
    assert!((reopened.world.view_layout.zoom - 1.35).abs() < 1e-4);

    let _ = fs::remove_dir_all(&tmp);
}


#[test]
fn test_hybrid_demo_workspace_populates_valid_nonlinear_world_graph() {
    let tmp = make_temp_dir("demo");
    let demo_ws = tmp.join("HybridAdventure_Demo_Workspace");

    let mut proj = NgsProject::default();
    crate::editors::world_demo::create_and_load_hybrid_demo_workspace(&demo_ws, &mut proj)
        .expect("create hybrid demo workspace");

    validate_world_document(&proj.world).expect("demo WorldDocument must validate");
    assert_eq!(proj.world.nodes.len(), 9);
    assert_eq!(proj.world.levels.len(), 4);
    assert_eq!(proj.world.transitions.len(), 7);
    assert!(demo_ws.join("world").join("world.json").is_file());
    assert!(demo_ws.join("levels").join("LV_FOREST.json").is_file());
    assert!(demo_ws.join("scripts").join("DungeonGate.ngscript").is_file());

    let _ = fs::remove_dir_all(&tmp);
}
