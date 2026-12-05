use std::collections::BTreeMap;

use crate::levels::{LevelDefinition, SpawnPoint};
use crate::world::ids::{
    BindingId, GameplayProfileId, HandlerId, LevelId, NodeId, PortId, ScriptId, SpawnId,
    TransitionId,
};
use crate::world::model::{
    ActivationKind, GameplayProfile, NodeKind, OwnerRef, PortDefinition, ScriptBinding,
    ScriptDocumentRef, ScriptEvent, SourceEvidence, TransitionGuard, WorldDocument, WorldNode,
    WorldTransition,
};
use crate::world::validation::{validate_world_document, ValidationDiagnostic};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldCommandError {
    DuplicateNodeId(NodeId),
    NodeNotFound(NodeId),
    CannotDeleteRoot(NodeId),
    CannotMoveRoot(NodeId),
    CannotCreateAdditionalRoot(NodeId),
    NodeReferencedByTransition {
        node_id: NodeId,
        transition_id: TransitionId,
    },
    NodeReferencedByBinding {
        node_id: NodeId,
        binding_id: BindingId,
    },
    NodeHasChildren {
        node_id: NodeId,
        child_count: usize,
    },
    DuplicateLevelId(LevelId),
    LevelNotFound(LevelId),
    DuplicateTransitionId(TransitionId),
    TransitionNotFound(TransitionId),
    DuplicatePortId {
        node_id: NodeId,
        port_id: PortId,
    },
    DuplicateSpawnId {
        owner: String,
        spawn_id: SpawnId,
    },
    DuplicateProfileId(GameplayProfileId),
    DuplicateScriptId(ScriptId),
    DuplicateBindingId(BindingId),
    BindingNotFound(BindingId),
    ValidationFailed(Vec<ValidationDiagnostic>),
}

/// Applies `mutation` on a transactional snapshot of `doc`, committing only if
/// `validate_world_document` passes (`T03`, `T06`, `T07`, `T10`).
fn execute_transactional<T, F>(doc: &mut WorldDocument, mutation: F) -> Result<T, WorldCommandError>
where
    F: FnOnce(&mut WorldDocument) -> Result<T, WorldCommandError>,
{
    let mut working = doc.clone();
    let out = mutation(&mut working)?;
    validate_world_document(&working).map_err(WorldCommandError::ValidationFailed)?;
    *doc = working;
    Ok(out)
}

pub fn create_node(
    doc: &mut WorldDocument,
    id: NodeId,
    parent_id: NodeId,
    kind: NodeKind,
    display_name: impl Into<String>,
) -> Result<NodeId, WorldCommandError> {
    let display_name = display_name.into();
    execute_transactional(doc, |w| {
        if kind == NodeKind::Root {
            return Err(WorldCommandError::CannotCreateAdditionalRoot(id));
        }
        if w.nodes.contains_key(&id) {
            return Err(WorldCommandError::DuplicateNodeId(id));
        }
        if !w.nodes.contains_key(&parent_id) {
            return Err(WorldCommandError::NodeNotFound(parent_id));
        }
        let node = WorldNode {
            id: id.clone(),
            parent_id: Some(parent_id),
            kind,
            display_name,
            level_id: None,
            gameplay_override: None,
            ports: BTreeMap::new(),
            spawns: BTreeMap::new(),
            source: SourceEvidence::authored(),
        };
        w.nodes.insert(id.clone(), node);
        Ok(id)
    })
}

pub fn rename_node(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    new_name: impl Into<String>,
) -> Result<(), WorldCommandError> {
    let new_name = new_name.into();
    execute_transactional(doc, |w| {
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        node.display_name = new_name;
        Ok(())
    })
}

pub fn move_node(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    new_parent_id: NodeId,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        if node_id == &w.root_node {
            return Err(WorldCommandError::CannotMoveRoot(node_id.clone()));
        }
        if !w.nodes.contains_key(&new_parent_id) {
            return Err(WorldCommandError::NodeNotFound(new_parent_id));
        }
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        node.parent_id = Some(new_parent_id);
        Ok(())
    })
}

pub fn delete_node(doc: &mut WorldDocument, node_id: &NodeId) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        if node_id == &w.root_node {
            return Err(WorldCommandError::CannotDeleteRoot(node_id.clone()));
        }
        if !w.nodes.contains_key(node_id) {
            return Err(WorldCommandError::NodeNotFound(node_id.clone()));
        }

        let child_count = w
            .nodes
            .values()
            .filter(|n| n.parent_id.as_ref() == Some(node_id))
            .count();
        if child_count > 0 {
            return Err(WorldCommandError::NodeHasChildren {
                node_id: node_id.clone(),
                child_count,
            });
        }

        if let Some(tr) = w
            .transitions
            .values()
            .find(|t| &t.from_node == node_id || &t.to_node == node_id)
        {
            return Err(WorldCommandError::NodeReferencedByTransition {
                node_id: node_id.clone(),
                transition_id: tr.id.clone(),
            });
        }

        if let Some(b) = w
            .bindings
            .values()
            .find(|b| b.owner == OwnerRef::Node(node_id.clone()))
        {
            return Err(WorldCommandError::NodeReferencedByBinding {
                node_id: node_id.clone(),
                binding_id: b.id.clone(),
            });
        }

        w.nodes.remove(node_id);
        w.view_layout.node_positions.remove(node_id);
        Ok(())
    })
}

