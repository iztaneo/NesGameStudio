use std::collections::BTreeSet;

use crate::levels::{CellGraphicRef, ComponentData};
use crate::world::ids::{
    BindingId, GameplayProfileId, HandlerId, LevelId, NodeId, PortId, ScriptId, SpawnId,
    TransitionId,
};
use crate::world::model::{
    NodeKind, OwnerRef, ScriptBinding, ScriptEvent, ScriptValueType, TransitionGuard, WorldDocument,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationErrorKind {
    InvalidStableId {
        context: &'static str,
        raw_id: String,
    },
    MissingRootNode(NodeId),
    RootHasParent(NodeId),
    MultipleRoots(NodeId),
    MissingParentNode {
        node_id: NodeId,
        missing_parent: NodeId,
    },
    ContainmentCycle {
        cycle_path: Vec<NodeId>,
    },
    MissingAttachedLevel {
        node_id: NodeId,
        level_id: LevelId,
    },
    UnknownGameplayProfile {
        context: String,
        profile_id: GameplayProfileId,
    },
    TransitionMissingSourceNode {
        transition_id: TransitionId,
        from_node: NodeId,
    },
    TransitionMissingTargetNode {
        transition_id: TransitionId,
        to_node: NodeId,
    },
    TransitionMissingSourcePort {
        transition_id: TransitionId,
        from_node: NodeId,
        from_port: PortId,
    },
    TransitionMissingTargetSpawn {
        transition_id: TransitionId,
        to_node: NodeId,
        to_spawn: SpawnId,
    },
    InvalidTransitionGuard {
        transition_id: TransitionId,
        script_id: ScriptId,
        handler_id: HandlerId,
        reason: &'static str,
    },
    InvalidScriptBinding {
        binding_id: BindingId,
        script_id: ScriptId,
        handler_id: HandlerId,
        reason: &'static str,
    },
    UnsafeScriptPath {
        script_id: ScriptId,
        rel_path: String,
    },
    LevelBoundsInvalid {
        level_id: LevelId,
        reason: &'static str,
    },
    CellOutOfBounds {
        level_id: LevelId,
        x: u32,
        y: u32,
    },
    UnknownMetatileInCell {
        level_id: LevelId,
        metatile_id: String,
    },
    MetatileDimensionMismatch {
        level_id: LevelId,
        metatile_id: String,
    },
    PortalObjectMissingNodePort {
        node_id: NodeId,
        level_id: LevelId,
        object_id: String,
        port_id: PortId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationDiagnostic {
    pub kind: ValidationErrorKind,
    pub message: String,
}

impl ValidationDiagnostic {
    fn new(kind: ValidationErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Validates structural, referential, gameplay-profile, level-bound, and script-binding invariants.
/// Navigation cycles (`A -> B -> A`) are allowed (`T02`), while containment cycles (`parent_id`)
/// are strictly rejected (`T03`).
pub fn validate_world_document(doc: &WorldDocument) -> Result<(), Vec<ValidationDiagnostic>> {
    let mut diags = Vec::new();

    if !doc.project_id.is_valid_format() {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidStableId {
                context: "project_id",
                raw_id: doc.project_id.0.clone(),
            },
            format!("Invalid project_id '{}'", doc.project_id),
        ));
    }
    if !doc.root_node.is_valid_format() {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidStableId {
                context: "root_node",
                raw_id: doc.root_node.0.clone(),
            },
            format!("Invalid root_node '{}'", doc.root_node),
        ));
    }
    if !doc.profiles.contains_key(&doc.default_gameplay_profile) {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::UnknownGameplayProfile {
                context: "default_gameplay_profile".to_string(),
                profile_id: doc.default_gameplay_profile.clone(),
            },
            format!(
                "Default gameplay profile '{}' is not registered",
                doc.default_gameplay_profile
            ),
        ));
    }

    validate_profiles_and_scripts(doc, &mut diags);
    validate_nodes_and_containment(doc, &mut diags);
    validate_levels(doc, &mut diags);
    validate_transitions(doc, &mut diags);

    for (key, binding) in &doc.bindings {
        if key != &binding.id || !binding.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "binding_id",
                    raw_id: binding.id.0.clone(),
                },
                format!("Invalid or mismatched binding ID '{}'", binding.id),
            ));
        }
        validate_single_binding(doc, binding, &mut diags);
    }

    if diags.is_empty() {
        Ok(())
    } else {
        Err(diags)
    }
}

