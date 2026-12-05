use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::editors::world_actions::{ProvenanceFilter, WorldEditorState};
use crate::project::NgsProject;
use crate::world::ids::{
    GameplayProfileId, HandlerId, NodeId, PortId, ScriptId, SpawnId,
};
use crate::world::model::{
    ActivationKind, NodeKind, NodeVisualPos, ProvenanceKind, TransitionGuard,
};

const NODE_CARD_W: f32 = 176.0;
const NODE_CARD_H: f32 = 76.0;

fn kind_badge(kind: NodeKind) -> (&'static str, Color32) {
    match kind {
        NodeKind::Root => ("ROOT", Color32::from_rgb(130, 160, 255)),
        NodeKind::World => ("WORLD", Color32::from_rgb(90, 210, 150)),
        NodeKind::Region => ("REGION", Color32::from_rgb(100, 195, 220)),
        NodeKind::Level => ("LEVEL", Color32::from_rgb(245, 190, 85)),
        NodeKind::Room => ("ROOM", Color32::from_rgb(205, 145, 245)),
        NodeKind::Section => ("SECTION", Color32::from_rgb(170, 200, 130)),
        NodeKind::Minigame => ("MINIGAME", Color32::from_rgb(250, 130, 130)),
        NodeKind::Cutscene => ("CUTSCENE", Color32::from_rgb(220, 180, 150)),
    }
}

fn provenance_badge(kind: ProvenanceKind) -> (&'static str, Color32) {
    match kind {
        ProvenanceKind::Authored => ("Authored", Color32::from_rgb(95, 225, 145)),
        ProvenanceKind::UserConfirmed => ("UserConfirmed", Color32::from_rgb(95, 210, 245)),
        ProvenanceKind::Observed => ("Observed (Evidence)", Color32::from_rgb(245, 195, 90)),
        ProvenanceKind::Inferred => ("Inferred [?]", Color32::from_rgb(255, 145, 75)),
        ProvenanceKind::Unknown => ("Unknown [?]", Color32::from_rgb(160, 165, 175)),
    }
}