pub fn register_level(
    doc: &mut WorldDocument,
    level: LevelDefinition,
) -> Result<LevelId, WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.levels.contains_key(&level.id) {
            return Err(WorldCommandError::DuplicateLevelId(level.id));
        }
        let id = level.id.clone();
        w.levels.insert(id.clone(), level);
        Ok(id)
    })
}

pub fn attach_level(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    level_id: LevelId,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        if !w.levels.contains_key(&level_id) {
            return Err(WorldCommandError::LevelNotFound(level_id));
        }
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        node.level_id = Some(level_id);
        Ok(())
    })
}

pub fn add_node_port(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    port_id: PortId,
    display_name: impl Into<String>,
) -> Result<(), WorldCommandError> {
    let display_name = display_name.into();
    execute_transactional(doc, |w| {
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        if node.ports.contains_key(&port_id) {
            return Err(WorldCommandError::DuplicatePortId {
                node_id: node_id.clone(),
                port_id,
            });
        }
        node.ports.insert(
            port_id.clone(),
            PortDefinition {
                id: port_id,
                display_name,
            },
        );
        Ok(())
    })
}

pub fn add_level_spawn(
    doc: &mut WorldDocument,
    level_id: &LevelId,
    spawn: SpawnPoint,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        let level = w
            .levels
            .get_mut(level_id)
            .ok_or_else(|| WorldCommandError::LevelNotFound(level_id.clone()))?;
        if level.spawns.contains_key(&spawn.id) {
            return Err(WorldCommandError::DuplicateSpawnId {
                owner: format!("level:{}", level_id),
                spawn_id: spawn.id,
            });
        }
        level.spawns.insert(spawn.id.clone(), spawn);
        Ok(())
    })
}

pub fn add_node_spawn(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    spawn: SpawnPoint,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        if node.spawns.contains_key(&spawn.id) {
            return Err(WorldCommandError::DuplicateSpawnId {
                owner: format!("node:{}", node_id),
                spawn_id: spawn.id,
            });
        }
        node.spawns.insert(spawn.id.clone(), spawn);
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
pub fn connect_nodes(
    doc: &mut WorldDocument,
    id: TransitionId,
    from_node: NodeId,
    from_port: PortId,
    to_node: NodeId,
    to_spawn: SpawnId,
    activation: ActivationKind,
    guard: TransitionGuard,
) -> Result<TransitionId, WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.transitions.contains_key(&id) {
            return Err(WorldCommandError::DuplicateTransitionId(id));
        }
        let tr = WorldTransition {
            id: id.clone(),
            from_node,
            from_port,
            to_node,
            to_spawn,
            activation,
            guard,
            source: SourceEvidence::authored(),
        };
        w.transitions.insert(id.clone(), tr);
        Ok(id)
    })
}

pub fn disconnect_transition(
    doc: &mut WorldDocument,
    transition_id: &TransitionId,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.transitions.remove(transition_id).is_none() {
            return Err(WorldCommandError::TransitionNotFound(transition_id.clone()));
        }
        Ok(())
    })
}

pub fn register_gameplay_profile(
    doc: &mut WorldDocument,
    profile: GameplayProfile,
) -> Result<GameplayProfileId, WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.profiles.contains_key(&profile.id) {
            return Err(WorldCommandError::DuplicateProfileId(profile.id));
        }
        let id = profile.id.clone();
        w.profiles.insert(id.clone(), profile);
        Ok(id)
    })
}

pub fn set_node_gameplay_override(
    doc: &mut WorldDocument,
    node_id: &NodeId,
    override_profile: Option<GameplayProfileId>,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        let node = w
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| WorldCommandError::NodeNotFound(node_id.clone()))?;
        node.gameplay_override = override_profile;
        Ok(())
    })
}

pub fn register_script(
    doc: &mut WorldDocument,
    script: ScriptDocumentRef,
) -> Result<ScriptId, WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.scripts.contains_key(&script.id) {
            return Err(WorldCommandError::DuplicateScriptId(script.id));
        }
        let id = script.id.clone();
        w.scripts.insert(id.clone(), script);
        Ok(id)
    })
}

pub fn bind_script(
    doc: &mut WorldDocument,
    binding_id: BindingId,
    owner: OwnerRef,
    event: ScriptEvent,
    script: ScriptId,
    handler: HandlerId,
) -> Result<BindingId, WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.bindings.contains_key(&binding_id) {
            return Err(WorldCommandError::DuplicateBindingId(binding_id));
        }
        let b = ScriptBinding {
            id: binding_id.clone(),
            owner,
            event,
            script,
            handler,
        };
        w.bindings.insert(binding_id.clone(), b);
        Ok(binding_id)
    })
}

pub fn unbind_script(
    doc: &mut WorldDocument,
    binding_id: &BindingId,
) -> Result<(), WorldCommandError> {
    execute_transactional(doc, |w| {
        if w.bindings.remove(binding_id).is_none() {
            return Err(WorldCommandError::BindingNotFound(binding_id.clone()));
        }
        Ok(())
    })
}