fn validate_profiles_and_scripts(doc: &WorldDocument, diags: &mut Vec<ValidationDiagnostic>) {
    for (key, profile) in &doc.profiles {
        if key != &profile.id || !profile.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "gameplay_profile_id",
                    raw_id: profile.id.0.clone(),
                },
                format!("Invalid gameplay profile ID '{}'", profile.id),
            ));
        }
    }

    for (key, script) in &doc.scripts {
        if key != &script.id || !script.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "script_id",
                    raw_id: script.id.0.clone(),
                },
                format!("Invalid script ID '{}'", script.id),
            ));
        }
        if let Err(reason) = validate_safe_script_rel_path(&script.rel_path) {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::UnsafeScriptPath {
                    script_id: script.id.clone(),
                    rel_path: script.rel_path.clone(),
                },
                format!(
                    "Unsafe script path '{}' for '{}': {}",
                    script.rel_path, script.id, reason
                ),
            ));
        }
        for (h_key, handler) in &script.handlers {
            if h_key != &handler.id || !handler.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "handler_id",
                        raw_id: handler.id.0.clone(),
                    },
                    format!("Invalid handler ID '{}' in script '{}'", handler.id, script.id),
                ));
            }
        }
    }

    for (key, flag) in &doc.flags {
        if key != &flag.id || !flag.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "flag_id",
                    raw_id: flag.id.0.clone(),
                },
                format!("Invalid flag ID '{}'", flag.id),
            ));
        }
    }
}

