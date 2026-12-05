use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::graphics::{GraphicId, GraphicSource};
use crate::levels::{
    CellCollisionKind, CellGraphicRef, ComponentData, LayerDefinition, LayerKind, LevelBounds,
    LevelDefinition, LevelTopology, MapCell, PlacedObject, SpawnPoint, Transform2D,
};
use crate::project::{AudioEventKey, AudioReplacement, AudioTrigger, NgsProject};
use crate::workspace::{
    create_workspace_for_new_game, create_workspace_from_existing_game, load_workspace,
    save_workspace, synthesize_template_nes_rom, WorkspacePaths, WorkspaceTemplate,
};
use crate::world::commands::{
    add_node_port, attach_level, bind_script, connect_nodes, create_node, register_level,
    register_script, set_node_gameplay_override,
};
use crate::world::ids::{
    BindingId, FlagId, GameplayProfileId, GraphicAssetId, HandlerId, LevelId, NodeId, ObjectId,
    PortId, ScriptId, SpawnId, TransitionId,
};
use crate::world::model::{
    ActivationKind, FlagDefinition, NodeKind, NodeVisualPos, OwnerRef, ScriptDocumentRef,
    ScriptEvent, ScriptHandlerSig, ScriptValueType, TransitionGuard, WorldDocument,
};
use crate::world::validation::validate_world_document;

fn make_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("ngs_w2_{}_{}_{}", tag, std::process::id(), nanos));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

