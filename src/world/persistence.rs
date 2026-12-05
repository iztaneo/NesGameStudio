use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use crate::levels::{
    LayerDefinition, LayerKind, LevelBounds, LevelDefinition, LevelGraphicTile, LevelTopology,
    SpawnPoint,
};
use crate::workspace::{ sanitize_slug, WorkspaceTemplate };
use crate::world::commands::{attach_level, create_node, register_level, set_node_gameplay_override};
use crate::world::ids::{
    BindingId, FlagId, GameplayProfileId, GraphicAssetId, LevelId, NodeId, ProjectId, ScriptId,
    SpawnId, StableIdAllocator, TransitionId,
};
use crate::world::model::{
    FlagDefinition, GameplayProfile, NodeKind, ScriptBinding, ScriptDocumentRef, WorldDocument,
    WorldGraphLayout, WorldLimits, WorldNode, WorldTransition, WORLD_SCHEMA_VERSION,
};
use crate::world::validation::{validate_safe_script_rel_path, validate_world_document};

/// On-disk DTO for `world/world.json`.
/// `levels` are stored individually in `levels/<LevelId>.json` (`§8`), and `view_layout`
/// is stored separately in `world/graph_layout.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct WorldManifestDto {
    schema_version: u32,
    project_id: ProjectId,
    root_node: NodeId,
    default_gameplay_profile: GameplayProfileId,
    nodes: BTreeMap<NodeId, WorldNode>,
    transitions: BTreeMap<TransitionId, WorldTransition>,
    profiles: BTreeMap<GameplayProfileId, GameplayProfile>,
    #[serde(default)]
    graphic_tiles: BTreeMap<GraphicAssetId, LevelGraphicTile>,
    level_ids: Vec<LevelId>,
    scripts: BTreeMap<ScriptId, ScriptDocumentRef>,
    bindings: BTreeMap<BindingId, ScriptBinding>,
    flags: BTreeMap<FlagId, FlagDefinition>,
    #[serde(default)]
    limits: WorldLimits,
    #[serde(default)]
    id_allocator: StableIdAllocator,
}

/// Writes `bytes` to a sibling temporary file, flushes to OS/disk, and renames over `target_path`
/// so partial writes never truncate an existing valid file (`W2 #3`, `T15`).
pub fn atomic_write_bytes(target_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target_path
        .parent()
        .ok_or_else(|| format!("Invalid target path '{}': no parent directory", target_path.display()))?;
    fs::create_dir_all(parent).map_err(|e| {
        format!(
            "Failed to create parent directory '{}': {}",
            parent.display(),
            e
        )
    })?;

    let file_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ngs_ target");
    let tmp_path = parent.join(format!(".{}.ngs_tmp_{}", file_name, std::process::id()));

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed writing temporary file '{}': {}",
            tmp_path.display(),
            e
        ));
    }

    if let Err(rename_err) = fs::rename(&tmp_path, target_path) {
        // On some Windows configurations rename over an existing read/write destination may require replacement;
        // fallback only after `tmp_path` is completely written and synced.
        if target_path.exists() {
            let _ = fs::remove_file(target_path);
        }
        if let Err(second_err) = fs::rename(&tmp_path, target_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "Failed committing atomic write to '{}' ({}; {}): original may require check",
                target_path.display(),
                rename_err,
                second_err
            ));
        }
    }

    Ok(())
}