fn validate_nodes_and_containment(doc: &WorldDocument, diags: &mut Vec<ValidationDiagnostic>) {
    match doc.nodes.get(&doc.root_node) {
        None => {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::MissingRootNode(doc.root_node.clone()),
                format!("Root node '{}' is missing from nodes map", doc.root_node),
            ));
        }
        Some(root) => {
            if root.parent_id.is_some() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::RootHasParent(doc.root_node.clone()),
                    format!("Root node '{}' must not have a parent_id", doc.root_node),
                ));
            }
            if root.kind != NodeKind::Root {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "root_node_kind",
                        raw_id: doc.root_node.0.clone(),
                    },
                    format!("Root node '{}' must have NodeKind::Root", doc.root_node),
                ));
            }
        }
    }

    let mut reported_cycle_members = BTreeSet::new();

    for (key, node) in &doc.nodes {
        if key != &node.id || !node.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "node_id",
                    raw_id: node.id.0.clone(),
                },
                format!("Invalid or mismatched NodeId '{}'", node.id),
            ));
        }

        for (p_key, port) in &node.ports {
            if p_key != &port.id || !port.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "port_id",
                        raw_id: port.id.0.clone(),
                    },
                    format!("Invalid PortId '{}' on node '{}'", port.id, node.id),
                ));
            }
        }

        for (s_key, spawn) in &node.spawns {
            if s_key != &spawn.id || !spawn.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "node_spawn_id",
                        raw_id: spawn.id.0.clone(),
                    },
                    format!("Invalid SpawnId '{}' on node '{}'", spawn.id, node.id),
                ));
            }
        }

        if let Some(level_id) = &node.level_id {
            match doc.levels.get(level_id) {
                None => {
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::MissingAttachedLevel {
                            node_id: node.id.clone(),
                            level_id: level_id.clone(),
                        },
                        format!(
                            "Node '{}' references missing LevelId '{}'",
                            node.id, level_id
                        ),
                    ));
                }
                Some(lv) => {
                    for obj in lv.objects.values() {
                        for comp in &obj.components {
                            if let ComponentData::Portal { port_id } = comp {
                                if !node.ports.contains_key(port_id) {
                                    diags.push(ValidationDiagnostic::new(
                                        ValidationErrorKind::PortalObjectMissingNodePort {
                                            node_id: node.id.clone(),
                                            level_id: level_id.clone(),
                                            object_id: obj.id.0.clone(),
                                            port_id: port_id.clone(),
                                        },
                                        format!(
                                            "Portal object '{}' in level '{}' references PortId '{}' which is missing on node '{}'",
                                            obj.id, level_id, port_id, node.id
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(gp_id) = &node.gameplay_override {
            if !doc.profiles.contains_key(gp_id) {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::UnknownGameplayProfile {
                        context: format!("node:{}", node.id),
                        profile_id: gp_id.clone(),
                    },
                    format!(
                        "Node '{}' references unknown GameplayProfileId '{}'",
                        node.id, gp_id
                    ),
                ));
            }
        }

        if node.id != doc.root_node {
            match &node.parent_id {
                None => {
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::MultipleRoots(node.id.clone()),
                        format!("Non-root node '{}' is missing parent_id", node.id),
                    ));
                }
                Some(parent_id) => {
                    if !doc.nodes.contains_key(parent_id) {
                        diags.push(ValidationDiagnostic::new(
                            ValidationErrorKind::MissingParentNode {
                                node_id: node.id.clone(),
                                missing_parent: parent_id.clone(),
                            },
                            format!(
                                "Node '{}' references missing parent '{}'",
                                node.id, parent_id
                            ),
                        ));
                    }
                }
            }
        }

        // Walk containment ancestors to detect any cycle (`T03`), even if isolated from root.
        let mut trail: Vec<NodeId> = vec![node.id.clone()];
        let mut cursor = node.parent_id.clone();
        while let Some(pid) = cursor {
            if let Some(pos) = trail.iter().position(|seen| seen == &pid) {
                if !reported_cycle_members.contains(&pid) {
                    let mut cycle_path = trail[pos..].to_vec();
                    for m in &cycle_path {
                        reported_cycle_members.insert(m.clone());
                    }
                    cycle_path.push(pid.clone());
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::ContainmentCycle {
                            cycle_path: cycle_path.clone(),
                        },
                        format!("Illegal containment cycle detected: {:?}", cycle_path),
                    ));
                }
                break;
            }
            trail.push(pid.clone());
            cursor = doc.nodes.get(&pid).and_then(|n| n.parent_id.clone());
        }
    }
}

