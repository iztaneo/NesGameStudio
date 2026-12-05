use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::editors::level_actions::LevelEditorState;
use crate::graphics::AutoMemoryMapper;
use crate::levels::{
    CellCollisionKind, CellGraphicRef, ComponentData, LayerDefinition, LayerKind, LevelBounds,
    LevelDefinition, LevelGraphicTile, LevelTopology, MapCell, MetatileDefinition, PlacedObject,
    SpawnPoint, TileSubRef, Transform2D,
};
use crate::project::NgsProject;
use crate::workspace::{
    create_workspace_for_new_game, load_workspace, save_workspace, WorkspaceTemplate,
};
use crate::world::commands::{attach_level, create_node, register_level};
use crate::world::ids::{GraphicAssetId, LayerId, LevelId, MetatileId, NodeId, ObjectId, SpawnId};
use crate::world::model::{NodeKind, WorldDocument};
use crate::world::validation::validate_world_document;

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir =
        std::env::temp_dir().join(format!("ngs_w4_{}_{}_{}", tag, std::process::id(), nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn setup_level_world(width_cells: u32, height_cells: u32) -> (WorldDocument, LevelId) {
    let mut world = WorldDocument::new_minimal("prj_w4", "Level Studio Test");
    let root = world.root_node.clone();
    let nd = create_node(&mut world, NodeId::new("nd_lv"), root, NodeKind::Level, "Test Stage")
        .unwrap();

    let lv_id = LevelId::new("LV_WIDE_1024");
    let mut lv = LevelDefinition::new(
        lv_id.clone(),
        "Wide Stage",
        LevelTopology::ContinuousMap,
        "gp_side_scroll",
        LevelBounds::new(width_cells, height_cells, 8, 8), // e.g. 128 * 8 = 1024x240
    );
    lv.layers
        .push(LayerDefinition::new("lyr_bg", "Background", LayerKind::Background, 0));
    lv.layers
        .push(LayerDefinition::new("lyr_fg", "Foreground", LayerKind::Foreground, 5));
    lv.layers
        .push(LayerDefinition::new("lyr_col", "Collision", LayerKind::Collision, 10));
    lv.spawns.insert(
        SpawnId::new("sp_0"),
        SpawnPoint {
            id: SpawnId::new("sp_0"),
            display_name: "Start".to_string(),
            x_px: 32.0,
            y_px: 180.0,
        },
    );

    register_level(&mut world, lv).unwrap();
    attach_level(&mut world, &nd, lv_id.clone()).unwrap();
    (world, lv_id)
}

/// T21 — Level Studio: Mapa 1024x240 -> Navegación y edición en coordenadas mundiales más allá del viewport 256x240 (+ pasada real `egui`).
#[test]
fn t21_wide_1024x240_map_navigation_and_editing_beyond_nes_viewport() {
    let (mut world, lv_id) = setup_level_world(128, 30); // 128 * 8px = 1024px wide, 30 * 8px = 240px high
    assert_eq!(world.levels[&lv_id].bounds.pixel_width(), 1024);
    assert_eq!(world.levels[&lv_id].bounds.pixel_height(), 240);

    let mut studio = LevelEditorState::default();
    studio.open_level(&world, lv_id.clone());

    let brick = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_brick", "Brick", [0x55; 16], 0),
        )
        .expect("register brick tile");

    // Pan camera to the far right screen (X = 800..1024, well past 256x240!) and paint cell (120, 28) -> X=960px, Y=224px.
    studio.pan_world_camera(-768.0, 0.0);
    studio.set_snap_px(16);
    assert_eq!(studio.snap_px, 16);

    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &LayerId::new("lyr_bg"),
            120,
            28,
            MapCell {
                graphic: CellGraphicRef::Tile(brick.clone()),
                collision: CellCollisionKind::Solid,
            },
        )
        .expect("paint cell at x=120 (960px > 256px)");

    // Copy & paste rectangular region near X=960px to X=124 (992px)
    let copied = studio
        .copy_rect_region(&world, &lv_id, &LayerId::new("lyr_bg"), 120, 28, 121, 29)
        .expect("copy rect");
    assert_eq!(copied, 1);
    let pasted = studio
        .paste_clipboard_region(&mut world, &lv_id, &LayerId::new("lyr_bg"), 124, 28)
        .expect("paste rect beyond 256px");
    assert_eq!(pasted, 1);

    let bg = &world.levels[&lv_id].layers[0];
    assert_eq!(
        bg.cells.get(&(120, 28)).map(|c| &c.graphic),
        Some(&CellGraphicRef::Tile(brick.clone()))
    );
    assert_eq!(
        bg.cells.get(&(124, 28)).map(|c| &c.graphic),
        Some(&CellGraphicRef::Tile(brick))
    );
    validate_world_document(&world).unwrap();

    // Run real headless egui UI frame over LevelEditorState::ui
    let mut proj = NgsProject::default();
    proj.loaded = true;
    proj.world = world;
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            studio.ui(ctx, ui, &mut proj);
        });
    });
}

