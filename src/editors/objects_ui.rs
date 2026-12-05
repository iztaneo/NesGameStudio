use eframe::egui::{self, Color32, RichText, Vec2};

use crate::editors::object_actions::{
    BindingExecutionStatus, GenericObjectPreset, ObjectInspectorState,
};
use crate::levels::ComponentData;
use crate::project::NgsProject;
use crate::world::ids::{FlagId, HandlerId, LevelId, NodeId, ObjectId, PortId, ScriptId};
use crate::world::model::ScriptEvent;

impl ObjectInspectorState {
    pub fn render_objects_and_scripts_tab(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut NgsProject,
        active_lv_id: &LevelId,
        bound_node_id: Option<&NodeId>,
    ) {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

        if let Some(err) = &self.last_diagnostic {
            ui.colored_label(Color32::from_rgb(255, 115, 115), err);
        } else if let Some(info) = &self.last_info_banner {
            ui.colored_label(Color32::from_rgb(130, 230, 170), info);
        }

        egui::ScrollArea::vertical()
            .id_salt("w5_objects_inspector_scroll")
            .show(ui, |ui| {
                // 1. Place new object from generic component preset
                ui.label(RichText::new("Colocar Objeto (Componentes Genericos)").strong());
                egui::ComboBox::from_id_salt("w5_preset_combo")
                    .selected_text(self.new_object_preset.default_tag())
                    .show_ui(ui, |ui| {
                        for &p in GenericObjectPreset::all() {
                            ui.selectable_value(&mut self.new_object_preset, p, p.label());
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_object_id).desired_width(105.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_object_name).desired_width(120.0),
                    );
                });
                if self.new_object_preset == GenericObjectPreset::Portal {
                    ui.horizontal(|ui| {
                        ui.label("PortId salida:");
                        ui.text_edit_singleline(&mut self.portal_port_choice);
                    });
                }
                if ui.button("+ Colocar en el Mapa").clicked() {
                    let oid = ObjectId::new(self.new_object_id.trim());
                    let name = self.new_object_name.clone();
                    let preset = self.new_object_preset;
                    if self
                        .place_preset_object(
                            &mut project.world,
                            active_lv_id,
                            oid,
                            &name,
                            preset,
                            96.0,
                            144.0,
                        )
                        .is_ok()
                    {
                        project.auto_sync_workspace();
                    }
                }

                ui.separator();
                // 2. Objects list in active level
                ui.label(RichText::new("Objetos en este Nivel").strong());
                let obj_ids: Vec<(ObjectId, String)> = project
                    .world
                    .levels
                    .get(active_lv_id)
                    .map(|lv| {
                        lv.objects
                            .values()
                            .map(|o| (o.id.clone(), o.display_name.clone()))
                            .collect()
                    })
                    .unwrap_or_default();

                if obj_ids.is_empty() {
                    ui.weak("Ningun objeto colocado en este nivel.");
                }
                for (oid, oname) in &obj_ids {
                    let is_sel = self.selected_object_id.as_ref() == Some(oid);
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(is_sel, format!("{} ({})", oname, oid))
                            .clicked()
                        {
                            self.selected_object_id = Some(oid.clone());
                        }
                        if ui.small_button("Eliminar").clicked()
                            && self
                                .delete_placed_object(&mut project.world, active_lv_id, oid)
                                .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    });
                }

                // 3. Selected object Component Inspector + Portal Resolution + ScriptBinding
                let Some(sel_oid) = self.selected_object_id.clone() else {
                    ui.separator();
                    self.render_global_flags_section(ui, project);
                    return;
                };
                let Some(mut obj_snapshot) = project
                    .world
                    .levels
                    .get(active_lv_id)
                    .and_then(|lv| lv.objects.get(&sel_oid))
                    .cloned()
                else {
                    return;
                };

                ui.separator();
                ui.label(
                    RichText::new(format!("Inspector: {} ({})", obj_snapshot.display_name, sel_oid))
                        .strong()
                        .color(Color32::from_rgb(130, 220, 255)),
                );