fn validate_levels(doc: &WorldDocument, diags: &mut Vec<ValidationDiagnostic>) {
    for (key, level) in &doc.levels {
        if key != &level.id || !level.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "level_id",
                    raw_id: level.id.0.clone(),
                },
                format!("Invalid or mismatched LevelId '{}'", level.id),
            ));
        }

        if !doc.profiles.contains_key(&level.gameplay_profile) {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::UnknownGameplayProfile {
                    context: format!("level:{}", level.id),
                    profile_id: level.gameplay_profile.clone(),
                },
                format!(
                    "Level '{}' references unknown GameplayProfileId '{}'",
                    level.id, level.gameplay_profile
                ),
            ));
        }

        let b = &level.bounds;
        if b.width_cells == 0 || b.height_cells == 0 || b.cell_width_px == 0 || b.cell_height_px == 0
        {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::LevelBoundsInvalid {
                    level_id: level.id.clone(),
                    reason: "dimensions must be greater than zero",
                },
                format!("Level '{}' has zero-sized bounds", level.id),
            ));
        } else if b.width_cells > doc.limits.max_level_cells_per_axis
            || b.height_cells > doc.limits.max_level_cells_per_axis
        {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::LevelBoundsInvalid {
                    level_id: level.id.clone(),
                    reason: "dimensions exceed configured WorldLimits",
                },
                format!(
                    "Level '{}' bounds ({}x{}) exceed max_level_cells_per_axis ({})",
                    level.id, b.width_cells, b.height_cells, doc.limits.max_level_cells_per_axis
                ),
            ));
        }

        for (mt_key, mt) in &level.metatiles {
            if mt_key != &mt.id || !mt.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "metatile_id",
                        raw_id: mt.id.0.clone(),
                    },
                    format!("Invalid MetatileId '{}' in level '{}'", mt.id, level.id),
                ));
            }
            let expected = usize::from(mt.grid_width) * usize::from(mt.grid_height);
            if expected == 0 || mt.sub_tiles.len() != expected {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::MetatileDimensionMismatch {
                        level_id: level.id.clone(),
                        metatile_id: mt.id.0.clone(),
                    },
                    format!(
                        "Metatile '{}' in level '{}' expected {} sub-tiles ({}x{}), found {}",
                        mt.id,
                        level.id,
                        expected,
                        mt.grid_width,
                        mt.grid_height,
                        mt.sub_tiles.len()
                    ),
                ));
            }
        }

        for layer in &level.layers {
            if !layer.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "layer_id",
                        raw_id: layer.id.0.clone(),
                    },
                    format!("Invalid LayerId '{}' in level '{}'", layer.id, level.id),
                ));
            }
            if layer.cells.len() > doc.limits.max_total_populated_cells_per_layer {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::LevelBoundsInvalid {
                        level_id: level.id.clone(),
                        reason: "populated sparse cells exceed layer limit",
                    },
                    format!("Layer '{}' exceeds populated cell limit", layer.id),
                ));
            }
            for (&(x, y), cell) in &layer.cells {
                if x >= level.bounds.width_cells || y >= level.bounds.height_cells {
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::CellOutOfBounds {
                            level_id: level.id.clone(),
                            x,
                            y,
                        },
                        format!(
                            "Cell ({}, {}) in level '{}' is outside bounds ({}x{})",
                            x, y, level.id, level.bounds.width_cells, level.bounds.height_cells
                        ),
                    ));
                }
                if let CellGraphicRef::Metatile(mt_id) = &cell.graphic {
                    if !level.metatiles.contains_key(mt_id) {
                        diags.push(ValidationDiagnostic::new(
                            ValidationErrorKind::UnknownMetatileInCell {
                                level_id: level.id.clone(),
                                metatile_id: mt_id.0.clone(),
                            },
                            format!(
                                "Cell ({}, {}) references unknown MetatileId '{}'",
                                x, y, mt_id
                            ),
                        ));
                    }
                }
            }
        }

        for (sp_key, spawn) in &level.spawns {
            if sp_key != &spawn.id || !spawn.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "level_spawn_id",
                        raw_id: spawn.id.0.clone(),
                    },
                    format!("Invalid SpawnId '{}' in level '{}'", spawn.id, level.id),
                ));
            }
        }

        for (obj_key, obj) in &level.objects {
            if obj_key != &obj.id || !obj.id.is_valid_format() {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::InvalidStableId {
                        context: "object_id",
                        raw_id: obj.id.0.clone(),
                    },
                    format!("Invalid ObjectId '{}' in level '{}'", obj.id, level.id),
                ));
            }
            for b in &obj.script_bindings {
                validate_single_binding(doc, b, diags);
            }
        }
    }
}