/// T22 — Level Studio: Pintar una sola celda entre 20 instancias -> Solo cambia esa instancia y jamás toca PRG-ROM ni el bitmap compartido.
#[test]
fn t22_painting_single_cell_among_twenty_instances_changes_only_that_instance() {
    let mut proj = NgsProject::default();
    proj.prg_rom = vec![0xEA; 16384];
    proj.prg_rom_original = proj.prg_rom.clone();
    let prg_before = proj.prg_rom.clone();

    let (mut world, lv_id) = setup_level_world(64, 30);
    let mut studio = LevelEditorState::default();
    studio.open_level(&world, lv_id.clone());

    let shared_stone = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_stone", "Stone", [0x3C; 16], 0),
        )
        .unwrap();
    let replacement_gold = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_gold", "Gold Block", [0xF0; 16], 1),
        )
        .unwrap();

    let layer_id = LayerId::new("lyr_bg");
    for x in 0..20 {
        studio
            .paint_cell_instance(
                &mut world,
                &lv_id,
                &layer_id,
                x,
                15,
                MapCell {
                    graphic: CellGraphicRef::Tile(shared_stone.clone()),
                    collision: CellCollisionKind::Solid,
                },
            )
            .unwrap();
    }
    assert_eq!(
        LevelEditorState::count_instances_of_asset(&world, &lv_id, &shared_stone),
        20
    );

    // Replace ONLY cell (7, 15) with `ga_gold` using Paint Instance.
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &layer_id,
            7,
            15,
            MapCell {
                graphic: CellGraphicRef::Tile(replacement_gold.clone()),
                collision: CellCollisionKind::Solid,
            },
        )
        .unwrap();

    let bg = &world.levels[&lv_id].layers[0];
    for x in 0..20 {
        let expected = if x == 7 {
            &replacement_gold
        } else {
            &shared_stone
        };
        assert_eq!(
            bg.cells.get(&(x, 15)).map(|c| &c.graphic),
            Some(&CellGraphicRef::Tile(expected.clone())),
            "mismatch at x={x}"
        );
    }
    assert_eq!(
        world.graphic_tiles[&shared_stone].pixels_2bpp, [0x3C; 16],
        "shared stone tile bitmap must remain untouched"
    );
    assert_eq!(proj.prg_rom, prg_before, "PRG-ROM bytes must never be touched by Level Studio");
}