/// Validates all invariants (including safe relative script paths `T14`) BEFORE writing
/// `world/world.json`, `world/graph_layout.json`, and `levels/<LevelId>.json`.
pub fn save_world_to_workspace(world: &WorldDocument, workspace_root: &Path) -> Result<(), String> {
    // 1. Explicit pre-check on script paths so `T14` reports a crystal-clear unsafe path message
    //    and never touches anything outside `workspace_root`.
    for script in world.scripts.values() {
        if let Err(reason) = validate_safe_script_rel_path(&script.rel_path) {
            return Err(format!(
                "Unsafe script path '{}' in ScriptId '{}': {}",
                script.rel_path, script.id, reason
            ));
        }
    }

    // 2. Full structural & referential validation before touching disk.
    if let Err(diags) = validate_world_document(world) {
        let joined: Vec<String> = diags.into_iter().map(|d| d.message).collect();
        return Err(format!(
            "Cannot save invalid WorldDocument: {}",
            joined.join("; ")
        ));
    }

    let world_dir = workspace_root.join("world");
    let levels_dir = workspace_root.join("levels");
    fs::create_dir_all(&world_dir)
        .map_err(|e| format!("Failed creating '{}': {}", world_dir.display(), e))?;
    fs::create_dir_all(&levels_dir)
        .map_err(|e| format!("Failed creating '{}': {}", levels_dir.display(), e))?;

    // 3. Persist each LevelDefinition into `levels/<LevelId>.json` first.
    let mut level_ids = Vec::with_capacity(world.levels.len());
    for (lid, level_def) in &world.levels {
        if !lid.is_valid_format() {
            return Err(format!("Unsafe or invalid LevelId '{}'", lid));
        }
        let level_json = serde_json::to_vec_pretty(level_def)
            .map_err(|e| format!("Failed serializing level '{}': {}", lid, e))?;
        let level_path = levels_dir.join(format!("{}.json", lid.as_str()));
        atomic_write_bytes(&level_path, &level_json)?;
        level_ids.push(lid.clone());
    }

    // 4. Persist visual layout separately into `world/graph_layout.json`.
    let layout_json = serde_json::to_vec_pretty(&world.view_layout)
        .map_err(|e| format!("Failed serializing graph_layout.json: {}", e))?;
    atomic_write_bytes(&world_dir.join("graph_layout.json"), &layout_json)?;

    // 5. Persist `world/world.json`.
    let dto = WorldManifestDto {
        schema_version: world.schema_version,
        project_id: world.project_id.clone(),
        root_node: world.root_node.clone(),
        default_gameplay_profile: world.default_gameplay_profile.clone(),
        nodes: world.nodes.clone(),
        transitions: world.transitions.clone(),
        profiles: world.profiles.clone(),
        graphic_tiles: world.graphic_tiles.clone(),
        level_ids,
        scripts: world.scripts.clone(),
        bindings: world.bindings.clone(),
        flags: world.flags.clone(),
        limits: world.limits,
        id_allocator: world.id_allocator.clone(),
    };
    let world_json = serde_json::to_vec_pretty(&dto)
        .map_err(|e| format!("Failed serializing world/world.json: {}", e))?;
    atomic_write_bytes(&world_dir.join("world.json"), &world_json)?;

    Ok(())
}

/// Loads `WorldDocument` from `world/world.json`, `world/graph_layout.json`, and `levels/<LevelId>.json`.
/// Returns `Ok(None)` when opening a legacy pre-4.0 workspace that has no `world/world.json` (`T12`, `T16`).
pub fn load_world_from_workspace(workspace_root: &Path) -> Result<Option<WorldDocument>, String> {
    let world_dir = workspace_root.join("world");
    let world_json_path = world_dir.join("world.json");
    if !world_json_path.exists() {
        return Ok(None);
    }

    let raw_world = fs::read_to_string(&world_json_path).map_err(|e| {
        format!(
            "Failed reading '{}': {}",
            world_json_path.display(),
            e
        )
    })?;
    let dto: WorldManifestDto = serde_json::from_str(&raw_world).map_err(|e| {
        format!(
            "Corrupted or truncated '{}': {}",
            world_json_path.display(),
            e
        )
    })?;

    if dto.schema_version == 0 || dto.schema_version > WORLD_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported world.json schema_version {} (supported: 1..={})",
            dto.schema_version, WORLD_SCHEMA_VERSION
        ));
    }

    for script in dto.scripts.values() {
        if let Err(reason) = validate_safe_script_rel_path(&script.rel_path) {
            return Err(format!(
                "Unsafe script path '{}' in '{}': {}",
                script.rel_path, script.id, reason
            ));
        }
    }

    let layout_path = world_dir.join("graph_layout.json");
    let view_layout = if layout_path.exists() {
        let raw_layout = fs::read_to_string(&layout_path).map_err(|e| {
            format!("Failed reading '{}': {}", layout_path.display(), e)
        })?;
        serde_json::from_str::<WorldGraphLayout>(&raw_layout).map_err(|e| {
            format!(
                "Corrupted or truncated '{}': {}",
                layout_path.display(),
                e
            )
        })?
    } else {
        WorldGraphLayout::default()
    };

    let levels_dir = workspace_root.join("levels");
    let mut levels = BTreeMap::new();
    for lid in &dto.level_ids {
        if !lid.is_valid_format() {
            return Err(format!("Invalid LevelId '{}' in world.json", lid));
        }
        let lv_path = levels_dir.join(format!("{}.json", lid.as_str()));
        let raw_lv = fs::read_to_string(&lv_path).map_err(|e| {
            format!(
                "Missing or unreadable level file '{}': {}",
                lv_path.display(),
                e
            )
        })?;
        let lv_def: LevelDefinition = serde_json::from_str(&raw_lv).map_err(|e| {
            format!("Corrupted level file '{}': {}", lv_path.display(), e)
        })?;
        if &lv_def.id != lid {
            return Err(format!(
                "Level ID mismatch in '{}': expected '{}', found '{}'",
                lv_path.display(),
                lid,
                lv_def.id
            ));
        }
        levels.insert(lid.clone(), lv_def);
    }

    let doc = WorldDocument {
        schema_version: dto.schema_version,
        project_id: dto.project_id,
        root_node: dto.root_node,
        default_gameplay_profile: dto.default_gameplay_profile,
        nodes: dto.nodes,
        transitions: dto.transitions,
        profiles: dto.profiles,
        graphic_tiles: dto.graphic_tiles,
        levels,
        scripts: dto.scripts,
        bindings: dto.bindings,
        flags: dto.flags,
        view_layout,
        limits: dto.limits,
        id_allocator: dto.id_allocator,
    };

    if let Err(diags) = validate_world_document(&doc) {
        let joined: Vec<String> = diags.into_iter().map(|d| d.message).collect();
        return Err(format!(
            "Loaded WorldDocument failed validation: {}",
            joined.join("; ")
        ));
    }

    Ok(Some(doc))
}