fn validate_transitions(doc: &WorldDocument, diags: &mut Vec<ValidationDiagnostic>) {
    for (key, tr) in &doc.transitions {
        if key != &tr.id || !tr.id.is_valid_format() {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::InvalidStableId {
                    context: "transition_id",
                    raw_id: tr.id.0.clone(),
                },
                format!("Invalid or mismatched TransitionId '{}'", tr.id),
            ));
        }

        match doc.nodes.get(&tr.from_node) {
            None => {
                diags.push(ValidationDiagnostic::new(
                    ValidationErrorKind::TransitionMissingSourceNode {
                        transition_id: tr.id.clone(),
                        from_node: tr.from_node.clone(),
                    },
                    format!(
                        "Transition '{}' source node '{}' does not exist",
                        tr.id, tr.from_node
                    ),
                ));
            }
            Some(src_node) => {
                if !src_node.ports.contains_key(&tr.from_port) {
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::TransitionMissingSourcePort {
                            transition_id: tr.id.clone(),
                            from_node: tr.from_node.clone(),
                            from_port: tr.from_port.clone(),
                        },
                        format!(
                            "Transition '{}' source port '{}' not found on node '{}'",
                            tr.id, tr.from_port, tr.from_node
                        ),
                    ));
                }
            }
        }

        if !doc.nodes.contains_key(&tr.to_node) {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::TransitionMissingTargetNode {
                    transition_id: tr.id.clone(),
                    to_node: tr.to_node.clone(),
                },
                format!(
                    "Transition '{}' target node '{}' does not exist",
                    tr.id, tr.to_node
                ),
            ));
        } else if !doc.node_has_spawn(&tr.to_node, &tr.to_spawn) {
            diags.push(ValidationDiagnostic::new(
                ValidationErrorKind::TransitionMissingTargetSpawn {
                    transition_id: tr.id.clone(),
                    to_node: tr.to_node.clone(),
                    to_spawn: tr.to_spawn.clone(),
                },
                format!(
                    "Transition '{}' target spawn '{}' does not exist on node '{}'",
                    tr.id, tr.to_spawn, tr.to_node
                ),
            ));
        }

        if let TransitionGuard::ScriptHandler { script, handler } = &tr.guard {
            match doc.scripts.get(script) {
                None => {
                    diags.push(ValidationDiagnostic::new(
                        ValidationErrorKind::InvalidTransitionGuard {
                            transition_id: tr.id.clone(),
                            script_id: script.clone(),
                            handler_id: handler.clone(),
                            reason: "referenced script is not registered",
                        },
                        format!(
                            "Transition '{}' guard references unknown script '{}'",
                            tr.id, script
                        ),
                    ));
                }
                Some(scr_doc) => match scr_doc.handlers.get(handler) {
                    None => {
                        diags.push(ValidationDiagnostic::new(
                            ValidationErrorKind::InvalidTransitionGuard {
                                transition_id: tr.id.clone(),
                                script_id: script.clone(),
                                handler_id: handler.clone(),
                                reason: "referenced handler is missing in script",
                            },
                            format!(
                                "Transition '{}' guard references missing handler '{}::{}'",
                                tr.id, script, handler
                            ),
                        ));
                    }
                    Some(sig) => {
                        if sig.event != ScriptEvent::OnRequest {
                            diags.push(ValidationDiagnostic::new(
                                ValidationErrorKind::InvalidTransitionGuard {
                                    transition_id: tr.id.clone(),
                                    script_id: script.clone(),
                                    handler_id: handler.clone(),
                                    reason: "transition guard handler must have event OnRequest",
                                },
                                format!(
                                    "Transition '{}' guard handler '{}::{}' is not on_request",
                                    tr.id, script, handler
                                ),
                            ));
                        }
                        if sig.return_type != ScriptValueType::Bool {
                            diags.push(ValidationDiagnostic::new(
                                ValidationErrorKind::InvalidTransitionGuard {
                                    transition_id: tr.id.clone(),
                                    script_id: script.clone(),
                                    handler_id: handler.clone(),
                                    reason: "transition guard handler must return bool",
                                },
                                format!(
                                    "Transition '{}' guard handler '{}::{}' must return bool",
                                    tr.id, script, handler
                                ),
                            ));
                        }
                    }
                },
            }
        }
    }
}