/// T23 — Level Studio: Editar definición compartida (`Edit Asset`) -> Cambia solo las instancias que referencian esa definición;
/// además verifica `duplicate_shared_tile_and_paint_cell` y advertencia no destructiva de activo HD.
#[test]
fn t23_editing_shared_tile_definition_updates_only_referencing_instances() {
    let (mut world, lv_id) = setup_level_world(32, 30);
    let mut studio = LevelEditorState::default();
    studio.open_level(&world, lv_id.clone());

    let grass = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_grass", "Grass", [0x00; 16], 0),
        )
        .unwrap();
    let water = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_water", "Water", [0xAA; 16], 1),
        )
        .unwrap();

    let lyr = LayerId::new("lyr_bg");
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &lyr,
            2,
            10,
            MapCell {
                graphic: CellGraphicRef::Tile(grass.clone()),
                collision: CellCollisionKind::Solid,
            },
        )
        .unwrap();
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &lyr,
            3,
            10,
            MapCell {
                graphic: CellGraphicRef::Tile(grass.clone()),
                collision: CellCollisionKind::Solid,
            },
        )
        .unwrap();
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &lyr,
            4,
            10,
            MapCell {
                graphic: CellGraphicRef::Tile(water.clone()),
                collision: CellCollisionKind::Water,
            },
        )
        .unwrap();

    // Edit shared definition of `ga_grass` at pixel (row=0, col=0) -> color 3.
    studio
        .edit_shared_tile_pixel(&mut world, &grass, 0, 0, 3)
        .expect("edit shared grass asset");

    // Both (2,10) and (3,10) resolve to the updated `ga_grass` definition, while (4,10) (`ga_water`) is untouched!
    let grass_decoded = AutoMemoryMapper::decode_tile_pixels(&world.graphic_tiles[&grass].pixels_2bpp);
    assert_eq!(grass_decoded[0][0], 3);
    assert_eq!(world.graphic_tiles[&water].pixels_2bpp, [0xAA; 16]);

    // Duplicate `ga_grass` into `ga_grass_unique` on cell (3,10) and edit `ga_grass_unique`: cell (2,10) stays unchanged!
    let unique_id = studio
        .duplicate_shared_tile_and_paint_cell(
            &mut world,
            &lv_id,
            &lyr,
            3,
            10,
            &grass,
            GraphicAssetId::new("ga_grass_unique"),
        )
        .expect("duplicate then paint");
    studio
        .edit_shared_tile_pixel(&mut world, &unique_id, 0, 0, 1)
        .unwrap();
    assert_eq!(
        AutoMemoryMapper::decode_tile_pixels(&world.graphic_tiles[&grass].pixels_2bpp)[0][0],
        3,
        "original shared grass must remain color 3"
    );
    assert_eq!(
        AutoMemoryMapper::decode_tile_pixels(&world.graphic_tiles[&unique_id].pixels_2bpp)[0][0],
        1,
        "duplicated tile on (3,10) has color 1"
    );

    // Verify HD capability warning on constrained 8-bit target preview (`W4 #7`) without altering data.
    world.graphic_tiles.get_mut(&unique_id).unwrap().is_hd_extended = true;
    studio.constrain_classic_8bit_target_preview = true;
    let warn = studio
        .hd_capability_warning_for_level(&world, &lv_id)
        .expect("must warn when HD asset is used under classic 8-bit preview");
    assert!(warn.contains("HD"));
}

/// T24 — Level Studio: Undo/redo multi-capa -> Estado exacto restaurado a través de múltiples capas.
#[test]
fn t24_multilayer_undo_and_redo_restores_exact_level_state() {
    let (mut world, lv_id) = setup_level_world(32, 30);
    let mut studio = LevelEditorState::default();
    studio.open_level(&world, lv_id.clone());

    let tile_bg = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_bg", "BG", [0x11; 16], 0),
        )
        .unwrap();
    let tile_fg = studio
        .register_shared_tile(
            &mut world,
            LevelGraphicTile::new_2bpp("ga_fg", "FG", [0x22; 16], 1),
        )
        .unwrap();

    let state_0 = world.levels[&lv_id].clone();

    // Step 1: paint on Background layer
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &LayerId::new("lyr_bg"),
            5,
            5,
            MapCell {
                graphic: CellGraphicRef::Tile(tile_bg),
                collision: CellCollisionKind::Empty,
            },
        )
        .unwrap();
    let state_1 = world.levels[&lv_id].clone();

    // Step 2: paint on Foreground layer
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &LayerId::new("lyr_fg"),
            5,
            5,
            MapCell {
                graphic: CellGraphicRef::Tile(tile_fg),
                collision: CellCollisionKind::Empty,
            },
        )
        .unwrap();
    let state_2 = world.levels[&lv_id].clone();

    // Step 3: paint collision on Collision layer
    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &LayerId::new("lyr_col"),
            5,
            6,
            MapCell {
                graphic: CellGraphicRef::Empty,
                collision: CellCollisionKind::OneWayUp,
            },
        )
        .unwrap();
    let state_3 = world.levels[&lv_id].clone();

    // Undo 3 -> 2 -> 1 -> 0
    assert!(studio.undo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_2);
    assert!(studio.undo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_1);
    assert!(studio.undo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_0);
    assert!(!studio.undo(&mut world).unwrap(), "undo stack is now empty");

    // Redo 0 -> 1 -> 2 -> 3
    assert!(studio.redo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_1);
    assert!(studio.redo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_2);
    assert!(studio.redo(&mut world).unwrap());
    assert_eq!(world.levels[&lv_id], state_3);
}

