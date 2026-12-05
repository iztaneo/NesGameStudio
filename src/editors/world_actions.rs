use std::collections::BTreeMap;

use crate::levels::{
    LayerDefinition, LayerKind, LevelBounds, LevelDefinition, LevelTopology, SpawnPoint,
};
use crate::world::commands::{
    add_level_spawn, add_node_port, add_node_spawn, attach_level, connect_nodes, create_node,
    delete_node, disconnect_transition, move_node, register_level, rename_node,
    set_node_gameplay_override, WorldCommandError,
};
use crate::world::ids::{
    GameplayProfileId, LevelId, NodeId, PortId, SpawnId, TransitionId,
};
use crate::world::model::{
    ActivationKind, CameraMode, NodeKind, NodeVisualPos, ProvenanceKind, TransitionGuard,
    WorldDocument,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvenanceFilter {
    All,
    Authored,
    Observed,
    Inferred,
    UserConfirmed,
    Unknown,
}

impl ProvenanceFilter {
    pub fn matches(self, kind: ProvenanceKind) -> bool {
        match self {
            Self::All => true,
            Self::Authored => kind == ProvenanceKind::Authored,
            Self::Observed => kind == ProvenanceKind::Observed,
            Self::Inferred => kind == ProvenanceKind::Inferred,
            Self::UserConfirmed => kind == ProvenanceKind::UserConfirmed,
            Self::Unknown => kind == ProvenanceKind::Unknown,
        }
    }
}

/// Controller & UI state for `World Studio` (`W3`).
pub struct WorldEditorState {
    pub selected_node: Option<NodeId>,
    pub selected_transition: Option<TransitionId>,
    pub provenance_filter: ProvenanceFilter,
    pub new_node_name: String,
    pub new_node_kind: NodeKind,
    pub rename_buffer: String,
    pub new_port_id: String,
    pub new_port_label: String,
    pub new_spawn_id: String,
    pub new_spawn_x: f32,
    pub new_spawn_y: f32,
    pub portal_from_port: String,
    pub portal_to_node: String,
    pub portal_to_spawn: String,
    pub portal_activation: ActivationKind,
    pub portal_use_script_guard: bool,
    pub portal_guard_script_id: String,
    pub portal_guard_handler_id: String,
    pub last_diagnostic: Option<String>,
    pub last_info_banner: Option<String>,
    pub pending_level_studio_notice: Option<String>,
    pub requested_open_level: Option<LevelId>,
    /// Emitted whenever the user selects a node (single-click in tree or canvas) so the main window
    /// immediately navigates to and displays this node's Level binding & Level Studio.
    pub just_selected_node: Option<NodeId>,
    pub show_hierarchy_drawer: bool,
    pub show_inspector_drawer: bool,
}

impl Default for WorldEditorState {
    fn default() -> Self {
        Self {
            selected_node: None,
            selected_transition: None,
            provenance_filter: ProvenanceFilter::All,
            new_node_name: "New Node".to_string(),
            new_node_kind: NodeKind::Level,
            rename_buffer: String::new(),
            new_port_id: "exit_east".to_string(),
            new_port_label: "East Exit".to_string(),
            new_spawn_id: "sp_entry".to_string(),
            new_spawn_x: 32.0,
            new_spawn_y: 160.0,
            portal_from_port: String::new(),
            portal_to_node: String::new(),
            portal_to_spawn: String::new(),
            portal_activation: ActivationKind::Touch,
            portal_use_script_guard: false,
            portal_guard_script_id: String::new(),
            portal_guard_handler_id: "on_request".to_string(),
            last_diagnostic: None,
            last_info_banner: None,
            pending_level_studio_notice: None,
            requested_open_level: None,
            just_selected_node: None,
            show_hierarchy_drawer: true,
            show_inspector_drawer: false,
        }
    }
}

fn format_cmd_err(err: WorldCommandError) -> String {
    match err {
        WorldCommandError::DuplicateNodeId(id) => format!("ID de nodo duplicado: '{}'", id),
        WorldCommandError::NodeNotFound(id) => format!("Nodo no encontrado: '{}'", id),
        WorldCommandError::CannotDeleteRoot(id) => {
            format!("No se puede eliminar el nodo raíz '{}'", id)
        }
        WorldCommandError::CannotMoveRoot(id) => format!("No se puede mover el nodo raíz '{}'", id),
        WorldCommandError::CannotCreateAdditionalRoot(_) => {
            "Solo puede existir un nodo raíz en el proyecto.".to_string()
        }
        WorldCommandError::NodeReferencedByTransition {
            node_id,
            transition_id,
        } => format!(
            "No se puede eliminar '{}': está referenciado por el portal '{}'. Desconéctalo primero.",
            node_id, transition_id
        ),
        WorldCommandError::NodeReferencedByBinding {
            node_id,
            binding_id,
        } => format!(
            "No se puede eliminar '{}': tiene el binding NGScript '{}'.",
            node_id, binding_id
        ),
        WorldCommandError::NodeHasChildren {
            node_id,
            child_count,
        } => format!(
            "No se puede eliminar '{}': contiene {} nodo(s) hijo. Muévelos o bórralos primero.",
            node_id, child_count
        ),
        WorldCommandError::DuplicateLevelId(id) => format!("LevelId duplicado: '{}'", id),
        WorldCommandError::LevelNotFound(id) => format!("Nivel no encontrado: '{}'", id),
        WorldCommandError::DuplicateTransitionId(id) => format!("TransitionId duplicado: '{}'", id),
        WorldCommandError::TransitionNotFound(id) => format!("Portal no encontrado: '{}'", id),
        WorldCommandError::DuplicatePortId { node_id, port_id } => {
            format!("El puerto '{}' ya existe en el nodo '{}'", port_id, node_id)
        }
        WorldCommandError::DuplicateSpawnId { owner, spawn_id } => {
            format!("El spawn '{}' ya existe en '{}'", spawn_id, owner)
        }
        WorldCommandError::DuplicateProfileId(id) => format!("Perfil duplicado: '{}'", id),
        WorldCommandError::DuplicateScriptId(id) => format!("Script duplicado: '{}'", id),
        WorldCommandError::DuplicateBindingId(id) => format!("Binding duplicado: '{}'", id),
        WorldCommandError::BindingNotFound(id) => format!("Binding no encontrado: '{}'", id),
        WorldCommandError::ValidationFailed(diags) => {
            let msgs: Vec<String> = diags.into_iter().map(|d| d.message).collect();
            format!("Validación rechazada: {}", msgs.join("; "))
        }
    }
}

fn next_unique_node_id(world: &mut WorldDocument) -> NodeId {
    loop {
        let candidate = world.id_allocator.next_node_id();
        if !world.nodes.contains_key(&candidate) {
            return candidate;
        }
    }
}

fn next_unique_level_id(world: &mut WorldDocument) -> LevelId {
    loop {
        let candidate = world.id_allocator.next_level_id();
        if !world.levels.contains_key(&candidate) {
            return candidate;
        }
    }
}

fn next_unique_transition_id(world: &mut WorldDocument) -> TransitionId {
    loop {
        let candidate = world.id_allocator.next_transition_id();
        if !world.transitions.contains_key(&candidate) {
            return candidate;
        }
    }
}

impl WorldEditorState {
    pub fn select_node(&mut self, world: &WorldDocument, node_id: NodeId) {
        if let Some(node) = world.nodes.get(&node_id) {
            self.rename_buffer = node.display_name.clone();
            if let Some(first_port) = node.ports.keys().next() {
                self.portal_from_port = first_port.as_str().to_string();
            }
        }
        self.selected_node = Some(node_id);
        self.selected_transition = None;
    }

    /// Triggered when the user clicks a node in the Node Viewer window or tree:
    /// selects the node AND notifies the main window to show its Level binding & Level Editor immediately.
    pub fn select_node_and_sync_binding(&mut self, world: &WorldDocument, node_id: NodeId) {
        self.select_node(world, node_id.clone());
        if let Some(lv_id) = world.nodes.get(&node_id).and_then(|n| n.level_id.clone()) {
            self.requested_open_level = Some(lv_id);
        }
        self.just_selected_node = Some(node_id);
    }

    /// Seeds initial visual positions for any node missing from `view_layout.node_positions`
    /// without altering game nodes or transitions (`T18`).
    pub fn ensure_layout_seeded(&mut self, world: &mut WorldDocument) {
        if world.view_layout.zoom <= 0.01 {
            world.view_layout.zoom = 1.0;
        }
        if self.selected_node.is_none()
            || !self
                .selected_node
                .as_ref()
                .map(|id| world.nodes.contains_key(id))
                .unwrap_or(false)
        {
            self.select_node(world, world.root_node.clone());
        }

        // Group nodes by depth from `root_node` to compute clean deterministic columns/rows.
        let mut depth_buckets: BTreeMap<usize, Vec<NodeId>> = BTreeMap::new();
        for nid in world.nodes.keys() {
            let mut depth = 0usize;
            let mut cursor = world.nodes.get(nid).and_then(|n| n.parent_id.clone());
            let mut guard = 0usize;
            while let Some(pid) = cursor {
                depth += 1;
                guard += 1;
                if guard > world.nodes.len() {
                    break;
                }
                cursor = world.nodes.get(&pid).and_then(|n| n.parent_id.clone());
            }
            depth_buckets.entry(depth).or_default().push(nid.clone());
        }

        for (depth, bucket) in depth_buckets {
            for (idx, nid) in bucket.into_iter().enumerate() {
                world
                    .view_layout
                    .node_positions
                    .entry(nid)
                    .or_insert_with(|| NodeVisualPos {
                        x: 70.0 + (idx as f32) * 275.0,
                        y: 55.0 + (depth as f32) * 168.0,
                    });
            }
        }
    }

    pub fn action_auto_arrange_all(&mut self, world: &mut WorldDocument) {
        world.view_layout.node_positions.clear();
        self.ensure_layout_seeded(world);
        self.last_info_banner =
            Some("Layout visual auto-ordenado (sin alterar relaciones ni portales).".to_string());
    }

    pub fn action_reset_view(&mut self, world: &mut WorldDocument) {
        world.view_layout.zoom = 1.0;
        world.view_layout.pan_x = 0.0;
        world.view_layout.pan_y = 0.0;
    }

    pub fn action_create_child_node(
        &mut self,
        world: &mut WorldDocument,
        parent_id: NodeId,
        kind: NodeKind,
        display_name: &str,
    ) -> Result<NodeId, String> {
        let new_id = next_unique_node_id(world);
        let clean_name = if display_name.trim().is_empty() {
            "Unnamed Node"
        } else {
            display_name.trim()
        };
        match create_node(world, new_id.clone(), parent_id.clone(), kind, clean_name) {
            Ok(created_id) => {
                let parent_pos = world
                    .view_layout
                    .node_positions
                    .get(&parent_id)
                    .copied()
                    .unwrap_or(NodeVisualPos { x: 80.0, y: 60.0 });
                let sibling_offset = world
                    .nodes
                    .values()
                    .filter(|n| n.parent_id.as_ref() == Some(&parent_id))
                    .count() as f32;
                world.view_layout.node_positions.insert(
                    created_id.clone(),
                    NodeVisualPos {
                        x: parent_pos.x + (sibling_offset.saturating_sub_one()) * 210.0,
                        y: parent_pos.y + 145.0,
                    },
                );
                self.select_node(world, created_id.clone());
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!("Nodo '{}' creado.", created_id));
                Ok(created_id)
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_copy_node(
        &mut self,
        world: &mut WorldDocument,
        source_node_id: &NodeId,
    ) -> Result<NodeId, String> {
        let Some(src_node) = world.nodes.get(source_node_id).cloned() else {
            let msg = format!("Nodo origen '{}' no existe.", source_node_id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        };
        let Some(parent_id) = src_node.parent_id.clone() else {
            let msg = "No se puede duplicar el nodo raíz.".to_string();
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        };

        let copy_id = next_unique_node_id(world);
        let copy_name = format!("{} (Copy)", src_node.display_name);
        create_node(world, copy_id.clone(), parent_id, src_node.kind, copy_name)
            .map_err(format_cmd_err)?;

        if let Some(gp) = src_node.gameplay_override {
            set_node_gameplay_override(world, &copy_id, Some(gp)).map_err(format_cmd_err)?;
        }
        for (_, port) in src_node.ports {
            add_node_port(world, &copy_id, port.id, port.display_name).map_err(format_cmd_err)?;
        }
        for (_, spawn) in src_node.spawns {
            add_node_spawn(world, &copy_id, spawn).map_err(format_cmd_err)?;
        }
        if let Some(src_lv_id) = src_node.level_id {
            if let Some(mut cloned_lv) = world.levels.get(&src_lv_id).cloned() {
                let new_lv_id = next_unique_level_id(world);
                cloned_lv.id = new_lv_id.clone();
                cloned_lv.display_name = format!("{} (Copy)", cloned_lv.display_name);
                register_level(world, cloned_lv).map_err(format_cmd_err)?;
                attach_level(world, &copy_id, new_lv_id).map_err(format_cmd_err)?;
            }
        }

        let src_pos = world
            .view_layout
            .node_positions
            .get(source_node_id)
            .copied()
            .unwrap_or(NodeVisualPos { x: 100.0, y: 120.0 });
        world.view_layout.node_positions.insert(
            copy_id.clone(),
            NodeVisualPos {
                x: src_pos.x + 220.0,
                y: src_pos.y + 30.0,
            },
        );

        self.select_node(world, copy_id.clone());
        self.last_diagnostic = None;
        self.last_info_banner = Some(format!("Nodo duplicado como '{}'.", copy_id));
        Ok(copy_id)
    }

    pub fn action_rename_node(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        new_name: &str,
    ) -> Result<(), String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            let msg = "El nombre visible del nodo no puede estar vacío.".to_string();
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        match rename_node(world, node_id, trimmed) {
            Ok(()) => {
                self.rename_buffer = trimmed.to_string();
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!("Nodo '{}' renombrado.", node_id));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_move_node_parent(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        new_parent_id: NodeId,
    ) -> Result<(), String> {
        match move_node(world, node_id, new_parent_id.clone()) {
            Ok(()) => {
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!(
                    "Nodo '{}' movido bajo '{}'.",
                    node_id, new_parent_id
                ));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_delete_node(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
    ) -> Result<(), String> {
        match delete_node(world, node_id) {
            Ok(()) => {
                if self.selected_node.as_ref() == Some(node_id) {
                    self.select_node(world, world.root_node.clone());
                }
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!("Nodo '{}' eliminado.", node_id));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_create_and_attach_level(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
    ) -> Result<LevelId, String> {
        let Some(node_name) = world.nodes.get(node_id).map(|n| n.display_name.clone()) else {
            let msg = format!("Nodo '{}' no existe.", node_id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        };

        let effective_gp = world
            .resolve_effective_gameplay_profile(node_id)
            .unwrap_or_else(|| world.default_gameplay_profile.clone());
        let topology = match world.profiles.get(&effective_gp).map(|p| p.camera) {
            Some(CameraMode::TopDown) => LevelTopology::OverworldMap,
            Some(CameraMode::StaticRoom) => LevelTopology::RoomGrid,
            _ => LevelTopology::ContinuousMap,
        };

        let lv_id = next_unique_level_id(world);
        let mut lv = LevelDefinition::new(
            lv_id.clone(),
            node_name,
            topology,
            effective_gp,
            LevelBounds::new(32, 30, 8, 8),
        );
        lv.layers
            .push(LayerDefinition::new("lyr_bg", "Background", LayerKind::Background, 0));
        lv.layers
            .push(LayerDefinition::new("lyr_col", "Collision", LayerKind::Collision, 10));
        lv.spawns.insert(
            SpawnId::new("sp_start"),
            SpawnPoint {
                id: SpawnId::new("sp_start"),
                display_name: "Start".to_string(),
                x_px: 48.0,
                y_px: 160.0,
            },
        );

        register_level(world, lv).map_err(|e| {
            let msg = format_cmd_err(e);
            self.last_diagnostic = Some(msg.clone());
            msg
        })?;
        attach_level(world, node_id, lv_id.clone()).map_err(|e| {
            let msg = format_cmd_err(e);
            self.last_diagnostic = Some(msg.clone());
            msg
        })?;

        self.last_diagnostic = None;
        self.last_info_banner = Some(format!(
            "Nivel '{}' creado y vinculado al nodo '{}'.",
            lv_id, node_id
        ));
        Ok(lv_id)
    }

    pub fn action_add_port(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        port_id: PortId,
        label: &str,
    ) -> Result<(), String> {
        let display = if label.trim().is_empty() {
            port_id.as_str()
        } else {
            label.trim()
        };
        match add_node_port(world, node_id, port_id.clone(), display) {
            Ok(()) => {
                self.portal_from_port = port_id.as_str().to_string();
                self.last_diagnostic = None;
                self.last_info_banner =
                    Some(format!("Puerto '{}' añadido a '{}'.", port_id, node_id));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_add_spawn(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        spawn_id: SpawnId,
        x: f32,
        y: f32,
    ) -> Result<(), String> {
        let sp = SpawnPoint {
            id: spawn_id.clone(),
            display_name: spawn_id.as_str().to_string(),
            x_px: x,
            y_px: y,
        };
        let attached_lv = world.nodes.get(node_id).and_then(|n| n.level_id.clone());
        let res = if let Some(lv_id) = attached_lv {
            add_level_spawn(world, &lv_id, sp)
        } else {
            add_node_spawn(world, node_id, sp)
        };
        match res {
            Ok(()) => {
                self.last_diagnostic = None;
                self.last_info_banner =
                    Some(format!("Spawn '{}' añadido en '{}'.", spawn_id, node_id));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn action_connect_portal(
        &mut self,
        world: &mut WorldDocument,
        from_node: NodeId,
        from_port: PortId,
        to_node: NodeId,
        to_spawn: SpawnId,
        activation: ActivationKind,
        guard: TransitionGuard,
    ) -> Result<TransitionId, String> {
        let tr_id = next_unique_transition_id(world);
        match connect_nodes(
            world,
            tr_id.clone(),
            from_node,
            from_port,
            to_node,
            to_spawn,
            activation,
            guard,
        ) {
            Ok(id) => {
                self.selected_transition = Some(id.clone());
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!("Portal '{}' conectado.", id));
                Ok(id)
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_disconnect_portal(
        &mut self,
        world: &mut WorldDocument,
        transition_id: &TransitionId,
    ) -> Result<(), String> {
        match disconnect_transition(world, transition_id) {
            Ok(()) => {
                if self.selected_transition.as_ref() == Some(transition_id) {
                    self.selected_transition = None;
                }
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!("Portal '{}' desconectado.", transition_id));
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn action_set_gameplay_override(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        override_id: Option<GameplayProfileId>,
    ) -> Result<(), String> {
        match set_node_gameplay_override(world, node_id, override_id) {
            Ok(()) => {
                self.last_diagnostic = None;
                Ok(())
            }
            Err(e) => {
                let msg = format_cmd_err(e);
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    /// Updates visual pan only (`T18`).
    pub fn action_pan_canvas(&mut self, world: &mut WorldDocument, dx: f32, dy: f32) {
        world.view_layout.pan_x += dx;
        world.view_layout.pan_y += dy;
    }

    /// Updates visual zoom only, clamped to `0.35..=2.50` (`T18`).
    pub fn action_zoom_canvas(&mut self, world: &mut WorldDocument, factor: f32) {
        let base = if world.view_layout.zoom <= 0.01 {
            1.0
        } else {
            world.view_layout.zoom
        };
        world.view_layout.zoom = (base * factor).clamp(0.35, 2.50);
    }

    /// Updates visual 2D coordinates of `node_id` without touching hierarchy or transitions (`T18`, `T20`).
    pub fn action_set_node_visual_pos(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        x: f32,
        y: f32,
    ) {
        if world.nodes.contains_key(node_id) {
            world
                .view_layout
                .node_positions
                .insert(node_id.clone(), NodeVisualPos { x, y });
        }
    }

    /// Handles double-click on a node (`W3 #7` -> `W4`): if it owns a `LevelId`, requests opening
    /// `Level Studio` directly on that `LevelId` without inventing fake map content.
    pub fn action_double_click_node(&mut self, world: &WorldDocument, node_id: &NodeId) {
        if let Some(node) = world.nodes.get(node_id) {
            if let Some(level_id) = &node.level_id {
                self.pending_level_studio_notice = None;
                self.requested_open_level = Some(level_id.clone());
                self.last_info_banner = Some(format!(
                    "Abriendo nivel '{}' ('{}') en Level Studio.",
                    level_id, node.display_name
                ));
            } else {
                self.pending_level_studio_notice = Some(format!(
                    "El nodo '{}' aun no tiene un LevelId vinculado. Puedes crearle uno desde el Inspector derecho.",
                    node.display_name
                ));
            }
        }
    }

    /// Computes a deterministic perpendicular lane offset when multiple portals connect the same
    /// pair of nodes (`T19`), so parallel portals are always visually distinct and clickable.
    pub fn parallel_portal_lane_offset(
        world: &WorldDocument,
        transition_id: &TransitionId,
    ) -> f32 {
        let Some(target_tr) = world.transitions.get(transition_id) else {
            return 0.0;
        };
        let pair_min = target_tr.from_node.as_str().min(target_tr.to_node.as_str());
        let pair_max = target_tr.from_node.as_str().max(target_tr.to_node.as_str());

        let siblings: Vec<&TransitionId> = world
            .transitions
            .values()
            .filter(|t| {
                let a = t.from_node.as_str().min(t.to_node.as_str());
                let b = t.from_node.as_str().max(t.to_node.as_str());
                a == pair_min && b == pair_max
            })
            .map(|t| &t.id)
            .collect();

        if siblings.len() <= 1 {
            return 0.0;
        }
        let idx = siblings
            .iter()
            .position(|id| *id == transition_id)
            .unwrap_or(0);
        let center = (siblings.len() as f32 - 1.0) * 0.5;
        (idx as f32 - center) * 24.0
    }
}

trait SaturatingSubOne {
    fn saturating_sub_one(self) -> f32;
}

impl SaturatingSubOne for f32 {
    fn saturating_sub_one(self) -> f32 {
        if self > 1.0 {
            self - 1.0
        } else {
            0.0
        }
    }
}
