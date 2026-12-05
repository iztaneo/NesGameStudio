use eframe::egui::{self, Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::editors::world_actions::{ProvenanceFilter, WorldEditorState};
use crate::project::NgsProject;
use crate::world::ids::{GameplayProfileId, HandlerId, NodeId, PortId, ScriptId, SpawnId};
use crate::world::model::{
    ActivationKind, NodeKind, NodeVisualPos, ProvenanceKind, TransitionGuard,
};

const NODE_CARD_W: f32 = 210.0;
const NODE_CARD_H: f32 = 88.0;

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
        ProvenanceKind::UserConfirmed => ("Confirmed", Color32::from_rgb(95, 210, 245)),
        ProvenanceKind::Observed => ("Observed", Color32::from_rgb(245, 195, 90)),
        ProvenanceKind::Inferred => ("Inferred [?]", Color32::from_rgb(255, 145, 75)),
        ProvenanceKind::Unknown => ("Unknown [?]", Color32::from_rgb(160, 165, 175)),
    }
}

impl WorldEditorState {
    pub fn ui(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, project: &mut NgsProject) {
        self.ensure_layout_seeded(&mut project.world);

        // Spacious top bar with clean separation
        egui::TopBottomPanel::top("ngs_world_viewer_top")
            .resizable(false)
            .frame(egui::Frame::none().inner_margin(Margin::symmetric(14.0, 10.0)))
            .show_inside(ui, |ui| {
                self.render_top_toolbar(ui, project);
            });

        // Bottom live binding strip: always shows how the selected node links to its Level Editor
        egui::TopBottomPanel::bottom("ngs_world_viewer_binding_footer")
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(24, 30, 42))
                    .inner_margin(Margin::symmetric(14.0, 10.0)),
            )
            .show_inside(ui, |ui| {
                self.render_bottom_binding_strip(ui, project);
            });

        // Optional collapsible left hierarchy drawer
        if self.show_hierarchy_drawer {
            egui::SidePanel::left("ngs_world_viewer_tree")
                .resizable(true)
                .default_width(245.0)
                .min_width(210.0)
                .frame(
                    egui::Frame::none()
                        .fill(Color32::from_rgb(22, 25, 34))
                        .inner_margin(Margin::symmetric(12.0, 10.0)),
                )
                .show_inside(ui, |ui| {
                    self.render_left_hierarchy_panel(ui, project);
                });
        }

        // Optional collapsible right portal/node inspector drawer (off by default to keep graph airy!)
        if self.show_inspector_drawer {
            egui::SidePanel::right("ngs_world_viewer_inspector")
                .resizable(true)
                .default_width(330.0)
                .min_width(290.0)
                .frame(
                    egui::Frame::none()
                        .fill(Color32::from_rgb(22, 25, 34))
                        .inner_margin(Margin::symmetric(12.0, 10.0)),
                )
                .show_inside(ui, |ui| {
                    self.render_right_inspector_panel(ui, project);
                });
        }

        // Wide, uncluttered graph canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(Margin::symmetric(10.0, 6.0)))
            .show_inside(ui, |ui| {
                self.render_center_graph_canvas(ui, project);
            });
    }

    fn render_top_toolbar(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut self.show_hierarchy_drawer, "Arbol Jerarquico");
            ui.toggle_value(&mut self.show_inspector_drawer, "Editar Portales / Nodo");

            ui.separator();
            if ui.button("Zoom -").clicked() {
                self.action_zoom_canvas(&mut project.world, 0.85);
            }
            ui.label(format!("{:.0}%", project.world.view_layout.zoom * 100.0));
            if ui.button("Zoom +").clicked() {
                self.action_zoom_canvas(&mut project.world, 1.18);
            }
            if ui.button("Centrar").clicked() {
                self.action_reset_view(&mut project.world);
            }
            if ui.button("Auto-Ordenar").clicked() {
                self.action_auto_arrange_all(&mut project.world);
                project.auto_sync_workspace();
            }

            ui.separator();
            egui::ComboBox::from_id_salt("world_prov_filter_combo")
                .selected_text(format!("Filtro: {:?}", self.provenance_filter))
                .show_ui(ui, |ui| {
                    for (flt, lbl) in [
                        (ProvenanceFilter::All, "Todos"),
                        (ProvenanceFilter::Authored, "Authored"),
                        (ProvenanceFilter::Observed, "Observed"),
                        (ProvenanceFilter::Inferred, "Inferred"),
                        (ProvenanceFilter::Unknown, "Unknown"),
                    ] {
                        ui.selectable_value(&mut self.provenance_filter, flt, lbl);
                    }
                });

            ui.separator();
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
                        self.select_node_and_sync_binding(
                            &project.world,
                            NodeId::new("nd_village"),
                        );
                        self.pending_level_studio_notice = None;
                        self.last_diagnostic = None;
                        self.last_info_banner = Some(msg);
                    }
                    Err(e) => self.last_diagnostic = Some(e),
                }
            }
        });

        if let Some(err) = &self.last_diagnostic {
            ui.add_space(4.0);
            ui.colored_label(
                Color32::from_rgb(255, 115, 115),
                format!("Diagnostico: {}", err),
            );
        }
    }

    fn render_bottom_binding_strip(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 6.0);
        let Some(sel_id) = self.selected_node.clone() else {
            ui.weak("Haz clic en cualquier nodo para ver y abrir su vinculacion en la Ventana Principal.");
            return;
        };
        let Some(node) = project.world.nodes.get(&sel_id).cloned() else {
            return;
        };

        let outgoing = project
            .world
            .transitions
            .values()
            .filter(|t| t.from_node == sel_id)
            .count();
        let incoming = project
            .world
            .transitions
            .values()
            .filter(|t| t.to_node == sel_id)
            .count();

        ui.horizontal_wrapped(|ui| {
            let (k_lbl, k_col) = kind_badge(node.kind);
            ui.colored_label(k_col, RichText::new(format!("[{}]", k_lbl)).strong());
            ui.label(RichText::new(format!("{} ({})", node.display_name, sel_id)).strong());
            ui.label("<===>");

            match &node.level_id {
                Some(lv_id) => {
                    let dims = project
                        .world
                        .levels
                        .get(lv_id)
                        .map(|lv| format!("{}x{} px", lv.bounds.pixel_width(), lv.bounds.pixel_height()))
                        .unwrap_or_default();
                    ui.colored_label(
                        Color32::from_rgb(105, 240, 165),
                        RichText::new(format!("Nivel Vinculado: {} ({})", lv_id, dims)).strong(),
                    );
                    if ui.button("Enfocar Editor de Nivel").clicked() {
                        self.select_node_and_sync_binding(&project.world, sel_id.clone());
                    }
                }
                None => {
                    ui.colored_label(
                        Color32::from_rgb(250, 195, 95),
                        "Sin mapa vinculado (Contenedor o pendiente de crear nivel)",
                    );
                    if node.kind != NodeKind::Root
                        && ui.button("+ Crear y Vincular Nivel Ahora").clicked()
                        && self
                            .action_create_and_attach_level(&mut project.world, &sel_id)
                            .is_ok()
                    {
                        project.auto_sync_workspace();
                        self.select_node_and_sync_binding(&project.world, sel_id.clone());
                    }
                }
            }

            ui.separator();
            ui.weak(format!(
                "Portales salientes: {} | Entrantes: {}",
                outgoing, incoming
            ));
        });
    }

    fn render_left_hierarchy_panel(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 7.0);
        ui.heading("Jerarquia");
        ui.add_space(4.0);

        let active_parent = self
            .selected_node
            .clone()
            .unwrap_or_else(|| project.world.root_node.clone());

        egui::ComboBox::from_id_salt("world_new_node_kind")
            .selected_text(format!("Tipo: {}", kind_badge(self.new_node_kind).0))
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
        ui.horizontal(|ui| {
            if ui.button("+ Hijo").clicked() {
                let name = self.new_node_name.clone();
                let kind = self.new_node_kind;
                if let Ok(created) =
                    self.action_create_child_node(&mut project.world, active_parent.clone(), kind, &name)
                {
                    project.auto_sync_workspace();
                    self.select_node_and_sync_binding(&project.world, created);
                }
            }
            if active_parent != project.world.root_node && ui.button("Duplicar").clicked() {
                if let Ok(copied) = self.action_copy_node(&mut project.world, &active_parent) {
                    project.auto_sync_workspace();
                    self.select_node_and_sync_binding(&project.world, copied);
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

        if node.kind == NodeKind::Root || self.provenance_filter.matches(node.source.kind) {
            let (k_tag, k_col) = kind_badge(node.kind);
            let is_sel = self.selected_node.as_ref() == Some(node_id);

            ui.horizontal(|ui| {
                ui.add_space((depth as f32) * 14.0);
                ui.colored_label(k_col, format!("[{}]", k_tag));
                let label_txt = match &node.level_id {
                    Some(lv) => format!("{} -> {}", node.display_name, lv),
                    None => node.display_name.clone(),
                };
                if ui.selectable_label(is_sel, label_txt).clicked() {
                    self.select_node_and_sync_binding(&project.world, node_id.clone());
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
            ui.spacing_mut().item_spacing = Vec2::new(14.0, 4.0);
            ui.weak("Clic en un nodo = abre su Vinculacion y Nivel en la Ventana Principal");
            ui.separator();
            ui.colored_label(Color32::from_rgb(115, 135, 165), "-- Jerarquia");
            ui.colored_label(Color32::from_rgb(80, 225, 175), "==> Portal Jugable");
            ui.colored_label(Color32::from_rgb(255, 215, 90), "Borde Dorado = Conectado al seleccionado");
        });
        ui.add_space(4.0);

        let avail = ui.available_rect_before_wrap();
        let (canvas_resp, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
        let canvas_rect = canvas_resp.rect;

        painter.rect_filled(canvas_rect, 6.0, Color32::from_rgb(18, 21, 28));
        painter.rect_stroke(
            canvas_rect,
            6.0,
            Stroke::new(1.0, Color32::from_rgb(52, 60, 78)),
        );

        if canvas_resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.5 {
                let factor = if scroll_y > 0.0 { 1.08 } else { 0.92 };
                self.action_zoom_canvas(&mut project.world, factor);
            }
        }

        let zoom = project.world.view_layout.zoom.clamp(0.35, 2.50);
        let pan = Vec2::new(
            project.world.view_layout.pan_x,
            project.world.view_layout.pan_y,
        );
        let to_screen = |world_pt: NodeVisualPos| -> Pos2 {
            Pos2::new(
                canvas_rect.min.x + pan.x + world_pt.x * zoom,
                canvas_rect.min.y + pan.y + world_pt.y * zoom,
            )
        };
        let card_size = Vec2::new(NODE_CARD_W * zoom, NODE_CARD_H * zoom);

        // 1. Containment edges (`parent_id`)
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
                        Stroke::new(1.3, Color32::from_rgb(88, 106, 138)),
                        8.0,
                        6.0,
                    );
                }
            }
        }

        // 2. Playable transitions (`WorldTransition`), highlighting portals of selected_node!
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

            let start = a_center + perp * lane_offset + dir * (34.0 * zoom);
            let end = b_center + perp * lane_offset - dir * (34.0 * zoom);

            let touches_selected = self
                .selected_node
                .as_ref()
                .map(|s| s == &tr.from_node || s == &tr.to_node)
                .unwrap_or(false);
            let (_, prov_col) = provenance_badge(tr.source.kind);
            let stroke_col = if touches_selected {
                Color32::from_rgb(255, 225, 95)
            } else {
                prov_col
            };
            let stroke = Stroke::new(if touches_selected { 2.8 } else { 2.0 }, stroke_col);

            if matches!(
                tr.source.kind,
                ProvenanceKind::Inferred | ProvenanceKind::Unknown
            ) {
                draw_dashed_segment(&painter, start, end, stroke, 9.0, 5.0);
            } else {
                painter.line_segment([start, end], stroke);
            }
            draw_arrowhead(&painter, start, end, stroke_col, 9.5 * zoom);

            let mid = start + (end - start) * 0.5;
            let guard_suffix = match &tr.guard {
                TransitionGuard::Always => "",
                TransitionGuard::ScriptHandler { .. } => " [guard]",
            };
            painter.text(
                mid + Vec2::new(0.0, -7.0),
                egui::Align2::CENTER_BOTTOM,
                format!("{} -> {}{}", tr.from_port, tr.to_spawn, guard_suffix),
                egui::FontId::proportional((11.0 * zoom).clamp(9.0, 14.0)),
                stroke_col,
            );
        }

        // 3. Spacious node cards — single click selects & synchronizes binding in Main Window!
        let node_ids: Vec<NodeId> = project.world.nodes.keys().cloned().collect();
        let mut any_node_interacted = false;
        let mut sync_after_drag_release = false;

        let connected_neighbors: std::collections::BTreeSet<NodeId> =
            if let Some(sel) = &self.selected_node {
                project
                    .world
                    .transitions
                    .values()
                    .filter_map(|t| {
                        if &t.from_node == sel {
                            Some(t.to_node.clone())
                        } else if &t.to_node == sel {
                            Some(t.from_node.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            } else {
                std::collections::BTreeSet::new()
            };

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
                .unwrap_or(NodeVisualPos { x: 70.0, y: 60.0 });

            let rect = Rect::from_min_size(to_screen(pos), card_size);
            let id = ui.make_persistent_id(("world_node_card", nid.as_str()));
            let resp = ui.interact(rect, id, Sense::click_and_drag());

            if resp.clicked() || resp.double_clicked() {
                any_node_interacted = true;
                self.select_node_and_sync_binding(&project.world, nid.clone());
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
            let is_selected = self.selected_node.as_ref() == Some(&nid);
            let is_portal_neighbor = !is_selected && connected_neighbors.contains(&nid);

            let bg_col = if is_selected {
                Color32::from_rgb(44, 58, 86)
            } else {
                Color32::from_rgb(29, 34, 46)
            };
            let border_col = if is_selected {
                Color32::from_rgb(120, 235, 255)
            } else if is_portal_neighbor {
                Color32::from_rgb(255, 215, 90)
            } else {
                k_col
            };

            painter.rect_filled(rect, 8.0 * zoom, bg_col);
            painter.rect_stroke(
                rect,
                8.0 * zoom,
                Stroke::new(if is_selected { 2.8 } else { 1.5 }, border_col),
            );

            let pad = 9.0 * zoom;
            painter.text(
                rect.min + Vec2::new(pad, pad),
                egui::Align2::LEFT_TOP,
                format!("[{}] {}", k_label, node.display_name),
                egui::FontId::proportional((13.0 * zoom).clamp(9.5, 16.5)),
                Color32::WHITE,
            );

            let (lv_txt, lv_col) = match &node.level_id {
                Some(l) => (
                    format!("Nivel vinculado: {}", l),
                    Color32::from_rgb(105, 240, 165),
                ),
                None => (
                    "Contenedor (sin mapa)".to_string(),
                    Color32::from_rgb(165, 175, 195),
                ),
            };
            painter.text(
                rect.min + Vec2::new(pad, pad + 24.0 * zoom),
                egui::Align2::LEFT_TOP,
                lv_txt,
                egui::FontId::proportional((11.0 * zoom).clamp(8.5, 14.0)),
                lv_col,
            );

            let eff_gp = project
                .world
                .resolve_effective_gameplay_profile(&nid)
                .map(|g| g.0)
                .unwrap_or_else(|| "-".to_string());
            painter.text(
                rect.min + Vec2::new(pad, pad + 45.0 * zoom),
                egui::Align2::LEFT_TOP,
                format!("Perfil: {}", eff_gp),
                egui::FontId::proportional((10.5 * zoom).clamp(8.0, 13.5)),
                Color32::from_rgb(185, 195, 215),
            );
        }

        if !any_node_interacted && canvas_resp.dragged() {
            let d = canvas_resp.drag_delta();
            self.action_pan_canvas(&mut project.world, d.x, d.y);
        }
        if sync_after_drag_release || canvas_resp.drag_stopped() {
            project.auto_sync_workspace();
        }
    }

    /// Reusable node + portal inspector (accessible both in optional drawer and from Level Studio's Binding tab).
    pub fn render_right_inspector_panel(&mut self, ui: &mut egui::Ui, project: &mut NgsProject) {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        ui.heading("Vinculacion, Perfil y Portales");
        ui.separator();

        let Some(sel_id) = self.selected_node.clone() else {
            ui.weak("Selecciona un nodo en el Visor de Nodos.");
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
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(k_col, format!("[{}]", k_tag));
                    ui.monospace(sel_id.as_str());
                    ui.colored_label(p_col, format!("({})", p_tag));
                });

                ui.label("Nombre del nodo:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.rename_buffer);
                    if ui.button("Renombrar").clicked() {
                        let new_name = self.rename_buffer.clone();
                        if self
                            .action_rename_node(&mut project.world, &sel_id, &new_name)
                            .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                });

                if sel_id != project.world.root_node {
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
                        ui.label("Padre:");
                        egui::ComboBox::from_id_salt("inspector_parent_combo")
                            .selected_text(&cur_parent)
                            .show_ui(ui, |ui| {
                                for pid in &candidate_parents {
                                    if ui
                                        .selectable_label(
                                            node.parent_id.as_ref() == Some(pid),
                                            format!(
                                                "{} ({})",
                                                project.world.nodes[pid].display_name, pid
                                            ),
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
                            RichText::new("Eliminar Nodo")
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
                ui.label(RichText::new("Perfil de Juego (GameplayProfile)").strong());
                let profile_ids: Vec<GameplayProfileId> =
                    project.world.profiles.keys().cloned().collect();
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
                                .action_set_gameplay_override(&mut project.world, &sel_id, None)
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
                                        &sel_id,
                                        Some(pid.clone()),
                                    )
                                    .is_ok()
                            {
                                project.auto_sync_workspace();
                            }
                        }
                    });

                ui.separator();
                ui.label(RichText::new("Puertos de Salida y Spawns de Entrada").strong());
                for port in node.ports.values() {
                    ui.monospace(format!("  Salida: {} ({})", port.id, port.display_name));
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_port_id).desired_width(90.0));
                    ui.add(egui::TextEdit::singleline(&mut self.new_port_label).desired_width(105.0));
                    if ui.button("+ Salida").clicked() {
                        let pid = PortId::new(self.new_port_id.trim());
                        let lbl = self.new_port_label.clone();
                        if self
                            .action_add_port(&mut project.world, &sel_id, pid, &lbl)
                            .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                });

                if let Some(lv_id) = &node.level_id {
                    if let Some(lv) = project.world.levels.get(lv_id) {
                        for sp in lv.spawns.keys() {
                            ui.monospace(format!("  Spawn en {}: {}", lv_id, sp));
                        }
                    }
                }
                for sp in node.spawns.keys() {
                    ui.monospace(format!("  Spawn en nodo: {}", sp));
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_spawn_id).desired_width(90.0));
                    ui.add(egui::DragValue::new(&mut self.new_spawn_x).prefix("X:"));
                    ui.add(egui::DragValue::new(&mut self.new_spawn_y).prefix("Y:"));
                    if ui.button("+ Spawn").clicked() {
                        let sid = SpawnId::new(self.new_spawn_id.trim());
                        if self
                            .action_add_spawn(
                                &mut project.world,
                                &sel_id,
                                sid,
                                self.new_spawn_x,
                                self.new_spawn_y,
                            )
                            .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    }
                });

                ui.separator();
                ui.label(RichText::new("Conectar Nuevo Portal").strong());
                ui.horizontal(|ui| {
                    ui.label("Salida:");
                    ui.text_edit_singleline(&mut self.portal_from_port);
                });
                ui.horizontal(|ui| {
                    ui.label("Nodo destino:");
                    egui::ComboBox::from_id_salt("portal_target_node_combo")
                        .selected_text(if self.portal_to_node.is_empty() {
                            "(Elegir)"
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
                    ui.label("Spawn destino:");
                    ui.text_edit_singleline(&mut self.portal_to_spawn);
                });
                ui.horizontal(|ui| {
                    for (act, lbl) in [
                        (ActivationKind::Touch, "Touch"),
                        (ActivationKind::Interact, "Interact"),
                        (ActivationKind::AutoOnComplete, "OnComplete"),
                    ] {
                        ui.selectable_value(&mut self.portal_activation, act, lbl);
                    }
                });
                ui.checkbox(&mut self.portal_use_script_guard, "Guard NGScript (on_request)");
                if self.portal_use_script_guard {
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.portal_guard_script_id);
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
                let related: Vec<_> = project
                    .world
                    .transitions
                    .values()
                    .filter(|t| &t.from_node == &sel_id || &t.to_node == &sel_id)
                    .cloned()
                    .collect();
                for tr in related {
                    ui.horizontal(|ui| {
                        ui.monospace(format!(
                            "{}.{} -> {}.{}",
                            tr.from_node, tr.from_port, tr.to_node, tr.to_spawn
                        ));
                        if ui.small_button("Desconectar").clicked()
                            && self
                                .action_disconnect_portal(&mut project.world, &tr.id)
                                .is_ok()
                        {
                            project.auto_sync_workspace();
                        }
                    });
                }
            });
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
