use std::collections::{BTreeMap, BTreeSet};

use crate::levels::{ComponentData, PlacedObject, SpawnPoint, Transform2D};
use crate::world::commands::{bind_script, unbind_script};
use crate::world::ids::{
    BindingId, FlagId, GameplayProfileId, HandlerId, LevelId, NodeId, ObjectId, PortId, ScriptId,
    SpawnId, TransitionId,
};
use crate::world::model::{
    FlagDefinition, GameplayProfile, OwnerRef, ScriptEvent, TransitionGuard, WorldDocument,
};
use crate::world::validation::validate_world_document;

/// Honest execution capability marker for `ScriptBinding` prior to `W6`/`W7` (`W5 #5`, `T30`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingExecutionStatus {
    NotExecutableYetUntilW6W7,
}

impl BindingExecutionStatus {
    pub fn banner_label(self) -> &'static str {
        match self {
            Self::NotExecutableYetUntilW6W7 => {
                "NOT EXECUTABLE YET (Pending W6 NGScript compiler & W7 Native C Runtime)"
            }
        }
    }
}

/// Generic composable archetype presets (zero commercial-game-specific structs `W5 #2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenericObjectPreset {
    Player,
    Enemy,
    Npc,
    Portal,
    TriggerZone,
    ProjectileTemplate,
}

impl GenericObjectPreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::Player,
            Self::Enemy,
            Self::Npc,
            Self::Portal,
            Self::TriggerZone,
            Self::ProjectileTemplate,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "Player (Controller + Movement + Collider + Health)",
            Self::Enemy => "Enemy (Movement + Collider + Health)",
            Self::Npc => "NPC (Collider + Dialogue)",
            Self::Portal => "Portal (TriggerRegion + Portal PortId)",
            Self::TriggerZone => "Trigger Zone (TriggerRegion)",
            Self::ProjectileTemplate => "Projectile (Movement + Collider + Projectile)",
        }
    }

    pub fn default_tag(self) -> &'static str {
        match self {
            Self::Player => "Player",
            Self::Enemy => "Enemy",
            Self::Npc => "NPC",
            Self::Portal => "Portal",
            Self::TriggerZone => "Trigger",
            Self::ProjectileTemplate => "Projectile",
        }
    }

    pub fn build_default_components(self, default_port: Option<PortId>) -> Vec<ComponentData> {
        match self {
            Self::Player => vec![
                ComponentData::PlayerController {
                    player_index: 0,
                    jump_impulse: 5.5,
                },
                ComponentData::Movement {
                    max_speed_x: 2.5,
                    max_speed_y: 6.0,
                    gravity_scale: 1.0,
                },
                ComponentData::Collider {
                    solid: true,
                    offset_x: 2.0,
                    offset_y: 2.0,
                    width: 12.0,
                    height: 14.0,
                },
                ComponentData::Health {
                    current: 100,
                    max: 100,
                },
            ],
            Self::Enemy => vec![
                ComponentData::Movement {
                    max_speed_x: 1.5,
                    max_speed_y: 5.0,
                    gravity_scale: 1.0,
                },
                ComponentData::Collider {
                    solid: true,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    width: 16.0,
                    height: 16.0,
                },
                ComponentData::Health {
                    current: 50,
                    max: 50,
                },
            ],
            Self::Npc => vec![
                ComponentData::Collider {
                    solid: true,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    width: 16.0,
                    height: 16.0,
                },
                ComponentData::Npc {
                    dialogue_key: Some("npc_greeting_01".to_string()),
                },
            ],
            Self::Portal => {
                let mut comps = vec![ComponentData::TriggerRegion {
                    width: 16.0,
                    height: 24.0,
                    repeatable: true,
                }];
                if let Some(pid) = default_port {
                    comps.push(ComponentData::Portal { port_id: pid });
                }
                comps
            }
            Self::TriggerZone => vec![ComponentData::TriggerRegion {
                width: 32.0,
                height: 32.0,
                repeatable: false,
            }],
            Self::ProjectileTemplate => vec![
                ComponentData::Movement {
                    max_speed_x: 4.0,
                    max_speed_y: 4.0,
                    gravity_scale: 0.0,
                },
                ComponentData::Collider {
                    solid: false,
                    offset_x: 2.0,
                    offset_y: 2.0,
                    width: 8.0,
                    height: 8.0,
                },
                ComponentData::Projectile {
                    damage: 10,
                    lifetime_frames: 120,
                    tag: "PlayerProjectile".to_string(),
                },
            ],
        }
    }
}

