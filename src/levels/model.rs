use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

use crate::world::ids::{
    GameplayProfileId, GraphicAssetId, LayerId, LevelId, MetatileId, ObjectId, PortId,
    ScriptId, SpawnId, TilesetId,
};
use crate::world::model::ScriptBinding;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LevelTopology {
    ContinuousMap,
    RoomGrid,
    OverworldMap,
    Custom,
}

/// Dimensions of a `LevelDefinition` in logical cells and pixel tile size.
/// Not constrained to a single 256x240 NES viewport (`T21`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelBounds {
    pub width_cells: u32,
    pub height_cells: u32,
    pub cell_width_px: u16,
    pub cell_height_px: u16,
}

impl LevelBounds {
    pub fn new(width_cells: u32, height_cells: u32, cell_width_px: u16, cell_height_px: u16) -> Self {
        Self {
            width_cells,
            height_cells,
            cell_width_px,
            cell_height_px,
        }
    }

    pub fn pixel_width(&self) -> u64 {
        u64::from(self.width_cells) * u64::from(self.cell_width_px)
    }

    pub fn pixel_height(&self) -> u64 {
        u64::from(self.height_cells) * u64::from(self.cell_height_px)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TilesetRef {
    pub id: TilesetId,
    pub display_name: String,
    pub tile_assets: Vec<GraphicAssetId>,
}

/// Shared graphic tile definition referenced by `GraphicAssetId` (`T22`, `T23`, `W4 #7`).
/// Stored once in `WorldDocument.graphic_tiles`; `MapCell` holds only the ID reference, never a copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelGraphicTile {
    pub id: GraphicAssetId,
    pub display_name: String,
    /// 8x8 2bpp pattern (16 bytes) for classic/standard tile rendering.
    pub pixels_2bpp: [u8; 16],
    pub palette_index: u8,
    /// Optional HD RGBA override (`Extended` capability; triggers target warning on 8-bit targets `W4 #7`).
    #[serde(default)]
    pub is_hd_extended: bool,
    #[serde(default)]
    pub hd_width: u16,
    #[serde(default)]
    pub hd_height: u16,
    #[serde(default)]
    pub hd_rgba: Vec<u32>,
}

impl LevelGraphicTile {
    pub fn new_2bpp(
        id: impl Into<GraphicAssetId>,
        display_name: impl Into<String>,
        pixels_2bpp: [u8; 16],
        palette_index: u8,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            pixels_2bpp,
            palette_index,
            is_hd_extended: false,
            hd_width: 8,
            hd_height: 8,
            hd_rgba: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileSubRef {
    pub asset_id: GraphicAssetId,
    pub flip_h: bool,
    pub flip_v: bool,
    pub palette_slot: u8,
}

/// Explicit metatile composition. Tiles do NOT need to be contiguous in VRAM/CHR (`T25`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetatileDefinition {
    pub id: MetatileId,
    pub display_name: String,
    pub grid_width: u8,
    pub grid_height: u8,
    pub sub_tiles: Vec<TileSubRef>,
    pub default_collision: CellCollisionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellCollisionKind {
    Empty,
    Solid,
    OneWayUp,
    Ladder,
    Hazard,
    Water,
    TriggerOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellGraphicRef {
    Empty,
    Tile(GraphicAssetId),
    Metatile(MetatileId),
}

/// Reference stored at `(x, y)` inside a `LayerDefinition`.
/// Never copies raw bitmap bytes; painting a cell changes only that cell instance (`T22`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapCell {
    pub graphic: CellGraphicRef,
    pub collision: CellCollisionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerKind {
    Background,
    Collision,
    Foreground,
    Decor,
    Gameplay,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerDefinition {
    pub id: LayerId,
    pub display_name: String,
    pub kind: LayerKind,
    pub z_order: i16,
    pub parallax_x: f32,
    pub parallax_y: f32,
    pub visible: bool,
    /// Sparse cell storage indexed by `(cell_x, cell_y)` to avoid allocating huge empty matrices.
    #[serde(with = "sparse_cells_serde")]
    pub cells: BTreeMap<(u32, u32), MapCell>,
}

mod sparse_cells_serde {
    use super::*;

    #[derive(Serialize, Deserialize)]
    struct CellEntry {
        x: u32,
        y: u32,
        cell: MapCell,
    }

    pub fn serialize<S>(
        cells: &BTreeMap<(u32, u32), MapCell>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<CellEntry> = cells
            .iter()
            .map(|(&(x, y), cell)| CellEntry {
                x,
                y,
                cell: cell.clone(),
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<BTreeMap<(u32, u32), MapCell>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<CellEntry>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            map.insert((entry.x, entry.y), entry.cell);
        }
        Ok(map)
    }
}

impl LayerDefinition {
    pub fn new(id: impl Into<LayerId>, display_name: impl Into<String>, kind: LayerKind, z_order: i16) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            kind,
            z_order,
            parallax_x: 1.0,
            parallax_y: 1.0,
            visible: true,
            cells: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnPoint {
    pub id: SpawnId,
    pub display_name: String,
    pub x_px: f32,
    pub y_px: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 16.0,
            height: 16.0,
        }
    }
}

/// Generic, game-agnostic component vocabulary (`W1` / `W5`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ComponentData {
    Renderer {
        asset: GraphicAssetId,
        visible: bool,
    },
    Collider {
        solid: bool,
        offset_x: f32,
        offset_y: f32,
        width: f32,
        height: f32,
    },
    Movement {
        max_speed_x: f32,
        max_speed_y: f32,
        gravity_scale: f32,
    },
    PlayerController {
        player_index: u8,
        jump_impulse: f32,
    },
    Health {
        current: i32,
        max: i32,
    },
    TriggerRegion {
        width: f32,
        height: f32,
        repeatable: bool,
    },
    Portal {
        port_id: PortId,
    },
    Npc {
        dialogue_key: Option<String>,
    },
    Projectile {
        damage: i32,
        lifetime_frames: u32,
        tag: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedObject {
    pub id: ObjectId,
    pub display_name: String,
    pub asset: Option<GraphicAssetId>,
    pub transform: Transform2D,
    pub tag: Option<String>,
    pub components: Vec<ComponentData>,
    pub script_bindings: Vec<ScriptBinding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LevelDefinition {
    pub id: LevelId,
    pub display_name: String,
    pub topology: LevelTopology,
    pub gameplay_profile: GameplayProfileId,
    pub bounds: LevelBounds,
    pub tilesets: BTreeMap<TilesetId, TilesetRef>,
    pub metatiles: BTreeMap<MetatileId, MetatileDefinition>,
    pub layers: Vec<LayerDefinition>,
    pub objects: BTreeMap<ObjectId, PlacedObject>,
    pub spawns: BTreeMap<SpawnId, SpawnPoint>,
    pub referenced_scripts: Vec<ScriptId>,
}

impl LevelDefinition {
    pub fn new(
        id: impl Into<LevelId>,
        display_name: impl Into<String>,
        topology: LevelTopology,
        gameplay_profile: impl Into<GameplayProfileId>,
        bounds: LevelBounds,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            topology,
            gameplay_profile: gameplay_profile.into(),
            bounds,
            tilesets: BTreeMap::new(),
            metatiles: BTreeMap::new(),
            layers: Vec::new(),
            objects: BTreeMap::new(),
            spawns: BTreeMap::new(),
            referenced_scripts: Vec::new(),
        }
    }
}