/// T11 — Workspace: Save -> load grafo completo (nodos, niveles, celdas dispersas, objetos, flags, layout y bindings) sin pérdida.
#[test]
fn t11_save_and_load_full_world_graph_roundtrip_without_loss() {
    let tmp = make_temp_dir("t11");
    let ws_root = tmp.join("HybridRoundtrip_Workspace");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Hybrid Roundtrip",
        WorkspaceTemplate::PlatformerAction,
        &ws_root,
        &mut proj,
    )
    .expect("create new game workspace");

    let paths = WorkspacePaths::from_root(&ws_root);
    assert!(paths.root.join("world").is_dir(), "world/ directory must exist");
    assert!(paths.root.join("levels").is_dir(), "levels/ directory must exist");

    // Build a rich multi-level WorldGraph with sparse cells, objects, flags, layout, and script bindings.
    let mut doc = WorldDocument::new_minimal("prj_hybrid_t11", "Hybrid Root");
    let root = doc.root_node.clone();

    let w_green = create_node(&mut doc, NodeId::new("w_green"), root.clone(), NodeKind::World, "Green Kingdom").unwrap();
    let n_forest = create_node(&mut doc, NodeId::new("nd_forest"), w_green, NodeKind::Level, "Forest Entry").unwrap();
    let n_village = create_node(&mut doc, NodeId::new("nd_village"), root, NodeKind::Level, "Village").unwrap();
    set_node_gameplay_override(&mut doc, &n_village, Some(GameplayProfileId::new("gp_top_down"))).unwrap();

    let mut lv_forest = LevelDefinition::new(
        "LV_FOREST",
        "Forest Entry",
        LevelTopology::ContinuousMap,
        "gp_side_scroll",
        LevelBounds::new(64, 30, 16, 8),
    );
    let mut bg_layer = LayerDefinition::new("lyr_bg", "Background", LayerKind::Background, 0);
    bg_layer.cells.insert(
        (5, 12),
        MapCell {
            graphic: CellGraphicRef::Tile(GraphicAssetId::new("tile_tree_01")),
            collision: CellCollisionKind::Solid,
        },
    );
    lv_forest.layers.push(bg_layer);
    lv_forest.spawns.insert(
        SpawnId::new("sp_west"),
        SpawnPoint {
            id: SpawnId::new("sp_west"),
            display_name: "West Start".to_string(),
            x_px: 32.0,
            y_px: 176.0,
        },
    );
    lv_forest.objects.insert(
        ObjectId::new("obj_guard_01"),
        PlacedObject {
            id: ObjectId::new("obj_guard_01"),
            display_name: "Forest Guard".to_string(),
            asset: Some(GraphicAssetId::new("spr_guard")),
            transform: Transform2D {
                x: 240.0,
                y: 160.0,
                width: 16.0,
                height: 32.0,
            },
            tag: Some("Enemy".to_string()),
            components: vec![
                ComponentData::Health { current: 100, max: 100 },
                ComponentData::Movement {
                    max_speed_x: 1.5,
                    max_speed_y: 0.0,
                    gravity_scale: 1.0,
                },
            ],
            script_bindings: Vec::new(),
        },
    );

    let mut lv_village = LevelDefinition::new(
        "LV_VILLAGE",
        "Village",
        LevelTopology::OverworldMap,
        "gp_top_down",
        LevelBounds::new(32, 32, 16, 16),
    );
    lv_village.spawns.insert(
        SpawnId::new("sp_gate_west"),
        SpawnPoint {
            id: SpawnId::new("sp_gate_west"),
            display_name: "West Gate".to_string(),
            x_px: 16.0,
            y_px: 128.0,
        },
    );

    register_level(&mut doc, lv_forest).unwrap();
    register_level(&mut doc, lv_village).unwrap();
    attach_level(&mut doc, &n_forest, LevelId::new("LV_FOREST")).unwrap();
    attach_level(&mut doc, &n_village, LevelId::new("LV_VILLAGE")).unwrap();

    // Register valid safe script reference + write actual script file on disk
    fs::write(
        paths.scripts_dir.join("DungeonGate.ngscript"),
        "// Guard script fixture\n",
    )
    .unwrap();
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
            id: ScriptId::new("scr_gate"),
            rel_path: "scripts/DungeonGate.ngscript".to_string(),
            handlers,
        },
    )
    .unwrap();

    add_node_port(&mut doc, &n_forest, PortId::new("exit_east"), "East Exit").unwrap();
    connect_nodes(
        &mut doc,
        TransitionId::new("tr_forest_to_village"),
        n_forest.clone(),
        PortId::new("exit_east"),
        n_village.clone(),
        SpawnId::new("sp_gate_west"),
        ActivationKind::Interact,
        TransitionGuard::ScriptHandler {
            script: ScriptId::new("scr_gate"),
            handler: HandlerId::new("on_request"),
        },
    )
    .unwrap();

    bind_script(
        &mut doc,
        BindingId::new("bnd_gate_req"),
        OwnerRef::Transition(TransitionId::new("tr_forest_to_village")),
        ScriptEvent::OnRequest,
        ScriptId::new("scr_gate"),
        HandlerId::new("on_request"),
    )
    .unwrap();

    doc.flags.insert(
        FlagId::new("flg_bridge_open"),
        FlagDefinition {
            id: FlagId::new("flg_bridge_open"),
            display_name: "Bridge Open".to_string(),
            default_value: true,
        },
    );
    doc.view_layout
        .node_positions
        .insert(n_forest, NodeVisualPos { x: 120.0, y: 80.0 });
    doc.view_layout
        .node_positions
        .insert(n_village, NodeVisualPos { x: 420.0, y: 80.0 });
    doc.view_layout.zoom = 1.25;

    proj.world = doc.clone();
    save_workspace(&proj, &ws_root).expect("save workspace with rich WorldDocument");

    assert!(ws_root.join("world").join("world.json").is_file());
    assert!(ws_root.join("world").join("graph_layout.json").is_file());
    assert!(ws_root.join("levels").join("LV_FOREST.json").is_file());
    assert!(ws_root.join("levels").join("LV_VILLAGE.json").is_file());

    let mut reloaded = NgsProject::default();
    load_workspace(&ws_root, &mut reloaded).expect("reload workspace");

    validate_world_document(&reloaded.world).expect("reloaded world must be valid");
    assert_eq!(reloaded.world, doc, "WorldDocument must survive save->load identically");

    let _ = fs::remove_dir_all(&tmp);
}

/// T12 — Workspace: Archivo legado (v2.2) sin `world/` -> Carga sin inventar niveles a partir de `CapturedScene`.
#[test]
fn t12_legacy_workspace_without_world_dir_loads_without_inventing_levels() {
    let tmp = make_temp_dir("t12");
    let rom_file = tmp.join("legacy_source.nes");
    fs::write(
        &rom_file,
        synthesize_template_nes_rom(WorkspaceTemplate::TopDownAdventure),
    )
    .unwrap();

    let ws_root = tmp.join("LegacyV22_Workspace");
    let mut proj = NgsProject::default();
    create_workspace_from_existing_game(&rom_file, &ws_root, &mut proj).unwrap();
    assert!(!proj.scenes.is_empty(), "fixture must have captured scenes");

    // Simulate a legacy v2.2 workspace prior to W2: remove `world/` and `levels/` and write v2.2 manifest.
    let _ = fs::remove_dir_all(ws_root.join("world"));
    let _ = fs::remove_dir_all(ws_root.join("levels"));
    let legacy_manifest = r#"{
  "ngs_workspace_version": "2.2",
  "game_title": "LegacyImportedRom",
  "workspace_template": "existing_game",
  "base_source_rel_path": "base/legacy_source.nes",
  "mapper_id": 0,
  "mirroring_mode": 0,
  "is_chr_ram": false,
  "widescreen_16_9": false,
  "selected_palette": 1,
  "active_scene_idx": 0
}"#;
    fs::write(ws_root.join("project.ngs.json"), legacy_manifest).unwrap();

    let mut reloaded = NgsProject::default();
    load_workspace(&ws_root, &mut reloaded).expect("legacy v2.2 workspace must load cleanly");

    assert!(!reloaded.scenes.is_empty(), "captured scenes preserved as evidence");
    assert_eq!(
        reloaded.world.levels.len(),
        0,
        "legacy loader must NEVER invent LevelDefinitions from CapturedScene"
    );
    assert_eq!(
        reloaded.world.nodes.len(),
        1,
        "legacy workspace without world/ must initialize only the minimal root node"
    );
    validate_world_document(&reloaded.world).unwrap();

    let _ = fs::remove_dir_all(&tmp);
}