/// Resolved destination of a `PlacedObject` carrying `ComponentData::Portal` (`T27`).
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPortalTarget {
    pub transition_id: TransitionId,
    pub from_node: NodeId,
    pub from_port: PortId,
    pub to_node: NodeId,
    pub to_level: Option<LevelId>,
    pub to_spawn: SpawnId,
    pub spawn_point: SpawnPoint,
    pub guard: TransitionGuard,
}

/// Persistent global game state preserved across `GameplayProfile` / node transitions (`T29`).
#[derive(Clone, Debug, PartialEq)]
pub struct DeclarativeSessionState {
    pub current_node: NodeId,
    pub active_profile_id: GameplayProfileId,
    pub active_profile: GameplayProfile,
    pub player_x: f32,
    pub player_y: f32,
    pub global_flags: BTreeMap<FlagId, bool>,
    pub inventory_items: BTreeSet<String>,
}

/// UI and command controller for placing and inspecting `PlacedObject`s, components, portals, and bindings (`W5`).
pub struct ObjectInspectorState {
    pub selected_object_id: Option<ObjectId>,
    pub new_object_id: String,
    pub new_object_name: String,
    pub new_object_preset: GenericObjectPreset,
    pub portal_port_choice: String,
    pub bind_event: ScriptEvent,
    pub bind_script_id: String,
    pub bind_handler_id: String,
    pub new_flag_id: String,
    pub new_flag_name: String,
    pub new_flag_default: bool,
    pub last_diagnostic: Option<String>,
    pub last_info_banner: Option<String>,
}

impl Default for ObjectInspectorState {
    fn default() -> Self {
        Self {
            selected_object_id: None,
            new_object_id: "obj_entity_01".to_string(),
            new_object_name: "New Object".to_string(),
            new_object_preset: GenericObjectPreset::Enemy,
            portal_port_choice: "exit_east".to_string(),
            bind_event: ScriptEvent::OnUpdate,
            bind_script_id: String::new(),
            bind_handler_id: "on_update".to_string(),
            new_flag_id: "flg_quest_01".to_string(),
            new_flag_name: "Quest Flag".to_string(),
            new_flag_default: false,
            last_diagnostic: None,
            last_info_banner: None,
        }
    }
}

fn lookup_spawn_point(
    world: &WorldDocument,
    node_id: &NodeId,
    spawn_id: &SpawnId,
) -> Option<SpawnPoint> {
    let node = world.nodes.get(node_id)?;
    if let Some(sp) = node.spawns.get(spawn_id) {
        return Some(sp.clone());
    }
    if let Some(lv_id) = &node.level_id {
        if let Some(lv) = world.levels.get(lv_id) {
            if let Some(sp) = lv.spawns.get(spawn_id) {
                return Some(sp.clone());
            }
        }
    }
    None
}