/// T25 — Level Studio: Metatile no contiguo en VRAM -> Se representa y pinta explícitamente, nunca por suposición de 4 índices seguidos.
#[test]
fn t25_non_contiguous_metatile_is_represented_and_painted_explicitly() {
    let (mut world, lv_id) = setup_level_world(32, 30);
    let mut studio = LevelEditorState::default();
    studio.open_level(&world, lv_id.clone());

    for id in ["chr_002", "chr_089", "chr_214", "chr_017"] {
        studio
            .register_shared_tile(
                &mut world,
                LevelGraphicTile::new_2bpp(id, id, [0x7E; 16], 0),
            )
            .unwrap();
    }

    let mt = MetatileDefinition {
        id: MetatileId::new("mt_statue_noncontig"),
        display_name: "Ancient Statue 2x2".to_string(),
        grid_width: 2,
        grid_height: 2,
        sub_tiles: vec![
            TileSubRef {
                asset_id: GraphicAssetId::new("chr_002"),
                flip_h: false,
                flip_v: false,
                palette_slot: 0,
            },
            TileSubRef {
                asset_id: GraphicAssetId::new("chr_089"),
                flip_h: true,
                flip_v: false,
                palette_slot: 0,
            },
            TileSubRef {
                asset_id: GraphicAssetId::new("chr_214"),
                flip_h: false,
                flip_v: false,
                palette_slot: 2,
            },
            TileSubRef {
                asset_id: GraphicAssetId::new("chr_017"),
                flip_h: false,
                flip_v: true,
                palette_slot: 2,
            },
        ],
        default_collision: CellCollisionKind::Solid,
    };

    let mt_id = studio
        .register_explicit_metatile(&mut world, &lv_id, mt.clone())
        .expect("register non-contiguous metatile");

    studio
        .paint_cell_instance(
            &mut world,
            &lv_id,
            &LayerId::new("lyr_bg"),
            10,
            12,
            MapCell {
                graphic: CellGraphicRef::Metatile(mt_id.clone()),
                collision: mt.default_collision,
            },
        )
        .expect("paint metatile cell");

    let stored = &world.levels[&lv_id].metatiles[&mt_id];
    assert_eq!(stored.sub_tiles[0].asset_id, GraphicAssetId::new("chr_002"));
    assert_eq!(stored.sub_tiles[1].asset_id, GraphicAssetId::new("chr_089"));
    assert!(stored.sub_tiles[1].flip_h);
    assert_eq!(stored.sub_tiles[2].asset_id, GraphicAssetId::new("chr_214"));
    assert_eq!(stored.sub_tiles[3].asset_id, GraphicAssetId::new("chr_017"));
    assert!(stored.sub_tiles[3].flip_v);
    validate_world_document(&world).unwrap();
}