/// T13 — Workspace: Guardar sin editar -> ROM base y archivos `.ngscript` conservan su contenido byte-for-byte.
#[test]
fn t13_saving_without_edits_preserves_base_rom_and_ngscript_bytes_identically() {
    let tmp = make_temp_dir("t13");
    let ws_root = tmp.join("Idempotent_Workspace");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Idempotent Game",
        WorkspaceTemplate::SpaceShmup,
        &ws_root,
        &mut proj,
    )
    .unwrap();

    let paths = WorkspacePaths::from_root(&ws_root);
    let base_rom_path = paths.base_dir.join("Idempotent_Game.nes");
    let starter_script_path = paths.scripts_dir.join("main_behavior.ngscript");
    let custom_script_path = paths.scripts_dir.join("CustomGuard.ngscript");
    let custom_script_bytes = b"// Custom English NGScript comment with UTF-8: \xC2\xA1Hola!\r\n// Must stay byte-identical!\n";
    fs::write(&custom_script_path, custom_script_bytes).unwrap();

    let rom_before = fs::read(&base_rom_path).unwrap();
    let starter_before = fs::read(&starter_script_path).unwrap();

    // Check that starter placeholder does not pretend to be executable Spanish code (`W2 #7` / `T67`).
    let starter_str = String::from_utf8_lossy(&starter_before);
    assert!(
        starter_str.contains("PLACEHOLDER"),
        "starter main_behavior.ngscript must be explicitly marked as placeholder until W6"
    );

    // Reopen and re-save without editing ROM or scripts.
    let mut reopened = NgsProject::default();
    load_workspace(&ws_root, &mut reopened).unwrap();
    save_workspace(&reopened, &ws_root).unwrap();

    assert_eq!(fs::read(&base_rom_path).unwrap(), rom_before, "base ROM must be byte-identical");
    assert_eq!(
        fs::read(&starter_script_path).unwrap(),
        starter_before,
        "starter .ngscript must be byte-identical"
    );
    assert_eq!(
        fs::read(&custom_script_path).unwrap(),
        custom_script_bytes,
        "custom .ngscript must be byte-identical"
    );

    let _ = fs::remove_dir_all(&tmp);
}

/// T14 — Workspace: Ruta de script `../../escape` o ruta absoluta -> Rechazo explícito, cero escritura fuera del Workspace.
#[test]
fn t14_path_traversal_script_reference_is_rejected_without_external_writes() {
    let tmp = make_temp_dir("t14");
    let ws_root = tmp.join("SafeRoot_Workspace");
    let outside_sentinel = tmp.join("escape.ngscript");

    let mut proj = NgsProject::default();
    create_workspace_for_new_game(
        "Safe Game",
        WorkspaceTemplate::BlankExtended,
        &ws_root,
        &mut proj,
    )
    .unwrap();

    // 1. Command-level registration of `../../escape.ngscript` must fail immediately.
    let bad_reg = register_script(
        &mut proj.world,
        ScriptDocumentRef {
            id: ScriptId::new("scr_evil"),
            rel_path: "../../escape.ngscript".to_string(),
            handlers: BTreeMap::new(),
        },
    );
    assert!(bad_reg.is_err(), "register_script must reject '../' traversal");

    // 2. Even if injected directly into `proj.world.scripts`, `save_workspace` must refuse to save
    //    and must NOT create any file outside `ws_root`.
    proj.world.scripts.insert(
        ScriptId::new("scr_evil_direct"),
        ScriptDocumentRef {
            id: ScriptId::new("scr_evil_direct"),
            rel_path: "../../escape.ngscript".to_string(),
            handlers: BTreeMap::new(),
        },
    );
    let save_err = save_workspace(&proj, &ws_root)
        .expect_err("save_workspace must reject unsafe script path");
    assert!(
        save_err.to_lowercase().contains("unsafe") || save_err.contains(".."),
        "unexpected error message: {save_err}"
    );
    assert!(
        !outside_sentinel.exists(),
        "no file may ever be written outside the workspace"
    );

    let _ = fs::remove_dir_all(&tmp);
}