                // Transform2D
                let mut tf = obj_snapshot.transform;
                let mut tf_changed = false;
                ui.horizontal(|ui| {
                    tf_changed |= ui.add(egui::DragValue::new(&mut tf.x).prefix("X:")).changed();
                    tf_changed |= ui.add(egui::DragValue::new(&mut tf.y).prefix("Y:")).changed();
                    tf_changed |= ui
                        .add(egui::DragValue::new(&mut tf.width).range(1.0..=512.0).prefix("W:"))
                        .changed();
                    tf_changed |= ui
                        .add(egui::DragValue::new(&mut tf.height).range(1.0..=512.0).prefix("H:"))
                        .changed();
                });
                if tf_changed
                    && self
                        .update_object_transform(&mut project.world, active_lv_id, &sel_oid, tf)
                        .is_ok()
                {
                    project.auto_sync_workspace();
                }

                // Typed Component Editors
                let mut comps_changed = false;
                for comp in &mut obj_snapshot.components {
                    ui.group(|ui| match comp {
                        ComponentData::Movement {
                            max_speed_x,
                            max_speed_y,
                            gravity_scale,
                        } => {
                            ui.label(RichText::new("Movement").strong());
                            ui.horizontal(|ui| {
                                comps_changed |= ui
                                    .add(egui::DragValue::new(max_speed_x).speed(0.1).prefix("Vx:"))
                                    .changed();
                                comps_changed |= ui
                                    .add(egui::DragValue::new(max_speed_y).speed(0.1).prefix("Vy:"))
                                    .changed();
                                comps_changed |= ui
                                    .add(
                                        egui::DragValue::new(gravity_scale)
                                            .speed(0.05)
                                            .prefix("Grav:"),
                                    )
                                    .changed();
                            });
                        }
                        ComponentData::Collider {
                            solid,
                            offset_x,
                            offset_y,
                            width,
                            height,
                        } => {
                            ui.label(RichText::new("Collider").strong());
                            ui.horizontal(|ui| {
                                comps_changed |= ui.checkbox(solid, "Solid").changed();
                                comps_changed |=
                                    ui.add(egui::DragValue::new(width).prefix("W:")).changed();
                                comps_changed |=
                                    ui.add(egui::DragValue::new(height).prefix("H:")).changed();
                            });
                            let _ = (offset_x, offset_y);
                        }
                        ComponentData::Health { current, max } => {
                            ui.label(RichText::new("Health").strong());
                            ui.horizontal(|ui| {
                                comps_changed |=
                                    ui.add(egui::DragValue::new(current).prefix("HP:")).changed();
                                comps_changed |=
                                    ui.add(egui::DragValue::new(max).prefix("Max:")).changed();
                            });
                        }
                        ComponentData::PlayerController {
                            player_index,
                            jump_impulse,
                        } => {
                            ui.label(RichText::new("PlayerController").strong());
                            ui.horizontal(|ui| {
                                comps_changed |= ui
                                    .add(egui::DragValue::new(player_index).prefix("P#:"))
                                    .changed();
                                comps_changed |= ui
                                    .add(
                                        egui::DragValue::new(jump_impulse)
                                            .speed(0.1)
                                            .prefix("Jump:"),
                                    )
                                    .changed();
                            });
                        }
                        ComponentData::TriggerRegion {
                            width,
                            height,
                            repeatable,
                        } => {
                            ui.label(RichText::new("TriggerRegion").strong());
                            ui.horizontal(|ui| {
                                comps_changed |= ui.checkbox(repeatable, "Repeatable").changed();
                                comps_changed |=
                                    ui.add(egui::DragValue::new(width).prefix("W:")).changed();
                                comps_changed |=
                                    ui.add(egui::DragValue::new(height).prefix("H:")).changed();
                            });
                        }
                        ComponentData::Portal { port_id } => {
                            ui.label(
                                RichText::new(format!("Portal (PortId = {})", port_id))
                                    .strong()
                                    .color(Color32::from_rgb(110, 240, 175)),
                            );
                            if let Some(nid) = bound_node_id {
                                match ObjectInspectorState::resolve_portal_object_destination(
                                    &project.world,
                                    nid,
                                    &sel_oid,
                                ) {
                                    Ok(dest) => {
                                        ui.colored_label(
                                            Color32::from_rgb(130, 235, 175),
                                            format!(
                                                "Destino: {} :: {} ({:.0}, {:.0})",
                                                dest.to_node,
                                                dest.to_spawn,
                                                dest.spawn_point.x_px,
                                                dest.spawn_point.y_px
                                            ),
                                        );
                                    }
                                    Err(e) => {
                                        ui.colored_label(Color32::from_rgb(250, 185, 85), e);
                                    }
                                }
                            }
                        }
                        ComponentData::Npc { dialogue_key } => {
                            ui.label(RichText::new("NPC").strong());
                            let mut key = dialogue_key.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut key).changed() {
                                *dialogue_key = Some(key);
                                comps_changed = true;
                            }
                        }
                        ComponentData::Projectile {
                            damage,
                            lifetime_frames,
                            tag,
                        } => {
                            ui.label(RichText::new("Projectile").strong());
                            ui.horizontal(|ui| {
                                comps_changed |=
                                    ui.add(egui::DragValue::new(damage).prefix("Dmg:")).changed();
                                comps_changed |= ui
                                    .add(egui::DragValue::new(lifetime_frames).prefix("Frames:"))
                                    .changed();
                            });
                            comps_changed |= ui.text_edit_singleline(tag).changed();
                        }
                        ComponentData::Renderer { asset, visible } => {
                            ui.label(RichText::new(format!("Renderer ({})", asset)).strong());
                            comps_changed |= ui.checkbox(visible, "Visible").changed();
                        }
                    });
                }
                if comps_changed
                    && self
                        .set_object_components(
                            &mut project.world,
                            active_lv_id,
                            &sel_oid,
                            obj_snapshot.components,
                        )
                        .is_ok()
                {
                    project.auto_sync_workspace();
                }

                ui.separator();
                // 4. Honest NGScript Binding Inspector (`NOT EXECUTABLE YET` until W6/W7)
                ui.label(RichText::new("ScriptBinding (NGScript EN)").strong());
                ui.colored_label(
                    Color32::from_rgb(255, 195, 85),
                    BindingExecutionStatus::NotExecutableYetUntilW6W7.banner_label(),
                );

                for b in &obj_snapshot.script_bindings {
                    ui.horizontal(|ui| {
                        ui.monospace(format!("{:?} -> {}::{}", b.event, b.script, b.handler));
                        if ui.small_button("X").clicked()
                            && self
                                .unbind_object_script_handler(
                                    &mut project.world,
                                    active_lv_id,
                                    &sel_oid,
                                    &b.id,
                                )
                                .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    });
                }

                egui::ComboBox::from_id_salt("w5_bind_event_combo")
                    .selected_text(format!("Evento: {:?}", self.bind_event))
                    .show_ui(ui, |ui| {
                        for ev in [
                            ScriptEvent::OnSpawn,
                            ScriptEvent::OnUpdate,
                            ScriptEvent::OnCollision,
                            ScriptEvent::OnEnter,
                            ScriptEvent::OnExit,
                            ScriptEvent::OnInteract,
                        ] {
                            ui.selectable_value(&mut self.bind_event, ev, format!("{:?}", ev));
                        }
                    });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.bind_script_id)
                            .hint_text("ScriptId")
                            .desired_width(105.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.bind_handler_id)
                            .hint_text("HandlerId")
                            .desired_width(105.0),
                    );
                });
                if ui.button("+ Enlazar Handler NGScript").clicked() {
                    let bid = project.world.id_allocator.next_binding_id();
                    let sid = ScriptId::new(self.bind_script_id.trim());
                    let hid = HandlerId::new(self.bind_handler_id.trim());
                    if self
                        .bind_object_script_handler(
                            &mut project.world,
                            active_lv_id,
                            &sel_oid,
                            bid,
                            self.bind_event,
                            sid,
                            hid,
                        )
                        .is_ok()
                    {
                        project.auto_sync_workspace();
                    }
                }

                let _ = PortId::new("unused_guard");
                ui.separator();
                self.render_global_flags_section(ui, project);
            });
    }

    fn render_global_flags_section(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.label(RichText::new("Flags Globales Persistentes").strong());
        for f in project.world.flags.values() {
            ui.monospace(format!("  {} = {} ({})", f.id, f.default_value, f.display_name));
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_flag_id).desired_width(95.0));
            ui.add(egui::TextEdit::singleline(&mut self.new_flag_name).desired_width(100.0));
            ui.checkbox(&mut self.new_flag_default, "Init");
            if ui.small_button("+ Flag").clicked() {
                let fid = FlagId::new(self.new_flag_id.trim());
                let fname = self.new_flag_name.clone();
                let fdef = self.new_flag_default;
                if self
                    .register_global_flag(&mut project.world, fid, &fname, fdef)
                    .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
        });
    }
}
