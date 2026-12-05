use std::collections::BTreeMap;
use std::path::Path;

use crate::levels::{
    LayerDefinition, LayerKind, LevelBounds, LevelDefinition, LevelTopology, SpawnPoint,
};
use crate::project::NgsProject;
use crate::workspace::{create_workspace_for_new_game, save_workspace, WorkspaceTemplate};
use crate::world::commands::{
    add_node_port, add_node_spawn, attach_level, connect_nodes, create_node, register_level,
    register_script, set_node_gameplay_override,
};
use crate::world::ids::{
    FlagId, GameplayProfileId, HandlerId, LevelId, NodeId, PortId, ScriptId, SpawnId, TransitionId,
};
use crate::world::model::{
    ActivationKind, FlagDefinition, NodeKind, NodeVisualPos, ScriptDocumentRef, ScriptEvent,
    ScriptHandlerSig, ScriptValueType, TransitionGuard, WorldDocument,
};
use crate::world::persistence::atomic_write_bytes;

/// Creates and persists a complete, non-linear, multi-genre `HybridAdventure` demo workspace on disk
/// so the user can immediately explore `World Studio` (`W1`–`W3`), `Asset Studio (G7)`, and `Rockola`.
pub fn create_and_load_hybrid_demo_workspace(
    workspace_root: &Path,
    project: &mut NgsProject,
) -> Result<String, String> {
    create_workspace_for_new_game(
        "HybridAdventure Demo 4_0",
        WorkspaceTemplate::PlatformerAction,
        workspace_root,
        project,
    )?;

    let mut doc = WorldDocument::new_minimal("prj_hybrid_demo", "HybridAdventure 4.0");
    let root = doc.root_node.clone();

    // 1. Worlds, Levels, Rooms, Sections & Minigame (Containment Tree)
    let w_green = create_node(&mut doc, NodeId::new("w_green"), root.clone(), NodeKind::World, "Green Kingdom")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &w_green, Some(GameplayProfileId::new("gp_side_scroll")))
        .map_err(|e| format!("{e:?}"))?;

    let nd_forest = create_node(&mut doc, NodeId::new("nd_forest"), w_green.clone(), NodeKind::Level, "Forest Entry")
        .map_err(|e| format!("{e:?}"))?;
    let sec_boss = create_node(&mut doc, NodeId::new("sec_waterfall"), nd_forest.clone(), NodeKind::Section, "Waterfall Boss")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &sec_boss, Some(GameplayProfileId::new("gp_auto_shooter")))
        .map_err(|e| format!("{e:?}"))?;

    let w_sunlit = create_node(&mut doc, NodeId::new("w_sunlit"), root.clone(), NodeKind::World, "Sunlit Town")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &w_sunlit, Some(GameplayProfileId::new("gp_top_down")))
        .map_err(|e| format!("{e:?}"))?;

    let nd_village = create_node(&mut doc, NodeId::new("nd_village"), w_sunlit.clone(), NodeKind::Level, "Village Plaza")
        .map_err(|e| format!("{e:?}"))?;
    let rm_inn = create_node(&mut doc, NodeId::new("rm_inn"), nd_village.clone(), NodeKind::Room, "Traveler Inn")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &rm_inn, Some(GameplayProfileId::new("gp_static_room")))
        .map_err(|e| format!("{e:?}"))?;

    let rm_vault = create_node(&mut doc, NodeId::new("rm_vault"), nd_village.clone(), NodeKind::Room, "Ancient Vault")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &rm_vault, Some(GameplayProfileId::new("gp_static_room")))
        .map_err(|e| format!("{e:?}"))?;

    let mg_star = create_node(&mut doc, NodeId::new("mg_star"), root.clone(), NodeKind::Minigame, "Star Orbit Run")
        .map_err(|e| format!("{e:?}"))?;
    set_node_gameplay_override(&mut doc, &mg_star, Some(GameplayProfileId::new("gp_auto_shooter")))
        .map_err(|e| format!("{e:?}"))?;

    // 2. Register LevelDefinitions (> 256x240 scrolling + top-down + room + shooter)
    for (lv_id, name, topo, gp, w_cells, h_cells, spawns) in [
        (
            "LV_FOREST",
            "Forest Entry (1024x240)",
            LevelTopology::ContinuousMap,
            "gp_side_scroll",
            64u32,
            30u32,
            vec![("sp_forest_start", 32.0, 176.0)],
        ),
        (
            "LV_VILLAGE",
            "Village Plaza (512x512)",
            LevelTopology::OverworldMap,
            "gp_top_down",
            32,
            32,
            vec![
                ("sp_west_gate", 24.0, 240.0),
                ("sp_outside_inn", 180.0, 210.0),
                ("sp_sky_pad", 420.0, 96.0),
            ],
        ),
        (
            "LV_VAULT",
            "Ancient Vault",
            LevelTopology::RoomGrid,
            "gp_static_room",
            16,
            15,
            vec![("sp_vault_entry", 128.0, 192.0)],
        ),
        (
            "LV_STAR_RUN",
            "Star Orbit Run",
            LevelTopology::ContinuousMap,
            "gp_auto_shooter",
            128,
            30,
            vec![("sp_launch", 40.0, 120.0)],
        ),
    ] {
        let mut lv = LevelDefinition::new(lv_id, name, topo, gp, LevelBounds::new(w_cells, h_cells, 16, 8));
        lv.layers
            .push(LayerDefinition::new("lyr_bg", "Background", LayerKind::Background, 0));
        lv.layers
            .push(LayerDefinition::new("lyr_col", "Collision", LayerKind::Collision, 10));
        for (sp_id, x, y) in spawns {
            lv.spawns.insert(
                SpawnId::new(sp_id),
                SpawnPoint {
                    id: SpawnId::new(sp_id),
                    display_name: sp_id.to_string(),
                    x_px: x,
                    y_px: y,
                },
            );
        }
        register_level(&mut doc, lv).map_err(|e| format!("{e:?}"))?;
    }

    attach_level(&mut doc, &nd_forest, LevelId::new("LV_FOREST")).map_err(|e| format!("{e:?}"))?;
    attach_level(&mut doc, &nd_village, LevelId::new("LV_VILLAGE")).map_err(|e| format!("{e:?}"))?;
    attach_level(&mut doc, &rm_vault, LevelId::new("LV_VAULT")).map_err(|e| format!("{e:?}"))?;
    attach_level(&mut doc, &mg_star, LevelId::new("LV_STAR_RUN")).map_err(|e| format!("{e:?}"))?;

    add_node_spawn(
        &mut doc,
        &rm_inn,
        SpawnPoint {
            id: SpawnId::new("sp_inn_front"),
            display_name: "Inn Front".to_string(),
            x_px: 120.0,
            y_px: 180.0,
        },
    )
    .map_err(|e| format!("{e:?}"))?;

    // 3. Register English-only NGScript guard stub reference (`DungeonGate.ngscript`)
    let gate_script_src = b"// PLACEHOLDER (W6 ENGLISH-ONLY TARGET FIXTURE)\n// transition DungeonGate {\n//     on_request {\n//         return has_item(\"CopperKey\");\n//     }\n// }\n";
    atomic_write_bytes(
        &workspace_root.join("scripts").join("DungeonGate.ngscript"),
        gate_script_src,
    )?;

    let mut gate_handlers = BTreeMap::new();
    gate_handlers.insert(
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
            id: ScriptId::new("DungeonGate"),
            rel_path: "scripts/DungeonGate.ngscript".to_string(),
            handlers: gate_handlers,
        },
    )
    .map_err(|e| format!("{e:?}"))?;

    doc.flags.insert(
        FlagId::new("flg_copper_key_found"),
        FlagDefinition {
            id: FlagId::new("flg_copper_key_found"),
            display_name: "Copper Key Found".to_string(),
            default_value: false,
        },
    );

    // 4. Ports & Non-Linear Playable Transitions (cycles, secret branch, parallel portals, guard)
    add_node_port(&mut doc, &nd_forest, PortId::new("exit_east"), "East Road").unwrap();
    add_node_port(&mut doc, &nd_forest, PortId::new("secret_vine"), "Secret Sky Vine").unwrap();
    add_node_port(&mut doc, &mg_star, PortId::new("warp_clear"), "Orbit Clear").unwrap();
    add_node_port(&mut doc, &nd_village, PortId::new("door_inn"), "Inn Door").unwrap();
    add_node_port(&mut doc, &rm_inn, PortId::new("door_exit"), "Exit to Plaza").unwrap();
    add_node_port(&mut doc, &nd_village, PortId::new("gate_north"), "Locked Vault Gate").unwrap();
    add_node_port(&mut doc, &nd_village, PortId::new("old_well"), "Hidden Well Rope").unwrap();

    connect_nodes(
        &mut doc,
        TransitionId::new("tr_forest_to_village"),
        nd_forest.clone(),
        PortId::new("exit_east"),
        nd_village.clone(),
        SpawnId::new("sp_west_gate"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_forest_secret_star"),
        nd_forest.clone(),
        PortId::new("secret_vine"),
        mg_star.clone(),
        SpawnId::new("sp_launch"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_star_to_village"),
        mg_star.clone(),
        PortId::new("warp_clear"),
        nd_village.clone(),
        SpawnId::new("sp_sky_pad"),
        ActivationKind::AutoOnComplete,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_village_to_inn"),
        nd_village.clone(),
        PortId::new("door_inn"),
        rm_inn.clone(),
        SpawnId::new("sp_inn_front"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_inn_to_village"),
        rm_inn.clone(),
        PortId::new("door_exit"),
        nd_village.clone(),
        SpawnId::new("sp_outside_inn"),
        ActivationKind::Interact,
        TransitionGuard::Always,
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_vault_main_gate"),
        nd_village.clone(),
        PortId::new("gate_north"),
        rm_vault.clone(),
        SpawnId::new("sp_vault_entry"),
        ActivationKind::Interact,
        TransitionGuard::ScriptHandler {
            script: ScriptId::new("DungeonGate"),
            handler: HandlerId::new("on_request"),
        },
    )
    .unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_vault_secret_well"),
        nd_village.clone(),
        PortId::new("old_well"),
        rm_vault.clone(),
        SpawnId::new("sp_vault_entry"),
        ActivationKind::Touch,
        TransitionGuard::Always,
    )
    .unwrap();

    // 5. Clean, spacious 2D visual layout so all 8 cards and arrows are immediately legible
    for (nid, x, y) in [
        (root, 300.0, 20.0),
        (w_green, 60.0, 130.0),
        (nd_forest, 40.0, 275.0),
        (sec_boss, 40.0, 430.0),
        (w_sunlit, 335.0, 130.0),
        (nd_village, 335.0, 275.0),
        (rm_inn, 235.0, 445.0),
        (rm_vault, 475.0, 445.0),
        (mg_star, 610.0, 165.0),
    ] {
        doc.view_layout
            .node_positions
            .insert(nid, NodeVisualPos { x, y });
    }
    doc.view_layout.zoom = 0.88;
    doc.view_layout.pan_x = 12.0;
    doc.view_layout.pan_y = 8.0;

    project.world = doc;
    save_workspace(project, workspace_root)?;

    Ok(format!(
        "Demo 'HybridAdventure 4.0' cargada en '{}' (8 nodos, 4 perfiles de juego, 7 portales no lineales).",
        workspace_root.display()
    ))
}
