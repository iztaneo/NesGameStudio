use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::levels::{LevelDefinition, LevelGraphicTile, SpawnPoint};
use crate::world::ids::{
    BindingId, FlagId, GameplayProfileId, GraphicAssetId, HandlerId, LevelId, NodeId, ObjectId,
    PortId, ProjectId, ScriptId, SpawnId, StableIdAllocator, TransitionId,
};

pub const WORLD_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeKind {
    Root,
    World,
    Region,
    Level,
    Room,
    Section,
    Minigame,
    Cutscene,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProvenanceKind {
    Authored,
    Observed,
    Inferred,
    UserConfirmed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceEvidence {
    pub kind: ProvenanceKind,
    pub scene_indices: Vec<usize>,
    pub method: Option<String>,
    pub confidence: f32,
}

impl SourceEvidence {
    pub fn authored() -> Self {
        Self {
            kind: ProvenanceKind::Authored,
            scene_indices: Vec::new(),
            method: None,
            confidence: 1.0,
        }
    }

    pub fn unknown() -> Self {
        Self {
            kind: ProvenanceKind::Unknown,
            scene_indices: Vec::new(),
            method: None,
            confidence: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraMode {
    SideScroll,
    TopDown,
    StaticRoom,
    AutoScroll,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlAxes {
    HorizontalWithJump,
    FourWayTopDown,
    EightWayFree,
    AutoScrollShip,
    MenuOrCutscene,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PhysicsModel {
    PlatformerGravity { gravity: f32, friction: f32 },
    TopDownPlanar { friction: f32 },
    ZeroGravityShooter,
    None,
}

/// Composable gameplay systems (`T08`, `T09`) — never tied to a commercial ROM title.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameplayProfile {
    pub id: GameplayProfileId,
    pub display_name: String,
    pub camera: CameraMode,
    pub controls: ControlAxes,
    pub physics: PhysicsModel,
    pub allow_combat: bool,
    pub allow_dialogue: bool,
    pub allow_inventory: bool,
    pub allow_projectiles: bool,
}

impl GameplayProfile {
    pub fn preset_side_scrolling(id: impl Into<GameplayProfileId>) -> Self {
        Self {
            id: id.into(),
            display_name: "Side-Scrolling Action".to_string(),
            camera: CameraMode::SideScroll,
            controls: ControlAxes::HorizontalWithJump,
            physics: PhysicsModel::PlatformerGravity {
                gravity: 0.45,
                friction: 0.85,
            },
            allow_combat: true,
            allow_dialogue: false,
            allow_inventory: true,
            allow_projectiles: true,
        }
    }

    pub fn preset_top_down(id: impl Into<GameplayProfileId>) -> Self {
        Self {
            id: id.into(),
            display_name: "Top-Down Adventure".to_string(),
            camera: CameraMode::TopDown,
            controls: ControlAxes::FourWayTopDown,
            physics: PhysicsModel::TopDownPlanar { friction: 0.80 },
            allow_combat: true,
            allow_dialogue: true,
            allow_inventory: true,
            allow_projectiles: true,
        }
    }

    pub fn preset_static_room(id: impl Into<GameplayProfileId>) -> Self {
        Self {
            id: id.into(),
            display_name: "Static Room".to_string(),
            camera: CameraMode::StaticRoom,
            controls: ControlAxes::FourWayTopDown,
            physics: PhysicsModel::TopDownPlanar { friction: 0.85 },
            allow_combat: true,
            allow_dialogue: true,
            allow_inventory: true,
            allow_projectiles: false,
        }
    }

    pub fn preset_auto_scroll_shooter(id: impl Into<GameplayProfileId>) -> Self {
        Self {
            id: id.into(),
            display_name: "Auto-Scroll Shooter".to_string(),
            camera: CameraMode::AutoScroll,
            controls: ControlAxes::AutoScrollShip,
            physics: PhysicsModel::ZeroGravityShooter,
            allow_combat: true,
            allow_dialogue: false,
            allow_inventory: false,
            allow_projectiles: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortDefinition {
    pub id: PortId,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldNode {
    pub id: NodeId,
    /// Containment parent only (`None` exclusively for `root_node`); cycles are illegal (`T03`).
    pub parent_id: Option<NodeId>,
    pub kind: NodeKind,
    pub display_name: String,
    pub level_id: Option<LevelId>,
    pub gameplay_override: Option<GameplayProfileId>,
    pub ports: BTreeMap<PortId, PortDefinition>,
    /// Optional node-local spawns (used when a node such as a Cutscene/Room defines spawns directly
    /// in addition to or before attaching a `LevelDefinition`).
    pub spawns: BTreeMap<SpawnId, SpawnPoint>,
    pub source: SourceEvidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivationKind {
    Touch,
    Interact,
    AutoOnComplete,
    ScriptTriggered,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionGuard {
    Always,
    ScriptHandler {
        script: ScriptId,
        handler: HandlerId,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldTransition {
    pub id: TransitionId,
    pub from_node: NodeId,
    pub from_port: PortId,
    pub to_node: NodeId,
    pub to_spawn: SpawnId,
    pub activation: ActivationKind,
    pub guard: TransitionGuard,
    pub source: SourceEvidence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerRef {
    Game,
    Node(NodeId),
    Level(LevelId),
    Object { level_id: LevelId, object_id: ObjectId },
    Transition(TransitionId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptEvent {
    OnSpawn,
    OnUpdate,
    OnCollision,
    OnEnter,
    OnExit,
    OnInteract,
    OnRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptValueType {
    Void,
    Bool,
    Int,
    Float,
    String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptHandlerSig {
    pub id: HandlerId,
    pub event: ScriptEvent,
    pub return_type: ScriptValueType,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDocumentRef {
    pub id: ScriptId,
    pub rel_path: String,
    pub handlers: BTreeMap<HandlerId, ScriptHandlerSig>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptBinding {
    pub id: BindingId,
    pub owner: OwnerRef,
    pub event: ScriptEvent,
    pub script: ScriptId,
    pub handler: HandlerId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagDefinition {
    pub id: FlagId,
    pub display_name: String,
    pub default_value: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodeVisualPos {
    pub x: f32,
    pub y: f32,
}

/// Visual layout of nodes in World Studio (`W3`); never affects game semantics (`T18`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldGraphLayout {
    pub node_positions: BTreeMap<NodeId, NodeVisualPos>,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldLimits {
    pub max_level_cells_per_axis: u32,
    pub max_total_populated_cells_per_layer: usize,
}

impl Default for WorldLimits {
    fn default() -> Self {
        Self {
            max_level_cells_per_axis: 16_384,
            max_total_populated_cells_per_layer: 262_144,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldDocument {
    pub schema_version: u32,
    pub project_id: ProjectId,
    pub root_node: NodeId,
    pub default_gameplay_profile: GameplayProfileId,
    pub nodes: BTreeMap<NodeId, WorldNode>,
    pub transitions: BTreeMap<TransitionId, WorldTransition>,
    pub profiles: BTreeMap<GameplayProfileId, GameplayProfile>,
    #[serde(default)]
    pub graphic_tiles: BTreeMap<GraphicAssetId, LevelGraphicTile>,
    pub levels: BTreeMap<LevelId, LevelDefinition>,
    pub scripts: BTreeMap<ScriptId, ScriptDocumentRef>,
    pub bindings: BTreeMap<BindingId, ScriptBinding>,
    pub flags: BTreeMap<FlagId, FlagDefinition>,
    pub view_layout: WorldGraphLayout,
    pub limits: WorldLimits,
    pub id_allocator: StableIdAllocator,
}

impl Default for WorldDocument {
    fn default() -> Self {
        Self::new_minimal("prj_default", "Game Root")
    }
}

impl WorldDocument {
    pub fn new_minimal(project_id: impl Into<ProjectId>, root_title: impl Into<String>) -> Self {
        let root_id = NodeId::new("root");
        let default_side = GameplayProfile::preset_side_scrolling("gp_side_scroll");
        let default_top = GameplayProfile::preset_top_down("gp_top_down");
        let default_room = GameplayProfile::preset_static_room("gp_static_room");
        let default_shooter = GameplayProfile::preset_auto_scroll_shooter("gp_auto_shooter");

        let default_gp_id = default_side.id.clone();
        let mut profiles = BTreeMap::new();
        profiles.insert(default_side.id.clone(), default_side);
        profiles.insert(default_top.id.clone(), default_top);
        profiles.insert(default_room.id.clone(), default_room);
        profiles.insert(default_shooter.id.clone(), default_shooter);

        let root_node_val = WorldNode {
            id: root_id.clone(),
            parent_id: None,
            kind: NodeKind::Root,
            display_name: root_title.into(),
            level_id: None,
            gameplay_override: Some(default_gp_id.clone()),
            ports: BTreeMap::new(),
            spawns: BTreeMap::new(),
            source: SourceEvidence::authored(),
        };

        let mut nodes = BTreeMap::new();
        nodes.insert(root_id.clone(), root_node_val);

        Self {
            schema_version: WORLD_SCHEMA_VERSION,
            project_id: project_id.into(),
            root_node: root_id,
            default_gameplay_profile: default_gp_id,
            nodes,
            transitions: BTreeMap::new(),
            profiles,
            graphic_tiles: BTreeMap::new(),
            levels: BTreeMap::new(),
            scripts: BTreeMap::new(),
            bindings: BTreeMap::new(),
            flags: BTreeMap::new(),
            view_layout: WorldGraphLayout {
                node_positions: BTreeMap::new(),
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
            },
            limits: WorldLimits::default(),
            id_allocator: StableIdAllocator::new(1),
        }
    }

    /// Deterministically resolves the effective `GameplayProfileId` of `node_id` (`T09`):
    /// 1. `node.gameplay_override` if set on the node itself;
    /// 2. If the node has an attached `LevelDefinition` and no explicit `gameplay_override`, wait:
    ///    walking `Section -> Level -> Region -> World -> Root`: at each ancestor, `gameplay_override`
    ///    wins; if `node` itself attaches a `LevelDefinition`, its `level.gameplay_profile` acts after
    ///    the node's own `gameplay_override`, before climbing to parent nodes; finally falls back to
    ///    `document.default_gameplay_profile`.
    pub fn resolve_effective_gameplay_profile(&self, node_id: &NodeId) -> Option<GameplayProfileId> {
        let start = self.nodes.get(node_id)?;
        if let Some(override_id) = &start.gameplay_override {
            return Some(override_id.clone());
        }
        if let Some(lv_id) = &start.level_id {
            if let Some(lv) = self.levels.get(lv_id) {
                return Some(lv.gameplay_profile.clone());
            }
        }

        let mut visited = std::collections::BTreeSet::new();
        visited.insert(node_id.clone());
        let mut cursor = start.parent_id.clone();
        while let Some(pid) = cursor {
            if !visited.insert(pid.clone()) {
                break; // Guard against malformed cyclic graphs prior to validation.
            }
            let parent = self.nodes.get(&pid)?;
            if let Some(override_id) = &parent.gameplay_override {
                return Some(override_id.clone());
            }
            if let Some(lv_id) = &parent.level_id {
                if let Some(lv) = self.levels.get(lv_id) {
                    return Some(lv.gameplay_profile.clone());
                }
            }
            cursor = parent.parent_id.clone();
        }

        Some(self.default_gameplay_profile.clone())
    }

    /// Checks whether `node_id` exposes `spawn_id` either on its attached `LevelDefinition`
    /// or in its direct node `spawns` map.
    pub fn node_has_spawn(&self, node_id: &NodeId, spawn_id: &SpawnId) -> bool {
        let Some(node) = self.nodes.get(node_id) else {
            return false;
        };
        if node.spawns.contains_key(spawn_id) {
            return true;
        }
        if let Some(level_id) = &node.level_id {
            if let Some(level) = self.levels.get(level_id) {
                if level.spawns.contains_key(spawn_id) {
                    return true;
                }
            }
        }
        false
    }
}