impl ObjectInspectorState {
    pub fn place_object(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object: PlacedObject,
    ) -> Result<ObjectId, String> {
        if !object.id.is_valid_format() {
            let msg = format!("ObjectId invalido: '{}'", object.id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        let mut snapshot = world.clone();
        let lv = snapshot.levels.get_mut(level_id).ok_or_else(|| {
            let m = format!("Nivel '{}' no existe.", level_id);
            self.last_diagnostic = Some(m.clone());
            m
        })?;
        if lv.objects.contains_key(&object.id) {
            let msg = format!(
                "El objeto '{}' ya existe en el nivel '{}'.",
                object.id, level_id
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        let id = object.id.clone();
        lv.objects.insert(id.clone(), object);

        if let Err(diags) = validate_world_document(&snapshot) {
            let msgs: Vec<String> = diags.into_iter().map(|d| d.message).collect();
            let msg = format!("Objeto rechazado por validacion: {}", msgs.join("; "));
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        *world = snapshot;
        self.selected_object_id = Some(id.clone());
        self.last_diagnostic = None;
        self.last_info_banner = Some(format!("Objeto '{}' colocado en '{}'.", id, level_id));
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn place_preset_object(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: ObjectId,
        display_name: &str,
        preset: GenericObjectPreset,
        x: f32,
        y: f32,
    ) -> Result<ObjectId, String> {
        // If placing a Portal preset, pick a valid PortId on the owner node if available.
        let owner_port = world
            .nodes
            .values()
            .find(|n| n.level_id.as_ref() == Some(level_id))
            .and_then(|n| {
                let wanted = PortId::new(self.portal_port_choice.trim());
                if n.ports.contains_key(&wanted) {
                    Some(wanted)
                } else {
                    n.ports.keys().next().cloned()
                }
            });

        let obj = PlacedObject {
            id: object_id,
            display_name: if display_name.trim().is_empty() {
                preset.default_tag().to_string()
            } else {
                display_name.trim().to_string()
            },
            asset: None,
            transform: Transform2D {
                x,
                y,
                width: 16.0,
                height: if preset == GenericObjectPreset::Portal {
                    24.0
                } else {
                    16.0
                },
            },
            tag: Some(preset.default_tag().to_string()),
            components: preset.build_default_components(owner_port),
            script_bindings: Vec::new(),
        };
        self.place_object(world, level_id, obj)
    }

    pub fn delete_placed_object(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: &ObjectId,
    ) -> Result<(), String> {
        if let Some(b) = world.bindings.values().find(|b| {
            b.owner
                == OwnerRef::Object {
                    level_id: level_id.clone(),
                    object_id: object_id.clone(),
                }
        }) {
            let msg = format!(
                "No se puede eliminar '{}': tiene activo el ScriptBinding '{}'. Desvinculalo primero.",
                object_id, b.id
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        let lv = world
            .levels
            .get_mut(level_id)
            .ok_or_else(|| format!("Nivel '{}' no encontrado.", level_id))?;
        if lv.objects.remove(object_id).is_none() {
            let msg = format!("Objeto '{}' no existe en '{}'.", object_id, level_id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        if self.selected_object_id.as_ref() == Some(object_id) {
            self.selected_object_id = None;
        }
        self.last_diagnostic = None;
        Ok(())
    }

    pub fn set_object_components(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: &ObjectId,
        components: Vec<ComponentData>,
    ) -> Result<(), String> {
        let mut snapshot = world.clone();
        let obj = snapshot
            .levels
            .get_mut(level_id)
            .and_then(|lv| lv.objects.get_mut(object_id))
            .ok_or_else(|| format!("Objeto '{}' no encontrado en '{}'.", object_id, level_id))?;
        obj.components = components;

        if let Err(diags) = validate_world_document(&snapshot) {
            let msgs: Vec<String> = diags.into_iter().map(|d| d.message).collect();
            let msg = format!("Componentes invalidos: {}", msgs.join("; "));
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        *world = snapshot;
        self.last_diagnostic = None;
        Ok(())
    }

    pub fn update_object_transform(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: &ObjectId,
        transform: Transform2D,
    ) -> Result<(), String> {
        if transform.width <= 0.0 || transform.height <= 0.0 {
            let msg = "Ancho y alto de Transform2D deben ser mayores a 0.".to_string();
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        let obj = world
            .levels
            .get_mut(level_id)
            .and_then(|lv| lv.objects.get_mut(object_id))
            .ok_or_else(|| format!("Objeto '{}' no encontrado.", object_id))?;
        obj.transform = transform;
        self.last_diagnostic = None;
        Ok(())
    }

    /// Binds a validated `ScriptId::HandlerId` to an object event (`T30`).
    /// Never invents a fake callback when the script is missing, and returns an explicit
    /// `NotExecutableYetUntilW6W7` capability status on valid declarative bindings (`W5 #5`).
    #[allow(clippy::too_many_arguments)]
    pub fn bind_object_script_handler(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: &ObjectId,
        binding_id: BindingId,
        event: ScriptEvent,
        script_id: ScriptId,
        handler_id: HandlerId,
    ) -> Result<BindingExecutionStatus, String> {
        let owner = OwnerRef::Object {
            level_id: level_id.clone(),
            object_id: object_id.clone(),
        };
        match bind_script(
            world,
            binding_id.clone(),
            owner,
            event,
            script_id.clone(),
            handler_id.clone(),
        ) {
            Ok(_) => {
                // Mirror reference in `object.script_bindings` for quick object-local inspection
                if let Some(b_val) = world.bindings.get(&binding_id).cloned() {
                    if let Some(obj) = world
                        .levels
                        .get_mut(level_id)
                        .and_then(|lv| lv.objects.get_mut(object_id))
                    {
                        obj.script_bindings.push(b_val);
                    }
                }
                let status = BindingExecutionStatus::NotExecutableYetUntilW6W7;
                self.last_diagnostic = None;
                self.last_info_banner = Some(format!(
                    "Binding '{}::{}' registrado — {}",
                    script_id,
                    handler_id,
                    status.banner_label()
                ));
                Ok(status)
            }
            Err(e) => {
                let msg = format!(
                    "Error enlazando script '{}::{}': {:?}",
                    script_id, handler_id, e
                );
                self.last_diagnostic = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub fn unbind_object_script_handler(
        &mut self,
        world: &mut WorldDocument,
        level_id: &LevelId,
        object_id: &ObjectId,
        binding_id: &BindingId,
    ) -> Result<(), String> {
        unbind_script(world, binding_id).map_err(|e| format!("{e:?}"))?;
        if let Some(obj) = world
            .levels
            .get_mut(level_id)
            .and_then(|lv| lv.objects.get_mut(object_id))
        {
            obj.script_bindings.retain(|b| &b.id != binding_id);
        }
        Ok(())
    }

    /// Resolves a `PlacedObject` carrying `ComponentData::Portal { port_id }` on `from_node_id`
    /// to its exact `WorldTransition`, target `NodeId`, `SpawnId`, and `SpawnPoint` (`T27`).
    pub fn resolve_portal_object_destination(
        world: &WorldDocument,
        from_node_id: &NodeId,
        object_id: &ObjectId,
    ) -> Result<ResolvedPortalTarget, String> {
        let from_node = world
            .nodes
            .get(from_node_id)
            .ok_or_else(|| format!("Nodo origen '{}' no existe.", from_node_id))?;
        let lv_id = from_node
            .level_id
            .as_ref()
            .ok_or_else(|| format!("Nodo '{}' no tiene LevelId vinculado.", from_node_id))?;
        let lv = world
            .levels
            .get(lv_id)
            .ok_or_else(|| format!("Nivel '{}' no existe.", lv_id))?;
        let obj = lv
            .objects
            .get(object_id)
            .ok_or_else(|| format!("Objeto '{}' no existe en '{}'.", object_id, lv_id))?;

        let port_id = obj
            .components
            .iter()
            .find_map(|c| match c {
                ComponentData::Portal { port_id } => Some(port_id.clone()),
                _ => None,
            })
            .ok_or_else(|| format!("El objeto '{}' no posee ComponentData::Portal.", object_id))?;

        let tr = world
            .transitions
            .values()
            .find(|t| &t.from_node == from_node_id && t.from_port == port_id)
            .ok_or_else(|| {
                format!(
                    "No hay ninguna WorldTransition conectada desde '{}.{}'.",
                    from_node_id, port_id
                )
            })?;

        let spawn_point = lookup_spawn_point(world, &tr.to_node, &tr.to_spawn).ok_or_else(|| {
            format!(
                "Spawn '{}' no encontrado en el nodo destino '{}'.",
                tr.to_spawn, tr.to_node
            )
        })?;
        let to_level = world.nodes.get(&tr.to_node).and_then(|n| n.level_id.clone());

        Ok(ResolvedPortalTarget {
            transition_id: tr.id.clone(),
            from_node: tr.from_node.clone(),
            from_port: tr.from_port.clone(),
            to_node: tr.to_node.clone(),
            to_level,
            to_spawn: tr.to_spawn.clone(),
            spawn_point,
            guard: tr.guard.clone(),
        })
    }

    /// Safely deletes a `PortId` from `node_id` only if no `WorldTransition` or `PlacedObject`
    /// (`ComponentData::Portal`) references it (`W5 #6`, `T27`).
    pub fn delete_node_port_checked(
        &mut self,
        world: &mut WorldDocument,
        node_id: &NodeId,
        port_id: &PortId,
    ) -> Result<(), String> {
        if let Some(tr) = world
            .transitions
            .values()
            .find(|t| &t.from_node == node_id && &t.from_port == port_id)
        {
            let msg = format!(
                "No se puede borrar el puerto '{}': esta conectado por la transicion '{}'.",
                port_id, tr.id
            );
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }

        if let Some(lv_id) = world.nodes.get(node_id).and_then(|n| n.level_id.clone()) {
            if let Some(lv) = world.levels.get(&lv_id) {
                for obj in lv.objects.values() {
                    if obj
                        .components
                        .iter()
                        .any(|c| matches!(c, ComponentData::Portal { port_id: p } if p == port_id))
                    {
                        let msg = format!(
                            "No se puede borrar el puerto '{}': el objeto '{}' en '{}' lo referencia.",
                            port_id, obj.id, lv_id
                        );
                        self.last_diagnostic = Some(msg.clone());
                        return Err(msg);
                    }
                }
            }
        }

        let node = world
            .nodes
            .get_mut(node_id)
            .ok_or_else(|| format!("Nodo '{}' no existe.", node_id))?;
        if node.ports.remove(port_id).is_none() {
            return Err(format!("Puerto '{}' no existe en '{}'.", port_id, node_id));
        }
        self.last_diagnostic = None;
        Ok(())
    }

    pub fn register_global_flag(
        &mut self,
        world: &mut WorldDocument,
        flag_id: FlagId,
        display_name: &str,
        default_value: bool,
    ) -> Result<(), String> {
        if !flag_id.is_valid_format() || world.flags.contains_key(&flag_id) {
            let msg = format!("FlagId '{}' invalido o duplicado.", flag_id);
            self.last_diagnostic = Some(msg.clone());
            return Err(msg);
        }
        world.flags.insert(
            flag_id.clone(),
            FlagDefinition {
                id: flag_id,
                display_name: display_name.trim().to_string(),
                default_value,
            },
        );
        self.last_diagnostic = None;
        Ok(())
    }

    /// Initializes declarative runtime/profile state at `(start_node, start_spawn)` (`T29`).
    pub fn init_declarative_session(
        world: &WorldDocument,
        start_node: &NodeId,
        start_spawn: &SpawnId,
    ) -> Result<DeclarativeSessionState, String> {
        let gp_id = world
            .resolve_effective_gameplay_profile(start_node)
            .ok_or_else(|| format!("Nodo '{}' no existe.", start_node))?;
        let profile = world
            .profiles
            .get(&gp_id)
            .cloned()
            .ok_or_else(|| format!("GameplayProfile '{}' no existe.", gp_id))?;
        let sp = lookup_spawn_point(world, start_node, start_spawn).ok_or_else(|| {
            format!(
                "Spawn inicial '{}' no encontrado en '{}'.",
                start_spawn, start_node
            )
        })?;

        let mut global_flags = BTreeMap::new();
        for (fid, fdef) in &world.flags {
            global_flags.insert(fid.clone(), fdef.default_value);
        }

        Ok(DeclarativeSessionState {
            current_node: start_node.clone(),
            active_profile_id: gp_id,
            active_profile: profile,
            player_x: sp.x_px,
            player_y: sp.y_px,
            global_flags,
            inventory_items: BTreeSet::new(),
        })
    }

    /// Re-initializes active `GameplayProfile` systems when transitioning to another node (`SideScroll -> TopDown`)
    /// while preserving persistent `global_flags` and `inventory_items` (`T29`).
    pub fn apply_declarative_transition(
        world: &WorldDocument,
        session: &mut DeclarativeSessionState,
        transition_id: &TransitionId,
    ) -> Result<(), String> {
        let tr = world
            .transitions
            .get(transition_id)
            .ok_or_else(|| format!("Transicion '{}' no existe.", transition_id))?;
        if tr.from_node != session.current_node {
            return Err(format!(
                "La transicion '{}' parte de '{}', pero el nodo activo es '{}'.",
                transition_id, tr.from_node, session.current_node
            ));
        }

        let target_gp_id = world
            .resolve_effective_gameplay_profile(&tr.to_node)
            .ok_or_else(|| format!("Nodo destino '{}' no existe.", tr.to_node))?;
        let target_profile = world
            .profiles
            .get(&target_gp_id)
            .cloned()
            .ok_or_else(|| format!("Perfil '{}' no existe.", target_gp_id))?;
        let sp = lookup_spawn_point(world, &tr.to_node, &tr.to_spawn).ok_or_else(|| {
            format!(
                "Spawn destino '{}' no existe en '{}'.",
                tr.to_spawn, tr.to_node
            )
        })?;

        session.current_node = tr.to_node.clone();
        session.active_profile_id = target_gp_id;
        session.active_profile = target_profile;
        session.player_x = sp.x_px;
        session.player_y = sp.y_px;
        // `session.global_flags` and `session.inventory_items` are intentionally preserved!
        Ok(())
    }
}
