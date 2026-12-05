use std::collections::BTreeMap;
use std::path::Path;

use crate::levels::{
    CellCollisionKind, CellGraphicRef, ComponentData, LayerDefinition, LayerKind, LevelBounds,
    LevelDefinition, LevelGraphicTile, LevelTopology, MapCell, MetatileDefinition, PlacedObject,
    SpawnPoint, TileSubRef, Transform2D,
};
use crate::project::NgsProject;
use crate::workspace::{create_workspace_for_new_game, save_workspace, WorkspaceTemplate};
use crate::world::commands::{
    add_node_port, add_node_spawn, attach_level, connect_nodes, create_node, register_level,
    register_script, set_node_gameplay_override,
};
use crate::world::ids::{
    FlagId, GameplayProfileId, GraphicAssetId, HandlerId, LevelId, MetatileId, NodeId, ObjectId,
    PortId, ScriptId, SpawnId, TransitionId,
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

    // 2. Shared graphic tiles & LevelDefinitions (> 256x240 scrolling + top-down + room + shooter)
    for (tid, tname, bytes, pal) in [
        ("ga_grass", "Grass Top", [0xFF, 0xFF, 0x55, 0xAA, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0xFF, 0x55, 0x3C, 0x3C, 0x18, 0x00], 0u8),
        ("ga_brick", "Ruins Brick", [0xFF, 0x81, 0x81, 0xFF, 0xFF, 0x18, 0x18, 0xFF, 0x00, 0x7E, 0x7E, 0x00, 0x00, 0xE7, 0xE7, 0x00], 1),
        ("ga_water", "Stream Water", [0x00, 0x66, 0x99, 0x00, 0x00, 0x99, 0x66, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], 2),
        ("ga_plaza", "Village Cobble", [0x7E, 0x81, 0xA5, 0x81, 0x81, 0xA5, 0x81, 0x7E, 0x00, 0x7E, 0x5A, 0x7E, 0x7E, 0x5A, 0x7E, 0x00], 3),
    ] {
        doc.graphic_tiles.insert(
            GraphicAssetId::new(tid),
            LevelGraphicTile::new_2bpp(tid, tname, bytes, pal),
        );
    }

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

    // Populate starter map geometry in LV_FOREST (1024px wide) and LV_VILLAGE so Level Studio opens with painted terrain
    if let Some(forest) = doc.levels.get_mut(&LevelId::new("LV_FOREST")) {
        forest.metatiles.insert(
            MetatileId::new("mt_ruin_arch"),
            MetatileDefinition {
                id: MetatileId::new("mt_ruin_arch"),
                display_name: "Ruin Arch 2x2".to_string(),
                grid_width: 2,
                grid_height: 2,
                sub_tiles: vec![
                    TileSubRef { asset_id: GraphicAssetId::new("ga_brick"), flip_h: false, flip_v: false, palette_slot: 1 },
                    TileSubRef { asset_id: GraphicAssetId::new("ga_plaza"), flip_h: true,  flip_v: false, palette_slot: 3 },
                    TileSubRef { asset_id: GraphicAssetId::new("ga_grass"), flip_h: false, flip_v: false, palette_slot: 0 },
                    TileSubRef { asset_id: GraphicAssetId::new("ga_brick"), flip_h: false, flip_v: true,  palette_slot: 1 },
                ],
                default_collision: CellCollisionKind::Solid,
            },
        );
        for x in 0..64u32 {
            let cell = if (20..24).contains(&x) {
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_water")),
                    collision: CellCollisionKind::Water,
                }
            } else {
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_grass")),
                    collision: CellCollisionKind::Solid,
                }
            };
            forest.layers[0].cells.insert((x, 24), cell);
        }
        for x in 8..16u32 {
            forest.layers[0].cells.insert(
                (x, 18),
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_brick")),
                    collision: CellCollisionKind::OneWayUp,
                },
            );
        }
    }
    if let Some(village) = doc.levels.get_mut(&LevelId::new("LV_VILLAGE")) {
        for x in 0..32u32 {
            village.layers[0].cells.insert(
                (x, 0),
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_brick")),
                    collision: CellCollisionKind::Solid,
                },
            );
            village.layers[0].cells.insert(
                (x, 31),
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_brick")),
                    collision: CellCollisionKind::Solid,
                },
            );
        }
        for x in 4..28u32 {
            village.layers[0].cells.insert(
                (x, 15),
                MapCell {
                    graphic: CellGraphicRef::Tile(GraphicAssetId::new("ga_plaza")),
                    collision: CellCollisionKind::Empty,
                },
            );
        }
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

    // Place starter W5 generic objects (Player, Guard Enemy, and Portals) AFTER node ports exist!
    if let Some(forest) = doc.levels.get_mut(&LevelId::new("LV_FOREST")) {
        forest.objects.insert(
            ObjectId::new("obj_hero"),
            PlacedObject {
                id: ObjectId::new("obj_hero"),
                display_name: "Player Hero".to_string(),
                asset: None,
                transform: Transform2D { x: 48.0, y: 176.0, width: 16.0, height: 16.0 },
                tag: Some("Player".to_string()),
                components: vec![
                    ComponentData::PlayerController { player_index: 0, jump_impulse: 5.5 },
                    ComponentData::Movement { max_speed_x: 2.5, max_speed_y: 6.0, gravity_scale: 1.0 },
                    ComponentData::Collider { solid: true, offset_x: 2.0, offset_y: 2.0, width: 12.0, height: 14.0 },
                    ComponentData::Health { current: 100, max: 100 },
                ],
                script_bindings: Vec::new(),
            },
        );
        forest.objects.insert(
            ObjectId::new("obj_forest_guard"),
            PlacedObject {
                id: ObjectId::new("obj_forest_guard"),
                display_name: "Forest Guard".to_string(),
                asset: None,
                transform: Transform2D { x: 184.0, y: 176.0, width: 16.0, height: 16.0 },
                tag: Some("Enemy".to_string()),
                components: vec![
                    ComponentData::Movement { max_speed_x: 1.5, max_speed_y: 5.0, gravity_scale: 1.0 },
                    ComponentData::Collider { solid: true, offset_x: 0.0, offset_y: 0.0, width: 16.0, height: 16.0 },
                    ComponentData::Health { current: 100, max: 100 },
                ],
                script_bindings: Vec::new(),
            },
        );
        forest.objects.insert(
            ObjectId::new("obj_east_portal"),
            PlacedObject {
                id: ObjectId::new("obj_east_portal"),
                display_name: "Portal -> Village".to_string(),
                asset: None,
                transform: Transform2D { x: 992.0, y: 168.0, width: 16.0, height: 24.0 },
                tag: Some("Portal".to_string()),
                components: vec![
                    ComponentData::TriggerRegion { width: 16.0, height: 24.0, repeatable: true },
                    ComponentData::Portal { port_id: PortId::new("exit_east") },
                ],
                script_bindings: Vec::new(),
            },
        );
    }
    if let Some(village) = doc.levels.get_mut(&LevelId::new("LV_VILLAGE")) {
        village.objects.insert(
            ObjectId::new("obj_vault_gate_portal"),
            PlacedObject {
                id: ObjectId::new("obj_vault_gate_portal"),
                display_name: "Dungeon Gate [Key]".to_string(),
                asset: None,
                transform: Transform2D { x: 240.0, y: 32.0, width: 32.0, height: 24.0 },
                tag: Some("Portal".to_string()),
                components: vec![
                    ComponentData::TriggerRegion { width: 32.0, height: 24.0, repeatable: true },
                    ComponentData::Portal { port_id: PortId::new("gate_north") },
                ],
                script_bindings: Vec::new(),
            },
        );
    }

    // 5. Clean, spacious 2D visual layout so all 9 cards and arrows have generous breathing room
    for (nid, x, y) in [
        (root, 360.0, 24.0),
        (w_green, 60.0, 155.0),
        (nd_forest, 50.0, 325.0),
        (sec_boss, 50.0, 500.0),
        (w_sunlit, 380.0, 155.0),
        (nd_village, 380.0, 325.0),
        (rm_inn, 245.0, 515.0),
        (rm_vault, 535.0, 515.0),
        (mg_star, 700.0, 210.0),
    ] {
        doc.view_layout
            .node_positions
            .insert(nid, NodeVisualPos { x, y });
    }
    doc.view_layout.zoom = 0.90;
    doc.view_layout.pan_x = 24.0;
    doc.view_layout.pan_y = 14.0;

    project.world = doc;
    save_workspace(project, workspace_root)?;

    Ok(format!(
        "Demo 'HybridAdventure 4.0' cargada en '{}' (8 nodos, 4 perfiles de juego, 7 portales no lineales).",
        workspace_root.display()
    ))
}