/// Builds the minimal valid starter `WorldDocument` for a newly authored game (`W2 #7`).
/// Uses `template` strictly as an initial `GameplayProfile` preset (other profiles remain available for hybrid levels).
pub fn build_starter_new_game_world(game_title: &str, template: WorkspaceTemplate) -> WorldDocument {
    let slug = sanitize_slug(game_title);
    let mut doc = WorldDocument::new_minimal(format!("prj_{}", slug), game_title);
    let root = doc.root_node.clone();

    let (starter_profile, topology) = match template {
        WorkspaceTemplate::PlatformerAction => ("gp_side_scroll", LevelTopology::ContinuousMap),
        WorkspaceTemplate::TopDownAdventure => ("gp_top_down", LevelTopology::OverworldMap),
        WorkspaceTemplate::SpaceShmup => ("gp_auto_shooter", LevelTopology::ContinuousMap),
        WorkspaceTemplate::BlankExtended => ("gp_side_scroll", LevelTopology::ContinuousMap),
    };

    let w_main = create_node(
        &mut doc,
        NodeId::new("w_main"),
        root,
        NodeKind::World,
        "World 1",
    )
    .expect("starter world node");
    set_node_gameplay_override(
        &mut doc,
        &w_main,
        Some(GameplayProfileId::new(starter_profile)),
    )
    .expect("starter world profile");

    let n_stage = create_node(
        &mut doc,
        NodeId::new("nd_stage_01"),
        w_main,
        NodeKind::Level,
        "Stage 01",
    )
    .expect("starter level node");

    let mut lv = LevelDefinition::new(
        "LV_STAGE_01",
        "Stage 01",
        topology,
        starter_profile,
        LevelBounds::new(32, 30, 8, 8),
    );
    lv.layers.push(LayerDefinition::new(
        "lyr_bg",
        "Background",
        LayerKind::Background,
        0,
    ));
    lv.layers.push(LayerDefinition::new(
        "lyr_col",
        "Collision",
        LayerKind::Collision,
        10,
    ));
    lv.spawns.insert(
        SpawnId::new("sp_start"),
        SpawnPoint {
            id: SpawnId::new("sp_start"),
            display_name: "Player Start".to_string(),
            x_px: 64.0,
            y_px: 160.0,
        },
    );

    register_level(&mut doc, lv).expect("register starter level");
    attach_level(&mut doc, &n_stage, LevelId::new("LV_STAGE_01")).expect("attach starter level");

    doc
}