impl WorldEditorState {
    pub fn ui(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, project: &mut NgsProject) {
        self.ensure_layout_seeded(&mut project.world);

        // Top toolbar
        egui::TopBottomPanel::top("ngs_world_studio_toolbar")
            .resizable(false)
            .show_inside(ui, |ui| {
                self.render_top_toolbar(ui, project);
            });

        // Left containment tree panel
        egui::SidePanel::left("ngs_world_studio_tree")
            .resizable(true)
            .default_width(275.0)
            .min_width(230.0)
            .show_inside(ui, |ui| {
                self.render_left_hierarchy_panel(ui, project);
            });

        // Right node & portal inspector
        egui::SidePanel::right("ngs_world_studio_inspector")
            .resizable(true)
            .default_width(345.0)
            .min_width(300.0)
            .show_inside(ui, |ui| {
                self.render_right_inspector_panel(ui, project);
            });

        // Center navigable graph canvas
        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.render_center_graph_canvas(ui, project);
        });
    }

    fn render_top_toolbar(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("WORLD STUDIO (WorldGraph)")
                    .strong()
                    .color(Color32::from_rgb(120, 225, 180)),
            );
            ui.separator();

            if ui.button("Zoom -").clicked() {
                self.action_zoom_canvas(&mut project.world, 0.85);
            }
            ui.label(format!("{:.0}%", project.world.view_layout.zoom * 100.0));
            if ui.button("Zoom +").clicked() {
                self.action_zoom_canvas(&mut project.world, 1.18);
            }
            if ui.button("Centrar 100%").clicked() {
                self.action_reset_view(&mut project.world);
            }
            if ui.button("Auto-Ordenar").clicked() {
                self.action_auto_arrange_all(&mut project.world);
                project.auto_sync_workspace();
            }

            ui.separator();
            ui.label("Filtro procedencia:");
            for (flt, label) in [
                (ProvenanceFilter::All, "Todos"),
                (ProvenanceFilter::Authored, "Authored"),
                (ProvenanceFilter::Observed, "Observed"),
                (ProvenanceFilter::Inferred, "Inferred"),
                (ProvenanceFilter::Unknown, "Unknown"),
            ] {
                if ui
                    .selectable_label(self.provenance_filter == flt, label)
                    .clicked()
                {
                    self.provenance_filter = flt;
                }
            }

            ui.separator();
            if ui.button("Guardar Grafo").clicked() {
                project.auto_sync_workspace();
                self.last_info_banner =
                    Some("WorldGraph sincronizado en el Workspace.".to_string());
            }
            if ui
                .button(
                    RichText::new("Cargar Demo Hibrida 4.0")
                        .strong()
                        .color(Color32::from_rgb(120, 235, 160)),
                )
                .clicked()
            {
                let demo_dir = project
                    .workspace_dir
                    .clone()
                    .and_then(|d| d.parent().map(|p| p.to_path_buf()))
                    .unwrap_or_else(|| {
                        std::env::current_dir()
                            .unwrap_or_else(|_| std::path::PathBuf::from("."))
                            .join("Workspaces")
                    })
                    .join("HybridAdventure_Demo_Workspace");
                match crate::editors::world_demo::create_and_load_hybrid_demo_workspace(
                    &demo_dir, project,
                ) {
                    Ok(msg) => {
                        self.select_node(&project.world, NodeId::new("nd_village"));
                        self.pending_level_studio_notice = None;
                        self.last_diagnostic = None;
                        self.last_info_banner = Some(msg);
                    }
                    Err(e) => self.last_diagnostic = Some(e),
                }
            }
        });

        // Honest banners for validation errors, actions, and W4 pending Level Studio
        if let Some(err) = &self.last_diagnostic {
            ui.colored_label(
                Color32::from_rgb(255, 115, 115),
                format!("Diagnostico: {}", err),
            );
        }
        if let Some(notice) = &self.pending_level_studio_notice {
            ui.colored_label(Color32::from_rgb(250, 205, 95), notice);
        } else if let Some(info) = &self.last_info_banner {
            ui.colored_label(Color32::from_rgb(135, 225, 165), info);
        }
    }

    fn render_left_hierarchy_panel(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.heading("1. Jerarquia de Contencion");
        ui.weak("Contencion aciclica (Padre -> Hijo). Las rutas jugables van aparte.");
        ui.separator();

        // Quick child creation bar under currently selected node
        let active_parent = self
            .selected_node
            .clone()
            .unwrap_or_else(|| project.world.root_node.clone());

        ui.label(format!("Crear hijo dentro de '{}':", active_parent));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("world_new_node_kind")
                .selected_text(kind_badge(self.new_node_kind).0)
                .show_ui(ui, |ui| {
                    for k in [
                        NodeKind::World,
                        NodeKind::Region,
                        NodeKind::Level,
                        NodeKind::Room,
                        NodeKind::Section,
                        NodeKind::Minigame,
                        NodeKind::Cutscene,
                    ] {
                        ui.selectable_value(&mut self.new_node_kind, k, kind_badge(k).0);
                    }
                });
            ui.text_edit_singleline(&mut self.new_node_name);
        });
        ui.horizontal(|ui| {
            if ui.button("+ Crear Nodo Hijo").clicked() {
                let name = self.new_node_name.clone();
                let kind = self.new_node_kind;
                if self
                    .action_create_child_node(&mut project.world, active_parent.clone(), kind, &name)
                    .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
            if active_parent != project.world.root_node && ui.button("Duplicar").clicked() {
                if self
                    .action_copy_node(&mut project.world, &active_parent)
                    .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
        });

        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("world_hierarchy_scroll")
            .show(ui, |ui| {
                let root_id = project.world.root_node.clone();
                self.render_tree_node_recursive(ui, project, &root_id, 0);
            });
    }

    fn render_tree_node_recursive(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut NgsProject,
        node_id: &NodeId,
        depth: usize,
    ) {
        if depth > 64 {
            return;
        }
        let Some(node) = project.world.nodes.get(node_id).cloned() else {
            return;
        };

        let visible_by_filter =
            node.kind == NodeKind::Root || self.provenance_filter.matches(node.source.kind);

        if visible_by_filter {
            let (k_tag, k_col) = kind_badge(node.kind);
            let (p_tag, _) = provenance_badge(node.source.kind);
            let is_sel = self.selected_node.as_ref() == Some(node_id);

            ui.horizontal(|ui| {
                ui.add_space((depth as f32) * 14.0);
                ui.colored_label(k_col, format!("[{}]", k_tag));
                let label_txt = match &node.level_id {
                    Some(lv) => format!("{} ({}) [{}]", node.display_name, lv, p_tag),
                    None => format!("{} [{}]", node.display_name, p_tag),
                };
                let resp = ui.selectable_label(is_sel, label_txt);
                if resp.clicked() {
                    self.select_node(&project.world, node_id.clone());
                }
                if resp.double_clicked() {
                    self.action_double_click_node(&project.world, node_id);
                }
            });
        }

        let children: Vec<NodeId> = project
            .world
            .nodes
            .values()
            .filter(|n| n.parent_id.as_ref() == Some(node_id))
            .map(|n| n.id.clone())
            .collect();

        for child_id in children {
            self.render_tree_node_recursive(ui, project, &child_id, depth + 1);
        }
    }

    fn render_center_graph_canvas(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.horizontal_wrapped(|ui| {
            ui.weak("Leyenda:");
            ui.colored_label(
                Color32::from_rgb(115, 135, 165),
                "-- Contencion jerarquica (parent_id)",
            );
            ui.separator();
            ui.colored_label(
                Color32::from_rgb(80, 225, 175),
                "==> Ruta jugable Authored/Confirmada",
            );
            ui.separator();
            ui.colored_label(
                Color32::from_rgb(255, 150, 75),
                "- -> Ruta Inferred (No confirmada)",
            );
        });

        let avail = ui.available_rect_before_wrap();
        let (canvas_resp, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
        let canvas_rect = canvas_resp.rect;

        painter.rect_filled(canvas_rect, 4.0, Color32::from_rgb(20, 23, 30));
        painter.rect_stroke(
            canvas_rect,
            4.0,
            Stroke::new(1.0, Color32::from_rgb(55, 62, 78)),
        );

        // Mouse wheel zoom when hovered over canvas
        if canvas_resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.5 {
                let factor = if scroll_y > 0.0 { 1.08 } else { 0.92 };
                self.action_zoom_canvas(&mut project.world, factor);
            }
        }

        let zoom = project.world.view_layout.zoom.clamp(0.35, 2.50);
        let pan = Vec2::new(project.world.view_layout.pan_x, project.world.view_layout.pan_y);
        let to_screen = |world_pt: NodeVisualPos| -> Pos2 {
            Pos2::new(
                canvas_rect.min.x + pan.x + world_pt.x * zoom,
                canvas_rect.min.y + pan.y + world_pt.y * zoom,
            )
        };
        let card_size = Vec2::new(NODE_CARD_W * zoom, NODE_CARD_H * zoom);

        // 1. Draw containment hierarchy edges (`parent_id`) as subtle dashed lines
        for node in project.world.nodes.values() {
            if !self.provenance_filter.matches(node.source.kind) && node.kind != NodeKind::Root {
                continue;
            }
            if let Some(pid) = &node.parent_id {
                if let (Some(&p_pos), Some(&c_pos)) = (
                    project.world.view_layout.node_positions.get(pid),
                    project.world.view_layout.node_positions.get(&node.id),
                ) {
                    let p_scr = to_screen(p_pos) + Vec2::new(card_size.x * 0.5, card_size.y);
                    let c_scr = to_screen(c_pos) + Vec2::new(card_size.x * 0.5, 0.0);
                    draw_dashed_segment(
                        &painter,
                        p_scr,
                        c_scr,
                        Stroke::new(1.2, Color32::from_rgb(95, 112, 145)),
                        7.0,
                        5.0,
                    );
                }
            }
        }

        // 2. Draw playable navigation transitions (`WorldTransition`) with distinct parallel offsets (`T19`)
        let transitions_snapshot: Vec<_> = project.world.transitions.values().cloned().collect();
        for tr in &transitions_snapshot {
            if !self.provenance_filter.matches(tr.source.kind) {
                continue;
            }
            let (Some(&from_pos), Some(&to_pos)) = (
                project.world.view_layout.node_positions.get(&tr.from_node),
                project.world.view_layout.node_positions.get(&tr.to_node),
            ) else {
                continue;
            };

            let lane_offset =
                WorldEditorState::parallel_portal_lane_offset(&project.world, &tr.id) * zoom;
            let a_center = to_screen(from_pos) + card_size * 0.5;
            let b_center = to_screen(to_pos) + card_size * 0.5;
            let dir = (b_center - a_center).normalized();
            let perp = Vec2::new(-dir.y, dir.x);

            let start = a_center + perp * lane_offset + dir * (28.0 * zoom);
            let end = b_center + perp * lane_offset - dir * (28.0 * zoom);

            let is_sel = self.selected_transition.as_ref() == Some(&tr.id);
            let (_, prov_col) = provenance_badge(tr.source.kind);
            let stroke_col = if is_sel {
                Color32::from_rgb(255, 240, 120)
            } else {
                prov_col
            };
            let stroke = Stroke::new(if is_sel { 3.0 } else { 2.2 }, stroke_col);

            if matches!(
                tr.source.kind,
                ProvenanceKind::Inferred | ProvenanceKind::Unknown
            ) {
                draw_dashed_segment(&painter, start, end, stroke, 9.0, 5.0);
            } else {
                painter.line_segment([start, end], stroke);
            }
            draw_arrowhead(&painter, start, end, stroke_col, 9.0 * zoom);

            let mid = start + (end - start) * 0.5;
            let guard_suffix = match &tr.guard {
                TransitionGuard::Always => "",
                TransitionGuard::ScriptHandler { .. } => " [guard]",
            };
            painter.text(
                mid + Vec2::new(0.0, -8.0),
                egui::Align2::CENTER_BOTTOM,
                format!("{} -> {}{}", tr.from_port, tr.to_spawn, guard_suffix),
                egui::FontId::proportional((10.5 * zoom).clamp(8.5, 14.0)),
                stroke_col,
            );
        }

        // 3. Draw and interact with node cards
        let node_ids: Vec<NodeId> = project.world.nodes.keys().cloned().collect();
        let mut any_node_interacted = false;
        let mut sync_after_drag_release = false;

        for nid in node_ids {
            let Some(node) = project.world.nodes.get(&nid).cloned() else {
                continue;
            };
            if !self.provenance_filter.matches(node.source.kind) && node.kind != NodeKind::Root {
                continue;
            }
            let pos = project
                .world
                .view_layout
                .node_positions
                .get(&nid)
                .copied()
                .unwrap_or(NodeVisualPos { x: 60.0, y: 60.0 });

            let rect = Rect::from_min_size(to_screen(pos), card_size);
            let id = ui.make_persistent_id(("world_node_card", nid.as_str()));
            let resp = ui.interact(rect, id, Sense::click_and_drag());

            if resp.clicked() {
                any_node_interacted = true;
                self.select_node(&project.world, nid.clone());
            }
            if resp.double_clicked() {
                any_node_interacted = true;
                self.action_double_click_node(&project.world, &nid);
            }
            if resp.dragged() {
                any_node_interacted = true;
                let delta_world = resp.drag_delta() / zoom;
                self.action_set_node_visual_pos(
                    &mut project.world,
                    &nid,
                    pos.x + delta_world.x,
                    pos.y + delta_world.y,
                );
            }
            if resp.drag_stopped() {
                sync_after_drag_release = true;
            }

            let (k_label, k_col) = kind_badge(node.kind);
            let (p_label, p_col) = provenance_badge(node.source.kind);
            let is_selected = self.selected_node.as_ref() == Some(&nid);

            let bg_col = if is_selected {
                Color32::from_rgb(42, 52, 74)
            } else {
                Color32::from_rgb(30, 35, 46)
            };
            let border_col = if is_selected {
                Color32::from_rgb(130, 225, 255)
            } else {
                k_col
            };

            painter.rect_filled(rect, 6.0 * zoom, bg_col);
            painter.rect_stroke(
                rect,
                6.0 * zoom,
                Stroke::new(if is_selected { 2.4 } else { 1.4 }, border_col),
            );

            let pad = 7.0 * zoom;
            painter.text(
                rect.min + Vec2::new(pad, pad),
                egui::Align2::LEFT_TOP,
                format!("[{}] {}", k_label, node.display_name),
                egui::FontId::proportional((12.5 * zoom).clamp(9.0, 16.0)),
                Color32::WHITE,
            );

            let eff_gp = project
                .world
                .resolve_effective_gameplay_profile(&nid)
                .map(|g| g.0)
                .unwrap_or_else(|| "-".to_string());
            painter.text(
                rect.min + Vec2::new(pad, pad + 20.0 * zoom),
                egui::Align2::LEFT_TOP,
                format!("ID: {} | {}", nid, eff_gp),
                egui::FontId::proportional((10.5 * zoom).clamp(8.0, 13.5)),
                Color32::from_rgb(180, 190, 210),
            );

            let lv_txt = node
                .level_id
                .as_ref()
                .map(|l| format!("Level: {}", l))
                .unwrap_or_else(|| "Sin LevelId".to_string());
            painter.text(
                rect.min + Vec2::new(pad, pad + 38.0 * zoom),
                egui::Align2::LEFT_TOP,
                format!("{} | {}", lv_txt, p_label),
                egui::FontId::proportional((10.0 * zoom).clamp(8.0, 13.0)),
                p_col,
            );
        }

        // Background canvas pan when not dragging a node card
        if !any_node_interacted && canvas_resp.dragged() {
            let d = canvas_resp.drag_delta();
            self.action_pan_canvas(&mut project.world, d.x, d.y);
        }
        if sync_after_drag_release || canvas_resp.drag_stopped() {
            project.auto_sync_workspace();
        }
    }

    fn render_right_inspector_panel(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.heading("3. Inspector de Nodo y Portales");
        ui.separator();

        let Some(sel_id) = self.selected_node.clone() else {
            ui.weak("Selecciona un nodo en la jerarquia o en el canvas.");
            return;
        };
        let Some(node) = project.world.nodes.get(&sel_id).cloned() else {
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("world_inspector_scroll")
            .show(ui, |ui| {
                let (k_tag, k_col) = kind_badge(node.kind);
                let (p_tag, p_col) = provenance_badge(node.source.kind);
                ui.horizontal(|ui| {
                    ui.colored_label(k_col, format!("[{}]", k_tag));
                    ui.monospace(sel_id.as_str());
                    ui.colored_label(p_col, format!("({})", p_tag));
                });

                ui.add_space(4.0);
                ui.label("Nombre visible:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.rename_buffer);
                    if ui.button("Aplicar").clicked() {
                        let new_name = self.rename_buffer.clone();
                        if self
                            .action_rename_node(&mut project.world, &sel_id, &new_name)
                            .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                });

                // Reparent selector & delete button for non-root nodes
                if sel_id != project.world.root_node {
                    ui.add_space(4.0);
                    let cur_parent = node
                        .parent_id
                        .as_ref()
                        .map(|p| p.as_str().to_string())
                        .unwrap_or_default();
                    let candidate_parents: Vec<NodeId> = project
                        .world
                        .nodes
                        .keys()
                        .filter(|&id| id != &sel_id)
                        .cloned()
                        .collect();

                    ui.horizontal(|ui| {
                        ui.label("Padre (contencion):");
                        egui::ComboBox::from_id_salt("inspector_parent_combo")
                            .selected_text(&cur_parent)
                            .show_ui(ui, |ui| {
                                for pid in &candidate_parents {
                                    if ui
                                        .selectable_label(
                                            node.parent_id.as_ref() == Some(pid),
                                            format!("{} ({})", project.world.nodes[pid].display_name, pid),
                                        )
                                        .clicked()
                                        && self
                                            .action_move_node_parent(
                                                &mut project.world,
                                                &sel_id,
                                                pid.clone(),
                                            )
                                            .is_ok()
                                    {
                                        project.auto_sync_workspace();
                                    }
                                }
                            });
                    });

                    if ui
                        .button(
                            RichText::new("Eliminar Nodo Seleccionado")
                                .color(Color32::from_rgb(255, 120, 120)),
                        )
                        .clicked()
                        && self.action_delete_node(&mut project.world, &sel_id).is_ok()
                    {
                        project.auto_sync_workspace();
                        return;
                    }
                }

                ui.separator();
                self.render_inspector_gameplay_and_level(ui, project, &sel_id, &node);
                ui.separator();
                self.render_inspector_ports_and_spawns(ui, project, &sel_id, &node);
                ui.separator();
                self.render_inspector_portals(ui, project, &sel_id);
            });
    }

    fn render_inspector_gameplay_and_level(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut NgsProject,
        sel_id: &NodeId,
        node: &crate::world::model::WorldNode,
    ) {
        ui.label(RichText::new("GameplayProfile & Nivel").strong());
        let effective = project
            .world
            .resolve_effective_gameplay_profile(sel_id)
            .map(|g| g.0)
            .unwrap_or_else(|| "-".to_string());
        ui.weak(format!("Perfil efectivo resuelto: {}", effective));

        let profile_ids: Vec<GameplayProfileId> = project.world.profiles.keys().cloned().collect();
        let current_override_label = node
            .gameplay_override
            .as_ref()
            .map(|g| g.as_str().to_string())
            .unwrap_or_else(|| "Heredar del padre".to_string());

        egui::ComboBox::from_id_salt("inspector_gp_override")
            .selected_text(current_override_label)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(node.gameplay_override.is_none(), "Heredar del padre")
                    .clicked()
                    && self
                        .action_set_gameplay_override(&mut project.world, sel_id, None)
                        .is_ok()
                {
                    project.auto_sync_workspace();
                }
                for pid in &profile_ids {
                    let pname = &project.world.profiles[pid].display_name;
                    if ui
                        .selectable_label(
                            node.gameplay_override.as_ref() == Some(pid),
                            format!("{} ({})", pname, pid),
                        )
                        .clicked()
                        && self
                            .action_set_gameplay_override(
                                &mut project.world,
                                sel_id,
                                Some(pid.clone()),
                            )
                            .is_ok()
                    {
                        project.auto_sync_workspace();
                    }
                }
            });

        ui.add_space(4.0);
        match &node.level_id {
            Some(lv_id) => {
                ui.label(format!("LevelDefinition vinculado: {}", lv_id));
                if ui.button("Abrir en Level Studio").clicked() {
                    self.action_double_click_node(&project.world, sel_id);
                }
            }
            None => {
                if node.kind != NodeKind::Root
                    && ui.button("+ Crear y Vincular LevelDefinition").clicked()
                    && self
                        .action_create_and_attach_level(&mut project.world, sel_id)
                        .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
        }
    }

    fn render_inspector_ports_and_spawns(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut NgsProject,
        sel_id: &NodeId,
        node: &crate::world::model::WorldNode,
    ) {
        ui.label(RichText::new("Puertos de Salida (PortId) y Entradas (SpawnId)").strong());
        for port in node.ports.values() {
            ui.monospace(format!("  Port: {} ({})", port.id, port.display_name));
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_port_id).desired_width(95.0));
            ui.add(egui::TextEdit::singleline(&mut self.new_port_label).desired_width(110.0));
            if ui.button("+ Puerto").clicked() {
                let pid = PortId::new(self.new_port_id.trim());
                let lbl = self.new_port_label.clone();
                if self
                    .action_add_port(&mut project.world, sel_id, pid, &lbl)
                    .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
        });

        let mut all_spawns: Vec<String> = node.spawns.keys().map(|s| s.0.clone()).collect();
        if let Some(lv_id) = &node.level_id {
            if let Some(lv) = project.world.levels.get(lv_id) {
                for sp in lv.spawns.keys() {
                    all_spawns.push(format!("{} (en {})", sp, lv_id));
                }
            }
        }
        for sp in &all_spawns {
            ui.monospace(format!("  Spawn: {}", sp));
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_spawn_id).desired_width(95.0));
            ui.add(egui::DragValue::new(&mut self.new_spawn_x).prefix("X:"));
            ui.add(egui::DragValue::new(&mut self.new_spawn_y).prefix("Y:"));
            if ui.button("+ Spawn").clicked() {
                let sid = SpawnId::new(self.new_spawn_id.trim());
                let x = self.new_spawn_x;
                let y = self.new_spawn_y;
                if self
                    .action_add_spawn(&mut project.world, sel_id, sid, x, y)
                    .is_ok()
                {
                    project.auto_sync_workspace();
                }
            }
        });
    }

    fn render_inspector_portals(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut NgsProject,
        sel_id: &NodeId,
    ) {
        ui.label(RichText::new("Conectar Nuevo Portal / Ruta Jugable").strong());
        ui.horizontal(|ui| {
            ui.label("Desde PortId:");
            ui.text_edit_singleline(&mut self.portal_from_port);
        });
        ui.horizontal(|ui| {
            ui.label("Hacia NodeId:");
            egui::ComboBox::from_id_salt("portal_target_node_combo")
                .selected_text(if self.portal_to_node.is_empty() {
                    "(Elegir destino)"
                } else {
                    &self.portal_to_node
                })
                .show_ui(ui, |ui| {
                    for (nid, n) in &project.world.nodes {
                        if nid != &project.world.root_node {
                            ui.selectable_value(
                                &mut self.portal_to_node,
                                nid.0.clone(),
                                format!("{} ({})", n.display_name, nid),
                            );
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label("Hacia SpawnId:");
            ui.text_edit_singleline(&mut self.portal_to_spawn);
        });
        ui.horizontal(|ui| {
            ui.label("Activacion:");
            for (act, lbl) in [
                (ActivationKind::Touch, "Touch"),
                (ActivationKind::Interact, "Interact"),
                (ActivationKind::AutoOnComplete, "OnComplete"),
            ] {
                ui.selectable_value(&mut self.portal_activation, act, lbl);
            }
        });

        ui.checkbox(
            &mut self.portal_use_script_guard,
            "Condicion NGScript (on_request -> bool; validacion completa en W6)",
        );
        if self.portal_use_script_guard {
            ui.horizontal(|ui| {
                ui.label("ScriptId:");
                ui.text_edit_singleline(&mut self.portal_guard_script_id);
                ui.label("Handler:");
                ui.text_edit_singleline(&mut self.portal_guard_handler_id);
            });
        }

        if ui.button("+ Conectar Portal").clicked() {
            let guard = if self.portal_use_script_guard {
                TransitionGuard::ScriptHandler {
                    script: ScriptId::new(self.portal_guard_script_id.trim()),
                    handler: HandlerId::new(self.portal_guard_handler_id.trim()),
                }
            } else {
                TransitionGuard::Always
            };
            if self
                .action_connect_portal(
                    &mut project.world,
                    sel_id.clone(),
                    PortId::new(self.portal_from_port.trim()),
                    NodeId::new(self.portal_to_node.trim()),
                    SpawnId::new(self.portal_to_spawn.trim()),
                    self.portal_activation,
                    guard,
                )
                .is_ok()
            {
                project.auto_sync_workspace();
            }
        }

        ui.add_space(6.0);
        ui.label(RichText::new("Portales del Nodo").strong());
        let related: Vec<_> = project
            .world
            .transitions
            .values()
            .filter(|t| &t.from_node == sel_id || &t.to_node == sel_id)
            .cloned()
            .collect();

        if related.is_empty() {
            ui.weak("Sin conexiones de navegacion en este nodo.");
        }
        for tr in related {
            ui.horizontal(|ui| {
                let selected = self.selected_transition.as_ref() == Some(&tr.id);
                let summary = format!(
                    "[{}] {}.{} -> {}.{}",
                    tr.id, tr.from_node, tr.from_port, tr.to_node, tr.to_spawn
                );
                if ui.selectable_label(selected, summary).clicked() {
                    self.selected_transition = Some(tr.id.clone());
                }
                if ui.small_button("X").clicked()
                    && self
                        .action_disconnect_portal(&mut project.world, &tr.id)
                        .is_ok()
                {
                    project.auto_sync_workspace();
                }
            });
        }
    }
}

fn draw_dashed_segment(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let delta = end - start;
    let total = delta.length();
    if total <= 0.5 {
        return;
    }
    let dir = delta / total;
    let step = (dash_len + gap_len).max(2.0);
    let mut t = 0.0;
    while t < total {
        let t_end = (t + dash_len).min(total);
        painter.line_segment([start + dir * t, start + dir * t_end], stroke);
        t += step;
    }
}

fn draw_arrowhead(painter: &egui::Painter, start: Pos2, end: Pos2, color: Color32, size: f32) {
    let delta = end - start;
    let len = delta.length();
    if len <= 1.0 {
        return;
    }
    let dir = delta / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let p1 = end - dir * size + perp * (size * 0.55);
    let p2 = end - dir * size - perp * (size * 0.55);
    let stroke = Stroke::new(2.0, color);
    painter.line_segment([end, p1], stroke);
    painter.line_segment([end, p2], stroke);
}
