use crate::editors::object_actions::ObjectInspectorState;
use crate::graphics::AutoMemoryMapper;
use crate::levels::{
    CellCollisionKind, CellGraphicRef, LayerDefinition, LayerKind, LevelBounds, LevelGraphicTile,
    MapCell, MetatileDefinition,
};
use crate::world::ids::{GraphicAssetId, LayerId, LevelId, MetatileId, NodeId};
use crate::world::model::WorldDocument;
use crate::world::validation::validate_world_document;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelBrushTool {
    /// Writes a `MapCell` reference at `(x, y)` without touching shared tile definitions (`T22`).
    PaintInstance,
    /// Removes the `MapCell` at `(x, y)`.
    EraseCell,
    /// Updates only the collision flag at `(x, y)`.
    PaintCollision,
    /// Selects a rectangular region `(x0, y0)..=(x1, y1)` for copy/paste (`W4 #3`).
    RectSelect,
    /// Edits the shared `LevelGraphicTile` definition in `world.graphic_tiles` (`T23`).
    EditSharedAsset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelSidebarTab {
    LayersAndTiles,
    ObjectsAndScripts,
    BindingAndSettings,
    CellAndAsset8x8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellDelta {
    pub layer_id: LayerId,
    pub x: u32,
    pub y: u32,
    pub before: Option<MapCell>,
    pub after: Option<MapCell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelEditBatch {
    pub level_id: LevelId,
    pub description: String,
    pub deltas: Vec<CellDelta>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellClipboard {
    pub width: u32,
    pub height: u32,
    pub entries: Vec<(u32, u32, MapCell)>,
}

/// UI and command-history state for `Level Studio` (`W4`).
pub struct LevelEditorState {
    pub bound_node_id: Option<NodeId>,
    pub active_level_id: Option<LevelId>,
    pub active_layer_id: Option<LayerId>,
    pub sidebar_tab: LevelSidebarTab,
    pub object_inspector: ObjectInspectorState,
    pub attach_existing_level_choice: String,
    pub selected_cell_coords: Option<(u32, u32)>,
    pub tool: LevelBrushTool,
    pub active_graphic_brush: CellGraphicRef,
    pub active_collision_brush: CellCollisionKind,
    pub selected_shared_tile: Option<GraphicAssetId>,
    pub paint_color_idx: u8,
    pub snap_px: u16,
    pub zoom: f32,
    pub camera_pan_x: f32,
    pub camera_pan_y: f32,
    pub show_grid: bool,
    pub show_collision_overlay: bool,
    pub show_nes_viewport_guide: bool,
    pub constrain_classic_8bit_target_preview: bool,
    pub rect_drag_anchor: Option<(u32, u32)>,
    pub rect_selection: Option<(u32, u32, u32, u32)>,
    pub clipboard: Option<CellClipboard>,
    pub undo_stack: Vec<LevelEditBatch>,
    pub redo_stack: Vec<LevelEditBatch>,
    pub new_layer_name: String,
    pub new_layer_kind: LayerKind,
    pub new_tile_id: String,
    pub new_tile_name: String,
    pub duplicate_tile_id: String,
    pub new_mt_id: String,
    pub new_mt_name: String,
    pub new_mt_slots: [String; 4],
    pub new_mt_flips_h: [bool; 4],
    pub new_mt_flips_v: [bool; 4],
    pub resize_w_cells: u32,
    pub resize_h_cells: u32,
    pub last_diagnostic: Option<String>,
    pub last_info_banner: Option<String>,
    pub request_switch_to_world_studio: bool,
    pub request_switch_to_asset_studio: bool,
}

impl Default for LevelEditorState {
    fn default() -> Self {
        Self {
            bound_node_id: None,
            active_level_id: None,
            active_layer_id: None,
            sidebar_tab: LevelSidebarTab::LayersAndTiles,
            object_inspector: ObjectInspectorState::default(),
            attach_existing_level_choice: String::new(),
            selected_cell_coords: None,
            tool: LevelBrushTool::PaintInstance,
            active_graphic_brush: CellGraphicRef::Empty,
            active_collision_brush: CellCollisionKind::Solid,
            selected_shared_tile: None,
            paint_color_idx: 1,
            snap_px: 8,
            zoom: 2.2,
            camera_pan_x: 16.0,
            camera_pan_y: 16.0,
            show_grid: true,
            show_collision_overlay: true,
            show_nes_viewport_guide: true,
            constrain_classic_8bit_target_preview: false,
            rect_drag_anchor: None,
            rect_selection: None,
            clipboard: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            new_layer_name: "Foreground".to_string(),
            new_layer_kind: LayerKind::Foreground,
            new_tile_id: "ga_tile_01".to_string(),
            new_tile_name: "Custom Tile".to_string(),
            duplicate_tile_id: "ga_tile_unique".to_string(),
            new_mt_id: "mt_block_01".to_string(),
            new_mt_name: "Block 2x2".to_string(),
            new_mt_slots: [
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            new_mt_flips_h: [false; 4],
            new_mt_flips_v: [false; 4],
            resize_w_cells: 64,
            resize_h_cells: 30,
            last_diagnostic: None,
            last_info_banner: None,
            request_switch_to_world_studio: false,
            request_switch_to_asset_studio: false,
        }
    }
}

impl LevelEditorState {
    pub fn ensure_active_level_selected(&mut self, world: &WorldDocument) {
        // If bound to a specific WorldNode that currently has NO `level_id`, keep `active_level_id = None`
        // so Level Studio displays the explicit Node <-> Level Binding screen for that node!
        if let Some(nid) = &self.bound_node_id {
            if let Some(node) = world.nodes.get(nid) {
                if let Some(lv_id) = &node.level_id {
                    if self.active_level_id.as_ref() != Some(lv_id) {
                        self.open_level(world, lv_id.clone());
                    }
                } else {
                    self.active_level_id = None;
                }
            }
        } else {
            let valid_current = self
                .active_level_id
                .as_ref()
                .map(|id| world.levels.contains_key(id))
                .unwrap_or(false);
            if !valid_current {
                if let Some(first_id) = world.levels.keys().next().cloned() {
                    self.open_level(world, first_id);
                }
            }
        }

        if self.selected_shared_tile.is_none() {
            if let Some(first_tile) = world.graphic_tiles.keys().next().cloned() {
                self.selected_shared_tile = Some(first_tile.clone());
                if self.active_graphic_brush == CellGraphicRef::Empty {
                    self.active_graphic_brush = CellGraphicRef::Tile(first_tile);
                }
            }
        }
    }

    /// Synchronizes `Level Studio` with a `WorldNode` clicked in the Node Viewer window:
    /// opens its attached `LevelId` immediately, or shows the Node <-> Level Binding panel if unlinked.
    pub fn sync_with_selected_world_node(&mut self, world: &WorldDocument, node_id: NodeId) {
        self.bound_node_id = Some(node_id.clone());
        if let Some(lv_id) = world.nodes.get(&node_id).and_then(|n| n.level_id.clone()) {
            self.open_level(world, lv_id);
        } else {
            self.active_level_id = None;
            self.active_layer_id = None;
        }
    }

    pub fn open_level(&mut self, world: &WorldDocument, level_id: LevelId) {
        if let Some(lv) = world.levels.get(&level_id) {
            self.resize_w_cells = lv.bounds.width_cells;
            self.resize_h_cells = lv.bounds.height_cells;
            self.active_layer_id = lv.layers.first().map(|l| l.id.clone());
        }
        self.active_level_id = Some(level_id);
        self.rect_selection = None;
        self.rect_drag_anchor = None;
        self.last_diagnostic = None;
    }

    pub fn register_shared_tile(
        &mut self,
        world: &mut WorldDocument,
        tile: LevelGraphicTile,
    ) -> Result<GraphicAssetId, String> {
        if !tile.id.is_valid_format() {
            let msg = format!("GraphicAssetId invalido: '{}'", tile.id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        if world.graphic_tiles.contains_key(&tile.id) {
            let msg = format!("El recurso grafico '{}' ya existe.", tile.id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        let id = tile.id.clone();
        world.graphic_tiles.insert(id.clone(), tile);
        if self.selected_shared_tile.is_none() {
            self.selected_shared_tile = Some(id.clone());
            self.active_graphic_brush = CellGraphicRef::Tile(id.clone());
        }
        self.last_diagnostic = None;
        Ok(id)
    }

    /// Modifies the shared `LevelGraphicTile` bitmap (`Edit Asset` tool, `T23`).
    /// Never modifies cell positions or `PRG-ROM`.
    pub fn edit_shared_tile_pixel(
        &mut self,
        world: &mut WorldDocument,
        asset_id: &GraphicAssetId,
        row: usize,
        col: usize,
        color_idx: u8,
    ) -> Result<(), String> {
        if row >= 8 || col >= 8 {
            return Err("Coordenadas de pixel fuera de rango 8x8.".to_string());
        }
        let tile = world
            .graphic_tiles
            .get_mut(asset_id)
            .ok_or_else(|| format!("Recurso grafico '{}' no encontrado.", asset_id))?;
        AutoMemoryMapper::encode_pixel_in_tile(&mut tile.pixels_2bpp, row, col, color_idx & 0x03);
        self.last_diagnostic = None;
        Ok(())
    }

    /// Clones `source_asset` under `new_asset_id` and updates ONLY the single cell `(x, y)`
    /// to reference `new_asset_id`, leaving all other uses of `source_asset` untouched (`§3.4`, `T23`).
    #[allow(clippy::too_many_arguments)]
    pub fn duplicate_shared_tile_and_paint_cell(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        x: u32,
        y: u32,
        source_asset: &GraphicAssetId,
        new_asset_id: GraphicAssetId,
    ) -> Result<GraphicAssetId, String> {
        let src_tile = world
            .graphic_tiles
            .get(source_asset)
            .cloned()
            .ok_or_else(|| format!("Recurso origen '{}' no existe.", source_asset))?;
        if !new_asset_id.is_valid_format() || world.graphic_tiles.contains_key(&new_asset_id) {
            let msg = format!("ID de tile duplicado invalido o ya en uso: '{}'", new_asset_id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        let mut cloned = src_tile;
        cloned.id = new_asset_id.clone();
        cloned.display_name = format!("{} (Unique)", cloned.display_name);
        world.graphic_tiles.insert(new_asset_id.clone(), cloned);

        let existing_collision = world
            .levels
            .get(level_id)
            .and_then(|lv| lv.layers.iter().find(|l| &l.id == layer_id))
            .and_then(|l| l.cells.get(&(x, y)))
            .map(|c| c.collision)
            .unwrap_or(self.active_collision_brush);

        self.paint_cell_instance(
            world,
            level_id,
            layer_id,
            x,
            y,
            MapCell {
                graphic: CellGraphicRef::Tile(new_asset_id.clone()),
                collision: existing_collision,
            },
        )?;
        self.selected_shared_tile = Some(new_asset_id.clone());
        self.active_graphic_brush = CellGraphicRef::Tile(new_asset_id.clone());
        Ok(new_asset_id)
    }

    /// Paints a single `MapCell` instance (`Paint Instance`, `T22`), recording an undoable delta.
    pub fn paint_cell_instance(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        x: u32,
        y: u32,
        cell: MapCell,
    ) -> Result<(), String> {
        // Validate graphic reference before mutating
        match &cell.graphic {
            CellGraphicRef::Empty => {}
            CellGraphicRef::Tile(tid) => {
                if !world.graphic_tiles.contains_key(tid) {
                    let msg = format!("Tile '{}' no existe en el catalogo compartido.", tid);
                    self.last_diagnostic = Some(msg.clone());
                    return Err(msg);
                }
            }
            CellGraphicRef::Metatile(mt_id) => {
                let has_mt = world
                    .levels
                    .get(level_id)
                    .map(|lv| lv.metatiles.contains_key(mt_id))
                    .unwrap_or(false);
                if !has_mt {
                    let msg = format!("Metatile '{}' no existe en el nivel '{}'.", mt_id, level_id);
                    self.last_diagnostic = Some(msg.clone());
                    return Err(msg);
                }
            }
        }

        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        if x >= lv.bounds.width_cells || y >= lv.bounds.height_cells {
            let msg = format!(
                "Celda ({}, {}) fuera de los limites del nivel ({}x{}).",
                x, y, lv.bounds.width_cells, lv.bounds.height_cells
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        let layer = lv
            .layers
            .iter_mut()
            .find(|l| &l.id == layer_id)
            .ok_or_else(|| format!("Capa '{}' no encontrada en '{}'.", layer_id, level_id))?;

        let before = layer.cells.get(&(x, y)).cloned();
        let after = Some(cell.clone());
        if before == after {
            return Ok(());
        }

        layer.cells.insert((x, y), cell);
        self.push_undo_batch(LevelEditBatch {
            level_id: level_id.clone(),
            description: format!("Paint cell ({}, {}) on {}", x, y, layer_id),
            deltas: vec![CellDelta {
                layer_id: layer_id.clone(),
                x,
                y,
                before,
                after,
            }],
        });
        self.last_diagnostic = None;
        Ok(())
    }

    pub fn erase_cell_instance(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        x: u32,
        y: u32,
    ) -> Result<(), String> {
        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        let layer = lv
            .layers
            .iter_mut()
            .find(|l| &l.id == layer_id)
            .ok_or_else(|| format!("Capa '{}' no encontrada.", layer_id))?;

        let before = layer.cells.remove(&(x, y));
        if before.is_some() {
            self.push_undo_batch(LevelEditBatch {
                level_id: level_id.clone(),
                description: format!("Erase cell ({}, {}) on {}", x, y, layer_id),
                deltas: vec![CellDelta {
                    layer_id: layer_id.clone(),
                    x,
                    y,
                    before,
                    after: None,
                }],
            });
        }
        Ok(())
    }

    pub fn paint_collision_only(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        x: u32,
        y: u32,
        collision: CellCollisionKind,
    ) -> Result<(), String> {
        let existing_graphic = world
            .levels
            .get(level_id)
            .and_then(|lv| lv.layers.iter().find(|l| &l.id == layer_id))
            .and_then(|l| l.cells.get(&(x, y)))
            .map(|c| c.graphic.clone())
            .unwrap_or(CellGraphicRef::Empty);

        self.paint_cell_instance(
            world,
            level_id,
            layer_id,
            x,
            y,
            MapCell {
                graphic: existing_graphic,
                collision,
            },
        )
    }

    pub fn register_explicit_metatile(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        metatile: MetatileDefinition,
    ) -> Result<MetatileId, String> {
        if !metatile.id.is_valid_format() {
            let msg = format!("MetatileId invalido: '{}'", metatile.id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        let expected = usize::from(metatile.grid_width) * usize::from(metatile.grid_height);
        if expected == 0 || metatile.sub_tiles.len() != expected {
            let msg = format!(
                "Dimensiones de metatile invalidas: esperaba {} sub-tiles ({}x{}), recibio {}.",
                expected,
                metatile.grid_width,
                metatile.grid_height,
                metatile.sub_tiles.len()
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        for sub in &metatile.sub_tiles {
            if !world.graphic_tiles.contains_key(&sub.asset_id) {
                let msg = format!(
                    "El sub-tile '{}' del metatile '{}' no existe en world.graphic_tiles.",
                    sub.asset_id, metatile.id
                );
                self.last_diagnostic = Some(msg.clone());
                return Err(msg);
            }
        }

        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        let id = metatile.id.clone();
        lv.metatiles.insert(id.clone(), metatile);
        self.last_diagnostic = None;
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn copy_rect_region(
        &mut self,
        world: &WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
    ) -> Result<usize, String> {
        let lv = world
            .levels
            .get(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        let layer = lv
            .layers
            .iter()
            .find(|l| &l.id == layer_id)
            .ok_or_else(|| format!("Capa '{}' no encontrada.", layer_id))?;

        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);

        let mut entries = Vec::new();
        for (&(cx, cy), cell) in &layer.cells {
            if cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y {
                entries.push((cx - min_x, cy - min_y, cell.clone()));
            }
        }
        let count = entries.len();
        self.rect_selection = Some((min_x, min_y, max_x, max_y));
        self.clipboard = Some(CellClipboard {
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
            entries,
        });
        self.last_info_banner = Some(format!(
            "Region {}x{} copiada ({} celdas con contenido).",
            max_x - min_x + 1,
            max_y - min_y + 1,
            count
        ));
        Ok(count)
    }

    pub fn paste_clipboard_region(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        layer_id: &LayerId,
        dst_x: u32,
        dst_y: u32,
    ) -> Result<usize, String> {
        let Some(clip) = self.clipboard.clone() else {
            return Err("El portapapeles de celdas esta vacio.".to_string());
        };
        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        let bounds = lv.bounds;
        let layer = lv
            .layers
            .iter_mut()
            .find(|l| &l.id == layer_id)
            .ok_or_else(|| format!("Capa '{}' no encontrada.", layer_id))?;

        let mut deltas = Vec::new();
        for (dx, dy, cell) in clip.entries {
            let tx = dst_x.saturating_add(dx);
            let ty = dst_y.saturating_add(dy);
            if tx >= bounds.width_cells || ty >= bounds.height_cells {
                continue;
            }
            let before = layer.cells.get(&(tx, ty)).cloned();
            let after = Some(cell.clone());
            if before != after {
                layer.cells.insert((tx, ty), cell);
                deltas.push(CellDelta {
                    layer_id: layer_id.clone(),
                    x: tx,
                    y: ty,
                    before,
                    after,
                });
            }
        }

        let applied = deltas.len();
        if !deltas.is_empty() {
            self.push_undo_batch(LevelEditBatch {
                level_id: level_id.clone(),
                description: format!("Paste {} cells at ({}, {})", applied, dst_x, dst_y),
                deltas,
            });
        }
        Ok(applied)
    }

    pub fn add_layer(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        name: &str,
        kind: LayerKind,
    ) -> Result<LayerId, String> {
        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        let next_idx = lv.layers.len() + 1;
        let layer_id = LayerId::new(format!("lyr_{:02}", next_idx));
        let z_order = (lv.layers.len() as i16) * 5;
        let clean = if name.trim().is_empty() {
            "Layer"
        } else {
            name.trim()
        };
        lv.layers
            .push(LayerDefinition::new(layer_id.clone(), clean, kind, z_order));
        self.active_layer_id = Some(layer_id.clone());
        Ok(layer_id)
    }

    pub fn resize_level_bounds(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        new_w_cells: u32,
        new_h_cells: u32,
    ) -> Result<(), String> {
        if new_w_cells == 0
            || new_h_cells == 0
            || new_w_cells > world.limits.max_level_cells_per_axis
            || new_h_cells > world.limits.max_level_cells_per_axis
        {
            let msg = format!(
                "Dimensiones {}x{} invalidas (rango 1..={}).",
                new_w_cells, new_h_cells, world.limits.max_level_cells_per_axis
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        let mut snapshot = world.clone();
        let lv = snapshot
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        lv.bounds = LevelBounds::new(
            new_w_cells,
            new_h_cells,
            lv.bounds.cell_width_px,
            lv.bounds.cell_height_px,
        );
        for layer in &mut lv.layers {
            layer
                .cells
                .retain(|&(x, y), _| x < new_w_cells && y < new_h_cells);
        }
        validate_world_document(&snapshot).map_err(|diags| {
            let joined: Vec<String> = diags.into_iter().map(|d| d.message).collect();
            joined.join("; ")
        })?;
        *world = snapshot;
        self.last_diagnostic = None;
        Ok(())
    }

    pub fn undo(&mut self, world: &mut WorldDocument) -> Result<bool, String> {
        let Some(batch) = self.undo_stack.pop() else {
            return Ok(false);
        };
        let lv = world
            .levels
            .get_mut(&batch.level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado para Undo.", batch.level_id))?;

        for delta in batch.deltas.iter().rev() {
            if let Some(layer) = lv.layers.iter_mut().find(|l| l.id == delta.layer_id) {
                match &delta.before {
                    Some(prev) => {
                        layer.cells.insert((delta.x, delta.y), prev.clone());
                    }
                    None => {
                        layer.cells.remove(&(delta.x, delta.y));
                    }
                }
            }
        }
        self.redo_stack.push(batch);
        Ok(true)
    }

    pub fn redo(&mut self, world: &mut WorldDocument) -> Result<bool, String> {
        let Some(batch) = self.redo_stack.pop() else {
            return Ok(false);
        };
        let lv = world
            .levels
            .get_mut(&batch.level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado para Redo.", batch.level_id))?;

        for delta in &batch.deltas {
            if let Some(layer) = lv.layers.iter_mut().find(|l| l.id == delta.layer_id) {
                match &delta.after {
                    Some(next) => {
                        layer.cells.insert((delta.x, delta.y), next.clone());
                    }
                    None => {
                        layer.cells.remove(&(delta.x, delta.y));
                    }
                }
            }
        }
        self.undo_stack.push(batch);
        Ok(true)
    }

    pub fn pan_world_camera(&mut self, dx: f32, dy: f32) {
        self.camera_pan_x += dx;
        self.camera_pan_y += dy;
    }

    pub fn zoom_world_camera(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.5, 6.0);
    }

    pub fn set_snap_px(&mut self, snap: u16) {
        self.snap_px = match snap {
            16 => 16,
            32 => 32,
            _ => 8,
        };
    }

    pub fn count_instances_of_asset(
        world: &WorldDocument,
        level_id: &LevelId,
        asset_id: &GraphicAssetId,
    ) -> usize {
        let Some(lv) = world.levels.get(level_id) else {
            return 0;
        };
        lv.layers
            .iter()
            .flat_map(|l| l.cells.values())
            .filter(|c| match &c.graphic {
                CellGraphicRef::Tile(tid) => tid == asset_id,
                CellGraphicRef::Metatile(mt_id) => lv
                    .metatiles
                    .get(mt_id)
                    .map(|mt| mt.sub_tiles.iter().any(|s| &s.asset_id == asset_id))
                    .unwrap_or(false),
                CellGraphicRef::Empty => false,
            })
            .count()
    }

    /// Non-destructive target capability warning (`W4 #7`): warns if the active level references
    /// HD extended assets while previewing under classic 8-bit constraints, without altering data.
    pub fn hd_capability_warning_for_level(
        &self,
        world: &WorldDocument,
        level_id: &LevelId,
    ) -> Option<String> {
        if !self.constrain_classic_8bit_target_preview {
            return None;
        }
        let has_used_hd = world
            .graphic_tiles
            .values()
            .any(|t| t.is_hd_extended && Self::count_instances_of_asset(world, level_id, &t.id) > 0);
        if has_used_hd {
            Some(
                "Advertencia de Target: este nivel referencia recursos HD extendidos no soportados por un target 8-bit clasico; se muestran en fallback sin alterar tus datos."
                    .to_string(),
            )
        } else {
            None
        }
    }

    fn push_undo_batch(&mut self, batch: LevelEditBatch) {
        if self.undo_stack.len() >= 128 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(batch);
        self.redo_stack.clear();
    }
}