fn validate_single_binding(
    doc: &WorldDocument,
    binding: &ScriptBinding,
    diags: &mut Vec<ValidationDiagnostic>,
) {
    let owner_exists = match &binding.owner {
        OwnerRef::Game => true,
        OwnerRef::Node(nid) => doc.nodes.contains_key(nid),
        OwnerRef::Level(lid) => doc.levels.contains_key(lid),
        OwnerRef::Object {
            level_id,
            object_id,
        } => doc
            .levels
            .get(level_id)
            .map(|lv| lv.objects.contains_key(object_id))
            .unwrap_or(false),
        OwnerRef::Transition(tid) => doc.transitions.contains_key(tid),
    };

    if !owner_exists {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidScriptBinding {
                binding_id: binding.id.clone(),
                script_id: binding.script.clone(),
                handler_id: binding.handler.clone(),
                reason: "bound owner does not exist in WorldDocument",
            },
            format!("ScriptBinding '{}' references missing owner", binding.id),
        ));
    }

    let Some(script_doc) = doc.scripts.get(&binding.script) else {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidScriptBinding {
                binding_id: binding.id.clone(),
                script_id: binding.script.clone(),
                handler_id: binding.handler.clone(),
                reason: "referenced script does not exist",
            },
            format!(
                "ScriptBinding '{}' references unknown ScriptId '{}'",
                binding.id, binding.script
            ),
        ));
        return;
    };

    let Some(sig) = script_doc.handlers.get(&binding.handler) else {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidScriptBinding {
                binding_id: binding.id.clone(),
                script_id: binding.script.clone(),
                handler_id: binding.handler.clone(),
                reason: "referenced handler does not exist in script",
            },
            format!(
                "ScriptBinding '{}' references missing handler '{}::{}'",
                binding.id, binding.script, binding.handler
            ),
        ));
        return;
    };

    if sig.event != binding.event {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidScriptBinding {
                binding_id: binding.id.clone(),
                script_id: binding.script.clone(),
                handler_id: binding.handler.clone(),
                reason: "handler event does not match binding event",
            },
            format!(
                "ScriptBinding '{}' event mismatch for '{}::{}'",
                binding.id, binding.script, binding.handler
            ),
        ));
    }

    if binding.event == ScriptEvent::OnRequest && sig.return_type != ScriptValueType::Bool {
        diags.push(ValidationDiagnostic::new(
            ValidationErrorKind::InvalidScriptBinding {
                binding_id: binding.id.clone(),
                script_id: binding.script.clone(),
                handler_id: binding.handler.clone(),
                reason: "on_request handler must return bool",
            },
            format!(
                "ScriptBinding '{}' on_request handler '{}::{}' must return bool",
                binding.id, binding.script, binding.handler
            ),
        ));
    }
}


/// Validates that a script path is strictly workspace-relative inside `scripts/` and ends with `.ngscript`,
/// rejecting `..` traversal, absolute paths, drive prefixes, backslashes, or null bytes (`T14`).
pub fn validate_safe_script_rel_path(rel_path: &str) -> Result<(), &'static str> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() || trimmed != rel_path {
        return Err("path must not be empty or contain leading/trailing whitespace");
    }
    if trimmed.contains('\0') || trimmed.contains('\\') || trimmed.contains(':') {
        return Err("path must use forward slashes without drive prefixes or null bytes");
    }
    if trimmed.starts_with('/') {
        return Err("absolute paths are forbidden");
    }

    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() < 2 || parts[0] != "scripts" {
        return Err("script path must reside under 'scripts/' inside the workspace");
    }
    for segment in &parts {
        if segment.is_empty() || *segment == "." || *segment == ".." {
            return Err("parent/current directory traversal ('..' or '.') is forbidden");
        }
    }
    let file_name = *parts.last().unwrap_or(&"");
    if !file_name.ends_with(".ngscript") || file_name.len() <= ".ngscript".len() {
        return Err("script file must have '.ngscript' extension");
    }
    Ok(())
}