/// T15 — Workspace: Manifest truncado o `world.json` truncado -> Error explícito, SIN reemplazar el `NgsProject` válido en memoria.
#[test]
fn t15_truncated_manifest_returns_error_without_clobbering_active_project() {
    let tmp = make_temp_dir("t15");
    let good_ws = tmp.join("Good_Workspace");
    let broken_ws = tmp.join("Broken_Workspace");

    let mut active_project = NgsProject::default();
    create_workspace_for_new_game(
        "Valid Active Project",
        WorkspaceTemplate::PlatformerAction,
        &good_ws,
        &mut active_project,
    )
    .unwrap();
    let title_before = active_project.game_title.clone();
    let world_before = active_project.world.clone();
    let scenes_before = active_project.scenes.len();

    // Create a workspace directory with a truncated/corrupted `project.ngs.json`.
    fs::create_dir_all(&broken_ws).unwrap();
    fs::write(
        broken_ws.join("project.ngs.json"),
        "{\n  \"ngs_workspace_version\": \"4.0\",\n  \"game_title\": \"Truncated",
    )
    .unwrap();

    let err = load_workspace(&broken_ws, &mut active_project)
        .expect_err("truncated project.ngs.json must return explicit error");
    assert!(!err.is_empty());

    // Verify `active_project` in memory was NOT overwritten or reset!
    assert_eq!(active_project.game_title, title_before);
    assert_eq!(active_project.world, world_before);
    assert_eq!(active_project.scenes.len(), scenes_before);
    assert_eq!(active_project.workspace_dir, Some(good_ws));

    let _ = fs::remove_dir_all(&tmp);
}

/// T16 — Workspace: Cargar G7 (escenas, parches de tiles, nombres) y Audio (Rockola replacements) desde proyecto legado.
#[test]
fn t16_legacy_g7_graphics_and_jukebox_audio_survive_workspace_migration() {
    let tmp = make_temp_dir("t16");
    let rom_file = tmp.join("classic_rom.nes");
    fs::write(
        &rom_file,
        synthesize_template_nes_rom(WorkspaceTemplate::PlatformerAction),
    )
    .unwrap();

    let ws_root = tmp.join("LegacyG7Audio_Workspace");
    let mut proj = NgsProject::default();
    create_workspace_from_existing_game(&rom_file, &ws_root, &mut proj).unwrap();

    // Apply a G7 tile patch, custom entity name, and a Rockola audio event replacement.
    let gid = GraphicId::new(GraphicSource::ChrRom, 0, 1);
    let mut orig_tile = [0u8; 16];
    if proj.chr_rom_original.len() >= 32 {
        orig_tile.copy_from_slice(&proj.chr_rom_original[16..32]);
    }
    proj.apply_tile_patch_by_id(gid.clone(), orig_tile, [0xAA; 16]);
    proj.entity_custom_names
        .insert("OAM_00".to_string(), "Bill Rizer".to_string());

    let audio_key = AudioEventKey {
        trigger: AudioTrigger::Subroutine(0x8100),
        command_id: 0x02,
        bank_context: None,
    };
    proj.set_event_replacement(
        audio_key.clone(),
        AudioReplacement {
            event_key: Some(audio_key.clone()),
            track_id: 0x02,
            label: "Jungle Theme Remaster".to_string(),
            external_file_path: "assets/audio/bgm/jungle.mp3".to_string(),
            is_sfx_wav: false,
        },
    );

    save_workspace(&proj, &ws_root).unwrap();

    // Strip `world/` and `levels/` to simulate opening a pre-4.0 G7+Rockola workspace.
    let _ = fs::remove_dir_all(ws_root.join("world"));
    let _ = fs::remove_dir_all(ws_root.join("levels"));

    let mut reloaded = NgsProject::default();
    load_workspace(&ws_root, &mut reloaded).expect("load G7+Audio legacy workspace");

    assert_eq!(reloaded.scenes.len(), proj.scenes.len());
    assert_eq!(
        reloaded.tile_patches.get(&gid).map(|p| p.modified_bytes),
        Some([0xAA; 16])
    );
    assert_eq!(
        reloaded.entity_custom_names.get("OAM_00").map(String::as_str),
        Some("Bill Rizer")
    );
    assert_eq!(
        reloaded
            .audio_event_replacements
            .get(&audio_key)
            .map(|r| r.label.as_str()),
        Some("Jungle Theme Remaster")
    );
    validate_world_document(&reloaded.world).unwrap();

    let _ = fs::remove_dir_all(&tmp);
}