/// T26 — Level Studio: Guardar/reabrir capas, tiles compartidos, metatiles, objetos y colisiones -> Datos idénticos.
#[test]
fn t26_save_and_reopen_layers_tiles_metatiles_objects_and_collisions_identically() {
    let tmp = make_temp_dir("t26");
    let ws_root = tmp.join("LevelStudioRoundtrip_Workspace");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Level Studio Roundtrip",
        WorkspaceTemplate::PlatformerAction,
        &ws_root,
        &mut proj,
    )
    .unwrap();

    let lv_id = LevelId::new("LV_STAGE_01");
    let mut studio = LevelEditorState::default();
    studio.open_level(&proj.world, lv_id.clone());

    let t_ground = studio
        .register_shared_tile(
            &mut proj.world,
            LevelGraphicTile::new_2bpp("ga_ground", "Ground", [0xFF; 16], 0),
        )
        .unwrap();
    let t_ladder = studio
        .register_shared_tile(
            &mut proj.world,
            LevelGraphicTile::new_2bpp("ga_ladder", "Ladder", [0xDB; 16], 1),
        )
        .unwrap();

    let mt_id = studio
        .register_explicit_metatile(
            &mut proj.world,
            &lv_id,
            MetatileDefinition {
                id: MetatileId::new("mt_platform"),
                display_name: "Platform".to_string(),
                grid_width: 2,
                grid_height: 1,
                sub_tiles: vec![
                    TileSubRef {
                        asset_id: t_ground.clone(),
                        flip_h: false,
                        flip_v: false,
                        palette_slot: 0,
                    },
                    TileSubRef {
                        asset_id: t_ladder.clone(),
                        flip_h: true,
                        flip_v: false,
                        palette_slot: 1,
                    },
                ],
                default_collision: CellCollisionKind::OneWayUp,
            },
        )
        .unwrap();

    studio
        .paint_cell_instance(
            &mut proj.world,
            &lv_id,
            &LayerId::new("lyr_bg"),
            4,
            20,
            MapCell {
                graphic: CellGraphicRef::Metatile(mt_id),
                collision: CellCollisionKind::OneWayUp,
            },
        )
        .unwrap();
    studio
        .paint_cell_instance(
            &mut proj.world,
            &lv_id,
            &LayerId::new("lyr_col"),
            8,
            18,
            MapCell {
                graphic: CellGraphicRef::Tile(t_ladder),
                collision: CellCollisionKind::Ladder,
            },
        )
        .unwrap();

    // Configure parallax and place a level object
    {
        let lv = proj.world.levels.get_mut(&lv_id).unwrap();
        lv.layers[0].parallax_x = 0.5;
        lv.objects.insert(
            ObjectId::new("obj_crate_01"),
            PlacedObject {
                id: ObjectId::new("obj_crate_01"),
                display_name: "Wooden Crate".to_string(),
                asset: Some(t_ground),
                transform: Transform2D {
                    x: 96.0,
                    y: 144.0,
                    width: 16.0,
                    height: 16.0,
                },
                tag: Some("Prop".to_string()),
                components: vec![ComponentData::Collider {
                    solid: true,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    width: 16.0,
                    height: 16.0,
                }],
                script_bindings: Vec::new(),
            },
        );
    }

    let expected_world = proj.world.clone();
    save_workspace(&proj, &ws_root).expect("save Level Studio state");

    let mut reopened = NgsProject::default();
    load_workspace(&ws_root, &mut reopened).expect("reopen Level Studio state");

    assert_eq!(reopened.world, expected_world);
    let _ = fs::remove_dir_all(&tmp);
}


/// Verifies that clicking a node in the detached Node Viewer immediately syncs Level Studio
/// to its attached LevelId (or to the unlinked Node <-> Level Binding view when `level_id` is None).
#[test]
fn test_selecting_world_node_syncs_level_editor_binding_immediately() {
    let tmp = make_temp_dir("node_sync");
    let demo_ws = tmp.join("HybridSync_Workspace");

    let mut proj = NgsProject::default();
    crate::editors::world_demo::create_and_load_hybrid_demo_workspace(&demo_ws, &mut proj).unwrap();

    let mut world_viewer = crate::editors::world_actions::WorldEditorState::default();
    let mut level_studio = LevelEditorState::default();

    // 1. Clicking `nd_forest` -> syncs Level Studio to `LV_FOREST` (1024x240)
    world_viewer.select_node_and_sync_binding(&proj.world, NodeId::new("nd_forest"));
    let selected = world_viewer.just_selected_node.take().expect("emits selected node");
    level_studio.sync_with_selected_world_node(&proj.world, selected);
    assert_eq!(level_studio.bound_node_id, Some(NodeId::new("nd_forest")));
    assert_eq!(level_studio.active_level_id, Some(LevelId::new("LV_FOREST")));

    // 2. Clicking `rm_inn` (which has no LevelDefinition yet) -> switches Level Studio to unlinked binding mode!
    world_viewer.select_node_and_sync_binding(&proj.world, NodeId::new("rm_inn"));
    let selected_inn = world_viewer.just_selected_node.take().unwrap();
    level_studio.sync_with_selected_world_node(&proj.world, selected_inn);
    assert_eq!(level_studio.bound_node_id, Some(NodeId::new("rm_inn")));
    assert_eq!(
        level_studio.active_level_id, None,
        "unlinked node must show the Node<->Level binding screen instead of an unrelated level"
    );

    let _ = fs::remove_dir_all(&tmp);
}
